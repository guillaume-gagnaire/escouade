//! What an operator did at the console, done from « Gérer le serveur » (MT-10, `docs/TEAM-MULTI.md` §13): the recovery
//! of a team, asked by the holder of its recovery key then granted; the entry that blocks a team, shown by its
//! administrator then removed; the public half of the server's audit key; what is in force of the deployment.
//!
//! - **The recovery** (`recovery-token`, without the console): the device that asks draws the token itself, and sends its
//!   SHA-256 alone (`POST /v2/recovery`). « Accorder » makes that hash a one-use recovery token: **nobody sees the token**,
//!   neither the operator nor the server. The asker learns the answer by the same hash (`POST /v2/recovery/state`). It
//!   gives no key: the 24 words do. The answers never say whether the server holds the team.
//! - **The blocking entry** (`drop-entry`): an administrator of the team names it (its stream, its number, its digest as
//!   their device read it); the operator sees it as the console showed it and removes it after a confirmation, its
//!   digest given again. Only an entry a team asked for is removed here.

use std::time::Duration;

use axum::extract::State;
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};

use crate::api::store_problem;
use crate::auth::Authed;
use crate::config::{Config, DatabaseConfig, FilesConfig};
use crate::db::{entry_digest, Entry, Kind, Page, Stream};
use crate::server::Manager;
use crate::transport::{Cbor, Problem};
use crate::util::{id_from, now, Id};
use crate::{App, Shared};
use escouade_audit::event::ServerChange;

/// How long a recovery waits for the operator, and its answer for the asker: the life of a recovery token.
pub const KEPT: Duration = Duration::from_secs(7 * 24 * 3600);

pub mod wire {
    use super::*;

    /// A recovery asked: the team, and the SHA-256 of the token the asker drew.
    #[derive(Debug, Serialize, Deserialize)]
    pub struct RecoveryAsk {
        #[serde(with = "serde_bytes")]
        pub team: Vec<u8>,
        #[serde(with = "serde_bytes")]
        pub token_hash: Vec<u8>,
    }

    #[derive(Debug, Serialize, Deserialize)]
    pub struct RecoveryLook {
        #[serde(with = "serde_bytes")]
        pub token_hash: Vec<u8>,
    }

