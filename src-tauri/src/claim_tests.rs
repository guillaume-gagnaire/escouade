//! EX-2 (ESC-874, `docs/TEAM-MULTI.md` § 5): a new escouade-server claimed without a console, by the owner's key
//! inscribed (`ESCOUADE_OWNER`, its challenge signed) or by the claim code of its log; the first device gets its token
//! without `pair`. Refused: another key, a signature replayed on another server, kind, challenge or address, a server
//! taken already. The certificate proved before anything leaves: the short fingerprint of the log's line, the MAC of
//! `ESCOUADE_CLAIM_KEY`. The pairing code and its QR carry the short fingerprint.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use escouade_cert::own::OwnCert;
use escouade_cert::{Kind, ServerId, TlsMode};
use futures_util::{SinkExt, StreamExt};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::Message;

use crate::headless::Headless;
use crate::headless_tests::data;
use crate::model::Settings;
use crate::remoteapi::claim::{self as c, ClaimConfig, CodeGate, OwnerKey};
use crate::remoteapi::proto::{self, ToClient, ToServer};
use crate::remoteapi::server::{Limits, Listen, RemoteApi, Served};
use crate::remoteapi::{self, codes};
use crate::servers::claim::{claim, ClaimWay};
use crate::servertrust::pinned_fingerprint;

/// The owner's seed of the tests: a fictitious key, never a real one.
const SEED: [u8; 32] = [11; 32];
const OTHER: [u8; 32] = [12; 32];
/// A claim key of the tests, fictitious.
const CLAIM_KEY: [u8; 32] = [21; 32];
const SERVER: ServerId = ServerId([5; 16]);
const CODE: &str = "H4NQ-7X2K-PM";

type Ws = tokio_tungstenite::WebSocketStream<tokio::net::TcpStream>;

fn by_owner(claim_key: Option<[u8; 32]>) -> ClaimConfig {
    ClaimConfig {
        server: SERVER,
        owner: Some(OwnerKey::of_seed(&SEED)),
        claim_key,
        code: None,
        setup: Default::default(),
    }
}

fn by_code() -> ClaimConfig {
    ClaimConfig {
        server: SERVER,
        owner: None,
        claim_key: None,
        code: Some(parking_lot::Mutex::new(CodeGate::shown(CODE))),
        setup: Default::default(),
    }
}

/// A server without a device, on the loopback in http, that `claim` takes.
async fn fresh(name: &str, claim: ClaimConfig) -> (std::path::PathBuf, Headless, Arc<RemoteApi>) {
    let (dir, data) = data(name);
    let h = Headless::start(data).unwrap();
    let api = h.serve_remote(0).await.unwrap();
    api.set_claim(Some(claim));
    (dir, h, api)
}

async fn open(addr: SocketAddr) -> Ws {
    let req = format!("ws://{addr}{}", proto::PATH)
        .into_client_request()
        .unwrap();
    let tcp = tokio::net::TcpStream::connect(addr).await.unwrap();
    tokio_tungstenite::client_async(req, tcp).await.unwrap().0
}

async fn send(ws: &mut Ws, m: &ToServer) {
    ws.send(Message::text(serde_json::to_string(m).unwrap()))
        .await
        .unwrap();
}

async fn next(ws: &mut Ws) -> Option<ToClient> {
    loop {
        match tokio::time::timeout(Duration::from_secs(30), ws.next())
            .await
            .expect("an answer in time")
        {
            Some(Ok(Message::Text(t))) => return Some(serde_json::from_str(&t).unwrap()),
            Some(Ok(Message::Ping(_) | Message::Pong(_))) => continue,
            _ => return None,
        }
    }
}

fn claim_message(address: &str, key: Option<String>, code: Option<&str>) -> ToServer {
    ToServer::Claim {
        version: env!("CARGO_PKG_VERSION").into(),
        address: address.into(),
        name: "Portable".into(),
        key,
        code: code.map(str::to_string),
        desk: None,
        setup: false,
        protocol: Some(proto::PROTOCOL),
        min_protocol: Some(proto::MIN_SERVER_PROTOCOL),
    }
}

fn reason_of(m: &ToClient) -> Option<&str> {
    match m {
        ToClient::Refused { code, reason, .. } if code == codes::CLAIM => reason.as_deref(),
        _ => None,
    }
}

