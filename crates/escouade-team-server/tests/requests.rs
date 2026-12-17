//! MT-6: the requests to enter a team by its code (`docs/TEAM-MULTI.md` §6.4 to §6.6, §7.3, §8.2), on SQLite then on
//! PostgreSQL. An account is born of a code in force only; a request goes to the team of its code and to no other; the
//! administrators alone read and answer it; the entry (commit, Welcome, membership) is kept whole or not at all; the
//! audit says it in opaque ids.

#[macro_use]
mod common;

use std::time::Duration;

use common::*;
use ed25519_dalek::SigningKey;
use escouade_team_server::api::wire::*;
use escouade_team_server::db::{Kind, RequestState, Role, StoreError, REQUEST_SECS};
use escouade_team_server::requests::MAX_REQUEST;
use escouade_team_server::util::{now, random};
use reqwest::{Method, StatusCode};
use serde_json::Value;

both!(
    an_account_is_born_of_a_code_in_force_only,
    a_request_is_read_by_the_administrators_alone_and_told_to_its_device,
    an_account_has_one_request_a_team,
    the_entry_is_kept_whole_or_not_at_all,
    an_administrator_out_meanwhile_lets_no_one_in,
    an_entry_sent_again_is_answered_as_the_first_time,
    a_request_is_refused_taken_back_or_its_account_blocked,
    a_request_with_the_code_of_b_never_reaches_a,
    a_request_waits_seven_days_at_most,
    a_request_counts_in_the_quota_until_it_is_answered,
    the_administrators_and_the_device_that_asked_hear_it_live,
    the_audit_says_the_requests_in_opaque_ids,
);

/// A team with a code: its administrator, the code's lookup.
async fn team_with_code(s: &TestServer) -> (Device, [u8; 16]) {
    let admin = s.new_team().await;
    let lookup: [u8; 16] = random();
    set_code(&admin, lookup).await;
    (admin, lookup)
}

async fn set_code(admin: &Device, lookup: [u8; 16]) {
    let kept: Answer<CodeKept> = admin
        .client
        .put(
            "/v2/teams/:t/code",
            &CodePut {
                lookup: lookup.to_vec(),
                card: b"a sealed card".to_vec(),
                expires: None,
                role: Role::Member,
            },
        )
        .await;
    kept.ok();
}

fn request(lookup: [u8; 16]) -> RequestPost {
    RequestPost {
        id: random::<16>().to_vec(),
        lookup: lookup.to_vec(),
        gen: 1,
        key_package: b"a KeyPackage".to_vec(),
        intro: b"a sealed presentation".to_vec(),
        mac: vec![7; 32],
    }
}

async fn ask(d: &Device, team: &[u8], r: &RequestPost) -> Answer<RequestKept> {
    d.client
        .post(&format!("/v2/teams/{}/requests", hex::encode(team)), r)
        .await
}

async fn list(d: &Device) -> Answer<WaitingRequests> {
    d.client.get("/v2/teams/:t/requests").await
}

async fn accept(
    d: &Device,
    id: &[u8],
    epoch: u64,
    commit: &[u8],
    role: Role,
) -> Answer<RequestAccepted> {
    d.client
        .post(
            &format!("/v2/teams/:t/requests/{}/accept", hex::encode(id)),
            &RequestAccept {
                epoch,
                commit: commit.to_vec(),
                welcome: b"a Welcome".to_vec(),
                role,
            },
        )
        .await
}

async fn refuse(d: &Device, id: &[u8], body: RequestRefuse) -> StatusCode {
    let mut bytes = Vec::new();
    ciborium::into_writer(&body, &mut bytes).unwrap();
    d.client
        .request(
            Method::POST,
            &format!("/v2/teams/:t/requests/{}/refuse", hex::encode(id)),
        )
        .header("content-type", "application/cbor")
        .body(bytes)
        .send()
        .await
        .unwrap()
        .status()
}

