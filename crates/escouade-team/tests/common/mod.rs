//! The harness of the tests: the real `escouade-team-server`, started in the test on a temporary SQLite base,
//! behind a TCP relay the test can cut (or point at another server); devices with a keychain in memory; and a
//! transport that lies when the test tells it to.
#![allow(dead_code)]

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use escouade_team::client::{Call, LiveSocket, Method, Reply};
use escouade_team::crypto::invite::InviteLink;
use escouade_team::crypto::{MemberId, Purpose, RecoveryKey, Role};
use escouade_team::recovery::{Choice, Rescued};
use escouade_team::wire::{self, Entries, Kind};
use escouade_team::{
    ClientError, Error, HttpTransport, MemoryKeychain, Options, Setup, Team, Transport, Vault,
};
use escouade_team_server::config::{Config, DatabaseConfig};
use escouade_team_server::Server;

pub const NOW: u64 = 1_800_000_000;

pub fn member(n: u8) -> MemberId {
    MemberId([n; 16])
}

/// A server on its own folder, served on an address of its own.
pub struct TestServer {
    pub server: Arc<Server>,
    pub addr: SocketAddr,
    pub folder: PathBuf,
    stop: Option<tokio::sync::oneshot::Sender<()>>,
}

impl TestServer {
    pub async fn start(folder: PathBuf, change: impl FnOnce(&mut Config)) -> TestServer {
        let mut config = Config::in_folder(&folder);
        config.rates = escouade_team_server::config::Rates::unpaced();
        change(&mut config);
        let server = Arc::new(Server::open(config).await.expect("the server opens"));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
        let s = server.clone();
        tokio::spawn(async move {
            let _ = s
                .serve(listener, None, async {
                    let _ = stopped.await;
                })
                .await;
        });
        TestServer {
            server,
            addr,
            folder,
            stop: Some(stop),
        }
    }

    pub fn stop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        self.stop();
    }
}

/// A TCP relay in front of the server: the devices reach it, the test cuts its connections or points it elsewhere.
pub struct Relay {
    pub addr: SocketAddr,
    target: Arc<Mutex<SocketAddr>>,
    conns: Arc<Mutex<Vec<tokio::task::JoinHandle<()>>>>,
    accept: tokio::task::JoinHandle<()>,
}

impl Relay {
    pub async fn to(target: SocketAddr) -> Relay {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let target = Arc::new(Mutex::new(target));
        let conns: Arc<Mutex<Vec<tokio::task::JoinHandle<()>>>> = Arc::default();
        let (t, c) = (target.clone(), conns.clone());
        let accept = tokio::spawn(async move {
            while let Ok((mut inbound, _)) = listener.accept().await {
                let to = *t.lock().unwrap();
                let task = tokio::spawn(async move {
                    if let Ok(mut outbound) = tokio::net::TcpStream::connect(to).await {
                        let _ = tokio::io::copy_bidirectional(&mut inbound, &mut outbound).await;
                    }
                });
                c.lock().unwrap().push(task);
            }
        });
        Relay {
            addr,
            target,
            conns,
            accept,
        }
    }

    /// Drops every connection through it (the live ones too).
    pub fn cut(&self) {
        for task in self.conns.lock().unwrap().drain(..) {
            task.abort();
        }
    }

    pub fn point_to(&self, target: SocketAddr) {
        *self.target.lock().unwrap() = target;
        self.cut();
    }

    pub fn base(&self) -> String {
        format!("http://{}", self.addr)
    }
}

impl Drop for Relay {
    fn drop(&mut self) {
        self.cut();
        self.accept.abort();
    }
}

