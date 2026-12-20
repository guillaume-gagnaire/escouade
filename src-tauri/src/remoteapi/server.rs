//! The WebSocket of the remote API (`docs/REMOTE.md`, « La fondation commune », points 2 to 6; « La fondation 2b »).
//!
//! - **Off unless asked**: a build of development of the desktop app serves it when `ESCOUADE_REMOTE_API` gives a
//!   port (never a release: a variable opens nothing there), a process without a window when it asks
//!   (`Headless::serve_remote`); never while the policies of the device forbid it (`servers.remoteApi`), checked at
//!   the start and at each connection.
//! - **On the loopback alone**: it listens on 127.0.0.1, and is reached through a tunnel (a proxy in https, WireGuard: the server
//!   mode's). No TLS here.
//! - **Before the WebSocket opens**: the path, a `Host` of the loopback (DNS rebinding), and no `Origin` but the one of
//!   Escouade's own window (a web page of the machine is refused). Bounded ([`Limits`]): the handshakes under way (all
//!   taken, the oldest is let go for the newest: connections that say nothing never hold the door, ESC-654; the TLS
//!   handshakes of its own socket the same, in all and by source, SR8G-03), and the
//!   failed ones of a minute, counted by source (its address, the tunnel's peer, the client a declared proxy forwards):
//!   past them, the pairing codes of that source are refused unread for the rest of the minute; past the wrong codes of
//!   a minute from elsewhere in all, those from elsewhere, never those of this machine; a right token always passes
//!   (SR1-04, ESC-654, ESC-631). Through Tailscale, no `Origin` of a `localhost`: the phone app's own alone (SR1-09).
//!   A `Host` or an `Origin` given twice, or an absolute URI whose authority is not the `Host`, is refused (400): a
//!   proxy and the server never read two names (ESC-688).
//! - **The handshake**: the first message gives the device's token (compared in constant time, `devices`), the
//!   protocols the client speaks, which must meet the server's (`proto::verdict`, ESC-834: a client of before them, its
//!   version the server's), read once its token and its way passed, and the session it had before a cut
//!   (`sessions`). Bounded: the connections of a device, and in all.
//! - **Then** the calls, each on the lane of its command (`windowthread::lane_of`, as the IPC: a terminal's
//!   keystrokes keep their order), as the client of this connection (`remoteapi::Client`), so many at once at most;
//!   their raw bodies before them in binary frames; a call under way or waiting on its lane let go when its connection
//!   ends (closed, its device revoked: ESC-654); the channels and the events pushed on the same connection,
//!   through a bounded queue (`outbox`): a client that reads too slowly gets a re-read of the state and resumes its
//!   terminals; one that reads nothing is closed. A message past `proto::MAX_MESSAGE` closes it.
//! - **The log** (`app.log`) says each connection, its device's name, each refusal and why: never a token, a session
//!   id, a path of the disk, an argument nor what a terminal printed.

use super::devices::Devices;
use super::outbox::{Bounds, Lane, Outbox};
use super::page::Page;
use super::proto::{self, Frame, ToClient, ToServer};
use super::sessions::Sessions;
use super::{codes, Call, Channels, Client, Failure, Outcome, RawBody, Reply, Services};
use crate::termlog::{Replay, Sink};
use crate::windowthread::{lane_of, Lanes, Running};
use anyhow::{Context, Result};
use futures_util::{FutureExt, SinkExt, StreamExt};
use parking_lot::Mutex;
use std::collections::{HashMap, VecDeque};
use std::net::{Ipv4Addr, SocketAddr};
use std::panic::AssertUnwindSafe;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};
use tauri::ipc::InvokeResponseBody;
use tokio::net::TcpListener;
use tokio::sync::Notify;
use tokio_tungstenite::tungstenite::handshake::server::{ErrorResponse, Request, Response};
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;
use tokio_tungstenite::tungstenite::protocol::{CloseFrame, WebSocketConfig};
use tokio_tungstenite::tungstenite::Message;

/// The variable that turns the API on in a build of development of the desktop app: the port to listen on (0: any
/// free one). Read in a build of development alone ([`port_asked`]).
pub const PORT_VAR: &str = "ESCOUADE_REMOTE_API";
/// In a debug build only, a device token the tests give (fondation 2b's e2e): a device « test » kept in memory.
pub const TEST_TOKEN_VAR: &str = "ESCOUADE_REMOTE_API_TOKEN";

/// How often the devices' file is looked at, for a device another process revoked (`escouade-server devices`).
const DEVICES_EVERY: Duration = Duration::from_secs(2);
/// The TLS handshakes under way at once on its own socket (EX-0): past them, the oldest is let go for the newest, never
/// the newest refused (SR8G-03, `escouade_gate::turns`).
const TLS_HANDSHAKES: usize = 64;
/// Of them, those of one source (an address, a network of /64; a proxy declared is bounded by the first alone): past
/// them, that source's oldest is let go, never another's.
const TLS_HANDSHAKES_PER_SOURCE: usize = 8;
/// The time a TLS handshake has: a client that speaks ends it in a round trip or two.
const TLS_WAIT: Duration = Duration::from_secs(5);

/// The largest answer a phone is sent (ESC-99): a part of a request's file (`inbox_file`, 4 MB in base64) passes, a
/// conversation read whole does not (`conversation_page` reads it by pages).
pub const PHONE_ANSWER: usize = 8 << 20;

/// The port `ESCOUADE_REMOTE_API` gives, in a build of development; never in a release (a variable opens nothing
/// there, as SEC-13 of the audit asks of the policies).
pub fn port_asked() -> Option<u16> {
    if !cfg!(debug_assertions) {
        return None;
    }
    std::env::var(PORT_VAR).ok()?.trim().parse().ok()
}

/// The bounds of the API (`docs/REMOTE.md`, « La fondation 2b »).
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// The send queue of a connection.
    pub queue: Bounds,
    /// The connections of one device at once.
    pub per_device: usize,
    /// The connections in all at once (and `reserve` more, for a device's first).
    pub total: usize,
    /// The connections whose handshake is under way at once: past them, the oldest is let go.
    pub pending: usize,
    /// The failed handshakes of one source (its address, the tunnel's peer) in a minute, past which its pairing codes
    /// are refused unread for the rest of it. Only a failure that guesses a secret counts (a wrong code, proof or token,
    /// a key that is none): a refusal of `Origin`, of `Host`, of form or of method is said in the log and counts for
    /// nothing (BC9-04).
    pub failures_per_minute: usize,
    /// The calls of one connection waiting for their answer at once.
    pub in_flight: usize,
    /// The raw bodies of one connection waiting for their call at once, and their bytes.
    pub bodies: usize,
    pub body_bytes: usize,
    /// The wrong pairing codes of a minute, from all sources of a reach (this machine, or elsewhere), past which any code
    /// of that reach is refused unread for the rest of it.
    pub pairing_per_minute: usize,
    /// The places beyond `total` kept for the first connection of a device: one that is not connected always gets in,
    /// to revoke the device that took the others.
    pub reserve: usize,
    /// How long the challenge of a browser's device waits for its signature (BC-2): past it, refused.
    pub challenge: Duration,
    /// The send buffer (`SO_SNDBUF`) asked of the kernel for each connection accepted, for the tests alone (ESC-830):
    /// the muted client's test behind big buffers fills them in a few seconds whatever the machine's default.
    #[cfg(test)]
    pub send_buffer: Option<usize>,
}

/// The sources whose failures are kept at most: past them, those whose last failure is the oldest are forgotten.
const MAX_SOURCES: usize = 4096;

impl Default for Limits {
    fn default() -> Self {
        Self {
            queue: Bounds::default(),
            per_device: 4,
            total: 16,
            pending: 8,
            failures_per_minute: 20,
            pairing_per_minute: 120,
            reserve: 4,
            in_flight: 256,
            bodies: 8,
            body_bytes: proto::MAX_BODY + (8 << 20),
            challenge: super::proof::CHALLENGE_LIFE,
            #[cfg(test)]
            send_buffer: None,
        }
    }
}

/// A connection that passed the handshake.
struct Conn {
    client: Client,
    device: String,
    /// What its device may call (ESC-570): checked in `dispatch` before the command's class.
    scope: super::Scope,
    session: String,
    sessions: Arc<Sessions>,
    outbox: Outbox,
    lanes: Arc<Lanes>,
    in_flight: AtomicUsize,
    limit: usize,
    /// Told to end: its device revoked, the server stopped.
    kicked: Notify,
    /// True once it ended: its calls under way are let go, those waiting on a lane never run (ESC-654).
    ended: tokio::sync::watch::Sender<bool>,
}

impl Conn {
    fn push(&self, message: Message, lane: Lane) {
        self.outbox.push(message, lane);
    }

    fn send(&self, message: &ToClient) {
        match serde_json::to_string(message) {
            Ok(text) => self.push(Message::text(text), Lane::Control),
            Err(e) => log::warn!("remote API: a message not written: {e}"),
        }
    }

    fn answer(&self, id: u64, out: Outcome) {
        self.in_flight.fetch_sub(1, Ordering::AcqRel);
        // A phone reads through its tunnel what it shows (ESC-99): an answer past `PHONE_ANSWER` is refused rather than
        // queued, where it would fill its queue past its hard bound, close it, and be asked again at the next try.
        let size = match &out {
            Ok(InvokeResponseBody::Json(json)) => json.len(),
            Ok(InvokeResponseBody::Raw(bytes)) => bytes.len(),
            Err(_) => 0,
        };
        if self.scope == super::Scope::Phone && size > PHONE_ANSWER {
            log::warn!(
                "remote API: an answer of {size} bytes not sent to the phone « {} » (past {PHONE_ANSWER})",
                self.device
            );
            return self.send(&ToClient::Reply {
                id,
                ok: None,
                error: Some(serde_json::Value::String(format!(
                    "an answer of {size} bytes, past the {PHONE_ANSWER} a phone reads"
                ))),
                code: Some(codes::TOO_LARGE.to_string()),
            });
        }
        match out {
            Ok(InvokeResponseBody::Json(json)) => {
                self.push(Message::text(proto::reply_ok(id, &json)), Lane::Control)
            }
            Ok(InvokeResponseBody::Raw(bytes)) => {
                for frame in proto::reply_frames(id, &bytes) {
                    self.push(Message::binary(frame), Lane::Control);
                }
            }
            Err(Failure::Command(error)) => self.send(&ToClient::Reply {
                id,
                ok: None,
                error: Some(error),
                code: None,
            }),
            Err(Failure::Refused { code, message }) => self.send(&ToClient::Reply {
                id,
                ok: None,
                error: Some(serde_json::Value::String(message)),
                code: Some(code.to_string()),
            }),
        }
    }
}

/// The channels of a connection: what they are sent goes to its client, tagged with their id.
struct ConnChannels(Arc<Conn>);

impl Channels for ConnChannels {
    fn open(&self, id: u32) -> Box<dyn Fn(InvokeResponseBody) -> tauri::Result<()> + Send + Sync> {
        let conn = Arc::downgrade(&self.0);
        Box::new(move |body| {
            // A client gone: what its channels are sent goes nowhere (its terminals run on).
            let Some(conn) = conn.upgrade() else {
                return Ok(());
            };
            match body {
                // The events of the state (`subscribe`).
                InvokeResponseBody::Json(json) => {
                    conn.push(Message::text(proto::channel_json(id, &json)), Lane::State)
                }
                InvokeResponseBody::Raw(bytes) => conn.push(
                    Message::binary(proto::frame(Frame::Channel, u64::from(id), &bytes)),
                    Lane::Control,
                ),
            }
            Ok(())
        })
    }

    fn term(&self, id: u32) -> Box<dyn Sink> {
        Box::new(TermSink::new(&self.0, id, false))
    }
}

/// The channel of a terminal of a client: its output numbered (`Frame::Term`), its replays and marks, kept in the
/// session for the client to resume it after a cut.
struct TermSink {
    conn: Weak<Conn>,
    channel: u32,
    /// The replay of a resume under way: never dropped (it is what makes up for a drop).
    replaying: AtomicBool,
}

impl TermSink {
    fn new(conn: &Arc<Conn>, channel: u32, replaying: bool) -> Self {
        Self {
            conn: Arc::downgrade(conn),
            channel,
            replaying: AtomicBool::new(replaying),
        }
    }

    fn json(&self, message: &ToClient) {
        if let Some(conn) = self.conn.upgrade() {
            conn.send(message);
        }
    }
}

impl Sink for TermSink {
    fn send(&self, end: u64, data: &[u8]) {
        let Some(conn) = self.conn.upgrade() else {
            return;
        };
        let lane = if self.replaying.load(Ordering::Acquire) {
            Lane::Control
        } else {
            Lane::Term(self.channel)
        };
        conn.push(
            Message::binary(proto::term_frame(self.channel, end, data)),
            lane,
        );
    }

    fn replay(&self, data: &[u8]) {
        if let Some(conn) = self.conn.upgrade() {
            conn.push(
                Message::binary(proto::frame(Frame::Channel, u64::from(self.channel), data)),
                Lane::Control,
            );
        }
    }

    fn mark(&self, end: u64) {
        self.json(&ToClient::Mark {
            channel: self.channel,
            end,
        });
    }

    fn lost(&self, bytes: u64) {
        self.json(&ToClient::Lost {
            channel: self.channel,
            bytes,
        });
    }

    fn resumed(&self, ended: bool) {
        self.replaying.store(false, Ordering::Release);
        self.json(&ToClient::Resumed {
            channel: self.channel,
            ended,
            gone: false,
        });
    }

    fn bound(&self, replay: Arc<dyn Replay>) {
        if let Some(conn) = self.conn.upgrade() {
            conn.sessions.bind(&conn.session, self.channel, replay);
        }
    }
}

/// What the server counts, for the tests and the log.
#[derive(Debug, Default)]
pub struct Counts {
    /// The most bytes that waited in a connection's queue at once.
    pub peak_queued: AtomicUsize,
    /// The connections closed because they read too slowly.
    pub closed_slow: AtomicU64,
    /// The handshakes let go for newer ones, all places of a handshake taken (ESC-654), the TLS ones of its own socket
    /// with them (SR8G-03).
    pub turned_away: AtomicU64,
}

/// The remote API, served.
pub struct RemoteApi {
    services: Arc<Services>,
    devices: Devices,
    sessions: Arc<Sessions>,
    limits: Limits,
    addr: SocketAddr,
    next: AtomicU64,
    /// The number of the next handshake (apart from the clients' numbers, which the clients are told).
    handshakes: AtomicU64,
    live: Mutex<HashMap<u64, Arc<Conn>>>,
    /// The handshakes under way, oldest first: each its number and what lets it go.
    pending: Mutex<VecDeque<(u64, Arc<Notify>)>>,
    /// The failed handshakes of the last minute that guessed a secret, by source.
    failures: Mutex<HashMap<String, VecDeque<Instant>>>,
    /// The wrong pairing codes of the last minute, from all sources elsewhere than this machine.
    wrong_codes: Mutex<VecDeque<Instant>>,
    /// The wrong pairing codes of the last minute, from this machine (the loopback).
    wrong_codes_here: Mutex<VecDeque<Instant>>,
    /// The proxies whose `X-Forwarded-For` is read (`escouade-server --trust-proxy`, SR1-04).
    proxies: Mutex<Arc<Vec<std::net::IpAddr>>>,
    counts: Counts,
    stopped: Notify,
    /// The names taken in a `Host` besides the loopback's (`escouade-server --allow-host`: a TLS proxy's).
    hosts: Mutex<Arc<Vec<String>>>,
    /// The page of the browser's client, when it is served (`escouade-server --browser`, BC-1): none by default.
    page: Mutex<Option<Arc<Page>>>,
    /// How it is served (EX-0): what `/.well-known/escouade` says, the certificate a rotation renews.
    tls: Mutex<Served>,
    /// How a new server is claimed (EX-2): its id, the owner's key, the claim key, the claim code; none in the app.
    claim: Mutex<Option<Arc<super::claim::ClaimConfig>>>,
    /// Held while a claim adds its device: two claims at once never both find the server free.
    claiming: Mutex<()>,
}

/// How the API is served (EX-0, `docs/TEAM-MULTI.md` § 4.5): `/.well-known/escouade`'s `tls` and `rotations`.
#[derive(Default, Clone)]
pub struct Served {
    /// `own`, `public` (a certificate given, behind a proxy), None in http on the loopback.
    pub mode: Option<escouade_cert::TlsMode>,
    /// Its own certificate, which `rotateCertificate` renews.
    pub own: Option<Arc<escouade_cert::own::OwnCert>>,
    /// The data folder, where the chain of its rotations is kept.
    pub data: Option<std::path::PathBuf>,
}