async fn cancel(d: &Device, team: &[u8], id: &[u8]) -> StatusCode {
    d.client
        .status(
            Method::DELETE,
            &format!(
                "/v2/teams/{}/requests/{}",
                hex::encode(team),
                hex::encode(id)
            ),
            None,
        )
        .await
        .0
}

async fn mine(d: &Device) -> Vec<(Vec<u8>, RequestState)> {
    let me: Me = d.client.get("/v2/me").await.ok();
    me.requests.into_iter().map(|r| (r.id, r.state)).collect()
}

async fn an_account_is_born_of_a_code_in_force_only(b: Backend) {
    let s = TestServer::start(&b).await;
    let (admin, lookup) = team_with_code(&s).await;
    let key = SigningKey::from_bytes(&random::<32>());
    let body = |lookup: [u8; 16]| AccountAsk {
        public_key: key.verifying_key().to_bytes().to_vec(),
        lookup: lookup.to_vec(),
    };
    let accounts = |s: &TestServer| {
        let app = s.server.app().clone();
        async move { app.store.counts().await.unwrap().accounts }
    };
    let before = accounts(&s).await;
    // A code made up, then the team's code replaced: the same 404, and no account.
    let client = s.client();
    let no: Answer<AccountMade> = client.post("/v2/accounts", &body(random())).await;
    let no = no.refused();
    assert_eq!(
        (no.0, no.1.error.as_str()),
        (StatusCode::NOT_FOUND, "not_found")
    );
    set_code(&admin, random()).await;
    let no: Answer<AccountMade> = client.post("/v2/accounts", &body(lookup)).await;
    assert_eq!(no.refused().0, StatusCode::NOT_FOUND);
    assert_eq!(accounts(&s).await, before);
    // The card itself is read without a session: nothing of the newcomer is on the server before they ask.
    let fresh: [u8; 16] = random();
    set_code(&admin, fresh).await;
    let card: Answer<CodeCard> = client
        .get(&format!("/v2/codes/{}", hex::encode(fresh)))
        .await;
    assert_eq!(card.ok().team, admin.team);
    assert_eq!(accounts(&s).await, before);
    // The code in force: an account and its first device, in no team, which signs in.
    let made: Answer<AccountMade> = client.post("/v2/accounts", &body(fresh)).await;
    let made = made.ok();
    assert_eq!(accounts(&s).await, before + 1);
    let mut device = Device {
        key,
        id: made.device,
        team: Vec::new(),
        account: made.account,
        client: s.client(),
    };
    device.sign_in().await.unwrap();
    let me: Me = device.client.get("/v2/me").await.ok();
    assert!(me.teams.is_empty() && me.requests.is_empty());
    s.finish().await;
}

