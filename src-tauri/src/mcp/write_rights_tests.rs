//! Where an agent writes through the server (ESC-942): in its own project, and in another one only as the squad lead
//! the user chose for that project. Out of its project an ordinary agent reads all it sees, but makes, starts, changes
//! or deletes nothing there: no ticket, no agent, no folder, no message, no memory, no spec page, no mark in the
//! user's box; it neither stops an agent there nor moves it to another account. Claude outside Escouade, the user's
//! own token, is not held by the rule.

use super::tools_tests::{
    as_agent, call, external, other_project, project, put, put_agent, read, refused, ticket,
};
use crate::core_tests::{harness, Harness};
use crate::model::*;
use serde_json::{json, Value};

/// What the refusal says, in every tool that writes.
const OWN_PROJECT: &str = "n’écrit que dans son propre projet";

/// « Chef d’escouade » of `p` set to `chef`, as the project's settings do.
fn designate(h: &Harness, p: &Project, chef: Option<&str>) {
    let mut q = h.core.project(&p.id).unwrap();
    q.chef = chef.map(str::to_string);
    h.core.update_project(q).unwrap();
}

/// The tools that write in a project, each with what it is given there: a ticket « À faire » (DEM-101), one « À tester »
/// (DEM-102), the agent `worker`, the folder « Dossier », the memory « carnet ».
fn writing(p: &Project, worker: &AgentMeta) -> Vec<(&'static str, Value)> {
    let w = worker.id.as_str();
    vec![
        (
            "create_ticket",
            json!({ "project": p.id, "title": "Nouveau" }),
        ),
        (
            "update_ticket",
            json!({ "ticket": "DEM-101", "title": "Réécrit" }),
        ),
        (
            "move_ticket",
            json!({ "ticket": "DEM-101", "position": "bottom" }),
        ),
        ("start_ticket", json!({ "ticket": "DEM-101" })),
        (
            "create_agent",
            json!({ "project": p.id, "message": "Bonjour" }),
        ),
        ("send_message", json!({ "agent": w, "text": "Bonjour" })),
        (
            "message_subagent",
            json!({ "agent": w, "subagent": "s-1", "text": "Bonjour" }),
        ),
        ("stop_background_work", json!({ "agent": w, "id": "t-1" })),
        (
            "switch_agent_account",
            json!({ "agent": w, "account": "auto" }),
        ),
        ("move_agent", json!({ "agent": w })),
        (
            "create_folder",
            json!({ "project": p.id, "name": "Autre dossier" }),
        ),
        (
            "update_folder",
            json!({ "project": p.id, "folder": "Dossier", "name": "Renommé" }),
        ),
        (
            "delete_folder",
            json!({ "project": p.id, "folder": "Dossier" }),
        ),
        (
            "write_memory",
            json!({ "project": p.id, "name": "Écrit d’ailleurs", "description": "d", "body": "b" }),
        ),
        (
            "forget_memory",
            json!({ "project": p.id, "name": "carnet" }),
        ),
        (
            "write_spec_page",
            json!({ "project": p.id, "path": "sujet/page", "body": "Texte" }),
        ),
        (
            "claim_inbox_view",
            json!({ "ticket": "DEM-102", "note": "vérification" }),
        ),
        (
            "settle_inbox_view",
            json!({ "ticket": "DEM-102", "note": "réglé" }),
        ),
        ("stop_agent", json!({ "agent": w })),
        ("delete_agent", json!({ "agent": w })),
    ]
}

/// A project with what the tools act on, the project an agent works in, and the worker of the first.
async fn scene(h: &Harness) -> (Project, Project, AgentMeta) {
    let p = project(h).await;
    let other = other_project(h, "ailleurs").await;
    put(h, ticket(&p, "DEM-101", "À faire", Column::Todo, 1));
    put(h, ticket(&p, "DEM-102", "À tester", Column::Review, 2));
    let worker = put_agent(h, &p, "ouvrier", 1);
    h.core
        .folder_create(&p.id, Some("Dossier"), &[], None, None)
        .unwrap();
    let e = external(h).await;
    read(
        &e,
        "write_memory",
        json!({ "project": p.id, "name": "carnet", "description": "d", "body": "b" }),
    )
    .await;
    e.cancel().await.unwrap();
    (p, other, worker)
}

