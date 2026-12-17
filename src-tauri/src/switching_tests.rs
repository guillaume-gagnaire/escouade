//! « Changer de compte à » (ESC-148), run by the core on the fake CLI: an agent whose account
//! passed the threshold goes on, at the end of its turn, on another account, with its session.

use crate::core_tests::{agent_on, config_dirs, extra_account, harness, second_account, Harness};
use crate::model::*;
use crate::tickets_tests::draft;
use crate::usage::Reading;
use serde_json::json;
use std::path::{Path, PathBuf};

/// Pro then Équipe, both Claude Code accounts with a folder of their own (Principal switched off:
/// it has none in tests), « Changer de compte à » at 95 %.
pub(crate) fn pro_and_team(h: &Harness) -> (Account, Account) {
    let pro = second_account(h);
    let team = extra_account(h, "equipe", "Équipe");
    let order = ["pro", "equipe", "principal"].map(String::from);
    h.core.reorder_claude_accounts(&order).unwrap();
    h.set_settings(|s| {
        s.switch_at = 95;
        for a in s.accounts.iter_mut().filter(|a| a.id == "principal") {
            a.active = false;
        }
    });
    for a in [&pro, &team] {
        std::fs::create_dir_all(&a.config_dir).unwrap();
    }
    (pro, team)
}

/// The fake CLI of `account` tells its 5-hour window used `pct` percent (`fake-pct`), or its
/// weekly one (`fake-week-pct`), until a little later.
pub(crate) fn uses(account: &Account, file: &str, pct: u32) {
    std::fs::write(Path::new(&account.config_dir).join(file), pct.to_string()).unwrap();
}

/// `account` read as used `pct` percent of its 5-hour window, until in an hour.
pub(crate) fn read_as(h: &Harness, account: &str, pct: f64) {
    let window = RateWindow {
        pct,
        resets_at: Some(now_ms() + 3_600_000),
    };
    h.core
        .record_usage(account, Reading::claude((Some(window), None)));
}

/// `account` read as used `pct` percent of its weekly window, until in `minutes`.
fn read_week_as(h: &Harness, account: &str, pct: f64, minutes: i64) {
    let window = RateWindow {
        pct,
        resets_at: Some(now_ms() + minutes * 60_000),
    };
    h.core
        .record_usage(account, Reading::claude((None, Some(window))));
}

/// The fake CLI of `account` tells its weekly window used `pct` percent, starting again in
/// `minutes` (PR #20).
fn week_of(account: &Account, pct: u32, minutes: u32) {
    uses(account, "fake-week-pct", pct);
    uses(account, "fake-week-reset-min", minutes);
}

/// What the agent's conversation says of itself (its notices), in order.
pub(crate) fn notices(h: &Harness, id: &str) -> Vec<String> {
    h.items(id)
        .iter()
        .filter(|i| i["kind"] == "notice")
        .filter_map(|i| i["text"].as_str().map(str::to_string))
        .collect()
}

pub(crate) fn cwd(h: &Harness, id: &str) -> PathBuf {
    PathBuf::from(h.agent(id).cwd)
}

/// How many turns of the agent are over.
pub(crate) fn turns(h: &Harness, id: &str) -> usize {
    h.items(id).iter().filter(|i| i["kind"] == "turn").count()
}

/// Sends `text`, and waits for the turn it starts to be over.
pub(crate) async fn turn_over(h: &Harness, id: &str, text: &str) {
    let before = turns(h, id);
    h.core
        .send_message(id, text.to_string(), vec![])
        .await
        .unwrap();
    h.wait("turn over", |h| {
        turns(h, id) > before && !h.agent(id).status.is_active()
    })
    .await;
}

