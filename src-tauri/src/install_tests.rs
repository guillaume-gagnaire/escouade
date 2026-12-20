//! « Installer un serveur » (EX-4, ESC-878, `docs/TEAM-MULTI.md` § 13) against a fake Coolify
//! (`tests/fixtures/fake-coolify.mjs`) and the real servers: both kinds deployed, followed and taken, with and without a
//! domain; each error; the token kept for its address, then forgotten; no secret in the state, the files nor the log;
//! the claim bound to the certificate by `ESCOUADE_CLAIM_KEY`.

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use crate::integrations::secrets::{MemoryStore, SecretStore};
use crate::model::Settings;
use crate::servers::claim::INSTALL_SECRET;
use crate::servers::install::{
    compose, domain_of, end_of_log, image_tag, InstallAsk, InstallProblem, InstallState, Pace,
    Place, Step, StepState, TOKEN_SECRET,
};
use crate::servers::{Problem, Servers};
use crate::servertrust::{pinned_fingerprint, ServerKind};
use crate::teams::Teams;

/// Fictitious, as the fake Coolify expects it.
const TOKEN: &str = "1|fakecoolifytokenofthetests";

fn quick() -> Pace {
    Pace {
        poll: Duration::from_millis(60),
        settle: Duration::from_millis(400),
        reach: Duration::from_secs(60),
        total: Duration::from_secs(90),
    }
}

// ---------- the fake Coolify ----------

struct Fake {
    child: Child,
    url: String,
    http: reqwest::Client,
}

impl Drop for Fake {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Fake {
    fn start(scenario: Value) -> Fake {
        let script =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures/fake-coolify.mjs");
        let mut child = Command::new("node")
            .arg(script)
            .arg(scenario.to_string())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("node, for the fake Coolify");
        let mut line = String::new();
        BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut line)
            .unwrap();
        let said: Value = serde_json::from_str(&line).expect("the fake Coolify's address");
        Fake {
            child,
            url: said["url"].as_str().unwrap().to_string(),
            http: reqwest::Client::builder().no_proxy().build().unwrap(),
        }
    }

    async fn state(&self) -> Value {
        let url = format!("{}/_fake/state", self.url);
        self.http
            .get(url)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap()
    }

    async fn play(&self, scenario: Value) {
        self.http
            .put(format!("{}/_fake/scenario", self.url))
            .json(&scenario)
            .send()
            .await
            .unwrap();
    }

