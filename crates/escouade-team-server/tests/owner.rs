//! MT-2 (`docs/TEAM-MULTI.md` §3.2, §5, §9, §14) on SQLite and on PostgreSQL: a new team server taken without a console,
//! by the owner's key inscribed (`ESCOUADE_OWNER`, the challenge of §5.2 signed) or by the claim code of its log; the
//! refusals (another key, a replay on another server or the other kind, another address, a server taken already); the
//! owner's recovery; the policy (M1-C, M2-A) and the quotas (M8-C); the operators; a team suspended and erased.

#[macro_use]
mod common;

use common::*;
use ed25519_dalek::SigningKey;
use escouade_cert::claim::{self as c, OwnerKey};
use escouade_cert::WellKnown;
use escouade_team_server::claim::wire::*;
use escouade_team_server::db::Creators;
use escouade_team_server::server::wire::*;
use escouade_team_server::util::random;
use reqwest::{Method, StatusCode};

both!(
    the_owner_s_key_alone_takes_the_server_once,
    a_signature_is_replayed_neither_on_another_server_nor_on_the_other_kind,
    the_claim_code_of_the_log_takes_the_server_within_its_bounds,
    a_stranger_s_wrong_codes_never_refuse_the_owner_s_right_one,
    the_challenges_strangers_ask_for_never_take_the_owner_s_place,
    the_owner_s_recovery_by_a_changed_key_and_a_restart,
    no_route_makes_an_account_without_a_gesture,
    the_policy_and_the_quotas_of_the_server,
    the_operators_suspend_and_erase_a_team,
);

const OWNER: [u8; 32] = [7; 32];

async fn well_known(s: &TestServer) -> WellKnown {
    let r = s
        .client()
        .http
        .get(format!("{}/.well-known/escouade", s.base))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    WellKnown::read(&r.bytes().await.unwrap()).unwrap()
}

async fn challenge(s: &TestServer) -> Answer<ClaimChallenge> {
    s.client()
        .post("/v2/claim/challenge", &ciborium::Value::Map(Vec::new()))
        .await
}

/// The claim of `device_key` by the owner's key `seed`: the message signed as the client signs it.
fn signed(
    seed: &[u8; 32],
    kind: &str,
    address: &str,
    ch: &ClaimChallenge,
    device_key: &SigningKey,
) -> ServerClaimRequest {
    let public_key = device_key.verifying_key().to_bytes();
    let m = c::message(
        kind,
        address,
        &hex::encode(&ch.server),
        &hex::encode(&ch.challenge),
        ch.fingerprint.as_ref().map(hex::encode).as_deref(),
        &[&hex::encode(public_key)],
    );
    ServerClaimRequest {
        address: address.to_string(),
        public_key: public_key.to_vec(),
        challenge: Some(ch.challenge.clone()),
        signature: Some(c::sign(seed, &m).to_vec()),
        ..Default::default()
    }
}

async fn claim(s: &TestServer, req: &ServerClaimRequest) -> Answer<Claimed> {
    s.client().post("/v2/claim", req).await
}

fn with_owner(seed: [u8; 32]) -> impl FnOnce(&mut escouade_team_server::config::Config) {
    move |c| c.claim.owner = Some(OwnerKey::of_seed(&seed))
}

async fn signed_in(s: &TestServer, key: SigningKey, claimed: &Claimed) -> Device {
    let mut d = Device {
        key,
        id: claimed.device.clone(),
        team: Vec::new(),
        account: claimed.account.clone(),
        client: s.client(),
    };
    d.sign_in().await.unwrap();
    d
}