/// What the project `p` holds that the tools could change.
fn state(h: &Harness, p: &Project) -> String {
    let tickets: Vec<Ticket> = h
        .core
        .tickets
        .read()
        .iter()
        .filter(|t| t.project_id == p.id)
        .cloned()
        .collect();
    let mut agents: Vec<String> = h
        .core
        .agents
        .read()
        .values()
        .map(|a| a.lock().meta.clone())
        .filter(|m| m.project_id == p.id)
        .map(|m| format!("{} {} {:?}", m.name, m.account, m.archived))
        .collect();
    agents.sort();
    let project = h.core.project(&p.id).unwrap();
    let memory = std::fs::read_dir(std::path::Path::new(&p.path).join(".escouade/memory"))
        .map(|d| d.count())
        .unwrap_or(0);
    let spec = std::path::Path::new(&p.path)
        .join(".escouade/spec")
        .exists();
    format!(
        "{tickets:?}\n{agents:?}\n{:?}\n{memory}\n{spec}",
        project.agent_folders
    )
}

#[tokio::test]
async fn an_agent_writes_nothing_in_a_project_it_does_not_work_in_but_reads_it() {
    let h = harness("mcp-write-elsewhere");
    let (p, other, worker) = scene(&h).await;
    let before = state(&h, &p);
    // An ordinary agent of another project; the lead of that other project, who leads that one only; whatever
    // « Les agents peuvent répondre… » says, and with a lead of the project chosen or not.
    let elsewhere = put_agent(&h, &other, "passant", 2);
    let their_lead = put_agent(&h, &other, "chef-ailleurs", 3);
    designate(&h, &other, Some(&their_lead.id));
    for chosen in [false, true] {
        if chosen {
            let lead = put_agent(&h, &p, "chef", 4);
            designate(&h, &p, Some(&lead.id));
        }
        h.core.settings.write().agents_answer = AgentsAnswer::All;
        for caller in [&elsewhere, &their_lead] {
            let c = as_agent(&h, &caller.id).await;
            for (tool, args) in writing(&p, &worker) {
                let why = refused(&c, tool, args).await;
                assert!(why.contains(OWN_PROJECT), "{tool}, {}: {why}", caller.name);
                assert!(why.contains("Réglages › Projets › Équipe"), "{tool}: {why}");
                let e = h.core.mcp.activity.entries().pop().unwrap();
                assert_eq!((e.tool.as_str(), e.outcome), (tool, "refused"));
            }
            // Reading stays open.
            for (tool, args) in [
                ("get_ticket", json!({ "ticket": "DEM-101" })),
                ("list_tickets", json!({ "project": p.id })),
                ("list_agents", json!({ "project": p.id })),
                ("read_memory", json!({ "project": p.id, "name": "carnet" })),
                (
                    "search_memory",
                    json!({ "project": p.id, "query": "carnet" }),
                ),
                ("get_board", json!({ "project": p.id })),
            ] {
                let (text, error) = call(&c, tool, args).await;
                assert!(!error, "{tool}: {text}");
            }
            c.cancel().await.unwrap();
        }
        if chosen {
            // The lead chosen afterwards is one more agent: nothing else moved.
            continue;
        }
        assert_eq!(state(&h, &p), before);
    }
    h.core.mcp.stop();
}

#[tokio::test]
async fn the_lead_of_the_project_writes_in_it_from_another_one_and_an_agent_in_its_own() {
    let h = harness("mcp-write-lead");
    let (p, other, worker) = scene(&h).await;
    // The lead the user chose for `p` works in another project.
    let lead = put_agent(&h, &other, "chef", 2);
    designate(&h, &p, Some(&lead.id));
    let c = as_agent(&h, &lead.id).await;
    for (tool, args) in writing(&p, &worker) {
        let (text, _) = call(&c, tool, args).await;
        assert!(!text.contains(OWN_PROJECT), "{tool}: {text}");
    }
    // What it wrote is there.
    let tickets = h.core.tickets.read().clone();
    assert!(tickets
        .iter()
        .any(|t| t.project_id == p.id && t.title == "Nouveau"));
    assert!(std::path::Path::new(&p.path)
        .join(".escouade/memory/ecrit-d-ailleurs.md")
        .is_file());
    assert!(std::path::Path::new(&p.path)
        .join(".escouade/spec/sujet/page.md")
        .is_file());
    c.cancel().await.unwrap();

    // An ordinary agent of `p` writes in it as before, no lead needed.
    let mate = put_agent(&h, &p, "collègue", 5);
    let c = as_agent(&h, &mate.id).await;
    let made = read(
        &c,
        "create_ticket",
        json!({ "project": p.id, "title": "Du collègue" }),
    )
    .await;
    assert_eq!(made["title"], "Du collègue");
    read(
        &c,
        "update_ticket",
        json!({ "ticket": made["id"], "title": "Changé" }),
    )
    .await;
    let v = read(
        &c,
        "write_memory",
        json!({ "name": "Du projet", "description": "d", "body": "b" }),
    )
    .await;
    assert_eq!(v["new"], true);
    c.cancel().await.unwrap();
    h.core.mcp.stop();
}

