//! Who steers a project's Kanban through the server (ESC-934): approving, sending back, resuming, resolving a
//! conflict, dismissing a block, deleting a ticket and setting the Kanban commit the user (a merge, a push, what the
//! next agents may do). Claude outside Escouade always; among the agents, the squad lead the user chose for that
//! project alone, whatever « Les agents peuvent répondre… » says; with no lead, the user. Pausing and deleting a
//! scheduled task go through the guard of making one: an agent, in its own project only.

use super::tools_tests::{
    as_agent, call, external, link, other_project, project, put, put_agent, read, refused, ticket,
};
use crate::core_tests::{git, harness, Harness};
use crate::model::*;
use crate::tickets_tests::reviewed;
use serde_json::{json, Value};

/// The seven tools that steer a Kanban.
const STEERING: [&str; 7] = [
    "approve_ticket",
    "reject_ticket",
    "resume_ticket",
    "resolve_conflict",
    "dismiss_block",
    "delete_ticket",
    "set_board",
];

/// « Chef d’escouade » of `p` set to `chef`, as the project's settings do.
fn designate(h: &Harness, p: &Project, chef: Option<&str>) {
    let mut q = h.core.project(&p.id).unwrap();
    q.chef = chef.map(str::to_string);
    h.core.update_project(q).unwrap();
}

/// What `tool` is given for the ticket `key` of `p`.
fn args(tool: &str, p: &Project, key: &str) -> Value {
    match tool {
        "reject_ticket" => json!({ "ticket": key, "comment": "Pas bon" }),
        "set_board" => {
            json!({ "project": p.id, "mode": "auto", "action": "push", "autopilot": true })
        }
        _ => json!({ "ticket": key }),
    }
}

/// The activity log's last entry: its tool and outcome.
fn logged(h: &Harness) -> (String, &'static str) {
    let e = h.core.mcp.activity.entries().pop().unwrap();
    (e.tool, e.outcome)
}

#[tokio::test]
async fn an_agent_that_is_not_the_projects_lead_steers_none_of_its_kanban_whatever_the_answer_setting(
) {
    let h = harness("mcp-steer-refused");
    let p = project(&h).await;
    let other = other_project(&h, "autre").await;
    // A ticket to review with its own agent, blocked: every tool would act on it but for the guard.
    let t = put(&h, ticket(&p, "DEM-1", "Fichier", Column::Review, 1));
    let worker = put_agent(&h, &p, "ouvrier", 1);
    link(&h, &worker.id, &t.id);
    h.core
        .edit_ticket(&t.id, |x| {
            x.blocked = Some("Bloqué".into());
            Ok(())
        })
        .unwrap();
    let t = h.core.ticket(&t.id).unwrap();
    let board = h.core.project(&p.id).unwrap().board;
    let neighbour = put_agent(&h, &p, "voisin", 2);
    let elsewhere = put_agent(&h, &other, "ailleurs", 3);
    // The lead of another project leads that one only.
    let their_lead = put_agent(&h, &other, "chef-ailleurs", 4);
    designate(&h, &other, Some(&their_lead.id));

    // No lead chosen first: the gesture stays the user's. Then a lead chosen, who is none of them.
    for chosen in [false, true] {
        if chosen {
            let lead = put_agent(&h, &p, "chef", 5);
            designate(&h, &p, Some(&lead.id));
        }
        for setting in [AgentsAnswer::Nobody, AgentsAnswer::Chef, AgentsAnswer::All] {
            h.core.settings.write().agents_answer = setting;
            for caller in [&neighbour, &elsewhere, &their_lead] {
                let c = as_agent(&h, &caller.id).await;
                for tool in STEERING {
                    let why = refused(&c, tool, args(tool, &p, &t.key)).await;
                    assert_eq!(logged(&h), (tool.to_string(), "refused"));
                    assert!(
                        why.contains("Seul le chef d’escouade"),
                        "{tool}, {}: {why}",
                        caller.name
                    );
                    assert!(
                        why.contains("Réglages › Projets › Équipe."),
                        "{tool}: {why}"
                    );
                    if chosen {
                        assert!(why.contains("ce n’est pas toi"), "{tool}: {why}");
                    } else {
                        assert!(why.contains("Ce projet n’en a pas"), "{tool}: {why}");
                    }
                }
                c.cancel().await.unwrap();
            }
        }
    }

    // Nothing moved: the ticket, its block, the Kanban.
    assert_eq!(h.core.ticket(&t.id).unwrap(), t);
    assert_eq!(h.core.project(&p.id).unwrap().board, board);

    // Claude outside Escouade is the user's own token: it is not held by the rule.
    let e = external(&h).await;
    let v = read(&e, "dismiss_block", json!({ "ticket": t.key })).await;
    assert_eq!(v["key"], "DEM-1");
    e.cancel().await.unwrap();
    h.core.mcp.stop();
}

