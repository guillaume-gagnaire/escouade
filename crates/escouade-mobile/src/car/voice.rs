//! A voice flow with an agent or the Overseer (`car_voice_open`, `docs/CAR.md` § 8.2 and § 8.6): one thread holds its
//! WebSocket.
//!
//! - **Up**: the native side gives Opus packets ([`CarVoice::send`]); they go as binary frames
//!   ([`super::FRAME_VOICE`]) on the flow's channel. A packet counts as received once the core answered a `ping` sent
//!   after it (`pong`); until then it is kept.
//! - **Down**: the states (« je t'écoute », « il réfléchit », « il te parle ») as messages of the channel, the sound as
//!   its binary frames; [`CarVoice::next_event`] gives them in order.
//! - **A cut** (the connection lost, or no `pong` in time): what was not confirmed is held again, the flow says
//!   [`VoiceEvent::Reconnecting`], tries again, and reopens the flow on the core (`resume`), where the held sound goes
//!   on ([`VoiceEvent::Resumed`]). A phrase held longer than the hold (two minutes, [`super::HOLD`]) is given up:
//!   [`VoiceEvent::NotSent`] (« pas envoyé, redis-le »).
//! - **« Arrêter »** ([`CarVoice::interrupt`], `car_voice_interrupt`, CAR-4): the core stops its reading and listens
//!   again; the native side stops playing what came of it.
//! - **The end**: [`CarVoice::hang_up`] (`car_voice_close`), the core's `closed`, a revocation, the tunnel stopped:
//!   [`VoiceEvent::Closed`], then nothing more.
//!
//! The sound and the texts stay in memory: nothing is written to a disk or a log.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::conn::{self, Conn, Read};
use super::{car_args, frame, read_frame, CarError, CarOptions, Route, FRAME_CHANNEL, FRAME_VOICE};

/// The largest packet taken: an Opus packet is 1275 bytes a frame, six frames at most (120 ms).
pub const MAX_PACKET: usize = 8 * 1024;
/// The most sound held at once (two minutes of Opus at a usual rate weigh a few hundred kilobytes).
pub const MAX_HELD: usize = 4 << 20;

/// Who is called.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
pub enum CarTarget {
    /// The Overseer of the space.
    Overseer,
    /// An agent, by the id the list gave ([`super::CarAgent::id`]).
    Agent { id: String },
}

/// What the other side does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
pub enum VoiceState {
    /// « Je t'écoute ».
    Listening,
    /// « Il réfléchit ».
    Thinking,
    /// « Il te parle »: its sound comes.
    Speaking,
}

/// Why a flow ended.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
pub enum CloseReason {
    /// The phone hung up.
    HungUp,
    /// The core hung up (`reason`: its word, a minute without speech, the agent gone…).
    ByCore { reason: Option<String> },
    /// The device was revoked.
    Revoked,
    /// The tunnel stopped.
    Stopped,
    /// The flow could not be reopened after a cut (`text`: why).
    Failed { text: String },
}

/// What a flow tells the native side.
#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
pub enum VoiceEvent {
    /// The other side's state; `text`, when the core gives one (the phrase it heard), for the native side alone.
    State {
        state: VoiceState,
        text: Option<String>,
    },
    /// An Opus packet to play.
    Audio { opus: Vec<u8> },
    /// The connection was lost: what is said now is held, and the flow tries again.
    Reconnecting,
    /// The flow is back: what was held goes on.
    Resumed,
    /// What was said without the tunnel waited past the hold, and is given up: « pas envoyé, redis-le ».
    NotSent { packets: u32 },
    /// The flow is over.
    Closed { reason: CloseReason },
}

impl std::fmt::Debug for VoiceEvent {
    /// Lengths, never the sound nor the text.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            VoiceEvent::State { state, text } => f
                .debug_struct("State")
                .field("state", state)
                .field("text_chars", &text.as_ref().map(|t| t.chars().count()))
                .finish(),
            VoiceEvent::Audio { opus } => {
                f.debug_struct("Audio").field("bytes", &opus.len()).finish()
            }
            VoiceEvent::Reconnecting => f.write_str("Reconnecting"),
            VoiceEvent::Resumed => f.write_str("Resumed"),
            VoiceEvent::NotSent { packets } => {
                f.debug_struct("NotSent").field("packets", packets).finish()
            }
            VoiceEvent::Closed { reason } => {
                let reason = match reason {
                    CloseReason::ByCore { .. } => "ByCore",
                    CloseReason::Failed { .. } => "Failed",
                    CloseReason::HungUp => "HungUp",
                    CloseReason::Revoked => "Revoked",
                    CloseReason::Stopped => "Stopped",
                };
                f.debug_struct("Closed").field("reason", &reason).finish()
            }
        }
    }
}