async fn a_request_is_read_by_the_administrators_alone_and_told_to_its_device(b: Backend) {
    let s = TestServer::start(&b).await;
    let (admin, lookup) = team_with_code(&s).await;
    let member = s.add_device(&admin).await;
    let newcomer = s.new_account().await;
    let r = request(lookup);
    let kept = ask(&newcomer, &admin.team, &r).await.ok();
    assert_eq!(kept.expires, kept.at + REQUEST_SECS);
    assert!((now() - kept.at).abs() < 30);

    let seen = list(&admin).await.ok().requests;
    assert_eq!(seen.len(), 1);
    let one = &seen[0];
    assert_eq!(
        (&one.id, &one.device, one.gen, one.at, one.known),
        (&r.id, &newcomer.id, 1, kept.at, false)
    );
    assert_eq!(
        (&one.key_package, &one.intro, &one.mac),
        (&r.key_package, &r.intro, &r.mac)
    );
    assert_eq!(
        mine(&newcomer).await,
        [(r.id.clone(), RequestState::Waiting)]
    );
    assert!(mine(&admin).await.is_empty());

    // A member, a machine, the newcomer: none of them reads nor answers it.
    let (status, _) = list(&member).await.refused();
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(
        accept(&member, &r.id, 0, b"c", Role::Admin)
            .await
            .refused()
            .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        refuse(&member, &r.id, RequestRefuse::default()).await,
        StatusCode::FORBIDDEN
    );
    let outside = newcomer.on(&admin.team);
    assert_eq!(list(&outside).await.refused().0, StatusCode::NOT_FOUND);
    assert_eq!(
        accept(&outside, &r.id, 0, b"c", Role::Admin)
            .await
            .refused()
            .0,
        StatusCode::NOT_FOUND
    );
    // Waiting gives nothing of the team.
    assert_eq!(
        outside
            .client
            .status(Method::GET, "/v2/teams/:t/stream", None)
            .await
            .0,
        StatusCode::NOT_FOUND
    );
    // Someone of another team of the server is said so, never which.
    let other = s.new_team().await;
    ask(&other, &admin.team, &request(lookup)).await.ok();
    let seen = list(&admin).await.ok().requests;
    assert_eq!(seen.iter().filter(|r| r.known).count(), 1);
    // Someone of the team already.
    let (status, p) = ask(&member, &admin.team, &request(lookup)).await.refused();
    assert_eq!(
        (status, p.error.as_str()),
        (StatusCode::CONFLICT, "in_team")
    );
    s.finish().await;
}

async fn an_account_has_one_request_a_team(b: Backend) {
    let s = TestServer::start(&b).await;
    let (admin, lookup) = team_with_code(&s).await;
    let newcomer = s.new_account().await;
    let first = request(lookup);
    let at = ask(&newcomer, &admin.team, &first).await.ok().at;
    // The answer was lost: the same request again is the same.
    assert_eq!(ask(&newcomer, &admin.team, &first).await.ok().at, at);
    assert_eq!(list(&admin).await.ok().requests.len(), 1);
    // Another one takes its place.
    let second = request(lookup);
    ask(&newcomer, &admin.team, &second).await.ok();
    let seen = list(&admin).await.ok().requests;
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].id, second.id);
    // Another device does not take its id.
    let thief = s.new_account().await;
    let (status, p) = ask(&thief, &admin.team, &second).await.refused();
    assert_eq!((status, p.error.as_str()), (StatusCode::CONFLICT, "exists"));
    // Too large, or not whole: refused.
    let mut large = request(lookup);
    large.intro = vec![1; MAX_REQUEST];
    assert_eq!(
        ask(&newcomer, &admin.team, &large).await.refused().0,
        StatusCode::PAYLOAD_TOO_LARGE
    );
    let mut bare = request(lookup);
    bare.mac = vec![1; 16];
    assert_eq!(
        ask(&newcomer, &admin.team, &bare).await.refused().0,
        StatusCode::BAD_REQUEST
    );
    s.finish().await;
}

