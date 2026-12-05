//! OE-6 in the core, against the real `escouade-team-server` (a lease and claims of 3 s): Alice (an administrator), Bob
//! (a member) and three machines of the team, `build-1` active, `build-2` and `build-3` waiting. `build-1` launches the
//! ticket Alice entrusts to the machine, answers Bob in the thread, and proposes to Bob to take back his ticket
//! interrupted at his. Bob's board says « Pris par l'Overseer d'équipe (machine build-1) », and his own Overseer may not
//! touch it. `build-1` is cut from the server: one of the two waiting takes the lease once it runs out, reads the thread
//! from the last message `build-1` handled (Bob's first message is not answered twice, his second is), says so in the
//! thread, launches nothing that ran on `build-1`, and does not propose to Bob again what `build-1` proposed; the other
//! machine waits, and says on which one it runs.

use super::tests::{config, enroll, enroll_via, pass_until};
use super::*;
use crate::core_tests::{harness, Harness};
use crate::integrations::secrets::MemoryStore;
use crate::model::{Column, Ticket};
use crate::teamboard::tests::{draft, find, read, server_with, teams, Relay};
use crate::teams::{OverseerScreen, Teams};

/// The ticket Alice entrusts to the machine: its agent works for two minutes, on `build-1`.
const NIGHT: &str = "Le rapport de nuit [lent:120]";
/// Bob's, interrupted at his (nobody renews his claim of 3 s).
const BOBS: &str = "Le ticket de Bob [lent:120]";

fn on_board(h: &Harness, project: &str, title: &str) -> Ticket {
    find(h, project, title).unwrap_or_else(|| panic!("{title} on the board"))
}

fn status_of(h: &Harness, team: &str) -> Option<TeamStatus> {
    read_status(&h.core.data.root().join("teams"))
        .teams
        .into_iter()
        .find(|t| t.team == team)
}

