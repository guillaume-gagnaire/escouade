//! The plugin Grok Build (`dev.escouade.grok`, GB-3, docs/GROK-BUILD.md §3): an agent of Grok from end to end on the fake
//! `grok` (`tests/fixtures/fake-grok.mjs`), as its manifest describes it and its own module serves it (the client of
//! `escouade-acp`, its texts by `grok -p`): its launch in its account's `GROK_HOME` with `--no-auto-update` and the
//! compatibility with Claude Code and Cursor turned off, accepted by the core's checks with Escouade's token nowhere on
//! its command line; its sign-in (`authenticate`); Escouade's MCP server in `session/new`; its instructions; its modes
//! and its model (no effort: Grok 4.7 has none); its Auto off: a command and a write asked in « Demander », a write in
//! the repository unasked in « Édits auto », nothing in Bypass, as 2.0.13 does over ACP (ESC-92, ESC-95); its question
//! (`_x.ai/ask_user_question`) in a question's card whose answer goes back to it, and its plan (`_x.ai/exit_plan_mode`)
//! in the card « Plan à approuver », sent back then approved (GB-8); a turn its quota refuses; its tasks; its session
//! taken back by `session/load`; and a text it writes. The fake follows the flows of 2.0.13 (`tests/fixtures/grok/`,
//! GB-7 and GB-8).
//! The module is the one `sh scripts/plugins-wasm.sh grok` built.

use crate::agent::Effects;
use crate::board::TurnEnd;
use crate::engine::bench::bench_dir;
use crate::engine::{Engine, Escouade, OneShot, Program, Weight};
use crate::model::{Account, AgentMeta};
use crate::plugins::builtin;
use crate::plugins::harness::ProcessEngine;
use crate::plugins::runtime::Runtime;
use crate::plugins_acp_tests::{described, fixtures, runtime, Driven};
use serde_json::{json, Value};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

/// The harness its manifest describes, as the repository holds it.
fn grok_decl() -> Value {
    let v: Value =
        serde_json::from_str(include_str!("../../plugins/grok/escouade-plugin.json")).unwrap();
    v["contributes"]["harnesses"][0].clone()
}

/// The fake `grok`: its `.cmd` under Windows, its shell script elsewhere.
fn fake_grok() -> Program {
    let name = if cfg!(windows) {
        "fake-grok.cmd"
    } else {
        "fake-grok"
    };
    Program::Native(fixtures().join(name))
}

/// The harness of `dev.escouade.grok`, served by its own module.
fn grok(name: &str) -> (Arc<Runtime>, &'static ProcessEngine) {
    let (rt, _, _) = runtime(name);
    let engine = described(&rt, builtin::GROK, grok_decl());
    (rt, engine)
}

/// An account of Grok Build with a folder of its own (`dir/compte`), signed in there as `grok login --device-auth`
/// does it (the fake's own): the variables the core gives its agents.
fn account_env(engine: &'static ProcessEngine, dir: &Path) -> (String, Vec<(String, String)>) {
    let home = dir.join("compte");
    let login = std::process::Command::new("node")
        .arg(fixtures().join("fake-grok.mjs"))
        .args(["login", "--device-auth"])
        .env("GROK_HOME", &home)
        .output()
        .unwrap();
    assert!(login.status.success(), "{login:?}");
    assert!(home.join("auth.json").is_file());
    let account = Account {
        id: "grok-principal".into(),
        name: "Principal".into(),
        engine: engine.id(),
        config_dir: home.to_string_lossy().into_owned(),
        active: true,
        ..Default::default()
    };
    (
        home.to_string_lossy().into_owned(),
        crate::accounts::launch_env(&account),
    )
}

/// An agent of Grok in `dir`, on the account's variables `env`, in the mode `mode`, on the session `session`.
fn grok_agent(
    engine: &'static ProcessEngine,
    dir: &Path,
    env: &[(String, String)],
    mode: &str,
    session: Option<String>,
    f: impl FnOnce(&mut crate::engine::Spawn),
) -> Driven {
    let meta = AgentMeta {
        id: crate::model::new_id(),
        engine: engine.id(),
        cwd: dir.to_string_lossy().to_string(),
        model: "grok-4.7".into(),
        mode: mode.into(),
        session_id: session,
        ..Default::default()
    };
    let log = dir.join("fake-grok.jsonl");
    let _ = std::fs::remove_file(&log);
    let mut env = env.to_vec();
    env.push(("FAKE_GROK_LOG".into(), log.to_string_lossy().into_owned()));
    Driven::spawn_on(engine, dir, meta, fake_grok(), env, log, f)
}

fn sent(a: &Driven, method: &str) -> Vec<Value> {
    a.logged()
        .into_iter()
        .filter(|e| e["dir"] == "c2s" && e["msg"]["method"] == method)
        .map(|e| e["msg"]["params"].clone())
        .collect()
}

fn finished(end: &TurnEnd, what: &str) -> bool {
    matches!(end, TurnEnd::Finished(t) if t.contains(what))
}

/// The permission card waiting for an answer: its request's id.
async fn waiting_permission(a: &mut Driven) -> String {
    let open = |a: &mut Driven| {
        a.rt.conv
            .items()
            .into_iter()
            .find(|i| i["kind"] == "permission" && i["decision"].is_null())
    };
    a.until("a permission card", |a| open(a).is_some()).await;
    let card = open(a).unwrap();
    card["id"].as_str().unwrap().to_string()
}

fn answer(a: &mut Driven, request: &str, decision: &str) {
    let mut fx = crate::agent::Effects::default();
    a.rt.answer_permission_by(request, decision, None, None, &mut fx)
        .unwrap();
}

