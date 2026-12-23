//! La voix sans fenêtre (CAR-3, ESC-725): a call from the car heard and spoken by the core, without a window. A WAV of
//! speech (`voice/testdata/question-fr.wav`) goes up as the phone sends it (Opus, 20 ms a packet, in real time); Whisper
//! (the fake transcriber of the tests, on its model) or a fake service on line (`FakeService`, standing for ElevenLabs as
//! a plugin would) hears it; the text goes to the agent of the fake `claude` as a message `car`; its passage `<spoken>`,
//! under `ear_text()`, is said by the fake voice and comes back in Opus. One call per device, hung up by the phone or
//! after its silence; the policies; nothing of the sound on the disk nor in the log. Then the same through the remote
//! API of the core without a window (`Headless`: `escouade-server`'s), over its WebSocket.

use super::*;
use crate::core_tests::{harness, Harness};
use crate::locks::{Locks, Managed, CAR_MODE, DICTATION, KEYS};
use crate::model::SpeechVoice;
use crate::voice::online::{OnlineError, Provider, Spec};
use crate::voice::online_catalog::{Listed, ServiceCatalog};
use crate::voice::online_speech::SpeakChoice;
use crate::voice::service::{LocalFuture, SendFuture, VoiceService};
use crate::voice::speech::Audio;
use crate::voice::transcribe;
use std::sync::atomic::AtomicBool;

const PHONE: &str = "tel-de-test";
/// The packet of the test WAV some 0.25 s before its first word (0.84 s in): its speech, then 3.7 s later its end.
const SPEECH_AT: usize = 30;

fn wav() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/voice/testdata/question-fr.wav")
}

/// The test WAV as the phone sends it: 48 kHz, Opus packets of 20 ms.
fn wav_packets() -> Vec<Vec<u8>> {
    let (mono, rate) = crate::voice::source::read_wav(&wav()).unwrap();
    let pcm = escouade_voice::resample(&mono, rate, stream::RATE);
    let mut enc = stream::OpusOut::new().unwrap();
    pcm.chunks(stream::FRAME)
        .map(|f| enc.encode(f).unwrap())
        .collect()
}

/// What the phone got: the channel's messages (and when, from the test's start), and the packets of the voice.
#[derive(Clone, Default)]
struct Phone {
    messages: Arc<Mutex<Vec<Value>>>,
    at: Arc<Mutex<Vec<u128>>>,
    packets: Arc<Mutex<Vec<Vec<u8>>>>,
    /// When each packet of sound came, from the test's start.
    sound_at: Arc<Mutex<Vec<u128>>>,
}

/// The test's start: when what it sees happened, in the message of a failure.
fn started() -> Instant {
    static AT: OnceLock<Instant> = OnceLock::new();
    *AT.get_or_init(Instant::now)
}

impl Phone {
    fn send(&self) -> super::Send {
        let p = self.clone();
        Arc::new(move |b| match b {
            InvokeResponseBody::Json(s) => {
                let mut messages = p.messages.lock();
                messages.push(serde_json::from_str(&s).unwrap());
                p.at.lock().push(started().elapsed().as_millis());
            }
            InvokeResponseBody::Raw(bytes) => {
                p.packets.lock().push(bytes);
                p.sound_at.lock().push(started().elapsed().as_millis());
            }
        })
    }

    /// How many sounds came between `from` and `to` (ms from the test's start), a gap of 300 ms parting two of them:
    /// the « taken » one, then each « pluplup » of the wait (ESC-986).
    fn sounds(&self, from: u128, to: u128) -> usize {
        let at = self.sound_at.lock();
        let mut n = 0;
        let mut before = None;
        for t in at.iter().copied().filter(|t| (from..to).contains(t)) {
            if before.is_none_or(|b| t - b > 300) {
                n += 1;
            }
            before = Some(t);
        }
        n
    }

    fn states(&self) -> Vec<String> {
        self.messages
            .lock()
            .iter()
            .map(|m| m["state"].as_str().unwrap_or("").to_string())
            .collect()
    }

    /// What the call told, for a failure's message: each state, when, and why it closed; never a text. Then what the
    /// log said (the test's own capture: never a text nor a sound either).
    fn story(&self) -> String {
        let at = self.at.lock().clone();
        let states = self
            .messages
            .lock()
            .iter()
            .zip(at)
            .map(|(m, ms)| match m["reason"].as_str() {
                Some(r) => format!("{ms} ms {} ({r})", m["state"].as_str().unwrap_or("")),
                None => format!("{ms} ms {}", m["state"].as_str().unwrap_or("")),
            })
            .collect::<Vec<_>>()
            .join(", ");
        let log = captured()
            .lock()
            .iter()
            .filter(|l| l.contains("voice"))
            .cloned()
            .collect::<Vec<_>>()
            .join("\n  ");
        format!("states: {states}\nlog:\n  {log}")
    }

