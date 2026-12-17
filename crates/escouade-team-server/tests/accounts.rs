//! The devices of an account (MT-8, `docs/TEAM-MULTI.md` §3.3), on SQLite and on PostgreSQL: a device adds another to
//! its account by the relay (one try, a grant taken once), the new device enters every team the grant names in one go,
//! and a device taken out of the account leaves all its teams, refused everywhere after.
//!
//! The relay carries the PAKE's messages blind: these tests give it bytes of the right size, the client's tests
//! (`crates/escouade-team/tests/account.rs`) play SPAKE2 itself.

#[macro_use]
mod common;

use common::*;
use ed25519_dalek::SigningKey;
use escouade_team_server::api::wire::*;
use escouade_team_server::db::Role;
use escouade_team_server::util::{new_token, random, token_hash};
use reqwest::{Method, StatusCode};

both!(
    a_new_device_enters_the_account_and_each_of_its_teams_in_one_go,
    a_slot_takes_one_try_and_a_grant_one_use,
    a_grant_names_only_the_teams_of_its_device,
    a_device_taken_out_of_the_account_is_refused_everywhere,
    the_last_administrator_of_a_team_stays,
);

/// The account's slot, opened by `by`.
async fn open(by: &Device) -> String {
    let opened: PairOpened = by
        .client
        .post(
            "/v2/accounts/devices/pair",
            &PairOpen {
                message: vec![1; 33],
            },
        )
        .await
        .ok();
    assert_eq!(opened.expires_in, 600, "ten minutes");
    opened.slot
}

/// The new device's try, without a session: the token of the try.
async fn try_slot(s: &TestServer, slot: &str) -> String {
    let first: PairMessage = s.client().get(&format!("/v2/pair/{slot}")).await.ok();
    assert_eq!(first.message, vec![1; 33]);
    let tried: PairTried = s
        .client()
        .post(
            &format!("/v2/pair/{slot}/try"),
            &PairTry {
                message: vec![2; 33],
                confirm: vec![3; 32],
            },
        )
        .await
        .ok();
    tried.token
}

fn answer(token: &str, teams: &[&[u8]]) -> AccountPairAnswer {
    AccountPairAnswer {
        sealed: b"the sealed answer".to_vec(),
        token_hash: token_hash(token).to_vec(),
        teams: teams
            .iter()
            .map(|t| serde_bytes::ByteBuf::from(t.to_vec()))
            .collect(),
    }
}

/// The whole relay: `by` opens, the new device tries, `by` answers with a grant of `teams`, the new device takes the
/// answer. Gives the grant's token.
async fn paired(s: &TestServer, by: &Device, teams: &[&[u8]]) -> String {
    let slot = open(by).await;
    let tried = try_slot(s, &slot).await;
    let seen: PairTry = by
        .client
        .get(&format!("/v2/accounts/devices/pair/{slot}/try"))
        .await
        .ok();
    assert_eq!(seen.confirm, vec![3; 32]);
    let token = new_token();
    let r = by
        .client
        .request(
            Method::POST,
            &format!("/v2/accounts/devices/pair/{slot}/answer"),
        )
        .header("content-type", "application/cbor")
        .body(escouade_team_server::transport::cbor::encode(&answer(
            &token, teams,
        )))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::NO_CONTENT);
    let taken: PairAnswer = s
        .client()
        .post(&format!("/v2/pair/{slot}/take"), &PairTake { token: tried })
        .await
        .ok();
    assert_eq!(taken.sealed, b"the sealed answer");
    token
}

/// The new device enters with the token: signed in after.
async fn enter(s: &TestServer, token: &str) -> Result<(Device, AccountDeviceAdded), StatusCode> {
    let key = SigningKey::from_bytes(&random::<32>());
    let added: Answer<AccountDeviceAdded> = s
        .client()
        .post(
            "/v2/accounts/devices",
            &AccountDeviceRequest {
                token: token.to_string(),
                public_key: key.verifying_key().to_bytes().to_vec(),
            },
        )
        .await;
    let added = match added {
        Answer::Ok(a) => a,
        Answer::No(status, _) => return Err(status),
    };
    let mut device = Device {
        key,
        id: added.device.clone(),
        team: Vec::new(),
        account: added.account.clone(),
        client: s.client(),
    };
    device.sign_in().await.unwrap();
    Ok((device, added))
}

/// A device in two teams, an administrator of one and a member of the other.
async fn in_two_teams(s: &TestServer) -> (Device, Vec<u8>, Vec<u8>, Device) {
    let mut a = s.new_team().await;
    let first = a.team.clone();
    let other = s.new_team().await;
    let token = other.enrollment_token().await;
    a.join(&token).await.ok();
    let second = other.team.clone();
    a.set_team(&first);
    (a, first, second, other)
}

