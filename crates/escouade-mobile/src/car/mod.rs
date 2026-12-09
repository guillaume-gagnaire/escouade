//! Escouade in the car (CAR-2, `docs/CAR.md` § 8.2 to 8.4): the remote API called by the phone's native side, without
//! the WebView. Under CarPlay and Android Auto, the call of an agent lives in the CarPlay scene and in Android's
//! `CarAppService`, where there is no WebView: they reach the core through this module.
//!
//! - [`Car::set_driving`] (`device_car_state`) and [`Car::agents`] (`car_agents`): one call each, on a WebSocket of
//!   its own, closed once answered.
//! - [`Car::open_voice`] (`car_voice_open`): a voice flow ([`voice::CarVoice`]), both ways: Opus up, states and Opus
//!   down, closed from either side; held in memory through a cut of the tunnel, two minutes at most ([`HOLD`]).
//!
//! **What this layer keeps for itself.** It connects to the local proxy of the tunnel (or of a direct space), which
//! writes the device's token in the request (`tunnel::gate`): the token and the pairing key stay where MO-4 put them
//! (the Keystore and the Keychain, read by the native side to start the tunnel), and this module never holds them. The
//! handshake gives an empty token. `origin: "car"` is written by this layer in every call ([`ORIGIN`]), over anything
//! else: no text of the native side sets it. The sound and the texts received are kept in memory only, never written
//! to a disk or a log (the module writes no file and logs nothing; its `Debug` says lengths, not contents).
//!
//! **Revocation** (MO-4): a handshake refused for the token marks the client revoked for good: the voice flow closes
//! ([`voice::CloseReason::Revoked`]) and every call after it is refused at once, without the network. A tunnel stopped
//! (the app forgot the space) refuses them too ([`CarError::Stopped`]).

mod conn;
pub mod opus;
pub mod voice;

#[cfg(feature = "uniffi")]
pub mod ffi;

use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use serde_json::{Map, Value};
use zeroize::Zeroizing;

pub use conn::{MIN_SERVER_PROTOCOL, PROTOCOL};
pub use opus::{OpusDown, OpusUp};
pub use voice::{CarTarget, CarVoice, CloseReason, VoiceEvent, VoiceState};

/// The origin every call of this layer carries (`docs/CAR.md` § 7.2).
pub const ORIGIN: &str = "car";

/// How long a phrase captured without the tunnel is kept, at most, before it is given up ([`VoiceEvent::NotSent`]).
pub const HOLD: Duration = Duration::from_secs(120);

/// The most lines [`Car::agents`] gives (`docs/CAR.md` § 5.1): the core cuts first; what goes past is dropped here.
pub const MAX_AGENTS: usize = 12;

/// The binary frame of a voice flow's sound going up, from the phone (`remoteapi/proto.rs`, `Frame`): after the kind,
/// the flow's channel (8 bytes, big-endian), then one Opus packet. The sound coming down is a `Frame::Channel` (1).
pub const FRAME_VOICE: u8 = 6;
/// The binary frame of the bytes of a channel, from the core (`Frame::Channel`).
pub const FRAME_CHANNEL: u8 = 1;
/// The length of a binary frame's head: its kind, then the id.
pub const FRAME_HEAD: usize = 9;

/// Where the car's calls go: the local proxy of a space (its tunnel, or its direct address), whose secret opens it.
#[derive(Clone)]
pub struct Route {
    proxy: SocketAddr,
    secret: Zeroizing<String>,
    live: Arc<dyn Fn() -> bool + Send + Sync>,
}

impl Route {
    /// The proxy at `proxy`, opened by `secret`; `live` says whether it still runs (false once the tunnel stopped).
    pub fn new(
        proxy: SocketAddr,
        secret: &str,
        live: impl Fn() -> bool + Send + Sync + 'static,
    ) -> Route {
        Route {
            proxy,
            secret: Zeroizing::new(secret.to_string()),
            live: Arc::new(live),
        }
    }

    pub(crate) fn is_live(&self) -> bool {
        (self.live)()
    }

