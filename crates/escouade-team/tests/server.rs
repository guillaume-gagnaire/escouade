//! « Gérer le serveur » through the client (MT-10, `docs/TEAM-MULTI.md` §13, §4.5) against the real
//! `escouade-team-server`: the owner's management, a recovery asked by a device that draws its own token, the entry
//! that blocks a project, the backup restored on another server where the team goes on, and the new certificate an
//! administrator says to the team, that a device kept away (and behind) checks before it follows.

mod common;

use common::*;
use escouade_cert::client::Way;
use escouade_cert::PinStore;
use escouade_team::claim::{claim_for_device, By};
use escouade_team::crypto::{ObjectId, Role};
use escouade_team::server::{self, Presented, RecoveryToken, CERT_STREAM};
use escouade_team::wire::*;
use escouade_team::{ClientError, Error, ServerSession, Team};
use escouade_team_server::operate::MAX_PASSAGE;
use std::sync::Arc;

both!(
    the_owner_manages_the_server_and_a_member_does_not,
    a_recovery_asked_by_a_device_is_granted_to_it_alone,
    an_entry_is_named_to_the_operator_by_the_digest_this_device_reads,
    a_backup_restored_on_a_new_server_and_the_team_goes_on,
    a_new_certificate_is_followed_on_an_administrator_s_word_alone,
);

/// Some authority of the « system », that signed nothing here.
fn roots() -> rustls::RootCertStore {
    let ca = rcgen::generate_simple_self_signed(vec!["Test authority".into()]).unwrap();
    let mut roots = rustls::RootCertStore::empty();
    roots.add(ca.cert.der().clone()).unwrap();
    roots
}

/// `place` takes the server by the line of its log: the session of its account there.
async fn take(w: &World, place: &Place) -> Arc<ServerSession> {
    let line = w.server.server.claim_line().expect("a new server");
    let pins = PinStore::in_memory();
    let builder = || reqwest::Client::builder().no_proxy();
    let way = Way {
        pins: &pins,
        public: escouade_cert::verify::public_verifier(roots()),
        builder: &builder,
    };
    let setup = place.setup();
    let by = By::Code { line: &line };
    claim_for_device(&way, &w.relay.base(), &setup.server, &setup.vault, by)
        .await
        .expect("the server is taken");
    Team::session(&setup).unwrap().expect("the account's key")
}

async fn the_owner_manages_the_server_and_a_member_does_not(b: Backend) {
    let w = World::on(&b).await;
    let (owner_place, admin_place) = (w.place(), w.place());
    let owner = take(&w, &owner_place).await;
    let admin = w.create(&admin_place, member(1)).await;
    let roles = owner.server_roles().await.unwrap().expect("its role");
    assert_eq!(roles.you, ServerRole::Owner);
    let other = Team::session(&admin_place.setup()).unwrap().unwrap();
    assert!(other.server_roles().await.unwrap().is_none(), "no role");
    let e = other.server_policy().await.unwrap_err();
    assert_eq!(e.code(), Some("not_operator"));

    let account: [u8; 16] = other.me().await.unwrap().account.try_into().unwrap();
    owner
        .set_server_role(&account, ServerRole::Operator, true)
        .await
        .unwrap();
    let roles = other.server_roles().await.unwrap().expect("an operator");
    assert_eq!(roles.you, ServerRole::Operator);
    let mut p = other.server_policy().await.unwrap();
    p.teams_per_account = 9;
    p.max_file = Some(2 << 20);
    let p = other.set_server_policy(&p).await.unwrap();
    assert_eq!((p.teams_per_account, p.max_file), (9, Some(2 << 20)));
    // What is the owner's stays the owner's.
    let e = other.make_backup().await.unwrap_err();
    assert_eq!(e.code(), Some("not_owner"));
    let e = other
        .set_server_role(&account, ServerRole::Operator, false)
        .await
        .unwrap_err();
    assert_eq!(e.code(), Some("not_owner"));

    let teams = owner.server_teams().await.unwrap();
    let team = teams
        .iter()
        .find(|t| t.id == admin.id())
        .expect("the team is listed");
    assert!(team.quota.is_none() && team.suspended_at.is_none());
    owner
        .set_team_quota(&admin.id(), Some(5 << 20))
        .await
        .unwrap();
    owner.suspend_team(&admin.id(), true).await.unwrap();
    let teams = owner.server_teams().await.unwrap();
    let team = teams.iter().find(|t| t.id == admin.id()).unwrap();
    assert_eq!(team.quota, Some(5 << 20));
    assert!(team.suspended_at.is_some());
    owner.suspend_team(&admin.id(), false).await.unwrap();
    assert!(owner.erase_team(&admin.id(), "not its id").await.is_err());

    let config = owner.server_config().await.unwrap();
    assert!(config.certificate.is_none());
    let key = owner.server_audit_key().await.unwrap();
    assert_eq!(
        admin.client().audit_key().await.unwrap().public_key,
        key.public_key
    );
    let info = owner.server_update().await.unwrap();
    assert_eq!(info.current, config.version);
    // http on the loopback: no certificate of its own to renew.
    let e = owner.rotate_certificate().await.unwrap_err();
    assert_eq!(e.code(), Some("no_own_certificate"));
    owner
        .erase_team(&admin.id(), &hex::encode(admin.id()))
        .await
        .unwrap();
    w.finish().await;
}

