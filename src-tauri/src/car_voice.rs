//! La voix sans fenêtre (CAR-3, ESC-725, `docs/CAR.md` § 4, 5.2, 8.2 and 8.6): the voice of a call from the car, led by
//! the core, on the desktop as in `escouade-server`, with no window open. The phone captures and plays; **the core hears
//! and speaks**, with Réglages › Voix (C9, V1).
//!
//! - **`car_voice_open`** (scope `phone`): one call, for an agent or the Overseer, its voice session made here. **One
//!   call at a time per device**: opening another closes the first (`replaced`).
//! - **Hear**: the Opus packets of the call (a binary frame `Frame::Voice` on its channel) decoded and handed to a voice
//!   conversation (`voice::conversation`) in place of the microphone: the end of a sentence found by its silence (« Délai
//!   avant l'envoi »), transcribed by Whisper on this machine or the service on line set (live when it can), by the
//!   plugins of voice.
//! - **Send**: the text goes to the agent as a message `origin: car` (CAR-1: the car's instruction, its turn refused every
//!   green light).
//! - **Speak**: at the end of the turn, its passage `<spoken>` passed through `ear_text()` (CAR-1), said by Piper or the
//!   voice set for the conversation's language, sent in Opus sentence by sentence, the first at once. A long turn: « C'est
//!   parti, je te le dis quand c'est fini », then the answer at its end if the call is still open. An agent that asks: « Il
//!   te demande quelque chose, tu répondras à l'arrêt. »
//! - **Interrupt** (`car_voice_interrupt`, « Arrêter » under CarPlay, CAR-4): the reading under way stops, the call
//!   listens again (or waits for the turn still under way). The sound is never heard while the core speaks: the phone's
//!   button stands for the barge-in of the desktop, which a car's echo would fool.
//! - **Hang up** (`car_voice_close`) closes the call; so does a minute without speech nor a turn under way (`idle`).
//! - **The exception to M9** (C10, `docs/MOBILE.md`): the sound reaches the core only during a call, while it listens; it is
//!   never kept (neither disk nor log): a packet is decoded, heard and forgotten. **The log** says the opening, the closing
//!   and the errors, never a text nor a sound.
//! - **The policies**: `servers.carMode` and `voice.dictation` refuse the call (`Core::car_refusal`); `voice.onlineAllowed`
//!   to false brings it back to Whisper and Piper.

use crate::car::Origin;
use crate::core::Core;
use crate::i18n::Lang;
use crate::locks::VOICE_ONLINE;
use crate::model::{now_ms, AgentStatus};
use crate::voice::conversation::ConvStarted;
use crate::voice::source::Source;
use crate::voice::speech;
use crate::voice::transcribe::Transcriber;
use crate::voice::{Voice, VoiceEvent};
use anyhow::{anyhow, bail, Result};
use escouade_voice_local::stream::{self, Fed, OpusIn};
use parking_lot::Mutex;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, OnceLock};
use std::time::{Duration, Instant};
use tauri::ipc::InvokeResponseBody;

/// A minute without speech nor a turn under way: the call is hung up (§ 5.2).
pub const IDLE: Duration = Duration::from_secs(60);
/// A turn still under way after this long is a long one: « C'est parti, je te le dis quand c'est fini » (§ 4.3).
pub const LONG_TURN: Duration = Duration::from_secs(6);
/// How often a call looks at its agent's turn and at its silence.
const TICK: Duration = Duration::from_millis(150);

/// Who is called.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Agent(String),
    Overseer,
}

/// What a call tells the phone of where it stands (`docs/CAR.md` § 8.6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Phase {
    /// The voice is being made ready (a model of Whisper, a voice of Piper downloaded the first time).
    Preparing,
    Listening,
    Thinking,
    Speaking,
    Closed,
}

impl Phase {
    /// As the phone reads it: `preparing` is a `thinking` to it.
    fn word(self) -> &'static str {
        match self {
            Phase::Preparing | Phase::Thinking => "thinking",
            Phase::Listening => "listening",
            Phase::Speaking => "speaking",
            Phase::Closed => "closed",
        }
    }
}

