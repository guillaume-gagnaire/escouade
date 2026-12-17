//! The server's own management (MT-2, `docs/TEAM-MULTI.md` §3.2, §9, §10.1, §14): its owner and its operators, the
//! policy (who makes teams, M1-C; who signs up, M2-A), the quotas (a quota per team, the server's ceiling, the teams per
//! account, M8-C), the list of the teams, a team suspended or erased, and the rotation of its own certificate.
//!
//! - Every route is under `/v2/server/`, signed in ([`Manager`]): the owner and the operators alone; any other account is
//!   answered **403** (the server, unlike a team, is known to all who reach it).
//! - The list of the teams says what the server keeps already (ids, hours, counts, bytes): **never a name nor a
//!   content**. The owner and the operators enter no team by their role: they get no key of one.
//! - The owner alone names operators; an operator has every other right of the owner.
//! - Each change is audited `server.policy` (a rotation `server.certificate.rotated`), by ids alone.

use std::collections::{HashMap, HashSet};
use std::sync::RwLock;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};

use crate::auth::Signed;
use crate::db::{Creators, Policy, Role, ServerRole, ServerTeam, Signup, StoreError};
use crate::metrics::Metrics;
use crate::transport::{Cbor, Problem};
use crate::util::{id_from, id_from_hex, now, Id};
use crate::{App, Shared};
use escouade_audit::event::ServerChange;

/// What the routes of the server read at each call, kept in memory and read again at each change: the policy, the
/// teams suspended, the teams' own quotas.
pub struct ServerState {
    policy: RwLock<Policy>,
    suspended: RwLock<HashSet<Id>>,
    quotas: RwLock<HashMap<Id, u64>>,
    /// The configuration's quota of a team: the policy's until its owner sets one.
    default_team_bytes: u64,
}

impl ServerState {
    pub fn new(default_team_bytes: u64) -> ServerState {
        ServerState {
            policy: RwLock::new(Policy::default_with(default_team_bytes)),
            suspended: RwLock::default(),
            quotas: RwLock::default(),
            default_team_bytes,
        }
    }

    /// Reads again the policy and the teams from the base.
    pub async fn reload(&self, app: &App) {
        match app.store.policy().await {
            Ok(p) => {
                *self.policy.write().unwrap_or_else(|e| e.into_inner()) =
                    p.unwrap_or_else(|| Policy::default_with(self.default_team_bytes))
            }
            Err(e) => tracing::warn!("the server's policy not read: {e}"),
        }
        match app.store.server_teams().await {
            Ok(teams) => {
                *self.suspended.write().unwrap_or_else(|e| e.into_inner()) = teams
                    .iter()
                    .filter(|t| t.suspended_at.is_some())
                    .map(|t| t.id)
                    .collect();
                *self.quotas.write().unwrap_or_else(|e| e.into_inner()) = teams
                    .iter()
                    .filter_map(|t| Some((t.id, t.quota?)))
                    .collect();
            }
            Err(e) => tracing::warn!("the server's teams not read: {e}"),
        }
    }

    pub fn policy(&self) -> Policy {
        *self.policy.read().unwrap_or_else(|e| e.into_inner())
    }

    /// The team is suspended by the owner or an operator: its routes answer 403 `suspended`.
    pub fn is_suspended(&self, team: &Id) -> bool {
        self.suspended
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .contains(team)
    }

    /// The quota of a team: its own, else the policy's.
    pub fn team_bytes(&self, team: &Id) -> u64 {
        self.quotas
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .get(team)
            .copied()
            .unwrap_or_else(|| self.policy().team_bytes)
    }
}

impl App {
    /// The largest file a device puts: the policy's, else the configuration's.
    pub fn max_file(&self) -> u64 {
        self.server
            .policy()
            .max_file
            .unwrap_or(self.limits.max_file as u64)
    }

    /// The role of an account on the server: its highest (owner, operator, creator), None for most.
    pub async fn server_role(&self, account: &Id) -> Result<Option<ServerRole>, StoreError> {
        Ok(self
            .store
            .server_roles()
            .await?
            .into_iter()
            .filter(|r| &r.account == account)
            .map(|r| r.role)
            .min())
    }
}

impl Manager {
    /// What the owner alone does (the operators, the backup and its restoration): 403 `not_owner` to an operator.
    pub fn owner(&self, what: &str) -> Result<(), Problem> {
        if self.role == ServerRole::Owner {
            return Ok(());
        }
        Err(Problem::new(
            StatusCode::FORBIDDEN,
            "not_owner",
            format!("only the server's owner {what}"),
        ))
    }
}