#[tokio::test]
async fn past_the_threshold_an_agent_finishes_its_turn_then_goes_on_on_another_account() {
    let h = harness("switch-at-95");
    let (p, _) = h.project(true).await;
    let (pro, team) = pro_and_team(&h);
    uses(&pro, "fake-pct", 96);
    let id = agent_on(&h, &p, "pro").await.id;
    turn_over(&h, &id, "Bonjour").await;
    // Its turn ran on Pro whole; the reading that came with its end sends it to Équipe, and its
    // process starts again there, on its session.
    h.wait("on Équipe", |h| h.agent(&id).account == "equipe")
        .await;
    h.wait("started again on Équipe", |h| {
        config_dirs(h, &cwd(h, &id)).len() == 2
    })
    .await;
    assert_eq!(
        config_dirs(&h, &cwd(&h, &id)),
        [json!(pro.config_dir), json!(team.config_dir)]
    );
    let session = h.agent(&id).session_id.unwrap();
    let resumed = &h.launch_log(&cwd(&h, &id))[1]["argv"];
    assert!(resumed
        .as_array()
        .unwrap()
        .contains(&json!(format!("--resume={session}"))));
    // Said in its conversation, by a notification, and in the window.
    let said = "L’agent passe sur le compte Équipe : Pro est à 96 % de sa fenêtre de 5 h.";
    assert_eq!(notices(&h, &id), [said]);
    // A separator in the conversation, as a handover's (2.0 design, choice 24).
    let levels: Vec<_> = h
        .items(&id)
        .iter()
        .filter(|i| i["kind"] == "notice")
        .map(|i| i["level"].clone())
        .collect();
    assert_eq!(levels, [json!("switch")]);
    // The notification goes just after the conversation's line: a loaded runner reads in between.
    h.wait("told by a notification", |h| {
        h.alerts().iter().any(|a| a.ends_with(said))
    })
    .await;
    let toast = h
        .events
        .lock()
        .iter()
        .filter(|e| e["type"] == "toast")
        .filter_map(|e| e["text"].as_str().map(str::to_string))
        .find(|t| t.contains("passe sur Équipe : Pro à 96 % de sa fenêtre de 5 h."));
    assert!(toast.is_some());
    // Its next turn runs there, and it stays there.
    turn_over(&h, &id, "Encore").await;
    let m = h.agent(&id);
    assert_eq!((m.account.as_str(), m.moved_from), ("equipe", None));
    assert_eq!(config_dirs(&h, &cwd(&h, &id)).len(), 2);
    assert_eq!(notices(&h, &id).len(), 1);
}

#[tokio::test]
async fn the_weekly_window_past_the_threshold_moves_the_agent_too() {
    let h = harness("switch-at-week");
    let (p, _) = h.project(true).await;
    let (pro, _) = pro_and_team(&h);
    uses(&pro, "fake-week-pct", 97);
    let id = agent_on(&h, &p, "pro").await.id;
    turn_over(&h, &id, "Bonjour").await;
    h.wait("on Équipe, and it says so", |h| {
        h.agent(&id).account == "equipe" && !notices(h, &id).is_empty()
    })
    .await;
    assert_eq!(
        notices(&h, &id),
        ["L’agent passe sur le compte Équipe : Pro est à 97 % de sa fenêtre hebdomadaire (au rythme actuel, 113 % à sa remise à zéro)."]
    );
}

#[tokio::test]
async fn at_the_limit_setting_nothing_moves_before_the_limit_as_before() {
    let h = harness("switch-at-limit");
    let (p, _) = h.project(true).await;
    let (pro, _) = pro_and_team(&h);
    h.set_settings(|s| s.switch_at = Settings::default().switch_at);
    uses(&pro, "fake-pct", 99);
    let id = agent_on(&h, &p, "pro").await.id;
    turn_over(&h, &id, "Bonjour").await;
    h.wait_quotas_read().await;
    assert!(!h.core.switch_if_over(&id).await);
    turn_over(&h, &id, "Encore").await;
    assert_eq!(h.agent(&id).account, "pro");
    assert_eq!(config_dirs(&h, &cwd(&h, &id)).len(), 1);
    assert!(notices(&h, &id).is_empty());
}