    /// What Coolify runs, once its start was asked.
    async fn container(&self) -> Value {
        for _ in 0..200 {
            let state = self.state().await;
            if let Some(s) = state["services"]
                .as_array()
                .and_then(|s| s.iter().find(|s| s["started"] != 0))
            {
                return s["container"].clone();
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("nothing started");
    }
}

// ---------- this computer ----------

struct Computer {
    servers: Arc<Servers>,
    teams: Arc<Teams>,
    store: Arc<MemoryStore>,
    root: PathBuf,
}

fn computer(name: &str) -> Computer {
    computer_with(name, Settings::default(), Arc::new(|_: &str| Ok(())))
}

fn computer_with(name: &str, settings: Settings, policy: crate::servers::Policy) -> Computer {
    let root = crate::paths::test_dir(name);
    let store = Arc::new(MemoryStore::default());
    let servers = Servers::load(
        &root,
        store.clone(),
        env!("CARGO_PKG_VERSION").into(),
        policy,
    );
    let of = settings.clone();
    servers.set_settings(Arc::new(move || of.clone()));
    let teams = Arc::new(Teams::open(
        root.join("teams"),
        store.clone(),
        Arc::new(move || settings.clone()),
        Arc::new(|| {}),
    ));
    Computer {
        servers,
        teams,
        store,
        root,
    }
}

impl Computer {
    fn install(&self, ask: InstallAsk) -> InstallState {
        self.servers.install(self.teams.clone(), ask, quick())
    }

    async fn ended(&self) -> InstallState {
        for _ in 0..1800 {
            let state = self.servers.install_state();
            if state.install.as_ref().is_none_or(|i| !i.running) {
                return state;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("it never ends: {:?}", self.servers.install_state());
    }

    /// The installation asked, then why it did not pass.
    async fn refused(&self, ask: InstallAsk) -> InstallProblem {
        self.install(ask);
        let state = self.ended().await;
        let view = state.install.unwrap();
        assert!(view.server.is_none());
        view.problem.expect("a problem")
    }

    /// Every file this computer wrote.
    fn written(&self) -> String {
        fn read(dir: &Path, out: &mut String) {
            for e in std::fs::read_dir(dir).unwrap().flatten() {
                let path = e.path();
                if path.is_dir() {
                    read(&path, out);
                } else if let Ok(bytes) = std::fs::read(&path) {
                    out.push_str(&String::from_utf8_lossy(&bytes));
                }
            }
        }
        let mut out = String::new();
        read(&self.root, &mut out);
        out
    }
}

fn ask(kind: ServerKind, coolify: &str) -> InstallAsk {
    InstallAsk {
        kind,
        coolify: coolify.to_string(),
        token: Some(TOKEN.into()),
        project: String::new(),
        domain: String::new(),
        port: None,
        machine: None,
        forget_token: false,
    }
}

fn free_port() -> u16 {
    let socket = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    socket.local_addr().unwrap().port()
}

fn steps(state: &InstallState) -> Vec<(Step, StepState)> {
    let view = state.install.as_ref().unwrap();
    view.steps.iter().map(|s| (s.step, s.state)).collect()
}

const ALL: [Step; 5] = [
    Step::Created,
    Step::Pulled,
    Step::Started,
    Step::Reachable,
    Step::Taken,
];

fn all_done() -> Vec<(Step, StepState)> {
    ALL.iter().map(|s| (*s, StepState::Done)).collect()
}

/// `step` failed, the ones before it done, the ones after it never begun.
fn failed_at(step: Step) -> Vec<(Step, StepState)> {
    let at = ALL.iter().position(|s| *s == step).unwrap();
    ALL.iter()
        .enumerate()
        .map(|(i, s)| {
            let state = match i.cmp(&at) {
                std::cmp::Ordering::Less => StepState::Done,
                std::cmp::Ordering::Equal => StepState::Failed,
                std::cmp::Ordering::Greater => StepState::Waiting,
            };
            (*s, state)
        })
        .collect()
}

// ---------- what Coolify runs: the real servers ----------

fn env_of<'a>(container: &'a Value, name: &str) -> &'a str {
    container["env"][name].as_str().unwrap_or_default()
}

fn claim_key_of(container: &Value) -> [u8; 32] {
    escouade_cert::proof::read_claim_key(env_of(container, "ESCOUADE_CLAIM_KEY")).unwrap()
}

fn published(container: &Value) -> u16 {
    let ports = container["ports"][0].as_str().unwrap();
    ports.split(':').next().unwrap().parse().unwrap()
}

struct Team {
    server: Arc<escouade_team_server::Server>,
    _data: tempfile::TempDir,
    _stop: tokio::sync::oneshot::Sender<()>,
}

/// The team server `container` describes, listening on the port it publishes (or `port`), over its own certificate
/// (or `cert`); `claim_key`, another one than its variable's.
async fn team_server(
    container: &Value,
    port: Option<u16>,
    cert: Option<(&Path, &Path)>,
    claim_key: Option<[u8; 32]>,
) -> Team {
    let data = tempfile::tempdir().unwrap();
    let mut config = escouade_team_server::config::Config::in_folder(data.path());
    config.claim.owner = escouade_cert::claim::OwnerKey::parse(env_of(container, "ESCOUADE_OWNER"));
    assert!(config.claim.owner.is_some());
    config.claim.claim_key = Some(claim_key.unwrap_or_else(|| claim_key_of(container)));
    let names = vec![env_of(container, "ESCOUADE_TLS_NAMES").to_string()];
    let s = escouade_team_server::tls::serving(
        cert.map(|c| c.0),
        cert.map(|c| c.1),
        false,
        false,
        data.path(),
        &names,
    )
    .unwrap();
    let server = Arc::new(escouade_team_server::Server::open(config).await.unwrap());
    server.set_tls(s.mode, s.own.clone());
    let port = port.unwrap_or_else(|| published(container));
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port))
        .await
        .unwrap();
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
    Team {
        server,
        _data: data,
        _stop: stop,
    }
}

