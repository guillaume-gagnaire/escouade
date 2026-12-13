//! EX-0 (`docs/TEAM-MULTI.md` § 4.5) on the team server: its own certificate drawn at the first start when it is not
//! behind a proxy, given one, nor on the loopback; `/.well-known/escouade`; the client that pins it on a proof alone;
//! the rotation the server's owner asks (MT-2; 403 to a team's administrator), followed without asking; the private key
//! that no answer carries.

mod common;

use std::path::Path;
use std::sync::Arc;

use base64::Engine as _;
use common::*;
use escouade_cert::client::{prove, reach, Reached, Way};
use escouade_cert::own::{self, OwnCert};
use escouade_cert::verify::{origin_of, public_verifier};
use escouade_cert::{rotation, Fingerprint, PinStore, Proof, Seen, TlsMode, WellKnown};
use escouade_team_server::tls::serving;
use escouade_team_server::Server;
use reqwest::{Method, StatusCode};
use rustls_pki_types::pem::PemObject;

fn names() -> Vec<String> {
    vec!["localhost".into(), "127.0.0.1".into()]
}

/// Some authority of the « system », that signed no server's own certificate.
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

/// The key's bytes as a file could give them: its PEM's base64 and its DER.
fn key_forms(data: &Path) -> Vec<Vec<u8>> {
    let pem = std::fs::read_to_string(data.join(own::DIR).join(own::KEY_FILE)).unwrap();
    let der = rustls_pki_types::PrivateKeyDer::from_pem_slice(pem.as_bytes())
        .unwrap()
        .secret_der()
        .to_vec();
    vec![
        base64::engine::general_purpose::STANDARD
            .encode(&der)
            .into_bytes(),
        // A line of the PEM, enough to be the key.
        pem.lines().nth(1).unwrap().as_bytes().to_vec(),
        der,
    ]
}

fn holds(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}

