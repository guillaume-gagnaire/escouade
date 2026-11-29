//! The bounds of the team's Overseer (OE-5): the keys `overseer.*` through the engine of the layers and the lock.

use super::*;
use crate::locks::{Breaker, Managed, TeamPolicies, HARNESSES, KEYS};
use crate::team_settings::{is_policy, CORE_KEYS};
use escouade_team::breaker::{Scope, What};
use escouade_team::settings::{Classify, Sort};
use serde_json::json;

const FR: Lang = Lang::Fr;

fn team(pairs: &[(&str, Value)]) -> TeamPolicies {
    TeamPolicies {
        id: "t1".into(),
        team: "Acme".into(),
        enforced: pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), v.clone()))
            .collect(),
        ..Default::default()
    }
}

fn locks(pairs: &[(&str, Value)]) -> Locks {
    Locks::compute(KEYS, Some(&team(pairs)), &Managed::default())
}

fn managed(pairs: &[(&str, Value)]) -> Managed {
    Managed {
        values: pairs
            .iter()
            .map(|(k, v)| {
                (
                    (*k).to_owned(),
                    (v.clone(), "la stratégie de test".to_owned()),
                )
            })
            .collect(),
        warnings: Vec::new(),
    }
}

fn project(name: &str, journal: &str) -> Project {
    serde_json::from_value(json!({
        "id": format!("p-{name}"), "name": name, "path": "C:/demo", "color": "red",
        "team": "t1", "teamProject": journal
    }))
    .unwrap()
}

fn breaker(what: What, scope: Scope) -> Breaker {
    Breaker {
        id: "aa".repeat(16),
        scope,
        what,
        reason: "consigne mal donnée".into(),
        by: "Claire Martin".into(),
        member: "01".repeat(16),
        at: 1,
        serial: 1,
        seq: 1,
    }
}

fn looked<'a>(locks: &'a Locks, bounds: &'a Bounds) -> Looked<'a> {
    Looked {
        locks,
        bounds,
        engine: "claude",
        model: "haiku",
        stopped_here: false,
        last_contact: Some(1_000_000),
        now: 1_000_100,
    }
}

#[test]
fn every_key_overseer_is_a_restriction_of_the_teams_file_read_by_the_locks() {
    for key in [
        OVERSEER_ENABLED,
        OVERSEER_PROJECTS,
        OVERSEER_MAX_AGENTS,
        OVERSEER_BUDGET,
        OVERSEER_MODELS,
        OVERSEER_ENGINES,
        OVERSEER_MAY_APPROVE,
    ] {
        // The single list of the policies: the team's file sorts it « restreindre » and gives it to the locks.
        assert_eq!(CORE_KEYS.sort(key), Some(Sort::Restrict), "{key}");
        assert!(is_policy(key), "{key}");
        assert!(!crate::team_settings::is_cost(key), "{key}");
    }
}

#[test]
fn without_a_key_it_runs_with_three_agents_and_may_approve_under_an_instruction() {
    let b = Bounds::of(&locks(&[]));
    assert_eq!(b, Bounds::default());
    assert_eq!(b.max_agents, 3);
    assert!(b.may_approve && b.forbidden.is_none() && b.budget.is_none());
    assert!(b.allows_project(&project("api", &"ab".repeat(16))));
    assert!(b.approve_refusal(FR).is_none());
}

