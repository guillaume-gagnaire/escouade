//! « Retirer » takes the whole person out of the server, and nobody else (ESC-917, SR7-02), against the real
//! `escouade-team-server`: whatever ids their leaves say, none of their devices stays there; an administrator's device
//! compares the server's list to the group and revokes what has nothing to do there any more, never a device that is
//! entering, whichever way it comes; the list never changes the group; and the removal is done once the server, read
//! again, says so. On SQLite, and on PostgreSQL when `ESCOUADE_TEST_POSTGRES_URL` is set.

#[macro_use]
mod common;

use std::time::Duration;

use common::*;
use escouade_team::bycode::{self, Entered};
use escouade_team::crypto::teamcode::CardAdmin;
use escouade_team::crypto::{
    Arrival, Change, DeviceId, DeviceKind, Identity, Intro, InvitationError, Purpose, Role, Roster,
    TeamCode, TeamDevice,
};
use escouade_team::recovery::Choice;
use escouade_team::teamcode::{self, Context, Expiry, Gesture};
use escouade_team::wire::{self, DeviceInfo, Kind, TeamMessage};
use escouade_team::{account, Applied, ClientError, CryptoError, Error, PairCode, Team};
use escouade_team_server::db::{Enrollee, Waiting};
use escouade_team_server::util;

both!(
    a_removal_takes_nobody_else_out,
    a_removed_member_whose_leaf_says_another_id_is_out,
    a_removed_administrator_whose_leaf_says_another_id_is_out,
    a_device_its_member_took_out_goes_by_itself_and_with_them,
    a_device_that_enters_by_an_invitation_is_left_alone,
    a_request_under_another_id_than_its_device_s_is_not_shown,
    a_device_that_enters_by_the_team_code_is_left_alone,
    a_device_added_to_an_account_is_left_alone,
    a_device_that_recovers_the_team_is_left_alone,
    of_two_administrators_one_lets_in_while_the_other_compares,
    a_device_that_came_in_again_since_the_list_is_left_alone,
    an_entry_nobody_answers_ends,
    a_list_that_lies_never_changes_the_group,
    a_removal_is_done_once_the_server_says_so,
    a_removal_cut_before_the_check_is_checked_after_a_restart,
    the_list_is_not_read_at_each_reading,
    a_device_that_comes_back_takes_the_place_of_its_leaf_of_before,
);

const HOUR: u64 = 3600;
const DAY: u64 = 24 * HOUR;

/// `t` reads the team and does its work, `hours` later: past six hours, it compares the server's list again. What is
/// left on the server after that.
async fn compares(t: &mut Team, hours: u64) -> usize {
    t.sync().await.unwrap();
    t.serve(NOW + hours * HOUR).await.unwrap().strays
}

/// Whether the server has this device in the team, as its own store says.
async fn there(w: &World, t: &Team, device: [u8; 16]) -> bool {
    on_the_server(w, t).await.contains(&device.to_vec())
}

/// What a comparison must not change: the epoch, the roster, the leaves, and the length of the team's stream.
async fn group(t: &Team) -> (u64, Roster, Vec<[u8; 16]>, usize) {
    let leaves = t.device().leaves().unwrap();
    let mut leaves: Vec<[u8; 16]> = leaves.iter().map(|l| l.device.0).collect();
    leaves.sort();
    let stream = t.client().read_team(0, None).await.unwrap().entries.len();
    (t.epoch().unwrap(), t.roster().unwrap(), leaves, stream)
}

/// One more leaf of `owner`'s member, under the id `device`, which is none the server gave them: its device, or the
/// refusal of the group's rule.
async fn leaf_under(owner: &mut Team, device: DeviceId) -> Result<TeamDevice, Error> {
    let me = owner.identity().member;
    let mut d = device_of(me, device);
    let link = owner
        .device_mut()
        .invite(Purpose::OwnDevice(me), NOW, 3600, "team.example.org")
        .unwrap();
    let request = d.request_join(&link).unwrap();
    let words = d.join_code().unwrap().words().join(" ");
    owner.admit(&request, &words, NOW).await?;
    for e in owner.client().read_team(0, None).await?.entries {
        if e.kind != Kind::Message {
            continue;
        }
        if let Ok(TeamMessage::Welcome {
            invitation,
            delivery,
        }) = wire::decode::<TeamMessage>(&e.payload)
        {
            if invitation == link.id {
                d.accept_welcome(&delivery).unwrap();
            }
        }
    }
    Ok(d)
}

/// `bob` leaves one leaf in the group, under an id the server never gave.
async fn one_leaf_under_another_id(bob: &mut Team, admin: bool) {
    let mut other = leaf_under(bob, DeviceId([0xee; 16])).await.unwrap();
    let before = bob.identity().device;
    let staged = other.stage(&Change::RemoveDevice(before)).unwrap();
    let (epoch, commit) = staged.commit.unwrap();
    bob.client()
        .append_commit(epoch, &commit, !admin)
        .await
        .unwrap();
}