#[tokio::test]
async fn an_agent_waiting_for_an_answer_moves_only_once_its_turn_is_over() {
    let h = harness("switch-at-question");
    let (p, _) = h.project(true).await;
    let (pro, team) = pro_and_team(&h);
    let id = agent_on(&h, &p, "pro").await.id;
    h.core
        .send_message(&id, "Une question".into(), vec![])
        .await
        .unwrap();
    h.wait("the question", |h| {
        h.agent(&id).status == AgentStatus::Waiting
    })
    .await;
    // Pro passes the threshold while the question waits: its process holds it, nothing moves.
    uses(&pro, "fake-pct", 96);
    read_as(&h, "pro", 96.0);
    assert!(!h.core.switch_if_over(&id).await);
    assert_eq!(h.agent(&id).account, "pro");
    h.core
        .answer_question(
            &id,
            "req_question",
            json!({"Quelle base de données ?": "SQLite"}),
        )
        .unwrap();
    h.wait("on Équipe once the turn is over", |h| {
        h.agent(&id).account == "equipe"
    })
    .await;
    h.wait("started again on Équipe", |h| {
        config_dirs(h, &cwd(h, &id)).len() == 2
    })
    .await;
    assert_eq!(
        config_dirs(&h, &cwd(&h, &id)),
        [json!(pro.config_dir), json!(team.config_dir)]
    );
    // After the end of the turn that had the question.
    let items = h.items(&id);
    let turn = items.iter().position(|i| i["kind"] == "turn").unwrap();
    let notice = items.iter().position(|i| i["kind"] == "notice").unwrap();
    assert!(turn < notice, "{items:?}");
}

#[tokio::test]
async fn an_agent_with_a_task_in_the_background_moves_at_the_first_turn_without_one() {
    let h = harness("switch-at-background");
    let (p, _) = h.project(true).await;
    let (pro, _) = pro_and_team(&h);
    uses(&pro, "fake-pct", 96);
    let id = agent_on(&h, &p, "pro").await.id;
    // Its first turn leaves a command running in its process: no move then. Once the command is
    // over, Claude Code starts a turn by itself, at whose end it moves.
    h.core
        .send_message(&id, "commande de fond 2s".into(), vec![])
        .await
        .unwrap();
    // Its account changes before the notice that says it is written: the notice is waited for, not read at once.
    h.wait("on Équipe, and told", |h| {
        h.agent(&id).account == "equipe" && h.items(&id).iter().any(|i| i["kind"] == "notice")
    })
    .await;
    let items = h.items(&id);
    let done = items
        .iter()
        .position(|i| i.to_string().contains("La tâche de fond est finie"))
        .expect("the turn after the command");
    let notice = items.iter().position(|i| i["kind"] == "notice").unwrap();
    assert!(done < notice, "{items:?}");
    assert_eq!(turns(&h, &id), 2);
}

#[tokio::test]
async fn an_agent_whose_background_task_just_ended_waits_for_the_turn_claude_code_starts_on_it() {
    // ESC-522: between the end of the task and the turn Claude Code starts by itself on it, the agent is idle and runs
    // nothing; a reading of the quota that came then moved it, and its process gone, that turn was lost. Claude Code
    // takes 3 s to start it here, as on a loaded machine.
    let h = harness("switch-at-own-turn");
    let (p, _) = h.project(true).await;
    let (pro, _) = pro_and_team(&h);
    uses(&pro, "fake-pct", 96);
    uses(&pro, "fake-own-turn-ms", 3000);
    let id = agent_on(&h, &p, "pro").await.id;
    h.core
        .send_message(&id, "commande de fond 1s".into(), vec![])
        .await
        .unwrap();
    h.wait("the task over, its turn not begun", |h| {
        let tasks = h.bg_tasks(&id);
        !tasks.is_empty()
            && tasks
                .iter()
                .all(|t| t.status != crate::plan::RunStatus::Running)
            && !h.agent(&id).status.is_active()
    })
    .await;
    assert!(
        !h.core.switch_if_over(&id).await,
        "moved before the turn Claude Code owes on its task"
    );
    assert_eq!(h.agent(&id).account, "pro");
    // Its account changes before the notice that says it is written: the notice is waited for, not read at once.
    h.wait("on Équipe, and told", |h| {
        h.agent(&id).account == "equipe" && h.items(&id).iter().any(|i| i["kind"] == "notice")
    })
    .await;
    let items = h.items(&id);
    let done = items
        .iter()
        .position(|i| i.to_string().contains("La tâche de fond est finie"))
        .expect("the turn after the command");
    let notice = items.iter().position(|i| i["kind"] == "notice").unwrap();
    assert!(done < notice, "{items:?}");
}