/// Where the API listens: a port of 127.0.0.1 (0: a free one), or a socket bound already (the window's, which is told
/// its address before the core starts).
pub enum Listen {
    Port(u16),
    Bound(std::net::TcpListener),
    /// A socket bound already, served in TLS (EX-0): its own certificate, or one given (`escouade-server --listen`
    /// elsewhere than the loopback, not behind a proxy).
    Tls(std::net::TcpListener, Arc<rustls::ServerConfig>),
    /// A Unix socket bound already (`escouade-server --socket`, ESC-706): its folder checked, its lock held
    /// (`server::socket`). Its connections come from this machine, as the loopback's.
    #[cfg(unix)]
    Unix(std::os::unix::net::UnixListener),
    /// No socket of its own: it serves the connections it is handed (`serve_stream`), the phone's tunnel's
    /// (ESC-567: on the desktop, the API is served in the tunnel alone).
    Nothing,
}

/// What the API accepts its connections on.
enum Listener {
    /// Its connections in TLS when an acceptor is given (EX-0).
    Tcp(TcpListener, Option<tokio_rustls::TlsAcceptor>),
    #[cfg(unix)]
    Unix(tokio::net::UnixListener),
}

/// Where a connection comes from (ESC-567), which says the `Host` and the `Origin` it may give.
#[derive(Clone)]
pub enum Via {
    /// A port of the loopback: the window, another machine's client through a tunnel or a proxy.
    Loopback,
    /// The phone's WireGuard tunnel, from one of its peers.
    Tunnel(Arc<dyn TunnelPeer>),
    /// The machine's Tailscale address, from a machine of the tailnet: the names it is reached by.
    Tailscale(Arc<Vec<String>>),
}

/// A peer of the phone's tunnel, as the API sees it (`phone`).
pub trait TunnelPeer: Send + Sync {
    /// The names a `Host` may give through it: the tunnel's address.
    fn hosts(&self) -> Vec<String>;
    /// The device it belongs to, once paired: the only token taken through it.
    fn device(&self) -> Option<String>;
    /// A device paired through it: it belongs to it from now on.
    fn paired(&self, device: &str);
    /// As the log says it.
    fn label(&self) -> String;
}

impl Via {
    fn hosts(&self) -> Vec<String> {
        match self {
            Via::Loopback => Vec::new(),
            Via::Tunnel(peer) => peer.hosts(),
            Via::Tailscale(names) => names.to_vec(),
        }
    }
}

impl RemoteApi {
    /// The API served on 127.0.0.1:`port` (0: a free port, `addr` says which), for the core of `services`; refused
    /// when the policies of the device forbid it. On a runtime of Tokio.
    pub async fn start(services: Arc<Services>, port: u16) -> Result<Arc<Self>> {
        Self::start_with(services, Listen::Port(port), Limits::default()).await
    }

    /// The same, where `listen` says, within `limits`.
    pub async fn start_with(
        services: Arc<Services>,
        listen: Listen,
        limits: Limits,
    ) -> Result<Arc<Self>> {
        let core = services.core().clone();
        core.locks.read().check_remote_api()?;
        #[cfg(debug_assertions)]
        let devices = match std::env::var(TEST_TOKEN_VAR) {
            Ok(token) if !token.is_empty() => Devices::of_test("test", token, core.secrets.clone()),
            _ => Devices::load(&core.data, core.secrets.clone()),
        };
        #[cfg(not(debug_assertions))]
        let devices = Devices::load(&core.data, core.secrets.clone());
        let listener = match listen {
            Listen::Port(port) => Some(Listener::Tcp(
                TcpListener::bind((Ipv4Addr::LOCALHOST, port))
                    .await
                    .with_context(|| format!("remote API: port {port}"))?,
                None,
            )),
            Listen::Bound(socket) => {
                socket.set_nonblocking(true)?;
                Some(Listener::Tcp(TcpListener::from_std(socket)?, None))
            }
            Listen::Tls(socket, config) => {
                socket.set_nonblocking(true)?;
                Some(Listener::Tcp(
                    TcpListener::from_std(socket)?,
                    Some(tokio_rustls::TlsAcceptor::from(config)),
                ))
            }
            #[cfg(unix)]
            Listen::Unix(socket) => {
                socket.set_nonblocking(true)?;
                Some(Listener::Unix(tokio::net::UnixListener::from_std(socket)?))
            }
            Listen::Nothing => None,
        };
        let addr = match &listener {
            Some(Listener::Tcp(l, _)) => l.local_addr()?,
            _ => SocketAddr::from((Ipv4Addr::LOCALHOST, 0)),
        };
        let in_tls = matches!(&listener, Some(Listener::Tcp(_, Some(_))));
        let on_socket: Option<String> = match &listener {
            #[cfg(unix)]
            Some(Listener::Unix(l)) => l
                .local_addr()
                .ok()
                .and_then(|a| a.as_pathname().map(|p| p.display().to_string())),
            _ => None,
        };
        let api = Arc::new(Self {
            services,
            devices,
            sessions: Arc::new(Sessions::default()),
            limits,
            addr,
            next: AtomicU64::new(1),
            handshakes: AtomicU64::new(1),
            live: Mutex::new(HashMap::new()),
            pending: Mutex::new(VecDeque::new()),
            failures: Mutex::new(HashMap::new()),
            wrong_codes: Mutex::new(VecDeque::new()),
            wrong_codes_here: Mutex::new(VecDeque::new()),
            proxies: Mutex::new(Arc::new(Vec::new())),
            counts: Counts::default(),
            stopped: Notify::new(),
            hosts: Mutex::new(Arc::new(Vec::new())),
            page: Mutex::new(None),
            tls: Mutex::new(Served::default()),
            claim: Mutex::new(None),
            claiming: Mutex::new(()),
        });
        match (&listener, on_socket) {
            (Some(_), Some(path)) => log::info!("remote API: listening on the socket {path}"),
            (Some(_), None) if in_tls => log::info!("remote API: listening on {addr}, in TLS"),
            (Some(_), None) => log::info!("remote API: listening on {addr}"),
            (None, _) => log::info!("remote API: served in the phone's tunnel alone"),
        }
        let me = api.clone();
        tokio::spawn(async move { me.accept(listener).await });
        Ok(api)
    }

    /// How it is served, from now on (EX-0): what `/.well-known/escouade` says, and the certificate `rotateCertificate`
    /// renews.
    pub fn set_tls(&self, served: Served) {
        set_served_fingerprint(
            served.data.as_deref(),
            served.own.as_ref().map(|o| o.fingerprint()),
        );
        *self.tls.lock() = served;
    }

    /// How a new server is claimed, from now on (EX-2): none, the claim message is refused (`way`).
    pub fn set_claim(&self, claim: Option<super::claim::ClaimConfig>) {
        let owner = claim.as_ref().and_then(|c| c.owner).map(|k| k.line());
        self.devices.inscribed(owner);
        // A server taken already: its setup key is of no use, not even kept in memory (ESC-977).
        if let Some(c) = &claim {
            if !self.claimable() {
                *c.setup.lock() = None;
            }
        }
        *self.claim.lock() = claim.map(Arc::new);
    }

    /// It waits for its setup key (ESC-977): never taken, and a setup key is posed. `/.well-known/escouade` says
    /// `setup`.
    pub fn waits_for_setup(&self) -> bool {
        let claim = self.claim.lock().clone();
        claim.is_some_and(|c| c.setup.lock().is_some()) && self.claimable()
    }

    /// The line of the log of a server that waits for its owner (EX-2): its claim code with the short fingerprint of
    /// its own certificate, or the owner's key it waits for.
    pub fn claim_line(&self) -> String {
        let claim = self.claim.lock().clone();
        let code = claim
            .as_ref()
            .and_then(|c| c.code.as_ref())
            .map(|g| g.lock().code().to_string());
        let fingerprint = {
            let served = self.tls.lock();
            match served.mode {
                Some(escouade_cert::TlsMode::Own) => served.own.as_ref().map(|o| o.fingerprint()),
                _ => None,
            }
        };
        super::claim::log_line(code.as_deref(), fingerprint.as_ref())
    }

    /// The server waits for its owner (`/.well-known/escouade`'s `claimable`): it was never taken. Once taken, it never
    /// waits again, its last device revoked, unless another owner's key was inscribed since (its recovery).
    pub fn claimable(&self) -> bool {
        self.devices.refresh();
        self.devices.untaken()
    }

    /// `/.well-known/escouade` (EX-0, § 4.2, § 4.5): its kind, its protocols, how it is served and the chain of its
    /// signed rotations. Neither its devices nor its version; never a key.
    pub fn well_known(&self) -> escouade_cert::WellKnown {
        let served = self.tls.lock().clone();
        let protocols = self.services.core().host.protocols();
        let claim = self.claim.lock().clone();
        let claimable = claim.is_some() && self.claimable();
        escouade_cert::WellKnown {
            escouade: "run".into(),
            protocol: Some(protocols.protocol),
            min_protocol: Some(protocols.min_client),
            claimable: claim.as_ref().map(|_| claimable),
            owner: claim
                .as_ref()
                .filter(|_| claimable)
                .and_then(|c| c.owner)
                .map(|k| k.line()),
            // The setup key waits (ESC-977): said, never shown.
            features: claim
                .as_ref()
                .filter(|c| claimable && c.setup.lock().is_some())
                .map(|_| vec![escouade_cert::setup::FEATURE.to_string()])
                .unwrap_or_default(),
            tls: served.mode,
            rotations: served
                .data
                .as_deref()
                .map(escouade_cert::own::chain)
                .unwrap_or_default(),
        }
    }

    /// The names it takes in a `Host` besides the loopback's, from now on (lower case): the name a TLS proxy in front of
    /// it serves it under (`escouade-server --allow-host`). Any other name is still refused (DNS rebinding).
    pub fn allow_hosts(&self, hosts: Vec<String>) {
        *self.hosts.lock() = Arc::new(hosts.into_iter().map(|h| h.to_ascii_lowercase()).collect());
    }

    /// The proxies in front of it, from now on (`escouade-server --trust-proxy`, SR1-04): a connection of one of them
    /// that says whom it forwards (`X-Forwarded-For`, its last address) counts its failures as that client's, elsewhere
    /// than this machine; one of them that says none, as its own address's. Of any other address, the header is never
    /// read: a client cannot choose where its failures go.
    pub fn trust_proxies(&self, proxies: Vec<std::net::IpAddr>) {
        *self.proxies.lock() = Arc::new(proxies);
    }

    /// The page of the browser's client served on its port from now on, or none (BC-1, `escouade-server --browser`):
    /// `GET /` and `GET /assets/<name>` on its own socket (never through the phone's tunnel nor Tailscale), and the
    /// `Origin` of that page taken (`http://<Host>` of the loopback, `https://<name>` of `--allow-host`).
    pub fn serve_page(&self, page: Option<Arc<Page>>) {
        *self.page.lock() = page;
    }

    /// Where it listens: 127.0.0.1 and its port.
    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    /// The devices that may connect.
    pub fn devices(&self) -> &Devices {
        &self.devices
    }

    /// How many clients are connected.
    pub fn clients(&self) -> usize {
        self.live.lock().len()
    }

    /// The bytes waiting in the queues of the clients connected (the tests' muted client is fed by its writer's pace).
    #[cfg(test)]
    pub fn waiting(&self) -> usize {
        self.live.lock().values().map(|c| c.outbox.waiting()).sum()
    }

    /// What the server counted.
    pub fn counts(&self) -> &Counts {
        &self.counts
    }

    /// How many sessions it keeps.
    pub fn sessions(&self) -> usize {
        self.sessions.len()
    }

    /// The device `id` revoked: its token forgotten, its connections closed, its sessions forgotten.
    /// The devices paired from it go with it (SR1-02).
    pub fn revoke(&self, id: &str) -> Result<bool> {
        let gone = self.devices.revoke_with(id, None)?;
        self.cut(id, &gone);
        Ok(!gone.is_empty())
    }

    /// The device `device` gone of itself (ESC-892, ESC-951): said in the log and in the journal of the
    /// administration, with the devices born of it that stay, of its line (revoking it later takes them); and to the
    /// other computers by the events of the state (ESC-971), the gesture that removes them at hand.
    fn left(&self, device: &super::devices::Device) {
        let born: Vec<String> = self
            .devices
            .born_of(&device.id)
            .into_iter()
            .map(|d| d.name)
            .collect();
        log::info!(
            "remote API: device « {} » forgot this server: revoked alone, {} device(s) born of it kept, of its line",
            device.name,
            born.len()
        );
        crate::server::admin::journal(
            self.services.core().data.root(),
            "left",
            &device.name,
            serde_json::json!({ "device": device.id, "kept": born }),
        );
        self.services
            .core()
            .hub
            .emit(crate::model::UiEvent::DeviceLeft {
                device: device.id.clone(),
                name: device.name.clone(),
                kept: born,
            });
    }

    /// The connections of the devices `gone` (revoked with `id`) closed, their sessions forgotten.
    fn cut(&self, id: &str, gone: &[super::devices::Device]) {
        let ids: Vec<&str> = std::iter::once(id)
            .chain(gone.iter().map(|d| d.id.as_str()))
            .collect();
        for conn in self
            .live
            .lock()
            .values()
            .filter(|c| ids.contains(&c.device.as_str()))
        {
            conn.kicked.notify_one();
        }
        for id in &ids {
            self.sessions.forget_device(id);
        }
        for d in gone {
            log::info!("remote API: device {} revoked", d.id);
        }
    }

    /// A new device paired by the code `code` (`pairing`), named `name`, from `source`: it and its token, or the
    /// refusal's code and text. A refused code counts as a failed handshake of its source; past the failures of its
    /// source, or the wrong codes of all those of its reach (this machine, or elsewhere) in the minute, the code is
    /// refused unread (`Wait`), the code waiting on (ESC-654, SR1-04). The log says neither the code nor the token.
    #[allow(clippy::too_many_arguments)]
    fn pair(
        &self,
        code: &str,
        name: &str,
        key: Option<&str>,
        browser: Option<(super::devices::BrowserKey, super::Scope)>,
        desk: Option<super::devices::DeskKey>,
        tunnel: bool,
        source: &Source,
    ) -> std::result::Result<Paired, (&'static str, String, Option<&'static str>)> {
        let core = self.services.core().clone();
        if let Err(e) = core.locks.read().check_remote_api() {
            return Err((codes::POLICY, e.to_string(), None));
        }
        let now = Instant::now();
        if self.failing(source, now) || self.codes_failing(source.reach, now) {
            log::warn!("remote API: pairing refused from {source}: too many wrong tries in the minute, the code not read");
            let refusal = super::pairing::Refusal::Wait;
            return Err((codes::PAIRING, refusal.text(), Some(refusal.code())));
        }
        // A phone's key, read before the code is: a key that is none leaves the code waiting (ESC-570).
        let derived = match key {
            None => None,
            Some(key) => match super::pairing::derive(key) {
                Some(d) => Some(d),
                None => {
                    self.failed(source);
                    log::warn!(
                        "remote API: pairing refused from {source}: the phone's key is not one"
                    );
                    return Err((
                        codes::PAIRING,
                        tr!(
                            "La clé de ce téléphone est illisible : mets l’app à jour.",
                            "This phone's key is unreadable: update the app."
                        ),
                        Some("key"),
                    ));
                }
            },
        };
        let data = core.data.clone();
        let redeemed = match super::pairing::redeem_with(&data, code, crate::model::now_ms()) {
            Ok(r) => r,
            Err(refusal) => {
                self.failed(source);
                if refusal == super::pairing::Refusal::Wrong {
                    self.wrong_code(source.reach);
                }
                log::warn!(
                    "remote API: pairing refused from {source}: {}",
                    refusal.reason()
                );
                return Err((codes::PAIRING, refusal.text(), Some(refusal.code())));
            }
        };
        let paired_by = redeemed.by;
        // A code asked by a device revoked since: no device is born of it (SR1-02).
        self.devices.refresh();
        if let Some(by) = paired_by.as_deref().filter(|by| !self.devices.holds(by)) {
            self.failed(source);
            log::warn!("remote API: pairing refused: the code's device ({by}) was revoked");
            let refusal = super::pairing::Refusal::NoCode;
            return Err((codes::PAIRING, refusal.text(), Some(refusal.code())));
        }
        // The name, as the user typed it: printable, 64 characters at most.
        let name: String = name.chars().filter(|c| !c.is_control()).take(64).collect();
        let name = if name.trim().is_empty() {
            tr!("Appareil", "Device")
        } else {
            name
        };
        // A phone's scope (ESC-570): its QR code's, and always through its tunnel or with a key of its own; never more
        // than its code says.
        let scope = if tunnel || derived.is_some() {
            super::Scope::Phone
        } else {
            redeemed.scope
        };
        // A browser's device (BC-2): its key kept, no token made nor given; a computer's scope, never more than its
        // code's (a code of a phone's QR pairs no browser). The phone's app served as a PWA (ESC-5) asks a phone's
        // scope for its device: narrower, as the app of the stores.
        if let Some((browser, asked)) = browser {
            if redeemed.scope != super::Scope::Computer {
                log::warn!("remote API: a browser's pairing refused: the code is a phone's");
                let refusal = super::pairing::Refusal::NoCode;
                return Err((codes::PAIRING, refusal.text(), Some(refusal.code())));
            }
            return match self
                .devices
                .add_browser(&name, paired_by.as_deref(), browser, asked)
            {
                Ok(device) => {
                    log::info!(
                        "remote API: device « {} » paired (a browser's key, a {}'s scope)",
                        device.name,
                        device.scope.as_str()
                    );
                    Ok((device, String::new(), None))
                }
                Err(e) => {
                    log::error!("remote API: a paired browser not kept: {e:#}");
                    Err((codes::PAIRING, e.to_string(), None))
                }
            };
        }
        // A computer's device of a key (EX-3): its key kept, no token made nor given; a computer's code alone.
        if let Some(desk) = desk {
            if redeemed.scope != super::Scope::Computer {
                log::warn!("remote API: a computer's pairing refused: the code is a phone's");
                let refusal = super::pairing::Refusal::NoCode;
                return Err((codes::PAIRING, refusal.text(), Some(refusal.code())));
            }
            return match self.devices.add_desk(&name, paired_by.as_deref(), desk) {
                Ok(device) => {
                    log::info!(
                        "remote API: device « {} » paired (a computer's key, over https)",
                        device.name
                    );
                    Ok((device, String::new(), None))
                }
                Err(e) => {
                    log::error!("remote API: a paired computer not kept: {e:#}");
                    Err((codes::PAIRING, e.to_string(), None))
                }
            };
        }
        let given = derived.as_ref().map(|d| d.token.clone());
        match self
            .devices
            .add_as(&name, paired_by.as_deref(), scope, given)
        {
            Ok((device, token)) => {
                log::info!(
                    "remote API: device « {} » paired ({})",
                    device.name,
                    device.scope.as_str()
                );
                match derived {
                    // The token never sent: the phone derives it. Its pairing key kept, for its notifications.
                    Some(d) => {
                        if let Err(e) = self.devices.keep_key(&device.id, &d.key) {
                            log::warn!("remote API: a phone's pairing key not kept: {e:#}");
                        }
                        Ok((device, String::new(), Some(d.public)))
                    }
                    None => Ok((device, token, None)),
                }
            }
            Err(e) => {
                log::error!("remote API: a paired device not kept: {e:#}");
                Err((codes::PAIRING, e.to_string(), None))
            }
        }
    }

