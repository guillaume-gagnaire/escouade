//! Escouade's team server (TS-1, `docs/TEAM-SERVER.md` §2.1, §2.3, §2.6, §3.8, §14 and §16).
//!
//! **Blind**: it keeps encrypted bytes and the metadata of §3.8, runs nothing (no agent, command, plugin or harness)
//! and holds no content key. It holds **many teams** (protocol 2, `docs/TEAM-MULTI.md` §3): accounts, their devices (an
//! id, an Ed25519 public key, revoked or not), teams, and the memberships of the devices in the teams (a role each). It
//! signs the devices in by a challenge, one session per device for the whole server, checks at each route of a team
//! that the device is a member of it (404 otherwise), numbers and keeps the team's stream (the MLS messages: the first commit of an epoch wins)
//! and each project's stream (TS-5's encrypted operations), keeps encrypted files on the disk or in S3, and
//! broadcasts the new entries by WebSocket. `README.md` says what it sees, how to install it, and what is left.

pub mod api;
pub mod audit;
pub mod auth;
pub mod backup;
pub mod claim;
pub mod config;
pub mod db;
pub mod files;
pub mod live;
pub mod metrics;
pub mod operate;
pub mod pair;
pub mod requests;
pub mod server;
pub mod tls;
pub mod transport;
pub mod update;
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
use axum::routing::{delete, get, post, put};
use axum::{Extension, Router};

use crate::config::{Config, Limits};
use crate::db::{Store, TokenKind};
use crate::files::Blobs;
use crate::metrics::Metrics;
use crate::transport::rate::{self, Limiter, Window};
use crate::transport::{body, budget, handshake, listen};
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
pub const PROTOCOL: u32 = 2;

/// The oldest protocol of a client this server still serves. Protocol 2 (ESC-859, `docs/TEAM-MULTI.md` §10.1) broke
/// protocol 1 on purpose: the team in the path of each route, the device of an account; a client of protocol 1 is told
/// to update (426 `client_too_old`), on `/v1` too.
pub const MIN_CLIENT_PROTOCOL: u32 = 2;

pub struct App {
    pub store: Box<dyn Store>,
    pub blobs: Box<dyn Blobs>,
    pub limits: Limits,
    pub sessions: auth::Sessions,
    /// The bytes held in memory for the clients, a share for each team (`transport/budget.rs`).
    pub budget: Arc<budget::Budget>,
    pub hub: live::Hub,
    pub pairs: pair::Pairs,
    pub metrics: Metrics,
    pub address_rate: Limiter<IpAddr>,
    pub device_rate: Limiter<Id>,
    /// The pairing relay's steps without a session, by address (SR2-05).
    pub pair_rate: Limiter<IpAddr>,
    /// The accounts made without a token and the requests to enter, by address; the teams made, by account (MT-9, §9).
    pub account_rate: Window<IpAddr>,
    pub request_rate: Window<IpAddr>,
    pub team_rate: Window<Id>,
    pub trust_proxy: bool,
    /// The server's own audit (AU-2): off unless an output is asked.
    pub audit: audit::Audit,
    /// How it is served (EX-0): its own certificate, a certificate given, behind a proxy, or in http on the loopback.
    pub tls: std::sync::RwLock<Tls>,
    /// The protocols it speaks: [`handshake::Protocols::OURS`] but in a test of another server's (ESC-856).
    pub protocols: handshake::Protocols,
    /// How a new server is taken without a console (MT-2): open until it has its owner.
    pub claim: claim::Claim,
    /// The server's own policy, quotas and teams suspended (MT-2), kept in memory and read again at each change.
    pub server: server::ServerState,
    /// What « Gérer le serveur » shows of the configuration in force (MT-10): no secret.
    pub in_force: operate::InForce,
    /// The backup and the restoration under way (MT-10).
    pub transfers: backup::Transfers,
    /// Its signed update (MT-10).
    pub update: update::Update,
}

/// How the server is served (EX-0, `docs/TEAM-MULTI.md` § 4.5), as `/.well-known/escouade` says it.
pub struct Tls {
    /// `own` (its own certificate), `public` (a certificate given, or behind a proxy), None in http on the loopback.
    pub mode: Option<escouade_cert::TlsMode>,
    /// Its own certificate, which `OwnCert::rotate` renews (`POST /v2/server/certificate/rotate`, for the server's owner
    /// and its operators alone, MT-2).
    pub own: Option<Arc<escouade_cert::own::OwnCert>>,
    /// The data folder, where the chain of its rotations is kept.
    pub data: std::path::PathBuf,
}

