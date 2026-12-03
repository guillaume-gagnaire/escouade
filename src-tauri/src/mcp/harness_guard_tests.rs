//! The harness, the model, the effort and the account a tool chooses (ESC-13) go through the guards of the 2.3 as the
//! window's do (ESC-38): the policies of the device (a managed device's included) and of the project's team, the
//! accounts and the harnesses of a private project, the tickets of a team's project. A choice they refuse is refused
//! with who refuses it, nothing is written, and list_projects puts the harness in `harnessesRefused`.

use super::harness_choice_tests::{codex_account, ids, known_models};
use super::private_tests::make_private;
use super::tools_tests::{external, project, put, read, refused, ticket, Client};
use crate::core_tests::{harness, Harness};
use crate::engine::Engine;
use crate::locks::{Managed, TeamPolicies, ACCOUNT_RESERVATION, HARNESSES, MAX_EFFORT, MODELS};
use crate::model::*;
use serde_json::{json, Value};

/// The policies `pairs` imposed by the device (rank 6, a managed device's), or by the team « Acme » of the project `p`
/// (rank 5): who imposes them, as the refusals say it.
fn impose(h: &Harness, p: &Project, team: bool, pairs: &[(&str, Value)]) -> &'static str {
    let pairs: Vec<(String, Value)> = pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), v.clone()))
        .collect();
    if team {
        h.core
            .projects
            .write()
            .iter_mut()
            .find(|x| x.id == p.id)
            .unwrap()
            .team = Some("acme".into());
        h.core.set_team_policies(Some(TeamPolicies {
            id: "acme".into(),
            team: "Acme".into(),
            signed: None,
            recommended: Default::default(),
            enforced: pairs.into_iter().collect(),
        }));
        "par l’équipe Acme"
    } else {
        h.core.set_managed(Managed {
            values: pairs
                .into_iter()
                .map(|(k, v)| (k, (v, "the machine's policy".to_owned())))
                .collect(),
            warnings: Vec::new(),
        });
        "par la stratégie de ce poste"
    }
}

/// The row of list_projects of the project `p`.
async fn row_of(c: &Client, p: &Project) -> Value {
    read(c, "list_projects", json!({}))
        .await
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == p.id.as_str())
        .cloned()
        .unwrap()
}

/// The entry of `harnessesRefused` of `id` in `row`.
fn refused_entry(row: &Value, id: &str) -> Value {
    row["harnessesRefused"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("{id} not refused: {row}"))
}

