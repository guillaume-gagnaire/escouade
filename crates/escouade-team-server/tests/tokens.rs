//! The enrolment tokens follow the administrator who made them: revoked, made a member, gone from the team or from its
//! account, their tokens serve no more, in the same transaction. The administrators list the tokens that may still
//! serve, and cancel one. A base made before the tokens kept their maker opens, and follows the same rule. On SQLite,
//! and on PostgreSQL when `ESCOUADE_TEST_POSTGRES_URL` is set.

#[macro_use]
mod common;

use common::*;
use escouade_team_server::api::wire::*;
use escouade_team_server::db::{Enrollee, Quotas, Role, StoreError, TokenKind};
use escouade_team_server::util::{now, random, token_hash, Id};
use reqwest::{Method, StatusCode};

both!(
    the_tokens_of_an_administrator_end_with_its_role,
    a_device_taken_out_does_not_return_by_an_older_token,
    a_token_is_made_by_an_administrator_still_in_place,
    the_tokens_are_listed_and_cancelled,
    a_base_of_before_opens_and_its_tokens_follow_the_rule,
    the_makers_go_with_the_backup,
);

const TOKENS: &str = "/v2/teams/:t/devices/enrollments";

fn id(bytes: &[u8]) -> Id {
    bytes.try_into().unwrap()
}

async fn set_role(admin: &Device, device: &Device, role: Role) {
    let path = format!("/v2/teams/:t/devices/{}/role", device.id_hex());
    let (status, _) = admin
        .client
        .sent(Method::POST, &path, &RoleRequest { role })
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
}

/// One more administrator in the team of `admin`.
async fn add_admin(s: &TestServer, admin: &Device) -> Device {
    let device = s.add_device(admin).await;
    set_role(admin, &device, Role::Admin).await;
    device
}

async fn listed(admin: &Device) -> Vec<EnrollmentInfo> {
    let l: Enrollments = admin.client.get(TOKENS).await.ok();
    l.enrollments
}

async fn cancel(admin: &Device, hash: &[u8]) -> StatusCode {
    let path = format!("{TOKENS}/{}", hex::encode(hash));
    admin.client.status(Method::DELETE, &path, None).await.0
}

async fn no_longer_serves(s: &TestServer, token: &str) {
    let (status, p) = Device::enroll(s, token).await.err().expect("refused");
    assert_eq!(
        (status, p.error.as_str()),
        (StatusCode::UNAUTHORIZED, "bad_token")
    );
}

/// Revoked, made a member, a machine, gone by itself, its device taken out of its account: the five ways an
/// administrator stops being one. The tokens of the others, and its own in another team, still serve.
async fn the_tokens_of_an_administrator_end_with_its_role(b: Backend) {
    let s = TestServer::start(&b).await;
    let alice = s.new_team().await;
    let kept = alice.enrollment_token().await;
    for way in 0..5 {
        let mallory = add_admin(&s, &alice).await;
        let tokens = [
            mallory.enrollment_token().await,
            mallory.enrollment_token().await,
        ];
        let mut elsewhere = mallory.clone();
        s.add_team(&mut elsewhere).await;
        let other = elsewhere.enrollment_token().await;
        // The last administrator of its other team does not leave its account: another is named there.
        add_admin(&s, &elsewhere).await;
        match way {
            0 => assert_eq!(alice.revoke(&mallory).await, StatusCode::NO_CONTENT),
            1 => set_role(&alice, &mallory, Role::Member).await,
            2 => set_role(&alice, &mallory, Role::Service).await,
            3 => {
                let path = "/v2/teams/:t/members/me";
                let said = mallory.client.status(Method::DELETE, path, None).await;
                assert_eq!(said.0, StatusCode::NO_CONTENT);
            }
            _ => {
                let (account, device) = (id(&mallory.account), id(&mallory.id));
                let store = &s.server.app().store;
                let left = store.revoke_account_device(account, device, now()).await;
                assert_eq!(left.unwrap().expect("its device").len(), 2);
            }
        }
        for token in &tokens {
            no_longer_serves(&s, token).await;
        }
        assert_eq!(listed(&alice).await.len(), 1, "way {way}");
        if way < 4 {
            Device::enroll(&s, &other).await.expect("another team's");
        } else {
            no_longer_serves(&s, &other).await;
        }
    }
    // An account with nothing left is erased: none of its tokens is there to serve either.
    Device::enroll(&s, &kept).await.expect("Alice's serves");
    s.finish().await;
}