/// P4: the server says it waits for this key (no secret), gives a challenge, takes the key's signature alone, then
/// is taken by no way any more.
async fn the_owner_s_key_alone_takes_the_server_once(b: Backend) {
    let s = TestServer::start_with(&b, with_owner(OWNER)).await;
    let wk = well_known(&s).await;
    assert_eq!(wk.escouade, "team");
    assert_eq!(wk.claimable, Some(true));
    assert_eq!(wk.owner, Some(OwnerKey::of_seed(&OWNER).line()));
    assert!(wk.features.iter().any(|f| f == "claim"));
    // No claim code with an owner's key: the log says the key it waits for.
    assert!(s.claim_code().is_none());
    assert!(s.server.claim_line().unwrap().contains("ESCOUADE_OWNER"));

    let device = SigningKey::from_bytes(&random::<32>());
    // Another key: refused, and the challenge spent.
    let ch = challenge(&s).await.ok();
    assert_eq!(ch.kind, "team");
    let (status, p) = claim(&s, &signed(&[8; 32], "team", &s.base, &ch, &device))
        .await
        .refused();
    assert_eq!(
        (status, p.error.as_str()),
        (StatusCode::FORBIDDEN, "signature")
    );
    let (status, p) = claim(&s, &signed(&OWNER, "team", &s.base, &ch, &device))
        .await
        .refused();
    assert_eq!(
        (status, p.error.as_str()),
        (StatusCode::FORBIDDEN, "challenge")
    );
    // A signature of another device's key: not this one's.
    let ch = challenge(&s).await.ok();
    let mut req = signed(&OWNER, "team", &s.base, &ch, &device);
    req.public_key = SigningKey::from_bytes(&random::<32>())
        .verifying_key()
        .to_bytes()
        .to_vec();
    assert_eq!(claim(&s, &req).await.refused().1.error, "signature");
    // An address that is not the one reached.
    let ch = challenge(&s).await.ok();
    let other = "https://team.example.org";
    let (status, p) = claim(&s, &signed(&OWNER, "team", other, &ch, &device))
        .await
        .refused();
    assert_eq!(
        (status, p.error.as_str()),
        (StatusCode::BAD_REQUEST, "address")
    );
    // A code, on a server that waits for a key: refused.
    let req = ServerClaimRequest {
        address: s.base.clone(),
        public_key: device.verifying_key().to_bytes().to_vec(),
        code: Some("H4NQ-7X2K-PM".into()),
        ..Default::default()
    };
    assert_eq!(claim(&s, &req).await.refused().1.error, "way");

    // The owner's key: taken; the device signs in and is the owner.
    let ch = challenge(&s).await.ok();
    assert_eq!(hex::encode(&ch.server).len(), 32);
    assert!(
        ch.fingerprint.is_none() && ch.mac.is_none(),
        "http on the loopback"
    );
    let claimed = claim(&s, &signed(&OWNER, "team", &s.base, &ch, &device))
        .await
        .ok();
    assert_eq!(claimed.server, ch.server);
    let owner = signed_in(&s, device.clone(), &claimed).await;
    let roles: Roles = owner.client.get("/v2/server/roles").await.ok();
    assert_eq!(roles.you, escouade_team_server::db::ServerRole::Owner);
    assert_eq!(roles.roles.len(), 1);
    assert_eq!(roles.roles[0].account, claimed.account);
    // It entered no team by it.
    let me: escouade_team_server::api::wire::Me = owner.client.get("/v2/me").await.ok();
    assert!(me.teams.is_empty());

    // Taken: no way takes it again, and it says so.
    let wk = well_known(&s).await;
    assert_eq!((wk.claimable, wk.owner), (Some(false), None));
    assert!(s.server.claim_line().is_none());
    let (status, p) = challenge(&s).await.refused();
    assert_eq!((status, p.error.as_str()), (StatusCode::CONFLICT, "taken"));
    let other_device = SigningKey::from_bytes(&random::<32>());
    let fake = ClaimChallenge {
        kind: "team".into(),
        server: ch.server.clone(),
        challenge: random::<32>().to_vec(),
        expires_in: 0,
        fingerprint: None,
        mac: None,
        setup_mac: None,
    };
    let (status, p) = claim(&s, &signed(&OWNER, "team", &s.base, &fake, &other_device))
        .await
        .refused();
    assert_eq!((status, p.error.as_str()), (StatusCode::CONFLICT, "taken"));
    // Its restart with the same key: still taken (no recovery without a changed key).
    let s = s.restart(|_| {}).await;
    assert_eq!(well_known(&s).await.claimable, Some(false));
    assert_eq!(challenge(&s).await.refused().1.error, "taken");
    s.finish().await;
}

