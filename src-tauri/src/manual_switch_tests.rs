//! Changing an agent's account by hand after its first message (the « Compte » chip,
//! `switch_agent_account`), run by the core on the fake CLI: at once when it is at rest, else as
//! soon as it is free, its session with it.

use crate::codex_tui_tests::new_codex_agent;
use crate::core_tests::{agent_on, config_dirs, extra_account, harness, Harness};
use crate::manual_switch::Switch;
use crate::model::*;
use crate::switching_tests::{cwd, notices, pro_and_team, turn_over, uses};
use serde_json::json;

/// The notices of the agent that say it moved by hand.
fn asked(h: &Harness, id: &str) -> Vec<String> {
    notices(h, id)
        .into_iter()
        .filter(|n| n.contains("à ta demande"))
        .collect()
}

#[tokio::test]
async fn at_rest_the_agent_moves_at_once() {
    let h = harness("manual-at-rest");
    let (p, _) = h.project(true).await;
    let (pro, team) = pro_and_team(&h);
    let id = agent_on(&h, &p, "pro").await.id;
    turn_over(&h, &id, "Bonjour").await;
    let done = h.core.request_account(&id, "equipe").await.unwrap();
    assert_eq!(done, Switch::Done);
    let m = h.agent(&id);
    assert_eq!(m.account, "equipe");
    assert_eq!(m.pending_account, None);
    assert_eq!(m.kept_account.as_deref(), Some("equipe"));
    assert_eq!(
        notices(&h, &id),
        ["L’agent passe sur le compte Équipe, à ta demande (il était sur Pro)."]
    );
    let levels: Vec<_> = h
        .items(&id)
        .iter()
        .filter(|i| i["kind"] == "notice")
        .map(|i| i["level"].clone())
        .collect();
    assert_eq!(levels, [json!("switch")]);
    // Asked by the user: no toast.
    assert!(!h.events.lock().iter().any(|e| e["type"] == "toast"));
    // Its process started again on Équipe, on its session.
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
}

/// The end of its turn and the user's choice may look at the same request at once: one moves the agent, and its
/// conversation says so once, never that the switch is cancelled.
#[tokio::test]
async fn a_request_looked_at_twice_at_once_moves_once_and_says_so_once() {
    let h = harness("manual-twice");
    let (p, _) = h.project(true).await;
    pro_and_team(&h);
    let id = agent_on(&h, &p, "pro").await.id;
    turn_over(&h, &id, "Bonjour").await;
    h.core.agent(&id).unwrap().lock().meta.pending_account = Some("equipe".into());
    let looked = tokio::join!(
        h.core.apply_pending_account(&id, false),
        h.core.apply_pending_account(&id, false)
    );
    assert_eq!(looked, (true, true));
    let m = h.agent(&id);
    assert_eq!((m.account.as_str(), m.pending_account), ("equipe", None));
    assert_eq!(m.kept_account.as_deref(), Some("equipe"));
    assert_eq!(
        notices(&h, &id),
        ["L’agent passe sur le compte Équipe, à ta demande (il était sur Pro)."]
    );
}

#[tokio::test]
async fn choosing_the_current_account_cancels_the_request() {
    let h = harness("manual-cancel");
    let (p, _) = h.project(true).await;
    pro_and_team(&h);
    let id = agent_on(&h, &p, "pro").await.id;
    turn_over(&h, &id, "Bonjour").await;
    h.core.agent(&id).unwrap().lock().meta.pending_account = Some("equipe".into());
    let r = h.core.request_account(&id, "pro").await.unwrap();
    assert_eq!(r, Switch::Cancelled);
    let m = h.agent(&id);
    assert_eq!((m.account.as_str(), m.pending_account), ("pro", None));
    // Nothing asked, nothing to cancel.
    let r = h.core.request_account(&id, "pro").await.unwrap();
    assert_eq!(r, Switch::Unchanged);
}

