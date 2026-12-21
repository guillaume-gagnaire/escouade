//! The warm-ups the core runs (ESC-981), on the fake `claude` (`tests/fixtures/fake-claude.mjs`): its copy launched as the
//! agent is, its session untouched, nothing run, its process killed at its first `result`, the copy's folders alone
//! removed, the cache moved without a turn and its cost counted; a plugin that does not declare it is never asked.

use super::*;
use crate::autowarm::{Plan, Why};
use crate::core_tests::{agent_on, harness, second_account, Harness};
use crate::heat::{CacheHeat, ONE_HOUR};
use crate::model::{now_ms, AgentStatus, EngineId};
use serde_json::json;
use std::path::PathBuf;

const MIN: i64 = 60_000;

struct Ready {
    h: Harness,
    id: String,
    cwd: PathBuf,
    config: PathBuf,
    session: String,
}

/// An agent of the account « Pro » (a folder of its own) after a turn, its cache as a real context would have it: warm
/// for an hour, 50 minutes ago, 120,000 tokens.
async fn ready(name: &str) -> Ready {
    let h = harness(name);
    let (p, _) = h.project(false).await;
    let pro = second_account(&h);
    let a = agent_on(&h, &p, "pro").await;
    h.turn(&a.id, "Bonjour").await;
    let meta = h.agent(&a.id);
    assert_eq!(meta.status, AgentStatus::Done);
    let session = meta.session_id.clone().expect("a session");
    h.core
        .with_agent(&a.id, |rt, _| {
            rt.meta.heat = Some(CacheHeat {
                at: now_ms() - 50 * MIN,
                ttl: Some(ONE_HOUR),
                context: 120_000,
                set_model: rt.meta.model.clone(),
                account: rt.meta.account.clone(),
                saved_today: 1.5,
                day: crate::heat::day_of(now_ms()),
                ..CacheHeat::default()
            });
            Ok(())
        })
        .unwrap();
    Ready {
        cwd: PathBuf::from(&meta.cwd),
        config: PathBuf::from(pro.config_dir),
        id: a.id,
        session,
        h,
    }
}

/// The session files of the account's folder, by name, and their bytes.
fn sessions(config: &std::path::Path) -> Vec<(String, Vec<u8>)> {
    let mut all = Vec::new();
    let projects = config.join("projects");
    for dir in std::fs::read_dir(&projects).into_iter().flatten().flatten() {
        for f in std::fs::read_dir(dir.path())
            .into_iter()
            .flatten()
            .flatten()
        {
            all.push((
                f.file_name().to_string_lossy().into_owned(),
                std::fs::read(f.path()).unwrap(),
            ));
        }
    }
    all.sort();
    all
}

/// Its arguments, without where it starts from nor what a warm-up adds.
fn as_agent(args: &[String]) -> Vec<String> {
    let warm: Vec<String> = WARM_ADDS.iter().map(|s| s.to_string()).collect();
    let mut out = Vec::new();
    let mut skip = false;
    for a in args {
        if skip {
            skip = false;
            continue;
        }
        if a == "--max-turns" {
            skip = true;
            continue;
        }
        if a.starts_with("--resume") || warm.contains(a) {
            continue;
        }
        out.push(a.clone());
    }
    out
}

pub(crate) const WARM_ADDS: [&str; 2] = ["--fork-session", "--no-session-persistence"];

