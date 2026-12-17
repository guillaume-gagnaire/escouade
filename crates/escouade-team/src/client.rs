//! The client of the team server, protocol 2 (`docs/TEAM-MULTI.md` §3, §10.1): a device of an account signs the
//! server's challenge once, and its session serves each of its teams there ([`ServerSession`], one per server and
//! device, kept by [`ServerSessions`]); a team's calls go under `/v2/teams/{team}/` ([`ServerClient`]): enrolment by
//! token, the streams and their reading again from `since`, the encrypted files. One live connection per server
//! (`/v2/live`), which comes back by itself: each frame names its team, and goes to that team's feed alone.
//!
//! A server of protocol 1 (the 2.3 betas 1 to 18) is refused as such, [`ClientError::ServerProtocol1`]: « Ce
//! serveur d'équipe est d'une version d'avant (protocole 1). Son administrateur doit le réinstaller. »
//!
//! Every byte goes through a [`Transport`]. The app's is [`HttpTransport`]: the core's reqwest client (its proxy, its
//! authorities, `escouade_plugins::tls::app_builder`) for the requests, and for the live connection the same proxy
//! (an HTTP CONNECT tunnel, opened by hand as the app's live transcription does) and the same TLS configuration
//! (`tls::config`). The tests put a transport of their own around it to play a server that lies.
//!
//! **The protocols** (ESC-856, `docs/TEAM-SERVER.md` §14): each request says the protocol it is spoken in
//! (`Escouade-Protocol`) and the oldest of a server this client speaks (`Escouade-Protocol-Min`); each answer, the
//! server's. [`HttpTransport`] speaks the highest protocol both speak: its own until a server answers, then the
//! server's when it is older. A request a server refuses because it is spoken in a newer protocol than its own
//! (`protocol_too_new`, or `server_too_old` from a server of before ESC-856, which knows no range) is sent again once
//! in the server's, never in a protocol this client does not speak; a server older than every protocol it speaks is
//! [`ClientError::ServerTooOld`]. A route the server does not have (a newer server's) is [`ClientError::NotServed`].

use std::sync::Arc;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use ed25519_dalek::{Signer as _, SigningKey};
use futures_util::{SinkExt, StreamExt};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::{mpsc, Mutex};

use crate::wire::{self, *};

/// What the server's signed challenge is made of (`escouade_team_server::auth::signed_message`).
const AUTH_LABEL: &[u8] = b"escouade-team-server/auth/v1\0";

/// A session is renewed this long before it ends.
const RENEW_BEFORE: Duration = Duration::from_secs(30);

/// What a server of protocol 1 is said to be (`docs/TEAM-MULTI.md` §4.4).
pub const SERVER_PROTOCOL_1: &str =
    "Ce serveur d'équipe est d'une version d'avant (protocole 1). Son administrateur doit le réinstaller.";

#[derive(Debug, thiserror::Error)]
pub enum ClientError {
    #[error("the team server cannot be reached: {0}")]
    Net(String),
    #[error("Mets Escouade à jour : le serveur d'équipe ne parle plus cette version")]
    ClientTooOld,
    #[error("le serveur d'équipe est en retard sur cette version d'Escouade : son administrateur doit le mettre à jour")]
    ServerTooOld,
    /// A team server of protocol 1 (the 2.3 betas 1 to 18), which this client no longer speaks (MT-3,
    /// `docs/TEAM-MULTI.md` §2): it is installed again on an empty volume, not updated.
    #[error("{SERVER_PROTOCOL_1}")]
    ServerProtocol1,
    /// A route the server does not have (ESC-856): a newer server's, added since this one. The function that needs it
    /// is hidden or said to need a newer server, never shown as an error.
    #[error("Cette fonction demande un serveur d'équipe plus récent : son administrateur doit le mettre à jour")]
    NotServed,
    #[error("the server refused the sign-in: this device is unknown to it, or revoked")]
    SignInRefused,
    /// The server answers this team's stream as it answers a team the device is not in (protocol 2: 404, never saying
    /// a team exists): the device was taken out of the team, its account still signed in.
    #[error("this device is no longer in this team on its server")]
    NotInTeam,
    /// Another commit holds the epoch: process it first.
    #[error("a commit already holds epoch {}", .0.expected_epoch.saturating_sub(1))]
    EpochTaken(EpochTaken),
    /// A claim refused (TS-6): `taken` (another device holds the ticket), `stale_version` (it changed since),
    /// `claim_lost` (no longer this device's), `stale_token` (a holder's write under a token taken over); the claim as
    /// it is.
    #[error("the claim is refused ({code})")]
    Claim { code: String, claim: Box<Claim> },
    /// A lease of the team refused (OE-2): `taken` (another machine holds it), `lease_lost` (no longer this
    /// machine's), `stale_token` (a write in the name of its holder under a token taken over, or its lease over); the
    /// lease as it is.
    #[error("the lease is refused ({code})")]
    Lease { code: String, lease: Box<Lease> },
    #[error("the server refused ({status} {error}): {message}")]
    Refused {
        status: u16,
        error: String,
        message: String,
        /// The seconds until the server takes it again, when it says (the `Retry-After` of a 429).
        retry_after: Option<u64>,
    },
    #[error("the server's answer is not understood: {0}")]
    Decode(String),
    /// The address sends elsewhere (ESC-909): nothing goes there. Its origin and path, empty when it names none.
    #[error("the server's address sends to another one, not followed: {0}")]
    Redirected(String),
}

impl ClientError {
    /// The stable code of a refusal (`token_used`, `pair_tried`…).
    pub fn code(&self) -> Option<&str> {
        match self {
            ClientError::Refused { error, .. } => Some(error),
            _ => None,
        }
    }

    pub fn status(&self) -> Option<u16> {
        match self {
            ClientError::Refused { status, .. } => Some(*status),
            _ => None,
        }
    }

    /// The seconds until the server takes it again, when it says.
    pub fn retry_after(&self) -> Option<u64> {
        match self {
            ClientError::Refused { retry_after, .. } => *retry_after,
            _ => None,
        }
    }
}

/// A request, as a transport sends it.
#[derive(Clone, Debug)]
pub struct Call {
    pub method: Method,
    /// From the server's root: `/stream?since=3`.
    pub path: String,
    pub content_type: Option<&'static str>,
    pub body: Vec<u8>,
    pub token: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
    Put,
    Delete,
}

/// An answer.
#[derive(Clone, Debug)]
pub struct Reply {
    pub status: u16,
    pub body: Vec<u8>,
    /// The seconds a 429 asks to wait (its `Retry-After`), when it says.
    pub retry_after: Option<u64>,
    /// The server's protocol (its `Escouade-Protocol`), when it says: every answer of a server since ESC-856 does; a
    /// server of before, never.
    pub protocol: Option<u32>,
}

/// What a live connection gives.
#[derive(Debug)]
pub enum LiveMessage {
    Binary(Vec<u8>),
    /// The server closed it, with this code (4001 the session ended, 4003 the device is revoked).
    Closed(Option<u16>),
}

#[async_trait]
pub trait LiveSocket: Send {
    /// The next message; None once the connection is gone.
    async fn next(&mut self) -> Option<Result<LiveMessage, ClientError>>;
}

/// How the client reaches the server.
#[async_trait]
pub trait Transport: Send + Sync {
    async fn call(&self, call: Call) -> Result<Reply, ClientError>;
    /// Opens the live connection of `path` with the session `token`.
    async fn live(&self, path: &str, token: &str) -> Result<Box<dyn LiveSocket>, ClientError>;
    /// The protocol it speaks to its server now (ESC-856): the highest both speak, once the server answered.
    fn protocol(&self) -> u32 {
        PROTOCOL
    }
}

// === The app's transport ===

/// The largest answer of the server the client reads: a page of a stream (8 MiB on the server by default), a file or
/// a snapshot (25 MiB), with room for their CBOR. Past it, the answer is refused before it is read whole (its announced
/// length, or as it comes): a server that lies, or one in between, never makes the device allocate without a bound.
pub const MAX_REPLY: usize = 32 << 20;

/// The largest message of the live connection: a frame carries an entry (1 MiB on the server by default) and its
/// header. tungstenite's own bound is 64 MiB.
pub const MAX_LIVE_MESSAGE: usize = 4 << 20;

/// The body of an answer, `max` bytes at most: refused at once when its announced length is past it, else read
/// piece by piece and refused as soon as it goes past.
async fn read_bounded(mut reply: reqwest::Response, max: usize) -> Result<Vec<u8>, ClientError> {
    let too_large = || ClientError::Net(format!("the server's answer is larger than {max} bytes"));
    if reply.content_length().is_some_and(|n| n > max as u64) {
        return Err(too_large());
    }
    let mut body = Vec::new();
    while let Some(piece) = reply
        .chunk()
        .await
        .map_err(|e| ClientError::Net(e.to_string()))?
    {
        if body.len() + piece.len() > max {
            return Err(too_large());
        }
        body.extend_from_slice(&piece);
    }
    Ok(body)
}

/// The app's transport: the core's reqwest client, and its proxy and TLS for the live connection.
pub struct HttpTransport {
    base: reqwest::Url,
    http: reqwest::Client,
    tls: Option<Arc<rustls::ClientConfig>>,
    proxy: Option<reqwest::Url>,
    /// The protocols this client speaks.
    ours: Protocols,
    /// The protocol it speaks to this server: its own until the server says an older one.
    spoken: std::sync::atomic::AtomicU32,
}

impl HttpTransport {
    /// `base`, the server's address (`https://team.example.org`); `http`, a client to a server of Escouade, which follows
    /// no redirect ([`escouade_cert::client::secure`]); `tls`, the core's TLS configuration (`tls::config(&net)`); `proxy`, the proxy
    /// the server's host goes through (`tls::proxy_for(&net, host)`), for the live connection.
    pub fn new(
        base: &str,
        http: reqwest::Client,
        tls: Option<Arc<rustls::ClientConfig>>,
        proxy: Option<reqwest::Url>,
    ) -> Result<Self, ClientError> {
        let base = reqwest::Url::parse(base).map_err(|e| ClientError::Net(e.to_string()))?;
        if !matches!(base.scheme(), "http" | "https") {
            return Err(ClientError::Net(format!(
                "{}: not an http(s) address",
                base.scheme()
            )));
        }
        Ok(Self {
            base,
            http,
            tls,
            proxy,
            ours: Protocols::OURS,
            spoken: std::sync::atomic::AtomicU32::new(PROTOCOL),
        })
    }

    /// The same, speaking `ours` instead of this build's protocols: a test that plays a newer or an older client.
    pub fn with_protocols(mut self, ours: Protocols) -> Self {
        self.ours = ours;
        self.spoken = std::sync::atomic::AtomicU32::new(ours.protocol);
        self
    }