/// One link between neighbour projects (ESC-942): the squad lead of a project writes to the squad lead of another one,
/// and that alone; its message comes headed by its name and the project it comes from.
#[tokio::test]
async fn the_lead_of_a_project_writes_to_the_lead_of_another_one_and_to_none_else_there() {
    let h = harness("mcp-write-lead-to-lead");
    let (p, other, worker) = scene(&h).await;
    // The lead of `other`, and the lead of `p`, a running agent that reads its messages.
    let sender = put_agent(&h, &other, "chef-ailleurs", 2);
    designate(&h, &other, Some(&sender.id));
    let lead = h
        .core
        .create_agent_with(
            &p.id,
            crate::core::AgentOptions {
                name: Some("chef-ici".into()),
                ..Default::default()
            },
        )
        .await
        .unwrap()
        .meta;
    designate(&h, &p, Some(&lead.id));
    let ordinary = put_agent(&h, &other, "passant", 3);

    // Lead to lead: accepted, under its name and its project.
    let c = as_agent(&h, &sender.id).await;
    let v = read(
        &c,
        "send_message",
        json!({ "agent": lead.id, "text": "L’utilisateur demande la page de prix" }),
    )
    .await;
    assert_eq!(v["name"], "chef-ici");
    h.wait("the lead's turn to end", |h| {
        let m = h.agent(&lead.id);
        !m.status.is_active() && m.prompts > 0
    })
    .await;
    assert!(
        h.items(&lead.id).iter().any(|i| i["kind"] == "user"
            && i["text"]
                == "Message de chef-ailleurs, du projet « ailleurs » : L’utilisateur demande la page de prix"),
        "{:?}",
        h.items(&lead.id)
    );
    // Lead to an ordinary agent of the other project: refused.
    let why = refused(
        &c,
        "send_message",
        json!({ "agent": worker.id, "text": "Bonjour" }),
    )
    .await;
    assert!(why.contains(OWN_PROJECT), "{why}");
    // Nothing else of that project opens to it: no ticket, no memory, no stop, no account, no Kanban.
    for (tool, args) in [
        (
            "create_ticket",
            json!({ "project": p.id, "title": "Du voisin" }),
        ),
        (
            "write_memory",
            json!({ "project": p.id, "name": "Du voisin", "description": "d", "body": "b" }),
        ),
        ("stop_agent", json!({ "agent": lead.id })),
        (
            "switch_agent_account",
            json!({ "agent": lead.id, "account": "auto" }),
        ),
        ("set_board", json!({ "project": p.id, "autopilot": true })),
    ] {
        let why = refused(&c, tool, args).await;
        assert!(why.contains("chef d’escouade"), "{tool}: {why}");
    }
    assert!(!h.core.tickets.read().iter().any(|t| t.title == "Du voisin"));
    assert!(!std::path::Path::new(&p.path)
        .join(".escouade/memory/du-voisin.md")
        .exists());
    c.cancel().await.unwrap();

    // An ordinary agent to the lead of another project: refused.
    let c = as_agent(&h, &ordinary.id).await;
    let why = refused(
        &c,
        "send_message",
        json!({ "agent": lead.id, "text": "Bonjour" }),
    )
    .await;
    assert!(why.contains(OWN_PROJECT), "{why}");
    c.cancel().await.unwrap();
    h.core.mcp.stop();
}
