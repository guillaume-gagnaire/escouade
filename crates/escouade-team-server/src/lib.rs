//! Escouade's team server (TS-1, `docs/TEAM-SERVER.md` §2.1, §2.3, §2.6, §3.8, §14 and §16).
//!
//! **Blind**: it keeps encrypted bytes and the metadata of §3.8, runs nothing (no agent, command, plugin or harness)
//! and holds no content key. It knows devices (an id, an Ed25519 public key, a team, a role, revoked or not), signs
//! them in by a challenge, numbers and keeps the team's stream (the MLS messages: the first commit of an epoch wins)
//! and each project's stream (TS-5's encrypted operations), keeps encrypted files on the disk or in S3, and
//! broadcasts the new entries by WebSocket. `README.md` says what it sees, how to install it, and what is left.

pub mod api;
pub mod audit;
pub mod auth;
pub mod config;
pub mod db;
pub mod files;
pub mod live;
pub mod metrics;
pub mod pair;
pub mod tls;
pub mod transport;
pub mod util;

#[cfg(any(test, feature = "fuzzing"))]
pub mod fuzzing;

use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::extract::{ConnectInfo, MatchedPath, Request, State};
use axum::http::{header, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Extension, Router};

use crate::config::{Config, Limits};
use crate::db::{Store, TokenKind};
use crate::files::Blobs;
use crate::metrics::Metrics;
use crate::transport::rate::{self, Limiter};
use crate::transport::{body, handshake, listen};
use crate::util::Id;

/// The protocol of the team server this build speaks (ESC-856, `docs/TEAM-SERVER.md` §14): a client and a server go
/// together as soon as their ranges meet, never by their versions of Escouade (`transport::handshake`).
///
/// - **A change that adds** (a route, an optional field or argument, an event of the live connection, a code) leaves it
///   as it is: a client meets a server of before that lacks the route as « not served » (an unknown route is a 404
///   `unknown_route`, a 404 without `Escouade-Protocol` on the servers of before ESC-856) and says it needs a newer
///   server; a field it does not know is ignored, an event too. Its note « additive » goes in the shape
///   (`crates/escouade-team/tests/protocol-shape.txt`).
/// - **A change that breaks** (a route, a field, a code or a message removed, renamed or of another type, a new
///   required field or argument) raises it, and [`MIN_CLIENT_PROTOCOL`] once the server no longer serves the one
///   before.
///
/// The client says the same numbers (`escouade_team::wire::PROTOCOL`, `MIN_SERVER_PROTOCOL`): a test of
/// `crates/escouade-team/tests/protocol.rs` checks they follow, and that the shape follows the number.
pub const PROTOCOL: u32 = 1;

/// The oldest protocol of a client this server still serves.
pub const MIN_CLIENT_PROTOCOL: u32 = 1;

pub struct App {
    pub store: Box<dyn Store>,
    pub blobs: Box<dyn Blobs>,
    pub limits: Limits,
    pub sessions: auth::Sessions,
    pub hub: live::Hub,
    pub pairs: pair::Pairs,
    pub metrics: Metrics,
    pub address_rate: Limiter<IpAddr>,
    pub device_rate: Limiter<Id>,
    /// The pairing relay's steps without a session, by address (SR2-05).
    pub pair_rate: Limiter<IpAddr>,
    pub trust_proxy: bool,
    /// The server's own audit (AU-2): off unless an output is asked.
    pub audit: audit::Audit,
    /// How it is served (EX-0): its own certificate, a certificate given, behind a proxy, or in http on the loopback.
    pub tls: std::sync::RwLock<Tls>,
    /// The protocols it speaks: [`handshake::Protocols::OURS`] but in a test of another server's (ESC-856).
    pub protocols: handshake::Protocols,
}

