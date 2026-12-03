//! The harness of a ticket and of an agent chosen by the tools (ESC-13, issue #49): create_ticket, update_ticket,
//! start_ticket and create_agent take one (or auto), get_ticket, list_tickets and the answers say the one chosen and
//! the one resolved, list_projects says those a project may use with their models, efforts and accounts, and account
//! auto keeps the switch from one account of the chosen harness to another.

use super::tools_tests::{external, project, read, refused};
use crate::core_tests::{harness, Harness};
use crate::model::*;
use crate::usage::Reading;
use serde_json::{json, Value};

/// A Codex account `id` on the fake `codex`, its models read (ESC-186).
pub(super) async fn codex_account(h: &Harness, id: &str, name: &str) {
    let home = h.dir.join(id);
    std::fs::create_dir_all(&home).unwrap();
    let account = Account {
        id: id.into(),
        name: name.into(),
        engine: EngineId::CODEX,
        config_dir: home.to_string_lossy().into(),
        claude_path: crate::engine::fake_codex(),
        active: true,
        ..Default::default()
    };
    h.set_settings(|s| s.accounts.push(account));
    h.core.read_account_models(id).await;
}

/// The models of Claude Code the window offers.
pub(super) fn known_models(h: &Harness) {
    *h.core.models.write() = ["sonnet", "opus", "haiku"]
        .iter()
        .map(|m| ModelInfo {
            value: m.to_string(),
            resolved_model: format!("claude-{m}-9"),
            ..Default::default()
        })
        .collect();
}

/// Two tickets of the project may run at once.
fn two_at_once(h: &Harness, p: &Project) {
    h.core
        .projects
        .write()
        .iter_mut()
        .find(|x| x.id == p.id)
        .unwrap()
        .board
        .max_parallel = 2;
}

/// The id of the ticket `key`.
fn id_of(h: &Harness, key: &str) -> String {
    h.core
        .tickets
        .read()
        .iter()
        .find(|t| t.key == key)
        .unwrap()
        .id
        .clone()
}

/// The agent of the ticket `key`, once it has one.
async fn agent_of_key(h: &Harness, key: &str) -> AgentMeta {
    let id = id_of(h, key);
    h.wait("the ticket's agent", |h| h.ticket(&id).agent_id.is_some())
        .await;
    h.agent(&h.ticket(&id).agent_id.unwrap())
}

/// The ids of a list of objects.
pub(super) fn ids(list: &Value) -> Vec<String> {
    list.as_array()
        .unwrap()
        .iter()
        .map(|h| h["id"].as_str().unwrap().to_string())
        .collect()
}

#[tokio::test]
async fn the_four_tools_take_a_harness() {
    let h = harness("esc13-schemas");
    let c = external(&h).await;
    let tools = c.list_all_tools().await.unwrap();
    for name in [
        "create_ticket",
        "update_ticket",
        "start_ticket",
        "create_agent",
    ] {
        let t = tools.iter().find(|t| t.name == name).unwrap();
        let schema = serde_json::to_value(&t.input_schema).unwrap();
        let harness = &schema["properties"]["harness"];
        assert!(harness.is_object(), "{name}: {schema}");
        let said = harness["description"].as_str().unwrap();
        assert!(
            said.contains("auto") && said.contains("codex"),
            "{name}: {said}"
        );
        // Optional: the defaults of today stay.
        let required = schema["required"].to_string();
        assert!(!required.contains("harness"), "{name}: {required}");
    }
    c.cancel().await.unwrap();
    h.core.mcp.stop();
}

#[tokio::test]
async fn list_projects_gives_the_harnesses_a_project_may_use_and_why_the_others_are_refused() {
    let h = harness("esc13-list-projects");
    let p = project(&h).await;
    known_models(&h);
    codex_account(&h, "codex-work", "Codex").await;
    let c = external(&h).await;
    let row = read(&c, "list_projects", json!({})).await[0].clone();
    // The project's own stays as it was.
    assert_eq!(row["engine"], "claude");
    let allowed = &row["harnesses"];
    assert_eq!(ids(allowed), ["claude", "codex"], "{row}");
    let claude = &allowed[0];
    assert_eq!(claude["default"], true);
    assert_eq!(claude["name"], "Claude Code");
    assert!(claude["models"].to_string().contains("sonnet"), "{claude}");
    assert!(claude["efforts"].to_string().contains("xhigh"), "{claude}");
    assert!(
        claude["accounts"].to_string().contains("principal"),
        "{claude}"
    );
    let codex = &allowed[1];
    assert_eq!(codex["default"], false);
    assert!(
        codex["models"].to_string().contains("gpt-6-luna"),
        "{codex}"
    );
    assert!(!codex["models"].to_string().contains("sonnet"), "{codex}");
    assert_eq!(
        codex["accounts"],
        json!([{ "id": "codex-work", "name": "Codex" }])
    );
    // The others, each with why: no account of theirs, or not found.
    let refused_list = row["harnessesRefused"].as_array().unwrap();
    assert!(!refused_list.is_empty(), "{row}");
    for r in refused_list {
        assert!(!r["why"].as_str().unwrap().is_empty(), "{r}");
        assert!(!["claude", "codex"].contains(&r["id"].as_str().unwrap()));
    }
    // Turned off for the project: Codex goes to the refused, with why.
    h.core
        .set_plugin_project(crate::plugins::builtin::CODEX, &p.id, false)
        .await
        .unwrap();
    let row = read(&c, "list_projects", json!({})).await[0].clone();
    assert_eq!(ids(&row["harnesses"]), ["claude"], "{row}");
    let off = row["harnessesRefused"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == "codex")
        .cloned()
        .unwrap();
    assert!(off["why"].as_str().unwrap().contains("coupé"), "{off}");
    c.cancel().await.unwrap();
    h.core.mcp.stop();
}