/// A packet said, and when.
struct Packet {
    at: Instant,
    bytes: Vec<u8>,
}

#[derive(Default)]
struct Held {
    packets: VecDeque<Packet>,
    bytes: usize,
}

impl Held {
    fn take(&mut self) -> VecDeque<Packet> {
        self.bytes = 0;
        std::mem::take(&mut self.packets)
    }
}

/// What the native side and the flow's thread share.
#[derive(Default)]
struct Shared {
    held: Mutex<Held>,
    wake: Condvar,
    hang: AtomicBool,
    /// « Arrêter » asked, not yet told to the core.
    interrupt: AtomicBool,
    closed: AtomicBool,
}

impl Shared {
    fn held(&self) -> std::sync::MutexGuard<'_, Held> {
        self.held.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// What a flow is opened with.
pub(crate) struct Plan {
    pub route: Route,
    pub version: String,
    pub options: CarOptions,
    pub revoked: Arc<AtomicBool>,
    pub busy: Arc<AtomicBool>,
    pub target: CarTarget,
}

/// An open voice flow.
pub struct CarVoice {
    shared: Arc<Shared>,
    events: Mutex<Receiver<VoiceEvent>>,
}

impl std::fmt::Debug for CarVoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CarVoice")
            .field("closed", &self.is_closed())
            .finish_non_exhaustive()
    }
}

impl CarVoice {
    /// Connects and opens the flow on the core: its refusal comes back here, before any thread.
    pub(crate) fn open(plan: Plan) -> Result<CarVoice, CarError> {
        let (mut c, session) =
            Conn::open(&plan.route, &plan.version, None, plan.options.call_wait)?;
        let channel = 1;
        let voice = match c.call(
            1,
            "car_voice_open",
            open_args(&plan.target, channel, None),
            plan.options.call_wait,
        ) {
            Ok(v) => voice_id(&v),
            Err(e) => {
                c.close();
                return Err(e);
            }
        };
        let shared = Arc::new(Shared::default());
        let (tx, rx) = mpsc::channel();
        let mut worker = Worker {
            plan,
            shared: shared.clone(),
            events: tx,
            conn: Some(c),
            session,
            voice,
            channel,
            next_id: 2,
            seq: 0,
            unconfirmed: VecDeque::new(),
            pings: VecDeque::new(),
            last_ping: Instant::now(),
            next_try: Instant::now(),
        };
        let started = std::thread::Builder::new()
            .name("escouade-car-voice".into())
            .spawn(move || worker.run());
        if let Err(e) = started {
            return Err(CarError::Unreachable(e.to_string()));
        }
        Ok(CarVoice {
            shared,
            events: Mutex::new(rx),
        })
    }

    /// Sends an Opus packet (one 20 ms frame, usually); held through a cut. Refused once the flow is closed.
    pub fn send(&self, opus: &[u8]) -> Result<(), CarError> {
        if self.is_closed() {
            return Err(CarError::Closed);
        }
        if opus.len() > MAX_PACKET {
            return Err(CarError::TooLarge(
                u32::try_from(opus.len()).unwrap_or(u32::MAX),
            ));
        }
        if opus.is_empty() {
            return Ok(());
        }
        let mut held = self.shared.held();
        held.bytes += opus.len();
        held.packets.push_back(Packet {
            at: Instant::now(),
            bytes: opus.to_vec(),
        });
        drop(held);
        self.shared.wake.notify_all();
        Ok(())
    }

    /// The next event, waiting up to `wait`; none once the flow is over and all was read.
    pub fn next_event(&self, wait: Duration) -> Option<VoiceEvent> {
        self.events
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .recv_timeout(wait)
            .ok()
    }

    /// « Arrêter »: the core is told to stop its reading (`car_voice_interrupt`), and listens again. Returns at once;
    /// nothing through a cut (the reading is over by the time the flow is back). Refused once the flow is closed.
    pub fn interrupt(&self) -> Result<(), CarError> {
        if self.is_closed() {
            return Err(CarError::Closed);
        }
        self.shared.interrupt.store(true, Ordering::SeqCst);
        self.shared.wake.notify_all();
        Ok(())
    }