/// How the server is served (EX-0, `docs/TEAM-MULTI.md` § 4.5), as `/.well-known/escouade` says it.
pub struct Tls {
    /// `own` (its own certificate), `public` (a certificate given, or behind a proxy), None in http on the loopback.
    pub mode: Option<escouade_cert::TlsMode>,
    /// Its own certificate, which `POST /v1/server/certificate/rotate` rotates.
    pub own: Option<Arc<escouade_cert::own::OwnCert>>,
    /// The data folder, where the chain of its rotations is kept.
    pub data: std::path::PathBuf,
}

pub type Shared = Arc<App>;

/// Which device a request is of, once its session is read (`auth::Authed` fills it): what `observe` tells the audit of
/// a refusal that comes after (a device over its rate, a body too large).
#[derive(Default)]
pub struct Who(pub std::sync::Mutex<Option<(Id, Id)>>);

/// The address of a request's client, whole (the audit's, which `--audit-ip` cuts): the peer, or the last hop of
/// `X-Forwarded-For` behind a trusted proxy.
pub fn client_ip(app: &App, parts: &axum::http::request::Parts) -> Option<IpAddr> {
    let peer = parts
        .extensions
        .get::<ConnectInfo<SocketAddr>>()
        .map(|c| c.0);
    let forwarded = parts
        .headers
        .get("x-forwarded-for")
        .and_then(|v| v.to_str().ok());
    listen::client_address(peer, forwarded, app.trust_proxy)
}

/// The client's address, as an extractor for the routes without a session (`enroll`, the signed challenge).
pub struct ClientIp(pub Option<IpAddr>);