    pub(crate) fn url(&self) -> String {
        format!("ws://{}/{}/remote", self.proxy, self.secret.as_str())
    }

    pub(crate) fn proxy(&self) -> SocketAddr {
        self.proxy
    }
}

impl std::fmt::Debug for Route {
    /// Without the secret.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Route")
            .field("proxy", &self.proxy)
            .finish_non_exhaustive()
    }
}

/// Why a call of the car failed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Error))]
#[cfg_attr(feature = "uniffi", uniffi(flat_error))]
pub enum CarError {
    /// The tunnel (or the direct proxy) is stopped: the app forgot the space, or stopped it.
    #[error("the tunnel is stopped")]
    Stopped,
    /// The core refused the device's token: it was revoked (or never known). Final for this client.
    #[error("the device was revoked")]
    Revoked,
    /// The core and the app are not at the same version.
    #[error("the core is at version {server} and the app is not: {text}")]
    Version { server: String, text: String },
    /// The core refused the connection for another reason (`code`: the remote API's, `policy`, `too-many-connections`…).
    #[error("the core refused the connection ({code}): {text}")]
    Refused { code: String, text: String },
    /// No answer in time: the tunnel is down, or the core does not answer.
    #[error("the core does not answer: {0}")]
    Unreachable(String),
    /// The call was answered with an error (`code`: the remote API's, when it refused it).
    #[error("the call failed ({code}): {text}")]
    Failed { code: String, text: String },
    /// A voice flow is open already: one call at a time.
    #[error("a voice flow is open already")]
    Busy,
    /// The voice flow is closed: nothing more goes up.
    #[error("the voice flow is closed")]
    Closed,
    /// A packet larger than any Opus packet ([`voice::MAX_PACKET`]).
    #[error("an Opus packet of {0} bytes is too large")]
    TooLarge(u32),
}

/// What a line of the car's list is (`docs/CAR.md` § 5.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
pub enum CarAgentKind {
    /// The Overseer, first when it exists.
    Overseer,
    /// An agent launched.
    Agent,
    /// A space whose policy shows numbers only (`servers.aggregateView`): « 3 agents sur Travail ».
    Space,
}

/// Where an agent of the list stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
pub enum CarAgentState {
    /// It waits for the user (a permission, a question, a plan).
    Waiting,
    /// It works.
    Working,
    /// At rest, there to be called: the Overseer, a squad lead, an agent whose turn ended within the hour.
    Ready,
}

/// A line of the car's list (`car_agents`), as the native side draws it.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct CarAgent {
    /// What [`CarTarget::Agent`] takes (empty for a space's line, which is not called).
    pub id: String,
    pub kind: CarAgentKind,
    pub name: String,
    pub project: Option<String>,
    pub state: CarAgentState,
    /// For a space's line, how many agents it has.
    pub count: Option<u32>,
    /// The squad lead of its project: listed right after the Overseer, at rest too.
    pub chef: bool,
    /// Its face in the car (ESC-836): its project's colour as the app keeps it (`oklch(…)` or `#rrggbb`) and its
    /// tile's letters; none for the Overseer and a space.
    pub color: Option<String>,
    pub letters: Option<String>,
    /// The key and the title of its ticket: its name in the car, in place of its worktree's.
    pub ticket: Option<String>,
    pub title: Option<String>,
}

/// How long a call and a voice flow wait (the defaults; the tests take shorter ones).
#[derive(Debug, Clone)]
pub struct CarOptions {
    /// A call's answer, and the opening of a flow.
    pub call_wait: Duration,
    /// How long a phrase is held without the tunnel ([`HOLD`]).
    pub hold: Duration,
    /// Between two tries to reconnect a flow.
    pub retry: Duration,
    /// How long a flow waits for the core's `pong` before it holds its sound again and reconnects.
    pub pong_wait: Duration,
    /// How often a flow asks for a `pong` while it sends.
    pub ping_every: Duration,
}

impl Default for CarOptions {
    fn default() -> Self {
        CarOptions {
            call_wait: Duration::from_secs(15),
            hold: HOLD,
            retry: Duration::from_secs(2),
            pong_wait: Duration::from_secs(5),
            ping_every: Duration::from_millis(500),
        }
    }
}

