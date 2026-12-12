//! EX-0 (ESC-872) on escouade-server and in the core: https by the server's own certificate but on the loopback,
//! behind a proxy or by a certificate given; its pin on a proof, nothing secret before; the rotation a computer asks,
//! followed without asking; its key never in an answer nor a backup; http refused elsewhere than on the loopback.

use std::io::Read;
use std::net::{IpAddr, SocketAddr};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use escouade_cert::client::Reached;
use escouade_cert::own::{self, OwnCert};
use escouade_cert::{Fingerprint, Kind, Proof, TlsMode};
use futures_util::{SinkExt, StreamExt};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::Message;

use crate::headless::Headless;
use crate::headless_tests::data;
use crate::model::Settings;
use crate::remoteapi::proto::{self, ToClient, ToServer};
use crate::remoteapi::server::{Limits, Listen, Served};
use crate::remoteapi::{self, codes};
use crate::remoteapi_tests::code_of;
use crate::server::cert::{self, Loopback};
use crate::server::TlsArgs;
use crate::servertrust::{client_for, pinned_fingerprint, prove, reach};

fn names() -> Vec<String> {
    vec!["vm.example.test".into(), "127.0.0.1".into()]
}

#[test]
fn the_run_server_serves_https_but_on_the_loopback_a_socket_behind_a_proxy_or_by_a_certificate_given(
) {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    let any: Option<IpAddr> = Some("0.0.0.0".parse().unwrap());
    let loopback: Option<IpAddr> = Some("127.0.0.1".parse().unwrap());
    let none = TlsArgs::default();
    // The loopback (the default), a Unix socket: http, from this machine alone; nothing drawn.
    for (listen, socket) in [(None, false), (loopback, false), (any, true)] {
        let s = cert::serving(&none, listen, socket, false, d, &names(), Loopback::Http).unwrap();
        assert!(s.tls.is_none() && s.mode.is_none() && s.own.is_none());
        assert_eq!(s.scheme(), "ws");
    }
    // Behind a proxy, said or named (--allow-host, --trust-proxy): http for it, a public certificate before it.
    let behind = TlsArgs {
        behind_proxy: true,
        ..Default::default()
    };
    for (args, proxied) in [(&behind, false), (&none, true)] {
        let s = cert::serving(args, any, false, proxied, d, &names(), Loopback::Http).unwrap();
        assert!(s.tls.is_none() && s.own.is_none());
        assert_eq!(s.mode, Some(TlsMode::Public));
    }
    assert!(!d.join(own::DIR).exists());

    // Elsewhere: its own certificate, drawn at the first start, kept at the next.
    let s = cert::serving(&none, any, false, false, d, &names(), Loopback::Http).unwrap();
    assert_eq!(s.mode, Some(TlsMode::Own));
    assert_eq!(s.scheme(), "wss");
    let first = s.own.as_ref().unwrap().fingerprint();
    assert_eq!(s.own.as_ref().unwrap().kind(), Kind::Run);
    assert!(d.join(own::DIR).join(own::KEY_FILE).exists());
    let again = cert::serving(&none, any, false, false, d, &names(), Loopback::Http).unwrap();
    assert_eq!(again.own.unwrap().fingerprint(), first);

    // A certificate without its key, or the reverse: refused.
    let elsewhere = tempfile::tempdir().unwrap();
    let (given, _) = OwnCert::load_or_create(elsewhere.path(), Kind::Run, &names()).unwrap();
    let given_dir = elsewhere.path().join(own::DIR);
    for half in [
        TlsArgs {
            cert: Some(given_dir.join(own::CERT_FILE)),
            ..Default::default()
        },
        TlsArgs {
            key: Some(given_dir.join(own::KEY_FILE)),
            ..Default::default()
        },
    ] {
        assert!(cert::serving(&half, any, false, false, d, &names(), Loopback::Http).is_err());
    }
    // A certificate given: served, said public; its own passes to it by a statement its key signs, then erased.
    let args = TlsArgs {
        cert: Some(given_dir.join(own::CERT_FILE)),
        key: Some(given_dir.join(own::KEY_FILE)),
        behind_proxy: false,
    };
    let s = cert::serving(&args, any, false, false, d, &names(), Loopback::Http).unwrap();
    assert!(s.tls.is_some() && s.own.is_none());
    assert_eq!(s.mode, Some(TlsMode::Public));
    assert!(!d.join(own::DIR).join(own::KEY_FILE).exists());
    let chain = own::chain(d);
    let last = chain.last().unwrap();
    assert_eq!((last.old, last.new), (first, given.fingerprint()));
    assert!(last.verify());
}

