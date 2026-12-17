//! The live broadcast by WebSocket (`/v2/live`): one connection per device for the whole server (protocol 2,
//! `docs/TEAM-MULTI.md` §8.1). It listens to each team the device is a member of, and to the teams it enters while
//! connected; each frame says its `team`. A device receives the new entries of its teams' streams (the team's and every
//! project's it has access to) as they are numbered; never a frame of a team it is not a member of, but the answer to
//! its own request to enter one (`request`, MT-6: the team's id alone, which its code gave it). Taken out of a
//! team, it receives `left` for it and hears it no more. A device that falls behind in a team receives `lagged` for
//! it, and reads again from its last number (`GET …/stream?since=n`). The socket closes when the session ends (4001).
//! It is subscribed to its teams **before** the server answers 101 (ESC-897): what is published once it is open is heard,
//! and what came before is in the streams the device reads then.
//! In memory, for one server process.

use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

use axum::extract::ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade};
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde::Serialize;
use tokio::sync::{broadcast, mpsc};

use crate::api::store_problem;
use crate::auth::Signed;
use crate::db::{Claim, Entry, Role, StoreError};
use crate::metrics::Metrics;
use crate::transport::{cbor, Problem};
use crate::util::Id;
use crate::Shared;

/// The session ended: the device signs in again and reconnects.
pub const CLOSE_SESSION_ENDED: u16 = 4001;
/// The device is revoked from its account (MT-2 closes with it); taken out of one team, it receives `left` instead.
pub const CLOSE_REVOKED: u16 = 4003;

#[derive(Debug)]
pub enum Event {
    Team(Entry),
    Project(Id, Entry),
    /// A ticket of a project taken, renewed or given back (TS-6).
    Claim(Id, Claim),
    /// The team's requests to enter by its code changed (MT-6): for its administrators, who read them again.
    Request,
    Revoked(Id),
}

/// What a device hears apart from its teams' events.
#[derive(Clone, Copy, Debug)]
enum Told {
    /// It entered this team.
    Joined(Id),
    /// Its request to enter this team was answered (MT-6).
    Answered(Id),
}

/// A frame to a device.
#[derive(Serialize)]
pub struct Frame<'a> {
    /// `team`, `project`, `claim`, `request` (to an administrator: the requests to enter the team changed; to the
    /// device that asked: its own was answered), `lagged` or `left` (taken out of the team).
    pub stream: &'static str,
    /// The team it is of (protocol 2).
    #[serde(with = "serde_bytes")]
    pub team: &'a [u8],
    #[serde(skip_serializing_if = "Option::is_none", with = "opt_bytes")]
    pub project: Option<&'a [u8]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub entry: Option<&'a Entry>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub claim: Option<&'a Claim>,
}

mod opt_bytes {
    pub fn serialize<S: serde::Serializer>(v: &Option<&[u8]>, s: S) -> Result<S::Ok, S::Error> {
        match v {
            Some(b) => serde_bytes::serialize(*b, s),
            None => s.serialize_none(),
        }
    }
}

#[derive(Default)]
pub struct Hub {
    teams: Mutex<HashMap<Id, broadcast::Sender<Arc<Event>>>>,
    per_device: Mutex<HashMap<Id, u32>>,
    /// The teams a device enters, for its live connections open meanwhile.
    joins: Mutex<HashMap<Id, broadcast::Sender<Told>>>,
}

impl Hub {
    pub fn publish(&self, team: &Id, event: Event) {
        if let Some(tx) = self
            .teams
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(team)
        {
            let _ = tx.send(Arc::new(event));
        }
    }

    /// A device entered a team: its live connections open now listen to it too.
    pub fn joined(&self, device: &Id, team: Id) {
        self.tell(device, Told::Joined(team));
    }

    /// The request of a device to enter a team was answered (MT-6): told to that device, whatever the answer.
    pub fn answered(&self, device: &Id, team: Id) {
        self.tell(device, Told::Answered(team));
    }

    fn tell(&self, device: &Id, told: Told) {
        if let Some(tx) = self
            .joins
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(device)
        {
            let _ = tx.send(told);
        }
    }

    fn joining(&self, device: Id) -> broadcast::Receiver<Told> {
        self.joins
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .entry(device)
            .or_insert_with(|| broadcast::channel(16).0)
            .subscribe()
    }

    fn subscribe(&self, team: Id) -> broadcast::Receiver<Arc<Event>> {
        self.teams
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .entry(team)
            .or_insert_with(|| broadcast::channel(256).0)
            .subscribe()
    }

