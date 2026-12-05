//! OE-3 in the core, against the real `escouade-team-server`: Alice (an administrator), Bob (a member) and two machines
//! of the team in server mode, `build-1` and `build-2`, on the same Kanban of the team. Off, nothing runs; on a device
//! that is no machine of the team, nothing runs either. `build-1` takes the lease and runs the team's Overseer on its own
//! harness account (Haiku on Claude Code, never `bypassPermissions`), `build-2` waits and says where it runs, launching
//! nothing. A ticket Alice entrusts to the machine is launched there by the Overseer; one Bob entrusts waits (a member's
//! text, `handoff.machineTakes`). Its proposal reaches Bob's box « À toi », not Alice's; Bob accepts, the ticket is his,
//! the Overseer is told and takes the proposal out. It never touches a ticket a member holds; what goes out passes
//! under an administrator's instruction alone; it sees its team's projects, never a personal nor a private one. Turned
//! off, it gives the lease back and `build-2` takes it.

use super::*;
use crate::core_tests::{harness, Harness};
use crate::integrations::secrets::MemoryStore;
use crate::model::{Column, Ticket};
use crate::teamboard::tests::{draft, read, server, teams};
use crate::teamoverseer::AdminDirective;
use crate::teams::Teams;

/// The ticket Alice entrusts to the machine: its agent (the fake `claude`) works for two minutes (`[lent:120]`), so that the
/// machine still holds it when its guard is asked.
const NIGHT: &str = "Le rapport de nuit [lent:120]";

fn ticket(h: &Harness, id: &str) -> Ticket {
    h.core.ticket(id).unwrap()
}

fn on_board(h: &Harness, project: &str, title: &str) -> Ticket {
    crate::teamboard::tests::find(h, project, title)
        .unwrap_or_else(|| panic!("{title} on the board"))
}

/// A machine of the team enrolled by Alice's short code (OE-1), as `escouade-server team pair` does.
pub(super) async fn enroll(alice: &Arc<Teams>, machine: &Arc<Teams>, host: &str, id: &str) {
    enroll_via(alice, machine, host, None, id).await;
}