#[test]
fn a_server_on_the_loopback_takes_its_own_certificate_only_when_told_never_by_a_false_address() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    let loopback: Option<IpAddr> = Some("127.0.0.1".parse().unwrap());
    let none = TlsArgs::default();
    // Http, the default: the loopback stays http.
    for listen in [None, loopback] {
        let s = cert::serving(
            &none,
            listen,
            false,
            false,
            d,
            &names(),
            Loopback::default(),
        )
        .unwrap();
        assert!(s.tls.is_none() && s.mode.is_none() && s.own.is_none());
    }
    assert!(!d.join(own::DIR).exists());
    // A Unix socket stays http whatever it is told.
    let s = cert::serving(
        &none,
        None,
        true,
        false,
        d,
        &names(),
        Loopback::OwnCertificate,
    )
    .unwrap();
    assert!(s.tls.is_none() && s.mode.is_none());
    assert!(!d.join(own::DIR).exists());
    // Told so (EX-3's tests): its own certificate on the loopback, as on a host, drawn once and kept.
    for listen in [None, loopback] {
        let s = cert::serving(
            &none,
            listen,
            false,
            false,
            d,
            &names(),
            Loopback::OwnCertificate,
        )
        .unwrap();
        assert_eq!(s.mode, Some(TlsMode::Own));
        assert_eq!(s.scheme(), "wss");
        assert_eq!(s.own.as_ref().unwrap().kind(), Kind::Run);
    }
    assert!(d.join(own::DIR).join(own::KEY_FILE).exists());
    // A certificate given still comes first.
    let elsewhere = tempfile::tempdir().unwrap();
    OwnCert::load_or_create(elsewhere.path(), Kind::Run, &names()).unwrap();
    let given = elsewhere.path().join(own::DIR);
    let args = TlsArgs {
        cert: Some(given.join(own::CERT_FILE)),
        key: Some(given.join(own::KEY_FILE)),
        behind_proxy: false,
    };
    let s = cert::serving(
        &args,
        loopback,
        false,
        false,
        d,
        &names(),
        Loopback::OwnCertificate,
    )
    .unwrap();
    assert_eq!(s.mode, Some(TlsMode::Public));
}

/// The first answer of the API to `message` over wss, with `tls` (the client's configuration): Err when the handshake
/// fails (a certificate not pinned).
async fn over_wss(
    addr: SocketAddr,
    tls: Arc<rustls::ClientConfig>,
    message: &ToServer,
) -> Result<ToClient, String> {
    let tcp = tokio::net::TcpStream::connect(addr)
        .await
        .map_err(|e| e.to_string())?;
    let name = rustls::pki_types::ServerName::try_from("127.0.0.1").unwrap();
    let stream = tokio_rustls::TlsConnector::from(tls)
        .connect(name, tcp)
        .await
        .map_err(|e| e.to_string())?;
    let req = format!("wss://{addr}{}", proto::PATH)
        .into_client_request()
        .unwrap();
    let (mut ws, _) = tokio_tungstenite::client_async(req, stream)
        .await
        .map_err(|e| e.to_string())?;
    ws.send(Message::text(serde_json::to_string(message).unwrap()))
        .await
        .map_err(|e| e.to_string())?;
    match tokio::time::timeout(Duration::from_secs(60), ws.next()).await {
        Ok(Some(Ok(Message::Text(t)))) => serde_json::from_str(&t).map_err(|e| e.to_string()),
        other => Err(format!("{other:?}")),
    }
}

