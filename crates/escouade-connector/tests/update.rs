//! The update (RP-6, § 4.7): `update` against a fake release (a key of the test's own, signatures made as minisign and
//! the Tauri signer make them), the staged file put in place as systemd's `ExecStartPre=+` does, and the automatic
//! update that waits for the streams open to end.

mod common;

use std::collections::HashMap;
use std::io::Write;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::Engine as _;
use blake2::{Blake2b512, Digest};
use common::*;
use ed25519_dalek::{Signer, SigningKey};
use escouade_connector::fetch::{Fetch, Got, Way};
use escouade_connector::update::{
    self, Applied, Asked, Auto, Done, Platform, Release, UpdateError, PROGRAM,
};

const B64: base64::engine::GeneralPurpose = base64::engine::general_purpose::STANDARD;
const BASE: &str = "https://releases.test/escouade/releases";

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

/// The program of a version, as the release packs it for `platform`.
fn packed(platform: Platform, program: &[u8]) -> Vec<u8> {
    if platform.os == "windows" {
        return program.to_vec();
    }
    let mut tar = tar::Builder::new(Vec::new());
    for (name, bytes, mode) in [
        (format!("{PROGRAM}/LICENSE"), b"GPL".to_vec(), 0o644),
        (format!("{PROGRAM}/{PROGRAM}"), program.to_vec(), 0o755),
    ] {
        let mut h = tar::Header::new_gnu();
        h.set_size(bytes.len() as u64);
        h.set_mode(mode);
        h.set_cksum();
        tar.append_data(&mut h, name, &bytes[..]).unwrap();
    }
    let raw = tar.into_inner().unwrap();
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    gz.write_all(&raw).unwrap();
    gz.finish().unwrap()
}

/// A release in memory: its files by address, and the addresses asked.
#[derive(Default)]
struct FakeRelease {
    files: Mutex<HashMap<String, Vec<u8>>>,
    asked: Mutex<Vec<String>>,
}

impl FakeRelease {
    fn latest(&self, version: &str) {
        self.files.lock().unwrap().insert(
            format!("{BASE}/latest/download/escouade-connector.json"),
            format!("{{\"version\":\"{version}\"}}").into_bytes(),
        );
    }

    /// The file of `version` and its signature by `key` (of `signed`, the bytes signed, when they differ).
    fn publish(&self, platform: Platform, version: &str, data: &[u8], sig: &str) {
        let name = platform.file_name(version);
        let url = format!("{BASE}/download/v{version}/{name}");
        let mut files = self.files.lock().unwrap();
        files.insert(url.clone(), data.to_vec());
        files.insert(format!("{url}.sig"), sig.as_bytes().to_vec());
    }

    fn downloads(&self) -> usize {
        self.asked
            .lock()
            .unwrap()
            .iter()
            .filter(|u| u.contains("/download/v"))
            .count()
    }
}

impl Fetch for FakeRelease {
    fn get<'a>(&'a self, _way: &'a Way, url: &'a str) -> Got<'a> {
        Box::pin(async move {
            self.asked.lock().unwrap().push(url.to_string());
            self.files
                .lock()
                .unwrap()
                .get(url)
                .cloned()
                .ok_or_else(|| format!("{url}: HTTP 404"))
        })
    }
}

struct Fixture {
    platform: Platform,
    key: Key,
    fake: Arc<FakeRelease>,
    release: Release,
    dir: tempfile::TempDir,
    program: std::path::PathBuf,
}

fn fixture() -> Fixture {
    let platform = Platform::this().unwrap();
    let key = Key::new(9);
    let fake = Arc::new(FakeRelease::default());
    let release = Release {
        fetch: fake.clone(),
        base: BASE.into(),
        key: key.public(),
        platform,
    };
    let dir = tempfile::tempdir().unwrap();
    let program = dir.path().join(PROGRAM);
    std::fs::write(&program, b"the program at 2.3.0").unwrap();
    Fixture {
        platform,
        key,
        fake,
        release,
        dir,
        program,
    }
}