/// The example of the issue #49: in a project whose default is Claude Code, a supervisor makes two independent
/// tickets, one on Claude Code with Sonnet, the other on Codex with its model, accounts on auto; it reads what each
/// is set to and launches both, with no gesture in the window. Each runs on its harness, in its own worktree.
#[tokio::test]
async fn issue_49_two_tickets_on_claude_and_codex_with_accounts_on_auto_are_launched_by_the_tools()
{
    let h = harness("esc13-issue-49");
    let p = project(&h).await;
    known_models(&h);
    codex_account(&h, "codex-work", "Codex").await;
    two_at_once(&h, &p);
    let c = external(&h).await;

    let a = read(
        &c,
        "create_ticket",
        json!({ "project": p.name, "title": "Front [ok]", "harness": "claude", "model": "sonnet", "account": "auto" }),
    )
    .await;
    let b = read(
        &c,
        "create_ticket",
        json!({ "project": p.name, "title": "Back [ok]", "harness": "codex", "model": "gpt-6-luna", "account": "auto" }),
    )
    .await;
    // Left out: the project's, as before.
    let plain = read(
        &c,
        "create_ticket",
        json!({ "project": p.name, "title": "Sans harness" }),
    )
    .await;
    for (v, harness, engine, model) in [
        (&a, "claude", "claude", "sonnet"),
        (&b, "codex", "codex", "gpt-6-luna"),
        (&plain, "auto", "claude", "auto"),
    ] {
        assert_eq!(
            (&v["harness"], &v["engine"], &v["account"], &v["model"]),
            (
                &json!(harness),
                &json!(engine),
                &json!("auto"),
                &json!(model)
            ),
            "{v}"
        );
    }
    let (ka, kb) = (
        a["key"].as_str().unwrap().to_string(),
        b["key"].as_str().unwrap().to_string(),
    );
    // The supervisor reads the assignments back.
    let rows = read(&c, "list_tickets", json!({ "project": p.id })).await;
    let said: Vec<(String, String)> = rows
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            (
                r["harness"].as_str().unwrap().to_string(),
                r["engine"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    assert_eq!(
        said,
        [("claude", "claude"), ("codex", "codex"), ("auto", "claude")]
            .map(|(x, y)| (x.to_string(), y.to_string()))
    );
    let got = read(&c, "get_ticket", json!({ "ticket": kb })).await;
    assert_eq!(
        (&got["harness"], &got["engine"]),
        (&json!("codex"), &json!("codex"))
    );

    // Both launched by the tools, each on its harness.
    let started = read(&c, "start_ticket", json!({ "ticket": ka })).await;
    assert_eq!(
        (&started["harness"], &started["engine"], &started["model"]),
        (&json!("claude"), &json!("claude"), &json!("sonnet"))
    );
    let started = read(&c, "start_ticket", json!({ "ticket": kb })).await;
    assert_eq!(
        (&started["harness"], &started["engine"], &started["model"]),
        (&json!("codex"), &json!("codex"), &json!("gpt-6-luna"))
    );
    let (agent_a, agent_b) = (agent_of_key(&h, &ka).await, agent_of_key(&h, &kb).await);
    assert_eq!(
        (
            agent_a.engine,
            agent_a.model.as_str(),
            agent_a.account.as_str()
        ),
        (EngineId::CLAUDE, "sonnet", "principal")
    );
    assert_eq!(
        (
            agent_b.engine,
            agent_b.model.as_str(),
            agent_b.account.as_str()
        ),
        (EngineId::CODEX, "gpt-6-luna", "codex-work")
    );
    // Each in a worktree of its own, on the ticket's branch.
    let (wa, wb) = (
        agent_a.worktree.clone().unwrap(),
        agent_b.worktree.clone().unwrap(),
    );
    assert_ne!(wa.path, wb.path);
    assert!(wa.branch.ends_with(&ka.to_lowercase()), "{}", wa.branch);
    assert!(wb.branch.ends_with(&kb.to_lowercase()), "{}", wb.branch);
    // Their accounts stay on auto: the ticket is set on no account, so the switch at the limit stays.
    for key in [&ka, &kb] {
        let t = h.ticket(&id_of(&h, key));
        assert_eq!(t.account, "", "{key}");
        let agent = t.agent_id.unwrap();
        assert!(!h.core.agent_pinned(&agent), "{key}");
        let v = read(&c, "get_ticket", json!({ "ticket": key })).await;
        assert_eq!(v["account"], "auto");
    }
    // And they go to review, the validation of each to come as for any ticket.
    for key in [&ka, &kb] {
        let id = id_of(&h, key);
        h.wait_ticket(&id, "to test", |t| t.column == Column::Review)
            .await;
    }
    let v = read(&c, "get_ticket", json!({ "ticket": kb })).await;
    assert_eq!(
        (&v["harness"], &v["engine"]),
        (&json!("codex"), &json!("codex"))
    );
    c.cancel().await.unwrap();
    h.core.mcp.stop();
}

#[tokio::test]
async fn a_model_an_effort_or_a_harness_that_does_not_fit_is_refused_with_why() {
    let h = harness("esc13-refusals");
    let p = project(&h).await;
    known_models(&h);
    codex_account(&h, "codex-work", "Codex").await;
    let c = external(&h).await;
    let before = h.core.tickets.read().len();

    // Unknown: those the project may use.
    let said = refused(
        &c,
        "create_ticket",
        json!({ "project": p.id, "title": "x", "harness": "emacs" }),
    )
    .await;
    assert!(
        said.contains("emacs") && said.contains("auto, claude, codex"),
        "{said}"
    );
    // A model of the other harness: the models of the one chosen.
    let said = refused(
        &c,
        "create_ticket",
        json!({ "project": p.id, "title": "x", "harness": "codex", "model": "sonnet" }),
    )
    .await;
    assert!(
        said.contains("Codex") && said.contains("gpt-6-luna"),
        "{said}"
    );
    let said = refused(
        &c,
        "create_ticket",
        json!({ "project": p.id, "title": "x", "harness": "claude", "model": "gpt-6-luna" }),
    )
    .await;
    assert!(said.contains("sonnet"), "{said}");
    // An effort the model of the harness does not take.
    let said = refused(
        &c,
        "create_ticket",
        json!({ "project": p.id, "title": "x", "harness": "codex", "model": "gpt-5.6-terra", "effort": "max" }),
    )
    .await;
    assert!(
        said.contains("Codex") && said.contains("low, medium, high"),
        "{said}"
    );
    // An account of another harness.
    let said = refused(
        &c,
        "create_ticket",
        json!({ "project": p.id, "title": "x", "harness": "claude", "account": "codex-work" }),
    )
    .await;
    assert!(said.contains("Codex"), "{said}");
    // create_agent the same.
    let said = refused(
        &c,
        "create_agent",
        json!({ "project": p.id, "message": "x", "harness": "codex", "model": "opus" }),
    )
    .await;
    assert!(said.contains("gpt-6-luna"), "{said}");
    // A harness turned off for the project: refused, with why.
    h.core
        .set_plugin_project(crate::plugins::builtin::CODEX, &p.id, false)
        .await
        .unwrap();
    for (tool, args) in [
        (
            "create_ticket",
            json!({ "project": p.id, "title": "x", "harness": "codex" }),
        ),
        (
            "create_agent",
            json!({ "project": p.id, "message": "x", "harness": "codex" }),
        ),
    ] {
        let said = refused(&c, tool, args).await;
        assert!(
            said.contains("Codex") && said.contains("coupé"),
            "{tool}: {said}"
        );
    }
    assert_eq!(h.core.tickets.read().len(), before, "nothing made");
    assert!(h.core.project_agents(&p.id).is_empty());
    c.cancel().await.unwrap();
    h.core.mcp.stop();
}

#[tokio::test]
async fn update_and_start_move_a_ticket_to_another_harness_and_back_to_auto() {
    let h = harness("esc13-update-start");
    let p = project(&h).await;
    known_models(&h);
    codex_account(&h, "codex-work", "Codex").await;
    let c = external(&h).await;
    let v = read(
        &c,
        "create_ticket",
        json!({ "project": p.id, "title": "Un [ok]", "model": "opus", "effort": "max", "account": "principal" }),
    )
    .await;
    let key = v["key"].as_str().unwrap().to_string();
    assert_eq!(
        (&v["harness"], &v["engine"]),
        (&json!("auto"), &json!("claude"))
    );
    // Nothing else given: moved to Codex, its account, model and effort of Claude Code go back to auto.
    let v = read(
        &c,
        "update_ticket",
        json!({ "ticket": key, "harness": "Codex" }),
    )
    .await;
    assert_eq!(
        (
            &v["harness"],
            &v["engine"],
            &v["account"],
            &v["model"],
            &v["effort"]
        ),
        (
            &json!("codex"),
            &json!("codex"),
            &json!("auto"),
            &json!("auto"),
            &json!("auto")
        )
    );
    // Back to auto: the project's.
    let v = read(
        &c,
        "update_ticket",
        json!({ "ticket": key, "harness": "auto" }),
    )
    .await;
    assert_eq!(
        (&v["harness"], &v["engine"]),
        (&json!("auto"), &json!("claude"))
    );
    // The same harness again keeps what it has.
    read(
        &c,
        "update_ticket",
        json!({ "ticket": key, "model": "opus" }),
    )
    .await;
    let v = read(
        &c,
        "update_ticket",
        json!({ "ticket": key, "harness": "auto" }),
    )
    .await;
    assert_eq!(v["model"], "opus");
    // Launched on Codex with its model: it is the ticket's from then on.
    let said = refused(
        &c,
        "start_ticket",
        json!({ "ticket": key, "harness": "codex", "model": "opus" }),
    )
    .await;
    assert!(said.contains("gpt-6-luna"), "{said}");
    assert_eq!(h.ticket(&id_of(&h, &key)).column, Column::Todo);
    let v = read(
        &c,
        "start_ticket",
        json!({ "ticket": key, "harness": "codex", "model": "gpt-6-luna" }),
    )
    .await;
    assert_eq!(
        (&v["harness"], &v["engine"]),
        (&json!("codex"), &json!("codex"))
    );
    let agent = agent_of_key(&h, &key).await;
    assert_eq!(
        (agent.engine, agent.account.as_str()),
        (EngineId::CODEX, "codex-work")
    );
    assert_eq!(h.ticket(&id_of(&h, &key)).engine, Some(EngineId::CODEX));
    c.cancel().await.unwrap();
    h.core.mcp.stop();
}

#[tokio::test]
async fn create_agent_runs_on_the_harness_asked_and_says_it() {
    let h = harness("esc13-create-agent");
    let p = project(&h).await;
    known_models(&h);
    codex_account(&h, "codex-work", "Codex").await;
    let c = external(&h).await;
    let v = read(
        &c,
        "create_agent",
        json!({ "project": p.id, "message": "Bonjour", "harness": "codex", "model": "gpt-6-luna" }),
    )
    .await;
    assert_eq!(
        (&v["harness"], &v["engine"], &v["model"], &v["account"]),
        (
            &json!("codex"),
            &json!("codex"),
            &json!("gpt-6-luna"),
            &json!("Codex")
        )
    );
    assert_eq!(h.agent(v["id"].as_str().unwrap()).engine, EngineId::CODEX);
    // Left out: the project's, as before.
    let v = read(
        &c,
        "create_agent",
        json!({ "project": p.id, "message": "Salut" }),
    )
    .await;
    assert_eq!(
        (&v["harness"], &v["engine"]),
        (&json!("auto"), &json!("claude"))
    );
    c.cancel().await.unwrap();
    h.core.mcp.stop();
}

/// account auto on a harness chosen: past the threshold of its first account, a ticket of Codex goes to the other
/// account of Codex; set on its account, it would wait for it (ESC-153).
#[tokio::test]
async fn account_auto_on_a_chosen_harness_keeps_the_switch_between_its_accounts() {
    let h = harness("esc13-switch");
    let p = project(&h).await;
    codex_account(&h, "codex-work", "Travail").await;
    codex_account(&h, "codex-perso", "Perso").await;
    h.set_settings(|s| s.switch_at = 95);
    let window = RateWindow {
        pct: 99.0,
        resets_at: Some(now_ms() + 3_600_000),
    };
    h.core
        .record_usage("codex-work", Reading::claude((Some(window), None)));
    let c = external(&h).await;
    let v = read(
        &c,
        "create_ticket",
        json!({ "project": p.id, "title": "Un [ok]", "harness": "codex", "account": "auto" }),
    )
    .await;
    let key = v["key"].as_str().unwrap().to_string();
    read(&c, "start_ticket", json!({ "ticket": key })).await;
    let agent = agent_of_key(&h, &key).await;
    assert_eq!(
        (agent.engine, agent.account.as_str()),
        (EngineId::CODEX, "codex-perso")
    );
    assert!(!h.core.agent_pinned(&agent.id));
    c.cancel().await.unwrap();
    h.core.mcp.stop();
}
