//! The warm-ups the core runs (ESC-981), on the fake `claude` (`tests/fixtures/fake-claude.mjs`): its copy launched as the
//! agent is, its session untouched, nothing run, its process killed at its first `result`, the copy's folders alone
//! removed, the cache moved without a turn and its cost counted; a plugin that does not declare it is never asked.

use super::*;
use crate::autowarm::{Plan, Why};
use crate::core_tests::{agent_on, harness, second_account, Harness};
use crate::heat::{CacheHeat, ONE_HOUR};
use crate::model::{now_ms, AgentStatus};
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
    // A plugin of before: no `caps.warm`.
    engine.set_warms(false);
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
    engine.set_warms(true);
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
    assert!(clean_copy(&dir, "../agent", Some("agent")).is_empty());
    assert!(clean_copy(&dir, "agent", Some("agent")).is_empty());
    assert!(clean_copy(&dir, "", None).is_empty());
    assert_eq!(clean_copy(&dir, "copy", Some("agent")).len(), 2);
    for d in ["file-history", "session-env"] {
        assert!(!dir.join(d).join("copy").exists());
        assert!(dir.join(d).join("agent").exists() && dir.join(d).join("other").exists());
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_declaration_is_read_raw_and_absent_means_no() {
    use crate::plugins::harness::declares_warm;
    let of = |v: Value| declares_warm(v.as_object().unwrap());
    assert!(!of(
        json!({ "harnesses": [{ "id": "claude", "caps": { "effort": true } }] })
    ));
    assert!(!of(
        json!({ "harnesses": [{ "id": "claude", "caps": { "warm": "true" } }] })
    ));
    assert!(!of(json!({ "harnesses": [{ "id": "claude" }] })));
    assert!(!of(json!({})));
    assert!(of(
        json!({ "harnesses": [{ "id": "claude", "caps": { "warm": true } }] })
    ));
    // The plugin claude of the workspace declares it.
    let m: Value = serde_json::from_str(
        &escouade_plugins::builtin::manifest_text(crate::plugins::builtin::CLAUDE, "2.3.0")
            .unwrap(),
    )
    .unwrap();
    assert!(of(m["contributes"].clone()));
}
