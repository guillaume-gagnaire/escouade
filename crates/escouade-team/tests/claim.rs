//! The claim of a new team server from the client (MT-2, `docs/TEAM-MULTI.md` §5), over the server's own certificate:
//! the MAC of `ESCOUADE_CLAIM_KEY` and the line of the log are checked against the certificate presented **before**
//! anything is signed, sent or pinned; a wrong proof leaves the server open and nothing pinned.

use std::sync::Arc;

use ed25519_dalek::SigningKey;
use escouade_cert::claim::OwnerKey;
use escouade_cert::client::Way;
use escouade_cert::verify::{origin_of, public_verifier};
use escouade_cert::{Fingerprint, PinStore, ProofError};
use escouade_team::claim::{claim, By, ClaimError};
use escouade_team_server::config::Config;
use escouade_team_server::tls::serving;
use escouade_team_server::Server;

const OWNER: [u8; 32] = [7; 32];
const CLAIM_KEY: [u8; 32] = [3; 32];

fn roots() -> rustls::RootCertStore {
    let ca = rcgen::generate_simple_self_signed(vec!["Test authority".into()]).unwrap();
    let mut roots = rustls::RootCertStore::empty();
    roots.add(ca.cert.der().clone()).unwrap();
    roots
}

fn builder() -> reqwest::ClientBuilder {
    reqwest::Client::builder()
        .no_proxy()
        .timeout(std::time::Duration::from_secs(30))
}

/// A new team server over its own certificate, on the loopback in https.
struct Own {
    server: Arc<Server>,
    url: String,
    fingerprint: Fingerprint,
    _data: tempfile::TempDir,
    _stop: tokio::sync::oneshot::Sender<()>,
}

