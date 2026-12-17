//! The harness of the integration tests: a real server on localhost, on a temporary SQLite base, or on PostgreSQL
//! when `ESCOUADE_TEST_POSTGRES_URL` is set (a schema of its own per test), and a client that speaks its CBOR.
//!
//! **A team's routes** are written `/v2/teams/:t/…`: the client puts its device's team in place of `:t` (protocol 2,
//! the team in the path of each route). A test that aims at another team writes its id.
#![allow(dead_code)]

use std::net::SocketAddr;
use std::time::Duration;

use ed25519_dalek::{Signer, SigningKey};
use escouade_team_server::api::wire::*;
use escouade_team_server::config::{Config, DatabaseConfig, FilesConfig, S3Config};
use escouade_team_server::db::Kind;
use escouade_team_server::transport::cbor;
use escouade_team_server::util::random;
use escouade_team_server::{auth, Server, PROTOCOL};
use reqwest::StatusCode;
use serde::de::DeserializeOwned;
use serde::Serialize;

#[derive(Clone, Debug)]
pub enum Backend {
    Sqlite,
    Postgres(String),
}

impl Backend {
    /// PostgreSQL when its variable is set; `None` (the test is skipped) otherwise.
    pub fn postgres() -> Option<Backend> {
        match std::env::var("ESCOUADE_TEST_POSTGRES_URL") {
            Ok(url) if !url.is_empty() => Some(Backend::Postgres(url)),
            _ => {
                // The CI's Linux job has a base: there, a variant without it fails instead of passing without a word.
                assert!(
                    std::env::var("ESCOUADE_TEST_POSTGRES_REQUIRED").as_deref() != Ok("1"),
                    "ESCOUADE_TEST_POSTGRES_REQUIRED is set, ESCOUADE_TEST_POSTGRES_URL is not"
                );
                eprintln!(
                    "ESCOUADE_TEST_POSTGRES_URL is not set: the PostgreSQL variant is skipped"
                );
                None
            }
        }
    }
}

/// Each test, once on SQLite and once on PostgreSQL (skipped without its variable).
#[macro_export]
macro_rules! both {
    ($($name:ident),* $(,)?) => {
        mod sqlite {
            $(
                #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
                async fn $name() {
                    super::$name($crate::common::Backend::Sqlite).await;
                }
            )*
        }
        mod postgres {
            $(
                #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
                async fn $name() {
                    if let Some(b) = $crate::common::Backend::postgres() {
                        super::$name(b).await;
                    }
                }
            )*
        }
    };
}

pub struct TestServer {
    pub base: String,
    pub addr: SocketAddr,
    pub server: std::sync::Arc<Server>,
    pub dir: tempfile::TempDir,
    stop: Option<tokio::sync::oneshot::Sender<()>>,
    schema: Option<String>,
    /// The configuration it was opened with (`start_with`), for a restart on the same base.
    config: Option<Config>,
}

pub fn config(backend: &Backend, dir: &std::path::Path) -> (Config, Option<String>) {
    let mut config = Config::in_folder(dir);
    let mut schema = None;
    if let Backend::Postgres(url) = backend {
        let s = format!("t_{}", hex::encode(random::<8>()));
        config.database = DatabaseConfig::Postgres {
            url: url.clone(),
            schema: Some(s.clone()),
        };
        schema = Some(s);
    }
    // The tests do many requests from one address: a test of a rate puts it back (`bounds.rs`).
    config.rates = escouade_team_server::config::Rates::unpaced();
    (config, schema)
}

/// The S3 store of `ESCOUADE_TEST_S3_ENDPOINT` (with `_BUCKET`, `_ACCESS_KEY`, `_SECRET_KEY`), if set.
pub fn s3() -> Option<FilesConfig> {
    let endpoint = std::env::var("ESCOUADE_TEST_S3_ENDPOINT")
        .ok()
        .filter(|v| !v.is_empty())?;
    Some(FilesConfig::S3(S3Config {
        endpoint,
        bucket: std::env::var("ESCOUADE_TEST_S3_BUCKET").unwrap_or_else(|_| "escouade-test".into()),
        region: std::env::var("ESCOUADE_TEST_S3_REGION").unwrap_or_else(|_| "us-east-1".into()),
        access_key: std::env::var("ESCOUADE_TEST_S3_ACCESS_KEY").unwrap_or_default(),
        secret_key: std::env::var("ESCOUADE_TEST_S3_SECRET_KEY").unwrap_or_default(),
        prefix: format!("t{}/", hex::encode(random::<6>())),
    }))
}