    /// Where a recovery is, as its asker reads it. « waiting » too for one the server does not hold.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum RecoveryAnswer {
        Waiting,
        Granted,
        Refused,
    }

    #[derive(Debug, Serialize, Deserialize)]
    pub struct RecoveryState {
        pub state: RecoveryAnswer,
    }

    /// A recovery that waits for the operator.
    #[derive(Debug, Serialize, Deserialize)]
    pub struct RecoveryAsked {
        #[serde(with = "serde_bytes")]
        pub token_hash: Vec<u8>,
        #[serde(with = "serde_bytes")]
        pub team: Vec<u8>,
        pub at: i64,
    }

    /// An entry an administrator asks the operator to remove, as the server holds it: never its bytes.
    #[derive(Debug, Serialize, Deserialize)]
    pub struct EntryAsked {
        #[serde(with = "serde_bytes")]
        pub team: Vec<u8>,
        /// The project's stream, or one of the team's own; None for the team's.
        #[serde(
            default,
            with = "crate::api::wire::opt_bytes",
            skip_serializing_if = "Option::is_none"
        )]
        pub project: Option<Vec<u8>>,
        pub seq: u64,
        pub kind: Kind,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub epoch: Option<u64>,
        /// The device that wrote it, when, its size in bytes, its SHA-256.
        #[serde(with = "serde_bytes")]
        pub device: Vec<u8>,
        pub written_at: i64,
        pub size: u64,
        #[serde(with = "serde_bytes")]
        pub digest: Vec<u8>,
        /// The administrator's device that asks, and when.
        #[serde(with = "serde_bytes")]
        pub asked_by: Vec<u8>,
        pub asked_at: i64,
    }

    /// What waits for the owner and the operators.
    #[derive(Debug, Default, Serialize, Deserialize)]
    pub struct ServerAsked {
        pub recoveries: Vec<RecoveryAsked>,
        pub entries: Vec<EntryAsked>,
    }

    #[derive(Debug, Serialize, Deserialize)]
    pub struct RecoverySettle {
        #[serde(with = "serde_bytes")]
        pub token_hash: Vec<u8>,
        pub grant: bool,
    }

    /// An entry named by its team's administrator.
    #[derive(Debug, Serialize, Deserialize)]
    pub struct EntryReport {
        #[serde(
            default,
            with = "crate::api::wire::opt_bytes",
            skip_serializing_if = "Option::is_none"
        )]
        pub project: Option<Vec<u8>>,
        pub seq: u64,
        #[serde(with = "serde_bytes")]
        pub digest: Vec<u8>,
    }

    /// The operator's answer: the entry removed (its digest, as shown), or left where it is.
    #[derive(Debug, Serialize, Deserialize)]
    pub struct EntrySettle {
        #[serde(with = "serde_bytes")]
        pub team: Vec<u8>,
        #[serde(
            default,
            with = "crate::api::wire::opt_bytes",
            skip_serializing_if = "Option::is_none"
        )]
        pub project: Option<Vec<u8>>,
        pub seq: u64,
        #[serde(with = "serde_bytes")]
        pub digest: Vec<u8>,
        pub remove: bool,
    }

    /// The last words of a team's administrators on the server's certificate, the newest last: each signed by a leaf
    /// of the team, checked by the device that reads them.
    #[derive(Debug, Serialize, Deserialize)]
    pub struct Passages {
        pub signed: Vec<serde_bytes::ByteBuf>,
    }

    #[derive(Debug, Serialize, Deserialize)]
    pub struct EntriesAsked {
        pub entries: Vec<EntryAsked>,
    }

    /// The public half of the server's audit key: its emitter's id, the key (`ed25519:…`), and the file of keys
    /// `escouade-audit verify --keys` reads.
    #[derive(Debug, Serialize, Deserialize)]
    pub struct ServerAuditKey {
        pub emitter: String,
        pub public_key: String,
        pub keys: String,
    }

    /// The server's own certificate, when it has one.
    #[derive(Debug, Serialize, Deserialize)]
    pub struct ServerCertificateInfo {
        #[serde(with = "serde_bytes")]
        pub fingerprint: Vec<u8>,
        pub names: Vec<String>,
        /// Its last rotation, in seconds since 1970.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub rotated_at: Option<u64>,
    }

    /// What is in force of the deployment's configuration, shown and never changed from the app: no secret.
    #[derive(Debug, Serialize, Deserialize)]
    pub struct ServerConfigInfo {
        pub version: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub listen: Option<String>,
        /// `own`, `public`, or none in http on the loopback.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub tls: Option<String>,
        pub behind_proxy: bool,
        /// `sqlite` or `postgres`; `disk` or `s3`, with the store's host and its bucket.
        pub database: String,
        pub files: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub s3: Option<String>,
        /// The outputs of the server's audit: a file, the standard output, syslog's address.
        pub audit: Vec<String>,
        pub audit_ip: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub certificate: Option<ServerCertificateInfo>,
        /// The last backup taken from the app, in seconds since 1970.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub backup_at: Option<i64>,
    }
}

use wire::*;

/// What is in force of the deployment, kept at the start: no secret of it.
#[derive(Clone, Debug)]
pub struct InForce {
    listen: Option<String>,
    behind_proxy: bool,
    database: &'static str,
    files: &'static str,
    s3: Option<String>,
    audit: Vec<String>,
    audit_ip: &'static str,
}

/// An address's host and port, without its user, its password nor its path.
fn host_and_port(url: &str) -> Option<String> {
    let url = reqwest::Url::parse(url).ok()?;
    let host = url.host_str()?;
    Some(match url.port() {
        Some(p) => format!("{host}:{p}"),
        None => host.to_string(),
    })
}

impl InForce {
    pub fn of(config: &Config) -> InForce {
        let (files, s3) = match &config.files {
            FilesConfig::Disk(_) => ("disk", None),
            FilesConfig::S3(s3) => (
                "s3",
                host_and_port(&s3.endpoint).map(|h| format!("{h}/{}", s3.bucket)),
            ),
        };
        let mut audit = Vec::new();
        if let Some(file) = &config.audit.file {
            audit.push(file.display().to_string());
        }
        if config.audit.stdout {
            audit.push("stdout".into());
        }
        if let Some(host) = config.audit.syslog.as_deref().and_then(host_and_port) {
            audit.push(format!("syslog {host}"));
        }
        InForce {
            listen: config.deployment.listen.clone(),
            behind_proxy: config.deployment.behind_proxy || config.trust_proxy,
            database: match config.database {
                DatabaseConfig::Sqlite(_) => "sqlite",
                DatabaseConfig::Postgres { .. } => "postgres",
            },
            files,
            s3,
            audit,
            audit_ip: match config.audit.ip {
                crate::audit::IpMode::Full => "full",
                crate::audit::IpMode::Truncated => "truncated",
                crate::audit::IpMode::Off => "off",
            },
        }
    }
}