/// The forms a key may take in an answer: its PEM's body, its lines, its DER in base64.
fn key_forms(tls: &Path) -> Vec<String> {
    let pem = std::fs::read_to_string(tls.join(own::KEY_FILE)).unwrap();
    let body: String = pem.lines().filter(|l| !l.starts_with("-----")).collect();
    let mut forms: Vec<String> = pem
        .lines()
        .filter(|l| !l.starts_with("-----") && l.len() > 20)
        .map(String::from)
        .collect();
    forms.push(body);
    forms
}

#[tokio::test(flavor = "multi_thread")]
async fn the_run_server_s_own_certificate_is_pinned_on_a_proof_rotated_by_a_computer_and_its_key_never_served(
) {
    let (dir, data) = data("ex0-run-tls");
    let h = Headless::start(data).unwrap();
    let server_data = dir.join("server-data");
    let (own_cert, _) = OwnCert::load_or_create(&server_data, Kind::Run, &names()).unwrap();
    let own_cert = Arc::new(own_cert);
    let tls_dir = server_data.join(own::DIR);
    let old_key = key_forms(&tls_dir);
    let socket = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let api = h
        .serve_remote_on(
            Listen::Tls(socket, own_cert.server_config()),
            Limits::default(),
        )
        .await
        .unwrap();
    api.set_tls(Served {
        mode: Some(TlsMode::Own),
        own: Some(own_cert.clone()),
        data: Some(server_data.clone()),
    });
    let (_, token) = api.devices().add("Portable").unwrap();
    let (_, phone) = api
        .devices()
        .add_as("Pixel", None, remoteapi::Scope::Phone, None)
        .unwrap();
    let url = format!("https://{}", api.addr());
    let settings = Settings::default();
    let client = dir.join("client");
    std::fs::create_dir_all(&client).unwrap();
    let first = own_cert.fingerprint();

    // The probe: its own certificate, seen and not trusted; /.well-known/escouade read, nothing sent.
    let Reached::NeedsProof {
        own, well_known, ..
    } = reach(&settings, &client, &url).await.unwrap()
    else {
        panic!("a proof is needed")
    };
    assert_eq!(own.fingerprint, first);
    let wk = well_known.unwrap();
    assert_eq!((wk.escouade.as_str(), wk.tls), ("run", Some(TlsMode::Own)));
    assert!(wk.rotations.is_empty());
    // The client that carries secrets refuses it before a proof: a token does not leave.
    let secure = client_for(&settings, &client, &url).unwrap();
    assert!(secure
        .client
        .get(format!("{url}{}", escouade_cert::wellknown::PATH))
        .send()
        .await
        .is_err());
    let ask = |t: &str| ToServer::RotateCertificate { token: t.into() };
    assert!(over_wss(api.addr(), secure.tls.unwrap(), &ask(&token))
        .await
        .is_err());
    // A false proof: refused, nothing pinned.
    let other = Fingerprint::of_spki(b"another key").display();
    let e = prove(&settings, &client, &url, &Proof::Pasted(&other))
        .await
        .err()
        .unwrap();
    assert!(
        e.contains("rien n’a été envoyé") || e.contains("nothing was sent"),
        "{e}"
    );
    assert!(pinned_fingerprint(&client, &url).is_none());
    // The fingerprint of its log pasted: pinned.
    let (ready, _) = prove(&settings, &client, &url, &Proof::Pasted(&first.display()))
        .await
        .unwrap();
    assert_eq!(pinned_fingerprint(&client, &url), Some(first.display()));
    let pinned = ready.tls.unwrap();

    // Its rotation: asked by a computer alone.
    let refused = over_wss(api.addr(), pinned.clone(), &ask("not-a-token"))
        .await
        .unwrap();
    assert_eq!(code_of(&refused), Some(codes::TOKEN), "{refused:?}");
    let refused = over_wss(api.addr(), pinned.clone(), &ask(&phone))
        .await
        .unwrap();
    assert_eq!(code_of(&refused), Some(codes::SCOPE), "{refused:?}");
    assert_eq!(own_cert.fingerprint(), first);
    let rotated = over_wss(api.addr(), pinned.clone(), &ask(&token))
        .await
        .unwrap();
    let ToClient::CertificateRotated { old, new } = rotated else {
        panic!("{rotated:?}")
    };
    assert_eq!(old, first.display());
    assert_eq!(new, own_cert.fingerprint().display());
    assert_ne!(old, new);
    // The old pin no longer fits; the next reach follows the signed rotation without asking.
    assert!(over_wss(api.addr(), pinned, &ask(&token)).await.is_err());
    let Reached::Ready(ready) = reach(&settings, &client, &url).await.unwrap() else {
        panic!("the rotation is followed")
    };
    assert_eq!(pinned_fingerprint(&client, &url), Some(new.clone()));
    let wk = ready.well_known.unwrap();
    assert_eq!(wk.rotations.len(), 1);
    let refused = over_wss(api.addr(), ready.tls.unwrap(), &ask(&phone))
        .await
        .unwrap();
    assert_eq!(code_of(&refused), Some(codes::SCOPE), "{refused:?}");

    // Its keys, old and new, in no answer; the old one erased from its folder.
    let new_key = key_forms(&tls_dir);
    let body = client_for(&settings, &client, &url)
        .unwrap()
        .client
        .get(format!("{url}{}", escouade_cert::wellknown::PATH))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(body.contains("\"rotations\""), "{body}");
    let answers = format!("{body} {old} {new} {refused:?}");
    for form in old_key.iter().chain(&new_key) {
        assert!(!answers.contains(form.as_str()));
    }
    for entry in std::fs::read_dir(&tls_dir).unwrap() {
        let text = std::fs::read_to_string(entry.unwrap().path()).unwrap_or_default();
        for form in &old_key {
            assert!(!text.contains(form.as_str()));
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn well_known_is_answered_in_http_on_the_loopback_and_http_refused_elsewhere() {
    let (_dir, data) = data("ex0-run-http");
    let h = Headless::start(data).unwrap();
    let api = h.serve_remote(0).await.unwrap();
    let url = format!("http://{}{}", api.addr(), escouade_cert::wellknown::PATH);
    let answer = reqwest::get(&url).await.unwrap();
    assert_eq!(answer.status(), 200);
    let wk = escouade_cert::WellKnown::read(&answer.bytes().await.unwrap()).unwrap();
    assert_eq!(wk.escouade, "run");
    assert_eq!(wk.tls, None);
    assert!(wk.protocol.is_some());

    // http elsewhere than the loopback: refused with the words of § 4.4, nothing sent.
    let client = tempfile::tempdir().unwrap();
    let settings = Settings::default();
    for url in ["http://vm.example.test:8765", "ws://192.0.2.10/v1"] {
        let e = client_for(&settings, client.path(), url).err().unwrap();
        assert!(
            e.contains("https") && (e.contains("qu’en https") || e.contains("https alone")),
            "{e}"
        );
    }
    assert!(client_for(&settings, client.path(), "http://127.0.0.1:1").is_ok());
    assert!(client_for(&settings, client.path(), "http://localhost:1").is_ok());
}

#[test]
fn a_backup_of_the_server_leaves_the_key_of_its_own_certificate_out() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let data = home.join(".escouade");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(data.join("state.json"), "{\"projects\":[]}").unwrap();
    let (c, _) = OwnCert::load_or_create(&data, Kind::Run, &names()).unwrap();
    c.rotate().unwrap();
    let parts = crate::server::backup::parts(home, &data, &[], false);
    let (_, gz) = crate::server::backup::archive(Vec::new(), &data, &parts, &[]).unwrap();
    let mut tar = Vec::new();
    flate2::read::GzDecoder::new(&gz[..])
        .read_to_end(&mut tar)
        .unwrap();
    let mut archive = tar::Archive::new(&tar[..]);
    let entries: Vec<String> = archive
        .entries()
        .unwrap()
        .map(|e| {
            e.unwrap()
                .path()
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/")
        })
        .collect();
    let has = |end: &str| entries.iter().any(|e| e.ends_with(end));
    assert!(has("state.json"), "{entries:?}");
    assert!(
        has("tls/cert.pem") && has("tls/id") && has("tls/rotations.json"),
        "{entries:?}"
    );
    assert!(!entries.iter().any(|e| e.contains("key")), "{entries:?}");
}
