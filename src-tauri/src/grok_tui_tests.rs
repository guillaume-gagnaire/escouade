//! Integration tests of « Vue Grok Build » and of Grok Build's accounts (GB-4, docs/GROK-BUILD.md §3.3, §3.4, §3.6): the fake
//! `grok` (tests/fixtures/fake-grok.mjs, its interface fake-grok-tui.mjs) plays Grok Build in a real terminal and posts its
//! HTTP hooks to Escouade, which tell the core the agent's turns; its `grok agent stdio` takes the session back in
//! Escouade's view, from the same `GROK_HOME`. The plugin `dev.escouade.grok` is installed from the seed, as an account's
//! gesture installs it; its module is the one `sh scripts/plugins-wasm.sh grok` built.

use crate::core::AgentOptions;
use crate::core_tests::{harness, plain_text, Harness};
use crate::model::*;
use crate::plugins::builtin;
use crate::pty::TermInfo;
use parking_lot::Mutex;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn grok() -> EngineId {
    EngineId::new(crate::engine::grok::ID)
}

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("tests")
        .join("fixtures")
}

/// The fake `grok`: its `.cmd` under Windows, its shell script elsewhere.
fn fake_grok() -> String {
    let name = if cfg!(windows) {
        "fake-grok.cmd"
    } else {
        "fake-grok"
    };
    fixtures().join(name).to_string_lossy().into_owned()
}

/// `grok login --device-auth` of the fake, in `home`: the sign-in it keeps there.
fn sign_in(home: &Path) {
    let out = std::process::Command::new("node")
        .arg(fixtures().join("fake-grok.mjs"))
        .args(["login", "--device-auth"])
        .env("GROK_HOME", home)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
}

/// The plugin Grok Build installed as a gesture installs it, its harness in the registry.
fn plug_grok(h: &Harness) {
    h.core.install_seed_plugin(builtin::GROK).unwrap();
    h.core.sync_harnesses();
    assert!(
        crate::engine::written(grok()),
        "the harness of {}",
        builtin::GROK
    );
}

/// An account of Grok Build with a folder of its own, on the fake `grok`.
fn grok_account(h: &Harness, id: &str, api_key: bool) -> (Account, PathBuf) {
    let dir = h.dir.join(id);
    std::fs::create_dir_all(&dir).unwrap();
    let a = Account {
        id: id.into(),
        name: id.into(),
        engine: grok(),
        config_dir: dir.to_string_lossy().into_owned(),
        claude_path: fake_grok(),
        api_key,
        active: true,
        ..Default::default()
    };
    h.set_settings(|s| s.accounts.push(a.clone()));
    (a, dir)
}

/// An agent of Grok Build in a project, on `account`, in « Demander ».
async fn grok_agent(h: &Harness, account: &str) -> (String, PathBuf) {
    let (p, repo) = h.project(false).await;
    (agent_in(h, &p.id, account).await, repo)
}

/// An agent of Grok Build in the project `project`, on `account`, in « Demander ».
async fn agent_in(h: &Harness, project: &str, account: &str) -> String {
    h.core
        .create_agent_with(
            project,
            AgentOptions {
                engine: Some(grok()),
                account: Some(account.into()),
                model: Some("grok-4.7".into()),
                mode: Some("default".into()),
                ..Default::default()
            },
        )
        .await
        .unwrap()
        .meta
        .id
}