/// One more device on the account of `by`, admitted there: the server has it in the team, the group does not.
async fn on_its_account(w: &World, t: &Team, by: [u8; 16], key: u8, at: i64) -> [u8; 16] {
    let app = w.server.server.app();
    let of = app.store.device(by).await.unwrap().unwrap();
    let grant = [key; 32];
    let waiting = Waiting {
        until: at + 600,
        grant,
        by,
    };
    let key = [key ^ 0x40; 32];
    let made = app
        .store
        .add_account_device(of.account, key, vec![t.id()], waiting, at, app.quotas())
        .await
        .unwrap();
    let admitted = app.store.admit_account_device(of.account, by, grant, at);
    admitted.await.unwrap().unwrap();
    made.id
}

// === The whole person, and nobody else ===

async fn a_removal_takes_nobody_else_out(b: Backend) {
    let w = World::on(&b).await;
    let (pa, pb, pc, pd, pg) = (w.place(), w.place(), w.place(), w.place(), w.place());
    let mut alice = w.create(&pa, member(1)).await;
    let mut bob = w.join(&mut alice, &pb, member(2), Role::Member).await;
    let mut carol = w.join(&mut alice, &pc, member(3), Role::Member).await;
    let mut dave = w.join(&mut alice, &pd, member(4), Role::Admin).await;
    settle(&mut [&mut alice, &mut bob, &mut carol, &mut dave]).await;
    // No leaf comes in under the id of another.
    for other in [&carol, &dave] {
        assert!(matches!(
            leaf_under(&mut bob, other.identity().device).await,
            Err(Error::Crypto(CryptoError::Invitation(
                InvitationError::DeviceInTeam
            )))
        ));
    }
    // One under the id of a device that is entering does not take it along: it came by someone else's invitation.
    let invited = alice
        .invite_for(Purpose::NewMember(Role::Member), NOW, 3 * DAY)
        .await
        .unwrap();
    let mut guest = Team::join_link(pg.setup(), &invited.link).await.unwrap();
    leaf_under(&mut bob, guest.identity().device).await.unwrap();

    assert!(matches!(
        alice.remove_member(member(2)).await.unwrap(),
        Applied::Done { .. }
    ));
    settle(&mut [&mut alice, &mut carol, &mut dave]).await;
    assert_eq!(compares(&mut alice, 7).await, 0);
    assert_eq!(
        on_the_server(&w, &alice).await,
        ids(&[&alice, &carol, &dave, &guest])
    );
    out(bob.sync().await.unwrap_err());
    // And it enters.
    let words = guest.join_words().unwrap().join(" ");
    alice
        .admit_invitation(invited.link.id, &words, NOW)
        .await
        .unwrap();
    assert!(guest.sync().await.unwrap().joined);
    w.finish().await;
}

async fn whose_leaf_says_another_id(b: Backend, role: Role) {
    let w = World::on(&b).await;
    let (pa, pb, pc) = (w.place(), w.place(), w.place());
    let mut alice = w.create(&pa, member(1)).await;
    let mut bob = w.join(&mut alice, &pb, member(2), role).await;
    let mut carol = w.join(&mut alice, &pc, member(3), Role::Member).await;
    settle(&mut [&mut alice, &mut bob, &mut carol]).await;
    let real = bob.identity().device;
    one_leaf_under_another_id(&mut bob, role == Role::Admin).await;
    alice.sync().await.unwrap();
    let leaves = alice.device().leaves().unwrap();
    assert!(!leaves.iter().any(|l| l.device == real));
    assert!(there(&w, &alice, real.0).await);

    assert!(matches!(
        alice.remove_member(member(2)).await.unwrap(),
        Applied::Done { .. }
    ));
    let client = bob.client();
    let _ = client.revoke(&alice.identity().device.0).await;
    let refused = [
        client.read_team(0, None).await.map(|_| ()),
        client.devices().await.map(|_| ()),
        client.delete_team().await,
    ];
    for r in refused {
        assert!(
            matches!(
                r,
                Err(ClientError::NotInTeam | ClientError::Refused { status: 404, .. })
            ),
            "{r:?}"
        );
    }
    assert_eq!(on_the_server(&w, &alice).await, ids(&[&alice, &carol]));
    carol.sync().await.unwrap();
    assert_eq!(carol.roster().unwrap().role(&member(2)), None);
    w.finish().await;
}

async fn a_removed_member_whose_leaf_says_another_id_is_out(b: Backend) {
    whose_leaf_says_another_id(b, Role::Member).await;
}

async fn a_removed_administrator_whose_leaf_says_another_id_is_out(b: Backend) {
    whose_leaf_says_another_id(b, Role::Admin).await;
}

