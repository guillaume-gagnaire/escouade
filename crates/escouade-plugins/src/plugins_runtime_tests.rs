//! Tests of the plugins' runtime (PLG-2, ESC-174) on the fake plugin (tests/fixtures/plugins/fake/plugin.mjs, a module of
//! `run.js` since the process transport left, ESC-355): started at its first activation, `initialize` and the version of
//! the protocol, calls and batches of raw JSON, the default answer past a delay, the restarts after a crash and the queue
//! kept meanwhile, a turn past its time, its memory, the journal, the secrets, and `shutdown`.

use crate::i18n::Lang;
use crate::journal::{Kind, MASK};
use crate::paths::DataDir;
use crate::runtime::{
    secret_name, CallError, Limits, PhaseName, Runtime, Stop, METHOD_NOT_FOUND, NOT_YOURS,
};
use crate::secrets::{MemoryStore, SecretStore};
use crate::Plugins;
use serde_json::value::RawValue;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const ID: &str = "dev.test.fake";

fn root() -> PathBuf {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../src-tauri")).join("..")
}

pub struct Fake {
    pub rt: Arc<Runtime>,
    pub store: Arc<MemoryStore>,
    data: DataDir,
    plugins: Arc<Plugins>,
}

/// The module of the fake plugin in `dir`, told `args` (its `args.json`): the `run` of its manifest.
pub fn fake_module(dir: &Path, args: &[&str]) -> Value {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::copy(
        root().join("tests/fixtures/plugins/fake/plugin.mjs"),
        dir.join("plugin.mjs"),
    )
    .unwrap();
    std::fs::write(dir.join("args.json"), json!(args).to_string()).unwrap();
    json!({ "js": "plugin.mjs" })
}

/// Makes the module of the plugin `id` of `rt` ready, as its install does: Javy takes seconds a bundle, more than a
/// call waits. Nothing for a plugin that is no module.
pub fn warm(rt: &Runtime, id: &str) {
    assert!(
        crate::plugins_wasm_tests::ready(),
        "escouade-js and Javy for the fake plugin"
    );
    if let Some(h) = rt.prepare(id) {
        h.join().unwrap().unwrap_or_else(|e| panic!("{id}: {e}"));
    }
}

/// The fake plugin installed in development from a folder of the test's own, told `args` (its `args.json`).
pub fn fake(name: &str, args: &[&str], limits: Limits) -> Fake {
    let base = std::env::temp_dir().join(format!(
        "plugin-runtime-{name}-{}",
        uuid::Uuid::new_v4().simple()
    ));
    let src = base.join("plugin");
    std::fs::create_dir_all(&src).unwrap();
    let run = fake_module(&src, args);
    let manifest = json!({
        "id": ID,
        "name": "Faux plugin",
        "version": "1.0.0",
        "escouade": { "api": "1", "min": "2.1.0" },
        "run": run,
        "activation": ["event:ticket.column"],
        "permissions": { "secrets": ["token", "account:*"] },
        "contributes": {
            "settings": [
                { "key": "channel", "title": "Salon", "type": "string" },
                { "key": "mentions", "title": "Mentions", "type": "boolean" }
            ],
            "secrets": [{ "key": "token", "title": "Jeton" }]
        }
    });
    std::fs::write(
        src.join("escouade-plugin.json"),
        serde_json::to_string_pretty(&manifest).unwrap(),
    )
    .unwrap();
    let data = DataDir::new(base.join("data"));
    let plugins = Plugins::load(data.clone(), "2.1.1");
    plugins.load_dev(&src, Lang::En).unwrap();
    let store = Arc::new(MemoryStore::default());
    let rt = Runtime::new(plugins.clone(), store.clone(), &data, "2.1.1", limits);
    warm(&rt, ID);
    Fake {
        rt,
        store,
        data,
        plugins,
    }
}

/// Limits for a test: room for a slow machine to make the module.
pub fn quick() -> Limits {
    Limits {
        initialize: Duration::from_secs(20),
        shutdown: Duration::from_secs(2),
        ..Limits::default()
    }
}