#[tokio::test]
async fn the_projects_lead_steers_it_as_before_and_never_sets_bypass_permissions() {
    let h = harness("mcp-steer-lead");
    let (p, r) = h.project(false).await;
    let lead = put_agent(&h, &p, "chef", 1);
    designate(&h, &p, Some(&lead.id));
    // « Personne », the default for answering requests: the lead steers all the same.
    assert_eq!(h.core.settings.read().agents_answer, AgentsAnswer::Nobody);
    let c = as_agent(&h, &lead.id).await;

    // It approves a ticket of its project: tests, merge, done, as the window's « Valider… ».
    let (t, _) = reviewed(&h, &p.id, "Fichier [ok]").await;
    let before = git(&r, &["rev-parse", "main"]);
    read(&c, "approve_ticket", json!({ "ticket": t.key })).await;
    h.wait_ticket(&t.id, "the ticket to be done", |t| t.column == Column::Done)
        .await;
    assert_eq!(
        h.core.ticket(&t.id).unwrap().outcome.as_deref(),
        Some("⤵ Mergé dans main · squash")
    );
    assert_ne!(git(&r, &["rev-parse", "main"]), before);

    // It sets the Kanban, but not past what the user alone sets.
    let v = read(
        &c,
        "set_board",
        json!({ "project": p.id, "mode": "plan", "maxParallel": 3, "autopilot": false }),
    )
    .await;
    assert_eq!(
        (
            v["mode"].as_str(),
            v["maxParallel"].as_u64(),
            v["autopilot"].as_bool()
        ),
        (Some("plan"), Some(3), Some(false))
    );
    let why = refused(
        &c,
        "set_board",
        json!({ "project": p.id, "mode": "bypassPermissions" }),
    )
    .await;
    assert!(
        why.contains("bypassPermissions se règle dans la fenêtre"),
        "{why}"
    );
    assert_eq!(h.core.project(&p.id).unwrap().board.mode, "plan");

    // The rest of its flow: each tool reaches the window's own checks, as for Claude outside Escouade.
    let todo = put(&h, ticket(&p, "DEM-7", "À faire", Column::Todo, 7));
    let e = external(&h).await;
    for tool in [
        "reject_ticket",
        "resume_ticket",
        "resolve_conflict",
        "dismiss_block",
    ] {
        let (theirs, _) = call(&e, tool, args(tool, &p, &todo.key)).await;
        let (ours, error) = call(&c, tool, args(tool, &p, &todo.key)).await;
        assert!(error, "{tool}: {ours}");
        assert_eq!(ours, theirs, "{tool}");
    }
    e.cancel().await.unwrap();
    read(&c, "delete_ticket", json!({ "ticket": todo.key })).await;
    assert!(h.core.ticket(&todo.id).is_err());

    // Its own ticket stays out of its reach, lead or not.
    let mine = put(&h, ticket(&p, "DEM-8", "Le sien", Column::Review, 8));
    link(&h, &lead.id, &mine.id);
    let why = refused(&c, "approve_ticket", json!({ "ticket": mine.key })).await;
    assert!(why.contains("ne valide pas son propre ticket"), "{why}");
    c.cancel().await.unwrap();
    h.core.mcp.stop();
}

#[tokio::test]
async fn an_agent_pauses_and_deletes_a_scheduled_task_in_its_own_project_only() {
    let h = harness("mcp-steer-scheduled");
    let mine = project(&h).await;
    let other = other_project(&h, "autre").await;
    let e = external(&h).await;
    for p in [&mine, &other] {
        read(
            &e,
            "create_scheduled_task",
            json!({ "project": p.id, "title": "Sauvegarde", "rhythm": "daily", "time": "02:00" }),
        )
        .await;
    }
    e.cancel().await.unwrap();
    let a = put_agent(&h, &mine, "Claude", 1);
    // Even the lead of the project where it works: the guard is the one of making a task.
    designate(&h, &mine, Some(&a.id));
    let c = as_agent(&h, &a.id).await;
    let theirs = |h: &Harness| {
        h.core
            .scheduled
            .read()
            .iter()
            .find(|t| t.project_id == other.id)
            .cloned()
    };
    let before = theirs(&h).unwrap();
    for (tool, extra) in [
        ("pause_scheduled_task", json!({ "paused": true })),
        ("delete_scheduled_task", json!({})),
    ] {
        let mut asked = json!({ "project": other.id, "task": "Sauvegarde" });
        asked
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        let why = refused(&c, tool, asked).await;
        assert!(why.contains("propre projet"), "{tool}: {why}");
        assert!(why.contains("ni n’en supprime"), "{tool}: {why}");
        assert_eq!(logged(&h), (tool.to_string(), "refused"));
    }
    // The other project's task is as it was.
    assert_eq!(theirs(&h), Some(before));
    // In its own project, it pauses and deletes as before.
    let v = read(
        &c,
        "pause_scheduled_task",
        json!({ "project": mine.id, "task": "Sauvegarde" }),
    )
    .await;
    assert_eq!(v["paused"], true);
    let v = read(
        &c,
        "delete_scheduled_task",
        json!({ "project": mine.id, "task": "Sauvegarde" }),
    )
    .await;
    assert_eq!(v["deleted"], true);
    c.cancel().await.unwrap();
    h.core.mcp.stop();
}
