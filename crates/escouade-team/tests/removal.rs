//! « Retirer » a person, to the end (ESC-914), against the real `escouade-team-server`: every device of their account is
//! out of the team, those its group never had too; a removal cut midway ends when it is asked again; of two
//! administrators who remove each other one stays; the person leaves the projects kept to some members, and their open
//! invitations let no one in. On SQLite, and on PostgreSQL when `ESCOUADE_TEST_POSTGRES_URL` is set.

#[macro_use]
mod common;

use std::sync::atomic::Ordering;

use common::*;
use escouade_team::crypto::{MemberId, Purpose, Role};
use escouade_team::{Applied, ClientError, CryptoError, Error, Team};
use escouade_team_server::db::Waiting;

both!(
    every_device_of_the_account_goes_those_the_group_never_had_too,
    a_device_of_the_person_with_an_account_of_its_own_goes_too,
    a_removal_cut_after_the_server_ends_when_asked_again,
    a_removal_whose_answer_was_lost_is_done_when_asked_again,
    of_two_administrators_who_remove_each_other_one_stays,
    the_person_leaves_the_projects_kept_to_some_members_for_good,
    the_open_invitations_of_the_person_let_no_one_in,
    an_invitation_asked_before_the_removal_is_not_registered_after_it,
    the_guest_of_a_member_on_the_account_of_another_leaves_alone,
    an_older_server_says_it_does_not_have_the_route,
);

/// Every device reads the team and does its online work, twice.
async fn settle(teams: &mut [&mut Team]) {
    for _ in 0..2 {
        for t in teams.iter_mut() {
            t.sync().await.unwrap();
            t.serve(NOW).await.unwrap();
        }
    }
}

/// The places still open in the team on the server, but the founder's the tests' token makes (`new_team_token`).
async fn on_the_server(w: &World, t: &Team) -> Vec<Vec<u8>> {
    let app = w.server.server.app();
    let store = &app.store;
    let mut open = Vec::new();
    for d in store.devices(t.id()).await.unwrap() {
        let placeholder = d.seen_at.is_none() && d.role == escouade_team_server::db::Role::Admin;
        if d.revoked_at.is_none() && !placeholder {
            open.push(d.id.to_vec());
        }
    }
    open.sort();
    open
}

fn ids(teams: &[&Team]) -> Vec<Vec<u8>> {
    let mut ids: Vec<Vec<u8>> = teams
        .iter()
        .map(|t| t.identity().device.0.to_vec())
        .collect();
    ids.sort();
    ids
}

fn out(e: Error) {
    assert!(matches!(e, Error::Client(ClientError::NotInTeam)), "{e}");
}

/// A device added to the account of `t` by its code (MT-8): the server has it in the teams of `t`, their group not yet.
async fn added(w: &World, t: &Team, admitted: bool) -> [u8; 16] {
    let app = w.server.server.app();
    let by = t.identity().device.0;
    let of = app.store.device(by).await.unwrap().unwrap();
    let mut random = [0u8; 64];
    getrandom::fill(&mut random).unwrap();
    let (key, grant) = random.split_at(32);
    let grant: [u8; 32] = grant.try_into().unwrap();
    let now = escouade_team_server::util::now();
    let made = app
        .store
        .add_account_device(
            of.account,
            key.try_into().unwrap(),
            vec![t.id()],
            Waiting {
                until: now + 600,
                grant,
                by,
            },
            now,
            app.quotas(),
        )
        .await
        .unwrap();
    if admitted {
        app.store
            .admit_account_device(of.account, by, grant, now)
            .await
            .unwrap()
            .unwrap();
    }
    made.id
}

/// One more device of `who`, by their link: an account of its own on the server.
async fn own_device(alice: &mut Team, owner: &mut Team, place: &Place, who: MemberId) -> Team {
    let invited = owner
        .invite_for(Purpose::OwnDevice(who), NOW, 3600)
        .await
        .unwrap();
    settle(&mut [&mut *alice, &mut *owner]).await;
    let mut device = Team::join_link(place.setup(), &invited.link).await.unwrap();
    owner.sync().await.unwrap();
    let request = owner.requests().last().cloned().unwrap();
    let words = device.join_words().unwrap().join(" ");
    owner.admit(&request, &words, NOW).await.unwrap();
    assert!(device.sync().await.unwrap().joined);
    alice.sync().await.unwrap();
    device
}

