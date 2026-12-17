//! MT-4 (`docs/TEAM-MULTI.md` §6.2, §6.7) against the real `escouade-team-server`: a team made by its device without a
//! token, where the server's policy lets its account; a member who leaves with every device, taken out of the group by
//! an administrator's device, whose epoch they do not have; the last administrator kept; a team erased.

mod common;

use common::*;
use escouade_team::crypto::{MemberId, Role};
use escouade_team::{ClientError, CryptoError, Error, Team};
use escouade_team_server::db::{Creators, Policy};

/// The server's policy, as its owner sets it.
async fn creators(w: &World, creators: Creators) {
    let app = w.server.server.app();
    let policy = Policy {
        creators,
        ..app.server.policy()
    };
    app.store.set_policy(&policy).await.unwrap();
    app.server.reload(app).await;
}

async fn teams(w: &World) -> u64 {
    w.server.server.app().store.counts().await.unwrap().teams
}

/// A team made without a token, its 24 words given.
async fn made(place: &Place, who: MemberId) -> Result<Team, Error> {
    Team::create(place.setup(), None, who, None, NOW)
        .await
        .map(|(team, _)| team)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_team_is_made_without_a_token_where_the_policy_lets_it() {
    let w = World::new().await;
    let place = w.place();
    // The policy of a new server: the accounts its owner allows, and this device has none yet.
    let refused = made(&place, member(1)).await.err().unwrap();
    assert!(
        matches!(&refused, Error::Client(e) if e.code() == Some("not_allowed")),
        "{refused}"
    );
    assert_eq!(teams(&w).await, 0);
    assert!(Team::account(&place.setup()).await.unwrap().is_none());

    creators(&w, Creators::Anyone).await;
    let alice = made(&place, member(1)).await.unwrap();
    assert!(alice.is_admin().unwrap() && alice.is_in());
    let me = Team::account(&place.setup()).await.unwrap().unwrap();
    assert_eq!(me.teams.len(), 1);
    // The same account makes two more, then is told its ceiling; nothing is left of the try.
    let second = made(&place, member(1)).await.unwrap();
    assert_ne!(second.id(), alice.id());
    made(&place, member(1)).await.unwrap();
    let refused = made(&place, member(1)).await.err().unwrap();
    assert!(
        matches!(&refused, Error::Client(e) if e.code() == Some("teams_per_account")),
        "{refused}"
    );
    assert_eq!(teams(&w).await, 3);
    assert_eq!(
        Team::account(&place.setup())
            .await
            .unwrap()
            .unwrap()
            .account,
        me.account
    );

    // The team lives: a member enters by an invitation.
    let (mut alice, pb) = (alice, w.place());
    let mut bob = w.join(&mut alice, &pb, member(2), Role::Member).await;
    bob.sync().await.unwrap();
    assert_eq!(bob.members().unwrap().len(), 2);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_member_who_leaves_is_taken_out_of_the_group_by_one_commit() {
    let w = World::new().await;
    creators(&w, Creators::Anyone).await;
    let (pa, pb, pc) = (w.place(), w.place(), w.place());
    let mut alice = made(&pa, member(1)).await.unwrap();
    let mut bob = w.join(&mut alice, &pb, member(2), Role::Member).await;
    let mut carol = w.join(&mut alice, &pc, member(3), Role::Member).await;
    alice.sync().await.unwrap();
    let before = alice.epoch().unwrap();

    bob.leave(NOW).await.unwrap();
    // The server no longer serves Bob; a second try says the same.
    assert!(matches!(
        bob.sync().await,
        Err(Error::Client(ClientError::NotInTeam))
    ));
    // Carol is no administrator: her device commits nothing.
    carol.sync().await.unwrap();
    assert_eq!(carol.serve(NOW).await.unwrap().departed, 0);
    assert_eq!(carol.epoch().unwrap(), before);

    alice.sync().await.unwrap();
    assert_eq!(alice.serve(NOW).await.unwrap().departed, 1);
    assert_eq!(alice.epoch().unwrap(), before + 1, "one commit");
    assert_eq!(alice.roster().unwrap().role(&member(2)), None);
    assert!(alice
        .device()
        .leaves()
        .unwrap()
        .iter()
        .all(|l| l.member != member(2)));
    carol.sync().await.unwrap();
    assert_eq!(carol.epoch().unwrap(), before + 1);
    assert_eq!(carol.members().unwrap().len(), 2);
    // Bob does not have the new epoch.
    assert_eq!(bob.epoch().unwrap(), before);
    // Done once.
    alice.sync().await.unwrap();
    assert_eq!(alice.serve(NOW).await.unwrap().departed, 0);
    assert_eq!(alice.epoch().unwrap(), before + 1);

    // Bob comes back by an invitation, under a new member: the old departure does not take him out again.
    let mut bob = w
        .join(&mut alice, &w.place(), member(4), Role::Member)
        .await;
    alice.sync().await.unwrap();
    assert_eq!(alice.serve(NOW).await.unwrap().departed, 0);
    bob.sync().await.unwrap();
    assert!(bob.is_in() && !bob.is_removed());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_last_administrator_stays_and_a_departure_the_server_did_not_take_takes_no_one_out() {
    let w = World::new().await;
    creators(&w, Creators::Anyone).await;
    let (pa, pb) = (w.place(), w.place());
    let mut alice = made(&pa, member(1)).await.unwrap();
    let mut bob = w.join(&mut alice, &pb, member(2), Role::Member).await;
    assert!(matches!(
        alice.leave(NOW).await,
        Err(Error::Crypto(CryptoError::LastAdmin))
    ));

    // Named in the roster, Bob is not yet an administrator on the server: it refuses Alice's departure (409), and
    // her word of it, in the stream already, takes her out of nothing.
    alice.set_role(member(2), Role::Admin).await.unwrap();
    assert!(matches!(
        alice.leave(NOW).await,
        Err(Error::Crypto(CryptoError::LastAdmin))
    ));
    bob.sync().await.unwrap();
    assert_eq!(bob.serve(NOW).await.unwrap().departed, 0);
    assert_eq!(bob.roster().unwrap().role(&member(1)), Some(Role::Admin));

    // In step, she leaves: Bob's device takes her out, and is the last administrator in turn.
    alice.sync().await.unwrap();
    alice.serve(NOW).await.unwrap();
    alice.leave(NOW).await.unwrap();
    bob.sync().await.unwrap();
    assert_eq!(bob.serve(NOW).await.unwrap().departed, 1);
    assert_eq!(bob.members().unwrap().len(), 1);
    assert!(matches!(
        bob.leave(NOW).await,
        Err(Error::Crypto(CryptoError::LastAdmin))
    ));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_administrator_erases_the_team_for_everyone() {
    let w = World::new().await;
    creators(&w, Creators::Anyone).await;
    let (pa, pb) = (w.place(), w.place());
    let mut alice = made(&pa, member(1)).await.unwrap();
    let mut bob = w.join(&mut alice, &pb, member(2), Role::Member).await;
    assert!(matches!(
        bob.erase().await,
        Err(Error::Client(e)) if e.status() == Some(403)
    ));
    alice.erase().await.unwrap();
    assert_eq!(teams(&w).await, 0);
    for t in [&mut alice, &mut bob] {
        assert!(matches!(
            t.sync().await,
            Err(Error::Client(ClientError::NotInTeam))
        ));
    }
    // The copies stay on the device until it forgets the team.
    let dir = pb.setup().folder.join(hex::encode(bob.id()));
    assert!(dir.is_dir());
    bob.forget().unwrap();
    assert!(!dir.exists());
}