    /// Forgets the teams nobody listens to, and the devices no connection waits on.
    pub fn sweep(&self) {
        self.teams
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|_, tx| tx.receiver_count() > 0);
        self.joins
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|_, tx| tx.receiver_count() > 0);
    }

    /// Whether the device has a live connection open now.
    pub fn is_live(&self, device: &Id) -> bool {
        self.per_device
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains_key(device)
    }

    /// How many live connections listen to the team now.
    pub fn listeners(&self, team: &Id) -> usize {
        self.teams
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(team)
            .map_or(0, |tx| tx.receiver_count())
    }

    fn enter(&self, device: Id, max: u32) -> bool {
        let mut map = self.per_device.lock().unwrap_or_else(|e| e.into_inner());
        let n = map.entry(device).or_default();
        if *n >= max {
            return false;
        }
        *n += 1;
        true
    }

    fn leave(&self, device: &Id) {
        let mut map = self.per_device.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(n) = map.get_mut(device) {
            *n -= 1;
            if *n == 0 {
                map.remove(device);
            }
        }
    }
}

pub async fn upgrade(State(app): State<Shared>, signed: Signed, ws: WebSocketUpgrade) -> Response {
    if !app
        .hub
        .enter(signed.device.id, app.limits.max_live_per_device)
    {
        return Problem::new(
            StatusCode::TOO_MANY_REQUESTS,
            "too_many_live",
            "too many live connections for this device",
        )
        .into_response();
    }
    let seat = Seat {
        app: app.clone(),
        device: signed.device.id,
    };
    // Before the 101, so that nothing published from there on is missed. Should the handshake never end, the listener
    // closes the connection once silent (`transport::listen`, `idle_timeout`): the closure below is dropped without
    // having run, and its place and its subscriptions with it. Until then its events wait in bounded channels.
    let ears = match Ears::open(&app, signed.device.id).await {
        Ok(ears) => ears,
        Err(e) => return store_problem(e).into_response(),
    };
    // The client sends nothing but pings and a close: its frames stay small.
    ws.max_message_size(16 << 10)
        .max_frame_size(16 << 10)
        .on_upgrade(move |socket| async move {
            let _seat = seat;
            app.metrics.live_connections.fetch_add(1, Ordering::Relaxed);
            run(&app, socket, signed, ears).await;
            app.metrics.live_connections.fetch_sub(1, Ordering::Relaxed);
        })
        .into_response()
}

/// A device's place among its live connections, given back when the connection ends or never opens.
struct Seat {
    app: Shared,
    device: Id,
}

impl Drop for Seat {
    fn drop(&mut self) {
        self.app.hub.leave(&self.device);
    }
}

async fn close(socket: &mut WebSocket, code: u16, reason: &'static str) {
    let _ = socket
        .send(Message::Close(Some(CloseFrame {
            code,
            reason: reason.into(),
        })))
        .await;
}

/// Whether a device has access to a project (one the server does not know is the team's).
async fn admitted(app: &Shared, team: Id, project: Id, device: Id) -> bool {
    match app.store.access(team, project).await {
        Ok(a) => a.is_none_or(|a| a.admits(&device)),
        Err(_) => false,
    }
}

/// What a team's channel gives a connection: an event, or how many it missed.
type Heard = (Id, Result<Arc<Event>, u64>);

/// The teams a connection listens to: for each, its role there when it began to listen, and the task that forwards
/// the team's events to the connection. A team left stops at once (its task ends); the connection's end stops them all.
struct Listening {
    teams: HashMap<Id, (Role, tokio::task::JoinHandle<()>)>,
    tx: mpsc::Sender<Heard>,
}

impl Listening {
    /// Forwards what `rx`, the team's channel, hears from now on.
    fn listen(&mut self, team: Id, role: Role, mut rx: broadcast::Receiver<Arc<Event>>) {
        if self.teams.contains_key(&team) {
            return;
        }
        let tx = self.tx.clone();
        let task = tokio::spawn(async move {
            loop {
                let heard = match rx.recv().await {
                    Ok(e) => Ok(e),
                    Err(broadcast::error::RecvError::Lagged(n)) => Err(n),
                    Err(broadcast::error::RecvError::Closed) => return,
                };
                if tx.send((team, heard)).await.is_err() {
                    return;
                }
            }
        });
        self.teams.insert(team, (role, task));
    }

    /// Listens to each team the device is a member of. Their channels are taken first, then its teams are read again,
    /// and that reading counts: a team it was taken out of before its channel was taken (its `Revoked` not heard) is
    /// not listened to. One it entered meanwhile comes by `joined`.
    async fn listen_to_all(&mut self, app: &Shared, me: Id) -> Result<(), StoreError> {
        let mut channels: HashMap<Id, _> = app
            .store
            .memberships(me)
            .await?
            .into_iter()
            .map(|m| (m.team, app.hub.subscribe(m.team)))
            .collect();
        for m in app.store.memberships(me).await? {
            if let Some(rx) = channels.remove(&m.team) {
                self.listen(m.team, m.role, rx);
            }
        }
        Ok(())
    }