#[tokio::test]
async fn with_no_account_under_the_threshold_the_agent_stays_and_is_told_why_once() {
    let h = harness("switch-at-none");
    let (p, _) = h.project(true).await;
    let (pro, _) = pro_and_team(&h);
    // Pro in extra usage, its window full; Équipe past the threshold too.
    std::fs::write(Path::new(&pro.config_dir).join("fake-overage"), "").unwrap();
    read_as(&h, "equipe", 97.0);
    let id = agent_on(&h, &p, "pro").await.id;
    turn_over(&h, &id, "Bonjour").await;
    let said = "Pro est à 100 % de sa fenêtre de 5 h, mais aucun autre compte Claude Code ne peut prendre l’agent (sous le seuil ou à bon rythme, connecté, servant ce projet) : il y reste. Ce compte est en usage supplémentaire, facturé à part.";
    h.wait("told why it stays", |h| notices(h, &id) == [said])
        .await;
    turn_over(&h, &id, "Encore").await;
    h.wait_quotas_read().await;
    assert!(!h.core.switch_if_over(&id).await);
    assert_eq!(h.agent(&id).account, "pro");
    assert_eq!(notices(&h, &id), [said], "told once");
    assert_eq!(config_dirs(&h, &cwd(&h, &id)).len(), 1);
}

#[tokio::test]
async fn a_private_project_never_goes_on_its_own_to_an_account_it_shares() {
    let h = harness("switch-at-private");
    let (p, _) = h.project(true).await;
    let (pro, _) = pro_and_team(&h);
    let mut project = h.core.project(&p.id).unwrap();
    project.private = true;
    project.shared_on_limit = false;
    h.core.update_project(project).unwrap();
    // Its harness turned on for it by the user (ESC-404).
    crate::harness_scope_tests::turn_on_every_harness(&h, &p.id);
    uses(&pro, "fake-pct", 96);
    let id = agent_on(&h, &p, "pro").await.id;
    turn_over(&h, &id, "Bonjour").await;
    let said = "Pro est à 96 % de sa fenêtre de 5 h, mais ce projet privé ne passe pas tout seul sur un compte qu’il partage : l’agent y reste.";
    h.wait("told why it stays", |h| notices(h, &id) == [said])
        .await;
    assert_eq!(h.agent(&id).account, "pro");
    // Équipe reserved to it alone: it goes there.
    h.set_settings(|s| {
        for a in s.accounts.iter_mut().filter(|a| a.id == "equipe") {
            a.projects = vec![p.id.clone()];
        }
    });
    turn_over(&h, &id, "Encore").await;
    h.wait("on Équipe", |h| h.agent(&id).account == "equipe")
        .await;
}