#[test]
fn each_key_bounds_it() {
    let l = locks(&[
        (OVERSEER_ENABLED, json!(false)),
        (OVERSEER_PROJECTS, json!(["API", "cd".repeat(16)])),
        (OVERSEER_MAX_AGENTS, json!(2)),
        (OVERSEER_BUDGET, json!(200)),
        (OVERSEER_MODELS, json!(["haiku"])),
        (OVERSEER_ENGINES, json!(["claude"])),
        (OVERSEER_MAY_APPROVE, json!(false)),
    ]);
    assert!(l.warnings.is_empty(), "{:?}", l.warnings);
    let b = Bounds::of(&l);
    assert_eq!(
        b.forbidden,
        Some(LockedBy::Team {
            team: "Acme".into()
        })
    );
    assert_eq!(b.max_agents, 2);
    assert_eq!(b.budget, Some(200.0));
    // The projects: by name (any case) or by journal; never another.
    assert!(b.allows_project(&project("api", &"ab".repeat(16))));
    assert!(b.allows_project(&project("web", &"cd".repeat(16))));
    assert!(!b.allows_project(&project("mobile", &"ef".repeat(16))));
    // The harness and the model, itself or a ticket's.
    assert!(b.engine_refusal(&l, "claude", "haiku", FR).is_none());
    assert!(b
        .engine_refusal(&l, "claude", "claude-haiku-5-5", FR)
        .is_none());
    assert!(b.engine_refusal(&l, "claude", "", FR).is_none());
    let why = b.engine_refusal(&l, "codex", "", FR).unwrap();
    assert!(
        why.contains("codex") && why.contains(OVERSEER_ENGINES),
        "{why}"
    );
    let why = b.engine_refusal(&l, "claude", "opus", FR).unwrap();
    assert!(
        why.contains("opus") && why.contains(OVERSEER_MODELS),
        "{why}"
    );
    // `mayApprove: false`: never, even under an instruction.
    let why = b.approve_refusal(FR).unwrap();
    assert!(why.contains(OVERSEER_MAY_APPROVE), "{why}");
    // Forbidden: stopped, said.
    let bounds = b.clone();
    let stop = stop_of(&looked(&l, &bounds), FR).unwrap();
    assert_eq!(stop.kind, "forbidden");
    assert!(stop.text.contains("Acme"), "{}", stop.text);
}

#[test]
fn a_key_that_would_widen_it_is_ignored() {
    // « restreindre »: the team never turns it on, never lets it approve where the device forbids it.
    let l = locks(&[
        (OVERSEER_ENABLED, json!(true)),
        (OVERSEER_MAY_APPROVE, json!(true)),
    ]);
    assert_eq!(l.warnings.len(), 2, "{:?}", l.warnings);
    assert_eq!(Bounds::of(&l), Bounds::default());
}

#[test]
fn the_keys_are_crossed_with_the_devices_and_the_teams_harnesses() {
    // The managed device and the team: the lower ceiling, what both lists allow.
    let l = Locks::compute(
        KEYS,
        Some(&team(&[
            (OVERSEER_MAX_AGENTS, json!(5)),
            (OVERSEER_BUDGET, json!(300)),
            (OVERSEER_ENGINES, json!(["claude", "codex"])),
            (OVERSEER_PROJECTS, json!(["api", "web"])),
        ])),
        &managed(&[
            (OVERSEER_MAX_AGENTS, json!(1)),
            (OVERSEER_BUDGET, json!(500)),
            (OVERSEER_ENGINES, json!(["codex", "claude", "copilot"])),
            (OVERSEER_PROJECTS, json!(["web"])),
        ]),
    );
    let b = Bounds::of(&l);
    assert_eq!(b.max_agents, 1);
    assert_eq!(b.budget, Some(300.0));
    assert_eq!(b.projects, Some(vec!["web".to_string()]));
    assert!(b.engine_refusal(&l, "codex", "", FR).is_none());
    assert!(b.engine_refusal(&l, "copilot", "", FR).is_some());
    // `overseer.engines` crossed with the team's `harnesses.allowed`: what both allow.
    let l = locks(&[
        (OVERSEER_ENGINES, json!(["claude", "codex"])),
        (HARNESSES, json!(["codex"])),
    ]);
    let b = Bounds::of(&l);
    assert!(b.engine_refusal(&l, "codex", "", FR).is_none());
    let why = b.engine_refusal(&l, "claude", "", FR).unwrap();
    assert!(why.contains("Acme"), "the team's bound says it: {why}");
}

