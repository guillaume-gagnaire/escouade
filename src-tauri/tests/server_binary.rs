//! EX-5 (ESC-877, `docs/TEAM-MULTI.md` § 13, `docs/REMOTE.md` « Le serveur d'exécution dans un conteneur de Coolify »):
//! the program `escouade-server` itself, started as the image starts it (`escouade-server run`, a data folder empty),
//! with what Coolify gives it: its own certificate drawn at the first start and kept in the data folder, the line of the
//! log with its fingerprint, and the claim, by the owner's key of `ESCOUADE_OWNER` or by the claim code of the log;
//! started again, the same certificate and nothing to claim any more. The client's side as Escouade does it: the probe
//! that sends nothing, the fingerprint proved by what the log says, then the claim over wss pinned to it.
//!
//! The certificate is served on the loopback by `ESCOUADE_SERVER_TEST_OWN_TLS=1` (a build of development: as on a host,
//! without listening elsewhere). The keys are fictitious. The restart takes the port of the first start. The port: `ESCOUADE_PORT_BASE` + 8 and + 9 when given (the
//! worktree's own ports), else one the system chooses.

use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use escouade_cert::client::{prove, reach, Reached, Way};
use escouade_cert::{own, Fingerprint, PinStore, Proof};
use escouade_lib::remoteapi::claim::{self as c, OwnerKey};
use escouade_lib::remoteapi::proto::{self, ToClient, ToServer};
use futures_util::{SinkExt, StreamExt};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::Message;

/// The owner's seed of this test: fictitious, never a real key.
const SEED: [u8; 32] = [31; 32];

/// `escouade-server run` on `data`, as the image runs it; its stdout and stderr in `log`.
struct Server {
    child: Child,
    log: PathBuf,
    from: u64,
    port: u16,
}

impl Server {
    fn start(data: &Path, port: u16, owner: Option<&str>) -> Server {
        let log = data.parent().unwrap().join("server.log");
        let from = std::fs::metadata(&log).map(|m| m.len()).unwrap_or(0);
        let out = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log)
            .unwrap();
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_escouade-server"));
        cmd.args(["run", "--data-dir"])
            .arg(data)
            .args(["--port", &port.to_string()])
            // A folder of its own (as the e2e): no telemetry, nothing of the machine's own Escouade.
            .env("ESCOUADE_DATA_DIR", data)
            .env("ESCOUADE_SERVER_TEST_OWN_TLS", "1")
            .env("ESCOUADE_TLS_NAMES", "127.0.0.1")
            .env_remove("ESCOUADE_OWNER")
            .env_remove("ESCOUADE_CLAIM_KEY")
            .stdin(Stdio::null())
            .stdout(out.try_clone().unwrap())
            .stderr(out);
        if let Some(owner) = owner {
            cmd.env("ESCOUADE_OWNER", owner);
        }
        let child = cmd.spawn().expect("escouade-server started");
        let deadline = Instant::now() + Duration::from_secs(120);
        let mut server = Server {
            child,
            log,
            from,
            port: 0,
        };
        loop {
            let text = server.log();
            if let Some(p) = ready_port(&text) {
                server.port = p;
                return server;
            }
            if let Ok(Some(status)) = server.child.try_wait() {
                panic!("escouade-server stopped as it started ({status}):\n{text}");
            }
            assert!(
                Instant::now() < deadline,
                "escouade-server not ready in 120 s:\n{text}"
            );
            std::thread::sleep(Duration::from_millis(200));
        }
    }

    /// Its own part of the log (a server started again on the same folder appends to it).
    fn log(&self) -> String {
        let mut f = std::fs::File::open(&self.log).unwrap();
        let mut all = Vec::new();
        f.read_to_end(&mut all).unwrap();
        String::from_utf8_lossy(&all[self.from as usize..]).into_owned()
    }

    /// The first line of its log that `said` recognises, waited for: how the server is claimed is written just after it
    /// says it is ready, which is all `start` waits for.
    async fn line(&self, what: &str, said: impl Fn(&str) -> bool) -> String {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            let log = self.log();
            if let Some(line) = log.lines().find(|l| said(l)) {
                return line.to_string();
            }
            assert!(Instant::now() < deadline, "no {what} in the log:\n{log}");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    fn url(&self) -> String {
        format!("https://127.0.0.1:{}", self.port)
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.child.kill().ok();
        self.child.wait().ok();
    }
}

/// The port of the line « ready: remote API on wss://127.0.0.1:<port>/remote ».
fn ready_port(log: &str) -> Option<u16> {
    let at = log.find("ready: remote API on wss://127.0.0.1:")?;
    let rest = &log[at + "ready: remote API on wss://127.0.0.1:".len()..];
    rest.split('/').next()?.parse().ok()
}

