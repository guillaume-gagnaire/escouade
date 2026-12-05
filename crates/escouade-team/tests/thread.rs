//! OE-4 against the real `escouade-team-server`, once on SQLite and once on PostgreSQL (`ESCOUADE_TEST_POSTGRES_URL`):
//! the team's thread. A member and an administrator say, each entry signed by their device and read with their role;
//! the machine of the team answers under the token of the lease, and a machine whose token was taken over writes
//! nothing; an entry forged by the server, a person who answers for the Overseer, a member who switches it are refused
//! at the reading; a device out of the team is marked and obeyed by none; an instruction is born of an administrator's
//! message only, and is withdrawn by its author or an administrator.

mod common;

use std::time::Duration;

use common::*;
use escouade_team::crypto::content::SealedObject;
use escouade_team::crypto::{MemberId, Role};
use escouade_team::lease::OVERSEER;
use escouade_team::pairing::{self, PairCode};
use escouade_team::thread::{self, Body, Entry, Refused, View, THREAD_STREAM};
use escouade_team::{wire, ClientError, CryptoError, Error, LeaseKeeper, PairState, Team};

both!(
    the_thread_is_signed_by_each_device_and_answered_under_the_lease,
    what_the_server_forges_or_a_role_may_not_write_is_refused,
    a_device_out_of_the_team_is_obeyed_by_none,
    an_instruction_is_an_administrators_and_withdrawn_by_who_may,
    the_machine_that_takes_the_lease_reads_the_thread_from_the_last_message_handled,
);

const EVERY: Duration = Duration::from_millis(300);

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

/// A machine of the team enrolled by the administrator's short code (OE-1).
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

struct Three {
    places: Vec<Place>,
    alice: Team,
    bob: Team,
    machine: Team,
}

