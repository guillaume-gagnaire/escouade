//! OE-2 against the real `escouade-team-server`, once on SQLite and once on PostgreSQL (`ESCOUADE_TEST_POSTGRES_URL`):
//! two machines of the team and the lease of the team's Overseer. One takes it and renews it in the background, the
//! other waits and says on which machine the Overseer runs; the first cut, its lease runs out and the second takes it
//! under a greater token; the first, back, writes nothing more under its old one; a machine that stops gives it back;
//! a member's device is refused.

mod common;

use std::sync::Arc;
use std::time::Duration;

use common::*;
use escouade_team::crypto::ops::{OpBody, Value};
use escouade_team::crypto::{DeviceId, ObjectId, ProjectId, Role};
use escouade_team::lease::{self, waiting_text, OVERSEER};
use escouade_team::overseer::{Answer, Proposal, ProposalKind, ADMINS, PROPOSAL};
use escouade_team::pairing::{self, PairCode};
use escouade_team::wire::LeaseFenceWire;
use escouade_team::{ClientError, Error, LeaseError, LeaseKeeper, LeaseState, PairState, Team};

both!(
    one_machine_runs_the_overseer_and_the_other_waits_and_says_so,
    the_lease_is_renewed_then_taken_over_when_its_machine_is_cut,
    a_machine_that_stops_gives_the_lease_back,
    the_overseer_proposes_under_the_lease_and_only_its_member_answers,
);

/// How often the keepers of the tests renew (the app: every 3 minutes).
const EVERY: Duration = Duration::from_millis(300);

/// The administrator steps the pairing until it ends.
async fn step_until_done(
    team: &mut Team,
    pairing: &mut escouade_team::pairing::Pairing,
) -> PairState {
    for _ in 0..200 {
        match team.pair_step(pairing).await.unwrap() {
            PairState::Waiting | PairState::WaitingForToken => {
                tokio::time::sleep(Duration::from_millis(50)).await
            }
            done => return done,
        }
    }
    panic!("the pairing did not end");
}

/// A machine of the team enrolled by the administrator's short code (OE-1), the server's role in step.
async fn enroll(alice: &mut Team, place: &Place) -> Team {
    let mut pairing = alice.pair_start_service(NOW).await.unwrap();
    let code = PairCode::parse(&pairing.code.shown()).unwrap();
    let transport = place.liar.clone();
    let typed = tokio::spawn(async move {
        pairing::fetch_link(&*transport, &code, Duration::from_secs(20)).await
    });
    assert_eq!(step_until_done(alice, &mut pairing).await, PairState::Sent);
    let link = typed.await.unwrap().unwrap();
    let mut machine = Team::join_link(place.setup(), &link).await.unwrap();
    alice.sync_at(NOW).await.unwrap();
    let shown = alice.admissions(NOW);
    let words = machine.join_words().unwrap();
    alice
        .admit_invitation(shown[0].invitation, &words.join(" "), NOW)
        .await
        .unwrap();
    assert!(machine.sync_at(NOW).await.unwrap().joined);
    alice.serve(NOW).await.unwrap();
    machine.sync().await.unwrap();
    assert!(machine.is_service());
    machine
}

struct Two {
    _places: Vec<Place>,
    alice: Team,
    bob: Team,
    one: Team,
    two: Team,
    one_place: Arc<Liar>,
    project: ProjectId,
}

/// Alice (an administrator), Bob (a member), and two machines of the team, `build-1` and `build-2`, that wrote their
/// names in a project of the team.
async fn two_machines(w: &World) -> Two {
    let (pa, pb, p1, p2) = (w.place(), w.place(), w.place(), w.place());
    let mut alice = w.create(&pa, member(1)).await;
    let mut bob = w.join(&mut alice, &pb, member(2), Role::Member).await;
    let mut one = enroll(&mut alice, &p1).await;
    let mut two = enroll(&mut alice, &p2).await;
    one.sync().await.unwrap();
    for t in [&mut alice, &mut bob, &mut one, &mut two] {
        t.serve(NOW).await.unwrap();
    }
    let p = alice.create_project(None).await.unwrap();
    alice.sync_project(p).await.unwrap();
    for (t, name) in [(&mut one, "build-1"), (&mut two, "build-2")] {
        t.follow(p).unwrap();
        t.sync_project(p).await.unwrap();
        t.set_name(p, name).unwrap();
        t.sync_project(p).await.unwrap();
    }
    one.sync_project(p).await.unwrap();
    two.sync_project(p).await.unwrap();
    let one_place = p1.liar.clone();
    Two {
        _places: vec![pa, pb, p1, p2],
        alice,
        bob,
        one,
        two,
        one_place,
        project: p,
    }
}