impl axum::extract::FromRequestParts<Shared> for ClientIp {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(
        parts: &mut axum::http::request::Parts,
        app: &Shared,
    ) -> Result<Self, Self::Rejection> {
        Ok(ClientIp(client_ip(app, parts)))
    }
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Boxed: a refused claim carries its claim, which makes the error large (clippy's `result_large_err`).
    #[error(transparent)]
    Store(Box<db::StoreError>),
    #[error(transparent)]
    Blobs(#[from] files::BlobError),
    #[error("the audit: {0}")]
    Audit(std::io::Error),
}

impl From<db::StoreError> for Error {
    fn from(e: db::StoreError) -> Self {
        Error::Store(Box::new(e))
    }
}

pub struct Server {
    app: Shared,
}

impl Server {
    /// Opens the base (made if needed) and the file store.
    pub async fn open(config: Config) -> Result<Self, Error> {
        let store = db::open(&config.database).await?;
        let blobs = files::open(&config.files)?;
        let app = Arc::new(App {
            store,
            blobs,
            limits: config.limits,
            sessions: auth::Sessions::default(),
            hub: live::Hub::default(),
            pairs: pair::Pairs::default(),
            metrics: Metrics::default(),
            address_rate: Limiter::new(config.rates.per_address),
            device_rate: Limiter::new(config.rates.per_device),
            pair_rate: Limiter::new(config.rates.pairing),
            trust_proxy: config.trust_proxy,
            audit: audit::Audit::start(&config.audit, &config.data).map_err(Error::Audit)?,
            tls: std::sync::RwLock::new(Tls {
                mode: None,
                own: None,
                data: config.data.clone(),
            }),
            protocols: config.protocols,
        });
        Ok(Server { app })
    }

    pub fn app(&self) -> &Shared {
        &self.app
    }

    /// How it is served (EX-0): what `/.well-known/escouade` says, and the certificate a rotation renews.
    pub fn set_tls(
        &self,
        mode: Option<escouade_cert::TlsMode>,
        own: Option<Arc<escouade_cert::own::OwnCert>>,
    ) {
        let mut tls = self.app.tls.write().unwrap_or_else(|e| e.into_inner());
        tls.mode = mode;
        tls.own = own;
    }

    /// A one-use token that creates a team and its first device (`init`). Only its SHA-256 is kept. It lasts
    /// `db::TEAM_TOKEN_TTL` (24 hours, SR2-11): one shown in a terminal and never served creates nothing afterwards.
    pub async fn new_team_token(&self) -> Result<String, Error> {
        let token = util::new_token();
        let now = util::now();
        self.app
            .store
            .add_token(
                util::token_hash(&token),
                TokenKind::Team,
                None,
                Some(now + db::TEAM_TOKEN_TTL),
                now,
            )
            .await?;
        Ok(token)
    }

    /// A one-use token that adds a device to `team` as an administrator of the server
    /// (`escouade-team-server recovery-token`): for the holder of the team's recovery key, the day every administrator
    /// lost their devices (TS-3, `docs/TEAM-SERVER.md` §3.5). It gives no key: the words of the recovery key do. It
    /// lasts `enrollment_ttl_max`.
    pub async fn new_recovery_token(&self, team: Id) -> Result<String, Error> {
        let token = util::new_token();
        let now = util::now();
        self.app
            .store
            .add_token(
                util::token_hash(&token),
                TokenKind::Recovery,
                Some(team),
                Some(now + self.app.limits.enrollment_ttl_max.as_secs() as i64),
                now,
            )
            .await?;
        Ok(token)
    }

    /// The exposed routes.
    pub fn router(&self) -> Router {
        let limits = &self.app.limits;
        let entry_max = body::Max(limits.max_entry + (4 << 10));
        let v1 = Router::new()
            .route("/v1/enroll", post(api::enroll))
            .route("/v1/auth/challenge", post(api::challenge))
            .route("/v1/auth/session", post(api::session))
            .route("/v1/devices", get(api::devices))
            .route("/v1/devices/enrollments", post(api::create_enrollment))
            .route("/v1/devices/enrollments/alerts", get(api::token_alerts))
            .route("/v1/devices/{device}/revoke", post(api::revoke))
            .route("/v1/devices/{device}/role", post(api::set_role))
            .route("/v1/pair", post(api::pair_open))
            // The new device's steps without a session have their own rate by address (SR2-05); `DELETE` and
            // reading the try are the device in the team's, signed in.
            .route(
                "/v1/pair/{slot}",
                get(api::pair_message)
                    .route_layer(middleware::from_fn_with_state(
                        self.app.clone(),
                        limit_pairing,
                    ))
                    .delete(api::pair_close),
            )
            .route(
                "/v1/pair/{slot}/try",
                post(api::pair_try)
                    .route_layer(middleware::from_fn_with_state(
                        self.app.clone(),
                        limit_pairing,
                    ))
                    .get(api::pair_tried),
            )
            .route("/v1/pair/{slot}/answer", post(api::pair_answer))
            .route("/v1/pair/{slot}/take", post(api::pair_take))
            .route(
                "/v1/team/stream",
                get(api::read_team)
                    .post(api::append_team)
                    .layer(Extension(entry_max)),
            )
            .route(
                "/v1/projects/{project}/stream",
                get(api::read_project)
                    .post(api::append_project)
                    .layer(Extension(entry_max)),
            )
            .route(
                "/v1/projects/{project}/access",
                get(api::get_access).put(api::put_access),
            )
            .route(
                "/v1/team/leases/{name}",
                get(api::read_lease).post(api::take_lease),
            )
            .route("/v1/team/leases/{name}/renew", post(api::renew_lease))
            .route("/v1/team/leases/{name}/release", post(api::release_lease))
            .route("/v1/projects/{project}/claims", get(api::list_claims))
            .route(
                "/v1/projects/{project}/claims/{ticket}",
                post(api::take_claim),
            )
            .route(
                "/v1/projects/{project}/claims/{ticket}/renew",
                post(api::renew_claim),
            )
            .route(
                "/v1/projects/{project}/claims/{ticket}/release",
                post(api::release_claim),
            )
            .route(
                "/v1/projects/{project}/claims/{ticket}/hand",
                post(api::hand_claim),
            )
            .route(
                "/v1/projects/{project}/claims/{ticket}/withdraw",
                post(api::withdraw_claim),
            )
            .route("/v1/projects/{project}/keys", post(api::next_key))
            .route(
                "/v1/projects/{project}/snapshot",
                get(api::get_snapshot)
                    .put(api::put_snapshot)
                    .delete(api::remove_snapshot)
                    .layer(Extension(body::Max(limits.max_file + (4 << 10)))),
            )
            .route(
                "/v1/projects/{project}/snapshot/unreadable",
                post(api::flag_snapshot),
            )
            .route("/v1/snapshots/unreadable", get(api::unreadable_snapshots))
            .route("/v1/dropped", get(api::dropped))
            .route(
                "/v1/projects/{project}/files/{file}",
                get(api::get_project_file)
                    .put(api::put_project_file)
                    .delete(api::delete_project_file),
            )
            .route("/v1/files/usage", get(api::usage))
            .route(
                "/v1/files/{file}",
                get(api::get_file)
                    .put(api::put_file)
                    .delete(api::delete_file),
            )
            .route("/v1/live", get(live::upgrade))
            .route(
                "/v1/server/certificate/rotate",
                post(api::rotate_certificate),
            )
            .layer(middleware::from_fn_with_state(
                self.app.protocols,
                handshake::layer,
            ));
        Router::new()
            .route("/healthz", get(api::healthz))
            .route(escouade_cert::wellknown::PATH, get(api::well_known))
            .route("/join/{id}", get(api::join_page))
            .merge(v1)
            .fallback(unknown_route)
            .layer(middleware::from_fn_with_state(
                self.app.clone(),
                limit_address,
            ))
            .layer(middleware::from_fn_with_state(self.app.clone(), observe))
            .layer(axum::extract::DefaultBodyLimit::disable())
            .layer(Extension(body::Deadline {
                base: limits.body_timeout,
                min_rate: limits.body_min_rate,
            }))
            .with_state(self.app.clone())
    }

    /// The metrics, for their own address.
    pub fn metrics_router(&self) -> Router {
        Router::new()
            .route("/metrics", get(render_metrics))
            .with_state(self.app.clone())
    }

    /// Forgets the expired challenges and sessions, the full buckets, the teams nobody listens to, the pairing codes and
    /// the used tokens whose time is over, every 30 s.
    pub fn spawn_sweeper(&self) -> tokio::task::JoinHandle<()> {
        let app = self.app.clone();
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(Duration::from_secs(30));
            loop {
                tick.tick().await;
                app.sessions.sweep();
                app.address_rate.sweep();
                app.device_rate.sweep();
                app.pair_rate.sweep();
                app.hub.sweep();
                app.audit.sweep();
                app.pairs.sweep();
                if let Err(e) = app.store.sweep_tokens(util::now()).await {
                    tracing::warn!("tokens: {e}");
                }
                let cut = util::now() - app.limits.snapshot_retention.as_secs() as i64;
                if let Err(e) = app.store.prune_snapshots(cut).await {
                    tracing::warn!("snapshots: {e}");
                }
            }
        })
    }