/// What `car_voice_open` answers: the call's id, given back as `resume` after a cut.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Opened {
    pub voice: String,
}

/// Where a call's messages and sound go: the channel the phone opened, its number (what its packets come on).
type Send = Arc<dyn Fn(InvokeResponseBody) + std::marker::Send + Sync>;

struct Link {
    number: u32,
    send: Send,
}

/// What a call's thread is told.
enum Told {
    Voice(VoiceEvent),
    Close,
    /// « Arrêter » on the phone (CAR-4): the reading under way stops.
    Interrupt,
}

/// The turn the call waits the end of.
struct Turn {
    /// The agent it was sent to.
    agent: String,
    sent_at: i64,
    since: Instant,
    /// « C'est parti… » said.
    noticed: bool,
}

/// A call under way.
pub struct Call {
    id: String,
    device: String,
    target: Target,
    lang: Lang,
    link: Mutex<Link>,
    fed: Arc<Fed>,
    decoder: Mutex<OpusIn>,
    voice: OnceLock<Arc<Voice>>,
    phase: Mutex<Phase>,
    told: Mutex<mpsc::Sender<Told>>,
    closed: AtomicBool,
    /// The conversation's session, once it listens.
    session: AtomicU64,
    /// Packets heard and dropped (not listening), for the tests: never their content.
    pub(crate) heard: AtomicU64,
    pub(crate) dropped: AtomicU64,
}

impl Call {
    fn send_json(&self, data: Value) {
        let send = self.link.lock().send.clone();
        send(InvokeResponseBody::Json(data.to_string()));
    }

    fn set_phase(&self, phase: Phase, text: Option<&str>) {
        *self.phase.lock() = phase;
        let mut data = json!({ "state": phase.word() });
        if let Some(t) = text {
            data["text"] = json!(t);
        }
        self.send_json(data);
    }

    fn tell(&self, t: Told) {
        let _ = self.told.lock().send(t);
    }

    /// The call's id, for the tests.
    #[cfg(test)]
    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn phase(&self) -> Phase {
        *self.phase.lock()
    }
}

/// What a call hears and speaks with: the app's, or the tests' (a fake transcriber, a fake voice).
#[derive(Clone)]
pub struct Parts {
    pub transcriber: Arc<dyn Transcriber>,
    pub engine: Arc<dyn speech::Engine>,
    /// The fake transcriber stands for the service on line too (`ESCOUADE_VOICE_TRANSCRIPT`, the end-to-end tests).
    pub fake_online: bool,
    pub models_url: String,
    pub voices_url: String,
}

/// The calls of the core, one per device.
pub struct Calls {
    calls: Mutex<HashMap<String, Arc<Call>>>,
    next: AtomicU64,
    parts: Mutex<Option<Parts>>,
    idle: Mutex<Duration>,
    long_turn: Mutex<Duration>,
}

impl Default for Calls {
    fn default() -> Self {
        Self {
            calls: Mutex::new(HashMap::new()),
            next: AtomicU64::new(1),
            parts: Mutex::new(None),
            idle: Mutex::new(IDLE),
            long_turn: Mutex::new(LONG_TURN),
        }
    }
}

impl Calls {
    /// What the calls hear and speak with (the tests).
    #[cfg(test)]
    pub fn set_parts(&self, parts: Parts) {
        *self.parts.lock() = Some(parts);
    }

    /// The silence that hangs up, and the length of a long turn (the tests).
    #[cfg(test)]
    pub fn set_times(&self, idle: Duration, long_turn: Duration) {
        *self.idle.lock() = idle;
        *self.long_turn.lock() = long_turn;
    }

    /// The call of `device`, if one is under way.
    pub fn of(&self, device: &str) -> Option<Arc<Call>> {
        self.calls.lock().get(device).cloned()
    }

    /// How many calls are under way.
    #[cfg(test)]
    pub fn count(&self) -> usize {
        self.calls.lock().len()
    }