async fn every_device_of_the_account_goes_those_the_group_never_had_too(b: Backend) {
    let w = World::on(&b).await;
    let (pa, pb, pc) = (w.place(), w.place(), w.place());
    let mut alice = w.create(&pa, member(1)).await;
    let mut bob = w.join(&mut alice, &pb, member(2), Role::Member).await;
    let carol = w.join(&mut alice, &pc, member(3), Role::Member).await;
    let (admitted, waits) = (added(&w, &bob, true).await, added(&w, &bob, false).await);
    let there = on_the_server(&w, &alice).await;
    assert!(there.contains(&admitted.to_vec()) && there.contains(&waits.to_vec()));

    assert!(matches!(
        alice.remove_member(member(2)).await.unwrap(),
        Applied::Done { .. }
    ));
    assert_eq!(on_the_server(&w, &alice).await, ids(&[&alice, &carol]));
    assert_eq!(alice.roster().unwrap().role(&member(2)), None);
    out(bob.sync().await.unwrap_err());
    w.finish().await;
}

async fn a_device_of_the_person_with_an_account_of_its_own_goes_too(b: Backend) {
    let w = World::on(&b).await;
    let (pa, pb, pl, pp) = (w.place(), w.place(), w.place(), w.place());
    let mut alice = w.create(&pa, member(1)).await;
    let mut bob = w.join(&mut alice, &pb, member(2), Role::Member).await;
    let mut laptop = own_device(&mut alice, &mut bob, &pl, member(2)).await;
    // A third one, entered on the server by Bob's link, its words not compared: the group does not have it.
    let invited = bob
        .invite_for(Purpose::OwnDevice(member(2)), NOW, 3600)
        .await
        .unwrap();
    settle(&mut [&mut alice, &mut bob]).await;
    let mut phone = Team::join_link(pp.setup(), &invited.link).await.unwrap();
    // And one added to the laptop's account.
    added(&w, &laptop, true).await;

    alice.remove_member(member(2)).await.unwrap();
    assert_eq!(on_the_server(&w, &alice).await, ids(&[&alice]));
    for t in [&mut bob, &mut laptop, &mut phone] {
        out(t.sync().await.unwrap_err());
    }
    w.finish().await;
}

async fn a_removal_cut_after_the_server_ends_when_asked_again(b: Backend) {
    let w = World::on(&b).await;
    let (pa, pb, pc) = (w.place(), w.place(), w.place());
    let mut alice = w.create(&pa, member(1)).await;
    let mut bob = w.join(&mut alice, &pb, member(2), Role::Member).await;
    let mut carol = w.join(&mut alice, &pc, member(3), Role::Member).await;
    let epoch = alice.epoch().unwrap();
    // The network goes as the commit leaves: the server has taken Bob out, the group has not.
    let (there, go) = pa.liar.hold_next_commit();
    let (cut, ()) = tokio::join!(alice.remove_member(member(2)), async {
        there.await.unwrap();
        w.relay.cut();
        w.relay.point_to(dead_address().await);
        go.send(()).unwrap();
    });
    assert!(matches!(cut, Err(Error::Client(ClientError::Net(_)))));
    w.relay.point_to(w.server.addr);
    assert_eq!(alice.roster().unwrap().role(&member(2)), Some(Role::Member));
    out(bob.sync().await.unwrap_err());

    // Alice's app starts again, and she asks it again.
    let id = alice.id();
    drop(alice);
    let mut alice = Team::open(pa.setup(), id).unwrap();
    assert_eq!(
        alice.remove_member(member(2)).await.unwrap(),
        Applied::Done { epoch: epoch + 1 }
    );
    carol.sync().await.unwrap();
    assert_eq!(carol.roster().unwrap().role(&member(2)), None);
    // Once more, and for someone who never was there: done already.
    for who in [member(2), member(9)] {
        assert_eq!(
            alice.remove_member(who).await.unwrap(),
            Applied::AlreadyDone
        );
    }
    assert_eq!(alice.epoch().unwrap(), epoch + 1);
    w.finish().await;
}

/// A closed port: the server cannot be reached.
async fn dead_address() -> std::net::SocketAddr {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    l.local_addr().unwrap()
}

async fn a_removal_whose_answer_was_lost_is_done_when_asked_again(b: Backend) {
    let w = World::on(&b).await;
    let (pa, pb) = (w.place(), w.place());
    let mut alice = w.create(&pa, member(1)).await;
    let _bob = w.join(&mut alice, &pb, member(2), Role::Member).await;
    let epoch = alice.epoch().unwrap();
    pa.liar.lies.lock().unwrap().lose_commit_answer = true;
    assert!(alice.remove_member(member(2)).await.is_err());
    // The commit was in: found in the stream, not made twice.
    assert_eq!(
        alice.remove_member(member(2)).await.unwrap(),
        Applied::AlreadyDone
    );
    assert_eq!(alice.epoch().unwrap(), epoch + 1);
    assert_eq!(alice.members().unwrap().len(), 1);
    w.finish().await;
}