async fn a_device_its_member_took_out_goes_by_itself_and_with_them(b: Backend) {
    // A member's device does not cut another of theirs on the server: the administrator's comparison does.
    for by_itself in [true, false] {
        let w = World::on(&b).await;
        let (pa, pb, pl) = (w.place(), w.place(), w.place());
        let mut alice = w.create(&pa, member(1)).await;
        let mut bob = w.join(&mut alice, &pb, member(2), Role::Member).await;
        let mut laptop = own_device(&mut alice, &mut bob, &pl, member(2)).await;
        let before = bob.identity().device;
        laptop.revoke_device(before).await.unwrap();
        assert!(there(&w, &alice, before.0).await);
        if by_itself {
            assert_eq!(compares(&mut alice, 0).await, 0);
            assert_eq!(on_the_server(&w, &alice).await, ids(&[&alice, &laptop]));
            out(bob.sync().await.unwrap_err());
        }
        alice.remove_member(member(2)).await.unwrap();
        assert_eq!(on_the_server(&w, &alice).await, ids(&[&alice]));
        out(bob.sync().await.unwrap_err());
        w.finish().await;
    }
}

// === A device that enters ===

async fn a_device_that_enters_by_an_invitation_is_left_alone(b: Backend) {
    let w = World::on(&b).await;
    let (pa, pd, pe, pg) = (w.place(), w.place(), w.place(), w.place());
    let mut alice = w.create(&pa, member(1)).await;
    let mut dave = w.join(&mut alice, &pd, member(4), Role::Admin).await;
    let mut erin = w.join(&mut alice, &pe, member(5), Role::Member).await;
    settle(&mut [&mut alice, &mut dave, &mut erin]).await;
    let invited = alice
        .invite_for(Purpose::NewMember(Role::Member), NOW, 3 * DAY)
        .await
        .unwrap();
    let mut guest = Team::join_link(pg.setup(), &invited.link).await.unwrap();
    let id = guest.identity().device.0;
    // Both administrators compare: hours later, after a removal, at a new epoch.
    assert_eq!(compares(&mut dave, 7).await, 0);
    assert_eq!(compares(&mut alice, 7).await, 0);
    dave.remove_member(member(5)).await.unwrap();
    alice.sync().await.unwrap();
    alice.rotate().await.unwrap();
    assert_eq!(compares(&mut dave, 8).await, 0);
    assert!(there(&w, &alice, id).await);

    alice.sync().await.unwrap();
    let words = guest.join_words().unwrap().join(" ");
    alice
        .admit_invitation(invited.link.id, &words, NOW)
        .await
        .unwrap();
    assert!(guest.sync().await.unwrap().joined);
    for t in [&mut dave, &mut alice] {
        assert_eq!(compares(t, 20).await, 0);
    }
    assert!(there(&w, &alice, id).await);
    guest.rotate().await.unwrap();
    w.finish().await;
}

async fn a_request_under_another_id_than_its_device_s_is_not_shown(b: Backend) {
    let w = World::on(&b).await;
    let (pa, pb, pg) = (w.place(), w.place(), w.place());
    let mut alice = w.create(&pa, member(1)).await;
    let mut bob = w.join(&mut alice, &pb, member(2), Role::Member).await;
    let invited = alice
        .invite_for(Purpose::NewMember(Role::Admin), NOW, 3 * DAY)
        .await
        .unwrap();
    let mut guest = Team::join_link(pg.setup(), &invited.link).await.unwrap();
    // The same invitation asked again, by the guest's own connection, under an id the server never gave and under Bob's.
    for id in [DeviceId([0xee; 16]), bob.identity().device] {
        let mut other = device_of(member(3), id);
        let request = other.request_join(&invited.link).unwrap();
        let message = wire::encode(&TeamMessage::JoinRequest(request));
        guest.client().append_message(&message).await.unwrap();
    }
    alice.sync().await.unwrap();
    let asks: Vec<DeviceId> = alice
        .requests()
        .iter()
        .map(|r| alice.device().key_package_identity(&r.key_package).unwrap())
        .map(|i| i.device)
        .collect();
    assert_eq!(asks, [guest.identity().device]);
    // The true one still enters.
    let words = guest.join_words().unwrap().join(" ");
    alice
        .admit_invitation(invited.link.id, &words, NOW)
        .await
        .unwrap();
    assert!(guest.sync().await.unwrap().joined);
    bob.sync().await.unwrap();
    assert_eq!(compares(&mut alice, 7).await, 0);
    assert_eq!(
        on_the_server(&w, &alice).await,
        ids(&[&alice, &bob, &guest])
    );
    w.finish().await;
}

fn ctx() -> Context {
    Context {
        name: "Acme".into(),
        admins: vec![CardAdmin {
            member: hex::encode(member(1).0),
            name: "Alice".into(),
        }],
        server_cert: None,
        now: util::now(),
    }
}