impl TestServer {
    pub async fn start(backend: &Backend) -> TestServer {
        Self::start_with(backend, |_| {}).await
    }

    pub async fn start_with(backend: &Backend, change: impl FnOnce(&mut Config)) -> TestServer {
        let dir = tempfile::tempdir().unwrap();
        let (mut config, schema) = config(backend, dir.path());
        change(&mut config);
        let server = std::sync::Arc::new(
            Server::open(config.clone())
                .await
                .expect("the server opens"),
        );
        let mut s = Self::serve(server, dir, schema, None).await;
        s.config = Some(config);
        s
    }

    pub async fn serve(
        server: std::sync::Arc<Server>,
        dir: tempfile::TempDir,
        schema: Option<String>,
        tls: Option<std::sync::Arc<rustls::ServerConfig>>,
    ) -> TestServer {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
        let s = server.clone();
        let scheme = if tls.is_some() { "https" } else { "http" };
        tokio::spawn(async move {
            s.serve(listener, tls, async {
                let _ = stopped.await;
            })
            .await
            .unwrap();
        });
        TestServer {
            base: format!("{scheme}://{addr}"),
            addr,
            server,
            dir,
            stop: Some(stop),
            schema,
            config: None,
        }
    }

    /// Stops serving and opens the server again on the same base and folder, its configuration changed by `change` (a
    /// restart, as after a change of the deployment's configuration).
    pub async fn restart(mut self, change: impl FnOnce(&mut Config)) -> TestServer {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        let mut config = self.config.take().expect("a server of start_with");
        change(&mut config);
        let server =
            std::sync::Arc::new(Server::open(config.clone()).await.expect("it opens again"));
        let schema = self.schema.take();
        let dir = std::mem::replace(&mut self.dir, tempfile::tempdir().unwrap());
        let mut s = Self::serve(server, dir, schema, None).await;
        s.config = Some(config);
        s
    }

    /// The claim code of this start, as its log shows it (MT-2): None once the server is taken, or with an owner's key.
    pub fn claim_code(&self) -> Option<String> {
        let line = self.server.claim_line()?;
        escouade_cert::claim::normalize_code(&line)
    }

    /// The server taken by the claim code of its log (MT-2): its owner's first device, signed in, in no team.
    pub async fn claim_owner(&self) -> Device {
        let code = self
            .claim_code()
            .expect("a server that waits for its owner");
        let key = SigningKey::from_bytes(&random::<32>());
        let claimed: escouade_team_server::claim::wire::Claimed = self
            .client()
            .post(
                "/v2/claim",
                &escouade_team_server::claim::wire::ServerClaimRequest {
                    address: self.base.clone(),
                    public_key: key.verifying_key().to_bytes().to_vec(),
                    code: Some(code),
                    ..Default::default()
                },
            )
            .await
            .ok();
        let mut device = Device {
            key,
            id: claimed.device,
            team: Vec::new(),
            account: claimed.account,
            client: self.client(),
        };
        device.sign_in().await.unwrap();
        device
    }