#[test]
fn https_unless_on_the_loopback_behind_a_proxy_or_given_a_certificate() {
    let data = tempfile::tempdir().unwrap();
    let tls_dir = data.path().join(own::DIR);
    // On the loopback: http, for development; nothing drawn.
    let s = serving(None, None, false, true, data.path(), &names()).unwrap();
    assert!(s.tls.is_none() && s.mode.is_none() && s.own.is_none());
    assert!(!tls_dir.exists());
    // Behind a proxy: http for the proxy alone; nothing drawn.
    let s = serving(None, None, true, false, data.path(), &names()).unwrap();
    assert!(s.tls.is_none());
    assert_eq!(s.mode, Some(TlsMode::Public));
    assert!(!tls_dir.exists());
    // Elsewhere: its own certificate, drawn at the first start, kept at the next.
    let s = serving(None, None, false, false, data.path(), &names()).unwrap();
    assert!(s.tls.is_some());
    assert_eq!(s.mode, Some(TlsMode::Own));
    let first = s.own.unwrap().fingerprint();
    assert!(tls_dir.join(own::KEY_FILE).is_file());
    let s = serving(None, None, false, false, data.path(), &names()).unwrap();
    assert_eq!(s.own.unwrap().fingerprint(), first);
    // A certificate given replaces it: the passage signed by its own key, its own key erased.
    let given = rcgen::generate_simple_self_signed(vec!["team.acme.test".into()]).unwrap();
    let (cert, key) = (data.path().join("given.pem"), data.path().join("given.key"));
    std::fs::write(&cert, given.cert.pem()).unwrap();
    std::fs::write(&key, given.signing_key.serialize_pem()).unwrap();
    let s = serving(Some(&cert), Some(&key), false, false, data.path(), &names()).unwrap();
    assert!(s.tls.is_some() && s.own.is_none());
    assert_eq!(s.mode, Some(TlsMode::Public));
    assert!(!tls_dir.join(own::KEY_FILE).exists());
    let to = Fingerprint::of_cert(given.cert.der()).unwrap();
    let chain = own::chain(data.path());
    assert_eq!(chain.last().unwrap().new, to);
    assert!(chain.last().unwrap().verify());
    assert!(serving(Some(&cert), None, false, false, data.path(), &names()).is_err());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn own_certificate_pinned_on_a_proof_rotated_by_its_owner_and_its_key_never_served() {
    let data = tempfile::tempdir().unwrap();
    let (config, _) = config(&Backend::Sqlite, data.path());
    let s = serving(None, None, false, false, data.path(), &names()).unwrap();
    let own: Arc<OwnCert> = s.own.clone().unwrap();
    let data_path = data.path().to_path_buf();
    let first_key = key_forms(&data_path);
    let server = Arc::new(Server::open(config).await.unwrap());
    server.set_tls(s.mode, s.own.clone());
    let s = TestServer::serve(server, data, None, s.tls).await;
    let url = s.base.clone();
    assert!(url.starts_with("https://127.0.0.1:"));
    let mut answers: Vec<Vec<u8>> = Vec::new();

    // The probe: its own certificate, what /.well-known/escouade says, nothing pinned yet.
    let pins = PinStore::in_memory();
    let way = Way {
        pins: &pins,
        public: public_verifier(roots()),
        builder: &builder,
    };
    let Reached::NeedsProof {
        own: seen,
        well_known,
        ..
    } = reach(&way, &url).await.unwrap()
    else {
        panic!("a proof is needed")
    };
    assert_eq!(seen.fingerprint, own.fingerprint());
    let wk = well_known.unwrap();
    assert_eq!(wk.escouade, "team");
    // The protocols of its handshake (ESC-856).
    let ours = escouade_team_server::transport::handshake::Protocols::OURS;
    assert_eq!(
        (wk.protocol, wk.min_protocol),
        (Some(ours.protocol), Some(ours.min_client))
    );
    assert_eq!(wk.tls, Some(TlsMode::Own));
    assert!(wk.rotations.is_empty());

    // The fingerprint pasted from the log: pinned; then the team's token and the device's session go, pinned.
    let pasted = own.fingerprint().display();
    let (ready, _) = prove(&way, &url, &Proof::Pasted(&pasted)).await.unwrap();
    let mut client = Client::new(&url);
    client.http = ready.client.clone();
    let token = s.recovery_token().await;
    let mut admin = Device::enroll_on(client.clone(), &token).await.unwrap();
    admin.sign_in().await.unwrap();
    assert_eq!(admin.message(b"over its own certificate").await, 1);
    let enrol = admin.enrollment_token().await;
    let mut member = Device::enroll_on(client.clone(), &enrol).await.unwrap();
    member.sign_in().await.unwrap();

    // A team's administrator renews nothing of the server, a member no more: they are no operator of it (ESC-862).
    // `POST /v2/server/certificate/rotate` is the server's owner's and its operators' (MT-2); the protocol 1 route is
    // gone.
    let first = own.fingerprint();
    for device in [&member, &admin] {
        for (path, status) in [
            ("/v2/server/certificate/rotate", StatusCode::FORBIDDEN),
            ("/v1/server/certificate/rotate", StatusCode::NOT_FOUND),
        ] {
            let r = device
                .client
                .request(Method::POST, path)
                .send()
                .await
                .unwrap();
            assert_eq!(r.status(), status, "{path}");
        }
    }
    assert_eq!(own.fingerprint(), first);
    // The server's owner, by the claim code of its log (over the pinned connection), asks the rotation.
    let mut pinned = Client::new(&url);
    pinned.http = ready.client.clone();
    let key = ed25519_dalek::SigningKey::from_bytes(&[4; 32]);
    let claimed: escouade_team_server::claim::wire::Claimed = pinned
        .post(
            "/v2/claim",
            &escouade_team_server::claim::wire::ServerClaimRequest {
                address: url.clone(),
                public_key: key.verifying_key().to_bytes().to_vec(),
                code: s.claim_code(),
                ..Default::default()
            },
        )
        .await
        .ok();
    let mut owner = Device {
        key,
        id: claimed.device,
        team: Vec::new(),
        account: claimed.account,
        client: pinned,
    };
    owner.sign_in().await.unwrap();
    let rotated: escouade_team_server::server::wire::CertificateRotated = owner
        .client
        .post(
            "/v2/server/certificate/rotate",
            &ciborium::Value::Map(Vec::new()),
        )
        .await
        .ok();
    let rotated_old = Fingerprint(rotated.old.as_slice().try_into().unwrap());
    let rotated_new = Fingerprint(rotated.new.as_slice().try_into().unwrap());
    assert_eq!(rotated_old, first);
    assert_ne!(rotated_old, rotated_new);
    assert_eq!(rotated_new, own.fingerprint());

    // The client follows without asking: the chain from the pinned fingerprint, then the new pin.
    let Reached::Ready(ready) = reach(&way, &url).await.unwrap() else {
        panic!("followed")
    };
    let pin = pins.get(&origin_of(&url).unwrap()).unwrap();
    assert_eq!(pin.fingerprint, own.fingerprint());
    assert!(matches!(ready.seen, Some(Seen::Own(_))));
    let wk = ready.well_known.unwrap();
    assert_eq!(wk.rotations.len(), 1);
    assert!(rotation::follow(
        &own.id(),
        &rotated_old,
        &wk.rotations,
        &own.fingerprint()
    ));
    admin.client.http = ready.client.clone();
    assert_eq!(admin.message(b"after the rotation").await, 2);

    // No answer carries a private key, the old one or the new one.
    let second_key = key_forms(&data_path);
    for path in [
        "/.well-known/escouade",
        "/healthz",
        "/join/00",
        "/v2/teams/:t/devices",
    ] {
        let r = admin
            .client
            .request(Method::GET, path)
            .send()
            .await
            .unwrap();
        answers.push(r.bytes().await.unwrap().to_vec());
    }
    let raw: WellKnown = serde_json::from_slice(&answers[0]).unwrap();
    assert_eq!(raw.tls, Some(TlsMode::Own));
    for answer in &answers {
        for form in first_key.iter().chain(second_key.iter()) {
            assert!(!holds(answer, form), "a key in an answer");
        }
    }
    // The old key is erased from the data folder.
    let left = std::fs::read_dir(data_path.join(own::DIR)).unwrap();
    for f in left {
        let bytes = std::fs::read(f.unwrap().path()).unwrap();
        for form in &first_key {
            assert!(!holds(&bytes, form), "the old key left in the data folder");
        }
    }
    s.finish().await;
}