/// A request of the owner or an operator of the server (signed in, its account's role on the server). Any other
/// account: 403 `not_operator`.
pub struct Manager {
    pub signed: Signed,
    pub role: ServerRole,
}

impl axum::extract::FromRequestParts<Shared> for Manager {
    type Rejection = Problem;

    async fn from_request_parts(
        parts: &mut axum::http::request::Parts,
        app: &Shared,
    ) -> Result<Self, Self::Rejection> {
        let signed = Signed::from_request_parts(parts, app).await?;
        match app.server_role(&signed.device.account).await {
            Ok(Some(role)) if role.manages() => Ok(Manager { signed, role }),
            Ok(_) => Err(Problem::new(
                StatusCode::FORBIDDEN,
                "not_operator",
                "only the server's owner and its operators manage it",
            )),
            Err(e) => {
                tracing::error!("the roles of the server: {e}");
                Err(Problem::internal())
            }
        }
    }
}

pub mod wire {
    use super::*;

    /// The policy and the quotas (M1-C, M2-A, M8-C), and what the server keeps (its teams, its bytes, together).
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct PolicyWire {
        pub creators: Creators,
        pub signup: Signup,
        pub team_bytes: u64,
        pub server_bytes: u64,
        pub max_teams: u32,
        pub teams_per_account: u32,
        /// The largest file a device puts (MT-10): the one in force on a read; on a write, None leaves it as it is.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub max_file: Option<u64>,
        /// The bytes every team keeps, together (on a read; ignored on a write).
        #[serde(default)]
        pub used_bytes: u64,
        /// The teams of the server (on a read; ignored on a write).
        #[serde(default)]
        pub teams: u64,
    }

    /// A role of an account on the server.
    #[derive(Debug, Serialize, Deserialize)]
    pub struct RoleWire {
        #[serde(with = "serde_bytes")]
        pub account: Vec<u8>,
        pub role: ServerRole,
        pub since: i64,
    }

    /// The roles of the server, and the role of the account that asks.
    #[derive(Debug, Serialize, Deserialize)]
    pub struct Roles {
        pub you: ServerRole,
        pub roles: Vec<RoleWire>,
    }

    /// An account given a role, or its role taken away.
    #[derive(Debug, Serialize, Deserialize)]
    pub struct RoleChange {
        #[serde(with = "serde_bytes")]
        pub account: Vec<u8>,
        pub on: bool,
    }

    /// A team as the owner and the operators see it: ids, hours, counts and bytes; never a name nor a content.
    #[derive(Debug, Serialize, Deserialize)]
    pub struct TeamWire {
        #[serde(with = "serde_bytes")]
        pub id: Vec<u8>,
        pub created_at: i64,
        #[serde(
            default,
            with = "crate::api::wire::opt_bytes",
            skip_serializing_if = "Option::is_none"
        )]
        pub created_by: Option<Vec<u8>>,
        pub accounts: u64,
        pub devices: u64,
        pub bytes: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub suspended_at: Option<i64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub quota: Option<u64>,
    }

    #[derive(Debug, Serialize, Deserialize)]
    pub struct Teams {
        pub teams: Vec<TeamWire>,
    }

    /// A team's own quota (None: the policy's).
    #[derive(Debug, Serialize, Deserialize)]
    pub struct TeamQuota {
        #[serde(default)]
        pub quota: Option<u64>,
    }

    /// The erasure of a team: its id typed again (32 hexadecimal digits), as the screen asks for it.
    #[derive(Debug, Serialize, Deserialize)]
    pub struct Erase {
        pub confirm: String,
    }

    /// What the rotation of the certificate answers: the old fingerprint, the new one (SHA-256 of their SPKI), its date.
    #[derive(Serialize, Deserialize, Debug)]
    pub struct CertificateRotated {
        #[serde(with = "serde_bytes")]
        pub old: Vec<u8>,
        #[serde(with = "serde_bytes")]
        pub new: Vec<u8>,
        pub at: u64,
    }
}

use wire::*;

fn base(e: StoreError) -> Problem {
    tracing::error!("the server's management: {e}");
    Problem::internal()
}

fn no_team() -> Problem {
    Problem::new(
        StatusCode::NOT_FOUND,
        "not_found",
        "the server holds no such team",
    )
}