/// What the lying transport does to the team's stream.
#[derive(Default)]
pub struct Lies {
    /// Hides the team's entries after this number.
    pub hide_after: Option<u64>,
    /// Serves this payload in place of the commit of this epoch.
    pub swap_commit: Option<(u64, Vec<u8>)>,
    /// Flips a byte of the payload of the entry of this number.
    pub flip: Option<u64>,
    /// Answers a network error after sending the next commit (the device does not hear back).
    pub lose_commit_answer: bool,
    /// The lies on a project's stream (TS-5), on the reads of the project of this hex id only.
    pub project: Option<String>,
    /// Drops the entry of this number from the project's reads.
    pub project_drop: Option<u64>,
    /// Serves the payloads of these two entries swapped.
    pub project_swap: Option<(u64, u64)>,
    /// Serves the entry of this number again, after the last.
    pub project_replay: Option<u64>,
    /// Flips a byte of the payload of the entry of this number.
    pub project_flip: Option<u64>,
    /// Hides the project's entries after this number.
    pub project_hide_after: Option<u64>,
    /// Answers a network error after sending the next operation of a project.
    pub lose_op_answer: bool,
    /// Serves these payloads as entries of their numbers, beside the real ones (a forged entry, a replay: TS-13).
    pub project_inject: Vec<(u64, Vec<u8>)>,
    /// Every request fails as when the network is cut, for this device alone (the relay cuts every device: OE-2).
    pub offline: bool,
    /// The requests of a team whose route (after `/v2/teams/<team>`) starts with this go to a route no server has (`/v2/unserved…`): a route added since
    /// the server (ESC-856).
    pub unserved: Option<String>,
    /// Serves this card in place of the one the server answers to `GET /v2/codes/…` (MT-5).
    pub card_swap: Option<wire::CodeCard>,
    /// Flips a byte of the card answered to `GET /v2/codes/…`.
    pub card_flip: bool,
    /// Changes the requests to enter answered to an administrator's device (MT-6).
    pub requests_edit: Option<RequestsEdit>,
    /// Serves this payload in place of the team's entry of this number.
    pub team_payload: Option<(u64, Vec<u8>)>,
    /// Answers a network error after letting the next entry by the code in (the device does not hear back).
    pub lose_accept_answer: bool,
}

/// What the lying server does to the requests it answers.
pub type RequestsEdit = Box<dyn Fn(&mut wire::WaitingRequests) + Send>;

/// A transport around the real one: honest until the test sets its lies; it can hold the next commit until the
/// test lets it go, and counts the refused commits.
pub struct Liar {
    pub inner: Arc<dyn Transport>,
    pub lies: Mutex<Lies>,
    /// When set, the next commit waits: `.0` is told it is there, then it waits for `.1`.
    pub gate: Mutex<
        Option<(
            tokio::sync::oneshot::Sender<()>,
            tokio::sync::oneshot::Receiver<()>,
        )>,
    >,
    pub conflicts: AtomicUsize,
    pub sign_ins: AtomicU64,
    /// Every request this device sends, when set: its method and path, and its body (MT-5's test reads them all).
    pub seen: Mutex<Option<Vec<Seen>>>,
}

/// A request as the test reads it: `GET /v2/…` and its body.
pub type Seen = (String, Vec<u8>);

impl Liar {
    pub fn new(inner: Arc<dyn Transport>) -> Arc<Liar> {
        Arc::new(Liar {
            inner,
            lies: Mutex::default(),
            gate: Mutex::new(None),
            conflicts: AtomicUsize::new(0),
            sign_ins: AtomicU64::new(0),
            seen: Mutex::new(None),
        })
    }

    /// The next commit waits: the receiver says it is there, the sender lets it go.
    pub fn hold_next_commit(
        &self,
    ) -> (
        tokio::sync::oneshot::Receiver<()>,
        tokio::sync::oneshot::Sender<()>,
    ) {
        let (there_tx, there_rx) = tokio::sync::oneshot::channel();
        let (go_tx, go_rx) = tokio::sync::oneshot::channel();
        *self.gate.lock().unwrap() = Some((there_tx, go_rx));
        (there_rx, go_tx)
    }

    fn is_commit(call: &Call) -> bool {
        call.method == Method::Post
            && in_team(&call.path) == Some("/stream")
            && wire::decode::<wire::AppendRequest>(&call.body).is_ok_and(|r| r.kind == Kind::Commit)
    }

    fn lie(&self, reply: &mut Reply) {
        let lies = self.lies.lock().unwrap();
        if lies.hide_after.is_none()
            && lies.swap_commit.is_none()
            && lies.flip.is_none()
            && lies.team_payload.is_none()
        {
            return;
        }
        let Ok(mut page) = wire::decode::<Entries>(&reply.body) else {
            return;
        };
        if let Some(n) = lies.hide_after {
            page.entries.retain(|e| e.seq <= n);
            page.more = false;
        }
        for e in &mut page.entries {
            if let Some((epoch, payload)) = &lies.swap_commit {
                if e.kind == Kind::Commit && e.epoch == Some(*epoch) {
                    e.payload = payload.clone();
                }
            }
            if lies.flip == Some(e.seq) {
                e.payload[0] ^= 1;
            }
            if let Some((_, payload)) = lies.team_payload.as_ref().filter(|(n, _)| *n == e.seq) {
                e.payload = payload.clone();
            }
        }
        reply.body = wire::encode(&page);
    }
}

