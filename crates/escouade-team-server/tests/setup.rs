//! ESC-977 on SQLite and on PostgreSQL: a new team server taken by the setup key the user posed (`ESCOUADE_SETUP_KEY`,
//! a UUID v4), proved by the HMAC-SHA-256 under it of what binds the claim, never sent; `setup` said by
//! `/.well-known/escouade` while it waits, and no more once taken; a value that is no UUID v4, or beside
//! `ESCOUADE_OWNER`, left aside; a proof replayed on another address, kind, server or challenge refused; the tries
//! bounded by source. The keys are drawn by each test: none is written here.

#[macro_use]
mod common;

use common::*;
use ed25519_dalek::SigningKey;
use escouade_cert::claim::OwnerKey;
use escouade_cert::setup::{self, SetupKey};
use escouade_cert::WellKnown;
use escouade_team_server::claim::wire::*;
use escouade_team_server::server::wire::*;
use escouade_team_server::util::random;
use reqwest::{Method, StatusCode};

both!(
    the_setup_key_takes_a_new_server_once,
    a_proof_is_replayed_neither_on_another_address_nor_kind_nor_server_nor_challenge,
    a_value_that_is_no_uuid_v4_or_beside_an_owner_s_key_is_left_aside,
    the_tries_of_the_setup_key_are_bounded_by_source,
);

fn drawn() -> (String, SetupKey) {
    let text = setup::draw();
    let key = SetupKey::parse(&text).unwrap();
    (text, key)
}

fn with_setup(key: &SetupKey) -> impl FnOnce(&mut escouade_team_server::config::Config) {
    let key = key.clone();
    move |c| {
        c.trust_proxy = true;
        c.claim.setup = Some(key);
    }
}

async fn well_known(s: &TestServer) -> WellKnown {
    let r = s
        .client()
        .http
        .get(format!("{}/.well-known/escouade", s.base))
        .send()
        .await
        .unwrap();
    WellKnown::read(&r.bytes().await.unwrap()).unwrap()
}

fn says_setup(wk: &WellKnown) -> bool {
    wk.features.iter().any(|f| f == setup::FEATURE)
}

/// A request of `from` (a declared proxy forwards it): its status, and its answer or its problem's code.
async fn post_from<B: serde::Serialize, R: serde::de::DeserializeOwned>(
    s: &TestServer,
    from: &str,
    path: &str,
    body: &B,
) -> (StatusCode, Result<R, String>) {
    let r = s
        .client()
        .request(Method::POST, path)
        .header("x-forwarded-for", from)
        .header("content-type", "application/cbor")
        .body(escouade_team_server::transport::cbor::encode(body))
        .send()
        .await
        .unwrap();
    let status = r.status();
    let bytes = r.bytes().await.unwrap();
    if status.is_success() {
        (
            status,
            Ok(escouade_team_server::transport::cbor::decode::<R>(&bytes).unwrap()),
        )
    } else {
        #[derive(serde::Deserialize)]
        struct P {
            error: String,
        }
        let p: P = escouade_team_server::transport::cbor::decode(&bytes).unwrap();
        (status, Err(p.error))
    }
}