async fn a_device_that_enters_by_the_team_code_is_left_alone(b: Backend) {
    let w = World::on(&b).await;
    let (pa, pd, pn) = (w.place(), w.place(), w.place());
    let mut alice = w.create(&pa, member(1)).await;
    let mut dave = w.join(&mut alice, &pd, member(4), Role::Admin).await;
    settle(&mut [&mut alice, &mut dave]).await;
    teamcode::read(&mut alice, &ctx()).await.unwrap();
    let new = Gesture::New {
        role: Arrival::Member,
        expires: Expiry::Never.for_role(Arrival::Member).at(util::now()),
    };
    let view = teamcode::change(&mut alice, &ctx(), new).await.unwrap();
    let code = TeamCode::parse(&view.code.unwrap().code).unwrap();
    let card = teamcode::open_card(&*pn.liar, &code, util::now())
        .await
        .unwrap()
        .unwrap();
    let intro = Intro {
        name: "Malik".into(),
        message: String::new(),
    };
    let mut malik = Team::ask_by_code(pn.setup(), &code, &card, &intro)
        .await
        .unwrap();
    assert_eq!(compares(&mut dave, 7).await, 0);

    alice.sync().await.unwrap();
    let asked = bycode::read(&mut alice, &ctx()).await.unwrap();
    // Dave asks the list as Alice lets Malik in: his group does not have him yet.
    let (held, go) = pd.liar.hold_next("Get /devices");
    let (compared, ()) = tokio::join!(dave.serve(NOW + 20 * HOUR), async {
        held.await.unwrap();
        let done = bycode::admit(&mut alice, &ctx(), asked[0].id, None).await;
        assert_eq!(done.unwrap(), Entered::In);
        go.send(()).unwrap();
    });
    assert_eq!(compared.unwrap().strays, 0);
    malik.hear_answer(util::now()).await.unwrap();
    assert!(malik.is_in());
    for t in [&mut dave, &mut alice] {
        assert_eq!(compares(t, 40).await, 0);
    }
    assert!(there(&w, &alice, malik.identity().device.0).await);
    malik.rotate().await.unwrap();
    w.finish().await;
}