fn hash32(bytes: &[u8]) -> Result<[u8; 32], Problem> {
    bytes
        .try_into()
        .map_err(|_| Problem::bad_request("bad_hash", "a hash is 32 bytes"))
}

fn an_id(bytes: &[u8]) -> Result<Id, Problem> {
    id_from(bytes).ok_or_else(|| Problem::bad_request("bad_id", "an id is 16 bytes"))
}

fn a_project(bytes: &Option<Vec<u8>>) -> Result<Option<Id>, Problem> {
    bytes.as_deref().map(an_id).transpose()
}

// ---------- the recovery ----------

/// `POST /v2/recovery`, without a session: the recovery of a team asked. The same answer whether the server holds the
/// team or not, and whether another request that waits shows the same code to compare or not.
pub async fn ask_recovery(
    State(app): State<Shared>,
    Cbor(req): Cbor<RecoveryAsk>,
) -> Result<StatusCode, Problem> {
    let (team, hash) = (an_id(&req.team)?, hash32(&req.token_hash)?);
    match app.store.ask_recovery(hash, team, now()).await {
        Ok(known) => {
            if known {
                tracing::info!(
                    "the recovery of a team is asked: the owner and the operators see it"
                );
            }
            Ok(StatusCode::NO_CONTENT)
        }
        // A team's bound reached says nothing more than the rest: what waits already is what the operator sees.
        Err(crate::db::StoreError::TooMany(_)) => Ok(StatusCode::NO_CONTENT),
        Err(e) => Err(store_problem(e)),
    }
}

/// `POST /v2/recovery/state`, without a session: what became of the recovery asked under this hash.
pub async fn recovery_state(
    State(app): State<Shared>,
    Cbor(req): Cbor<RecoveryLook>,
) -> Result<Cbor<RecoveryState>, Problem> {
    let found = app
        .store
        .recovery(hash32(&req.token_hash)?)
        .await
        .map_err(store_problem)?;
    Ok(Cbor(RecoveryState {
        state: match found.and_then(|r| r.granted) {
            None => RecoveryAnswer::Waiting,
            Some(true) => RecoveryAnswer::Granted,
            Some(false) => RecoveryAnswer::Refused,
        },
    }))
}

/// `POST /v2/server/recovery`: the owner or an operator grants a recovery, or refuses it.
pub async fn settle_recovery(
    State(app): State<Shared>,
    m: Manager,
    Cbor(req): Cbor<RecoverySettle>,
) -> Result<StatusCode, Problem> {
    let now = now();
    let expires = now + app.limits.enrollment_ttl_max.as_secs() as i64;
    let settled = app
        .store
        .settle_recovery(hash32(&req.token_hash)?, req.grant, expires, now)
        .await
        .map_err(store_problem)?
        .ok_or_else(gone)?;
    app.audit.server_changed(
        &m.signed.device.id,
        m.signed.ip,
        if req.grant {
            ServerChange::RecoveryGranted
        } else {
            ServerChange::RecoveryRefused
        },
        Some(&settled.team),
        None,
    );
    Ok(StatusCode::NO_CONTENT)
}

fn gone() -> Problem {
    Problem::new(
        StatusCode::NOT_FOUND,
        "not_found",
        "this request no longer waits: it was answered, or its time is over",
    )
}

// ---------- the blocking entry ----------

fn stream_of(project: Option<Id>) -> Stream {
    project.map_or(Stream::Team, Stream::Project)
}

/// An entry of a stream by its number, if it is there.
async fn entry_at(
    app: &App,
    team: Id,
    project: Option<Id>,
    seq: u64,
) -> Result<Option<Entry>, Problem> {
    if seq == 0 {
        return Ok(None);
    }
    let page = Page {
        entries: 1,
        bytes: usize::MAX,
    };
    let (entries, _) = app
        .store
        .read(team, stream_of(project), seq - 1, page)
        .await
        .map_err(store_problem)?;
    Ok(entries.into_iter().find(|e| e.seq == seq))
}