#[tokio::test]
async fn an_agent_does_not_go_back_to_the_account_it_left_before_that_one_resets() {
    let h = harness("switch-at-no-back");
    let (p, _) = h.project(true).await;
    let (pro, team) = pro_and_team(&h);
    uses(&pro, "fake-pct", 96);
    let id = agent_on(&h, &p, "pro").await.id;
    turn_over(&h, &id, "Bonjour").await;
    h.wait("on Équipe", |h| h.agent(&id).account == "equipe")
        .await;
    // Équipe passes it too while Pro still has: it stays on Équipe.
    uses(&team, "fake-pct", 97);
    turn_over(&h, &id, "Encore").await;
    h.wait("told it stays", |h| notices(h, &id).len() == 2)
        .await;
    assert_eq!(h.agent(&id).account, "equipe");
    assert!(notices(&h, &id)[1].starts_with("Équipe est à 97 %"));
    // Pro is reset: a choice again, at the next end of a turn.
    std::fs::remove_file(Path::new(&pro.config_dir).join("fake-pct")).unwrap();
    h.wait_quotas_read().await;
    read_as(&h, "pro", 5.0);
    turn_over(&h, &id, "Encore une fois").await;
    h.wait("back on Pro, and it says so", |h| {
        h.agent(&id).account == "pro" && notices(h, &id).len() > 2
    })
    .await;
    assert_eq!(
        notices(&h, &id)[2],
        "L’agent passe sur le compte Pro : Équipe est à 97 % de sa fenêtre de 5 h."
    );
}

#[tokio::test]
async fn a_tickets_agent_past_the_threshold_goes_on_on_another_account_after_its_turn() {
    let h = harness("switch-at-ticket");
    let (p, _) = h.project(false).await;
    let (pro, team) = pro_and_team(&h);
    uses(&pro, "fake-pct", 96);
    let t = h
        .core
        .ticket_create(&p.id, draft("Un [ok]", &[], 5))
        .await
        .unwrap();
    h.wait_ticket(&t.id, "to test", |t| t.column == Column::Review)
        .await;
    h.wait("on Équipe", |h| h.agent_of(&t.id).account == "equipe")
        .await;
    let cwd = h.worktree_of(&t.id);
    h.wait("started again on Équipe", |h| {
        config_dirs(h, &cwd).len() == 2
    })
    .await;
    assert_eq!(
        config_dirs(&h, &cwd),
        [json!(pro.config_dir), json!(team.config_dir)]
    );
    assert_eq!(h.ticket(&t.id).blocked, None);
}

#[tokio::test]
async fn new_agents_go_to_another_account_past_the_threshold() {
    let h = harness("switch-at-new");
    let (p, _) = h.project(false).await;
    pro_and_team(&h);
    read_as(&h, "pro", 96.0);
    assert_eq!(
        h.core.account_for_new(&p.id, EngineId::CLAUDE).unwrap(),
        "equipe"
    );
    // At the limit, as before: Pro takes them until « Pause au-delà du quota ».
    h.set_settings(|s| s.switch_at = 100);
    assert_eq!(
        h.core.account_for_new(&p.id, EngineId::CLAUDE).unwrap(),
        "pro"
    );
}

#[tokio::test]
async fn a_ticket_set_on_its_account_stays_there_past_the_threshold_and_is_told_why() {
    // ESC-153: « Compte » set on Pro, its agent never leaves it on its own.
    let h = harness("switch-at-pinned");
    let (p, _) = h.project(false).await;
    let (pro, _) = pro_and_team(&h);
    uses(&pro, "fake-pct", 96);
    let t = h
        .core
        .ticket_create(
            &p.id,
            crate::tickets::TicketDraft {
                account: Some("pro".into()),
                ..draft("Un [ok]", &[], 5)
            },
        )
        .await
        .unwrap();
    h.wait_ticket(&t.id, "to test", |t| t.column == Column::Review)
        .await;
    let id = h.ticket(&t.id).agent_id.unwrap();
    let said = "Pro est à 96 % de sa fenêtre de 5 h, mais le ticket de l’agent est fixé sur ce compte : il y reste.";
    h.wait("told why it stays", |h| notices(h, &id) == [said])
        .await;
    assert!(!h.core.switch_if_over(&id).await);
    assert_eq!(h.agent(&id).account, "pro");
    assert_eq!(config_dirs(&h, &h.worktree_of(&t.id)).len(), 1);
}