    /// Hangs up: the core is told (`car_voice_close`), then [`VoiceEvent::Closed`] with [`CloseReason::HungUp`].
    /// Returns at once. Idempotent.
    pub fn hang_up(&self) {
        self.shared.hang.store(true, Ordering::SeqCst);
        self.shared.closed.store(true, Ordering::SeqCst);
        self.shared.wake.notify_all();
    }

    pub fn is_closed(&self) -> bool {
        self.shared.closed.load(Ordering::SeqCst)
    }
}

impl Drop for CarVoice {
    fn drop(&mut self) {
        self.hang_up();
    }
}

/// The arguments of `car_voice_open` (`docs/CAR.md` § 8.6).
fn open_args(
    target: &CarTarget,
    channel: u64,
    resume: Option<&str>,
) -> serde_json::Map<String, Value> {
    let mut pairs = vec![
        ("channel", Value::String(format!("__CHANNEL__:{channel}"))),
        ("codec", Value::String("opus".into())),
    ];
    match target {
        CarTarget::Overseer => pairs.push(("overseer", Value::Bool(true))),
        CarTarget::Agent { id } => pairs.push(("agent", Value::String(id.clone()))),
    }
    if let Some(r) = resume {
        pairs.push(("resume", Value::String(r.into())));
    }
    car_args(pairs)
}

fn voice_id(v: &Value) -> Option<String> {
    v.get("voice").and_then(Value::as_str).map(str::to_string)
}

/// The flow's thread.
struct Worker {
    plan: Plan,
    shared: Arc<Shared>,
    events: Sender<VoiceEvent>,
    conn: Option<Conn>,
    session: String,
    /// The core's id of the flow, given back as `resume` after a cut.
    voice: Option<String>,
    channel: u64,
    /// The id of the next call or ping.
    next_id: u64,
    /// The number of the last packet sent.
    seq: u64,
    /// Sent, not yet confirmed by a `pong`.
    unconfirmed: VecDeque<(u64, Packet)>,
    /// The pings in flight: their id, the last packet sent before each, when.
    pings: VecDeque<(u64, u64, Instant)>,
    last_ping: Instant,
    next_try: Instant,
}

enum Turn {
    Go,
    Cut,
    End(CloseReason),
}

impl Worker {
    fn emit(&self, e: VoiceEvent) {
        let _ = self.events.send(e);
    }

    fn run(&mut self) {
        let reason = loop {
            if self.shared.hang.load(Ordering::SeqCst) {
                self.say_goodbye();
                break CloseReason::HungUp;
            }
            if !self.plan.route.is_live() {
                break CloseReason::Stopped;
            }
            let turn = if self.conn.is_some() {
                self.connected()
            } else {
                self.disconnected()
            };
            match turn {
                Turn::Go => {}
                Turn::Cut => self.cut(),
                Turn::End(reason) => break reason,
            }
        };
        if let Some(mut c) = self.conn.take() {
            c.close();
        }
        self.shared.closed.store(true, Ordering::SeqCst);
        self.shared.held().take();
        self.unconfirmed.clear();
        if reason == CloseReason::Revoked {
            self.plan.revoked.store(true, Ordering::SeqCst);
        }
        self.plan.busy.store(false, Ordering::SeqCst);
        self.emit(VoiceEvent::Closed { reason });
    }