    /// The device whose token `token` is, forgetting this server (ESC-537): revoked, its own name said as who asked;
    /// its connections closed, its sessions forgotten, and the devices paired from it with it. None when the token is
    /// no device's, or not the device of the tunnel's peer it comes through (as the handshake, SR1-10).
    /// The server's update asked by the device of `token` (ESC-702): a computer's alone, under the policies, on a
    /// server; the version it aims at, or why not (its code and its text).
    /// The rotation of the server's own certificate asked by a device (EX-0): a computer's token alone; refused when
    /// it holds no certificate of its own (on the loopback, behind a proxy, a certificate given).
    async fn rotate_asked(
        &self,
        token: &str,
        source: &Source,
    ) -> Result<(String, String), (&'static str, String)> {
        if let Err(e) = self.services.core().locks.read().check_remote_api() {
            return Err((codes::POLICY, e.to_string()));
        }
        self.devices.refresh();
        let Some(device) = self.devices.find(token) else {
            self.failed(source);
            return Err((
                codes::TOKEN,
                tr!(
                    "Jeton d’appareil absent, inconnu ou révoqué.",
                    "Device token missing, unknown or revoked."
                ),
            ));
        };
        self.rotate_for(&device).await
    }

    /// The rotation of the server's own certificate asked by `device`, known by its token or by its proof (EX-3): a
    /// computer's alone; refused when it holds no certificate of its own.
    async fn rotate_for(
        &self,
        device: &super::devices::Device,
    ) -> Result<(String, String), (&'static str, String)> {
        if let Err(e) = self.services.core().locks.read().check_remote_api() {
            return Err((codes::POLICY, e.to_string()));
        }
        if device.scope != super::Scope::Computer {
            log::warn!(
                "remote API: « {} » ({}) asked the certificate's rotation: refused, a computer's alone",
                device.name,
                device.scope.as_str()
            );
            return Err((
                codes::SCOPE,
                tr!(
                    "Seul un poste appairé renouvelle le certificat du serveur, jamais un téléphone.",
                    "Only a paired computer renews the server's certificate, never a phone."
                ),
            ));
        }
        let Some(own) = self.tls.lock().own.clone() else {
            return Err((
                codes::UNAVAILABLE,
                tr!(
                    "Ce serveur n’a pas de certificat propre (il est servi en http sur la boucle locale, derrière un proxy, ou par un certificat donné).",
                    "This server holds no certificate of its own (it is served in http on the loopback, behind a proxy, or by a certificate given)."
                ),
            ));
        };
        let rotated = tokio::task::spawn_blocking(move || own.rotate())
            .await
            .map_err(|e| (codes::UNAVAILABLE, e.to_string()))?
            .map_err(|e| (codes::UNAVAILABLE, e.to_string()))?;
        log::info!(
            "remote API: « {} » renewed the server's certificate, signed by the old key (erased): {} → {}",
            device.name,
            rotated.old,
            rotated.new
        );
        set_served_fingerprint(self.tls.lock().data.as_deref(), Some(rotated.new));
        Ok((rotated.old.display(), rotated.new.display()))
    }

    fn update_asked(
        &self,
        token: &str,
        version: &str,
        source: &Source,
    ) -> Result<String, (&'static str, String)> {
        let core = self.services.core().clone();
        if let Err(e) = core.locks.read().check_remote_api() {
            return Err((codes::POLICY, e.to_string()));
        }
        self.devices.refresh();
        let Some(device) = self.devices.find(token) else {
            self.failed(source);
            return Err((
                codes::TOKEN,
                tr!(
                    "Jeton d’appareil absent, inconnu ou révoqué.",
                    "Device token missing, unknown or revoked."
                ),
            ));
        };
        self.update_for(&device, version)
    }

    /// The server's update to `version` asked by `device`, known by its token or by its proof (EX-3): a computer's
    /// alone, under the policies, on a server.
    fn update_for(
        &self,
        device: &super::devices::Device,
        version: &str,
    ) -> Result<String, (&'static str, String)> {
        let core = self.services.core().clone();
        if let Err(e) = core.locks.read().check_remote_api() {
            return Err((codes::POLICY, e.to_string()));
        }
        if device.scope != super::Scope::Computer {
            log::warn!(
                "remote API: « {} » ({}) asked the server's update: refused, a computer's alone",
                device.name,
                device.scope.as_str()
            );
            return Err((
                codes::SCOPE,
                tr!(
                    "Seul un poste appairé met le serveur à jour, jamais un téléphone.",
                    "Only a paired computer updates the server, never a phone."
                ),
            ));
        }
        let Some(update) = core.server_update.get() else {
            return Err((
                codes::UNAVAILABLE,
                tr!(
                    "Ce cœur n’est pas un serveur : il ne se met pas à jour ainsi.",
                    "This core is not a server: it does not update itself this way."
                ),
            ));
        };
        log::info!(
            "remote API: « {} » asks the server's update to {version}",
            device.name
        );
        update.ask(version).map_err(|e| {
            log::warn!("remote API: the server's update to {version} refused: {e:#}");
            (codes::UPDATE, format!("{e:#}"))
        })
    }

    fn unpair(&self, token: &str, via: &Via) -> Option<super::devices::Device> {
        self.devices.refresh();
        let device = self.devices.find(token)?;
        if let Via::Tunnel(peer) = via {
            if let Some(bound) = peer.device().filter(|d| *d != device.id) {
                log::warn!(
                    "remote API: « {} » forgetting this server through the tunnel's peer of another device ({bound}): refused",
                    device.name
                );
                return None;
            }
        }
        // It alone goes (ESC-892): the devices paired from it stay, of its line (ESC-951).
        match self.devices.leave(&device.id, Some(&device.name)) {
            Ok(gone) => {
                self.cut(&device.id, gone.as_slice());
                self.left(&device);
                Some(device)
            }
            Err(e) => {
                log::error!("remote API: a device that forgot this server not revoked: {e:#}");
                None
            }
        }
    }