async fn of_two_administrators_who_remove_each_other_one_stays(b: Backend) {
    let w = World::on(&b).await;
    for _ in 0..4 {
        let (pa, pb, pc) = (w.place(), w.place(), w.place());
        let mut alice = w.create(&pa, member(1)).await;
        let mut bob = w.join(&mut alice, &pb, member(2), Role::Admin).await;
        let mut carol = w.join(&mut alice, &pc, member(3), Role::Member).await;
        settle(&mut [&mut alice, &mut bob, &mut carol]).await;
        let (a, b) = tokio::join!(alice.remove_member(member(2)), bob.remove_member(member(1)));
        let (mut winner, mut loser, lost, gone) = match (a, b) {
            (Ok(_), Err(lost)) => (alice, bob, lost, member(2)),
            (Err(lost), Ok(_)) => (bob, alice, lost, member(1)),
            both => panic!("one alone stays: {both:?}"),
        };
        // Told that they are out of the team, not that their server misbehaves.
        out(lost);
        out(loser.sync().await.unwrap_err());
        winner.sync().await.unwrap();
        let roster = winner.roster().unwrap();
        assert_eq!(roster.role(&gone), None);
        assert_eq!(
            roster
                .members
                .values()
                .filter(|r| **r == Role::Admin)
                .count(),
            1
        );
        carol.sync().await.unwrap();
        assert_eq!(carol.roster().unwrap(), roster);
    }
    w.finish().await;
}

async fn the_person_leaves_the_projects_kept_to_some_members_for_good(b: Backend) {
    let w = World::on(&b).await;
    let (pa, pb, pc) = (w.place(), w.place(), w.place());
    let mut alice = w.create(&pa, member(1)).await;
    let mut bob = w.join(&mut alice, &pb, member(2), Role::Member).await;
    let mut carol = w.join(&mut alice, &pc, member(3), Role::Member).await;
    settle(&mut [&mut alice, &mut bob, &mut carol]).await;
    let kept = alice
        .create_project(Some([member(1), member(2)].into_iter().collect()))
        .await
        .unwrap();
    settle(&mut [&mut alice, &mut bob, &mut carol]).await;
    alice.sync_access(kept).await.unwrap();
    assert!(bob.device().in_project(&kept));
    let bobs = bob.identity().device.0.to_vec();
    let listed = |t: &Team| {
        let client = t.client().clone();
        async move { client.access(&kept.0).await.unwrap().devices }
    };
    assert!(listed(&alice).await.iter().any(|d| **d == bobs));
    let before = alice.device().project_epoch(&kept).unwrap();

    alice.remove_member(member(2)).await.unwrap();
    // On the server at once; in the project's group as soon as a device of it works online.
    assert!(!listed(&alice).await.iter().any(|d| **d == bobs));
    alice.serve(NOW).await.unwrap();
    assert!(alice.device().project_epoch(&kept).unwrap() > before);
    assert!(!alice.project_members(&kept).unwrap().contains(&member(2)));
    let after = alice.device().project_epoch(&kept).unwrap();

    // Bob comes back by an invitation, on the same device: in the team, not in the project.
    bob.forget().unwrap();
    let mut bob = w.join(&mut alice, &pb, member(4), Role::Member).await;
    settle(&mut [&mut alice, &mut bob, &mut carol]).await;
    alice.sync_access(kept).await.unwrap();
    assert!(!bob.device().in_project(&kept));
    assert!(!listed(&alice).await.iter().any(|d| **d == bobs));
    assert_eq!(alice.device().project_epoch(&kept).unwrap(), after);
    assert!(bob.client().read_project(&kept.0, 0, None).await.is_err());
    w.finish().await;
}