    fn stop(&mut self, team: &Id) {
        if let Some((_, task)) = self.teams.remove(team) {
            task.abort();
        }
    }
}

impl Drop for Listening {
    fn drop(&mut self) {
        for (_, task) in self.teams.values() {
            task.abort();
        }
    }
}

fn request(team: &Id) -> Frame<'_> {
    Frame {
        stream: "request",
        team,
        project: None,
        entry: None,
        claim: None,
    }
}

/// What a connection hears by: its teams' channels, and the teams it enters while connected. Dropped, it hears nothing
/// more and its tasks stop.
struct Ears {
    listening: Listening,
    heard: mpsc::Receiver<Heard>,
    joined: broadcast::Receiver<Told>,
}

impl Ears {
    async fn open(app: &Shared, me: Id) -> Result<Ears, StoreError> {
        let (tx, heard) = mpsc::channel::<Heard>(256);
        // The teams it enters while connected (an invitation taken signed in), heard before its teams are read: none is
        // missed between the two.
        let joined = app.hub.joining(me);
        let mut listening = Listening {
            teams: HashMap::new(),
            tx,
        };
        listening.listen_to_all(app, me).await?;
        Ok(Ears {
            listening,
            heard,
            joined,
        })
    }
}

async fn run(app: &Shared, mut socket: WebSocket, signed: Signed, ears: Ears) {
    let me = signed.device.id;
    let Ears {
        mut listening,
        mut heard,
        mut joined,
    } = ears;
    let deadline = tokio::time::Instant::from_std(signed.expires);
    loop {
        tokio::select! {
            Some((team, event)) = heard.recv() => {
                let Some(role) = listening.teams.get(&team).map(|(r, _)| *r) else { continue };
                let bytes = match event {
                    Ok(event) => match &*event {
                        // Taken out of the team (or out of the server): it no longer hears it.
                        Event::Revoked(d) if *d == me => {
                            listening.stop(&team);
                            cbor::encode(&Frame { stream: "left", team: &team, project: None, entry: None, claim: None })
                        }
                        Event::Revoked(_) => continue,
                        Event::Request if role != Role::Admin => continue,
                        Event::Request => cbor::encode(&request(&team)),
                        Event::Team(entry) => cbor::encode(&Frame { stream: "team", team: &team, project: None, entry: Some(entry), claim: None }),
                        // A project's frames go to the devices that have access to it alone (TS-6).
                        Event::Project(p, _) | Event::Claim(p, _) if !admitted(app, team, *p, me).await => continue,
                        // The facts of the audit of the stations go to their emitters' devices alone (AU-3).
                        Event::Project(p, _) if !crate::api::reads_as(role, p) => continue,
                        Event::Project(p, entry) => {
                            cbor::encode(&Frame { stream: "project", team: &team, project: Some(p), entry: Some(entry), claim: None })
                        }
                        Event::Claim(p, claim) => {
                            cbor::encode(&Frame { stream: "claim", team: &team, project: Some(p), entry: None, claim: Some(claim) })
                        }
                    },
                    Err(_) => cbor::encode(&Frame { stream: "lagged", team: &team, project: None, entry: None, claim: None }),
                };
                if socket.send(Message::Binary(bytes.into())).await.is_err() {
                    return;
                }
                Metrics::inc(&app.metrics.live_frames);
            }
            told = joined.recv() => match told {
                Ok(Told::Answered(team)) => {
                    let bytes = cbor::encode(&request(&team));
                    if socket.send(Message::Binary(bytes.into())).await.is_err() {
                        return;
                    }
                    Metrics::inc(&app.metrics.live_frames);
                }
                Ok(Told::Joined(team)) => {
                    // Its channel first, then whether it still is a member: a revocation is seen by one or the other.
                    let rx = app.hub.subscribe(team);
                    if let Ok(Some(m)) = app.store.member(team, me).await {
                        if m.revoked_at.is_none() {
                            listening.listen(team, m.role, rx);
                        }
                    }
                }
                Err(broadcast::error::RecvError::Lagged(_)) => {
                    // Missed some: its teams read again.
                    let _ = listening.listen_to_all(app, me).await;
                }
                Err(broadcast::error::RecvError::Closed) => return,
            },
            incoming = socket.recv() => match incoming {
                None | Some(Err(_)) | Some(Ok(Message::Close(_))) => return,
                Some(Ok(_)) => {}
            },
            _ = tokio::time::sleep_until(deadline) => {
                close(&mut socket, CLOSE_SESSION_ENDED, "session ended").await;
                return;
            }
        }
    }
}