pub type Shared = Arc<App>;

/// The empty accounts are looked for once in so many rounds of the sweeper (30 s each): every hour.
const ACCOUNTS_EVERY: u64 = 120;

/// Which device a request is of, once its session is read (`auth::Signed` fills it, `auth::Authed` adds the team once
/// the membership is checked): what `observe` tells the audit of a refusal that comes after (a device over its rate, a
/// body too large).
#[derive(Default)]
pub struct Who(pub std::sync::Mutex<Option<(Option<Id>, Id)>>);

/// The address of a request's client, whole (the audit's, which `--audit-ip` cuts): the peer, or the last hop of
/// `X-Forwarded-For` behind a trusted proxy.
pub fn client_ip(app: &App, parts: &axum::http::request::Parts) -> Option<IpAddr> {
    address_of(app, &parts.extensions, &parts.headers)
}

/// The last hop is the proxy's word: the last header too, when a client sent one of its own before it.
fn address_of(
    app: &App,
    extensions: &axum::http::Extensions,
    headers: &axum::http::HeaderMap,
) -> Option<IpAddr> {
    let peer = extensions.get::<ConnectInfo<SocketAddr>>().map(|c| c.0);
    let forwarded = headers
        .get_all("x-forwarded-for")
        .iter()
        .next_back()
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
    #[error("the base holds no such team")]
    NoTeam,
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
        // The server's id, as its claim signs it: its own certificate's once `set_tls` knows it, else drawn once.
        let id = escouade_cert::claim::server_id(&config.data, None).map_err(Error::Audit)?;
        let (owned, taken_by) = store.server_claim().await?;
        let claim = claim::Claim::new(&config.claim, id, owned, taken_by);
        let team_quota = config.limits.team_quota;
        let in_force = operate::InForce::of(&config);
        let budget = Arc::new(budget::Budget::new(
            budget::Sizes::of(
                config.limits.memory_budget,
                config.limits.max_file,
                config.limits.page_room(),
            ),
            config.limits.memory_wait,
        ));
        let transfers = backup::Transfers::open(&config.data).map_err(Error::Audit)?;
        let app = Arc::new(App {
            in_force,
            transfers,
            update: update::Update::new(config.update.clone(), &config.data),
            store,
            blobs,
            sessions: auth::Sessions::default(),
            hub: live::Hub::new(
                budget.clone(),
                config.limits.live_ring,
                config.limits.live_frame,
            ),
            budget,
            pairs: pair::Pairs::default(),
            metrics: Metrics::default(),
            address_rate: Limiter::new(config.rates.per_address),
            device_rate: Limiter::new(config.rates.per_device),
            pair_rate: Limiter::new(config.rates.pairing),
            account_rate: Window::new(config.rates.accounts),
            request_rate: Window::new(config.rates.requests),
            team_rate: Window::new(config.rates.teams),
            trust_proxy: config.trust_proxy,
            audit: audit::Audit::start(&config.audit, &config.data).map_err(Error::Audit)?,
            tls: std::sync::RwLock::new(Tls {
                mode: None,
                own: None,
                data: config.data.clone(),
            }),
            protocols: config.protocols,
            claim,
            server: server::ServerState::new(team_quota),
            limits: config.limits,
        });
        app.server.reload(&app).await;
        Ok(Server { app })
    }

    /// The line the log shows at each start while the server waits for its owner (MT-2): its claim code with the short
    /// fingerprint of its own certificate (P5), or the owner's key it waits for. None once it is taken.
    pub fn claim_line(&self) -> Option<String> {
        let own = self
            .app
            .tls
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .own
            .clone();
        self.app
            .claim
            .log_line(own.as_ref().map(|o| o.fingerprint()).as_ref())
    }

    /// The line the log shows at each start while the server waits for its setup key (ESC-977): never the key.
    pub fn setup_line(&self) -> Option<&'static str> {
        self.app
            .claim
            .has_setup()
            .then_some(escouade_cert::setup::WAITS_LINE)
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
        if let Some(own) = &own {
            self.app.claim.set_server(own.id());
        }
        let mut tls = self.app.tls.write().unwrap_or_else(|e| e.into_inner());
        tls.mode = mode;
        tls.own = own;
    }

    /// A one-use token that adds a device to `team` as an administrator of the server
    /// (`escouade-team-server recovery-token`): for the holder of the team's recovery key, the day every administrator
    /// lost their devices (TS-3, `docs/TEAM-SERVER.md` §3.5). It gives no key: the words of the recovery key do. It
    /// lasts `enrollment_ttl_max`.
    pub async fn new_recovery_token(&self, team: Id) -> Result<String, Error> {
        if !self.app.store.team_exists(team).await? {
            return Err(Error::NoTeam);
        }
        let token = util::new_token();
        let now = util::now();
        self.app
            .store
            .add_token(
                util::token_hash(&token),
                TokenKind::Recovery,
                Some(team),
                None,
                Some(now + self.app.limits.enrollment_ttl_max.as_secs() as i64),
                now,
            )
            .await?;
        Ok(token)
    }

    /// **For the tests alone** (feature `test-support`, ESC-862): a team made in the base, its founder an account whose
    /// key no one holds, and a recovery token that enrols its first administrator. Neither a route nor a command of the
    /// published server gives it: teams are made from Escouade (`POST /v2/teams`, MT-4). The tests of the client and of the app use
    /// it, and the end-to-end tests by the hidden command `test-team` of a binary built with the feature.
    #[cfg(feature = "test-support")]
    pub async fn new_team_token(&self) -> Result<String, Error> {
        let now = util::now();
        let founder = self.app.store.create_account(util::random(), now).await?;
        let team: Id = util::random();
        self.app.store.create_team(team, founder.id, now).await?;
        self.new_recovery_token(team).await
    }

    /// The exposed routes (protocol 2, `docs/TEAM-MULTI.md` §10.1).
    ///
    /// - **Outside a team**: the enrolment by a token, the two steps of the signed challenge, `/v2/me` and the live
    ///   connection (one per device, its frames carrying their team), and the new device's steps of the pairing relay.
    /// - **An account's** (MT-8), under `/v2/accounts/devices`: a device adds another to its account by the relay, and
    ///   takes one out of it; the new device enters by the token of its answer.
    /// - **A team's**, under `/v2/teams/{team}/`: every route of protocol 1, each checking that the device of the session
    ///   is a member of `{team}` (`auth::Authed`), 404 otherwise.
    /// - **The server's** (MT-2): the claim of a new server (`/v2/claim/challenge`, `/v2/claim`, without a session) and
    ///   its management (`/v2/server/…`, its owner and its operators alone, 403 to any other account), the backup and
    ///   the restoration its owner's alone (MT-10).
    /// - **What is asked of who runs the server** (MT-10): a recovery (`/v2/recovery`, without a session), a blocking
    ///   entry (`/v2/teams/{team}/blocked`), and the certificate an administrator vouches for
    ///   (`/v2/passages/{team}`, without a session).
    /// - **The team code** (MT-5): set, replaced and taken away by an administrator (`/v2/teams/{team}/code`), its card
    ///   read by its lookup (`/v2/codes/{lookup}`, with or without a session).
    /// - **The requests to enter** (MT-6): an account made by the holder of a code in force (`POST /v2/accounts`), its
    ///   request (`POST /v2/teams/{team}/requests`, from a device that is not in the team; taken back by
    ///   `DELETE …/{request}`), which the team's administrators read and answer.
    /// - **A team made, erased, left** (MT-4): `POST /v2/teams` (an account the policy lets, under the ceilings),
    ///   `DELETE /v2/teams/{team}` (its administrator, the server's owner or an operator),
    ///   `DELETE /v2/teams/{team}/members/me` (every device of the account).
    /// - Each one is a `.route` of this function: `tests/isolation.rs` reads them here, and fails on a route it has no
    ///   line for.
    pub fn router(&self) -> Router {
        let limits = &self.app.limits;
        let entry_max = body::Max(limits.max_entry + (4 << 10));
        // A commit and its Welcome together (MT-6).
        let entrance_max = body::Max(2 * limits.max_entry + (4 << 10));
        let v2 = Router::new()
            .route("/v2/enroll", post(api::enroll))
            .route("/v2/auth/challenge", post(api::challenge))
            .route("/v2/auth/session", post(api::session))
            .route("/v2/me", get(api::me))
            .route("/v2/live", get(live::upgrade))
            // The new device's steps of the pairing relay, without a session, have their own rate by address (SR2-05).
            .route(
                "/v2/pair/{slot}",
                get(api::pair_message).route_layer(middleware::from_fn_with_state(
                    self.app.clone(),
                    limit_pairing,
                )),
            )
            .route(
                "/v2/pair/{slot}/try",
                post(api::pair_try).route_layer(middleware::from_fn_with_state(
                    self.app.clone(),
                    limit_pairing,
                )),
            )
            .route("/v2/pair/{slot}/take", post(api::pair_take))
            // The devices of an account (MT-8): the new device enters by the token of its answer, without a session,
            // at the rate of the pairing; the other steps are the account's own devices'.
            .route(
                "/v2/accounts/devices",
                post(api::account_device_add).route_layer(middleware::from_fn_with_state(
                    self.app.clone(),
                    limit_pairing,
                )),
            )
            .route("/v2/accounts/devices/pair", post(api::account_pair_open))
            .route(
                "/v2/accounts/devices/pair/{slot}",
                delete(api::account_pair_close),
            )
            .route(
                "/v2/accounts/devices/pair/{slot}/try",
                get(api::account_pair_tried),
            )
            .route(
                "/v2/accounts/devices/pair/{slot}/answer",
                post(api::account_pair_answer),
            )
            .route(
                "/v2/accounts/devices/{device}/revoke",
                post(api::account_device_revoke),
            )
            // A device added that waits (ESC-909), by the hash of the token it entered with: admitted, or given up.
            .route(
                "/v2/accounts/devices/entries/{grant}/admit",
                post(api::account_entry_admit),
            )
            .route(
                "/v2/accounts/devices/entries/{grant}/revoke",
                post(api::account_entry_revoke),
            )
            // An account, for the holder of a code in force (MT-6, M2-A): without a session, at the rate of the pairing.
            .route(
                "/v2/accounts",
                post(requests::account_new).route_layer(middleware::from_fn_with_state(
                    self.app.clone(),
                    limit_pairing,
                )),
            )
            // A team code's card, by its lookup (MT-5): at the pace of the pairing by address (§9).
            .route(
                "/v2/codes/{lookup}",
                get(api::code_card).route_layer(middleware::from_fn_with_state(
                    self.app.clone(),
                    limit_pairing,
                )),
            )
            // The team code (MT-5): set, replaced, taken away by an administrator.
            .route(
                "/v2/teams/{team}/code",
                put(api::put_code).delete(api::remove_code),
            )
            // The requests to enter by the code (MT-6): sent by a device outside the team, answered by an administrator.
            .route(
                "/v2/teams/{team}/requests",
                get(requests::list).post(requests::ask),
            )
            .route(
                "/v2/teams/{team}/requests/{request}",
                delete(requests::cancel),
            )
            .route(
                "/v2/teams/{team}/requests/{request}/accept",
                post(requests::accept).layer(Extension(entrance_max)),
            )
            .route(
                "/v2/teams/{team}/requests/{request}/refuse",
                post(requests::refuse),
            )
            // The claim of a new server (MT-2), without a session: by the pairing's rate, by address.
            .route(
                "/v2/claim/challenge",
                post(claim::challenge).route_layer(middleware::from_fn_with_state(
                    self.app.clone(),
                    limit_pairing,
                )),
            )
            .route(
                "/v2/claim",
                post(claim::claim).route_layer(middleware::from_fn_with_state(
                    self.app.clone(),
                    limit_pairing,
                )),
            )
            // The server's own (MT-2): its owner and its operators alone, 403 to any other account.
            .route(
                "/v2/server/policy",
                get(server::get_policy).put(server::put_policy),
            )
            .route("/v2/server/roles", get(server::roles))
            .route("/v2/server/operators", post(server::operators))
            .route("/v2/server/creators", post(server::creators))
            .route("/v2/server/teams", get(server::teams))
            .route("/v2/server/teams/{team}/suspend", post(server::suspend))
            .route("/v2/server/teams/{team}/resume", post(server::resume))
            .route("/v2/server/teams/{team}/quota", put(server::team_quota))
            .route("/v2/server/teams/{team}/erase", post(server::erase))
            .route(
                "/v2/server/certificate/rotate",
                post(server::rotate_certificate),
            )
            // A team made, erased, left (MT-4). Made without a session too (a new account, when the policy is open): at
            // the pace of the pairing by address.
            .route(
                "/v2/teams",
                post(api::create_team).route_layer(middleware::from_fn_with_state(
                    self.app.clone(),
                    limit_pairing,
                )),
            )
            // What the console did (MT-10): what waits for the operator, the audit's key, what is in force, the update;
            // the backup and its restoration for the owner alone (403 `not_owner` to an operator).
            .route("/v2/server/asked", get(operate::asked))
            .route("/v2/server/recovery", post(operate::settle_recovery))
            .route("/v2/server/drop-entry", post(operate::settle_entry))
            .route("/v2/server/audit-key", get(operate::audit_key))
            .route("/v2/server/config", get(operate::config))
            .route(
                "/v2/server/update",
                get(update::state).post(update::install),
            )
            .route(
                "/v2/server/backup",
                get(backup::backup_state)
                    .post(backup::make)
                    .delete(backup::forget),
            )
            .route("/v2/server/backup/{offset}", get(backup::piece))
            .route(
                "/v2/server/restore",
                get(backup::restore_state).post(backup::begin_restore),
            )
            .route(
                "/v2/server/restore/{offset}",
                put(backup::put_piece).layer(Extension(body::Max(backup::PIECE))),
            )
            .route("/v2/server/restore/apply", post(backup::apply))
            // The recovery of a team asked by the holder of its recovery key, who has no session any more (MT-10): by
            // the pairing's rate, by address.
            .route(
                "/v2/recovery",
                post(operate::ask_recovery).route_layer(middleware::from_fn_with_state(
                    self.app.clone(),
                    limit_pairing,
                )),
            )
            .route("/v2/teams/{team}", delete(server::delete_team))
            .route("/v2/teams/{team}/members/me", delete(api::leave_team))
            .route("/v2/teams/{team}/members/remove", post(api::remove_members))
            .route(
                "/v2/passages/{team}",
                get(operate::passages).route_layer(middleware::from_fn_with_state(
                    self.app.clone(),
                    limit_pairing,
                )),
            )
            .route(
                "/v2/recovery/state",
                post(operate::recovery_state).route_layer(middleware::from_fn_with_state(
                    self.app.clone(),
                    limit_pairing,
                )),
            )
            // An administrator of the team asks the operator to remove an entry that blocks it, and reads the server's
            // audit key to write it in the team's register (MT-10).
            .route(
                "/v2/teams/{team}/blocked",
                get(operate::blocked).post(operate::report_entry),
            )
            .route("/v2/teams/{team}/audit-key", get(operate::team_audit_key))
            .route("/v2/teams/{team}/devices", get(api::devices))
            .route(
                "/v2/teams/{team}/devices/enrollments",
                get(api::enrollments).post(api::create_enrollment),
            )
            .route(
                "/v2/teams/{team}/devices/enrollments/{enrollment}",
                delete(api::cancel_enrollment),
            )
            .route(
                "/v2/teams/{team}/devices/enrollments/alerts",
                get(api::token_alerts),
            )
            .route(
                "/v2/teams/{team}/devices/{device}/revoke",
                post(api::revoke),
            )
            .route(
                "/v2/teams/{team}/devices/{device}/role",
                post(api::set_role),
            )
            // The device in the team's steps of the pairing relay.
            .route("/v2/teams/{team}/pair", post(api::pair_open))
            .route("/v2/teams/{team}/pair/{slot}", delete(api::pair_close))
            .route("/v2/teams/{team}/pair/{slot}/try", get(api::pair_tried))
            .route(
                "/v2/teams/{team}/pair/{slot}/answer",
                post(api::pair_answer),
            )
            .route(
                "/v2/teams/{team}/stream",
                get(api::read_team)
                    .post(api::append_team)
                    .layer(Extension(entry_max)),
            )
            .route(
                "/v2/teams/{team}/projects/{project}/stream",
                get(api::read_project)
                    .post(api::append_project)
                    .layer(Extension(entry_max)),
            )
            .route(
                "/v2/teams/{team}/projects/{project}/access",
                get(api::get_access).put(api::put_access),
            )
            .route(
                "/v2/teams/{team}/leases/{name}",
                get(api::read_lease).post(api::take_lease),
            )
            .route(
                "/v2/teams/{team}/leases/{name}/renew",
                post(api::renew_lease),
            )
            .route(
                "/v2/teams/{team}/leases/{name}/release",
                post(api::release_lease),
            )
            .route(
                "/v2/teams/{team}/projects/{project}/claims",
                get(api::list_claims),
            )
            .route(
                "/v2/teams/{team}/projects/{project}/claims/{ticket}",
                post(api::take_claim),
            )
            .route(
                "/v2/teams/{team}/projects/{project}/claims/{ticket}/renew",
                post(api::renew_claim),
            )
            .route(
                "/v2/teams/{team}/projects/{project}/claims/{ticket}/release",
                post(api::release_claim),
            )
            .route(
                "/v2/teams/{team}/projects/{project}/claims/{ticket}/hand",
                post(api::hand_claim),
            )
            .route(
                "/v2/teams/{team}/projects/{project}/claims/{ticket}/withdraw",
                post(api::withdraw_claim),
            )
            .route(
                "/v2/teams/{team}/projects/{project}/keys",
                post(api::next_key),
            )
            .route(
                "/v2/teams/{team}/projects/{project}/snapshot",
                get(api::get_snapshot)
                    .put(api::put_snapshot)
                    .delete(api::remove_snapshot)
                    .layer(Extension(body::Max(limits.max_file + (4 << 10)))),
            )
            .route(
                "/v2/teams/{team}/projects/{project}/snapshot/unreadable",
                post(api::flag_snapshot),
            )
            .route(
                "/v2/teams/{team}/snapshots/unreadable",
                get(api::unreadable_snapshots),
            )
            .route("/v2/teams/{team}/dropped", get(api::dropped))
            .route(
                "/v2/teams/{team}/projects/{project}/files/{file}",
                get(api::get_project_file)
                    .put(api::put_project_file)
                    .delete(api::delete_project_file),
            )
            .route("/v2/teams/{team}/files/usage", get(api::usage))
            .route(
                "/v2/teams/{team}/files/{file}",
                get(api::get_file)
                    .put(api::put_file)
                    .delete(api::delete_file),
            )
            .layer(middleware::from_fn_with_state(
                self.app.protocols,
                handshake::layer,
            ));
        Router::new()
            .route("/healthz", get(api::healthz))
            // `escouade_cert::wellknown::PATH`, written out for the isolation table (`tests/isolation.rs`).
            .route("/.well-known/escouade", get(api::well_known))
            .route("/join/{id}", get(api::join_page))
            .merge(v2)
            .fallback(unknown_route)
            .layer(middleware::from_fn_with_state(
                self.app.clone(),
                limit_address,
            ))
            .layer(middleware::from_fn_with_state(self.app.clone(), observe))
            .layer(axum::extract::DefaultBodyLimit::disable())
            .layer(Extension(limits.pace()))
            .with_state(self.app.clone())
    }

    /// The metrics, for their own address.
    pub fn metrics_router(&self) -> Router {
        Router::new()
            .route("/metrics", get(render_metrics))
            .with_state(self.app.clone())
    }

    /// Forgets the expired challenges and sessions, the full buckets, the teams nobody listens to, the pairing codes, the
    /// used tokens, the devices left waiting and the requests to enter whose time is over, every 30 s; the empty accounts, every hour.
    pub fn spawn_sweeper(&self) -> tokio::task::JoinHandle<()> {
        let app = self.app.clone();
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(Duration::from_secs(30));
            let mut rounds = 0u64;
            loop {
                tick.tick().await;
                app.sessions.sweep();
                app.address_rate.sweep();
                app.device_rate.sweep();
                app.pair_rate.sweep();
                app.account_rate.sweep();
                app.request_rate.sweep();
                app.team_rate.sweep();
                app.hub.sweep();
                app.budget.sweep();
                app.audit.sweep();
                app.pairs.sweep();
                app.claim.sweep();
                if let Err(e) = app.store.sweep_tokens(util::now()).await {
                    tracing::warn!("tokens: {e}");
                }
                let cut = util::now() - operate::KEPT.as_secs() as i64;
                if let Err(e) = app.store.sweep_recoveries(cut).await {
                    tracing::warn!("recoveries: {e}");
                }
                app.transfers.sweep();
                if let Err(e) = api::sweep_waiting(&app).await {
                    tracing::warn!("devices that wait: {e}");
                }
                if let Err(e) = app.store.sweep_requests(util::now()).await {
                    tracing::warn!("requests: {e}");
                }
                if rounds.is_multiple_of(ACCOUNTS_EVERY) {
                    let empty = app.limits.empty_account.as_secs() as i64;
                    match app.store.sweep_accounts(util::now(), empty).await {
                        Ok(0) => {}
                        Ok(n) => tracing::info!(accounts = n, "empty accounts erased"),
                        Err(e) => tracing::warn!("accounts: {e}"),
                    }
                }
                rounds += 1;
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
            stalled: limits.write_timeout,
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
        app.metrics.render(counts, app.budget.held()),
    )
        .into_response()
}