    /// The `n`th message whose state is `state` (from 1), waited 60 s at most (a debug build's voice is slow on the
    /// CI's Mac).
    fn wait(&self, state: &str, n: usize) -> Value {
        let end = Instant::now() + Duration::from_secs(60);
        loop {
            if let Some(m) = self
                .messages
                .lock()
                .iter()
                .filter(|m| m["state"] == state)
                .nth(n - 1)
            {
                return m.clone();
            }
            assert!(
                Instant::now() < end,
                "no {state} #{n}: {:?}",
                self.messages.lock()
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// The first sentence heard: its `thinking` with its text (the one before the listening, while the voice gets
    /// ready, has none).
    fn heard(&self) -> Value {
        let end = Instant::now() + Duration::from_secs(60);
        loop {
            if let Some(m) = self
                .messages
                .lock()
                .iter()
                .find(|m| m["state"] == "thinking" && m["text"].is_string())
            {
                return m.clone();
            }
            assert!(
                Instant::now() < end,
                "nothing heard: {:?}",
                self.messages.lock()
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

/// When the packet `i` of a sound sent from `start` is due: 20 ms each, as they were said.
fn due(start: Instant, i: usize) -> Instant {
    start + Duration::from_millis(20) * i as u32
}

/// The packets of `packets` sent on the call of `device`, in real time: each at its time from the first, not 20 ms
/// after the one before. A thread that a loaded machine wakes late sends what it owes at once, as a phone's network
/// hands over what it held; on the CI's Mac, 20 ms after each packet made the sound come four times slower than said
/// (ESC-843).
fn play(core: &Arc<Core>, device: &str, number: u32, packets: &[Vec<u8>]) {
    let start = Instant::now();
    for (i, p) in packets.iter().enumerate() {
        std::thread::sleep(due(start, i).saturating_duration_since(Instant::now()));
        core.car_voice_feed(device, number, p);
    }
    std::thread::sleep(due(start, packets.len()).saturating_duration_since(Instant::now()));
}

/// The fake voice and the fake Whisper of a call; Whisper's model and the voice of the settings put on the disk, as
/// downloaded.
fn ready(h: &Harness, heard: &str) -> (Arc<transcribe::Fake>, Arc<speech::Fake>) {
    let t = Arc::new(transcribe::Fake::new(heard));
    let e = Arc::new(speech::Fake::new(None));
    h.core.car_calls.set_parts(Parts {
        transcriber: t.clone(),
        engine: e.clone(),
        fake_online: false,
        models_url: "http://127.0.0.1:9/models".into(),
        voices_url: "http://127.0.0.1:9/voices".into(),
    });
    put_voice_files(&h.core);
    (t, e)
}

fn put_voice_files(core: &Arc<Core>) {
    let settings = core.settings.read().clone();
    let voice = core.data.root().join("voice");
    let model = crate::voice::models::find(&settings.voice.model).unwrap_or_else(|| {
        crate::voice::models::find(crate::voice::models::DEFAULT_MODEL).unwrap()
    });
    let store = crate::voice::models::Store {
        dir: voice.join("models"),
    };
    std::fs::create_dir_all(&store.dir).unwrap();
    std::fs::File::create(store.path(model.id))
        .unwrap()
        .set_len(model.size)
        .unwrap();
    let lang = crate::commands::speech_lang(&settings);
    let id = settings.voice.speech.voice(lang);
    let info = speech::catalog::find(&id).unwrap();
    let voices = speech::VoiceStore {
        dir: voice.join("voices"),
    };
    std::fs::create_dir_all(&voices.dir).unwrap();
    std::fs::File::create(voices.model(&id))
        .unwrap()
        .set_len(info.onnx_size)
        .unwrap();
    std::fs::File::create(voices.config(&id))
        .unwrap()
        .set_len(info.json_size)
        .unwrap();
}

fn open(
    core: &Arc<Core>,
    device: &str,
    target: Target,
    phone: &Phone,
    number: u32,
) -> Result<Opened> {
    core.car_voice_open(
        device,
        Ask {
            target,
            number,
            send: phone.send(),
            resume: None,
        },
    )
}

fn policy(pairs: &[(&str, Value)]) -> Locks {
    Locks::compute(
        KEYS,
        None,
        &Managed {
            values: pairs
                .iter()
                .map(|(k, v)| {
                    (
                        (*k).to_owned(),
                        (v.clone(), "the machine's policy".to_owned()),
                    )
                })
                .collect(),
            warnings: Vec::new(),
        },
    )
}

/// The user's items of the agent `id`'s conversation.
fn users(h: &Harness, id: &str) -> Vec<Value> {
    h.items(id)
        .into_iter()
        .filter(|i| i["kind"] == "user")
        .collect()
}

/// The files of `dir`, with their length and time, to see what a call wrote.
fn files(dir: &std::path::Path) -> HashMap<std::path::PathBuf, (u64, std::time::SystemTime)> {
    let mut out = HashMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            match e.metadata() {
                Ok(m) if m.is_dir() => stack.push(p),
                Ok(m) => {
                    out.insert(p, (m.len(), m.modified().unwrap()));
                }
                Err(_) => {}
            }
        }
    }
    out
}

/// What the log was told in this process (nextest runs each test in its own).
fn captured() -> &'static Mutex<Vec<String>> {
    static LINES: OnceLock<Mutex<Vec<String>>> = OnceLock::new();
    LINES.get_or_init(|| Mutex::new(Vec::new()))
}

struct Capture;

impl log::Log for Capture {
    fn enabled(&self, _: &log::Metadata) -> bool {
        true
    }
    fn log(&self, r: &log::Record) {
        captured().lock().push(format!(
            "{} ms {} {}",
            started().elapsed().as_millis(),
            r.target(),
            r.args()
        ));
    }
    fn flush(&self) {}
}

fn capture_log() -> bool {
    started();
    static INSTALLED: OnceLock<bool> = OnceLock::new();
    *INSTALLED.get_or_init(|| {
        let ok = log::set_boxed_logger(Box::new(Capture)).is_ok();
        if ok {
            log::set_max_level(log::LevelFilter::Debug);
        }
        ok
    })
}

#[tokio::test(flavor = "multi_thread")]
async fn a_call_hears_the_wav_by_whisper_sends_a_car_message_and_says_the_passage_in_opus() {
    let logged = capture_log();
    let h = harness("car-voice-whisper");
    let (p, _) = h.project(false).await;
    let id = h.core.create_agent(&p.id, None).await.unwrap().meta.id;
    let (t, e) = ready(&h, "Où en es-tu ?");
    let before = files(&h.dir);
    let started = std::time::SystemTime::now();
    let phone = Phone::default();
    let opened = open(&h.core, PHONE, Target::Agent(id.clone()), &phone, 3).unwrap();
    assert!(opened.voice.starts_with('v'));
    phone.wait("listening", 1);
    // The WAV, as the phone sends it.
    let core = h.core.clone();
    let packets = wav_packets();
    let sent = packets.len();
    tokio::task::spawn_blocking(move || play(&core, PHONE, 3, &packets))
        .await
        .unwrap();
    // Heard by Whisper (the fake, on its model), at 16 kHz, in the conversation's language.
    let heard = phone.heard();
    assert_eq!(heard["text"], json!("Où en es-tu ?"));
    let calls = t.calls.lock().clone();
    assert_eq!(calls.len(), 1, "{calls:?}");
    // The sentence (3.7 s of speech, its lead and its silence) at 16 kHz.
    assert!(
        calls[0].0 > 16_000 * 3 && calls[0].0 < 16_000 * 7,
        "{calls:?}"
    );
    assert!(
        !t.models.lock()[0].as_os_str().is_empty(),
        "Whisper's model"
    );
    // Sent to the agent as a message said in the car.
    h.wait("the car's message", |h| !users(h, &id).is_empty())
        .await;
    let u = &users(&h, &id)[0];
    assert_eq!(u["origin"], json!("car"));
    assert!(u["text"].as_str().unwrap().starts_with("Où en es-tu ?"));
    // The passage `<spoken>` of its turn, under `ear_text`, said by the voice, in Opus.
    phone.wait("speaking", 1);
    phone.wait("listening", 2);
    assert_eq!(
        *e.said.lock(),
        vec!["C'est noté, je m'en occupe.".to_string()]
    );
    let back = phone.packets.lock().clone();
    assert!(back.len() > 20, "{} packets", back.len());
    let mut dec = stream::OpusIn::new().unwrap();
    for p in &back {
        assert_eq!(dec.decode(p).unwrap().len(), stream::FRAME);
    }
    let call = h.core.car_calls.of(PHONE).unwrap();
    // Heard while it listened; what came while it thought was dropped, never heard.
    assert!(call.heard.load(Ordering::Relaxed) > 0);
    assert_eq!(
        call.heard.load(Ordering::Relaxed) + call.dropped.load(Ordering::Relaxed),
        sent as u64
    );
    h.core.car_voice_close(PHONE, Some(3));
    let closed = phone.wait("closed", 1);
    assert_eq!(closed["reason"], json!("hungUp"));
    assert_eq!(h.core.car_calls.count(), 0);
    // Nothing of the sound on the disk: no file written since that holds a sound.
    for (path, (len, at)) in files(&h.dir) {
        if before.get(&path) == Some(&(len, at)) || at < started {
            continue;
        }
        let name = path.to_string_lossy().to_lowercase();
        for ext in [".wav", ".opus", ".ogg", ".pcm", ".raw", ".caf"] {
            assert!(!name.ends_with(ext), "{name}");
        }
        let head: Vec<u8> = std::fs::read(&path)
            .unwrap_or_default()
            .into_iter()
            .take(4)
            .collect();
        assert!(head != b"RIFF" && head != b"OggS", "{name}");
    }
    // Nor in the log: the opening and the closing, never what was heard or said.
    if logged {
        let log = captured().lock().join("\n");
        assert!(log.contains("car voice: call"), "{log}");
        for text in ["Où en es-tu", "C'est noté", "je m'en occupe"] {
            assert!(!log.contains(text), "{text} in the log");
        }
    }
}

/// A fake service on line, standing for ElevenLabs as its plugin would: it hears every sentence as `text`, reads a
/// tone, and keeps what it was asked (the key, the samples, the sentences).
struct FakeService {
    text: String,
    heard: Mutex<Vec<(String, usize, String)>>,
    read: Mutex<Vec<String>>,
}

impl VoiceService for FakeService {
    fn id(&self) -> String {
        "elevenlabs".into()
    }
    fn label(&self) -> String {
        "ElevenLabs".into()
    }
    fn account_entry(&self) -> String {
        Provider::ElevenLabs.entry()
    }
    fn default_model(&self) -> String {
        Provider::ElevenLabs.model().into()
    }
    fn transcribe(
        &self,
        spec: &Spec,
        samples: &[f32],
        language: &str,
        _: &Arc<AtomicBool>,
    ) -> std::result::Result<String, OnlineError> {
        self.heard
            .lock()
            .push((spec.key.clone(), samples.len(), language.to_string()));
        Ok(self.text.clone())
    }
    fn offers_live(&self) -> bool {
        false
    }
    fn live_model(&self, chosen: &str) -> String {
        chosen.into()
    }
    fn open_live(
        &self,
        _: &Spec,
        _: &str,
        _: u32,
        _: crate::voice::live::Partial,
    ) -> crate::voice::live::LiveStream {
        unreachable!("not live")
    }
    fn max_chars(&self) -> usize {
        1_000
    }
    fn speak<'a>(
        &'a self,
        _: &'a Spec,
        _: &'a SpeakChoice,
        sentence: &'a str,
        _: &'a AtomicBool,
        on: &'a mut dyn FnMut(Audio),
    ) -> LocalFuture<'a, std::result::Result<Option<Duration>, OnlineError>> {
        self.read.lock().push(sentence.to_string());
        Box::pin(async move {
            on(Audio {
                samples: (0..8_000).map(|i| (i as f32 * 0.07).sin() * 0.3).collect(),
                rate: 16_000,
            });
            Ok(Some(Duration::from_millis(5)))
        })
    }
    fn catalog(&self, listed: Option<&Listed>, error: Option<String>) -> ServiceCatalog {
        crate::voice::online_catalog::catalog(Provider::ElevenLabs, listed, error)
    }
    fn list<'a>(&'a self, _: &'a Spec) -> SendFuture<'a, std::result::Result<Listed, OnlineError>> {
        Box::pin(async move { Err(OnlineError::Network(Provider::ElevenLabs, "fake".into())) })
    }
}

/// The voice of the settings on line: ElevenLabs hears and speaks, its key kept on the core (`dictation-elevenlabs`).
fn on_line(h: &Harness) -> Arc<FakeService> {
    let svc = Arc::new(FakeService {
        text: "Lance les tests".into(),
        heard: Mutex::new(Vec::new()),
        read: Mutex::new(Vec::new()),
    });
    crate::voice::service::register(svc.clone());
    {
        let mut s = h.core.settings.write();
        s.voice.transcription = "online".into();
        s.voice.online_service = "elevenlabs".into();
        s.voice.speech.engine = "online".into();
        s.voice.speech.online_service = "elevenlabs".into();
    }
    crate::voice::online::save_key(&*h.core.secrets, "elevenlabs", "sk-fake-1234").unwrap();
    svc
}

#[tokio::test(flavor = "multi_thread")]
async fn a_call_is_heard_and_spoken_by_the_service_set_with_the_core_s_key() {
    let logged = capture_log();
    let h = harness("car-voice-online");
    let (p, _) = h.project(false).await;
    let id = h.core.create_agent(&p.id, None).await.unwrap().meta.id;
    let (t, e) = ready(&h, "jamais");
    let svc = on_line(&h);
    let phone = Phone::default();
    // Encoded before the call: in a debug build, it takes longer than the silence before the speech.
    let packets = wav_packets();
    open(&h.core, PHONE, Target::Agent(id.clone()), &phone, 1).unwrap();
    phone.wait("listening", 1);
    let core = h.core.clone();
    tokio::task::spawn_blocking(move || play(&core, PHONE, 1, &packets))
        .await
        .unwrap();
    assert_eq!(phone.heard()["text"], json!("Lance les tests"));
    // The service heard it, with the key of the core; Whisper heard nothing.
    let heard = svc.heard.lock().clone();
    assert_eq!(heard.len(), 1);
    assert_eq!(heard[0].0, "sk-fake-1234");
    assert!(heard[0].1 > 16_000 * 3, "{heard:?}");
    assert!(t.calls.lock().is_empty());
    h.wait("the car's message", |h| !users(h, &id).is_empty())
        .await;
    assert_eq!(users(&h, &id)[0]["origin"], json!("car"));
    // The service read the passage, Piper nothing; the phone got it in Opus.
    phone.wait("listening", 2);
    assert_eq!(
        *svc.read.lock(),
        vec!["C'est noté, je m'en occupe.".to_string()]
    );
    assert!(e.said.lock().is_empty());
    assert!(phone.packets.lock().len() > 10);
    // The key never in the log, nor on the phone.
    for m in phone.messages.lock().iter() {
        assert!(!m.to_string().contains("sk-fake"), "{m}");
    }
    if logged {
        assert!(!captured().lock().join("\n").contains("sk-fake"));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn voice_online_allowed_off_brings_the_call_back_to_whisper_and_piper() {
    let h = harness("car-voice-local-only");
    let (p, _) = h.project(false).await;
    let id = h.core.create_agent(&p.id, None).await.unwrap().meta.id;
    let (t, e) = ready(&h, "Où en es-tu ?");
    let svc = on_line(&h);
    *h.core.locks.write() = policy(&[(VOICE_ONLINE, json!(false))]);
    let phone = Phone::default();
    // Encoded before the call: in a debug build, it takes longer than the silence before the speech.
    let packets = wav_packets();
    open(&h.core, PHONE, Target::Agent(id), &phone, 1).unwrap();
    phone.wait("listening", 1);
    let core = h.core.clone();
    tokio::task::spawn_blocking(move || play(&core, PHONE, 1, &packets))
        .await
        .unwrap();
    assert_eq!(phone.heard()["text"], json!("Où en es-tu ?"));
    phone.wait("listening", 2);
    assert_eq!(t.calls.lock().len(), 1);
    assert!(svc.heard.lock().is_empty() && svc.read.lock().is_empty());
    assert_eq!(e.said.lock().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_policies_refuse_the_call_and_the_window_never_calls() {
    let h = harness("car-voice-policies");
    let (p, _) = h.project(false).await;
    let id = h.core.create_agent(&p.id, None).await.unwrap().meta.id;
    ready(&h, "x");
    let phone = Phone::default();
    for (key, value) in [(CAR_MODE, json!(false)), (DICTATION, json!(false))] {
        *h.core.locks.write() = policy(&[(key, value)]);
        let e = open(&h.core, PHONE, Target::Agent(id.clone()), &phone, 1).unwrap_err();
        assert!(e.to_string().contains(key), "{key}: {e}");
        assert_eq!(h.core.car_calls.count(), 0);
    }
    *h.core.locks.write() = policy(&[]);
    // An unknown agent, an agent of a private project, the Overseer off.
    assert!(open(&h.core, PHONE, Target::Agent("nope".into()), &phone, 1).is_err());
    assert!(open(&h.core, PHONE, Target::Overseer, &phone, 1).is_err());
    {
        let mut projects = h.core.projects.write();
        projects.iter_mut().find(|x| x.id == p.id).unwrap().private = true;
    }
    assert!(open(&h.core, PHONE, Target::Agent(id), &phone, 1).is_err());
    assert_eq!(h.core.car_calls.count(), 0);
    assert!(phone.messages.lock().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn one_call_at_a_time_per_device_and_one_hung_up_or_silent_for_a_minute_is_closed() {
    let h = harness("car-voice-one");
    let (p, _) = h.project(false).await;
    let a = h.core.create_agent(&p.id, None).await.unwrap().meta.id;
    let b = h.core.create_agent(&p.id, None).await.unwrap().meta.id;
    ready(&h, "x");
    let (first, second, other) = (Phone::default(), Phone::default(), Phone::default());
    let one = open(&h.core, PHONE, Target::Agent(a.clone()), &first, 1).unwrap();
    first.wait("listening", 1);
    // Another call of the same phone hangs the first one up.
    let two = open(&h.core, PHONE, Target::Agent(b), &second, 2).unwrap();
    assert_ne!(one.voice, two.voice);
    assert_eq!(first.wait("closed", 1)["reason"], json!("replaced"));
    assert_eq!(h.core.car_calls.count(), 1);
    assert_eq!(h.core.car_calls.of(PHONE).unwrap().id(), two.voice);
    // Another phone has its own.
    open(&h.core, "autre-tel", Target::Agent(a), &other, 1).unwrap();
    assert_eq!(h.core.car_calls.count(), 2);
    second.wait("listening", 1);
    other.wait("listening", 1);
    // A packet of the first call's channel is no longer heard.
    let packets = wav_packets();
    h.core.car_voice_feed(PHONE, 1, &packets[50]);
    assert_eq!(
        h.core
            .car_calls
            .of(PHONE)
            .unwrap()
            .heard
            .load(Ordering::Relaxed),
        0
    );
    // Taken up again after a cut, on a new channel: the same call.
    let again = Phone::default();
    let resumed = h
        .core
        .car_voice_open(
            PHONE,
            Ask {
                target: Target::Overseer,
                number: 9,
                send: again.send(),
                resume: Some(two.voice.clone()),
            },
        )
        .unwrap();
    assert_eq!(resumed.voice, two.voice);
    again.wait("listening", 1);
    // Hung up by the phone: closed, its channel told.
    h.core.car_voice_close(PHONE, Some(9));
    assert_eq!(again.wait("closed", 1)["reason"], json!("hungUp"));
    assert_eq!(h.core.car_calls.count(), 1);
    // A call where nothing is said for its minute (a second here) is hung up by the core.
    h.core.car_calls.set_idle(Duration::from_millis(800));
    let quiet = Phone::default();
    let a2 = h.core.create_agent(&p.id, None).await.unwrap().meta.id;
    open(&h.core, PHONE, Target::Agent(a2), &quiet, 4).unwrap();
    quiet.wait("listening", 1);
    let closed = quiet.wait("closed", 1);
    assert_eq!(closed["reason"], json!("idle"));
    assert!(h.core.car_calls.of(PHONE).is_none());
    // The other phone's call, opened before the shorter minute, goes on.
    assert!(h.core.car_calls.of("autre-tel").is_some());
}

#[tokio::test(flavor = "multi_thread")]
async fn arreter_stops_the_reading_and_the_call_listens_again_at_once() {
    let h = harness("car-voice-interrupt");
    let (p, _) = h.project(false).await;
    let id = h.core.create_agent(&p.id, None).await.unwrap().meta.id;
    ready(&h, "x");
    let phone = Phone::default();
    open(&h.core, PHONE, Target::Agent(id), &phone, 3).unwrap();
    phone.wait("listening", 1);
    // Nothing to stop while it listens: no state comes.
    let before = phone.states();
    h.core.car_voice_interrupt(PHONE, Some(3));
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(phone.states(), before);
    // A reading of 4 s (the fake voice: 50 ms a character), stopped after its start by « Arrêter ».
    let call = h.core.car_calls.of(PHONE).unwrap();
    let voice = call.voice.get().unwrap().clone();
    h.core.car_say(
        &call,
        &voice,
        &"Une très longue réponse qui ne finit pas. ".repeat(3),
    );
    phone.wait("speaking", 1);
    while phone.packets.lock().is_empty() {
        std::thread::sleep(Duration::from_millis(10));
    }
    let at = Instant::now();
    // Another channel's interruption is not this call's.
    h.core.car_voice_interrupt(PHONE, Some(8));
    h.core.car_voice_interrupt(PHONE, Some(3));
    phone.wait("listening", 2);
    assert!(at.elapsed() < Duration::from_secs(2), "{:?}", at.elapsed());
    // The reading is over: a few packets ahead of the clock at most, then nothing.
    std::thread::sleep(Duration::from_millis(300));
    let n = phone.packets.lock().len();
    std::thread::sleep(Duration::from_millis(600));
    assert_eq!(phone.packets.lock().len(), n);
    assert!(n < 100, "{n} packets: the reading went on");
    // It hears again: a packet sent now is heard.
    let packets = wav_packets();
    h.core.car_voice_feed(PHONE, 3, &packets[10]);
    assert_eq!(call.heard.load(Ordering::Relaxed), 1);
    h.core.car_voice_close(PHONE, None);
    phone.wait("closed", 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_long_turn_says_no_word_until_its_answer_and_the_overseer_is_called_too() {
    let h = harness("car-voice-long");
    let (p, _) = h.project(false).await;
    let id = h.core.create_agent(&p.id, None).await.unwrap().meta.id;
    let (_, e) = ready(&h, "Prends ton temps, ça peut durer longtemps, 20 s");
    // A long turn (its answer comes after 20 s); the silence of a minute (15 s here) does not count while the
    // turn goes on. Not shorter: on the CI's Mac the first word is heard more than 5 s after the call listens (the
    // bêta 10's CI, 2026-12-06), and a silence shorter than that hangs up before it.
    h.core.car_calls.set_idle(Duration::from_secs(15));
    let phone = Phone::default();
    // Encoded before the call: in a debug build, it takes longer than the silence before the speech.
    let packets = wav_packets();
    open(&h.core, PHONE, Target::Agent(id), &phone, 1).unwrap();
    phone.wait("listening", 1);
    let core = h.core.clone();
    tokio::task::spawn_blocking(move || play(&core, PHONE, 1, &packets))
        .await
        .unwrap();
    phone.wait("listening", 2);
    let said = e.said.lock().clone();
    assert_eq!(said, vec!["C'est noté, je m'en occupe.".to_string()]);
    // No « C'est parti » (ESC-986): from the sentence to the answer, the call only thinks.
    let states = phone.states();
    assert!(
        !states.windows(2).any(|w| w == ["speaking", "thinking"]),
        "{states:?}"
    );
    h.core.car_voice_close(PHONE, None);
    phone.wait("closed", 1);

    // The Overseer, called as an agent is.
    {
        let mut s = h.core.settings.write();
        s.overseer.enabled = true;
        s.mcp_enabled = true;
    }
    let (_, e) = ready(&h, "Qu’est-ce qui m’attend ?");
    let phone = Phone::default();
    // Encoded before the call: in a debug build, it takes longer than the silence before the speech.
    let packets = wav_packets();
    open(&h.core, PHONE, Target::Overseer, &phone, 2).unwrap();
    phone.wait("listening", 1);
    let core = h.core.clone();
    tokio::task::spawn_blocking(move || play(&core, PHONE, 2, &packets))
        .await
        .unwrap();
    phone.wait("speaking", 1);
    phone.wait("listening", 2);
    assert_eq!(
        *e.said.lock(),
        vec!["C’est noté, je m’en occupe.".to_string()]
    );
    let kept = h.core.overseer.state.lock().messages.clone();
    assert!(kept.iter().any(|m| m.origin == Origin::Car));
}

/// `f` true, waited 60 s at most (a debug build's voice is slow on the CI's Mac); else what the call of `phone` told.
fn until(phone: &Phone, what: &str, f: impl Fn() -> bool) {
    let end = Instant::now() + Duration::from_secs(60);
    while !f() {
        assert!(Instant::now() < end, "never: {what}\n{}", phone.story());
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The call of `PHONE`, still open; else what it told.
fn call_of(h: &Harness, phone: &Phone) -> Arc<Call> {
    h.core
        .car_calls
        .of(PHONE)
        .unwrap_or_else(|| panic!("the call is closed\n{}", phone.story()))
}

/// The WAV sent on the call of `device` from a thread of its own, in real time.
async fn say(core: &Arc<Core>, number: u32, packets: &[Vec<u8>]) {
    let core = core.clone();
    let packets = packets.to_vec();
    tokio::task::spawn_blocking(move || play(&core, PHONE, number, &packets))
        .await
        .unwrap();
}

/// ESC-837: while the agent works, the call listens on. Each sentence said goes to it as a `car` message, by the path
/// of one typed in its window during a turn (queued behind it, Claude Code), in order, each acknowledged by its short
/// sound without a word said nor a packet dropped; a « oui » among them is a message, no green light; the turn's answer
/// is said, then « Il continue… » once, then the answer of the turn they started.
#[tokio::test(flavor = "multi_thread")]
async fn sentences_said_while_the_agent_works_reach_it_in_order_acknowledged_and_its_new_turn_is_said_once(
) {
    let logged = capture_log();
    let h = harness("car-voice-add");
    let (p, folder) = h.project(false).await;
    let id = h.core.create_agent(&p.id, None).await.unwrap().meta.id;
    // The long turn ends when the test says so (the file `fin-du-tour` in its folder), not after a time a slow machine
    // outlasts while the sentences are said (ESC-843).
    let (t, e) = ready(
        &h,
        "Prends ton temps, ça peut durer longtemps, jusqu'à fin-du-tour|Ajoute les tests du parseur|oui",
    );
    h.core.car_calls.set_idle(Duration::from_secs(15));
    let phone = Phone::default();
    let packets = wav_packets();
    open(&h.core, PHONE, Target::Agent(id.clone()), &phone, 1).unwrap();
    phone.wait("listening", 1);
    say(&h.core, 1, &packets).await;
    let call = call_of(&h, &phone);
    // Its sound, then the call thinks and listens on, without a word.
    until(&phone, "the first message", || users(&h, &id).len() == 1);
    until(&phone, "thinking", || call.phase() == Phase::Thinking);
    assert_eq!(call.acks.load(Ordering::Relaxed), 1);
    let dropped = call.dropped.load(Ordering::Relaxed);
    let before = phone.states().len();
    // A sentence said while it works: heard (nothing dropped), sent as said in the car, queued behind the turn.
    say(&h.core, 1, &packets).await;
    until(&phone, "the second message", || users(&h, &id).len() == 2);
    assert_eq!(
        call.dropped.load(Ordering::Relaxed),
        dropped,
        "{}",
        phone.story()
    );
    let u = &users(&h, &id)[1];
    assert_eq!(u["origin"], json!("car"));
    assert_eq!(u["queued"], json!(true));
    assert!(u["text"]
        .as_str()
        .unwrap()
        .starts_with("Ajoute les tests du parseur"));
    // Acknowledged by its sound alone: no word said, the call never stopped listening.
    until(&phone, "its sound", || {
        call.acks.load(Ordering::Relaxed) == 2
    });
    assert!(e.said.lock().is_empty());
    assert!(
        !phone.states()[before..].iter().any(|s| s != "thinking"),
        "{:?}",
        phone.states()
    );
    // Another, in its order: a « oui » is a message like the others, its turn born in the car (no green light).
    say(&h.core, 1, &packets).await;
    until(&phone, "the third message", || users(&h, &id).len() == 3);
    assert_eq!(
        call.dropped.load(Ordering::Relaxed),
        dropped,
        "{}",
        phone.story()
    );
    let u = &users(&h, &id)[2];
    assert_eq!(u["origin"], json!("car"));
    assert!(u["text"].as_str().unwrap().starts_with("oui"));
    assert!(h.core.car_turn(&id));
    assert!(h.core.asks_all().is_empty());
    until(&phone, "its sound", || {
        call.acks.load(Ordering::Relaxed) == 3
    });
    assert_eq!(t.calls.lock().len(), 3, "{}", phone.story());
    std::fs::write(folder.join("fin-du-tour"), "").unwrap();
    // The turn's answer, « Il continue… » once, then the answer of the turn they started.
    phone.wait("listening", 2);
    assert_eq!(
        e.said.lock().join(" "),
        "C'est noté, je m'en occupe. Il continue avec ce que tu as ajouté. C'est noté, je m'en occupe."
    );
    h.core.car_voice_close(PHONE, None);
    phone.wait("closed", 1);
    // Nothing of what was said in the log.
    if logged {
        let log = captured().lock().join("\n");
        for text in ["Ajoute les tests", "parseur", "Il continue"] {
            assert!(!log.contains(text), "{text} in the log");
        }
    }
}

fn now() -> u128 {
    started().elapsed().as_millis()
}

/// Two turns of the « thinking » sound, and a little: long enough to hear that it goes on, or that it is over.
const WAITING: Duration = Duration::from_millis(3600);

/// ESC-986: a sentence has one short sound at its end, before it is transcribed; then the « thinking » sound comes back
/// until the answer, its transcription included. Once the answer is said, neither: the call is silent, and that
/// silence hangs it up.
#[tokio::test(flavor = "multi_thread")]
async fn a_sentence_sounds_taken_at_its_end_then_thinking_until_the_answer_and_the_silence_after_hangs_up(
) {
    capture_log();
    let h = harness("car-voice-taken");
    let (p, _) = h.project(false).await;
    let id = h.core.create_agent(&p.id, None).await.unwrap().meta.id;
    let (_, e) = ready(&h, "x");
    let mut slow = transcribe::Fake::new("Où en es-tu ?");
    slow.delay = Duration::from_secs(5);
    let parts = h.core.car_calls.parts(h.core.data.root());
    h.core.car_calls.set_parts(Parts {
        transcriber: Arc::new(slow),
        ..parts
    });
    h.core.car_calls.set_idle(Duration::from_secs(5));
    let phone = Phone::default();
    let packets = wav_packets();
    open(&h.core, PHONE, Target::Agent(id.clone()), &phone, 1).unwrap();
    phone.wait("listening", 1);
    let call = call_of(&h, &phone);
    assert!(phone.packets.lock().is_empty());
    let core = h.core.clone();
    let said = std::thread::spawn(move || play(&core, PHONE, 1, &packets[SPEECH_AT..]));
    until(&phone, "the sound of a sentence taken", || {
        !phone.packets.lock().is_empty()
    });
    let taken = now();
    // Not transcribed yet: neither its text nor its message.
    assert_eq!(call.acks.load(Ordering::Relaxed), 1);
    assert_eq!(call.phase(), Phase::Listening);
    assert!(users(&h, &id).is_empty());
    // Still not (5 s): the thinking sound goes on meanwhile.
    std::thread::sleep(WAITING);
    assert_eq!(call.phase(), Phase::Listening, "{}", phone.story());
    let n = phone.sounds(0, now());
    assert!(n >= 3, "{n} sounds, {:?}", phone.sound_at.lock());
    said.join().unwrap();
    phone.wait("speaking", 1);
    phone.wait("listening", 2);
    assert_eq!(call.acks.load(Ordering::Relaxed), 1, "one sound a sentence");
    assert_eq!(e.said.lock().len(), 1);
    // Answered: no more sound, and the sound of the wait was no speech: the call is hung up by its silence.
    let answered = now() + 300;
    assert_eq!(phone.wait("closed", 1)["reason"], json!("idle"));
    assert_eq!(
        phone.sounds(answered, now()),
        0,
        "{taken}: {}",
        phone.story()
    );
}

/// ESC-986: the « thinking » sound lasts as long as the turn; it stops while the user speaks, comes back when what they
/// added leaves the agent at work, stops while the voice speaks, and is over once the call is hung up.
#[tokio::test(flavor = "multi_thread")]
async fn the_thinking_sound_lasts_the_turn_stops_for_the_user_and_the_voice_and_ends_with_the_call()
{
    capture_log();
    let h = harness("car-voice-thinking");
    let (p, _) = h.project(false).await;
    let id = h.core.create_agent(&p.id, None).await.unwrap().meta.id;
    let (_, e) = ready(
        &h,
        // It never ends here.
        "Prends ton temps, ça peut durer longtemps, jusqu'à fin-du-tour|Ajoute les tests du parseur",
    );
    let phone = Phone::default();
    let packets = wav_packets();
    open(&h.core, PHONE, Target::Agent(id.clone()), &phone, 1).unwrap();
    phone.wait("listening", 1);
    say(&h.core, 1, &packets[SPEECH_AT..]).await;
    until(&phone, "the first message", || users(&h, &id).len() == 1);
    let call = call_of(&h, &phone);
    until(&phone, "thinking", || call.phase() == Phase::Thinking);
    // Past the 6 s after which « C'est parti » was said: the sound goes on, without a word.
    let from = now();
    std::thread::sleep(Duration::from_secs(9));
    let n = phone.sounds(from, now());
    assert!((4..=7).contains(&n), "{n} sounds in 9 s\n{}", phone.story());
    assert!(e.said.lock().is_empty(), "{:?}", e.said.lock());
    // The user speaks over it (from 0.25 s in, for 3.7 s): heard, and nothing sounds from its first words to its end.
    let from = now();
    let core = h.core.clone();
    let speech = packets[SPEECH_AT..].to_vec();
    let said = std::thread::spawn(move || play(&core, PHONE, 1, &speech));
    until(&phone, "the second sentence's sound", || {
        call.acks.load(Ordering::Relaxed) == 2
    });
    let taken = now();
    assert!(taken - from > 3500, "{} ms", taken - from);
    assert_eq!(
        phone.sounds(from + 1500, taken - 300),
        0,
        "{}",
        phone.story()
    );
    said.join().unwrap();
    // It works on: the sound comes back.
    until(&phone, "the second message", || users(&h, &id).len() == 2);
    let from = now();
    std::thread::sleep(WAITING);
    assert!(phone.sounds(from, now()) >= 2, "{}", phone.story());
    // The voice speaks: its own packets alone, with no hole (a reading of the fake voice is one sound).
    let voice = call.voice.get().unwrap().clone();
    let before = call.motifs();
    h.core
        .car_say(&call, &voice, &"Une longue phrase. ".repeat(5));
    std::thread::sleep(WAITING);
    assert_eq!(call.phase(), Phase::Speaking);
    assert_eq!(call.motifs(), before);
    // « Arrêter »: the agent still works, it comes back.
    h.core.car_voice_interrupt(PHONE, Some(1));
    until(&phone, "the sound again", || call.motifs() > before);
    // Hung up: over.
    h.core.car_voice_close(PHONE, None);
    phone.wait("closed", 1);
    let n = phone.packets.lock().len();
    std::thread::sleep(WAITING);
    assert_eq!(phone.packets.lock().len(), n);
}

/// ESC-986: an agent that asks (a permission) no longer works: the voice says so, and the « thinking » sound is over.
#[tokio::test(flavor = "multi_thread")]
async fn the_thinking_sound_is_over_when_the_agent_asks() {
    capture_log();
    let h = harness("car-voice-asks");
    let (p, _) = h.project(false).await;
    let id = h.core.create_agent(&p.id, None).await.unwrap().meta.id;
    let (_, e) = ready(&h, "lire-fichier notes.txt");
    let phone = Phone::default();
    let packets = wav_packets();
    open(&h.core, PHONE, Target::Agent(id.clone()), &phone, 1).unwrap();
    phone.wait("listening", 1);
    say(&h.core, 1, &packets[SPEECH_AT..]).await;
    phone.wait("speaking", 1);
    phone.wait("listening", 2);
    let said = e.said.lock().join(" ");
    assert!(said.contains("Il te demande quelque chose"), "{said}");
    let from = now() + 300;
    std::thread::sleep(WAITING);
    assert_eq!(phone.sounds(from, now()), 0, "{}", phone.story());
    h.core.car_voice_close(PHONE, None);
}

/// ESC-986: nothing understood (a noise, an empty text): the sound of its end, then the call listens, silent.
#[tokio::test(flavor = "multi_thread")]
async fn a_noise_taken_for_a_sentence_leaves_the_call_silent() {
    capture_log();
    let h = harness("car-voice-noise");
    let (p, _) = h.project(false).await;
    let id = h.core.create_agent(&p.id, None).await.unwrap().meta.id;
    let (t, e) = ready(&h, "");
    let phone = Phone::default();
    let packets = wav_packets();
    open(&h.core, PHONE, Target::Agent(id.clone()), &phone, 1).unwrap();
    phone.wait("listening", 1);
    say(&h.core, 1, &packets[SPEECH_AT..]).await;
    until(&phone, "the transcription", || t.calls.lock().len() == 1);
    std::thread::sleep(WAITING);
    assert_eq!(phone.sounds(0, now()), 1, "{}", phone.story());
    assert_eq!(call_of(&h, &phone).phase(), Phase::Listening);
    assert!(users(&h, &id).is_empty() && e.said.lock().is_empty());
    h.core.car_voice_close(PHONE, None);
}

/// ESC-843: the turn and the one that what was added started both end while the call cannot look (it speaks): each
/// answer is said in its order, and the call listens again. (On the CI's Mac, the call saw the second end only, took
/// it for the first, said « Il continue… » and waited for ever for a turn already over.)
#[tokio::test(flavor = "multi_thread")]
async fn two_turns_that_end_while_the_call_speaks_are_both_said_and_it_listens_again() {
    capture_log();
    let h = harness("car-voice-two-ends");
    let (p, folder) = h.project(false).await;
    let id = h.core.create_agent(&p.id, None).await.unwrap().meta.id;
    let (_, e) = ready(
        &h,
        "Prends ton temps, ça peut durer longtemps, jusqu'à fin-du-tour|Ajoute les tests du parseur",
    );
    h.core.car_calls.set_idle(Duration::from_secs(15));
    let phone = Phone::default();
    let packets = wav_packets();
    open(&h.core, PHONE, Target::Agent(id.clone()), &phone, 1).unwrap();
    phone.wait("listening", 1);
    say(&h.core, 1, &packets).await;
    until(&phone, "the first message", || users(&h, &id).len() == 1);
    let call = call_of(&h, &phone);
    until(&phone, "thinking", || call.phase() == Phase::Thinking);
    std::thread::sleep(ECHO_TAIL + Duration::from_millis(100));
    // A sentence added: queued behind the turn.
    say(&h.core, 1, &packets).await;
    until(&phone, "the second message", || users(&h, &id).len() == 2);
    until(&phone, "its sound", || {
        call.acks.load(Ordering::Relaxed) == 2
    });
    // The call speaks (a long reading) while the turn ends, then the one of what was added.
    let voice = call.voice.get().unwrap().clone();
    h.core.car_say(
        &call,
        &voice,
        &"Une très longue réponse qui ne finit pas. ".repeat(16),
    );
    phone.wait("speaking", 1);
    std::fs::write(folder.join("fin-du-tour"), "").unwrap();
    let answers = || {
        h.items(&id)
            .iter()
            .filter(|i| i["kind"] == "text" && i["parent"].is_null())
            .count()
    };
    until(&phone, "the two answers", || {
        answers() == 2 && h.core.agent(&id).unwrap().lock().meta.status != AgentStatus::Running
    });
    // Over (« Arrêter »): both ends are said, in order, then it listens.
    h.core.car_voice_interrupt(PHONE, Some(1));
    until(&phone, "listening again", || {
        call.phase() == Phase::Listening
    });
    // The reading stopped (its sentences, said one by one), then the two answers.
    let said = e.said.lock().join(" ");
    assert!(
        said.ends_with(
            "pas. C'est noté, je m'en occupe. Il continue avec ce que tu as ajouté. C'est noté, je m'en occupe."
        ),
        "{said}\n{}",
        phone.story()
    );
    h.core.car_voice_close(PHONE, None);
    phone.wait("closed", 1);
}

/// ESC-843: a sentence that takes longer to say than the silence that hangs up is heard and sent: neither while it is
/// said nor once it is being transcribed is the call silent. (On the CI's Mac, where the sound came four times slower
/// than it was said, a sentence of 5 s outlasted the 15 s of the tests and the call was hung up the moment it ended.)
#[tokio::test(flavor = "multi_thread")]
async fn a_sentence_longer_than_the_silence_that_hangs_up_is_heard_and_sent() {
    capture_log();
    let h = harness("car-voice-long-sentence");
    let (p, _) = h.project(false).await;
    let id = h.core.create_agent(&p.id, None).await.unwrap().meta.id;
    ready(&h, "Où en es-tu ?");
    // 3 s of silence hang up; the speech of the WAV, from its first word, lasts longer than that before its end is
    // heard (3.7 s, then the silence that ends it).
    h.core.car_calls.set_idle(Duration::from_secs(3));
    let phone = Phone::default();
    let packets = wav_packets();
    open(&h.core, PHONE, Target::Agent(id.clone()), &phone, 1).unwrap();
    phone.wait("listening", 1);
    say(&h.core, 1, &packets[SPEECH_AT..]).await;
    until(&phone, "the message", || users(&h, &id).len() == 1);
    // Answered and said: the call was never hung up while its sentence was said or transcribed.
    phone.wait("speaking", 1);
    assert!(
        !phone.states().iter().any(|s| s == "closed"),
        "{}",
        phone.story()
    );
    h.core.car_voice_close(PHONE, None);
    phone.wait("closed", 1);
}

/// ESC-837: the voice is never taken for the user's: what the phone sends while it speaks is dropped, never heard nor
/// transcribed, and so is the echo's tail after it; then it is heard again.
#[tokio::test(flavor = "multi_thread")]
async fn the_voice_is_never_heard_as_a_sentence_neither_while_it_speaks_nor_its_echo_after() {
    let h = harness("car-voice-echo");
    let (p, _) = h.project(false).await;
    let id = h.core.create_agent(&p.id, None).await.unwrap().meta.id;
    let (t, _) = ready(&h, "Ceci n'est pas l'utilisateur");
    let phone = Phone::default();
    let packets = wav_packets();
    open(&h.core, PHONE, Target::Agent(id.clone()), &phone, 3).unwrap();
    phone.wait("listening", 1);
    let call = h.core.car_calls.of(PHONE).unwrap();
    let voice = call.voice.get().unwrap().clone();
    // A reading long enough (the fake voice: 50 ms a character, some 34 s) for the whole WAV to come back as its echo,
    // even when a loaded machine stretches its 20 ms packets: « Arrêter » ends it below.
    h.core.car_say(
        &call,
        &voice,
        &"Une très longue réponse qui ne finit pas. ".repeat(16),
    );
    phone.wait("speaking", 1);
    let heard = call.heard.load(Ordering::Relaxed);
    say(&h.core, 3, &packets).await;
    assert_eq!(call.phase(), Phase::Speaking);
    assert_eq!(call.heard.load(Ordering::Relaxed), heard);
    assert_eq!(call.dropped.load(Ordering::Relaxed), packets.len() as u64);
    // Over (« Arrêter »): the echo's tail is dropped too, then the phone is heard again.
    h.core.car_voice_interrupt(PHONE, Some(3));
    phone.wait("listening", 2);
    h.core.car_voice_feed(PHONE, 3, &packets[10]);
    assert_eq!(call.heard.load(Ordering::Relaxed), heard);
    std::thread::sleep(ECHO_TAIL + Duration::from_millis(100));
    h.core.car_voice_feed(PHONE, 3, &packets[10]);
    assert_eq!(call.heard.load(Ordering::Relaxed), heard + 1);
    std::thread::sleep(Duration::from_millis(500));
    assert!(t.calls.lock().is_empty(), "the voice transcribed");
    assert!(users(&h, &id).is_empty());
    h.core.car_voice_close(PHONE, None);
    phone.wait("closed", 1);
}

/// ESC-837: a sentence added during a turn to an agent put in Bypass meanwhile never reaches it: kept in « À toi »,
/// said so; the call goes on listening while the turn ends.
#[tokio::test(flavor = "multi_thread")]
async fn a_sentence_added_to_an_agent_in_bypass_goes_to_a_toi() {
    // What the log said, in the message of a failure.
    capture_log();
    let h = harness("car-voice-add-bypass");
    let (p, _) = h.project(false).await;
    let id = h.core.create_agent(&p.id, None).await.unwrap().meta.id;
    let (_, e) = ready(
        &h,
        // A turn that lasts until the test ends (the file `fin-du-tour` never written): the sentence comes during it.
        "Prends ton temps, ça peut durer longtemps, jusqu'à fin-du-tour|Supprime la branche",
    );
    h.core.car_calls.set_idle(Duration::from_secs(15));
    let phone = Phone::default();
    let packets = wav_packets();
    open(&h.core, PHONE, Target::Agent(id.clone()), &phone, 1).unwrap();
    phone.wait("listening", 1);
    say(&h.core, 1, &packets).await;
    until(&phone, "the first message", || users(&h, &id).len() == 1);
    let call = call_of(&h, &phone);
    until(&phone, "thinking", || call.phase() == Phase::Thinking);
    h.core.agent(&id).unwrap().lock().meta.mode = crate::bypass::BYPASS.into();
    say(&h.core, 1, &packets).await;
    // Said as `kept_text`, its punctuation made ready for the voice (« demander: »).
    until(&phone, "kept for the phone", || {
        let said = e.said.lock().join(" ");
        said.contains("je te le garde pour le téléphone") || said.contains("keep it for your phone")
    });
    assert_eq!(users(&h, &id).len(), 1);
    let asks = h.core.asks_all();
    assert_eq!(asks.len(), 1, "{asks:?}");
    // Each sentence had its sound at its end, before anyone knew where it would go.
    assert_eq!(call.acks.load(Ordering::Relaxed), 2);
    h.core.car_voice_close(PHONE, None);
    phone.wait("closed", 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_voice_of_the_calls_is_set_on_the_core_and_its_key_kept_there_never_given_back() {
    let logged = capture_log();
    let h = harness("car-voice-settings");
    let svc = Arc::new(FakeService {
        text: String::new(),
        heard: Mutex::new(Vec::new()),
        read: Mutex::new(Vec::new()),
    });
    crate::voice::service::register(svc);
    // Whisper and Piper by default; the services of the plugins installed, none with a key.
    let view = h.core.car_voice_view();
    assert_eq!(
        (view.transcription.as_str(), view.speech.as_str()),
        ("local", "local")
    );
    assert!(view
        .services
        .iter()
        .any(|s| s.id == "elevenlabs" && s.label == "ElevenLabs"));
    assert!(view.keys.is_empty() && view.online_allowed);
    // ElevenLabs hears and speaks: the settings of the core.
    let choice = |t: &str, s: &str| VoiceChoice {
        transcription: t.into(),
        service: "elevenlabs".into(),
        speech: s.into(),
        speech_service: "elevenlabs".into(),
    };
    let view = h.core.car_voice_set(choice("online", "online")).unwrap();
    assert_eq!(
        (view.transcription.as_str(), view.speech.as_str()),
        ("online", "online")
    );
    {
        let s = h.core.settings.read();
        assert_eq!(s.voice.transcription, "online");
        assert_eq!(s.voice.online_service, "elevenlabs");
        assert_eq!(s.voice.speech.engine, "online");
    }
    // An unknown service is refused.
    let mut bad = choice("online", "local");
    bad.service = "nope".into();
    assert!(h.core.car_voice_set(bad).is_err());
    // Its key, kept on the core: the view says it is there, never what it is.
    let view = h
        .core
        .car_voice_key_set("elevenlabs", "sk-cle-du-serveur")
        .unwrap();
    assert_eq!(view.keys, vec!["elevenlabs".to_string()]);
    assert!(!serde_json::to_string(&view).unwrap().contains("sk-cle"));
    let entry = Provider::ElevenLabs.entry();
    assert_eq!(
        h.core.secrets.get(&entry).unwrap().as_deref(),
        Some("sk-cle-du-serveur")
    );
    let view = h.core.car_voice_key_delete("elevenlabs").unwrap();
    assert!(view.keys.is_empty());
    assert!(h.core.secrets.get(&entry).unwrap().is_none());
    // `voice.onlineAllowed` off: a service on line is refused, Whisper and Piper are not.
    *h.core.locks.write() = policy(&[(VOICE_ONLINE, json!(false))]);
    assert!(!h.core.car_voice_view().online_allowed);
    let e = h.core.car_voice_set(choice("online", "local")).unwrap_err();
    assert!(e.to_string().contains("voice.onlineAllowed"), "{e}");
    h.core.car_voice_set(choice("local", "local")).unwrap();
    if logged {
        assert!(!captured()
            .lock()
            .join(
                "
"
            )
            .contains("sk-cle"));
    }
}

// ---------- through the remote API of the core without a window (escouade-server's) ----------

mod server {
    use super::*;
    use crate::remoteapi::proto::{self, Frame, ToClient, ToServer};
    use futures_util::{SinkExt, StreamExt};
    use tokio_tungstenite::tungstenite::Message;

    type Ws = tokio_tungstenite::WebSocketStream<tokio::net::TcpStream>;

    async fn send(ws: &mut Ws, m: &ToServer) {
        ws.send(Message::text(serde_json::to_string(m).unwrap()))
            .await
            .unwrap();
    }

    /// The next message that `pred` takes, 60 s at most.
    async fn until(ws: &mut Ws, what: &str, pred: impl Fn(&Message) -> bool) -> Message {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(60);
        loop {
            let left = deadline.saturating_duration_since(tokio::time::Instant::now());
            match tokio::time::timeout(left, ws.next()).await {
                Ok(Some(Ok(m))) if pred(&m) => return m,
                Ok(Some(Ok(_))) => {}
                other => panic!("waiting for {what}: {other:?}"),
            }
        }
    }

    fn state(m: &Message, channel: u32) -> Option<Value> {
        match m {
            Message::Text(t) => match serde_json::from_str::<ToClient>(t).ok()? {
                ToClient::Channel { channel: c, data } if c == channel => Some(data),
                _ => None,
            },
            _ => None,
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_phone_calls_an_agent_through_the_remote_api_of_escouade_server() {
        let (dir, h, api, token) = crate::remoteapi_tests::served("car-voice-server").await;
        let r = crate::core_tests::repo(&dir);
        let p = h
            .core
            .create_project(
                &r.to_string_lossy(),
                "demo",
                "oklch(0.72 0.12 48)",
                false,
                None,
                true,
            )
            .await
            .unwrap();
        // The fake `claude` of the tests, as a server would have the real one.
        h.core.settings.write().claude_path = crate::core_tests::fake_cli();
        let id = h.core.create_agent(&p.id, None).await.unwrap().meta.id;
        let t = Arc::new(transcribe::Fake::new("Où en es-tu ?"));
        let e = Arc::new(speech::Fake::new(None));
        h.core.car_calls.set_parts(Parts {
            transcriber: t.clone(),
            engine: e.clone(),
            fake_online: false,
            models_url: "http://127.0.0.1:9/models".into(),
            voices_url: "http://127.0.0.1:9/voices".into(),
        });
        put_voice_files(&h.core);
        let tcp = tokio::net::TcpStream::connect(api.addr()).await.unwrap();
        let url = format!("ws://{}{}", api.addr(), proto::PATH);
        let mut ws = tokio_tungstenite::client_async(url, tcp).await.unwrap().0;
        send(
            &mut ws,
            &ToServer::Hello {
                version: env!("CARGO_PKG_VERSION").into(),
                token,
                session: None,
                protocol: None,
                min_protocol: None,
            },
        )
        .await;
        until(
            &mut ws,
            "the welcome",
            |m| matches!(m, Message::Text(t) if t.contains("\"welcome\"")),
        )
        .await;
        let mut args = serde_json::Map::new();
        args.insert("agent".into(), json!(id));
        args.insert("channel".into(), json!("__CHANNEL__:3"));
        args.insert("codec".into(), json!("opus"));
        args.insert("origin".into(), json!("car"));
        send(
            &mut ws,
            &ToServer::Call {
                id: 1,
                cmd: "car_voice_open".into(),
                args,
                body: None,
                headers: Default::default(),
            },
        )
        .await;
        // Its answer, and its first « listening », which a loaded machine may send before it (ESC-843).
        let listens = |m: &Message| state(m, 3).is_some_and(|d| d["state"] == "listening");
        let mut listening = false;
        let reply = loop {
            let m = until(&mut ws, "the call's answer", |m| {
                listens(m) || matches!(m, Message::Text(t) if t.contains("\"reply\""))
            })
            .await;
            if listens(&m) {
                listening = true;
            } else {
                break m;
            }
        };
        let Message::Text(reply) = reply else {
            unreachable!()
        };
        let reply: ToClient = serde_json::from_str(&reply).unwrap();
        let ToClient::Reply { ok: Some(ok), .. } = reply else {
            panic!("{reply:?}")
        };
        assert!(ok["voice"].as_str().unwrap().starts_with('v'));
        if !listening {
            until(&mut ws, "listening", listens).await;
        }
        // The sound goes up in binary frames of its own (`Frame::Voice`), in real time: each at its time from the first.
        let start = Instant::now();
        for (i, packet) in wav_packets().into_iter().enumerate() {
            tokio::time::sleep(due(start, i).saturating_duration_since(Instant::now())).await;
            let mut frame = vec![Frame::Voice as u8];
            frame.extend_from_slice(&3u64.to_be_bytes());
            frame.extend_from_slice(&packet);
            ws.send(Message::binary(frame)).await.unwrap();
        }
        let heard = until(&mut ws, "thinking", |m| {
            state(m, 3).is_some_and(|d| d["state"] == "thinking" && d["text"].is_string())
        })
        .await;
        assert_eq!(state(&heard, 3).unwrap()["text"], json!("Où en es-tu ?"));
        // The voice comes down on the channel, in Opus.
        let first = until(&mut ws, "the voice", |m| {
            matches!(m, Message::Binary(b) if matches!(proto::read_frame(b), Some((Frame::Channel, 3, _))))
        })
        .await;
        let Message::Binary(b) = first else {
            unreachable!()
        };
        let (_, _, packet) = proto::read_frame(&b).unwrap();
        assert_eq!(
            stream::OpusIn::new().unwrap().decode(packet).unwrap().len(),
            stream::FRAME
        );
        until(&mut ws, "listening again", |m| {
            state(m, 3).is_some_and(|d| d["state"] == "listening")
        })
        .await;
        assert_eq!(
            *e.said.lock(),
            vec!["C'est noté, je m'en occupe.".to_string()]
        );
        let users: Vec<Value> = h
            .core
            .agent(&id)
            .unwrap()
            .lock()
            .conv
            .items()
            .into_iter()
            .filter(|i| i["kind"] == "user")
            .collect();
        assert_eq!(users[0]["origin"], json!("car"));
        // Hung up by the phone.
        let mut args = serde_json::Map::new();
        args.insert("channel".into(), json!("__CHANNEL__:3"));
        args.insert("origin".into(), json!("car"));
        send(
            &mut ws,
            &ToServer::Call {
                id: 2,
                cmd: "car_voice_close".into(),
                args,
                body: None,
                headers: Default::default(),
            },
        )
        .await;
        let closed = until(&mut ws, "closed", |m| {
            state(m, 3).is_some_and(|d| d["state"] == "closed")
        })
        .await;
        assert_eq!(state(&closed, 3).unwrap()["reason"], json!("hungUp"));
        assert_eq!(h.core.car_calls.count(), 0);
        h.stop();
    }
}
