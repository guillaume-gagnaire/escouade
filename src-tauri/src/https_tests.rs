//! EX-3 (ESC-875, `docs/TEAM-MULTI.md` § 4.5, § 12.5): an execution server reached by its https address.
//! The computer claims or pairs it, its device one of its key (no token); the window connects to the door of the
//! computer's core, which reaches the server in wss, its own certificate pinned (EX-0), and proves the computer by a
//! signed challenge. Refused: without the door's secret, from a web page, without the key, with a key revoked (its
//! trace said), a certificate changed without the old key's signature (nothing sent). « Renouveler le certificat »
//! from the space; a server claimed with EX-2 (a token) still opens.

use std::sync::Arc;
use std::time::Duration;

use escouade_cert::own::OwnCert;
use escouade_cert::{Kind, TlsMode};
use futures_util::{SinkExt, StreamExt};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::Message;

use crate::headless::Headless;
use crate::headless_tests::data;
use crate::integrations::secrets::{MemoryStore, SecretStore};
use crate::model::Settings;
use crate::remoteapi::claim::{self as c, ClaimConfig, OwnerKey};
use crate::remoteapi::proto::{self, ToClient, ToServer};
use crate::remoteapi::server::{Limits, Listen, RemoteApi, Served};
use crate::remoteapi::{codes, Scope};
use crate::servers::{Outcome, Problem, ServerClaimAsk, ServerPairAsk, Servers, TunnelState};
use crate::servertrust::{pinned_fingerprint, pins};

type Ws = tokio_tungstenite::WebSocketStream<tokio::net::TcpStream>;

/// A server serving its own certificate on 127.0.0.1, waiting for its owner `owner` (proved by `claim_key`).
async fn own_tls(
    name: &str,
    owner: Option<OwnerKey>,
    claim_key: Option<[u8; 32]>,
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
        owner,
        claim_key,
        code: None,
        setup: Default::default(),
    }));
    (dir, h, api, own)
}

/// A computer of the tests: its servers in `dir/<name>`, its keychain in memory.
fn computer(dir: &std::path::Path, name: &str) -> (Arc<Servers>, std::path::PathBuf) {
    let root = dir.join(name);
    std::fs::create_dir_all(&root).unwrap();
    let store: Arc<dyn SecretStore> = Arc::new(MemoryStore::default());
    let servers = Servers::load(
        &root,
        store,
        env!("CARGO_PKG_VERSION").into(),
        Arc::new(|_: &str| Ok(())),
    );
    (servers, root)
}

/// `computer`'s owner key and claim key, as `ESCOUADE_OWNER` and `ESCOUADE_CLAIM_KEY` hold them.
fn keys_of(servers: &Servers) -> (OwnerKey, [u8; 32]) {
    let lines = servers.claim_lines().unwrap();
    let key: [u8; 32] = hex::decode(&lines.claim_key).unwrap().try_into().unwrap();
    (OwnerKey::parse(&lines.owner).unwrap(), key)
}

fn ok<T: serde::Serialize + std::fmt::Debug>(o: Outcome<T>) -> T {
    match o {
        Outcome::Ok { value } => value,
        Outcome::Problem { problem } => panic!("a problem: {problem:?}"),
    }
}

fn problem_of<T: serde::Serialize + std::fmt::Debug>(o: Outcome<T>) -> Problem {
    match o {
        Outcome::Ok { value } => panic!("passed: {value:?}"),
        Outcome::Problem { problem } => problem,
    }
}