    /// `account` named an operator by `owner`.
    pub async fn name_operator(&self, owner: &Device, account: &[u8]) {
        let r = owner
            .client
            .request(reqwest::Method::POST, "/v2/server/operators")
            .header("content-type", "application/cbor")
            .body(cbor::encode(
                &escouade_team_server::server::wire::RoleChange {
                    account: account.to_vec(),
                    on: true,
                },
            ))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), StatusCode::NO_CONTENT);
    }

    /// Waits until each team has that many live connections that listen to it.
    pub async fn listened(&self, teams: &[(&[u8], usize)]) {
        let hub = &self.server.app().hub;
        let end = tokio::time::Instant::now() + Duration::from_secs(30);
        for (team, n) in teams {
            let id: [u8; 16] = (*team).try_into().expect("a team's id");
            while hub.listeners(&id) != *n {
                assert!(
                    tokio::time::Instant::now() < end,
                    "{} live connections listen to the team, not {n}",
                    hub.listeners(&id)
                );
                tokio::time::sleep(Duration::from_millis(2)).await;
            }
        }
    }

    /// The PostgreSQL schema of the test, None on SQLite.
    pub fn schema(&self) -> Option<&str> {
        self.schema.as_deref()
    }

    pub fn client(&self) -> Client {
        Client::new(&self.base)
    }

    /// A new team, and its first device signed in, its administrator: an account and a team made in the base, whatever the
    /// server's policy (`POST /v2/teams` is the way of Escouade, MT-4).
    pub async fn new_team(&self) -> Device {
        let mut device = self.new_account().await;
        self.add_team(&mut device).await;
        device
    }

    /// A new account and its first device, signed in, in no team yet.
    pub async fn new_account(&self) -> Device {
        let key = SigningKey::from_bytes(&random::<32>());
        let made = self
            .server
            .app()
            .store
            .create_account(
                key.verifying_key().to_bytes(),
                escouade_team_server::util::now(),
            )
            .await
            .expect("an account");
        let mut device = Device {
            key,
            id: made.id.to_vec(),
            team: Vec::new(),
            account: made.account.to_vec(),
            client: self.client(),
        };
        device.sign_in().await.unwrap();
        device
    }

    /// A new team, `device` its first administrator; the device now speaks to it.
    pub async fn add_team(&self, device: &mut Device) -> Vec<u8> {
        let team: [u8; 16] = random();
        let id: [u8; 16] = device.id.as_slice().try_into().unwrap();
        self.server
            .app()
            .store
            .create_team(team, id, escouade_team_server::util::now())
            .await
            .expect("a team");
        device.set_team(&team);
        team.to_vec()
    }

    /// A recovery token of a new team (its founder an account of its own, left aside): the device it enrols is the
    /// team's administrator, as the token of `init` once made it.
    pub async fn recovery_token(&self) -> String {
        let store = &self.server.app().store;
        let now = escouade_team_server::util::now();
        let founder = store
            .create_account(random(), now)
            .await
            .expect("an account");
        let team: [u8; 16] = random();
        store
            .create_team(team, founder.id, now)
            .await
            .expect("a team");
        self.server
            .new_recovery_token(team)
            .await
            .expect("a recovery token")
    }

    /// A new team whose administrator enrolled by its recovery token, signed in: its audit says `device.enrolled`.
    pub async fn enrolled_team(&self) -> Device {
        let token = self.recovery_token().await;
        let mut device = Device::enroll(self, &token).await.expect("it enrols");
        device.sign_in().await.unwrap();
        device
    }

    /// One more device in the admin's team, signed in.
    pub async fn add_device(&self, admin: &Device) -> Device {
        let token = admin.enrollment_token().await;
        let mut device = Device::enroll(self, &token)
            .await
            .expect("the device enrols");
        device.sign_in().await.unwrap();
        device
    }

    /// Stops the server, and drops the PostgreSQL schema of the test.
    pub async fn finish(mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if let (Some(schema), Some(url)) = (
            self.schema.take(),
            std::env::var("ESCOUADE_TEST_POSTGRES_URL").ok(),
        ) {
            if let Ok(pg) = escouade_team_server::db::postgres::Postgres::connect(&url, None).await
            {
                let _ = pg.drop_schema(&schema).await;
            }
        }
    }
}

/// A refusal, as the server answers it.
#[derive(Debug, serde::Deserialize)]
pub struct Problem {
    pub error: String,
    pub message: String,
    #[serde(default)]
    pub detail: Option<ciborium::Value>,
}

#[derive(Clone)]
pub struct Client {
    pub http: reqwest::Client,
    pub base: String,
    pub protocol: Option<u32>,
    pub token: Option<String>,
    /// The team put in place of `:t` in a path, in hexadecimal.
    pub team: Option<String>,
}

pub enum Answer<T> {
    Ok(T),
    No(StatusCode, Problem),
}

impl<T: std::fmt::Debug> Answer<T> {
    pub fn ok(self) -> T {
        match self {
            Answer::Ok(t) => t,
            Answer::No(s, p) => panic!("refused: {s} {p:?}"),
        }
    }

    pub fn refused(self) -> (StatusCode, Problem) {
        match self {
            Answer::Ok(t) => panic!("accepted: {t:?}"),
            Answer::No(s, p) => (s, p),
        }
    }
}

impl Client {
    pub fn new(base: &str) -> Client {
        Client {
            http: reqwest::Client::builder()
                .timeout(Duration::from_secs(30))
                .build()
                .unwrap(),
            base: base.to_string(),
            protocol: Some(PROTOCOL),
            token: None,
            team: None,
        }
    }