/// The requests that wait, each with its entry; one whose entry is gone meanwhile is forgotten.
async fn entries_asked(app: &App, team: Option<Id>) -> Result<Vec<EntryAsked>, Problem> {
    let mut out = Vec::new();
    for r in app.store.reports(team).await.map_err(store_problem)? {
        match entry_at(app, r.team, r.project, r.seq).await? {
            Some(e) if entry_digest(&e) == r.digest => out.push(EntryAsked {
                team: r.team.to_vec(),
                project: r.project.map(|p| p.to_vec()),
                seq: r.seq,
                kind: e.kind,
                epoch: e.epoch,
                device: e.device,
                written_at: e.at,
                size: e.payload.len() as u64,
                digest: r.digest.to_vec(),
                asked_by: r.device.to_vec(),
                asked_at: r.at,
            }),
            _ => {
                app.store
                    .forget_report(r.team, r.project, r.seq)
                    .await
                    .map_err(store_problem)?;
            }
        }
    }
    Ok(out)
}

fn admin_only(authed: &Authed) -> Result<(), Problem> {
    if authed.is_admin() {
        Ok(())
    } else {
        Err(Problem::forbidden(
            "only an administrator of the team does this",
        ))
    }
}

/// `POST /v2/teams/{team}/blocked`: an administrator asks the operator to remove the entry that blocks the team or a
/// project: its digest is the one their device read.
pub async fn report_entry(
    State(app): State<Shared>,
    authed: Authed,
    Cbor(req): Cbor<EntryReport>,
) -> Result<StatusCode, Problem> {
    admin_only(&authed)?;
    let team = authed.device.team;
    let project = a_project(&req.project)?;
    let digest = hash32(&req.digest)?;
    let entry = entry_at(&app, team, project, req.seq)
        .await?
        .filter(|e| entry_digest(e) == digest)
        .ok_or_else(|| {
            Problem::new(
                StatusCode::NOT_FOUND,
                "not_found",
                "this stream has no such entry",
            )
        })?;
    // What `drop-entry` would refuse is refused at the request.
    if entry.kind == Kind::Void {
        return Err(Problem::new(
            StatusCode::CONFLICT,
            "drop_refused",
            "a void stays: the devices read on past it already",
        ));
    }
    app.store
        .report_entry(crate::db::Report {
            team,
            project,
            seq: req.seq,
            digest,
            device: authed.device.id,
            at: now(),
        })
        .await
        .map_err(store_problem)?;
    Ok(StatusCode::NO_CONTENT)
}

/// `GET /v2/teams/{team}/blocked`: what the team's administrators asked, that waits still.
pub async fn blocked(
    State(app): State<Shared>,
    authed: Authed,
) -> Result<Cbor<EntriesAsked>, Problem> {
    admin_only(&authed)?;
    Ok(Cbor(EntriesAsked {
        entries: entries_asked(&app, Some(authed.device.team)).await?,
    }))
}

/// `GET /v2/server/asked`: what waits for the owner and the operators (« À toi »).
pub async fn asked(State(app): State<Shared>, _m: Manager) -> Result<Cbor<ServerAsked>, Problem> {
    let recoveries = app
        .store
        .recoveries()
        .await
        .map_err(store_problem)?
        .into_iter()
        .map(|r| RecoveryAsked {
            token_hash: r.hash.to_vec(),
            team: r.team.to_vec(),
            at: r.at,
        })
        .collect();
    Ok(Cbor(ServerAsked {
        recoveries,
        entries: entries_asked(&app, None).await?,
    }))
}

/// `POST /v2/server/drop-entry`: the owner or an operator removes the entry a team asked to remove (its digest given
/// again), or leaves it. The line of the audit stays in the base, as the command's.
pub async fn settle_entry(
    State(app): State<Shared>,
    m: Manager,
    Cbor(req): Cbor<EntrySettle>,
) -> Result<StatusCode, Problem> {
    let team = an_id(&req.team)?;
    let project = a_project(&req.project)?;
    let digest = hash32(&req.digest)?;
    let waits = app
        .store
        .reports(Some(team))
        .await
        .map_err(store_problem)?
        .into_iter()
        .any(|r| r.project == project && r.seq == req.seq && r.digest == digest);
    if !waits {
        return Err(gone());
    }
    if req.remove {
        // The entry of that number is the one shown: the stream never gives a number twice.
        entry_at(&app, team, project, req.seq)
            .await?
            .filter(|e| entry_digest(e) == digest)
            .ok_or_else(gone)?;
        app.store
            .drop_entry(
                team,
                stream_of(project),
                req.seq,
                format!("account {}", hex::encode(m.signed.device.account)),
                now(),
            )
            .await
            .map_err(store_problem)?
            .ok_or_else(gone)?;
        tracing::info!(target: "audit", action = "drop-entry", seq = req.seq, "an entry removed by the operator, from Escouade");
    }
    app.store
        .forget_report(team, project, req.seq)
        .await
        .map_err(store_problem)?;
    app.audit.server_changed(
        &m.signed.device.id,
        m.signed.ip,
        if req.remove {
            ServerChange::EntryRemoved
        } else {
            ServerChange::EntryKept
        },
        Some(&team),
        None,
    );
    Ok(StatusCode::NO_CONTENT)
}