/// A claim by `seed`'s key at `address`, its challenge signed by `sign` (the message it would sign): the answer.
async fn claim_by_key(
    addr: SocketAddr,
    address: &str,
    seed: [u8; 32],
    sign: impl Fn(&str, &str) -> Vec<u8>,
) -> ToClient {
    let mut ws = open(addr).await;
    send(
        &mut ws,
        &claim_message(address, Some(OwnerKey::of_seed(&seed).line()), None),
    )
    .await;
    let first = next(&mut ws).await.expect("an answer");
    let ToClient::ClaimChallenge {
        challenge, server, ..
    } = &first
    else {
        return first;
    };
    send(
        &mut ws,
        &ToServer::Proof {
            challenge: challenge.clone(),
            signature: c::sign(&seed, &sign(server, challenge)),
        },
    )
    .await;
    next(&mut ws).await.expect("an answer to the proof")
}

/// Connected with `token`: Welcome.
async fn welcomed(addr: SocketAddr, token: &str) -> bool {
    let mut ws = open(addr).await;
    send(
        &mut ws,
        &ToServer::Hello {
            version: env!("CARGO_PKG_VERSION").into(),
            token: token.into(),
            session: None,
            protocol: Some(proto::PROTOCOL),
            min_protocol: Some(proto::MIN_SERVER_PROTOCOL),
        },
    )
    .await;
    matches!(next(&mut ws).await, Some(ToClient::Welcome { .. }))
}

#[tokio::test(flavor = "multi_thread")]
async fn the_owner_s_key_claims_a_new_server_and_its_first_device_has_its_token_without_pair() {
    let (dir, _h, api) = fresh("ex2-owner", by_owner(None)).await;
    let url = format!("http://{}", api.addr());
    // /.well-known/escouade says it waits, and for which key (no secret).
    let wk = api.well_known();
    assert_eq!(wk.claimable, Some(true));
    assert_eq!(wk.owner, Some(OwnerKey::of_seed(&SEED).line()));
    // The log says it waits for its owner, no code.
    assert!(!api.claim_line().contains("H4NQ"));

    let client = dir.join("client");
    std::fs::create_dir_all(&client).unwrap();
    let way = ClaimWay::Owner {
        seed: SEED,
        claim_key: None,
        pasted: None,
    };
    let claimed = claim(&Settings::default(), &client, &url, "Portable", way.clone())
        .await
        .unwrap();
    assert!(!claimed.token.is_empty());
    assert_eq!(claimed.device, "Portable");
    assert!(
        claimed.fingerprint.is_none(),
        "http on the loopback: no pin"
    );
    // Its token is a computer's device's: the handshake passes.
    assert!(welcomed(api.addr(), &claimed.token).await);
    let devices = api.devices().list();
    assert_eq!(devices.len(), 1);
    assert_eq!(devices[0].scope, remoteapi::Scope::Computer);
    // Taken: claimed by none any more, not even by the same key; /.well-known/escouade says it.
    let again = claim(&Settings::default(), &client, &url, "Portable", way)
        .await
        .unwrap_err();
    assert_eq!(again.reason, "taken", "{again:?}");
    let wk = api.well_known();
    assert_eq!((wk.claimable, wk.owner), (Some(false), None));
}