const TWO_DAYS_GONE: u32 = 5 * 24 * 60;
const TWO_DAYS_LEFT: u32 = 2 * 24 * 60;

#[tokio::test]
async fn a_week_at_88_percent_that_starts_again_in_3_hours_moves_nobody() {
    // PR #20: past the threshold in percent, but at 88 % with 3 h left the week is on pace: the
    // agent stays, and new agents still go there.
    let h = harness("switch-at-week-on-pace");
    let (p, _) = h.project(true).await;
    let (pro, _) = pro_and_team(&h);
    h.set_settings(|s| s.switch_at = 80);
    week_of(&pro, 88, 180);
    let id = agent_on(&h, &p, "pro").await.id;
    turn_over(&h, &id, "Bonjour").await;
    h.wait_quotas_read().await;
    assert!(!h.core.switch_if_over(&id).await);
    turn_over(&h, &id, "Encore").await;
    assert_eq!(h.agent(&id).account, "pro");
    assert_eq!(config_dirs(&h, &cwd(&h, &id)).len(), 1);
    assert!(notices(&h, &id).is_empty());
    assert_eq!(
        h.core.account_for_new(&p.id, EngineId::CLAUDE).unwrap(),
        "pro"
    );
}

#[tokio::test]
async fn a_week_that_would_not_last_moves_the_agent_at_the_threshold_and_says_the_pace() {
    let h = harness("switch-at-week-behind");
    let (p, _) = h.project(true).await;
    let (pro, _) = pro_and_team(&h);
    h.set_settings(|s| s.switch_at = 80);
    // 85 % of the week with 2 days left: 119 % at the reset.
    week_of(&pro, 85, TWO_DAYS_LEFT);
    let id = agent_on(&h, &p, "pro").await.id;
    turn_over(&h, &id, "Bonjour").await;
    h.wait("on Équipe, and it says so", |h| {
        h.agent(&id).account == "equipe" && !notices(h, &id).is_empty()
    })
    .await;
    let said = "L’agent passe sur le compte Équipe : Pro est à 85 % de sa fenêtre hebdomadaire (au rythme actuel, 119 % à sa remise à zéro).";
    assert_eq!(notices(&h, &id), [said]);
    // The notification goes just after the conversation's line: a loaded runner reads in between.
    h.wait("told by a notification", |h| {
        h.alerts().iter().any(|a| a.ends_with(said))
    })
    .await;
}

#[tokio::test]
async fn under_the_threshold_a_bad_pace_only_moves_the_new_agents() {
    let h = harness("switch-at-pace-under");
    let (p, _) = h.project(true).await;
    let (pro, _) = pro_and_team(&h);
    week_of(&pro, 60, TWO_DAYS_GONE);
    let id = agent_on(&h, &p, "pro").await.id;
    turn_over(&h, &id, "Bonjour").await;
    h.wait_quotas_read().await;
    assert!(!h.core.switch_if_over(&id).await);
    assert_eq!(h.agent(&id).account, "pro");
    assert_eq!(
        h.core.account_for_new(&p.id, EngineId::CLAUDE).unwrap(),
        "equipe"
    );
}

#[tokio::test]
async fn at_the_limit_setting_new_agents_follow_the_pace_and_a_running_agent_stays() {
    let h = harness("switch-at-limit-pace");
    let (p, _) = h.project(true).await;
    let (pro, _) = pro_and_team(&h);
    h.set_settings(|s| s.switch_at = 100);
    week_of(&pro, 60, TWO_DAYS_GONE);
    let id = agent_on(&h, &p, "pro").await.id;
    turn_over(&h, &id, "Bonjour").await;
    h.wait_quotas_read().await;
    // The choice of new agents (and tickets) is the rule, whatever « Changer de compte à »…
    assert_eq!(
        h.core.account_for_new(&p.id, EngineId::CLAUDE).unwrap(),
        "equipe"
    );
    // … and a running agent does not move before the limit.
    assert!(!h.core.switch_if_over(&id).await);
    turn_over(&h, &id, "Encore").await;
    assert_eq!(h.agent(&id).account, "pro");
    assert!(notices(&h, &id).is_empty());
}