    /// A browser's device proves itself (BC-2, `remoteapi::proof`): from the browser's page alone, never with a token,
    /// the device one of a key; a challenge sent, made for this connection alone; its answer in time, the challenge the
    /// one sent (compared in constant time), the signature its key's of what it is for, the challenge, the page's
    /// origin, the device and the version. The page's origin is the one the device was paired from: a page of another
    /// origin (a name of `--allow-host` for a device paired through a tunnel, or the reverse) proves nothing, whatever it
    /// signs. Each refusal counts as a failed handshake of its source, as a wrong token does; a challenge not answered
    /// in time is refused apart (`challenge`): the key is still good, the client tries again. The log says why, never
    /// the challenge, the signature nor the key.
    /// The claim of a new server (EX-2, `docs/TEAM-MULTI.md` § 5): by the owner's key inscribed (`ESCOUADE_OWNER`), its
    /// challenge signed, or by the claim code of the log; refused on a server taken already, by another key, with a
    /// signature of another address, kind, server, challenge or certificate. A computer's device and its token, or why
    /// not (`reason`, text); None when the connection went (cut, or let go for a newer handshake).
    async fn claim_asked(
        &self,
        sink: &mut WsSink,
        stream: &mut WsStream,
        cancel: &Notify,
        asked: ClaimAsked<'_>,
    ) -> std::result::Result<(super::devices::Device, String), Option<(&'static str, String)>> {
        use super::claim::{self as c, CodeRefusal};
        let ClaimAsked {
            address,
            name,
            key,
            code,
            desk,
            setup,
            host,
            source,
        } = asked;
        let refused = |reason: &'static str, text: String, why: &str| {
            log::warn!("remote API: a claim refused from {source}: {why}");
            Err(Some((reason, text)))
        };
        if let Err(e) = self.services.core().locks.read().check_remote_api() {
            return Err(Some(("way", e.to_string())));
        }
        let Some(claim) = self.claim.lock().clone() else {
            return refused(
                "way",
                tr!(
                    "Ce serveur ne se prend pas ainsi : appaire ce poste par un code.",
                    "This server is not claimed this way: pair this computer with a code."
                ),
                "no claim on this process",
            );
        };
        let taken = || {
            tr!(
                "Ce serveur a déjà un propriétaire : demande-lui un code d’appairage (Réglages › Appareils).",
                "This server has an owner already: ask them for a pairing code (Settings › Devices)."
            )
        };
        if !self.claimable() {
            self.failed(source);
            return refused("taken", taken(), "the server is taken already");
        }
        if self.failing(source, Instant::now()) {
            return refused(
                "wait",
                CodeRefusal::Wait.text(),
                "too many failed handshakes in the minute",
            );
        }
        // The computer's key its device will prove itself by over https (EX-3), read before anything is tried: a key
        // that is none leaves the code untouched.
        let desk = match desk {
            None => None,
            Some(text) => match c::OwnerKey::parse(text) {
                Some(k) => Some(super::devices::DeskKey {
                    public_key: k.line(),
                }),
                None => {
                    self.failed(source);
                    return refused(
                        "key",
                        tr!(
                            "La clé de ce poste est illisible : mets Escouade à jour.",
                            "This computer's key is unreadable: update Escouade."
                        ),
                        "a computer's key that is none",
                    );
                }
            },
        };
        // The address it signs is the one its request came to: a claim made for another server is no use here.
        if !host.is_some_and(|h| c::same_host(address, h)) {
            self.failed(source);
            return refused(
                "address",
                tr!(
                    "L’adresse donnée n’est pas celle par laquelle ce serveur a été joint.",
                    "The address given is not the one this server was reached by."
                ),
                "the address is not the request's Host",
            );
        }
        let by = match (key, code) {
            (None, None) if setup => {
                // The setup key (ESC-977): never sent; the HMAC under it of what binds the claim answers a challenge.
                if claim.owner.is_some() || claim.setup.lock().is_none() {
                    return refused(
                        "way",
                        tr!(
                            "Ce serveur n’attend pas de clé d’installation : prends-le par le code de prise de son journal.",
                            "This server waits for no setup key: claim it with the claim code of its log."
                        ),
                        "a setup key, but none waits",
                    );
                }
                // The device's key it binds: a device of this computer's key alone (EX-3).
                let Some(device_key) = desk
                    .as_ref()
                    .and_then(|d| c::OwnerKey::parse(&d.public_key))
                else {
                    self.failed(source);
                    return refused(
                        "key",
                        tr!(
                            "La clé de ce poste manque : mets Escouade à jour.",
                            "This computer's key is missing: update Escouade."
                        ),
                        "a setup key without a computer's key",
                    );
                };
                let Some(challenge) = super::proof::challenge() else {
                    return Err(Some(("challenge", "no random bytes".into())));
                };
                let fingerprint = {
                    let served = self.tls.lock();
                    match served.mode {
                        Some(escouade_cert::TlsMode::Own) => {
                            served.own.as_ref().map(|o| o.fingerprint())
                        }
                        _ => None,
                    }
                };
                let setup_mac = fingerprint.and_then(|f| {
                    claim
                        .setup
                        .lock()
                        .as_ref()
                        .map(|g| hex::encode(g.fingerprint_mac(&claim.server, &f)))
                });
                let server = claim.server.hex();
                let text = serde_json::to_string(&ToClient::ClaimChallenge {
                    challenge: challenge.clone(),
                    server: server.clone(),
                    fingerprint: fingerprint.map(|f| f.hex()),
                    mac: None,
                    setup_mac,
                })
                .map_err(|_| None)?;
                if sink.send(Message::text(text)).await.is_err() {
                    return Err(None);
                }
                let sent = Instant::now();
                let life = self.limits.challenge;
                let answer = tokio::select! {
                    answer = tokio::time::timeout(life, stream.next()) => answer,
                    _ = cancel.notified() => return Err(None),
                };
                let (answered, proof) = match answer {
                    Err(_) => {
                        return refused(
                            "challenge",
                            tr!(
                                "Le défi de la prise n’a pas eu sa réponse à temps : réessaie.",
                                "The claim's challenge was not answered in time: try again."
                            ),
                            "the challenge not answered in time",
                        )
                    }
                    Ok(Some(Ok(Message::Text(text)))) => {
                        match serde_json::from_str::<ToServer>(&text) {
                            Ok(ToServer::Proof {
                                challenge,
                                signature,
                            }) => (challenge, signature),
                            _ => {
                                self.failed(source);
                                return refused(
                                    "setup",
                                    tr!(
                                        "Aucune preuve en réponse au défi de la prise.",
                                        "No proof in answer to the claim's challenge."
                                    ),
                                    "no proof in answer to the challenge",
                                );
                            }
                        }
                    }
                    Ok(_) => return Err(None),
                };
                let message = escouade_cert::setup::message(
                    c::KIND,
                    address,
                    &server,
                    &challenge,
                    fingerprint.map(|f| f.hex()).as_deref(),
                    &hex::encode(device_key.0),
                );
                if sent.elapsed() > life || !super::proof::same_challenge(&challenge, &answered) {
                    self.failed(source);
                    return refused(
                        "challenge",
                        tr!(
                            "Le défi de la prise n’a pas eu sa réponse à temps : réessaie.",
                            "The claim's challenge was not answered in time: try again."
                        ),
                        "another challenge, or too late",
                    );
                }
                let proof = base64::Engine::decode(
                    &base64::engine::general_purpose::URL_SAFE_NO_PAD,
                    proof.trim().trim_end_matches('='),
                )
                .unwrap_or_default();
                // By source, as the claim code (ESC-951): another's wrong proofs never refuse this one.
                let tried = match claim.setup.lock().as_mut() {
                    Some(gate) => {
                        gate.try_at(&source.to_string(), &message, &proof, Instant::now())
                    }
                    None => return refused("taken", taken(), "the setup key forgotten meanwhile"),
                };
                if let Err(r) = tried {
                    use escouade_cert::claim::CodeRefusal as R;
                    let (reason, text) = match r {
                        R::Wrong => {
                            self.failed(source);
                            (
                                "setup",
                                tr!(
                                    "Ce n’est pas la clé d’installation de ce serveur : vérifie ESCOUADE_SETUP_KEY dans sa configuration.",
                                    "This is not this server's setup key: check ESCOUADE_SETUP_KEY in its configuration."
                                ),
                            )
                        }
                        R::Wait => ("wait", CodeRefusal::Wait.text()),
                        R::Paused => (
                            "paused",
                            tr!(
                                "Cinq clés d’installation fausses : le serveur n’en lit plus pendant 15 minutes.",
                                "Five wrong setup keys: the server reads none for 15 minutes."
                            ),
                        ),
                        R::Crowded => (
                            "paused",
                            tr!(
                                "Trop de clés d’installation fausses de toutes parts : le serveur n’en lit plus pendant quelques minutes.",
                                "Too many wrong setup keys from everywhere: the server reads none for a few minutes."
                            ),
                        ),
                    };
                    return refused(reason, text, "the setup key's proof refused");
                }
                "its setup key"
            }
            (Some(key), _) => {
                let Some(owner) = claim.owner else {
                    return refused(
                        "way",
                        tr!(
                            "Ce serveur n’a pas de clé de propriétaire inscrite (ESCOUADE_OWNER) : prends-le par le code de prise de son journal.",
                            "This server has no owner's key inscribed (ESCOUADE_OWNER): claim it with the claim code of its log."
                        ),
                        "a key, but no ESCOUADE_OWNER",
                    );
                };
                if c::OwnerKey::parse(key) != Some(owner) {
                    self.failed(source);
                    return refused(
                        "owner",
                        tr!(
                            "Ce serveur attend la clé d’un autre poste : celle inscrite dans ESCOUADE_OWNER.",
                            "This server waits for another computer's key: the one inscribed in ESCOUADE_OWNER."
                        ),
                        "another key than ESCOUADE_OWNER",
                    );
                }
                let Some(challenge) = super::proof::challenge() else {
                    return Err(Some(("challenge", "no random bytes".into())));
                };
                let fingerprint = {
                    let served = self.tls.lock();
                    match served.mode {
                        Some(escouade_cert::TlsMode::Own) => {
                            served.own.as_ref().map(|o| o.fingerprint())
                        }
                        _ => None,
                    }
                };
                let mac = claim.claim_key.zip(fingerprint).map(|(k, f)| {
                    hex::encode(escouade_cert::proof::claim_mac(&k, &claim.server, &f))
                });
                let server = claim.server.hex();
                let text = serde_json::to_string(&ToClient::ClaimChallenge {
                    challenge: challenge.clone(),
                    server: server.clone(),
                    fingerprint: fingerprint.map(|f| f.hex()),
                    mac,
                    setup_mac: None,
                })
                .map_err(|_| None)?;
                if sink.send(Message::text(text)).await.is_err() {
                    return Err(None);
                }
                let sent = Instant::now();
                let life = self.limits.challenge;
                let answer = tokio::select! {
                    answer = tokio::time::timeout(life, stream.next()) => answer,
                    _ = cancel.notified() => return Err(None),
                };
                let (answered, signature) = match answer {
                    Err(_) => {
                        return refused(
                            "challenge",
                            tr!(
                                "Le défi de la prise n’a pas eu sa réponse à temps : réessaie.",
                                "The claim's challenge was not answered in time: try again."
                            ),
                            "the challenge not answered in time",
                        )
                    }
                    Ok(Some(Ok(Message::Text(text)))) => {
                        match serde_json::from_str::<ToServer>(&text) {
                            Ok(ToServer::Proof {
                                challenge,
                                signature,
                            }) => (challenge, signature),
                            _ => {
                                self.failed(source);
                                return refused(
                                    "signature",
                                    tr!(
                                        "Aucune signature en réponse au défi de la prise.",
                                        "No signature in answer to the claim's challenge."
                                    ),
                                    "no proof in answer to the challenge",
                                );
                            }
                        }
                    }
                    Ok(_) => return Err(None),
                };
                let message = c::message(
                    address,
                    &server,
                    &challenge,
                    fingerprint.map(|f| f.hex()).as_deref(),
                );
                if sent.elapsed() > life
                    || !super::proof::same_challenge(&challenge, &answered)
                    || !c::verify(&owner, &message, &signature)
                {
                    self.failed(source);
                    return refused(
                        "signature",
                        tr!(
                            "La signature de la prise n’est pas valable pour ce serveur.",
                            "The claim's signature does not hold for this server."
                        ),
                        "a signature of another address, kind, server, challenge or certificate",
                    );
                }
                "its owner's key"
            }
            (None, Some(code)) => {
                if claim.owner.is_some() {
                    return refused(
                        "way",
                        tr!(
                            "Ce serveur attend la clé de son propriétaire (ESCOUADE_OWNER) : il ne se prend pas par un code.",
                            "This server waits for its owner's key (ESCOUADE_OWNER): it is not claimed with a code."
                        ),
                        "a code, but ESCOUADE_OWNER is set",
                    );
                }
                let Some(gate) = claim.code.as_ref() else {
                    return refused("way", CodeRefusal::Wrong.text(), "no claim code drawn");
                };
                // By source (ESC-951): another's wrong codes never refuse this one.
                let tried = gate
                    .lock()
                    .try_at(&source.to_string(), code, Instant::now());
                if let Err(r) = tried {
                    if r == CodeRefusal::Wrong {
                        self.failed(source);
                    }
                    return refused(r.reason(), r.text(), r.reason());
                }
                "the claim code of its log"
            }
            (None, None) => {
                return refused("way", CodeRefusal::Wrong.text(), "neither a key nor a code")
            }
        };
        let name: String = name.chars().filter(|c| !c.is_control()).take(64).collect();
        let name = if name.trim().is_empty() {
            tr!("Poste", "Computer")
        } else {
            name
        };
        let _held = self.claiming.lock();
        if !self.claimable() {
            return refused("taken", taken(), "the server was taken meanwhile");
        }
        let added = match desk {
            Some(desk) => self
                .devices
                .add_desk(&name, None, desk)
                .map(|d| (d, String::new())),
            None => self
                .devices
                .add_as(&name, None, super::Scope::Computer, None),
        };
        match added {
            Ok((device, token)) => {
                log::info!(
                    "remote API: this server is claimed by « {} », by {by}: its first device{}",
                    device.name,
                    if token.is_empty() {
                        ", of a key (https)"
                    } else {
                        ""
                    }
                );
                if let Err(e) = self.devices.taken_by(claim.owner.map(|k| k.line())) {
                    log::warn!("remote API: {e:#}");
                }
                // Of one use (ESC-977): forgotten, whatever way took the server.
                *claim.setup.lock() = None;
                Ok((device, token))
            }
            Err(e) => {
                log::error!("remote API: the claiming device not kept: {e:#}");
                Err(Some(("way", e.to_string())))
            }
        }
    }

    async fn prove(
        &self,
        sink: &mut WsSink,
        stream: &mut WsStream,
        cancel: &Notify,
        asked: ProofAsked<'_>,
    ) -> std::result::Result<super::devices::Device, NotProven> {
        let ProofAsked {
            purpose,
            device,
            version,
            origin,
            address,
            host,
            header_token,
            source,
        } = asked;
        let refused_as = |code: &'static str, why: &str, revoked: Option<proto::Revoked>| {
            self.failed(source);
            log::warn!("remote API: a device of a key refused from {source}: {why}");
            Err(NotProven::Refused { code, revoked })
        };
        let refused =
            |why: &str, revoked: Option<proto::Revoked>| refused_as(codes::TOKEN, why, revoked);
        // A device of a key never comes with a token, not even the one a phone's proxy writes.
        if !header_token.is_empty() {
            return refused("a token given with a device of a key", None);
        }
        self.devices.refresh();
        let Some(known) = self.devices.keyed(device) else {
            let revoked = self.devices.revoked_browser(device);
            return refused(
                if self.devices.holds(device) {
                    "a device of a token, presented as one of a key"
                } else if revoked.is_some() {
                    "a revoked device of a key"
                } else {
                    "an unknown device"
                },
                revoked,
            );
        };
        // What its key signs: a browser's, bound to the origin of its page (BC-2); a computer's, bound to the address
        // it reached and the server's own certificate (EX-3).
        enum Check {
            Browser {
                key: String,
                origin: String,
            },
            Desk {
                key: super::claim::OwnerKey,
                address: String,
                fingerprint: Option<String>,
            },
        }
        let check = if let Some(paired) = known.browser.as_ref() {
            let Some(origin) = origin else {
                return refused("a browser's device, not from the browser's page", None);
            };
            // Bound to the origin it was paired from: its key, in another page of that origin, would sign anything.
            if !paired.origin.eq_ignore_ascii_case(origin) {
                return refused(
                    "a browser's device from another origin than its pairing's",
                    None,
                );
            }
            Check::Browser {
                key: paired.public_key.clone(),
                origin: origin.to_string(),
            }
        } else if let Some(desk) = known.desk.as_ref() {
            // A computer's key is in its core, never in a page: a page that presents it is no computer.
            if origin.is_some() {
                return refused("a computer's device from a browser's page", None);
            }
            let Some(address) = address else {
                return refused("a computer's device without the address it reached", None);
            };
            // The address it signs is the one its request came to: a proof made for another server is no use here.
            if !host.is_some_and(|h| super::claim::same_host(address, h)) {
                return refused("a computer's address that is not the request's Host", None);
            }
            let Some(key) = super::claim::OwnerKey::parse(&desk.public_key) else {
                return refused("a computer's key that is none", None);
            };
            let fingerprint = {
                let served = self.tls.lock();
                match served.mode {
                    Some(escouade_cert::TlsMode::Own) => {
                        served.own.as_ref().map(|o| o.fingerprint().hex())
                    }
                    _ => None,
                }
            };
            Check::Desk {
                key,
                address: address.to_string(),
                fingerprint,
            }
        } else {
            return refused("a device without a key", None);
        };
        let Some(challenge) = super::proof::challenge() else {
            log::error!("remote API: no random bytes for a device's challenge");
            return Err(NotProven::Refused {
                code: codes::TOKEN,
                revoked: None,
            });
        };
        let sent = Instant::now();
        let text = match serde_json::to_string(&ToClient::Challenge {
            challenge: challenge.clone(),
        }) {
            Ok(text) => text,
            Err(_) => return Err(NotProven::Gone),
        };
        if sink.send(Message::text(text)).await.is_err() {
            return Err(NotProven::Gone);
        }
        let life = self.limits.challenge;
        let answer = tokio::select! {
            answer = tokio::time::timeout(life, stream.next()) => answer,
            _ = cancel.notified() => {
                log::debug!("remote API: a handshake from {source} let go for a newer one");
                return Err(NotProven::Gone);
            }
        };
        let (answered, signature) = match answer {
            Err(_) => {
                return refused_as(codes::CHALLENGE, "the challenge not answered in time", None)
            }
            Ok(Some(Ok(Message::Text(text)))) => match serde_json::from_str::<ToServer>(&text) {
                Ok(ToServer::Proof {
                    challenge,
                    signature,
                }) => (challenge, signature),
                _ => return refused("no proof in answer to the challenge", None),
            },
            Ok(_) => return Err(NotProven::Gone),
        };
        if sent.elapsed() > life {
            return refused_as(
                codes::CHALLENGE,
                "the challenge answered past its life",
                None,
            );
        }
        if !super::proof::same_challenge(&challenge, &answered) {
            return refused("the proof of another challenge", None);
        }
        let holds = match &check {
            Check::Browser { key, origin } => {
                let message =
                    super::proof::message(purpose, &challenge, origin, &known.id, version);
                super::proof::verify(key, &message, &signature)
            }
            Check::Desk {
                key,
                address,
                fingerprint,
            } => {
                let message = super::claim::desk_message(
                    purpose.as_str(),
                    &challenge,
                    address,
                    fingerprint.as_deref(),
                    &known.id,
                    version,
                );
                super::claim::verify(key, &message, &signature)
            }
        };
        if !holds {
            return refused("a signature that is not its key's", None);
        }
        Ok(known)
    }

    /// The devices read again when another process changed them (`escouade-server devices revoke`): the connections
    /// of a device revoked there are closed, its sessions forgotten.
    fn sync_devices(&self) {
        // Every live connection looked at, whoever read the file again first (a handshake or a pairing reads it too:
        // a change it read was never told to the connections of a revoked device, ESC-570).
        self.devices.refresh();
        let gone: Vec<String> = self
            .live
            .lock()
            .values()
            .filter(|c| !self.devices.holds(&c.device))
            .map(|c| {
                c.kicked.notify_one();
                c.device.clone()
            })
            .collect();
        for id in gone {
            self.sessions.forget_device(&id);
            log::info!("remote API: device {id} revoked");
        }
    }

    /// No more connections, and the ones open closed.
    pub fn stop(&self) {
        self.stopped.notify_one();
        for conn in self.live.lock().values() {
            conn.kicked.notify_one();
        }
    }

    /// Too many failed handshakes of `source` in the last minute: its pairing codes are refused unread.
    fn failing(&self, source: &Source, now: Instant) -> bool {
        let mut failures = self.failures.lock();
        let Some(times) = failures.get_mut(&source.key) else {
            return false;
        };
        within_a_minute(times, now);
        if times.is_empty() {
            failures.remove(&source.key);
            return false;
        }
        times.len() >= self.limits.failures_per_minute
    }

    /// A failed handshake of `source` that guessed a secret: a wrong pairing code, a wrong proof, a wrong token, a key
    /// that is none (a phone's or a browser's). Never a refusal of `Origin`, of `Host`, of form or of method, which
    /// guesses nothing: through a tunnel every connection has one source, and a page of another origin in the same
    /// browser would shut the pairing of the true one by its refused WebSockets (BC9-04). Those are said in the log.
    fn failed(&self, source: &Source) {
        let now = Instant::now();
        let mut failures = self.failures.lock();
        if !failures.contains_key(&source.key) && failures.len() >= MAX_SOURCES {
            // Too many sources kept: those of no failure in the minute go, then the one whose last failure is oldest.
            failures.retain(|_, times| {
                within_a_minute(times, now);
                !times.is_empty()
            });
            if failures.len() >= MAX_SOURCES {
                if let Some(oldest) = failures
                    .iter()
                    .min_by_key(|(_, times)| times.back().copied())
                    .map(|(s, _)| s.clone())
                {
                    failures.remove(&oldest);
                }
            }
        }
        let times = failures.entry(source.key.clone()).or_default();
        within_a_minute(times, now);
        times.push_back(now);
        if times.len() == self.limits.failures_per_minute {
            log::warn!(
                "remote API: {} failed handshakes from {source} in a minute: its pairing codes refused unread for the rest of it",
                times.len()
            );
        }
        // Never more kept than the bound needs.
        while times.len() > self.limits.failures_per_minute {
            times.pop_front();
        }
    }

    /// The wrong pairing codes of the last minute from all sources of `reach`.
    fn wrong_codes(&self, reach: Reach) -> &Mutex<VecDeque<Instant>> {
        match reach {
            Reach::Here => &self.wrong_codes_here,
            Reach::Elsewhere => &self.wrong_codes,
        }
    }

    /// Too many wrong pairing codes of all sources of `reach` in the last minute: any code of that reach is refused
    /// unread. Those from elsewhere never refuse this machine's, nor the other way (SR1-04).
    fn codes_failing(&self, reach: Reach, now: Instant) -> bool {
        let mut wrong = self.wrong_codes(reach).lock();
        within_a_minute(&mut wrong, now);
        wrong.len() >= self.limits.pairing_per_minute
    }

    fn wrong_code(&self, reach: Reach) {
        let now = Instant::now();
        let mut wrong = self.wrong_codes(reach).lock();
        within_a_minute(&mut wrong, now);
        wrong.push_back(now);
        if wrong.len() == self.limits.pairing_per_minute {
            let n = wrong.len();
            match reach {
                Reach::Here => log::warn!(
                    "remote API: {n} wrong pairing codes from this machine in a minute: its codes refused unread for the rest of it"
                ),
                Reach::Elsewhere => {
                    log::warn!(
                        "remote API: {n} wrong pairing codes from elsewhere than this machine in a minute: their codes refused unread for the rest of it, the code waiting on"
                    );
                    // Said to the window too: never a code burnt, nor a pairing held up, behind the user's back.
                    self.services.core().hub.emit(crate::model::UiEvent::Toast {
                        text: tr!(
                            "{n} codes d’appairage faux en une minute venus du réseau : les codes venus d’ailleurs que cette machine sont refusés jusqu’à la fin de la minute. Le code qui attend vaut toujours, et se donne depuis cette machine.",
                            "{n} wrong pairing codes in a minute from the network: codes from elsewhere than this machine are refused until the minute ends. The code that waits still holds, and can be given from this machine."
                        ),
                    });
                }
            }
        }
        while wrong.len() > self.limits.pairing_per_minute {
            wrong.pop_front();
        }
    }

    /// A connection handed to it, from `via` (the phone's tunnel, Tailscale) and the address `from` (the other end's,
    /// when it has one): served as one of its own socket's, within the same bounds. Always taken: all places of a
    /// handshake taken, the oldest handshake is let go for it.
    pub fn serve_stream_from(
        self: &Arc<Self>,
        stream: Box<dyn Io>,
        via: Via,
        from: Option<std::net::IpAddr>,
    ) -> bool {
        let source = Source::of(&via, from);
        let id = self.handshakes.fetch_add(1, Ordering::Relaxed);
        let cancel = Arc::new(Notify::new());
        {
            let mut pending = self.pending.lock();
            while pending.len() >= self.limits.pending.max(1) {
                if let Some((_, oldest)) = pending.pop_front() {
                    oldest.notify_one();
                    self.counts.turned_away.fetch_add(1, Ordering::Relaxed);
                }
            }
            pending.push_back((id, cancel.clone()));
        }
        let me = self.clone();
        tokio::spawn(async move {
            // The handshake under way counts until it is over, whatever its end.
            let _over = HandshakeOver(me.clone(), id);
            me.connection(stream, via, source, from, id, cancel).await
        });
        true
    }

    /// As `serve_stream_from`, with no address of the other end.
    pub fn serve_stream(self: &Arc<Self>, stream: Box<dyn Io>, via: Via) -> bool {
        self.serve_stream_from(stream, via, None)
    }

    /// The handshake `id` over: its place is free.
    fn handshake_over(&self, id: u64) {
        self.pending.lock().retain(|(n, _)| *n != id);
    }

    /// A request of the browser's page (BC-1), no WebSocket: `GET` or `HEAD`, the names of [`names`], a `Host` of a
    /// strict form; then the page's answer, and the connection closed. A refusal is said in the log and guesses no
    /// secret: it never counts as a failed handshake of its source (BC9-04).
    async fn page_request(
        &self,
        stream: Box<dyn Io>,
        head: &[u8],
        page: &Page,
        hosts: &[String],
        proxied: bool,
        mut source: Source,
    ) {
        let (answer, head_only) = match request_of(head) {
            Err(why) => {
                log::warn!("remote API: refused a request of the page from {source}: {why}");
                (Page::refusal(400, "bad request", ""), false)
            }
            Ok(req) => {
                if proxied {
                    if let Some(client) = forwarded_for(&req) {
                        source = Source::forwarded(client);
                    }
                }
                let head_only = req.method() == tauri::http::Method::HEAD;
                let host = req
                    .headers()
                    .get("host")
                    .and_then(|h| h.to_str().ok())
                    .unwrap_or("");
                let socket = if loopback_host(host) {
                    format!("ws://{host}")
                } else {
                    format!("wss://{host}")
                };
                let mut answer = if req.method() != tauri::http::Method::GET && !head_only {
                    let mut a = Page::refusal(405, "GET or HEAD", "");
                    a.headers.push(("Allow", "GET, HEAD".into()));
                    a
                } else if let Err((status, why)) = names(&req, hosts, Way::Loopback, true) {
                    log::warn!("remote API: refused a request of the page from {source}: {why}");
                    Page::refusal(status.as_u16(), status.canonical_reason().unwrap_or(""), "")
                } else if !page_host(host) {
                    log::warn!(
                        "remote API: refused a request of the page from {source}: a Host of another form ({})",
                        shown(host)
                    );
                    Page::refusal(400, "bad request", "")
                } else if req
                    .headers()
                    .get("service-worker")
                    .is_some_and(|v| v.as_bytes().eq_ignore_ascii_case(b"script"))
                {
                    // The one service worker of this origin is the phone's app's, at its path alone (ESC-5); any other
                    // is never the page's (BC-2): the script that removes it.
                    let target = req.uri().path_and_query().map(|p| p.as_str()).unwrap_or("");
                    let answer = page.service_worker(target, &socket);
                    if answer.header("Service-Worker-Allowed").is_none() {
                        log::warn!(
                            "remote API: a service worker's script asked ({}): one that unregisters given",
                            shown(target)
                        );
                    }
                    answer
                } else {
                    let gzip = req
                        .headers()
                        .get_all("accept-encoding")
                        .iter()
                        .filter_map(|v| v.to_str().ok())
                        .any(super::page::takes_gzip);
                    let if_none_match = req
                        .headers()
                        .get("if-none-match")
                        .and_then(|v| v.to_str().ok());
                    page.answer(req.uri().path(), &socket, gzip, if_none_match)
                };
                // Under a declared name, in https (a proxy, the server's own certificate): the browser comes back in https
                // alone, even typed without it (ESC-951). Never on the loopback, in http.
                if socket.starts_with("wss://") {
                    answer
                        .headers
                        .push(("Strict-Transport-Security", super::page::HSTS.into()));
                }
                log::debug!(
                    "remote API: the page: {} {} ({})",
                    req.method(),
                    shown(req.uri().path()),
                    answer.status
                );
                (answer, head_only)
            }
        };
        write_answer(stream, answer.bytes(head_only)).await;
    }

    async fn accept(self: Arc<Self>, listener: Option<Listener>) {
        /// What the socket gave: a connection to serve, or one whose TLS is still to shake hands.
        enum Accepted {
            Plain(Box<dyn Io>),
            Tls(tokio::net::TcpStream, tokio_rustls::TlsAcceptor),
        }
        let mut devices = tokio::time::interval(DEVICES_EVERY);
        // The TLS handshakes under way at once (EX-0), in all and by source: past them, the oldest is let go for the
        // newest (SR8G-03): connections that say nothing never close the door to a client that speaks.
        let tls_handshakes =
            escouade_gate::turns::Turns::new(TLS_HANDSHAKES, TLS_HANDSHAKES_PER_SOURCE);
        loop {
            let accepting = async {
                match &listener {
                    Some(Listener::Tcp(l, tls)) => l.accept().await.map(|(s, from)| {
                        #[cfg(test)]
                        if let Some(size) = self.limits.send_buffer {
                            let _ = socket2::SockRef::from(&s).set_send_buffer_size(size);
                        }
                        let accepted = match tls {
                            Some(acceptor) => Accepted::Tls(s, acceptor.clone()),
                            None => Accepted::Plain(Box::new(s)),
                        };
                        (accepted, Some(from.ip()))
                    }),
                    // A connection of the socket comes from this machine (a tunnel to it, a command beside the
                    // server): as the loopback's, with no address.
                    #[cfg(unix)]
                    Some(Listener::Unix(l)) => l
                        .accept()
                        .await
                        .map(|(s, _)| (Accepted::Plain(Box::new(s)), None)),
                    None => std::future::pending().await,
                }
            };
            tokio::select! {
                _ = self.stopped.notified() => break,
                _ = devices.tick() => self.sync_devices(),
                accepted = accepting => match accepted {
                    Ok((Accepted::Plain(stream), from)) => {
                        let _ = self.serve_stream_from(stream, Via::Loopback, from);
                    }
                    // TLS (EX-0): its handshake in a task of its own, within the handshake's time, so many at once.
                    Ok((Accepted::Tls(stream, acceptor), from)) => {
                        // A proxy declared carries many clients: bounded by the bound of all alone.
                        let source = from.filter(|ip| !self.proxies.lock().contains(ip));
                        let (turn, gone) = tls_handshakes.take(source);
                        if gone > 0 {
                            self.counts.turned_away.fetch_add(gone as u64, Ordering::Relaxed);
                        }
                        let me = self.clone();
                        tokio::spawn(async move {
                            let shaken = turn
                                .hold(tokio::time::timeout(TLS_WAIT, acceptor.accept(stream)))
                                .await;
                            // Its place is free once the TLS is done, whatever comes next.
                            drop(turn);
                            match shaken {
                                Some(Ok(Ok(tls))) => {
                                    let _ = me.serve_stream_from(Box::new(tls), Via::Loopback, from);
                                }
                                Some(Ok(Err(e))) => log::debug!("remote API: a TLS handshake refused: {e}"),
                                Some(Err(_)) => log::debug!("remote API: a TLS handshake not ended in time"),
                                None => log::debug!("remote API: a TLS handshake let go for a newer one"),
                            }
                        });
                    }
                    Err(e) => {
                        log::warn!("remote API: accept: {e}");
                        tokio::time::sleep(Duration::from_millis(100)).await;
                    }
                },
            }
        }
        log::info!("remote API: stopped");
    }

    /// The connection `id` from `source` (the address `from`): its handshake, within [`proto::HELLO_WAIT`] in all (the
    /// WebSocket opened and its first message) and until `cancel` lets it go for a newer one; then served.
    async fn connection(
        self: Arc<Self>,
        stream: Box<dyn Io>,
        via: Via,
        mut source: Source,
        from: Option<std::net::IpAddr>,
        id: u64,
        cancel: Arc<Notify>,
    ) {
        let deadline = tokio::time::Instant::now() + proto::HELLO_WAIT;
        let config = WebSocketConfig::default()
            .max_message_size(Some(proto::MAX_MESSAGE))
            .max_frame_size(Some(proto::MAX_MESSAGE));
        // The callback's type is tungstenite's: its error, an HTTP answer, is large.
        let hosts = match &via {
            Via::Loopback => self.hosts.lock().clone(),
            other => Arc::new(other.hosts()),
        };
        let way = Way::of(&via);
        let through = way != Way::Loopback;
        // A connection of a proxy declared (`--trust-proxy`) that says whom it forwards: that client is the source.
        let proxied = matches!(via, Via::Loopback)
            && from.is_some_and(|ip| self.proxies.lock().contains(&ip));
        // The page of the browser's client (BC-1), on its own socket alone: the head of the request read first; a
        // WebSocket's goes on to tungstenite as it came, any other request is the page's. Off, nothing is read here.
        let page = if way == Way::Loopback {
            self.page.lock().clone()
        } else {
            None
        };
        let browser = page.is_some();
        // On its own socket, the head is read first (EX-0): `/.well-known/escouade` is answered without a session,
        // the page's requests go to the page, and the rest to tungstenite as it came.
        let stream: Box<dyn Io> = match way {
            Way::Tunnel | Way::Tailscale => stream,
            Way::Loopback => {
                let mut stream = stream;
                let head = tokio::select! {
                    head = tokio::time::timeout_at(deadline, read_head(&mut stream)) => head,
                    _ = cancel.notified() => {
                        log::debug!("remote API: a handshake from {source} let go for a newer one");
                        return;
                    }
                };
                match head {
                    Ok(Ok(Some(head))) if is_upgrade(&head) => Box::new(Prefixed {
                        head,
                        at: 0,
                        inner: stream,
                    }),
                    Ok(Ok(Some(head))) if is_well_known(&head) => {
                        write_answer(stream, well_known_answer(&self.well_known())).await;
                        return;
                    }
                    Ok(Ok(Some(head))) => match &page {
                        Some(page) => {
                            self.page_request(stream, &head, page, &hosts, proxied, source)
                                .await;
                            return;
                        }
                        None => Box::new(Prefixed {
                            head,
                            at: 0,
                            inner: stream,
                        }),
                    },
                    Ok(Ok(None)) => {
                        log::warn!(
                            "remote API: refused a request from {source}: its head too large"
                        );
                        let answer = Page::refusal(431, "request head too large", "");
                        write_answer(stream, answer.bytes(false)).await;
                        return;
                    }
                    Ok(Err(_)) | Err(_) => {
                        log::debug!("remote API: no request in time, or cut before it");
                        return;
                    }
                }
            }
        };
        let forwarded: Mutex<Option<std::net::IpAddr>> = Mutex::new(None);
        // A phone's token, written by its native proxy in the request (ESC-570, SR1-15): the WebView's JavaScript never
        // holds it, and says an empty one in its handshake.
        let header_token: Mutex<Option<String>> = Mutex::new(None);
        // The `Origin` of the browser's page this connection came with (BC-2): what its device's proof is bound to, and
        // the only one a browser's device pairs or proves itself from.
        let page_seen: Mutex<Option<String>> = Mutex::new(None);
        // The `Host` it came with (EX-2): the host of the address a claim signs.
        let host_seen: Mutex<Option<String>> = Mutex::new(None);
        // The callback's type is tungstenite's: its error, an HTTP answer, is large.
        #[allow(clippy::result_large_err)]
        let guard = |req: &Request, resp: Response| match guard(req, &hosts, way, browser) {
            Ok(()) => {
                if proxied {
                    *forwarded.lock() = forwarded_for(req);
                }
                *header_token.lock() = device_header(req);
                *page_seen.lock() = the_page_s(req, &hosts, way, browser);
                *host_seen.lock() = req
                    .headers()
                    .get("host")
                    .and_then(|h| h.to_str().ok())
                    .map(str::to_string);
                Ok(resp)
            }
            Err((status, why)) => {
                log::warn!("remote API: refused a connection: {why}");
                let mut refused = ErrorResponse::new(Some(why));
                *refused.status_mut() = status;
                Err(refused)
            }
        };
        let opened = tokio::select! {
            opened = tokio::time::timeout_at(
                deadline,
                tokio_tungstenite::accept_hdr_async_with_config(stream, guard, Some(config)),
            ) => opened,
            _ = cancel.notified() => {
                log::debug!("remote API: a handshake from {source} let go for a newer one");
                return;
            }
        };
        let ws = match opened {
            Ok(Ok(ws)) => ws,
            // Refused before the WebSocket (`Origin`, `Host`, form: said by `guard` in the log), or no WebSocket at all:
            // no secret guessed, nothing counted (BC9-04).
            Ok(Err(e)) => {
                if through {
                    // Said in the log of a server: what the trial in 4G looks for (a page opened in the tunnel).
                    log::info!("remote API: a connection through the phone's tunnel or Tailscale that is no WebSocket ({e})");
                } else {
                    log::debug!("remote API: handshake of the WebSocket: {e}");
                }
                return;
            }
            Err(_) => {
                log::debug!("remote API: the WebSocket did not open in time");
                return;
            }
        };
        if let Some(client) = forwarded.into_inner() {
            source = Source::forwarded(client);
        }
        let header_token = header_token.into_inner().unwrap_or_default();
        let page_seen = page_seen.into_inner();
        let host_seen = host_seen.into_inner();
        // The token of the handshake, else the one the phone's proxy wrote in the request.
        let token_of = |given: String| -> String {
            if given.is_empty() {
                header_token.clone()
            } else {
                given
            }
        };
        let (mut sink, mut stream) = ws.split();
        let said_protocols = self.services.core().host.protocols();
        // Before the handshake, the few messages of a refusal: a queue of their own, never past its bounds.
        let refuse_with = |code: &'static str,
                           error: String,
                           server_version: Option<String>,
                           update: Option<String>,
                           reason: Option<&'static str>,
                           revoked: Option<proto::Revoked>,
                           server_update: Option<proto::ServerUpdate>|
         -> Vec<Message> {
            log::warn!("remote API: refused a connection ({code}): {error}");
            let mut out = Vec::new();
            // Its protocols with its version, said as its version is (ESC-834).
            let (protocol, min_protocol) = match server_version {
                Some(_) => (
                    Some(said_protocols.protocol),
                    Some(said_protocols.min_client),
                ),
                None => (None, None),
            };
            if let Ok(text) = serde_json::to_string(&ToClient::Refused {
                code: code.into(),
                error,
                server_version,
                protocol,
                min_protocol,
                update,
                reason: reason.map(str::to_string),
                revoked,
                server_update,
            }) {
                out.push(Message::text(text));
            }
            out.push(Message::Close(Some(CloseFrame {
                code: CloseCode::Policy,
                reason: code.into(),
            })));
            out
        };
        let refuse = |code: &'static str,
                      error: String,
                      server_version: Option<String>,
                      update: Option<String>|
         -> Vec<Message> {
            refuse_with(code, error, server_version, update, None, None, None)
        };

        // The handshake: the first message, in time.
        let hello = tokio::select! {
            hello = tokio::time::timeout_at(deadline, stream.next()) => hello,
            _ = cancel.notified() => {
                log::debug!("remote API: a handshake from {source} let go for a newer one");
                return;
            }
        };
        // The protocols the client says it speaks (ESC-834): its own and the oldest of a server; none from a client of
        // before them. A minimum alone, without its own, is none.
        let spoken =
            |protocol: Option<u32>, min: Option<u32>| protocol.map(|p| (p, min.unwrap_or(p)));
        let (version, protocols, presented, asked) = match hello {
            Ok(Some(Ok(Message::Text(text)))) => match serde_json::from_str::<ToServer>(&text) {
                Ok(ToServer::Hello {
                    version,
                    token,
                    session,
                    protocol,
                    min_protocol,
                }) => (
                    version,
                    spoken(protocol, min_protocol),
                    Presented::Token(token_of(token)),
                    session,
                ),
                // A device of a key, a browser's (BC-2) or a computer's over https (EX-3): its challenge signed, or
                // refused and closed.
                Ok(ToServer::Prove {
                    version,
                    device,
                    session,
                    forget,
                    protocol,
                    min_protocol,
                    address,
                    update,
                    rotate,
                }) => {
                    let purpose = if forget {
                        super::proof::Purpose::Forget
                    } else if update.is_some() {
                        super::proof::Purpose::Update
                    } else if rotate {
                        super::proof::Purpose::Rotate
                    } else {
                        super::proof::Purpose::Connect
                    };
                    let proven = self
                        .prove(
                            &mut sink,
                            &mut stream,
                            &cancel,
                            ProofAsked {
                                purpose,
                                device: &device,
                                version: &version,
                                origin: page_seen.as_deref(),
                                address: address.as_deref(),
                                host: host_seen.as_deref(),
                                header_token: &header_token,
                                source: &source,
                            },
                        )
                        .await;
                    let device = match proven {
                        Ok(device) => device,
                        Err(NotProven::Refused { code, revoked }) => {
                            let error = if code == codes::CHALLENGE {
                                tr!(
                                    "Le défi de cette connexion n’a pas eu sa réponse à temps : nouvel essai.",
                                    "This connection's challenge was not answered in time: trying again."
                                )
                            } else {
                                tr!(
                                    "Cet appareil n’a pas prouvé qui il est : absent, inconnu ou révoqué.",
                                    "This device did not prove who it is: missing, unknown or revoked."
                                )
                            };
                            send_all(
                                &mut sink,
                                refuse_with(
                                    code,
                                    error,
                                    Some(self.services.core().host.version()),
                                    None,
                                    None,
                                    revoked,
                                    None,
                                ),
                            )
                            .await;
                            return;
                        }
                        // Let go for a newer handshake, or cut: nothing to say.
                        Err(NotProven::Gone) => return,
                    };
                    if forget {
                        // « Oublier ce serveur » (S15): the device revoked at its own demand, its proof given.
                        // It alone goes (ESC-892): the devices paired from it stay.
                        let messages = match self.devices.leave(&device.id, Some(&device.name)) {
                            Ok(gone) => {
                                self.cut(&device.id, gone.as_slice());
                                self.left(&device);
                                let mut out = Vec::new();
                                if let Ok(text) = serde_json::to_string(&ToClient::Unpaired {}) {
                                    out.push(Message::text(text));
                                }
                                out.push(Message::Close(Some(CloseFrame {
                                    code: CloseCode::Normal,
                                    reason: "unpaired".into(),
                                })));
                                out
                            }
                            Err(e) => {
                                log::error!("remote API: a device that forgot this server not revoked: {e:#}");
                                refuse(codes::TOKEN, e.to_string(), None, None)
                            }
                        };
                        send_all(&mut sink, messages).await;
                        return;
                    }
                    // « Mettre à jour le serveur » (ESC-702) by a device of a key (EX-3), its proof given.
                    if let Some(to) = update.as_deref() {
                        let messages = match self.update_for(&device, to) {
                            Ok(to) => {
                                let mut out = Vec::new();
                                if let Ok(text) =
                                    serde_json::to_string(&ToClient::UpdateAsked { to })
                                {
                                    out.push(Message::text(text));
                                }
                                out.push(Message::Close(Some(CloseFrame {
                                    code: CloseCode::Normal,
                                    reason: "update".into(),
                                })));
                                out
                            }
                            Err((code, error)) => refuse(code, error, None, None),
                        };
                        send_all(&mut sink, messages).await;
                        return;
                    }
                    // « Renouveler le certificat » (EX-0) by a device of a key (EX-3), its proof given.
                    if rotate {
                        let messages = match self.rotate_for(&device).await {
                            Ok((old, new)) => {
                                let mut out = Vec::new();
                                if let Ok(text) =
                                    serde_json::to_string(&ToClient::CertificateRotated {
                                        old,
                                        new,
                                    })
                                {
                                    out.push(Message::text(text));
                                }
                                out.push(Message::Close(Some(CloseFrame {
                                    code: CloseCode::Normal,
                                    reason: "certificate".into(),
                                })));
                                out
                            }
                            Err((code, error)) => refuse(code, error, None, None),
                        };
                        send_all(&mut sink, messages).await;
                        return;
                    }
                    (
                        version,
                        spoken(protocol, min_protocol),
                        Presented::Key(device),
                        session,
                    )
                }
                // The claim of a new server (EX-2): its first device and its token, or why not; closed either way.
                Ok(ToServer::Claim {
                    version: _,
                    address,
                    name,
                    key,
                    code,
                    desk,
                    setup,
                    protocol: _,
                    min_protocol: _,
                }) => {
                    let asked = ClaimAsked {
                        address: &address,
                        name: &name,
                        key: key.as_deref(),
                        code: code.as_deref(),
                        desk: desk.as_deref(),
                        setup,
                        host: host_seen.as_deref(),
                        source: &source,
                    };
                    let messages = match self
                        .claim_asked(&mut sink, &mut stream, &cancel, asked)
                        .await
                    {
                        Ok((device, token)) => {
                            let mut out = Vec::new();
                            if let Ok(text) = serde_json::to_string(&ToClient::Paired {
                                device,
                                token,
                                key: None,
                            }) {
                                out.push(Message::text(text));
                            }
                            out.push(Message::Close(Some(CloseFrame {
                                code: CloseCode::Normal,
                                reason: "claimed".into(),
                            })));
                            out
                        }
                        Err(Some((reason, error))) => refuse_with(
                            codes::CLAIM,
                            error,
                            Some(self.services.core().host.version()),
                            None,
                            Some(reason),
                            None,
                            None,
                        ),
                        Err(None) => return,
                    };
                    send_all(&mut sink, messages).await;
                    return;
                }
                // A new device's code, in place of the handshake (ESC-514): its token, or why not; closed either way.
                Ok(ToServer::Pair {
                    code,
                    name,
                    key,
                    public_key,
                    browser: browser_name,
                    scope: browser_scope,
                    desk,
                }) => {
                    let tunnel = matches!(via, Via::Tunnel(_));
                    // A computer's key, over https (EX-3): never with a phone's or a browser's, never from a page nor
                    // through the phone's tunnel; read before the code is, a key that is none leaves the code waiting.
                    let desk = match desk {
                        None => Ok(None),
                        Some(_) if key.is_some() || public_key.is_some() => {
                            Err("a computer's key with a phone's or a browser's")
                        }
                        Some(_) if tunnel || page_seen.is_some() => {
                            Err("a computer's key through the phone's tunnel or from a page")
                        }
                        Some(text) => match super::claim::OwnerKey::parse(&text) {
                            Some(k) => Ok(Some(super::devices::DeskKey {
                                public_key: k.line(),
                            })),
                            None => Err("a computer's key that is none"),
                        },
                    };
                    let desk = match desk {
                        Ok(d) => d,
                        Err(why) => {
                            self.failed(&source);
                            log::warn!("remote API: pairing refused from {source}: {why}");
                            send_all(
                                &mut sink,
                                refuse_with(
                                    codes::PAIRING,
                                    tr!(
                                        "La clé de ce poste est illisible : mets Escouade à jour.",
                                        "This computer's key is unreadable: update Escouade."
                                    ),
                                    None,
                                    None,
                                    Some("key"),
                                    None,
                                    None,
                                ),
                            )
                            .await;
                            return;
                        }
                    };
                    // A browser's key (BC-2): from the browser's page alone, of the form of a key of P-256, never with
                    // a phone's; read before the code is, a key that is none leaves the code waiting.
                    let browser_key = match public_key {
                        None => Ok(None),
                        Some(public_key) => match page_seen.as_deref() {
                            Some(origin)
                                if key.is_none() && super::proof::valid_key(&public_key) =>
                            {
                                Ok(Some(super::devices::BrowserKey {
                                    public_key,
                                    name: browser_name_of(browser_name.as_deref()),
                                    origin: origin.to_string(),
                                }))
                            }
                            Some(_) => Err("the browser's key is not one"),
                            None => Err("a browser's key, not from the browser's page"),
                        },
                    };
                    let browser_key = match browser_key {
                        Ok(k) => k,
                        Err(why) => {
                            self.failed(&source);
                            log::warn!("remote API: pairing refused from {source}: {why}");
                            send_all(
                                &mut sink,
                                refuse_with(
                                    codes::PAIRING,
                                    tr!(
                                        "La clé de ce navigateur est illisible, ou ne vient pas de la page d’Escouade.",
                                        "This browser's key is unreadable, or does not come from Escouade's page."
                                    ),
                                    None,
                                    None,
                                    Some("key"),
                                    None,
                                    None,
                                ),
                            )
                            .await;
                            return;
                        }
                    };
                    let messages = match self.pair(
                        &code,
                        &name,
                        key.as_deref(),
                        browser_key.map(|k| (k, browser_scope.unwrap_or_default())),
                        desk,
                        tunnel,
                        &source,
                    ) {
                        Ok((device, token, key)) => {
                            // Through the phone's tunnel: its peer belongs to this device from now on.
                            if let Via::Tunnel(peer) = &via {
                                peer.paired(&device.id);
                            }
                            let mut out = Vec::new();
                            if let Ok(text) =
                                serde_json::to_string(&ToClient::Paired { device, token, key })
                            {
                                out.push(Message::text(text));
                            }
                            out.push(Message::Close(Some(CloseFrame {
                                code: CloseCode::Normal,
                                reason: "paired".into(),
                            })));
                            out
                        }
                        Err((code, error, reason)) => {
                            refuse_with(code, error, None, None, reason, None, None)
                        }
                    };
                    send_all(&mut sink, messages).await;
                    return;
                }
                // A computer asks the server's update (ESC-702): its token, its scope; closed either way.
                Ok(ToServer::UpdateServer { token, version }) => {
                    let messages = match self.update_asked(&token_of(token), &version, &source) {
                        Ok(to) => {
                            let mut out = Vec::new();
                            if let Ok(text) = serde_json::to_string(&ToClient::UpdateAsked { to }) {
                                out.push(Message::text(text));
                            }
                            out.push(Message::Close(Some(CloseFrame {
                                code: CloseCode::Normal,
                                reason: "update".into(),
                            })));
                            out
                        }
                        Err((code, error)) => refuse(code, error, None, None),
                    };
                    send_all(&mut sink, messages).await;
                    return;
                }
                // A computer renews the server's own certificate (EX-0): its token, its scope; closed either way.
                Ok(ToServer::RotateCertificate { token }) => {
                    let messages = match self.rotate_asked(&token_of(token), &source).await {
                        Ok((old, new)) => {
                            let mut out = Vec::new();
                            if let Ok(text) =
                                serde_json::to_string(&ToClient::CertificateRotated { old, new })
                            {
                                out.push(Message::text(text));
                            }
                            out.push(Message::Close(Some(CloseFrame {
                                code: CloseCode::Normal,
                                reason: "certificate".into(),
                            })));
                            out
                        }
                        Err((code, error)) => refuse(code, error, None, None),
                    };
                    send_all(&mut sink, messages).await;
                    return;
                }
                // A device that forgets this server (ESC-537): its token revoked; closed either way.
                Ok(ToServer::Unpair { token }) => {
                    let messages = match self.unpair(&token_of(token), &via) {
                        Some(_) => {
                            let mut out = Vec::new();
                            if let Ok(text) = serde_json::to_string(&ToClient::Unpaired {}) {
                                out.push(Message::text(text));
                            }
                            out.push(Message::Close(Some(CloseFrame {
                                code: CloseCode::Normal,
                                reason: "unpaired".into(),
                            })));
                            out
                        }
                        None => {
                            self.failed(&source);
                            refuse(
                                codes::TOKEN,
                                tr!(
                                    "Jeton d’appareil absent, inconnu ou révoqué.",
                                    "Device token missing, unknown or revoked."
                                ),
                                None,
                                None,
                            )
                        }
                    };
                    send_all(&mut sink, messages).await;
                    return;
                }
                _ => {
                    // A first message of another form: no secret guessed, nothing counted (BC9-04).
                    log::warn!(
                        "remote API: refused a handshake from {source}: a first message of another form"
                    );
                    send_all(
                        &mut sink,
                        refuse(codes::HANDSHAKE, handshake_text(), None, None),
                    )
                    .await;
                    return;
                }
            },
            _ => {
                log::warn!(
                    "remote API: refused a handshake from {source}: no first message of text"
                );
                send_all(
                    &mut sink,
                    refuse(codes::HANDSHAKE, handshake_text(), None, None),
                )
                .await;
                return;
            }
        };
        let core = self.services.core().clone();
        let server_version = core.host.version();
        let server_protocols = core.host.protocols();
        // A device paired or revoked by another process meanwhile (`escouade-server pair`, `devices revoke`).
        self.devices.refresh();
        // The device presented: by its token, or a browser's by its proof (BC-2), never found by a token.
        let (found, token) = match presented {
            Presented::Token(token) => (self.devices.find(&token), token),
            Presented::Key(device) => (self.devices.keyed(&device.id), String::new()),
        };
        let refused = if let Err(e) = core.locks.read().check_remote_api() {
            Err(refuse(codes::POLICY, e.to_string(), None, None))
        } else if let Some(device) = found {
            // The token (or the browser's proof) and the tunnel first, as before the protocols: a client's protocol is
            // read only from a device known through its own way (ESC-834), and opens nothing more.
            if let Some(bound) = match &via {
                Via::Tunnel(peer) => peer.device().filter(|d| *d != device.id),
                _ => None,
            } {
                // Through a peer of another device: its key and this token are not the same phone's.
                self.failed(&source);
                log::warn!(
                    "remote API: the token of « {} » through the tunnel's peer of another device ({bound})",
                    device.name
                );
                Err(refuse(
                    codes::TOKEN,
                    tr!(
                        "Jeton d’appareil absent, inconnu ou révoqué.",
                        "Device token missing, unknown or revoked."
                    ),
                    None,
                    None,
                ))
            } else if let Some(update) =
                proto::verdict(server_protocols, &server_version, &version, protocols)
            {
                // Before any command (ESC-834): a client and a server go together by their protocols; a client of
                // before them, by the same version alone.
                log::info!(
                    "remote API: « {} » at {version} (protocol {}) refused by this server at {server_version} \
                     (protocols {} to {}): the {update} to update",
                    device.name,
                    protocols.map_or("none".to_string(), |(p, min)| format!("{p}, servers from {min}")),
                    server_protocols.min_client,
                    server_protocols.protocol,
                );
                let newer = update == proto::UPDATE_SERVER;
                // A client newer by its protocol knocked: the server looks for its update at once (ESC-702).
                if newer {
                    if let Some(u) = core.server_update.get() {
                        u.poke();
                    }
                }
                // How to put the server at the client's version (ESC-515), for the client to offer it.
                let server_update = newer.then(|| {
                    proto::server_update(
                        &version,
                        crate::server::status::supervisor()
                            == Some(crate::server::status::Supervisor::Docker),
                    )
                });
                Err(refuse_with(
                    codes::VERSION,
                    version_text(&server_version, &version, update),
                    Some(server_version.clone()),
                    Some(update.to_string()),
                    None,
                    None,
                    server_update,
                ))
            } else {
                Ok(device)
            }
        } else {
            self.failed(&source);
            // A device revoked says so, when and by whom (ESC-537): « Ce poste n'est plus appairé ».
            let revoked = self.devices.revoked(&token);
            // Its version said (ESC-537): a client not paired yet learns that Escouade answers, and which.
            Err(refuse_with(
                codes::TOKEN,
                tr!(
                    "Jeton d’appareil absent, inconnu ou révoqué.",
                    "Device token missing, unknown or revoked."
                ),
                Some(server_version.clone()),
                None,
                None,
                revoked,
                None,
            ))
        };
        let device = match refused {
            Ok(device) => device,
            Err(messages) => {
                send_all(&mut sink, messages).await;
                return;
            }
        };
        // Room for it: the device's connections, and all; a device's first has the places kept for it (ESC-654).
        let client = Client::Remote(self.next.fetch_add(1, Ordering::Relaxed));
        let n = match client {
            Client::Remote(n) => n,
            Client::Window => 0,
        };
        let room = {
            let mut live = self.live.lock();
            let of_device = live.values().filter(|c| c.device == device.id).count();
            let total = if of_device == 0 {
                self.limits.total + self.limits.reserve
            } else {
                self.limits.total
            };
            if of_device >= self.limits.per_device || live.len() >= total {
                Err((of_device, live.len()))
            } else {
                let (session, resumed) =
                    self.sessions
                        .open(&device.id, asked.as_deref(), Instant::now());
                let conn = Arc::new(Conn {
                    client: client.clone(),
                    device: device.id.clone(),
                    scope: device.scope,
                    session,
                    sessions: self.sessions.clone(),
                    outbox: Outbox::new(self.limits.queue),
                    lanes: Lanes::new(Arc::new(Running::default())),
                    in_flight: AtomicUsize::new(0),
                    limit: self.limits.in_flight,
                    kicked: Notify::new(),
                    ended: tokio::sync::watch::channel(false).0,
                });
                live.insert(n, conn.clone());
                Ok((conn, resumed))
            }
        };
        match room {
            Ok((conn, resumed)) => {
                self.handshake_over(id);
                // Revoked between its token read and its place taken: put out as the revocation puts the others.
                if !self.devices.holds(&device.id) {
                    conn.kicked.notify_one();
                }
                self.serve(conn, resumed, &device, sink, stream).await;
            }
            Err((of_device, all)) => {
                send_all(
                    &mut sink,
                    refuse(
                        codes::TOO_MANY,
                        tr!(
                            "Trop de connexions : {of_device} de cet appareil, {all} en tout.",
                            "Too many connections: {of_device} of this device, {all} in all."
                        ),
                        None,
                        None,
                    ),
                )
                .await
            }
        }
    }

    /// The connection `conn`, its handshake passed: served until it ends.
    async fn serve(
        self: &Arc<Self>,
        conn: Arc<Conn>,
        resumed: bool,
        device: &super::devices::Device,
        mut sink: WsSink,
        mut stream: WsStream,
    ) {
        let core = self.services.core().clone();
        let client = conn.client.clone();
        self.devices.seen(&device.id);
        log::info!(
            "remote API: device « {} » connected ({}{})",
            device.name,
            client.label(),
            if resumed { ", session resumed" } else { "" }
        );
        let writer_conn = conn.clone();
        let writer = tokio::spawn(async move {
            while let Some(message) = writer_conn.outbox.next().await {
                let closing = matches!(message, Message::Close(_));
                if sink.send(message).await.is_err() {
                    break;
                }
                writer_conn.outbox.sent();
                if closing {
                    break;
                }
            }
            let _ = tokio::time::timeout(Duration::from_secs(2), sink.close()).await;
        });
        conn.send(&ToClient::Welcome {
            version: core.host.version(),
            client: client.label(),
            device: device.name.clone(),
            session: conn.session.clone(),
            resumed,
            desk: super::list::COMMANDS
                .iter()
                .filter(|c| c.class == super::Class::Desk)
                .map(|c| c.name.to_string())
                .collect(),
            secrets_in_file: core.host.secrets_in_file(),
            machine: core.host.machine(),
            missed: if resumed {
                self.sessions.missed(&conn.session, core.hub.emitted())
            } else {
                None
            },
            protocol: core.host.protocols().protocol,
            min_protocol: core.host.protocols().min_client,
            served: Some(served_to(conn.scope)),
        });
        // Its last connection closed with too much left unread (ESC-99): what waited went with it, never sent again;
        // the client reads the state again, and asks again what it still wants.
        if resumed && self.sessions.take_overflow(&conn.session) {
            conn.send(&ToClient::Resync {});
        }
        // What the host publishes (a process without a window), pushed as it comes.
        let host_events = core.host.events().map(|mut events| {
            let conn = Arc::downgrade(&conn);
            tokio::spawn(async move {
                while let Some(event) = events.recv().await {
                    let Some(conn) = conn.upgrade() else { break };
                    match serde_json::to_string(&ToClient::Host {
                        event: serde_json::to_value(&event).unwrap_or_default(),
                    }) {
                        Ok(text) => conn.push(Message::text(text), Lane::State),
                        Err(e) => log::warn!("remote API: a host event not written: {e}"),
                    }
                }
            })
        });

        // The raw bodies received, waiting for their call.
        let mut bodies: HashMap<u64, Vec<u8>> = HashMap::new();
        let mut watch = tokio::time::interval(Duration::from_millis(500));
        let mut slow = None;
        loop {
            tokio::select! {
                _ = conn.kicked.notified() => break,
                _ = watch.tick() => {
                    if let Some(why) = conn.outbox.stuck(Instant::now()) {
                        slow = Some(why);
                        break;
                    }
                }
                message = stream.next() => match message {
                    None | Some(Ok(Message::Close(_))) => break,
                    Some(Err(e)) => {
                        log::warn!("remote API: {} closed: {e}", client.label());
                        break;
                    }
                    Some(Ok(Message::Text(text))) => match serde_json::from_str::<ToServer>(&text) {
                        Ok(ToServer::Call { id, cmd, args, body, headers }) => {
                            let body = match body {
                                None => None,
                                Some(len) => match raw_body(&mut bodies, id, len, &headers) {
                                    Ok(body) => Some(body),
                                    Err(why) => {
                                        conn.in_flight.fetch_add(1, Ordering::AcqRel);
                                        conn.answer(id, Err(Failure::refused(codes::TOO_LARGE, why)));
                                        continue;
                                    }
                                },
                            };
                            self.dispatch(&conn, id, &cmd, args, body)
                        }
                        // The way there and back (ESC-537): answered at once, before any call that waits.
                        Ok(ToServer::Ping { id }) => conn.send(&ToClient::Pong { id }),
                        Ok(ToServer::Resume { channels }) if channels.len() <= proto::MAX_RESUME => {
                            for r in channels {
                                match conn.sessions.find(&conn.session, &conn.device, r.channel) {
                                    Some(replay) => replay.resume(
                                        r.after,
                                        Box::new(TermSink::new(&conn, r.channel, true)),
                                    ),
                                    None => conn.send(&ToClient::Resumed {
                                        channel: r.channel,
                                        ended: false,
                                        gone: true,
                                    }),
                                }
                            }
                        }
                        _ => conn.send(&ToClient::Error {
                            code: codes::BAD_MESSAGE.into(),
                            error: "not a message of the remote API".into(),
                        }),
                    },
                    Some(Ok(Message::Binary(bytes))) => {
                        // The sound of a call from the car (CAR-3): to its call, never kept.
                        if let Some((Frame::Voice, channel, packet)) = proto::read_frame(&bytes) {
                            match u32::try_from(channel) {
                                Ok(n) => core.car_voice_feed(&device.id, n, packet),
                                Err(_) => conn.send(&ToClient::Error {
                                    code: codes::BAD_MESSAGE.into(),
                                    error: "a channel past 32 bits".into(),
                                }),
                            }
                            continue;
                        }
                        if let Err(why) = body_part(&mut bodies, &bytes, &self.limits) {
                            conn.send(&ToClient::Error {
                                code: codes::TOO_LARGE.into(),
                                error: why,
                            });
                        }
                    }
                    Some(Ok(_)) => {}
                },
            }
        }

        // Its calls under way let go, those waiting on its lanes never run (ESC-654).
        conn.ended.send_replace(true);
        // Counted before it leaves the live ones: who sees it gone sees why.
        self.counts
            .peak_queued
            .fetch_max(conn.outbox.peak(), Ordering::Relaxed);
        if slow.is_some() {
            self.counts.closed_slow.fetch_add(1, Ordering::Relaxed);
        }
        if let Some(task) = host_events {
            task.abort();
        }
        self.live.lock().retain(|_, c| !Arc::ptr_eq(c, &conn));
        self.sessions
            .note_seen(&conn.session, core.hub.emitted().max(1));
        if slow == Some(super::outbox::TOO_MUCH) {
            self.sessions.note_overflow(&conn.session);
        }
        self.sessions.leave(&conn.session, Instant::now());
        core.forget_client(&client);
        if let Some(why) = slow {
            // It reads nothing: its queue is let go, the close said if it ever reads again, and the socket closed
            // whatever it does.
            log::warn!(
                "remote API: device « {} » closed ({}): {why} ({} bytes waiting)",
                device.name,
                client.label(),
                conn.outbox.waiting()
            );
            conn.outbox.finish(None);
            writer.abort();
        } else {
            conn.outbox.finish(Some(Message::Close(Some(CloseFrame {
                code: CloseCode::Normal,
                reason: "".into(),
            }))));
            log::info!(
                "remote API: device « {} » disconnected ({})",
                device.name,
                client.label()
            );
            let _ = tokio::time::timeout(Duration::from_secs(5), writer).await;
        }
        drop(conn);
    }

    /// The call `id` of the command `name`, run as the IPC runs it, on its lane; its answer sent back.
    fn dispatch(
        &self,
        conn: &Arc<Conn>,
        id: u64,
        name: &str,
        args: serde_json::Map<String, serde_json::Value>,
        body: Option<RawBody>,
    ) {
        // Every path below answers once, which counts it out.
        if conn.in_flight.fetch_add(1, Ordering::AcqRel) >= conn.limit {
            return conn.answer(
                id,
                Err(Failure::refused(
                    codes::BUSY,
                    tr!(
                        "Trop d’appels en attente de réponse sur cette connexion ({n}).",
                        "Too many calls waiting for their answer on this connection ({n}).",
                        n = conn.limit
                    ),
                )),
            );
        }
        let Some(command) = super::find(name) else {
            return conn.answer(
                id,
                Err(Failure::refused(
                    codes::UNKNOWN_COMMAND,
                    format!("Command {} not found", shown(name)),
                )),
            );
        };
        // The device's scope first (ESC-570, SR1-01), whatever the command's class: a phone never reaches a computer's
        // command, served or not.
        if !conn.scope.allows(command.scope) {
            log::warn!(
                "remote API: {} ({}) asked {}, refused: a command of a computer",
                conn.client.label(),
                conn.scope.as_str(),
                command.name
            );
            return conn.answer(
                id,
                Err(Failure::refused(
                    codes::SCOPE,
                    tr!(
                        "Un téléphone n’a pas accès à {name} : il répond, il ne touche ni au terminal, ni aux fichiers, ni aux secrets, ni aux plugins, ni aux appareils, ni au réseau.",
                        "A phone has no access to {name}: it answers, it touches neither the terminal, nor the files, the secrets, the plugins, the devices or the network.",
                        name = command.name
                    ),
                )),
            );
        }
        if !command.class.served() {
            log::info!(
                "remote API: {} asked {}, refused ({})",
                conn.client.label(),
                command.name,
                match command.class {
                    super::Class::Desk => "the desktop's",
                    _ => "not served yet",
                }
            );
            return conn.answer(id, Err(refusal(command)));
        }
        let call = Call {
            command: command.name,
            args,
            services: self.services.clone(),
            channels: Arc::new(ConnChannels(conn.clone())),
            body,
        };
        let reply = (command.call)(call);
        let (done, client, device) = (conn.clone(), conn.client.clone(), conn.device.clone());
        let name = command.name;
        let panicked = move || {
            Err(Failure::refused(
                codes::PANICKED,
                format!("{name}: the command panicked"),
            ))
        };
        match reply {
            Reply::Refused(why) => conn.answer(
                id,
                Err(Failure::refused(
                    codes::UNAVAILABLE,
                    format!("{name} is not served at a distance ({why})"),
                )),
            ),
            // A call waiting on its lane once its connection ended never runs; one under way goes to its end, its answer
            // to no one (a thread is not stopped from outside) (ESC-654).
            Reply::Blocking(job) => conn.lanes.submit(
                lane_of(name),
                Box::new(move || {
                    if *done.ended.borrow() {
                        return;
                    }
                    let out = std::panic::catch_unwind(AssertUnwindSafe(|| {
                        super::as_caller(client, device, job)
                    }))
                    .unwrap_or_else(|_| panicked());
                    done.answer(id, out);
                }),
            ),
            // A future is let go when its connection ends: closed, its device revoked (ESC-654).
            Reply::Future(future) => conn.lanes.submit(
                lane_of(name),
                Box::new(move || {
                    let mut ended = done.ended.subscribe();
                    if *ended.borrow() {
                        return;
                    }
                    // Started in its turn on its lane, as the IPC starts it; it runs on the runtime.
                    tokio::runtime::Handle::current().spawn(async move {
                        let call = AssertUnwindSafe(super::scoped_caller(client, device, future))
                            .catch_unwind();
                        tokio::select! {
                            out = call => done.answer(id, out.unwrap_or_else(|_| panicked())),
                            _ = ended.wait_for(|ended| *ended) => {
                                log::info!("remote API: {name} let go, its connection ended");
                            }
                        }
                    });
                }),
            ),
        }
    }
}