    /// Whisper and Piper, as the app has them; in a debug build, `ESCOUADE_VOICE_TRANSCRIPT` and `ESCOUADE_SPEECH_FAKE`
    /// stand for them (the end-to-end tests), as for the desktop's voice (`Voice::for_app`).
    fn parts(&self, data: &std::path::Path) -> Parts {
        if let Some(p) = self.parts.lock().clone() {
            return p;
        }
        let var = |k: &str| {
            if cfg!(debug_assertions) {
                std::env::var(k).ok().filter(|v| !v.trim().is_empty())
            } else {
                None
            }
        };
        escouade_voice_local::install_logging_hooks();
        let fake = var("ESCOUADE_VOICE_TRANSCRIPT");
        let parts = Parts {
            fake_online: fake.is_some(),
            transcriber: match fake {
                Some(text) => Arc::new(crate::voice::transcribe::Fake::new(&text)),
                None => Arc::new(crate::voice::transcribe::Whisper::default()),
            },
            engine: match var("ESCOUADE_SPEECH_FAKE") {
                Some(log) => Arc::new(speech::Fake::new(Some(log.into()))),
                None => Arc::new(speech::piper::Piper::new(
                    data.join("voice").join("espeak-ng-data"),
                )),
            },
            models_url: var("ESCOUADE_VOICE_MODELS_URL")
                .unwrap_or_else(|| crate::voice::models::MODELS_URL.into()),
            voices_url: var("ESCOUADE_SPEECH_VOICES_URL")
                .unwrap_or_else(|| speech::VOICES_URL.into()),
        };
        *self.parts.lock() = Some(parts.clone());
        parts
    }
}

/// How a call is asked for.
pub struct Ask {
    pub target: Target,
    /// The channel's number, as the phone gave it, and where its messages go.
    pub number: u32,
    pub send: Send,
    pub resume: Option<String>,
}