async fn a_recovery_asked_by_a_device_is_granted_to_it_alone(b: Backend) {
    let w = World::on(&b).await;
    let (owner_place, alice_place) = (w.place(), w.place());
    let owner = take(&w, &owner_place).await;
    let first = w.server.server.new_team_token().await.unwrap();
    let (alice, recovery) = Team::create(alice_place.setup(), Some(&first), member(1), None, NOW)
        .await
        .unwrap();
    let team = alice.id();
    let six = alice.fingerprint().unwrap().words().join(" ");
    let words = recovery.words().join(" ");
    drop(alice);

    // Carol holds the 24 words, and nothing else: no account, no session.
    let (rescue, carol_place) = (w.place(), w.place());
    let transport = carol_place.setup().transport;
    let token = RecoveryToken::draw().unwrap();
    server::ask_recovery(&*transport, &team, &token)
        .await
        .unwrap();
    let state = server::recovery_state(&*transport, &token).await.unwrap();
    assert_eq!(state, RecoveryAnswer::Waiting);

    let asked = owner.server_asked().await.unwrap();
    assert_eq!(asked.recoveries.len(), 1);
    assert_eq!(asked.recoveries[0].team, team);
    // The two screens show the same eight characters.
    assert_eq!(
        server::check_of(&asked.recoveries[0].token_hash),
        token.check()
    );
    assert_eq!(token.check().len(), 9);
    // Someone else asks for the same team: refused, it changes nothing for Carol.
    let thief = RecoveryToken::draw().unwrap();
    assert_ne!(thief.check(), token.check());
    server::ask_recovery(&*transport, &team, &thief)
        .await
        .unwrap();
    owner.settle_recovery(&thief.hash(), false).await.unwrap();
    owner.settle_recovery(&token.hash(), true).await.unwrap();
    let state = server::recovery_state(&*transport, &thief).await.unwrap();
    assert_eq!(state, RecoveryAnswer::Refused);
    let state = server::recovery_state(&*transport, &token).await.unwrap();
    assert_eq!(state, RecoveryAnswer::Granted);

    // The token kept by this device enrols it; the words alone give the keys.
    let kept = RecoveryToken::kept(token.secret());
    let (carol, _) = Team::recover_onto(
        rescue.setup(),
        carol_place.setup(),
        kept.secret(),
        &words,
        &six,
        NOW,
    )
    .await
    .expect("the team is recovered");
    assert_eq!(carol.id(), team);
    assert!(carol.is_admin().unwrap());
    w.finish().await;
}