/// A device paired: it, the token to answer (empty for a phone, which derives it), and the core's public half of a
/// phone's pairing (ESC-570).
type Paired = (super::devices::Device, String, Option<String>);

/// What a claim asks (EX-2): the address it signs, the device's name, the owner's key or the claim code, the `Host`
/// of its request, its source.
struct ClaimAsked<'a> {
    address: &'a str,
    name: &'a str,
    key: Option<&'a str>,
    code: Option<&'a str>,
    /// The computer's key its device will prove itself by over https (EX-3): no token then.
    desk: Option<&'a str>,
    /// The claim by the setup key (ESC-977).
    setup: bool,
    host: Option<&'a str>,
    source: &'a Source,
}

/// The fingerprint of the own certificate the API of each data folder serves (EX-2), None when it serves none: the
/// pairing code and its QR carry its short form.
type ServedFingerprints = HashMap<std::path::PathBuf, Option<escouade_cert::Fingerprint>>;

fn served_fp() -> &'static Mutex<ServedFingerprints> {
    static SERVED: std::sync::OnceLock<Mutex<ServedFingerprints>> = std::sync::OnceLock::new();
    SERVED.get_or_init(|| Mutex::new(HashMap::new()))
}

fn set_served_fingerprint(
    data: Option<&std::path::Path>,
    fingerprint: Option<escouade_cert::Fingerprint>,
) {
    if let Some(data) = data {
        served_fp().lock().insert(data.to_path_buf(), fingerprint);
    }
}