impl Liar {
    fn lie_project(&self, path: &str, reply: &mut Reply) {
        let lies = self.lies.lock().unwrap();
        let Some(project) = &lies.project else {
            return;
        };
        if !path.contains(project.as_str()) {
            return;
        }
        let Ok(mut page) = wire::decode::<Entries>(&reply.body) else {
            return;
        };
        if let Some(n) = lies.project_hide_after {
            page.entries.retain(|e| e.seq <= n);
            page.more = false;
        }
        if let Some(n) = lies.project_drop {
            page.entries.retain(|e| e.seq != n);
        }
        if let Some((a, b)) = lies.project_swap {
            let pa = page
                .entries
                .iter()
                .find(|e| e.seq == a)
                .map(|e| e.payload.clone());
            let pb = page
                .entries
                .iter()
                .find(|e| e.seq == b)
                .map(|e| e.payload.clone());
            if let (Some(pa), Some(pb)) = (pa, pb) {
                for e in &mut page.entries {
                    if e.seq == a {
                        e.payload = pb.clone();
                    } else if e.seq == b {
                        e.payload = pa.clone();
                    }
                }
            }
        }
        if let Some(n) = lies.project_flip {
            for e in &mut page.entries {
                if e.seq == n {
                    let i = e.payload.len() / 2;
                    e.payload[i] ^= 1;
                }
            }
        }
        if !lies.project_inject.is_empty() {
            let since: u64 = path
                .split("since=")
                .nth(1)
                .and_then(|s| s.split('&').next())
                .and_then(|s| s.parse().ok())
                .unwrap_or(0);
            for (seq, payload) in &lies.project_inject {
                if *seq > since && !page.entries.iter().any(|e| e.seq == *seq) {
                    page.entries.push(wire::Entry {
                        seq: *seq,
                        kind: Kind::Message,
                        epoch: None,
                        device: vec![0; 16],
                        at: 0,
                        payload: payload.clone(),
                    });
                }
            }
            page.entries.sort_by_key(|e| e.seq);
            if let Some(l) = path
                .split("limit=")
                .nth(1)
                .and_then(|s| s.parse::<usize>().ok())
            {
                page.entries.truncate(l);
            }
        }
        if let Some(n) = lies.project_replay {
            let again = page.entries.iter().find(|e| e.seq == n).cloned();
            let last = page.entries.last().map(|e| e.seq);
            if let (Some(mut again), Some(last), false) = (again, last, page.more) {
                again.seq = last + 1;
                page.entries.push(again);
            }
        }
        reply.body = wire::encode(&page);
    }
}