    /// What a server said of its protocol in an answer: the protocol to speak to it from now on, if both speak one.
    fn heard(&self, server: Option<u32>) -> Option<u32> {
        let common = self.ours.common(server?)?;
        self.spoken
            .store(common, std::sync::atomic::Ordering::SeqCst);
        Some(common)
    }

    /// The headers of the protocol of a request spoken in `spoken`.
    fn protocol_headers(&self, spoken: u32) -> [(&'static str, String); 2] {
        [
            (PROTOCOL_HEADER, spoken.to_string()),
            (
                MIN_PROTOCOL_HEADER,
                self.ours.min_server.min(spoken).to_string(),
            ),
        ]
    }

    fn url(&self, path: &str) -> Result<reqwest::Url, ClientError> {
        self.base
            .join(path)
            .map_err(|e| ClientError::Net(e.to_string()))
    }
}

#[async_trait]
impl Transport for HttpTransport {
    async fn call(&self, call: Call) -> Result<Reply, ClientError> {
        let method = match call.method {
            Method::Get => reqwest::Method::GET,
            Method::Post => reqwest::Method::POST,
            Method::Put => reqwest::Method::PUT,
            Method::Delete => reqwest::Method::DELETE,
        };
        let url = self.url(&call.path)?;
        let mut again = true;
        loop {
            let spoken = self.protocol();
            let mut r = self.http.request(method.clone(), url.clone());
            for (name, value) in self.protocol_headers(spoken) {
                r = r.header(name, value);
            }
            if let Some(t) = &call.token {
                r = r.bearer_auth(t);
            }
            if let Some(ct) = call.content_type {
                r = r.header("content-type", ct).body(call.body.clone());
            }
            let reply = r
                .send()
                .await
                .map_err(|e| ClientError::Net(e.to_string()))?;
            if let Some(to) = escouade_cert::client::redirected(&reply) {
                return Err(ClientError::Redirected(to));
            }
            let status = reply.status().as_u16();
            let header = |name| {
                reply
                    .headers()
                    .get(name)
                    .and_then(|v| v.to_str().ok())
                    .and_then(|v| v.trim().parse::<u64>().ok())
            };
            let retry_after = header(reqwest::header::RETRY_AFTER.as_str());
            let protocol = header(PROTOCOL_HEADER).and_then(|p| u32::try_from(p).ok());
            // A server older than the request's protocol refused it before any route (`protocol_too_new`, or
            // `server_too_old` from a server of before ESC-856): sent again once in the server's, if this client
            // speaks it. Nothing ran on the server; its body is read and dropped.
            if let Some(common) = self.heard(protocol) {
                if status == 400 && common < spoken && again {
                    again = false;
                    let _ = read_bounded(reply, MAX_REPLY).await;
                    continue;
                }
            }
            let body = read_bounded(reply, MAX_REPLY).await?;
            return Ok(Reply {
                status,
                body,
                retry_after,
                protocol,
            });
        }
    }

    fn protocol(&self) -> u32 {
        self.spoken.load(std::sync::atomic::Ordering::SeqCst)
    }

    async fn live(&self, path: &str, token: &str) -> Result<Box<dyn LiveSocket>, ClientError> {
        use tokio_tungstenite::tungstenite::client::IntoClientRequest;
        let mut url = self.url(path)?;
        let secure = url.scheme() == "https";
        url.set_scheme(if secure { "wss" } else { "ws" })
            .map_err(|_| ClientError::Net("the live address".into()))?;
        let host = url
            .host_str()
            .ok_or_else(|| ClientError::Net("no host".into()))?
            .to_string();
        let port = url
            .port_or_known_default()
            .ok_or_else(|| ClientError::Net("no port".into()))?;
        let net = |e: std::io::Error| ClientError::Net(e.to_string());

        let tcp = match &self.proxy {
            Some(proxy) => tunnel(proxy, &host, port).await?,
            None => tokio::net::TcpStream::connect((host.as_str(), port))
                .await
                .map_err(net)?,
        };
        let io: Box<dyn Io> = if secure {
            let config = self.tls.clone().ok_or_else(|| {
                ClientError::Net("no TLS configuration for the live connection".into())
            })?;
            let name = rustls_pki_types::ServerName::try_from(host.clone())
                .map_err(|e| ClientError::Net(e.to_string()))?;
            let tls = tokio_rustls::TlsConnector::from(config)
                .connect(name, tcp)
                .await
                .map_err(net)?;
            Box::new(tls)
        } else {
            Box::new(tcp)
        };
        let mut request = url
            .as_str()
            .into_client_request()
            .map_err(|e| ClientError::Net(e.to_string()))?;
        let headers = request.headers_mut();
        headers.insert(
            "authorization",
            format!("Bearer {token}")
                .parse()
                .map_err(|_| ClientError::Net("the token".into()))?,
        );
        for (name, value) in self.protocol_headers(self.protocol()) {
            headers.insert(name, value.parse().expect("a number is a header value"));
        }
        let config = tokio_tungstenite::tungstenite::protocol::WebSocketConfig::default()
            .max_message_size(Some(MAX_LIVE_MESSAGE))
            .max_frame_size(Some(MAX_LIVE_MESSAGE));
        let (socket, _) = tokio_tungstenite::client_async_with_config(request, io, Some(config))
            .await
            .map_err(|e| match e {
                tokio_tungstenite::tungstenite::Error::Http(r) => {
                    // Refused by the handshake: the next connection speaks the server's protocol, if this client
                    // speaks it (the live feed connects again by itself).
                    let server = r
                        .headers()
                        .get(PROTOCOL_HEADER)
                        .and_then(|v| v.to_str().ok())
                        .and_then(|v| v.trim().parse::<u32>().ok());
                    match (r.status().as_u16(), server) {
                        (_, Some(p)) if p < 2 => ClientError::ServerProtocol1,
                        (400, Some(p)) if self.ours.common(p).is_none() => {
                            ClientError::ServerTooOld
                        }
                        (426, _) => ClientError::ClientTooOld,
                        (status, _) => {
                            self.heard(server);
                            ClientError::Refused {
                                status,
                                error: "live".into(),
                                message: "the live connection was refused".into(),
                                retry_after: None,
                            }
                        }
                    }
                }
                e => ClientError::Net(e.to_string()),
            })?;
        Ok(Box::new(WsSocket { socket }))
    }
}

trait Io: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Io for T {}

/// A tunnel to `host:port` through the HTTP proxy `proxy` (CONNECT), its user and password sent when it has them.
async fn tunnel(
    proxy: &reqwest::Url,
    host: &str,
    port: u16,
) -> Result<tokio::net::TcpStream, ClientError> {
    use base64::Engine as _;
    let net = |e: std::io::Error| ClientError::Net(e.to_string());
    let p_host = proxy
        .host_str()
        .ok_or_else(|| ClientError::Net("the proxy has no host".into()))?;
    let p_port = proxy.port_or_known_default().unwrap_or(8080);
    let mut tcp = tokio::net::TcpStream::connect((p_host, p_port))
        .await
        .map_err(net)?;
    let mut head = format!("CONNECT {host}:{port} HTTP/1.1\r\nHost: {host}:{port}\r\n");
    if !proxy.username().is_empty() {
        let user = format!(
            "{}:{}",
            proxy.username(),
            proxy.password().unwrap_or_default()
        );
        head.push_str(&format!(
            "Proxy-Authorization: Basic {}\r\n",
            base64::engine::general_purpose::STANDARD.encode(user)
        ));
    }
    head.push_str("\r\n");
    tcp.write_all(head.as_bytes()).await.map_err(net)?;
    // The answer's head, byte by byte: nothing of the tunnel's own bytes is read past it.
    let mut answer = Vec::new();
    while !answer.ends_with(b"\r\n\r\n") {
        if answer.len() > 16 << 10 {
            return Err(ClientError::Net("the proxy's answer is too long".into()));
        }
        let mut b = [0u8; 1];
        if tcp.read(&mut b).await.map_err(net)? == 0 {
            return Err(ClientError::Net("the proxy closed the tunnel".into()));
        }
        answer.push(b[0]);
    }
    let line = String::from_utf8_lossy(&answer);
    let status = line.split_whitespace().nth(1).unwrap_or("");
    if status != "200" {
        return Err(ClientError::Net(format!(
            "the proxy refused the tunnel to {host} ({status})"
        )));
    }
    Ok(tcp)
}

struct WsSocket {
    socket: tokio_tungstenite::WebSocketStream<Box<dyn Io>>,
}

#[async_trait]
impl LiveSocket for WsSocket {
    async fn next(&mut self) -> Option<Result<LiveMessage, ClientError>> {
        use tokio_tungstenite::tungstenite::Message;
        loop {
            let message = self.socket.next().await?;
            return Some(match message {
                Ok(Message::Binary(b)) => Ok(LiveMessage::Binary(b.to_vec())),
                Ok(Message::Close(frame)) => Ok(LiveMessage::Closed(frame.map(|f| f.code.into()))),
                Ok(Message::Ping(p)) => {
                    let _ = self.socket.send(Message::Pong(p)).await;
                    continue;
                }
                Ok(_) => continue,
                Err(e) => Err(ClientError::Net(e.to_string())),
            });
        }
    }
}

// === The client ===

struct Session {
    token: String,
    until: Instant,
}

/// What enrolment gives.
#[derive(Clone, Debug)]
pub struct Enrolled {
    pub team: [u8; 16],
    pub device: [u8; 16],
    pub role: Role,
    /// The account of the device on the server (protocol 2): the same for each team this device enters there.
    pub account: [u8; 16],
}

/// One device on one server (protocol 2, `docs/TEAM-MULTI.md` §3.1): its key signs the challenge once, and the session
/// serves every team of the device there; the server's 429s are counted for the device, as the server counts them; one
/// live connection, whose frames are sorted to the teams' feeds ([`ServerClient::live`]). A team's calls go through
/// its [`ServerClient`], the view of one team on this session.
pub struct ServerSession {
    transport: Arc<dyn Transport>,
    device: [u8; 16],
    key: SigningKey,
    session: Mutex<Option<Session>>,
    /// The server's 429s: until when this device waits, and how many came in a row.
    cooldown: std::sync::Mutex<Cooldown>,
    /// The live connection of the device, while a team's feed listens to it.
    live: std::sync::Mutex<std::sync::Weak<LiveHub>>,
}

/// The client of one team of a device on its server: the routes under `/v2/teams/{team}/`, on the device's session
/// ([`ServerSession`]), shared with its other teams on that server.
pub struct ServerClient {
    server: Arc<ServerSession>,
    team: [u8; 16],
    /// `/v2/teams/<team>`, put before each of the team's routes.
    prefix: String,
}

/// The sessions of this device's servers (protocol 2): one per server and device, whichever team asks for it. The app
/// keeps one for all its teams (`Setup::servers`); each team of a server then shares its session, its 429s and its live
/// connection.
#[derive(Clone, Default)]
pub struct ServerSessions {
    open: Arc<std::sync::Mutex<OpenSessions>>,
}

/// The sessions open, by the server's host and the device.
type OpenSessions = std::collections::HashMap<(String, [u8; 16]), std::sync::Weak<ServerSession>>;

impl ServerSessions {
    /// The session of `device` on `server` (its host, as `Setup::server` names it): the one open, else a new one on
    /// `transport`.
    pub fn session(
        &self,
        server: &str,
        transport: Arc<dyn Transport>,
        device: [u8; 16],
        key: SigningKey,
    ) -> Arc<ServerSession> {
        let mut open = self.open.lock().unwrap_or_else(|e| e.into_inner());
        open.retain(|_, s| s.strong_count() > 0);
        let name = (server.to_ascii_lowercase(), device);
        if let Some(s) = open.get(&name).and_then(std::sync::Weak::upgrade) {
            return s;
        }
        let s = Arc::new(ServerSession::new(transport, device, key));
        open.insert(name, Arc::downgrade(&s));
        s
    }