/// The execution server `container` describes, over its own certificate.
async fn run_server(
    name: &str,
    container: &Value,
) -> (
    crate::headless::Headless,
    Arc<crate::remoteapi::server::RemoteApi>,
) {
    use crate::remoteapi::claim::{ClaimConfig, OwnerKey};
    use crate::remoteapi::server::{Limits, Listen, Served};
    let (_dir, data) = crate::headless_tests::data(name);
    let h = crate::headless::Headless::start(data).unwrap();
    let root = h.core.data.root().to_path_buf();
    let names = vec![env_of(container, "ESCOUADE_TLS_NAMES").to_string()];
    let (own, _) =
        escouade_cert::own::OwnCert::load_or_create(&root, escouade_cert::Kind::Run, &names)
            .unwrap();
    let own = Arc::new(own);
    let socket = std::net::TcpListener::bind(("127.0.0.1", published(container))).unwrap();
    let api = h
        .serve_remote_on(Listen::Tls(socket, own.server_config()), Limits::default())
        .await
        .unwrap();
    api.set_tls(Served {
        mode: Some(escouade_cert::TlsMode::Own),
        own: Some(own.clone()),
        data: Some(root),
    });
    api.set_claim(Some(ClaimConfig {
        server: own.id(),
        owner: OwnerKey::parse(env_of(container, "ESCOUADE_OWNER")),
        claim_key: Some(claim_key_of(container)),
        code: None,
        setup: Default::default(),
    }));
    (h, api)
}

// ---------- the log ----------

fn captured() -> &'static Mutex<Vec<String>> {
    static LINES: OnceLock<Mutex<Vec<String>>> = OnceLock::new();
    LINES.get_or_init(Default::default)
}

struct Capture;

impl log::Log for Capture {
    fn enabled(&self, _: &log::Metadata) -> bool {
        true
    }
    fn log(&self, r: &log::Record) {
        captured()
            .lock()
            .unwrap()
            .push(format!("{} {}", r.target(), r.args()));
    }
    fn flush(&self) {}
}

/// The whole log from now on, to its finest level; false when another test's logger holds this process.
fn capture_log() -> bool {
    let ok = log::set_boxed_logger(Box::new(Capture)).is_ok();
    if ok {
        log::set_max_level(log::LevelFilter::Trace);
    }
    ok
}