impl Fixture {
    /// `version` published, signed by the test's key.
    fn signed(&self, version: &str) {
        let data = packed(
            self.platform,
            format!("the program at {version}").as_bytes(),
        );
        let sig = self.key.sign(&data, &self.platform.file_name(version));
        self.fake.publish(self.platform, version, &data, &sig);
    }

    async fn update(&self, asked: Asked) -> Result<Done, UpdateError> {
        update::update(
            &self.release,
            &Way::default(),
            "2.3.0",
            &asked,
            &self.program,
        )
        .await
    }

    fn program_says(&self) -> String {
        String::from_utf8(std::fs::read(&self.program).unwrap()).unwrap()
    }

    fn old(&self) -> std::path::PathBuf {
        self.dir.path().join(format!("{PROGRAM}.old"))
    }
}

#[tokio::test]
async fn a_good_signature_puts_the_version_in_place_and_keeps_the_old_one() {
    let f = fixture();
    f.fake.latest("2.3.1");
    f.signed("2.3.1");
    let done = f.update(Asked::default()).await.unwrap();
    assert_eq!(
        done,
        Done::Installed {
            from: "2.3.0".into(),
            to: "2.3.1".into(),
            old: f.old(),
        }
    );
    assert_eq!(f.program_says(), "the program at 2.3.1");
    assert_eq!(std::fs::read(f.old()).unwrap(), b"the program at 2.3.0");
}

#[tokio::test]
async fn to_names_the_version_and_check_changes_nothing() {
    let f = fixture();
    f.fake.latest("2.3.1");
    f.signed("2.3.4");
    let done = f
        .update(Asked {
            to: Some("2.3.4".into()),
            check: true,
        })
        .await
        .unwrap();
    assert_eq!(
        done,
        Done::Available {
            current: "2.3.0".into(),
            target: "2.3.4".into()
        }
    );
    assert_eq!(f.program_says(), "the program at 2.3.0");
    assert_eq!(f.fake.downloads(), 0, "--check downloads nothing");
    f.update(Asked {
        to: Some("2.3.4".into()),
        check: false,
    })
    .await
    .unwrap();
    assert_eq!(f.program_says(), "the program at 2.3.4");
    // Its own version: up to date, nothing downloaded.
    f.fake.latest("2.3.0");
    let f2 = fixture();
    f2.fake.latest("2.3.0");
    assert_eq!(
        f2.update(Asked::default()).await.unwrap(),
        Done::UpToDate("2.3.0".into())
    );
}

#[tokio::test]
async fn a_bad_signature_changes_nothing() {
    let f = fixture();
    f.fake.latest("2.3.1");
    // The file changed after it was signed.
    let data = packed(f.platform, b"the program at 2.3.1");
    let sig = f.key.sign(&data, &f.platform.file_name("2.3.1"));
    let mut changed = data.clone();
    changed.push(b'x');
    f.fake.publish(f.platform, "2.3.1", &changed, &sig);
    let e = f.update(Asked::default()).await.unwrap_err();
    assert!(matches!(e, UpdateError::Signature { .. }), "{e}");
    assert_eq!(f.program_says(), "the program at 2.3.0");
    assert!(!f.old().exists());

    // Signed by another key.
    let other = Key::new(3);
    let sig = other.sign(&data, &f.platform.file_name("2.3.1"));
    f.fake.publish(f.platform, "2.3.1", &data, &sig);
    let e = f.update(Asked::default()).await.unwrap_err();
    assert!(matches!(e, UpdateError::Signature { .. }), "{e}");

    // The signed file of another version served under this one's name.
    let sig = f.key.sign(&data, &f.platform.file_name("2.3.0"));
    f.fake.publish(f.platform, "2.3.1", &data, &sig);
    let e = f.update(Asked::default()).await.unwrap_err();
    assert!(e.to_string().contains("does not name"), "{e}");
    assert_eq!(f.program_says(), "the program at 2.3.0");
    assert!(!f.old().exists());
}