    /// How many sessions are open: one per server and device.
    pub fn len(&self) -> usize {
        let open = self.open.lock().unwrap_or_else(|e| e.into_inner());
        open.values().filter(|s| s.strong_count() > 0).count()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// The wait after a 429 grows with each one in a row (1 s, 2 s, 4 s… never under the server's `Retry-After`), up to
/// this.
pub const RATE_WAIT_MAX: Duration = Duration::from_secs(60);

/// How long a gesture of the user (`patiently`) or a write waits, all 429s together, before it says it failed.
pub const RATE_PATIENCE: Duration = Duration::from_secs(30);

#[derive(Debug, Default)]
struct Cooldown {
    /// On tokio's clock (a test pauses it).
    until: Option<tokio::time::Instant>,
    strikes: u32,
}

tokio::task_local! {
    /// Set by [`patiently`]: the calls of this task wait out a 429 and send again, a read too.
    static PATIENT: bool;
}

/// Runs `f` as a gesture of the user (taking a ticket, a message to the thread): a 429 on the way is waited out (the
/// server's `Retry-After`, then longer) and the call sent again, for [`RATE_PATIENCE`] in all, before it fails. A
/// reading in the background is not patient: while the server asks to wait, it fails at once without a request, and
/// its next round reads.
pub async fn patiently<F: std::future::Future>(f: F) -> F::Output {
    PATIENT.scope(true, f).await
}

fn is_patient() -> bool {
    PATIENT.try_with(|p| *p).unwrap_or(false)
}

/// Sends a call that goes without a session, thus without a [`Client`] and its waits: in a gesture ([`patiently`]), a
/// 429 is waited out here, [`RATE_PATIENCE`] in all; outside of one, the answer is given as it is, as is a bound of the
/// server ([`is_bound`]).
pub(crate) async fn call_patient(
    transport: &dyn Transport,
    call: Call,
) -> Result<Reply, ClientError> {
    let (mut waited, mut strikes) = (Duration::ZERO, 0u32);
    loop {
        let reply = transport.call(call.clone()).await?;
        if reply.status != 429 || !is_patient() || is_bound(&reply) {
            return Ok(reply);
        }
        let grown = Duration::from_secs(1u64 << strikes.min(6));
        let wait = grown.max(Duration::from_secs(reply.retry_after.unwrap_or(1)));
        if waited + wait > RATE_PATIENCE {
            return Ok(reply);
        }
        tokio::time::sleep(wait).await;
        waited += wait;
        strikes += 1;
    }
}

/// The refusal of a call the client does not send while the server asks it to wait.
fn rate_limited(wait: Duration) -> ClientError {
    ClientError::Refused {
        status: 429,
        error: "rate_limited".into(),
        message: format!(
            "too many requests: this device waits {} s before it asks again",
            wait.as_secs().max(1)
        ),
        retry_after: Some(wait.as_secs().max(1)),
    }
}

/// A 429 that is not the pace of this device's requests (`rate_limited`) but a bound of the server (so many accounts an
/// hour, so many requests waiting: MT-9): its wait is in hours, it says nothing of the next calls. Told at once.
fn is_bound(reply: &Reply) -> bool {
    wire::decode::<Problem>(&reply.body).is_ok_and(|p| p.error != "rate_limited")
}

fn id16(bytes: &[u8]) -> Result<[u8; 16], ClientError> {
    bytes
        .try_into()
        .map_err(|_| ClientError::Decode("an id is 16 bytes".into()))
}

/// The message the device signs for a challenge.
pub fn signed_message(device: &[u8; 16], challenge: &[u8; 32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(AUTH_LABEL.len() + 48);
    out.extend_from_slice(AUTH_LABEL);
    out.extend_from_slice(device);
    out.extend_from_slice(challenge);
    out
}

fn enrolled(r: EnrollResponse) -> Result<Enrolled, ClientError> {
    Ok(Enrolled {
        team: id16(&r.team)?,
        device: id16(&r.device)?,
        role: r.role,
        account: id16(&r.account)?,
    })
}

/// A refusal of a route of the team itself: as for its stream, 404 says the device is out of it, or that the team is gone.
fn out_of_team(reply: &Reply) -> ClientError {
    match refusal(reply) {
        ClientError::Refused { status: 404, .. } => ClientError::NotInTeam,
        e => e,
    }
}

/// An answer that is not a success, as an error.
pub(crate) fn refusal(reply: &Reply) -> ClientError {
    let problem: Option<Problem> = wire::decode(&reply.body).ok();
    // A server of protocol 1 (MT-3): it says protocol 1 (since ESC-856), or nothing at all (before), and every route
    // of protocol 2 is unknown to it. Said as such, whatever the route: it is installed again, not updated.
    if reply.protocol.is_some_and(|p| p < 2)
        || (reply.protocol.is_none()
            && matches!(
                (reply.status, problem.as_ref().map(|p| p.error.as_str())),
                (404, Some("not_found")) | (400, Some("server_too_old"))
            ))
    {
        return ClientError::ServerProtocol1;
    }
    match (reply.status, problem) {
        (426, _) => ClientError::ClientTooOld,
        (400, Some(p)) if p.error == "server_too_old" || p.error == "protocol_too_new" => {
            ClientError::ServerTooOld
        }
        // A route the server does not have (ESC-856): `unknown_route`, said with the server's protocol; a method a
        // route does not have, 405.
        (404, Some(p)) if p.error == "unknown_route" => ClientError::NotServed,
        (405, _) => ClientError::NotServed,
        (409, Some(p)) if p.error == "epoch_taken" => {
            match p.detail.and_then(|d| d.deserialized::<EpochTaken>().ok()) {
                Some(detail) => ClientError::EpochTaken(detail),
                None => ClientError::Decode("an epoch_taken without its detail".into()),
            }
        }
        // A lease's refusal says its name; a claim's, its ticket.
        (409, Some(p))
            if matches!(p.error.as_str(), "taken" | "lease_lost" | "stale_token")
                && p.detail
                    .as_ref()
                    .is_some_and(|d| d.deserialized::<Lease>().is_ok()) =>
        {
            match p.detail.and_then(|d| d.deserialized::<Lease>().ok()) {
                Some(lease) => ClientError::Lease {
                    code: p.error,
                    lease: Box::new(lease),
                },
                None => ClientError::Decode("a refused lease without its detail".into()),
            }
        }
        (409, Some(p))
            if matches!(
                p.error.as_str(),
                "taken" | "stale_version" | "claim_lost" | "stale_token"
            ) =>
        {
            match p.detail.and_then(|d| d.deserialized::<Claim>().ok()) {
                Some(claim) => ClientError::Claim {
                    code: p.error,
                    claim: Box::new(claim),
                },
                None => ClientError::Decode("a refused claim without its detail".into()),
            }
        }
        (status, Some(p)) => ClientError::Refused {
            status,
            error: p.error,
            message: p.message,
            retry_after: reply.retry_after,
        },
        (status, None) => ClientError::Refused {
            status,
            error: String::new(),
            message: String::from_utf8_lossy(&reply.body).into_owned(),
            retry_after: reply.retry_after,
        },
    }
}

pub(crate) fn ok_cbor<T: serde::de::DeserializeOwned>(reply: Reply) -> Result<T, ClientError> {
    if !(200..300).contains(&reply.status) {
        return Err(refusal(&reply));
    }
    wire::decode(&reply.body).map_err(ClientError::Decode)
}

/// A slot of the pairing relay, as it goes in a path: five characters of its alphabet.
fn slot_path(slot: &str) -> Result<&str, ClientError> {
    if slot.len() == crate::pairing::SLOT_LEN && slot.bytes().all(|b| b.is_ascii_alphanumeric()) {
        Ok(slot)
    } else {
        Err(ClientError::Decode(
            "a code's slot is five characters".into(),
        ))
    }
}

// === The pairing relay, the side of the new device (not enrolled: no session) ===

/// The first message of the slot.
pub async fn pair_message(transport: &dyn Transport, slot: &str) -> Result<Vec<u8>, ClientError> {
    let reply = transport
        .call(Call {
            method: Method::Get,
            path: format!("/v2/pair/{}", slot_path(slot)?),
            content_type: None,
            body: Vec::new(),
            token: None,
        })
        .await?;
    Ok(ok_cbor::<PairMessage>(reply)?.message)
}

/// The new device's one try: the token that takes the answer.
pub async fn pair_try(
    transport: &dyn Transport,
    slot: &str,
    message: Vec<u8>,
    confirm: Vec<u8>,
) -> Result<String, ClientError> {
    let reply = transport
        .call(cbor_call(
            Method::Post,
            format!("/v2/pair/{}/try", slot_path(slot)?),
            &PairTry { message, confirm },
        ))
        .await?;
    Ok(ok_cbor::<PairTried>(reply)?.token)
}

/// The answer, once the device in the team left it (the slot goes with it), taken with the token of the try; None
/// while there is none.
pub async fn pair_take(
    transport: &dyn Transport,
    slot: &str,
    token: &str,
) -> Result<Option<Vec<u8>>, ClientError> {
    let reply = transport
        .call(cbor_call(
            Method::Post,
            format!("/v2/pair/{}/take", slot_path(slot)?),
            &PairTake {
                token: token.to_string(),
            },
        ))
        .await?;
    if reply.status == 204 {
        return Ok(None);
    }
    Ok(Some(ok_cbor::<PairAnswer>(reply)?.sealed))
}

/// `GET /v2/codes/{lookup}` (MT-5): the card of the team code whose lookup this is, with its team; None for a lookup
/// that finds nothing (wrong, replaced, taken away or expired: the server does not tell them apart). Asked without a
/// session: a newcomer has no account before their request goes (MT-6).
pub async fn code_card(
    transport: &dyn Transport,
    lookup: &[u8; 16],
) -> Result<Option<CodeCard>, ClientError> {
    let reply = call_patient(
        transport,
        Call {
            method: Method::Get,
            path: format!("/v2/codes/{}", hex::encode(lookup)),
            content_type: None,
            body: Vec::new(),
            token: None,
        },
    )
    .await?;
    match refused_as(&reply, "not_found") {
        true => Ok(None),
        false => ok_cbor(reply).map(Some),
    }
}

/// `POST /v2/accounts` (MT-6): an account and its device for the holder of a code in force; None for another lookup.
pub async fn open_account(
    transport: &dyn Transport,
    lookup: &[u8; 16],
    key: &SigningKey,
) -> Result<Option<AccountMade>, ClientError> {
    let call = cbor_call(
        Method::Post,
        "/v2/accounts".into(),
        &AccountAsk {
            public_key: key.verifying_key().to_bytes().to_vec(),
            lookup: lookup.to_vec(),
        },
    );
    let reply = call_patient(transport, call).await?;
    match refused_as(&reply, "not_found") {
        true => Ok(None),
        false => ok_cbor(reply).map(Some),
    }
}

/// Whether the server refused with this word (a route it does not have is another refusal, [`ClientError::NotServed`]).
fn refused_as(reply: &Reply, word: &str) -> bool {
    !(200..300).contains(&reply.status) && refusal(reply).code() == Some(word)
}

pub(crate) fn cbor_call(method: Method, path: String, body: &impl serde::Serialize) -> Call {
    Call {
        method,
        path,
        content_type: Some("application/cbor"),
        body: wire::encode(body),
        token: None,
    }
}

impl ServerSession {
    /// Enrols a new device, and its new account, with a single-use token of a team (an invitation's, a recovery's):
    /// `key` is the device's server key, kept for the server ([`crate::keychain`]).
    pub async fn enroll(
        transport: &dyn Transport,
        token: &str,
        key: &SigningKey,
    ) -> Result<Enrolled, ClientError> {
        let reply = transport
            .call(cbor_call(
                Method::Post,
                "/v2/enroll".into(),
                &EnrollRequest {
                    token: token.to_string(),
                    public_key: key.verifying_key().to_bytes().to_vec(),
                },
            ))
            .await?;
        enrolled(ok_cbor(reply)?)
    }

    /// This device, signed in, enters one more team of its server with a single-use token of that team (protocol 2):
    /// the same device and account, a new membership. Its live connection, open already, hears the team at once.
    pub async fn enroll_signed(&self, token: &str) -> Result<Enrolled, ClientError> {
        let reply = self
            .authed(cbor_call(
                Method::Post,
                "/v2/enroll".into(),
                &EnrollRequest {
                    token: token.to_string(),
                    public_key: self.key.verifying_key().to_bytes().to_vec(),
                },
            ))
            .await?;
        enrolled(ok_cbor(reply)?)
    }

    /// Makes a team on the server without a token (MT-4), by a device the server does not know: its account is born with
    /// the team, where the server's policy is open to every account. Else 403 (`not_allowed`, `max_teams`).
    pub async fn create_team_as_new(
        transport: &dyn Transport,
        key: &SigningKey,
    ) -> Result<Enrolled, ClientError> {
        let reply = transport
            .call(cbor_call(
                Method::Post,
                "/v2/teams".into(),
                &CreateTeamRequest {
                    public_key: Some(key.verifying_key().to_bytes().to_vec()),
                },
            ))
            .await?;
        enrolled(ok_cbor(reply)?)
    }

    /// Makes a team on the server without a token (MT-4): this device's account is its first administrator. 403 when
    /// the server's policy does not let it (`not_allowed`, `teams_per_account`, `max_teams`).
    pub async fn create_team(&self) -> Result<Enrolled, ClientError> {
        let reply = self
            .authed(cbor_call(
                Method::Post,
                "/v2/teams".into(),
                &CreateTeamRequest::default(),
            ))
            .await?;
        enrolled(ok_cbor(reply)?)
    }

    pub fn new(transport: Arc<dyn Transport>, device: [u8; 16], key: SigningKey) -> Self {
        Self {
            transport,
            device,
            key,
            session: Mutex::new(None),
            cooldown: std::sync::Mutex::default(),
            live: std::sync::Mutex::new(std::sync::Weak::new()),
        }
    }

    /// The view of one of the device's teams on this session.
    pub fn team(self: &Arc<Self>, team: [u8; 16]) -> ServerClient {
        ServerClient::new(self.clone(), team)
    }

    /// The account of the device, its devices, and its teams with its role in each (`GET /v2/me`).
    pub async fn me(&self) -> Result<Me, ClientError> {
        let reply = self
            .authed(Call {
                method: Method::Get,
                path: "/v2/me".into(),
                content_type: None,
                body: Vec::new(),
                token: None,
            })
            .await?;
        ok_cbor(reply)
    }

    // === The devices of the account (MT-8, `account.rs`): the side of the device already in it ===

    /// Opens a slot of the relay for the account, with the PAKE's first message.
    pub async fn account_pair_open(&self, message: &[u8]) -> Result<PairOpened, ClientError> {
        let reply = self
            .authed(cbor_call(
                Method::Post,
                "/v2/accounts/devices/pair".into(),
                &PairOpen {
                    message: message.to_vec(),
                },
            ))
            .await?;
        ok_cbor(reply)
    }

    /// The new device's try on the account's slot, once it is there.
    pub async fn account_pair_tried(&self, slot: &str) -> Result<Option<PairTry>, ClientError> {
        let reply = self
            .authed(Call {
                method: Method::Get,
                path: format!("/v2/accounts/devices/pair/{}/try", slot_path(slot)?),
                content_type: None,
                body: Vec::new(),
                token: None,
            })
            .await?;
        if reply.status == 204 {
            return Ok(None);
        }
        ok_cbor(reply).map(Some)
    }

    /// `POST /v2/teams/{t}/requests` (MT-6): this device asks to enter a team it is not in.
    pub async fn ask(
        &self,
        team: &[u8; 16],
        request: &RequestPost,
    ) -> Result<RequestKept, ClientError> {
        let reply = self
            .authed(cbor_call(
                Method::Post,
                format!("/v2/teams/{}/requests", hex::encode(team)),
                request,
            ))
            .await?;
        ok_cbor(reply)
    }

    /// « Annuler la demande »: true when it waited still.
    pub async fn cancel_request(
        &self,
        team: &[u8; 16],
        request: &[u8; 16],
    ) -> Result<bool, ClientError> {
        let reply = self
            .authed(Call {
                method: Method::Delete,
                path: format!(
                    "/v2/teams/{}/requests/{}",
                    hex::encode(team),
                    hex::encode(request)
                ),
                content_type: None,
                body: Vec::new(),
                token: None,
            })
            .await?;
        match reply.status {
            204 => Ok(true),
            404 => Ok(false),
            _ => Err(refusal(&reply)),
        }
    }

    /// The sealed answer, and the grant: the SHA-256 of the token it holds, and the teams the new device enters.
    pub async fn account_pair_answer(
        &self,
        slot: &str,
        sealed: Vec<u8>,
        token_hash: [u8; 32],
        teams: &[[u8; 16]],
    ) -> Result<(), ClientError> {
        let reply = self
            .authed(cbor_call(
                Method::Post,
                format!("/v2/accounts/devices/pair/{}/answer", slot_path(slot)?),
                &AccountPairAnswer {
                    sealed,
                    token_hash: token_hash.to_vec(),
                    teams: teams
                        .iter()
                        .map(|t| serde_bytes::ByteBuf::from(t.to_vec()))
                        .collect(),
                    admits: true,
                },
            ))
            .await?;
        match reply.status {
            204 => Ok(()),
            _ => Err(refusal(&reply)),
        }
    }

    pub async fn account_pair_close(&self, slot: &str) -> Result<(), ClientError> {
        let reply = self
            .authed(Call {
                method: Method::Delete,
                path: format!("/v2/accounts/devices/pair/{}", slot_path(slot)?),
                content_type: None,
                body: Vec::new(),
                token: None,
            })
            .await?;
        match reply.status {
            204 | 404 => Ok(()),
            _ => Err(refusal(&reply)),
        }
    }

    /// The words of the device that entered with the token of this hash were the same (ESC-909): admitted on the server.
    /// False when none waits by it (its time is over, or it was given up).
    pub async fn account_entry_admit(&self, grant: &[u8; 32]) -> Result<bool, ClientError> {
        let reply = self.entry(grant, "admit").await?;
        match reply.status {
            204 => Ok(true),
            404 => match refusal(&reply) {
                ClientError::Refused { .. } => Ok(false),
                e => Err(e),
            },
            _ => Err(refusal(&reply)),
        }
    }

    /// Gives up the device of this token (ESC-909): it enters nothing any more, and is taken out of the account when it
    /// had entered; its id then.
    pub async fn account_entry_revoke(
        &self,
        grant: &[u8; 32],
    ) -> Result<Option<[u8; 16]>, ClientError> {
        let ended: wire::AccountEntryEnded = ok_cbor(self.entry(grant, "revoke").await?)?;
        ended
            .device
            .map(|d| {
                d.as_slice()
                    .try_into()
                    .map_err(|_| ClientError::Decode("an id of 16 bytes".into()))
            })
            .transpose()
    }

    async fn entry(&self, grant: &[u8; 32], what: &str) -> Result<Reply, ClientError> {
        self.authed(Call {
            method: Method::Post,
            path: format!("/v2/accounts/devices/entries/{}/{what}", hex::encode(grant)),
            content_type: None,
            body: Vec::new(),
            token: None,
        })
        .await
    }

    /// Takes another device of the account out of it: out of each of its teams, revoked, its sessions closed. False
    /// when the server knows no such device of the account (revoked already).
    pub async fn account_revoke(&self, device: &[u8; 16]) -> Result<bool, ClientError> {
        let reply = self
            .authed(Call {
                method: Method::Post,
                path: format!("/v2/accounts/devices/{}/revoke", hex::encode(device)),
                content_type: None,
                body: Vec::new(),
                token: None,
            })
            .await?;
        match reply.status {
            204 => Ok(true),
            404 => Ok(false),
            _ => Err(refusal(&reply)),
        }
    }

    /// The new device enters the account with the token of the answer it opened, and its key for the server (no
    /// session yet): its id, its account, and the teams it is in now.
    pub async fn account_enter(
        transport: &dyn Transport,
        token: &str,
        key: &SigningKey,
    ) -> Result<AccountDeviceAdded, ClientError> {
        let reply = transport
            .call(cbor_call(
                Method::Post,
                "/v2/accounts/devices".into(),
                &AccountDeviceRequest {
                    token: token.to_string(),
                    public_key: key.verifying_key().to_bytes().to_vec(),
                },
            ))
            .await?;
        ok_cbor(reply)
    }

    /// How long the server still asks this client to wait, if it does.
    pub fn rate_wait(&self) -> Option<Duration> {
        let c = self.cooldown.lock().unwrap_or_else(|e| e.into_inner());
        c.until
            .and_then(|u| u.checked_duration_since(tokio::time::Instant::now()))
            .filter(|d| !d.is_zero())
    }

    /// A 429: the wait it asks (its `Retry-After`), doubled for each one in a row before it, up to [`RATE_WAIT_MAX`].
    fn strike(&self, retry_after: Option<u64>) -> Duration {
        let mut c = self.cooldown.lock().unwrap_or_else(|e| e.into_inner());
        c.strikes = c.strikes.saturating_add(1);
        let grown = Duration::from_secs(1u64 << (c.strikes - 1).min(6));
        let asked = Duration::from_secs(retry_after.unwrap_or(1).max(1));
        let wait = grown.max(asked).min(RATE_WAIT_MAX);
        c.until = Some(tokio::time::Instant::now() + wait);
        log::debug!(
            "team: the server asks to wait {} s (429 number {} in a row)",
            wait.as_secs(),
            c.strikes
        );
        wait
    }

    /// An answer that is not a 429: the waits start again from the first.
    fn settle(&self) {
        let mut c = self.cooldown.lock().unwrap_or_else(|e| e.into_inner());
        c.strikes = 0;
        c.until = None;
    }

    /// Sends a call, minding the server's 429s: while it asks to wait, a reading in the background fails at once
    /// without a request; a write, or any call of a gesture (`patiently`), waits and sends again, [`RATE_PATIENCE`]
    /// in all. A bound of the server ([`is_bound`]) is said at once, gesture or not, and holds no other call back.
    async fn send(&self, call: Call) -> Result<Reply, ClientError> {
        let patient = is_patient() || call.method != Method::Get;
        let mut waited = Duration::ZERO;
        loop {
            if let Some(wait) = self.rate_wait() {
                if !patient || waited + wait > RATE_PATIENCE {
                    return Err(rate_limited(wait));
                }
                tokio::time::sleep(wait).await;
                waited += wait;
                continue;
            }
            let reply = self.transport.call(call.clone()).await?;
            if reply.status != 429 || is_bound(&reply) {
                self.settle();
                return Ok(reply);
            }
            let wait = self.strike(reply.retry_after);
            if !patient || waited + wait > RATE_PATIENCE {
                return Ok(reply);
            }
        }
    }

    pub fn device(&self) -> [u8; 16] {
        self.device
    }

    /// How it reaches its server.
    pub fn transport(&self) -> &dyn Transport {
        &*self.transport
    }

    /// The protocol this client speaks to its server now (ESC-856): the highest both speak, once the server answered.
    pub fn protocol(&self) -> u32 {
        self.transport.protocol()
    }

    /// Signs a new challenge and takes its session.
    pub async fn sign_in(&self) -> Result<(), ClientError> {
        let token = self.open_session().await?;
        *self.session.lock().await = Some(token);
        Ok(())
    }

    async fn open_session(&self) -> Result<Session, ClientError> {
        let reply = self
            .send(cbor_call(
                Method::Post,
                "/v2/auth/challenge".into(),
                &ChallengeRequest {
                    device: self.device.to_vec(),
                },
            ))
            .await?;
        if reply.status == 401 {
            return Err(ClientError::SignInRefused);
        }
        let c: ChallengeResponse = ok_cbor(reply)?;
        let challenge: [u8; 32] = c
            .challenge
            .as_slice()
            .try_into()
            .map_err(|_| ClientError::Decode("a challenge is 32 bytes".into()))?;
        let signature = self
            .key
            .sign(&signed_message(&self.device, &challenge))
            .to_bytes()
            .to_vec();
        let reply = self
            .send(cbor_call(
                Method::Post,
                "/v2/auth/session".into(),
                &SessionRequest {
                    device: self.device.to_vec(),
                    challenge: challenge.to_vec(),
                    signature,
                },
            ))
            .await?;
        if reply.status == 401 {
            return Err(ClientError::SignInRefused);
        }
        let t: TokenResponse = ok_cbor(reply)?;
        Ok(Session {
            token: t.token,
            until: Instant::now() + Duration::from_secs(t.expires_in),
        })
    }

    /// The session's token, renewed when it ends soon.
    pub async fn token(&self) -> Result<String, ClientError> {
        let mut session = self.session.lock().await;
        if let Some(s) = session.as_ref() {
            if s.until > Instant::now() + RENEW_BEFORE {
                return Ok(s.token.clone());
            }
        }
        let fresh = self.open_session().await?;
        let token = fresh.token.clone();
        *session = Some(fresh);
        Ok(token)
    }

    /// Forgets the session: the next call signs a new challenge.
    pub async fn forget_session(&self) {
        *self.session.lock().await = None;
    }

    /// A call with the session; refused as unauthorised (the server restarted, the session ended early), it signs in
    /// again once and sends it again.
    pub(crate) async fn authed(&self, call: Call) -> Result<Reply, ClientError> {
        for attempt in 0..2 {
            let mut c = call.clone();
            c.token = Some(self.token().await?);
            let reply = self.send(c).await?;
            if reply.status == 401 && attempt == 0 {
                self.forget_session().await;
                continue;
            }
            return Ok(reply);
        }
        unreachable!("two attempts at most")
    }
}

impl ServerClient {
    /// The view of `team` on the device's session of its server.
    pub fn new(server: Arc<ServerSession>, team: [u8; 16]) -> Self {
        Self {
            prefix: format!("/v2/teams/{}", hex::encode(team)),
            server,
            team,
        }
    }

    /// The device's session on the server, shared by its teams there.
    pub fn server(&self) -> &Arc<ServerSession> {
        &self.server
    }

    /// The team this client speaks for.
    pub fn team(&self) -> [u8; 16] {
        self.team
    }

    /// How long the server still asks this device to wait, if it does: for all its teams on that server.
    pub fn rate_wait(&self) -> Option<Duration> {
        self.server.rate_wait()
    }

    pub fn device(&self) -> [u8; 16] {
        self.server.device()
    }

    /// The protocol this client speaks to its server now (ESC-856).
    pub fn protocol(&self) -> u32 {
        self.server.protocol()
    }

    /// Signs a new challenge and takes its session, the device's for the whole server.
    pub async fn sign_in(&self) -> Result<(), ClientError> {
        self.server.sign_in().await
    }

    /// The session's token, renewed when it ends soon.
    pub async fn token(&self) -> Result<String, ClientError> {
        self.server.token().await
    }

    /// Forgets the session: the next call, of any team of the server, signs a new challenge.
    pub async fn forget_session(&self) {
        self.server.forget_session().await
    }

    /// A call of the team: its route under `/v2/teams/{team}`, with the device's session.
    pub(crate) async fn authed(&self, mut call: Call) -> Result<Reply, ClientError> {
        call.path = format!("{}{}", self.prefix, call.path);
        self.server.authed(call).await
    }

    pub async fn devices(&self) -> Result<Vec<DeviceInfo>, ClientError> {
        let reply = self
            .authed(Call {
                method: Method::Get,
                path: "/devices".into(),
                content_type: None,
                body: Vec::new(),
                token: None,
            })
            .await?;
        Ok(ok_cbor::<Devices>(reply)?.devices)
    }

    /// An enrolment token for one more device (an administrator's).
    pub async fn enrollment_token(&self, expires_in: Option<u64>) -> Result<String, ClientError> {
        let reply = self
            .authed(cbor_call(
                Method::Post,
                "/devices/enrollments".into(),
                &EnrollmentRequest {
                    expires_in,
                    ..Default::default()
                },
            ))
            .await?;
        Ok(ok_cbor::<TokenResponse>(reply)?.token)
    }

    /// Registers the token whose SHA-256 is `hash` (an invitation's, made by this device) for `expires_in` seconds
    /// (the server keeps 7 days at most): an administrator's. Gives the time it was kept for.
    pub async fn register_token(
        &self,
        hash: [u8; 32],
        expires_in: u64,
    ) -> Result<u64, ClientError> {
        self.register(hash, expires_in, None).await
    }

    /// The same for the invitation of a member's device (ESC-914): 409 `asker_gone` once it is out of the team.
    pub async fn register_token_of(
        &self,
        device: &[u8; 16],
        hash: [u8; 32],
        expires_in: u64,
    ) -> Result<u64, ClientError> {
        self.register(hash, expires_in, Some(device.to_vec())).await
    }

    async fn register(
        &self,
        hash: [u8; 32],
        expires_in: u64,
        device: Option<Vec<u8>>,
    ) -> Result<u64, ClientError> {
        let reply = self
            .authed(cbor_call(
                Method::Post,
                "/devices/enrollments".into(),
                &EnrollmentRequest {
                    expires_in: Some(expires_in),
                    token_hash: Some(hash.to_vec()),
                    device,
                },
            ))
            .await?;
        Ok(ok_cbor::<Registered>(reply)?.expires_in)
    }

    /// The team's tokens used a second time (an administrator's).
    pub async fn token_alerts(&self) -> Result<Vec<TokenAlertInfo>, ClientError> {
        let reply = self
            .authed(Call {
                method: Method::Get,
                path: "/devices/enrollments/alerts".into(),
                content_type: None,
                body: Vec::new(),
                token: None,
            })
            .await?;
        Ok(ok_cbor::<TokenAlerts>(reply)?.alerts)
    }

    /// The team's enrolment tokens that may still serve (an administrator's).
    pub async fn enrollments(&self) -> Result<Vec<EnrollmentInfo>, ClientError> {
        let reply = self
            .authed(Call {
                method: Method::Get,
                path: "/devices/enrollments".into(),
                content_type: None,
                body: Vec::new(),
                token: None,
            })
            .await?;
        Ok(ok_cbor::<Enrollments>(reply)?.enrollments)
    }

    /// Cancels the enrolment token whose SHA-256 is `hash`, whoever made it (an administrator's). False when none of
    /// the team may still serve under it.
    pub async fn cancel_enrollment(&self, hash: &[u8; 32]) -> Result<bool, ClientError> {
        let reply = self
            .authed(Call {
                method: Method::Delete,
                path: format!("/devices/enrollments/{}", hex::encode(hash)),
                content_type: None,
                body: Vec::new(),
                token: None,
            })
            .await?;
        match reply.status {
            204 => Ok(true),
            _ => match refusal(&reply) {
                ClientError::Refused { status: 404, .. } => Ok(false),
                e => Err(e),
            },
        }
    }

    /// Sets a device's role on the server (an administrator's): the server's roles kept in step with the roster.
    pub async fn set_role(&self, device: &[u8; 16], role: Role) -> Result<(), ClientError> {
        let reply = self
            .authed(cbor_call(
                Method::Post,
                format!("/devices/{}/role", hex::encode(device)),
                &RoleRequest { role },
            ))
            .await?;
        match reply.status {
            204 => Ok(()),
            _ => Err(refusal(&reply)),
        }
    }

    /// Sets or replaces the team code (an administrator's, MT-5): its lookup and its sealed card, never the code.
    /// Whether it replaced one.
    pub async fn put_code(&self, code: &CodePut) -> Result<bool, ClientError> {
        let reply = self
            .authed(cbor_call(Method::Put, "/code".into(), code))
            .await?;
        Ok(ok_cbor::<CodeKept>(reply)?.replaced)
    }

    /// Takes the team code away (« Désactiver »): true when there was one.
    pub async fn remove_code(&self) -> Result<bool, ClientError> {
        let reply = self
            .authed(Call {
                method: Method::Delete,
                path: "/code".into(),
                content_type: None,
                body: Vec::new(),
                token: None,
            })
            .await?;
        match reply.status {
            204 => Ok(true),
            404 => Ok(false),
            _ => Err(refusal(&reply)),
        }
    }

    // === The requests to enter by the code (MT-6), the side of an administrator ===

    pub async fn requests(&self) -> Result<Vec<WaitingRequest>, ClientError> {
        let reply = self
            .authed(Call {
                method: Method::Get,
                path: "/requests".into(),
                content_type: None,
                body: Vec::new(),
                token: None,
            })
            .await?;
        Ok(ok_cbor::<WaitingRequests>(reply)?.requests)
    }

    /// The commit that adds the newcomer, its Welcome and its membership, in one transaction of the server.
    pub async fn accept_request(
        &self,
        request: &[u8; 16],
        accept: &RequestAccept,
    ) -> Result<RequestAccepted, ClientError> {
        let reply = self
            .authed(cbor_call(
                Method::Post,
                format!("/requests/{}/accept", hex::encode(request)),
                accept,
            ))
            .await?;
        ok_cbor(reply)
    }

    pub async fn refuse_request(
        &self,
        request: &[u8; 16],
        refuse: &RequestRefuse,
    ) -> Result<(), ClientError> {
        let reply = self
            .authed(cbor_call(
                Method::Post,
                format!("/requests/{}/refuse", hex::encode(request)),
                refuse,
            ))
            .await?;
        match reply.status {
            204 => Ok(()),
            _ => Err(refusal(&reply)),
        }
    }

    // === The pairing relay (`pairing.rs`), the side of the device in the team ===

    pub async fn pair_open(&self, message: &[u8]) -> Result<PairOpened, ClientError> {
        let reply = self
            .authed(cbor_call(
                Method::Post,
                "/pair".into(),
                &PairOpen {
                    message: message.to_vec(),
                },
            ))
            .await?;
        ok_cbor(reply)
    }

    /// The new device's try, once it is there.
    pub async fn pair_tried(&self, slot: &str) -> Result<Option<PairTry>, ClientError> {
        let reply = self
            .authed(Call {
                method: Method::Get,
                path: format!("/pair/{}/try", slot_path(slot)?),
                content_type: None,
                body: Vec::new(),
                token: None,
            })
            .await?;
        if reply.status == 204 {
            return Ok(None);
        }
        ok_cbor(reply).map(Some)
    }

    pub async fn pair_answer(&self, slot: &str, sealed: Vec<u8>) -> Result<(), ClientError> {
        let reply = self
            .authed(cbor_call(
                Method::Post,
                format!("/pair/{}/answer", slot_path(slot)?),
                &PairAnswer { sealed },
            ))
            .await?;
        match reply.status {
            204 => Ok(()),
            _ => Err(refusal(&reply)),
        }
    }

    pub async fn pair_close(&self, slot: &str) -> Result<(), ClientError> {
        let reply = self
            .authed(Call {
                method: Method::Delete,
                path: format!("/pair/{}", slot_path(slot)?),
                content_type: None,
                body: Vec::new(),
                token: None,
            })
            .await?;
        match reply.status {
            204 | 404 => Ok(()),
            _ => Err(refusal(&reply)),
        }
    }

    /// Revokes a device on the server: its sessions and live connections end. True when it was revoked now, false
    /// when the server no longer knows it as a device to revoke.
    pub async fn revoke(&self, device: &[u8; 16]) -> Result<bool, ClientError> {
        self.revoke_at(format!("/devices/{}/revoke", hex::encode(device)))
            .await
    }

    async fn revoke_at(&self, path: String) -> Result<bool, ClientError> {
        let reply = self
            .authed(Call {
                method: Method::Post,
                path,
                content_type: None,
                body: Vec::new(),
                token: None,
            })
            .await?;
        match reply.status {
            204 => Ok(true),
            404 => Ok(false),
            _ => Err(refusal(&reply)),
        }
    }

    /// Revokes a device on the server for that very entry of it in the team (an administrator's, ESC-917): when it came in
    /// again since, 409 `entered_again` and nothing is done.
    pub async fn revoke_entry(
        &self,
        device: &[u8],
        entry: &DeviceEntry,
    ) -> Result<bool, ClientError> {
        let (device, epoch, since) = (hex::encode(device), entry.epoch, entry.since);
        self.revoke_at(format!(
            "/devices/{device}/revoke?epoch={epoch}&since={since}"
        ))
        .await
    }

    async fn delete(&self, path: &str) -> Result<(), ClientError> {
        let reply = self
            .authed(Call {
                method: Method::Delete,
                path: path.into(),
                content_type: None,
                body: Vec::new(),
                token: None,
            })
            .await?;
        match reply.status {
            204 => Ok(()),
            _ => Err(out_of_team(&reply)),
        }
    }

    /// Erases the team from the server (MT-4), with everything it keeps of it: an administrator's, or the server's
    /// owner's or an operator's.
    pub async fn delete_team(&self) -> Result<(), ClientError> {
        self.delete("").await
    }

    /// Takes every device of this account out of the team (MT-4). 409 `last_admin` when no administrator of another
    /// account would stay.
    pub async fn leave_team(&self) -> Result<(), ClientError> {
        self.delete("/members/me").await
    }

    /// Takes the people of these devices out of the team (ESC-914): every device of their accounts, in this team alone,
    /// their open invitations with them. An administrator's; asked again, the same answer.
    pub async fn remove_members(&self, devices: &[[u8; 16]]) -> Result<MemberRemoved, ClientError> {
        let reply = self
            .authed(cbor_call(
                Method::Post,
                "/members/remove".into(),
                &MemberRemove {
                    devices: devices
                        .iter()
                        .map(|d| serde_bytes::ByteBuf::from(d.to_vec()))
                        .collect(),
                },
            ))
            .await?;
        match reply.status {
            200 => ok_cbor(reply),
            _ => Err(out_of_team(&reply)),
        }
    }

    async fn append(
        &self,
        path: String,
        kind: Kind,
        epoch: Option<u64>,
        payload: &[u8],
    ) -> Result<u64, ClientError> {
        self.append_with(path, kind, epoch, payload, None, None, false)
            .await
    }

    #[allow(clippy::too_many_arguments)]
    async fn append_with(
        &self,
        path: String,
        kind: Kind,
        epoch: Option<u64>,
        payload: &[u8],
        fence: Option<FenceWire>,
        lease: Option<LeaseFenceWire>,
        own: bool,
    ) -> Result<u64, ClientError> {
        let reply = self
            .authed(cbor_call(
                Method::Post,
                path,
                &AppendRequest {
                    kind,
                    epoch,
                    payload: payload.to_vec(),
                    fence,
                    lease,
                    own,
                },
            ))
            .await?;
        Ok(ok_cbor::<Appended>(reply)?.seq)
    }

    /// A write of a ticket's holder in a project's stream (TS-6): refused with `ClientError::Claim` (`stale_token`)
    /// once another device took the ticket over.
    pub async fn append_project_fenced(
        &self,
        project: &[u8; 16],
        payload: &[u8],
        fence: Option<FenceWire>,
    ) -> Result<u64, ClientError> {
        self.append_with(
            format!("/projects/{}/stream", hex::encode(project)),
            Kind::Message,
            None,
            payload,
            fence,
            None,
            false,
        )
        .await
    }

    /// A message in the team's stream (`project` None) or a project's, in the name of a lease's holder (OE-2: an entry of
    /// the team's Overseer): refused with `ClientError::Lease` (`stale_token`) once another machine took the lease over,
    /// or its lease is over.
    pub async fn append_leased(
        &self,
        project: Option<&[u8; 16]>,
        payload: &[u8],
        lease: LeaseFenceWire,
    ) -> Result<u64, ClientError> {
        let path = match project {
            None => "/stream".to_string(),
            Some(p) => format!("/projects/{}/stream", hex::encode(p)),
        };
        self.append_with(path, Kind::Message, None, payload, None, Some(lease), false)
            .await
    }

    /// Takes a lease of the team (OE-2), a machine of the team's: `ClientError::Lease` (`taken`, with who holds it)
    /// when another machine holds it.
    pub async fn take_lease(&self, name: &str) -> Result<LeaseAnswer, ClientError> {
        let reply = self
            .authed(Call {
                method: Method::Post,
                path: format!("/leases/{name}"),
                content_type: None,
                body: Vec::new(),
                token: None,
            })
            .await?;
        ok_cbor(reply)
    }

    async fn lease_token(
        &self,
        name: &str,
        what: &str,
        token: u64,
    ) -> Result<LeaseAnswer, ClientError> {
        let reply = self
            .authed(cbor_call(
                Method::Post,
                format!("/leases/{name}/{what}"),
                &ClaimToken { token },
            ))
            .await?;
        ok_cbor(reply)
    }

    /// Renews a lease of the team, under its token: `lease_lost` once another machine took it.
    pub async fn renew_lease(&self, name: &str, token: u64) -> Result<LeaseAnswer, ClientError> {
        self.lease_token(name, "renew", token).await
    }

    /// Gives a lease of the team back.
    pub async fn release_lease(&self, name: &str, token: u64) -> Result<LeaseAnswer, ClientError> {
        self.lease_token(name, "release", token).await
    }

    /// A lease of the team as it is: who holds it, since when, until when.
    pub async fn lease(&self, name: &str) -> Result<LeaseAnswer, ClientError> {
        let reply = self
            .authed(Call {
                method: Method::Get,
                path: format!("/leases/{name}"),
                content_type: None,
                body: Vec::new(),
                token: None,
            })
            .await?;
        ok_cbor(reply)
    }

    /// Who has access to a project on the server (TS-6).
    pub async fn access(&self, project: &[u8; 16]) -> Result<AccessWire, ClientError> {
        let reply = self
            .authed(Call {
                method: Method::Get,
                path: format!("/projects/{}/access", hex::encode(project)),
                content_type: None,
                body: Vec::new(),
                token: None,
            })
            .await?;
        ok_cbor(reply)
    }

    /// Sets who has access to a project: any device for a project the server does not know yet, an administrator
    /// afterwards.
    pub async fn set_access(
        &self,
        project: &[u8; 16],
        access: &AccessWire,
    ) -> Result<(), ClientError> {
        let reply = self
            .authed(cbor_call(
                Method::Put,
                format!("/projects/{}/access", hex::encode(project)),
                access,
            ))
            .await?;
        if (200..300).contains(&reply.status) {
            Ok(())
        } else {
            Err(refusal(&reply))
        }
    }

    /// Takes a ticket (§4.2), as it was at `expected` when given.
    pub async fn claim(
        &self,
        project: &[u8; 16],
        ticket: &[u8; 16],
        expected: Option<u64>,
    ) -> Result<ClaimAnswer, ClientError> {
        let reply = self
            .authed(cbor_call(
                Method::Post,
                format!(
                    "/projects/{}/claims/{}",
                    hex::encode(project),
                    hex::encode(ticket)
                ),
                &ClaimRequest { expected },
            ))
            .await?;
        ok_cbor(reply)
    }

    async fn claim_token(
        &self,
        project: &[u8; 16],
        ticket: &[u8; 16],
        what: &str,
        token: u64,
    ) -> Result<ClaimAnswer, ClientError> {
        let reply = self
            .authed(cbor_call(
                Method::Post,
                format!(
                    "/projects/{}/claims/{}/{what}",
                    hex::encode(project),
                    hex::encode(ticket)
                ),
                &ClaimToken { token },
            ))
            .await?;
        ok_cbor(reply)
    }

    /// Renews a lease, under its token.
    pub async fn renew_claim(
        &self,
        project: &[u8; 16],
        ticket: &[u8; 16],
        token: u64,
    ) -> Result<ClaimAnswer, ClientError> {
        self.claim_token(project, ticket, "renew", token).await
    }

    /// Gives a ticket back.
    pub async fn release_claim(
        &self,
        project: &[u8; 16],
        ticket: &[u8; 16],
        token: u64,
    ) -> Result<ClaimAnswer, ClientError> {
        self.claim_token(project, ticket, "release", token).await
    }

    /// Hands a ticket to another device of the project (TS-17): it holds it at once, under a new token, until it takes
    /// it or gives it back. `not_in_project` for a device revoked, without access, or this one.
    pub async fn hand_claim(
        &self,
        project: &[u8; 16],
        ticket: &[u8; 16],
        token: u64,
        to: &[u8; 16],
    ) -> Result<ClaimAnswer, ClientError> {
        let reply = self
            .authed(cbor_call(
                Method::Post,
                format!(
                    "/projects/{}/claims/{}/hand",
                    hex::encode(project),
                    hex::encode(ticket)
                ),
                &HandRequest {
                    token,
                    to: to.to_vec(),
                },
            ))
            .await?;
        ok_cbor(reply)
    }

    /// Takes back a ticket this device handed, under the token of the hand, while it was not taken.
    pub async fn withdraw_claim(
        &self,
        project: &[u8; 16],
        ticket: &[u8; 16],
        token: u64,
    ) -> Result<ClaimAnswer, ClientError> {
        self.claim_token(project, ticket, "withdraw", token).await
    }

    /// A project's claims, with the server's time.
    pub async fn claims(&self, project: &[u8; 16]) -> Result<Claims, ClientError> {
        let reply = self
            .authed(Call {
                method: Method::Get,
                path: format!("/projects/{}/claims", hex::encode(project)),
                content_type: None,
                body: Vec::new(),
                token: None,
            })
            .await?;
        ok_cbor(reply)
    }

    /// The next number of a project's tickets (§4.1).
    pub async fn next_key(&self, project: &[u8; 16]) -> Result<u64, ClientError> {
        let reply = self
            .authed(cbor_call(
                Method::Post,
                format!("/projects/{}/keys", hex::encode(project)),
                &(),
            ))
            .await?;
        Ok(ok_cbor::<KeyNumber>(reply)?.n)
    }

    async fn read(&self, path: String) -> Result<Entries, ClientError> {
        let reply = self
            .authed(Call {
                method: Method::Get,
                path,
                content_type: None,
                body: Vec::new(),
                token: None,
            })
            .await?;
        ok_cbor(reply)
    }

    /// A commit for `epoch`, in the team's stream: refused with [`ClientError::EpochTaken`] when another holds it.
    /// `own`: a member's commit, of their own devices only (SR2-02), said in clear (the commit signs the same).
    /// After a void, refused `epoch_reserved` (409) to a member until an administrator's commit.
    pub async fn append_commit(
        &self,
        epoch: u64,
        commit: &[u8],
        own: bool,
    ) -> Result<u64, ClientError> {
        self.append_with(
            "/stream".into(),
            Kind::Commit,
            Some(epoch),
            commit,
            None,
            None,
            own,
        )
        .await
    }

    /// Declares null the commit of `epoch` that won it (SR2-02), in the team's stream (`project` None) or a project's:
    /// `payload` is the signed void (`escouade_team_crypto::Void`). An administrator's; refused `void_refused` (409)
    /// when the last commit of the stream is not of that epoch, or is declared null already.
    pub async fn append_void(
        &self,
        project: Option<&[u8; 16]>,
        epoch: u64,
        payload: &[u8],
    ) -> Result<u64, ClientError> {
        let path = match project {
            None => "/stream".to_string(),
            Some(p) => format!("/projects/{}/stream", hex::encode(p)),
        };
        self.append(path, Kind::Void, Some(epoch), payload).await
    }

    /// A message in the team's stream.
    pub async fn append_message(&self, payload: &[u8]) -> Result<u64, ClientError> {
        self.append("/stream".into(), Kind::Message, None, payload)
            .await
    }

    /// The team's entries after `since`, a page at most (`more` says whether there are more).
    pub async fn read_team(&self, since: u64, limit: Option<u32>) -> Result<Entries, ClientError> {
        let mut path = format!("/stream?since={since}");
        if let Some(l) = limit {
            path.push_str(&format!("&limit={l}"));
        }
        match self.read(path).await {
            // The team's stream is there as long as the team is: 404 says the device is out of it.
            Err(ClientError::Refused { status: 404, .. }) => Err(ClientError::NotInTeam),
            read => read,
        }
    }

    pub async fn append_project(
        &self,
        project: &[u8; 16],
        payload: &[u8],
    ) -> Result<u64, ClientError> {
        self.append(
            format!("/projects/{}/stream", hex::encode(project)),
            Kind::Message,
            None,
            payload,
        )
        .await
    }

    pub async fn read_project(
        &self,
        project: &[u8; 16],
        since: u64,
        limit: Option<u32>,
    ) -> Result<Entries, ClientError> {
        let mut path = format!("/projects/{}/stream?since={since}", hex::encode(project));
        if let Some(l) = limit {
            path.push_str(&format!("&limit={l}"));
        }
        self.read(path).await
    }

    /// A commit of a project's own group (TS-5) for `epoch`: refused with [`ClientError::EpochTaken`] when another
    /// holds it.
    pub async fn append_project_commit(
        &self,
        project: &[u8; 16],
        epoch: u64,
        commit: &[u8],
        own: bool,
    ) -> Result<u64, ClientError> {
        self.append_with(
            format!("/projects/{}/stream", hex::encode(project)),
            Kind::Commit,
            Some(epoch),
            commit,
            None,
            None,
            own,
        )
        .await
    }

    /// Sends a project's snapshot. The server keeps the messages up to `upto` for its retention (SR2-01): it gives
    /// how many it forgot at once, none.
    pub async fn put_snapshot(
        &self,
        project: &[u8; 16],
        upto: u64,
        payload: Vec<u8>,
    ) -> Result<u64, ClientError> {
        let reply = self
            .authed(cbor_call(
                Method::Put,
                format!("/projects/{}/snapshot", hex::encode(project)),
                &SnapshotPut { upto, payload },
            ))
            .await?;
        Ok(ok_cbor::<SnapshotKept>(reply)?.pruned)
    }

    /// A project's last snapshot, or with `before` its last one before that number (SR2-01: the one before a
    /// snapshot found unreadable); None when it has none.
    pub async fn get_snapshot(
        &self,
        project: &[u8; 16],
        before: Option<u64>,
    ) -> Result<Option<SnapshotInfo>, ClientError> {
        let mut path = format!("/projects/{}/snapshot", hex::encode(project));
        if let Some(b) = before {
            path.push_str(&format!("?before={b}"));
        }
        let reply = self
            .authed(Call {
                method: Method::Get,
                path,
                content_type: None,
                body: Vec::new(),
                token: None,
            })
            .await?;
        if reply.status == 404 {
            return Ok(None);
        }
        Ok(Some(ok_cbor(reply)?))
    }

    /// Tells the server this device found the project's snapshot at `upto` unreadable (SR2-01): its messages stay,
    /// and the administrators are told. False when the server has no such snapshot (removed meanwhile).
    pub async fn flag_snapshot(&self, project: &[u8; 16], upto: u64) -> Result<bool, ClientError> {
        let reply = self
            .authed(cbor_call(
                Method::Post,
                format!("/projects/{}/snapshot/unreadable", hex::encode(project)),
                &SnapshotFlag { upto },
            ))
            .await?;
        match reply.status {
            204 => Ok(true),
            404 => Ok(false),
            _ => Err(refusal(&reply)),
        }
    }

    /// Removes the project's snapshot at `upto` (an administrator's, SR2-01). False when the server has none there.
    pub async fn remove_snapshot(
        &self,
        project: &[u8; 16],
        upto: u64,
    ) -> Result<bool, ClientError> {
        let reply = self
            .authed(Call {
                method: Method::Delete,
                path: format!("/projects/{}/snapshot?upto={upto}", hex::encode(project)),
                content_type: None,
                body: Vec::new(),
                token: None,
            })
            .await?;
        match reply.status {
            204 => Ok(true),
            404 => Ok(false),
            _ => Err(refusal(&reply)),
        }
    }

    /// The team's snapshots a device found unreadable (an administrator's, SR2-01).
    pub async fn unreadable_snapshots(&self) -> Result<Vec<UnreadableInfo>, ClientError> {
        let reply = self
            .authed(Call {
                method: Method::Get,
                path: "/snapshots/unreadable".into(),
                content_type: None,
                body: Vec::new(),
                token: None,
            })
            .await?;
        Ok(ok_cbor::<UnreadableSnapshots>(reply)?.snapshots)
    }

    /// The entries the server's operator removed from the team's streams (`drop-entry`, SR2-02), the oldest first. A
    /// server that does not list them (before SR2-02) lists none.
    pub async fn dropped(&self) -> Result<Vec<DroppedInfo>, ClientError> {
        let reply = self
            .authed(Call {
                method: Method::Get,
                path: "/dropped".into(),
                content_type: None,
                body: Vec::new(),
                token: None,
            })
            .await?;
        if reply.status == 404 {
            return Ok(Vec::new());
        }
        Ok(ok_cbor::<DroppedEntries>(reply)?.dropped)
    }

    /// Whether the server's operator removed the entry `seq` of a stream (`project` None: the team's), the very one
    /// this device read (its digest): a hole, said to the administrators, rather than a rollback (SR2-02).
    pub async fn was_dropped(
        &self,
        project: Option<&[u8; 16]>,
        seq: u64,
        digest: &[u8; 32],
    ) -> Result<bool, ClientError> {
        Ok(self.dropped().await?.iter().any(|d| {
            d.seq == seq
                && d.project.as_deref() == project.map(|p| p.as_slice())
                && d.digest == digest.as_slice()
        }))
    }

    /// Writes an encrypted file, once (refused if it exists), attached to `project` (SR2-03): a project, or one of the
    /// team's own streams for a file of the team. The server serves it to the devices that have access to the project.
    pub async fn put_file(
        &self,
        project: &[u8; 16],
        id: &[u8; 16],
        bytes: Vec<u8>,
    ) -> Result<(), ClientError> {
        let reply = self
            .authed(Call {
                method: Method::Put,
                path: file_path(project, id),
                content_type: Some("application/octet-stream"),
                body: bytes,
                token: None,
            })
            .await?;
        if (200..300).contains(&reply.status) {
            Ok(())
        } else {
            Err(refusal(&reply))
        }
    }

    /// An encrypted file of `project`, None when the server has none there.
    pub async fn get_file(
        &self,
        project: &[u8; 16],
        id: &[u8; 16],
    ) -> Result<Option<Vec<u8>>, ClientError> {
        let reply = self
            .authed(Call {
                method: Method::Get,
                path: file_path(project, id),
                content_type: None,
                body: Vec::new(),
                token: None,
            })
            .await?;
        match reply.status {
            200 => Ok(Some(reply.body)),
            404 => Ok(None),
            _ => Err(refusal(&reply)),
        }
    }

    /// Deletes a file of `project`: the server lets its author or an administrator alone.
    pub async fn delete_file(&self, project: &[u8; 16], id: &[u8; 16]) -> Result<(), ClientError> {
        let reply = self
            .authed(Call {
                method: Method::Delete,
                path: file_path(project, id),
                content_type: None,
                body: Vec::new(),
                token: None,
            })
            .await?;
        if (200..300).contains(&reply.status) || reply.status == 404 {
            Ok(())
        } else {
            Err(refusal(&reply))
        }
    }

    pub async fn usage(&self) -> Result<Usage, ClientError> {
        let reply = self
            .authed(Call {
                method: Method::Get,
                path: "/files/usage".into(),
                content_type: None,
                body: Vec::new(),
                token: None,
            })
            .await?;
        ok_cbor(reply)
    }

    /// Subscribes to the team's frames of the device's live connection, which comes back by itself (`LiveFeed`):
    /// one connection per server, shared by the device's teams there.
    pub fn live(&self) -> LiveFeed {
        self.live_with(LiveOptions::default())
    }

    /// The same, the connection coming back with `options` when this feed opens it.
    pub fn live_with(&self, options: LiveOptions) -> LiveFeed {
        LiveHub::subscribe(&self.server, self.team, options)
    }
}

// === The live connection ===

/// What the live feed of a team says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LiveEvent {
    /// Connected, the first time or again: what came while it was away is read from the streams, from their last
    /// numbers (`Team::sync`).
    Connected,
    Team(Entry),
    Project([u8; 16], Entry),
    /// A ticket of a project taken, renewed or given back (TS-6).
    Claim([u8; 16], Claim),
    /// The requests to enter the team changed (an administrator's device), or this device's own was answered (MT-6).
    Request,
    /// The server dropped frames of this team for this device (it fell behind): read the streams again.
    Lagged,
    /// The device is revoked, or taken out of this team (`left`): the feed stops.
    Revoked,
}

#[derive(Clone, Copy, Debug)]
pub struct LiveOptions {
    /// The first wait before coming back, doubled at each failure up to `max_backoff`.
    pub backoff: Duration,
    pub max_backoff: Duration,
}

impl Default for LiveOptions {
    fn default() -> Self {
        Self {
            backoff: Duration::from_millis(500),
            max_backoff: Duration::from_secs(30),
        }
    }
}

/// How many events wait for a team's feed before its next ones are dropped (and it is told `Lagged`).
const FEED_QUEUE: usize = 256;

/// A team's feed, as the connection sorts frames to it.
struct LiveListener {
    team: [u8; 16],
    tx: mpsc::Sender<LiveEvent>,
    /// Events were dropped (its queue was full): it is told `Lagged` before the next one.
    behind: bool,
}

#[derive(Default)]
struct LiveListeners {
    all: Vec<LiveListener>,
    /// The connection is up: a feed that comes now is told `Connected` at once.
    connected: bool,
}

impl LiveListeners {
    /// Gives `event` to the feeds of `team` (None: every feed). A full queue drops it, and that feed is told `Lagged`
    /// next: one slow team never holds back the others.
    fn give(&mut self, team: Option<[u8; 16]>, event: &LiveEvent) {
        self.all.retain(|l| !l.tx.is_closed());
        for l in self
            .all
            .iter_mut()
            .filter(|l| team.is_none_or(|t| t == l.team))
        {
            if l.behind {
                match l.tx.try_send(LiveEvent::Lagged) {
                    Ok(()) => l.behind = false,
                    Err(_) => continue,
                }
            }
            if l.tx.try_send(event.clone()).is_err() {
                l.behind = true;
            }
        }
    }
}

/// The live connection of a device to its server (protocol 2, one for all its teams there): a task that holds it,
/// opens it again after a cut (with a growing wait), renews the session when the server ends it (4001), and stops when
/// the device is revoked (4003). Each frame says its team: it goes to that team's feeds alone, never to another's. The
/// task stops with the last feed.
struct LiveHub {
    listeners: Arc<std::sync::Mutex<LiveListeners>>,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for LiveHub {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl LiveHub {
    /// A feed of `team`, on the device's connection open, else on a new one.
    fn subscribe(server: &Arc<ServerSession>, team: [u8; 16], options: LiveOptions) -> LiveFeed {
        let mut slot = server.live.lock().unwrap_or_else(|e| e.into_inner());
        let hub = match slot.upgrade() {
            Some(h) => h,
            None => {
                let listeners = Arc::new(std::sync::Mutex::new(LiveListeners::default()));
                let task = tokio::spawn(Self::run(server.clone(), listeners.clone(), options));
                let h = Arc::new(LiveHub { listeners, task });
                *slot = Arc::downgrade(&h);
                h
            }
        };
        drop(slot);
        let (tx, rx) = mpsc::channel(FEED_QUEUE);
        {
            let mut l = hub.listeners.lock().unwrap_or_else(|e| e.into_inner());
            if l.connected {
                let _ = tx.try_send(LiveEvent::Connected);
            }
            l.all.push(LiveListener {
                team,
                tx,
                behind: false,
            });
        }
        LiveFeed { rx, _hub: hub }
    }

    fn give(listeners: &std::sync::Mutex<LiveListeners>, team: Option<[u8; 16]>, event: LiveEvent) {
        listeners
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .give(team, &event);
    }

    async fn run(
        server: Arc<ServerSession>,
        listeners: Arc<std::sync::Mutex<LiveListeners>>,
        options: LiveOptions,
    ) {
        let mut wait = options.backoff;
        loop {
            let stop = Self::connection(&server, &listeners).await;
            listeners
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .connected = false;
            match stop {
                Ok(LiveStop::Revoked) | Err(ClientError::SignInRefused) => {
                    Self::give(&listeners, None, LiveEvent::Revoked);
                    return;
                }
                Ok(LiveStop::Connected) => wait = options.backoff,
                Err(e) => log::debug!("team: live connection: {e}"),
            }
            tokio::time::sleep(wait).await;
            wait = (wait * 2).min(options.max_backoff);
        }
    }

    /// One connection, until it closes. `Connected` once it was up (the wait starts again from the first).
    async fn connection(
        server: &Arc<ServerSession>,
        listeners: &std::sync::Mutex<LiveListeners>,
    ) -> Result<LiveStop, ClientError> {
        let token = server.token().await?;
        let mut socket = match server.transport.live("/v2/live", &token).await {
            Ok(s) => s,
            Err(ClientError::Refused { status: 401, .. }) => {
                server.forget_session().await;
                return Err(ClientError::Net("the session was refused".into()));
            }
            Err(e) => return Err(e),
        };
        {
            let mut l = listeners.lock().unwrap_or_else(|e| e.into_inner());
            l.connected = true;
            l.give(None, &LiveEvent::Connected);
        }
        while let Some(message) = socket.next().await {
            let (team, event) = match message {
                Ok(LiveMessage::Binary(bytes)) => match wire::decode::<Frame>(&bytes) {
                    Ok(f) => match sorted(f) {
                        Some(sorted) => sorted,
                        None => continue,
                    },
                    Err(_) => continue,
                },
                Ok(LiveMessage::Closed(Some(4003))) => return Ok(LiveStop::Revoked),
                Ok(LiveMessage::Closed(Some(4001))) => {
                    server.forget_session().await;
                    return Ok(LiveStop::Connected);
                }
                Ok(LiveMessage::Closed(_)) => return Ok(LiveStop::Connected),
                Err(e) => {
                    log::debug!("team: live connection cut: {e}");
                    return Ok(LiveStop::Connected);
                }
            };
            Self::give(listeners, Some(team), event);
        }
        Ok(LiveStop::Connected)
    }
}

/// A frame of the live connection, sorted: its team and what it says to that team's feeds. A frame without its team
/// (a server of before protocol 2), or that says nothing this client knows, goes nowhere.
fn sorted(f: Frame) -> Option<([u8; 16], LiveEvent)> {
    let team: [u8; 16] = f.team.as_deref()?.try_into().ok()?;
    let project = |p: Option<Vec<u8>>| -> Option<[u8; 16]> { p?.as_slice().try_into().ok() };
    let event = match f.stream.as_str() {
        "claim" => LiveEvent::Claim(project(f.project)?, f.claim?),
        "team" => LiveEvent::Team(f.entry?),
        "project" => LiveEvent::Project(project(f.project)?, f.entry?),
        "request" => LiveEvent::Request,
        "lagged" => LiveEvent::Lagged,
        "left" => LiveEvent::Revoked,
        _ => return None,
    };
    Some((team, event))
}

/// The live feed of one team: the frames of that team from the device's connection to its server. Dropped, it stops
/// listening; the connection stops with the last feed of the server.
pub struct LiveFeed {
    rx: mpsc::Receiver<LiveEvent>,
    _hub: Arc<LiveHub>,
}

impl LiveFeed {
    /// The next event; None once the feed stopped.
    pub async fn next(&mut self) -> Option<LiveEvent> {
        match self.rx.recv().await {
            // Revoked is the last word of a feed: the connection may go on for the device's other teams.
            Some(LiveEvent::Revoked) => {
                self.rx.close();
                Some(LiveEvent::Revoked)
            }
            other => other,
        }
    }
}

enum LiveStop {
    Connected,
    Revoked,
}

/// The route of a file attached to `project` (SR2-03).
fn file_path(project: &[u8; 16], id: &[u8; 16]) -> String {
    format!(
        "/projects/{}/files/{}",
        hex::encode(project),
        hex::encode(id)
    )
}

#[cfg(test)]
#[path = "client_rate_tests.rs"]
mod rate_tests;