/// §5.2: what the owner's key signs carries the server's id and the kind: a signature for one server is refused by
/// another awaiting the same key, and a signature of the kind `run` by a team server.
async fn a_signature_is_replayed_neither_on_another_server_nor_on_the_other_kind(b: Backend) {
    let one = TestServer::start_with(&b, with_owner(OWNER)).await;
    let two = TestServer::start_with(&b, with_owner(OWNER)).await;
    let device = SigningKey::from_bytes(&random::<32>());
    let ch_one = challenge(&one).await.ok();
    let ch_two = challenge(&two).await.ok();
    assert_ne!(ch_one.server, ch_two.server, "each server its own id");
    // Signed for the first server (its id), sent to the second with the second's challenge.
    let mut replay = signed(&OWNER, "team", &two.base, &ch_one, &device);
    replay.challenge = Some(ch_two.challenge.clone());
    assert_eq!(claim(&two, &replay).await.refused().1.error, "signature");
    // The other kind: a signature of `run` for this very challenge.
    let ch_two = challenge(&two).await.ok();
    let as_run = signed(&OWNER, "run", &two.base, &ch_two, &device);
    assert_eq!(claim(&two, &as_run).await.refused().1.error, "signature");
    // The first takes its own, once.
    claim(&one, &signed(&OWNER, "team", &one.base, &ch_one, &device))
        .await
        .ok();
    one.finish().await;
    two.finish().await;
}

/// ESC-971: the tries of the claim code are counted by source (the address, the client a declared proxy forwards): a
/// stranger's wrong code never makes the owner's right one refused, within the same minute.
async fn a_stranger_s_wrong_codes_never_refuse_the_owner_s_right_one(b: Backend) {
    let s = TestServer::start_with(&b, |c| c.trust_proxy = true).await;
    let code = s.claim_code().unwrap();
    let wrong = if code.starts_with('A') {
        "BBBBBBBBBB"
    } else {
        "AAAAAAAAAA"
    };
    let key = SigningKey::from_bytes(&random::<32>());
    let try_from = |from: &'static str, code: &str| {
        let client = s.client();
        let req = ServerClaimRequest {
            address: s.base.clone(),
            public_key: key.verifying_key().to_bytes().to_vec(),
            code: Some(code.into()),
            ..Default::default()
        };
        async move {
            client
                .request(Method::POST, "/v2/claim")
                .header("x-forwarded-for", from)
                .header("content-type", "application/cbor")
                .body(escouade_team_server::transport::cbor::encode(&req))
                .send()
                .await
                .unwrap()
                .status()
        }
    };
    let stranger = "203.0.113.9";
    assert_eq!(try_from(stranger, wrong).await, StatusCode::FORBIDDEN);
    // The stranger's next try waits its minute: its own, not the owner's.
    assert_eq!(
        try_from(stranger, &code).await,
        StatusCode::TOO_MANY_REQUESTS
    );
    assert_eq!(try_from("198.51.100.7", &code).await, StatusCode::OK);
    assert_eq!(well_known(&s).await.claimable, Some(false));
    s.finish().await;
}