async fn an_entry_is_named_to_the_operator_by_the_digest_this_device_reads(b: Backend) {
    let w = World::on(&b).await;
    let (owner_place, admin_place, bob_place) = (w.place(), w.place(), w.place());
    let owner = take(&w, &owner_place).await;
    let mut admin = w.create(&admin_place, member(1)).await;
    let bob = w
        .join(&mut admin, &bob_place, member(2), Role::Member)
        .await;
    let project = [7u8; 16];
    bob.client()
        .append_project(&project, b"bytes nobody reads")
        .await
        .unwrap();
    assert!(matches!(
        admin.client().ask_drop(Some(&project), 9).await,
        Err(Error::Refused(_))
    ));
    assert!(bob.client().ask_drop(Some(&project), 1).await.is_err());
    admin.client().ask_drop(Some(&project), 1).await.unwrap();
    assert_eq!(admin.client().blocked().await.unwrap().len(), 1);
    let asked = owner.server_asked().await.unwrap().entries;
    assert_eq!(asked.len(), 1);
    let e = &asked[0];
    assert_eq!(e.device, bob.client().server().device());
    let digest = admin
        .client()
        .entry_digest(Some(&project), 1)
        .await
        .unwrap();
    assert_eq!(digest.unwrap().to_vec(), e.digest);
    owner
        .settle_entry(&EntrySettle {
            team: e.team.clone(),
            project: e.project.clone(),
            seq: e.seq,
            digest: e.digest.clone(),
            remove: true,
        })
        .await
        .unwrap();
    let left = admin
        .client()
        .read_project(&project, 0, None)
        .await
        .unwrap();
    assert!(left.entries.is_empty());
    assert!(admin.client().blocked().await.unwrap().is_empty());
    w.finish().await;
}