async fn a_new_device_enters_the_account_and_each_of_its_teams_in_one_go(b: Backend) {
    let s = TestServer::start(&b).await;
    let (a, first, second, _other) = in_two_teams(&s).await;
    let token = paired(&s, &a, &[&first, &second]).await;
    let (new, added) = enter(&s, &token).await.unwrap();
    assert_eq!(added.account, a.account, "the same account");
    let mut teams: Vec<_> = added
        .teams
        .iter()
        .map(|t| (t.team.clone(), t.role))
        .collect();
    teams.sort_by(|x, y| x.0.cmp(&y.0));
    let mut expected = vec![(first.clone(), Role::Admin), (second.clone(), Role::Member)];
    expected.sort_by(|x, y| x.0.cmp(&y.0));
    assert_eq!(
        teams, expected,
        "each team, with the role of the device that added it"
    );
    // Its `me`, and the old device's: one account, two devices.
    let me: Me = new.client.get("/v2/me").await.ok();
    assert_eq!(me.account, a.account);
    assert_eq!(me.teams.len(), 2);
    let me: Me = a.client.get("/v2/me").await.ok();
    let mut devices: Vec<_> = me
        .devices
        .iter()
        .map(|d| (d.id.clone(), d.revoked))
        .collect();
    devices.sort_by(|x, y| x.0.cmp(&y.0));
    let mut expected = vec![(a.id.clone(), false), (new.id.clone(), false)];
    expected.sort_by(|x, y| x.0.cmp(&y.0));
    assert_eq!(devices, expected, "one account, two devices, in any order");
    // It reads and writes each team's stream.
    for team in [&first, &second] {
        let on = new.on(team);
        assert_eq!(
            on.client
                .status(Method::GET, "/v2/teams/:t/stream", None)
                .await
                .0,
            StatusCode::OK
        );
        assert!(on.message(b"from the new device").await >= 1);
    }
    s.finish().await;
}

async fn a_slot_takes_one_try_and_a_grant_one_use(b: Backend) {
    let s = TestServer::start(&b).await;
    let a = s.new_team().await;
    let team = a.team.clone();
    // A second try (a wrong code, a guess) is refused: the slot had its one.
    let slot = open(&a).await;
    try_slot(&s, &slot).await;
    let again: Answer<PairTried> = s
        .client()
        .post(
            &format!("/v2/pair/{slot}/try"),
            &PairTry {
                message: vec![4; 33],
                confirm: vec![5; 32],
            },
        )
        .await;
    let (status, problem) = again.refused();
    assert_eq!(
        (status, problem.error.as_str()),
        (StatusCode::CONFLICT, "pair_tried")
    );
    // The device that opened it closes it (the confirmation did not hold): gone.
    assert_eq!(
        a.client
            .status(
                Method::DELETE,
                &format!("/v2/accounts/devices/pair/{slot}"),
                None
            )
            .await
            .0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        s.client()
            .status(Method::GET, &format!("/v2/pair/{slot}"), None)
            .await
            .0,
        StatusCode::NOT_FOUND
    );
    // A grant serves once; a token made up, never.
    let token = paired(&s, &a, &[&team]).await;
    assert_eq!(
        enter(&s, &new_token()).await.err(),
        Some(StatusCode::UNAUTHORIZED)
    );
    enter(&s, &token).await.unwrap();
    assert_eq!(
        enter(&s, &token).await.err(),
        Some(StatusCode::UNAUTHORIZED)
    );
    s.finish().await;
}

async fn a_grant_names_only_the_teams_of_its_device(b: Backend) {
    let s = TestServer::start(&b).await;
    let a = s.new_team().await;
    let stranger = s.new_team().await;
    let slot = open(&a).await;
    try_slot(&s, &slot).await;
    // A team not its own: 404, as for any team outside it.
    let r = a
        .client
        .request(
            Method::POST,
            &format!("/v2/accounts/devices/pair/{slot}/answer"),
        )
        .header("content-type", "application/cbor")
        .body(escouade_team_server::transport::cbor::encode(&answer(
            &new_token(),
            &[&a.team, &stranger.team],
        )))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::NOT_FOUND);
    // A machine of a team adds no device to its account.
    let mut machine = s.add_device(&a).await;
    let r = a
        .client
        .request(
            Method::POST,
            &format!("/v2/teams/:t/devices/{}/role", machine.id_hex()),
        )
        .header("content-type", "application/cbor")
        .body(escouade_team_server::transport::cbor::encode(
            &RoleRequest {
                role: Role::Service,
            },
        ))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::NO_CONTENT);
    machine.sign_in().await.unwrap();
    let refused: Answer<PairOpened> = machine
        .client
        .post(
            "/v2/accounts/devices/pair",
            &PairOpen {
                message: vec![1; 33],
            },
        )
        .await;
    assert_eq!(refused.refused().0, StatusCode::FORBIDDEN);
    s.finish().await;
}