#[async_trait]
impl Transport for Liar {
    async fn call(&self, mut call: Call) -> Result<Reply, ClientError> {
        if self.lies.lock().unwrap().offline {
            return Err(ClientError::Net("cut".into()));
        }
        let unserved = self.lies.lock().unwrap().unserved.clone();
        if let Some(rest) = unserved.and_then(|u| {
            in_team(&call.path)
                .and_then(|r| r.strip_prefix(u.as_str()))
                .map(str::to_owned)
        }) {
            call.path = format!("/v2/unserved{rest}");
        }
        if call.path == "/v2/auth/session" {
            self.sign_ins.fetch_add(1, Ordering::SeqCst);
        }
        if let Some(seen) = self.seen.lock().unwrap().as_mut() {
            seen.push((
                format!("{:?} {}", call.method, call.path),
                call.body.clone(),
            ));
        }
        let code_read = call.method == Method::Get && call.path.starts_with("/v2/codes/");
        let commit = Self::is_commit(&call);
        if commit {
            let gate = self.gate.lock().unwrap().take();
            if let Some((there, go)) = gate {
                let _ = there.send(());
                let _ = go.await;
            }
        }
        let rest = in_team(&call.path).unwrap_or_default().to_string();
        let team_read = call.method == Method::Get && rest.starts_with("/stream");
        let project_path = call.path.clone();
        let requests_read = call.method == Method::Get && rest == "/requests";
        let accept = rest.starts_with("/requests/") && rest.ends_with("/accept");
        let project_read = call.method == Method::Get
            && rest.starts_with("/projects/")
            && rest.contains("/stream");
        let project_op = call.method == Method::Post
            && rest.starts_with("/projects/")
            && wire::decode::<wire::AppendRequest>(&call.body)
                .is_ok_and(|r| r.kind == Kind::Message);
        let mut reply = self.inner.call(call).await?;
        if project_op {
            let mut lies = self.lies.lock().unwrap();
            if lies.lose_op_answer {
                lies.lose_op_answer = false;
                return Err(ClientError::Net("the answer was lost".into()));
            }
        }
        if project_read && reply.status == 200 {
            self.lie_project(&project_path, &mut reply);
        }
        if commit {
            if reply.status == 409 {
                self.conflicts.fetch_add(1, Ordering::SeqCst);
            }
            let mut lies = self.lies.lock().unwrap();
            if lies.lose_commit_answer {
                lies.lose_commit_answer = false;
                return Err(ClientError::Net("the answer was lost".into()));
            }
        }
        if team_read && reply.status == 200 {
            self.lie(&mut reply);
        }
        if requests_read && reply.status == 200 {
            if let Some(edit) = &self.lies.lock().unwrap().requests_edit {
                let mut page: wire::WaitingRequests = wire::decode(&reply.body).unwrap();
                edit(&mut page);
                reply.body = wire::encode(&page);
            }
        }
        if accept && reply.status == 200 {
            let mut lies = self.lies.lock().unwrap();
            if std::mem::take(&mut lies.lose_accept_answer) {
                return Err(ClientError::Net("the answer was lost".into()));
            }
        }
        if code_read {
            let lies = self.lies.lock().unwrap();
            if let Some(card) = &lies.card_swap {
                reply.status = 200;
                reply.body = wire::encode(card);
            } else if lies.card_flip && reply.status == 200 {
                if let Ok(mut card) = wire::decode::<wire::CodeCard>(&reply.body) {
                    let i = card.card.len() / 2;
                    card.card[i] ^= 1;
                    reply.body = wire::encode(&card);
                }
            }
        }
        Ok(reply)
    }

    async fn live(&self, path: &str, token: &str) -> Result<Box<dyn LiveSocket>, ClientError> {
        self.inner.live(path, token).await
    }

    fn protocol(&self) -> u32 {
        self.inner.protocol()
    }
}

/// A route of a team (`/v2/teams/<team>/…`) without its team: `/stream`, `/projects/…`. None for a route of the
/// server (`/v2/auth/…`, `/v2/me`).
pub fn in_team(path: &str) -> Option<&str> {
    let rest = path.strip_prefix("/v2/teams/")?;
    let (team, rest) = rest.split_at_checked(32)?;
    team.bytes().all(|b| b.is_ascii_hexdigit()).then_some(rest)
}

/// A device of a test: its own folder and keychain, its transport (a liar, honest by default), its sessions (one per
/// server, shared by its teams).
pub struct Place {
    pub folder: tempfile::TempDir,
    pub keychain: Arc<MemoryKeychain>,
    pub liar: Arc<Liar>,
    pub options: Options,
    pub servers: escouade_team::ServerSessions,
}

impl Place {
    pub fn new(base: &str) -> Place {
        Self::speaking(base, wire::Protocols::OURS)
    }

    /// A device that speaks `protocols` (ESC-856): a newer or an older client than this build.
    pub fn speaking(base: &str, protocols: wire::Protocols) -> Place {
        let http = reqwest::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(30))
            .build()
            .unwrap();
        let transport = Arc::new(
            HttpTransport::new(base, http, None, None)
                .unwrap()
                .with_protocols(protocols),
        );
        Place {
            folder: tempfile::tempdir().unwrap(),
            keychain: Arc::new(MemoryKeychain::default()),
            liar: Liar::new(transport),
            options: Options::default(),
            servers: escouade_team::ServerSessions::default(),
        }
    }

    pub fn setup(&self) -> Setup {
        Setup {
            folder: self.folder.path().join("teams"),
            vault: Vault::new(self.keychain.clone(), self.folder.path().join("data")),
            transport: self.liar.clone(),
            server: "team.example.org".into(),
            options: self.options,
            servers: self.servers.clone(),
        }
    }
}

/// A team's world: its server (behind a relay), and its devices.
pub struct World {
    pub server: TestServer,
    pub relay: Relay,
    pub dir: tempfile::TempDir,
    /// The PostgreSQL schema of the test, dropped by [`World::finish`].
    pub schema: Option<String>,
}