// ---------- installed, followed, taken ----------

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_team_server_is_deployed_followed_and_taken_and_no_secret_is_left_anywhere() {
    let logged = capture_log();
    let pc = computer("install-team");
    let fake = Fake::start(json!({}));
    let port = free_port();
    let first = pc.install(InstallAsk {
        port: Some(port),
        forget_token: true,
        ..ask(ServerKind::Team, &fake.url)
    });
    assert_eq!(steps(&first)[0], (Step::Created, StepState::Current));
    assert!(first.install.as_ref().unwrap().running);
    // Kept in the keychain for this address, and said to be.
    assert!(first.token_kept);
    assert_eq!(
        pc.store.get(TOKEN_SECRET).unwrap().unwrap(),
        format!("{} {TOKEN}", fake.url)
    );
    let container = fake.container().await;
    let claim_key = env_of(&container, "ESCOUADE_CLAIM_KEY").to_string();
    assert_eq!(claim_key.len(), 64);
    assert_eq!(
        env_of(&container, "ESCOUADE_OWNER"),
        pc.servers.owner_line().unwrap()
    );
    assert_eq!(env_of(&container, "ESCOUADE_TLS_NAMES"), "127.0.0.1");
    assert_eq!(container["ports"], json!([format!("{port}:8443")]));
    let image = container["image"].as_str().unwrap();
    assert!(image.contains("/escouade-team-server:"), "{image}");
    let mut states = vec![serde_json::to_string(&pc.servers.install_state()).unwrap()];
    let files = pc.written();

    let team = team_server(&container, None, None, None).await;
    let state = pc.ended().await;
    states.push(serde_json::to_string(&state).unwrap());
    let view = state.install.clone().unwrap();
    assert_eq!(view.problem, None);
    assert_eq!(steps(&state), all_done());
    let address = format!("https://127.0.0.1:{port}");
    assert_eq!(view.address.as_deref(), Some(address.as_str()));
    assert_eq!(
        view.server.as_deref(),
        Some(format!("127.0.0.1:{port}").as_str())
    );
    // Taken by this computer, its certificate pinned, the claim key used once.
    assert!(!team.server.app().claim.is_open());
    assert!(pinned_fingerprint(&pc.root, &address).is_some());
    assert!(pc.servers.claim_secrets(&address).unwrap().1.is_none());
    assert_eq!(pc.store.get(INSTALL_SECRET).unwrap(), None);
    assert_eq!(
        pc.teams
            .server_account(&address)
            .await
            .unwrap()
            .devices
            .len(),
        1
    );
    // « Oublier le jeton une fois le serveur installé ».
    assert!(!state.token_kept);
    assert_eq!(pc.store.get(TOKEN_SECRET).unwrap(), None);
    // The claim key is locked on Coolify; the project is « Escouade »; the token went with each call.
    let coolify = fake.state().await;
    let service = &coolify["services"][0];
    assert_eq!(service["envs"]["ESCOUADE_CLAIM_KEY"]["locked"], true);
    assert_eq!(service["envs"]["ESCOUADE_OWNER"]["locked"], false);
    assert!(!service["text"].as_str().unwrap().contains(&claim_key));
    assert_eq!(coolify["projects"][0]["name"], "Escouade");
    assert!(coolify["calls"]
        .as_array()
        .unwrap()
        .iter()
        .all(|c| c["token"] == true));

    // No secret in the state, the files nor the log: the token, the claim key, the seed of the owner's key.
    let seed = pc.store.get(crate::servers::claim::OWNER_SECRET).unwrap();
    let key = {
        use base64::Engine as _;
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(hex::decode(&claim_key).unwrap())
    };
    let log = captured().lock().unwrap().join("\n");
    if logged {
        assert!(log.contains("installed on Coolify"), "the log is captured");
    }
    for secret in [
        TOKEN,
        "fakecoolifytokenofthetests",
        &claim_key,
        &key,
        &seed.unwrap(),
    ] {
        for state in &states {
            assert!(!state.contains(secret), "a secret in the state");
        }
        assert!(!files.contains(secret), "a secret in a file");
        assert!(!pc.written().contains(secret), "a secret in a file");
        assert!(!log.contains(secret), "a secret in the log");
    }
    assert!(files.contains(&fake.url), "the files are read");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_execution_server_is_deployed_taken_and_opened() {
    let pc = computer("install-run");
    let fake = Fake::start(json!({ "projects": [{ "name": "Maison" }] }));
    let port = free_port();
    pc.install(InstallAsk {
        port: Some(port),
        project: " maison ".into(),
        ..ask(ServerKind::Run, &fake.url)
    });
    let container = fake.container().await;
    assert_eq!(container["ports"], json!([format!("{port}:46480")]));
    assert_eq!(env_of(&container, "ESCOUADE_SERVER_LISTEN"), "0.0.0.0");
    assert_eq!(env_of(&container, "ESCOUADE_SERVER_BEHIND_PROXY"), "");
    let (_h, api) = run_server("install-run-server", &container).await;
    let state = pc.ended().await;
    let view = state.install.clone().unwrap();
    assert_eq!(view.problem, None);
    assert_eq!(steps(&state), all_done());
    // Known from now on, and it opens.
    let id = view.server.unwrap();
    let known = pc.servers.view();
    assert_eq!(known.servers.len(), 1);
    assert_eq!(known.servers[0].known.id, id);
    assert_eq!(api.devices().list().len(), 1);
    assert!(matches!(
        pc.servers.open(&id).await,
        crate::servers::Outcome::Ok { .. }
    ));
    // The project there already is used. The token is kept until « Oublier le jeton ».
    let coolify = fake.state().await;
    assert_eq!(coolify["projects"].as_array().unwrap().len(), 1);
    assert_eq!(coolify["services"][0]["project"], "prj-0");
    assert!(state.token_kept);
    pc.servers.forget_coolify_token().unwrap();
    assert!(!pc.servers.install_state().token_kept);
    assert_eq!(pc.store.get(TOKEN_SECRET).unwrap(), None);
    // Closed: the form again, with Coolify's address.
    let closed = pc.servers.install_close();
    assert!(closed.install.is_none());
    assert_eq!(closed.coolify, fake.url);
}

/// Each installation draws its own claim key (ESC-909): what one machine holds proves no other server, nor the one whose
/// lines were copied by hand. The same resource tried again keeps its key.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn each_installation_has_a_claim_key_of_its_own() {
    let pc = computer("install-own-keys");
    let by_hand = pc.servers.claim_lines().unwrap();
    let key = |c: &Value| env_of(c, "ESCOUADE_CLAIM_KEY").to_string();
    let failing = json!({ "outcome": "exited" });
    let first = Fake::start(failing.clone());
    let of_first = InstallAsk {
        port: Some(free_port()),
        ..ask(ServerKind::Team, &first.url)
    };
    pc.refused(of_first.clone()).await;
    let one = key(&first.container().await);
    pc.refused(of_first).await;
    assert_eq!(first.state().await["services"].as_array().unwrap().len(), 1);
    assert_eq!(key(&first.container().await), one, "the same resource");

    // Another Coolify, which names its resource as the first one did.
    let second = Fake::start(failing);
    let port = free_port();
    pc.refused(InstallAsk {
        port: Some(port),
        ..ask(ServerKind::Team, &second.url)
    })
    .await;
    let two = key(&second.container().await);
    assert_eq!((one.len(), two.len()), (64, 64));
    assert_ne!(one, two);
    assert!(one != by_hand.claim_key && two != by_hand.claim_key);
    assert_eq!(
        pc.servers.claim_lines().unwrap().claim_key,
        by_hand.claim_key
    );
    // Each address is claimed by its own key.
    let of = |url: &str| pc.servers.claim_secrets(url).unwrap().1.map(hex::encode);
    assert_eq!(of(&format!("https://127.0.0.1:{port}")), Some(two));
    assert_eq!(of("https://other.example.test"), Some(by_hand.claim_key));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn with_another_claim_key_the_server_is_not_taken_then_the_same_resource_is_with_the_right_one(
) {
    let pc = computer("install-wrong-key");
    let fake = Fake::start(json!({}));
    let port = free_port();
    let again = InstallAsk {
        port: Some(port),
        ..ask(ServerKind::Team, &fake.url)
    };
    pc.install(again.clone());
    let container = fake.container().await;
    let impostor = team_server(&container, None, None, Some([9; 32])).await;
    let state = pc.ended().await;
    let problem = state.install.clone().unwrap().problem.unwrap();
    assert!(
        matches!(&problem, InstallProblem::Claim { problem }
            if matches!(&**problem, Problem::Refused { code, .. } if code == "claim-mac")),
        "{problem:?}"
    );
    assert_eq!(steps(&state), failed_at(Step::Taken));
    // Nothing signed, nothing pinned; the claim key waits for the server that proves it.
    let address = format!("https://127.0.0.1:{port}");
    assert!(impostor.server.app().claim.is_open());
    assert!(pinned_fingerprint(&pc.root, &address).is_none());
    assert!(pc.servers.claim_secrets(&address).unwrap().1.is_some());
    drop(impostor);
    for _ in 0..100 {
        if std::net::TcpListener::bind(("127.0.0.1", port)).is_ok() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    // « Réessayer », the token kept: the resource there already, never a second one.
    let right = team_server(&container, None, None, None).await;
    pc.install(InstallAsk {
        token: None,
        ..again
    });
    let state = pc.ended().await;
    assert_eq!(state.install.as_ref().unwrap().problem, None);
    assert_eq!(steps(&state), all_done());
    assert!(!right.server.app().claim.is_open());
    assert_eq!(fake.state().await["services"].as_array().unwrap().len(), 1);
}

/// A proxy that takes any name to `port` on the loopback: what a domain's DNS and Coolify's proxy do.
async fn every_name_to(port: u16) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        while let Ok((mut from, _)) = listener.accept().await {
            tokio::spawn(async move {
                let mut head = Vec::new();
                while !head.ends_with(b"\r\n\r\n") {
                    match from.read_u8().await {
                        Ok(b) => head.push(b),
                        Err(_) => return,
                    }
                }
                let Ok(mut to) = tokio::net::TcpStream::connect(("127.0.0.1", port)).await else {
                    let _ = from.write_all(b"HTTP/1.1 502 Bad Gateway\r\n\r\n").await;
                    return;
                };
                let _ = from.write_all(b"HTTP/1.1 200 OK\r\n\r\n").await;
                let _ = tokio::io::copy_bidirectional(&mut from, &mut to).await;
            });
        }
    });
    address
}