    /// One turn with the connection: what was said goes up, a ping when it is time, what came is read.
    fn connected(&mut self) -> Turn {
        let now = Instant::now();
        let options = &self.plan.options;
        if self
            .pings
            .front()
            .is_some_and(|(_, _, at)| now.duration_since(*at) >= options.pong_wait)
        {
            return Turn::Cut;
        }
        let ping_due = now.duration_since(self.last_ping) >= options.ping_every;
        let packets = self.shared.held().take();
        let Some(c) = self.conn.as_mut() else {
            return Turn::Cut;
        };
        let mut wrote = false;
        let mut packets = packets.into_iter();
        while let Some(p) = packets.next() {
            self.seq += 1;
            let sent = c.write_binary(frame(FRAME_VOICE, self.channel, &p.bytes));
            self.unconfirmed.push_back((self.seq, p));
            if sent.is_err() {
                // What was not written yet is held again, in its order, after what [`cut`] gives back.
                let mut held = self.shared.held();
                for p in packets.rev() {
                    held.bytes += p.bytes.len();
                    held.packets.push_front(p);
                }
                return Turn::Cut;
            }
            wrote = true;
        }
        if wrote && c.flush().is_err() {
            return Turn::Cut;
        }
        // « Arrêter »: told without waiting for its answer, which `read` passes by.
        if self.shared.interrupt.swap(false, Ordering::SeqCst) {
            let id = self.next_id;
            self.next_id += 1;
            let args = car_args([(
                "channel",
                Value::String(format!("__CHANNEL__:{}", self.channel)),
            )]);
            let call = json!({ "t": "call", "id": id, "cmd": "car_voice_interrupt", "args": args });
            if c.send_json(&call).is_err() {
                return Turn::Cut;
            }
        }
        if ping_due {
            let id = self.next_id;
            self.next_id += 1;
            if c.send_json(&json!({ "t": "ping", "id": id })).is_err() {
                return Turn::Cut;
            }
            self.pings.push_back((id, self.seq, now));
            self.last_ping = now;
        }
        let read = match c.read(conn::TICK) {
            Ok(r) => r,
            Err(_) => return Turn::Cut,
        };
        self.read(read)
    }

    fn read(&mut self, read: Read) -> Turn {
        match read {
            Read::Nothing => Turn::Go,
            Read::Binary(b) => {
                if let Some((FRAME_CHANNEL, id, opus)) = read_frame(&b) {
                    if id == self.channel && !opus.is_empty() {
                        self.emit(VoiceEvent::Audio {
                            opus: opus.to_vec(),
                        });
                    }
                }
                Turn::Go
            }
            Read::Text(m) => match m.get("t").and_then(Value::as_str) {
                Some("pong") => {
                    if let Some(id) = m.get("id").and_then(Value::as_u64) {
                        self.confirmed(id);
                    }
                    Turn::Go
                }
                Some("channel")
                    if m.get("channel").and_then(Value::as_u64) == Some(self.channel) =>
                {
                    let data = m.get("data").cloned().unwrap_or(Value::Null);
                    let text = data.get("text").and_then(Value::as_str).map(str::to_string);
                    let state = match data.get("state").and_then(Value::as_str) {
                        Some("listening") => VoiceState::Listening,
                        Some("thinking") => VoiceState::Thinking,
                        Some("speaking") => VoiceState::Speaking,
                        Some("closed") => {
                            return Turn::End(CloseReason::ByCore {
                                reason: data
                                    .get("reason")
                                    .and_then(Value::as_str)
                                    .map(str::to_string),
                            })
                        }
                        _ => return Turn::Go,
                    };
                    self.emit(VoiceEvent::State { state, text });
                    Turn::Go
                }
                _ => Turn::Go,
            },
        }
    }

    /// The core answered the ping `id`: what was sent before it arrived.
    fn confirmed(&mut self, id: u64) {
        let Some(pos) = self.pings.iter().position(|(p, _, _)| *p == id) else {
            return;
        };
        let upto = self.pings[pos].1;
        self.pings.drain(..=pos);
        while self.unconfirmed.front().is_some_and(|(s, _)| *s <= upto) {
            self.unconfirmed.pop_front();
        }
    }

    /// The connection is lost: what was not confirmed is held again, before what was said since.
    fn cut(&mut self) {
        if let Some(mut c) = self.conn.take() {
            c.close();
        }
        self.pings.clear();
        self.shared.interrupt.store(false, Ordering::SeqCst);
        let mut held = self.shared.held();
        for (_, p) in self.unconfirmed.drain(..).rev() {
            held.bytes += p.bytes.len();
            held.packets.push_front(p);
        }
        drop(held);
        self.next_try = Instant::now();
        self.emit(VoiceEvent::Reconnecting);
    }

    /// Gives up what waited past the hold, or past the most held.
    fn expire(&self) {
        let hold = self.plan.options.hold;
        let mut held = self.shared.held();
        let old = held.packets.front().is_some_and(|p| p.at.elapsed() >= hold);
        if old || held.bytes > MAX_HELD {
            let gone = held.take();
            drop(held);
            self.emit(VoiceEvent::NotSent {
                packets: u32::try_from(gone.len()).unwrap_or(u32::MAX),
            });
        }
    }

