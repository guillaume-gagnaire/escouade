//! The live broadcast by WebSocket (`/v2/live`): one connection per device for the whole server (protocol 2,
//! `docs/TEAM-MULTI.md` §8.1). It listens to each team the device is a member of, and to the teams it enters while
//! connected; each frame says its `team`. A device receives the new entries of its teams' streams (the team's and every
//! project's it has access to) as they are numbered; never a frame of a team it is not a member of, but the answer to
//! its own request to enter one (`request`, MT-6: the team's id alone, which its code gave it). Taken out of a
//! team, it receives `left` for it and hears it no more. The socket closes when the session ends (4001).
//!
//! **Bounded in bytes**, whatever the devices read: a team's events are kept once, in a ring of `Limits::live_ring`
//! bytes counted in the team's share of the memory (`transport/budget.rs`), until each of its connections has taken
//! them. A connection has a place in each ring and no queue of its own: it holds the one frame it is sending. One that
//! falls behind the ring receives `lagged` for the team, and reads again from its last number (`GET …/stream?since=n`):
//! nothing is lost, the streams hold it all. So does one an entry comes to that is too large for a frame
//! (`Limits::live_frame`), or whose team has no room left for it. A connection that takes nothing of a frame is closed
//! (`Limits::write_timeout`): the device connects again, and reads.
//!
//! It is subscribed to its teams **before** the server answers 101 (ESC-897): what is published once it is open is heard,
//! and what came before is in the streams the device reads then.
//! In memory, for one server process.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, MutexGuard};

use axum::body::Bytes;

use axum::extract::ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade};
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Extension;
use serde::Serialize;
use tokio::sync::{broadcast, Notify};

use crate::api::store_problem;
use crate::auth::Signed;
use crate::db::{Claim, Entry, Role, StoreError};
use crate::metrics::Metrics;
use crate::transport::budget::{Budget, Room};
use crate::transport::listen::SendBuffer;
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

/// What the system keeps of the frames a connection has not read: they are small, and the connections many.
const LIVE_SEND_BUFFER: usize = 16 << 10;

/// What an event counts for in its ring besides its frame, and at least.
const EVENT_COST: usize = 1 << 10;

/// What an event is, for the connections to know whom it goes to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum What {
    Team,
    Project(Id),
    Claim(Id),
    Request,
    Revoked(Id),
}

/// An event as the connections hear it: its frame, encoded once for all; None for an entry too large for one.
#[derive(Clone, Debug)]
struct Heard {
    what: What,
    frame: Option<Bytes>,
}

impl Heard {
    fn of(team: &Id, event: Event, max_frame: usize) -> Heard {
        let frame = |stream, project: Option<&Id>, entry: Option<&Entry>, claim: Option<&Claim>| {
            if entry.is_some_and(|e| e.payload.len() > max_frame) {
                return None;
            }
            let frame = cbor::encode(&Frame {
                stream,
                team,
                project: project.map(|p| &p[..]),
                entry,
                claim,
            });
            (frame.len() <= max_frame).then(|| Bytes::from(frame.into_boxed_slice()))
        };
        match &event {
            Event::Team(e) => Heard {
                what: What::Team,
                frame: frame("team", None, Some(e), None),
            },
            Event::Project(p, e) => Heard {
                what: What::Project(*p),
                frame: frame("project", Some(p), Some(e), None),
            },
            Event::Claim(p, c) => Heard {
                what: What::Claim(*p),
                frame: frame("claim", Some(p), None, Some(c)),
            },
            Event::Request => Heard {
                what: What::Request,
                frame: frame("request", None, None, None),
            },
            Event::Revoked(d) => Heard {
                what: What::Revoked(*d),
                frame: frame("left", None, None, None),
            },
        }
    }

    fn cost(&self) -> usize {
        EVENT_COST + self.frame.as_ref().map_or(0, |f| f.len())
    }
}

/// What a connection finds next in a ring: an event, or that it missed some.
#[derive(Debug)]
enum Next {
    Heard(Heard),
    Behind,
}