impl Core {
    /// `car_voice_open` (CAR-3): a call of the device `device`, for `ask.target`; or the call `ask.resume` of that device
    /// taken up again on a new channel after a cut.
    pub fn car_voice_open(self: &Arc<Self>, device: &str, ask: Ask) -> Result<Opened> {
        if let Some(why) = self.car_refusal(true) {
            bail!(why);
        }
        // Taken up again after a cut: the same call, its sound on the new channel.
        if let Some(resume) = ask.resume.as_deref() {
            if let Some(call) = self.car_calls.of(device).filter(|c| c.id == resume) {
                *call.link.lock() = Link {
                    number: ask.number,
                    send: ask.send,
                };
                log::info!("car voice: call {} taken up again", call.id);
                let phase = call.phase();
                call.set_phase(phase, None);
                return Ok(Opened {
                    voice: call.id.clone(),
                });
            }
        }
        let agent = self.car_target(&ask.target)?;
        // One call at a time for a device: the one under way is hung up.
        if let Some(before) = self.car_calls.of(device) {
            self.car_voice_end(&before, "replaced");
        }
        let settings = self.settings.read().clone();
        let (mut choice, lang) = crate::commands::conv_choice(
            &settings,
            &*self.secrets,
            &crate::voice::online_catalog::CatalogStore::in_dir(&self.data.root().join("voice")),
        );
        // `voice.onlineAllowed` off: Whisper hears and Piper speaks, whatever the settings say.
        if self.locks.read().value(VOICE_ONLINE) == Some(&Value::Bool(false)) {
            choice.transcription = None;
            choice.transcription_error = None;
            choice.online = None;
            choice.online_error = None;
            choice.online_notice = None;
            choice.language = lang.to_string();
        }
        // The phone's echo canceller and its own volume.
        choice.volume = 1.0;
        let lang = if lang == "fr" { Lang::Fr } else { Lang::En };
        let id = format!(
            "v{}-{}",
            self.car_calls.next.fetch_add(1, Ordering::Relaxed),
            &crate::model::new_id()[..6]
        );
        let (tx, rx) = mpsc::channel();
        let call = Arc::new(Call {
            id: id.clone(),
            device: device.to_string(),
            target: ask.target.clone(),
            lang,
            link: Mutex::new(Link {
                number: ask.number,
                send: ask.send,
            }),
            fed: Fed::new(),
            decoder: Mutex::new(OpusIn::new().map_err(|e| anyhow!("{e}"))?),
            voice: OnceLock::new(),
            phase: Mutex::new(Phase::Preparing),
            told: Mutex::new(tx),
            closed: AtomicBool::new(false),
            session: AtomicU64::new(0),
            heard: AtomicU64::new(0),
            dropped: AtomicU64::new(0),
        });
        let parts = self.car_calls.parts(self.data.root());
        let voice = {
            let weak = Arc::downgrade(&call);
            let emit: crate::voice::Emit = Arc::new(move |e| {
                if let Some(c) = weak.upgrade() {
                    c.tell(Told::Voice(e));
                }
            });
            let weak = Arc::downgrade(&call);
            let output = stream::opus_output(Arc::new(move |packet: Vec<u8>| {
                if let Some(c) = weak.upgrade() {
                    let send = c.link.lock().send.clone();
                    send(InvokeResponseBody::Raw(packet));
                }
            }))
            .map_err(|e| anyhow!("{e}"))?;
            let source: Box<dyn Source> = call.fed.source();
            let mut v = Voice::new(
                source,
                parts.transcriber.clone(),
                crate::voice::models::Store {
                    dir: self.data.root().join("voice").join("models"),
                },
                parts.models_url.clone(),
                emit,
            )
            .with_speech(parts.engine.clone(), output);
            v.voices_url = parts.voices_url.clone();
            v.fake_online = parts.fake_online;
            Arc::new(v)
        };
        let _ = call.voice.set(voice.clone());
        self.car_calls
            .calls
            .lock()
            .insert(device.to_string(), call.clone());
        log::info!(
            "car voice: call {id} opened for {} ({})",
            match &call.target {
                Target::Agent(a) => a.as_str(),
                Target::Overseer => "the Overseer",
            },
            match (&choice.transcription, &choice.online) {
                (None, None) => "Whisper and Piper",
                (Some(_), None) => "a service on line and Piper",
                (None, Some(_)) => "Whisper and a voice on line",
                (Some(_), Some(_)) => "a service on line",
            }
        );
        call.set_phase(Phase::Preparing, None);
        let core = self.clone();
        let c = call.clone();
        std::thread::Builder::new()
            .name("car-voice".into())
            .spawn(move || core.car_call_run(c, voice, choice, agent, rx))
            .map_err(|e| anyhow!("{e}"))?;
        Ok(Opened { voice: id })
    }

    /// The agent a call talks to (the Overseer's, made if it is not yet), refused when it may not be called from the
    /// car: unknown, archived, of a private project (C11), or the Overseer off.
    fn car_target(self: &Arc<Self>, target: &Target) -> Result<String> {
        match target {
            Target::Overseer => {
                if !self.overseer_wanted() {
                    bail!(tr!(
                        "L’Overseer est éteint : allume-le dans Réglages › Overseer.",
                        "The Overseer is off: turn it on in Settings › Overseer."
                    ));
                }
                let h = self.overseer_ensure()?;
                let id = h.lock().meta.id.clone();
                Ok(id)
            }
            Target::Agent(id) => {
                let (archived, project) = {
                    let h = self
                        .agent(id)
                        .map_err(|_| anyhow!(tr!("Agent inconnu.", "Unknown agent.")))?;
                    let rt = h.lock();
                    (rt.meta.archived, rt.meta.project_id.clone())
                };
                let private = self
                    .projects
                    .read()
                    .iter()
                    .any(|p| p.id == project && p.private);
                if archived || private || self.is_overseer(id) {
                    bail!(tr!(
                        "Cet agent ne s’appelle pas depuis la voiture.",
                        "This agent cannot be called from the car."
                    ));
                }
                Ok(id.clone())
            }
        }
    }