/// A token made before a device was taken out of the team does not bring it back; one made since does. Someone else
/// still enters by the first. The hours are given: nothing waits for the clock.
async fn a_device_taken_out_does_not_return_by_an_older_token(b: Backend) {
    let s = TestServer::start(&b).await;
    let alice = s.new_team().await;
    let bob = s.add_device(&alice).await;
    let store = &s.server.app().store;
    let (team, maker) = (id(&alice.team), Some(id(&alice.id).into()));
    let at = now();
    let quotas = Quotas {
        team_bytes: 1 << 20,
        commit_bytes: 1 << 20,
        devices: 10,
        projects: 10,
    };
    let token = |at: i64| async move {
        let hash: [u8; 32] = random();
        let until = Some(at + 1000);
        store
            .add_token(hash, TokenKind::Device, Some(team), maker, until, at)
            .await
            .unwrap();
        hash
    };
    let before = token(at).await;
    assert!(store.revoke(team, id(&bob.id), at + 10).await.unwrap());
    let again = Enrollee::Signed(id(&bob.id));
    let refused = store.enroll(before, again, at + 20, quotas).await;
    assert!(matches!(refused, Err(StoreError::BadToken)), "{refused:?}");
    // The refusal spent nothing: the one it was made for enters.
    let someone = Enrollee::New(
        ed25519_dalek::SigningKey::from_bytes(&random())
            .verifying_key()
            .to_bytes(),
    );
    store
        .enroll(before, someone, at + 20, quotas)
        .await
        .unwrap();
    let after = token(at + 30).await;
    let again = Enrollee::Signed(id(&bob.id));
    let (back, _) = store.enroll(after, again, at + 40, quotas).await.unwrap();
    assert!(back.revoked_at.is_none() && back.role == Role::Member);
    s.finish().await;
}

/// The base itself refuses a token whose maker is no administrator of the team any more: a request already past the
/// check of its role, when the role ends, leaves nothing behind.
async fn a_token_is_made_by_an_administrator_still_in_place(b: Backend) {
    let s = TestServer::start(&b).await;
    let alice = s.new_team().await;
    let (member, gone) = (s.add_device(&alice).await, add_admin(&s, &alice).await);
    assert_eq!(alice.revoke(&gone).await, StatusCode::NO_CONTENT);
    let stranger = s.new_team().await;
    let store = &s.server.app().store;
    for device in [&member, &gone, &stranger] {
        let hash: [u8; 32] = random();
        let (team, maker) = (Some(id(&alice.team)), Some(id(&device.id).into()));
        let made = store
            .add_token(hash, TokenKind::Device, team, maker, None, now())
            .await;
        assert!(matches!(made, Err(StoreError::NotAdmin)), "{made:?}");
    }
    assert!(listed(&alice).await.is_empty());
    s.finish().await;
}