#[tokio::test]
async fn an_older_version_is_refused() {
    let f = fixture();
    f.fake.latest("2.2.9");
    f.signed("2.2.9");
    let e = f.update(Asked::default()).await.unwrap_err();
    assert!(matches!(e, UpdateError::Older { .. }), "{e}");
    let e = f
        .update(Asked {
            to: Some("2.2.9".into()),
            check: false,
        })
        .await
        .unwrap_err();
    assert!(matches!(e, UpdateError::Older { .. }), "{e}");
    assert_eq!(f.fake.downloads(), 0);
    assert_eq!(f.program_says(), "the program at 2.3.0");
}

fn stage(f: &Fixture, state: &Path, version: &str, data: &[u8], sig: &str) {
    let dir = state.join(update::STAGED);
    std::fs::create_dir_all(&dir).unwrap();
    let name = f.platform.file_name(version);
    std::fs::write(dir.join(&name), data).unwrap();
    std::fs::write(dir.join(format!("{name}.sig")), sig).unwrap();
}

#[test]
fn a_staged_file_is_checked_again_before_it_is_put_in_place() {
    let f = fixture();
    let state = tempfile::tempdir().unwrap();
    let apply = || {
        update::apply_staged(
            state.path(),
            &f.key.public(),
            f.platform,
            "2.3.0",
            &f.program,
        )
    };
    assert_eq!(apply(), Applied::Nothing);

    // Changed in the state folder (the service's to write): refused, removed, nothing changed.
    let data = packed(f.platform, b"the program at 2.4.0");
    let sig = f.key.sign(&data, &f.platform.file_name("2.4.0"));
    let mut changed = data.clone();
    changed[10] ^= 1;
    stage(&f, state.path(), "2.4.0", &changed, &sig);
    assert!(matches!(apply(), Applied::Refused(_)));
    assert!(!state.path().join(update::STAGED).exists());
    assert_eq!(f.program_says(), "the program at 2.3.0");

    // An older version, signed: refused.
    let old = packed(f.platform, b"the program at 2.2.0");
    let sig_old = f.key.sign(&old, &f.platform.file_name("2.2.0"));
    stage(&f, state.path(), "2.2.0", &old, &sig_old);
    assert!(matches!(apply(), Applied::Refused(why) if why.contains("older")));

    // Good: put in place, the old one kept, the staged files removed.
    stage(&f, state.path(), "2.4.0", &data, &sig);
    assert_eq!(
        apply(),
        Applied::Installed {
            to: "2.4.0".into(),
            old: f.old()
        }
    );
    assert_eq!(f.program_says(), "the program at 2.4.0");
    assert_eq!(std::fs::read(f.old()).unwrap(), b"the program at 2.3.0");
    assert!(!state.path().join(update::STAGED).exists());
}

/// A version far above the crate's, which the automatic update compares with its own.
const NEXT: &str = "99.0.0";

fn auto_fixture() -> (Fixture, tempfile::TempDir, Arc<Auto>) {
    let f = fixture();
    f.fake.latest(NEXT);
    f.signed(NEXT);
    let staging = tempfile::tempdir().unwrap();
    let auto = Arc::new(
        Auto::new(f.release.clone(), staging.path().to_path_buf())
            .with_periods(Duration::from_millis(400), Duration::from_secs(3600)),
    );
    (f, staging, auto)
}