/// Passes the machines until `what` holds on Bob's screen.
async fn until(
    machines: &[&Harness],
    bob: &Teams,
    team: &str,
    what: &str,
    holds: impl Fn(&OverseerScreen) -> bool,
) -> OverseerScreen {
    let mut last = None;
    for _ in 0..300 {
        for h in machines {
            h.core.team_overseer_pass().await;
        }
        let s = bob.overseer_screen(team).await.unwrap();
        if holds(&s) {
            return s;
        }
        last = Some(s);
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    panic!("never {what}: {last:#?}");
}

fn answers_to(s: &OverseerScreen, seq: u64) -> usize {
    s.items
        .iter()
        .filter(|i| i.kind == "answer" && i.to == Some(seq))
        .count()
}

/// The proposals of the team's Overseer in `h`'s box « À toi », by their ticket's key.
async fn proposals(h: &Harness) -> Vec<String> {
    h.core
        .inbox_views(None)
        .await
        .views
        .into_iter()
        .filter(|v| v.source == crate::inboxviews::ViewSource::TeamProposal)
        .map(|v| v.ticket_key.unwrap_or_default())
        .collect()
}

#[test]
fn a_waiting_machine_takes_the_lease_of_a_cut_one_reads_the_thread_on_and_launches_nothing_that_ran_there(
) {
    let run = std::thread::Builder::new()
        .stack_size(16 << 20)
        .spawn(|| {
            tokio::runtime::Builder::new_multi_thread()
                .worker_threads(4)
                .enable_all()
                .build()
                .unwrap()
                .block_on(takeover())
        })
        .unwrap();
    if let Err(panic) = run.join() {
        std::panic::resume_unwind(panic);
    }
}

async fn takeover() {
    // The lease renewed every half second (nextest runs each test in a process of its own).
    std::env::set_var("ESCOUADE_TEAM_OVERSEER_RENEW_MS", "500");
    let (server, host, task, dir) = server_with(|c| {
        c.limits.team_lease = Duration::from_secs(3);
        c.limits.claim_lease = Duration::from_secs(3);
    })
    .await;
    // build-1 reaches the server through a relay, to be cut from it.
    let relay = Relay::to(&host).await;
    let store = Arc::new(MemoryStore::default());
    let alice_t = teams(&dir.path().join("a"), store.clone());
    let bob_t = teams(&dir.path().join("b"), store.clone());
    let m_t: Vec<Arc<Teams>> = (1..=3)
        .map(|i| teams(&dir.path().join(format!("m{i}")), store.clone()))
        .collect();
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
    enroll_via(&alice_t, &m_t[0], &host, Some(&relay.host()), &team).await;
    enroll(&alice_t, &m_t[1], &host, &team).await;
    enroll(&alice_t, &m_t[2], &host, &team).await;
    for t in [&alice_t, &bob_t, &m_t[0], &m_t[1], &m_t[2]] {
        t.sync(&team).await.unwrap();
    }

    let ha = harness("cohabit-alice");
    let hb = harness("cohabit-bob");
    let hm: Vec<Harness> = (1..=3)
        .map(|i| harness(&format!("cohabit-build-{i}")))
        .collect();
    let mut all: Vec<(&Harness, &Arc<Teams>, String)> = vec![
        (&ha, &alice_t, "Alice Martin".into()),
        (&hb, &bob_t, "Bob Durand".into()),
    ];
    for (i, h) in hm.iter().enumerate() {
        all.push((h, &m_t[i], format!("build-{}", i + 1)));
    }
    let mut projects = Vec::new();
    for (h, t, name) in &all {
        {
            let mut s = h.core.settings.write();
            s.user_name = name.clone();
            s.mcp_enabled = true;
        }
        let (p, _) = h.project(false).await;
        h.core.set_teams((*t).clone());
        h.core.set_project_team(&p.id, Some(team.clone())).unwrap();
        projects.push(p);
    }
    let linked = ha
        .core
        .link_team_board(&projects[0].id, None)
        .await
        .unwrap();
    let journal = linked.team_project.clone().unwrap();
    for (i, (h, _, _)) in all.iter().enumerate().skip(1) {
        h.core
            .link_team_board(&projects[i].id, Some(journal.clone()))
            .await
            .unwrap();
    }
    let (pa, pb) = (&projects[0], &projects[1]);
    let pm: Vec<&crate::model::Project> = projects[2..].iter().collect();
    for (i, h) in hm.iter().enumerate() {
        h.core.set_team_machine(true);
        h.core.set_mcp_enabled(true).unwrap();
        read(h, &pm[i].id).await;
    }
    read(&ha, &pa.id).await;
    read(&hb, &pb.id).await;

    // build-1 takes the lease; build-2 and build-3 wait, and say on which machine it runs.
    config(&hm[0], true, Vec::new());
    pass_until(&hm[0], &team, "held").await;
    for (i, h) in hm.iter().enumerate().skip(1) {
        config(h, true, Vec::new());
        read(h, &pm[i].id).await;
        let w = pass_until(h, &team, "waiting").await;
        assert_eq!(
            w.text,
            "En attente : l'Overseer d'équipe tourne sur la machine build-1"
        );
    }

    // Alice entrusts a ticket to the machine: build-1 launches it.
    let night = ha
        .core
        .ticket_create(&pa.id, draft(NIGHT, false))
        .await
        .unwrap();
    read(&ha, &pa.id).await;
    ha.core.team_entrust(&night.id).await.unwrap();
    read(&ha, &pa.id).await;
    read(&hm[0], &pm[0].id).await;
    let night_1 = on_board(&hm[0], &pm[0].id, NIGHT);
    hm[0].core.team_overseer_pass().await;
    hm[0]
        .wait("the entrusted ticket launched on build-1", |h| {
            h.core.ticket(&night_1.id).unwrap().column == Column::Doing
        })
        .await;

    // Bob's board: « Pris par l'Overseer d'équipe (machine build-1) »; his own Overseer may not touch it.
    // Its claim lasts 3 s here: build-1 renews it as it does every 3 minutes.
    for i in 0..150 {
        hm[0].core.renew_team_claims().await;
        read(&hb, &pb.id).await;
        if find(&hb, &pb.id, NIGHT)
            .and_then(|t| t.team.and_then(|x| x.holder))
            .is_some_and(|h| h.machine && !h.interrupted)
        {
            break;
        }
        assert!(i < 149, "Bob never reads that the machine holds it");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    let at_bob = on_board(&hb, &pb.id, NIGHT);
    let h = at_bob.team.as_ref().unwrap().holder.clone().unwrap();
    assert_eq!(
        crate::teamcohabit::taken_line(&h, crate::i18n::Lang::Fr).as_deref(),
        Some("Pris par l’Overseer d’équipe (machine build-1)"),
        "{h:?}"
    );
    assert!(crate::teamcohabit::personal_refusal(&at_bob, crate::i18n::Lang::Fr).is_some());

    // Bob launches one of his own; nobody renews its claim: interrupted at his, build-1 proposes it to him.
    let bobs = hb
        .core
        .ticket_create(&pb.id, draft(BOBS, false))
        .await
        .unwrap();
    read(&hb, &pb.id).await;
    hb.core.ticket_start(&bobs.id).unwrap();
    for i in 0..150 {
        read(&hb, &pb.id).await;
        if hb
            .core
            .ticket(&bobs.id)
            .unwrap()
            .team
            .is_some_and(|x| x.holder.is_some_and(|h| h.mine))
        {
            break;
        }
        assert!(i < 149, "Bob's ticket never taken");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    let bobs_key = hb.core.ticket(&bobs.id).unwrap().key;
    tokio::time::sleep(Duration::from_secs(4)).await;
    for _ in 0..100 {
        read(&hm[0], &pm[0].id).await;
        hm[0].core.team_overseer_pass().await;
        read(&hb, &pb.id).await;
        if proposals(&hb).await.contains(&bobs_key) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    assert_eq!(proposals(&hb).await, vec![bobs_key.clone()]);

    // Bob asks in the thread: build-1 answers.
    let s = bob_t
        .overseer_say(
            &team,
            "Bonjour, quoi de neuf sur l’équipe ?",
            false,
            None,
            "Bob Durand",
        )
        .await
        .unwrap();
    let first = s.items.iter().rev().find(|i| i.kind == "say").unwrap().seq;
    until(&[&hm[0]], &bob_t, &team, "build-1 answered", |s| {
        answers_to(s, first) == 1
    })
    .await;

    // build-1 is cut from the server; Bob asks again meanwhile.
    relay.cut();
    let s = bob_t
        .overseer_say(
            &team,
            "Et la release, où en est-elle ?",
            false,
            None,
            "Bob Durand",
        )
        .await
        .unwrap();
    let second = s.items.iter().rev().find(|i| i.kind == "say").unwrap().seq;
    // Its lease runs out: one of the two waiting takes it.
    let waiting = [&hm[1], &hm[2]];
    let mut taker = None;
    for _ in 0..200 {
        for (i, h) in waiting.iter().enumerate() {
            // Its board read as the app reads it.
            read(h, &pm[i + 1].id).await;
            h.core.team_overseer_pass().await;
            if status_of(h, &team).is_some_and(|s| s.state == "held") {
                taker = Some(i + 1);
            }
        }
        if taker.is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    let taker = taker.unwrap_or_else(|| {
        let states: Vec<_> = hm
            .iter()
            .map(|h| status_of(h, &team).map(|s| (s.state, s.text)))
            .collect();
        panic!("a waiting machine takes the lease: {states:#?}")
    });
    let other = if taker == 1 { 2 } else { 1 };
    let (ht, hw) = (&hm[taker], &hm[other]);
    let name = format!("build-{}", taker + 1);

    // It says so in the thread: after build-1, the thread read from the last message handled, nothing launched again.
    let s = until(&[ht], &bob_t, &team, "the takeover said", |s| {
        s.items
            .iter()
            .any(|i| i.kind == "state" && i.text.contains("après build-1"))
    })
    .await;
    let said = s
        .items
        .iter()
        .find(|i| i.kind == "state" && i.text.contains("après build-1"))
        .unwrap();
    assert!(
        said.text.starts_with(&format!(
            "L’Overseer d’équipe reprend sur la machine {name}, après build-1 : le fil est relu depuis le dernier message traité (m-"
        )),
        "{}",
        said.text
    );
    assert!(
        said.text
            .contains("Rien de ce qui tourne ailleurs n’est relancé ici"),
        "{}",
        said.text
    );
    assert!(said.text.contains(&night_1.key), "{}", said.text);
    // Read on from the mark build-1 left: its answer to the first, before the second (the new machine's own mark has
    // gone on since, the second handled in the same pass).
    let seen: u64 = said
        .text
        .split("(m-")
        .nth(1)
        .and_then(|r| r.split(')').next())
        .and_then(|n| n.parse().ok())
        .unwrap_or_else(|| panic!("the mark in {}", said.text));
    assert!(
        seen >= first && seen < second,
        "{first} <= {seen} < {second}"
    );

    // Bob's second message answered by the new machine; his first not twice.
    let s = until(&[ht], &bob_t, &team, "the second answered", |s| {
        answers_to(s, second) == 1
    })
    .await;
    assert_eq!(answers_to(&s, first), 1);
    assert_eq!(s.lease.machine.as_deref(), Some(name.as_str()));

    // Nothing that ran on build-1 launched again; Bob's interruption not proposed twice.
    read(ht, &pm[taker].id).await;
    ht.core.team_overseer_pass().await;
    let night_t = on_board(ht, &pm[taker].id, NIGHT);
    assert!(night_t.agent_id.is_none() && !night_t.forced, "{night_t:?}");
    assert!(!status_of(ht, &team)
        .unwrap()
        .launched
        .contains(&night_1.key));
    read(&hb, &pb.id).await;
    assert_eq!(proposals(&hb).await, vec![bobs_key]);

    // The other machine waits, and says where it runs now.
    read(hw, &pm[other].id).await;
    let w = pass_until(hw, &team, "waiting").await;
    assert_eq!(
        w.text,
        format!("En attente : l'Overseer d'équipe tourne sur la machine {name}")
    );

    drop(ha);
    drop(hb);
    drop(hm);
    task.abort();
}
