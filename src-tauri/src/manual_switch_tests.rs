//! Changing an agent's account by hand after its first message (the « Compte » chip,
//! `switch_agent_account`), run by the core on the fake CLI: at once when it is at rest, else as
//! soon as it is free, its session with it.

use crate::codex_tui_tests::new_codex_agent;
use crate::core_tests::{agent_on, config_dirs, extra_account, harness, Harness};
use crate::manual_switch::Switch;
use crate::model::*;
use crate::switching_tests::{cwd, notices, pro_and_team, turn_over};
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