    /// A path with its `:t` given its team.
    pub fn path(&self, path: &str) -> String {
        match &self.team {
            Some(t) => path.replacen("/teams/:t", &format!("/teams/{t}"), 1),
            None => path.to_string(),
        }
    }

    pub fn request(&self, method: reqwest::Method, path: &str) -> reqwest::RequestBuilder {
        let mut r = self
            .http
            .request(method, format!("{}{}", self.base, self.path(path)));
        if let Some(p) = self.protocol {
            r = r.header("escouade-protocol", p.to_string());
        }
        if let Some(t) = &self.token {
            r = r.bearer_auth(t);
        }
        r
    }

    pub async fn answer<R: DeserializeOwned>(r: reqwest::Response) -> Answer<R> {
        let status = r.status();
        let bytes = r.bytes().await.unwrap();
        if status.is_success() {
            Answer::Ok(cbor::decode(&bytes).expect("a CBOR answer"))
        } else {
            Answer::No(
                status,
                ciborium::from_reader(&bytes[..]).expect("a CBOR problem"),
            )
        }
    }

    pub async fn post<B: Serialize, R: DeserializeOwned>(&self, path: &str, body: &B) -> Answer<R> {
        let r = self
            .request(reqwest::Method::POST, path)
            .header("content-type", "application/cbor")
            .body(cbor::encode(body))
            .send()
            .await
            .unwrap();
        Self::answer(r).await
    }

    pub async fn put<B: Serialize, R: DeserializeOwned>(&self, path: &str, body: &B) -> Answer<R> {
        let r = self
            .request(reqwest::Method::PUT, path)
            .header("content-type", "application/cbor")
            .body(cbor::encode(body))
            .send()
            .await
            .unwrap();
        Self::answer(r).await
    }

    pub async fn get<R: DeserializeOwned>(&self, path: &str) -> Answer<R> {
        let r = self
            .request(reqwest::Method::GET, path)
            .send()
            .await
            .unwrap();
        Self::answer(r).await
    }

    /// A body in CBOR sent: the status, and what was answered.
    pub async fn sent<B: Serialize>(
        &self,
        method: reqwest::Method,
        path: &str,
        body: &B,
    ) -> (StatusCode, Vec<u8>) {
        let r = self
            .request(method, path)
            .header("content-type", "application/cbor")
            .body(cbor::encode(body))
            .send()
            .await
            .unwrap();
        (r.status(), r.bytes().await.unwrap().to_vec())
    }

    /// A status only (204, a refusal…).
    pub async fn status(
        &self,
        method: reqwest::Method,
        path: &str,
        body: Option<Vec<u8>>,
    ) -> (StatusCode, Vec<u8>) {
        let mut r = self.request(method, path);
        if let Some(b) = body {
            r = r.header("content-type", "application/octet-stream").body(b);
        }
        let r = r.send().await.unwrap();
        (r.status(), r.bytes().await.unwrap().to_vec())
    }
}

#[derive(Clone)]
pub struct Device {
    pub key: SigningKey,
    pub id: Vec<u8>,
    /// The team it speaks to (`:t`).
    pub team: Vec<u8>,
    pub account: Vec<u8>,
    pub client: Client,
}

impl Device {
    pub async fn enroll(server: &TestServer, token: &str) -> Result<Device, (StatusCode, Problem)> {
        Self::enroll_on(server.client(), token).await
    }

    /// Enrols through a given client (TLS, a server run by the binary).
    pub async fn enroll_on(client: Client, token: &str) -> Result<Device, (StatusCode, Problem)> {
        let key = SigningKey::from_bytes(&random::<32>());
        let answer: Answer<EnrollResponse> = client
            .post(
                "/v2/enroll",
                &EnrollRequest {
                    token: token.to_string(),
                    public_key: key.verifying_key().to_bytes().to_vec(),
                },
            )
            .await;
        match answer {
            Answer::Ok(r) => {
                let mut d = Device {
                    key,
                    id: r.device,
                    team: Vec::new(),
                    account: r.account,
                    client,
                };
                d.set_team(&r.team);
                Ok(d)
            }
            Answer::No(s, p) => Err((s, p)),
        }
    }

    pub fn id_hex(&self) -> String {
        hex::encode(&self.id)
    }

    /// Speaks through another client (a server started again), to the same team.
    pub fn reconnect(&mut self, client: Client) {
        self.client = client;
        let team = self.team.clone();
        self.set_team(&team);
    }