    /// Serves until `shutdown`.
    pub async fn serve(
        &self,
        listener: tokio::net::TcpListener,
        tls: Option<Arc<rustls::ServerConfig>>,
        shutdown: impl std::future::Future<Output = ()> + Send,
    ) -> std::io::Result<()> {
        let limits = &self.app.limits;
        let app = self.app.clone();
        let bounds = listen::Bounds {
            idle: limits.idle_timeout,
            max_connections: limits.max_connections,
            // Behind a proxy, every connection comes from its address.
            per_address: (!self.app.trust_proxy).then_some(limits.max_connections_per_address),
            on_refused: Some(Arc::new(move || {
                Metrics::inc(&app.metrics.connections_refused)
            })),
        };
        listen::serve(listener, self.router(), tls, bounds, shutdown).await
    }
}

async fn render_metrics(State(app): State<Shared>) -> Response {
    let counts = app.store.counts().await.ok();
    (
        [(header::CONTENT_TYPE, "text/plain; version=0.0.4")],
        app.metrics.render(counts),
    )
        .into_response()
}

/// The key of a request's client for a rate: its address (an IPv6 one by its /64).
fn client_key(app: &App, req: &Request) -> Option<IpAddr> {
    let peer = req
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|c| c.0);
    let forwarded = req
        .headers()
        .get("x-forwarded-for")
        .and_then(|v| v.to_str().ok());
    listen::client_address(peer, forwarded, app.trust_proxy).map(rate::address_key)
}

