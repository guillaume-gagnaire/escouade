//! Tests of the resume after a brutal stop (ESC-81): the marker and its journal of the work, the verdict and the
//! message of each agent cut, then the core: a brutal stop played by a core left without its clean stop
//! (`stop_for_good`) and another loaded on its data, the fake `claude` of the agents killed with it.

use crate::core::{AgentOptions, Core};
use crate::core_tests::{harness, Harness};
use crate::crash::{self, *};
use crate::i18n::Lang;
use crate::model::*;
use crate::paths::test_dir;
use crate::plan::{BgKind, BgTask, PlanState, RunStatus, SubAgent};
use crate::tickets_tests::draft;
use serde_json::Value;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use tauri::test::{mock_app, MockRuntime};

const FR_START: &str = "Escouade s’est arrêtée brutalement";

// ---------- the marker and its journal ----------

fn busy(name: &str) -> Work {
    Work {
        name: name.into(),
        project: "p1".into(),
        turn: true,
        ..Default::default()
    }
}

#[test]
fn the_journal_keeps_an_agent_while_it_is_busy_and_writes_only_a_change() {
    let mut m = Marker::new(1, 10);
    assert!(m.set("a", busy("A")));
    // The same work again (a line of output): nothing to write.
    assert!(!m.set("a", busy("A")));
    let mut asked = busy("A");
    asked.asked = Some(Asked::Question);
    assert!(m.set("a", asked));
    // At rest: dropped.
    assert!(m.set("a", Work::default()));
    assert!(m.work.is_empty());
    assert!(!m.set("b", Work::default()));
}

#[test]
fn the_work_of_an_agent_is_its_turn_its_request_and_what_runs_in_its_plan() {
    let mut meta = AgentMeta {
        id: "a".into(),
        name: "Alpha".into(),
        project_id: "p1".into(),
        status: AgentStatus::Done,
        ..Default::default()
    };
    meta.plan = Some(PlanState {
        bg_tasks: vec![
            BgTask {
                id: "t1".into(),
                kind: BgKind::Command,
                title: "Build".into(),
                command: Some("cargo build".into()),
                status: RunStatus::Running,
                ..Default::default()
            },
            BgTask {
                id: "t2".into(),
                kind: BgKind::Monitor,
                title: "CI".into(),
                status: RunStatus::Done,
                ..Default::default()
            },
        ],
        agents: vec![SubAgent {
            id: "s1".into(),
            title: "Explore".into(),
            status: RunStatus::Running,
            background: true,
            ..Default::default()
        }],
        ..Default::default()
    });
    let w = Work::of(&meta, None, "Projet");
    assert!(!w.turn && w.busy());
    assert_eq!(
        w.running,
        [
            Running {
                kind: RunKind::Command,
                title: "Build".into(),
                command: Some("cargo build".into())
            },
            Running {
                kind: RunKind::Subagent,
                title: "Explore".into(),
                command: None
            }
        ]
    );
    // A question waits only while its turn waits.
    assert_eq!(Work::of(&meta, Some(Asked::Question), "").asked, None);
    meta.status = AgentStatus::Waiting;
    let w = Work::of(&meta, Some(Asked::Permission), "");
    assert!(w.turn);
    assert_eq!(w.asked, Some(Asked::Permission));
    // Archived, nothing.
    meta.archived = true;
    assert!(!Work::of(&meta, None, "").busy());
    // At rest with nothing running: not woken.
    let rest = AgentMeta {
        status: AgentStatus::Done,
        ..Default::default()
    };
    assert!(!Work::of(&rest, None, "").busy());
}