    /// The team it speaks to from now on.
    pub fn set_team(&mut self, team: &[u8]) {
        self.team = team.to_vec();
        self.client.team = Some(hex::encode(team));
    }

    /// The same device, session and all, speaking to another team.
    pub fn on(&self, team: &[u8]) -> Device {
        let mut d = self.clone();
        d.set_team(team);
        d
    }

    /// The team's id in hexadecimal.
    pub fn team_hex(&self) -> String {
        hex::encode(&self.team)
    }

    /// Takes an invitation of another team, signed in: the device joins it with its own account (protocol 2).
    pub async fn join(&self, token: &str) -> Answer<EnrollResponse> {
        self.client
            .post(
                "/v2/enroll",
                &EnrollRequest {
                    token: token.to_string(),
                    public_key: self.key.verifying_key().to_bytes().to_vec(),
                },
            )
            .await
    }

    pub async fn challenge(&self) -> Answer<ChallengeResponse> {
        self.client
            .post(
                "/v2/auth/challenge",
                &ChallengeRequest {
                    device: self.id.clone(),
                },
            )
            .await
    }

    pub fn sign(&self, challenge: &[u8]) -> Vec<u8> {
        let challenge: [u8; 32] = challenge.try_into().unwrap();
        let id: [u8; 16] = self.id.as_slice().try_into().unwrap();
        self.key
            .sign(&auth::signed_message(&id, &challenge))
            .to_bytes()
            .to_vec()
    }

    pub async fn session(&self, challenge: &[u8], signature: Vec<u8>) -> Answer<TokenResponse> {
        self.client
            .post(
                "/v2/auth/session",
                &SessionRequest {
                    device: self.id.clone(),
                    challenge: challenge.to_vec(),
                    signature,
                },
            )
            .await
    }

    pub async fn sign_in(&mut self) -> Result<(), (StatusCode, Problem)> {
        let challenge = match self.challenge().await {
            Answer::Ok(c) => c.challenge,
            Answer::No(s, p) => return Err((s, p)),
        };
        let signature = self.sign(&challenge);
        match self.session(&challenge, signature).await {
            Answer::Ok(t) => {
                self.client.token = Some(t.token);
                Ok(())
            }
            Answer::No(s, p) => Err((s, p)),
        }
    }

    pub async fn enrollment_token(&self) -> String {
        let r: TokenResponse = self
            .client
            .post(
                "/v2/teams/:t/devices/enrollments",
                &EnrollmentRequest::default(),
            )
            .await
            .ok();
        r.token
    }

    pub async fn append_team(
        &self,
        kind: Kind,
        epoch: Option<u64>,
        payload: &[u8],
    ) -> Answer<Appended> {
        self.client
            .post(
                "/v2/teams/:t/stream",
                &AppendRequest {
                    own: false,
                    lease: None,
                    fence: None,
                    kind,
                    epoch,
                    payload: payload.to_vec(),
                },
            )
            .await
    }

    pub async fn message(&self, payload: &[u8]) -> u64 {
        self.append_team(Kind::Message, None, payload)
            .await
            .ok()
            .seq
    }

    pub async fn commit(&self, epoch: u64, payload: &[u8]) -> Answer<Appended> {
        self.append_team(Kind::Commit, Some(epoch), payload).await
    }

    /// A member's commit, said to be of their own devices only (SR2-02): the server takes a member's commit only so.
    pub async fn commit_own(&self, epoch: u64, payload: &[u8]) -> Answer<Appended> {
        self.client
            .post(
                "/v2/teams/:t/stream",
                &AppendRequest {
                    own: true,
                    lease: None,
                    fence: None,
                    kind: Kind::Commit,
                    epoch: Some(epoch),
                    payload: payload.to_vec(),
                },
            )
            .await
    }

    pub async fn append_project(&self, project: &[u8; 16], payload: &[u8]) -> Answer<Appended> {
        self.client
            .post(
                &format!("/v2/teams/:t/projects/{}/stream", hex::encode(project)),
                &AppendRequest {
                    own: false,
                    lease: None,
                    fence: None,
                    kind: Kind::Message,
                    epoch: None,
                    payload: payload.to_vec(),
                },
            )
            .await
    }

    pub async fn read_team(&self, since: u64) -> Entries {
        self.client
            .get(&format!("/v2/teams/:t/stream?since={since}"))
            .await
            .ok()
    }

