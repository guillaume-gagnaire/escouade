//! The plugin Grok Build (`dev.escouade.grok`, GB-3, docs/GROK-BUILD.md §3): an agent of Grok from end to end on the fake
//! `grok` (`tests/fixtures/fake-grok.mjs`), as its manifest describes it and its own module serves it (the client of
//! `escouade-acp`, its texts by `grok -p`): its launch in its account's `GROK_HOME` with `--no-auto-update` and the
//! compatibility with Claude Code and Cursor turned off, accepted by the core's checks with Escouade's token nowhere on
//! its command line; its sign-in (`authenticate`); Escouade's MCP server in `session/new`; its instructions; its four
//! modes, its model and its effort; a permission; a plan; its session taken back by `session/load`; and a text it writes.
//! The module is the one `sh scripts/plugins-wasm.sh grok` built.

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
        model: "grok-build".into(),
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
    // Its launch, accepted by the core's checks: `agent stdio --no-auto-update`, in the account's GROK_HOME, the
    // compatibility with Claude Code and Cursor off, no update of its own; the token on no command line.
    let logged = a.logged();
    let launch = logged.iter().find_map(|e| e.get("launch")).unwrap().clone();
    assert_eq!(
        launch["argv"],
        json!(["agent", "stdio", "--no-auto-update"])
    );
    assert_eq!(launch["grokHome"], json!(home));
    assert_eq!(
        launch["env"],
        json!({
            "GROK_DISABLE_AUTOUPDATER": "1",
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
    // Its model and its effort by the options of its session.
    let options = sent(&a, "session/set_config_option");
    assert!(
        options
            .iter()
            .any(|o| o["configId"] == "reasoning_effort" && o["value"] == "high"),
        "{options:?}"
    );
    let end = a.turn("effort").await;
    assert!(finished(&end, "effort : high"), "{end:?}");
    a.proc().set_effort("low").await.unwrap();
    let end = a.turn("effort").await;
    assert!(finished(&end, "effort : low"), "{end:?}");

    // Its four modes, each on one of Grok's: default → ask, plan, acceptEdits, bypassPermissions → always-approve.
    for (mode, its) in [
        ("plan", "plan"),
        ("acceptEdits", "acceptEdits"),
        ("bypassPermissions", "always-approve"),
        ("default", "ask"),
    ] {
        a.proc().set_mode(mode).await.unwrap();
        let end = a.turn("mode").await;
        assert!(finished(&end, &format!("Mode : {its}")), "{mode}: {end:?}");
    }

    // A permission, asked in « Demander », answered.
    a.send("commande");
    a.until("its permission", |d| {
        d.rt.conv
            .items()
            .iter()
            .any(|i| i["kind"] == "permission" && i["decision"].is_null())
    })
    .await;
    let rid =
        a.rt.conv
            .items()
            .into_iter()
            .find(|i| i["kind"] == "permission" && i["decision"].is_null())
            .and_then(|i| i["id"].as_str().map(str::to_string))
            .unwrap();
    let n = a.ends.len();
    let mut fx = crate::agent::Effects::default();
    a.rt.answer_permission_by(&rid, "allow", None, None, &mut fx)
        .unwrap();
    a.until("the end of its turn", |d| d.ends.len() > n).await;
    assert!(
        finished(&a.ends[n], "Les tests passent."),
        "{:?}",
        a.ends[n]
    );
    let answered = a.logged().into_iter().find(|e| {
        e["dir"] == "c2s"
            && e["msg"]["method"].is_null()
            && e["msg"]["result"]["outcome"]["optionId"] == "allow"
    });
    assert!(answered.is_some(), "its permission allowed once");

    // A plan: its tasks in the agent's « Plan » banner.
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
        json!(["agent", "stdio", "--no-auto-update"])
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