#[test]
fn the_marker_reads_whole_after_a_write_cut_in_the_middle_and_a_damaged_one_is_a_brutal_stop() {
    let dir = test_dir("crash-torn");
    std::fs::create_dir_all(&dir).unwrap();
    assert_eq!(read_marker(&dir), None, "no marker: a clean stop");
    let mut first = Marker::new(7, 100);
    first.set("a", busy("A"));
    write_marker(&dir, &first).unwrap();
    // The next write dies half-way: its temporary file is there, cut, never put in place.
    let mut second = first.clone();
    second.set("b", busy("B"));
    let bytes = serde_json::to_vec(&second).unwrap();
    let torn = dir.join(format!("{MARKER}.{}-99.tmp", std::process::id()));
    std::fs::write(&torn, &bytes[..bytes.len() / 2]).unwrap();
    assert_eq!(read_marker(&dir), Some(first.clone()));
    // The next write sweeps it and goes in place whole.
    write_marker(&dir, &second).unwrap();
    assert_eq!(read_marker(&dir), Some(second));
    // A marker of zeros (a power cut on a write the system lost): a brutal stop, its work told by the state.
    std::fs::write(marker_path(&dir), [0u8; 64]).unwrap();
    let found = read_marker(&dir).unwrap();
    assert!(found.work.is_empty());
    let mut work = found.work.clone();
    let saved = AgentMeta {
        id: "s".into(),
        name: "Sauvé".into(),
        project_id: "p1".into(),
        status: AgentStatus::Running,
        ..Default::default()
    };
    merge_saved(&mut work, &[saved], |_| "Projet".into());
    assert!(work["s"].turn);
    assert_eq!(work["s"].project_name, "Projet");
    clear_marker(&dir);
    assert_eq!(read_marker(&dir), None);
}

#[test]
fn the_verdict_of_an_agent_cut() {
    let ok = Facts {
        exists: true,
        project_open: true,
        ..Default::default()
    };
    assert_eq!(judge(&ok), Verdict::Resume);
    let with = |f: fn(&mut Facts)| {
        let mut x = ok.clone();
        f(&mut x);
        judge(&x)
    };
    assert_eq!(with(|f| f.terminal = true), Verdict::Interface);
    assert_eq!(with(|f| f.quota_at = Some(9)), Verdict::Wait(9));
    assert_eq!(with(|f| f.archived = true), Verdict::Skip(Why::Archived));
    assert_eq!(
        with(|f| f.ticket_blocked = true),
        Verdict::Skip(Why::TicketBlocked)
    );
    assert_eq!(
        with(|f| f.overseer_off = true),
        Verdict::Skip(Why::OverseerOff)
    );
    assert_eq!(with(|f| f.sign_in = true), Verdict::Skip(Why::SignIn));
    assert_eq!(
        with(|f| f.harness_off = Some("Codex est coupé".into())),
        Verdict::Skip(Why::HarnessOff {
            reason: "Codex est coupé".into()
        })
    );
    assert_eq!(with(|f| f.never_started = true), Verdict::Ignore);
    assert_eq!(with(|f| f.exists = false), Verdict::Skip(Why::Gone));
    assert_eq!(
        with(|f| {
            f.exists = false;
            f.project_open = false
        }),
        Verdict::Skip(Why::ProjectClosed)
    );
}

#[test]
fn the_message_says_the_hour_what_was_lost_and_for_a_ticket_the_report() {
    let w = Work {
        turn: true,
        asked: Some(Asked::Question),
        running: vec![
            Running {
                kind: RunKind::Command,
                title: "Build".into(),
                command: Some("cargo build".into()),
            },
            Running {
                kind: RunKind::Monitor,
                title: "CI".into(),
                command: None,
            },
        ],
        ..Default::default()
    };
    assert_eq!(
        message(Lang::Fr, "à 03:04", Some("ESC-66"), &w),
        "Escouade s’est arrêtée brutalement à 03:04 pendant ton travail sur ESC-66. Ce qui tournait en fond est arrêté : la commande « Build » (`cargo build`), la surveillance « CI ». Ta question en attente est perdue : repose-la. Relis où en est ton travail (git status, ce que tu attendais), reprends là où tu en étais, puis termine par le bilan."
    );
    let mut p = w.clone();
    p.running.clear();
    p.asked = Some(Asked::Permission);
    assert_eq!(
        message(Lang::En, "at 03:04", None, &p),
        "Escouade stopped abruptly at 03:04 while you were working. Your pending permission request is lost: do the action again to ask for it. Check where your work stands (git status, what you were waiting for), then pick up where you left off."
    );
    // Only a turn: nothing lost to say.
    assert!(lost(Lang::Fr, &busy("A")).is_empty());
    // The day is said when it is not today's.
    let now = 1_765_000_000_000;
    assert!(when(Lang::Fr, now, now).starts_with("à "));
    assert!(when(Lang::Fr, now - 3 * 86_400_000, now).starts_with("le "));
    assert!(when(Lang::En, now - 3 * 86_400_000, now).starts_with("on "));
}