async fn a_device_added_to_an_account_is_left_alone(b: Backend) {
    let w = World::on(&b).await;
    let (pa, pb, pp) = (w.place(), w.place(), w.place());
    let mut alice = w.create(&pa, member(1)).await;
    let mut bob = w.join(&mut alice, &pb, member(2), Role::Member).await;
    settle(&mut [&mut alice, &mut bob]).await;
    let session = bob.client().server().clone();
    let mut pairing = account::AccountPairing::start(&session, NOW).await.unwrap();
    let typed = PairCode::parse(&pairing.code.shown()).unwrap();
    let transport = pp.liar.clone();
    let wait = Duration::from_secs(20);
    let fetch = tokio::spawn(async move { account::fetch_gift(&*transport, &typed, wait).await });
    while pairing
        .step(&session, &mut [&mut bob], &[], &[], NOW)
        .await
        .unwrap()
        == account::AccountPairState::Waiting
    {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let gift = fetch.await.unwrap().unwrap();
    let (_, mut phones) = account::enter(&pp.setup(), &gift).await.unwrap();
    let id = phones[0].identity().device.0;
    // The server has it in the team; its words are not compared, the group does not have it.
    assert!(there(&w, &alice, id).await);
    assert_eq!(compares(&mut alice, 7).await, 0);
    assert!(there(&w, &alice, id).await);

    bob.sync().await.unwrap();
    let shown = account::waiting_code(&phones.iter().collect::<Vec<_>>()).unwrap();
    let words = shown.words().join(" ");
    let admission = account::admission(&pairing.invitations, &[&bob], NOW).unwrap();
    // Admitted on the server, its commit still to come: Alice compares between the two.
    let (held, go) = pb.liar.hold_next_commit();
    let mut teams = [&mut bob];
    let (done, ()) = tokio::join!(
        account::admit(
            &session,
            &pairing.grant,
            &admission,
            &words,
            &mut teams,
            NOW,
        ),
        async {
            held.await.unwrap();
            assert_eq!(compares(&mut alice, 20).await, 0);
            assert!(there(&w, &alice, id).await);
            go.send(()).unwrap();
        }
    );
    done.unwrap();
    assert!(phones[0].sync().await.unwrap().joined);
    assert_eq!(compares(&mut alice, 40).await, 0);
    assert!(there(&w, &alice, id).await);
    phones[0].rotate().await.unwrap();
    w.finish().await;
}

async fn a_device_that_recovers_the_team_is_left_alone(b: Backend) {
    let w = World::on(&b).await;
    let (pa, pd, rescue, onto) = (w.place(), w.place(), w.place(), w.place());
    let token = w.server.server.new_team_token().await.unwrap();
    let (mut alice, recovery) = Team::create(pa.setup(), Some(&token), member(1), None, NOW)
        .await
        .unwrap();
    let mut dave = w.join(&mut alice, &pd, member(4), Role::Admin).await;
    settle(&mut [&mut alice, &mut dave]).await;
    let words = recovery.words().join(" ");
    let six = alice.fingerprint().unwrap().words().join(" ");
    let server = &w.server.server;
    let token = server.new_recovery_token(alice.id()).await.unwrap();
    let before = on_the_server(&w, &alice).await;
    let (back, rescue) = (onto.setup(), rescue.setup());
    let found = Team::look_back(&rescue, &back, &token, &words, &six, NOW)
        .await
        .unwrap();
    let mut seat = on_the_server(&w, &alice).await;
    seat.retain(|d| !before.contains(d));
    let seat: [u8; 16] = seat.concat().try_into().expect("one seat");
    assert_eq!(compares(&mut dave, 7).await, 0);
    assert!(there(&w, &dave, seat).await);

    let all = Choice::everyone(&found);
    let rescued = Team::recover(&rescue, &token, &words, &six, &all)
        .await
        .unwrap();
    // The leaf is in the group, under an id that is not its seat's.
    assert_eq!(compares(&mut dave, 8).await, 0);
    assert!(there(&w, &dave, seat).await);

    // This machine's device enters by the leaf's invitation: its request is on its way as Dave compares.
    let (held, go) = onto.liar.hold_next("Post /stream");
    let (done, ()) = tokio::join!(rescued.hand_over(back, NOW), async {
        held.await.unwrap();
        let open = on_the_server(&w, &dave).await;
        assert_eq!(open.len(), 4);
        assert_eq!(compares(&mut dave, 20).await, 0);
        assert_eq!(on_the_server(&w, &dave).await, open);
        go.send(()).unwrap();
    });
    let (mut back, _) = done.unwrap();
    assert_eq!(compares(&mut dave, 40).await, 0);
    assert_eq!(on_the_server(&w, &dave).await, ids(&[&alice, &dave, &back]));
    back.rotate().await.unwrap();
    w.finish().await;
}

async fn of_two_administrators_one_lets_in_while_the_other_compares(b: Backend) {
    let w = World::on(&b).await;
    let (pa, pd, pe, pg) = (w.place(), w.place(), w.place(), w.place());
    let mut alice = w.create(&pa, member(1)).await;
    let mut dave = w.join(&mut alice, &pd, member(4), Role::Admin).await;
    settle(&mut [&mut alice, &mut dave]).await;
    // Dave is about to ask the list. Meanwhile Alice lets Erin in, an administrator, who invites a guest: the list he
    // then gets has two devices his group does not, one of them brought by someone he does not know.
    let (held, go) = pd.liar.hold_next("Get /devices");
    let (compared, (mut erin, mut guest, link)) = tokio::join!(dave.serve(NOW + 7 * HOUR), async {
        held.await.unwrap();
        let mut erin = w.join(&mut alice, &pe, member(5), Role::Admin).await;
        settle(&mut [&mut alice, &mut erin]).await;
        let invited = erin
            .invite_for(Purpose::NewMember(Role::Member), NOW, 3600)
            .await
            .unwrap();
        let guest = Team::join_link(pg.setup(), &invited.link).await.unwrap();
        go.send(()).unwrap();
        (erin, guest, invited.link)
    });
    assert_eq!(compared.unwrap().strays, 0);
    let all = ids(&[&alice, &dave, &erin, &guest]);
    assert_eq!(on_the_server(&w, &alice).await, all);
    // And at once: Erin lets the guest in as Alice and Dave compare.
    let words = guest.join_words().unwrap().join(" ");
    erin.sync().await.unwrap();
    let (a, d, e) = tokio::join!(
        alice.serve(NOW + 40 * HOUR),
        dave.serve(NOW + 40 * HOUR),
        erin.admit_invitation(link.id, &words, NOW),
    );
    assert_eq!((a.unwrap().strays, d.unwrap().strays), (0, 0));
    e.unwrap();
    assert!(guest.sync().await.unwrap().joined);
    for t in [&mut alice, &mut dave, &mut erin] {
        assert_eq!(compares(t, 60).await, 0);
    }
    assert_eq!(on_the_server(&w, &alice).await, all);
    w.finish().await;
}

async fn a_device_that_came_in_again_since_the_list_is_left_alone(b: Backend) {
    let w = World::on(&b).await;
    let (pa, pb, pd, pl) = (w.place(), w.place(), w.place(), w.place());
    let mut alice = w.create(&pa, member(1)).await;
    let mut dave = w.join(&mut alice, &pd, member(4), Role::Admin).await;
    let mut bob = w.join(&mut alice, &pb, member(2), Role::Member).await;
    let mut laptop = own_device(&mut alice, &mut bob, &pl, member(2)).await;
    settle(&mut [&mut alice, &mut dave]).await;
    let id = bob.identity().device;
    laptop.revoke_device(id).await.unwrap();
    dave.sync().await.unwrap();
    // Dave has judged Bob's first device over. It comes in again, by a new invitation, before he revokes it.
    let (held, go) = pd.liar.hold_next("Post /devices/");
    let (compared, (mut again, link)) = tokio::join!(dave.serve(NOW), async {
        held.await.unwrap();
        bob.forget().unwrap();
        alice.sync().await.unwrap();
        let invited = alice
            .invite_for(Purpose::NewMember(Role::Member), NOW, 3600)
            .await
            .unwrap();
        let again = Team::join_link(pb.setup(), &invited.link).await.unwrap();
        go.send(()).unwrap();
        (again, invited.link)
    });
    assert_eq!(compared.unwrap().strays, 0);
    assert_eq!(again.identity().device, id, "the same device");
    assert!(there(&w, &alice, id.0).await);
    assert_eq!(compares(&mut dave, 7).await, 0);
    let words = again.join_words().unwrap().join(" ");
    alice.sync().await.unwrap();
    alice.admit_invitation(link.id, &words, NOW).await.unwrap();
    assert!(again.sync().await.unwrap().joined);
    assert_eq!(compares(&mut dave, 20).await, 0);
    assert!(there(&w, &alice, id.0).await);
    w.finish().await;
}

async fn an_entry_nobody_answers_ends(b: Backend) {
    let w = World::on(&b).await;
    let (pa, pb) = (w.place(), w.place());
    let mut alice = w.create(&pa, member(1)).await;
    let mut bob = w.join(&mut alice, &pb, member(2), Role::Member).await;
    settle(&mut [&mut alice, &mut bob]).await;
    let app = w.server.server.app();
    let bobs = bob.identity().device.0;
    // By an invitation and by an account, each three days ago, then five.
    for (days, stays) in [(3u8, true), (5, false)] {
        let at = util::now() - i64::from(days) * DAY as i64;
        let purpose = Purpose::NewMember(Role::Member);
        let link = alice.invite_for(purpose, NOW, 3600).await.unwrap().link;
        let token = util::token_hash(&link.server_token());
        let new = Enrollee::New([days; 32]);
        let (guest, _) = app
            .store
            .enroll(token, new, at, app.quotas())
            .await
            .unwrap();
        let second = on_its_account(&w, &alice, bobs, days, at).await;
        assert_eq!(compares(&mut alice, 7 * u64::from(days)).await, 0);
        for d in [guest.id, second] {
            assert_eq!(there(&w, &alice, d).await, stays, "{days} days");
        }
    }
    bob.sync().await.unwrap();
    w.finish().await;
}

// === The server's word ===

async fn a_list_that_lies_never_changes_the_group(b: Backend) {
    let w = World::on(&b).await;
    let (pa, pb, pd) = (w.place(), w.place(), w.place());
    let mut alice = w.create(&pa, member(1)).await;
    let mut bob = w.join(&mut alice, &pb, member(2), Role::Member).await;
    let mut dave = w.join(&mut alice, &pd, member(4), Role::Admin).await;
    settle(&mut [&mut alice, &mut bob, &mut dave]).await;
    let before = group(&alice).await;
    let all = ids(&[&alice, &bob, &dave]);
    let (mine, bobs) = (alice.identity().device.0, bob.identity().device.0);
    type Lie = Box<dyn Fn(&mut Vec<DeviceInfo>) + Send>;
    let of_bob = move |d: &&mut DeviceInfo| d.id == bobs;
    let lies: Vec<Lie> = vec![
        // Nobody; everybody out, this device too; Bob alone hidden, or out.
        Box::new(|l| l.clear()),
        Box::new(|l| l.iter_mut().for_each(|d| d.revoked = true)),
        Box::new(move |l| l.retain(|d| d.id != bobs)),
        Box::new(move |l| l.iter_mut().filter(of_bob).for_each(|d| d.revoked = true)),
        // Bob's device under another id, of long ago; another administrator the group never had; ids that are none.
        Box::new(move |l| {
            for d in l.iter_mut().filter(of_bob) {
                d.id = vec![0xaa; 16];
                d.entry.as_mut().unwrap().age = 400 * DAY;
            }
        }),
        Box::new(|l| {
            let mut more = l[0].clone();
            more.id = vec![0xbb; 16];
            more.role = wire::Role::Admin;
            more.entry.as_mut().unwrap().age = 400 * DAY;
            l.push(more);
        }),
        Box::new(|l| l.iter_mut().for_each(|d| d.id = vec![1, 2, 3])),
        // Every device entered at an epoch to come, by someone unknown, to recover the team.
        Box::new(|l| {
            for e in l.iter_mut().filter_map(|d| d.entry.as_mut()) {
                (e.epoch, e.age) = (u64::MAX, 400 * DAY);
                (e.by, e.recovery) = (Some(vec![9; 16]), true);
            }
        }),
    ];
    for (i, lie) in lies.into_iter().enumerate() {
        pa.liar.lies.lock().unwrap().devices_edit = Some(lie);
        alice.sync().await.unwrap();
        let later = NOW + (i as u64 + 1) * 7 * HOUR;
        // An id that is none is refused by the server: the comparison stops there.
        let _ = alice.serve(later).await;
        assert_eq!(group(&alice).await, before, "lie {i}");
        assert_eq!(on_the_server(&w, &alice).await, all, "lie {i}");
    }
    // A removal names one person: the list takes no one else out of the group.
    pa.liar.lies.lock().unwrap().devices_edit = Some(Box::new(move |l| {
        l.retain(|d| d.id == mine || d.id == bobs);
    }));
    alice.remove_member(member(2)).await.unwrap();
    dave.sync().await.unwrap();
    let (epoch, roster, leaves, _) = group(&dave).await;
    assert_eq!(epoch, before.0 + 1);
    assert_eq!(roster.role(&member(4)), Some(Role::Admin));
    assert_eq!(roster.members.len(), 2);
    let leaves: Vec<Vec<u8>> = leaves.iter().map(|d| d.to_vec()).collect();
    assert_eq!(leaves, ids(&[&alice, &dave]));
    w.finish().await;
}

async fn a_removal_is_done_once_the_server_says_so(b: Backend) {
    let w = World::on(&b).await;
    let (pa, pb) = (w.place(), w.place());
    let mut alice = w.create(&pa, member(1)).await;
    let bob = w.join(&mut alice, &pb, member(2), Role::Member).await;
    settle(&mut [&mut alice]).await;
    let bobs = bob.identity().device.0;
    let list = alice.client().devices().await.unwrap();
    let entry = list.into_iter().find(|d| d.id == bobs).unwrap();
    // The server says yes to every revocation, and its list still shows the device; then the same from a server that
    // does not say how a device came in.
    for older in [false, true] {
        let mut still = entry.clone();
        if older {
            still.entry = None;
        }
        pa.liar.lies.lock().unwrap().devices_edit = Some(Box::new(move |l| {
            l.retain(|d| d.id != still.id);
            l.push(still.clone());
        }));
        assert!(matches!(
            alice.remove_member(member(2)).await,
            Err(Error::StillOnServer { devices: 1 })
        ));
        // Out of the group all the same.
        assert_eq!(alice.roster().unwrap().role(&member(2)), None);
    }
    let epoch = alice.epoch().unwrap();
    pa.liar.lies.lock().unwrap().devices_edit = None;
    // Alice's app starts again, and it is asked again.
    let id = alice.id();
    drop(alice);
    let mut alice = Team::open(pa.setup(), id).unwrap();
    assert_eq!(
        alice.remove_member(member(2)).await.unwrap(),
        Applied::AlreadyDone
    );
    assert_eq!(alice.epoch().unwrap(), epoch);
    assert_eq!(on_the_server(&w, &alice).await, ids(&[&alice]));
    w.finish().await;
}

async fn a_removal_cut_before_the_check_is_checked_after_a_restart(b: Backend) {
    let w = World::on(&b).await;
    let (pa, pb) = (w.place(), w.place());
    let mut alice = w.create(&pa, member(1)).await;
    w.join(&mut alice, &pb, member(2), Role::Member).await;
    let purpose = Purpose::NewMember(Role::Member);
    let link = alice.invite_for(purpose, NOW, 3600).await.unwrap().link;
    // Once the group's commit is on its way, the server has a device that has nothing to do in the team any more, one
    // nobody let in for days; and it no longer answers for its list.
    let (held, go) = pa.liar.hold_next_commit();
    let (cut, ()) = tokio::join!(alice.remove_member(member(2)), async {
        held.await.unwrap();
        let app = w.server.server.app();
        let token = util::token_hash(&link.server_token());
        let stray = Enrollee::New([7; 32]);
        let at = util::now() - 5 * DAY as i64;
        let entered = app.store.enroll(token, stray, at, app.quotas()).await;
        entered.unwrap();
        pa.liar.lies.lock().unwrap().refuse = Some(("Get /devices", 503));
        go.send(()).unwrap();
    });
    assert!(cut.is_err(), "{cut:?}");
    assert_eq!(alice.roster().unwrap().role(&member(2)), None);
    assert_eq!(on_the_server(&w, &alice).await.len(), 2);

    let id = alice.id();
    drop(alice);
    let mut alice = Team::open(pa.setup(), id).unwrap();
    for status in [403, 429] {
        pa.liar.lies.lock().unwrap().refuse = Some(("Post /devices/", status));
        alice.remove_member(member(2)).await.unwrap_err();
        assert_eq!(on_the_server(&w, &alice).await.len(), 2);
    }
    pa.liar.lies.lock().unwrap().refuse = None;
    assert_eq!(
        alice.remove_member(member(2)).await.unwrap(),
        Applied::AlreadyDone
    );
    assert_eq!(on_the_server(&w, &alice).await, ids(&[&alice]));
    w.finish().await;
}

async fn the_list_is_not_read_at_each_reading(b: Backend) {
    let w = World::on(&b).await;
    let (pa, pb, pl) = (w.place(), w.place(), w.place());
    let mut alice = w.create(&pa, member(1)).await;
    let mut bob = w.join(&mut alice, &pb, member(2), Role::Member).await;
    let mut laptop = own_device(&mut alice, &mut bob, &pl, member(2)).await;
    settle(&mut [&mut alice, &mut bob, &mut laptop]).await;
    pa.liar.listen();
    pb.liar.listen();
    for _ in 0..5 {
        settle(&mut [&mut alice, &mut bob]).await;
    }
    assert_eq!(pa.liar.asked("Get /devices"), 0);
    // A member's device never asks it.
    bob.serve(NOW + 100 * HOUR).await.unwrap();
    assert_eq!(pb.liar.asked("Get /devices"), 0);
    // Hours later, once.
    for _ in 0..3 {
        compares(&mut alice, 7).await;
    }
    assert_eq!(pa.liar.asked("Get /devices"), 1);

    // A refusal waits as long as an answer.
    laptop.revoke_device(bob.identity().device).await.unwrap();
    pa.liar.lies.lock().unwrap().refuse = Some(("Post /devices/", 403));
    alice.sync().await.unwrap();
    pa.liar.listen();
    for minutes in [0, 1, 2, 4] {
        alice.serve(NOW + 7 * HOUR + minutes * 60).await.unwrap();
    }
    assert_eq!(pa.liar.asked("Post /devices/"), 1);
    pa.liar.lies.lock().unwrap().refuse = None;
    alice.serve(NOW + 7 * HOUR + 6 * 60).await.unwrap();
    assert_eq!(on_the_server(&w, &alice).await, ids(&[&alice, &laptop]));
    w.finish().await;
}

// === A device that comes back ===

async fn a_device_that_comes_back_takes_the_place_of_its_leaf_of_before(b: Backend) {
    let w = World::on(&b).await;
    let (pa, pb, pc, pd, pg) = (w.place(), w.place(), w.place(), w.place(), w.place());
    let mut alice = w.create(&pa, member(1)).await;
    let mut bob = w.join(&mut alice, &pb, member(2), Role::Member).await;
    let mut carol = w.join(&mut alice, &pc, member(3), Role::Member).await;
    let mut dave = w.join(&mut alice, &pd, member(4), Role::Admin).await;
    settle(&mut [&mut alice, &mut bob, &mut carol, &mut dave]).await;
    let id = bob.identity().device;
    let of = |t: &Team, device: DeviceId| -> Vec<u8> {
        let leaves = t.device().leaves().unwrap();
        let its = leaves.iter().filter(|l| l.device == device);
        its.map(|l| l.member.0[0]).collect()
    };
    // Bob removed the team from his computer, and comes back on it by a new invitation.
    bob.forget().unwrap();
    let mut bob = w.join(&mut alice, &pb, member(5), Role::Member).await;
    settle(&mut [&mut alice, &mut bob, &mut carol, &mut dave]).await;
    assert_eq!(compares(&mut dave, 7).await, 0);
    for t in [&alice, &bob, &carol, &dave] {
        assert_eq!(of(t, id), [5], "one leaf");
    }
    assert!(there(&w, &alice, id.0).await);
    bob.rotate().await.unwrap();

    // Someone whose request says the id of Carol's device takes nobody's place: the server does not say it is back.
    let invited = alice
        .invite_for(Purpose::NewMember(Role::Member), NOW, 3600)
        .await
        .unwrap();
    let hers = carol.identity().device;
    let signer =
        openmls_basic_credential::SignatureKeyPair::new(openmls::prelude::SignatureScheme::ED25519)
            .unwrap();
    let identity = Identity {
        member: member(6),
        device: hers,
        kind: DeviceKind::Device,
    };
    let provider = openmls_rust_crypto::OpenMlsRustCrypto::default();
    let mut guest = TeamDevice::with_identity(provider, signer, identity);
    let request = guest.request_join(&invited.link).unwrap();
    let words = guest.join_code().unwrap().words().join(" ");
    let _ = Team::join_link(pg.setup(), &invited.link).await.unwrap();
    alice.sync().await.unwrap();
    let no = alice.admit(&request, &words, NOW).await;
    assert!(matches!(
        no,
        Err(Error::Crypto(CryptoError::Invitation(
            InvitationError::DeviceInTeam
        )))
    ));
    carol.sync().await.unwrap();
    assert_eq!(of(&carol, hers), [3]);
    w.finish().await;
}