    /// `car_voice_close`: the device hangs up its call (the one of `number`, when it says which).
    pub fn car_voice_close(&self, device: &str, number: Option<u32>) {
        if let Some(call) = self.car_calls.of(device) {
            if number.is_none_or(|n| call.link.lock().number == n) {
                self.car_voice_end(&call, "hungUp");
            }
        }
    }

    /// `car_voice_interrupt`: the device stops the reading of its call (« Arrêter », CAR-4); nothing when it does not
    /// speak.
    pub fn car_voice_interrupt(&self, device: &str, number: Option<u32>) {
        if let Some(call) = self.car_calls.of(device) {
            if number.is_none_or(|n| call.link.lock().number == n) {
                call.tell(Told::Interrupt);
            }
        }
    }

    /// A packet of the call of `device`, on its channel `number`: heard while it listens, dropped otherwise (the sound
    /// reaches the core only while the user speaks). Never kept.
    pub fn car_voice_feed(&self, device: &str, number: u32, packet: &[u8]) {
        let Some(call) = self.car_calls.of(device) else {
            return;
        };
        if call.link.lock().number != number || call.closed.load(Ordering::Acquire) {
            return;
        }
        if call.phase() != Phase::Listening || !call.fed.listening() {
            call.dropped.fetch_add(1, Ordering::Relaxed);
            return;
        }
        let decoded = call.decoder.lock().decode(packet);
        match decoded {
            Ok(samples) => {
                call.heard.fetch_add(1, Ordering::Relaxed);
                call.fed.push(&samples);
            }
            Err(e) => log::warn!("car voice: call {}: a packet not read ({e})", call.id),
        }
    }

    /// The call hung up: its voice stopped, the phone told, it is forgotten.
    fn car_voice_end(&self, call: &Arc<Call>, reason: &'static str) {
        if call.closed.swap(true, Ordering::AcqRel) {
            return;
        }
        {
            let mut calls = self.car_calls.calls.lock();
            if calls
                .get(&call.device)
                .is_some_and(|c| Arc::ptr_eq(c, call))
            {
                calls.remove(&call.device);
            }
        }
        if let Some(v) = call.voice.get() {
            v.conversation_stop();
        }
        *call.phase.lock() = Phase::Closed;
        call.send_json(json!({ "state": "closed", "reason": reason }));
        call.tell(Told::Close);
        log::info!("car voice: call {} closed ({reason})", call.id);
    }