async fn challenge_from(s: &TestServer, from: &str) -> ClaimChallenge {
    let (status, ch) = post_from::<_, ClaimChallenge>(
        s,
        from,
        "/v2/claim/challenge",
        &ciborium::Value::Map(Vec::new()),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{:?}", ch.err());
    ch.unwrap()
}

/// The claim of `device` proved by `key`, as the client proves it.
fn proved(
    key: &SetupKey,
    kind: &str,
    address: &str,
    ch: &ClaimChallenge,
    device: &SigningKey,
) -> ServerClaimRequest {
    let public_key = device.verifying_key().to_bytes();
    let m = setup::message(
        kind,
        address,
        &hex::encode(&ch.server),
        &hex::encode(&ch.challenge),
        ch.fingerprint.as_ref().map(hex::encode).as_deref(),
        &hex::encode(public_key),
    );
    ServerClaimRequest {
        address: address.to_string(),
        public_key: public_key.to_vec(),
        challenge: Some(ch.challenge.clone()),
        setup: Some(setup::prove(key, &m).to_vec()),
        ..Default::default()
    }
}

async fn claim_from(
    s: &TestServer,
    from: &str,
    req: &ServerClaimRequest,
) -> (StatusCode, Result<Claimed, String>) {
    post_from(s, from, "/v2/claim", req).await
}

/// The setup key takes the server: `setup` said while it waits (never the key), a wrong key refused, the right one
/// takes it, then `setup` is said no more and the key takes it never again, even restarted with it.
async fn the_setup_key_takes_a_new_server_once(b: Backend) {
    let (text, key) = drawn();
    let s = TestServer::start_with(&b, with_setup(&key)).await;
    let wk = well_known(&s).await;
    assert_eq!(wk.claimable, Some(true));
    assert!(says_setup(&wk), "{:?}", wk.features);
    assert_eq!(wk.owner, None);
    // `/.well-known/escouade` says nothing of the key; nor does the log.
    let raw = s
        .client()
        .http
        .get(format!("{}/.well-known/escouade", s.base))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(!raw.contains(&text) && !raw.contains(&text[..8]), "{raw}");
    let line = s.server.setup_line().unwrap();
    assert!(!line.contains(&text[..8]), "{line}");
    // The claim code of the log stays, as a fallback.
    assert!(s.claim_code().is_some());

    let device = SigningKey::from_bytes(&random::<32>());
    let ch = challenge_from(&s, "198.51.100.1").await;
    assert!(
        ch.setup_mac.is_none(),
        "http on the loopback: no certificate of its own"
    );
    // A wrong key: refused, nothing taken.
    let (_, wrong) = drawn();
    let (status, p) = claim_from(
        &s,
        "198.51.100.1",
        &proved(&wrong, "team", &s.base, &ch, &device),
    )
    .await;
    assert_eq!(
        (status, p.err().as_deref()),
        (StatusCode::FORBIDDEN, Some("setup"))
    );
    assert_eq!(well_known(&s).await.claimable, Some(true));
    // The right key: taken; its device signs in, and is the owner.
    let ch = challenge_from(&s, "198.51.100.2").await;
    let (status, claimed) = claim_from(
        &s,
        "198.51.100.2",
        &proved(&key, "team", &s.base, &ch, &device),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let claimed = claimed.unwrap();
    let mut owner = Device {
        key: device.clone(),
        id: claimed.device.clone(),
        team: Vec::new(),
        account: claimed.account.clone(),
        client: s.client(),
    };
    owner.sign_in().await.unwrap();
    let roles: Roles = owner.client.get("/v2/server/roles").await.ok();
    assert_eq!(roles.you, escouade_team_server::db::ServerRole::Owner);

    // Taken: `setup` said no more, the key forgotten, no way takes it again.
    let wk = well_known(&s).await;
    assert_eq!(wk.claimable, Some(false));
    assert!(!says_setup(&wk));
    assert!(!s.server.app().claim.has_setup());
    assert!(s.server.setup_line().is_none());
    let (status, p) = post_from::<_, ClaimChallenge>(
        &s,
        "198.51.100.3",
        "/v2/claim/challenge",
        &ciborium::Value::Map(Vec::new()),
    )
    .await;
    assert_eq!(
        (status, p.err().as_deref()),
        (StatusCode::CONFLICT, Some("taken"))
    );
    let other = SigningKey::from_bytes(&random::<32>());
    let (status, p) = claim_from(
        &s,
        "198.51.100.3",
        &proved(&key, "team", &s.base, &ch, &other),
    )
    .await;
    assert_eq!(
        (status, p.err().as_deref()),
        (StatusCode::CONFLICT, Some("taken"))
    );
    // Restarted with the key still in its configuration: taken, the key of no use.
    let s = s.restart(|_| {}).await;
    let wk = well_known(&s).await;
    assert_eq!(wk.claimable, Some(false));
    assert!(!says_setup(&wk));
    assert!(s.server.setup_line().is_none());
    s.finish().await;
}

/// What the setup key proves carries the address, the kind, the server's id and the challenge: a proof made for one
/// is refused for another (each try from its own source, so that none waits its minute).
async fn a_proof_is_replayed_neither_on_another_address_nor_kind_nor_server_nor_challenge(
    b: Backend,
) {
    let (_, key) = drawn();
    let one = TestServer::start_with(&b, with_setup(&key)).await;
    let two = TestServer::start_with(&b, with_setup(&key)).await;
    let device = SigningKey::from_bytes(&random::<32>());

    // The other kind: a proof of `run` for this very challenge.
    let ch = challenge_from(&one, "203.0.113.1").await;
    let (status, p) = claim_from(
        &one,
        "203.0.113.1",
        &proved(&key, "run", &one.base, &ch, &device),
    )
    .await;
    assert_eq!(
        (status, p.err().as_deref()),
        (StatusCode::FORBIDDEN, Some("setup"))
    );
    // Another address: refused before it is read.
    let ch = challenge_from(&one, "203.0.113.2").await;
    let (status, p) = claim_from(
        &one,
        "203.0.113.2",
        &proved(&key, "team", "https://team.example.org", &ch, &device),
    )
    .await;
    assert_eq!(
        (status, p.err().as_deref()),
        (StatusCode::BAD_REQUEST, Some("address"))
    );
    // Another challenge: proved for one, sent with another of the same server.
    let ch_a = challenge_from(&one, "203.0.113.3").await;
    let ch_b = challenge_from(&one, "203.0.113.3").await;
    let mut replay = proved(&key, "team", &one.base, &ch_a, &device);
    replay.challenge = Some(ch_b.challenge.clone());
    let (status, p) = claim_from(&one, "203.0.113.3", &replay).await;
    assert_eq!(
        (status, p.err().as_deref()),
        (StatusCode::FORBIDDEN, Some("setup"))
    );
    // A spent challenge: refused.
    let (status, p) = claim_from(
        &one,
        "203.0.113.4",
        &proved(&key, "team", &one.base, &ch_b, &device),
    )
    .await;
    assert_eq!(
        (status, p.err().as_deref()),
        (StatusCode::FORBIDDEN, Some("challenge"))
    );
    // Another server holding the same key: the proof for the first (its id), sent to the second with its challenge.
    let ch_one = challenge_from(&one, "203.0.113.5").await;
    let ch_two = challenge_from(&two, "203.0.113.5").await;
    assert_ne!(ch_one.server, ch_two.server);
    let mut replay = proved(&key, "team", &two.base, &ch_one, &device);
    replay.challenge = Some(ch_two.challenge.clone());
    let (status, p) = claim_from(&two, "203.0.113.5", &replay).await;
    assert_eq!(
        (status, p.err().as_deref()),
        (StatusCode::FORBIDDEN, Some("setup"))
    );
    // Another device's key than the one proved.
    let ch = challenge_from(&one, "203.0.113.6").await;
    let mut req = proved(&key, "team", &one.base, &ch, &device);
    req.public_key = SigningKey::from_bytes(&random::<32>())
        .verifying_key()
        .to_bytes()
        .to_vec();
    let (status, p) = claim_from(&one, "203.0.113.6", &req).await;
    assert_eq!(
        (status, p.err().as_deref()),
        (StatusCode::FORBIDDEN, Some("setup"))
    );
    // Its own, once.
    let ch = challenge_from(&one, "203.0.113.7").await;
    let (status, _) = claim_from(
        &one,
        "203.0.113.7",
        &proved(&key, "team", &one.base, &ch, &device),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    one.finish().await;
    two.finish().await;
}

/// A value that is no UUID v4 is left aside (the server stays on the claim code of its log), and so is a setup key
/// beside `ESCOUADE_OWNER` (its key alone takes the server); neither line of the log holds the value.
async fn a_value_that_is_no_uuid_v4_or_beside_an_owner_s_key_is_left_aside(b: Backend) {
    let not_one = "4f9c1b2e-7a3d-1c5e-9b8a-2d4f6e8a0c1b"; // a UUID, of version 1
    let read = setup::read(Some(not_one), false).unwrap();
    let ignored = read.as_ref().unwrap_err();
    assert!(!ignored.line().contains(not_one));
    let s = TestServer::start_with(&b, |c| c.claim.setup = read.ok()).await;
    let wk = well_known(&s).await;
    assert_eq!(wk.claimable, Some(true));
    assert!(!says_setup(&wk));
    assert!(s.server.setup_line().is_none());
    assert!(s.claim_code().is_some(), "the claim code of its log");
    // No challenge: neither an owner's key nor a setup key waits.
    let (status, p) = post_from::<_, ClaimChallenge>(
        &s,
        "198.51.100.9",
        "/v2/claim/challenge",
        &ciborium::Value::Map(Vec::new()),
    )
    .await;
    assert_eq!(
        (status, p.err().as_deref()),
        (StatusCode::CONFLICT, Some("no_owner_key"))
    );
    s.finish().await;

    // Beside an owner's key: left aside by the reading, and by the server if it came anyway.
    let (text, key) = drawn();
    assert_eq!(
        setup::read(Some(&text), true).map(|r| r.err()),
        Some(Some(setup::Ignored::Owner))
    );
    let s = TestServer::start_with(&b, |c| {
        c.claim.owner = Some(OwnerKey::of_seed(&[7; 32]));
        c.claim.setup = Some(key.clone());
    })
    .await;
    assert!(!says_setup(&well_known(&s).await));
    let ch = challenge_from(&s, "198.51.100.10").await;
    assert!(ch.setup_mac.is_none());
    let device = SigningKey::from_bytes(&random::<32>());
    let (status, p) = claim_from(
        &s,
        "198.51.100.10",
        &proved(&key, "team", &s.base, &ch, &device),
    )
    .await;
    assert_eq!(
        (status, p.err().as_deref()),
        (StatusCode::BAD_REQUEST, Some("way"))
    );
    s.finish().await;
}

/// One try a minute by source, and a pause after five wrong ones: a stranger's wrong tries never make the owner's
/// right one refused (ESC-951, ESC-971).
async fn the_tries_of_the_setup_key_are_bounded_by_source(b: Backend) {
    let (_, key) = drawn();
    let (_, wrong) = drawn();
    let s = TestServer::start_with(&b, with_setup(&key)).await;
    let device = SigningKey::from_bytes(&random::<32>());
    let stranger = "203.0.113.9";
    let ch = challenge_from(&s, stranger).await;
    let (status, _) =
        claim_from(&s, stranger, &proved(&wrong, "team", &s.base, &ch, &device)).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    // The stranger's next try waits its minute, even with the right key.
    let ch = challenge_from(&s, stranger).await;
    let (status, p) = claim_from(&s, stranger, &proved(&key, "team", &s.base, &ch, &device)).await;
    assert_eq!(
        (status, p.err().as_deref()),
        (StatusCode::TOO_MANY_REQUESTS, Some("wait"))
    );
    assert_eq!(well_known(&s).await.claimable, Some(true));
    // The owner, another source, within the same minute: taken.
    let ch = challenge_from(&s, "198.51.100.7").await;
    let (status, _) = claim_from(
        &s,
        "198.51.100.7",
        &proved(&key, "team", &s.base, &ch, &device),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(well_known(&s).await.claimable, Some(false));
    s.finish().await;
}