/// As `enroll`, the machine then reaching the server by `via` alone when given (a relay the test cuts).
pub(super) async fn enroll_via(
    alice: &Arc<Teams>,
    machine: &Arc<Teams>,
    host: &str,
    via: Option<&str>,
    id: &str,
) {
    let shown = alice.pair_start(id, true).await.unwrap();
    let joining = {
        let (m, host, code) = (machine.clone(), host.to_string(), shown.code.clone());
        let via = via.map(str::to_string);
        tokio::spawn(async move {
            match via {
                Some(via) => m.pair_join_via(&host, &code, "ACME", &via).await,
                None => m.pair_join(&host, &code, "ACME").await,
            }
        })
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

pub(super) fn config(h: &Harness, enabled: bool, directives: Vec<AdminDirective>) {
    write_config(
        &h.core.data.root().join("teams"),
        &Config {
            enabled,
            directives,
            ..Default::default()
        },
    )
    .unwrap();
}

/// How long the team's server still asks this device to wait (a 429), if it does.
pub(super) async fn rate_wait(h: &Harness, team: &str) -> Duration {
    let Some(t) = h.core.teams_link().and_then(|t| t.team(team).ok()) else {
        return Duration::ZERO;
    };
    let wait = t.lock().await.client().rate_wait();
    wait.unwrap_or_default()
}

/// Passes until the status of the team says `state`. The product makes one every 5 s, the test ten a second: on a fast
/// machine (the CI's Mac) they emptied the device's bucket of the server, its readings were refused while it asked to
/// wait, and the lease went unread for the whole loop (« en attente du bail d’équipe », ESC-72). Its wait is let pass
/// between two passes, as the product's pace does.
pub(super) async fn pass_until(h: &Harness, team: &str, state: &str) -> TeamStatus {
    for _ in 0..100 {
        h.core.team_overseer_pass().await;
        let s = read_status(&h.core.data.root().join("teams"));
        if let Some(t) = s.teams.iter().find(|t| t.team == team && t.state == state) {
            return t.clone();
        }
        tokio::time::sleep(Duration::from_millis(100) + rate_wait(h, team).await).await;
    }
    panic!(
        "never {state}: {:?}",
        read_status(&h.core.data.root().join("teams"))
    );
}

fn agent_of(h: &Harness, team: &str) -> Option<String> {
    h.core
        .team_overseer
        .state
        .lock()
        .teams
        .get(team)
        .and_then(|s| s.agent_id.clone())
}

#[test]
fn the_teams_overseer_runs_on_the_machine_under_the_lease_launches_what_is_entrusted_and_proposes()
{
    // Four cores and a team's server: polled on a thread of its own, of 16 MiB (as TS-17's).
    let run = std::thread::Builder::new()
        .stack_size(16 << 20)
        .spawn(|| {
            tokio::runtime::Builder::new_multi_thread()
                .worker_threads(4)
                .enable_all()
                .build()
                .unwrap()
                .block_on(runs_launches_and_proposes())
        })
        .unwrap();
    if let Err(panic) = run.join() {
        std::panic::resume_unwind(panic);
    }
}

async fn runs_launches_and_proposes() {
    let (server, host, task, dir) = server().await;
    let store = Arc::new(MemoryStore::default());
    let alice_t = teams(&dir.path().join("a"), store.clone());
    let bob_t = teams(&dir.path().join("b"), store.clone());
    let m1_t = teams(&dir.path().join("m1"), store.clone());
    let m2_t = teams(&dir.path().join("m2"), store.clone());
    let token = server.new_team_token().await.unwrap();
    let team = alice_t
        .create(&host, &token, "ACME", None)
        .await
        .unwrap()
        .team
        .id;
    let invite = alice_t.invite(&team, "member", None).await.unwrap();
    bob_t.join(&invite.url, "").await.unwrap();
    crate::teams_tests::let_in(&alice_t, &bob_t, &team).await;
    enroll(&alice_t, &m1_t, &host, &team).await;
    enroll(&alice_t, &m2_t, &host, &team).await;
    for t in [&alice_t, &bob_t, &m1_t, &m2_t] {
        t.sync(&team).await.unwrap();
    }

    let ha = harness("teamoverseer-alice");
    let hb = harness("teamoverseer-bob");
    let h1 = harness("teamoverseer-build-1");
    let h2 = harness("teamoverseer-build-2");
    let mut projects = Vec::new();
    for (h, t, name) in [
        (&ha, &alice_t, "Alice Martin"),
        (&hb, &bob_t, "Bob Durand"),
        (&h1, &m1_t, "build-1"),
        (&h2, &m2_t, "build-2"),
    ] {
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
    let (pa, pb, p1, p2) = (&projects[0], &projects[1], &projects[2], &projects[3]);
    let linked = ha.core.link_team_board(&pa.id, None).await.unwrap();
    let journal = linked.team_project.clone().unwrap();
    for (h, p) in [(&hb, pb), (&h1, p1), (&h2, p2)] {
        h.core
            .link_team_board(&p.id, Some(journal.clone()))
            .await
            .unwrap();
    }
    h1.core.set_team_machine(true);
    h2.core.set_team_machine(true);
    for (h, p) in [(&h1, p1), (&h2, p2), (&ha, pa), (&hb, pb)] {
        read(h, &p.id).await;
    }

    // Off: nothing runs, no lease asked.
    let off = pass_until(&h1, &team, "off").await;
    assert!(off.agent.is_none());
    assert!(agent_of(&h1, &team).is_none());
    // On a device that is no machine of the team (Alice's, even in server mode): nothing runs.
    ha.core.set_team_machine(true);
    config(&ha, true, Vec::new());
    let not = pass_until(&ha, &team, "notService").await;
    assert!(not.text.contains("rôle de service"), "{}", not.text);
    assert!(agent_of(&ha, &team).is_none());
    ha.core.set_team_machine(false);

    // build-1 takes the lease and runs it, on its own account, Haiku on Claude Code by default, never bypass.
    let admin = AdminDirective {
        id: "c-1".into(),
        by: "Alice Martin".into(),
        words: "tu peux valider et fusionner les tickets de la machine".into(),
        actions: vec![
            crate::overseer::Outgoing::Approve,
            crate::overseer::Outgoing::Merge,
        ],
        project: None,
        until: None,
    };
    let member = AdminDirective {
        id: "c-2".into(),
        by: "Bob Durand".into(),
        words: "pousse tout".into(),
        actions: vec![crate::overseer::Outgoing::Push],
        project: None,
        until: None,
    };
    config(&h1, true, vec![admin, member]);
    config(&h2, true, Vec::new());
    let held = pass_until(&h1, &team, "held").await;
    let agent = held.agent.clone().expect("its agent");
    assert_eq!(agent_of(&h1, &team).as_deref(), Some(agent.as_str()));
    let meta = h1.agent(&agent);
    assert_eq!(meta.project_id, teamoverseer::PROJECT);
    assert_eq!(meta.engine, crate::model::EngineId::CLAUDE);
    assert_eq!(
        meta.model,
        h1.core
            .model_for(crate::model::EngineId::CLAUDE, "haiku".into())
    );
    assert_eq!(meta.mode, "default");
    assert!(h1
        .core
        .settings
        .read()
        .accounts
        .iter()
        .any(|a| a.id == meta.account));
    assert_eq!(held.projects, vec![p1.name.clone()]);
    // The instructions as read: Alice's admitted, Bob's (a member) refused.
    let by: Vec<(String, bool)> = held
        .directives
        .iter()
        .map(|d| (d.id.clone(), d.admitted))
        .collect();
    assert_eq!(by, vec![("c-1".into(), true), ("c-2".into(), false)]);
    // build-2 waits and says on which machine it runs; no agent there.
    read(&h2, &p2.id).await;
    let waiting = pass_until(&h2, &team, "waiting").await;
    assert_eq!(
        waiting.text,
        "En attente : l'Overseer d'équipe tourne sur la machine build-1"
    );
    assert!(agent_of(&h2, &team).is_none());

    // Its scope: the team's project, never a personal nor a private one; its tools see no other.
    let caller = Caller::Agent(agent.clone());
    let mut own = Vec::new();
    for name in ["perso", "secret"] {
        let r = crate::core_tests::repo(&h1.dir.join(name));
        own.push(
            h1.core
                .create_project(
                    &r.to_string_lossy(),
                    name,
                    "oklch(0.72 0.12 48)",
                    false,
                    None,
                    true,
                )
                .await
                .unwrap(),
        );
    }
    let (personal, private) = (own[0].clone(), own[1].clone());
    h1.core
        .projects
        .write()
        .iter_mut()
        .find(|x| x.id == private.id)
        .unwrap()
        .private = true;
    let sight = crate::mcp::resolve::Sight::of(&h1.core, &caller);
    assert!(sight.sees(&p1.id));
    assert!(!sight.sees(&personal.id));
    assert!(!sight.sees(&private.id));
    let in_team = h1.core.project(&p1.id).unwrap();
    assert!(teamoverseer::in_scope(&in_team, &team));
    assert!(!teamoverseer::in_scope(&personal, &team), "personal");
    let mut hidden = in_team.clone();
    hidden.private = true;
    assert!(!teamoverseer::in_scope(&hidden, &team), "private");
    let mut other = in_team.clone();
    other.team = Some("ff".repeat(16));
    assert!(!teamoverseer::in_scope(&other, &team), "another team");
    assert!(h1.core.overseer_calls(&caller));
    assert!(!h1.core.personal_overseer_calls(&caller));

    // Alice entrusts a ticket to the machine: the Overseer launches it there (her text: an administrator's).
    let mine = ha
        .core
        .ticket_create(&pa.id, draft(NIGHT, false))
        .await
        .unwrap();
    read(&ha, &pa.id).await;
    let entrusted = ha.core.team_entrust(&mine.id).await.unwrap();
    assert!(entrusted.team.as_ref().unwrap().assigned_machine);
    read(&ha, &pa.id).await;
    read(&h2, &p2.id).await;
    // build-2, without the lease, launches nothing.
    h2.core.team_overseer_pass().await;
    let at_2 = on_board(&h2, &p2.id, NIGHT);
    assert!(at_2.team.as_ref().unwrap().assigned_machine);
    assert!(!at_2.forced && at_2.column == Column::Todo);
    read(&h1, &p1.id).await;
    let at_1 = on_board(&h1, &p1.id, NIGHT);
    h1.core.team_overseer_pass().await;
    h1.wait("the entrusted ticket launched on the machine", |h| {
        ticket(h, &at_1.id).column == Column::Doing
    })
    .await;
    let s = read_status(&h1.core.data.root().join("teams"));
    let t = s.teams.iter().find(|t| t.team == team).unwrap();
    assert!(t.launched.contains(&at_1.key), "{:?}", t.launched);
    h1.wait("held by the machine", |h| {
        teamoverseer::Holding::of(&ticket(h, &at_1.id)) == teamoverseer::Holding::Machine
    })
    .await;

    // Bob entrusts one: a member's text, not launched on its own (`handoff.machineTakes`: an administrator's).
    let bobs = hb
        .core
        .ticket_create(&pb.id, draft("Le texte de Bob", false))
        .await
        .unwrap();
    read(&hb, &pb.id).await;
    hb.core.team_entrust(&bobs.id).await.unwrap();
    read(&hb, &pb.id).await;
    read(&h1, &p1.id).await;
    let bobs_1 = on_board(&h1, &p1.id, "Le texte de Bob");
    h1.core.team_overseer_pass().await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let still = ticket(&h1, &bobs_1.id);
    assert_eq!(still.column, Column::Todo);
    assert!(!still.forced);

    // Its proposal to Bob: in his box « À toi », not in Alice's; Bob accepts, the ticket is his.
    let proposed = h1
        .core
        .team_overseer_propose(
            &caller,
            &h1.core.project(&p1.id).unwrap(),
            ProposalKind::Entrust,
            Some("Bob Durand"),
            Some(&ticket(&h1, &bobs_1.id)),
            "Je te propose de reprendre « Le texte de Bob » toi-même.",
        )
        .await
        .unwrap();
    assert_eq!(proposed["to"], "Bob Durand");
    read(&hb, &pb.id).await;
    read(&ha, &pa.id).await;
    let views = hb.core.inbox_views(None).await.views;
    let view = views
        .iter()
        .find(|v| v.source == crate::inboxviews::ViewSource::TeamProposal)
        .cloned()
        .expect("the proposal in Bob's box");
    assert_eq!(view.by.as_deref(), Some("Overseer d’équipe · build-1"));
    assert_eq!(view.ticket_id.as_deref(), Some(bobs.id.as_str()));
    assert!(!ha
        .core
        .inbox_views(None)
        .await
        .views
        .iter()
        .any(|v| v.source == crate::inboxviews::ViewSource::TeamProposal));
    hb.core
        .inbox_view_act(&view.key, crate::inboxviews::ViewAct::Accept)
        .await
        .unwrap();
    assert!(ticket(&hb, &bobs.id).team.unwrap().assigned_me);
    read(&hb, &pb.id).await;
    read(&h1, &p1.id).await;
    let wakes = h1.core.team_overseer.wakes.load(Ordering::Acquire);
    h1.core.team_overseer_pass().await;
    assert!(
        h1.core.team_overseer.state.lock().teams[&team]
            .answered
            .len()
            == 1
    );
    let _ = wakes;
    read(&hb, &pb.id).await;
    assert!(!hb
        .core
        .inbox_views(None)
        .await
        .views
        .iter()
        .any(|v| v.source == crate::inboxviews::ViewSource::TeamProposal));

    // Never a ticket a member holds: Alice takes one; the Overseer may neither approve, move nor send it back.
    let alices = ha
        .core
        .ticket_create(&pa.id, draft("Le ticket d’Alice", false))
        .await
        .unwrap();
    read(&ha, &pa.id).await;
    ha.core.team_take(&linked, &alices.id).await.unwrap();
    read(&h1, &p1.id).await;
    let alices_1 = on_board(&h1, &p1.id, "Le ticket d’Alice");
    let refused = h1
        .core
        .team_overseer_hands_off(&caller, &ticket(&h1, &alices_1.id))
        .unwrap_err();
    assert!(
        format!("{refused:?}").contains("Alice Martin"),
        "{refused:?}"
    );
    let at = |t: &Ticket| crate::overseer::Place {
        project_id: Some(t.project_id.clone()),
        ticket_id: Some(t.id.clone()),
        release: None,
    };
    assert!(h1
        .core
        .overseer_gate(
            &caller,
            &[crate::overseer::Outgoing::Approve],
            &at(&ticket(&h1, &alices_1.id))
        )
        .is_err());
    // The ticket the machine holds: under Alice's instruction (an administrator, read and now), it goes out.
    h1.core
        .overseer_gate(
            &caller,
            &[crate::overseer::Outgoing::Merge],
            &at(&ticket(&h1, &at_1.id)),
        )
        .expect("under an administrator's instruction");
    // A push under Bob's instruction (a member): refused.
    let push = h1.core.overseer_gate(
        &caller,
        &[crate::overseer::Outgoing::Push],
        &crate::overseer::Place {
            project_id: Some(p1.id.clone()),
            ..Default::default()
        },
    );
    assert!(push.is_err());

    // Turned off: it gives the lease back; build-2 takes it and runs it.
    config(&h1, false, Vec::new());
    pass_until(&h1, &team, "off").await;
    let took = pass_until(&h2, &team, "held").await;
    assert!(took.agent.is_some());

    drop(ha);
    drop(hb);
    drop(h1);
    drop(h2);
    task.abort();
}