pub async fn until(what: &str, f: impl Fn() -> bool) {
    let started = Instant::now();
    while !f() {
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "{what}: not in time"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// What tells the instance of now from the one before it.
async fn instance(rt: &Runtime) -> String {
    let state = rt
        .call(ID, "test/state", json!({}))
        .await
        .unwrap_or_else(|e| panic!("{e}: {:#?}", rt.journal(ID)));
    state["instance"].as_str().unwrap().to_string()
}

fn journal_has(rt: &Runtime, kind: Kind, text: &str) -> bool {
    rt.journal(ID)
        .iter()
        .any(|e| e.kind == kind && e.text.contains(text))
}

fn behave(what: &str) -> Value {
    json!({ "behave": what })
}

#[tokio::test(flavor = "multi_thread")]
async fn it_starts_at_its_first_activation_only() {
    let f = fake("lazy", &[], quick());
    assert_eq!(f.rt.status(ID).phase, PhaseName::Idle);
    assert!(f.rt.activate("event:agent.created").is_empty());
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(f.rt.status(ID).phase, PhaseName::Idle, "nothing started");
    // Its module made ready (as at its install), nothing started.
    assert!(!journal_has(&f.rt, Kind::Start, ""));

    assert_eq!(f.rt.activate("event:ticket.column"), [ID]);
    until("running", || f.rt.status(ID).phase == PhaseName::Running).await;
    assert!(
        f.rt.activate("event:ticket.column").is_empty(),
        "it runs already"
    );
    assert_eq!(f.rt.status(ID).capabilities, json!({ "batch": true }));
    assert!(journal_has(&f.rt, Kind::Start, "in WASM"));
    assert!(journal_has(&f.rt, Kind::Ready, "protocol 1"));

    let echo = f.rt.call(ID, "echo", json!({ "a": 1 })).await.unwrap();
    assert_eq!(echo, json!({ "a": 1 }));

    f.rt.stop(ID);
    assert_eq!(f.rt.status(ID).stop, Some(Stop::Asked));
    assert_eq!(
        f.rt.call(ID, "echo", json!({})).await,
        Err(CallError::Stopped(Stop::Asked))
    );

    assert!(matches!(
        f.rt.call("dev.test.absent", "echo", json!({})).await,
        Err(CallError::Unavailable(_))
    ));
}

/// What a module cannot read from an environment (docs/PLUGINS-DESIGN.md §8.4.8): the language, for every plugin.
#[tokio::test(flavor = "multi_thread")]
async fn initialize_says_the_language_and_the_version() {
    let f = fake("greeting", &[], quick());
    f.rt.set_lang("en");
    let state = f.rt.call(ID, "test/state", json!({})).await.unwrap();
    assert_eq!(state["greeting"]["lang"], "en", "{state}");
    assert_eq!(state["greeting"]["escouade"]["version"], "2.1.1", "{state}");

    let f = fake("greeting-default", &[], quick());
    let state = f.rt.call(ID, "test/state", json!({})).await.unwrap();
    assert_eq!(state["greeting"]["lang"], "fr", "the backend's: {state}");
}

#[tokio::test(flavor = "multi_thread")]
async fn initialize_negotiates_the_version_of_the_protocol() {
    let f = fake("version", &["--protocol", "2"], quick());
    let refused = f.rt.call(ID, "echo", json!({})).await;
    let Err(CallError::Stopped(Stop::Refused { reason })) = refused else {
        panic!("{refused:?}");
    };
    assert!(reason.contains("version 2"), "{reason}");
    assert!(reason.contains("version 1"), "{reason}");
    assert_eq!(f.rt.status(ID).phase, PhaseName::Stopped);
    assert!(journal_has(&f.rt, Kind::Stop, "version 2 of the protocol"));

    let limits = Limits {
        initialize: Duration::from_millis(1500),
        ..quick()
    };
    let f = fake("ignored", &["--ignore-initialize"], limits);
    let refused = f.rt.call(ID, "echo", json!({})).await;
    let Err(CallError::Stopped(Stop::Refused { reason })) = refused else {
        panic!("{refused:?}");
    };
    assert!(reason.contains("no answer to initialize"), "{reason}");
}

#[tokio::test(flavor = "multi_thread")]
async fn calls_and_batches_go_both_ways_as_raw_json() {
    let f = fake("batch", &[], quick());
    let answers =
        f.rt.call_batch(
            ID,
            vec![
                ("echo".into(), json!({ "n": 1 })),
                (
                    "test/do".into(),
                    json!({ "behave": "answer", "say": "salut" }),
                ),
                ("nothing/here".into(), json!({})),
            ],
            Duration::from_secs(20),
        )
        .await;
    assert_eq!(answers[0], Ok(json!({ "n": 1 })));
    assert_eq!(answers[1], Ok(json!({ "ok": true, "said": "salut" })));
    assert!(
        matches!(&answers[2], Err(CallError::Remote { code, .. }) if *code == METHOD_NOT_FOUND),
        "{:?}",
        answers[2]
    );

    // A frame of a harness goes as it came, newlines and all, and the answer comes back raw.
    let frames = RawValue::from_string(
        "{\"frames\": [\n {\"type\":\"text\",\"text\":\"a\\nb\"},\n {\"type\":\"tool\"}\n]}".into(),
    )
    .unwrap();
    let answer =
        f.rt.call_raw(ID, "frames", &frames, Duration::from_secs(5))
            .await
            .unwrap();
    assert_eq!(answer.get(), r#"{"count":2}"#);

    // Its messages go to its journal.
    f.rt.call(
        ID,
        "test/do",
        json!({ "behave": "log", "message": "bonjour" }),
    )
    .await
    .unwrap();
    until("its log", || {
        journal_has(&f.rt, Kind::Message, "[info] bonjour")
    })
    .await;
    f.rt.notify(ID, "agent/hello", json!({ "agent": "a1" }))
        .unwrap();
    assert_eq!(f.rt.call(ID, "echo", json!(2)).await, Ok(json!(2)));
}

#[tokio::test(flavor = "multi_thread")]
async fn past_its_delay_a_call_takes_the_default_answer() {
    let f = fake("silent", &["--silent-decisions"], quick());
    f.rt.call(ID, "echo", json!({})).await.unwrap();

    let started = Instant::now();
    let silent =
        f.rt.call_within(ID, "test/do", behave("silent"), Duration::from_millis(300))
            .await;
    assert_eq!(silent, Err(CallError::Timeout));
    assert!(started.elapsed() >= Duration::from_millis(300));
    assert!(journal_has(
        &f.rt,
        Kind::Timeout,
        "test/do: no answer within 300 ms"
    ));

    // A decision has a short delay (500 ms): past it, the default applies.
    let started = Instant::now();
    let decided =
        f.rt.call_or(
            ID,
            "permissions/decide",
            json!({ "tool": "Bash" }),
            json!({ "decision": "ask" }),
        )
        .await;
    assert_eq!(decided, json!({ "decision": "ask" }));
    let took = started.elapsed();
    assert!(
        took >= Duration::from_millis(500) && took < Duration::from_secs(3),
        "{took:?}"
    );
    // It still answers what comes next.
    assert_eq!(f.rt.call(ID, "echo", json!(1)).await, Ok(json!(1)));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_crash_restarts_it_three_times_within_five_minutes_then_stops_it() {
    let f = fake("crash", &[], quick());
    for n in 1..=3 {
        f.rt.call(ID, "echo", json!({})).await.unwrap();
        let crashed = f.rt.call(ID, "test/do", behave("crash")).await;
        assert_eq!(crashed, Err(CallError::Crashed));
        until("started again", || {
            let s = f.rt.status(ID);
            s.phase == PhaseName::Running && s.restarts == n
        })
        .await;
    }
    assert!(journal_has(&f.rt, Kind::Crash, "crashing on purpose"));
    assert!(journal_has(&f.rt, Kind::Stderr, "crashing on purpose"));
    assert!(journal_has(&f.rt, Kind::Start, "starting again (3 of 3"));

    let crashed = f.rt.call(ID, "test/do", behave("crash")).await;
    assert_eq!(crashed, Err(CallError::Crashed));
    until("stopped", || f.rt.status(ID).phase == PhaseName::Stopped).await;
    assert_eq!(f.rt.status(ID).stop, Some(Stop::Crashed { times: 4 }));
    until("its stop told", || {
        journal_has(
            &f.rt,
            Kind::Stop,
            "stopped after 4 crashes within 5 minutes",
        )
    })
    .await;
    let started = Instant::now();
    assert_eq!(
        f.rt.call(ID, "echo", json!({})).await,
        Err(CallError::Stopped(Stop::Crashed { times: 4 }))
    );
    assert!(started.elapsed() < Duration::from_millis(100), "at once");

    // « Relancer »: started again, its crashes forgotten.
    f.rt.restart(ID).unwrap();
    assert_eq!(f.rt.call(ID, "echo", json!(1)).await, Ok(json!(1)));
    assert_eq!(f.rt.status(ID).restarts, 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn while_it_restarts_messages_wait_and_what_was_attached_is_given_again() {
    let f = fake(
        "attach",
        &[],
        Limits {
            queue: 2,
            ..quick()
        },
    );
    // One process for several agents, told apart by their ids.
    for agent in ["agent-1", "agent-2"] {
        f.rt.attach(ID, agent, "attach", json!({ "key": agent }))
            .await
            .unwrap();
    }
    let before = instance(&f.rt).await;
    f.rt.detach(ID, "agent-gone");

    assert_eq!(
        f.rt.call(ID, "test/do", behave("crash")).await,
        Err(CallError::Crashed)
    );
    assert_eq!(f.rt.status(ID).phase, PhaseName::Restarting);
    // Three while it starts again, in a queue of two: the oldest is dropped.
    let (a, b, c) = tokio::join!(
        f.rt.call(ID, "echo", json!("a")),
        f.rt.call(ID, "echo", json!("b")),
        f.rt.call(ID, "echo", json!("c")),
    );
    assert_eq!(a, Err(CallError::Dropped));
    assert_eq!(b, Ok(json!("b")));
    assert_eq!(c, Ok(json!("c")));
    assert!(journal_has(&f.rt, Kind::Dropped, "the oldest message"));

    let state = f.rt.call(ID, "test/state", json!({})).await.unwrap();
    assert_ne!(state["instance"].as_str().unwrap(), before);
    assert_eq!(state["attached"], json!(["agent-1", "agent-2"]));
}

/// A plugin forgotten (updated, its language changed, a permission given again) whose next instance is started by another
/// caller first (another agent, a reading of the quota): the agents attached before are given to it all the same
/// (ESC-562: the agents of a plugin that started anew were « not attached » for good, but the first to call).
#[tokio::test(flavor = "multi_thread")]
async fn what_was_attached_is_given_to_the_next_instance_after_a_forget_whoever_starts_it() {
    let f = fake("forget-attached", &[], quick());
    for agent in ["agent-1", "agent-2"] {
        f.rt.attach(ID, agent, "attach", json!({ "key": agent }))
            .await
            .unwrap();
    }
    f.rt.detach(ID, "agent-2");
    let before = instance(&f.rt).await;
    f.rt.forget(ID);
    assert_eq!(f.rt.status(ID).phase, PhaseName::Idle);
    // Someone else's call starts it: not the agent's.
    assert_eq!(f.rt.call(ID, "echo", json!(1)).await, Ok(json!(1)));
    let state = f.rt.call(ID, "test/state", json!({})).await.unwrap();
    assert_ne!(state["instance"].as_str().unwrap(), before);
    assert_eq!(state["attached"], json!(["agent-1"]));
    // Detached while it was forgotten: not given again.
    f.rt.forget(ID);
    f.rt.detach(ID, "agent-1");
    let state = f.rt.call(ID, "test/state", json!({})).await.unwrap();
    assert_eq!(state["attached"], json!([]));
}

/// An attach the next instance refuses, after a crash, is told to who listens (the core tells its agent), not only
/// written on the journal; the others are given again.
#[tokio::test(flavor = "multi_thread")]
async fn an_attach_refused_at_a_restart_is_told_to_who_listens() {
    let f = fake("attach-refused-again", &[], quick());
    let told = Arc::new(parking_lot::Mutex::new(
        Vec::<(String, String, String)>::new(),
    ));
    let sink = told.clone();
    f.rt.on_attach_refused(move |id, key, e| {
        sink.lock()
            .push((id.to_string(), key.to_string(), e.to_string()));
    });
    f.rt.attach(ID, "agent-1", "attach", json!({ "key": "agent-1" }))
        .await
        .unwrap();
    // Refused at once: the caller hears it, nobody else.
    assert!(matches!(
        f.rt.attach(ID, "refused-1", "attach", json!({ "key": "refused-1" }))
            .await,
        Err(CallError::Remote { code: -32010, .. })
    ));
    assert!(told.lock().is_empty());
    assert_eq!(
        f.rt.call(ID, "test/do", behave("crash")).await,
        Err(CallError::Crashed)
    );
    let state = f.rt.call(ID, "test/state", json!({})).await.unwrap();
    assert_eq!(state["attached"], json!(["agent-1"]));
    until("the refusal told", || !told.lock().is_empty()).await;
    let told = told.lock().clone();
    assert_eq!(told.len(), 1, "{told:?}");
    assert_eq!((told[0].0.as_str(), told[0].1.as_str()), (ID, "refused-1"));
    assert!(told[0].2.contains("refused-1 is refused"), "{told:?}");
    assert!(journal_has(&f.rt, Kind::Refused, "given again"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_loop_takes_the_default_and_its_turn_past_its_time_restarts_it() {
    let f = fake("loop", &[], quick());
    let before = instance(&f.rt).await;
    let looping =
        f.rt.call_within(ID, "test/do", behave("loop"), Duration::from_millis(300))
            .await;
    assert_eq!(looping, Err(CallError::Timeout));
    // The epoch stops the turn past its time: the instance fails, and another starts.
    until("started again", || {
        let s = f.rt.status(ID);
        s.phase == PhaseName::Running && s.restarts == 1
    })
    .await;
    assert_ne!(instance(&f.rt).await, before);
    assert_eq!(f.rt.call(ID, "echo", json!(1)).await, Ok(json!(1)));
}

#[tokio::test(flavor = "multi_thread")]
async fn at_the_close_shutdown_is_asked_first() {
    let f = fake("shutdown", &[], quick());
    instance(&f.rt).await;
    let rt = f.rt.clone();
    let started = Instant::now();
    tokio::task::spawn_blocking(move || rt.shutdown())
        .await
        .unwrap();
    assert!(started.elapsed() < Duration::from_secs(2));
    assert!(journal_has(&f.rt, Kind::Stop, "answered shutdown"));
    assert!(
        !f.rt.journal(ID).iter().any(|e| e.kind == Kind::Crash),
        "an end asked for is no crash"
    );
    assert_eq!(f.rt.status(ID).stop, Some(Stop::Shutdown));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_shutdown_not_answered_ends_it_past_its_delay() {
    let f = fake("shutdown-ignored", &["--ignore-shutdown"], quick());
    instance(&f.rt).await;
    let rt = f.rt.clone();
    let started = Instant::now();
    tokio::task::spawn_blocking(move || rt.shutdown())
        .await
        .unwrap();
    let took = started.elapsed();
    assert!(took < Duration::from_secs(4), "{took:?}");
    assert!(journal_has(
        &f.rt,
        Kind::Timeout,
        "shutdown: no answer within 2000 ms"
    ));
    assert_eq!(f.rt.status(ID).stop, Some(Stop::Shutdown));
    assert_eq!(
        f.rt.call(ID, "echo", json!(1)).await,
        Err(CallError::Stopped(Stop::Shutdown))
    );
}

/// Past the memory of its instance (64 MiB, `limits.memoryBytes` may ask more), the module fails as a crash does.
#[tokio::test(flavor = "multi_thread")]
async fn past_its_memory_its_instance_fails_and_starts_again() {
    let f = fake("grow", &[], quick());
    let before = instance(&f.rt).await;
    let grown =
        f.rt.call_within(
            ID,
            "test/do",
            json!({ "behave": "grow", "mb": 200 }),
            Duration::from_secs(30),
        )
        .await;
    assert_eq!(grown, Err(CallError::Crashed));
    until("started again", || {
        let s = f.rt.status(ID);
        s.phase == PhaseName::Running && s.restarts == 1
    })
    .await;
    assert_ne!(instance(&f.rt).await, before);
}

#[tokio::test(flavor = "multi_thread")]
async fn its_standard_error_goes_to_its_journal_its_secrets_masked() {
    let f = fake("stderr", &[], quick());
    f.store
        .set(&secret_name(ID, "token"), "s3cr3t-value")
        .unwrap();
    let got =
        f.rt.call(ID, "test/do", json!({ "behave": "secret", "key": "token" }))
            .await
            .unwrap();
    assert_eq!(got, json!({ "result": "s3cr3t-value" }));
    f.rt.call(
        ID,
        "test/do",
        json!({ "behave": "stderr", "lines": ["hello from stderr", "leaked: s3cr3t-value"] }),
    )
    .await
    .unwrap();
    until("its lines", || {
        journal_has(&f.rt, Kind::Stderr, &format!("leaked: {MASK}"))
    })
    .await;
    assert!(journal_has(&f.rt, Kind::Stderr, "hello from stderr"));
    assert!(journal_has(
        &f.rt,
        Kind::Message,
        "was given its secret \"token\""
    ));
    let file = std::fs::read_to_string(f.data.plugin_logs_dir().join(format!("{ID}.log"))).unwrap();
    assert!(file.contains("stderr hello from stderr"), "{file}");
    assert!(!file.contains("s3cr3t-value"), "{file}");
    assert!(f
        .rt
        .journal(ID)
        .iter()
        .all(|e| !e.text.contains("s3cr3t-value")));
}

#[tokio::test(flavor = "multi_thread")]
async fn it_gets_its_own_secrets_and_never_another_s() {
    let f = fake("steal", &[], quick());
    f.store.set(&secret_name(ID, "token"), "mine-1234").unwrap();
    f.store
        .set(&secret_name("dev.test.other", "token"), "other-5678")
        .unwrap();
    f.store.set("github", "account-9012").unwrap();

    for key in ["plugin:dev.test.other:token", "webhook", "github", ""] {
        let got =
            f.rt.call(ID, "test/do", json!({ "behave": "steal", "key": key }))
                .await
                .unwrap();
        assert_eq!(got["error"]["code"], json!(NOT_YOURS), "{key}: {got}");
        assert!(!got.to_string().contains("other-5678"));
    }
    assert!(journal_has(
        &f.rt,
        Kind::Refused,
        "asked for the secret \"plugin:dev.test.other:token\", which is not one of its own"
    ));
    // A key its pattern takes in is still read under its own name: not the integration's.
    let got =
        f.rt.call(
            ID,
            "test/do",
            json!({ "behave": "steal", "key": "account:github" }),
        )
        .await
        .unwrap();
    assert_eq!(got, json!({ "result": null }));
    let got =
        f.rt.call(ID, "test/do", json!({ "behave": "secret", "key": "token" }))
            .await
            .unwrap();
    assert_eq!(got, json!({ "result": "mine-1234" }));
}

/// The round trip of a call and the flow of raw frames, on this machine (ESC-203): printed, to
/// set beside INT-0's figures and §2.2 of docs/PLUGINS.md (43 µs a round trip, measured in Rust).
#[tokio::test(flavor = "multi_thread")]
async fn round_trips_and_throughput_are_measured() {
    let f = fake("measure", &[], quick());
    f.rt.call(ID, "echo", json!({})).await.unwrap();
    let mut times = Vec::new();
    for i in 0..2000 {
        let started = Instant::now();
        f.rt.call(ID, "echo", json!({ "i": i })).await.unwrap();
        times.push(started.elapsed());
    }
    times.sort();
    let median = times[times.len() / 2];
    let p99 = times[times.len() * 99 / 100];

    // Batches of 64 frames of about 1 KiB, as a read of a harness's output gives them.
    let frame = json!({ "type": "assistant", "text": "x".repeat(1000) }).to_string();
    let batch = format!("{{\"frames\":[{}]}}", vec![frame.as_str(); 64].join(","));
    let params = RawValue::from_string(batch.clone()).unwrap();
    let started = Instant::now();
    for _ in 0..200 {
        let answer =
            f.rt.call_raw(ID, "frames", &params, Duration::from_secs(10))
                .await
                .unwrap();
        assert_eq!(answer.get(), r#"{"count":64}"#);
    }
    let took = started.elapsed();
    let mb = (batch.len() * 200) as f64 / (1 << 20) as f64;
    let rate = mb / took.as_secs_f64();
    let frames = 64.0 * 200.0 / took.as_secs_f64();
    eprintln!(
        "plugin round trip: median {median:?}, p99 {p99:?}; frames: {rate:.1} MB/s, {frames:.0} frames/s"
    );
    assert!(p99 < Duration::from_millis(50), "p99 {p99:?}");
    assert!(rate > 1.0, "{rate:.1} MB/s");
}

/// Réglages › Plugins (PLG-4): a permission taken back, the app's switch, the settings and
/// « Démarrer » reach the process once its host is forgotten; the journal outlives the host.
#[tokio::test(flavor = "multi_thread")]
async fn the_users_choices_reach_its_process_once_its_host_is_forgotten() {
    let f = fake("choices", &[], quick());
    f.store.set(&secret_name(ID, "token"), "mine-1234").unwrap();
    let secret = || {
        f.rt.call(ID, "test/do", json!({ "behave": "secret", "key": "token" }))
    };
    assert_eq!(secret().await.unwrap(), json!({ "result": "mine-1234" }));

    // Its settings, as the user set them.
    f.plugins
        .choose(ID, |c| {
            c.settings.insert("channel".into(), json!("#escouade"));
        })
        .unwrap();
    let got = f.rt.call(ID, "test/do", behave("settings")).await.unwrap();
    assert_eq!(got, json!({ "result": { "channel": "#escouade" } }));

    // The secret taken back: the next process is no longer given it.
    f.plugins
        .choose(ID, |c| c.revoked.push("secrets:token".into()))
        .unwrap();
    f.rt.forget(ID);
    assert!(journal_has(&f.rt, Kind::Stop, "stopped"));
    let got = secret().await.unwrap();
    assert_eq!(got["error"]["code"], json!(NOT_YOURS), "{got}");

    // Switched off: nothing of it runs.
    f.plugins.choose(ID, |c| c.enabled = false).unwrap();
    f.rt.forget(ID);
    let err = f.rt.call(ID, "echo", json!({})).await.unwrap_err();
    assert!(
        matches!(&err, CallError::Unavailable(why) if why.contains("switched off")),
        "{err:?}"
    );
    assert!(f.rt.start(ID).is_err());
    // Its journal is read from its file meanwhile: the earlier runs are still there.
    assert!(journal_has(&f.rt, Kind::Ready, ""));

    // Switched on again, « Démarrer » starts it without a call.
    f.plugins.choose(ID, |c| c.enabled = true).unwrap();
    f.rt.start(ID).unwrap();
    until("running", || f.rt.status(ID).phase == PhaseName::Running).await;
    f.rt.shutdown();
}

/// A folder in development read again (PLG-4, the review of PLG-2): its process stops and its host
/// is forgotten, so that the next process is given the manifest of now, not the one it started with.
#[tokio::test(flavor = "multi_thread")]
async fn a_folder_in_development_read_again_stops_its_process_for_the_new_manifest() {
    let f = fake("dev-reload", &[], quick());
    f.store.set(&secret_name(ID, "token"), "mine-1234").unwrap();
    f.store
        .set(&secret_name(ID, "other"), "other-5678")
        .unwrap();
    let ask = |key: &'static str| {
        f.rt.call(ID, "test/do", json!({ "behave": "secret", "key": key }))
    };
    assert_eq!(
        ask("token").await.unwrap(),
        json!({ "result": "mine-1234" })
    );
    let refused = ask("other").await.unwrap();
    assert_eq!(refused["error"]["code"], json!(NOT_YOURS));

    // The manifest of the folder now asks for `other` too.
    let folder = PathBuf::from(f.plugins.get(ID, Lang::En).unwrap().folder);
    let file = folder.join("escouade-plugin.json");
    let mut manifest: Value =
        serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    manifest["permissions"]["secrets"] = json!(["token", "other"]);
    let rev = f.plugins.revision();
    std::fs::write(&file, serde_json::to_string_pretty(&manifest).unwrap()).unwrap();
    until("read again", || f.plugins.revision() > rev).await;
    until("stopped", || f.rt.status(ID).phase == PhaseName::Idle).await;
    assert_eq!(
        ask("other").await.unwrap(),
        json!({ "result": "other-5678" })
    );
    f.rt.shutdown();
}

/// An event of the watcher of a folder in development that changed nothing (FSEvents delivers late
/// the writes made just before the watch began; a file rewritten as it was): nothing is read again,
/// and its process goes on, the same one.
#[tokio::test(flavor = "multi_thread")]
async fn an_event_that_changed_nothing_leaves_its_process_running() {
    let f = fake("dev-same", &[], quick());
    let before = instance(&f.rt).await;

    // Told directly, as a late event would.
    f.plugins.reload(&[ID.to_string()]);
    // The manifest written again, the same, byte for byte: a real event of the watcher.
    let folder = PathBuf::from(f.plugins.get(ID, Lang::En).unwrap().folder);
    let file = folder.join("escouade-plugin.json");
    let rev = f.plugins.revision();
    std::fs::write(&file, std::fs::read(&file).unwrap()).unwrap();
    until("the event read", || f.plugins.revision() > rev).await;

    assert_eq!(f.rt.status(ID).phase, PhaseName::Running);
    assert_eq!(instance(&f.rt).await, before, "the same instance");
    assert!(!journal_has(&f.rt, Kind::Stop, "stopped"));
    f.rt.shutdown();
}

/// The projects of a test: one open to every plugin, one private; each with the settings its
/// `.escouade.yml` gives the fake plugin.
struct Projects;

impl crate::events::Place for Projects {
    fn shell(&self) -> Option<crate::events::ShellInfo> {
        None
    }

    fn project_path(&self, _: &str) -> Option<String> {
        None
    }

    fn project_plugin(&self, id: &str, _: &str) -> Option<(bool, serde_json::Map<String, Value>)> {
        let (private, file) = match id {
            "open" => (
                false,
                json!({ "channel": "#equipe", "mentions": true, "token": "fuite", "other": 1 }),
            ),
            "hidden" => (true, json!({ "channel": "#prive" })),
            _ => return None,
        };
        Some((private, file.as_object().unwrap().clone()))
    }
}

/// `settings/get` of a project (PLG-14): the settings its `.escouade.yml` gives the plugin over the
/// user's, those it declares alone (never a secret); a private project's only once the plugin is
/// on for it, and none of a project it is off in.
#[tokio::test(flavor = "multi_thread")]
async fn a_project_s_file_gives_its_settings_to_the_plugin_on_in_it() {
    let f = fake("project-settings", &[], quick());
    let projects: Arc<dyn crate::events::Place> = Arc::new(Projects);
    f.rt.place_with(Arc::downgrade(&projects));
    f.plugins
        .choose(ID, |c| {
            c.settings.insert("channel".into(), json!("#escouade"));
        })
        .unwrap();
    let of = |project: &str| {
        let params = if project.is_empty() {
            behave("settings")
        } else {
            json!({ "behave": "settings", "project": project })
        };
        f.rt.call(ID, "test/do", params)
    };
    let mine = json!({ "result": { "channel": "#escouade" } });
    assert_eq!(of("").await.unwrap(), mine);
    assert_eq!(
        of("open").await.unwrap(),
        json!({ "result": { "channel": "#equipe", "mentions": true } })
    );
    // Private: nothing of it reaches a plugin not turned on for it.
    assert_eq!(of("hidden").await.unwrap(), mine);
    assert_eq!(of("gone").await.unwrap(), mine);
    f.plugins
        .choose(ID, |c| {
            c.projects.insert("hidden".into(), true);
            c.projects.insert("open".into(), false);
        })
        .unwrap();
    assert_eq!(
        of("hidden").await.unwrap(),
        json!({ "result": { "channel": "#prive" } })
    );
    assert_eq!(of("open").await.unwrap(), mine);
    f.rt.shutdown();
}

// ESC-850: the delay of a call runs once its plugin is ready (started, `initialize` answered), never during its start.

#[tokio::test(flavor = "multi_thread")]
async fn a_start_longer_than_the_delay_of_a_call_does_not_fail_it() {
    // `initialize` answers in 1.5 s: more than the 500 ms each call is given below.
    let f = fake("slow-start", &["--slow-initialize", "1500"], quick());
    let within = Duration::from_millis(500);
    let started = Instant::now();
    let (one, batch) = tokio::join!(
        f.rt.call_within(ID, "echo", json!({ "n": 1 }), within),
        f.rt.call_batch(ID, vec![("echo".into(), json!({ "n": 2 }))], within),
    );
    assert!(
        started.elapsed() >= Duration::from_millis(1500),
        "{:?}",
        started.elapsed()
    );
    assert_eq!(one, Ok(json!({ "n": 1 })), "{:#?}", f.rt.journal(ID));
    assert_eq!(batch, vec![Ok(json!({ "n": 2 }))]);
    assert_eq!(f.rt.status(ID).phase, PhaseName::Running);
    assert!(!journal_has(&f.rt, Kind::Timeout, "echo"));

    // A call of 5 s (the delay of most methods), the plugin started again past it: answered.
    f.rt.stop(ID);
    f.rt.restart(ID).unwrap();
    let frames = RawValue::from_string(r#"{"frames":[{"type":"text"}]}"#.into()).unwrap();
    let answer =
        f.rt.call_raw(ID, "frames", &frames, Duration::from_secs(5))
            .await;
    assert_eq!(answer.unwrap().get(), r#"{"count":1}"#);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_plugin_silent_once_ready_still_fails_at_the_delay() {
    let f = fake("slow-silent", &["--slow-initialize", "1000"], quick());
    let started = Instant::now();
    let silent =
        f.rt.call_within(ID, "test/do", behave("silent"), Duration::from_millis(400))
            .await;
    let took = started.elapsed();
    assert_eq!(silent, Err(CallError::Timeout));
    // Its start (1 s) first, then its whole delay: neither cut short nor stretched past a few seconds.
    assert!(
        took >= Duration::from_millis(1400) && took < Duration::from_secs(15),
        "{took:?}"
    );
    assert!(journal_has(
        &f.rt,
        Kind::Timeout,
        "test/do: no answer within 400 ms"
    ));
    // Running, a silent call fails at its delay alone.
    let started = Instant::now();
    let silent =
        f.rt.call_within(ID, "test/do", behave("silent"), Duration::from_millis(400))
            .await;
    assert_eq!(silent, Err(CallError::Timeout));
    assert!(
        started.elapsed() < Duration::from_millis(1400),
        "{:?}",
        started.elapsed()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_start_that_fails_fails_the_calls_that_wait_with_its_reason() {
    let limits = Limits {
        initialize: Duration::from_millis(1500),
        ..quick()
    };
    let f = fake("no-start", &["--ignore-initialize"], limits);
    // Calls far shorter than its start: they wait for it, and its failure is what they say, not a timeout.
    let within = Duration::from_millis(200);
    let (one, batch, or) = tokio::join!(
        f.rt.call_within(ID, "echo", json!({}), within),
        f.rt.call_batch(ID, vec![("echo".into(), json!({}))], within),
        f.rt.call_or(ID, "echo", json!({}), json!("default")),
    );
    let Err(CallError::Stopped(Stop::Refused { reason })) = one else {
        panic!("{one:?}");
    };
    assert!(reason.contains("no answer to initialize"), "{reason}");
    assert!(
        matches!(&batch[0], Err(CallError::Stopped(Stop::Refused { reason })) if reason.contains("initialize")),
        "{batch:?}"
    );
    assert_eq!(or, json!("default"));
    assert!(!journal_has(&f.rt, Kind::Timeout, "echo"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_decision_holds_an_agent_no_longer_than_its_bound_while_its_plugin_starts() {
    use crate::decide::{decide, Verdict};
    // A start of 5 s, past the bound of a decision (3 s in all): the user is asked, and the plugin starts on.
    let f = fake(
        "slow-decide",
        &["--slow-initialize", "5000", "--decide", "allow"],
        quick(),
    );
    let deciders = vec![(ID.to_string(), "Faux plugin".to_string())];
    let params = json!({ "request": { "tool": "Bash" } });
    let started = Instant::now();
    let verdict = decide(&f.rt, &deciders, &params, "Bash").await;
    let took = started.elapsed();
    assert_eq!(verdict, Verdict::Ask);
    assert!(
        took >= Duration::from_secs(3) && took < Duration::from_millis(4500),
        "{took:?}"
    );
    assert!(journal_has(&f.rt, Kind::Timeout, "its start included"));
    // Once it runs, it decides within its own delay.
    until("started", || f.rt.status(ID).phase == PhaseName::Running).await;
    let verdict = decide(&f.rt, &deciders, &params, "Bash").await;
    assert_eq!(
        verdict,
        Verdict::Allow {
            by: "Faux plugin".into()
        }
    );

    // A plugin that cannot start leaves the decision to the user at once, its reason in its journal.
    let limits = Limits {
        initialize: Duration::from_millis(500),
        ..quick()
    };
    let g = fake("no-decide", &["--ignore-initialize"], limits);
    let started = Instant::now();
    assert_eq!(
        decide(&g.rt, &deciders, &params, "Bash").await,
        Verdict::Ask
    );
    assert!(
        started.elapsed() < Duration::from_secs(3),
        "{:?}",
        started.elapsed()
    );
    assert!(journal_has(
        &g.rt,
        Kind::Decision,
        "no answer to initialize"
    ));
}