/// The worktree's port `n` above `ESCOUADE_PORT_BASE`, else 0 (the system's choice).
fn port(n: u16) -> u16 {
    std::env::var("ESCOUADE_PORT_BASE")
        .ok()
        .and_then(|b| b.parse::<u16>().ok())
        .map_or(0, |b| b + n)
}

/// An empty data folder, as a new volume `/data` is.
fn empty(name: &str) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::Builder::new().prefix(name).tempdir().unwrap();
    let data = dir.path().join("data");
    std::fs::create_dir(&data).unwrap();
    (dir, data)
}

/// The client's way: its pins in memory, no proxy (Zscaler on a poste), a public verifier that knows no authority of
/// these certificates (a server's own is never public).
fn way_parts() -> (
    PinStore,
    Arc<dyn rustls::client::danger::ServerCertVerifier>,
) {
    let other = rcgen::generate_simple_self_signed(vec!["unrelated.invalid".to_string()]).unwrap();
    let mut roots = rustls::RootCertStore::empty();
    roots.add(other.cert.der().clone()).unwrap();
    (
        PinStore::in_memory(),
        escouade_cert::verify::public_verifier(roots),
    )
}

fn builder() -> reqwest::ClientBuilder {
    reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(30))
}

type Ws =
    tokio_tungstenite::WebSocketStream<tokio_rustls::client::TlsStream<tokio::net::TcpStream>>;

/// The remote API's WebSocket at `url`, over TLS by `config` (pinned).
async fn open(url: &str, config: Arc<rustls::ClientConfig>) -> Ws {
    let addr = url.trim_start_matches("https://");
    let tcp = tokio::net::TcpStream::connect(addr).await.unwrap();
    let name = rustls::pki_types::ServerName::try_from("127.0.0.1").unwrap();
    let tls = tokio_rustls::TlsConnector::from(config)
        .connect(name, tcp)
        .await
        .expect("TLS to the certificate pinned");
    let req = format!("wss://{addr}{}", proto::PATH)
        .into_client_request()
        .unwrap();
    tokio_tungstenite::client_async(req, tls).await.unwrap().0
}

async fn send(ws: &mut Ws, m: &ToServer) {
    ws.send(Message::text(serde_json::to_string(m).unwrap()))
        .await
        .unwrap();
}

async fn next(ws: &mut Ws) -> ToClient {
    loop {
        match tokio::time::timeout(Duration::from_secs(30), ws.next())
            .await
            .expect("an answer in time")
        {
            Some(Ok(Message::Text(t))) => return serde_json::from_str(&t).unwrap(),
            Some(Ok(Message::Ping(_) | Message::Pong(_))) => continue,
            other => panic!("no answer: {other:?}"),
        }
    }
}

fn claim(address: &str, key: Option<String>, code: Option<String>) -> ToServer {
    ToServer::Claim {
        version: env!("CARGO_PKG_VERSION").into(),
        address: address.into(),
        name: "Portable".into(),
        key,
        code,
        desk: None,
        setup: false,
        protocol: Some(proto::PROTOCOL),
        min_protocol: Some(proto::MIN_SERVER_PROTOCOL),
    }
}

async fn welcomed(url: &str, config: Arc<rustls::ClientConfig>, token: &str) -> bool {
    let mut ws = open(url, config).await;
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
    matches!(next(&mut ws).await, ToClient::Welcome { .. })
}

/// Its own certificate in the data folder (`tls/`), its key beside it, never elsewhere: its fingerprint.
fn certificate_of(data: &Path) -> Fingerprint {
    let dir = data.join(own::DIR);
    assert!(dir.join(own::KEY_FILE).is_file(), "tls/key.pem drawn");
    let cert = std::fs::read_to_string(dir.join(own::CERT_FILE)).unwrap();
    assert!(cert.contains("BEGIN CERTIFICATE"));
    own::fingerprint_of_pem_file(&dir.join(own::CERT_FILE)).unwrap()
}

/// The line of the log that says the fingerprint, whole and short.
fn says_fingerprint(log: &str, f: &Fingerprint) {
    let line = log
        .lines()
        .find(|l| l.contains(&f.display()))
        .unwrap_or_else(|| panic!("no line with the fingerprint {}:\n{log}", f.display()));
    assert!(line.contains(&f.short()), "{line}");
}

fn install_provider() {
    let _ = rustls::crypto::ring::default_provider().install_default();
}