/// The fingerprint of the own certificate of the data folder `data` (EX-2): the one its API serves in this process,
/// else, from another process beside the server (`escouade-server pair`), the one its folder `tls/` holds while its
/// key is there (a certificate given erases it).
pub fn fingerprint_for(data: &std::path::Path) -> Option<escouade_cert::Fingerprint> {
    use escouade_cert::own;
    if let Some(served) = served_fp().lock().get(data) {
        return *served;
    }
    let dir = data.join(own::DIR);
    dir.join(own::KEY_FILE)
        .is_file()
        .then(|| own::fingerprint_of_pem_file(&dir.join(own::CERT_FILE)).ok())
        .flatten()
}

/// The device a handshake presents: by its token, or a browser's device by its proof (BC-2), already checked.
enum Presented {
    Token(String),
    Key(super::devices::Device),
}

/// Why a browser's device was not proven: refused (its code: `token`, or `challenge` for a challenge not answered in
/// time; the trace of its revocation, when it was revoked), or its
/// connection gone (cut, or let go for a newer handshake), with nothing to say.
enum NotProven {
    Refused {
        code: &'static str,
        revoked: Option<proto::Revoked>,
    },
    Gone,
}

/// What a proof is asked for: its purpose, the device, the client's version, the origin of the page the connection
/// came with, the token a phone's proxy wrote (none here), the source.
struct ProofAsked<'a> {
    purpose: super::proof::Purpose,
    device: &'a str,
    version: &'a str,
    origin: Option<&'a str>,
    /// The address a computer's device reached (EX-3), and the request's `Host`.
    address: Option<&'a str>,
    host: Option<&'a str>,
    header_token: &'a str,
    source: &'a Source,
}