async fn until_done(s: &ServerSession, restore: bool) -> ServerTransfer {
    for _ in 0..600 {
        let t = if restore {
            s.restore_state().await.unwrap()
        } else {
            s.backup_state().await.unwrap()
        };
        if t.step != TransferStep::Working {
            return t;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    panic!("it never ends")
}

async fn a_backup_restored_on_a_new_server_and_the_team_goes_on(b: Backend) {
    let w = World::on(&b).await;
    let (owner_place, alice_place, bob_place) = (w.place(), w.place(), w.place());
    let owner = take(&w, &owner_place).await;
    let mut alice = w.create(&alice_place, member(1)).await;
    let mut bob = w
        .join(&mut alice, &bob_place, member(2), Role::Member)
        .await;
    let project = escouade_team::crypto::ProjectId([7; 16]);
    alice
        .write_object(project, ObjectId([1; 16]), 1, b"before the move")
        .await
        .unwrap();
    owner.make_backup().await.unwrap();
    let done = until_done(&owner, false).await;
    assert_eq!(done.step, TransferStep::Done);
    let mut archive = Vec::new();
    while (archive.len() as u64) < done.size {
        archive.extend(owner.backup_piece(archive.len() as u64).await.unwrap());
    }
    owner.forget_backup().await.unwrap();

    // The first server is gone; a new one answers at the same address, taken by someone.
    let mut new = World::on(&b).await;
    let new_owner_place = new.place();
    let new_owner = take(&new, &new_owner_place).await;
    new_owner.begin_restore(archive.len() as u64).await.unwrap();
    for (i, piece) in archive.chunks(server::PIECE).enumerate() {
        let at = (i * server::PIECE) as u64;
        new_owner.restore_piece(at, piece.to_vec()).await.unwrap();
    }
    new_owner.apply_restore().await.unwrap();
    let done = until_done(&new_owner, true).await;
    assert_eq!((done.step, done.teams), (TransferStep::Done, 1), "{done:?}");
    w.relay.point_to(new.server.addr);
    w.relay.cut();

    // Both devices go on by themselves, their keys the same: no alarm, what was written is there, they write more.
    // A connection kept open may be cut under the first request: tried again, as the app does.
    for team in [&mut alice, &mut bob] {
        let mut tries = 0;
        while let Err(e) = team.sync().await {
            let net = matches!(&e, Error::Client(ClientError::Net(_)));
            assert!(net && tries < 5, "no rollback, nothing rewritten: {e:?}");
            tries += 1;
        }
    }
    let read = bob.read_objects(project, 0).await.unwrap();
    assert_eq!(read[0].1.as_ref().unwrap(), b"before the move");
    alice.rotate().await.unwrap();
    bob.sync().await.unwrap();
    assert_eq!(alice.epoch().unwrap(), bob.epoch().unwrap());
    new.server.stop();
    new.finish().await;
    w.finish().await;
}

async fn a_new_certificate_is_followed_on_an_administrator_s_word_alone(b: Backend) {
    let w = World::on(&b).await;
    let (alice_place, bob_place, carol_place) = (w.place(), w.place(), w.place());
    let mut alice = w.create(&alice_place, member(1)).await;
    let mut carol = w
        .join(&mut alice, &carol_place, member(3), Role::Admin)
        .await;
    let bob = w
        .join(&mut alice, &bob_place, member(2), Role::Member)
        .await;
    carol.sync().await.unwrap();
    let anonymous = w.place().setup().transport;
    let team = alice.id();
    let given = server::passages(&*anonymous, &team).await.unwrap();
    assert!(given.is_empty());

    let seen = Presented {
        server: [5; 16],
        fingerprint: [0xab; 32],
    };
    // Bob misses an epoch: he still checks the word, signed in the clear by an administrator he knows.
    alice.rotate().await.unwrap();
    assert!(alice.epoch().unwrap() > bob.epoch().unwrap());
    assert!(!server::publish_cert(&bob, &seen, 1_000).await.unwrap());
    assert!(server::publish_cert(&alice, &seen, 1_000).await.unwrap());
    // Said once: neither she nor another administrator says it again.
    assert!(!server::publish_cert(&alice, &seen, 1_001).await.unwrap());
    carol.sync().await.unwrap();
    assert!(!server::publish_cert(&carol, &seen, 1_001).await.unwrap());

    let given = server::passages(&*anonymous, &team).await.unwrap();
    assert_eq!(given.len(), 1);
    assert!(bob.server_cert_in(&given, &seen, 900).unwrap());
    // The server bounds such a word: the longest one a device signs is far below, and one past it is refused as such.
    let longest = alice
        .device()
        .sign_server_cert([0xff; 16], [0xff; 32], u64::MAX)
        .unwrap();
    let size = escouade_team::wire::encode(&longest).len();
    assert!(size * 8 <= MAX_PASSAGE, "a word of {size} bytes");
    let e = alice
        .client()
        .append_project(&CERT_STREAM.0, &vec![1; MAX_PASSAGE + 1])
        .await
        .unwrap_err();
    assert_eq!((e.status(), e.code()), (Some(413), Some("too_large")));
    // Not another certificate, another server's, nor an old word played again after a later pin.
    let other = Presented {
        fingerprint: [0xac; 32],
        ..seen
    };
    assert!(!bob.server_cert_in(&given, &other, 900).unwrap());
    let other = Presented {
        server: [6; 16],
        ..seen
    };
    assert!(!bob.server_cert_in(&given, &other, 900).unwrap());
    assert!(!bob.server_cert_in(&given, &seen, 1_001).unwrap());
    // Changed on the way, or signed by a member: nothing.
    let mut forged = given.clone();
    forged[0].fingerprint = [0xac; 32];
    let target = Presented {
        fingerprint: [0xac; 32],
        ..seen
    };
    assert!(!bob.server_cert_in(&forged, &target, 900).unwrap());
    assert!(bob
        .device()
        .sign_server_cert([5; 16], [0xac; 32], 2_000)
        .is_err());
    // The server takes it from an administrator alone.
    let e = bob
        .client()
        .append_project(&CERT_STREAM.0, b"mine")
        .await
        .unwrap_err();
    assert_eq!(e.status(), Some(403));
    // A team the server does not hold: none, as a team that never said any.
    let none = server::passages(&*anonymous, &[9; 16]).await.unwrap();
    assert!(none.is_empty());

    // Carol, no longer an administrator: her word holds for nobody who knows it.
    let theirs = Presented {
        fingerprint: [0xcd; 32],
        ..seen
    };
    let hers = carol
        .device()
        .sign_server_cert(theirs.server, theirs.fingerprint, 2_000)
        .unwrap();
    let mut bob = bob;
    bob.sync().await.unwrap();
    assert!(bob
        .server_cert_in(std::slice::from_ref(&hers), &theirs, 0)
        .unwrap());
    alice.set_role(member(3), Role::Member).await.unwrap();
    bob.sync().await.unwrap();
    assert!(!bob.server_cert_in(&[hers], &theirs, 0).unwrap());
    w.finish().await;
}