#[tokio::test(flavor = "multi_thread")]
async fn an_empty_folder_draws_its_certificate_says_it_in_the_log_and_is_claimed_by_escouade_owner()
{
    install_provider();
    let (_dir, data) = empty("ex5-owner");
    let owner = OwnerKey::of_seed(&SEED).line();
    let server = Server::start(&data, port(8), Some(&owner));

    // The certificate, drawn at the first start in the data folder; the log says its fingerprint, and waits for its
    // owner (no claim code: ESCOUADE_OWNER is set).
    let fingerprint = certificate_of(&data);
    server
        .line("owner awaited", |l| l.contains("ESCOUADE_OWNER"))
        .await;
    let log = server.log();
    says_fingerprint(&log, &fingerprint);
    assert!(
        !log.contains("Code de prise") && !log.contains("Claim code"),
        "{log}"
    );

    // The client: the probe sends nothing and sees its own certificate, which needs a proof; the fingerprint the log said
    // proves it, and pins it.
    let (pins, public) = way_parts();
    let way = Way {
        pins: &pins,
        public,
        builder: &builder,
    };
    let url = server.url();
    let Reached::NeedsProof {
        own, well_known, ..
    } = reach(&way, &url).await.unwrap()
    else {
        panic!("its own certificate needs a proof");
    };
    assert_eq!(own.fingerprint, fingerprint);
    let wk = well_known.expect("/.well-known/escouade");
    assert_eq!(wk.escouade, "run");
    assert_eq!(wk.claimable, Some(true));
    assert_eq!(wk.owner.as_deref(), Some(owner.as_str()));
    let forged = Fingerprint::of_spki(b"another key").display();
    assert!(prove(&way, &url, &Proof::Pasted(&forged)).await.is_err());
    let (ready, _) = prove(&way, &url, &Proof::Pasted(&fingerprint.display()))
        .await
        .expect("the fingerprint of the log proves it");
    let tls = ready.tls.expect("pinned");

    // The claim by the owner's key: the challenge names this server and this certificate, signed, then the token.
    let mut ws = open(&url, tls.clone()).await;
    send(&mut ws, &claim(&url, Some(owner.clone()), None)).await;
    let ToClient::ClaimChallenge {
        challenge,
        server: id,
        fingerprint: seen,
        ..
    } = next(&mut ws).await
    else {
        panic!("a challenge");
    };
    assert_eq!(seen.as_deref(), Some(fingerprint.hex().as_str()));
    let message = c::message(&url, &id, &challenge, seen.as_deref());
    send(
        &mut ws,
        &ToServer::Proof {
            challenge: challenge.clone(),
            signature: c::sign(&SEED, &message),
        },
    )
    .await;
    let ToClient::Paired { token, .. } = next(&mut ws).await else {
        panic!("paired");
    };
    assert!(!token.is_empty());
    assert!(welcomed(&url, tls.clone(), &token).await);
    assert!(
        !server.log().contains(&token),
        "the token is not in the log"
    );
    drop(ws);
    let at = server.port;
    drop(server);

    // Started again on the same folder, at the same address (as Coolify's redeploy keeps its port: the client's pins
    // are by origin, port included, and a server reached on another port is another origin, never pinned): the same
    // certificate, said again; taken, nothing to claim any more.
    let again = Server::start(&data, at, Some(&owner));
    assert_eq!(again.port, at);
    assert_eq!(certificate_of(&data), fingerprint);
    says_fingerprint(&again.log(), &fingerprint);
    assert!(!again.log().contains("ESCOUADE_OWNER"), "{}", again.log());
    let url = again.url();
    let pinned = escouade_cert::client::secure(&way, &url).unwrap();
    let tls = pinned.tls.unwrap();
    assert!(welcomed(&url, tls.clone(), &token).await);
    let mut ws = open(&url, tls).await;
    send(&mut ws, &claim(&url, Some(owner), None)).await;
    assert!(
        matches!(next(&mut ws).await, ToClient::Refused { .. }),
        "a server taken is not taken again"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn without_escouade_owner_the_log_s_claim_line_carries_the_fingerprint_and_its_code_takes_the_server(
) {
    install_provider();
    let (_dir, data) = empty("ex5-code");
    let server = Server::start(&data, port(9), None);
    let fingerprint = certificate_of(&data);
    says_fingerprint(&server.log(), &fingerprint);
    // One line, written just after the server says it is ready: the claim code, then the short fingerprint.
    let line = server
        .line("claim line", |l| {
            (l.contains("Code de prise") || l.contains("Claim code")) && l.contains('·')
        })
        .await;
    assert!(line.contains(&fingerprint.short()), "{line}");

    let (pins, public) = way_parts();
    let way = Way {
        pins: &pins,
        public,
        builder: &builder,
    };
    let url = server.url();
    // The line pasted whole: its fingerprint compared before the code leaves, then the code on this connection alone.
    let (ready, proved) = prove(&way, &url, &Proof::LogLine(&line))
        .await
        .expect("the line proves the certificate");
    let code = proved.code.expect("the code of the line");
    let tls = ready.tls.unwrap();
    let mut ws = open(&url, tls.clone()).await;
    send(&mut ws, &claim(&url, None, Some(code))).await;
    let ToClient::Paired { token, .. } = next(&mut ws).await else {
        panic!("paired by the claim code");
    };
    assert!(welcomed(&url, tls, &token).await);
}
