//! Tests of the contract of the harnesses in process (INT-9, ESC-221; `docs/PLUGINS-DESIGN.md` §4.5 and §4.6), on the
//! demonstration plugin `dev.escouade.minimal`, whose harness « Minimal » is the minimal fake engine of the bench made a
//! plugin: the conformance bench played through `ProcessEngine` as through the harnesses written in the core, the
//! launch described by the plugin and checked by the core, a crash of the plugin in the middle of a turn (once, then
//! for good), the one-shot question, the terminal view's launch and its hooks both ways, the memory declared, and the
//! measure against INT-0. The plugin is a module (tests/fixtures/plugins/minimal), its harness
//! tests/fixtures/fake-minimal.mjs.

use crate::agent::{AgentRt, Effects};
use crate::board::TurnEnd;
use crate::engine::bench::{bench_dir, run, Scenario, Target};
use crate::engine::{Engine, Escouade, Process, Program, Spawn};
use crate::integrations::secrets::MemoryStore;
use crate::model::{AgentMeta, AgentStatus};
use crate::paths::DataDir;
use crate::plugins::harness::{self, check_launch, ProcessEngine};
use crate::plugins::runtime::{Limits, PhaseName, Runtime, Stop};
use crate::plugins::Plugins;
use escouade_plugin_protocol::engine::{self as proto, EnvVar, FileToWrite, HookReply};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::mpsc;

const ID: &str = "dev.escouade.minimal";
const VERSION: &str = "2.2.0";

/// The folder of the build, beside the tests' own (`deps/`): the workspace's modules are beside it (`plugins-wasm/`).
fn app_dir() -> PathBuf {
    let exe = std::env::current_exe().unwrap();
    exe.parent().unwrap().parent().unwrap().to_path_buf()
}

/// The harness « Minimal », the program the core launches: `tests/fixtures/fake-minimal.mjs` by its wrapper.
fn harness_program() -> String {
    let name = if cfg!(windows) {
        "fake-minimal.cmd"
    } else {
        "fake-minimal"
    };
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../tests/fixtures")
        .join(name)
        .to_string_lossy()
        .into_owned()
}

fn limits(restarts: usize) -> Limits {
    Limits {
        initialize: Duration::from_secs(20),
        shutdown: Duration::from_secs(2),
        restarts,
        ..Limits::default()
    }
}

/// The runtime of a data folder of its own, the demonstration plugin in it, and its harness.
fn minimal(name: &str, restarts: usize) -> (Arc<Runtime>, &'static ProcessEngine) {
    let data = DataDir::new(bench_dir(&format!("int9-{name}")).join("data"));
    let plugins = Plugins::load_in(data.clone(), VERSION, app_dir());
    let rt = Runtime::new(
        plugins.clone(),
        Arc::new(MemoryStore::default()),
        &data,
        VERSION,
        limits(restarts),
    );
    let m = plugins
        .get(ID, crate::i18n::Lang::En)
        .and_then(|v| v.manifest)
        .expect("the demonstration plugin");
    let decl = harness::harnesses_of(&m.contributes)
        .into_iter()
        .next()
        .expect("its harness declared");
    let engine: &'static ProcessEngine =
        Box::leak(Box::new(ProcessEngine::new(rt.clone(), ID, decl)));
    (rt, engine)
}