#[test]
fn the_cause_is_the_last_one_written_after_the_marker_of_the_run_that_stopped() {
    let panic = "2026-12-06 03:04:05 UTC ERROR panique du fil « tokio-runtime-worker » (ThreadId(7)) à src\\core.rs:12:5 : index out of bounds";
    let memory = "2026-12-06 03:04:05 UTC ERROR allocation impossible : 2097152 octets refusés par le système, 40 essais en 9000 ms ; Escouade s’arrête (le système manque de mémoire)";
    let run = |lines: &[&str]| lines.join("\n");
    assert_eq!(
        cause_in(&run(&["INFO brutal stop marker posed", "INFO x", memory])),
        Some(Cause::Memory)
    );
    assert_eq!(
        cause_in(&run(&["INFO brutal stop marker posed", panic])),
        Some(Cause::Panic {
            message: "index out of bounds".into()
        })
    );
    // A panic of a run before, then a run that stopped without a word.
    assert_eq!(
        cause_in(&run(&[
            "INFO brutal stop marker posed",
            panic,
            "INFO brutal stop marker posed",
            "INFO y"
        ])),
        None
    );
    assert_eq!(cause_in(panic), None, "no marker: nothing to say of it");
}

#[test]
fn a_stop_soon_after_an_automatic_resume_is_a_crash_loop() {
    let mut m = Marker::new(1, 0);
    m.alive_at = 1_000_000;
    assert!(!looped(&m));
    m.resumed_at = Some(m.alive_at - 60_000);
    assert!(looped(&m));
    m.resumed_at = Some(m.alive_at - LOOP_WINDOW_MS - 1);
    assert!(!looped(&m));
}

// ---------- the core ----------

/// The app killed for good (no clean stop: its marker stays, its agents' processes die) and started again on its data.
/// The resumes come 300 ms apart.
fn brutal_restart(h: &Harness) -> (Arc<Core>, tauri::App<MockRuntime>) {
    h.core.stop_for_good();
    let app = mock_app();
    let (re, _rx) = Core::load(app.handle().clone(), h.core.data.clone());
    re.crash_gap_ms
        .store(300, std::sync::atomic::Ordering::Relaxed);
    (re, app)
}