#[tokio::test]
async fn auto_after_the_first_message_goes_where_a_new_agent_would() {
    let h = harness("manual-auto");
    let (p, _) = h.project(true).await;
    pro_and_team(&h);
    let id = agent_on(&h, &p, "pro").await.id;
    turn_over(&h, &id, "Bonjour").await;
    // The project prefers Équipe: a new agent of it would go there.
    let mut project = h.core.project(&p.id).unwrap();
    project.account = "equipe".into();
    h.core.update_project(project).unwrap();
    let r = h.core.request_account(&id, "").await.unwrap();
    assert_eq!(r, Switch::Done);
    let m = h.agent(&id);
    assert_eq!(m.account, "equipe");
    // « Auto » leaves the threshold's switch its say.
    assert_eq!(m.kept_account, None);
    let r = h.core.request_account(&id, "").await.unwrap();
    assert_eq!(r, Switch::Unchanged);
}

#[tokio::test]
async fn refusals_are_said_at_once() {
    let h = harness("manual-refusals");
    let (p, _) = h.project(true).await;
    pro_and_team(&h);
    let id = agent_on(&h, &p, "pro").await.id;
    turn_over(&h, &id, "Bonjour").await;
    let e = h.core.request_account(&id, "nope").await.unwrap_err();
    assert!(e.to_string().contains("introuvable"), "{e}");
    h.set_settings(|s| {
        for a in s.accounts.iter_mut().filter(|a| a.id == "equipe") {
            a.active = false;
        }
    });
    let e = h.core.request_account(&id, "equipe").await.unwrap_err();
    assert_eq!(e.to_string(), "Le compte « Équipe » est désactivé.");
    assert_eq!(h.agent(&id).pending_account, None);
}

#[tokio::test]
async fn a_harness_whose_sessions_stay_on_their_account_refuses_as_before() {
    let h = harness("manual-codex");
    let (id, _) = new_codex_agent(&h, true).await;
    extra_account(&h, "cx2", "Codex 2");
    {
        let mut s = h.core.settings.read().clone();
        for a in s.accounts.iter_mut().filter(|a| a.id == "cx2") {
            a.engine = EngineId::CODEX;
        }
        h.core.save_settings(s).unwrap();
    }
    h.core.agent(&id).unwrap().lock().meta.session_id = Some("s1".into());
    let e = h.core.set_agent_account(&id, "cx2").await.unwrap_err();
    assert_eq!(
        e.to_string(),
        "Le compte d’un agent ne change plus après son premier message."
    );
}

#[tokio::test]
async fn before_the_first_message_the_chip_works_as_before() {
    let h = harness("manual-before");
    let (p, _) = h.project(true).await;
    pro_and_team(&h);
    let id = agent_on(&h, &p, "pro").await.id;
    h.core.set_agent_account(&id, "equipe").await.unwrap();
    let m = h.agent(&id);
    assert_eq!((m.account.as_str(), m.kept_account), ("equipe", None));
    assert!(asked(&h, &id).is_empty());
}

#[tokio::test]
async fn the_chip_after_the_first_message_goes_through_the_request() {
    let h = harness("manual-chip");
    let (p, _) = h.project(true).await;
    pro_and_team(&h);
    let id = agent_on(&h, &p, "pro").await.id;
    turn_over(&h, &id, "Bonjour").await;
    h.core.set_agent_account(&id, "equipe").await.unwrap();
    assert_eq!(h.agent(&id).account, "equipe");
    assert_eq!(asked(&h, &id).len(), 1);
}

/// An agent on Pro holding a question: its turn is not over until it is answered.
async fn asking(h: &Harness, p: &Project) -> String {
    let id = agent_on(h, p, "pro").await.id;
    h.core
        .send_message(&id, "Une question".into(), vec![])
        .await
        .unwrap();
    h.wait("the question", |h| {
        h.agent(&id).status == AgentStatus::Waiting
    })
    .await;
    id
}