// ---------- the server's certificate, said by a team's administrator ----------

/// The last words given, and how far the stream is read for them.
const PASSAGES: usize = 8;
const PASSAGE_PAGES: usize = 64;

/// `GET /v2/passages/{team}`, without a session: what the administrators of the team signed of the server's
/// certificate (§4.5). A device whose pinned certificate is gone asks it here **before** it trusts this one: it sends
/// nothing secret, not even a signed challenge. It gives nothing but fingerprints this server shows to whoever
/// connects; a team the server does not hold has none, as a team that never said any.
pub async fn passages(
    State(app): State<Shared>,
    axum::extract::Path(team): axum::extract::Path<String>,
) -> Result<Cbor<Passages>, Problem> {
    let mut last = std::collections::VecDeque::new();
    if let Some(team) = crate::util::id_from_hex(&team) {
        let mut since = 0;
        for _ in 0..PASSAGE_PAGES {
            let page = Page {
                entries: 500,
                bytes: 1 << 20,
            };
            let (entries, more) = app
                .store
                .read(team, Stream::Project(crate::api::CERT_STREAM), since, page)
                .await
                .map_err(store_problem)?;
            for e in entries {
                since = e.seq;
                if last.len() == PASSAGES {
                    last.pop_front();
                }
                last.push_back(serde_bytes::ByteBuf::from(e.payload));
            }
            if !more {
                break;
            }
        }
    }
    Ok(Cbor(Passages {
        signed: last.into(),
    }))
}

// ---------- the audit's key, what is in force ----------

fn data(app: &App) -> std::path::PathBuf {
    app.tls
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .data
        .clone()
}

fn the_audit_key(app: &App) -> Result<ServerAuditKey, Problem> {
    let (key, _) = crate::audit::ensure_key(&data(app)).map_err(|e| {
        tracing::error!("the audit key: {e}");
        Problem::internal()
    })?;
    Ok(ServerAuditKey {
        emitter: crate::audit::emitter_id(&key),
        public_key: crate::audit::public_key(&key),
        keys: crate::audit::keys_json(&key).to_string(),
    })
}

/// `GET /v2/server/audit-key`: the public half of the server's audit key, for the owner and the operators.
pub async fn audit_key(
    State(app): State<Shared>,
    _m: Manager,
) -> Result<Cbor<ServerAuditKey>, Problem> {
    the_audit_key(&app).map(Cbor)
}

/// `GET /v2/teams/{team}/audit-key`: the same, for an administrator of a team, who writes it in the team's register.
pub async fn team_audit_key(
    State(app): State<Shared>,
    authed: Authed,
) -> Result<Cbor<ServerAuditKey>, Problem> {
    admin_only(&authed)?;
    the_audit_key(&app).map(Cbor)
}

/// The setting that keeps when the last backup was taken from the app.
pub const BACKUP_AT: &str = "backup_at";

/// `GET /v2/server/config`: the version and what is in force of the deployment, no secret among it.
pub async fn config(
    State(app): State<Shared>,
    _m: Manager,
) -> Result<Cbor<ServerConfigInfo>, Problem> {
    let (tls, own) = {
        let tls = app.tls.read().unwrap_or_else(|e| e.into_inner());
        (tls.mode, tls.own.clone())
    };
    let f = &app.in_force;
    let backup_at = app
        .store
        .setting(BACKUP_AT)
        .await
        .map_err(store_problem)?
        .and_then(|v| v.parse().ok());
    Ok(Cbor(ServerConfigInfo {
        version: app.update.current().to_string(),
        listen: f.listen.clone(),
        tls: tls.map(|t| {
            match t {
                escouade_cert::TlsMode::Own => "own",
                escouade_cert::TlsMode::Public => "public",
            }
            .to_string()
        }),
        behind_proxy: f.behind_proxy,
        database: f.database.into(),
        files: f.files.into(),
        s3: f.s3.clone(),
        audit: f.audit.clone(),
        audit_ip: f.audit_ip.into(),
        certificate: own.map(|own| ServerCertificateInfo {
            fingerprint: own.fingerprint().0.to_vec(),
            names: own.names().to_vec(),
            rotated_at: own.chain().last().map(|r| r.at),
        }),
        backup_at,
    }))
}