/// A harness the policies of the device or of the project's team do not allow: in `harnessesRefused` with who imposes
/// it, and refused by the four tools that choose one (and by an account of it), with the same words; nothing written.
#[tokio::test]
async fn a_harness_the_policies_do_not_allow_is_refused_by_the_tools_and_listed_with_who_imposes_it(
) {
    for team in [false, true] {
        let h = harness(&format!("esc38-harness-policies-{team}"));
        let p = project(&h).await;
        known_models(&h);
        codex_account(&h, "codex-work", "Codex").await;
        let t = put(&h, ticket(&p, "DEM-1", "À faire", Column::Todo, 1));
        let c = external(&h).await;
        // Before: both may be chosen.
        assert_eq!(ids(&row_of(&c, &p).await["harnesses"]), ["claude", "codex"]);
        let says = impose(&h, &p, team, &[(HARNESSES, json!(["claude"]))]);
        let row = row_of(&c, &p).await;
        assert_eq!(ids(&row["harnesses"]), ["claude"], "{row}");
        let why = refused_entry(&row, "codex")["why"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(why.contains(says), "{why}");
        let before = h.core.tickets.read().len();
        for (tool, args) in [
            (
                "create_ticket",
                json!({ "project": p.id, "title": "x", "harness": "codex" }),
            ),
            (
                "create_ticket",
                json!({ "project": p.id, "title": "x", "account": "codex-work" }),
            ),
            (
                "update_ticket",
                json!({ "ticket": "DEM-1", "harness": "codex" }),
            ),
            (
                "start_ticket",
                json!({ "ticket": "DEM-1", "harness": "codex" }),
            ),
            (
                "create_agent",
                json!({ "project": p.id, "message": "x", "harness": "codex" }),
            ),
        ] {
            let said = refused(&c, tool, args.clone()).await;
            assert!(said.contains(says), "{tool} {args}: {said}");
        }
        assert_eq!(h.core.tickets.read().len(), before, "nothing made");
        let kept = h.ticket(&t.id);
        assert_eq!(
            (kept.engine, kept.column),
            (None, Column::Todo),
            "the ticket kept"
        );
        assert!(h.core.project_agents(&p.id).is_empty(), "no agent made");
        // The one allowed still goes.
        let v = read(
            &c,
            "create_ticket",
            json!({ "project": p.id, "title": "Sur Claude", "harness": "claude" }),
        )
        .await;
        assert_eq!(v["harness"], "claude");
        c.cancel().await.unwrap();
        h.core.mcp.stop();
    }
}

/// A model or an effort the policies of the device or of the team do not allow is refused by the ticket's tools with
/// who imposes it, as create_agent refuses it (ESC-520); list_projects offers only those they leave.
#[tokio::test]
async fn a_model_or_an_effort_the_policies_do_not_allow_is_refused_for_a_ticket_and_not_offered() {
    for team in [false, true] {
        let h = harness(&format!("esc38-model-policies-{team}"));
        let p = project(&h).await;
        known_models(&h);
        put(&h, ticket(&p, "DEM-1", "À faire", Column::Todo, 1));
        let c = external(&h).await;
        let says = impose(
            &h,
            &p,
            team,
            &[
                (MAX_EFFORT, json!("medium")),
                (MODELS, json!({ "claude": ["sonnet", "haiku"] })),
            ],
        );
        let claude = row_of(&c, &p).await["harnesses"][0].clone();
        assert_eq!(claude["id"], "claude");
        let models = claude["models"].to_string();
        assert!(
            models.contains("sonnet") && !models.contains("opus"),
            "{claude}"
        );
        let efforts = claude["efforts"].to_string();
        assert!(
            efforts.contains("medium") && !efforts.contains("high"),
            "{claude}"
        );
        let before = h.core.tickets.read().len();
        for (tool, args, what) in [
            (
                "create_ticket",
                json!({ "project": p.id, "title": "x", "model": "opus" }),
                "« opus »",
            ),
            (
                "create_ticket",
                json!({ "project": p.id, "title": "x", "harness": "claude", "effort": "high" }),
                "« high » dépasse « medium »",
            ),
            (
                "update_ticket",
                json!({ "ticket": "DEM-1", "model": "opus" }),
                "« opus »",
            ),
            (
                "update_ticket",
                json!({ "ticket": "DEM-1", "effort": "max" }),
                "« max » dépasse « medium »",
            ),
            (
                "start_ticket",
                json!({ "ticket": "DEM-1", "model": "opus" }),
                "« opus »",
            ),
        ] {
            let said = refused(&c, tool, args.clone()).await;
            assert!(
                said.contains(what) && said.contains(says),
                "{tool} {args}: {said}"
            );
        }
        assert_eq!(h.core.tickets.read().len(), before, "nothing made");
        let kept = h
            .core
            .tickets
            .read()
            .iter()
            .find(|t| t.key == "DEM-1")
            .cloned()
            .unwrap();
        assert_eq!(
            (kept.model.as_str(), kept.effort.as_str(), kept.column),
            ("", "", Column::Todo)
        );
        // Within them: set as asked.
        let v = read(
            &c,
            "create_ticket",
            json!({ "project": p.id, "title": "Permis", "model": "haiku", "effort": "low" }),
        )
        .await;
        assert_eq!(
            (&v["model"], &v["effort"]),
            (&json!("haiku"), &json!("low"))
        );
        c.cancel().await.unwrap();
        h.core.mcp.stop();
    }
}

/// A private project keeps its own accounts and its harnesses turned on by the user alone: a harness not turned on
/// for it is refused and listed with why; an account it shares with other projects is refused; and while a managed
/// device requires an account reserved to it (`accounts.reservation`), a harness of which it has none is refused and
/// listed, an account shared refused, with who imposes it.
#[tokio::test]
async fn a_private_project_keeps_its_own_accounts_and_its_harnesses_and_the_reservation_a_device_imposes(
) {
    let h = harness("esc38-private");
    let p = project(&h).await;
    known_models(&h);
    codex_account(&h, "codex-work", "Codex").await;
    let own = h.dir.join("claude-own");
    std::fs::create_dir_all(&own).unwrap();
    h.set_settings(|s| {
        s.accounts.push(Account {
            id: "own".into(),
            name: "Own".into(),
            config_dir: own.to_string_lossy().into(),
            active: true,
            projects: vec![p.id.clone()],
            ..Default::default()
        })
    });
    let p = make_private(&h, &p);
    // Claude Code turned on for it by the user; Codex not.
    h.core.enable_harness_in(&p.id, EngineId::CLAUDE).unwrap();
    let c = external(&h).await;
    let row = row_of(&c, &p).await;
    assert_eq!(ids(&row["harnesses"]), ["claude"], "{row}");
    // Its own accounts alone are offered.
    assert_eq!(
        row["harnesses"][0]["accounts"],
        json!([{ "id": "own", "name": "Own" }]),
        "{row}"
    );
    let off = refused_entry(&row, "codex");
    assert!(
        off["why"]
            .as_str()
            .unwrap()
            .contains("n’est pas activé pour ce projet privé"),
        "{off}"
    );
    let said = refused(
        &c,
        "create_ticket",
        json!({ "project": p.id, "title": "x", "harness": "codex" }),
    )
    .await;
    assert!(
        said.contains("n’est pas activé pour ce projet privé"),
        "{said}"
    );
    // An account it shares with the other projects: refused, said so.
    let said = refused(
        &c,
        "create_ticket",
        json!({ "project": p.id, "title": "x", "harness": "claude", "account": "principal" }),
    )
    .await;
    assert!(said.contains("n’utilise que ses propres comptes"), "{said}");
    // Its own: set.
    let v = read(
        &c,
        "create_ticket",
        json!({ "project": p.id, "title": "Le sien", "harness": "claude", "account": "own" }),
    )
    .await;
    assert_eq!(v["harness"], "claude");

    // Codex turned on by the user, then an account reserved to it alone required by the managed device: Codex, of which
    // it has none, is refused and listed with who imposes it.
    h.core.enable_harness_in(&p.id, EngineId::CODEX).unwrap();
    assert_eq!(ids(&row_of(&c, &p).await["harnesses"]), ["claude", "codex"]);
    let says = impose(&h, &p, false, &[(ACCOUNT_RESERVATION, json!("required"))]);
    let row = row_of(&c, &p).await;
    assert_eq!(ids(&row["harnesses"]), ["claude"], "{row}");
    let why = refused_entry(&row, "codex")["why"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(
        why.contains("accounts.reservation") && why.contains(says),
        "{why}"
    );
    let before = h.core.tickets.read().len();
    for (tool, args) in [
        (
            "create_ticket",
            json!({ "project": p.id, "title": "x", "harness": "codex" }),
        ),
        (
            "create_agent",
            json!({ "project": p.id, "message": "x", "harness": "codex" }),
        ),
        (
            "create_agent",
            json!({ "project": p.id, "message": "x", "account": "principal" }),
        ),
    ] {
        let said = refused(&c, tool, args.clone()).await;
        assert!(
            said.contains("accounts.reservation")
                || said.contains("n’utilise que ses propres comptes"),
            "{tool} {args}: {said}"
        );
    }
    assert_eq!(h.core.tickets.read().len(), before, "nothing made");
    c.cancel().await.unwrap();
    h.core.mcp.stop();
}

/// The harness of a ticket of a team's Kanban (TS-6) is this machine's choice, as its account, its model and its
/// effort are: it never goes to the team's journal (`teamboard::SHARED_FIELDS`), and a teammate's machine starts it on
/// its own. A ticket a teammate holds is refused with their name before any harness is set; the policies imposed by
/// the team judge the choice (above).
#[tokio::test]
async fn the_harness_of_a_team_ticket_stays_on_this_machine_and_a_held_one_is_refused_with_its_holder(
) {
    let h = harness("esc38-team-ticket");
    let p = project(&h).await;
    known_models(&h);
    codex_account(&h, "codex-work", "Codex").await;
    let mut held = ticket(&p, "DEM-2", "Tenu", Column::Todo, 2);
    held.team = Some(TeamTicket {
        object: "00".repeat(16),
        holder: Some(TeamHolder {
            name: "Alice".into(),
            device: "ab".repeat(16),
            ..Default::default()
        }),
        ..Default::default()
    });
    let held = put(&h, held);
    let mine = put(&h, ticket(&p, "DEM-1", "Le mien", Column::Todo, 1));
    let c = external(&h).await;
    let said = refused(
        &c,
        "start_ticket",
        json!({ "ticket": "DEM-2", "harness": "codex" }),
    )
    .await;
    assert!(said.contains("Alice"), "{said}");
    assert_eq!(h.ticket(&held.id).engine, None, "the holder's ticket kept");
    // Set on this machine: the ticket has it, the fields shared with the team do not.
    let v = read(
        &c,
        "update_ticket",
        json!({ "ticket": "DEM-1", "harness": "codex" }),
    )
    .await;
    assert_eq!(v["harness"], "codex");
    let t = h.ticket(&mine.id);
    assert_eq!(t.engine, Some(EngineId::CODEX));
    let shared = crate::teamboard::fields_of(&t);
    for local in ["engine", "harness", "account", "model", "effort"] {
        assert!(!shared.contains_key(local), "{local} shared: {shared:?}");
        assert!(!crate::teamboard::SHARED_FIELDS.contains(&local));
    }
    c.cancel().await.unwrap();
    h.core.mcp.stop();
}

/// The harnesses that plugins bring (those of the 2.3 that the app does not have written in) are listed as the others,
/// allowed or refused with why: each harness of the registry is in one list or the other.
#[tokio::test]
async fn every_harness_of_the_registry_plugins_included_is_listed_allowed_or_refused() {
    let h = harness("esc38-registry");
    let p = project(&h).await;
    known_models(&h);
    // A harness a plugin describes (the generic ACP plugin's fake), in the registry as the app has it.
    let (_rt, acp) = crate::plugins_acp_tests::fake("esc38-registry");
    let added = acp.id().as_str().to_string();
    let c = external(&h).await;
    let row = row_of(&c, &p).await;
    let mut listed = ids(&row["harnesses"]);
    listed.extend(ids(&row["harnessesRefused"]));
    for e in crate::engine::registry::all() {
        assert!(
            listed.iter().any(|id| id == e.id().as_str()),
            "{} not listed: {row}",
            e.id()
        );
    }
    assert!(
        listed.contains(&added),
        "the plugin's harness {added} not listed: {row}"
    );
    c.cancel().await.unwrap();
    h.core.mcp.stop();
}

/// A harness the policies take out, chosen for a ticket by the window or a client of the remote API (`ticket_create`,
/// `TicketDraft::engine`): the core refuses it with who imposes it, as `ticket_update` does (TS-11).
#[tokio::test]
async fn the_core_refuses_a_new_ticket_on_a_harness_the_policies_take_out() {
    let h = harness("esc38-core-create");
    let p = project(&h).await;
    let says = impose(&h, &p, false, &[(HARNESSES, json!(["claude"]))]);
    let draft = |engine: Option<EngineId>| crate::tickets::TicketDraft {
        title: "x".into(),
        engine: Some(engine),
        ..Default::default()
    };
    let e = h
        .core
        .ticket_create(&p.id, draft(Some(EngineId::CODEX)))
        .await
        .unwrap_err();
    assert!(e.to_string().contains(says), "{e:#}");
    // The project's (Some(None)) and Claude Code: made.
    h.core.ticket_create(&p.id, draft(None)).await.unwrap();
    h.core
        .ticket_create(&p.id, draft(Some(EngineId::CLAUDE)))
        .await
        .unwrap();
}