async fn until(what: &str, pred: impl Fn() -> bool) {
    for _ in 0..4500 {
        if pred() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("timed out: {what}");
}

fn text_of(content: &Value) -> String {
    match content.as_array() {
        Some(blocks) => blocks
            .iter()
            .filter_map(|b| b["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n"),
        None => content.as_str().unwrap_or_default().to_string(),
    }
}

/// The messages the fake CLI of `cwd` read that start with `start`.
fn read_by(h: &Harness, cwd: &Path, start: &str) -> Vec<String> {
    h.stdin_messages(cwd)
        .iter()
        .map(|m| text_of(&m["message"]["content"]))
        .filter(|t| t.starts_with(start))
        .collect()
}

fn entry(core: &Core, id: &str) -> Option<NoticeAgent> {
    core.crash_notice()?.agents.into_iter().find(|a| a.id == id)
}

fn state_of(core: &Core, id: &str) -> Option<State> {
    entry(core, id).map(|a| a.state)
}

/// Until the journal on the disk keeps for `id` what `pred` wants: what a brutal stop now would leave. The agent's
/// state is seen before its journal is written (`apply` writes it after, and writes nothing once the stop began): a
/// test that stops the app on what it sees of the agent waits for its journal first (ESC-83).
async fn journaled(h: &Harness, id: &str, what: &str, pred: impl Fn(&Work) -> bool) {
    until(what, || {
        crash::read_marker(h.core.data.root())
            .and_then(|m| m.work.get(id).cloned())
            .is_some_and(|w| pred(&w))
    })
    .await;
}

/// A plain agent of the project that worked once, its state saved: what a turn under way adds after is the journal's
/// alone (the state is saved later).
async fn worked(h: &Harness, project: &str) -> String {
    let a = h
        .core
        .create_agent_with(project, AgentOptions::default())
        .await
        .unwrap()
        .meta
        .id;
    h.turn(&a, "Bonjour").await;
    h.core.save_now();
    a
}

#[tokio::test]
async fn a_clean_stop_takes_the_marker_away_and_a_brutal_one_leaves_it_with_the_work_under_way() {
    let h = harness("crash-clean");
    assert!(
        crash::read_marker(h.core.data.root()).is_some(),
        "posed at the load"
    );
    h.core.shutdown();
    assert_eq!(crash::read_marker(h.core.data.root()), None);
    let app = mock_app();
    let (re, _rx) = Core::load(app.handle().clone(), h.core.data.clone());
    assert!(
        re.crash_found.lock().is_none(),
        "a clean stop is no brutal one"
    );

    let h = harness("crash-brutal");
    let (p, _) = h.project(false).await;
    let a = worked(&h, &p.id).await;
    h.core
        .send_message(&a, "slow 30s".into(), vec![])
        .await
        .unwrap();
    h.wait("its turn running", |h| {
        h.agent(&a).status == AgentStatus::Running
    })
    .await;
    // Durable at once: the journal has it, the state saved has its turn over.
    let marker = crash::read_marker(h.core.data.root()).unwrap();
    assert!(marker.work[&a].turn);
    let (re, _app) = brutal_restart(&h);
    let found = re.crash_found.lock().clone().unwrap();
    assert!(found.work[&a].turn);
    assert!(!found.looped);
    // The new run posed its own.
    let now = crash::read_marker(re.data.root()).unwrap();
    assert!(now.work.is_empty() && now.started_at >= marker.started_at);
}

#[tokio::test]
async fn the_journal_is_written_as_the_work_changes_not_for_each_line_of_output() {
    let h = harness("crash-writes");
    let (p, _) = h.project(false).await;
    let a = worked(&h, &p.id).await;
    let before = h.core.crash_mark.lock().writes;
    h.turn(&a, "flood 3s").await;
    let lines = h.items(&a).len();
    let writes = h.core.crash_mark.lock().writes - before;
    // Its turn began and ended: two changes, whatever came in between (some thirty items; a third on a loaded machine).
    assert!(lines > 10, "{lines}");
    assert!(writes <= 4, "{writes} writes for a turn of {lines} items");
    assert!(crash::read_marker(h.core.data.root())
        .unwrap()
        .work
        .is_empty());
}

#[tokio::test]
async fn a_free_agent_cut_in_its_turn_goes_on_on_its_session_with_the_message() {
    let h = harness("crash-free");
    let (p, r) = h.project(false).await;
    let a = worked(&h, &p.id).await;
    let session = h.agent(&a).session_id.clone().unwrap();
    // One at rest with nothing running: not woken.
    let idle = worked(&h, &p.id).await;
    h.core
        .send_message(&a, "slow 30s".into(), vec![])
        .await
        .unwrap();
    h.wait("its turn running", |h| {
        h.agent(&a).status == AgentStatus::Running
    })
    .await;
    let (re, _app) = brutal_restart(&h);
    re.recover_after_crash();
    until("the message read", || !read_by(&h, &r, FR_START).is_empty()).await;
    let text = &read_by(&h, &r, FR_START)[0];
    assert!(
        text.ends_with("Relis où en est ton travail (git status, ce que tu attendais), puis reprends là où tu en étais."),
        "{text}"
    );
    until("resumed in the notice", || {
        state_of(&re, &a) == Some(State::Resumed)
    })
    .await;
    assert_eq!(state_of(&re, &idle), None);
    // On its session.
    assert_eq!(
        re.agent(&a).unwrap().lock().meta.session_id,
        Some(session.clone())
    );
    let launches = h.launches(&r);
    assert!(
        launches
            .last()
            .unwrap()
            .contains(&format!("--resume={session}")),
        "{launches:?}"
    );
    // The notice is kept until closed, across a start.
    assert!(crash::read_notice(re.data.root()).is_some());
    re.dismiss_crash().unwrap();
    assert!(re.crash_notice().is_none() && crash::read_notice(re.data.root()).is_none());
}

#[tokio::test]
async fn an_agent_whose_turn_was_over_but_whose_command_ran_in_the_background_goes_on_told_what_ran(
) {
    let h = harness("crash-bg");
    let (p, r) = h.project(false).await;
    let a = worked(&h, &p.id).await;
    h.turn(&a, "commande de fond 20s").await;
    h.wait("its command running", |h| {
        h.agent(&a)
            .plan
            .is_some_and(|p| p.bg_tasks.iter().any(|t| t.status == RunStatus::Running))
    })
    .await;
    assert!(!h.agent(&a).status.is_active());
    journaled(&h, &a, "its command in the journal", |w| {
        w.running.iter().any(|r| r.title == "Ticker")
    })
    .await;
    let (re, _app) = brutal_restart(&h);
    re.recover_after_crash();
    until("the message read", || !read_by(&h, &r, FR_START).is_empty()).await;
    let text = &read_by(&h, &r, FR_START)[0];
    assert!(
        text.contains("Ce qui tournait en fond est arrêté : la commande « Ticker »"),
        "{text}"
    );
}

#[tokio::test]
async fn an_agent_that_waited_for_an_answer_is_told_its_question_is_lost() {
    let h = harness("crash-question");
    let (p, r) = h.project(false).await;
    let a = worked(&h, &p.id).await;
    h.core
        .send_message(&a, "question".into(), vec![])
        .await
        .unwrap();
    h.wait("its question", |h| {
        h.agent(&a).status == AgentStatus::Waiting
    })
    .await;
    journaled(&h, &a, "its question in the journal", |w| {
        w.asked == Some(Asked::Question)
    })
    .await;
    let (re, _app) = brutal_restart(&h);
    re.recover_after_crash();
    until("the message read", || !read_by(&h, &r, FR_START).is_empty()).await;
    assert!(read_by(&h, &r, FR_START)[0].contains("Ta question en attente est perdue : repose-la."));
}

#[tokio::test]
async fn a_tickets_agent_out_of_en_cours_cut_on_a_message_goes_on_and_ends_with_the_report() {
    let h = harness("crash-review");
    let (p, _) = h.project(false).await;
    let t = h
        .core
        .ticket_create(&p.id, draft("Page [ok]", &["Un"], 5))
        .await
        .unwrap();
    h.wait_ticket(&t.id, "to test", |t| t.column == Column::Review)
        .await;
    let aid = h.ticket(&t.id).agent_id.unwrap();
    let wt = h.worktree_of(&t.id);
    h.core.save_now();
    h.core
        .send_message(&aid, "Revois ceci [lent]".into(), vec![])
        .await
        .unwrap();
    h.wait("its turn running", |h| {
        h.agent(&aid).status == AgentStatus::Running
    })
    .await;
    let (re, _app) = brutal_restart(&h);
    re.recover_after_crash();
    re.recover_tickets();
    until("the message read", || {
        !read_by(&h, &wt, FR_START).is_empty()
    })
    .await;
    let text = &read_by(&h, &wt, FR_START)[0];
    assert!(text.contains("pendant ton travail sur DEM-1."), "{text}");
    assert!(text.ends_with("puis termine par le bilan."), "{text}");
}

#[tokio::test]
async fn a_ticket_en_cours_cut_by_a_brutal_stop_gets_one_message_alone() {
    let h = harness("crash-doing");
    let (p, _) = h.project(false).await;
    let t = h
        .core
        .ticket_create(&p.id, draft("Long travail [lent]", &[], 5))
        .await
        .unwrap();
    let aid = crate::tickets_tests::wait_running(&h, &t.id).await;
    let wt = h.worktree_of(&t.id);
    h.core.save_now();
    let (re, _app) = brutal_restart(&h);
    re.recover_after_crash();
    re.recover_tickets();
    until("the message read", || {
        !read_by(&h, &wt, FR_START).is_empty()
    })
    .await;
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert_eq!(read_by(&h, &wt, FR_START).len(), 1);
    assert!(read_by(&h, &wt, "L'app a redémarré").is_empty());
    assert_eq!(state_of(&re, &aid), Some(State::Resumed));
}

#[tokio::test]
async fn the_overseer_cut_in_its_turn_goes_on() {
    let h = harness("crash-overseer");
    h.project(false).await;
    // Saved: the start after the stop reads them from the disk.
    h.set_settings(|s| {
        s.overseer.enabled = true;
        s.mcp_enabled = true;
    });
    h.core.overseer_send("[lent:30]", false).await.unwrap();
    let id = h.core.overseer_agent().unwrap().lock().meta.id.clone();
    h.wait("its turn running", |h| {
        h.agent(&id).status == AgentStatus::Running
    })
    .await;
    h.core.save_now();
    let (re, _app) = brutal_restart(&h);
    re.recover_after_crash();
    let said = |re: &Core| {
        re.agent(&id).unwrap().lock().conv.items().iter().any(|i| {
            i["kind"] == "user" && i["text"].as_str().unwrap_or_default().starts_with(FR_START)
        })
    };
    until("its entry settled", || {
        !matches!(state_of(&re, &id), Some(State::Queued))
    })
    .await;
    let e = entry(&re, &id);
    assert_eq!(e.as_ref().map(|e| e.state), Some(State::Resumed), "{e:?}");
    until("its message", || said(&re)).await;
    assert!(entry(&re, &id).unwrap().overseer);
}

#[tokio::test]
async fn the_resumes_go_one_at_a_time_and_the_guards_say_why_an_agent_is_not_resumed() {
    let h = harness("crash-guards");
    let (p, r) = h.project(false).await;
    let first = worked(&h, &p.id).await;
    let second = worked(&h, &p.id).await;
    let archived = worked(&h, &p.id).await;
    let quota = worked(&h, &p.id).await;
    let absent = worked(&h, &p.id).await;
    let reset = now_ms() + 3_600_000;
    {
        let set =
            |id: &str, f: &dyn Fn(&mut AgentMeta)| f(&mut h.core.agent(id).unwrap().lock().meta);
        set(&archived, &|m| m.archived = true);
        set(&quota, &|m| m.resume_at = Some(reset));
        set(&absent, &|m| m.engine = EngineId::new("absent-harness"));
    }
    h.core.save_now();
    h.core.stop_for_good();
    // The journal as the stop left it: each of them in a turn, and one of a project closed since.
    let mut marker = crash::read_marker(h.core.data.root()).unwrap();
    for id in [&first, &second, &archived, &quota, &absent] {
        marker.work.insert(
            id.to_string(),
            Work {
                project: p.id.clone(),
                ..busy(&h.agent(id).name)
            },
        );
    }
    marker.work.insert(
        "gone".into(),
        Work {
            project: "fermé".into(),
            project_name: "Ancien".into(),
            ..busy("Fantôme")
        },
    );
    crash::write_marker(h.core.data.root(), &marker).unwrap();
    let app = mock_app();
    let (re, _rx) = Core::load(app.handle().clone(), h.core.data.clone());
    re.crash_gap_ms
        .store(1500, std::sync::atomic::Ordering::Relaxed);
    // When each agent went from « en attente » to « repris », as the window is told.
    let resumed_at = Arc::new(parking_lot::Mutex::new(std::collections::HashMap::<
        String,
        std::time::Instant,
    >::new()));
    let sink = resumed_at.clone();
    re.hub.subscribe(Box::new(move |e| {
        if let UiEvent::Crash { notice: Some(n) } = e {
            for a in n.agents.iter().filter(|a| a.state == State::Resumed) {
                sink.lock()
                    .entry(a.id.clone())
                    .or_insert_with(std::time::Instant::now);
            }
        }
    }));
    re.recover_after_crash();
    let why = |id: &str| entry(&re, id).and_then(|a| a.why);
    assert_eq!(why(&archived), Some(Why::Archived));
    assert_eq!(why("gone"), Some(Why::ProjectClosed));
    assert!(
        matches!(why(&absent), Some(Why::HarnessOff { .. })),
        "{:?}",
        why(&absent)
    );
    let q = entry(&re, &quota).unwrap();
    assert_eq!((q.state, q.at), (State::Waiting, Some(reset)));
    // Its automatic resume says the stop in place of « continue ».
    assert!(re.crash_texts.lock()[&quota].starts_with(FR_START));
    // One at a time, 1.5 s apart: the second resumed 1.5 s at least after the first, each told once.
    until("both resumed", || {
        [&first, &second]
            .iter()
            .all(|id| state_of(&re, id) == Some(State::Resumed))
    })
    .await;
    // « Repris » once the message is on its harness's input; the fake CLI logs it once it read it.
    until("both told", || read_by(&h, &r, FR_START).len() >= 2).await;
    assert_eq!(read_by(&h, &r, FR_START).len(), 2);
    let at = resumed_at.lock().clone();
    let (a, b) = (at[&first], at[&second]);
    let apart = if a > b { a - b } else { b - a };
    assert!(
        apart >= Duration::from_millis(1400),
        "{apart:?} between the two resumes"
    );
}

#[tokio::test]
async fn a_second_brutal_stop_soon_after_an_automatic_resume_resumes_nothing_but_by_hand() {
    let h = harness("crash-loop");
    let (p, r) = h.project(false).await;
    let a = worked(&h, &p.id).await;
    let b = worked(&h, &p.id).await;
    for id in [&a, &b] {
        h.core
            .send_message(id, "slow 30s".into(), vec![])
            .await
            .unwrap();
    }
    h.wait("their turns running", |h| {
        h.agent(&a).status == AgentStatus::Running && h.agent(&b).status == AgentStatus::Running
    })
    .await;
    // This run had begun an automatic resume a minute before it stopped.
    {
        let mut mark = h.core.crash_mark.lock();
        mark.marker.resumed_at = Some(now_ms() - 60_000);
        mark.marker.alive_at = now_ms();
        crash::write_marker(h.core.data.root(), &mark.marker).unwrap();
    }
    let (re, _app) = brutal_restart(&h);
    re.recover_after_crash();
    let notice = re.crash_notice().unwrap();
    assert!(notice.looped);
    assert!(notice.agents.iter().all(|x| x.state == State::Manual));
    tokio::time::sleep(Duration::from_millis(800)).await;
    assert!(read_by(&h, &r, FR_START).is_empty());
    // « Reprendre » for one, then all.
    re.crash_resume(Some(&a)).unwrap();
    until("a resumed", || state_of(&re, &a) == Some(State::Resumed)).await;
    assert_eq!(state_of(&re, &b), Some(State::Manual));
    re.crash_resume(None).unwrap();
    until("b resumed", || state_of(&re, &b) == Some(State::Resumed)).await;
    // « Repris » once the message is on its harness's input; the fake CLI logs it once it read it.
    until("both told", || read_by(&h, &r, FR_START).len() >= 2).await;
    assert_eq!(read_by(&h, &r, FR_START).len(), 2);
}

#[tokio::test]
async fn with_the_setting_off_nothing_goes_on_by_itself() {
    let h = harness("crash-off");
    let (p, r) = h.project(false).await;
    let a = worked(&h, &p.id).await;
    h.set_settings(|s| s.resume_after_crash = false);
    h.core
        .send_message(&a, "slow 30s".into(), vec![])
        .await
        .unwrap();
    h.wait("its turn running", |h| {
        h.agent(&a).status == AgentStatus::Running
    })
    .await;
    let (re, _app) = brutal_restart(&h);
    assert!(!re.settings.read().resume_after_crash);
    re.recover_after_crash();
    let notice = re.crash_notice().unwrap();
    assert!(!notice.auto && !notice.looped);
    assert_eq!(state_of(&re, &a), Some(State::Manual));
    tokio::time::sleep(Duration::from_millis(800)).await;
    assert!(read_by(&h, &r, FR_START).is_empty());
    re.crash_resume(Some(&a)).unwrap();
    until("resumed", || state_of(&re, &a) == Some(State::Resumed)).await;
}

#[tokio::test]
async fn an_agent_of_opencode_a_plugin_harness_goes_on_on_its_session() {
    let h = harness("crash-opencode");
    let (p, _) = h.project(false).await;
    h.set_settings(|s| {
        s.accounts.push(Account {
            id: "principal-opencode".into(),
            name: "Principal".into(),
            engine: EngineId::OPENCODE,
            claude_path: crate::engine::fake_opencode(),
            active: true,
            ..Default::default()
        });
    });
    let id = h
        .core
        .create_agent_with(
            &p.id,
            AgentOptions {
                engine: Some(EngineId::OPENCODE),
                ..Default::default()
            },
        )
        .await
        .unwrap()
        .meta
        .id;
    h.wait("its session", |h| h.agent(&id).session_id.is_some())
        .await;
    h.turn(&id, "Bonjour").await;
    let session = h.agent(&id).session_id.clone();
    h.core.save_now();
    h.core
        .send_message(&id, "lent".into(), vec![])
        .await
        .unwrap();
    // Running for an instant only: its command soon asks for the user's leave.
    h.wait("its turn under way", |h| h.agent(&id).status.is_active())
        .await;
    let (re, _app) = brutal_restart(&h);
    re.recover_after_crash();
    let items = |re: &Core| re.agent(&id).unwrap().lock().conv.items();
    until("its message and an answer to it", || {
        let items = items(&re);
        let at = items.iter().rposition(|i| {
            i["kind"] == "user" && i["text"].as_str().unwrap_or_default().starts_with(FR_START)
        });
        at.is_some_and(|at| items[at..].iter().any(|i| i["kind"] == "text"))
    })
    .await;
    until("resumed", || state_of(&re, &id) == Some(State::Resumed)).await;
    assert_eq!(re.agent(&id).unwrap().lock().meta.session_id, session);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_in_its_terminal_view_has_its_interface_started_again_in_the_background() {
    let h = harness("crash-terminal");
    let (p, _) = h.project(false).await;
    crate::core_tests::second_account(&h);
    let id = crate::core_tests::agent_on(&h, &p, "pro").await.id;
    h.core.set_agent_view(&id, true).await.unwrap();
    h.core.start_interface_with(&id, true).await.unwrap();
    h.wait("its interface ready", |h| {
        h.core.agent(&id).unwrap().lock().interface_ready()
    })
    .await;
    h.core
        .send_message(&id, "lent".into(), vec![])
        .await
        .unwrap();
    h.wait("its turn running", |h| h.agent(&id).status.is_active())
        .await;
    h.core.save_now();
    let (re, _app) = brutal_restart(&h);
    re.recover_after_crash();
    until("its entry settled", || {
        matches!(state_of(&re, &id), Some(State::Resumed | State::Failed))
    })
    .await;
    let e = entry(&re, &id).unwrap();
    assert_eq!(e.state, State::Resumed, "{:?}", e.note);
    assert!(e.terminal);
    assert!(
        re.agent(&id).unwrap().lock().tui.is_some(),
        "its interface runs"
    );
    re.stop_for_good();
}