/// ESC-971: the challenges of the owner's key that wait are bounded by source, under a wide ceiling of all sources: the
/// challenges strangers ask for never take the owner's place.
async fn the_challenges_strangers_ask_for_never_take_the_owner_s_place(b: Backend) {
    let s = TestServer::start_with(&b, |c| {
        c.trust_proxy = true;
        with_owner(OWNER)(c);
    })
    .await;
    let ask_from = |from: String| {
        let client = s.client();
        async move {
            let r = client
                .request(Method::POST, "/v2/claim/challenge")
                .header("x-forwarded-for", from)
                .header("content-type", "application/cbor")
                .body(escouade_team_server::transport::cbor::encode(
                    &ciborium::Value::Map(Vec::new()),
                ))
                .send()
                .await
                .unwrap();
            let status = r.status();
            let bytes = r.bytes().await.unwrap();
            let ch = status.is_success().then(|| {
                escouade_team_server::transport::cbor::decode::<ClaimChallenge>(&bytes).unwrap()
            });
            (status, ch)
        }
    };
    // Many strangers, a challenge each: more than the few one source may hold, far less than the ceiling.
    for i in 0..40 {
        let (status, _) = ask_from(format!("203.0.113.{i}")).await;
        assert_eq!(status, StatusCode::OK, "stranger {i}");
    }
    // One source holds a few at once, no more.
    for _ in 0..escouade_team_server::claim::CHALLENGES_PER_SOURCE {
        assert_eq!(ask_from("203.0.113.200".into()).await.0, StatusCode::OK);
    }
    assert_eq!(
        ask_from("203.0.113.200".into()).await.0,
        StatusCode::TOO_MANY_REQUESTS
    );
    // The owner still gets one, and takes the server with it.
    let (status, ch) = ask_from("198.51.100.7".into()).await;
    assert_eq!(status, StatusCode::OK);
    let device = SigningKey::from_bytes(&random::<32>());
    claim(&s, &signed(&OWNER, "team", &s.base, &ch.unwrap(), &device))
        .await
        .ok();
    assert_eq!(well_known(&s).await.claimable, Some(false));
    s.finish().await;
}

/// P5: without `ESCOUADE_OWNER`, a claim code of 10 letters in the log at each start; a wrong one refused, a second
/// try within the minute not even read; the right one takes the server, then no code is shown any more.
async fn the_claim_code_of_the_log_takes_the_server_within_its_bounds(b: Backend) {
    let s = TestServer::start(&b).await;
    let wk = well_known(&s).await;
    assert_eq!((wk.claimable, wk.owner), (Some(true), None));
    let line = s.server.claim_line().unwrap();
    assert!(line.starts_with("Code de prise : "), "{line}");
    let code = s.claim_code().unwrap();
    assert_eq!(code.len(), c::CODE_LETTERS);
    // A server that waits for a code gives no challenge.
    assert_eq!(challenge(&s).await.refused().1.error, "no_owner_key");
    let key = SigningKey::from_bytes(&random::<32>());
    let wrong = if code.starts_with('A') {
        "BBBBBBBBBB"
    } else {
        "AAAAAAAAAA"
    };
    let req = |code: &str| ServerClaimRequest {
        address: s.base.clone(),
        public_key: key.verifying_key().to_bytes().to_vec(),
        code: Some(code.into()),
        ..Default::default()
    };
    let (status, p) = claim(&s, &req(wrong)).await.refused();
    assert_eq!((status, p.error.as_str()), (StatusCode::FORBIDDEN, "code"));
    // One try a minute: the right code, at once, is not even read.
    let (status, p) = claim(&s, &req(&code)).await.refused();
    assert_eq!(
        (status, p.error.as_str()),
        (StatusCode::TOO_MANY_REQUESTS, "wait")
    );
    // The code changes at each start, until the server is taken.
    let s = s.restart(|_| {}).await;
    let again = s.claim_code().unwrap();
    // The whole line of the log, pasted: its code is read.
    let line = s.server.claim_line().unwrap();
    let claimed = claim(
        &s,
        &ServerClaimRequest {
            address: s.base.clone(),
            public_key: key.verifying_key().to_bytes().to_vec(),
            code: Some(line),
            ..Default::default()
        },
    )
    .await
    .ok();
    let _ = again;
    let owner = signed_in(&s, key, &claimed).await;
    let roles: Roles = owner.client.get("/v2/server/roles").await.ok();
    assert_eq!(roles.you, escouade_team_server::db::ServerRole::Owner);
    assert!(s.claim_code().is_none());
    assert_eq!(well_known(&s).await.claimable, Some(false));
    let other = SigningKey::from_bytes(&random::<32>());
    let (status, p) = claim(
        &s,
        &ServerClaimRequest {
            address: s.base.clone(),
            public_key: other.verifying_key().to_bytes().to_vec(),
            code: Some("AAAAAAAAAA".into()),
            ..Default::default()
        },
    )
    .await
    .refused();
    assert_eq!((status, p.error.as_str()), (StatusCode::CONFLICT, "taken"));
    // Restarted, taken: no code in its log.
    let s = s.restart(|_| {}).await;
    assert!(s.server.claim_line().is_none());
    s.finish().await;
}

