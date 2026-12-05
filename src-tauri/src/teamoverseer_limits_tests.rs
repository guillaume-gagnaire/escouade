//! OE-5 in the core, against the real `escouade-team-server`: Alice (an administrator) and `build-1`, a machine of the
//! team in server mode that runs the team's Overseer. Each bound in turn: the keys `overseer.*` (its agents at once,
//! `mayApprove: false`, a harness it may not take), its costs under the machine and under « Overseer d'équipe », a
//! budget of the team crossed (said, asked of the administrators, nothing launched), the circuit breaker (every agent,
//! the scope « Overseer d'équipe » alone, which the machine may neither set nor lift), `team overseer stop`, an hour
//! without contact, and its return, which relaunches nothing on its own.

use super::*;
use crate::core_tests::harness;
use crate::integrations::secrets::MemoryStore;
use crate::locks::TeamPolicies;
use crate::teamboard::tests::{read, server_with, teams};
use crate::teamoverseer_bounds::{OVERSEER_ENGINES, OVERSEER_MAX_AGENTS, OVERSEER_MAY_APPROVE};
use crate::teams::BreakerAsk;
use crate::teams::Teams;
use escouade_team::breaker::{Scope, What};
use serde_json::json;

/// A machine of the team enrolled by Alice's short code (OE-1), as `escouade-server team pair` does.
async fn enroll(alice: &Arc<Teams>, machine: &Arc<Teams>, host: &str, id: &str) {
    let shown = alice.pair_start(id, true).await.unwrap();
    let joining = {
        let (m, host, code) = (machine.clone(), host.to_string(), shown.code.clone());
        tokio::spawn(async move { m.pair_join(&host, &code, "ACME").await })
    };
    for _ in 0..200 {
        if alice.pair_step(id).await.unwrap().state == "sent" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    joining.await.unwrap().unwrap();
    crate::teams_tests::let_in(alice, machine, id).await;
    assert_eq!(machine.sync(id).await.unwrap().role, "service");
}

fn config(h: &crate::core_tests::Harness, enabled: bool, stopped: bool) {
    write_config(
        &h.core.data.root().join("teams"),
        &Config {
            enabled,
            stopped,
            ..Default::default()
        },
    )
    .unwrap();
}

async fn pass_until(h: &crate::core_tests::Harness, team: &str, state: &str) -> TeamStatus {
    for _ in 0..100 {
        h.core.team_overseer_pass().await;
        let s = read_status(&h.core.data.root().join("teams"));
        if let Some(t) = s.teams.iter().find(|t| t.team == team && t.state == state) {
            return t.clone();
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!(
        "never {state}: {:?}",
        read_status(&h.core.data.root().join("teams"))
    );
}

fn policies(h: &crate::core_tests::Harness, team: &str, pairs: &[(&str, serde_json::Value)]) {
    let p = (!pairs.is_empty()).then(|| TeamPolicies {
        id: team.to_owned(),
        team: "ACME".into(),
        enforced: pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), v.clone()))
            .collect(),
        ..Default::default()
    });
    h.core.set_team_policies_of(team, p);
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

#[test]
fn the_teams_overseer_keeps_within_its_bounds_and_the_circuit_breaker_stops_it() {
    let run = std::thread::Builder::new()
        .stack_size(16 << 20)
        .spawn(|| {
            tokio::runtime::Builder::new_multi_thread()
                .worker_threads(4)
                .enable_all()
                .build()
                .unwrap()
                .block_on(bounds_and_breaker())
        })
        .unwrap();
    if let Err(panic) = run.join() {
        std::panic::resume_unwind(panic);
    }
}

async fn bounds_and_breaker() {
    // Alice's device asks much in a few seconds: its own calls, its core's readings of the board and the breakers. On
    // the CI's fast Linux, the device's bucket emptied and the server answered 429 to the lifting of the breaker
    // (ESC-72): widened here alone, the bounds of the rate having their own tests (escouade-team-server).
    let (_server, host, task, dir) = server_with(|c| {
        c.rates.per_device = escouade_team_server::config::Rate {
            per_second: 1000.0,
            burst: 4000.0,
        };
    })
    .await;
    let store = Arc::new(MemoryStore::default());
    let alice_t = teams(&dir.path().join("a"), store.clone());
    let m1_t = teams(&dir.path().join("m1"), store.clone());
    let token = _server.new_team_token().await.unwrap();
    let team = alice_t
        .create(&host, &token, "ACME", None)
        .await
        .unwrap()
        .team
        .id;
    enroll(&alice_t, &m1_t, &host, &team).await;
    for t in [&alice_t, &m1_t] {
        t.sync(&team).await.unwrap();
    }
    let ha = harness("teamlimits-alice");
    let h1 = harness("teamlimits-build-1");
    let mut projects = Vec::new();
    for (h, t, name) in [(&ha, &alice_t, "Alice Martin"), (&h1, &m1_t, "build-1")] {
        {
            let mut s = h.core.settings.write();
            s.user_name = name.into();
            s.mcp_enabled = true;
        }
        let (p, _) = h.project(false).await;
        h.core.set_teams(t.clone());
        h.core.set_project_team(&p.id, Some(team.clone())).unwrap();
        projects.push(p);
    }
    let (pa, p1) = (&projects[0], &projects[1]);
    let linked = ha.core.link_team_board(&pa.id, None).await.unwrap();
    let journal = linked.team_project.clone().unwrap();
    h1.core
        .link_team_board(&p1.id, Some(journal.clone()))
        .await
        .unwrap();
    h1.core.set_team_machine(true);
    read(&h1, &p1.id).await;
    read(&ha, &pa.id).await;
    config(&h1, true, false);
    let held = pass_until(&h1, &team, "held").await;
    let agent = held.agent.clone().expect("its agent");
    let caller = Caller::Agent(agent.clone());
    // Without a key: three agents at once; the machine starts its agents.
    assert_eq!(held.max_agents, 3);
    assert!(h1.core.team_overseer.is_service(&team));
    assert!(h1.core.team_overseer_refusal(&team, &p1.id).is_none());
    // On a member's device (Alice's), nothing of it holds.
    assert!(ha.core.team_overseer_refusal(&team, &pa.id).is_none());

    // ---------- the keys `overseer.*`, through the locks ----------
    policies(
        &h1,
        &team,
        &[
            (OVERSEER_MAX_AGENTS, json!(1)),
            (OVERSEER_MAY_APPROVE, json!(false)),
        ],
    );
    let held = pass_until(&h1, &team, "held").await;
    assert_eq!(held.max_agents, 1);
    let push = h1
        .core
        .overseer_gate(
            &caller,
            &[crate::overseer::Outgoing::Push],
            &crate::overseer::Place {
                project_id: Some(p1.id.clone()),
                ..Default::default()
            },
        )
        .unwrap_err();
    assert!(
        format!("{push:?}").contains("overseer.mayApprove"),
        "{push:?}"
    );
    // A harness it may not take (crossed with the team's): it stops, said; another lets it run again.
    policies(&h1, &team, &[(OVERSEER_ENGINES, json!(["codex"]))]);
    let engine = pass_until(&h1, &team, "engine").await;
    assert!(engine.text.contains("overseer.engines"), "{}", engine.text);
    policies(&h1, &team, &[]);
    pass_until(&h1, &team, "held").await;
    // A harness taken out by a stop of the harness that is not its own does not stop it: only `engine` above.
    assert!(h1.core.team_overseer.state.lock().teams[&team]
        .stopped
        .is_none());

    // ---------- its costs: under the machine, its session under « Overseer d'équipe » ----------
    let rows = |cost: f64| {
        vec![crate::agent::TurnRow {
            engine: crate::model::EngineId::CLAUDE,
            model: "claude-haiku-5-5".into(),
            input: 10,
            cache: 0,
            output: 10,
            cost,
        }]
    };
    h1.core
        .stats
        .record_turns("acc", &agent, teamoverseer::PROJECT, &rows(0.25));
    h1.core
        .stats
        .record_turns("acc", "its-agent", &p1.id, &rows(1.0));
    // Another team's Overseer (none here) or a personal agent: not counted.
    h1.core
        .stats
        .record_turns("acc", "another", teamoverseer::PROJECT, &rows(9.0));
    let mine = h1.core.team_costs_view(&team).await.unwrap();
    let by: BTreeMap<String, f64> = mine.records.iter().fold(BTreeMap::new(), |mut m, r| {
        *m.entry(r.project.clone()).or_insert(0.0) += r.cost;
        m
    });
    // Its session: these 0.25 $, and its own turns since it runs (the fake `claude`: 0.05 $ each); never the 9 $ of
    // another agent of the project of the teams' Overseers.
    let session = by
        .get(crate::teamoverseer_bounds::COST_BOARD)
        .copied()
        .unwrap_or_default();
    assert!((0.25..9.0).contains(&session), "{by:?}");
    assert_eq!(by.get(&journal), Some(&1.0));
    assert!((h1.core.team_month_spent(&team) - (session + 1.0)).abs() < 1e-6);
    // Sent, they carry the machine's member though the team counts « par projet »; Alice reads them so.
    let machine = m1_t.member_of(&team).expect("its member");
    let mut seen = None;
    for _ in 0..40 {
        h1.core.team_costs_pass(true).await;
        alice_t.sync(&team).await.unwrap();
        m1_t.sync(&team).await.unwrap();
        let v = ha.core.team_costs_view(&team).await.unwrap();
        if v.records
            .iter()
            .any(|r| r.member.as_deref() == Some(machine.as_str()))
        {
            seen = Some(v);
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let seen = seen.expect("Alice reads the machine's totals");
    assert!(!seen.rules.by_member);
    assert_eq!(seen.machines, vec![machine.clone()]);
    assert!(seen
        .records
        .iter()
        .all(|r| r.member.as_deref() == Some(machine.as_str())));
    assert!(seen
        .records
        .iter()
        .any(|r| r.project == crate::teamoverseer_bounds::COST_BOARD));
    assert_eq!(
        seen.projects
            .get(crate::teamoverseer_bounds::COST_BOARD)
            .map(String::as_str),
        Some(teamoverseer::NAME)
    );
    assert_ne!(
        machine,
        alice_t.member_of(&team).unwrap(),
        "never a real member"
    );

    // ---------- a budget crossed with `costs.stopAutopilot` ----------
    let why = "le projet demo a dépensé 104 % de son budget du mois (imposé par l’équipe ACME)";
    h1.core.test_cost_stops(&team, None, Some((&p1.id, why)));
    let held = pass_until(&h1, &team, "held").await;
    assert!(
        held.held
            .iter()
            .any(|l| l.starts_with("Je ne lance plus rien dans") && l.contains("104 %")),
        "{:?}",
        held.held
    );
    let refused = h1
        .core
        .team_overseer_refusal(&team, &p1.id)
        .expect("held there");
    assert!(refused.contains("104 %"), "{refused}");
    // Said once a month, and asked of the administrators: in Alice's box « À toi ».
    assert_eq!(
        h1.core.team_overseer.state.lock().teams[&team].said.len(),
        1
    );
    h1.core.team_overseer_pass().await;
    assert_eq!(
        h1.core.team_overseer.state.lock().teams[&team].said.len(),
        1
    );
    let mut asked = false;
    for _ in 0..40 {
        read(&ha, &pa.id).await;
        asked = ha
            .core
            .inbox_views(None)
            .await
            .views
            .iter()
            .any(|v| v.source == crate::inboxviews::ViewSource::TeamProposal);
        if asked {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(asked, "the administrator asked");
    // The team's budget: nothing anywhere.
    h1.core.test_cost_stops(
        &team,
        Some("l’équipe ACME a dépensé 101 % de son budget"),
        None,
    );
    let held = pass_until(&h1, &team, "held").await;
    assert!(
        held.held
            .iter()
            .any(|l| l.contains("Je ne lance plus rien dans l’équipe")),
        "{:?}",
        held.held
    );
    assert!(h1.core.team_overseer_refusal(&team, &p1.id).is_some());
    h1.core.test_cost_stops(&team, None, None);
    let held = pass_until(&h1, &team, "held").await;
    assert!(held.held.is_empty(), "{:?}", held.held);
    assert!(h1.core.team_overseer_refusal(&team, &p1.id).is_none());

    // ---------- the circuit breaker: the scope « Overseer d'équipe » ----------
    let ask = |what: What| BreakerAsk {
        scope: Scope::Team,
        what,
        reason: "consigne mal donnée".into(),
        by: "Claire Martin".into(),
    };
    // The machine may set none (the role of service).
    assert!(m1_t.breaker_set(&team, ask(What::Overseer)).await.is_err());
    let set = alice_t
        .breaker_set(&team, ask(What::Overseer))
        .await
        .unwrap();
    let id = set.view.active[0].id.clone();
    m1_t.read_breakers_now(&team).await.unwrap();
    let stopped = pass_until(&h1, &team, "overseerBreaker").await;
    assert!(stopped.text.contains("Claire Martin"), "{}", stopped.text);
    // It alone: the members' agents run on (no halt), the machine starts none of its agents.
    assert!(h1.core.team_overseer_locks(&team).halt.is_none());
    assert!(h1.core.team_overseer_refusal(&team, &p1.id).is_some());
    assert!(h1
        .core
        .team_gate(&p1.id)
        .await
        .unwrap_err()
        .to_string()
        .contains("consigne mal donnée"));
    assert!(
        ha.core.team_gate(&pa.id).await.is_ok(),
        "Alice's agents untouched"
    );
    // Nor may the machine lift it.
    assert!(m1_t.breaker_lift(&team, &id, "build-1").await.is_err());
    let wakes = h1.core.team_overseer.wakes.load(Ordering::Acquire);
    alice_t
        .breaker_lift(&team, &id, "Claire Martin")
        .await
        .unwrap();
    m1_t.read_breakers_now(&team).await.unwrap();
    pass_until(&h1, &team, "held").await;
    // Back: told why, relaunching nothing on its own.
    assert!(h1.core.team_overseer.state.lock().teams[&team]
        .stopped
        .is_none());
    assert!(
        h1.core.team_overseer.wakes.load(Ordering::Acquire) > wakes,
        "told it is back"
    );
    assert!(h1.core.team_overseer_refusal(&team, &p1.id).is_none());

    // ---------- every agent of the team: it stops with them ----------
    let set = alice_t.breaker_set(&team, ask(What::Agents)).await.unwrap();
    let id = set.view.active[0].id.clone();
    m1_t.read_breakers_now(&team).await.unwrap();
    pass_until(&h1, &team, "breaker").await;
    alice_t
        .breaker_lift(&team, &id, "Claire Martin")
        .await
        .unwrap();
    m1_t.read_breakers_now(&team).await.unwrap();
    pass_until(&h1, &team, "held").await;

    // ---------- `team overseer stop`, without the server ----------
    config(&h1, true, true);
    let local = pass_until(&h1, &team, "local").await;
    assert!(local.text.contains("team overseer stop"), "{}", local.text);
    assert!(h1.core.team_overseer_refusal(&team, &p1.id).is_some());
    config(&h1, true, false);
    pass_until(&h1, &team, "held").await;

    // ---------- an hour without contact: the machine launches nothing ----------
    m1_t.set_last_contact(&team, Some(now() - 3601));
    let offline = pass_until(&h1, &team, "offline").await;
    assert!(offline.text.contains("une heure"), "{}", offline.text);
    let why = h1.core.team_gate(&p1.id).await.unwrap_err().to_string();
    assert!(why.contains("une heure"), "{why}");
    m1_t.set_last_contact(&team, Some(now()));
    pass_until(&h1, &team, "held").await;
    assert!(h1.core.team_gate(&p1.id).await.is_ok());

    drop(ha);
    drop(h1);
    task.abort();
}