async fn the_tokens_are_listed_and_cancelled(b: Backend) {
    let s = TestServer::start(&b).await;
    let alice = s.new_team().await;
    let bob = add_admin(&s, &alice).await;
    assert!(
        listed(&alice).await.is_empty(),
        "those that served are not listed"
    );
    let (one, two) = (alice.enrollment_token().await, bob.enrollment_token().await);
    // The operator's way back into the team is not the administrators' to see nor to cancel.
    let recovery = s.server.new_recovery_token(id(&alice.team)).await.unwrap();
    let list = listed(&alice).await;
    let mut makers: Vec<_> = list.iter().map(|e| e.by.clone().unwrap()).collect();
    let mut both = vec![alice.id.clone(), bob.id.clone()];
    makers.sort();
    both.sort();
    assert_eq!(makers, both);
    for e in &list {
        assert!(e.expires_at.unwrap() > now() && e.created_at <= now());
    }
    let hash = token_hash(&two).to_vec();
    assert!(list.iter().any(|e| e.token_hash == hash));

    // An administrator's, and their team's alone.
    let (member, stranger) = (s.add_device(&alice).await, s.new_team().await);
    let (status, _) = member.client.get::<Enrollments>(TOKENS).await.refused();
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(cancel(&member, &hash).await, StatusCode::FORBIDDEN);
    assert!(listed(&stranger).await.is_empty());
    for (device, hash) in [
        (&stranger, hash.clone()),
        (&alice, token_hash(&recovery).to_vec()),
        (&alice, vec![7; 32]),
        (&alice, vec![7; 3]),
    ] {
        assert_eq!(cancel(device, &hash).await, StatusCode::NOT_FOUND);
    }

    // Any administrator cancels it, once; the others stay.
    assert_eq!(cancel(&alice, &hash).await, StatusCode::NO_CONTENT);
    assert_eq!(cancel(&alice, &hash).await, StatusCode::NOT_FOUND);
    no_longer_serves(&s, &two).await;
    Device::enroll(&s, &one).await.expect("the other serves");
    Device::enroll(&s, &recovery).await.expect("the operator's");
    assert_eq!(
        cancel(&alice, &token_hash(&one)).await,
        StatusCode::NOT_FOUND,
        "a token that served is kept, for its second use to be told"
    );
    s.finish().await;
}

/// The base as 2.3.0-beta.24 left it: no maker of a token. It opens, its team goes on, its tokens serve; the day an
/// administrator goes, those whose maker nobody knows end too.
async fn a_base_of_before_opens_and_its_tokens_follow_the_rule(b: Backend) {
    let mut s = TestServer::start(&b).await;
    let mut alice = s.new_team().await;
    let bob = add_admin(&s, &alice).await;
    alice.message(b"kept").await;
    let tokens = [alice.enrollment_token().await, bob.enrollment_token().await];
    let before = "ALTER TABLE tokens DROP COLUMN created_by;";
    match &b {
        Backend::Sqlite => {
            let base = rusqlite::Connection::open(s.dir.path().join("team.db")).unwrap();
            base.execute_batch(before).unwrap();
        }
        Backend::Postgres(url) => {
            let tls = tokio_postgres::NoTls;
            let (client, connection) = tokio_postgres::connect(url, tls).await.unwrap();
            tokio::spawn(connection);
            let schema = s.schema().unwrap();
            let sql = format!("SET search_path TO {schema}; {before}");
            client.batch_execute(&sql).await.unwrap();
        }
    }
    // Opened twice: the column is added once.
    for _ in 0..2 {
        s = s.restart(|_| {}).await;
    }
    alice.reconnect(s.client());
    alice.sign_in().await.unwrap();
    assert_eq!(alice.read_team(0).await.entries[0].payload, b"kept");
    let list = listed(&alice).await;
    assert_eq!(list.len(), 2);
    assert!(list.iter().all(|e| e.by.is_none()));
    Device::enroll(&s, &tokens[0]).await.expect("it serves");
    assert_eq!(alice.revoke(&bob).await, StatusCode::NO_CONTENT);
    no_longer_serves(&s, &tokens[1]).await;
    s.finish().await;
}

/// The copy of the base a backup holds says who made each token: restored, the rule still applies.
async fn the_makers_go_with_the_backup(b: Backend) {
    let s = TestServer::start(&b).await;
    let alice = s.new_team().await;
    let bob = add_admin(&s, &alice).await;
    let (one, two) = (alice.enrollment_token().await, bob.enrollment_token().await);
    let copy = s.dir.path().join("copy.db");
    s.server.app().store.copy_to(&copy).await.unwrap();

    let new = TestServer::start(&b).await;
    let store = &new.server.app().store;
    assert_eq!(store.restore_from(&copy).await.unwrap(), 1);
    assert!(store
        .revoke(id(&alice.team), id(&bob.id), now())
        .await
        .unwrap());
    no_longer_serves(&new, &two).await;
    Device::enroll(&new, &one).await.expect("it serves there");
    new.finish().await;
    s.finish().await;
}