#[tokio::test(flavor = "multi_thread")]
async fn a_warm_up_is_a_copy_of_the_agent_that_reads_its_session_and_moves_its_cache() {
    let r = ready("autowarm-copy").await;
    let h = &r.h;
    let before = h.agent(&r.id);
    let turns = |h: &Harness| {
        h.items(&r.id)
            .iter()
            .filter(|i| i["kind"] == "turn")
            .count()
    };
    let turns_before = turns(h);
    let kept = sessions(&r.config);
    // Folders of the account that are not the copy's: the agent's own, another session's.
    for d in ["file-history", "session-env"] {
        for s in [r.session.as_str(), "another-session"] {
            std::fs::create_dir_all(r.config.join(d).join(s)).unwrap();
        }
    }
    let start = now_ms();
    let o = h.core.warm_cache(&r.id).await.unwrap();
    assert!(o.ended && o.ok, "{o:?}");
    assert_eq!((o.read, o.written), (90_000, 300));
    assert_eq!(o.refused, 0);
    assert!(
        o.session.as_deref().is_some_and(|s| s != r.session),
        "{o:?}"
    );

    // Launched as the agent is: its account's folder, its folder, its variables, its arguments; from a copy of its
    // whole session, one turn, nothing kept.
    let log = h.launch_log(&r.cwd);
    let (own, warm) = (&log[0], log.last().unwrap());
    let args = |l: &Value| -> Vec<String> {
        l["argv"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a.as_str().unwrap().to_string())
            .collect()
    };
    let warm_args = args(warm);
    assert!(warm_args.contains(&format!("--resume={}", r.session)));
    for flag in ["--fork-session", "--no-session-persistence", "--max-turns"] {
        assert!(warm_args.iter().any(|a| a == flag), "{flag}");
    }
    assert!(!warm_args
        .iter()
        .any(|a| a.starts_with("--resume-session-at")));
    assert_eq!(as_agent(&warm_args), as_agent(&args(own)));
    for k in ["cwd", "configDir", "artifact", "proxy", "todoTools"] {
        assert_eq!(warm[k], own[k], "{k}");
    }
    // Killed at its first `result`.
    let pid = warm["pid"].as_u64().unwrap() as u32;
    h.wait("the copy gone", |_| !crate::server::status::alive(pid))
        .await;

    // Nothing of any session written: the agent's as it was, no file for the copy.
    assert_eq!(sessions(&r.config), kept);
    // The copy's folders gone, and only them.
    for d in ["file-history", "session-env"] {
        let left: Vec<String> = std::fs::read_dir(r.config.join(d))
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert!(left.contains(&r.session) && left.contains(&"another-session".to_string()));
        assert_eq!(left.len(), 2, "{d}: {left:?}");
    }

    // Its cache moved to the start of the warm-up, without a turn of the agent's; its cost counted with its own, not
    // with what the cache saved today.
    let after = h.agent(&r.id);
    let heat = after.heat.clone().unwrap();
    let was = before.heat.clone().unwrap();
    assert!(heat.at >= start && heat.at <= now_ms());
    let w = heat.warmed.clone().unwrap();
    assert_eq!((w.since, w.count, w.max), (was.at, 1, 4));
    assert_eq!(heat.context, was.context);
    assert_eq!(heat.saved_today, was.saved_today);
    assert_eq!(heat.read, was.read);
    assert!(
        (after.cost - before.cost - 0.05).abs() < 1e-9,
        "{}",
        after.cost
    );
    assert_eq!(after.prompts, before.prompts);
    assert_eq!(after.status, AgentStatus::Done);
    assert_eq!(turns(h), turns_before);
    h.wait("the day's cost", |h| h.core.stats.today_cost() >= 0.05)
        .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_warm_up_runs_no_tool_and_gives_no_permission() {
    let r = ready("autowarm-no-tool").await;
    // The copy tries a `Bash` through its hooks, then asks a permission for one.
    for f in ["fake-warm-tool", "fake-warm-ask"] {
        std::fs::write(r.config.join(f), "").unwrap();
    }
    let o = r.h.core.warm_cache(&r.id).await.unwrap();
    assert!(o.ended && o.ok, "{o:?}");
    assert!(!r.cwd.join("warm-tool-ran").exists());
    // No card for the user: the plugin refused it before.
    assert!(!r
        .h
        .items(&r.id)
        .iter()
        .any(|i| i["kind"] == "permission" || i["kind"] == "question"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_warm_up_that_reads_too_little_stops_the_agents_then_the_accounts() {
    let r = ready("autowarm-miss").await;
    std::fs::write(r.config.join("fake-warm-miss"), "").unwrap();
    let o = r.h.core.warm_cache(&r.id).await.unwrap();
    assert!(o.ended && !o.ok);
    let heat = r.h.agent(&r.id).heat.unwrap();
    assert!(heat.warm_stopped);
    assert!(heat.warmed.is_none());
    let day = crate::heat::day_of(now_ms());
    assert!(!r.h.core.autowarm.account_stopped("pro", &day));
    // Its cost counted all the same: it was spent.
    assert!(r.h.agent(&r.id).cost > 0.0);
    // Its next turn would clear the stop; a second miss on the account stops the account's for the day.
    r.h.core
        .with_agent(&r.id, |rt, _| {
            rt.meta.heat.as_mut().unwrap().warm_stopped = false;
            Ok(())
        })
        .unwrap();
    let o = r.h.core.warm_cache(&r.id).await.unwrap();
    assert!(!o.ok);
    assert!(r.h.core.autowarm.account_stopped("pro", &day));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_plugin_that_does_not_declare_it_is_never_launched_for_a_warm_up() {
    let r = ready("autowarm-undeclared").await;
    let h = &r.h;
    let engine = crate::plugins::harness::plugged(crate::plugins::builtin::CLAUDE).unwrap();
    // The plugin of the workspace declares it.
    assert!(crate::plugins::harness::warms(EngineId::CLAUDE));
    // So does its declaration to the window: « Ne pas garder chaud » and the settings of its card are shown.
    let decl = || {
        crate::engine::registry::declared()
            .into_iter()
            .find(|d| d.id == EngineId::CLAUDE)
            .unwrap()
            .warms
    };
    assert!(decl());
    h.core
        .plugins
        .choose(crate::plugins::builtin::CLAUDE, |c| {
            c.settings.insert("autowarm.on".into(), json!(true));
        })
        .unwrap();
    let launched = h.launch_log(&r.cwd).len();
    let due = now_ms() + 5 * MIN;
    let plans = h.core.autowarm_plans(due);
    assert!(
        matches!(plans[..], [(ref id, Plan::At(_))] if *id == r.id),
        "{plans:?}"
    );
    // A plugin of ESC-981: `caps.warm` true alone, no declaration.
    engine.set_warm(&json!(true));
    assert!(!crate::plugins::harness::warms(EngineId::CLAUDE));
    assert!(!decl());
    assert_eq!(
        h.core.autowarm_plans(due),
        vec![(r.id.clone(), Plan::No(Why::NotDeclared))]
    );
    assert!(h.core.autowarm_tick(due).is_empty());
    assert!(h.core.warm_cache(&r.id).await.is_err());
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    assert_eq!(h.launch_log(&r.cwd).len(), launched);
    engine.set_warm(&crate::autowarm::tests::claude_like());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_calendar_starts_what_is_due_once_and_only_when_it_is_on() {
    let r = ready("autowarm-tick").await;
    let h = &r.h;
    let due = now_ms() + 5 * MIN;
    // Off by default.
    assert_eq!(
        h.core.autowarm_plans(due),
        vec![(r.id.clone(), Plan::No(Why::Off))]
    );
    assert!(h.core.autowarm_tick(due).is_empty());
    // On for its project alone.
    let project = h.agent(&r.id).project_id;
    h.core
        .plugins
        .choose(crate::plugins::builtin::CLAUDE, |c| {
            c.project_settings
                .entry(project.clone())
                .or_default()
                .insert("autowarm.project.on".into(), json!("on"));
        })
        .unwrap();
    // Not yet due: nothing.
    assert!(h.core.autowarm_tick(now_ms() - 10 * MIN).is_empty());
    assert_eq!(h.core.autowarm_tick(due), vec![r.id.clone()]);
    // Running: not twice.
    assert!(h.core.autowarm_tick(due).is_empty());
    h.wait("warmed", |h| {
        h.agent(&r.id)
            .heat
            .is_some_and(|x| x.warmed.is_some_and(|w| w.count == 1))
    })
    .await;
    h.wait("over", |h| h.core.autowarm.running.lock().is_empty())
        .await;
    // « Ne pas garder chaud »: no more.
    h.core.set_agent_no_warm(&r.id, true).unwrap();
    assert_eq!(
        h.core.autowarm_plans(due),
        vec![(r.id.clone(), Plan::No(Why::Excluded))]
    );
}

#[test]
fn only_the_copys_folders_go() {
    let dir = std::env::temp_dir().join(format!("autowarm-clean-{}", std::process::id()));
    for d in ["file-history", "session-env"] {
        for s in ["copy", "agent", "other"] {
            std::fs::create_dir_all(dir.join(d).join(s)).unwrap();
        }
    }
    // Never a name that leaves its folder, never the agent's own session.
    let declared: Vec<String> = ["file-history/{copy}", "session-env/{copy}"]
        .map(String::from)
        .to_vec();
    assert!(clean_copy(&dir, &declared, "../agent", Some("agent")).is_empty());
    assert!(clean_copy(&dir, &declared, "agent", Some("agent")).is_empty());
    assert!(clean_copy(&dir, &declared, "", None).is_empty());
    assert_eq!(clean_copy(&dir, &declared, "copy", Some("agent")).len(), 2);
    for d in ["file-history", "session-env"] {
        assert!(!dir.join(d).join("copy").exists());
        assert!(dir.join(d).join("agent").exists() && dir.join(d).join("other").exists());
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_declaration_is_read_raw_and_absent_means_no() {
    let of = |v: Value| crate::plugins::harness::warm_decl(v.as_object().unwrap()).is_some();
    assert!(!of(
        json!({ "harnesses": [{ "id": "claude", "caps": { "effort": true } }] })
    ));
    assert!(!of(
        json!({ "harnesses": [{ "id": "claude", "caps": { "warm": "true" } }] })
    ));
    assert!(!of(json!({ "harnesses": [{ "id": "claude" }] })));
    assert!(!of(json!({})));
    // `true` alone, the form of ESC-981: no longer a declaration (ESC-982).
    assert!(!of(
        json!({ "harnesses": [{ "id": "claude", "caps": { "warm": true } }] })
    ));
    let claude = crate::autowarm::tests::claude_like();
    assert!(of(
        json!({ "harnesses": [{ "id": "claude", "caps": { "warm": claude } }] })
    ));
    // The plugin claude of the workspace declares what the core coded before ESC-982.
    let m: Value = serde_json::from_str(
        &escouade_plugins::builtin::manifest_text(crate::plugins::builtin::CLAUDE, "2.3.1")
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        crate::plugins::harness::warm_decl(m["contributes"].as_object().unwrap()),
        crate::autowarm::Decl::read(&claude)
    );
    // The plugin codex declares none (docs/AUTOWARM.md, Codex).
    let m: Value = serde_json::from_str(
        &escouade_plugins::builtin::manifest_text(crate::plugins::builtin::CODEX, "2.2.10")
            .unwrap(),
    )
    .unwrap();
    assert!(!of(m["contributes"].clone()));
}

/// A folder of its own for one test of the cleaning.
fn clean_dir(name: &str) -> PathBuf {
    let dir = crate::paths::test_dir(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A link from `link` to the folder `to`: a symbolic link, else (Windows without the right) a junction.
fn link_dir(to: &std::path::Path, link: &std::path::Path) -> bool {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(to, link).is_ok()
    }
    #[cfg(windows)]
    {
        std::os::windows::fs::symlink_dir(to, link).is_ok()
            || std::process::Command::new("cmd")
                .args(["/C", "mklink", "/J"])
                .arg(link)
                .arg(to)
                .output()
                .is_ok_and(|o| o.status.success())
    }
}

#[test]
fn what_a_plugin_declares_to_clean_never_leaves_the_accounts_folder_nor_touches_the_agents() {
    let root = clean_dir("autowarm-clean-refusals");
    let account = root.join("account");
    let outside = root.join("outside");
    let day = account.join("sessions").join("2026").join("12").join("21");
    std::fs::create_dir_all(&day).unwrap();
    std::fs::create_dir_all(&outside).unwrap();
    let file = |p: PathBuf| {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, "x").unwrap();
        p
    };
    let copy_rollout = file(day.join("rollout-2026-12-21T10-00-00-c1.jsonl"));
    let agent_rollout = file(day.join("rollout-2026-12-21T09-00-00-a1.jsonl"));
    let both = file(day.join("rollout-a1-c1.jsonl"));
    let other = file(day.join("rollout-2026-12-21T08-00-00-o1.jsonl"));
    let away = file(outside.join("c1"));
    let away_too = file(outside.join("sessions").join("c1"));
    let all = |list: &[&str]| -> Vec<String> { list.iter().map(|s| s.to_string()).collect() };

    // Absolute, `..`, out of the folder, another token: refused as declared, nothing named.
    for refused in [
        away.to_string_lossy()
            .replace('\\', "/")
            .replace("c1", "{copy}"),
        "../outside/{copy}".to_string(),
        "sessions/../../outside/{copy}".to_string(),
        "{agent}".to_string(),
        "sessions/*/*/*/*".to_string(),
    ] {
        assert!(!crate::autowarm::clean_path_ok(&refused), "{refused}");
        assert!(clean_copy(&account, &all(&[&refused]), "c1", Some("a1")).is_empty());
    }
    // A link on the way out of the folder: never followed.
    if link_dir(&outside, &account.join("door")) {
        assert!(clean_copy(&account, &all(&["door/{copy}"]), "c1", Some("a1")).is_empty());
        assert!(clean_copy(&account, &all(&["door/sessions/{copy}"]), "c1", Some("a1")).is_empty());
    }
    // A link named itself: never removed, nor what it leads to.
    if link_dir(&outside, &account.join("c1")) {
        assert!(clean_copy(&account, &all(&["{copy}"]), "c1", Some("a1")).is_empty());
        assert!(account.join("c1").exists());
    }
    assert!(away.exists() && away_too.exists());
    // The agent's session: never, as the copy or within what is named.
    assert!(clean_copy(
        &account,
        &all(&["sessions/*/*/*/rollout-*-{copy}.jsonl"]),
        "a1",
        Some("a1")
    )
    .is_empty());
    assert!(clean_copy(
        &account,
        &all(&["sessions/*/*/*/rollout-*-{copy}.jsonl"]),
        "x-a1-y",
        Some("a1")
    )
    .is_empty());
    assert!(agent_rollout.exists());
    // A copy that is no plain name.
    for bad in ["", "../c1", "c1/..", "c 1", "c1\\x"] {
        assert!(clean_copy(
            &account,
            &all(&["sessions/*/*/*/rollout-*-{copy}.jsonl"]),
            bad,
            Some("a1")
        )
        .is_empty());
    }
    // What it names, and nothing else: the copy's rollout gone; the agent's, the one that bears both, another's kept.
    let gone = clean_copy(
        &account,
        &all(&["sessions/*/*/*/rollout-*-{copy}.jsonl"]),
        "c1",
        Some("a1"),
    );
    assert_eq!(gone.len(), 1, "{gone:?}");
    assert!(gone[0].ends_with(copy_rollout.file_name().unwrap()));
    assert!(!copy_rollout.exists());
    assert!(agent_rollout.exists() && both.exists() && other.exists());
    assert!(away.exists() && away_too.exists());
    // The account's folder itself a link: nothing.
    let linked = root.join("linked-account");
    if link_dir(&account, &linked) {
        file(day.join("rollout-z-c2.jsonl"));
        assert!(clean_copy(
            &linked,
            &all(&["sessions/*/*/*/rollout-*-{copy}.jsonl"]),
            "c2",
            Some("a1")
        )
        .is_empty());
        assert!(day.join("rollout-z-c2.jsonl").exists());
    }
    let _ = std::fs::remove_dir_all(&root);
}

/// What a plugin of Codex would declare, were it to warm (the tests: the plugin codex itself declares none).
fn codex_like() -> Value {
    json!({
        "leads": [{ "ttl": 300, "after": 210 }],
        "minContext": 60000,
        "compactAt": 0.9,
        "clean": ["sessions/*/*/*/rollout-*-{copy}.jsonl"]
    })
}

/// An agent of Codex on the fake `codex`, its account « Work » of its own folder, after a turn; its cache warm for 5
/// minutes, 3 minutes ago, 120,000 tokens; its plugin made to declare `codex_like` (the test plugin of a harness that is
/// not Claude Code).
async fn codex_ready(name: &str) -> (Harness, String, PathBuf, String) {
    let h = harness(name);
    let (p, _) = h.project(false).await;
    let work = h.dir.join("work");
    h.set_settings(|s| {
        s.accounts.push(crate::model::Account {
            id: "work".into(),
            name: "Work".into(),
            engine: EngineId::CODEX,
            config_dir: work.to_string_lossy().into_owned(),
            claude_path: crate::engine::fake_codex(),
            active: true,
            ..Default::default()
        });
    });
    let id = h
        .core
        .create_agent_with(
            &p.id,
            crate::core::AgentOptions {
                engine: Some(EngineId::CODEX),
                ..Default::default()
            },
        )
        .await
        .unwrap()
        .meta
        .id;
    h.core.agent(&id).unwrap().lock().meta.account = "work".into();
    h.turn(&id, "Bonjour").await;
    let session = h.agent(&id).session_id.expect("a thread");
    h.core
        .with_agent(&id, |rt, _| {
            rt.meta.heat = Some(CacheHeat {
                at: now_ms() - 3 * MIN,
                ttl: Some(300),
                context: 120_000,
                model: rt.meta.model.clone(),
                set_model: rt.meta.model.clone(),
                account: rt.meta.account.clone(),
                day: crate::heat::day_of(now_ms()),
                ..CacheHeat::default()
            });
            Ok(())
        })
        .unwrap();
    crate::plugins::harness::plugged(crate::plugins::builtin::CODEX)
        .unwrap()
        .set_warm(&codex_like());
    (h, id, work, session)
}

/// The plugin codex made to declare `decl` (`set_warm`), after what syncs the plugins (a choice of its settings).
fn codex_declares(decl: &Value) {
    crate::plugins::harness::plugged(crate::plugins::builtin::CODEX)
        .unwrap()
        .set_warm(decl);
}

/// The rollouts of a Codex account's folder, by name, and their bytes.
fn rollouts(home: &std::path::Path) -> Vec<(String, Vec<u8>)> {
    fn walk(d: &std::path::Path, out: &mut Vec<(String, Vec<u8>)>) {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, out);
            } else {
                out.push((
                    e.file_name().to_string_lossy().into_owned(),
                    std::fs::read(&p).unwrap(),
                ));
            }
        }
    }
    let mut out = Vec::new();
    walk(&home.join("sessions"), &mut out);
    out.sort();
    out
}

#[tokio::test(flavor = "multi_thread")]
async fn a_harness_other_than_claude_code_that_declares_it_is_warmed_by_the_same_calendar() {
    let (h, id, work, session) = codex_ready("autowarm-codex").await;
    // The calendar: off until its plugin's settings say so, then due at the lead declared for a cache of 5 minutes.
    let due = now_ms() + MIN;
    assert_eq!(
        h.core.autowarm_plans(due),
        vec![(id.clone(), Plan::No(Why::Off))]
    );
    h.core
        .plugins
        .choose(crate::plugins::builtin::CODEX, |c| {
            c.settings.insert("autowarm.on".into(), json!(true));
        })
        .unwrap();
    codex_declares(&codex_like());
    let at = h.agent(&id).heat.unwrap().at;
    assert_eq!(
        h.core.autowarm_plans(due),
        vec![(id.clone(), Plan::At(at + 210_000))]
    );
    // The quota of its own account: past the threshold, nothing.
    h.core.usage.lock().account_mut("work").meters = vec![crate::model::QuotaMeter {
        minutes: Some(crate::model::WEEK),
        pct: 85.0,
        resets_at: None,
        model: None,
    }];
    assert_eq!(
        h.core.autowarm_plans(due),
        vec![(id.clone(), Plan::No(Why::Quota))]
    );
    h.core.usage.lock().account_mut("work").meters = vec![crate::model::QuotaMeter {
        minutes: Some(crate::model::WEEK),
        pct: 10.0,
        resets_at: None,
        model: None,
    }];

    // The warm-up: a copy of its thread that reads its cache, ended at its turn's end; its permission refused.
    std::fs::write(work.join("fake-warm-turn"), "").unwrap();
    std::fs::write(work.join("fake-warm-ask"), "").unwrap();
    let kept: Vec<_> = rollouts(&work)
        .into_iter()
        .filter(|(n, _)| n.contains(&session))
        .collect();
    assert_eq!(kept.len(), 1);
    let turns = |h: &Harness| h.items(&id).iter().filter(|i| i["kind"] == "turn").count();
    let turns_before = turns(&h);
    let start = now_ms();
    let o = h.core.warm_cache(&id).await.unwrap();
    assert!(o.ended && o.ok, "{o:?}");
    assert_eq!((o.read, o.fresh), (99_000, 1_000));
    assert_eq!(o.refused, 1, "{o:?}");
    let copy = o.session.clone().expect("the copy's thread");
    assert_ne!(copy, session);
    // Nothing ran, no card for the user.
    assert!(!h
        .items(&id)
        .iter()
        .any(|i| i["kind"] == "permission" || i["kind"] == "question"));
    // The agent's thread as it was; the copy's rollout gone, as its plugin declares.
    let after = rollouts(&work);
    assert_eq!(
        after
            .iter()
            .filter(|(n, _)| n.contains(&session))
            .cloned()
            .collect::<Vec<_>>(),
        kept
    );
    assert!(!after.iter().any(|(n, _)| n.contains(&copy)), "{after:?}");
    // Its cache moved to the warm-up's start, without a turn of the agent's.
    let heat = h.agent(&id).heat.unwrap();
    assert!(heat.at >= start);
    let w = heat.warmed.unwrap();
    assert_eq!((w.since, w.count), (at, 1));
    assert_eq!(turns(&h), turns_before);

    // A copy that reads nothing stops its agent's.
    std::fs::write(work.join("fake-warm-miss"), "").unwrap();
    std::fs::remove_file(work.join("fake-warm-ask")).unwrap();
    let o = h.core.warm_cache(&id).await.unwrap();
    assert!(o.ended && !o.ok, "{o:?}");
    assert!(h.agent(&id).heat.unwrap().warm_stopped);

    // Its plugin declaring nothing again (as the plugin codex of the workspace): never launched.
    codex_declares(&json!(true));
    assert_eq!(
        h.core.autowarm_plans(due),
        vec![(id.clone(), Plan::No(Why::NotDeclared))]
    );
    assert!(h.core.warm_cache(&id).await.is_err());
    h.core.stop_for_good();
}
