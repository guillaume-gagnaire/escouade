//! The facts of a station for its team's audit (AU-4), against the real `escouade-team-server`: Alice the
//! administrator (the emitter while the team has no machine) and Bob a member, each its own core. Nothing goes while the
//! audit is off; once Alice switches it on, a refusal of the core on Bob's project of the team goes, sealed, and Alice's
//! device takes it with Bob's signature; Bob's personal and private projects say nothing; a command goes by its program
//! and fingerprint; the trapped data of AU-1 (a project's name, a ticket's title, a token, a file's name) is in nothing
//! that leaves the station nor on the server's disk; offline, the facts wait and go once.

use serde_json::json;

use crate::locks::{Managed, MODES_KEY};
use crate::teamaudit::{self, Decider};
use crate::teamdocs_tests::{holds, pair, Side};

/// The trapped data, as AU-1's test puts it in every slot (`escouade-audit/src/tests.rs`).
const TRAPS: &[&str] = &[
    "Licorne",
    "ghp_ZEBRA0123456789abcdefghijklmnopqrstuv",
    "secret-plan.txt",
    "npm publish",
    "zebra@example.com",
];

/// A command that holds them all: what an agent may run, which goes by its program and fingerprint alone.
const COMMAND: &str = "GITHUB_TOKEN=ghp_ZEBRA0123456789abcdefghijklmnopqrstuv npm publish ./secret-plan.txt --to zebra@example.com # Licorne";

fn modes(only: &[&str]) -> Managed {
    Managed {
        values: [(
            MODES_KEY.to_owned(),
            (json!(only), "the machine's policy".to_owned()),
        )]
        .into(),
        warnings: Vec::new(),
    }
}

/// Bob's project, its mode asked to `auto` while the policy allows `plan` and `default`: refused by the core.
fn refuse_on(s: &Side, project_id: &str) {
    let mut p = s.h.core.project(project_id).unwrap();
    p.board.mode = "auto".into();
    assert!(s.h.core.update_project(p).is_err(), "refused");
}

async fn view(s: &Side, team: &str) -> escouade_team::audit::View {
    s.teams.audit_of(team).await.unwrap()
}