fn answer(h: &Harness, id: &str) {
    h.core
        .answer_question(
            id,
            "req_question",
            json!({"Quelle base de données ?": "SQLite"}),
        )
        .unwrap();
}

#[tokio::test]
async fn at_work_the_request_waits_for_the_end_of_the_turn() {
    let h = harness("manual-at-work");
    let (p, _) = h.project(true).await;
    let (pro, team) = pro_and_team(&h);
    let id = asking(&h, &p).await;
    let r = h.core.request_account(&id, "equipe").await.unwrap();
    assert_eq!(r, Switch::Pending);
    let m = h.agent(&id);
    assert_eq!(
        (m.account.as_str(), m.pending_account.as_deref()),
        ("pro", Some("equipe"))
    );
    answer(&h, &id);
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
    assert_eq!(h.agent(&id).pending_account, None);
    // After the end of the turn that had the question.
    let items = h.items(&id);
    let turn = items.iter().position(|i| i["kind"] == "turn").unwrap();
    let notice = items.iter().position(|i| i["kind"] == "notice").unwrap();
    assert!(turn < notice, "{items:?}");
}

#[tokio::test]
async fn the_last_request_of_a_turn_wins() {
    let h = harness("manual-last-wins");
    let (p, _) = h.project(true).await;
    pro_and_team(&h);
    let perso = extra_account(&h, "perso", "Perso");
    std::fs::create_dir_all(&perso.config_dir).unwrap();
    let id = asking(&h, &p).await;
    h.core.request_account(&id, "equipe").await.unwrap();
    h.core.request_account(&id, "perso").await.unwrap();
    answer(&h, &id);
    h.wait("on Perso", |h| h.agent(&id).account == "perso")
        .await;
    h.wait("started again once", |h| {
        config_dirs(h, &cwd(h, &id)).len() == 2
    })
    .await;
    assert_eq!(asked(&h, &id).len(), 1);
}

#[tokio::test]
async fn a_target_switched_off_meanwhile_cancels_the_request() {
    let h = harness("manual-target-off");
    let (p, _) = h.project(true).await;
    pro_and_team(&h);
    let id = asking(&h, &p).await;
    h.core.request_account(&id, "equipe").await.unwrap();
    h.set_settings(|s| {
        for a in s.accounts.iter_mut().filter(|a| a.id == "equipe") {
            a.active = false;
        }
    });
    answer(&h, &id);
    h.wait("the request dropped", |h| {
        h.agent(&id).pending_account.is_none()
    })
    .await;
    assert_eq!(h.agent(&id).account, "pro");
    assert!(notices(&h, &id)
        .iter()
        .any(|n| n.starts_with("Le changement de compte vers Équipe est annulé : ")));
}

#[tokio::test]
async fn it_applies_with_the_at_the_limit_setting() {
    let h = harness("manual-at-the-limit-setting");
    let (p, _) = h.project(true).await;
    pro_and_team(&h);
    h.set_settings(|s| s.switch_at = 100);
    let id = asking(&h, &p).await;
    h.core.request_account(&id, "equipe").await.unwrap();
    answer(&h, &id);
    h.wait("on Équipe", |h| h.agent(&id).account == "equipe")
        .await;
}

#[tokio::test]
async fn an_agent_stopped_by_the_limit_goes_on_at_once() {
    let h = harness("manual-limit");
    let (p, _) = h.project(true).await;
    let (_pro, _team) = crate::core_tests::pro_out_of_quota_and_team(&h);
    let id = agent_on(&h, &p, "pro").await.id;
    turn_over(&h, &id, "Bonjour la limite").await;
    h.wait("its resume planned", |h| h.agent(&id).resume_at.is_some())
        .await;
    let r = h.core.request_account(&id, "equipe").await.unwrap();
    assert_eq!(r, Switch::Done);
    let m = h.agent(&id);
    assert_eq!(
        (m.account.as_str(), m.moved_from.as_deref(), m.resume_at),
        ("equipe", Some("pro"), None)
    );
    let cwd = cwd(&h, &id);
    h.wait("the continue answered", |h| {
        h.stdin_messages(&cwd).len() == 2 && !h.agent(&id).status.is_active()
    })
    .await;
    assert_eq!(
        h.stdin_messages(&cwd).last().unwrap()["message"]["content"],
        "continue"
    );
}