/// The answer of an entry was lost, and the device sends the same one again (SR7-01): the server says it is the one it
/// took, and writes nothing more. Any other entry for that request is refused, as before.
async fn an_entry_sent_again_is_answered_as_the_first_time(b: Backend) {
    let s = TestServer::start(&b).await;
    let (admin, lookup) = team_with_code(&s).await;
    let newcomer = s.new_account().await;
    let r = request(lookup);
    ask(&newcomer, &admin.team, &r).await.ok();
    let first = accept(&admin, &r.id, 0, b"add", Role::Member).await.ok();
    let written = || async { admin.read_team(0).await.entries.len() };
    assert_eq!(written().await, 2);
    // At once, then once the team has moved on.
    for _ in 0..2 {
        let again = accept(&admin, &r.id, 0, b"add", Role::Member).await.ok();
        assert_eq!((again.commit, again.welcome), (first.commit, first.welcome));
        let before = written().await;
        admin.message(b"another thing").await;
        assert_eq!(written().await, before + 1);
    }

    let no_request = |a: Answer<RequestAccepted>| {
        let (status, p) = a.refused();
        assert_eq!(
            (status, p.error.as_str()),
            (StatusCode::CONFLICT, "no_request")
        );
    };
    // Other bytes, another epoch, another request, another administrator's device.
    no_request(accept(&admin, &r.id, 0, b"other", Role::Member).await);
    no_request(accept(&admin, &r.id, 1, b"add", Role::Member).await);
    no_request(accept(&admin, &random::<16>(), 0, b"add", Role::Member).await);
    let second = s.new_account().await;
    let r2 = request(lookup);
    ask(&second, &admin.team, &r2).await.ok();
    refuse(&admin, &r2.id, RequestRefuse::default()).await;
    no_request(accept(&admin, &r2.id, 0, b"add", Role::Member).await);
    let other = s.new_account().await;
    let r3 = request(lookup);
    ask(&other, &admin.team, &r3).await.ok();
    accept(&admin, &r3.id, 1, b"add another", Role::Admin)
        .await
        .ok();
    no_request(accept(&other.on(&admin.team), &r.id, 0, b"add", Role::Member).await);
    // Declared null since: it is no longer the one that won.
    admin.append_team(Kind::Void, Some(1), b"void").await.ok();
    no_request(accept(&admin, &r3.id, 1, b"add another", Role::Admin).await);
    s.finish().await;
}

async fn the_entry_is_kept_whole_or_not_at_all(b: Backend) {
    let s = TestServer::start_with(&b, |c| c.limits.max_devices = 2).await;
    let (admin, lookup) = team_with_code(&s).await;
    let newcomer = s.new_account().await;
    let r = request(lookup);
    ask(&newcomer, &admin.team, &r).await.ok();
    admin.commit(0, b"another change").await.ok();
    let outside = newcomer.on(&admin.team);
    let stream = || async { admin.read_team(0).await.entries.len() };
    let in_team = || async {
        let devices: Devices = admin.client.get("/v2/teams/:t/devices").await.ok();
        devices.devices.len()
    };
    assert_eq!((stream().await, in_team().await), (1, 1));

    // Its epoch is taken: neither the commit, nor the Welcome, nor the membership; the request still waits.
    let (status, p) = accept(&admin, &r.id, 0, b"add", Role::Member)
        .await
        .refused();
    assert_eq!(
        (status, p.error.as_str()),
        (StatusCode::CONFLICT, "epoch_taken")
    );
    assert_eq!((stream().await, in_team().await), (1, 1));
    assert_eq!(list(&admin).await.ok().requests.len(), 1);
    assert_eq!(list(&outside).await.refused().0, StatusCode::NOT_FOUND);
    // A machine does not enter by a code; a request unknown lets in no one.
    assert_eq!(
        accept(&admin, &r.id, 1, b"add", Role::Service)
            .await
            .refused()
            .0,
        StatusCode::BAD_REQUEST
    );
    let (status, p) = accept(&admin, &random::<16>(), 1, b"add", Role::Member)
        .await
        .refused();
    assert_eq!(
        (status, p.error.as_str()),
        (StatusCode::CONFLICT, "no_request")
    );
    assert_eq!(stream().await, 1);

    // The right epoch: the three together.
    let done = accept(&admin, &r.id, 1, b"add", Role::Member).await.ok();
    assert_eq!((done.commit, done.welcome), (2, 3));
    let read = outside.read_team(0).await.entries;
    assert_eq!(read.len(), 3);
    assert_eq!(
        (read[1].kind, read[1].epoch, &read[1].payload[..]),
        (Kind::Commit, Some(1), &b"add"[..])
    );
    assert_eq!(
        (read[2].kind, read[2].epoch, &read[2].payload[..]),
        (Kind::Message, None, &b"a Welcome"[..])
    );
    let me: Me = newcomer.client.get("/v2/me").await.ok();
    assert_eq!(me.teams.len(), 1);
    assert_eq!(
        (&me.teams[0].team, me.teams[0].role),
        (&admin.team, Role::Member)
    );
    assert_eq!(
        mine(&newcomer).await,
        [(r.id.clone(), RequestState::Accepted)]
    );
    assert!(list(&admin).await.ok().requests.is_empty());
    // Once.
    let (_, p) = accept(&admin, &r.id, 2, b"add", Role::Member)
        .await
        .refused();
    assert_eq!(p.error, "no_request");
    assert_eq!(stream().await, 3);

    // The team is full: the membership is refused, and the commit with it.
    let third = s.new_account().await;
    let r = request(lookup);
    ask(&third, &admin.team, &r).await.ok();
    let (status, p) = accept(&admin, &r.id, 2, b"add", Role::Member)
        .await
        .refused();
    assert_eq!(
        (status, p.error.as_str()),
        (StatusCode::FORBIDDEN, "too_many")
    );
    assert_eq!((stream().await, in_team().await), (3, 2));
    admin.commit(2, b"the epoch is free").await.ok();
    s.finish().await;
}

