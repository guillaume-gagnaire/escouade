//! The signed update of the server (MT-10) against a fake release on the loopback: what the releases offer; the signed
//! archive put in place of the program, or staged for the service's supervisor; a signature of another key, of another
//! archive or broken, an older version: nothing moves. The gesture is an operator's.

mod common;

use std::io::Write as _;
use std::path::Path;
use std::time::Duration;

use axum::routing::get;
use base64::Engine as _;
use blake2::{Blake2b512, Digest};
use common::*;
use ed25519_dalek::{Signer, SigningKey};
use escouade_team_server::update::wire::*;
use escouade_team_server::update::*;
use reqwest::{Method, StatusCode};

const B64: base64::engine::GeneralPurpose = base64::engine::general_purpose::STANDARD;
const CURRENT: &str = "2.4.0";
const NEW: &str = "2.5.0";

/// A minisign key of the test's own.
struct Key {
    sk: SigningKey,
    id: [u8; 8],
}

impl Key {
    fn new(seed: u8) -> Key {
        Key {
            sk: SigningKey::from_bytes(&[seed; 32]),
            id: [seed, 1, 2, 3, 4, 5, 6, 7],
        }
    }

    /// The public key file in base64, as `tauri.conf.json` holds the updater's.
    fn public(&self) -> String {
        let mut bin = b"Ed".to_vec();
        bin.extend(self.id);
        bin.extend(self.sk.verifying_key().to_bytes());
        B64.encode(format!(
            "untrusted comment: minisign public key\n{}\n",
            B64.encode(bin)
        ))
    }

    /// The signature file of `data` in base64, its trusted comment naming `name`, as `tauri signer sign` writes it.
    fn sign(&self, data: &[u8], name: &str) -> String {
        let sig = self.sk.sign(&Blake2b512::digest(data));
        let mut bin = b"ED".to_vec();
        bin.extend(self.id);
        bin.extend(sig.to_bytes());
        let comment = format!("timestamp:1764300000\tfile:{name}");
        let mut global = sig.to_bytes().to_vec();
        global.extend(comment.as_bytes());
        let global = self.sk.sign(&global);
        B64.encode(format!(
            "untrusted comment: signature from tauri secret key\n{}\ntrusted comment: {comment}\n{}\n",
            B64.encode(bin),
            B64.encode(global.to_bytes())
        ))
    }
}

fn packed(program: &[u8]) -> Vec<u8> {
    let mut tar = tar::Builder::new(Vec::new());
    for (name, bytes) in [("LICENSE", &b"GPL"[..]), (PROGRAM, program)] {
        let mut h = tar::Header::new_gnu();
        h.set_size(bytes.len() as u64);
        h.set_mode(0o755);
        h.set_cksum();
        tar.append_data(&mut h, format!("{PROGRAM}/{name}"), bytes)
            .unwrap();
    }
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    gz.write_all(&tar.into_inner().unwrap()).unwrap();
    gz.finish().unwrap()
}

fn name_of(version: &str) -> String {
    archive_name(version, arch().unwrap())
}

/// The releases: `latest.json` at `NEW`, its archive and the signature given.
async fn releases(archive: Vec<u8>, sig: String) -> String {
    let name = name_of(NEW);
    let latest = serde_json::json!({ "version": NEW }).to_string();
    let app = axum::Router::new()
        .route(
            "/latest/download/latest.json",
            get(move || async { latest }),
        )
        .route(
            &format!("/download/v{NEW}/{name}"),
            get(move || async { archive }),
        )
        .route(
            &format!("/download/v{NEW}/{name}.sig"),
            get(move || async { sig }),
        );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    url
}

/// A server at `CURRENT` that updates itself by `way` from `releases`, its program a file of the test.
async fn server(way: UpdateWay, releases: &str, key: &Key, program: &Path) -> TestServer {
    std::fs::write(program, b"the old program").unwrap();
    let config = UpdateConfig {
        way,
        releases: releases.into(),
        key: key.public(),
        program: program.to_path_buf(),
        current: CURRENT.into(),
    };
    TestServer::start_with(&Backend::Sqlite, move |c| c.update = config).await
}

async fn ask(d: &Device, to: Option<&str>) -> Answer<ServerUpdated> {
    let ask = ServerUpdateAsk {
        to: to.map(Into::into),
    };
    d.client.post("/v2/server/update", &ask).await
}

#[tokio::test]
async fn an_operator_puts_the_signed_program_in_place_and_the_server_restarts() {
    let key = Key::new(1);
    let archive = packed(b"the new program");
    let url = releases(archive.clone(), key.sign(&archive, &name_of(NEW))).await;
    let dir = tempfile::tempdir().unwrap();
    let program = dir.path().join(PROGRAM);
    let s = server(UpdateWay::Program, &url, &key, &program).await;
    let owner = s.claim_owner().await;
    let operator = s.new_account().await;
    s.name_operator(&owner, &operator.account).await;
    let admin = s.new_team().await;

    let seen: ServerUpdateInfo = operator.client.get("/v2/server/update").await.ok();
    assert_eq!(
        (seen.current.as_str(), seen.latest.as_deref(), seen.newer),
        (CURRENT, Some(NEW), true)
    );
    assert_eq!((seen.way, seen.error), (UpdateWay::Program, None));
    // A team's administrator neither sees nor does it.
    let (status, _) = admin
        .client
        .status(Method::GET, "/v2/server/update", None)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(ask(&admin, None).await.refused().1.error, "not_operator");
    // An older one is refused; the same one is nothing to do.
    assert_eq!(
        ask(&operator, Some("2.3.9")).await.refused().1.error,
        "older"
    );
    assert_eq!(
        ask(&operator, Some("../x")).await.refused().1.error,
        "bad_version"
    );
    let same = ask(&operator, Some(CURRENT)).await.ok();
    assert!(!same.restarts);
    assert_eq!(std::fs::read(&program).unwrap(), b"the old program");

    let app = s.server.app().clone();
    let stopped = tokio::spawn(async move { app.update.stopped().await });
    let done = ask(&operator, None).await.ok();
    assert_eq!(
        (done.from.as_str(), done.to.as_str(), done.restarts),
        (CURRENT, NEW, true)
    );
    assert_eq!(std::fs::read(&program).unwrap(), b"the new program");
    tokio::time::timeout(Duration::from_secs(10), stopped)
        .await
        .expect("the server is told to stop")
        .unwrap();
    assert!(s.server.app().update.runs_again());
    s.finish().await;
}