async fn a_device_taken_out_of_the_account_is_refused_everywhere(b: Backend) {
    let s = TestServer::start(&b).await;
    let (a, first, second, _other) = in_two_teams(&s).await;
    let token = paired(&s, &a, &[&first, &second]).await;
    let (new, _) = enter(&s, &token).await.unwrap();
    let mut live = new.live(&s).await;
    // The one live connection of the server: it listens to both teams once it is open (ESC-897), before anything is
    // taken out of them.
    s.listened(&[(&first, 1), (&second, 1)]).await;
    assert_eq!(
        a.client
            .status(
                Method::POST,
                &format!("/v2/accounts/devices/{}/revoke", new.id_hex()),
                None
            )
            .await
            .0,
        StatusCode::NO_CONTENT
    );
    // Its live connection hears it leave each team.
    let mut left = Vec::new();
    for _ in 0..2 {
        let f = live.frame().await;
        assert_eq!(f.stream, "left");
        left.push(f.team);
    }
    left.sort();
    let mut both = vec![first.clone(), second.clone()];
    both.sort();
    assert_eq!(left, both);
    // Its session is closed, and it signs in no more.
    for team in [&first, &second] {
        assert_eq!(
            new.on(team)
                .client
                .status(Method::GET, "/v2/teams/:t/stream", None)
                .await
                .0,
            StatusCode::UNAUTHORIZED
        );
    }
    assert_eq!(
        new.client.status(Method::GET, "/v2/me", None).await.0,
        StatusCode::UNAUTHORIZED
    );
    let mut again = new.clone();
    assert!(again.sign_in().await.is_err());
    // The account says it revoked; the members of each team, too.
    let me: Me = a.client.get("/v2/me").await.ok();
    assert!(me.devices.iter().any(|d| d.id == new.id && d.revoked));
    for team in [&first, &second] {
        let devices: Devices = a.on(team).client.get("/v2/teams/:t/devices").await.ok();
        assert!(devices.devices.iter().any(|d| d.id == new.id && d.revoked));
    }
    // Twice: nothing more to take out.
    assert_eq!(
        a.client
            .status(
                Method::POST,
                &format!("/v2/accounts/devices/{}/revoke", new.id_hex()),
                None
            )
            .await
            .0,
        StatusCode::NOT_FOUND
    );
    // Itself: refused.
    assert_eq!(
        a.client
            .status(
                Method::POST,
                &format!("/v2/accounts/devices/{}/revoke", a.id_hex()),
                None
            )
            .await
            .0,
        StatusCode::BAD_REQUEST
    );
    s.finish().await;
}

async fn the_last_administrator_of_a_team_stays(b: Backend) {
    let s = TestServer::start(&b).await;
    let a = s.new_team().await;
    let token = paired(&s, &a, &[&a.team]).await;
    let (new, _) = enter(&s, &token).await.unwrap();
    // The new device takes the first one out: it is an administrator too, so the team keeps one.
    assert_eq!(
        new.client
            .status(
                Method::POST,
                &format!("/v2/accounts/devices/{}/revoke", a.id_hex()),
                None
            )
            .await
            .0,
        StatusCode::NO_CONTENT
    );
    // Then a device that is the last administrator of a team is not taken out: another is named first.
    let token2 = {
        let slot = open(&new).await;
        try_slot(&s, &slot).await;
        let token = new_token();
        let mut member_only = answer(&token, &[]);
        member_only.teams.clear();
        let r = new
            .client
            .request(
                Method::POST,
                &format!("/v2/accounts/devices/pair/{slot}/answer"),
            )
            .header("content-type", "application/cbor")
            .body(escouade_team_server::transport::cbor::encode(&member_only))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), StatusCode::NO_CONTENT);
        token
    };
    let (third, added) = enter(&s, &token2).await.unwrap();
    assert!(
        added.teams.is_empty(),
        "a grant of no team: the account alone"
    );
    let (status, said) = third
        .client
        .status(
            Method::POST,
            &format!("/v2/accounts/devices/{}/revoke", new.id_hex()),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let problem: Problem = ciborium::from_reader(&said[..]).unwrap();
    assert_eq!(problem.error, "last_admin");
    s.finish().await;
}