async fn wait_screen(h: &Harness, info: &TermInfo, screen: &Mutex<String>, what: &str) {
    let start = Instant::now();
    let mut answered = false;
    while !plain_text(&screen.lock()).contains(what) {
        // As xterm.js does: the pseudo-console (Windows) asks where the cursor is first.
        if !answered && screen.lock().contains("\x1b[6n") {
            h.core.pty.write(&info.id, b"\x1b[1;1R").unwrap();
            answered = true;
        }
        assert!(
            start.elapsed() < Duration::from_secs(60),
            "{what} not in {:?}",
            screen.lock()
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// The interface of the agent opened as the window does, and what its terminal shows, once it shows `first`.
async fn open_grok(h: &Harness, id: &str, first: &str) -> (TermInfo, Arc<Mutex<String>>) {
    let screen = Arc::new(Mutex::new(String::new()));
    let sink = screen.clone();
    let info = h
        .core
        .open_agent_terminal(id, (100, 30), false, move |b| {
            sink.lock().push_str(&String::from_utf8_lossy(&b))
        })
        .await
        .unwrap();
    wait_screen(h, &info, &screen, first).await;
    (info, screen)
}

fn jsonl(file: &Path) -> Vec<Value> {
    std::fs::read_to_string(file)
        .unwrap_or_default()
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

fn items_of(h: &Harness, id: &str, kind: &str) -> Vec<Value> {
    h.items(id)
        .into_iter()
        .filter(|i| i["kind"] == kind)
        .collect()
}

fn users(h: &Harness, id: &str) -> Vec<String> {
    items_of(h, id, "user")
        .iter()
        .map(|u| u["text"].as_str().unwrap().to_string())
        .collect()
}

/// `Harness::wait`, the conversation and the agent told when it times out.
async fn wait_conv(h: &Harness, id: &str, what: &str, pred: impl Fn(&Harness) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(60);
    while Instant::now() < deadline {
        if pred(h) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!(
        "no {what}: {:?} {:#}",
        h.agent(id).status,
        Value::Array(h.items(id))
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn grok_s_view_resumes_the_agents_session_in_its_grok_home_follows_it_by_its_http_hooks_and_hands_it_back(
) {
    let h = harness("tui-grok-view");
    plug_grok(&h);
    let (_, home) = grok_account(&h, "grok-pro", false);
    sign_in(&home);
    let (id, repo) = grok_agent(&h, "grok-pro").await;
    let turns = |h: &Harness| items_of(h, &id, "turn").len();
    assert!(crate::engine::by_id(grok()).caps().terminal_view);

    // A first turn in Escouade's view, by `grok agent stdio`.
    h.core
        .send_message(&id, "Premier".into(), Vec::new())
        .await
        .unwrap();
    wait_conv(&h, &id, "the process's first turn", |h| {
        h.agent(&id).status == AgentStatus::Done && turns(h) == 1
    })
    .await;
    let session = h.agent(&id).session_id.unwrap();
    assert!(home
        .join("sessions")
        .join(format!("{session}.json"))
        .is_file());

    // Into Grok Build's view: its interface resumes the same session, in the agent's GROK_HOME (its account's folder),
    // with its hooks there, HTTP hooks to Escouade, never in the project, never with `--trust`.
    h.core.set_agent_view(&id, true).await.unwrap();
    let (info, screen) = open_grok(&h, &id, &format!("fake-grok-tui {session}")).await;
    let launch = jsonl(&home.join("fake-tui-launches.jsonl")).pop().unwrap();
    let argv: Vec<String> = serde_json::from_value(launch["argv"].clone()).unwrap();
    let flag = |k: &str| argv.windows(2).find(|w| w[0] == k).map(|w| w[1].clone());
    assert_eq!(
        flag("--resume").as_deref(),
        Some(session.as_str()),
        "{argv:?}"
    );
    assert!(argv.iter().any(|a| a == "--no-auto-update"), "{argv:?}");
    assert!(!argv.iter().any(|a| a.starts_with("--trust")), "{argv:?}");
    assert_eq!(flag("-m").as_deref(), Some("grok-4.7"));
    assert_eq!(launch["grokHome"], home.to_string_lossy().as_ref());
    assert_eq!(launch["env"]["GROK_DISABLE_AUTOUPDATER"], "1");
    assert_eq!(launch["env"]["GROK_CLAUDE_HOOKS_ENABLED"], "0");
    let url = launch["env"][crate::tui::URL_VAR]
        .as_str()
        .expect("ESCOUADE_HOOK_URL")
        .to_string();
    assert!(launch["tokenGiven"] == true);
    let hooks_file = home.join("hooks").join("escouade.json");
    let hooks = &launch["hooks"][hooks_file.to_string_lossy().as_ref()]["hooks"];
    for event in [
        "UserPromptSubmit",
        "PreToolUse",
        "PostToolUse",
        "Notification",
        "Stop",
        "SessionEnd",
    ] {
        let hook = &hooks[event][0]["hooks"][0];
        assert_eq!(hook["type"], "http", "{event}: {hooks:#}");
        assert_eq!(hook["url"], format!("{url}?event={event}"));
        let auth = hook["headers"]["Authorization"].as_str().unwrap();
        assert_eq!(
            auth,
            format!("Bearer ${{{}}}", crate::tui::TOKEN_VAR),
            "the variable, never the token"
        );
    }
    assert!(!repo.join(".grok").exists(), "never in the project");

    // A message: the card says it works, then that it is done; the conversation is its hooks'.
    h.core
        .send_message(&id, "Bonjour la vue".into(), Vec::new())
        .await
        .unwrap();
    wait_conv(&h, &id, "the interface's turn", |h| {
        h.agent(&id).status == AgentStatus::Done && turns(h) == 2
    })
    .await;
    assert_eq!(users(&h, &id), ["Premier", "Bonjour la vue"]);
    assert!(items_of(&h, &id, "text")
        .iter()
        .any(|t| t["text"] == "Fini : Bonjour la vue"));
    let posted = jsonl(&home.join("fake-tui-hooks.jsonl"));
    assert!(
        posted
            .iter()
            .any(|p| p["event"] == "UserPromptSubmit" && p["status"] == 200),
        "its hooks reached Escouade with its token: {posted:?}"
    );

    // A command: shown under Claude Code's name, done.
    h.core
        .send_message(&id, "commande".into(), Vec::new())
        .await
        .unwrap();
    wait_conv(&h, &id, "its command", |h| {
        turns(h) == 3
            && items_of(h, &id, "tool").iter().any(|t| {
                t["name"] == "Bash" && t["input"]["command"] == "cargo test" && t["status"] == "ok"
            })
    })
    .await;

    // A permission in its interface: the card waits, until it is answered there.
    h.core
        .send_message(&id, "permission".into(), Vec::new())
        .await
        .unwrap();
    wait_conv(&h, &id, "waiting", |h| {
        h.agent(&id).status == AgentStatus::Waiting
    })
    .await;
    let shown = Instant::now();
    while !plain_text(&screen.lock()).contains("Allow Bash") {
        assert!(shown.elapsed() < Duration::from_secs(30), "no permission");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    h.core.pty.write(&info.id, b"\r").unwrap();
    wait_conv(&h, &id, "the permission's turn", |h| {
        h.agent(&id).status == AgentStatus::Done && turns(h) == 4
    })
    .await;

    // Back to Escouade's view: its hooks taken away from its GROK_HOME, the same session resumed by `grok agent stdio`.
    h.core.set_agent_view(&id, false).await.unwrap();
    let gone = Instant::now();
    while hooks_file.exists() {
        assert!(gone.elapsed() < Duration::from_secs(30), "its hooks stay");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    h.core
        .send_message(&id, "Et maintenant ?".into(), Vec::new())
        .await
        .unwrap();
    wait_conv(&h, &id, "the process's turn", |h| {
        h.agent(&id).status == AgentStatus::Done && turns(h) == 5
    })
    .await;
    assert_eq!(h.agent(&id).session_id.as_deref(), Some(session.as_str()));
    assert_eq!(
        users(&h, &id),
        [
            "Premier",
            "Bonjour la vue",
            "commande",
            "permission",
            "Et maintenant ?"
        ]
    );
    h.core.stop_for_good();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_agent_in_grok_s_view_starts_a_session_under_the_id_escouade_gives_it() {
    let h = harness("tui-grok-new");
    plug_grok(&h);
    let (_, home) = grok_account(&h, "grok-neuf", false);
    sign_in(&home);
    h.core.settings.write().terminal_view = true;
    let (id, _repo) = grok_agent(&h, "grok-neuf").await;
    assert!(h.agent(&id).terminal);
    open_grok(&h, &id, "fake-grok-tui").await;
    let launch = jsonl(&home.join("fake-tui-launches.jsonl")).pop().unwrap();
    let argv: Vec<String> = serde_json::from_value(launch["argv"].clone()).unwrap();
    let named = argv
        .windows(2)
        .find(|w| w[0] == "--session-id")
        .map(|w| w[1].clone())
        .expect("a session named by Escouade");
    assert!(!argv.iter().any(|a| a == "--resume"), "{argv:?}");
    h.core
        .send_message(&id, "Salut".into(), Vec::new())
        .await
        .unwrap();
    wait_conv(&h, &id, "its turn", |h| {
        h.agent(&id).status == AgentStatus::Done && !items_of(h, &id, "turn").is_empty()
    })
    .await;
    assert_eq!(h.agent(&id).session_id.as_deref(), Some(named.as_str()));
    assert_eq!(users(&h, &id), ["Salut"]);
    h.core.stop_for_good();
}

/// « Se connecter… » of `account` as the window runs it, until its `grok login` has signed it in for the `n`th time.
async fn log_in(h: &Harness, account: &str, home: &Path, n: usize) -> Value {
    let out = Arc::new(Mutex::new(String::new()));
    let sink = out.clone();
    let info = h
        .core
        .claude_login(account, (120, 30), move |b| {
            sink.lock().push_str(&String::from_utf8_lossy(&b))
        })
        .unwrap();
    assert_eq!(info.shell, "grok");
    let logins = home.join("fake-logins.jsonl");
    let start = Instant::now();
    let mut answered = false;
    while jsonl(&logins).len() < n {
        if !answered && out.lock().contains("\x1b[6n") {
            h.core.pty.write(&info.id, b"\x1b[1;1R").unwrap();
            answered = true;
        }
        assert!(
            start.elapsed() < Duration::from_secs(60),
            "no sign-in: {:?}",
            out.lock()
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    jsonl(&logins).pop().unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn grok_s_accounts_sign_in_by_grok_login_in_their_folder_or_go_by_their_xai_key() {
    let h = harness("grok-accounts");
    plug_grok(&h);
    let engine = crate::engine::by_id(grok());
    // Its usage: a gauge of the month read by `grok usage --json` (GB-9), no link to grok.com.
    assert_eq!(engine.caps().usage_page, None);
    assert_eq!(
        engine.caps().quota,
        crate::engine::registry::QuotaKind::Credits
    );

    // An account by its folder: « Se connecter… » runs `grok login` there (its browser), on a server
    // `grok login --device-auth` (a code typed elsewhere); the sign-in is looked for, never read.
    let (perso, home) = grok_account(&h, "grok-perso", false);
    assert!(
        !h.core
            .claude_account_status("grok-perso")
            .await
            .unwrap()
            .connected
    );
    let login = log_in(&h, "grok-perso", &home, 1).await;
    assert_eq!(login["argv"], serde_json::json!(["login"]));
    assert_eq!(login["grokHome"], home.to_string_lossy().as_ref());
    let status = h.core.claude_account_status("grok-perso").await.unwrap();
    assert!(status.connected && status.email.is_none(), "{status:?}");
    assert_eq!(status.dir, home.to_string_lossy());
    h.core.mark_server();
    let login = log_in(&h, "grok-perso", &home, 2).await;
    assert_eq!(login["argv"], serde_json::json!(["login", "--device-auth"]));

    // Its models: `grok models` in its folder, when no session told them yet.
    let program = crate::accounts::program(&perso, &h.core.settings.read()).unwrap();
    let env = crate::accounts::launch_env(&perso);
    let models = engine
        .list_models(program, env, &std::env::temp_dir())
        .await
        .unwrap()
        .expect("grok models");
    let ids: Vec<&str> = models.iter().map(|m| m.id.as_str()).collect();
    // As 2.0.13 lists them for a Free account (GB-7): Grok 4.7 alone, marked as the default.
    assert_eq!(ids, ["grok-4.7"]);
    assert!(models[0].default);

    // An account by its key: no key, its agent is refused saying where to give it; a key that is no xAI key is
    // refused; an `xai-` one is kept in the keychain and given by XAI_API_KEY, never on its command line.
    let (_, cle) = grok_account(&h, "grok-cle", true);
    assert!(
        !h.core
            .claude_account_status("grok-cle")
            .await
            .unwrap()
            .connected
    );
    h.core.settings.write().terminal_view = false;
    let (p, _) = h.project(false).await;
    let lost = agent_in(&h, &p.id, "grok-cle").await;
    let said = match h.core.send_message(&lost, "bonjour".into(), vec![]).await {
        Err(e) => format!("{e:#}"),
        Ok(_) => {
            wait_conv(&h, &lost, "the refusal", |h| {
                h.items(&lost)
                    .iter()
                    .any(|i| i.to_string().contains("n’a pas de clé d’API xAI"))
            })
            .await;
            "n’a pas de clé d’API xAI".to_string()
        }
    };
    assert!(said.contains("n’a pas de clé d’API xAI"), "{said}");
    let bad = h
        .core
        .set_account_key("grok-cle", "sk-ant-0123456789abcdefWXYZ")
        .await
        .unwrap_err()
        .to_string();
    assert_eq!(
        bad,
        crate::engine::grok::key_malformed_in(crate::i18n::Lang::Fr)
    );
    let key = "xai-0123456789abcdefWXYZ";
    let status = h.core.set_account_key("grok-cle", key).await.unwrap();
    assert!(status.connected);
    assert_eq!(status.email.as_deref(), Some("clé …WXYZ"));
    let keychain = crate::integrations::secrets::memory_of(&h.core.data);
    assert!(keychain.entry("grok:grok-cle").is_some_and(|k| k == key));
    let saved = std::fs::read_to_string(h.core.data.settings_file()).unwrap_or_default();
    assert!(!saved.contains(key));

    // Its interface: in its own GROK_HOME, with its key and no sign-in of its own.
    h.core.settings.write().terminal_view = true;
    let id = agent_in(&h, &p.id, "grok-cle").await;
    open_grok(&h, &id, "fake-grok-tui").await;
    let launch = jsonl(&cle.join("fake-tui-launches.jsonl")).pop().unwrap();
    assert_eq!(launch["grokHome"], cle.to_string_lossy().as_ref());
    assert_eq!(launch["keyGiven"], true);
    assert!(!launch["argv"].to_string().contains(key), "{launch}");
    assert!(!cle.join("auth.json").exists());
    // The folder's account's interface gets no key: its own sign-in.
    let folder = agent_in(&h, &p.id, "grok-perso").await;
    open_grok(&h, &folder, "fake-grok-tui").await;
    let launch = jsonl(&home.join("fake-tui-launches.jsonl")).pop().unwrap();
    assert_eq!(launch["keyGiven"], false);
    assert_eq!(launch["grokHome"], home.to_string_lossy().as_ref());
    h.core.stop_for_good();
}

/// Grok Build is offered only while its plugin is installed and on (ESC-391, ESC-832), its program found by its account.
/// Turned off from elsewhere than the window (the remote API: no `sync_harnesses` after), its harness still
/// in the registry is neither plugged nor usable, and the menus say its plugin is off; synced, it is found nowhere.
#[tokio::test(flavor = "multi_thread")]
async fn grok_build_is_not_offered_once_its_plugin_is_off() {
    let h = harness("esc832-grok-off");
    plug_grok(&h);
    grok_account(&h, "travail", true);
    assert!(
        h.core.engines_usable().contains(&grok()),
        "{:?}",
        h.core.engines_usable()
    );
    assert!(h.core.engine_plugged(grok()));
    // Off, as the switch of the remote API turns it: the registry not synced yet.
    h.core
        .plugins
        .choose(builtin::GROK, |c| c.enabled = false)
        .unwrap();
    h.core.plugin_changed(builtin::GROK);
    assert!(crate::engine::written(grok()), "still in the registry");
    assert!(
        h.core.engines_found().contains(&grok()),
        "its program found"
    );
    assert!(!h.core.engine_plugged(grok()));
    assert!(!h.core.engines_usable().contains(&grok()));
    assert!(h.core.engines_unplugged().contains(&grok()));
    // Synced: out of the registry, offered nowhere.
    h.core.sync_harnesses();
    assert!(!h.core.engines_found().contains(&grok()));
    assert!(!h.core.engine_plugged(grok()));
    // On again, offered. (Uninstalled, its plugin is not there and `engine_plugged` says no the same way; the module of the
    // workspace the tests load cannot be removed, only turned off.)
    h.core
        .plugins
        .choose(builtin::GROK, |c| c.enabled = true)
        .unwrap();
    h.core.plugin_changed(builtin::GROK);
    h.core.sync_harnesses();
    assert!(h.core.engine_plugged(grok()));
    assert!(h.core.engines_usable().contains(&grok()));
}