#[tokio::test]
async fn the_automatic_update_waits_for_the_streams_open() {
    let echo = echo().await;
    let p = echo.port;
    let dns = FakeDns::new();
    dns.set("a.acme.test", &[&["127.0.0.1"]]);
    let (f, staging, auto) = auto_fixture();
    let mut setup = Setup::new(
        format!("allow = [\"a.acme.test:{p}\"]\nauto_update = true"),
        dns,
    );
    setup.auto = Some(auto.clone());
    let mut s = service(setup).await;
    let ch = s.channel().await;
    // An agent's stream, open before the look.
    let held = ch.open("a.acme.test", p, "agent-1", "Démo").await.unwrap();
    let staged = wait_event(&s.lines, "update-staged", |_| true).await;
    assert_eq!(staged["version"], NEXT);
    assert!(staging
        .path()
        .join(update::STAGED)
        .join(f.platform.file_name(NEXT))
        .is_file());
    let waits = wait_event(&s.lines, "update-waits", |_| true).await;
    assert_eq!(waits["streams"], 1);
    tokio::time::sleep(Duration::from_millis(800)).await;
    assert!(!s.task.is_finished(), "the stream open is not cut");
    assert!(auto.restart_for().is_none());
    assert!(!s.lines.text().contains("\"update-restart\""));

    // The stream ends: the service stops to start again on the new version.
    drop(held);
    let restart = wait_event(&s.lines, "update-restart", |_| true).await;
    assert_eq!(restart["version"], NEXT);
    let ended = tokio::time::timeout(Duration::from_secs(10), &mut s.task)
        .await
        .expect("the service stops for the update");
    assert!(ended.unwrap().is_ok());
    assert_eq!(auto.restart_for().as_deref(), Some(NEXT));
    // The program is not touched by the service: its supervisor puts the staged file in place.
    assert_eq!(f.program_says(), "the program at 2.3.0");
}

#[tokio::test]
async fn without_streams_it_stops_at_once_and_off_it_reads_nothing() {
    let (_f, _staging, auto) = auto_fixture();
    let mut setup = Setup::new("allow = []\nauto_update = true", FakeDns::new());
    setup.auto = Some(auto.clone());
    let mut s = service(setup).await;
    wait_event(&s.lines, "update-restart", |_| true).await;
    let ended = tokio::time::timeout(Duration::from_secs(10), &mut s.task)
        .await
        .expect("the service stops for the update");
    assert!(ended.unwrap().is_ok());
    assert_eq!(auto.restart_for().as_deref(), Some(NEXT));

    // auto_update = false: never a look at the release.
    let (f, _staging, auto) = auto_fixture();
    let mut setup = Setup::new("allow = []", FakeDns::new());
    setup.auto = Some(auto.clone());
    let s = service(setup).await;
    tokio::time::sleep(Duration::from_millis(1200)).await;
    assert!(f.fake.asked.lock().unwrap().is_empty());
    assert!(!s.task.is_finished());
    s.stop().await;
}

#[tokio::test]
async fn a_refused_signature_is_said_and_nothing_is_staged() {
    let (f, staging, auto) = auto_fixture();
    // The published file changed after it was signed.
    let data = packed(f.platform, b"x");
    let sig = f.key.sign(b"another", &f.platform.file_name(NEXT));
    f.fake.publish(f.platform, NEXT, &data, &sig);
    let mut setup = Setup::new("allow = []\nauto_update = true", FakeDns::new());
    setup.auto = Some(auto.clone());
    let s = service(setup).await;
    let e = wait_event(&s.lines, "update-error", |_| true).await;
    assert!(e["message"].as_str().unwrap().contains("signature"), "{e}");
    assert!(!staging.path().join(update::STAGED).exists());
    assert!(!s.task.is_finished());
    s.stop().await;
}