/// The window's WebSocket to `url` (the door), with `origin` when given.
async fn window(url: &str, origin: Option<&str>) -> Result<Ws, String> {
    let mut req = url.into_client_request().unwrap();
    if let Some(o) = origin {
        req.headers_mut().insert("origin", o.parse().unwrap());
    }
    let addr = url
        .trim_start_matches("ws://")
        .split('/')
        .next()
        .unwrap()
        .to_string();
    let tcp = tokio::net::TcpStream::connect(addr).await.unwrap();
    tokio_tungstenite::client_async(req, tcp)
        .await
        .map(|(ws, _)| ws)
        .map_err(|e| e.to_string())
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

fn hello(token: &str) -> ToServer {
    ToServer::Hello {
        version: env!("CARGO_PKG_VERSION").into(),
        token: token.into(),
        session: None,
        protocol: Some(proto::PROTOCOL),
        min_protocol: Some(proto::MIN_SERVER_PROTOCOL),
    }
}

/// The server `id` taken by `servers` at `url`, then its door up.
async fn up(servers: &Arc<Servers>, id: &str) -> crate::servers::Link {
    for _ in 0..100 {
        if let Some(link) = servers.link_of(id) {
            if link.tunnel == TunnelState::Up {
                return link;
            }
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("the door of {id} not up: {:?}", servers.link_of(id));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_computer_takes_a_server_by_its_https_address_and_its_window_opens_through_the_door_by_a_signed_challenge(
) {
    let (dir, _h, api, own) = own_tls("ex3-open", None, None).await;
    let (servers, root) = computer(&dir, "client");
    let (owner, claim_key) = keys_of(&servers);
    api.set_claim(Some(ClaimConfig {
        server: own.id(),
        owner: Some(owner),
        claim_key: Some(claim_key),
        code: None,
        setup: Default::default(),
    }));
    let url = format!("https://{}", api.addr());
    let id = ok(servers
        .claim(
            &Settings::default(),
            &root,
            ServerClaimAsk {
                url: url.clone(),
                name: "Travail".into(),
                device: "Portable".into(),
                ..Default::default()
            },
        )
        .await);
    // Its own certificate pinned (proved by the claim key); the device there one of this computer's key, no token.
    assert_eq!(
        pinned_fingerprint(&root, &url),
        Some(own.fingerprint().display())
    );
    let devices = api.devices().list();
    assert_eq!(devices.len(), 1);
    assert_eq!(devices[0].scope, Scope::Computer);
    assert_eq!(
        devices[0].desk.as_ref().map(|d| d.public_key.clone()),
        Some(servers.owner_line().unwrap())
    );
    let view = servers.view();
    let known = &view.servers[0];
    assert_eq!(known.address, url);
    let https = known.known.https.clone().unwrap();
    assert_eq!(https.device_id.as_deref(), Some(devices[0].id.as_str()));
    assert_eq!(https.fingerprint, Some(own.fingerprint().display()));

    // The window goes on it: through the door, the key's proof.
    ok(servers.open(&id).await);
    assert_eq!(servers.active().as_deref(), Some(id.as_str()));
    let link = up(&servers, &id).await;
    assert!(link.url.starts_with("ws://127.0.0.1:"), "{}", link.url);
    assert!(!link.token.is_empty());
    // As the window does: hello with the link's token (the door's secret), then calls relayed both ways.
    let mut ws = window(&link.url, Some("http://tauri.localhost"))
        .await
        .unwrap();
    send(&mut ws, &hello(&link.token)).await;
    assert!(
        matches!(next(&mut ws).await, Some(ToClient::Welcome { .. })),
        "welcomed through the door"
    );
    send(&mut ws, &ToServer::Ping { id: 7 }).await;
    let mut pong = false;
    for _ in 0..20 {
        if let Some(ToClient::Pong { id: 7 }) = next(&mut ws).await {
            pong = true;
            break;
        }
    }
    assert!(pong, "the door relays the window's messages");

    // The door's secret: another program of this computer reaches nothing without it.
    let mut other = window(&link.url, None).await.unwrap();
    send(&mut other, &hello("not-the-door-s-secret")).await;
    match next(&mut other).await {
        Some(ToClient::Refused { code, .. }) => assert_eq!(code, codes::TOKEN),
        m => panic!("refused: {m:?}"),
    }
    // A web page of this machine: refused before any message.
    assert!(window(&link.url, Some("https://evil.example.test"))
        .await
        .is_err());
    servers.shutdown();
}

#[tokio::test(flavor = "multi_thread")]
async fn without_the_key_or_with_a_key_revoked_the_server_refuses_and_says_by_whom() {
    let (dir, _h, api, own) = own_tls("ex3-refused", None, None).await;
    let (servers, root) = computer(&dir, "client");
    let (owner, claim_key) = keys_of(&servers);
    api.set_claim(Some(ClaimConfig {
        server: own.id(),
        owner: Some(owner),
        claim_key: Some(claim_key),
        code: None,
        setup: Default::default(),
    }));
    let url = format!("https://{}", api.addr());
    let id = ok(servers
        .claim(
            &Settings::default(),
            &root,
            ServerClaimAsk {
                url: url.clone(),
                name: "Travail".into(),
                device: "Portable".into(),
                ..Default::default()
            },
        )
        .await);
    let device = api.devices().list()[0].clone();
    // Straight to the server, without the key: no token opens a device of a key, another key's signature neither.
    let tls = crate::servertrust::client_for(&Settings::default(), &root, &url)
        .unwrap()
        .tls;
    let mut ws = crate::servers::claim::open(&Settings::default(), &url, tls.clone())
        .await
        .unwrap();
    crate::servers::claim::send(&mut ws, &hello(""))
        .await
        .unwrap();
    match crate::servers::claim::next(&mut ws).await {
        Ok(ToClient::Refused { code, .. }) => assert_eq!(code, codes::TOKEN),
        m => panic!("refused: {m:?}"),
    }
    let mut ws = crate::servers::claim::open(&Settings::default(), &url, tls.clone())
        .await
        .unwrap();
    let prove = |address: Option<String>| ToServer::Prove {
        version: env!("CARGO_PKG_VERSION").into(),
        device: device.id.clone(),
        session: None,
        forget: false,
        protocol: Some(proto::PROTOCOL),
        min_protocol: Some(proto::MIN_SERVER_PROTOCOL),
        address,
        update: None,
        rotate: false,
    };
    crate::servers::claim::send(&mut ws, &prove(Some(url.clone())))
        .await
        .unwrap();
    let Ok(ToClient::Challenge { challenge }) = crate::servers::claim::next(&mut ws).await else {
        panic!("a challenge");
    };
    let message = c::desk_message(
        "connect",
        &challenge,
        &url,
        Some(&own.fingerprint().hex()),
        &device.id,
        env!("CARGO_PKG_VERSION"),
    );
    crate::servers::claim::send(
        &mut ws,
        &ToServer::Proof {
            challenge,
            signature: c::sign(&[12; 32], &message),
        },
    )
    .await
    .unwrap();
    match crate::servers::claim::next(&mut ws).await {
        Ok(ToClient::Refused { code, .. }) => assert_eq!(code, codes::TOKEN),
        m => panic!("another key refused: {m:?}"),
    }
    // Its proof without the address it reached: refused before any challenge.
    let mut ws = crate::servers::claim::open(&Settings::default(), &url, tls)
        .await
        .unwrap();
    crate::servers::claim::send(&mut ws, &prove(None))
        .await
        .unwrap();
    assert!(matches!(
        crate::servers::claim::next(&mut ws).await,
        Ok(ToClient::Refused { .. })
    ));

    // With its key, it opens; revoked, it is refused and the window says when and by whom.
    ok(servers.open(&id).await);
    servers.leave();
    assert!(api.devices().revoke(&device.id).unwrap());
    match problem_of(servers.open(&id).await) {
        Problem::Revoked { revoked } => assert!(revoked.is_some(), "the trace said"),
        p => panic!("revoked: {p:?}"),
    }
    servers.shutdown();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_certificate_changed_without_the_old_key_s_signature_is_refused_and_nothing_is_sent() {
    let (dir, _h, api, own) = own_tls("ex3-changed", None, None).await;
    let (servers, root) = computer(&dir, "client");
    let (owner, claim_key) = keys_of(&servers);
    api.set_claim(Some(ClaimConfig {
        server: own.id(),
        owner: Some(owner),
        claim_key: Some(claim_key),
        code: None,
        setup: Default::default(),
    }));
    let url = format!("https://{}", api.addr());
    let id = ok(servers
        .claim(
            &Settings::default(),
            &root,
            ServerClaimAsk {
                url: url.clone(),
                name: "Travail".into(),
                ..Default::default()
            },
        )
        .await);
    // The pin says another certificate (a server reinstalled, or someone in between): the door refuses.
    let origin = escouade_cert::verify::origin_of(&url).unwrap();
    let pinned = pins(&root).get(&origin).unwrap();
    pins(&root)
        .set(
            &origin,
            Some(escouade_cert::verify::Pin {
                fingerprint: escouade_cert::Fingerprint([9; 32]),
                ..pinned
            }),
        )
        .unwrap();
    let seen_before = api.devices().list()[0].last_seen;
    match problem_of(servers.open(&id).await) {
        Problem::Refused { code, message } => {
            assert_eq!(code, crate::servers::https::CERTIFICATE);
            assert!(!message.is_empty());
        }
        p => panic!("the certificate refused: {p:?}"),
    }
    // Nothing reached the server's API: its device never seen.
    assert_eq!(api.devices().list()[0].last_seen, seen_before);
    // The space stays down until the user does something.
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(matches!(
        servers.link_of(&id).unwrap().tunnel,
        TunnelState::Failed { .. }
    ));
    servers.shutdown();
}

#[tokio::test(flavor = "multi_thread")]
async fn renouveler_le_certificat_from_the_space_is_followed_and_the_space_still_opens() {
    let (dir, _h, api, own) = own_tls("ex3-rotate", None, None).await;
    let (servers, root) = computer(&dir, "client");
    let (owner, claim_key) = keys_of(&servers);
    api.set_claim(Some(ClaimConfig {
        server: own.id(),
        owner: Some(owner),
        claim_key: Some(claim_key),
        code: None,
        setup: Default::default(),
    }));
    let url = format!("https://{}", api.addr());
    let id = ok(servers
        .claim(
            &Settings::default(),
            &root,
            ServerClaimAsk {
                url: url.clone(),
                name: "Travail".into(),
                ..Default::default()
            },
        )
        .await);
    let before = own.fingerprint().display();
    let new = servers.rotate_certificate(&id).await.unwrap();
    assert_ne!(new, before);
    assert_eq!(new, own.fingerprint().display());
    assert_eq!(pinned_fingerprint(&root, &url), Some(new.clone()));
    assert_eq!(
        servers.view().servers[0]
            .known
            .https
            .as_ref()
            .unwrap()
            .fingerprint,
        Some(new)
    );
    // The space opens on the new certificate, its key's proof bound to it.
    ok(servers.open(&id).await);
    servers.shutdown();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_second_computer_pairs_by_the_owner_s_code_and_the_fingerprint_shown_with_it() {
    let (dir, h, api, own) = own_tls("ex3-pair", None, None).await;
    let (first, first_root) = computer(&dir, "first");
    let (owner, claim_key) = keys_of(&first);
    api.set_claim(Some(ClaimConfig {
        server: own.id(),
        owner: Some(owner),
        claim_key: Some(claim_key),
        code: None,
        setup: Default::default(),
    }));
    let url = format!("https://{}", api.addr());
    ok(first
        .claim(
            &Settings::default(),
            &first_root,
            ServerClaimAsk {
                url: url.clone(),
                ..Default::default()
            },
        )
        .await);
    let code = crate::remoteapi::pairing::create_by(&h.core.data, crate::model::now_ms(), None)
        .unwrap()
        .text;
    let (second, second_root) = computer(&dir, "second");
    // Without the fingerprint, its certificate unknown here: nothing leaves, the code not spent.
    let refused = problem_of(
        second
            .pair_https(
                &Settings::default(),
                &second_root,
                ServerPairAsk {
                    url: url.clone(),
                    code: code.clone(),
                    ..Default::default()
                },
            )
            .await,
    );
    assert!(
        matches!(&refused, Problem::Refused { code, .. } if code == "pair-proof"),
        "{refused:?}"
    );
    let id = ok(second
        .pair_https(
            &Settings::default(),
            &second_root,
            // As the owner's window shows it: the code, then the short fingerprint.
            ServerPairAsk {
                url: url.clone(),
                code: format!("{code} · {}", own.fingerprint().short()),
                name: "Travail".into(),
                device: "Fixe".into(),
                pasted: None,
            },
        )
        .await);
    let fixe = api
        .devices()
        .list()
        .into_iter()
        .find(|d| d.name == "Fixe")
        .unwrap();
    assert_eq!(
        fixe.desk.map(|d| d.public_key),
        Some(second.owner_line().unwrap())
    );
    ok(second.open(&id).await);
    // « Retirer »: revoked there, its pin forgotten here.
    assert!(second.forget(&id).await);
    assert!(pinned_fingerprint(&second_root, &url).is_none());
    assert!(!api.devices().list().iter().any(|d| d.name == "Fixe"));
    first.shutdown();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_server_claimed_with_ex2_by_a_token_joins_the_servers_and_opens_over_https() {
    let (dir, _h, api, own) = own_tls("ex3-legacy", None, None).await;
    let root = dir.join("client");
    std::fs::create_dir_all(&root).unwrap();
    let url = format!("https://{}", api.addr());
    // EX-2's claim: a device of a token, kept in the keychain, the server in `claimed`.
    let store: Arc<dyn SecretStore> = Arc::new(MemoryStore::default());
    let (owner2, claim_key2) = {
        let l = crate::servers::claim::lines(&*store).unwrap();
        (
            OwnerKey::parse(&l.owner).unwrap(),
            <[u8; 32]>::try_from(hex::decode(&l.claim_key).unwrap()).unwrap(),
        )
    };
    api.set_claim(Some(ClaimConfig {
        server: own.id(),
        owner: Some(owner2),
        claim_key: Some(claim_key2),
        code: None,
        setup: Default::default(),
    }));
    let claimed = crate::servers::claim::claim(
        &Settings::default(),
        &root,
        &url,
        "Portable",
        crate::servers::claim::ClaimWay::Owner {
            seed: crate::servers::claim::owner_seed(&*store).unwrap(),
            claim_key: Some(claim_key2),
            pasted: None,
        },
    )
    .await
    .unwrap();
    assert!(!claimed.token.is_empty());
    store.set("server-token-old1", &claimed.token).unwrap();
    std::fs::write(
        root.join(crate::servers::FILE),
        serde_json::json!({
            "servers": [],
            "claimed": [{
                "id": "old1", "name": "Travail", "url": url, "device": "Portable",
                "addedAt": 1, "fingerprint": claimed.fingerprint
            }]
        })
        .to_string(),
    )
    .unwrap();
    let servers = Servers::load(
        &root,
        store,
        env!("CARGO_PKG_VERSION").into(),
        Arc::new(|_: &str| Ok(())),
    );
    let view = servers.view();
    assert_eq!(view.servers.len(), 1);
    let https = view.servers[0].known.https.clone().unwrap();
    assert_eq!((https.url.as_str(), https.device_id), (url.as_str(), None));
    // Written once in the servers, `claimed` gone.
    let file = std::fs::read_to_string(root.join(crate::servers::FILE)).unwrap();
    assert!(!file.contains("\"claimed\""), "{file}");
    ok(servers.open("old1").await);
    servers.shutdown();
}

#[tokio::test(flavor = "multi_thread")]
async fn http_elsewhere_than_the_loopback_is_refused_before_anything_leaves() {
    let dir = std::env::temp_dir().join(format!("escouade-ex3-http-{}", crate::model::new_id()));
    let (servers, root) = computer(&dir, "client");
    let refused = problem_of(
        servers
            .claim(
                &Settings::default(),
                &root,
                ServerClaimAsk {
                    url: "http://escouade.example.test".into(),
                    ..Default::default()
                },
            )
            .await,
    );
    assert!(
        matches!(&refused, Problem::Refused { code, .. } if code.starts_with("claim-")),
        "{refused:?}"
    );
    assert!(servers.view().servers.is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

/// A TLS handshake with the server at `addr`, its own certificate pinned: done, or why not.
async fn tls_handshake(addr: std::net::SocketAddr, own: &OwnCert) -> Result<(), String> {
    // The public verifier needs a root; the certificate is taken by its pin.
    let mut roots = rustls::RootCertStore::empty();
    roots.add(own.cert_der().into()).unwrap();
    let config = escouade_cert::verify::client_config(
        escouade_cert::verify::public_verifier(roots),
        escouade_cert::Accept::Pinned(own.fingerprint()),
        Arc::new(std::sync::Mutex::new(None)),
    );
    let tcp = tokio::net::TcpStream::connect(addr)
        .await
        .map_err(|e| e.to_string())?;
    let name = rustls::pki_types::ServerName::try_from("127.0.0.1").unwrap();
    tokio::time::timeout(
        Duration::from_secs(4),
        tokio_rustls::TlsConnector::from(Arc::new(config)).connect(name, tcp),
    )
    .await
    .map_err(|_| "no answer".to_string())?
    .map(|_| ())
    .map_err(|e| e.to_string())
}

/// Connections that open and say nothing, `n` of them, from this machine.
async fn mute(addr: std::net::SocketAddr, n: usize) -> Vec<tokio::net::TcpStream> {
    let mut all = Vec::with_capacity(n);
    for _ in 0..n {
        all.push(tokio::net::TcpStream::connect(addr).await.unwrap());
    }
    // The server has accepted them all.
    tokio::time::sleep(Duration::from_millis(300)).await;
    all
}

/// SR8G-03: the TLS handshakes under way are bounded, in all and by source; past a bound, the oldest is let go for the
/// newest, never the newest refused. Connections that say nothing, past the bound, and renewed, never keep a client
/// out of the server's https socket.
#[tokio::test(flavor = "multi_thread")]
async fn connections_that_say_nothing_past_the_tls_bound_never_keep_a_client_out() {
    let (dir, _h, api, own) = own_tls("sr8g03-mute", None, None).await;
    let addr = api.addr();
    tls_handshake(addr, &own)
        .await
        .expect("a handshake at rest");
    let first = mute(addr, 100).await;
    for i in 0..3 {
        tls_handshake(addr, &own).await.unwrap_or_else(|e| {
            panic!("handshake {i} under 100 connections that say nothing: {e}")
        });
    }
    // Renewed: as many again, the first still open.
    let again = mute(addr, 100).await;
    tls_handshake(addr, &own)
        .await
        .expect("a handshake under renewed connections that say nothing");
    assert!(
        api.counts()
            .turned_away
            .load(std::sync::atomic::Ordering::Relaxed)
            > 0
    );
    drop((first, again));
    let _ = std::fs::remove_dir_all(&dir);
}