async fn a_request_is_refused_taken_back_or_its_account_blocked(b: Backend) {
    let s = TestServer::start(&b).await;
    let (admin, lookup) = team_with_code(&s).await;
    let newcomer = s.new_account().await;
    let r = request(lookup);
    ask(&newcomer, &admin.team, &r).await.ok();
    assert_eq!(
        refuse(&admin, &r.id, RequestRefuse::default()).await,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        mine(&newcomer).await,
        [(r.id.clone(), RequestState::Refused)]
    );
    assert_eq!(
        refuse(&admin, &r.id, RequestRefuse::default()).await,
        StatusCode::CONFLICT
    );
    // Refused is not blocked: they ask again, then change their mind.
    let again = request(lookup);
    ask(&newcomer, &admin.team, &again).await.ok();
    let stranger = s.new_account().await;
    assert_eq!(
        cancel(&stranger, &admin.team, &again.id).await,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        cancel(&newcomer, &admin.team, &again.id).await,
        StatusCode::NO_CONTENT
    );
    assert!(list(&admin).await.ok().requests.is_empty());
    assert!(mine(&newcomer).await.is_empty());
    // Blocked: this team no more, another one as before.
    let last = request(lookup);
    ask(&newcomer, &admin.team, &last).await.ok();
    let block = RequestRefuse {
        block: true,
        mac_failed: false,
    };
    assert_eq!(
        refuse(&admin, &last.id, block).await,
        StatusCode::NO_CONTENT
    );
    let (status, p) = ask(&newcomer, &admin.team, &request(lookup))
        .await
        .refused();
    assert_eq!(
        (status, p.error.as_str()),
        (StatusCode::FORBIDDEN, "blocked")
    );
    let (other, theirs) = team_with_code(&s).await;
    ask(&newcomer, &other.team, &request(theirs)).await.ok();
    s.finish().await;
}