/// An authority of the tests and its certificate for `name`: the files of the authority, the certificate and its key.
fn certificate_for(dir: &Path, name: &str) -> (PathBuf, PathBuf, PathBuf) {
    let ca_key = rcgen::KeyPair::generate().unwrap();
    let mut ca = rcgen::CertificateParams::new(Vec::<String>::new()).unwrap();
    ca.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
    ca.distinguished_name
        .push(rcgen::DnType::CommonName, "Authority of the tests");
    let ca_cert = ca.self_signed(&ca_key).unwrap();
    let issuer = rcgen::Issuer::new(ca, ca_key);
    let key = rcgen::KeyPair::generate().unwrap();
    let cert = rcgen::CertificateParams::new(vec![name.to_string()])
        .unwrap()
        .signed_by(&key, &issuer)
        .unwrap();
    let write = |file: &str, text: String| {
        let path = dir.join(file);
        std::fs::write(&path, text).unwrap();
        path
    };
    (
        write("ca.pem", ca_cert.pem()),
        write("cert.pem", cert.pem()),
        write("key.pem", key.serialize_pem()),
    )
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn with_a_domain_the_public_certificate_is_checked_and_nothing_is_pinned() {
    let certs = tempfile::tempdir().unwrap();
    let domain = "team.install.test";
    let (ca, cert, key) = certificate_for(certs.path(), domain);
    let port = free_port();
    let settings = Settings {
        proxy_url: every_name_to(port).await,
        no_proxy: "127.0.0.1".into(),
        extra_ca_file: ca.to_string_lossy().into_owned(),
        ..Default::default()
    };
    let pc = computer_with("install-domain", settings, Arc::new(|_: &str| Ok(())));
    let fake = Fake::start(json!({}));
    pc.install(InstallAsk {
        domain: format!("https://{domain}/"),
        ..ask(ServerKind::Team, &fake.url)
    });
    let container = fake.container().await;
    // Coolify's proxy before it: no port published, no certificate of its own.
    assert_eq!(container["ports"], json!([]));
    assert_eq!(env_of(&container, "ESCOUADE_TEAM_TRUST_PROXY"), "1");
    assert_eq!(env_of(&container, "ESCOUADE_TLS_NAMES"), "");
    assert_eq!(
        fake.state().await["services"][0]["urls"],
        json!([{ "name": "team", "url": format!("https://{domain}:8443") }])
    );
    let team = team_server(&container, Some(port), Some((&cert, &key)), None).await;
    let state = pc.ended().await;
    let view = state.install.clone().unwrap();
    assert_eq!(view.problem, None);
    assert_eq!(steps(&state), all_done());
    assert_eq!(view.server.as_deref(), Some(domain));
    assert!(!team.server.app().claim.is_open());
    assert!(pinned_fingerprint(&pc.root, &format!("https://{domain}")).is_none());
    // The claim key had nothing to prove: forgotten all the same.
    assert_eq!(pc.store.get(INSTALL_SECRET).unwrap(), None);
}

// ---------- the errors ----------

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_is_typed_wrong_is_said_before_anything_is_sent() {
    let pc = computer("install-typed");
    let fake = Fake::start(json!({}));
    let of = |coolify: &str| ask(ServerKind::Run, coolify);
    assert_eq!(
        pc.refused(of("http://coolify.acme.test")).await,
        InstallProblem::Address { http: true }
    );
    assert_eq!(
        pc.refused(of("  ")).await,
        InstallProblem::Address { http: false }
    );
    for domain in ["acme", "10.0.0.4", "a b.fr", "acme.fr/x", "acme.fr:8443"] {
        let bad = InstallAsk {
            domain: domain.into(),
            ..of(&fake.url)
        };
        assert_eq!(pc.refused(bad).await, InstallProblem::BadDomain, "{domain}");
    }
    let none = InstallAsk {
        token: None,
        ..of(&fake.url)
    };
    assert_eq!(pc.refused(none.clone()).await, InstallProblem::NoToken);
    assert_eq!(fake.state().await["calls"], json!([]));
    // A token kept for another address is never sent to this one.
    pc.store
        .set(TOKEN_SECRET, &format!("https://coolify.acme.test {TOKEN}"))
        .unwrap();
    assert_eq!(pc.refused(none).await, InstallProblem::NoToken);
    assert_eq!(fake.state().await["calls"], json!([]));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn each_refusal_of_coolify_is_said_and_nothing_is_created() {
    let pc = computer("install-refused");
    let fake = Fake::start(json!({}));
    let run = || ask(ServerKind::Run, &fake.url);

    // The token refused: forgotten.
    let wrong = InstallAsk {
        token: Some("2|wrong".into()),
        ..run()
    };
    assert_eq!(pc.refused(wrong).await, InstallProblem::Token);
    assert_eq!(pc.store.get(TOKEN_SECRET).unwrap(), None);
    assert_eq!(steps(&pc.servers.install_state()), failed_at(Step::Created));

    // A token that only reads: what it lacks, in Coolify's words.
    fake.play(json!({ "abilities": ["read"] })).await;
    assert_eq!(
        pc.refused(run()).await,
        InstallProblem::Permission {
            message: "Missing required permissions: write".into()
        }
    );
    fake.play(json!({ "abilities": ["read", "write", "deploy", "read:sensitive"] }))
        .await;

    // No machine, then two: one to choose.
    fake.play(json!({ "servers": [] })).await;
    assert_eq!(pc.refused(run()).await, InstallProblem::NoMachine);
    fake.play(json!({ "servers": [
        { "uuid": "srv-a", "name": "Paris", "ip": "203.0.113.7" },
        { "uuid": "srv-b", "name": "localhost", "ip": "host.docker.internal" },
        { "uuid": "srv-c", "name": "down", "ip": "203.0.113.9", "is_reachable": false }
    ] }))
    .await;
    let InstallProblem::Machines { machines } = pc.refused(run()).await else {
        panic!("a machine to choose")
    };
    let said: Vec<_> = machines
        .iter()
        .map(|m| (m.uuid.as_str(), m.name.as_str(), m.host.as_str()))
        .collect();
    assert_eq!(
        said,
        [
            ("srv-a", "Paris", "203.0.113.7"),
            ("srv-b", "localhost", "127.0.0.1")
        ]
    );

    // The domain of another resource, named.
    fake.play(json!({ "taken": { "agents.acme.test": "Site vitrine" } }))
        .await;
    let taken = InstallAsk {
        domain: "agents.acme.test".into(),
        machine: Some("srv-b".into()),
        ..run()
    };
    assert_eq!(
        pc.refused(taken).await,
        InstallProblem::Domain {
            domain: "agents.acme.test".into(),
            resource: Some("Site vitrine".into())
        }
    );

    // Coolify in trouble, something else than Coolify, nothing.
    fake.play(json!({ "down": 503 })).await;
    assert_eq!(
        pc.refused(run()).await,
        InstallProblem::Coolify {
            status: 503,
            message: "Server error.".into()
        }
    );
    fake.play(json!({ "down": 200 })).await;
    assert!(matches!(
        pc.refused(run()).await,
        InstallProblem::NotCoolify { .. }
    ));
    let nobody = format!("http://127.0.0.1:{}", free_port());
    assert!(matches!(
        pc.refused(ask(ServerKind::Run, &nobody)).await,
        InstallProblem::Unreachable { .. }
    ));
    let state = fake.state().await;
    assert_eq!(state["services"], json!([]), "nothing was created");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_policy_of_this_computer_refuses_before_anything_is_created() {
    let pc = computer_with(
        "install-policy",
        Settings::default(),
        Arc::new(|host: &str| anyhow::bail!("{host} refused by the organisation")),
    );
    let fake = Fake::start(json!({}));
    let problem = pc.refused(ask(ServerKind::Run, &fake.url)).await;
    assert_eq!(
        problem,
        InstallProblem::Policy {
            message: "127.0.0.1 refused by the organisation".into()
        }
    );
    let state = fake.state().await;
    assert_eq!(state["services"], json!([]));
    assert_eq!(state["projects"], json!([]));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_failed_deployment_gives_the_end_of_its_log_without_its_secrets() {
    let pc = computer("install-failed");
    let fake = Fake::start(json!({ "outcome": "restarting:unhealthy" }));
    let port = free_port();
    let failing = || InstallAsk {
        port: Some(port),
        ..ask(ServerKind::Run, &fake.url)
    };
    // The key of this resource, the same when it is tried again.
    pc.refused(failing()).await;
    let claim_key = env_of(&fake.container().await, "ESCOUADE_CLAIM_KEY").to_string();
    assert_eq!(claim_key.len(), 64);
    let mut log: String = (0..80).map(|i| format!("line {i}\n")).collect();
    log.push_str(&format!(
        "ESCOUADE_CLAIM_KEY={claim_key}\nkey {claim_key} refused, token {TOKEN}\nthe data folder is not writable\n",
    ));
    fake.play(json!({ "outcome": "restarting:unhealthy", "log": log }))
        .await;
    let InstallProblem::Failed {
        status,
        log: Some(log),
        log_refused: false,
    } = pc.refused(failing()).await
    else {
        panic!("{:?}", pc.servers.install_state())
    };
    assert_eq!(status, "restarting:unhealthy");
    assert_eq!(steps(&pc.servers.install_state()), failed_at(Step::Started));
    assert!(log.ends_with("the data folder is not writable"), "{log}");
    assert!(
        log.lines().count() <= 40 && !log.contains("line 2\n"),
        "{log}"
    );
    assert!(!log.contains(&claim_key), "{log}");
    assert!(!log.contains(TOKEN), "{log}");

    // A token that may not read the log: said, the failure all the same.
    fake.play(json!({ "abilities": ["read", "write", "deploy"], "outcome": "exited" }))
        .await;
    let problem = pc.refused(failing()).await;
    assert_eq!(
        problem,
        InstallProblem::Failed {
            status: "exited".into(),
            log: None,
            log_refused: true
        }
    );
    assert_eq!(steps(&pc.servers.install_state()), failed_at(Step::Pulled));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_server_that_runs_out_of_reach_is_said_and_the_installation_is_left_at_will() {
    let pc = computer("install-unreached");
    let fake = Fake::start(json!({ "pulls": 0 }));
    let port = free_port();
    let far = InstallAsk {
        port: Some(port),
        ..ask(ServerKind::Run, &fake.url)
    };
    let hurried = Pace {
        reach: Duration::from_millis(200),
        ..quick()
    };
    pc.servers.install(pc.teams.clone(), far.clone(), hurried);
    let state = pc.ended().await;
    assert!(
        matches!(
            state.install.as_ref().unwrap().problem.as_ref().unwrap(),
            InstallProblem::Unreached { address, .. } if *address == format!("https://127.0.0.1:{port}")
        ),
        "{state:?}"
    );
    assert_eq!(steps(&state), failed_at(Step::Reachable));

    // Another one, left while it goes: one at a time, then the form again; its resource stays on Coolify.
    pc.install(far.clone());
    let second = pc.install(ask(ServerKind::Team, &fake.url));
    assert_eq!(second.install.unwrap().kind, ServerKind::Run);
    pc.servers.install_close();
    assert!(pc.ended().await.install.is_none());
    assert_eq!(fake.state().await["services"].as_array().unwrap().len(), 1);

    // Another server than the one installed answers there.
    let container = fake.container().await;
    let _other = team_server(&container, None, None, None).await;
    let problem = pc.refused(far).await;
    assert!(
        matches!(&problem, InstallProblem::Elsewhere { changed: false, .. }),
        "{problem:?}"
    );
}

// ---------- the compose file and what is typed ----------

/// The compose file without its comments nor empty lines, as a set of lines.
fn lines_of(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = text
        .lines()
        .map(|l| l.split(" #").next().unwrap_or("").trim().to_string())
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect();
    lines.sort();
    lines
}

/// What Escouade deploys behind Coolify's proxy is the repository's own example, but for the image's tag, the domain
/// said, the claim key and the setup key: its limits and its protections never drift.
#[test]
fn the_compose_files_are_those_of_the_repository() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let place = Place::Domain("escouade.acme.test".into());
    for (kind, file) in [
        (ServerKind::Run, "deploy/coolify/docker-compose.yml"),
        (
            ServerKind::Team,
            "crates/escouade-team-server/deploy/coolify.yml",
        ),
    ] {
        let varies = |l: &String| {
            !l.starts_with("image:")
                && !l.contains("ALLOW_HOSTS")
                && !l.contains("ESCOUADE_OWNER")
                && !l.contains("ESCOUADE_CLAIM_KEY")
                // The setup key (ESC-977) is the user's, deploying by hand: Escouade installs with ESCOUADE_OWNER.
                && !l.contains("ESCOUADE_SETUP_KEY")
        };
        let ours: Vec<_> = lines_of(&compose(kind, "2.3.0", &place))
            .into_iter()
            .filter(varies)
            .collect();
        let theirs: Vec<_> = lines_of(&std::fs::read_to_string(root.join(file)).unwrap())
            .into_iter()
            .filter(varies)
            .collect();
        assert_eq!(ours, theirs, "{file}");
    }
}

#[test]
fn the_image_is_of_this_escouade_s_line() {
    assert_eq!(image_tag("2.3.0-beta.24"), "beta");
    assert_eq!(image_tag("2.3.4"), "2.3");
    assert_eq!(image_tag("2.3.0-rc.1"), "2.3.0-rc.1");
}

#[test]
fn a_domain_is_a_name_alone() {
    let ok = |t: &str| domain_of(t).unwrap();
    assert_eq!(ok(""), None);
    assert_eq!(ok(" Escouade.Acme.fr "), Some("escouade.acme.fr".into()));
    assert_eq!(
        ok("https://escouade.acme.fr/"),
        Some("escouade.acme.fr".into())
    );
    for bad in [
        "acme",
        "-a.fr",
        "a..fr",
        "http://a.fr",
        "a.fr\"\n- X=1",
        "1.2.3.4",
    ] {
        assert_eq!(domain_of(bad), Err(InstallProblem::BadDomain), "{bad}");
    }
}

#[test]
fn the_end_of_a_log_is_bounded() {
    let long = format!("{}\nlast", "é".repeat(10_000));
    let end = end_of_log(&long, &[]).unwrap();
    assert!(end.len() <= 4096 && end.ends_with("last"));
    assert_eq!(end_of_log(" \n ", &[]), None);
}