#[tokio::test]
async fn an_account_the_agent_would_leave_at_once_is_no_target_but_a_slow_one_under_the_threshold_is(
) {
    let h = harness("switch-at-no-ping-pong");
    let (p, _) = h.project(true).await;
    let (pro, _) = pro_and_team(&h);
    h.set_settings(|s| s.switch_at = 80);
    uses(&pro, "fake-pct", 96);
    // Équipe: 85 % of its week with 2 days left, past the threshold with a bad pace (119 %): the
    // agent would leave it at once.
    read_week_as(&h, "equipe", 85.0, TWO_DAYS_LEFT.into());
    let id = agent_on(&h, &p, "pro").await.id;
    turn_over(&h, &id, "Bonjour").await;
    let said = "Pro est à 96 % de sa fenêtre de 5 h, mais aucun autre compte Claude Code ne peut prendre l’agent (sous le seuil ou à bon rythme, connecté, servant ce projet) : il y reste.";
    h.wait("told why it stays", |h| notices(h, &id) == [said])
        .await;
    assert_eq!(h.agent(&id).account, "pro");
    // 60 % at its second day: behind (210 %) but under the threshold, a place to stay.
    read_week_as(&h, "equipe", 60.0, TWO_DAYS_GONE.into());
    turn_over(&h, &id, "Encore").await;
    h.wait("on Équipe", |h| h.agent(&id).account == "equipe")
        .await;
    // And it stays there, though Pro is still full: no back and forth.
    turn_over(&h, &id, "Encore une fois").await;
    assert_eq!(h.agent(&id).account, "equipe");
    assert_eq!(notices(&h, &id).len(), 2, "{:?}", notices(&h, &id));
}

/// Pro telling Fable's week at 97 %, the others under the threshold (`fake-usage.json`, ESC-312).
fn fable_over_on(account: &Account) -> serde_json::Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../tests/fixtures/claude-usage/fable-over.json");
    let mut v: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let day = chrono::DateTime::from_timestamp_millis(now_ms() + 24 * 3_600_000)
        .unwrap()
        .to_rfc3339();
    for row in v["limits"].as_array_mut().unwrap() {
        row["resets_at"] = day.clone().into();
    }
    std::fs::write(
        Path::new(&account.config_dir).join("fake-usage.json"),
        v.to_string(),
    )
    .unwrap();
    v
}

/// An agent of `model` on `account`.
async fn agent_of_model(h: &Harness, project: &Project, account: &str, model: &str) -> String {
    h.core
        .create_agent_with(
            &project.id,
            crate::core::AgentOptions {
                account: Some(account.into()),
                model: Some(model.into()),
                ..Default::default()
            },
        )
        .await
        .unwrap()
        .meta
        .id
}

#[tokio::test]
async fn fables_week_past_the_threshold_moves_a_fable_agent_and_leaves_an_opus_one() {
    let h = harness("switch-fable");
    let (p, _) = h.project(true).await;
    let (pro, _) = pro_and_team(&h);
    let usage = fable_over_on(&pro);
    h.core.record_usage("pro", crate::usage::reading_of(&usage));
    let opus = agent_of_model(&h, &p, "pro", "opus").await;
    turn_over(&h, &opus, "Bonjour").await;
    let fable = agent_of_model(&h, &p, "pro", "fable").await;
    turn_over(&h, &fable, "Bonjour").await;
    // Its account changes first, what it says about it next.
    h.wait("Fable on Équipe, and it says so", |h| {
        h.agent(&fable).account == "equipe" && !notices(h, &fable).is_empty()
    })
    .await;
    assert_eq!(
        notices(&h, &fable),
        ["L’agent passe sur le compte Équipe : Pro est à 97 % de sa fenêtre hebdomadaire Fable (au rythme actuel, 113 % à sa remise à zéro)."]
    );
    // Opus stays: Fable's week is not its quota.
    turn_over(&h, &opus, "Encore").await;
    assert_eq!(h.agent(&opus).account, "pro");
    assert!(notices(&h, &opus).is_empty());
}