/// The server's base: SQLite, or PostgreSQL when `ESCOUADE_TEST_POSTGRES_URL` is set (TS-5, as TS-1).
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

impl World {
    pub async fn new() -> World {
        Self::with(|_| {}).await
    }

    pub async fn with(change: impl FnOnce(&mut Config)) -> World {
        let dir = tempfile::tempdir().unwrap();
        let server = TestServer::start(dir.path().join("server"), change).await;
        let relay = Relay::to(server.addr).await;
        World {
            server,
            relay,
            dir,
            schema: None,
        }
    }

    /// A world whose server is on `backend`.
    pub async fn on(backend: &Backend) -> World {
        Self::on_with(backend, |_| {}).await
    }

    pub async fn on_with(backend: &Backend, change: impl FnOnce(&mut Config)) -> World {
        let schema = match backend {
            Backend::Sqlite => None,
            Backend::Postgres(_) => {
                let mut b = [0u8; 8];
                getrandom::fill(&mut b).unwrap();
                Some(format!("c_{}", hex::encode(b)))
            }
        };
        let (b, s) = (backend.clone(), schema.clone());
        let mut world = Self::with(move |c| {
            if let (Backend::Postgres(url), Some(s)) = (b, s) {
                c.database = DatabaseConfig::Postgres {
                    url,
                    schema: Some(s),
                };
            }
            change(c)
        })
        .await;
        world.schema = schema;
        world
    }

    /// Stops the server, and drops the PostgreSQL schema of the test.
    pub async fn finish(mut self) {
        self.server.stop();
        if let (Some(schema), Ok(url)) = (
            self.schema.take(),
            std::env::var("ESCOUADE_TEST_POSTGRES_URL"),
        ) {
            if let Ok(pg) = escouade_team_server::db::postgres::Postgres::connect(&url, None).await
            {
                let _ = pg.drop_schema(&schema).await;
            }
        }
    }

    pub fn place(&self) -> Place {
        Place::new(&self.relay.base())
    }

    /// The owner's device creates the team.
    pub async fn create(&self, place: &Place, who: MemberId) -> Team {
        let token = self.server.server.new_team_token().await.unwrap();
        let (team, _recovery) = Team::create(place.setup(), Some(&token), who, None, NOW)
            .await
            .expect("the team is created");
        team
    }

    /// The whole invitation: the admin's link and token, the invitee's request, the admission, the Welcome.
    pub async fn join(&self, admin: &mut Team, place: &Place, who: MemberId, role: Role) -> Team {
        let (link, token) = admin
            .invite(Purpose::NewMember(role), NOW)
            .await
            .expect("an invitation");
        // The link travels as text.
        let link = InviteLink::parse(&link.to_url()).unwrap();
        let token = token.expect("an administrator gets the server's token");
        let mut device = Team::join(place.setup(), &token, &link, who)
            .await
            .expect("the device enrols and asks");
        admin.sync().await.unwrap();
        let request = admin
            .requests()
            .last()
            .cloned()
            .expect("the admin sees the request");
        // The person who invites compares the six words with the invitee's screen (SR2-08).
        let words = device
            .join_words()
            .expect("the invitee shows its six words")
            .join(" ");
        admin.admit(&request, &words, NOW).await.expect("admitted");
        let synced = device.sync().await.unwrap();
        assert!(synced.joined, "the device joins by its Welcome");
        device
    }
}

/// A recovery by the words that keeps everyone of the state found: its leaf back in the team.
pub async fn rescue_all(
    rescue: &Place,
    token: &str,
    words: &str,
    six: &str,
) -> Result<Rescued, Error> {
    let setup = rescue.setup();
    let found = Team::look_back(&setup, &setup, token, words, six, NOW).await?;
    Team::recover(&setup, token, words, six, &Choice::everyone(&found)).await
}

/// The same, to the end: the team on the device of `onto`, and its new recovery key.
pub async fn rescue_onto(
    rescue: &Place,
    onto: &Place,
    token: &str,
    words: &str,
    six: &str,
) -> (Team, RecoveryKey) {
    rescue_all(rescue, token, words, six)
        .await
        .expect("the leaf is back")
        .hand_over(onto.setup(), NOW)
        .await
        .expect("the team is recovered")
}