/// §5.2: the owner who lost every device changes `ESCOUADE_OWNER` and restarts: the new key alone takes the server
/// again, and the owner of before is an owner no more.
async fn the_owner_s_recovery_by_a_changed_key_and_a_restart(b: Backend) {
    let s = TestServer::start_with(&b, with_owner(OWNER)).await;
    let first = SigningKey::from_bytes(&random::<32>());
    let ch = challenge(&s).await.ok();
    let claimed = claim(&s, &signed(&OWNER, "team", &s.base, &ch, &first))
        .await
        .ok();
    let old_owner_account = claimed.account.clone();
    let mut old = signed_in(&s, first, &claimed).await;
    let operator = s.new_account().await;
    s.name_operator(&old, &operator.account).await;

    let new_seed = [9u8; 32];
    let s = s.restart(with_owner(new_seed)).await;
    let wk = well_known(&s).await;
    assert_eq!(wk.claimable, Some(true));
    assert_eq!(wk.owner, Some(OwnerKey::of_seed(&new_seed).line()));
    let second = SigningKey::from_bytes(&random::<32>());
    // The old key no more.
    let ch = challenge(&s).await.ok();
    assert_eq!(
        claim(&s, &signed(&OWNER, "team", &s.base, &ch, &second))
            .await
            .refused()
            .1
            .error,
        "signature"
    );
    let ch = challenge(&s).await.ok();
    let claimed = claim(&s, &signed(&new_seed, "team", &s.base, &ch, &second))
        .await
        .ok();
    assert_ne!(claimed.account, old_owner_account);
    let owner = signed_in(&s, second, &claimed).await;
    let roles: Roles = owner.client.get("/v2/server/roles").await.ok();
    assert_eq!(roles.you, escouade_team_server::db::ServerRole::Owner);
    // The operator stays one; the owner of before is none.
    assert!(roles.roles.iter().any(|r| r.account == operator.account
        && r.role == escouade_team_server::db::ServerRole::Operator));
    assert!(!roles.roles.iter().any(|r| r.account == old_owner_account));
    old.client = s.client();
    old.sign_in().await.unwrap();
    let (status, p) = old.client.get::<Roles>("/v2/server/roles").await.refused();
    assert_eq!(
        (status, p.error.as_str()),
        (StatusCode::FORBIDDEN, "not_operator")
    );
    // Restarted with that key: taken, no recovery again.
    let s = s.restart(|_| {}).await;
    assert_eq!(well_known(&s).await.claimable, Some(false));
    s.finish().await;
}

/// M2-A: an account is born of a gesture that needs it alone: a token that is none, or a claim of a server taken,
/// makes none.
async fn no_route_makes_an_account_without_a_gesture(b: Backend) {
    let s = TestServer::start(&b).await;
    let accounts = || async { s.server.app().store.counts().await.unwrap().accounts };
    let before = accounts().await;
    let key = SigningKey::from_bytes(&random::<32>());
    let (status, _) = s
        .client()
        .post::<_, escouade_team_server::api::wire::EnrollResponse>(
            "/v2/enroll",
            &escouade_team_server::api::wire::EnrollRequest {
                token: "not a token".into(),
                public_key: key.verifying_key().to_bytes().to_vec(),
            },
        )
        .await
        .refused();
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(accounts().await, before);
    let _owner = s.claim_owner().await;
    assert_eq!(accounts().await, before + 1, "the claim makes the owner's");
    let (status, _) = claim(
        &s,
        &ServerClaimRequest {
            address: s.base.clone(),
            public_key: key.verifying_key().to_bytes().to_vec(),
            code: Some("AAAAAAAAAA".into()),
            ..Default::default()
        },
    )
    .await
    .refused();
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(accounts().await, before + 1);
    s.finish().await;
}