/// An event kept for the connections that have not taken it.
struct Kept {
    heard: Heard,
    /// How many connections have yet to take it.
    left: usize,
    _room: Room,
}

/// The events of a team some of its connections have not taken yet, numbered from `first`.
#[derive(Default)]
struct Ring {
    events: VecDeque<Kept>,
    first: u64,
    bytes: usize,
    /// Each connection: the number of the next event it takes, and what wakes it.
    places: HashMap<u64, (u64, Arc<Notify>)>,
    next_place: u64,
}

impl Ring {
    fn end(&self) -> u64 {
        self.first + self.events.len() as u64
    }

    fn drop_first(&mut self) {
        if let Some(kept) = self.events.pop_front() {
            self.first += 1;
            self.bytes -= kept.heard.cost();
        }
    }

    /// Keeps an event for the connections, in `max` bytes and the team's share of the budget: the oldest go first. An
    /// event there is no room for at all is skipped, and every connection is behind.
    fn push(&mut self, team: &Id, heard: Heard, max: usize, budget: &Budget) {
        if self.places.is_empty() {
            return;
        }
        let cost = heard.cost();
        while self.bytes + cost > max && !self.events.is_empty() {
            self.drop_first();
        }
        let room = loop {
            match budget.try_take(team, cost) {
                Ok(room) => break Some(room),
                Err(_) if self.events.is_empty() => break None,
                Err(_) => self.drop_first(),
            }
        };
        match room {
            Some(room) => {
                self.bytes += cost;
                self.events.push_back(Kept {
                    heard,
                    left: self.places.len(),
                    _room: room,
                });
            }
            None => self.first += 1,
        }
        for (_, wake) in self.places.values() {
            wake.notify_one();
        }
    }

    /// Takes the events from `from` up to `to` off a connection's hands, and forgets those no one waits for.
    fn taken(&mut self, from: u64, to: u64) {
        let (from, to) = (from.max(self.first), to.max(self.first));
        let range = (from - self.first) as usize..(to - self.first) as usize;
        for kept in self.events.range_mut(range) {
            kept.left -= 1;
        }
        while self.events.front().is_some_and(|k| k.left == 0) {
            self.drop_first();
        }
    }

    /// The next event of a connection. One that is behind goes to the end: it reads the streams again, which hold all
    /// that was published until now.
    fn next(&mut self, place: u64) -> Option<Next> {
        let end = self.end();
        let at = self.places.get(&place)?.0;
        if at == end {
            return None;
        }
        let (next, to) = match at.checked_sub(self.first) {
            None => (Next::Behind, end),
            Some(i) => (Next::Heard(self.events[i as usize].heard.clone()), at + 1),
        };
        if let Some(p) = self.places.get_mut(&place) {
            p.0 = to;
        }
        self.taken(at, to);
        Some(next)
    }
}

type Channel = Arc<Mutex<Ring>>;

fn locked(channel: &Channel) -> MutexGuard<'_, Ring> {
    channel.lock().unwrap_or_else(|e| e.into_inner())
}

/// A connection's place in a team's ring, given back when it drops.
struct Place {
    channel: Channel,
    id: u64,
}

impl Place {
    fn next(&self) -> Option<Next> {
        locked(&self.channel).next(self.id)
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let mut ring = locked(&self.channel);
        if let Some((at, _)) = ring.places.remove(&self.id) {
            let end = ring.end();
            ring.taken(at, end);
        }
    }
}

pub struct Hub {
    teams: Mutex<HashMap<Id, Channel>>,
    per_device: Mutex<HashMap<Id, u32>>,
    /// The teams a device enters, for its live connections open meanwhile.
    joins: Mutex<HashMap<Id, broadcast::Sender<Told>>>,
    budget: Arc<Budget>,
    max_ring: usize,
    max_frame: usize,
}

impl Hub {
    pub fn new(budget: Arc<Budget>, max_ring: usize, max_frame: usize) -> Hub {
        Hub {
            teams: Mutex::default(),
            per_device: Mutex::default(),
            joins: Mutex::default(),
            budget,
            max_ring,
            max_frame,
        }
    }