#[tokio::test(flavor = "multi_thread")]
async fn another_key_a_replay_on_another_server_kind_challenge_or_address_is_refused() {
    let (_dir, _h, api) = fresh("ex2-refused", by_owner(None)).await;
    let addr = api.addr();
    let address = format!("http://{addr}");
    // Another key: refused before any challenge.
    let other = claim_by_key(addr, &address, OTHER, |s, ch| {
        c::message(&format!("http://{addr}"), s, ch, None)
    })
    .await;
    assert_eq!(reason_of(&other), Some("owner"), "{other:?}");
    // The right key, its signature made for another server's id: refused.
    let replay = claim_by_key(addr, &address, SEED, |_, ch| {
        c::message(&format!("http://{addr}"), &"ab".repeat(16), ch, None)
    })
    .await;
    assert_eq!(reason_of(&replay), Some("signature"), "{replay:?}");
    // … for the other kind (a team server's claim).
    let kind = claim_by_key(addr, &address, SEED, |s, ch| {
        String::from_utf8(c::message(&format!("http://{addr}"), s, ch, None))
            .unwrap()
            .replace("\nrun\n", "\nteam\n")
            .into_bytes()
    })
    .await;
    assert_eq!(reason_of(&kind), Some("signature"), "{kind:?}");
    // … for another challenge.
    let stale = claim_by_key(addr, &address, SEED, |s, _| {
        c::message(&format!("http://{addr}"), s, "an-older-challenge", None)
    })
    .await;
    assert_eq!(reason_of(&stale), Some("signature"), "{stale:?}");
    // An address that is not the request's: refused before any challenge.
    let elsewhere = claim_by_key(addr, "https://escouade.example.test", SEED, |s, ch| {
        c::message("https://escouade.example.test", s, ch, None)
    })
    .await;
    assert_eq!(reason_of(&elsewhere), Some("address"), "{elsewhere:?}");
    // A code on a server that waits for its owner's key: refused.
    let mut ws = open(addr).await;
    send(&mut ws, &claim_message(&address, None, Some(CODE))).await;
    let code = next(&mut ws).await.unwrap();
    assert_eq!(reason_of(&code), Some("way"), "{code:?}");
    // None of them took it.
    assert!(api.claimable());
    assert!(api.devices().list().is_empty());
    // A process that takes no claim (the app's window): refused.
    api.set_claim(None);
    let none = claim_by_key(addr, &address, SEED, |s, ch| {
        c::message(&format!("http://{addr}"), s, ch, None)
    })
    .await;
    assert_eq!(reason_of(&none), Some("way"), "{none:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_claim_code_of_the_log_takes_a_server_without_an_owner_one_try_a_minute() {
    let (dir, _h, api) = fresh("ex2-code", by_code()).await;
    let addr = api.addr();
    let address = format!("http://{addr}");
    let line = api.claim_line();
    assert!(line.contains(CODE), "{line}");
    let wk = api.well_known();
    assert_eq!((wk.claimable, wk.owner.as_deref()), (Some(true), None));
    // A key on a server without ESCOUADE_OWNER: refused.
    let key = claim_by_key(addr, &address, SEED, |s, ch| {
        c::message(&format!("http://{addr}"), s, ch, None)
    })
    .await;
    assert_eq!(reason_of(&key), Some("way"), "{key:?}");
    // A wrong code, then the right one within the minute: not even read.
    let client = dir.join("client");
    std::fs::create_dir_all(&client).unwrap();
    let wrong = claim(
        &Settings::default(),
        &client,
        &address,
        "Portable",
        ClaimWay::Code {
            line: "Code de prise : AAAA-BBBB-CC".into(),
        },
    )
    .await
    .unwrap_err();
    assert_eq!(wrong.reason, "code", "{wrong:?}");
    let wait = claim(
        &Settings::default(),
        &client,
        &address,
        "Portable",
        ClaimWay::Code { line: line.clone() },
    )
    .await
    .unwrap_err();
    assert_eq!(wait.reason, "wait", "{wait:?}");
    assert!(api.claimable());

    // On a server just started, the line of its log takes it.
    let (dir, _h, api) = fresh("ex2-code-right", by_code()).await;
    let client = dir.join("client");
    std::fs::create_dir_all(&client).unwrap();
    let claimed = claim(
        &Settings::default(),
        &client,
        &format!("http://{}", api.addr()),
        "Portable",
        ClaimWay::Code {
            line: api.claim_line(),
        },
    )
    .await
    .unwrap();
    assert!(welcomed(api.addr(), &claimed.token).await);
    assert!(!api.claimable());
    // Its one device revoked: the code of the same log takes nothing any more.
    let device = api.devices().list()[0].id.clone();
    assert!(api.devices().revoke(&device).unwrap());
    assert!(api.devices().list().is_empty());
    assert!(!api.claimable());
}

/// The owner's computer, revoked, does not take the server again by its key, even after a restart; another key
/// inscribed since takes it.
#[tokio::test(flavor = "multi_thread")]
async fn a_revoked_owner_never_takes_the_server_again_by_its_key() {
    let (_dir, _h, api) = fresh("ex2-revoked", by_owner(None)).await;
    let addr = api.addr();
    let address = format!("http://{addr}");
    let sign = |s: &str, ch: &str| c::message(&format!("http://{addr}"), s, ch, None);
    let first = claim_by_key(addr, &address, SEED, sign).await;
    assert_eq!(reason_of(&first), None, "{first:?}");
    let device = api.devices().list()[0].id.clone();
    assert!(api.devices().revoke(&device).unwrap());
    let again = claim_by_key(addr, &address, SEED, sign).await;
    assert_eq!(reason_of(&again), Some("taken"), "{again:?}");
    let wk = api.well_known();
    assert_eq!((wk.claimable, wk.owner), (Some(false), None));
    // Started again with the same key, then with another.
    api.set_claim(Some(by_owner(None)));
    assert!(!api.claimable());
    let mut other = by_owner(None);
    other.owner = Some(OwnerKey::of_seed(&OTHER));
    api.set_claim(Some(other));
    assert!(api.claimable());
}

/// The owner lost the computer that claimed the server, and a device is still paired: another key inscribed takes it
/// again, as the team server does (MT-2), however many times it started meanwhile; then that key is the one that took it.
#[tokio::test(flavor = "multi_thread")]
async fn another_owner_s_key_takes_the_server_again_though_a_device_is_left() {
    let (_dir, _h, api) = fresh("ex2-recover", by_owner(None)).await;
    let addr = api.addr();
    let address = format!("http://{addr}");
    let sign = |s: &str, ch: &str| c::message(&format!("http://{addr}"), s, ch, None);
    let first = claim_by_key(addr, &address, SEED, sign).await;
    assert_eq!(reason_of(&first), None, "{first:?}");
    let other = || {
        let mut other = by_owner(None);
        other.owner = Some(OwnerKey::of_seed(&OTHER));
        other
    };
    api.set_claim(Some(other()));
    assert!(api.claimable(), "its device is still there");
    api.set_claim(Some(other()));
    assert!(api.claimable(), "started once more before the claim");
    let lost = claim_by_key(addr, &address, SEED, sign).await;
    assert_ne!(reason_of(&lost), None, "the key of before: {lost:?}");
    let again = claim_by_key(addr, &address, OTHER, sign).await;
    assert_eq!(reason_of(&again), None, "{again:?}");
    assert_eq!(
        api.devices().list().len(),
        2,
        "the one of before is the owner's to revoke"
    );
    assert!(!api.claimable());
    for device in api.devices().list() {
        assert!(api.devices().revoke(&device.id).unwrap());
    }
    api.set_claim(Some(other()));
    assert!(!api.claimable(), "taken by that key");
    api.set_claim(Some(by_owner(None)));
    assert!(api.claimable(), "another one than that key");
}

/// A server that serves its own certificate on 127.0.0.1, without a device, claimed by `claim`.
async fn own_tls(
    name: &str,
    claim: ClaimConfig,
) -> (std::path::PathBuf, Headless, Arc<RemoteApi>, Arc<OwnCert>) {
    let (dir, data) = data(name);
    let h = Headless::start(data).unwrap();
    let names = vec!["127.0.0.1".to_string()];
    let root = h.core.data.root().to_path_buf();
    let (own, _) = OwnCert::load_or_create(&root, Kind::Run, &names).unwrap();
    let own = Arc::new(own);
    let socket = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let api = h
        .serve_remote_on(Listen::Tls(socket, own.server_config()), Limits::default())
        .await
        .unwrap();
    api.set_tls(Served {
        mode: Some(TlsMode::Own),
        own: Some(own.clone()),
        data: Some(root),
    });
    api.set_claim(Some(ClaimConfig {
        server: own.id(),
        ..claim
    }));
    (dir, h, api, own)
}

#[tokio::test(flavor = "multi_thread")]
async fn on_its_own_certificate_the_mac_of_the_claim_key_is_checked_before_anything_is_signed_or_pinned(
) {
    // The wrong claim key: the MAC does not hold, nothing signed, nothing pinned, the server still free.
    let (dir, _h, api, own) = own_tls("ex2-mac", by_owner(Some(CLAIM_KEY))).await;
    let url = format!("https://{}", api.addr());
    let client = dir.join("client");
    std::fs::create_dir_all(&client).unwrap();
    let settings = Settings::default();
    let false_key = claim(
        &settings,
        &client,
        &url,
        "Portable",
        ClaimWay::Owner {
            seed: SEED,
            claim_key: Some([22; 32]),
            pasted: None,
        },
    )
    .await
    .unwrap_err();
    assert_eq!(false_key.reason, "mac", "{false_key:?}");
    assert!(pinned_fingerprint(&client, &url).is_none());
    assert!(api.claimable());
    // Neither a claim key nor a fingerprint pasted: a proof is asked, nothing leaves.
    let no_proof = claim(
        &settings,
        &client,
        &url,
        "Portable",
        ClaimWay::Owner {
            seed: SEED,
            claim_key: None,
            pasted: None,
        },
    )
    .await
    .unwrap_err();
    assert_eq!(no_proof.reason, "proof", "{no_proof:?}");
    // The right one: the MAC holds for the certificate presented, it is pinned, the server taken.
    let claimed = claim(
        &settings,
        &client,
        &url,
        "Portable",
        ClaimWay::Owner {
            seed: SEED,
            claim_key: Some(CLAIM_KEY),
            pasted: None,
        },
    )
    .await
    .unwrap();
    assert!(claimed.used_claim_key);
    assert_eq!(claimed.fingerprint, Some(own.fingerprint().display()));
    assert_eq!(
        pinned_fingerprint(&client, &url),
        Some(own.fingerprint().display())
    );
    assert!(!api.claimable());
}

#[tokio::test(flavor = "multi_thread")]
async fn on_its_own_certificate_the_log_s_line_carries_the_fingerprint_compared_before_the_code_leaves(
) {
    let (dir, h, api, own) = own_tls("ex2-line", by_code()).await;
    let url = format!("https://{}", api.addr());
    let client = dir.join("client");
    std::fs::create_dir_all(&client).unwrap();
    let settings = Settings::default();
    // One line: the code and the short fingerprint.
    let line = api.claim_line();
    assert!(line.contains(CODE), "{line}");
    assert!(line.contains(&own.fingerprint().short()), "{line}");
    assert_eq!(line.lines().count(), 1);
    // The line of another certificate: refused before the code leaves (the right code then passes at once: no try
    // was counted in the minute).
    let other = escouade_cert::Fingerprint::of_spki(b"another key");
    let forged = format!("Code de prise : {CODE} · {}", other.short());
    let refused = claim(
        &settings,
        &client,
        &url,
        "Portable",
        ClaimWay::Code { line: forged },
    )
    .await
    .unwrap_err();
    assert_eq!(refused.reason, "fingerprint", "{refused:?}");
    assert!(pinned_fingerprint(&client, &url).is_none());
    let claimed = claim(
        &settings,
        &client,
        &url,
        "Portable",
        ClaimWay::Code { line },
    )
    .await
    .unwrap();
    assert_eq!(claimed.fingerprint, Some(own.fingerprint().display()));
    assert_eq!(
        pinned_fingerprint(&client, &url),
        Some(own.fingerprint().display())
    );

    // The pairing code of the devices that follow carries the short fingerprint, and so does the phone's QR.
    let state = remoteapi::State::of_test(&h.core);
    let code = crate::commands::remote_pair_code(state.clone()).unwrap();
    assert_eq!(code.fingerprint, Some(own.fingerprint().short()));
    h.core.phone.set_probes(crate::phone::nat::Probes::off());
    h.core
        .phone
        .set_tailscale_probe(crate::phone::tailscale::Probe::Given(None));
    h.core.phone.attach(&api);
    crate::phone_tests::turn_on(&h).await;
    let qr = crate::commands::phone_pair_qr(state).unwrap();
    assert_eq!(qr.fingerprint, Some(own.fingerprint().short()));
    let payload: crate::phone::QrPayload = serde_json::from_str(&qr.text).unwrap();
    assert_eq!(payload.fingerprint, Some(own.fingerprint().short()));
    // What the app reads of it: the short form, which names this certificate.
    let read = escouade_cert::Pasted::parse(payload.fingerprint.as_deref().unwrap()).unwrap();
    assert!(read.matches(&own.fingerprint()));
}

#[test]
fn the_fingerprint_of_a_folder_is_read_beside_the_server_while_its_key_is_there() {
    let dir = tempfile::tempdir().unwrap();
    assert!(crate::remoteapi::server::fingerprint_for(dir.path()).is_none());
    let (own, _) =
        OwnCert::load_or_create(dir.path(), Kind::Run, &["vm.example.test".into()]).unwrap();
    assert_eq!(
        crate::remoteapi::server::fingerprint_for(dir.path()),
        Some(own.fingerprint())
    );
}

// ---------- the setup key (ESC-977) ----------

/// A setup key drawn for one test: never a key written here.
fn setup_key() -> escouade_cert::setup::SetupKey {
    escouade_cert::setup::SetupKey::parse(&escouade_cert::setup::draw()).unwrap()
}

/// A new server without `ESCOUADE_OWNER` that waits for `key`, its claim code drawn beside (the fallback).
fn by_setup(key: &escouade_cert::setup::SetupKey) -> ClaimConfig {
    ClaimConfig {
        setup: parking_lot::Mutex::new(Some(escouade_cert::setup::SetupGate::new(key.clone()))),
        ..by_code()
    }
}

fn says_setup(api: &RemoteApi) -> bool {
    api.well_known()
        .features
        .iter()
        .any(|f| f == escouade_cert::setup::FEATURE)
}

/// This computer's key, as its device proves itself by over https (EX-3).
fn desk() -> String {
    OwnerKey::of_seed(&SEED).line()
}

/// A claim by the setup key over a WebSocket of its own, its challenge answered by `proof` (the message it would
/// prove, from the server's id and the challenge): the answer.
async fn claim_by_setup(
    addr: SocketAddr,
    address: &str,
    desk: Option<String>,
    proof: impl Fn(&str, &str) -> Vec<u8>,
    key: &escouade_cert::setup::SetupKey,
) -> ToClient {
    use base64::Engine as _;
    let mut ws = open(addr).await;
    let mut m = claim_message(address, None, None);
    if let ToServer::Claim { setup, desk: d, .. } = &mut m {
        *setup = true;
        *d = desk;
    }
    send(&mut ws, &m).await;
    let first = next(&mut ws).await.expect("an answer");
    let ToClient::ClaimChallenge {
        challenge, server, ..
    } = &first
    else {
        return first;
    };
    let mac = escouade_cert::setup::prove(key, &proof(server, challenge));
    send(
        &mut ws,
        &ToServer::Proof {
            challenge: challenge.clone(),
            signature: base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(mac),
        },
    )
    .await;
    next(&mut ws).await.expect("an answer to the proof")
}

fn setup_message(addr: SocketAddr, kind: &str, server: &str, challenge: &str) -> Vec<u8> {
    escouade_cert::setup::message(
        kind,
        &format!("http://{addr}"),
        server,
        challenge,
        None,
        &hex::encode(OwnerKey::of_seed(&SEED).0),
    )
}

#[tokio::test(flavor = "multi_thread")]
async fn the_setup_key_claims_a_new_server_once_and_setup_is_said_while_it_waits() {
    let key = setup_key();
    let (dir, _h, api) = fresh("esc977-setup", by_setup(&key)).await;
    let url = format!("http://{}", api.addr());
    assert!(says_setup(&api));
    assert!(api.waits_for_setup());
    let wk = api.well_known();
    assert_eq!((wk.claimable, wk.owner.as_deref()), (Some(true), None));
    assert_eq!(wk.features, vec!["setup".to_string()], "nothing else");
    // The claim code of its log stays, as a fallback.
    assert!(api.claim_line().contains(CODE));

    let client = dir.join("client");
    std::fs::create_dir_all(&client).unwrap();
    // A wrong key: refused, not taken.
    let wrong = crate::servers::claim::claim_with(
        &Settings::default(),
        &client,
        &url,
        "Portable",
        ClaimWay::Setup { key: setup_key() },
        Some(desk()),
    )
    .await
    .unwrap_err();
    assert_eq!(wrong.reason, "setup", "{wrong:?}");
    assert!(api.claimable() && says_setup(&api));
    // The right key, from the same source within the minute: not even read.
    let wait = crate::servers::claim::claim_with(
        &Settings::default(),
        &client,
        &url,
        "Portable",
        ClaimWay::Setup { key: key.clone() },
        Some(desk()),
    )
    .await
    .unwrap_err();
    assert_eq!(wait.reason, "wait", "{wait:?}");
    assert!(api.claimable());

    // On a server just started, the key takes it: its device one of this computer's key.
    let (dir, _h, api) = fresh("esc977-setup-right", by_setup(&key)).await;
    let url = format!("http://{}", api.addr());
    let client = dir.join("client");
    std::fs::create_dir_all(&client).unwrap();
    let claimed = crate::servers::claim::claim_with(
        &Settings::default(),
        &client,
        &url,
        "Portable",
        ClaimWay::Setup { key: key.clone() },
        Some(desk()),
    )
    .await
    .unwrap();
    assert!(claimed.token.is_empty(), "a device of a key");
    assert!(!claimed.used_claim_key);
    assert_eq!(api.devices().list().len(), 1);
    // Taken: `setup` said no more, the key forgotten, taken never again by it.
    assert!(!api.claimable());
    assert!(!says_setup(&api) && !api.waits_for_setup());
    let again = crate::servers::claim::claim_with(
        &Settings::default(),
        &client,
        &url,
        "Portable",
        ClaimWay::Setup { key: key.clone() },
        Some(desk()),
    )
    .await
    .unwrap_err();
    assert_eq!(again.reason, "taken", "{again:?}");
    // Started again with the key in its configuration: taken, the key dropped at once.
    api.set_claim(Some(by_setup(&key)));
    assert!(!says_setup(&api) && !api.waits_for_setup());
    // Its one device revoked: never claimable again by the key.
    let device = api.devices().list()[0].id.clone();
    assert!(api.devices().revoke(&device).unwrap());
    api.set_claim(Some(by_setup(&key)));
    assert!(!api.claimable() && !says_setup(&api));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_setup_proof_replayed_on_another_kind_server_challenge_or_address_is_refused() {
    let key = setup_key();
    // Each case on a server of its own: a wrong proof makes its source wait a minute.
    let (_d1, _h1, api) = fresh("esc977-kind", by_setup(&key)).await;
    let addr = api.addr();
    let kind = claim_by_setup(
        addr,
        &format!("http://{addr}"),
        Some(desk()),
        |s, ch| setup_message(addr, "team", s, ch),
        &key,
    )
    .await;
    assert_eq!(reason_of(&kind), Some("setup"), "{kind:?}");
    assert!(api.claimable());

    let (_d2, _h2, api) = fresh("esc977-server", by_setup(&key)).await;
    let addr = api.addr();
    let server = claim_by_setup(
        addr,
        &format!("http://{addr}"),
        Some(desk()),
        |_, ch| setup_message(addr, "run", &"ab".repeat(16), ch),
        &key,
    )
    .await;
    assert_eq!(reason_of(&server), Some("setup"), "{server:?}");

    let (_d3, _h3, api) = fresh("esc977-challenge", by_setup(&key)).await;
    let addr = api.addr();
    let stale = claim_by_setup(
        addr,
        &format!("http://{addr}"),
        Some(desk()),
        |s, _| setup_message(addr, "run", s, "an-older-challenge"),
        &key,
    )
    .await;
    assert_eq!(reason_of(&stale), Some("setup"), "{stale:?}");
    // Another device's key than the one proved.
    let (_d4, _h4, api) = fresh("esc977-device", by_setup(&key)).await;
    let addr = api.addr();
    let device = claim_by_setup(
        addr,
        &format!("http://{addr}"),
        Some(OwnerKey::of_seed(&OTHER).line()),
        |s, ch| setup_message(addr, "run", s, ch),
        &key,
    )
    .await;
    assert_eq!(reason_of(&device), Some("setup"), "{device:?}");
    // An address that is not the request's: refused before any challenge; no device's key: refused too.
    let elsewhere = claim_by_setup(
        addr,
        "https://escouade.example.test",
        Some(desk()),
        |s, ch| setup_message(addr, "run", s, ch),
        &key,
    )
    .await;
    assert_eq!(reason_of(&elsewhere), Some("address"), "{elsewhere:?}");
    // The right proof on the first server's own: it would take it (its source waits its minute there).
    let (_d5, _h5, api) = fresh("esc977-right", by_setup(&key)).await;
    let addr = api.addr();
    let no_desk = claim_by_setup(
        addr,
        &format!("http://{addr}"),
        None,
        |s, ch| setup_message(addr, "run", s, ch),
        &key,
    )
    .await;
    assert_eq!(reason_of(&no_desk), Some("key"), "{no_desk:?}");
    let (_d6, _h6, api) = fresh("esc977-right2", by_setup(&key)).await;
    let addr = api.addr();
    let right = claim_by_setup(
        addr,
        &format!("http://{addr}"),
        Some(desk()),
        |s, ch| setup_message(addr, "run", s, ch),
        &key,
    )
    .await;
    assert!(matches!(right, ToClient::Paired { .. }), "{right:?}");
    assert!(!api.claimable());
}

/// A value that is no UUID v4 is left aside at the start (the claim code of the log then), and so is one beside
/// `ESCOUADE_OWNER`; the server never says `setup` for either.
#[tokio::test(flavor = "multi_thread")]
async fn a_setup_value_that_is_no_uuid_v4_is_left_aside_at_the_start() {
    let (dir, _data) = data("esc977-left-aside");
    let serving = crate::server::cert::Serving {
        tls: None,
        mode: None,
        own: None,
    };
    let args = |owner: Option<String>, setup_key: &str| crate::server::ClaimArgs {
        owner,
        claim_key: None,
        setup_key: Some(setup_key.to_string()),
    };
    let config = crate::server::claim_of(&args(None, "pas-une-cle"), &dir, &serving).unwrap();
    assert!(config.setup.lock().is_none());
    assert!(config.code.is_some(), "the claim code of its log");
    let v1 = "4f9c1b2e-7a3d-1c5e-9b8a-2d4f6e8a0c1b";
    assert!(crate::server::claim_of(&args(None, v1), &dir, &serving)
        .unwrap()
        .setup
        .lock()
        .is_none());
    let drawn = escouade_cert::setup::draw();
    let config = crate::server::claim_of(&args(None, &drawn), &dir, &serving).unwrap();
    assert!(config.setup.lock().is_some());
    let config = crate::server::claim_of(
        &args(Some(OwnerKey::of_seed(&SEED).line()), &drawn),
        &dir,
        &serving,
    )
    .unwrap();
    assert!(config.setup.lock().is_none(), "beside ESCOUADE_OWNER");
    assert!(!format!("{config:?}").contains(&drawn[..8]));
}

/// On its own certificate, the MAC of its fingerprint under the setup key is checked before the proof leaves: a wrong
/// key sends nothing (the right one, at once from the same source, is read), the right one pins it and takes it.
#[tokio::test(flavor = "multi_thread")]
async fn on_its_own_certificate_the_mac_of_the_setup_key_is_checked_before_anything_is_sent_or_pinned(
) {
    let key = setup_key();
    let (dir, _h, api, own) = own_tls("esc977-mac", by_setup(&key)).await;
    let url = format!("https://{}", api.addr());
    let client = dir.join("client");
    std::fs::create_dir_all(&client).unwrap();
    let settings = Settings::default();
    let wrong = crate::servers::claim::claim_with(
        &settings,
        &client,
        &url,
        "Portable",
        ClaimWay::Setup { key: setup_key() },
        Some(desk()),
    )
    .await
    .unwrap_err();
    assert_eq!(wrong.reason, "setup-mac", "{wrong:?}");
    assert!(pinned_fingerprint(&client, &url).is_none());
    assert!(api.claimable() && api.waits_for_setup());
    let claimed = crate::servers::claim::claim_with(
        &settings,
        &client,
        &url,
        "Portable",
        ClaimWay::Setup { key },
        Some(desk()),
    )
    .await
    .unwrap();
    assert_eq!(claimed.fingerprint, Some(own.fingerprint().display()));
    assert_eq!(
        pinned_fingerprint(&client, &url),
        Some(own.fingerprint().display())
    );
    assert!(!api.claimable() && !api.waits_for_setup());
}