/// The key of a request's client for a rate: its address (an IPv6 one by its /64).
fn client_key(app: &App, req: &Request) -> Option<IpAddr> {
    address_of(app, req.extensions(), req.headers()).map(rate::address_key)
}

/// One more of what a window bounds, taken before it is made: given back ([`Taken::unused`]) when it was not.
pub(crate) struct Taken<'a, K: Eq + std::hash::Hash + Clone>(Option<(&'a Window<K>, K)>);

impl<K: Eq + std::hash::Hash + Clone> Taken<'_, K> {
    pub(crate) fn unused(self) {
        if let Some((window, key)) = self.0 {
            window.give_back(&key);
        }
    }
}

impl App {
    fn take<'a, K: Eq + std::hash::Hash + Clone>(
        &self,
        window: &'a Window<K>,
        key: Option<K>,
        error: &'static str,
        message: &'static str,
    ) -> Result<Taken<'a, K>, transport::Problem> {
        let Some(key) = key else {
            return Ok(Taken(None));
        };
        window.take(&key).map_err(|wait| {
            Metrics::inc(&self.metrics.rate_limited);
            rate::bounded(error, message, wait)
        })?;
        Ok(Taken(Some((window, key))))
    }

    /// An account more from this address (§9): 429 `accounts_rate` past the hour's.
    pub(crate) fn one_account(
        &self,
        ip: Option<IpAddr>,
    ) -> Result<Taken<'_, IpAddr>, transport::Problem> {
        self.take(
            &self.account_rate,
            ip.map(rate::address_key),
            "accounts_rate",
            "too many accounts made from this address: wait, or ask the server's host to raise this bound",
        )
    }

    /// A request to enter more from this address (§9): 429 `requests_rate` past the hour's.
    pub(crate) fn one_request(
        &self,
        ip: Option<IpAddr>,
    ) -> Result<Taken<'_, IpAddr>, transport::Problem> {
        self.take(
            &self.request_rate,
            ip.map(rate::address_key),
            "requests_rate",
            "too many requests to enter from this address: wait, or ask the server's host to raise this bound",
        )
    }

    /// A team more by this account (§9): 429 `teams_rate` past the day's.
    pub(crate) fn one_team(&self, account: Id) -> Result<Taken<'_, Id>, transport::Problem> {
        self.take(
            &self.team_rate,
            Some(account),
            "teams_rate",
            "this account made as many teams as a day allows",
        )
    }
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