/// The browser's name as the page says it, printable, 32 characters at most (« Navigateur » when none).
fn browser_name_of(given: Option<&str>) -> String {
    let name: String = given
        .unwrap_or("")
        .chars()
        .filter(|c| !c.is_control())
        .take(32)
        .collect();
    if name.trim().is_empty() {
        tr!("Navigateur", "Browser")
    } else {
        name.trim().to_string()
    }
}

/// The handshake of this number over, whatever its end: its place is free.
struct HandshakeOver(Arc<RemoteApi>, u64);

impl Drop for HandshakeOver {
    fn drop(&mut self) {
        self.0.handshake_over(self.1);
    }
}

/// `times` keeps those of the last minute alone.
fn within_a_minute(times: &mut VecDeque<Instant>, now: Instant) {
    while times
        .front()
        .is_some_and(|t| now.duration_since(*t) >= Duration::from_secs(60))
    {
        times.pop_front();
    }
}

/// What a connection runs on: a TCP connection of the loopback or of Tailscale, or one of the phone's tunnel.
pub trait Io: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + 'static {}
impl<T: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + 'static> Io for T {}

type WsSink =
    futures_util::stream::SplitSink<tokio_tungstenite::WebSocketStream<Box<dyn Io>>, Message>;
type WsStream = futures_util::stream::SplitStream<tokio_tungstenite::WebSocketStream<Box<dyn Io>>>;

/// The few messages of a refusal, before the connection closes: 2 s each at most.
async fn send_all(sink: &mut WsSink, messages: Vec<Message>) {
    for m in messages {
        if tokio::time::timeout(Duration::from_secs(2), sink.send(m))
            .await
            .map_or(true, |r| r.is_err())
        {
            break;
        }
    }
}

/// A part of a raw body (`Frame::Body`): added to the body of its call, within the bounds.
fn body_part(
    bodies: &mut HashMap<u64, Vec<u8>>,
    bytes: &[u8],
    limits: &Limits,
) -> std::result::Result<(), String> {
    let Some((Frame::Body, id, part)) = proto::read_frame(bytes) else {
        return Err("a client's binary message is a part of a raw body (Frame::Body)".into());
    };
    let waiting: usize = bodies.values().map(Vec::len).sum();
    if !bodies.contains_key(&id) && bodies.len() >= limits.bodies {
        return Err(format!("more than {} raw bodies waiting", limits.bodies));
    }
    let body = bodies.entry(id).or_default();
    if body.len() + part.len() > proto::MAX_BODY || waiting + part.len() > limits.body_bytes {
        bodies.remove(&id);
        return Err(format!(
            "a raw body past {} MB, or too many waiting",
            proto::MAX_BODY >> 20
        ));
    }
    body.extend_from_slice(part);
    Ok(())
}

/// The raw body of the call `id`, of `len` bytes, received before it, with its headers.
fn raw_body(
    bodies: &mut HashMap<u64, Vec<u8>>,
    id: u64,
    len: u64,
    headers: &serde_json::Map<String, serde_json::Value>,
) -> std::result::Result<RawBody, String> {
    let bytes = bodies.remove(&id).unwrap_or_default();
    if bytes.len() as u64 != len {
        return Err(format!(
            "the raw body is {} bytes, its call says {len}",
            bytes.len()
        ));
    }
    if headers.len() > proto::MAX_HEADERS {
        return Err(format!("more than {} headers", proto::MAX_HEADERS));
    }
    let mut map = tauri::http::HeaderMap::new();
    for (name, value) in headers {
        let value = value.as_str().ok_or("a header that is not a text")?;
        if name.len() > proto::MAX_HEADER_NAME || value.len() > proto::MAX_HEADER_VALUE {
            return Err("a header too long".into());
        }
        let name = tauri::http::HeaderName::from_bytes(name.as_bytes())
            .map_err(|_| "a header's name that is not one".to_string())?;
        let value = tauri::http::HeaderValue::from_str(value)
            .map_err(|_| "a header's value that is not one".to_string())?;
        map.insert(name, value);
    }
    Ok(RawBody {
        bytes,
        headers: map,
    })
}