    /// A call's thread: its voice made ready, then what it hears sent to the agent and what the agent says said, until
    /// it is hung up.
    fn car_call_run(
        self: Arc<Self>,
        call: Arc<Call>,
        voice: Arc<Voice>,
        choice: crate::voice::conversation::ConvChoice,
        agent: String,
        told: mpsc::Receiver<Told>,
    ) {
        let started = match self.car_voice_ready(&voice, choice) {
            Ok(s) => s,
            Err(e) => {
                log::warn!("car voice: call {}: no voice ({e:#})", call.id);
                if !call.closed.load(Ordering::Acquire) {
                    self.car_voice_end(&call, "failed");
                }
                return;
            }
        };
        call.session.store(started, Ordering::Release);
        if call.closed.load(Ordering::Acquire) {
            voice.conversation_stop();
            return;
        }
        call.set_phase(Phase::Listening, None);
        // The minute of silence of this call, as it was when it opened.
        let idle = *self.car_calls.idle.lock();
        let mut last = Instant::now();
        // A sentence under way: from its first word to its text, however long it is said, the call is not silent; as long
        // as its sound comes (a phone cut off mid-sentence leaves it silent).
        let mut hearing = false;
        let (mut fed, mut fed_at) = (call.heard.load(Ordering::Relaxed), Instant::now());
        let mut turn: Option<Turn> = None;
        // What is said next once the reading under way ends: listen, or hold for the turn.
        loop {
            let event = told.recv_timeout(TICK);
            if call.closed.load(Ordering::Acquire) {
                return;
            }
            match event {
                Ok(Told::Close) | Err(mpsc::RecvTimeoutError::Disconnected) => return,
                // The reading stops (no `ConvSpoken` follows a reading hushed): it listens, or waits for the turn.
                Ok(Told::Interrupt) => {
                    if call.phase() == Phase::Speaking {
                        last = Instant::now();
                        if turn.is_some() {
                            voice.conversation_end(started, false);
                            call.set_phase(Phase::Thinking, None);
                        } else {
                            voice.conversation_listen(started);
                            call.set_phase(Phase::Listening, None);
                        }
                    }
                }
                Ok(Told::Voice(e)) => match e {
                    VoiceEvent::ConvSpeech { .. } => {
                        hearing = true;
                        last = Instant::now();
                    }
                    VoiceEvent::ConvHeard { text, error, .. } => {
                        hearing = false;
                        last = Instant::now();
                        if let Some(e) = error {
                            log::warn!(
                                "car voice: call {}: a sentence not transcribed ({})",
                                call.id,
                                e.chars().take(200).collect::<String>()
                            );
                            self.car_say(&call, &voice, not_heard(call.lang));
                            continue;
                        }
                        let text = text.trim().to_string();
                        if text.is_empty() {
                            voice.conversation_listen(started);
                            continue;
                        }
                        call.set_phase(Phase::Thinking, Some(&text));
                        let sent_at = now_ms();
                        match self.car_send(&call.target, &agent, text) {
                            Ok(()) => {
                                turn = Some(Turn {
                                    agent: agent.clone(),
                                    sent_at,
                                    since: Instant::now(),
                                    noticed: false,
                                })
                            }
                            // Refused (the car denied here, an agent that acts without asking: kept for the phone):
                            // said, then it listens again.
                            Err(e) => {
                                let said = format!("{e:#}");
                                self.car_say(
                                    &call,
                                    &voice,
                                    &said.chars().take(300).collect::<String>(),
                                );
                            }
                        }
                    }
                    VoiceEvent::ConvSpoken { .. } => {
                        last = Instant::now();
                        if turn.is_some() {
                            voice.conversation_hold(started);
                            call.set_phase(Phase::Thinking, None);
                        } else {
                            voice.conversation_listen(started);
                            call.set_phase(Phase::Listening, None);
                        }
                    }
                    VoiceEvent::ConvEnded { error, .. } => {
                        if let Some(e) = error {
                            log::warn!("car voice: call {}: the voice ended ({e})", call.id);
                        }
                        self.car_voice_end(&call, "failed");
                        return;
                    }
                    _ => {}
                },
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
            // The turn under way: its end said, or its length, or what it asks.
            if let Some(t) = turn.as_mut() {
                if call.phase() == Phase::Speaking {
                    continue;
                }
                match self.car_turn_state(&t.agent, t.sent_at) {
                    TurnState::Ended { error, spoken } => {
                        turn = None;
                        last = Instant::now();
                        let answer = spoken
                            .map(|s| {
                                format!(
                                    "{}{s}{}",
                                    crate::voice::spoken::OPEN,
                                    crate::voice::spoken::CLOSE
                                )
                            })
                            .unwrap_or_default();
                        let said = crate::car::ear_text(call.lang, &answer, error);
                        self.car_say(&call, &voice, &said);
                    }
                    TurnState::Asks => {
                        turn = None;
                        last = Instant::now();
                        self.car_say(&call, &voice, crate::car::asking_text(call.lang));
                    }
                    TurnState::Runs => {
                        if !t.noticed && t.since.elapsed() >= *self.car_calls.long_turn.lock() {
                            t.noticed = true;
                            self.car_say(&call, &voice, long_turn(call.lang));
                        }
                    }
                }
                continue;
            }
            // A minute without speech nor a turn: hung up.
            let now_fed = call.heard.load(Ordering::Relaxed);
            if now_fed != fed {
                (fed, fed_at) = (now_fed, Instant::now());
            }
            let silent = !hearing || fed_at.elapsed() >= idle;
            if call.phase() == Phase::Listening && silent && last.elapsed() >= idle {
                self.car_voice_end(&call, "idle");
                return;
            }
        }
    }

    /// The voice of a call ready to listen: Whisper's model and Piper's voice downloaded the first time (on a server,
    /// where no window ever did). The conversation's session.
    fn car_voice_ready(
        &self,
        voice: &Arc<Voice>,
        choice: crate::voice::conversation::ConvChoice,
    ) -> Result<u64> {
        for _ in 0..3 {
            match voice
                .conversation_start(choice.clone())
                .map_err(|e| anyhow!(e.message(crate::i18n::ui(), std::env::consts::OS)))?
            {
                ConvStarted::Listening { session, .. } => return Ok(session),
                ConvStarted::NeedsModel { model, .. } => {
                    log::info!("car voice: downloading Whisper's model {model}");
                    let client = crate::voice::models::client(&self.settings.read())?;
                    tauri::async_runtime::block_on(voice.download(&client, &model))?;
                }
                ConvStarted::NeedsVoice { voice: v, .. } => {
                    log::info!("car voice: downloading the voice {v}");
                    let client = crate::voice::models::client(&self.settings.read())?;
                    tauri::async_runtime::block_on(voice.download_voice(&client, &v))?;
                }
                ConvStarted::Unavailable => bail!("no voice on this machine"),
            }
        }
        bail!("the voice could not be made ready")
    }

    /// `text` said in the call: it speaks, then (`ConvSpoken`) listens again or holds for the turn.
    fn car_say(&self, call: &Arc<Call>, voice: &Arc<Voice>, text: &str) {
        let session = call.session.load(Ordering::Acquire);
        call.set_phase(Phase::Speaking, None);
        if let Err(e) = voice.conversation_say(session, text) {
            log::warn!("car voice: call {}: nothing said ({e:?})", call.id);
            voice.conversation_listen(session);
            call.set_phase(Phase::Listening, None);
        }
    }

    /// What was heard, sent to whom the call talks to as a message `origin: car` (CAR-1).
    fn car_send(self: &Arc<Self>, target: &Target, agent: &str, text: String) -> Result<()> {
        let core = self.clone();
        let agent = agent.to_string();
        let overseer = *target == Target::Overseer;
        tauri::async_runtime::block_on(async move {
            if overseer {
                core.overseer_send_from(&text, Origin::Car)
                    .await
                    .map(|_| ())
            } else {
                core.send_message_origin(&agent, text, Vec::new(), Vec::new(), Origin::Car)
                    .await
            }
        })
    }

    /// Where the turn of `agent` sent at `sent_at` stands.
    fn car_turn_state(&self, agent: &str, sent_at: i64) -> TurnState {
        let Ok(h) = self.agent(agent) else {
            return TurnState::Ended {
                error: true,
                spoken: None,
            };
        };
        let mut rt = h.lock();
        match rt.meta.status {
            AgentStatus::Running => TurnState::Runs,
            AgentStatus::Waiting => TurnState::Asks,
            status => {
                // A turn is over once one ended after the message was sent.
                if rt.turn_ended_at.is_some_and(|at| at >= sent_at) {
                    TurnState::Ended {
                        error: status == AgentStatus::Error,
                        spoken: rt.car_spoken.take(),
                    }
                } else {
                    TurnState::Runs
                }
            }
        }
    }
}

// ---------- the setting of a space: « La voix en voiture, sur Travail » ----------

/// What the setting of the car's voice shows (`car_voice_get`): who hears and who speaks on this core, the services
/// there are and those whose key is kept on it (never a key), and whether its policy allows a service on line.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceView {
    /// `local` (Whisper on this machine) or `online`.
    pub transcription: String,
    pub service: String,
    /// `local` (Piper on this machine) or `online`.
    pub speech: String,
    pub speech_service: String,
    pub services: Vec<ServiceView>,
    pub keys: Vec<String>,
    pub online_allowed: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceView {
    pub id: String,
    pub label: String,
}

/// What the setting changes (`car_voice_set`).
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceChoice {
    pub transcription: String,
    pub service: String,
    pub speech: String,
    pub speech_service: String,
}

impl Core {
    /// The voice of this core as the car's calls take it (Réglages › Voix of a server space: « La voix en voiture »).
    pub fn car_voice_view(&self) -> VoiceView {
        let settings = self.settings.read().clone();
        VoiceView {
            transcription: settings.voice.transcription.clone(),
            service: settings.voice.online_service.clone(),
            speech: settings.voice.speech.engine.clone(),
            speech_service: settings.voice.speech.online_service.clone(),
            services: crate::voice::service::services()
                .iter()
                .map(|s| ServiceView {
                    id: s.id(),
                    label: s.label(),
                })
                .collect(),
            keys: crate::voice::online::usable_keys(&settings, &*self.secrets),
            online_allowed: self.locks.read().value(VOICE_ONLINE) != Some(&Value::Bool(false)),
        }
    }