    /// How long until the oldest held packet passes the hold.
    fn until_expiry(&self) -> Option<Duration> {
        let hold = self.plan.options.hold;
        self.shared
            .held()
            .packets
            .front()
            .map(|p| hold.saturating_sub(p.at.elapsed()))
    }

    /// One turn without the connection: the hold looked at, then a try when it is time, or a wait.
    fn disconnected(&mut self) -> Turn {
        self.expire();
        let now = Instant::now();
        if now < self.next_try {
            let mut wait = self.next_try - now;
            if let Some(e) = self.until_expiry() {
                wait = wait.min(e);
            }
            let held = self.shared.held();
            let _ = self
                .shared
                .wake
                .wait_timeout(held, wait.min(Duration::from_millis(100)));
            return Turn::Go;
        }
        // A try never waits past the hold of what is held: the phrase is given up on time.
        let mut wait = self.plan.options.pong_wait;
        if let Some(e) = self.until_expiry() {
            wait = wait.min(e.max(Duration::from_millis(100)));
        }
        self.next_try = Instant::now() + self.plan.options.retry;
        match self.reopen(wait) {
            Ok(()) => {
                self.last_ping = Instant::now();
                self.emit(VoiceEvent::Resumed);
                Turn::Go
            }
            Err(CarError::Revoked) => Turn::End(CloseReason::Revoked),
            Err(CarError::Stopped) => Turn::End(CloseReason::Stopped),
            Err(CarError::Unreachable(_)) => Turn::Go,
            Err(e) => Turn::End(CloseReason::Failed {
                text: e.to_string(),
            }),
        }
    }

    /// Connects again, in the same session, and reopens the flow on a new channel.
    fn reopen(&mut self, wait: Duration) -> Result<(), CarError> {
        let (mut c, session) = Conn::open(
            &self.plan.route,
            &self.plan.version,
            Some(&self.session),
            wait,
        )?;
        let channel = self.channel + 1;
        let id = self.next_id;
        self.next_id += 1;
        let opened = c.call(
            id,
            "car_voice_open",
            open_args(&self.plan.target, channel, self.voice.as_deref()),
            wait,
        );
        match opened {
            Ok(v) => {
                if let Some(voice) = voice_id(&v) {
                    self.voice = Some(voice);
                }
                self.session = session;
                self.channel = channel;
                self.conn = Some(c);
                Ok(())
            }
            Err(e) => {
                c.close();
                Err(e)
            }
        }
    }

    /// Tells the core the phone hangs up, briefly: it closes the flow on its side too.
    fn say_goodbye(&mut self) {
        let id = self.next_id;
        let channel = self.channel;
        let Some(c) = self.conn.as_mut() else { return };
        let args = car_args([("channel", Value::String(format!("__CHANNEL__:{channel}")))]);
        let _ = c.call(id, "car_voice_close", args, Duration::from_secs(1));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_arguments_of_the_opening() {
        let a = open_args(&CarTarget::Agent { id: "a1".into() }, 3, Some("v1"));
        assert_eq!(a.get("agent"), Some(&json!("a1")));
        assert_eq!(a.get("channel"), Some(&json!("__CHANNEL__:3")));
        assert_eq!(a.get("resume"), Some(&json!("v1")));
        assert_eq!(a.get("codec"), Some(&json!("opus")));
        assert_eq!(a.get("origin"), Some(&json!("car")));
        let o = open_args(&CarTarget::Overseer, 1, None);
        assert_eq!(o.get("overseer"), Some(&json!(true)));
        assert!(o.get("agent").is_none() && o.get("resume").is_none());
    }

    #[test]
    fn an_event_never_prints_its_sound_nor_its_text() {
        let shown = format!(
            "{:?} {:?} {:?}",
            VoiceEvent::State {
                state: VoiceState::Thinking,
                text: Some("lance les tests secrets".into())
            },
            VoiceEvent::Audio {
                opus: b"OPUSDATA".to_vec()
            },
            VoiceEvent::Closed {
                reason: CloseReason::ByCore {
                    reason: Some("raison privée".into())
                }
            }
        );
        assert!(!shown.contains("secrets"), "{shown}");
        assert!(
            !shown.contains("OPUSDATA") && !shown.contains("79, 80"),
            "{shown}"
        );
        assert!(!shown.contains("privée"), "{shown}");
        assert!(
            shown.contains("text_chars: Some(23)") && shown.contains("bytes: 8"),
            "{shown}"
        );
    }
}