    pub async fn read_project(&self, project: &[u8; 16], since: u64) -> Entries {
        self.client
            .get(&format!(
                "/v2/teams/:t/projects/{}/stream?since={since}",
                hex::encode(project)
            ))
            .await
            .ok()
    }

    pub async fn revoke(&self, device: &Device) -> StatusCode {
        self.client
            .status(
                reqwest::Method::POST,
                &format!("/v2/teams/:t/devices/{}/revoke", device.id_hex()),
                None,
            )
            .await
            .0
    }

    /// A file attached to `project` (SR2-03): `PUT`, `GET` and `DELETE /v2/teams/{t}/projects/{project}/files/{file}`.
    pub async fn file_in(
        &self,
        method: reqwest::Method,
        project: &[u8; 16],
        file: &[u8; 16],
        bytes: Option<Vec<u8>>,
    ) -> (StatusCode, Vec<u8>) {
        self.client
            .status(
                method,
                &format!(
                    "/v2/teams/:t/projects/{}/files/{}",
                    hex::encode(project),
                    hex::encode(file)
                ),
                bytes,
            )
            .await
    }

    pub async fn put_file(&self, file: &[u8; 16], bytes: Vec<u8>) -> StatusCode {
        self.client
            .status(
                reqwest::Method::PUT,
                &format!("/v2/teams/:t/files/{}", hex::encode(file)),
                Some(bytes),
            )
            .await
            .0
    }

    pub async fn get_file(&self, file: &[u8; 16]) -> (StatusCode, Vec<u8>) {
        self.client
            .status(
                reqwest::Method::GET,
                &format!("/v2/teams/:t/files/{}", hex::encode(file)),
                None,
            )
            .await
    }

    pub async fn delete_file(&self, file: &[u8; 16]) -> StatusCode {
        self.client
            .status(
                reqwest::Method::DELETE,
                &format!("/v2/teams/:t/files/{}", hex::encode(file)),
                None,
            )
            .await
            .0
    }

    /// A live connection.
    pub async fn live(&self, server: &TestServer) -> Live {
        use tokio_tungstenite::tungstenite::client::IntoClientRequest;
        let mut request = format!("ws://{}/v2/live", server.addr)
            .into_client_request()
            .unwrap();
        request
            .headers_mut()
            .insert("escouade-protocol", PROTOCOL.to_string().parse().unwrap());
        request.headers_mut().insert(
            "authorization",
            format!("Bearer {}", self.client.token.as_ref().unwrap())
                .parse()
                .unwrap(),
        );
        let (socket, _) = tokio_tungstenite::connect_async(request)
            .await
            .expect("the live connection opens");
        Live { socket }
    }
}

pub struct Live {
    pub socket: tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
}

#[derive(Debug, serde::Deserialize)]
pub struct Frame {
    pub stream: String,
    /// The team it is of (protocol 2).
    #[serde(with = "serde_bytes")]
    pub team: Vec<u8>,
    #[serde(default, with = "serde_bytes")]
    pub project: Option<Vec<u8>>,
    #[serde(default)]
    pub entry: Option<escouade_team_server::db::Entry>,
    #[serde(default)]
    pub claim: Option<escouade_team_server::db::Claim>,
}

#[allow(clippy::large_enum_variant)]
pub enum LiveEvent {
    Frame(Frame),
    Closed(Option<u16>),
}

impl Live {
    pub async fn next(&mut self, wait: Duration) -> Option<LiveEvent> {
        use futures_util::StreamExt as _;
        use tokio_tungstenite::tungstenite::Message;
        loop {
            let msg = tokio::time::timeout(wait, self.socket.next()).await.ok()?;
            match msg {
                Some(Ok(Message::Binary(b))) => {
                    return Some(LiveEvent::Frame(cbor::decode(&b).unwrap()))
                }
                Some(Ok(Message::Close(frame))) => {
                    return Some(LiveEvent::Closed(frame.map(|f| f.code.into())))
                }
                Some(Ok(_)) => continue,
                Some(Err(_)) | None => return Some(LiveEvent::Closed(None)),
            }
        }
    }

    pub async fn frame(&mut self) -> Frame {
        match self.next(Duration::from_secs(5)).await {
            Some(LiveEvent::Frame(f)) => f,
            Some(LiveEvent::Closed(c)) => panic!("closed: {c:?}"),
            None => panic!("no frame within 5 s"),
        }
    }
}