fn team_id(text: &str) -> Result<Id, Problem> {
    id_from_hex(text)
        .ok_or_else(|| Problem::bad_request("bad_id", "an id is 32 hexadecimal digits"))
}

fn policy_wire(p: Policy, max_file: u64, used_bytes: u64, teams: u64) -> PolicyWire {
    PolicyWire {
        creators: p.creators,
        signup: p.signup,
        team_bytes: p.team_bytes,
        server_bytes: p.server_bytes,
        max_teams: p.max_teams,
        teams_per_account: p.teams_per_account,
        max_file: Some(max_file),
        used_bytes,
        teams,
    }
}

/// `GET /v2/server/policy`: the policy and the quotas, and what the server keeps together.
pub async fn get_policy(
    State(app): State<Shared>,
    _m: Manager,
) -> Result<Cbor<PolicyWire>, Problem> {
    let used = app.store.total_bytes().await.map_err(base)?;
    let teams = app.store.counts().await.map_err(base)?.teams;
    Ok(Cbor(policy_wire(
        app.server.policy(),
        app.max_file(),
        used,
        teams,
    )))
}

/// The bounds of the largest file: what a device reads back (its client takes 32 MiB of an answer at most).
const MAX_FILE: std::ops::RangeInclusive<u64> = (1 << 20)..=(30 << 20);

/// The largest number a quota takes: 1 PiB.
const MAX_BYTES: u64 = 1 << 50;

/// `PUT /v2/server/policy`: the policy and the quotas set, kept in the base.
pub async fn put_policy(
    State(app): State<Shared>,
    m: Manager,
    Cbor(req): Cbor<PolicyWire>,
) -> Result<Cbor<PolicyWire>, Problem> {
    if req.team_bytes == 0 || req.team_bytes > MAX_BYTES || req.server_bytes > MAX_BYTES {
        return Err(Problem::bad_request(
            "bad_size",
            "a quota is 1 byte to 1 PiB (the server's ceiling: 0 for none)",
        ));
    }
    if req.teams_per_account == 0 || req.teams_per_account > 1000 || req.max_teams > 1_000_000 {
        return Err(Problem::bad_request(
            "bad_size",
            "the teams per account are 1 to 1000, the teams of the server 0 (none) to a million",
        ));
    }
    let before = app.server.policy();
    let in_force = app.max_file();
    if req
        .max_file
        .is_some_and(|n| n != in_force && !MAX_FILE.contains(&n))
    {
        return Err(Problem::bad_request(
            "bad_size",
            "the largest file is 1 MiB to 30 MiB",
        ));
    }
    let policy = Policy {
        max_file: req.max_file.filter(|n| *n != in_force).or(before.max_file),
        creators: req.creators,
        signup: req.signup,
        team_bytes: req.team_bytes,
        server_bytes: req.server_bytes,
        max_teams: req.max_teams,
        teams_per_account: req.teams_per_account,
    };
    app.store.set_policy(&policy).await.map_err(base)?;
    app.server.reload(&app).await;
    app.audit.server_changed(
        &m.signed.device.id,
        m.signed.ip,
        ServerChange::Policy,
        None,
        None,
    );
    get_policy(State(app), m).await
}

/// `GET /v2/server/roles`: the owner, the operators, the accounts allowed to make teams, and the asker's role.
pub async fn roles(State(app): State<Shared>, m: Manager) -> Result<Cbor<Roles>, Problem> {
    let roles = app.store.server_roles().await.map_err(base)?;
    Ok(Cbor(Roles {
        you: m.role,
        roles: roles
            .into_iter()
            .map(|r| RoleWire {
                account: r.account.to_vec(),
                role: r.role,
                since: r.since,
            })
            .collect(),
    }))
}