/// §8.2: `POST /v2/teams/{A}/requests` with the lookup of B's code.
async fn a_request_with_the_code_of_b_never_reaches_a(b: Backend) {
    let s = TestServer::start(&b).await;
    let (a, of_a) = team_with_code(&s).await;
    let (other, of_b) = team_with_code(&s).await;
    let newcomer = s.new_account().await;
    let unknown: [u8; 16] = random();
    for (team, lookup) in [
        (a.team.clone(), of_b),
        (other.team.clone(), of_a),
        (a.team.clone(), unknown),
        (unknown.to_vec(), of_a),
    ] {
        let (status, p) = ask(&newcomer, &team, &request(lookup)).await.refused();
        assert_eq!(
            (status, p.error.as_str()),
            (StatusCode::NOT_FOUND, "not_found")
        );
    }
    assert!(list(&a).await.ok().requests.is_empty());
    assert!(list(&other).await.ok().requests.is_empty());
    // B's administrator does not read, refuse nor accept a request of A, in A's path or in B's.
    let r = request(of_a);
    ask(&newcomer, &a.team, &r).await.ok();
    let on_a = other.on(&a.team);
    assert_eq!(list(&on_a).await.refused().0, StatusCode::NOT_FOUND);
    assert_eq!(
        refuse(&on_a, &r.id, RequestRefuse::default()).await,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        refuse(&other, &r.id, RequestRefuse::default()).await,
        StatusCode::CONFLICT
    );
    assert_eq!(
        accept(&other, &r.id, 0, b"add", Role::Admin)
            .await
            .refused()
            .1
            .error,
        "no_request"
    );
    assert_eq!(list(&a).await.ok().requests.len(), 1);
    // A code replaced: no request under it any more; those already there still wait.
    set_code(&a, random()).await;
    let late = s.new_account().await;
    assert_eq!(
        ask(&late, &a.team, &request(of_a)).await.refused().0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(list(&a).await.ok().requests.len(), 1);
    s.finish().await;
}

/// The route let them through, then their place or their role ended before the entry's transaction (ESC-917): the entry is
/// refused there too, and the request still waits for another administrator.
async fn an_administrator_out_meanwhile_lets_no_one_in(b: Backend) {
    let s = TestServer::start(&b).await;
    let (admin, lookup) = team_with_code(&s).await;
    let (gone, demoted) = (s.add_device(&admin).await, s.add_device(&admin).await);
    let set = |d: &Device, role: Role| {
        let path = format!("/v2/teams/:t/devices/{}/role", d.id_hex());
        let client = admin.client.clone();
        async move {
            let said = client
                .sent(Method::POST, &path, &RoleRequest { role })
                .await;
            assert_eq!(said.0, StatusCode::NO_CONTENT);
        }
    };
    for d in [&gone, &demoted] {
        set(d, Role::Admin).await;
    }
    let newcomer = s.new_account().await;
    let r = request(lookup);
    ask(&newcomer, &admin.team, &r).await.ok();
    assert_eq!(admin.revoke(&gone).await, StatusCode::NO_CONTENT);
    set(&demoted, Role::Member).await;

    let app = s.server.app();
    let id = |b: &[u8]| -> escouade_team_server::util::Id { b.try_into().unwrap() };
    let team = id(&admin.team);
    let enter = |by: &Device| {
        let entrance = escouade_team_server::db::Entrance {
            by: id(&by.id),
            epoch: 0,
            commit: b"add".to_vec(),
            welcome: b"welcome".to_vec(),
            role: Role::Admin,
        };
        let page = escouade_team_server::db::Page {
            entries: 10,
            bytes: 1 << 20,
        };
        let (app, request) = (app.clone(), id(&r.id));
        async move {
            app.store
                .accept_request(team, request, entrance, now(), app.quotas(), page)
                .await
        }
    };
    for by in [&gone, &demoted, &newcomer] {
        assert!(matches!(enter(by).await, Err(StoreError::NotAdmin)));
    }
    // Nothing of it was kept.
    assert!(admin.read_team(0).await.entries.is_empty());
    assert_eq!(list(&admin).await.ok().requests.len(), 1);
    assert!(mine(&newcomer)
        .await
        .iter()
        .all(|(_, state)| *state == RequestState::Waiting));
    assert!(enter(&admin).await.is_ok());
    assert!(list(&admin).await.ok().requests.is_empty());
    s.finish().await;
}

async fn a_request_waits_seven_days_at_most(b: Backend) {
    let s = TestServer::start(&b).await;
    let (admin, lookup) = team_with_code(&s).await;
    let newcomer = s.new_account().await;
    let r = request(lookup);
    let at = ask(&newcomer, &admin.team, &r).await.ok().at;
    let store = &s.server.app().store;
    let (team, id, device) = (
        admin.team.as_slice().try_into().unwrap(),
        r.id.as_slice().try_into().unwrap(),
        newcomer.id.as_slice().try_into().unwrap(),
    );
    let over = at + REQUEST_SECS;
    assert_eq!(store.requests(team, over - 1).await.unwrap().len(), 1);
    assert!(store.requests(team, over).await.unwrap().is_empty());
    assert!(store.requests_of(device, over).await.unwrap().is_empty());
    assert!(store
        .refuse_request(team, id, false, over)
        .await
        .unwrap()
        .is_none());
    let entrance = escouade_team_server::db::Entrance {
        by: admin.id.as_slice().try_into().unwrap(),
        epoch: 0,
        commit: b"add".to_vec(),
        welcome: b"welcome".to_vec(),
        role: Role::Member,
    };
    let (quotas, page) = (
        escouade_team_server::db::Quotas {
            team_bytes: 1 << 20,
            commit_bytes: 1 << 20,
            devices: 10,
            projects: 10,
        },
        escouade_team_server::db::Page {
            entries: 10,
            bytes: 1 << 20,
        },
    );
    assert!(matches!(
        store
            .accept_request(team, id, entrance, over, quotas, page)
            .await,
        Err(StoreError::NoRequest)
    ));
    assert!(admin.read_team(0).await.entries.is_empty());
    s.finish().await;
}

async fn a_request_counts_in_the_quota_until_it_is_answered(b: Backend) {
    let s = TestServer::start(&b).await;
    let (admin, lookup) = team_with_code(&s).await;
    let newcomer = s.new_account().await;
    let used = || async {
        let u: Usage = admin.client.get("/v2/teams/:t/files/usage").await.ok();
        u.used
    };
    let before = used().await;
    let r = request(lookup);
    let size = (r.key_package.len() + r.intro.len() + r.mac.len()) as u64;
    ask(&newcomer, &admin.team, &r).await.ok();
    assert_eq!(used().await, before + size);
    ask(&newcomer, &admin.team, &request(lookup)).await.ok();
    assert_eq!(used().await, before + size, "the one before left");
    let id = list(&admin).await.ok().requests[0].id.clone();
    refuse(&admin, &id, RequestRefuse::default()).await;
    assert_eq!(used().await, before);
    let r = request(lookup);
    ask(&newcomer, &admin.team, &r).await.ok();
    cancel(&newcomer, &admin.team, &r.id).await;
    assert_eq!(used().await, before);
    s.finish().await;
}

async fn the_administrators_and_the_device_that_asked_hear_it_live(b: Backend) {
    let s = TestServer::start(&b).await;
    let (admin, lookup) = team_with_code(&s).await;
    let member = s.add_device(&admin).await;
    let newcomer = s.new_account().await;
    let mut admin_live = admin.live(&s).await;
    let mut member_live = member.live(&s).await;
    let mut newcomer_live = newcomer.live(&s).await;
    // The administrator's and the member's listen to the team; the newcomer's to no team yet.
    s.listened(&[(&admin.team, 2)]).await;

    let r = request(lookup);
    ask(&newcomer, &admin.team, &r).await.ok();
    let f = admin_live.frame().await;
    assert_eq!((f.stream.as_str(), &f.team), ("request", &admin.team));
    refuse(&admin, &r.id, RequestRefuse::default()).await;
    assert_eq!(admin_live.frame().await.stream, "request");
    let f = newcomer_live.frame().await;
    assert_eq!((f.stream.as_str(), &f.team), ("request", &admin.team));
    assert!(f.entry.is_none() && f.project.is_none());
    assert!(
        member_live.next(Duration::from_millis(300)).await.is_none(),
        "a member hears nothing of the requests"
    );

    let r = request(lookup);
    ask(&newcomer, &admin.team, &r).await.ok();
    admin_live.frame().await;
    accept(&admin, &r.id, 0, b"add", Role::Member).await.ok();
    let heard: Vec<String> = [
        member_live.frame().await.stream,
        member_live.frame().await.stream,
    ]
    .into();
    assert_eq!(heard, ["team", "team"]);
    // Answered, and in: what it hears from now on is the team's.
    while newcomer_live.frame().await.stream != "request" {}
    admin.message(b"hello").await;
    loop {
        let f = newcomer_live.frame().await;
        if f.entry.is_some_and(|e| e.payload == b"hello") {
            break;
        }
    }
    s.finish().await;
}

async fn the_audit_says_the_requests_in_opaque_ids(b: Backend) {
    let s = TestServer::start_with(&b, |c| {
        c.audit.file = Some(c.data.join("out").join("audit.jsonl"));
    })
    .await;
    let (admin, lookup) = team_with_code(&s).await;
    let key = SigningKey::from_bytes(&random::<32>());
    let made: Answer<AccountMade> = s
        .client()
        .post(
            "/v2/accounts",
            &AccountAsk {
                public_key: key.verifying_key().to_bytes().to_vec(),
                lookup: lookup.to_vec(),
            },
        )
        .await;
    let made = made.ok();
    let mut newcomer = Device {
        key,
        id: made.device,
        team: Vec::new(),
        account: made.account,
        client: s.client(),
    };
    newcomer.sign_in().await.unwrap();
    let (forged, blocked, entered) = (request(lookup), request(lookup), request(lookup));
    ask(&newcomer, &admin.team, &forged).await.ok();
    let false_link = RequestRefuse {
        block: false,
        mac_failed: true,
    };
    refuse(&admin, &forged.id, false_link).await;
    ask(&newcomer, &admin.team, &entered).await.ok();
    for _ in 0..2 {
        accept(&admin, &entered.id, 0, b"add", Role::Member)
            .await
            .ok();
    }
    let other = s.new_account().await;
    ask(&other, &admin.team, &blocked).await.ok();
    let block = RequestRefuse {
        block: true,
        mac_failed: false,
    };
    refuse(&admin, &blocked.id, block).await;

    s.server.app().audit.flush();
    let text = std::fs::read_to_string(s.dir.path().join("out").join("audit.jsonl")).unwrap();
    let records: Vec<Value> = text
        .lines()
        .map(|l| {
            escouade_audit::Record::from_line(l).unwrap_or_else(|e| panic!("{e}: {l}"));
            serde_json::from_str(l).unwrap()
        })
        .collect();
    let of =
        |event: &str| -> Vec<&Value> { records.iter().filter(|r| r["event"] == event).collect() };
    assert_eq!(of("account.created").len(), 1);
    assert_eq!(
        of("account.created")[0]["target"]["account"],
        hex::encode(&newcomer.account)
    );
    assert_eq!(of("join.requested").len(), 3);
    let failed = of("join.mac_failed");
    assert_eq!(failed.len(), 1);
    assert_eq!(failed[0]["target"]["request"], hex::encode(&forged.id));
    assert_eq!(failed[0]["actor"]["device"], admin.id_hex());
    // The entry sent again is the one there: one entry in the audit.
    let accepted = of("join.accepted");
    assert_eq!(accepted.len(), 1);
    assert_eq!(accepted[0]["target"]["device"], newcomer.id_hex());
    assert_eq!(accepted[0]["detail"]["role"], "member");
    assert_eq!(of("join.refused").len(), 1);
    assert_eq!(
        of("account.blocked")[0]["target"]["account"],
        hex::encode(&other.account)
    );
    // Never the lookup, nor what the newcomer sent.
    for secret in [
        hex::encode(lookup),
        "a sealed presentation".into(),
        hex::encode(b"a sealed presentation"),
    ] {
        assert!(!text.contains(&secret));
    }
    s.finish().await;
}