/// The real client of the releases over TLS (an authority of the test's own, the system's left out): a redirection
/// followed as GitHub sends to its storage, a chunked body read, a 404 said, plain HTTP refused out of the loopback.
#[tokio::test]
async fn the_files_are_read_over_https_through_a_redirection() {
    use escouade_connector::fetch::Https;
    use escouade_connector_proto::transport;
    use rcgen::{BasicConstraints, CertificateParams, CertifiedIssuer, DnType, IsCa, KeyPair};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let mut p = CertificateParams::new(Vec::<String>::new()).unwrap();
    p.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    p.distinguished_name
        .push(DnType::CommonName, "Escouade test");
    let ca = CertifiedIssuer::self_signed(p, KeyPair::generate().unwrap()).unwrap();
    let key = KeyPair::generate().unwrap();
    let cert = CertificateParams::new(vec!["localhost".to_string()])
        .unwrap()
        .signed_by(&key, &ca)
        .unwrap();
    let acceptor =
        transport::tls_acceptor(cert.pem().as_bytes(), key.serialize_pem().as_bytes()).unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        loop {
            let Ok((tcp, _)) = listener.accept().await else {
                return;
            };
            let acceptor = acceptor.clone();
            tokio::spawn(async move {
                let Ok(mut tls) = acceptor.accept(tcp).await else {
                    return;
                };
                let mut head = Vec::new();
                let mut b = [0u8; 1];
                while !head.ends_with(b"\r\n\r\n") && tls.read(&mut b).await.unwrap_or(0) == 1 {
                    head.push(b[0]);
                }
                let head = String::from_utf8_lossy(&head).to_string();
                let path = head.split_whitespace().nth(1).unwrap_or("").to_string();
                let answer = match path.as_str() {
                    "/releases/latest/download/escouade-connector.json" => format!(
                        "HTTP/1.1 302 Found\r\nLocation: https://localhost:{port}/storage/latest.json?sig=1\r\n\r\n"
                    ),
                    "/storage/latest.json?sig=1" => {
                        assert!(head.contains(&format!("Host: localhost:{port}")), "{head}");
                        "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nc\r\n{\"version\":\"\r\n8\r\n2.4.0\"}\n\r\n0\r\n\r\n".to_string()
                    }
                    _ => "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n".to_string(),
                };
                let _ = tls.write_all(answer.as_bytes()).await;
                let _ = tls.shutdown().await;
            });
        }
    });
    let dir = tempfile::tempdir().unwrap();
    let authorities = dir.path().join("root.pem");
    std::fs::write(&authorities, ca.pem()).unwrap();
    let way = Way {
        proxy: None,
        authorities: Some(authorities),
        system_roots: false,
    };
    let release = Release {
        fetch: Arc::new(Https),
        base: format!("https://localhost:{port}/releases"),
        key: Key::new(1).public(),
        platform: Platform::this().unwrap(),
    };
    assert_eq!(release.latest(&way).await.unwrap(), "2.4.0");
    let e = release.download(&way, "2.4.0").await.err().unwrap();
    assert!(e.to_string().contains("HTTP 404"), "{e}");
    // Without the test's authority, the TLS is refused.
    let bare = Way {
        proxy: None,
        authorities: None,
        system_roots: true,
    };
    let e = release.latest(&bare).await.unwrap_err();
    assert!(e.to_string().contains("TLS"), "{e}");
}

/// Started again after an update that did not take (the supervisor did not put it in place): said, and that version
/// never staged again by itself (no loop of restarts).
#[tokio::test]
async fn an_update_that_did_not_take_is_not_tried_again() {
    let (_f, staging, auto) = auto_fixture();
    std::fs::write(staging.path().join(update::TRIED), NEXT).unwrap();
    let mut setup = Setup::new("allow = []\nauto_update = true", FakeDns::new());
    setup.auto = Some(auto.clone());
    let s = service(setup).await;
    let e = wait_event(&s.lines, "update-did-not-take", |_| true).await;
    assert_eq!(e["tried"], NEXT);
    let e = wait_event(&s.lines, "update-checked", |_| true).await;
    assert!(
        e["message"]
            .as_str()
            .unwrap()
            .contains("did not take before"),
        "{e}"
    );
    assert!(!staging.path().join(update::STAGED).exists());
    assert!(!s.task.is_finished());
    s.stop().await;

    // At the version it stopped for: it took, the note removed.
    let (_f, staging, auto) = auto_fixture();
    std::fs::write(staging.path().join(update::TRIED), "1.0.0").unwrap();
    assert_eq!(
        auto.after_start(env!("CARGO_PKG_VERSION")),
        Some(("1.0.0".into(), true))
    );
    assert!(!staging.path().join(update::TRIED).exists());
}