/// Waits for the facts sent by `s` to reach `n` (they go in the background, at the gesture).
async fn sent(s: &Side, team: &str, n: usize) -> Vec<escouade_team::audit::StationFact> {
    for _ in 0..200 {
        let v = view(s, team).await;
        if v.sent.len() >= n && v.pending == 0 {
            return v.sent;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    panic!("the facts did not go: {:?}", view(s, team).await);
}

/// Every byte that left Bob's station for these facts, before they were sealed.
fn plain(facts: &[escouade_team::audit::StationFact]) -> Vec<u8> {
    facts
        .iter()
        .flat_map(escouade_team::audit::plain_bytes)
        .collect()
}

async fn take(s: &Side, team: &str) -> escouade_team::audit::Taken {
    let shared = s.teams.team(team).unwrap();
    let mut t = shared.lock().await;
    escouade_team::audit::take(&mut t).await.unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_refusal_of_the_core_goes_sealed_once_the_audit_is_on_and_for_the_teams_space_alone() {
    let (server, alice, bob, team) = pair("audit-lock").await;
    bob.h.core.set_managed(modes(&["plan", "default"]));
    alice.teams.sync(&team).await.unwrap();
    bob.teams.sync(&team).await.unwrap();

    // Off: the refusal stays here.
    refuse_on(&bob, &bob.p.id);
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    let b = view(&bob, &team).await;
    assert!(!b.on);
    assert_eq!(
        (b.pending, b.sent.len()),
        (0, 0),
        "nothing while the audit is off"
    );

    // Alice's device (the emitter) switches it on; Bob's reads it.
    assert!(alice.teams.audit_switch(&team, true).await.unwrap().on);
    assert!(
        bob.teams.audit_switch(&team, true).await.is_err(),
        "a member does not switch it"
    );
    bob.teams.sync(&team).await.unwrap();
    assert!(view(&bob, &team).await.on, "every member sees it on");

    refuse_on(&bob, &bob.p.id);
    let facts = sent(&bob, &team, 1).await;
    assert_eq!(facts.len(), 1);
    assert_eq!(facts[0].event, "lock.refused");
    assert_eq!(facts[0].target, json!({ "keys": [MODES_KEY] }));
    assert_eq!(facts[0].detail, json!({ "via": "window" }));

    // A personal project, and a project of the team made private: nothing.
    let set = |team: Option<String>, private: bool| {
        let mut projects = bob.h.core.projects.write();
        let p = projects.iter_mut().find(|x| x.id == bob.p.id).unwrap();
        p.team = team;
        p.private = private;
    };
    set(None, false);
    refuse_on(&bob, &bob.p.id);
    set(Some(team.clone()), true);
    refuse_on(&bob, &bob.p.id);
    set(Some(team.clone()), false);
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    let b = view(&bob, &team).await;
    assert_eq!(
        (b.pending, b.sent.len()),
        (0, 1),
        "never a personal or private project"
    );

    // Alice's device takes it once, with Bob's signature.
    alice.teams.sync(&team).await.unwrap();
    let got = take(&alice, &team).await;
    assert_eq!(got.facts.len(), 1);
    assert_eq!(got.facts[0].fact.name(), "lock.refused");
    assert_eq!(
        got.facts[0].member,
        bob.teams.member_of(&team).expect("Bob's member")
    );
    // Bob's device opens nothing of it: the server refuses him the stream.
    let shared = bob.teams.team(&team).unwrap();
    let mut t = shared.lock().await;
    assert!(escouade_team::audit::take(&mut t).await.is_err());
    drop(t);

    // Switched off, the next refusal stays here again.
    alice.teams.audit_switch(&team, false).await.unwrap();
    bob.teams.sync(&team).await.unwrap();
    refuse_on(&bob, &bob.p.id);
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    let b = view(&bob, &team).await;
    assert!(!b.on);
    assert_eq!((b.pending, b.sent.len()), (0, 1));
    drop(server);
}

/// AU-1's trapped data, replayed on what a station says: a project named with it, a ticket titled with it, a command
/// that holds a token, a file's name and an address. What leaves the station holds none, nor the server's disk.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_trapped_data_of_au_1_is_in_nothing_that_leaves_a_station() {
    let (server, alice, mut bob, team) = pair("audit-traps").await;
    {
        let mut projects = bob.h.core.projects.write();
        let p = projects.iter_mut().find(|x| x.id == bob.p.id).unwrap();
        p.name = "Projet Licorne secrete".into();
        bob.p = p.clone();
    }
    alice.teams.sync(&team).await.unwrap();
    alice.teams.audit_switch(&team, true).await.unwrap();
    bob.teams.sync(&team).await.unwrap();

    let journal = bob.h.core.audit_journal_of(&bob.p.id);
    let target = teamaudit::ticket_target(
        "Licorne secret-plan.txt",
        journal.as_deref(),
        Some("Licorne"),
    );
    let facts = [
        teamaudit::permission(
            target.clone(),
            Decider::Member,
            "Bash",
            Some(COMMAND),
            "always",
        ),
        teamaudit::permission(
            target.clone(),
            Decider::Overseer,
            "Licorne secret-plan.txt",
            None,
            "deny",
        ),
        teamaudit::command(true, "worktrees.setup", COMMAND, "repository"),
        teamaudit::command(false, "launch", COMMAND, "team"),
        teamaudit::sensitive("network.proxy", true),
        teamaudit::lock_refused(&["agents.modes", "Licorne secret-plan.txt"], "mcp"),
        teamaudit::ticket(true, target.clone(), Decider::Overseer, "merge"),
        teamaudit::ticket(false, target, Decider::Member, "none"),
        teamaudit::directive(
            true,
            "d-1",
            &["merge", "approve"],
            "project",
            journal.as_deref(),
            Some("m-3"),
        ),
        teamaudit::directive(false, "d-1", &["merge"], "team", None, Some("m-3")),
        teamaudit::plugin(
            "plugin.installed",
            "fr.acme.zebra",
            Some("1.2.0"),
            None,
            "private_store",
            &["net".into(), "Licorne secret-plan.txt".into()],
        ),
        teamaudit::plugin(
            "plugin.updated",
            "dev.escouade.slack",
            Some("2.0.0"),
            Some("1.9.0"),
            "public_store",
            &[],
        ),
        teamaudit::plugin(
            "plugin.removed",
            "dev.escouade.slack",
            Some("2.0.0"),
            None,
            "git",
            &[],
        ),
        teamaudit::plugin_refused("fr.acme.zebra", None, "private_store", "team"),
        teamaudit::killswitch_applied(&escouade_team::breaker::What::Agents, 4, 2),
        // The scope « Overseer d'équipe » (OE-5): a fact the model knows.
        teamaudit::killswitch_applied(&escouade_team::breaker::What::Overseer, 5, 1),
    ];
    let n = facts.len();
    for f in facts {
        let f = f.expect("each fact is made");
        assert!(f.of_station());
        bob.h.core.audit_project(&bob.p.id, Some(f));
    }
    let went = sent(&bob, &team, n).await;
    let bytes = plain(&went);
    for trap in TRAPS {
        assert!(!holds(&bytes, trap), "« {trap} » left the station");
    }
    // The command goes by its program and its fingerprint.
    let p = went
        .iter()
        .find(|f| f.event == "permission.answered" && f.detail.get("command").is_some())
        .expect("the permission with its command");
    assert_eq!(p.detail["command"]["program"], "npm");
    assert_eq!(
        p.detail["command"]["digest"],
        json!(escouade_audit::Digest::of(COMMAND.as_bytes()).as_str())
    );
    assert_eq!(p.detail["answer"], "allow_always");
    // The server's disk holds none of it, nor the name of an event.
    let kept = server.kept();
    for trap in TRAPS
        .iter()
        .chain(["lock.refused", "permission.answered"].iter())
    {
        assert!(!holds(&kept, trap), "« {trap} » on the server's disk");
    }
    // The emitter opens every one, each a fact of the closed list.
    alice.teams.sync(&team).await.unwrap();
    let got = take(&alice, &team).await;
    assert_eq!(got.facts.len(), n);
}

/// A breaker newly applied on this station says it once to its team, with its serial and the agents it stopped.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_circuit_breaker_applied_here_is_said_once() {
    let (_server, alice, bob, team) = pair("audit-breaker").await;
    alice.teams.sync(&team).await.unwrap();
    alice.teams.audit_switch(&team, true).await.unwrap();
    bob.teams.sync(&team).await.unwrap();
    let breaker = escouade_team::breaker::Breaker {
        id: "b1".into(),
        scope: escouade_team::breaker::Scope::Team,
        what: escouade_team::breaker::What::Harness { id: "codex".into() },
        reason: "Licorne".into(),
        by: "Alice".into(),
        member: "00".into(),
        at: 1,
        serial: 7,
        seq: 1,
    };
    let v = escouade_team::breaker::View {
        active: vec![breaker],
        ..Default::default()
    };
    bob.h.core.set_team_breakers_of(&team, "ACME", Some(&v));
    bob.h.core.set_team_breakers_of(&team, "ACME", Some(&v));
    let went = sent(&bob, &team, 1).await;
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    let went_after = view(&bob, &team).await.sent;
    assert_eq!(went_after.len(), 1, "once");
    assert_eq!(went[0].event, "killswitch.applied");
    assert_eq!(went[0].target, json!({ "scope": { "harness": "codex" } }));
    assert_eq!(went[0].detail, json!({ "serial": 7, "stopped": 0 }));
    assert!(
        !holds(&plain(&went), "Licorne"),
        "never its reason from a station"
    );
}

/// Offline, the facts wait in their order, then go once.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn offline_the_facts_wait_then_go_once() {
    let (mut server, alice, bob, team) = pair("audit-offline").await;
    bob.h.core.set_managed(modes(&["plan", "default"]));
    alice.teams.sync(&team).await.unwrap();
    alice.teams.audit_switch(&team, true).await.unwrap();
    bob.teams.sync(&team).await.unwrap();
    server.stop().await;
    refuse_on(&bob, &bob.p.id);
    refuse_on(&bob, &bob.p.id);
    for _ in 0..200 {
        if view(&bob, &team).await.pending == 2 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    let b = view(&bob, &team).await;
    assert_eq!((b.pending, b.sent.len()), (2, 0), "they wait");
    server.again().await;
    bob.teams.sync(&team).await.unwrap();
    bob.teams.sync(&team).await.unwrap();
    assert_eq!(sent(&bob, &team, 2).await.len(), 2);
    alice.teams.sync(&team).await.unwrap();
    assert_eq!(take(&alice, &team).await.facts.len(), 2, "each once");
    assert!(take(&alice, &team).await.facts.is_empty());
}

#[test]
fn a_fact_with_words_it_refuses_is_not_made_and_an_id_is_made_of_the_audits_words() {
    assert!(teamaudit::lock_refused(&["Licorne secret"], "window").is_none());
    assert!(teamaudit::lock_refused(&[MODES_KEY], "elsewhere").is_none());
    assert_eq!(teamaudit::id_of("t-12"), "t-12", "an id stays as it is");
    let made = teamaudit::id_of("T-12 Licorne/secret-plan.txt");
    assert!(made.starts_with("x-") && made.len() == 18, "{made}");
    assert!(!made.contains("licorne") && !made.contains("plan"));
    let f = teamaudit::permission(
        teamaudit::ticket_target("a1", None, Some("not a key")),
        Decider::Rule,
        "Bash",
        Some(COMMAND),
        "allow",
    )
    .unwrap();
    let (_, target, detail) = f.parts();
    assert_eq!(
        target,
        json!({ "item": "a1" }),
        "a key that is none is left out"
    );
    assert_eq!(detail["by"], "rule");
    assert_eq!(detail["answer"], "allow_once");
    assert_eq!(f.severity(), 2);
}

#[test]
fn the_kinds_shown_are_events_a_station_says_and_each_builds() {
    for k in teamaudit::KINDS {
        assert!(
            escouade_audit::event::STATION_EVENTS.contains(k),
            "{k} is not a station's"
        );
    }
    let f = teamaudit::mode_changed(
        teamaudit::ticket_target("a1", None, None),
        "",
        "acceptEdits",
    )
    .unwrap();
    assert_eq!(f.name(), "agent.mode.changed");
    assert_eq!(
        f.parts().2,
        json!({ "from": "default", "to": "acceptEdits" })
    );
}

/// A permission an agent of Bob's project of the team asks for, allowed in the window: said at the gesture, by the
/// member, the command by its program and fingerprint (the fake `claude` asks for `rm -rf build`).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_permission_allowed_in_the_window_is_said_by_the_member_without_its_command() {
    let (_server, alice, bob, team) = pair("audit-perm").await;
    alice.teams.sync(&team).await.unwrap();
    alice.teams.audit_switch(&team, true).await.unwrap();
    bob.teams.sync(&team).await.unwrap();
    let meta = bob
        .h
        .core
        .create_agent_with(&bob.p.id, crate::core::AgentOptions::default())
        .await
        .unwrap()
        .meta;
    bob.h
        .core
        .send_message(&meta.id, "permission".into(), vec![])
        .await
        .unwrap_or_else(|e| panic!("{e:#}: {:?}", bob.h.items(&meta.id)));
    bob.h
        .wait("its request", |h| h.view(&meta.id).pending.len() == 1)
        .await;
    let rid = bob.h.view(&meta.id).pending[0].clone();
    bob.h
        .core
        .answer_permission(&meta.id, &rid, "allow", None)
        .unwrap();
    let went = sent(&bob, &team, 1).await;
    assert_eq!(went[0].event, "permission.answered");
    assert_eq!(went[0].detail["by"], "member");
    assert_eq!(went[0].detail["tool"], "Bash");
    assert_eq!(went[0].detail["answer"], "allow_once");
    assert_eq!(went[0].detail["command"]["program"], "rm");
    assert_eq!(
        went[0].detail["command"]["digest"],
        json!(escouade_audit::Digest::of(b"rm -rf build").as_str())
    );
    assert!(!holds(&plain(&went), "build"), "never the command's text");
}