/// What `get_usage` tells while the endpoint refuses it, a 429 held for up to an hour (read in the binary of
/// Claude Code 2.1.318): the windows of the last request of this process, however old, and no `limits`.
fn seen_by_its_process(account: &Account, pct: u32, resets_at: i64) {
    let at = chrono::DateTime::from_timestamp_millis(resets_at)
        .unwrap()
        .to_rfc3339();
    let body = json!({ "five_hour": { "utilization": pct, "resets_at": at } });
    std::fs::write(
        Path::new(&account.config_dir).join("fake-usage.json"),
        body.to_string(),
    )
    .unwrap();
}

/// `turn_over`, then the quota its turn told read: Claude Code (and the fake) tell its `rate_limit_event` after the
/// `result` that ends the turn, read apart. Recorded after what a test sets next, its windows would take its place
/// (ESC-440: 37 % read instead of 63 % on the Windows runner).
async fn turn_and_its_quota_over(h: &Harness, id: &str, account: &str, text: &str) {
    let at = |h: &Harness| {
        h.core
            .usage
            .lock()
            .account(account)
            .map_or(0, |a| a.updated_at)
    };
    let before = at(h);
    turn_over(h, id, text).await;
    h.wait("its turn's quota read", |h| at(h) != before).await;
}

/// The quota of `account` over 5 hours, as read now.
fn five_hours_of(h: &Harness, account: &str) -> f64 {
    let u = h.core.usage.lock();
    u.account(account).unwrap().five_hour().unwrap().pct
}

#[tokio::test]
async fn the_minute_s_reading_asks_claude_code_as_often_as_the_endpoint() {
    let h = harness("usage-paced");
    let (p, _) = h.project(true).await;
    let (pro, _) = pro_and_team(&h);
    let id = agent_on(&h, &p, "pro").await.id;
    turn_and_its_quota_over(&h, &id, "pro", "Bonjour").await;
    let resets_at = now_ms() + 3_600_000;
    seen_by_its_process(&pro, 40, resets_at);
    h.core.read_accounts(true).await;
    assert_eq!(five_hours_of(&h, "pro"), 40.0);
    // A minute later: `get_usage` would ask the endpoint, not due for five.
    seen_by_its_process(&pro, 50, resets_at);
    h.core.read_accounts(true).await;
    assert_eq!(five_hours_of(&h, "pro"), 40.0);
    // The window asking for it reads at once.
    h.core.refresh_usage().await;
    assert_eq!(five_hours_of(&h, "pro"), 50.0);
}

#[tokio::test]
async fn a_process_at_rest_does_not_take_back_what_the_account_used() {
    let h = harness("usage-seen");
    let (p, _) = h.project(true).await;
    let (pro, _) = pro_and_team(&h);
    let id = agent_on(&h, &p, "pro").await.id;
    turn_and_its_quota_over(&h, &id, "pro", "Bonjour").await;
    let resets_at = now_ms() + 3_600_000;
    let window = RateWindow {
        pct: 63.0,
        resets_at: Some(resets_at),
    };
    h.core
        .record_usage("pro", Reading::claude((Some(window), None)));
    // The report: 37 % on the app, the account's 5 hours past that since.
    seen_by_its_process(&pro, 37, resets_at);
    h.core.refresh_usage().await;
    assert_eq!(five_hours_of(&h, "pro"), 63.0);
    // What it saw is still news when it is past what was read.
    seen_by_its_process(&pro, 80, resets_at);
    h.core.refresh_usage().await;
    assert_eq!(five_hours_of(&h, "pro"), 80.0);
}