async fn limit_by(app: &App, limiter: &Limiter<IpAddr>, req: Request, next: Next) -> Response {
    if let Some(key) = client_key(app, &req) {
        if let Err(wait) = limiter.take(&key) {
            Metrics::inc(&app.metrics.rate_limited);
            return rate::refused(wait).into_response();
        }
    }
    next.run(req).await
}

/// The rate by address, before anything else.
async fn limit_address(State(app): State<Shared>, req: Request, next: Next) -> Response {
    limit_by(&app, &app.address_rate, req, next).await
}

/// The rate of the pairing relay's steps without a session, by address (SR2-05).
async fn limit_pairing(State(app): State<Shared>, req: Request, next: Next) -> Response {
    limit_by(&app, &app.pair_rate, req, next).await
}

/// Counts and logs each request by its route's template: never a path with an id, an address or a token.
/// A route the server does not have. Under `/v1`, a route of a newer server, perhaps (ESC-856): 404 `unknown_route`,
/// with the server's protocols, which a client tells from a 404 of a route that has nothing at that address (a file
/// gone) and says as « not served » (`escouade_team::ClientError::NotServed`). The servers of before ESC-856 answer
/// `not_found` without `Escouade-Protocol` there: the client reads that too.
async fn unknown_route(State(app): State<Shared>, uri: axum::http::Uri) -> Response {
    if !uri.path().starts_with("/v1/") {
        return transport::Problem::not_found().into_response();
    }
    let mut response = transport::Problem::new(
        StatusCode::NOT_FOUND,
        "unknown_route",
        "this team server does not serve this route: it is older than this Escouade",
    )
    .into_response();
    handshake::say(app.protocols, &mut response);
    response
}

async fn observe(State(app): State<Shared>, req: Request, next: Next) -> Response {
    let started = Instant::now();
    let method = req.method().as_str().to_string();
    let route = req
        .extensions()
        .get::<MatchedPath>()
        .map_or("unmatched", |m| m.as_str())
        .to_string();
    let who = Arc::new(Who::default());
    let (req, audited) = if app.audit.is_on() {
        let (mut parts, body) = req.into_parts();
        parts.extensions.insert(who.clone());
        let ip = client_ip(&app, &parts);
        let version = parts
            .headers
            .get(handshake::HEADER)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned);
        (Request::from_parts(parts, body), Some((ip, version)))
    } else {
        (req, None)
    };
    let response = next.run(req).await;
    let status = response.status();
    if let Some((ip, version)) = audited {
        let refusal = match status {
            StatusCode::TOO_MANY_REQUESTS => Some(audit::Refusal::RateLimited),
            StatusCode::UPGRADE_REQUIRED => Some(audit::Refusal::TooOld),
            StatusCode::BAD_REQUEST => match response.extensions().get::<handshake::Refused>() {
                Some(handshake::Refused::ServerTooOld(oldest)) => {
                    Some(audit::Refusal::ServerTooOld(*oldest))
                }
                _ => None,
            },
            StatusCode::PAYLOAD_TOO_LARGE => Some(audit::Refusal::TooLarge(
                response
                    .extensions()
                    .get::<transport::TooLarge>()
                    .map_or(0, |t| t.0),
            )),
            _ => None,
        };
        if let Some(refusal) = refusal {
            let who = *who.0.lock().unwrap_or_else(|e| e.into_inner());
            app.audit.refused(refusal, who, ip, version.as_deref());
        }
    }
    app.metrics.request(&method, &route, status.as_u16());
    let ms = started.elapsed().as_millis() as u64;
    if status == StatusCode::INTERNAL_SERVER_ERROR {
        tracing::warn!(method, route, status = status.as_u16(), ms, "request");
    } else {
        tracing::info!(method, route, status = status.as_u16(), ms, "request");
    }
    response
}