/// A route the server does not have.
///
/// - Under `/v1`: protocol 1, which this server no longer serves (ESC-859): the handshake's refusal, 426
///   `client_too_old` « Mets Escouade à jour », to the clients of before ESC-856 (no header) as to those after (they say
///   protocol 1). An Escouade of before thus says to update, rather than « not found ».
/// - Under `/v2`, a route of a newer server, perhaps (ESC-856): 404 `unknown_route`, with the server's protocols, which a
///   client tells from a 404 of a route that has nothing at that address (a file gone) and says as « not served »
///   (`escouade_team::ClientError::NotServed`).
async fn unknown_route(
    State(app): State<Shared>,
    headers: axum::http::HeaderMap,
    uri: axum::http::Uri,
) -> Response {
    let path = uri.path();
    if path.starts_with("/v1/") {
        if let Some((problem, refused)) = handshake::refusal(app.protocols, &headers) {
            let mut response = problem.into_response();
            if let Some(r) = refused {
                response.extensions_mut().insert(r);
            }
            handshake::say(app.protocols, &mut response);
            return response;
        }
    } else if !path.starts_with("/v2/") {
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

/// Counts and logs each request by its route's template: never a path with an id, an address or a token, nor a method of
/// the client's making.
async fn observe(State(app): State<Shared>, req: Request, next: Next) -> Response {
    let started = Instant::now();
    let method = metrics::method(req.method());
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
    app.metrics.request(method, &route, status.as_u16());
    let ms = started.elapsed().as_millis() as u64;
    if status == StatusCode::INTERNAL_SERVER_ERROR {
        tracing::warn!(method, route, status = status.as_u16(), ms, "request");
    } else {
        tracing::info!(method, route, status = status.as_u16(), ms, "request");
    }
    response
}