async fn put_policy(owner: &Device, p: &PolicyWire) -> Answer<PolicyWire> {
    owner.client.put("/v2/server/policy", p).await
}

/// M8-C: a quota per team (the policy's, or its own), the server's ceiling over every team together; the policy kept
/// in the base across a restart.
async fn the_policy_and_the_quotas_of_the_server(b: Backend) {
    let s = TestServer::start_with(&b, |c| c.limits.team_quota = 1 << 20).await;
    let owner = s.claim_owner().await;
    let p: PolicyWire = owner.client.get("/v2/server/policy").await.ok();
    assert_eq!(p.creators, Creators::Allowed, "closed by default (M1-C)");
    assert_eq!(p.team_bytes, 1 << 20, "the configuration's");
    assert_eq!(
        (p.server_bytes, p.max_teams, p.teams_per_account),
        (0, 0, 3)
    );
    // Bounds.
    let mut bad = p.clone();
    bad.team_bytes = 0;
    assert_eq!(put_policy(&owner, &bad).await.refused().1.error, "bad_size");
    bad = p.clone();
    bad.teams_per_account = 0;
    assert_eq!(put_policy(&owner, &bad).await.refused().1.error, "bad_size");

    let mut set = p.clone();
    set.team_bytes = 64 << 10;
    set.server_bytes = 100 << 10;
    let after = put_policy(&owner, &set).await.ok();
    assert_eq!(
        (after.team_bytes, after.server_bytes),
        (64 << 10, 100 << 10)
    );
    let a = s.new_team().await;
    let other = s.new_team().await;
    // A: the policy's quota.
    assert_eq!(
        a.put_file(&random(), vec![1; 60 << 10]).await,
        StatusCode::CREATED
    );
    assert_eq!(
        a.put_file(&random(), vec![1; 8 << 10]).await,
        StatusCode::INSUFFICIENT_STORAGE
    );
    // B: its own quota, larger, but the server's ceiling over both.
    let r = owner
        .client
        .request(
            Method::PUT,
            &format!("/v2/server/teams/{}/quota", other.team_hex()),
        )
        .header("content-type", "application/cbor")
        .body(escouade_team_server::transport::cbor::encode(&TeamQuota {
            quota: Some(200 << 10),
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::NO_CONTENT);
    assert_eq!(
        other.put_file(&random(), vec![1; 30 << 10]).await,
        StatusCode::CREATED
    );
    assert_eq!(
        other.put_file(&random(), vec![1; 20 << 10]).await,
        StatusCode::INSUFFICIENT_STORAGE,
        "60 + 30 + 20 KiB over the server's 100"
    );
    let p: PolicyWire = owner.client.get("/v2/server/policy").await.ok();
    assert!(p.used_bytes >= 90 << 10, "{}", p.used_bytes);
    assert_eq!(p.teams, 2);
    let teams: Teams = owner.client.get("/v2/server/teams").await.ok();
    let b_row = teams.teams.iter().find(|t| t.id == other.team).unwrap();
    assert_eq!(b_row.quota, Some(200 << 10));
    // Kept in the base: the same after a restart.
    let s = s.restart(|_| {}).await;
    let mut owner = owner;
    owner.client = s.client();
    owner.sign_in().await.unwrap();
    let p: PolicyWire = owner.client.get("/v2/server/policy").await.ok();
    assert_eq!((p.team_bytes, p.server_bytes), (64 << 10, 100 << 10));
    s.finish().await;
}

/// §3.2: the owner names operators (an operator names none); the operator lists the teams by ids and sizes, sets the
/// policy, suspends a team (its members told 403 `suspended`, nothing lost), resumes it, and erases one, its id typed.
async fn the_operators_suspend_and_erase_a_team(b: Backend) {
    let s = TestServer::start(&b).await;
    let owner = s.claim_owner().await;
    let a = s.new_team().await;
    let member = s.add_device(&a).await;
    let file = random::<16>();
    assert_eq!(a.put_file(&file, vec![5; 100]).await, StatusCode::CREATED);
    let operator = s.new_account().await;
    s.name_operator(&owner, &operator.account).await;
    // An operator names no operator, nor takes itself away.
    let third = s.new_account().await;
    let (status, p) = operator
        .client
        .post::<_, ciborium::Value>(
            "/v2/server/operators",
            &RoleChange {
                account: third.account.clone(),
                on: true,
            },
        )
        .await
        .refused();
    assert_eq!(
        (status, p.error.as_str()),
        (StatusCode::FORBIDDEN, "not_owner")
    );
    let roles: Roles = operator.client.get("/v2/server/roles").await.ok();
    assert_eq!(roles.you, escouade_team_server::db::ServerRole::Operator);

    // The list: ids, counts, sizes.
    let teams: Teams = operator.client.get("/v2/server/teams").await.ok();
    let row = teams.teams.iter().find(|t| t.id == a.team).unwrap();
    assert_eq!((row.accounts, row.devices), (2, 2));
    assert!(row.bytes >= 100);
    assert_eq!(row.created_by.as_deref(), Some(a.account.as_slice()));
    assert!(row.suspended_at.is_none());

    // Suspended: its members are told so; resumed, all is there.
    let path = format!("/v2/server/teams/{}/suspend", a.team_hex());
    let r = operator
        .client
        .request(Method::POST, &path)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::NO_CONTENT);
    for d in [&a, &member] {
        let (status, said) = d
            .client
            .status(Method::GET, "/v2/teams/:t/devices", None)
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        let p: Problem = ciborium::from_reader(&said[..]).unwrap();
        assert_eq!(p.error, "suspended");
    }
    let teams: Teams = owner.client.get("/v2/server/teams").await.ok();
    assert!(teams
        .teams
        .iter()
        .find(|t| t.id == a.team)
        .unwrap()
        .suspended_at
        .is_some());
    let path = format!("/v2/server/teams/{}/resume", a.team_hex());
    let r = owner
        .client
        .request(Method::POST, &path)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::NO_CONTENT);
    assert_eq!(a.get_file(&file).await, (StatusCode::OK, vec![5; 100]));

    // Erased: its id typed again, else refused.
    let erase = format!("/v2/server/teams/{}/erase", a.team_hex());
    let (status, p) = operator
        .client
        .post::<_, ciborium::Value>(
            &erase,
            &Erase {
                confirm: hex::encode(random::<16>()),
            },
        )
        .await
        .refused();
    assert_eq!(
        (status, p.error.as_str()),
        (StatusCode::BAD_REQUEST, "confirm")
    );
    let r = operator
        .client
        .request(Method::POST, &erase)
        .header("content-type", "application/cbor")
        .body(escouade_team_server::transport::cbor::encode(&Erase {
            confirm: a.team_hex().to_uppercase(),
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::NO_CONTENT);
    for d in [&a, &member] {
        assert_eq!(
            d.client
                .status(Method::GET, "/v2/teams/:t/devices", None)
                .await
                .0,
            StatusCode::NOT_FOUND
        );
    }
    let teams: Teams = owner.client.get("/v2/server/teams").await.ok();
    assert!(teams.teams.iter().all(|t| t.id != a.team));
    assert!(!s
        .server
        .app()
        .store
        .team_exists(a.team.as_slice().try_into().unwrap())
        .await
        .unwrap());
    // Its file is gone from the store.
    let team: [u8; 16] = a.team.as_slice().try_into().unwrap();
    assert!(s
        .server
        .app()
        .blobs
        .get(&team, &file)
        .await
        .unwrap()
        .is_none());
    // Again: no such team.
    let r = owner
        .client
        .request(Method::POST, &erase)
        .header("content-type", "application/cbor")
        .body(escouade_team_server::transport::cbor::encode(&Erase {
            confirm: a.team_hex(),
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::NOT_FOUND);
    // The accounts stay: the member signs in still.
    let me: escouade_team_server::api::wire::Me = member.client.get("/v2/me").await.ok();
    assert!(me.teams.is_empty());
    s.finish().await;
}
