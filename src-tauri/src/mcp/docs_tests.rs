//! The spec through the tools (ESC-256, ESC-844), called by a real MCP client (rmcp's) on a test core: written, read,
//! searched and listed, nothing committed, and nothing of a private project for the agents of the others. The tools of
//! the decisions and the documents are retired (ESC-848, `retired_tests`).

use super::private_tests::make_private;
use super::tools_tests::{
    as_agent, call, external, other_project, project, put_agent, read, refused,
};
use crate::core_tests::{git, harness};
use serde_json::json;

#[tokio::test(flavor = "multi_thread")]
async fn the_spec_is_written_read_searched_and_listed_by_the_tools() {
    let h = harness("mcp-docs-spec");
    let p = project(&h).await;
    let c = external(&h).await;
    let empty = read(&c, "get_spec_tree", json!({ "project": p.name })).await;
    assert_eq!(empty["pages"], json!(0));
    assert_eq!(
        empty["branch"],
        json!(null),
        "no branch of the docs any more"
    );
    let made = read(
        &c,
        "write_spec_page",
        json!({
            "project": p.name,
            "path": "Paiement/Reçu fiscal",
            "title": "Reçu fiscal",
            "body": "Le reçu part par e-mail.\nIl est en PDF.",
            "tickets": ["ESC-1"],
            "decisions": [2],
        }),
    )
    .await;
    assert_eq!(made["path"], "paiement/recu-fiscal");
    assert_eq!(
        (
            made["created"].clone(),
            made["added"].clone(),
            made["removed"].clone()
        ),
        (json!(true), json!(2), json!(0))
    );
    // Where it lives: in the project's folder, in the repository's files.
    assert!(std::path::Path::new(&p.path)
        .join(".escouade/spec/paiement/recu-fiscal.md")
        .is_file());
    // Changed: the fields left out stay; append adds at the end.
    let more = read(
        &c,
        "write_spec_page",
        json!({ "project": p.id, "path": "paiement/recu-fiscal", "body": "Il est signé.", "append": true }),
    )
    .await;
    assert_eq!(
        (more["created"].clone(), more["added"].clone()),
        (json!(false), json!(1))
    );
    let page = read(
        &c,
        "read_spec_page",
        json!({ "project": p.id, "path": "paiement/recu-fiscal" }),
    )
    .await;
    assert_eq!(page["title"], "Reçu fiscal");
    assert_eq!(page["tickets"], json!(["ESC-1"]));
    assert_eq!(page["decisions"], json!([2]));
    assert!(page["body"]
        .as_str()
        .unwrap()
        .ends_with("Il est en PDF.\n\nIl est signé."));
    // A path with no folder goes under its subject, else under general.
    let a = read(
        &c,
        "write_spec_page",
        json!({ "project": p.id, "path": "echeances", "subject": "Paiement", "body": "Trois." }),
    )
    .await;
    let b = read(
        &c,
        "write_spec_page",
        json!({ "project": p.id, "path": "glossaire", "body": "Mots." }),
    )
    .await;
    assert_eq!(
        (a["path"].clone(), b["path"].clone()),
        (json!("paiement/echeances"), json!("general/glossaire"))
    );
    let tree = read(&c, "get_spec_tree", json!({ "project": p.id })).await;
    assert_eq!(tree["pages"], 3);
    assert_eq!(tree["subjects"][1]["name"], "paiement");
    let hits = read(
        &c,
        "search_spec",
        json!({ "project": p.id, "query": "signé reçu" }),
    )
    .await;
    assert_eq!(hits["hits"][0]["path"], "paiement/recu-fiscal");
    assert_eq!(hits["hits"].as_array().unwrap().len(), 1);
    // Refused: a new page without text, a path that leaves the folder, a page that is not there.
    let no_body = refused(
        &c,
        "write_spec_page",
        json!({ "project": p.id, "path": "a/b" }),
    )
    .await;
    assert!(no_body.contains("body"), "{no_body}");
    for bad in ["../../x", "a/../../x", "C:/x", "/abs"] {
        refused(
            &c,
            "write_spec_page",
            json!({ "project": p.id, "path": bad, "body": "x" }),
        )
        .await;
    }
    refused(
        &c,
        "read_spec_page",
        json!({ "project": p.id, "path": "paiement/rien" }),
    )
    .await;
    // The call is in the log without its text.
    let (_, tool, summary, outcome) = super::tools_tests::last_entry(&h);
    assert_eq!(tool, "read_spec_page");
    assert_ne!(outcome, "ok");
    assert!(!summary.contains("Mots"), "{summary}");
    c.cancel().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_is_committed_by_the_tools_and_a_ticket_agent_writes_in_its_own_folder() {
    let h = harness("mcp-docs-nocommit");
    let p = project(&h).await;
    let repo = std::path::Path::new(&p.path);
    let before = git(repo, &["rev-parse", "HEAD"]);
    // An agent in a folder of its own.
    let a = put_agent(&h, &p, "Alice", 1);
    let wt = h.dir.join("ticket-worktree");
    std::fs::create_dir_all(&wt).unwrap();
    h.core.agent(&a.id).unwrap().lock().meta.cwd = wt.to_string_lossy().to_string();
    let c = as_agent(&h, &a.id).await;
    read(
        &c,
        "write_spec_page",
        json!({ "project": p.id, "path": "a/b", "body": "x" }),
    )
    .await;
    // In the agent's folder; the project's folder is untouched.
    assert!(wt.join(".escouade/spec/a/b.md").is_file());
    assert!(!repo.join(".escouade").exists());
    assert_eq!(git(repo, &["rev-parse", "HEAD"]), before);
    assert_eq!(git(repo, &["log", "--oneline", "--all"]).lines().count(), 1);
    assert!(git(repo, &["status", "--porcelain"]).is_empty());
    c.cancel().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_private_project_keeps_its_docs_from_the_agents_of_the_others() {
    let h = harness("mcp-docs-private");
    let open = project(&h).await;
    let vault = other_project(&h, "Coffre").await;
    let vault = make_private(&h, &vault);
    let outsider = put_agent(&h, &open, "Alice", 1);
    let insider = put_agent(&h, &vault, "Sigrid", 2);
    // Its own agent writes and reads its docs.
    let inside = as_agent(&h, &insider.id).await;
    read(
        &inside,
        "write_spec_page",
        json!({ "project": vault.name, "path": "secret/plan", "body": "Le plan secret." }),
    )
    .await;
    assert_eq!(
        read(
            &inside,
            "search_spec",
            json!({ "project": vault.name, "query": "plan" })
        )
        .await["hits"][0]["path"],
        "secret/plan"
    );
    // The others find no such project, whatever the tool, nor a trace of what it holds.
    let outside = as_agent(&h, &outsider.id).await;
    for (tool, args) in [
        ("get_spec_tree", json!({ "project": "{}" })),
        (
            "read_spec_page",
            json!({ "project": "{}", "path": "secret/plan" }),
        ),
        ("search_spec", json!({ "project": "{}", "query": "plan" })),
        (
            "write_spec_page",
            json!({ "project": "{}", "path": "x/y", "body": "pirate" }),
        ),
    ] {
        for asked in [vault.id.clone(), vault.name.clone()] {
            let args = serde_json::from_str(&args.to_string().replace("{}", &asked)).unwrap();
            let (text, error) = call(&outside, tool, args).await;
            assert!(error, "{tool}: {text}");
            assert!(!text.contains("Le plan secret"), "{tool}: {text}");
        }
    }
    assert!(!std::path::Path::new(&vault.path)
        .join(".escouade/spec/x")
        .exists());
    // The window and Claude outside Escouade see it.
    let all = external(&h).await;
    assert_eq!(
        read(&all, "get_spec_tree", json!({ "project": vault.id })).await["pages"],
        1
    );
    inside.cancel().await.unwrap();
    outside.cancel().await.unwrap();
    all.cancel().await.unwrap();
}