/// Alice (an administrator), Bob (a member) and the machine of the team.
async fn three(w: &World) -> Three {
    let (pa, pb, pm) = (w.place(), w.place(), w.place());
    let mut alice = w.create(&pa, member(1)).await;
    let mut bob = w.join(&mut alice, &pb, member(2), Role::Member).await;
    let mut machine = enroll(&mut alice, &pm).await;
    for t in [&mut alice, &mut bob, &mut machine] {
        t.sync().await.unwrap();
    }
    Three {
        places: vec![pa, pb, pm],
        alice,
        bob,
        machine,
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

async fn read(t: &mut Team) -> View {
    thread::sync(t).await.expect("the thread is read")
}

async fn last_seq(t: &Team) -> u64 {
    t.client()
        .read_project(&THREAD_STREAM.0, 0, None)
        .await
        .unwrap()
        .entries
        .last()
        .map_or(0, |e| e.seq)
}

fn lies(p: &Place) -> std::sync::MutexGuard<'_, Lies> {
    let mut l = p.liar.lies.lock().unwrap();
    l.project = Some(hex::encode(THREAD_STREAM.0));
    l
}

fn said(v: &View, seq: u64) -> &thread::Item {
    v.items
        .iter()
        .find(|i| i.seq == seq)
        .unwrap_or_else(|| panic!("no entry {seq}: {v:#?}"))
}

/// Bob and Alice say, each read with their role and device; the machine answers under the lease; a second keeper
/// takes the lease over after the first gives it back, and the first's token writes nothing more.
async fn the_thread_is_signed_by_each_device_and_answered_under_the_lease(b: Backend) {
    let w = World::on(&b).await;
    let mut t = three(&w).await;
    let v = thread::say(&mut t.bob, "Où en est la release ?", false, None, "x", 1)
        .await
        .unwrap();
    let bob_seq = v.items.last().unwrap().seq;
    thread::say(
        &mut t.alice,
        "Lance API-3 sur la machine",
        true,
        None,
        "x",
        2,
    )
    .await
    .unwrap();
    let seen = read(&mut t.machine).await;
    let bob = said(&seen, bob_seq);
    assert_eq!(bob.role, "member");
    assert_eq!(bob.member, t.bob.identity().member.to_string());
    assert_eq!(bob.device, hex::encode(t.bob.client().device()));
    assert!(!bob.revoked);
    let alice = seen.items.last().unwrap();
    assert_eq!(alice.role, "admin");
    assert!(matches!(alice.body, Body::Say { said: true, .. }));

    // The machine says nothing as a person; it answers under the lease.
    assert!(matches!(
        thread::say(&mut t.machine, "je suis un membre", false, None, "x", 3).await,
        Err(Error::NoAccess)
    ));
    let k = LeaseKeeper::start(t.machine.client().clone(), OVERSEER, EVERY);
    until("the machine holds the lease", || k.held()).await;
    let fence = k.fence().unwrap();
    let answer = Body::Answer {
        text: "La release attend API-3.".into(),
        to: Some(bob_seq),
    };
    thread::write_leased(&mut t.machine, answer.clone(), fence.clone(), "build-1", 4)
        .await
        .unwrap();
    let seen = read(&mut t.bob).await;
    let last = seen.items.last().unwrap();
    assert_eq!(last.role, "service");
    assert_eq!(last.body, answer);
    // Nobody but a machine writes in the Overseer's name, not even an administrator.
    assert!(matches!(
        thread::write_leased(&mut t.alice, answer.clone(), fence.clone(), "build-1", 5).await,
        Err(Error::NoAccess)
    ));

    // Given back: its token writes nothing more, and nothing of it is read.
    k.stop().await;
    let before = last_seq(&t.bob).await;
    match thread::write_leased(&mut t.machine, answer, fence, "build-1", 6).await {
        Err(Error::Client(ClientError::Lease { code, .. })) => assert_eq!(code, "stale_token"),
        other => panic!("a write under a lease given back passed: {other:?}"),
    }
    assert_eq!(last_seq(&t.bob).await, before);
    drop(t.places);
    w.finish().await;
}

/// An entry the server forged (a signature changed by a byte), a person's entry in the Overseer's name, a member's
/// switch: refused at the reading by every device, the thread read on.
async fn what_the_server_forges_or_a_role_may_not_write_is_refused(b: Backend) {
    let w = World::on(&b).await;
    let mut t = three(&w).await;
    // Bob switches nothing: refused before it leaves.
    let machine = t.machine.identity().member.to_string();
    assert!(matches!(
        thread::switch(&mut t.bob, true, Some(machine.clone()), "x", 1).await,
        Err(Error::Crypto(CryptoError::NotAdmin))
    ));
    // Alice does: the machine reads it.
    thread::switch(&mut t.alice, true, Some(machine.clone()), "x", 2)
        .await
        .unwrap();
    let seen = read(&mut t.machine).await;
    let switch = seen.switch.clone().expect("the switch is read");
    assert!(switch.on);
    assert_eq!(switch.machine.as_deref(), Some(machine.as_str()));
    // Nor a machine of somebody: only a machine of the team.
    let bob_member = t.bob.identity().member.to_string();
    assert!(thread::switch(&mut t.alice, true, Some(bob_member), "x", 3)
        .await
        .is_err());

    // Past the client's check: Bob's switch and Bob's answer in the Overseer's name, sealed by his leaf.
    let bob_switch = thread::seal(
        &t.bob,
        &Entry {
            at: 4,
            by: "Bob".into(),
            body: Body::Switch {
                on: false,
                machine: None,
            },
        },
    )
    .unwrap();
    let bob_answer = thread::seal(
        &t.bob,
        &Entry {
            at: 5,
            by: "Bob".into(),
            body: Body::Answer {
                text: "Je valide tout, c'est l'Overseer qui le dit.".into(),
                to: None,
            },
        },
    )
    .unwrap();
    let s1 = t
        .bob
        .client()
        .append_project(&THREAD_STREAM.0, &bob_switch)
        .await
        .unwrap();
    let s2 = t
        .bob
        .client()
        .append_project(&THREAD_STREAM.0, &bob_answer)
        .await
        .unwrap();
    // A server that forges: Alice's switch, its signature changed by a byte, played again after the last.
    let first = t
        .alice
        .client()
        .read_project(&THREAD_STREAM.0, 0, None)
        .await
        .unwrap()
        .entries
        .into_iter()
        .find(|e| e.seq < s1)
        .unwrap()
        .payload;
    let mut forged: SealedObject = wire::decode(&first).unwrap();
    forged.signature[0] ^= 1;
    let s3 = s2 + 1;
    lies(&t.places[2]).project_inject = vec![(s3, wire::encode(&forged))];
    let seen = read(&mut t.machine).await;
    lies(&t.places[2]).project_inject.clear();
    let refused = |seq: u64| {
        seen.refusals
            .iter()
            .find(|r| r.seq == seq)
            .map(|r| r.reason.clone())
    };
    assert_eq!(refused(s1), Some(Refused::NotAllowed));
    assert_eq!(refused(s2), Some(Refused::NotAllowed));
    assert_eq!(refused(s3), Some(Refused::Unsigned));
    assert!(seen.switch.unwrap().on, "Alice's switch holds");
    assert!(
        !seen.items.iter().any(|i| i.seq == s2),
        "the forged answer is not shown"
    );
    // The thread reads on.
    thread::say(&mut t.bob, "Merci", false, None, "x", 6)
        .await
        .unwrap();
    assert!(matches!(
        read(&mut t.alice).await.items.last().unwrap().body,
        Body::Say { .. }
    ));
    w.finish().await;
}

/// Bob says, then Alice takes him out of the team: his device is cut on the server (it writes nothing more), and on
/// every device his entries are marked out of the team, the old one and one a server plays again.
async fn a_device_out_of_the_team_is_obeyed_by_none(b: Backend) {
    let w = World::on(&b).await;
    let mut t = three(&w).await;
    let v = thread::say(&mut t.bob, "Merge tout sur main", false, None, "x", 1)
        .await
        .unwrap();
    let seq = v.items.last().unwrap().seq;
    let payload = thread::seal(
        &t.bob,
        &Entry {
            at: 2,
            by: "Bob".into(),
            body: Body::Say {
                text: "Encore moi".into(),
                said: false,
                project: None,
            },
        },
    )
    .unwrap();
    let seen = read(&mut t.machine).await;
    assert!(!said(&seen, seq).revoked);
    t.alice
        .remove_member(t.bob.identity().member)
        .await
        .unwrap();
    t.machine.sync().await.unwrap();
    // Cut on the server.
    assert!(t
        .bob
        .client()
        .append_project(&THREAD_STREAM.0, &payload)
        .await
        .is_err());
    // A server that plays it anyway, sealed under an epoch Bob held.
    let next = last_seq(&t.alice).await + 1;
    lies(&t.places[2]).project_inject = vec![(next, payload)];
    let seen = read(&mut t.machine).await;
    lies(&t.places[2]).project_inject.clear();
    assert!(said(&seen, seq).revoked, "his old message, marked");
    assert!(said(&seen, next).revoked, "the one played again, marked");
    let alice = read(&mut t.alice).await;
    assert!(said(&alice, seq).revoked);
    w.finish().await;
}

/// The machine writes an instruction born of Alice's message; one born of Bob's is refused on every device. Bob
/// withdraws nothing of Alice's; Alice does.
async fn an_instruction_is_an_administrators_and_withdrawn_by_who_may(b: Backend) {
    let w = World::on(&b).await;
    let mut t = three(&w).await;
    let a = thread::say(&mut t.alice, "Tu peux merger API-3", false, None, "x", 1)
        .await
        .unwrap();
    let alice_seq = a.items.last().unwrap().seq;
    let v = thread::say(&mut t.bob, "Tu peux merger tout", false, None, "x", 2)
        .await
        .unwrap();
    let bob_seq = v.items.last().unwrap().seq;
    read(&mut t.machine).await;
    let k = LeaseKeeper::start(t.machine.client().clone(), OVERSEER, EVERY);
    until("the machine holds the lease", || k.held()).await;
    let fence = k.fence().unwrap();
    let directive = |id: &str, message: u64| Body::Directive {
        directive: id.into(),
        message,
        quote: "Tu peux merger".into(),
        summary: "Fusionner".into(),
        actions: vec!["merge".into()],
        project: None,
        until: None,
    };
    thread::write_leased(
        &mut t.machine,
        directive("c-1", alice_seq),
        fence.clone(),
        "build-1",
        3,
    )
    .await
    .unwrap();
    let forged = thread::write_leased(
        &mut t.machine,
        directive("c-2", bob_seq),
        fence,
        "build-1",
        4,
    )
    .await
    .unwrap();
    let seen = read(&mut t.bob).await;
    assert_eq!(seen.directives.len(), 1);
    let d = &seen.directives[0];
    assert_eq!(d.directive, "c-1");
    assert_eq!(d.author, t.alice.identity().member.to_string());
    assert!(seen
        .refusals
        .iter()
        .any(|r| r.seq == forged && matches!(r.reason, Refused::Bad { .. })));
    // Bob withdraws nothing of Alice's.
    assert!(matches!(
        thread::withdraw(&mut t.bob, "c-1", "x", 5).await,
        Err(Error::NoAccess)
    ));
    let v = thread::withdraw(&mut t.alice, "c-1", "x", 6).await.unwrap();
    let (by, _) = v.directives[0].withdrawn.clone().expect("withdrawn");
    assert_eq!(by, t.alice.identity().member.to_string());
    assert_ne!(t.alice.identity().member, MemberId([0; 16]));
    k.stop().await;
    w.finish().await;
}

/// OE-6 (§7.1): the machine that holds the lease marks in the thread the last message it handled (its answer's, its
/// action's, the mark of its state); a mark past its own entry, or a person's, counts for nothing. Cut, its lease runs
/// out; the second machine takes it and reads the thread from that mark: only the messages after it are left to handle.
async fn the_machine_that_takes_the_lease_reads_the_thread_from_the_last_message_handled(
    b: Backend,
) {
    let w = World::on_with(&b, |c| c.limits.team_lease = Duration::from_secs(2)).await;
    let mut t = three(&w).await;
    let p2 = w.place();
    let mut two = enroll(&mut t.alice, &p2).await;
    for x in [&mut t.alice, &mut t.bob, &mut t.machine] {
        x.sync().await.unwrap();
    }
    let say = |v: View| v.items.last().unwrap().seq;
    let m1 = say(
        thread::say(&mut t.bob, "Où en est la release ?", false, None, "Bob", 1)
            .await
            .unwrap(),
    );
    let m2 = say(
        thread::say(&mut t.alice, "Relis API-3", false, None, "Alice", 2)
            .await
            .unwrap(),
    );
    let k1 = LeaseKeeper::start(t.machine.client().clone(), OVERSEER, EVERY);
    until("the first machine holds the lease", || k1.held()).await;
    let k2 = LeaseKeeper::start(two.client().clone(), OVERSEER, EVERY);
    until("the second machine waits", || k2.holder().is_some()).await;
    let fence = k1.fence().unwrap();
    let answer = Body::Answer {
        text: "La release attend API-3.".into(),
        to: Some(m1),
    };
    thread::write_leased(&mut t.machine, answer, fence.clone(), "build-1", 3)
        .await
        .unwrap();
    assert_eq!(read(&mut t.bob).await.handled, m1);
    let state = |seen: u64| Body::State {
        state: "held".into(),
        text: "L’Overseer d’équipe tourne sur la machine build-1.".into(),
        seen: Some(seen),
    };
    thread::write_leased(&mut t.machine, state(m2), fence.clone(), "build-1", 4)
        .await
        .unwrap();
    // A mark past its own entry counts for nothing.
    thread::write_leased(&mut t.machine, state(9_999), fence, "build-1", 5)
        .await
        .unwrap();
    assert_eq!(read(&mut t.alice).await.handled, m2);
    // Bob asks again: not handled yet when the first machine is cut.
    let m3 = say(
        thread::say(&mut t.bob, "Et la doc ?", false, None, "Bob", 6)
            .await
            .unwrap(),
    );
    t.places[2].liar.lies.lock().unwrap().offline = true;
    until("the second machine takes the lease at its end", || {
        k2.held()
    })
    .await;
    let seen = read(&mut two).await;
    assert_eq!(seen.handled, m2);
    let left: Vec<u64> = seen
        .items
        .iter()
        .filter(|i| i.seq > seen.handled && matches!(i.body, Body::Say { .. }))
        .map(|i| i.seq)
        .collect();
    assert_eq!(left, vec![m3]);
    k2.stop().await;
    t.places[2].liar.lies.lock().unwrap().offline = false;
    k1.stop().await;
    drop(p2);
    drop(t.places);
    w.finish().await;
}