/// The harness « Minimal » in process, on the bench.
struct InProcess(&'static ProcessEngine);

impl Target for InProcess {
    fn engine(&self) -> &'static dyn Engine {
        self.0
    }

    fn program(&self) -> Program {
        self.0
            .locate(&harness_program(), "")
            .expect("its program, the fixture")
    }

    fn prompt(&self, scenario: Scenario) -> Option<String> {
        Some(
            match scenario {
                Scenario::Text | Scenario::Resume => "bonjour",
                Scenario::Thinking => "raisonnement",
                Scenario::Approval => "commande",
                Scenario::Edit => "fichier",
                Scenario::Question => "question",
                Scenario::Interrupt => "lent",
                Scenario::Subagents => "sous-agent",
                Scenario::PlanMode | Scenario::Limit | Scenario::Fork | Scenario::Quota => {
                    return None
                }
            }
            .to_string(),
        )
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_minimal_harness_in_process_passes_the_bench_as_the_one_written_in_the_core() {
    let (rt, engine) = minimal("bench", 3);
    let dir = bench_dir("int9-bench-run");
    let played = run(&InProcess(engine), &dir).await;
    assert_eq!(
        played,
        [
            Scenario::Text,
            Scenario::Thinking,
            Scenario::Approval,
            Scenario::Edit,
            Scenario::Question,
            Scenario::Interrupt,
            Scenario::Subagents,
            Scenario::Resume,
        ],
        "the scenarios of the in-process fake (`engine/minimal/`)"
    );
    assert_eq!(rt.status(ID).restarts, 0);
    rt.shutdown();
}

/// What a process says, as the engine's callbacks pass it on.
enum Heard {
    Frame(Value),
    Exit(String),
}

/// An agent of the harness, driven as the core drives it.
struct Agent {
    engine: &'static ProcessEngine,
    rt: AgentRt,
    heard: mpsc::UnboundedReceiver<Heard>,
    ends: Vec<TurnEnd>,
    exit: Option<String>,
}

fn meta(dir: &Path) -> AgentMeta {
    AgentMeta {
        id: crate::model::new_id(),
        cwd: dir.to_string_lossy().to_string(),
        model: "grand".into(),
        mode: "default".into(),
        ..Default::default()
    }
}

impl Agent {
    fn spawn_with(engine: &'static ProcessEngine, dir: &Path, f: impl FnOnce(&mut Spawn)) -> Agent {
        let meta = meta(dir);
        let mut spawn = Spawn::of(
            &meta,
            engine.locate(&harness_program(), "").unwrap(),
            Vec::new(),
        );
        f(&mut spawn);
        let (tx, heard) = mpsc::unbounded_channel();
        let exit = tx.clone();
        let proc: Process = engine
            .spawn(
                spawn,
                Box::new(move |frame| {
                    let _ = tx.send(Heard::Frame(frame));
                }),
                Box::new(move |_, said| {
                    let _ = exit.send(Heard::Exit(said));
                }),
            )
            .unwrap();
        let mut rt = AgentRt::new(meta, &dir.join("conv"));
        rt.attach(proc);
        Agent {
            engine,
            rt,
            heard,
            ends: Vec::new(),
            exit: None,
        }
    }

    fn proc(&self) -> Process {
        self.rt.proc.clone().unwrap()
    }

    fn send(&mut self, text: &str) {
        let message = self.engine.message(text, &[]).unwrap();
        let uid = uuid::Uuid::new_v4().to_string();
        self.proc().send_message(&uid, &message).unwrap();
        let mut fx = Effects::default();
        self.rt.push_user(&uid, text, 0, &[], &mut fx);
    }

    /// Translates what the process says until `pred` holds.
    async fn until(&mut self, what: &str, pred: impl Fn(&mut Agent) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(60);
        while !pred(self) {
            let left = deadline.saturating_duration_since(Instant::now());
            match tokio::time::timeout(left, self.heard.recv()).await {
                Ok(Some(Heard::Frame(frame))) => {
                    let mut fx = Effects::default();
                    self.engine.translate(&mut self.rt, &frame, &mut fx);
                    if let Some(end) = fx.turn_end {
                        self.ends.push(end);
                    }
                }
                Ok(Some(Heard::Exit(said))) => self.exit = Some(said),
                _ => panic!(
                    "no {what}; the conversation: {:#}",
                    Value::Array(self.rt.conv.items())
                ),
            }
        }
    }

    fn items(&mut self) -> Vec<Value> {
        self.rt.conv.items()
    }

    async fn stop(&mut self) {
        if let Some(p) = self.rt.detach() {
            p.close_input();
            if !p.wait_exit(Duration::from_secs(10)).await {
                p.kill();
            }
        }
    }
}

/// The plugin crashes in the middle of a turn: its harness goes on, the frames read meanwhile wait, the plugin starts
/// again and is given the agent and the batch again; the conversation says so, and the turn ends as it would have,
/// the call left under way closed by its end.
#[tokio::test(flavor = "multi_thread")]
async fn a_crash_of_the_plugin_in_the_middle_of_a_turn_restarts_it_and_the_turn_goes_on() {
    let (rt, engine) = minimal("crash", 3);
    let dir = bench_dir("int9-crash-run");
    let mut a = Agent::spawn_with(engine, &dir, |_| {});
    a.proc().initialize().await.unwrap();
    let harness_pids = a.proc().pids();
    a.send("plantage");
    a.until("the end of the turn", |a| !a.ends.is_empty()).await;
    assert!(
        matches!(&a.ends[0], TurnEnd::Finished(t) if t.contains("Après le plantage")),
        "{:?}",
        a.ends
    );
    let items = a.items();
    let texts: Vec<&str> = items
        .iter()
        .filter(|i| i["kind"] == "text")
        .filter_map(|i| i["text"].as_str())
        .collect();
    assert!(texts.contains(&"Avant le plantage."), "{texts:?}");
    assert!(texts.contains(&"Après le plantage."), "{texts:?}");
    assert_eq!(
        texts.iter().filter(|t| **t == "Avant le plantage.").count(),
        1,
        "nothing given twice"
    );
    assert!(
        items
            .iter()
            .any(|i| i["kind"] == "notice" && i["text"].as_str().unwrap().contains("a redémarré")),
        "{items:#?}"
    );
    let tool = items.iter().find(|i| i["kind"] == "tool").unwrap();
    assert_ne!(
        tool["status"], "running",
        "closed by the turn's end: {tool}"
    );
    assert_eq!(a.rt.meta.status, AgentStatus::Done);
    assert_eq!(rt.status(ID).restarts, 1);
    assert!(a.proc().is_alive(), "the harness outlived its plugin");
    // The same harness (its console's host may have joined its job since).
    assert!(
        a.proc().pids().contains(&harness_pids[0]),
        "the same harness"
    );
    // And it keeps going, its plugin started again.
    a.send("bonjour");
    a.until("the next turn", |a| a.ends.len() == 2).await;
    a.stop().await;
    rt.shutdown();
}

/// The plugin crashes once more than it may: it is stopped, and so is the agent's harness, the conversation and the
/// end of its process saying why; the session is kept for the next start.
#[tokio::test(flavor = "multi_thread")]
async fn a_plugin_stopped_after_its_crashes_stops_its_agents_and_says_why() {
    let (rt, engine) = minimal("stopped", 1);
    let dir = bench_dir("int9-stopped-run");
    let mut a = Agent::spawn_with(engine, &dir, |_| {});
    a.proc().initialize().await.unwrap();
    // A first turn makes the session known: in the turn that crashes, its `start` may come in the same batch as the
    // crash, which the plugin never translates (under macOS, every time).
    a.send("bonjour");
    a.until("the first turn", |a| a.ends.len() == 1).await;
    let session = a.rt.meta.session_id.clone();
    assert!(session.is_some(), "the session of the first turn");
    a.send("plantage-toujours");
    a.until("the end of the process", |a| a.exit.is_some())
        .await;
    let said = a.exit.clone().unwrap();
    assert!(said.contains("plantages"), "{said}");
    assert!(
        matches!(rt.status(ID).stop, Some(Stop::Crashed { .. })),
        "{:?}",
        rt.status(ID)
    );
    let items = a.items();
    assert!(
        items
            .iter()
            .any(|i| i["kind"] == "notice" && i["level"] == "error"),
        "{items:#?}"
    );
    assert_eq!(a.rt.meta.session_id, session, "its session is kept");
    assert!(!a.proc().is_alive());
    rt.shutdown();
}

/// The texts of a conversation, in order.
fn texts_of(items: &[Value]) -> Vec<String> {
    items
        .iter()
        .filter(|i| i["kind"] == "text")
        .filter_map(|i| i["text"].as_str().map(str::to_string))
        .collect()
}

/// The notices of a conversation that say `what`.
fn notices_saying(items: &[Value], what: &str) -> Vec<String> {
    items
        .iter()
        .filter(|i| i["kind"] == "notice")
        .filter_map(|i| i["text"].as_str())
        .filter(|t| t.contains(what))
        .map(str::to_string)
        .collect()
}

/// What the core says when a plugin forgot an agent and did not take it back (`harness::forgot_line`).
const FORGOT: &str = "a oublié cet agent";
/// What it said for each batch before ESC-562.
const UNTRANSLATED: &str = "n’a pas traduit";

/// The plugin forgets its agent in the middle of a turn, as one started anew without it does (ESC-562): each batch it
/// refuses (« no agent …: it was not attached ») gives it the agent again, then the batch once more; none is lost, and
/// nothing is said.
#[tokio::test(flavor = "multi_thread")]
async fn a_plugin_that_forgets_its_agent_mid_turn_is_given_it_again_and_no_batch_is_lost() {
    let (rt, engine) = minimal("forget-mid-turn", 3);
    let dir = bench_dir("esc562-forget-mid-turn");
    let mut a = Agent::spawn_with(engine, &dir, |_| {});
    a.proc().initialize().await.unwrap();
    a.send("rythme 400");
    a.until("its first lines", |a| texts_of(&a.items()).len() >= 20)
        .await;
    rt.call(ID, "minimal/forget", json!({})).await.unwrap();
    a.until("the end of the turn", |a| !a.ends.is_empty()).await;
    let items = a.items();
    assert!(matches!(&a.ends[0], TurnEnd::Finished(_)), "{:?}", a.ends);
    assert_eq!(texts_of(&items).len(), 400, "every line, once");
    assert!(
        notices_saying(&items, UNTRANSLATED).is_empty(),
        "{items:#?}"
    );
    assert!(notices_saying(&items, FORGOT).is_empty(), "{items:#?}");
    assert_eq!(rt.status(ID).restarts, 0);
    assert!(a.proc().is_alive());
    a.stop().await;
    rt.shutdown();
}

/// A message to an agent its plugin forgot since its last turn (ESC-562): the call that writes it is refused, the agent
/// given again, the call made once more, and the turn goes.
#[tokio::test(flavor = "multi_thread")]
async fn a_message_to_an_agent_its_plugin_forgot_gives_it_again_and_goes() {
    let (rt, engine) = minimal("forget-send", 3);
    let dir = bench_dir("esc562-forget-send");
    let mut a = Agent::spawn_with(engine, &dir, |_| {});
    a.proc().initialize().await.unwrap();
    a.send("bonjour");
    a.until("the first turn", |a| a.ends.len() == 1).await;
    rt.call(ID, "minimal/forget", json!({})).await.unwrap();
    a.send("encore");
    a.until("the second turn", |a| a.ends.len() == 2).await;
    assert!(
        matches!(&a.ends[1], TurnEnd::Finished(t) if t.contains("tu as dit : encore")),
        "{:?}",
        a.ends
    );
    assert!(notices_saying(&a.items(), FORGOT).is_empty());
    a.stop().await;
    rt.shutdown();
}

/// The plugin forgets its agent in the middle of a turn and refuses it when it is given again (ESC-562): one line says
/// why and what to do, never one a batch; its harness stops, its session kept, and the next start goes.
#[tokio::test(flavor = "multi_thread")]
async fn a_plugin_that_forgets_its_agent_and_refuses_it_again_says_so_once_and_the_harness_stops() {
    let (rt, engine) = minimal("forget-refused", 3);
    let dir = bench_dir("esc562-forget-refused");
    let mut a = Agent::spawn_with(engine, &dir, |_| {});
    a.proc().initialize().await.unwrap();
    a.send("rythme 400");
    a.until("its first lines", |a| texts_of(&a.items()).len() >= 20)
        .await;
    let refuse = dir.join("minimal-refuse-attach");
    std::fs::write(&refuse, "").unwrap();
    rt.call(ID, "minimal/forget", json!({})).await.unwrap();
    a.until("the end of its process", |a| a.exit.is_some())
        .await;
    let items = a.items();
    let said = notices_saying(&items, FORGOT);
    assert_eq!(said.len(), 1, "once: {items:#?}");
    assert!(said[0].contains("Minimal refuses this agent"), "{said:?}");
    assert!(said[0].contains("Envoie-lui un message"), "{said:?}");
    assert!(said[0].contains("Réglages › Plugins"), "{said:?}");
    assert!(
        notices_saying(&items, UNTRANSLATED).is_empty(),
        "{items:#?}"
    );
    assert_eq!(
        a.exit.as_deref(),
        Some(said[0].as_str()),
        "its end says the same"
    );
    assert!(!a.proc().is_alive());
    // The next start: a new process, given to the plugin anew.
    std::fs::remove_file(&refuse).unwrap();
    let mut b = Agent::spawn_with(engine, &dir, |_| {});
    b.proc().initialize().await.unwrap();
    b.send("bonjour");
    b.until("its turn", |b| b.ends.len() == 1).await;
    assert!(matches!(&b.ends[0], TurnEnd::Finished(_)), "{:?}", b.ends);
    b.stop().await;
    rt.shutdown();
}

/// The plugin crashes and refuses the agent when its next instance is given it again (ESC-562): the agent is told, in
/// its conversation and once, not only the plugin's journal.
#[tokio::test(flavor = "multi_thread")]
async fn an_attach_refused_at_the_restart_of_its_plugin_is_said_on_the_agent() {
    let (rt, engine) = minimal("refused-restart", 3);
    let dir = bench_dir("esc562-refused-restart");
    let mut a = Agent::spawn_with(engine, &dir, |_| {});
    a.proc().initialize().await.unwrap();
    a.send("bonjour");
    a.until("the first turn", |a| a.ends.len() == 1).await;
    let refuse = dir.join("minimal-refuse-attach");
    std::fs::write(&refuse, "").unwrap();
    rt.crash_instance(ID);
    a.until("the end of its process", |a| a.exit.is_some())
        .await;
    let items = a.items();
    let said = notices_saying(&items, FORGOT);
    assert_eq!(said.len(), 1, "once: {items:#?}");
    assert!(said[0].contains("Minimal refuses this agent"), "{said:?}");
    assert!(
        rt.journal(ID)
            .iter()
            .any(|e| e.text.contains("given again")),
        "and its journal"
    );
    std::fs::remove_file(&refuse).unwrap();
    let mut b = Agent::spawn_with(engine, &dir, |_| {});
    b.proc().initialize().await.unwrap();
    b.send("bonjour");
    b.until("its turn", |b| b.ends.len() == 1).await;
    b.stop().await;
    rt.shutdown();
}

/// A launch of a private project's agent, given Escouade's server, in a discussion (read-only): the plugin spells the
/// fence and read-only, the token in a variable, and the core lets it start.
#[tokio::test(flavor = "multi_thread")]
async fn a_fenced_read_only_launch_with_escouade_s_server_starts_once_checked() {
    let (rt, engine) = minimal("fenced", 3);
    let dir = bench_dir("int9-fenced-run");
    let private = bench_dir("int9-fenced-private");
    let mut a = Agent::spawn_with(engine, &dir, |s| {
        s.fence = crate::fence::Fence::new(vec![private.clone()]);
        s.read_only = true;
        s.escouade = Escouade::Granted {
            url: "http://127.0.0.1:1/mcp".into(),
            token: "jeton-secret-de-l-agent".into(),
            file: None,
        };
    });
    a.proc().initialize().await.unwrap();
    a.send("bonjour");
    a.until("the end of the turn", |a| !a.ends.is_empty()).await;
    a.stop().await;
    rt.shutdown();
}

fn launch(args: &[&str]) -> proto::Launch {
    proto::Launch {
        args: args.iter().map(|a| a.to_string()).collect(),
        fence_applied: true,
        ..proto::Launch::default()
    }
}

#[test]
fn the_core_refuses_a_launch_with_the_token_among_its_arguments() {
    let ok = launch(&["minimal-harness"]);
    assert!(check_launch("Minimal", true, Some("tok-123"), &[], false, None, &ok).is_ok());
    let bad = launch(&["minimal-harness", "--token=tok-123"]);
    let why = check_launch("Minimal", true, Some("tok-123"), &[], false, None, &bad).unwrap_err();
    assert!(why.contains("jeton"), "{why}");
    let mut in_env = ok.clone();
    in_env.env.push(EnvVar {
        name: "T".into(),
        value: "tok-123".into(),
    });
    assert!(
        check_launch("Minimal", true, Some("tok-123"), &[], false, None, &in_env).is_ok(),
        "a variable may hold it"
    );
}

#[test]
fn the_core_refuses_a_launch_that_does_not_apply_the_fence() {
    let fence = vec![
        "C:/projets/prive".to_string(),
        "C:/projets/autre".to_string(),
    ];
    let mut not_said = launch(&["minimal-harness"]);
    not_said.fence_applied = false;
    assert!(check_launch("Minimal", true, None, &fence, false, None, &not_said).is_err());
    let one = launch(&["minimal-harness", "--deny", "C:/projets/prive"]);
    let why = check_launch("Minimal", true, None, &fence, false, None, &one).unwrap_err();
    assert!(why.contains("clôture"), "a refused path left out: {why}");
    let home = if cfg!(windows) {
        r"C:\agents\a1"
    } else {
        "/agents/a1"
    };
    let mut all = launch(&["minimal-harness", "--deny", "C:/projets/prive"]);
    all.files.push(FileToWrite {
        path: Path::new(home)
            .join("settings.json")
            .to_string_lossy()
            .into_owned(),
        text: r#"{"deny":["C:/projets/autre"]}"#.into(),
    });
    assert!(
        check_launch("Minimal", true, None, &fence, false, Some(home), &all).is_ok(),
        "spelled in its arguments and its files"
    );
}

/// The word of a plugin that it holds the fence itself, on the files its harness reads and writes through it
/// (`fence_by_client`), is taken from a plugin of the first hand only (the generic ACP plugin): a plugin of anyone else's
/// that says it keeps the rule, the fence applied and each of its paths in the launch.
#[test]
fn only_a_plugin_of_the_first_hand_may_hold_the_fence_itself() {
    let fence = vec!["C:/projets/prive".to_string()];
    let mut by_client = launch(&["agent", "acp"]);
    by_client.fence_applied = false;
    by_client.fence_by_client = true;
    assert!(check_launch("ACP", true, None, &fence, false, None, &by_client).is_ok());
    let why = check_launch("Tiers", false, None, &fence, false, None, &by_client).unwrap_err();
    assert!(why.contains("clôture"), "{why}");
    // Spelled in its launch, as any plugin's, it goes.
    let mut spelled = launch(&["agent", "--deny", "C:/projets/prive"]);
    spelled.fence_by_client = true;
    assert!(check_launch("Tiers", false, None, &fence, false, None, &spelled).is_ok());
}

#[test]
fn the_core_refuses_a_launch_that_does_not_hold_read_only() {
    let plain = launch(&["minimal-harness"]);
    let why = check_launch("Minimal", true, None, &[], true, None, &plain).unwrap_err();
    assert!(why.contains("lecture seule"), "{why}");
    let mut held = plain.clone();
    held.read_only = true;
    assert!(check_launch("Minimal", true, None, &[], true, None, &held).is_ok());
}

#[test]
fn the_core_refuses_a_file_written_outside_the_agent_s_own_folder() {
    let home = if cfg!(windows) {
        "C:\\agents\\a1"
    } else {
        "/agents/a1"
    };
    let file = |path: &str| {
        let mut l = launch(&[]);
        l.files.push(FileToWrite {
            path: path.into(),
            text: "{}".into(),
        });
        l
    };
    let inside = Path::new(home).join("config.json");
    assert!(check_launch(
        "M",
        true,
        None,
        &[],
        false,
        Some(home),
        &file(&inside.to_string_lossy())
    )
    .is_ok());
    let above = Path::new(home).join("..").join("a2").join("config.json");
    assert!(check_launch(
        "M",
        true,
        None,
        &[],
        false,
        Some(home),
        &file(&above.to_string_lossy())
    )
    .is_err());
    assert!(check_launch(
        "M",
        true,
        None,
        &[],
        false,
        None,
        &file(&inside.to_string_lossy())
    )
    .is_err());
    assert!(check_launch(
        "M",
        true,
        None,
        &[],
        false,
        Some(home),
        &file("config.json")
    )
    .is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_one_shot_question_is_described_by_the_plugin_run_by_the_core_and_read_by_the_plugin() {
    let (rt, engine) = minimal("oneshot", 3);
    let dir = bench_dir("int9-oneshot-run");
    let answer = engine
        .one_shot(crate::engine::OneShot {
            program: engine.locate(&harness_program(), "").unwrap(),
            env: Vec::new(),
            weight: crate::engine::Weight::Light,
            cwd: &dir,
            system: "Nomme",
            prompt: "ce ticket",
            limit: Duration::from_secs(30),
            model: String::new(),
        })
        .await
        .unwrap();
    assert_eq!(answer, "Réponse courte : Nomme ce ticket");
    rt.shutdown();
}

/// The terminal view: its launch is described by the plugin and checked by the core as an agent's; its hooks go both
/// ways, the core's answer (context for the model, a refusal) put in the harness's form by the plugin.
#[tokio::test(flavor = "multi_thread")]
async fn a_terminal_view_is_launched_from_the_plugin_s_description_and_its_hooks_go_both_ways() {
    let (rt, engine) = minimal("terminal", 3);
    let params = proto::TerminalParams {
        agent: "a1".into(),
        cwd: "C:/projets/demo".into(),
        session: Some("min-1".into()),
        hook_url: "http://127.0.0.1:1/hook".into(),
        hook_token_var: "ESCOUADE_HOOK_TOKEN".into(),
        fence: vec!["C:/projets/prive".into()],
        read_only: true,
        escouade: Some(proto::Grant {
            url: "http://127.0.0.1:1/mcp".into(),
            token: "jeton".into(),
        }),
        ..proto::TerminalParams::default()
    };
    let l = engine
        .terminal_launch(params, Default::default(), false, true)
        .await
        .unwrap()
        .launch;
    assert_eq!(
        l.args[..4],
        ["minimal-harness", "--tui", "--session", "min-1"]
    );
    assert!(l.read_only && l.fence_applied);
    assert_eq!(l.trust, ["Minimal lit ce dossier."]);

    let reply = HookReply {
        context: Some("Le projet suit docs/SPEC.md".into()),
        deny: None,
    };
    let a = engine
        .terminal_hook(
            "a1",
            json!({ "event": "PreToolUse", "tool": "Grep" }),
            Some(reply),
        )
        .await
        .unwrap();
    assert_eq!(
        a.answer,
        Some(json!({ "additionalContext": "Le projet suit docs/SPEC.md" }))
    );
    let deny = HookReply {
        context: None,
        deny: Some("hors du projet".into()),
    };
    let a = engine
        .terminal_hook("a1", json!({ "event": "PreToolUse" }), Some(deny))
        .await
        .unwrap();
    assert_eq!(
        a.answer,
        Some(json!({ "decision": "block", "reason": "hors du projet" }))
    );

    // A Stop ends the turn of the agent, through the same items as its frames.
    let a = engine
        .terminal_hook("a1", json!({ "event": "Stop" }), None)
        .await
        .unwrap();
    let mut agent = AgentRt::new(
        meta(&bench_dir("int9-terminal-conv")),
        &bench_dir("int9-terminal-conv").join("conv"),
    );
    let mut fx = Effects::default();
    let items: Vec<Value> = a
        .items
        .iter()
        .map(|i| serde_json::to_value(i).unwrap())
        .collect();
    agent.apply_items(&items, &mut fx);
    assert!(matches!(fx.turn_end, Some(TurnEnd::Finished(_))));
    rt.shutdown();
}

#[tokio::test(flavor = "multi_thread")]
async fn what_the_harness_remembers_and_what_it_can_do_are_declared_without_starting_the_plugin() {
    let (rt, engine) = minimal("declared", 3);
    let dir = engine
        .memory_dir(Path::new("/comptes/a"), "C:\\projets\\démo")
        .unwrap();
    assert_eq!(
        dir,
        PathBuf::from("/comptes/a/projects/C--projets-d-mo/memory")
    );
    let caps = engine.caps();
    assert!(caps.read_only, "a discussion may run on it");
    assert!(!caps.accounts_by_key);
    assert_eq!(engine.models().len(), 2);
    assert_eq!(engine.name(), "Minimal");
    assert_eq!(rt.status(ID).phase, PhaseName::Idle, "nothing started");
    rt.shutdown();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_harness_of_a_plugin_is_registered_from_its_manifest() {
    let data = DataDir::new(bench_dir("int9-register").join("data"));
    let plugins = Plugins::load_in(data.clone(), VERSION, app_dir());
    let rt = Runtime::new(
        plugins.clone(),
        Arc::new(MemoryStore::default()),
        &data,
        VERSION,
        limits(3),
    );
    let m = plugins
        .get(ID, crate::i18n::Lang::En)
        .and_then(|v| v.manifest)
        .unwrap();
    let ids = harness::register(&rt, ID, &m.contributes);
    assert_eq!(ids, [crate::model::EngineId::new("minimal")]);
    let found = crate::engine::registry::find(ids[0]).expect("in the registry");
    assert_eq!(found.name(), "Minimal");
    assert!(crate::engine::written(ids[0]));
    rt.shutdown();
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    let i = ((sorted.len() as f64 - 1.0) * p).round() as usize;
    sorted[i]
}

/// The stream of a harness through its plugin, measured against INT-0 (`docs/PLUGINS-DESIGN.md` §4.6, point 1): the delay
/// from the line its harness wrote to the items received by the core, at once (`flux`) and at a pace (`rythme`), the
/// lines per second, and the plugin's memory. Run by hand: `cargo nextest run --run-ignored only
/// int9_measure --no-capture`.
#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn int9_measure_the_stream_through_the_plugin() {
    let (rt, engine) = minimal("measure", 3);
    let dir = bench_dir("int9-measure-run");
    for (prompt, n) in [("flux 50000", 50_000usize), ("rythme 2000", 2_000)] {
        let mut a = Agent::spawn_with(engine, &dir, |_| {});
        a.proc().initialize().await.unwrap();
        let started = Instant::now();
        a.send(prompt);
        let mut delays = Vec::with_capacity(n);
        let mut last = Instant::now();
        while delays.len() < n {
            match tokio::time::timeout(Duration::from_secs(60), a.heard.recv()).await {
                Ok(Some(Heard::Frame(frame))) => {
                    let now = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap()
                        .as_micros() as f64;
                    for item in frame["items"].as_array().into_iter().flatten() {
                        if let Some(t) = item["text"].as_str().and_then(|t| t.parse::<f64>().ok()) {
                            delays.push((now - t) / 1000.0);
                        }
                    }
                    last = Instant::now();
                }
                other => panic!("{}", matches!(other, Ok(Some(Heard::Exit(_))))),
            }
        }
        let secs = last.duration_since(started).as_secs_f64();
        delays.sort_by(|a, b| a.partial_cmp(b).unwrap());
        println!(
            "INT-9 {prompt}: {n} lines in {secs:.2} s ({:.0} lines/s), delay median {:.2} ms, p99 {:.2} ms, max {:.2} ms",
            n as f64 / secs,
            percentile(&delays, 0.5),
            percentile(&delays, 0.99),
            delays[delays.len() - 1],
        );
        a.stop().await;
    }
    rt.shutdown();
}

/// INT-10.8: the fence of a launch in a file of JSON, its paths written with their `\` doubled, is read as said; a relaunch goes
/// through the same check: one that drops a path of the fence, or read-only, is refused.
#[test]
fn a_fence_in_a_file_of_json_is_read_as_said_and_a_file_outside_the_agents_folder_refused() {
    let (private, home) = if cfg!(windows) {
        ("C:\\prive\\", "C:\\agent")
    } else {
        ("/prive/", "/agent")
    };
    let fence = vec![private.to_string()];
    let file = |path: String, text: String| proto::FileToWrite { path, text };
    let inside = format!("{home}{}settings.json", std::path::MAIN_SEPARATOR);
    let rules = serde_json::json!({ "deny": [format!("read_file({})", private.trim_end_matches(['/', '\\']))] });
    let ok = proto::Launch {
        fence_applied: true,
        files: vec![file(inside.clone(), rules.to_string())],
        ..proto::Launch::default()
    };
    check_launch("Agy", true, None, &fence, false, Some(home), &ok).unwrap();
    let forgot = proto::Launch {
        fence_applied: true,
        files: vec![file(inside.clone(), "{}".into())],
        ..proto::Launch::default()
    };
    assert!(check_launch("Agy", true, None, &fence, false, Some(home), &forgot).is_err());
    assert!(check_launch("Agy", true, None, &[], true, Some(home), &ok).is_err());
    let outside = proto::Launch {
        files: vec![file(
            format!("{home}-autre{}x", std::path::MAIN_SEPARATOR),
            "{}".into(),
        )],
        ..proto::Launch::default()
    };
    assert!(check_launch("Agy", true, None, &[], false, Some(home), &outside).is_err());
}

#[test]
fn an_agent_on_the_default_account_has_the_folder_its_harness_looks_in() {
    let home = std::path::Path::new("/home/moi");
    for (var, folder) in [
        ("CODEX_HOME", ".codex"),
        ("COPILOT_HOME", ".copilot"),
        ("CURSOR_CONFIG_DIR", ".cursor"),
        ("GEMINI_CLI_HOME", ".gemini"),
    ] {
        assert_eq!(
            crate::plugins::harness::default_home_in(var, home),
            Some(home.join(folder))
        );
    }
    assert_eq!(
        crate::plugins::harness::default_home_in("AUTRE", home),
        None
    );
}

/// What the plugin of an interface writes of its own (`terminal/launch`): its private file, and beside it what starts
/// with its name; nothing else outside the agent's home (ESC-359).
#[test]
fn an_interface_writes_its_private_file_and_what_is_beside_it_by_its_name_alone() {
    let private = if cfg!(windows) {
        Path::new(r"C:\data\tui\a1.json")
    } else {
        Path::new("/data/tui/a1.json")
    };
    let at = |rel: &str| {
        private
            .parent()
            .unwrap()
            .join(rel)
            .to_string_lossy()
            .into_owned()
    };
    assert!(harness::beside(private, &at("a1.json")));
    assert!(harness::beside(
        private,
        &at("a1.copilot-plugin/hooks/hooks.json")
    ));
    assert!(!harness::beside(private, &at("a2.json")));
    assert!(!harness::beside(private, &at("a1-x.json")));
    assert!(!harness::beside(
        private,
        &at("a1.copilot-plugin/../../escape")
    ));
    assert!(!harness::beside(private, "a1.json"));
}

/// SEC-06: beside the private file, an expected extension alone (no program of the same stem), and no folder under the
/// private file's own name.
#[test]
fn beside_the_private_file_a_program_is_refused() {
    let private = if cfg!(windows) {
        Path::new(r"C:\data\tui\settings.json")
    } else {
        Path::new("/data/tui/settings.json")
    };
    let at = |rel: &str| {
        private
            .parent()
            .unwrap()
            .join(rel)
            .to_string_lossy()
            .into_owned()
    };
    for ok in [
        "settings.json",
        "settings.local.json",
        "settings.json.lock",
        "settings.rules.toml",
        "settings.copilot-plugin/hooks/hooks.json",
    ] {
        assert!(harness::beside(private, &at(ok)), "{ok}");
    }
    for no in [
        "settings.cmd",
        "settings.bat",
        "settings.ps1",
        "settings.sh",
        "settings.exe",
        "settings.CMD",
        "settings.json.cmd",
        "settings.copilot-plugin/hooks/run.cmd",
        "settings.copilot-plugin/hook",
        "settings.json/inside.json",
    ] {
        assert!(!harness::beside(private, &at(no)), "{no}");
    }
}

/// A folder of the test, new, its links followed (no `\\?\`).
fn real_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sec06-{name}-{}", uuid::Uuid::new_v4().simple()));
    std::fs::create_dir_all(&d).unwrap();
    let real = d.canonicalize().unwrap().to_string_lossy().into_owned();
    PathBuf::from(real.strip_prefix(r"\\?\").unwrap_or(&real))
}

/// SEC-06 (W-02 of the audit): the files of a launch are judged where they land. Through a link of the agent's folder (a
/// junction under Windows, a symbolic link elsewhere), a file out of it is refused, beside the private file as under the
/// home; the same file through no link is taken.
#[test]
fn a_launch_file_through_a_link_out_of_the_agent_folder_is_refused() {
    let base = real_dir("link");
    let (home, outside) = (base.join("home"), base.join("outside"));
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&outside).unwrap();
    crate::accounts::link_dir(&outside, &home.join("cache")).unwrap();
    let launch_of = |path: PathBuf| proto::Launch {
        files: vec![FileToWrite {
            path: path.to_string_lossy().into_owned(),
            text: "x".into(),
        }],
        ..proto::Launch::default()
    };
    let h = home.to_string_lossy().into_owned();
    let judged = |path: PathBuf| {
        check_launch(
            "Minimal",
            false,
            None,
            &[],
            false,
            Some(&h),
            &launch_of(path),
        )
    };
    assert!(judged(home.join("own").join("config.toml")).is_ok());
    let why = judged(home.join("cache").join("marker.txt")).unwrap_err();
    assert!(why.contains("lien") || why.contains("link"), "{why}");
    assert!(judged(home.join("cache").join("deep").join("marker.txt")).is_err());
    // Beside a private file whose folder holds a link out of it: refused as well.
    let private = home.join("settings.json");
    let through = home.join("settings.copilot-plugin");
    crate::accounts::link_dir(&outside, &through).unwrap();
    assert!(!harness::beside(
        &private,
        &through.join("hooks.json").to_string_lossy()
    ));
    assert!(harness::beside(
        &private,
        &home.join("settings.local.json").to_string_lossy()
    ));
    assert!(std::fs::read_dir(&outside).unwrap().next().is_none());
    let _ = std::fs::remove_dir_all(&base);
}

/// ESC-429: the arguments a read « before » gives back are judged as those of `terminal/launch` are.
#[tokio::test(flavor = "multi_thread")]
async fn the_arguments_a_before_read_gives_back_are_checked_again() {
    let (rt, engine) = minimal("recheck", 3);
    let params = proto::TerminalParams {
        agent: "a1".into(),
        fence: vec!["C:/projets/prive".into()],
        escouade: Some(proto::Grant {
            url: "http://127.0.0.1:1/mcp".into(),
            token: "jeton-secret".into(),
        }),
        ..proto::TerminalParams::default()
    };
    let launch = proto::Launch {
        args: vec!["--policy".into(), "C:/projets/prive".into()],
        fence_applied: true,
        ..proto::Launch::default()
    };
    let s = |v: &[&str]| v.iter().map(|a| a.to_string()).collect::<Vec<_>>();
    // A plugin may add an argument (Codex's trust) …
    let ok = engine
        .recheck_args(
            &params,
            false,
            &launch,
            s(&["--policy", "C:/projets/prive", "-c", "trust=1"]),
            false,
        )
        .unwrap();
    assert_eq!(ok, ["--policy", "C:/projets/prive", "-c", "trust=1"]);
    // … not give back one the core removed: gone with the setting off, kept with it on.
    let given = s(&[
        "--policy",
        "C:/projets/prive",
        "--dangerously-skip-permissions",
    ]);
    let held = engine
        .recheck_args(&params, false, &launch, given.clone(), false)
        .unwrap();
    assert_eq!(held, ["--policy", "C:/projets/prive"]);
    let kept = engine
        .recheck_args(&params, false, &launch, given.clone(), true)
        .unwrap();
    assert_eq!(kept, given);
    // … nor the token in an argument, nor drop the fence: the launch is refused.
    assert!(engine
        .recheck_args(
            &params,
            false,
            &launch,
            s(&["--policy", "C:/projets/prive", "--key=jeton-secret"]),
            true
        )
        .is_err());
    assert!(engine
        .recheck_args(&params, false, &launch, s(&["-c", "trust=1"]), true)
        .is_err());
    rt.shutdown();
}

#[test]
fn the_host_knows_the_plugins_of_the_harnesses_of_the_core_in_their_order() {
    // `escouade-plugins` tells a plugin that describes harnesses over ACP from these by its own list.
    let plugins: Vec<&str> = harness::BUILTIN_HARNESSES
        .iter()
        .map(|h| h.plugin)
        .collect();
    assert_eq!(plugins, crate::plugins::builtin::HARNESSES);
}

fn var(name: &str) -> EnvVar {
    EnvVar {
        name: name.into(),
        value: "1".into(),
    }
}

/// A third party's plugin that declares `MON_OUTIL_MODE` alone.
fn declared_alone() -> harness::Vars {
    harness::Vars {
        first_hand: false,
        declared: Some(vec!["MON_OUTIL_MODE".into()]),
        given: vec![],
    }
}

/// SEC-09, kept from the 2.2 (ESC-428, ESC-442): the next program a plugin launches for the same agent opens the mode of
/// no question no more than its first, unless « Autoriser le mode Bypass » is on; its variables are judged as its first's.
#[test]
fn a_relaunch_opens_the_mode_of_no_question_only_with_the_setting_and_its_variables_are_judged() {
    let launch = proto::Launch {
        args: vec![
            "--dangerously-skip-permissions".into(),
            "--yolo".into(),
            "-p".into(),
        ],
        env: vec![var("MON_OUTIL_MODE")],
        ..proto::Launch::default()
    };
    let held = harness::next_launch("Outil", &declared_alone(), &launch, false).unwrap();
    assert_eq!(held.args, ["-p"]);
    let allowed = harness::next_launch("Outil", &declared_alone(), &launch, true).unwrap();
    assert_eq!(allowed.args, launch.args);
    // A variable the manifest does not declare, or one that would change the program run: no relaunch.
    for refused in ["AUTRE", "GIT_CONFIG_COUNT", "NODE_OPTIONS"] {
        let mut odd = launch.clone();
        odd.env.push(var(refused));
        let err = harness::next_launch("Outil", &declared_alone(), &odd, true).unwrap_err();
        assert!(err.to_string().contains(refused), "{refused}: {err}");
    }
}

/// ESC-424, kept from the 2.2 (ESC-428, ESC-442): what a terminal that joins an agent on a shared process is given
/// (`agent/open`'s `attach`) sets only the variables its plugin may set, as a launch would.
#[test]
fn the_attach_of_a_shared_process_sets_only_the_variables_its_plugin_may_set() {
    let attach = proto::Launch {
        args: vec!["attach".into(), "a1".into()],
        env: vec![var("MON_OUTIL_MODE")],
        ..proto::Launch::default()
    };
    let joined = harness::joining("Outil", &declared_alone(), attach.clone()).unwrap();
    assert_eq!(joined.args, ["attach", "a1"]);
    assert_eq!(
        joined.env,
        [("MON_OUTIL_MODE".to_string(), "1".to_string())]
    );
    for refused in ["AUTRE", "LD_PRELOAD", "HOME"] {
        let mut odd = attach.clone();
        odd.env.push(var(refused));
        let err = harness::joining("Outil", &declared_alone(), odd).unwrap_err();
        assert!(err.to_string().contains(refused), "{refused}: {err}");
    }
}

/// SEC-08 (W-14 and W-15 of the audit): the length a framed harness announces is no allocation on its word. Past
/// `MESSAGE_MAX` it is an error, not an end of the process; within it, a message shorter than announced ends in an
/// error once the stream ends, its buffer grown by what came.
#[tokio::test]
async fn a_frame_longer_than_its_ceiling_is_an_error() {
    for len in [1u64 << 62, harness::MESSAGE_MAX as u64 + 1, 256 << 20] {
        let bytes = format!("Content-Length: {len}\r\n\r\n{{}}").into_bytes();
        let mut reader = tokio::io::BufReader::new(bytes.as_slice());
        let got = harness::read_frame(&mut reader).await;
        let e = got.expect_err("a frame past the ceiling");
        assert_eq!(e.kind(), std::io::ErrorKind::InvalidData, "{e}");
    }
    let bytes = format!(
        "Content-Length: {}\r\n\r\nonly twelve!",
        harness::MESSAGE_MAX
    )
    .into_bytes();
    let mut reader = tokio::io::BufReader::new(bytes.as_slice());
    let e = harness::read_frame(&mut reader).await.unwrap_err();
    assert_eq!(e.kind(), std::io::ErrorKind::UnexpectedEof, "{e}");
    // Within it, read as ever.
    let bytes = b"Content-Length: 2\r\n\r\n{}Content-Length: 4\r\n\r\ntrue".to_vec();
    let mut reader = tokio::io::BufReader::new(bytes.as_slice());
    assert_eq!(
        harness::read_frame(&mut reader).await.unwrap().unwrap(),
        b"{}"
    );
    assert_eq!(
        harness::read_frame(&mut reader).await.unwrap().unwrap(),
        b"true"
    );
    assert!(harness::read_frame(&mut reader).await.unwrap().is_none());
}

/// SEC-08: a header line without an end is no line read without a ceiling.
#[tokio::test]
async fn a_header_line_without_an_end_is_an_error() {
    let bytes = vec![b'x'; 1 << 20];
    let mut reader = tokio::io::BufReader::new(bytes.as_slice());
    let e = harness::read_frame(&mut reader).await.unwrap_err();
    assert_eq!(e.kind(), std::io::ErrorKind::InvalidData, "{e}");
}

/// SEC-08: the lines of a harness (those of `account/read`, those of its output) have a ceiling: past it, an error for
/// a line that must be read whole, a line left out for a stream that goes on.
#[tokio::test]
async fn a_line_longer_than_its_ceiling_is_an_error_or_left_out() {
    let bytes = b"short\nmuch longer than ten\nlast".to_vec();
    let mut reader = tokio::io::BufReader::new(bytes.as_slice());
    let mut line = Vec::new();
    assert_eq!(
        harness::read_line_within(&mut reader, 10, &mut line)
            .await
            .unwrap(),
        6
    );
    assert_eq!(line, b"short\n");
    let mut line = Vec::new();
    let e = harness::read_line_within(&mut reader, 10, &mut line)
        .await
        .unwrap_err();
    assert_eq!(e.kind(), std::io::ErrorKind::InvalidData, "{e}");

    let mut reader = tokio::io::BufReader::new(bytes.as_slice());
    let mut got = Vec::new();
    while let Some(line) = harness::next_line_within(&mut reader, 10).await.unwrap() {
        got.push(line.map(|l| String::from_utf8(l).unwrap()));
    }
    assert_eq!(
        got,
        [Ok("short".to_string()), Err(21), Ok("last".to_string())]
    );
}

/// Audit test W-04 replayed (SEC-02, ESC-590): a third party's launch that sets the fence's path in a variable no
/// harness reads, or in an argument that allows it, satisfied the word search of `check_launch`. For an agent of a
/// private project, a third party's harness is refused before (`check_private`), whatever its launch; Escouade's own
/// keeps its fence as before, judged on its launch.
#[test]
fn w04_a_fence_said_where_no_one_reads_it_no_longer_launches_a_third_party_in_a_private_project() {
    let fence = vec!["C:/clients/acme-secret".to_string()];
    let mut decoy = launch(&["outil"]);
    decoy.env.push(EnvVar {
        name: "AUDIT_NOTE".into(),
        value: "ignored: C:/clients/acme-secret".into(),
    });
    let mut reversed = launch(&["outil", "--add-dir", r"C:\clients\acme-secret"]);
    reversed.fence_applied = true;
    for l in [&decoy, &reversed] {
        // What the word search alone lets through…
        assert_eq!(
            check_launch("Tiers", false, None, &fence, false, None, l),
            Ok(())
        );
        // …no longer starts in a private project.
        let why = harness::check_private("Tiers", false, true)
            .unwrap_err()
            .to_string();
        assert!(
            why.starts_with(
                "Un projet privé existe sur ce poste : un harness d’un plugin tiers ne peut pas garantir sa clôture"
            ),
            "{why}"
        );
    }
    // Out of a private project, nothing is refused by it; Escouade's own hand is never refused by it.
    assert!(harness::check_private("Tiers", false, false).is_ok());
    assert!(harness::check_private("Claude Code", true, true).is_ok());
    // The first hand's fence is judged as before: spelled in its launch, it goes; left out, it is refused.
    let mut spelled = launch(&["minimal-harness", "--deny", "C:/clients/acme-secret"]);
    spelled.fence_applied = true;
    assert!(check_launch("Minimal", true, None, &fence, false, None, &spelled).is_ok());
    let mut forgot = launch(&["minimal-harness"]);
    forgot.fence_applied = true;
    assert!(check_launch("Minimal", true, None, &fence, false, None, &forgot).is_err());
}

/// GB-1 (ESC-17): the versions a manifest refuses (`unsupported`) are said by `ProcessEngine::unsupported_line`, with
/// their reason in the app's language, the first range below which the version is; above them, nothing is said.
#[test]
fn the_versions_a_manifest_refuses_are_said_with_their_reason() {
    let (rt, base) = minimal("gb1-unsupported", 0);
    let mut decl = base.decl().clone();
    decl.unsupported = serde_json::from_value(json!([
        { "below": "2026", "reason": { "fr": "Un autre programme.", "en": "Another program." } },
        { "below": "2026.10.22", "reason": "Too old a line." }
    ]))
    .unwrap();
    let engine = ProcessEngine::new(rt.clone(), ID, decl);
    let v = crate::engine::registry::Version::parse;
    let (fr, en) = (crate::i18n::Lang::Fr, crate::i18n::Lang::En);
    assert_eq!(
        engine.unsupported_line(fr, &v("2.0.6")).as_deref(),
        Some("Un autre programme.")
    );
    assert_eq!(
        engine.unsupported_line(en, &v("2.0.6")).as_deref(),
        Some("Another program.")
    );
    assert_eq!(
        engine.unsupported_line(fr, &v("2026.1.5")).as_deref(),
        Some("Too old a line.")
    );
    assert_eq!(engine.unsupported_line(en, &v("2026.12.02")), None);
    // Its state: « not supported », with the reason, never « too old », whatever its tested range.
    let (state, note) = crate::engine::registry::state_of(en, &engine, true, Some("2.0.6"), true);
    assert_eq!(state, crate::engine::registry::EngineState::Unsupported);
    assert_eq!(note.as_deref(), Some("Another program."));
    // A manifest without it refuses nothing.
    assert_eq!(base.unsupported_line(en, &v("0.0.1")), None);
}

/// GB-1 (ESC-17): `unsupported` is a field an app older than 2.3 does not know: its reader of a harness takes the
/// manifest all the same (an unknown field is left aside), and the manifest of the plugin Cursor CLI keeps the
/// Escouade it ran on (`escouade.min`).
#[test]
fn a_field_a_reader_does_not_know_is_left_aside_and_the_cursor_plugin_still_runs_on_2_2() {
    let text = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../plugins/cursor/escouade-plugin.json"),
    )
    .unwrap();
    let m: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(m["escouade"]["min"], "2.2.0");
    let mut h = m["contributes"]["harnesses"][0].clone();
    // As an app of 2.2 reads it: a field after its time is one it does not know.
    h["comesAfter"] = json!([{ "below": "9", "reason": "?" }]);
    let decl: proto::HarnessDecl = serde_json::from_value(h).expect("an unknown field left aside");
    assert_eq!(decl.unsupported.len(), 1);
    assert_eq!(decl.unsupported[0].below, "2026");
    let fr = decl.unsupported[0].reason.get("fr");
    assert!(
        fr.contains("Grok Build") && fr.contains("cursor-agent update --channel cursor"),
        "{fr}"
    );
}