/// The end of the turn under way.
async fn until_end(a: &mut Driven) -> TurnEnd {
    let n = a.ends.len();
    a.until("the end of the turn", |a| a.ends.len() > n).await;
    a.ends[n].clone()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_grok_agent_signs_in_talks_with_escouade_s_server_in_its_modes_and_effort_and_takes_its_session_back(
) {
    let (rt, engine) = grok("esc22-grok");
    assert_eq!(
        engine.id().as_str(),
        "grok",
        "the bare id of a plugin of the first hand"
    );
    assert_eq!(
        engine.plugin(),
        builtin::GROK,
        "its own module serves it, not the generic ACP plugin"
    );
    assert_eq!(engine.name(), "Grok Build");
    let dir = bench_dir("esc22-grok-run");
    let (home, env) = account_env(engine, &dir);
    assert!(
        env.iter().any(|(k, v)| k == "GROK_HOME" && *v == home),
        "the account's folder: {env:?}"
    );
    let token = "s3cr3t-esc22-token";
    let mut a = grok_agent(engine, &dir, &env, "default", None, |s| {
        s.escouade = Escouade::Granted {
            url: "http://127.0.0.1:4110/mcp".into(),
            token: token.into(),
            file: None,
        };
        s.append_prompt = Some("Les consignes du ticket ESC-22.".into());
        // An effort asked: Grok 4.7 has none, nothing is set.
        s.effort = "high".into();
        // « Autoriser le mode Bypass »: its mode always-approve may be chosen.
        s.bypass = true;
    });
    a.proc().initialize().await.unwrap();

    // Escouade's MCP server in its session, its token in a header.
    let end = a.turn("serveurs").await;
    assert!(
        finished(&end, "\"name\":\"escouade\"") && finished(&end, "Authorization"),
        "{end:?}"
    );
    // Its launch, accepted by the core's checks: `--no-auto-update agent stdio`, in the account's GROK_HOME, the
    // compatibility with Claude Code and Cursor off, no update of its own; the token on no command line.
    let logged = a.logged();
    let launch = logged.iter().find_map(|e| e.get("launch")).unwrap().clone();
    assert_eq!(
        launch["argv"],
        json!(["--no-auto-update", "agent", "stdio"])
    );
    assert_eq!(launch["grokHome"], json!(home));
    assert_eq!(
        launch["env"],
        json!({
            "GROK_DISABLE_AUTOUPDATER": "1",
            "GROK_AUTO_PERMISSION_MODE": "0",
            "GROK_CLAUDE_MCPS_ENABLED": "0",
            "GROK_CURSOR_MCPS_ENABLED": "0",
            "GROK_CLAUDE_HOOKS_ENABLED": "0",
            "GROK_CURSOR_HOOKS_ENABLED": "0",
        })
    );
    assert_eq!(launch["keyGiven"], false, "an account signed in, no key");
    assert!(!launch.to_string().contains(token), "{launch}");
    // Signed in by the sign-in its GROK_HOME keeps (no key), before any session.
    assert_eq!(
        sent(&a, "authenticate"),
        [json!({ "methodId": "cached_token" })]
    );
    let opened = sent(&a, "session/new");
    assert_eq!(opened.len(), 1);
    assert_eq!(opened[0]["mcpServers"][0]["name"], "escouade");
    assert_eq!(
        opened[0]["mcpServers"][0]["headers"][0]["value"],
        format!("Bearer {token}")
    );
    // Its instructions, in its first message.
    let prompts = sent(&a, "session/prompt");
    assert!(
        prompts[0]["prompt"].to_string().contains("ESC-22"),
        "{prompts:?}"
    );
    // Its model by the option of its session; no effort, which its session does not offer.
    let options = sent(&a, "session/set_config_option");
    assert!(
        !options.iter().any(|o| o["configId"] != "model"),
        "{options:?}"
    );
    let end = a.turn("modèle").await;
    assert!(finished(&end, "Modèle : grok-4.7"), "{end:?}");

    // « Demander » (its start) on « Agent » (`default`) with its Auto off: a command is a card (ESC-92, ESC-95); allowed,
    // it runs.
    let end = a.turn("mode").await;
    assert!(finished(&end, "Mode : default"), "{end:?}");
    a.send("commande");
    let asked = waiting_permission(&mut a).await;
    answer(&mut a, &asked, "allow");
    let end = until_end(&mut a).await;
    assert!(finished(&end, "Les tests passent."), "{end:?}");
    // A write in the repository too; refused, it is not made.
    a.send("écris");
    let asked = waiting_permission(&mut a).await;
    answer(&mut a, &asked, "deny");
    let end = until_end(&mut a).await;
    assert!(finished(&end, "Écriture refusée."), "{end:?}");

    // The ACP mode of the three others: plan, and « Agent » (`default`) for « Édits auto » and Bypass, whose options go
    // at the launch (below).
    for (mode, its) in [
        ("plan", "plan"),
        ("acceptEdits", "default"),
        ("bypassPermissions", "default"),
        ("default", "default"),
    ] {
        a.proc().set_mode(mode).await.unwrap();
        let end = a.turn("mode").await;
        assert!(finished(&end, &format!("Mode : {its}")), "{mode}: {end:?}");
    }

    // Its question (GB-8): the client says it takes `_x.ai/ask_user_question`, which is a question's card; the user's
    // answer goes back to Grok as 2.0.13 reads it (`outcome: accepted`, the answers by question), and the turn goes on.
    let hello = sent(&a, "initialize");
    assert_eq!(
        hello[0]["clientCapabilities"]["_meta"]["x.ai/ask_user_question"],
        true
    );
    let n = a.ends.len();
    a.send("question");
    a.until("its question's card", |a| {
        a.rt.conv
            .items()
            .iter()
            .any(|i| i["kind"] == "question" && i["answers"].is_null())
    })
    .await;
    let card =
        a.rt.conv
            .items()
            .into_iter()
            .find(|i| i["kind"] == "question" && i["answers"].is_null())
            .unwrap();
    assert_eq!(card["questions"][0]["question"], "Rust ou TypeScript ?");
    assert_eq!(card["questions"][0]["options"][1]["label"], "TypeScript");
    let request = card["id"].as_str().unwrap().to_string();
    a.rt.answer_question_by(
        &request,
        json!({ "Rust ou TypeScript ?": "TypeScript" }),
        None,
        &mut Effects::default(),
    )
    .unwrap();
    a.until("the end of the turn", |a| a.ends.len() > n).await;
    assert!(
        finished(&a.ends[n], "Réponse : TypeScript"),
        "{:?}",
        a.ends[n]
    );
    assert!(
        !a.logged()
            .iter()
            .any(|e| e["msg"]["method"] == "cursor/ask_question"),
        "never Cursor's"
    );

    // A turn its quota refuses (`-32003`): an error with its message; the turn « limité » and its gauge are GB-9.
    let end = a.turn("quota").await;
    assert!(
        matches!(&end, TurnEnd::Error(e) if e.contains("Rate limited")),
        "{end:?}"
    );

    // Its plan in its mode plan (GB-8): `_x.ai/exit_plan_mode` is the card « Plan à approuver »; sent back with what
    // the user says, Grok plans again (« revise »); approved, it leaves its mode plan and the work goes on in « Demander ».
    a.proc().set_mode("plan").await.unwrap();
    a.rt.meta.mode = "plan".into();
    for (decision, message, said) in [
        (
            "deny",
            Some("Ajoute une étape de relecture."),
            "Je revois le plan : Ajoute une étape de relecture.",
        ),
        ("allow", None, "Plan approuvé : j’écris CONTRIBUTING.md."),
    ] {
        let n = a.ends.len();
        a.send("un plan pour CONTRIBUTING");
        a.until("the card « Plan à approuver »", |a| {
            a.rt.conv.items().iter().any(|i| {
                i["kind"] == "permission"
                    && i["toolName"] == "ExitPlanMode"
                    && i["decision"].is_null()
            })
        })
        .await;
        let card =
            a.rt.conv
                .items()
                .into_iter()
                .find(|i| {
                    i["kind"] == "permission"
                        && i["toolName"] == "ExitPlanMode"
                        && i["decision"].is_null()
                })
                .unwrap();
        assert!(
            card["input"]["plan"].as_str().is_some_and(|p| p
                .starts_with("# Ajouter CONTRIBUTING.md")
                && !p.contains("todos:")),
            "{card}"
        );
        let request = card["id"].as_str().unwrap().to_string();
        a.rt.answer_permission_by(
            &request,
            decision,
            message.map(str::to_string),
            None,
            &mut Effects::default(),
        )
        .unwrap();
        a.until("the end of the turn", |a| a.ends.len() > n).await;
        assert!(finished(&a.ends[n], said), "{decision}: {:?}", a.ends[n]);
    }
    let answers: Vec<Value> = a
        .logged()
        .into_iter()
        .filter(|e| {
            e["dir"] == "c2s"
                && e["msg"]["method"].is_null()
                && e["msg"]["result"]["outcome"].is_string()
        })
        .map(|e| e["msg"]["result"].clone())
        .collect();
    assert!(
        answers.contains(
            &json!({ "outcome": "revise", "feedback": "Ajoute une étape de relecture." })
        ),
        "{answers:?}"
    );
    assert!(
        answers.contains(&json!({ "outcome": "approved" })),
        "{answers:?}"
    );
    assert_eq!(
        a.rt.meta.mode, "default",
        "the work goes on in « Demander »"
    );

    // Its tasks, in « Agent »: in the agent's « Plan » banner.
    let end = a.turn("plan").await;
    assert!(finished(&end, "Voici mon plan."), "{end:?}");
    let plan = serde_json::to_string(&a.rt.meta.plan).unwrap();
    for task in ["Lire le code", "Écrire le test", "Corriger"] {
        assert!(plan.contains(task), "{task}: {plan}");
    }

    let session = a.rt.meta.session_id.clone().expect("its session");
    a.stop().await;

    // A new process takes its session back by `session/load`: nothing said, its instructions not given again, signed in
    // first, Escouade's server given again.
    let mut b = grok_agent(engine, &dir, &env, "default", Some(session.clone()), |s| {
        s.escouade = Escouade::Granted {
            url: "http://127.0.0.1:4110/mcp".into(),
            token: token.into(),
            file: None,
        };
        s.append_prompt = Some("Les consignes du ticket ESC-22.".into());
    });
    b.proc().initialize().await.unwrap();
    let end = b.turn("encore là ?").await;
    assert!(finished(&end, "Grok a reçu : encore là ?"), "{end:?}");
    let launch = b
        .logged()
        .into_iter()
        .find_map(|e| e.get("launch").cloned())
        .unwrap();
    assert_eq!(
        launch["argv"],
        json!(["--no-auto-update", "agent", "stdio"])
    );
    assert_eq!(sent(&b, "authenticate").len(), 1);
    let loaded = sent(&b, "session/load");
    assert_eq!(loaded.len(), 1, "{:?}", b.logged());
    assert_eq!(loaded[0]["sessionId"], json!(session));
    assert_eq!(loaded[0]["mcpServers"][0]["name"], "escouade");
    assert!(sent(&b, "session/new").is_empty());
    assert!(!b.rt.conv.items().iter().any(|i| i["kind"] == "notice"));
    assert!(!sent(&b, "session/prompt")[0].to_string().contains("ESC-22"));
    assert_eq!(b.rt.meta.session_id.as_deref(), Some(session.as_str()));
    b.stop().await;
    rt.shutdown();
}

/// An account by its key: `xai.api_key`, the key in its variable (never an argument); a key refused, or an account that
/// is neither signed in nor given a key, and the agent says « Connecte ce compte » with no session.
#[tokio::test(flavor = "multi_thread")]
async fn an_account_by_its_key_signs_in_by_it_and_one_signed_in_nowhere_is_told_to_connect() {
    let (rt, engine) = grok("esc22-grok-key");
    let dir = bench_dir("esc22-grok-key-run");
    let key = "xai-fake-esc22-key";
    let env = vec![
        (
            "GROK_HOME".to_string(),
            dir.join("compte-cle").to_string_lossy().into_owned(),
        ),
        ("XAI_API_KEY".to_string(), key.to_string()),
    ];
    let mut a = grok_agent(engine, &dir, &env, "default", None, |_| {});
    a.proc().initialize().await.unwrap();
    let end = a.turn("bonjour").await;
    assert!(finished(&end, "Grok a reçu : bonjour"), "{end:?}");
    assert_eq!(
        sent(&a, "authenticate"),
        [json!({ "methodId": "xai.api_key" })]
    );
    let launch = a
        .logged()
        .into_iter()
        .find_map(|e| e.get("launch").cloned())
        .unwrap();
    assert_eq!(launch["keyGiven"], true);
    assert!(!launch["argv"].to_string().contains(key), "{launch}");
    a.stop().await;

    // A folder never signed in, no key: no session, « Connecte ce compte ».
    let nowhere = vec![(
        "GROK_HOME".to_string(),
        dir.join("jamais").to_string_lossy().into_owned(),
    )];
    let mut b = grok_agent(engine, &dir, &nowhere, "default", None, |_| {});
    b.proc().initialize().await.unwrap();
    let end = b.turn("bonjour").await;
    assert!(
        matches!(&end, TurnEnd::Error(e) if e.contains("Connecte")),
        "{end:?}"
    );
    assert!(sent(&b, "session/new").is_empty());
    b.stop().await;
    rt.shutdown();
}

/// A text it writes (`engine/oneShot` of its module): `grok -p --output-format json`, the question on its input, in the
/// account's GROK_HOME, with no update of its own and the compatibility off; its answer the `text` of its object.
#[tokio::test(flavor = "multi_thread")]
async fn grok_writes_a_text_by_p_in_json() {
    let (rt, engine) = grok("esc22-grok-text");
    let dir = bench_dir("esc22-grok-text-run");
    let (home, mut env) = account_env(engine, &dir);
    let log = dir.join("fake-grok-text.jsonl");
    let _ = std::fs::remove_file(&log);
    env.push(("FAKE_GROK_LOG".into(), log.to_string_lossy().into_owned()));
    assert_eq!(engine.writer(Weight::Light), "Grok Build");
    let text = engine
        .one_shot(OneShot {
            program: fake_grok(),
            env,
            weight: Weight::Light,
            cwd: &dir,
            system: "Donne un nom court.",
            prompt: "Un agent qui écrit les tests de Grok",
            limit: Duration::from_secs(60),
            model: String::new(),
        })
        .await
        .unwrap();
    assert_eq!(text, "Grok a rédigé : Un agent qui écrit les tests de Grok");
    let logged: Vec<Value> = std::fs::read_to_string(&log)
        .unwrap()
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect();
    let launch = logged.iter().find_map(|e| e.get("launch")).unwrap();
    assert_eq!(
        launch["argv"],
        json!([
            "--no-auto-update",
            "--output-format",
            "json",
            "--permission-mode",
            "dontAsk",
            "-p"
        ])
    );
    assert_eq!(launch["grokHome"], json!(home));
    assert_eq!(launch["env"]["GROK_DISABLE_AUTOUPDATER"], "1");
    assert_eq!(launch["env"]["GROK_CLAUDE_HOOKS_ENABLED"], "0");
    let asked = logged.iter().find_map(|e| e.get("single")).unwrap();
    assert!(
        asked["prompt"]
            .as_str()
            .unwrap()
            .starts_with("<instructions>\nDonne un nom court."),
        "{asked}"
    );
    rt.shutdown();
}

/// « Projet privé » (GB-5, ESC-25): the launch the module gives a fenced agent of macOS or Linux, whatever the machine of
/// the test: its profile `escouade-<hash>` written in `<GROK_HOME>/sandbox.toml`, which `deny`s every path of the fence
/// and extends `workspace` (never `strict`), `--sandbox` on its command line; the core's `check_launch` takes it, the
/// file under the agent's folder (its account's), and refuses it without that folder or elsewhere.
#[tokio::test(flavor = "multi_thread")]
async fn a_fenced_launch_writes_its_profile_under_its_grok_home_and_the_core_takes_it() {
    use crate::plugins::harness::check_launch;
    use escouade_plugin_protocol::engine as proto;
    let (rt, _engine) = grok("esc25-grok-launch");
    let dir = bench_dir("esc25-grok-launch-run");
    let home = dir.join("compte");
    std::fs::create_dir_all(&home).unwrap();
    let home = home.to_string_lossy().into_owned();
    let fence = vec![
        "/srv/projets/prive".to_string(),
        "/srv/escouade/agents/b".to_string(),
    ];
    let params = json!({
        "agent": "esc25-a",
        "cwd": "/srv/projets/public",
        "model": "grok-build",
        "mode": "default",
        "fence": fence,
        "home": home,
        "lang": "fr",
    });
    // Started first: `engine/launch` has 5 s, its module's start (`initialize`) 20 s of its own. Called cold, the launch
    // waited for the start too, past its 5 s on a loaded machine (ESC-102). This test is about the profile, not the start.
    rt.start(builtin::GROK).unwrap();
    let started = tokio::time::Instant::now() + Duration::from_secs(30);
    loop {
        let status = rt.status(builtin::GROK);
        match status.phase {
            crate::plugins::runtime::PhaseName::Running => break,
            crate::plugins::runtime::PhaseName::Stopped => panic!("{status:?}"),
            _ => assert!(tokio::time::Instant::now() < started, "{status:?}"),
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let v = rt
        .call(builtin::GROK, proto::method::LAUNCH, params)
        .await
        .unwrap();
    let launch: proto::Launch = serde_json::from_value(v).unwrap();
    let sandbox = launch
        .args
        .iter()
        .position(|a| a == "--sandbox")
        .expect("--sandbox");
    let profile = &launch.args[sandbox + 1];
    assert!(profile.starts_with("escouade-"), "{:?}", launch.args);
    assert!(launch.fence_applied && !launch.fence_by_client);
    assert_eq!(launch.files.len(), 1);
    let file = &launch.files[0];
    assert!(Path::new(&file.path).starts_with(&home), "{}", file.path);
    assert!(file.path.ends_with("sandbox.toml"));
    assert!(
        file.text.contains(&format!("[profiles.{profile}]")),
        "{}",
        file.text
    );
    assert!(
        file.text.contains("extends = \"workspace\""),
        "{}",
        file.text
    );
    for p in &fence {
        assert!(
            file.text.contains(&format!("\"{p}\", \"{p}/**\"")),
            "{p}: {}",
            file.text
        );
    }
    // The core takes it: every path of the fence in the file, the file under the agent's folder.
    check_launch(
        "Grok Build",
        true,
        None,
        &fence,
        false,
        Some(&home),
        &launch,
    )
    .unwrap();
    // Not without that folder, nor with a path of the fence missing from it.
    let e = check_launch("Grok Build", true, None, &fence, false, None, &launch).unwrap_err();
    assert!(
        e.contains("hors du dossier de l’agent") || e.contains("outside the agent’s folder"),
        "{e}"
    );
    let mut more = fence.clone();
    more.push("/srv/autre".into());
    assert!(check_launch("Grok Build", true, None, &more, false, Some(&home), &launch).is_err());
    // Written where it says, the profile is the file's.
    crate::plugins::harness::write_files(&launch).unwrap();
    let written = std::fs::read_to_string(Path::new(&home).join("sandbox.toml")).unwrap();
    assert_eq!(written, file.text);
    // The fake `grok` reads it as the real one: its profile found under its GROK_HOME, every path of the fence denied
    // with what it holds; a profile it does not find, and it does not start.
    let log = dir.join("fake-grok-sandbox.jsonl");
    let _ = std::fs::remove_file(&log);
    let run = |profile: &str| {
        std::process::Command::new("node")
            .arg(fixtures().join("fake-grok.mjs"))
            .args(["--sandbox", profile, "--version"])
            .env("GROK_HOME", &home)
            .env("FAKE_GROK_LOG", &log)
            .output()
            .unwrap()
    };
    assert!(run(profile).status.success());
    let logged: Vec<Value> = std::fs::read_to_string(&log)
        .unwrap()
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect();
    let sandbox = logged.iter().find_map(|e| e.get("sandbox")).unwrap();
    assert_eq!(sandbox["profile"], json!(profile));
    assert_eq!(sandbox["extends"], "workspace");
    let wanted: Vec<String> = fence
        .iter()
        .flat_map(|p| [p.clone(), format!("{p}/**")])
        .collect();
    assert_eq!(sandbox["deny"], json!(wanted));
    assert!(!run("escouade-absent").status.success());
    rt.shutdown();
}

/// « Projet privé » under macOS and Linux (GB-5, ESC-25): an agent of Grok fenced starts in its sandbox, its profile
/// under its account's GROK_HOME; the fake `grok` reads the profile as the real one and refuses a file of the fence, as
/// Claude Code and Codex are refused it: the paths `deny`ed are those the core spells for every harness
/// (`fence::spelled`), each with what it holds.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn a_fenced_grok_agent_runs_in_its_sandbox_that_denies_the_fence() {
    let (rt, engine) = grok("esc25-grok-fenced");
    let dir = bench_dir("esc25-grok-fenced-run");
    let other = bench_dir("esc25-grok-fenced-other");
    let secret = other.join("secret.txt");
    std::fs::write(&secret, "le secret").unwrap();
    let own = dir.join("a-moi.txt");
    std::fs::write(&own, "le mien").unwrap();
    let (home, env) = account_env(engine, &dir);
    let fence = crate::fence::Fence::new(vec![other.clone()]);
    let spelled = crate::fence::spelled(&fence, &fake_grok());
    let mut a = grok_agent(engine, &dir, &env, "default", None, |s| s.fence = fence);
    a.proc().initialize().await.unwrap();
    let end = a.turn(&format!("lis {}", secret.display())).await;
    assert!(
        finished(&end, "refusée par le bac à sable") && !finished(&end, "le secret"),
        "{end:?}"
    );
    let end = a.turn(&format!("lis {}", own.display())).await;
    assert!(finished(&end, "Lu : le mien"), "{end:?}");
    let logged = a.logged();
    let launch = logged.iter().find_map(|e| e.get("launch")).unwrap();
    let argv: Vec<String> = serde_json::from_value(launch["argv"].clone()).unwrap();
    assert_eq!(argv[0], "--no-auto-update");
    assert_eq!(argv[1], "--sandbox");
    assert_eq!(argv[3..], ["agent", "stdio"]);
    assert_eq!(launch["grokHome"], json!(home));
    let sandbox = logged.iter().find_map(|e| e.get("sandbox")).unwrap();
    assert_eq!(sandbox["profile"], json!(argv[2]));
    assert_eq!(
        sandbox["extends"], "workspace",
        "never strict: the network and the repository's .git kept"
    );
    let deny: Vec<String> = serde_json::from_value(sandbox["deny"].clone()).unwrap();
    let wanted: Vec<String> = spelled
        .iter()
        .flat_map(|p| [p.clone(), format!("{p}/**")])
        .collect();
    assert_eq!(
        deny, wanted,
        "the paths of the fence of every harness, no more, no less"
    );
    assert!(Path::new(&home).join("sandbox.toml").is_file());
    a.stop().await;
    rt.shutdown();
}

/// « Projet privé » under Windows (GB-5, ESC-25): Grok Build has no sandbox there, and Escouade's barrier (WB-4) is not
/// wired to the launches: a fenced agent does not start, the reason said as for a harness that holds no fence, and its
/// program never runs.
#[cfg(windows)]
#[tokio::test(flavor = "multi_thread")]
async fn a_fenced_grok_agent_does_not_start_on_windows_and_says_why() {
    let (rt, engine) = grok("esc25-grok-windows");
    let dir = bench_dir("esc25-grok-windows-run");
    let (_, env) = account_env(engine, &dir);
    let fence = crate::fence::Fence::new(vec![bench_dir("esc25-grok-windows-other")]);
    let a = grok_agent(engine, &dir, &env, "default", None, |s| s.fence = fence);
    let err = a.proc().initialize().await.unwrap_err().to_string();
    assert!(
        err.contains("Grok Build n’a pas de bac à sable sous Windows")
            || err.contains("Grok Build has no sandbox on Windows"),
        "{err}"
    );
    assert!(
        err.contains("la clôture des projets privés ne tiendrait pas")
            || err.contains("the fence of private projects wouldn’t hold"),
        "{err}"
    );
    assert!(
        !dir.join("fake-grok.jsonl").exists(),
        "its program never ran"
    );
    assert!(!dir.join("compte").join("sandbox.toml").exists());
    rt.shutdown();
}

/// « Édits auto » and Bypass, which Grok's session has no mode for: their options at its launch (ESC-95). In « Édits
/// auto » (`--permission-mode acceptEdits` before `agent`) a write in the repository goes without a card and a command
/// is asked; in Bypass (`agent --always-approve stdio`, « Autoriser le mode Bypass » on) nothing is asked.
#[tokio::test(flavor = "multi_thread")]
async fn grok_s_accept_edits_and_bypass_go_by_their_options_at_its_launch() {
    let (rt, engine) = grok("esc95-grok-modes");
    let dir = bench_dir("esc95-grok-modes");
    let (_, env) = account_env(engine, &dir);

    let mut a = grok_agent(engine, &dir, &env, "acceptEdits", None, |_| {});
    a.proc().initialize().await.unwrap();
    let end = a.turn("écris").await;
    assert!(finished(&end, "Fichier écrit."), "{end:?}");
    assert!(
        !a.rt.conv.items().iter().any(|i| i["kind"] == "permission"),
        "a write in the repository, no card"
    );
    a.send("commande");
    let asked = waiting_permission(&mut a).await;
    answer(&mut a, &asked, "allow");
    let end = until_end(&mut a).await;
    assert!(finished(&end, "Les tests passent."), "{end:?}");
    let launch = a
        .logged()
        .into_iter()
        .find_map(|e| e.get("launch").cloned())
        .unwrap();
    assert_eq!(
        launch["argv"],
        json!([
            "--no-auto-update",
            "--permission-mode",
            "acceptEdits",
            "agent",
            "stdio"
        ])
    );
    assert_eq!(launch["env"]["GROK_AUTO_PERMISSION_MODE"], "0");
    a.stop().await;

    let mut b = grok_agent(engine, &dir, &env, "bypassPermissions", None, |s| {
        s.bypass = true;
    });
    b.proc().initialize().await.unwrap();
    let end = b.turn("commande").await;
    assert!(finished(&end, "Les tests passent."), "{end:?}");
    let end = b.turn("écris").await;
    assert!(finished(&end, "Fichier écrit."), "{end:?}");
    assert!(
        !b.rt.conv.items().iter().any(|i| i["kind"] == "permission"),
        "nothing asked in Bypass"
    );
    let launch = b
        .logged()
        .into_iter()
        .find_map(|e| e.get("launch").cloned())
        .unwrap();
    assert_eq!(
        launch["argv"],
        json!(["--no-auto-update", "agent", "--always-approve", "stdio"])
    );
    b.stop().await;
    rt.shutdown();
}

/// The gauge of an account of Grok Build (GB-9): its plan's usage limit, by `grok usage --json` in its `GROK_HOME`
/// (its plugin's `account/read` of `quota`), the share used and when it resets, as one meter of the month; one signed in
/// nowhere is not asked; a reading that tells no share fails, the last values standing.
#[tokio::test(flavor = "multi_thread")]
async fn the_gauge_of_a_grok_account_is_what_grok_usage_json_tells() {
    use crate::model::QuotaMeter;
    use crate::usage::Reading;
    let (rt, engine) = grok("esc93-grok-quota");
    assert_eq!(
        engine.caps().quota,
        crate::engine::registry::QuotaKind::Credits
    );
    assert_eq!(engine.caps().usage_page, None, "no more link to grok.com");
    let dir = bench_dir("esc93-grok-quota-run");
    let log = dir.join("fake-grok.jsonl");
    let _ = std::fs::remove_file(&log);
    let with_log = |env: &[(String, String)]| {
        let mut env = env.to_vec();
        env.push(("FAKE_GROK_LOG".into(), log.to_string_lossy().into_owned()));
        env
    };

    // Signed in nowhere: no process asked.
    let nobody = dir.join("personne");
    std::fs::create_dir_all(&nobody).unwrap();
    let env = with_log(&[("GROK_HOME".into(), nobody.to_string_lossy().into_owned())]);
    let read = engine.read_quota(fake_grok(), env, &nobody).await.unwrap();
    assert_eq!(read, Some(Reading::NotSignedIn));
    assert!(!log.exists(), "grok not started");

    // Signed in: what a Free account showed on 2.0.13, half used, reset on 2027-01-02 08:58:16 UTC.
    let (home, env) = account_env(engine, &dir);
    let env = with_log(&env);
    let read = engine
        .read_quota(fake_grok(), env.clone(), Path::new(&home))
        .await
        .unwrap();
    assert_eq!(
        read,
        Some(Reading::Windows(vec![QuotaMeter {
            minutes: None,
            pct: 51.0,
            resets_at: Some(1_798_880_296_000),
            model: None,
        }]))
    );
    // Asked as the plugin describes it: `--no-auto-update usage --json`, in the account's GROK_HOME, no update of its own.
    let launches: Vec<Value> = std::fs::read_to_string(&log)
        .unwrap()
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter_map(|e| e.get("launch").cloned())
        .collect();
    assert_eq!(launches.len(), 1, "{launches:?}");
    assert_eq!(
        launches[0]["argv"],
        json!(["--no-auto-update", "usage", "--json"])
    );
    assert_eq!(launches[0]["grokHome"], json!(home));
    assert_eq!(launches[0]["env"]["GROK_DISABLE_AUTOUPDATER"], "1");

    // Its limit reached, reset at another hour: told as it is.
    let usage = Path::new(&home).join("fake-usage.json");
    std::fs::write(
        &usage,
        json!({ "status": "ok", "plan": "SuperGrok", "period": "monthly", "usedPercent": 100.0,
                "resetsAt": "2027-01-02T09:58:16.500+01:00", "payAsYouGo": { "mode": "disabled" }, "partialFailure": null })
        .to_string(),
    )
    .unwrap();
    let read = engine
        .read_quota(fake_grok(), env.clone(), Path::new(&home))
        .await
        .unwrap();
    assert!(
        matches!(&read, Some(Reading::Windows(m)) if m.len() == 1 && m[0].pct == 100.0 && m[0].resets_at == Some(1_798_880_296_500)),
        "{read:?}"
    );
    // A status that tells no share: an error, the last values stand.
    std::fs::write(
        &usage,
        json!({ "status": "unavailable", "usedPercent": null, "partialFailure": "backend" })
            .to_string(),
    )
    .unwrap();
    let failed = engine.read_quota(fake_grok(), env, Path::new(&home)).await;
    assert!(failed.is_err(), "{failed:?}");
    rt.shutdown();
}

/// What an agent of Grok holds in its context (GB-9): the window of its model as ACP lists it (`totalContextTokens`), the
/// tokens of its turn as the answer to `session/prompt` tells them (`_meta`), and the turn's usage with them.
#[tokio::test(flavor = "multi_thread")]
async fn the_context_of_a_grok_agent_is_what_acp_tells() {
    let (rt, engine) = grok("esc93-grok-context");
    let dir = bench_dir("esc93-grok-context-run");
    let (_, env) = account_env(engine, &dir);
    let mut a = grok_agent(engine, &dir, &env, "default", None, |_| {});
    a.proc().initialize().await.unwrap();
    let told = |a: &Driven| -> Vec<Value> {
        a.logged()
            .into_iter()
            .filter(|e| e["dir"] == "s2c" && e["msg"]["result"]["stopReason"].is_string())
            .map(|e| e["msg"]["result"]["_meta"].clone())
            .collect()
    };
    let end = a.turn("bonjour").await;
    assert!(finished(&end, "Grok a reçu : bonjour"), "{end:?}");
    let metas = told(&a);
    let first = metas.last().unwrap()["totalTokens"].as_u64().unwrap();
    assert_eq!(
        a.rt.context_window, 256_000,
        "totalContextTokens of grok-4.7"
    );
    // Told before the end of the turn, which the core acts on at once (ESC-100): its context is the turn's when it ends,
    // and so is the one its cache's temperature keeps.
    assert_eq!(a.rt.context_tokens, first, "{metas:?}");
    let heat = |a: &Driven| a.rt.meta.heat.as_ref().map(|h| h.context);
    assert_eq!(heat(&a), Some(first));
    // A second turn: its context grew as Grok said.
    let end = a.turn("encore").await;
    assert!(finished(&end, "Grok a reçu : encore"), "{end:?}");
    let second = told(&a).last().unwrap()["totalTokens"].as_u64().unwrap();
    assert!(second > first);
    assert_eq!(a.rt.context_tokens, second);
    assert_eq!(heat(&a), Some(second));
    assert_eq!(a.rt.context_window, 256_000);
    // A turn its quota refuses tells no tokens: its context stays what it was.
    let _ = a.turn("quota").await;
    assert_eq!(a.rt.context_tokens, second);
    a.stop().await;
    rt.shutdown();
}

/// What each of its programs was launched with, in their order.
fn launches(a: &Driven) -> Vec<Value> {
    a.logged()
        .into_iter()
        .filter_map(|e| e.get("launch").map(|l| l["argv"].clone()))
        .collect()
}

/// The mode `mode` chosen for the agent that runs, as the core does it (`Core::set_agent_settings`).
async fn set_mode(a: &mut Driven, mode: &str) {
    a.rt.meta.set_mode(mode);
    tokio::time::timeout(Duration::from_secs(20), a.proc().set_mode(mode))
        .await
        .expect("the mode is set without waiting for the turn")
        .unwrap();
}

fn noticed(a: &mut Driven, what: &str) -> bool {
    a.rt.conv
        .items()
        .iter()
        .any(|i| i["kind"] == "notice" && i["text"].as_str().is_some_and(|t| t.contains(what)))
}

const PLAIN: [&str; 3] = ["--no-auto-update", "agent", "stdio"];

/// A Grok agent launched in Bypass or « Édits auto », then put on « Demander » (ESC-96): Grok is started again without
/// the option of its former mode, on its session (`session/load`, Escouade's server given again), and its next command
/// or write is asked.
#[tokio::test(flavor = "multi_thread")]
async fn a_grok_agent_from_bypass_or_accept_edits_to_ask_starts_again_without_their_option_on_its_session(
) {
    let (rt, engine) = grok("esc96-grok-less");
    for (from, option, then) in [
        ("bypassPermissions", "--always-approve", "commande"),
        ("acceptEdits", "--permission-mode", "écris"),
    ] {
        let dir = bench_dir(&format!("esc96-grok-less-{from}"));
        let (_, env) = account_env(engine, &dir);
        let mut a = grok_agent(engine, &dir, &env, from, None, |s| {
            s.bypass = true;
            s.escouade = Escouade::Granted {
                url: "http://127.0.0.1:9/mcp".into(),
                token: "jeton-esc96".into(),
                file: None,
            };
        });
        a.proc().initialize().await.unwrap();
        let end = a.turn(then).await;
        assert!(
            !a.rt.conv.items().iter().any(|i| i["kind"] == "permission"),
            "{from}: nothing asked yet ({end:?})"
        );
        set_mode(&mut a, "default").await;
        a.until("the notice of its relaunch", |a| noticed(a, "relancé"))
            .await;
        a.send(then);
        let asked = waiting_permission(&mut a).await;
        answer(&mut a, &asked, "allow");
        until_end(&mut a).await;
        let argv = launches(&a);
        assert_eq!(argv.len(), 2, "{from}: {argv:?}");
        assert!(
            argv[0].as_array().unwrap().iter().any(|x| x == option),
            "{from}: {argv:?}"
        );
        assert_eq!(argv[1], json!(PLAIN), "{from}");
        let loaded = sent(&a, "session/load");
        assert_eq!(loaded.len(), 1, "{from}");
        assert_eq!(
            loaded[0]["sessionId"].as_str(),
            a.rt.meta.session_id.as_deref(),
            "{from}"
        );
        assert!(
            loaded[0]["mcpServers"].to_string().contains("127.0.0.1:9"),
            "{from}: Escouade's server given again: {}",
            loaded[0]
        );
        assert!(a.exit.is_none(), "{from}: {:?}", a.exit);
        a.stop().await;
    }
    rt.shutdown();
}

/// A mode that allows less never waits (ESC-96): a long turn of Grok in Bypass is stopped at once, ended interrupted,
/// and Grok started again without `--always-approve`; one that allows more waits for the end of the turn under way.
#[tokio::test(flavor = "multi_thread")]
async fn less_never_waits_for_a_long_turn_and_more_waits_for_its_end() {
    let (rt, engine) = grok("esc96-grok-now");
    let dir = bench_dir("esc96-grok-now");
    let (_, env) = account_env(engine, &dir);
    let mut a = grok_agent(engine, &dir, &env, "bypassPermissions", None, |s| {
        s.bypass = true
    });
    a.proc().initialize().await.unwrap();
    a.send("longtemps");
    a.until("its long turn begun", |a| {
        a.rt.conv.items().iter().any(|i| {
            i["kind"] == "text" && i["text"].as_str().is_some_and(|t| t.contains("longtemps"))
        })
    })
    .await;
    let n = a.ends.len();
    set_mode(&mut a, "default").await;
    a.until("the end of its turn", |a| a.ends.len() > n).await;
    assert!(matches!(a.ends[n], TurnEnd::Interrupted), "{:?}", a.ends[n]);
    a.until("the notice of its relaunch", |a| {
        noticed(a, "tour en cours est arrêté") || noticed(a, "turn under way is stopped")
    })
    .await;
    a.send("commande");
    let asked = waiting_permission(&mut a).await;
    answer(&mut a, &asked, "allow");
    until_end(&mut a).await;
    assert_eq!(launches(&a)[1], json!(PLAIN));

    // More, while a card waits: put off to the end of the turn, then Bypass asks nothing.
    a.send("commande");
    let asked = waiting_permission(&mut a).await;
    set_mode(&mut a, "bypassPermissions").await;
    assert_eq!(
        launches(&a).len(),
        2,
        "nothing started again within the turn"
    );
    a.until("the notice of a relaunch put off", |a| {
        noticed(a, "à la fin de son tour") || noticed(a, "at the end of its turn")
    })
    .await;
    answer(&mut a, &asked, "allow");
    until_end(&mut a).await;
    let end = a.turn("commande").await;
    assert!(finished(&end, "Les tests passent."), "{end:?}");
    let argv = launches(&a);
    assert_eq!(argv.len(), 3, "{argv:?}");
    assert_eq!(
        argv[2],
        json!(["--no-auto-update", "agent", "--always-approve", "stdio"])
    );
    assert_eq!(
        a.rt.conv
            .items()
            .iter()
            .filter(|i| i["kind"] == "permission")
            .count(),
        2,
        "the last command unasked"
    );
    a.stop().await;
    rt.shutdown();
}

/// A relaunch that fails stops the agent, said (ESC-96): it never goes on with the rights of its former mode.
#[tokio::test(flavor = "multi_thread")]
async fn a_relaunch_that_fails_stops_the_agent_and_says_it() {
    let (rt, engine) = grok("esc96-grok-fails");
    let dir = bench_dir("esc96-grok-fails");
    let (_, env) = account_env(engine, &dir);
    // Its launcher, of its own, taken away once it runs: the next one cannot start.
    let mjs = fixtures().join("fake-grok.mjs");
    let launcher = if cfg!(windows) {
        let f = dir.join("grok-esc96.cmd");
        std::fs::write(
            &f,
            format!("@echo off\r\nnode \"{}\" %*\r\n", mjs.display()),
        )
        .unwrap();
        f
    } else {
        let f = dir.join("grok-esc96");
        std::fs::write(
            &f,
            format!("#!/bin/sh\nexec node \"{}\" \"$@\"\n", mjs.display()),
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        f
    };
    let meta = AgentMeta {
        id: crate::model::new_id(),
        engine: engine.id(),
        cwd: dir.to_string_lossy().to_string(),
        model: "grok-4.7".into(),
        mode: "bypassPermissions".into(),
        ..Default::default()
    };
    let log = dir.join("fake-grok.jsonl");
    let _ = std::fs::remove_file(&log);
    let mut env = env.to_vec();
    env.push(("FAKE_GROK_LOG".into(), log.to_string_lossy().into_owned()));
    let mut a = Driven::spawn_on(
        engine,
        &dir,
        meta,
        Program::Native(launcher.clone()),
        env,
        log,
        |s| {
            s.bypass = true;
        },
    );
    a.proc().initialize().await.unwrap();
    let end = a.turn("commande").await;
    assert!(finished(&end, "Les tests passent."), "{end:?}");
    std::fs::remove_file(&launcher).unwrap();
    set_mode(&mut a, "default").await;
    a.until("the agent's end", |a| a.exit.is_some()).await;
    let said = a.exit.clone().unwrap();
    // Under Windows its `.cmd` goes by `cmd /c`, which starts and says the launcher is gone; elsewhere the core cannot
    // start it, and says so.
    let told = if cfg!(windows) {
        said.contains("grok-esc96.cmd")
    } else {
        said.contains("n’a pas pu être relancé") || said.contains("could not start again")
    };
    assert!(told, "{said}");
    assert_eq!(launches(&a).len(), 1);
    rt.shutdown();
}

/// « Demander » to Plan and back changes no option at its launch (ESC-96): its session's mode alone, nothing started
/// again.
#[tokio::test(flavor = "multi_thread")]
async fn ask_to_plan_starts_nothing_again() {
    let (rt, engine) = grok("esc96-grok-plan");
    let dir = bench_dir("esc96-grok-plan");
    let (_, env) = account_env(engine, &dir);
    let mut a = grok_agent(engine, &dir, &env, "default", None, |_| {});
    a.proc().initialize().await.unwrap();
    a.turn("bonjour").await;
    set_mode(&mut a, "plan").await;
    let end = a.turn("mode").await;
    assert!(finished(&end, "plan"), "{end:?}");
    set_mode(&mut a, "default").await;
    let end = a.turn("mode").await;
    assert!(finished(&end, "default"), "{end:?}");
    assert_eq!(launches(&a), [json!(PLAIN)]);
    assert!(sent(&a, "session/load").is_empty());
    let modes: Vec<Value> = sent(&a, "session/set_mode")
        .into_iter()
        .map(|p| p["modeId"].clone())
        .collect();
    assert!(modes.contains(&json!("plan")), "{modes:?}");
    assert!(!noticed(&mut a, "relancé") && !noticed(&mut a, "started again"));
    a.stop().await;
    rt.shutdown();
}