/// Why the command `command`, not served, is refused.
fn refusal(command: &super::Command) -> Failure {
    let name = command.name;
    match command.class {
        super::Class::Desk => Failure::refused(
            codes::DESK_ONLY,
            tr!(
                "« {name} » est une commande du poste : elle ne se sert pas à distance.",
                "“{name}” is a command of the desktop: it is not served at a distance."
            ),
        ),
        _ => Failure::refused(
            codes::NOT_SERVED_YET,
            tr!(
                "« {name} » change de machine en mode serveur : pas encore servie à distance.",
                "“{name}” changes machines in server mode: not served at a distance yet."
            ),
        ),
    }
}

/// The commands a device of `scope` may call at a distance (ESC-834, the `welcome`'s `served`): those of the list served
/// here, within its scope; what `dispatch` would refuse by its scope or its class is not among them.
pub fn served_to(scope: super::Scope) -> Vec<String> {
    super::list::COMMANDS
        .iter()
        .filter(|c| c.class.served() && scope.allows(c.scope))
        .map(|c| c.name.to_string())
        .collect()
}

fn handshake_text() -> String {
    tr!(
        "Le premier message doit être la poignée de main (version et jeton), dans les {} s.",
        "The first message must be the handshake (version and token), within {} s.",
        proto::HELLO_WAIT.as_secs()
    )
}

/// « Le serveur est en 2.3.0, ce client en 2.2.1 : mettre à jour le client. »
pub fn version_text(server: &str, client: &str, update: &str) -> String {
    let (server, client) = (shown(server), shown(client));
    if update == "client" {
        tr!(
            "Le serveur est en {server}, ce client en {client} : mettre à jour le client.",
            "The server runs {server}, this client {client}: update the client."
        )
    } else {
        tr!(
            "Le serveur est en {server}, ce client en {client} : mettre à jour le serveur.",
            "The server runs {server}, this client {client}: update the server."
        )
    }
}

/// The request that opens the WebSocket, before it opens: its path, a `Host` of the loopback, no `Origin` but
/// Escouade's own window's (and, through the tunnel or Tailscale, the phone app's: [`Way::origins`]); a single `Host`
/// and `Origin`, and the authority of an absolute URI the `Host`'s. Else its HTTP status and why (shown in the log: no
/// secret there). With the browser's page served (`browser`, on the loopback's way alone), the page's `Origin` too
/// ([`page_origin`]).
fn guard(
    req: &Request,
    hosts: &[String],
    way: Way,
    browser: bool,
) -> std::result::Result<(), (tauri::http::StatusCode, String)> {
    use tauri::http::StatusCode;
    if req.uri().path() != proto::PATH {
        return Err((
            StatusCode::NOT_FOUND,
            format!("path {}", shown(req.uri().path())),
        ));
    }
    names(req, hosts, way, browser)
}

/// The names a request gives, the WebSocket's as the page's: a single `Host` and `Origin`, the authority of an
/// absolute URI the `Host`'s, a `Host` of the loopback (or of `hosts`), an `Origin` of Escouade's own (and of the page,
/// with `browser`).
fn names(
    req: &Request,
    hosts: &[String],
    way: Way,
    browser: bool,
) -> std::result::Result<(), (tauri::http::StatusCode, String)> {
    use tauri::http::StatusCode;
    // One name alone: a `Host` or an `Origin` given twice, a proxy and this server might each read another (ESC-688).
    for name in ["host", "origin"] {
        if req.headers().get_all(name).iter().nth(1).is_some() {
            return Err((
                StatusCode::BAD_REQUEST,
                format!("more than one {name} header"),
            ));
        }
    }
    let host = req
        .headers()
        .get("host")
        .and_then(|h| h.to_str().ok())
        .unwrap_or("");
    // An absolute URI names the server too: the same as its `Host`, or refused.
    if let Some(authority) = req.uri().authority() {
        if !authority.as_str().eq_ignore_ascii_case(host) {
            return Err((
                StatusCode::BAD_REQUEST,
                format!(
                    "an absolute URI of another authority ({}) than its Host ({})",
                    shown(authority.as_str()),
                    shown(host)
                ),
            ));
        }
    }
    // Every way takes the loopback and the names asked for in so many words (on the loopback, `--allow-host`; through
    // the tunnel or Tailscale, the address the phone reached). The `Host` is a guard against DNS rebinding: a web page
    // whose name is made to point at this API sends that name, never an address of the loopback (a browser writes the
    // name of the URL it opened, and a URL of `127.0.0.1` reaches its own machine, not this API). So a `Host` of the
    // loopback through the tunnel or Tailscale is no page's rebinding: it is the phone app's local proxy, which kept the
    // `Host` of its WebView (`127.0.0.1:<its port>`) up to its 1.0 (ESC-97), and which passes nothing on without the
    // session's secret in the path; only the paired peer reaches the tunnel, and a page of any origin is still refused
    // below (`Way::origins`: the phone app's alone).
    let host_ok = loopback_host(host) || allowed_host(host, hosts);
    if !host_ok {
        return Err((
            StatusCode::FORBIDDEN,
            format!("a Host that is not the loopback ({})", shown(host)),
        ));
    }
    if let Some(origin) = req.headers().get("origin") {
        let origin = origin.to_str().unwrap_or("");
        let the_page = browser && way == Way::Loopback && page_origin(origin, host, hosts);
        if !proto::ORIGINS.contains(&origin) && !way.origins().contains(&origin) && !the_page {
            return Err((
                StatusCode::FORBIDDEN,
                format!("the Origin of a web page ({})", shown(origin)),
            ));
        }
    }
    Ok(())
}

/// Where a connection comes from, as its failures are counted (SR1-04): its key (the address of the other end, the
/// client a declared proxy forwards, the tunnel's peer: every phone has its own), and whether it is this machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Source {
    key: String,
    reach: Reach,
}

/// Whether a source is this machine (the loopback: its window, its command line, a client through a tunnel) or anywhere
/// else (the tunnel, Tailscale, the network of `--listen`, a client behind a proxy): the wrong pairing codes from
/// elsewhere are bounded apart, and never refuse those of this machine (SR1-04).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reach {
    Here,
    Elsewhere,
}

impl Source {
    fn of(via: &Via, from: Option<std::net::IpAddr>) -> Self {
        let (key, reach) = match (via, from) {
            (Via::Tunnel(peer), _) => (format!("peer {}", peer.label()), Reach::Elsewhere),
            (Via::Loopback, Some(ip)) if ip.is_loopback() => (ip.to_string(), Reach::Here),
            (_, Some(ip)) => (ip.to_string(), Reach::Elsewhere),
            (Via::Loopback, None) => (Ipv4Addr::LOCALHOST.to_string(), Reach::Here),
            (Via::Tailscale(_), None) => ("tailscale".to_string(), Reach::Elsewhere),
        };
        Self { key, reach }
    }

    /// The client a declared proxy forwards: elsewhere, whatever its address says.
    fn forwarded(client: std::net::IpAddr) -> Self {
        Self {
            key: format!("{client} (forwarded)"),
            reach: Reach::Elsewhere,
        }
    }
}

impl std::fmt::Display for Source {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.key)
    }
}

/// The device's token a phone's native proxy wrote in the request (`proto::DEVICE_HEADER`, ESC-570): one, not empty;
/// none else (given twice, it is none).
fn device_header(req: &Request) -> Option<String> {
    let mut all = req.headers().get_all(proto::DEVICE_HEADER).iter();
    let first = all.next()?;
    if all.next().is_some() {
        return None;
    }
    let text = first.to_str().ok()?.trim();
    (!text.is_empty() && text.len() <= 256).then(|| text.to_string())
}

/// The client a proxy says it forwards: the last address of its last `X-Forwarded-For` (the one the proxy wrote; those
/// before it, the client may have written itself). None when it says none, or not an address.
fn forwarded_for(req: &Request) -> Option<std::net::IpAddr> {
    let last = req
        .headers()
        .get_all("x-forwarded-for")
        .iter()
        .next_back()?;
    let value = last.to_str().ok()?;
    let ip = value.rsplit(',').next()?.trim();
    // An address of IPv6 may come in brackets, with a port or not; one of IPv4 with a port.
    let ip = ip
        .strip_prefix('[')
        .and_then(|rest| rest.split(']').next())
        .unwrap_or(ip);
    ip.parse()
        .ok()
        .or_else(|| ip.parse::<SocketAddr>().ok().map(|a| a.ip()))
}

/// The way of a connection, as the guard of its request reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Way {
    Loopback,
    Tunnel,
    Tailscale,
}

impl Way {
    fn of(via: &Via) -> Self {
        match via {
            Via::Loopback => Way::Loopback,
            Via::Tunnel(_) => Way::Tunnel,
            Via::Tailscale(_) => Way::Tailscale,
        }
    }

    /// The `Origin`s of the phone app taken this way, besides the window's (SR1-09): none on the loopback, where they
    /// would be a page of the machine; through Tailscale, the app's own alone, never a `localhost` of another machine.
    fn origins(self) -> &'static [&'static str] {
        match self {
            Way::Loopback => &[],
            Way::Tunnel => proto::PHONE_ORIGINS,
            Way::Tailscale => proto::TAILSCALE_ORIGINS,
        }
    }
}

/// `127.0.0.1`, `localhost` or `[::1]`, with any port: through a tunnel, the client's port is its own.
fn loopback_host(host: &str) -> bool {
    let name = if let Some(rest) = host.strip_prefix('[') {
        rest.split(']')
            .next()
            .map(|h| format!("[{h}]"))
            .unwrap_or_default()
    } else {
        host.split(':').next().unwrap_or("").to_string()
    };
    matches!(
        name.to_ascii_lowercase().as_str(),
        "127.0.0.1" | "localhost" | "[::1]"
    )
}

/// `host` (its port aside) is one of `hosts`, the names asked for in so many words.
fn allowed_host(host: &str, hosts: &[String]) -> bool {
    if host.starts_with('[') {
        return false;
    }
    let name = host.split(':').next().unwrap_or("").to_ascii_lowercase();
    !name.is_empty() && hosts.contains(&name)
}

/// The `Origin` of the browser's page (BC-1): `http://<Host>` when the `Host` is of the loopback (the page of a tunnel,
/// on the port the user chose: a page of another port is another origin, refused); `https://<name>[:port]` for a name
/// of `--allow-host` (a proxy of TLS). Never `http://` of a name: a proxy without TLS would carry the interface and its
/// device's proof in clear.
fn page_origin(origin: &str, host: &str, hosts: &[String]) -> bool {
    if loopback_host(host) && page_host(host) {
        let same = origin
            .get(..7)
            .is_some_and(|s| s.eq_ignore_ascii_case("http://"))
            && origin
                .get(7..)
                .is_some_and(|rest| rest.eq_ignore_ascii_case(host));
        if same {
            return true;
        }
    }
    origin
        .strip_prefix("https://")
        .is_some_and(|rest| page_host(rest) && allowed_host(rest, hosts))
}

/// The `Origin` of the browser's page a request comes with (BC-2): the page served (`browser`), on the loopback's way,
/// and its `Origin` the page's ([`page_origin`]). None else: no browser's device pairs nor proves itself there.
fn the_page_s(req: &Request, hosts: &[String], way: Way, browser: bool) -> Option<String> {
    if !browser || way != Way::Loopback {
        return None;
    }
    let host = req.headers().get("host")?.to_str().ok()?;
    let origin = req.headers().get("origin")?.to_str().ok()?;
    page_origin(origin, host, hosts).then(|| origin.to_string())
}

/// A `Host` (or an origin's authority) of a strict form: a name of letters, digits, dots and dashes, or `[::1]`, and
/// a port of digits or none. What the page's policy writes (`connect-src`) is never more than that.
fn page_host(host: &str) -> bool {
    let (name, port) = match host.rfind(':') {
        Some(i) if !host[i..].contains(']') => (&host[..i], Some(&host[i + 1..])),
        _ => (host, None),
    };
    let port_ok = port.is_none_or(|p| {
        !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()) && p.parse::<u16>().is_ok()
    });
    let name_ok = name == "[::1]"
        || (!name.is_empty()
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-'));
    port_ok && name_ok
}

/// The most a request's head may take before its end (`\r\n\r\n`).
const MAX_HEAD: usize = 16 << 10;

/// The head of a request, read until its end: none when it is past [`MAX_HEAD`]; an error when the connection ends
/// before.
async fn read_head(stream: &mut Box<dyn Io>) -> std::io::Result<Option<Vec<u8>>> {
    use tokio::io::AsyncReadExt;
    let mut head = Vec::with_capacity(1024);
    let mut buf = [0u8; 2048];
    loop {
        let n = stream.read(&mut buf).await?;
        if n == 0 {
            return Err(std::io::ErrorKind::UnexpectedEof.into());
        }
        head.extend_from_slice(&buf[..n]);
        // Its end, as httparse reads it: an empty line, `\r\n` or a bare `\n`.
        if head.windows(4).any(|w| w == b"\r\n\r\n") || head.windows(2).any(|w| w == b"\n\n") {
            return Ok(Some(head));
        }
        if head.len() > MAX_HEAD {
            return Ok(None);
        }
    }
}

/// The request of `head`, as tungstenite would give it to the guard: its method, its URI, its headers (all of them,
/// a name given twice kept twice).
fn request_of(head: &[u8]) -> std::result::Result<Request, String> {
    let mut headers = [httparse::EMPTY_HEADER; 64];
    let mut parsed = httparse::Request::new(&mut headers);
    match parsed.parse(head) {
        Ok(httparse::Status::Complete(_)) => {}
        Ok(httparse::Status::Partial) => return Err("an incomplete request".into()),
        Err(e) => return Err(format!("a request it cannot read ({e})")),
    }
    let mut req = Request::builder()
        .method(parsed.method.unwrap_or("GET"))
        .uri(parsed.path.unwrap_or("/"));
    for h in parsed.headers.iter() {
        req = req.header(h.name, h.value);
    }
    req.body(())
        .map_err(|e| format!("a request it cannot read ({e})"))
}

/// Whether `head` asks for a WebSocket (an `Upgrade` header): tungstenite reads it then, as before.
fn is_upgrade(head: &[u8]) -> bool {
    request_of(head).is_ok_and(|req| req.headers().contains_key("upgrade"))
}

/// Whether `head` is `GET /.well-known/escouade`, its query aside (EX-0).
fn is_well_known(head: &[u8]) -> bool {
    request_of(head).is_ok_and(|req| {
        req.method() == "GET" && req.uri().path() == escouade_cert::wellknown::PATH
    })
}

/// The answer of `/.well-known/escouade`: JSON, never kept, then closed.
fn well_known_answer(answer: &escouade_cert::WellKnown) -> Vec<u8> {
    let body = serde_json::to_vec(answer).unwrap_or_default();
    let mut out = format!(
        "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncache-control: no-store\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
        body.len()
    )
    .into_bytes();
    out.extend_from_slice(&body);
    out
}

/// `bytes` written to `stream`, then closed.
async fn write_answer(mut stream: Box<dyn Io>, bytes: Vec<u8>) {
    use tokio::io::AsyncWriteExt;
    let _ = stream.write_all(&bytes).await;
    let _ = stream.flush().await;
    let _ = stream.shutdown().await;
}

/// A stream whose first bytes are a head already read: tungstenite reads the request whole.
struct Prefixed {
    head: Vec<u8>,
    at: usize,
    inner: Box<dyn Io>,
}

impl tokio::io::AsyncRead for Prefixed {
    fn poll_read(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &mut tokio::io::ReadBuf<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        if self.at < self.head.len() {
            let n = (self.head.len() - self.at).min(buf.remaining());
            let at = self.at;
            buf.put_slice(&self.head[at..at + n]);
            self.at += n;
            return std::task::Poll::Ready(Ok(()));
        }
        std::pin::Pin::new(&mut self.inner).poll_read(cx, buf)
    }
}

impl tokio::io::AsyncWrite for Prefixed {
    fn poll_write(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &[u8],
    ) -> std::task::Poll<std::io::Result<usize>> {
        std::pin::Pin::new(&mut self.inner).poll_write(cx, buf)
    }

    fn poll_flush(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        std::pin::Pin::new(&mut self.inner).poll_flush(cx)
    }

    fn poll_shutdown(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        std::pin::Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}

/// A text a client gave, as the log or an answer may show it: 80 characters at most, printable ones.
fn shown(value: &str) -> String {
    value.chars().filter(|c| !c.is_control()).take(80).collect()
}