#[tokio::test]
async fn a_pinned_ticket_follows_the_switch() {
    let h = harness("manual-pinned");
    let (p, _) = h.project(true).await;
    pro_and_team(&h);
    let id = asking(&h, &p).await;
    h.core.tickets.write().push(Ticket {
        id: "t-1".into(),
        project_id: p.id.clone(),
        key: "DEM-1".into(),
        column: Column::Review,
        agent_id: Some(id.clone()),
        account: "pro".into(),
        ..Default::default()
    });
    h.core.request_account(&id, "equipe").await.unwrap();
    // Kept only: the ticket stays where it is set.
    assert_eq!(h.core.ticket("t-1").unwrap().account, "pro");
    answer(&h, &id);
    h.wait("on Équipe", |h| h.agent(&id).account == "equipe")
        .await;
    assert_eq!(h.core.ticket("t-1").unwrap().account, "equipe");
}

#[tokio::test]
async fn archiving_drops_the_request() {
    let h = harness("manual-archive");
    let (p, _) = h.project(true).await;
    pro_and_team(&h);
    let id = asking(&h, &p).await;
    h.core.request_account(&id, "equipe").await.unwrap();
    h.core.archive_agent(&id, true).await.unwrap();
    assert_eq!(h.agent(&id).pending_account, None);
}

#[tokio::test]
async fn a_kept_request_is_saved_with_the_agent() {
    let h = harness("manual-saved");
    let (p, _) = h.project(true).await;
    pro_and_team(&h);
    let id = asking(&h, &p).await;
    h.core.request_account(&id, "equipe").await.unwrap();
    h.core.save_now();
    let app = tauri::test::mock_app();
    let (reloaded, _rx) = crate::core::Core::load(app.handle().clone(), h.core.data.clone());
    let meta = reloaded.agent(&id).unwrap().lock().meta.clone();
    assert_eq!(meta.pending_account.as_deref(), Some("equipe"));
}

#[tokio::test]
async fn a_chosen_account_past_the_threshold_is_kept_until_its_reset() {
    let h = harness("manual-kept");
    let (p, _) = h.project(true).await;
    let (_pro, team) = pro_and_team(&h);
    uses(&team, "fake-pct", 96);
    let id = agent_on(&h, &p, "pro").await.id;
    turn_over(&h, &id, "Bonjour").await;
    assert_eq!(
        h.core.request_account(&id, "equipe").await.unwrap(),
        Switch::Done
    );
    // Past « Changer de compte à » (95 %), but chosen by hand: it stays, and says nothing of it.
    turn_over(&h, &id, "Encore").await;
    turn_over(&h, &id, "Et encore").await;
    assert_eq!(h.agent(&id).account, "equipe");
    assert_eq!(notices(&h, &id).len(), 1);
    // Équipe reset: kept no more.
    uses(&team, "fake-pct", 10);
    turn_over(&h, &id, "Remis à zéro").await;
    h.wait("kept no more", |h| h.agent(&id).kept_account.is_none())
        .await;
    // Past the threshold again: the switch has its say once more.
    uses(&team, "fake-pct", 96);
    turn_over(&h, &id, "Encore plein").await;
    h.wait("back on Pro", |h| h.agent(&id).account == "pro")
        .await;
}

#[tokio::test]
async fn another_move_forgets_the_account_kept() {
    let h = harness("manual-kept-forgotten");
    let (p, _) = h.project(true).await;
    pro_and_team(&h);
    let id = agent_on(&h, &p, "pro").await.id;
    turn_over(&h, &id, "Bonjour").await;
    h.core.request_account(&id, "equipe").await.unwrap();
    assert_eq!(h.agent(&id).kept_account.as_deref(), Some("equipe"));
    h.core.move_session(&id, "pro").await.unwrap();
    assert_eq!(h.agent(&id).kept_account, None);
}