async fn change_role(
    app: &Shared,
    m: &Manager,
    req: &RoleChange,
    role: ServerRole,
) -> Result<axum::http::StatusCode, Problem> {
    let account =
        id_from(&req.account).ok_or_else(|| Problem::bad_request("bad_id", "an id is 16 bytes"))?;
    if account == m.signed.device.account {
        return Err(Problem::new(
            StatusCode::CONFLICT,
            "self",
            "an account does not change its own role on the server",
        ));
    }
    let changed = app
        .store
        .set_server_role(account, role, req.on, now())
        .await
        .map_err(base)?;
    if req.on && !changed {
        let known = app.store.server_roles().await.map_err(base)?;
        if !known.iter().any(|r| r.account == account && r.role == role) {
            return Err(Problem::new(
                StatusCode::NOT_FOUND,
                "not_found",
                "the server holds no such account",
            ));
        }
    }
    if changed {
        let change = match (role, req.on) {
            (ServerRole::Operator, true) => ServerChange::OperatorAdded,
            (ServerRole::Operator, false) => ServerChange::OperatorRemoved,
            (_, true) => ServerChange::CreatorAdded,
            (_, false) => ServerChange::CreatorRemoved,
        };
        app.audit.server_changed(
            &m.signed.device.id,
            m.signed.ip,
            change,
            None,
            Some(&account),
        );
    }
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /v2/server/operators`: the owner names an operator, or takes the role away. An operator names none.
pub async fn operators(
    State(app): State<Shared>,
    m: Manager,
    Cbor(req): Cbor<RoleChange>,
) -> Result<StatusCode, Problem> {
    m.owner("names its operators")?;
    change_role(&app, &m, &req, ServerRole::Operator).await
}

/// `POST /v2/server/creators`: the owner or an operator allows an account to make teams (M1-C), or takes it away.
pub async fn creators(
    State(app): State<Shared>,
    m: Manager,
    Cbor(req): Cbor<RoleChange>,
) -> Result<StatusCode, Problem> {
    change_role(&app, &m, &req, ServerRole::Creator).await
}

fn team_wire(t: ServerTeam) -> TeamWire {
    TeamWire {
        id: t.id.to_vec(),
        created_at: t.created_at,
        created_by: t.created_by.map(|a| a.to_vec()),
        accounts: t.accounts,
        devices: t.devices,
        bytes: t.bytes,
        suspended_at: t.suspended_at,
        quota: t.quota,
    }
}

/// `GET /v2/server/teams`: every team, as the server keeps it (§3.2); never a name nor a content.
pub async fn teams(State(app): State<Shared>, _m: Manager) -> Result<Cbor<Teams>, Problem> {
    let teams = app.store.server_teams().await.map_err(base)?;
    Ok(Cbor(Teams {
        teams: teams.into_iter().map(team_wire).collect(),
    }))
}

async fn suspend_as(
    app: Shared,
    m: Manager,
    team: String,
    on: bool,
) -> Result<StatusCode, Problem> {
    let team = team_id(&team)?;
    let at = on.then(now);
    if !app.store.set_team_suspended(team, at).await.map_err(base)? {
        return Err(no_team());
    }
    app.server.reload(&app).await;
    let change = if on {
        ServerChange::TeamSuspended
    } else {
        ServerChange::TeamResumed
    };
    app.audit
        .server_changed(&m.signed.device.id, m.signed.ip, change, Some(&team), None);
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /v2/server/teams/{team}/suspend`: the team's routes answer 403 `suspended` until it is resumed. Nothing of it
/// is lost.
pub async fn suspend(
    State(app): State<Shared>,
    m: Manager,
    Path(team): Path<String>,
) -> Result<StatusCode, Problem> {
    suspend_as(app, m, team, true).await
}

/// `POST /v2/server/teams/{team}/resume`.
pub async fn resume(
    State(app): State<Shared>,
    m: Manager,
    Path(team): Path<String>,
) -> Result<StatusCode, Problem> {
    suspend_as(app, m, team, false).await
}

/// `PUT /v2/server/teams/{team}/quota`: a team's own quota (M8-B), or the policy's again (`quota` none).
pub async fn team_quota(
    State(app): State<Shared>,
    m: Manager,
    Path(team): Path<String>,
    Cbor(req): Cbor<TeamQuota>,
) -> Result<StatusCode, Problem> {
    let team = team_id(&team)?;
    if req.quota.is_some_and(|q| q == 0 || q > MAX_BYTES) {
        return Err(Problem::bad_request(
            "bad_size",
            "a quota is 1 byte to 1 PiB",
        ));
    }
    if !app
        .store
        .set_team_quota(team, req.quota)
        .await
        .map_err(base)?
    {
        return Err(no_team());
    }
    app.server.reload(&app).await;
    app.audit.server_changed(
        &m.signed.device.id,
        m.signed.ip,
        ServerChange::TeamQuota,
        Some(&team),
        None,
    );
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /v2/server/teams/{team}/erase` `{confirm}`: the team erased, its id typed again: its streams, its files, its
/// memberships, everything of it. Its devices hear `left`; their accounts stay.
pub async fn erase(
    State(app): State<Shared>,
    m: Manager,
    Path(team): Path<String>,
    Cbor(req): Cbor<Erase>,
) -> Result<StatusCode, Problem> {
    let team = team_id(&team)?;
    if id_from_hex(req.confirm.trim()) != Some(team) {
        return Err(Problem::bad_request(
            "confirm",
            "to erase a team, type its id again (32 hexadecimal digits)",
        ));
    }
    erase_team(&app, team, &m.signed, true).await
}

/// Erases a team, asked by `by`: its rows, its files, its memberships; its devices hear `left`, their accounts stay.
/// Audited `team.deleted`, and `server.policy` as well when it is the server's owner or an operator (`managing`).
async fn erase_team(
    app: &Shared,
    team: Id,
    by: &Signed,
    managing: bool,
) -> Result<StatusCode, Problem> {
    let devices = app.store.devices(team).await.map_err(base)?;
    let Some(files) = app.store.delete_team(team).await.map_err(base)? else {
        return Err(no_team());
    };
    for file in files {
        if let Err(e) = app.blobs.delete(&team, &file).await {
            tracing::warn!("a file of an erased team left in the store: {e}");
        }
    }
    for d in devices.iter().filter(|d| d.revoked_at.is_none()) {
        app.hub.publish(&team, crate::live::Event::Revoked(d.id));
    }
    app.server.reload(app).await;
    if managing {
        app.audit.server_changed(
            &by.device.id,
            by.ip,
            ServerChange::TeamDeleted,
            Some(&team),
            None,
        );
    }
    app.audit.team_deleted(&by.device.id, by.ip, &team);
    Ok(StatusCode::NO_CONTENT)
}

/// `DELETE /v2/teams/{team}` (MT-4): the team erased by one of its administrators, or by the server's owner or an
/// operator. The server holds no name of it: the screen that asks for the name compares it on the device. A member who
/// is no administrator: 403. Any other account: 404, as for a team that does not exist. A suspended team is erased by
/// the owner and the operators alone.
pub async fn delete_team(
    State(app): State<Shared>,
    signed: Signed,
    Path(team): Path<String>,
) -> Result<StatusCode, Problem> {
    let outside = || {
        Metrics::inc(&app.metrics.refused_access);
        Problem::not_found()
    };
    let team = id_from_hex(&team).ok_or_else(outside)?;
    let manages = app
        .server_role(&signed.device.account)
        .await
        .map_err(base)?
        .is_some_and(ServerRole::manages);
    let member = app
        .store
        .member(team, signed.device.id)
        .await
        .map_err(base)?
        .filter(|m| m.revoked_at.is_none());
    let admin = member.as_ref().is_some_and(|m| m.role == Role::Admin);
    if !manages {
        if member.is_none() {
            return Err(outside());
        }
        if app.server.is_suspended(&team) {
            return Err(Problem::new(
                StatusCode::FORBIDDEN,
                "suspended",
                "this team is suspended by the server's operator",
            ));
        }
        if !admin {
            return Err(Problem::forbidden("only an administrator erases the team"));
        }
    }
    erase_team(&app, team, &signed, manages && !admin).await
}

/// `POST /v2/server/certificate/rotate`: the owner or an operator renews the server's own certificate (EX-0, § 4.5): a
/// new key, the statement signed by the old one and added to the chain of `/.well-known/escouade`, the old key erased.
/// The clients that pinned it follow without asking. Never a team's administrator by that role. Refused when the
/// server holds no certificate of its own (a certificate given, behind a proxy).
pub async fn rotate_certificate(
    State(app): State<Shared>,
    m: Manager,
) -> Result<Cbor<CertificateRotated>, Problem> {
    let own = app
        .tls
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .own
        .clone()
        .ok_or_else(|| {
            Problem::new(
                StatusCode::CONFLICT,
                "no_own_certificate",
                "the server holds no certificate of its own (a certificate given, or behind a proxy)",
            )
        })?;
    let rotated = tokio::task::spawn_blocking(move || own.rotate())
        .await
        .map_err(|_| Problem::internal())?
        .map_err(|e| {
            tracing::error!(error = %e, "the certificate not rotated");
            Problem::internal()
        })?;
    tracing::info!(
        old = %rotated.old,
        new = %rotated.new,
        "the server's certificate rotated, signed by the old key (the old key erased)"
    );
    app.audit
        .certificate_rotated(&m.signed.device.id, m.signed.ip);
    Ok(Cbor(CertificateRotated {
        old: rotated.old.0.to_vec(),
        new: rotated.new.0.to_vec(),
        at: rotated.at,
    }))
}