    /// Who hears and who speaks in the car's calls on this core: its voice settings, the others as they are. A service
    /// on line refused by `voice.onlineAllowed`.
    pub fn car_voice_set(self: &Arc<Self>, choice: VoiceChoice) -> Result<VoiceView> {
        let online = |w: &str| w == "online";
        if (online(&choice.transcription) || online(&choice.speech))
            && self.locks.read().value(VOICE_ONLINE) == Some(&Value::Bool(false))
        {
            bail!(tr!(
                "Les services de voix en ligne sont interdits sur cet espace par sa stratégie (voice.onlineAllowed) : Whisper et Piper seulement.",
                "Online voice services are denied on this space by its policy (voice.onlineAllowed): Whisper and Piper only."
            ));
        }
        let known = |id: &str| id.is_empty() || crate::voice::service::find(id).is_some();
        if !known(&choice.service) || !known(&choice.speech_service) {
            bail!(tr!("Service de voix inconnu.", "Unknown voice service."));
        }
        let word = |w: &str| if online(w) { "online" } else { "local" }.to_string();
        let mut settings = self.settings.read().clone();
        settings.voice.transcription = word(&choice.transcription);
        settings.voice.speech.engine = word(&choice.speech);
        if !choice.service.is_empty() {
            settings.voice.online_service = choice.service;
        }
        if !choice.speech_service.is_empty() {
            settings.voice.speech.online_service = choice.speech_service;
        }
        self.save_settings(settings)?;
        log::info!("car voice: the voice of the calls changed");
        Ok(self.car_voice_view())
    }

