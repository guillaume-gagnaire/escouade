//! A user of Cursor goes to Grok Build without losing anything (GB-6, docs/GROK-BUILD.md §4): each Cursor account is
//! signed in again in Grok Build as a new account of its own (its `GROK_HOME`), nothing of Cursor's copied nor taken
//! away; an agent of Cursor (the fake `agent`) goes to Grok Build (the fake `grok`) by the handover that exists, one
//! at a time, its instructions given again; the others stay on Cursor, the project's harness with them.

use crate::accounts::ShareMode;
use crate::core::AgentOptions;
use crate::core_tests::{harness, Harness};
use crate::model::*;
use crate::plugins::builtin;
use serde_json::Value;
use std::path::{Path, PathBuf};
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

/// `grok login` of the fake, in `home`: the sign-in it keeps there, as the common sign-in page makes it.
fn sign_in(home: &Path) {
    let out = std::process::Command::new("node")
        .arg(fixtures().join("fake-grok.mjs"))
        .args(["login", "--device-auth"])
        .env("GROK_HOME", home)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
}

fn jsonl(file: &Path) -> Vec<Value> {
    std::fs::read_to_string(file)
        .unwrap_or_default()
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

fn turns(h: &Harness, id: &str) -> Vec<Value> {
    h.items(id)
        .into_iter()
        .filter(|i| i["kind"] == "turn")
        .collect()
}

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

/// An agent of Cursor on `account`, with its own instructions.
async fn cursor_agent(h: &Harness, project: &str, account: &str, instructions: &str) -> String {
    h.core
        .create_agent_with(
            project,
            AgentOptions {
                engine: Some(EngineId::CURSOR),
                account: Some(account.into()),
                model: Some("default".into()),
                mode: Some("default".into()),
                append_prompt: Some(instructions.into()),
                ..Default::default()
            },
        )
        .await
        .unwrap()
        .meta
        .id
}

async fn first_turn(h: &Harness, id: &str, text: &str) {
    if let Err(e) = h.core.send_message(id, text.into(), vec![]).await {
        panic!("{e:#}: {:#}", Value::Array(h.items(id)));
    }
    wait_conv(h, id, "its first turn on Cursor", |h| {
        turns(h, id).len() == 1 && !h.agent(id).status.is_active()
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_cursor_user_connects_each_account_in_grok_build_and_moves_one_agent_by_the_handover() {
    let h = harness("gb6-cursor-to-grok");
    let cursor_log = h.dir.join("fake-cursor.jsonl");
    let grok_log = h.dir.join("fake-grok.jsonl");
    std::env::set_var("FAKE_CURSOR_LOG", &cursor_log);
    std::env::set_var("FAKE_GROK_LOG", &grok_log);
    let (p, _) = h.project(false).await;
    let project_engine = h.core.project(&p.id).unwrap().engine();

    // Cursor's account of its own, by its key (ESC-43).
    let cursor = h
        .core
        .create_account(EngineId::CURSOR, "Travail", &[], ShareMode::Link)
        .unwrap();
    h.set_settings(|s| {
        let a = s.accounts.iter_mut().find(|a| a.id == cursor.id).unwrap();
        a.claude_path = crate::engine::fake_cursor();
    });
    let cursor_key = "cle-essai-cursor-00000026";
    h.core
        .set_account_key(&cursor.id, cursor_key)
        .await
        .unwrap();
    let cursor_before = h.core.settings.read().accounts.clone();
    let cursor_dir = PathBuf::from(&cursor.config_dir);
    let cursor_files = |dir: &Path| -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(dir)
            .map(|d| {
                d.flatten()
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        v.sort();
        v
    };
    let files_before = cursor_files(&cursor_dir);

    // Two agents on it, each with its turn.
    let a = cursor_agent(&h, &p.id, &cursor.id, "Les consignes de A : ESC-26-A.").await;
    let b = cursor_agent(&h, &p.id, &cursor.id, "Les consignes de B : ESC-26-B.").await;
    first_turn(&h, &a, "Ajoute le passage à Grok Build").await;
    first_turn(&h, &b, "bonjour").await;
    let b_before = h.agent(&b);

    // « Passer à Grok Build »: its plugin installed, as the gesture of installation does it.
    h.core.install_seed_plugin(builtin::GROK).unwrap();
    h.core.sync_harnesses();
    assert!(crate::engine::written(grok()));

    // « Connecter dans Grok Build » of the account « Travail »: a new account of Grok Build, named after it (names are
    // unique across harnesses: the window offers « Travail (Grok) », grokNameOf), its own GROK_HOME, nothing shared;
    // signed in there by the common page; no key given.
    assert!(h
        .core
        .create_account(grok(), &cursor.name, &[], ShareMode::Link)
        .is_err());
    let made = h
        .core
        .create_account(grok(), "Travail (Grok)", &[], ShareMode::Link)
        .unwrap();
    assert_eq!(
        (made.engine, made.name.as_str()),
        (grok(), "Travail (Grok)")
    );
    assert_ne!(made.id, cursor.id);
    assert!(!made.api_key, "a key of Cursor is never given to Grok");
    let home = PathBuf::from(&made.config_dir);
    assert!(!made.config_dir.is_empty() && home != cursor_dir);
    assert!(
        !home.starts_with(&cursor_dir) && !cursor_dir.starts_with(&home),
        "{home:?} / {cursor_dir:?}"
    );
    let copied = cursor_files(&home);
    assert!(
        copied.iter().all(|f| !files_before.contains(f)) || files_before.is_empty(),
        "nothing of Cursor's folder copied: {copied:?}"
    );
    assert_eq!(crate::accounts::account_key(&made), None);
    h.set_settings(|s| {
        let g = s.accounts.iter_mut().find(|g| g.id == made.id).unwrap();
        g.claude_path = fake_grok();
    });
    sign_in(&home);

    // Nothing of Cursor's taken away: its accounts, its key, its folder as they were.
    let after = h.core.settings.read().accounts.clone();
    let cursors = |l: &[Account]| -> Vec<Account> {
        l.iter()
            .filter(|a| a.engine == EngineId::CURSOR)
            .cloned()
            .collect()
    };
    assert_eq!(
        serde_json::to_value(cursors(&after)).unwrap(),
        serde_json::to_value(cursors(&cursor_before)).unwrap()
    );
    let kept = after.iter().find(|x| x.id == cursor.id).unwrap();
    assert_eq!(
        crate::accounts::account_key(kept).as_deref(),
        Some(cursor_key)
    );
    assert_eq!(cursor_files(&cursor_dir), files_before);
    // Its agents stay on Cursor, nothing moved by itself.
    assert_eq!(h.agent(&a).engine, EngineId::CURSOR);
    assert_eq!(h.agent(&b).engine, EngineId::CURSOR);

    // A moves to Grok Build by the handover, on the new account.
    assert!(
        h.core.handover_targets(&a).unwrap().contains(&grok()),
        "{:?}",
        h.core.handover_targets(&a)
    );
    h.core.continue_on_engine(&a, grok()).await.unwrap();
    let m = h.agent(&a);
    assert_eq!((m.engine, m.account.as_str()), (grok(), made.id.as_str()));
    let left = m.handed_from.clone().unwrap();
    assert_eq!(
        (left.engine, left.account.as_str()),
        (EngineId::CURSOR, cursor.id.as_str())
    );
    wait_conv(&h, &a, "Grok's reply to the handover file", |h| {
        turns(h, &a).last().is_some_and(|t| t["engine"] == "grok")
            && !h.agent(&a).status.is_active()
    })
    .await;
    // A new session of Grok, in the account's GROK_HOME, its instructions given again with the handover file.
    let session = h.agent(&a).session_id.unwrap();
    assert!(home
        .join("sessions")
        .join(format!("{session}.json"))
        .is_file());
    let logged = jsonl(&grok_log);
    let launch = logged.iter().find_map(|e| e.get("launch")).unwrap();
    assert_eq!(launch["grokHome"], home.to_string_lossy().as_ref());
    let prompts: Vec<String> = logged
        .iter()
        .filter(|e| e["dir"] == "c2s" && e["msg"]["method"] == "session/prompt")
        .map(|e| e["msg"]["params"]["prompt"].to_string())
        .collect();
    assert!(!prompts.is_empty(), "{logged:?}");
    assert!(
        prompts[0].contains("ESC-26-A"),
        "its instructions: {}",
        prompts[0]
    );
    assert!(
        prompts[0].contains("commencé sur Cursor"),
        "the handover file: {}",
        prompts[0]
    );
    assert!(prompts[0].contains("Ajoute le passage à Grok Build"));
    assert!(!prompts.iter().any(|p| p.contains("ESC-26-B")), "never B's");
    let sep = h
        .items(&a)
        .into_iter()
        .find(|i| i["kind"] == "handover")
        .unwrap();
    assert_eq!(
        (&sep["from"], &sep["to"]),
        (&"cursor".into(), &"grok".into())
    );

    // B and the project stay on Cursor, as they were.
    let b_after = h.agent(&b);
    assert_eq!(
        (b_after.engine, &b_after.account, &b_after.session_id),
        (EngineId::CURSOR, &b_before.account, &b_before.session_id)
    );
    assert_eq!(b_after.handed_from, None);
    assert_eq!(h.core.project(&p.id).unwrap().engine(), project_engine);
    // B goes on talking on Cursor.
    h.core
        .send_message(&b, "encore".into(), vec![])
        .await
        .unwrap();
    wait_conv(&h, &b, "B's second turn on Cursor", |h| {
        turns(h, &b).len() == 2 && !h.agent(&b).status.is_active()
    })
    .await;
    assert_eq!(turns(&h, &b).last().unwrap()["engine"], "cursor");
    h.core.stop_for_good();
}