async fn own_server(change: impl FnOnce(&mut Config)) -> Own {
    let data = tempfile::tempdir().unwrap();
    let mut config = Config::in_folder(data.path());
    config.rates.pairing.burst = 100_000.0;
    config.rates.pairing.per_second = 100_000.0;
    change(&mut config);
    let names = vec!["localhost".to_string(), "127.0.0.1".to_string()];
    let s = serving(None, None, false, false, data.path(), &names).unwrap();
    let fingerprint = s.own.as_ref().unwrap().fingerprint();
    let server = Arc::new(Server::open(config).await.unwrap());
    server.set_tls(s.mode, s.own.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("https://{}", listener.local_addr().unwrap());
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let served = server.clone();
    let tls = s.tls;
    tokio::spawn(async move {
        let _ = served
            .serve(listener, tls, async {
                let _ = stopped.await;
            })
            .await;
    });
    Own {
        server,
        url,
        fingerprint,
        _data: data,
        _stop: stop,
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_claim_key_proves_the_certificate_before_anything_is_signed_or_pinned() {
    let s = own_server(|c| {
        c.claim.owner = Some(OwnerKey::of_seed(&OWNER));
        c.claim.claim_key = Some(CLAIM_KEY);
    })
    .await;
    let pins = PinStore::in_memory();
    let way = Way {
        pins: &pins,
        public: public_verifier(roots()),
        builder: &builder,
    };
    let origin = origin_of(&s.url).unwrap();
    let device = SigningKey::from_bytes(&[5; 32]).verifying_key();

    // Another claim key: the MAC does not hold, nothing pinned, nothing signed, the server open still.
    let wrong = claim(
        &way,
        &s.url,
        &device,
        By::Owner {
            seed: &OWNER,
            claim_key: Some(&[9; 32]),
            pasted: None,
        },
    )
    .await;
    assert!(
        matches!(wrong, Err(ClaimError::Proof(ProofError::Mismatch))),
        "{:?}",
        wrong.err()
    );
    assert!(pins.get(&origin).is_none());
    assert!(s.server.app().claim.is_open());
    assert!(s.server.app().claim.has_claim_key());
    // No proof at all: refused before anything leaves.
    let none = claim(
        &way,
        &s.url,
        &device,
        By::Owner {
            seed: &OWNER,
            claim_key: None,
            pasted: None,
        },
    )
    .await;
    assert!(matches!(none, Err(ClaimError::NeedsProof)));

    // The key Escouade posed: proved, pinned, signed, taken; the server forgot its claim key.
    let taken = claim(
        &way,
        &s.url,
        &device,
        By::Owner {
            seed: &OWNER,
            claim_key: Some(&CLAIM_KEY),
            pasted: None,
        },
    )
    .await
    .unwrap();
    assert!(taken.used_claim_key);
    assert_eq!(taken.fingerprint, Some(s.fingerprint));
    assert_eq!(pins.get(&origin).unwrap().fingerprint, s.fingerprint);
    assert!(!s.server.app().claim.is_open());
    assert!(!s.server.app().claim.has_claim_key());
    // The pinned client goes on: the owner's device signs in through it (its challenge answered).
    let r = taken
        .ready
        .client
        .get(format!("{}/.well-known/escouade", s.url))
        .send()
        .await
        .unwrap();
    let wk = escouade_cert::WellKnown::read(&r.bytes().await.unwrap()).unwrap();
    assert_eq!(wk.claimable, Some(false));

    // Taken: a second claim, by the same key, is refused.
    let again = claim(
        &way,
        &s.url,
        &SigningKey::from_bytes(&[6; 32]).verifying_key(),
        By::Owner {
            seed: &OWNER,
            claim_key: Some(&CLAIM_KEY),
            pasted: None,
        },
    )
    .await;
    assert!(
        matches!(&again, Err(ClaimError::Refused { status: 409, error }) if error == "taken"),
        "{:?}",
        again.err()
    );
}

/// An http server of the loopback that gives `head` to each request, then `body` bytes as long as they are taken; what it
/// was asked, and how many of them it wrote.
async fn answering(head: String, body: usize) -> (String, Arc<std::sync::Mutex<(u32, usize)>>) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let seen = Arc::new(std::sync::Mutex::new((0, 0)));
    let s = seen.clone();
    tokio::spawn(async move {
        while let Ok((mut tcp, _)) = listener.accept().await {
            let mut chunk = vec![0u8; 16 << 10];
            if tcp.read(&mut chunk).await.unwrap_or(0) == 0 {
                continue;
            }
            s.lock().unwrap().0 += 1;
            if tcp.write_all(head.as_bytes()).await.is_err() {
                continue;
            }
            let mut left = body;
            while left > 0 {
                let Ok(n) = tcp.write(&chunk[..left.min(16 << 10)]).await else {
                    break;
                };
                left -= n;
                s.lock().unwrap().1 += n;
            }
        }
    });
    (url, seen)
}

/// The claim and the team's client follow no redirect, and say where the address sends; the claim stops reading an answer
/// that does not end (ESC-909).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn neither_the_claim_nor_the_client_follows_a_redirect_nor_reads_without_an_end() {
    use escouade_team::client::{Call, HttpTransport, Transport};
    let (elsewhere, asked) = answering("HTTP/1.1 200 OK\r\n\r\n".into(), 0).await;
    let (url, _) = answering(
        format!("HTTP/1.1 307 Temporary Redirect\r\nlocation: {elsewhere}/v2\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"),
        0,
    )
    .await;
    let pins = PinStore::in_memory();
    let way = Way {
        pins: &pins,
        public: public_verifier(roots()),
        builder: &builder,
    };
    let device = SigningKey::from_bytes(&[5; 32]).verifying_key();
    let by = || By::Owner {
        seed: &OWNER,
        claim_key: Some(&CLAIM_KEY),
        pasted: None,
    };
    let to = format!("{elsewhere}/v2");
    let refused = claim(&way, &url, &device, by()).await;
    assert!(
        matches!(&refused, Err(ClaimError::Refusal(escouade_cert::Refusal::Redirects { to: t, .. })) if *t == to),
        "{:?}",
        refused.err()
    );
    let client = escouade_cert::client::secure(&way, &url).unwrap().client;
    let transport = HttpTransport::new(&url, client, None, None).unwrap();
    let call = Call {
        method: escouade_team::client::Method::Post,
        path: "/v2/session".into(),
        token: Some("a-token".into()),
        body: b"x".to_vec(),
        content_type: Some("application/cbor"),
    };
    match transport.call(call).await {
        Err(escouade_team::ClientError::Redirected(t)) => assert_eq!(t, to),
        other => panic!("{other:?}"),
    }
    assert_eq!(asked.lock().unwrap().0, 0, "nothing asked where it sends");

    let endless = 64 << 20;
    let (url, seen) = answering(
        "HTTP/1.1 200 OK\r\nconnection: close\r\n\r\n".into(),
        endless,
    )
    .await;
    assert!(claim(&way, &url, &device, by()).await.is_err());
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    assert!(
        seen.lock().unwrap().1 < endless / 4,
        "{:?}",
        seen.lock().unwrap()
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_line_of_the_log_proves_the_certificate_before_the_code_leaves() {
    let s = own_server(|_| {}).await;
    let line = s.server.claim_line().unwrap();
    // The line carries the short fingerprint of the certificate served.
    assert!(line.starts_with("Code de prise : "), "{line}");
    assert!(line.ends_with(&s.fingerprint.short()), "{line}");
    let pins = PinStore::in_memory();
    let way = Way {
        pins: &pins,
        public: public_verifier(roots()),
        builder: &builder,
    };
    let origin = origin_of(&s.url).unwrap();
    let device = SigningKey::from_bytes(&[5; 32]).verifying_key();

    // The code of the line, with the short fingerprint of another certificate: the code never leaves.
    let code_half = line.split('·').next().unwrap();
    let forged = format!("{code_half}· {}", Fingerprint([1; 32]).short());
    let refused = claim(&way, &s.url, &device, By::Code { line: &forged }).await;
    assert!(
        matches!(refused, Err(ClaimError::Proof(ProofError::Mismatch))),
        "{:?}",
        refused.err()
    );
    assert!(pins.get(&origin).is_none());

    // The line itself: proved, pinned, and the code taken at its first try (the forged line spent none: one a minute).
    let taken = claim(&way, &s.url, &device, By::Code { line: &line })
        .await
        .unwrap();
    assert!(!taken.used_claim_key);
    assert_eq!(taken.fingerprint, Some(s.fingerprint));
    assert_eq!(pins.get(&origin).unwrap().fingerprint, s.fingerprint);
    assert!(s.server.claim_line().is_none());
}

/// ESC-977: the setup key proves the server's own certificate (the MAC of its fingerprint on the challenge) before
/// anything is proved, sent or pinned: a wrong key leaves the server open, nothing pinned, and no try counted there (the
/// right key, from the same source at once, is read); the right key takes it, and the server forgets the key.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_setup_key_proves_the_certificate_before_anything_is_sent_or_pinned() {
    use escouade_cert::setup::{self, SetupKey};
    let key = SetupKey::parse(&setup::draw()).unwrap();
    let wrong = SetupKey::parse(&setup::draw()).unwrap();
    let s = own_server(|c| c.claim.setup = Some(key.clone())).await;
    let pins = PinStore::in_memory();
    let way = Way {
        pins: &pins,
        public: public_verifier(roots()),
        builder: &builder,
    };
    let origin = origin_of(&s.url).unwrap();
    let device = SigningKey::from_bytes(&[5; 32]).verifying_key();
    assert!(s.server.app().claim.has_setup());

    let refused = claim(&way, &s.url, &device, By::Setup { key: &wrong }).await;
    assert!(
        matches!(refused, Err(ClaimError::Proof(ProofError::Mismatch))),
        "{:?}",
        refused.err()
    );
    assert!(pins.get(&origin).is_none());
    assert!(s.server.app().claim.is_open());
    assert!(s.server.app().claim.has_setup());

    // At once, from the same address: had the wrong proof been sent, this one would wait its minute.
    let taken = claim(&way, &s.url, &device, By::Setup { key: &key })
        .await
        .unwrap();
    assert!(!taken.used_claim_key);
    assert_eq!(taken.fingerprint, Some(s.fingerprint));
    assert_eq!(pins.get(&origin).unwrap().fingerprint, s.fingerprint);
    assert!(!s.server.app().claim.is_open());
    assert!(!s.server.app().claim.has_setup());
    let r = taken
        .ready
        .client
        .get(format!("{}/.well-known/escouade", s.url))
        .send()
        .await
        .unwrap();
    let wk = escouade_cert::WellKnown::read(&r.bytes().await.unwrap()).unwrap();
    assert_eq!(wk.claimable, Some(false));
    assert!(!wk.features.iter().any(|f| f == "setup"));

    // Taken: the key takes it never again.
    let again = claim(
        &way,
        &s.url,
        &SigningKey::from_bytes(&[6; 32]).verifying_key(),
        By::Setup { key: &key },
    )
    .await;
    assert!(
        matches!(&again, Err(ClaimError::Refused { status: 409, error }) if error == "taken"),
        "{:?}",
        again.err()
    );
}

/// ESC-977: a server that holds its own certificate and waits for no setup key gives no MAC of it: nothing is sent.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn without_a_setup_key_on_the_server_nothing_is_sent() {
    use escouade_cert::setup::{self, SetupKey};
    let key = SetupKey::parse(&setup::draw()).unwrap();
    let s = own_server(|c| c.claim.owner = Some(OwnerKey::of_seed(&OWNER))).await;
    let pins = PinStore::in_memory();
    let way = Way {
        pins: &pins,
        public: public_verifier(roots()),
        builder: &builder,
    };
    let device = SigningKey::from_bytes(&[5; 32]).verifying_key();
    let refused = claim(&way, &s.url, &device, By::Setup { key: &key }).await;
    assert!(
        matches!(refused, Err(ClaimError::NeedsProof)),
        "{:?}",
        refused.err()
    );
    assert!(pins.get(&origin_of(&s.url).unwrap()).is_none());
    assert!(s.server.app().claim.is_open());
}