/// The car's client of one space.
pub struct Car {
    route: Route,
    version: String,
    options: CarOptions,
    revoked: Arc<AtomicBool>,
    busy: Arc<AtomicBool>,
}

impl std::fmt::Debug for Car {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Car")
            .field("route", &self.route)
            .field("version", &self.version)
            .field("revoked", &self.revoked.load(Ordering::SeqCst))
            .finish_non_exhaustive()
    }
}

/// The arguments of a call, `origin: car` written last, over any other.
pub(crate) fn car_args(
    pairs: impl IntoIterator<Item = (&'static str, Value)>,
) -> Map<String, Value> {
    let mut args: Map<String, Value> = pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect();
    args.insert("origin".into(), Value::String(ORIGIN.into()));
    args
}

impl Car {
    /// The client of the space behind `route`; `version`: the app's, which the core asks to be its own.
    pub fn new(route: Route, version: &str) -> Car {
        Self::with_options(route, version, CarOptions::default())
    }

    pub fn with_options(route: Route, version: &str, options: CarOptions) -> Car {
        Car {
            route,
            version: version.trim().to_string(),
            options,
            revoked: Arc::new(AtomicBool::new(false)),
            busy: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Whether the core refused this device's token.
    pub fn is_revoked(&self) -> bool {
        self.revoked.load(Ordering::SeqCst)
    }

    fn guard(&self) -> Result<(), CarError> {
        if self.is_revoked() {
            return Err(CarError::Revoked);
        }
        if !self.route.is_live() {
            return Err(CarError::Stopped);
        }
        Ok(())
    }

    /// Notes a refusal of the token: final.
    fn noted<T>(&self, r: Result<T, CarError>) -> Result<T, CarError> {
        if matches!(r, Err(CarError::Revoked)) {
            self.revoked.store(true, Ordering::SeqCst);
        }
        r
    }

    /// One call on a connection of its own.
    fn once(&self, cmd: &str, args: Map<String, Value>) -> Result<Value, CarError> {
        self.guard()?;
        self.noted((|| {
            let (mut c, _) =
                conn::Conn::open(&self.route, &self.version, None, self.options.call_wait)?;
            let r = c.call(1, cmd, args, self.options.call_wait);
            c.close();
            r
        })())
    }

    /// Tells the core whether the user drives (`device_car_state`, `docs/CAR.md` § 8.1): at each change, and every 10
    /// minutes.
    pub fn set_driving(&self, driving: bool) -> Result<(), CarError> {
        self.once(
            "device_car_state",
            car_args([("driving", Value::Bool(driving))]),
        )
        .map(|_| ())
    }

    /// The car's list (`car_agents`): the Overseer first, then the agents that wait, then those that work.
    pub fn agents(&self) -> Result<Vec<CarAgent>, CarError> {
        let value = self.once("car_agents", car_args([]))?;
        Ok(parse_agents(&value))
    }

    /// The fallback V3 (`docs/CAR.md` § 4.1): what the phone heard by itself, sent as text to the agent `id` when the
    /// core no longer hears (its voice failed): a message `origin: car` (`send_message`), held by the core as any
    /// message from the car (CAR-1: no green light, none to an agent that acts alone). Not to the Overseer: a phone does
    /// not write to it (`overseer_send` is a computer's).
    pub fn send_text(&self, id: &str, text: &str) -> Result<(), CarError> {
        let args = car_args([
            ("id", Value::String(id.to_string())),
            ("text", Value::String(text.to_string())),
            ("attachments", Value::Array(Vec::new())),
        ]);
        self.once("send_message", args).map(|_| ())
    }

    /// Calls `target`: a voice flow, until one side hangs up. One at a time ([`CarError::Busy`]).
    pub fn open_voice(&self, target: CarTarget) -> Result<CarVoice, CarError> {
        self.guard()?;
        if self.busy.swap(true, Ordering::SeqCst) {
            return Err(CarError::Busy);
        }
        let opened = voice::CarVoice::open(voice::Plan {
            route: self.route.clone(),
            version: self.version.clone(),
            options: self.options.clone(),
            revoked: self.revoked.clone(),
            busy: self.busy.clone(),
            target,
        });
        if opened.is_err() {
            self.busy.store(false, Ordering::SeqCst);
        }
        self.noted(opened)
    }
}

/// Reads the list the core gives: an array, or `{ "agents": [...] }`; a line it cannot read is left out.
pub(crate) fn parse_agents(value: &Value) -> Vec<CarAgent> {
    let lines = match value {
        Value::Array(a) => a.as_slice(),
        Value::Object(o) => o
            .get("agents")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or_default(),
        _ => &[],
    };
    lines
        .iter()
        .filter_map(|line| {
            let text = |k: &str| line.get(k).and_then(Value::as_str).map(str::to_string);
            let flag = |k: &str| line.get(k).and_then(Value::as_bool).unwrap_or(false);
            // The core says `overseer: true`; `kind` names the line too.
            let kind = match line.get("kind").and_then(Value::as_str) {
                Some("overseer") => CarAgentKind::Overseer,
                Some("space") => CarAgentKind::Space,
                Some("agent") | None if flag("overseer") => CarAgentKind::Overseer,
                Some("agent") | None => CarAgentKind::Agent,
                Some(_) => return None,
            };
            let name = text("name")?;
            let id = text("id").unwrap_or_default();
            if id.is_empty() && kind != CarAgentKind::Space {
                return None;
            }
            Some(CarAgent {
                id,
                kind,
                name,
                project: text("project"),
                state: match line.get("state").and_then(Value::as_str) {
                    Some("waiting") => CarAgentState::Waiting,
                    Some("ready") => CarAgentState::Ready,
                    _ => CarAgentState::Working,
                },
                count: line
                    .get("count")
                    .and_then(Value::as_u64)
                    .and_then(|n| u32::try_from(n).ok()),
                chef: kind == CarAgentKind::Agent && flag("chef"),
                color: text("color").filter(|_| kind == CarAgentKind::Agent),
                letters: text("letters").filter(|_| kind == CarAgentKind::Agent),
                ticket: text("ticket").filter(|t| kind == CarAgentKind::Agent && !t.is_empty()),
                title: text("title")
                    .filter(|t| kind == CarAgentKind::Agent && !t.trim().is_empty()),
            })
        })
        .take(MAX_AGENTS)
        .collect()
}

/// A binary frame of `kind` for `id` (`remoteapi/proto.rs`, `frame`).
pub(crate) fn frame(kind: u8, id: u64, bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(FRAME_HEAD + bytes.len());
    out.push(kind);
    out.extend_from_slice(&id.to_be_bytes());
    out.extend_from_slice(bytes);
    out
}

/// A binary frame read back: its kind, its id, its bytes.
pub(crate) fn read_frame(bytes: &[u8]) -> Option<(u8, u64, &[u8])> {
    let head = bytes.get(..FRAME_HEAD)?;
    let id = u64::from_be_bytes(head[1..].try_into().ok()?);
    Some((head[0], id, &bytes[FRAME_HEAD..]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn origin_car_is_written_over_anything_else() {
        let args = car_args([("origin", json!("typed")), ("driving", json!(true))]);
        assert_eq!(args.get("origin"), Some(&json!("car")));
        assert_eq!(args.get("driving"), Some(&json!(true)));
        assert_eq!(car_args([]).get("origin"), Some(&json!("car")));
    }

    #[test]
    fn reads_the_list_and_leaves_out_what_it_cannot_read() {
        let lines = parse_agents(&json!({ "agents": [
            { "id": "overseer", "kind": "overseer", "name": "Chef d'escouade" },
            { "id": "a1", "name": "tests-e2e", "project": "Atlas", "state": "waiting" },
            { "id": "a2", "kind": "agent", "name": "api", "project": "Atlas", "state": "working", "extra": 1 },
            { "kind": "space", "name": "Travail", "count": 3 },
            { "id": "a3" },
            { "name": "sans id" },
            { "id": "a4", "kind": "robot", "name": "inconnu" },
        ]}));
        assert_eq!(lines.len(), 4);
        assert_eq!(lines[0].kind, CarAgentKind::Overseer);
        assert_eq!(
            lines[1],
            CarAgent {
                id: "a1".into(),
                kind: CarAgentKind::Agent,
                name: "tests-e2e".into(),
                project: Some("Atlas".into()),
                state: CarAgentState::Waiting,
                count: None,
                chef: false,
                color: None,
                letters: None,
                ticket: None,
                title: None,
            }
        );
        assert_eq!(lines[2].state, CarAgentState::Working);
        assert_eq!(
            (lines[3].kind, lines[3].count),
            (CarAgentKind::Space, Some(3))
        );
        // A bare array too; 12 lines at most.
        let many: Vec<Value> = (0..20)
            .map(|i| json!({ "id": format!("a{i}"), "name": "x" }))
            .collect();
        assert_eq!(parse_agents(&Value::Array(many)).len(), MAX_AGENTS);
        assert!(parse_agents(&json!(null)).is_empty());
        // The core's own lines: `overseer` and `chef` flags, and the state at rest.
        let core = parse_agents(
            &json!({ "countsOnly": false, "waiting": 0, "working": 0, "agents": [
                { "id": "ov", "name": "Overseer", "overseer": true, "chef": false, "state": "ready" },
                { "id": "c1", "name": "chef", "project": "Escouade", "overseer": false, "chef": true, "state": "ready" },
                { "id": "a5", "name": "fini", "project": "Escouade", "overseer": false, "chef": false, "state": "ready" },
            ]}),
        );
        assert_eq!(core[0].kind, CarAgentKind::Overseer);
        assert_eq!(core[0].state, CarAgentState::Ready);
        assert!(!core[0].chef);
        assert_eq!((core[1].kind, core[1].chef), (CarAgentKind::Agent, true));
        assert_eq!((core[2].state, core[2].chef), (CarAgentState::Ready, false));
        // A computer from before ESC-836 says no face: nothing made up, the phone falls back on the name.
        assert!(core[1..].iter().all(|a| a.color.is_none()
            && a.letters.is_none()
            && a.ticket.is_none()
            && a.title.is_none()));
        // A line's face (ESC-836): the colour, the letters, the ticket and its title; the Overseer has none.
        let faces = parse_agents(&json!({ "agents": [
            { "id": "ov", "name": "Overseer", "overseer": true, "color": "#35c1bd", "ticket": "X-1" },
            { "id": "a6", "name": "esc-835-app-mobile", "project": "Escouade", "state": "waiting",
              "color": "oklch(0.72 0.12 200)", "letters": "E", "ticket": "ESC-835", "title": "Menu de l'app mobile" },
            { "id": "a7", "name": "sans-ticket", "project": "Escouade", "ticket": "", "title": "  " },
        ]}));
        assert_eq!(
            (faces[0].color.as_deref(), faces[0].ticket.as_deref()),
            (None, None)
        );
        assert_eq!(faces[1].color.as_deref(), Some("oklch(0.72 0.12 200)"));
        assert_eq!(faces[1].letters.as_deref(), Some("E"));
        assert_eq!(
            (faces[1].ticket.as_deref(), faces[1].title.as_deref()),
            (Some("ESC-835"), Some("Menu de l'app mobile"))
        );
        assert_eq!(
            (faces[2].ticket.as_deref(), faces[2].title.as_deref()),
            (None, None)
        );
    }

    #[test]
    fn frames_go_and_come_back() {
        let f = frame(FRAME_VOICE, 7, b"opus");
        assert_eq!(f.len(), FRAME_HEAD + 4);
        assert_eq!(read_frame(&f), Some((FRAME_VOICE, 7, &b"opus"[..])));
        assert_eq!(read_frame(&f[..8]), None);
    }

    #[test]
    fn a_route_never_prints_its_secret() {
        let r = Route::new("127.0.0.1:9".parse().unwrap(), "s3cr3t-value", || true);
        assert!(!format!("{r:?}").contains("s3cr3t-value"));
        assert!(r.url().ends_with("/s3cr3t-value/remote"));
    }
}