    fn channel(&self, team: &Id) -> Option<Channel> {
        self.teams
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(team)
            .cloned()
    }

    pub fn publish(&self, team: &Id, event: Event) {
        let Some(channel) = self.channel(team) else {
            return;
        };
        if locked(&channel).places.is_empty() {
            return;
        }
        let heard = Heard::of(team, event, self.max_frame);
        locked(&channel).push(team, heard, self.max_ring, &self.budget);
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

    /// A place in the team's ring, which `wake` tells of each new event. Taken with the map held, so that a sweep does
    /// not forget the ring meanwhile.
    fn subscribe(&self, team: Id, wake: &Arc<Notify>) -> Place {
        let mut teams = self.teams.lock().unwrap_or_else(|e| e.into_inner());
        let channel = teams.entry(team).or_default().clone();
        let mut ring = locked(&channel);
        let id = ring.next_place;
        ring.next_place += 1;
        let end = ring.end();
        ring.places.insert(id, (end, wake.clone()));
        drop(ring);
        Place { channel, id }
    }

    /// Forgets the teams nobody listens to, and the devices no connection waits on.
    pub fn sweep(&self) {
        self.teams
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|_, channel| !locked(channel).places.is_empty());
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
        self.channel(team).map_or(0, |c| locked(&c).places.len())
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

pub async fn upgrade(
    State(app): State<Shared>,
    signed: Signed,
    buffer: Option<Extension<SendBuffer>>,
    ws: WebSocketUpgrade,
) -> Response {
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
    // having run, and its place and its subscriptions with it. Until then its events wait in the bounded rings.
    let ears = match Ears::open(&app, signed.device.id).await {
        Ok(ears) => ears,
        Err(e) => return store_problem(e).into_response(),
    };
    if let Some(Extension(buffer)) = buffer {
        buffer.set(LIVE_SEND_BUFFER);
    }
    // The client sends nothing but pings and a close: its frames stay small.
    ws.read_buffer_size(16 << 10)
        .max_message_size(16 << 10)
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

/// The teams a connection listens to: for each, its role there when it began to listen, and its place in the team's
/// ring.
struct Listening {
    teams: HashMap<Id, (Role, Place)>,
    wake: Arc<Notify>,
    /// The teams in the order they are heard, one event each in turn.
    turns: VecDeque<Id>,
}

impl Listening {
    fn listen(&mut self, team: Id, role: Role, place: Place) {
        if self.teams.contains_key(&team) {
            return;
        }
        self.teams.insert(team, (role, place));
        self.turns.push_back(team);
        // What was published since its place was taken.
        self.wake.notify_one();
    }

    /// Listens to each team the device is a member of. Their places are taken first, then its teams are read again, and
    /// that reading counts: a team it was taken out of before its place was taken (its `Revoked` not heard) is not
    /// listened to. One it entered meanwhile comes by `joined`.
    async fn listen_to_all(&mut self, app: &Shared, me: Id) -> Result<(), StoreError> {
        let mut places: HashMap<Id, _> = app
            .store
            .memberships(me)
            .await?
            .into_iter()
            .map(|m| (m.team, app.hub.subscribe(m.team, &self.wake)))
            .collect();
        for m in app.store.memberships(me).await? {
            if let Some(place) = places.remove(&m.team) {
                self.listen(m.team, m.role, place);
            }
        }
        Ok(())
    }

    fn stop(&mut self, team: &Id) {
        self.teams.remove(team);
        self.turns.retain(|t| t != team);
    }

    fn pop(&mut self) -> Option<(Id, Role, Next)> {
        for _ in 0..self.turns.len() {
            self.turns.rotate_left(1);
            let team = *self.turns.back()?;
            if let Some((role, place)) = self.teams.get(&team) {
                if let Some(next) = place.next() {
                    return Some((team, *role, next));
                }
            }
        }
        None
    }

    /// The next event of one of its teams. Given up while it waits, it takes nothing.
    async fn next(&mut self) -> (Id, Role, Next) {
        loop {
            if let Some(next) = self.pop() {
                return next;
            }
            let wake = self.wake.clone();
            wake.notified().await;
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

fn lagged(team: &Id) -> Frame<'_> {
    Frame {
        stream: "lagged",
        ..request(team)
    }
}

/// What a connection hears by: its places in its teams' rings, and the teams it enters while connected. Dropped, it
/// hears nothing more and gives its places back.
struct Ears {
    listening: Listening,
    joined: broadcast::Receiver<Told>,
}

impl Ears {
    async fn open(app: &Shared, me: Id) -> Result<Ears, StoreError> {
        // The teams it enters while connected (an invitation taken signed in), heard before its teams are read: none is
        // missed between the two.
        let joined = app.hub.joining(me);
        let mut listening = Listening {
            teams: HashMap::new(),
            wake: Arc::default(),
            turns: VecDeque::new(),
        };
        listening.listen_to_all(app, me).await?;
        Ok(Ears { listening, joined })
    }
}

/// The frame an event is for this device, if it goes to it, with its room in the team's share while it is sent.
async fn frame_for(
    app: &Shared,
    me: Id,
    team: Id,
    role: Role,
    next: Next,
) -> Option<(Bytes, Option<Room>)> {
    let behind = || {
        Metrics::inc(&app.metrics.live_lagged);
        Some((cbor::encode(&lagged(&team)).into(), None))
    };
    let heard = match next {
        Next::Heard(heard) => heard,
        Next::Behind => return behind(),
    };
    let goes = match heard.what {
        What::Team => true,
        What::Request => role == Role::Admin,
        What::Revoked(d) => d == me,
        // A project's frames go to the devices that have access to it alone (TS-6), and the facts of the audit of the
        // stations to their emitters' devices (AU-3).
        What::Claim(p) => admitted(app, team, p, me).await,
        What::Project(p) => crate::api::reads_as(role, &p) && admitted(app, team, p, me).await,
    };
    if !goes {
        return None;
    }
    // Its frame, and the copy the connection writes of it.
    let sent = heard
        .frame
        .and_then(|f| Some((app.budget.try_take(&team, 2 * f.len()).ok()?, f)));
    match sent {
        Some((room, frame)) => Some((frame, Some(room))),
        None => behind(),
    }
}

/// Whether the device is a member of the team now. What the base does not say changes nothing.
async fn still_member(app: &Shared, team: Id, me: Id) -> bool {
    match app.store.member(team, me).await {
        Ok(m) => m.is_some_and(|m| m.revoked_at.is_none()),
        Err(_) => true,
    }
}

async fn run(app: &Shared, mut socket: WebSocket, signed: Signed, ears: Ears) {
    let me = signed.device.id;
    let Ears {
        mut listening,
        mut joined,
    } = ears;
    let deadline = tokio::time::Instant::from_std(signed.expires);
    loop {
        tokio::select! {
            (team, role, next) = listening.next() => {
                let missed = matches!(next, Next::Behind);
                // Taken out of the team (or out of the server): it no longer hears it. The word may be among what a
                // connection behind has missed.
                let out = matches!(&next, Next::Heard(h) if h.what == What::Revoked(me))
                    || (missed && !still_member(app, team, me).await);
                let sent = if out {
                    listening.stop(&team);
                    Some((cbor::encode(&Frame { stream: "left", ..request(&team) }).into(), None))
                } else {
                    frame_for(app, me, team, role, next).await
                };
                let Some((bytes, _room)) = sent else { continue };
                if socket.send(Message::Binary(bytes)).await.is_err() {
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
                    // Its place first, then whether it still is a member: a revocation is seen by one or the other.
                    let place = app.hub.subscribe(team, &listening.wake);
                    if let Ok(Some(m)) = app.store.member(team, me).await {
                        if m.revoked_at.is_none() {
                            listening.listen(team, m.role, place);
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