#[test]
fn the_circuit_breaker_stops_it_with_every_agent_or_alone() {
    let b = Bounds::default();
    // Every agent of the team: it stops with them.
    let mut l = locks(&[]);
    l.apply_breakers("Acme", &[breaker(What::Agents, Scope::Team)]);
    let stop = stop_of(&looked(&l, &b), FR).unwrap();
    assert_eq!(stop.kind, "breaker");
    assert!(stop.text.contains("Claire Martin"), "{}", stop.text);
    // The scope « Overseer d'équipe »: it alone, the members' agents untouched.
    let mut l = locks(&[]);
    l.apply_breakers("Acme", &[breaker(What::Overseer, Scope::Team)]);
    assert!(l.halt.is_none(), "the members' agents run on");
    assert!(l.check_engine("claude").is_ok());
    let stop = stop_of(&looked(&l, &b), FR).unwrap();
    assert_eq!(stop.kind, "overseerBreaker");
    assert!(stop.text.contains("consigne mal donnée"), "{}", stop.text);
    assert!(stop.told());
    // Held for a project: the team's locks keep it aside, that project's locks have it.
    let mut l = locks(&[]);
    let journal = "ab".repeat(16);
    l.apply_breakers(
        "Acme",
        &[breaker(
            What::Overseer,
            Scope::Project {
                project: journal.clone(),
                name: "api".into(),
            },
        )],
    );
    assert!(stop_of(&looked(&l, &b), FR).is_none());
    assert!(l.for_project(Some(&journal)).overseer_halt.is_some());
    assert!(l
        .for_project(Some(&"cd".repeat(16)))
        .overseer_halt
        .is_none());
    // A harness taken out that it runs on: it stops; another, it runs.
    let mut l = locks(&[]);
    l.apply_breakers(
        "Acme",
        &[breaker(
            What::Harness {
                id: "claude".into(),
            },
            Scope::Team,
        )],
    );
    assert_eq!(stop_of(&looked(&l, &b), FR).unwrap().kind, "engine");
    let mut l = locks(&[]);
    l.apply_breakers(
        "Acme",
        &[breaker(What::Model { id: "haiku".into() }, Scope::Team)],
    );
    assert_eq!(stop_of(&looked(&l, &b), FR).unwrap().kind, "engine");
    let mut l = locks(&[]);
    l.apply_breakers(
        "Acme",
        &[breaker(What::Harness { id: "codex".into() }, Scope::Team)],
    );
    assert!(stop_of(&looked(&l, &b), FR).is_none());
}

#[test]
fn an_hour_without_contact_and_a_stop_on_the_machine_stop_it() {
    let l = locks(&[]);
    let b = Bounds::default();
    let mut at = looked(&l, &b);
    assert!(stop_of(&at, FR).is_none());
    at.now = 1_000_000 + 3600;
    assert!(stop_of(&at, FR).is_none(), "an hour exactly still holds");
    at.now = 1_000_000 + 3601;
    let stop = stop_of(&at, FR).unwrap();
    assert_eq!(stop.kind, "offline");
    assert!(!stop.told());
    at.last_contact = None;
    assert_eq!(stop_of(&at, FR).unwrap().kind, "offline");
    // `escouade-server team overseer stop`, without the server.
    let mut at = looked(&l, &b);
    at.stopped_here = true;
    at.last_contact = None;
    assert_eq!(stop_of(&at, FR).unwrap().kind, "local");
}

#[test]
fn what_it_says_of_a_budget_and_of_its_return() {
    let said = budget_said(
        FR,
        Some("api"),
        "le projet api a dépensé 104 % de son budget du mois (imposé par l’équipe Acme)",
    );
    assert!(
        said.starts_with("Je ne lance plus rien dans api : "),
        "{said}"
    );
    assert!(own_budget_text(FR, 208.0, 200.0).contains("104 %"));
    let back = back_text(
        FR,
        "arrêté seul",
        &["API-7".to_string(), "API-9".to_string()].into(),
    );
    assert!(
        back.contains("API-7, API-9") && back.contains("Ne les relance pas seul"),
        "{back}"
    );
    assert!(!back_text(FR, "x", &BTreeSet::new()).contains("interrompu"));
}