#[tokio::test]
async fn an_archive_not_signed_for_this_version_moves_nothing() {
    let key = Key::new(1);
    let archive = packed(b"the new program");
    let name = name_of(NEW);
    let other = packed(b"another program");
    for sig in [
        Key::new(2).sign(&archive, &name),
        key.sign(&other, &name),
        // The signed archive of another version, served under this one's name.
        key.sign(&archive, &name_of("2.1.0")),
        "nonsense".to_string(),
    ] {
        let url = releases(archive.clone(), sig).await;
        for way in [UpdateWay::Program, UpdateWay::Staged] {
            let dir = tempfile::tempdir().unwrap();
            let program = dir.path().join(PROGRAM);
            let s = server(way, &url, &key, &program).await;
            let owner = s.claim_owner().await;
            assert_eq!(ask(&owner, None).await.refused().1.error, "bad_signature");
            assert_eq!(std::fs::read(&program).unwrap(), b"the old program");
            assert!(!s.dir.path().join("update").exists());
            s.finish().await;
        }
    }
}

#[tokio::test]
async fn a_staged_update_is_checked_again_before_it_is_put_in_place() {
    let key = Key::new(1);
    let archive = packed(b"the new program");
    let name = name_of(NEW);
    let url = releases(archive.clone(), key.sign(&archive, &name)).await;
    let dir = tempfile::tempdir().unwrap();
    let program = dir.path().join(PROGRAM);
    let s = server(UpdateWay::Staged, &url, &key, &program).await;
    let owner = s.claim_owner().await;
    let data = s.dir.path().to_path_buf();
    assert!(ask(&owner, None).await.ok().restarts);
    // Staged alone: the service's supervisor puts it in place, with its rights, at the next start.
    assert_eq!(std::fs::read(&program).unwrap(), b"the old program");
    assert!(!s.server.app().update.runs_again());
    let staged = data.join("update");
    assert!(staged.join(&name).is_file());

    // Changed in the folder meanwhile: refused, and gone.
    std::fs::write(staged.join(&name), packed(b"a thief's program")).unwrap();
    assert!(matches!(
        apply_staged(&data, &program, &key.public(), CURRENT),
        Err(UpdateError::Signature { .. })
    ));
    assert_eq!(std::fs::read(&program).unwrap(), b"the old program");
    assert!(!staged.exists());
    assert_eq!(
        apply_staged(&data, &program, &key.public(), CURRENT).unwrap(),
        None
    );

    // An older one, well signed, left in the folder: refused too.
    let old = name_of("2.0.0");
    std::fs::create_dir(&staged).unwrap();
    std::fs::write(staged.join(&old), &archive).unwrap();
    std::fs::write(staged.join(format!("{old}.sig")), key.sign(&archive, &old)).unwrap();
    assert!(matches!(
        apply_staged(&data, &program, &key.public(), CURRENT),
        Err(UpdateError::Older { .. })
    ));

    assert!(ask(&owner, None).await.ok().restarts);
    assert_eq!(
        apply_staged(&data, &program, &key.public(), CURRENT)
            .unwrap()
            .as_deref(),
        Some(NEW)
    );
    assert_eq!(std::fs::read(&program).unwrap(), b"the new program");
    s.finish().await;
}

#[tokio::test]
async fn a_server_of_an_image_says_so_and_does_nothing_itself() {
    let key = Key::new(1);
    let url = releases(Vec::new(), String::new()).await;
    let dir = tempfile::tempdir().unwrap();
    for way in [UpdateWay::Image, UpdateWay::Coolify, UpdateWay::None] {
        let s = server(way, &url, &key, &dir.path().join(PROGRAM)).await;
        let owner = s.claim_owner().await;
        let seen: ServerUpdateInfo = owner.client.get("/v2/server/update").await.ok();
        assert_eq!((seen.way, seen.newer), (way, true));
        let (status, p) = ask(&owner, None).await.refused();
        assert_eq!(
            (status, p.error.as_str()),
            (StatusCode::CONFLICT, "not_by_itself")
        );
        s.finish().await;
    }
    // Releases out of reach: said, and the version in place is known all the same.
    let s = server(
        UpdateWay::Program,
        "http://127.0.0.1:9",
        &key,
        &dir.path().join(PROGRAM),
    )
    .await;
    let owner = s.claim_owner().await;
    let seen: ServerUpdateInfo = owner.client.get("/v2/server/update").await.ok();
    assert_eq!(
        (seen.latest, seen.newer, seen.current.as_str()),
        (None, false, CURRENT)
    );
    assert!(seen.error.is_some());
    assert_eq!(
        ask(&owner, None).await.refused().1.error,
        "releases_unreachable"
    );
    s.finish().await;
}