#[tokio::test]
async fn a_request_applied_by_a_reading_after_a_limit_still_sends_continue() {
    let h = harness("manual-limit-reading");
    let (p, _) = h.project(true).await;
    crate::core_tests::pro_out_of_quota_and_team(&h);
    // No automatic resume: nothing waits for the reset, as when it is switched off.
    h.set_settings(|s| s.auto_resume = false);
    let id = agent_on(&h, &p, "pro").await.id;
    turn_over(&h, &id, "Bonjour la limite").await;
    assert_eq!(h.agent(&id).resume_at, None);
    h.core.agent(&id).unwrap().lock().meta.pending_account = Some("equipe".into());
    // A reading of its quota comes: `switch_soon` (one may already be on its way).
    h.core.switch_if_over(&id).await;
    h.wait("on Équipe", |h| h.agent(&id).account == "equipe")
        .await;
    let m = h.agent(&id);
    assert_eq!(
        (m.account.as_str(), m.moved_from.as_deref()),
        ("equipe", Some("pro"))
    );
    let cwd = cwd(&h, &id);
    h.wait("the continue answered", |h| {
        h.stdin_messages(&cwd).len() == 2 && !h.agent(&id).status.is_active()
    })
    .await;
    assert_eq!(
        h.stdin_messages(&cwd).last().unwrap()["message"]["content"],
        "continue"
    );
}

#[tokio::test]
async fn the_account_chosen_is_kept_through_the_continue_of_a_resume() {
    let h = harness("manual-limit-kept");
    let (p, _) = h.project(true).await;
    let (_pro, team) = crate::core_tests::pro_out_of_quota_and_team(&h);
    std::fs::create_dir_all(&team.config_dir).unwrap();
    let perso = extra_account(&h, "perso", "Perso");
    std::fs::create_dir_all(&perso.config_dir).unwrap();
    // Équipe past « Changer de compte à »: chosen by hand all the same.
    h.set_settings(|s| s.switch_at = 95);
    uses(&team, "fake-pct", 96);
    crate::switching_tests::read_as(&h, "equipe", 96.0);
    let id = agent_on(&h, &p, "pro").await.id;
    turn_over(&h, &id, "Bonjour la limite").await;
    h.wait("its resume planned", |h| h.agent(&id).resume_at.is_some())
        .await;
    assert_eq!(
        h.core.request_account(&id, "equipe").await.unwrap(),
        Switch::Done
    );
    let cwd = cwd(&h, &id);
    h.wait("the continue answered", |h| {
        h.stdin_messages(&cwd).len() == 2 && !h.agent(&id).status.is_active()
    })
    .await;
    let m = h.agent(&id);
    assert_eq!(
        (m.account.as_str(), m.kept_account.as_deref()),
        ("equipe", Some("equipe"))
    );
}

#[tokio::test]
async fn a_move_that_cannot_be_done_cancels_the_request_and_says_why() {
    let h = harness("manual-cannot");
    let (p, _) = h.project(true).await;
    let (pro, _) = pro_and_team(&h);
    let id = agent_on(&h, &p, "pro").await.id;
    turn_over(&h, &id, "Bonjour").await;
    // Its session is no longer in Pro's folder: it cannot be copied, now or later.
    std::fs::remove_dir_all(&pro.config_dir).unwrap();
    std::fs::create_dir_all(&pro.config_dir).unwrap();
    let r = h.core.request_account(&id, "equipe").await.unwrap();
    assert_eq!(r, Switch::Cancelled);
    let m = h.agent(&id);
    assert_eq!((m.account.as_str(), m.pending_account), ("pro", None));
    assert!(notices(&h, &id)
        .iter()
        .any(|n| n.starts_with("Le changement de compte vers Équipe est annulé : ")));
}