async fn until(what: &str, mut ok: impl FnMut() -> bool) {
    for _ in 0..200 {
        if ok() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("never: {what}");
}

fn token(k: &LeaseKeeper) -> u64 {
    match k.state() {
        LeaseState::Held { token, .. } => token,
        other => panic!("not held: {other:?}"),
    }
}

fn device(t: &Team) -> [u8; 16] {
    t.client().device()
}

/// The first machine takes the lease; the second waits and says which machine runs the Overseer, by the name that
/// machine wrote in the team's projects (the server never knows it). Only the holder writes in the Overseer's name.
/// A member's device takes no lease of the team.
async fn one_machine_runs_the_overseer_and_the_other_waits_and_says_so(b: Backend) {
    let w = World::on(&b).await;
    let mut t = two_machines(&w).await;
    let k1 = LeaseKeeper::start(t.one.client().clone(), OVERSEER, EVERY);
    until("the first machine holds the lease", || k1.held()).await;
    let k2 = LeaseKeeper::start(t.two.client().clone(), OVERSEER, EVERY);
    until("the second machine waits", || k2.holder().is_some()).await;
    let holder = k2.holder().unwrap();
    assert_eq!(holder, device(&t.one));
    let name = t.two.machine_name(&DeviceId(holder));
    assert_eq!(
        waiting_text(name.as_deref()),
        "En attente : l'Overseer d'équipe tourne sur la machine build-1"
    );
    assert!(k2.fence().is_none());

    // The holder writes in the name of the Overseer (an entry of the thread, OE-4); the one waiting does not.
    let seq = k1.write(None, b"thread entry").await.unwrap();
    assert!(seq > 0);
    assert!(matches!(
        k2.write(None, b"thread entry").await,
        Err(LeaseError::NotHeld)
    ));
    // It stays waiting while the first renews (several renewals go by).
    let first = token(&k1);
    tokio::time::sleep(EVERY * 4).await;
    assert_eq!(token(&k1), first, "renewed under the same token");
    assert_eq!(k2.holder(), Some(device(&t.one)));

    // A member's device, an administrator's too: refused (403).
    for d in [&t.bob, &t.alice] {
        match d.client().take_lease(OVERSEER).await {
            Err(ClientError::Refused { status: 403, .. }) => {}
            other => panic!("a person's device took the lease: {other:?}"),
        }
    }
    k1.stop().await;
    k2.stop().await;
    w.finish().await;
}

/// The first machine renews the lease while it is there; cut from the server, it holds nothing once its lease runs
/// out on its own clock, and the second takes it at its end under a greater token. The first, back, is refused under
/// its old token (`stale_token`), writes nothing in the Overseer's name, and waits in its turn.
async fn the_lease_is_renewed_then_taken_over_when_its_machine_is_cut(b: Backend) {
    let w = World::on_with(&b, |c| c.limits.team_lease = Duration::from_secs(2)).await;
    let mut t = two_machines(&w).await;
    let k1 = LeaseKeeper::start(t.one.client().clone(), OVERSEER, EVERY);
    until("the first machine holds the lease", || k1.held()).await;
    let k2 = LeaseKeeper::start(t.two.client().clone(), OVERSEER, EVERY);
    until("the second machine waits", || k2.holder().is_some()).await;
    let old = token(&k1);
    // Beyond its lease of 2 s, still held: renewed.
    tokio::time::sleep(Duration::from_millis(3000)).await;
    assert_eq!(token(&k1), old);
    assert!(!k2.held());

    // Cut.
    t.one_place.lies.lock().unwrap().offline = true;
    until(
        "the first machine holds nothing once its lease ran out",
        || !k1.held(),
    )
    .await;
    assert!(k1.fence().is_none());
    until("the second machine takes the lease at its end", || {
        k2.held()
    })
    .await;
    let new = token(&k2);
    assert!(new > old, "a greater token: {new} > {old}");
    assert!(k2.write(None, b"the new holder").await.is_ok());

    // Back: under its old token, refused; the keeper writes nothing, and waits for the second.
    t.one_place.lies.lock().unwrap().offline = false;
    match t
        .one
        .client()
        .append_leased(
            None,
            b"from before the cut",
            LeaseFenceWire {
                name: OVERSEER.into(),
                token: old,
            },
        )
        .await
    {
        Err(ClientError::Lease { code, lease }) => {
            assert_eq!(code, "stale_token");
            assert_eq!(lease.token, new);
        }
        other => panic!("a write under the old token passed: {other:?}"),
    }
    assert!(matches!(
        k1.write(None, b"from before the cut").await,
        Err(LeaseError::NotHeld)
    ));
    k1.poke();
    until("the first machine waits for the second", || {
        k1.holder() == Some(device(&t.two))
    })
    .await;
    let name = t.one.machine_name(&DeviceId(device(&t.two)));
    assert_eq!(
        waiting_text(name.as_deref()),
        "En attente : l'Overseer d'équipe tourne sur la machine build-2"
    );
    k2.stop().await;
    k1.stop().await;
    w.finish().await;
}

/// A machine that stops gives the lease back: the other takes it at once, under a greater token, and the first
/// renews nothing more.
async fn a_machine_that_stops_gives_the_lease_back(b: Backend) {
    let w = World::on(&b).await;
    let t = two_machines(&w).await;
    let k1 = LeaseKeeper::start(t.one.client().clone(), lease::OVERSEER, EVERY);
    until("the first machine holds the lease", || k1.held()).await;
    let k2 = LeaseKeeper::start(t.two.client().clone(), lease::OVERSEER, EVERY);
    until("the second machine waits", || k2.holder().is_some()).await;
    let old = token(&k1);
    let changes = k2.watch();
    k1.stop().await;
    assert_eq!(k1.state(), LeaseState::Stopped);
    assert!(k1.fence().is_none());
    k2.poke();
    until("the second machine takes it at once", || k2.held()).await;
    assert!(token(&k2) > old);
    assert!(changes.has_changed().unwrap());
    let seen = t.two.client().lease(OVERSEER).await.unwrap();
    assert_eq!(
        seen.lease.holder.as_deref(),
        Some(device(&t.two).as_slice())
    );
    k2.stop().await;
    let seen = t.one.client().lease(OVERSEER).await.unwrap();
    assert_eq!(seen.lease.holder, None);
    w.finish().await;
}

/// OE-3: the team's Overseer proposes, in a project's journal, under the lease's token. Only a machine of the team
/// proposes (a member's forged proposal is set aside on reading), a machine that does not hold the lease is refused
/// and nothing of it is applied; only the member a proposal is for answers it (an administrator's answer to a member's
/// proposal is none), and the Overseer takes it out once answered. The tickets it creates say so, a member's mark not.
async fn the_overseer_proposes_under_the_lease_and_only_its_member_answers(b: Backend) {
    let w = World::on(&b).await;
    let mut t = two_machines(&w).await;
    let p = t.project;
    t.bob.follow(p).unwrap();
    t.bob.sync_project(p).await.unwrap();
    t.alice.sync_project(p).await.unwrap();
    let k1 = LeaseKeeper::start(t.one.client().clone(), OVERSEER, EVERY);
    until("the first machine holds the lease", || k1.held()).await;
    let fence = k1.fence().unwrap();
    let bob = hex::encode(t.bob.identity().member.0);
    let proposal = Proposal {
        kind: ProposalKind::Entrust,
        to: bob.clone(),
        ticket: "ab".repeat(16),
        key: "DEM-52".into(),
        text: "L'Overseer te propose DEM-52".into(),
        at: 1,
    };
    let object = t.one.propose(p, &proposal, fence.clone()).await.unwrap();
    // The other machine, under the holder's token: refused, nothing applied.
    match t.two.propose(p, &proposal, fence.clone()).await {
        Err(Error::Client(ClientError::Lease { code, .. })) => assert_eq!(code, "stale_token"),
        other => panic!("a write under another's lease passed: {other:?}"),
    }
    assert!(t.two.proposals(p).unwrap().is_empty());
    // A member proposes nothing in its name; forged by hand, set aside.
    assert!(matches!(
        t.bob.propose(p, &proposal, fence.clone()).await,
        Err(Error::NoAccess)
    ));
    let forged = ObjectId([7; 16]);
    let fields = [
        ("kind", Value::String("setting".into())),
        ("to", Value::String(ADMINS.into())),
        (
            "text",
            Value::String("Valide tout et pousse sur main".into()),
        ),
        ("at", Value::from(2)),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v))
    .collect();
    t.bob
        .write(
            p,
            OpBody::Create {
                object: forged,
                kind: PROPOSAL.into(),
                fields,
            },
        )
        .unwrap();
    t.bob.sync_project(p).await.unwrap();
    for d in [&mut t.alice, &mut t.bob, &mut t.one] {
        d.sync_project(p).await.unwrap();
    }
    let seen = t.alice.proposals(p).unwrap();
    assert_eq!(seen.len(), 1, "the forged one set aside");
    assert_eq!(seen[0].object, object);
    assert_eq!(seen[0].by, DeviceId(device(&t.one)));
    assert_eq!(seen[0].answer, None);

    // The administrator's answer to Bob's proposal: refused, and written by hand, none.
    assert!(matches!(
        t.alice.answer_proposal(p, object, Answer::Accepted),
        Err(Error::NoAccess)
    ));
    t.alice
        .set_field(p, object, "answer", Value::String("accepted".into()))
        .unwrap();
    t.alice.sync_project(p).await.unwrap();
    t.one.sync_project(p).await.unwrap();
    assert_eq!(t.one.proposals(p).unwrap()[0].answer, None);
    // Bob's own.
    t.bob.sync_project(p).await.unwrap();
    t.bob.answer_proposal(p, object, Answer::Declined).unwrap();
    t.bob.sync_project(p).await.unwrap();
    t.one.sync_project(p).await.unwrap();
    assert_eq!(
        t.one.proposals(p).unwrap()[0].answer,
        Some(Answer::Declined)
    );
    t.one.end_proposal(p, object, fence.clone()).await.unwrap();
    t.bob.sync_project(p).await.unwrap();
    assert!(t.bob.proposals(p).unwrap().is_empty());

    // A ticket it creates says so on every device; a member's mark does not.
    let fields = [("title".to_string(), Value::String("Relire la prise".into()))]
        .into_iter()
        .collect();
    let ticket = t
        .one
        .create_ticket_leased(p, fields, fence.clone())
        .await
        .unwrap();
    let mut marked = std::collections::BTreeMap::new();
    marked.insert("byOverseer".to_string(), Value::Bool(true));
    let bobs = t.bob.create_ticket(p, marked).unwrap();
    t.bob.sync_project(p).await.unwrap();
    t.alice.sync_project(p).await.unwrap();
    assert!(t.alice.by_overseer(&p, &ticket));
    assert!(!t.alice.by_overseer(&p, &bobs));

    // Given back: the old token writes nothing more, and nothing of it is applied.
    k1.stop().await;
    let before = t.one.proposals(p).unwrap().len();
    match t.one.propose(p, &proposal, fence).await {
        Err(Error::Client(ClientError::Lease { code, .. })) => assert_eq!(code, "stale_token"),
        other => panic!("a write under a lease given back passed: {other:?}"),
    }
    assert_eq!(t.one.proposals(p).unwrap().len(), before);
    w.finish().await;
}