    /// The key of `service` kept on this core, for the car's calls (on a server: its file of secrets, readable by its
    /// account alone). Never given back, never in the log.
    pub fn car_voice_key_set(&self, service: &str, key: &str) -> Result<VoiceView> {
        self.need_voice_plugin(service);
        crate::voice::online::save_key(&*self.secrets, service, key).map_err(|e| anyhow!(e))?;
        Ok(self.car_voice_view())
    }

    /// The key of `service` forgotten on this core.
    pub fn car_voice_key_delete(&self, service: &str) -> Result<VoiceView> {
        crate::voice::online::delete_key(&*self.secrets, service).map_err(|e| anyhow!(e))?;
        Ok(self.car_voice_view())
    }
}

/// Where a turn stands, as a call sees it.
enum TurnState {
    Runs,
    /// It waits for the user (a permission, a question): answered once stopped.
    Asks,
    Ended {
        error: bool,
        spoken: Option<String>,
    },
}

/// Said of a long turn (§ 4.3).
pub fn long_turn(lang: Lang) -> &'static str {
    match lang {
        Lang::Fr => "C’est parti, je te le dis quand c’est fini.",
        Lang::En => "On it, I’ll tell you when it’s done.",
    }
}

/// Said of a sentence the voice could not transcribe.
pub fn not_heard(lang: Lang) -> &'static str {
    match lang {
        Lang::Fr => "Je ne t’ai pas compris, redis-le.",
        Lang::En => "I didn’t get that, say it again.",
    }
}

#[cfg(test)]
#[path = "car_voice_tests.rs"]
mod tests;