async fn the_open_invitations_of_the_person_let_no_one_in(b: Backend) {
    let w = World::on(&b).await;
    let (pa, pb, pg, pn) = (w.place(), w.place(), w.place(), w.place());
    let mut alice = w.create(&pa, member(1)).await;
    let mut bob = w.join(&mut alice, &pb, member(2), Role::Admin).await;
    settle(&mut [&mut alice, &mut bob]).await;
    // Bob, an administrator, invited two people: one entered on the server and waits for him, one did not come yet.
    let mut invite = Vec::new();
    for _ in 0..2 {
        let made = bob
            .invite_for(Purpose::NewMember(Role::Member), NOW, 3600)
            .await
            .unwrap();
        assert!(made.ready);
        invite.push(made.link);
    }
    let mut guest = Team::join_link(pg.setup(), &invite[0]).await.unwrap();
    assert_eq!(on_the_server(&w, &alice).await.len(), 3);

    alice.remove_member(member(2)).await.unwrap();
    assert_eq!(on_the_server(&w, &alice).await, ids(&[&alice]));
    out(guest.sync().await.unwrap_err());
    assert!(matches!(
        Team::join_link(pn.setup(), &invite[1]).await,
        Err(Error::InvitationUnknown)
    ));
    // Nothing of theirs waits at Alice's: she makes an invitation of her own.
    alice.serve(NOW).await.unwrap();
    assert!(alice.admissions(NOW).is_empty());
    w.join(&mut alice, &pn, member(5), Role::Member).await;
    w.finish().await;
}

async fn an_invitation_asked_before_the_removal_is_not_registered_after_it(b: Backend) {
    let w = World::on(&b).await;
    let (pa, pb, pd, pn) = (w.place(), w.place(), w.place(), w.place());
    let mut alice = w.create(&pa, member(1)).await;
    let mut bob = w.join(&mut alice, &pb, member(2), Role::Member).await;
    let mut dave = w.join(&mut alice, &pd, member(4), Role::Admin).await;
    settle(&mut [&mut alice, &mut bob, &mut dave]).await;
    let invited = bob
        .invite_for(Purpose::OwnDevice(member(2)), NOW, 3600)
        .await
        .unwrap();
    assert!(!invited.ready);
    // Dave has read Bob's request and not his removal: he registers nothing, and goes on with his work.
    dave.sync().await.unwrap();
    alice.remove_member(member(2)).await.unwrap();
    assert_eq!(dave.serve(NOW).await.unwrap().granted, 0);
    assert!(matches!(
        Team::join_link(pn.setup(), &invited.link).await,
        Err(Error::InvitationUnknown)
    ));
    settle(&mut [&mut dave, &mut alice]).await;
    assert!(alice.client().enrollments().await.unwrap().is_empty());
    w.finish().await;
}

/// Carol, a member, took Bob's link on a second device of her own account: it waits for Bob. It goes with him; she
/// stays.
async fn the_guest_of_a_member_on_the_account_of_another_leaves_alone(b: Backend) {
    let w = World::on(&b).await;
    let (pa, pb, pc) = (w.place(), w.place(), w.place());
    let mut alice = w.create(&pa, member(1)).await;
    let mut bob = w.join(&mut alice, &pb, member(2), Role::Admin).await;
    let mut carol = w.join(&mut alice, &pc, member(3), Role::Member).await;
    settle(&mut [&mut alice, &mut bob, &mut carol]).await;
    let made = bob
        .invite_for(Purpose::NewMember(Role::Member), NOW, 3600)
        .await
        .unwrap();
    // Her second device, out of the team on the server, then in by Bob's link.
    let app = w.server.server.app();
    let second = added(&w, &carol, true).await;
    let now = escouade_team_server::util::now();
    app.store.revoke(alice.id(), second, now - 5).await.unwrap();
    app.store
        .enroll(
            escouade_team_server::util::token_hash(&made.link.server_token()),
            escouade_team_server::db::Enrollee::Signed(second),
            now,
            app.quotas(),
        )
        .await
        .unwrap();
    alice.remove_member(member(2)).await.unwrap();
    assert_eq!(on_the_server(&w, &alice).await, ids(&[&alice, &carol]));
    carol.sync().await.unwrap();
    w.finish().await;
}

async fn an_older_server_says_it_does_not_have_the_route(b: Backend) {
    let w = World::on(&b).await;
    let (pa, pb) = (w.place(), w.place());
    let mut alice = w.create(&pa, member(1)).await;
    let mut bob = w.join(&mut alice, &pb, member(2), Role::Member).await;
    pa.liar.lies.lock().unwrap().unserved = Some("/members/remove".into());
    assert!(matches!(
        alice.remove_member(member(2)).await,
        Err(Error::Client(ClientError::NotServed))
    ));
    // Nothing done by halves.
    bob.sync().await.unwrap();
    assert_eq!(alice.roster().unwrap().role(&member(2)), Some(Role::Member));
    assert_eq!(pa.liar.conflicts.load(Ordering::SeqCst), 0);
    // Not an administrator's gesture on oneself either.
    assert!(matches!(
        bob.remove_member(member(1)).await,
        Err(Error::Crypto(CryptoError::NotAdmin))
    ));
    w.finish().await;
}
