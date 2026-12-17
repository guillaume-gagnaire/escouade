//! PostgreSQL, by tokio-postgres: one connection, its writes in transactions that lock the team's row
//! (`SELECT … FOR UPDATE`), so the numbering and the first commit of an epoch hold with several servers too.
//! The connection is in clear (`NoTls`): the base sits beside the server (the compose's network, a socket, a VPN).

use async_trait::async_trait;
use futures_util::TryStreamExt;
use tokio::sync::Mutex;
use tokio_postgres::{Client, NoTls};

use super::*;
use crate::util::random;

/// The base of protocol 2 (`docs/TEAM-MULTI.md` §3.1): accounts, their devices, teams, and the memberships of the
/// devices in the teams. Everything of a team is keyed by its `team_id`. `members` is a device seen through its
/// membership of a team: the view the team's routes read.
const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS accounts (
    id BYTEA PRIMARY KEY,
    created_at BIGINT NOT NULL
);
CREATE TABLE IF NOT EXISTS teams (
    id BYTEA PRIMARY KEY,
    created_at BIGINT NOT NULL,
    created_by BYTEA REFERENCES accounts(id),
    seq BIGINT NOT NULL DEFAULT 0,
    commits BIGINT NOT NULL DEFAULT 0,
    stored BIGINT NOT NULL DEFAULT 0,
    reserved BIGINT NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS devices (
    id BYTEA PRIMARY KEY,
    account_id BYTEA NOT NULL REFERENCES accounts(id),
    public_key BYTEA NOT NULL UNIQUE,
    created_at BIGINT NOT NULL,
    revoked_at BIGINT,
    seen_at BIGINT,
    pending_until BIGINT,
    grant_hash BYTEA
);
CREATE INDEX IF NOT EXISTS devices_account ON devices(account_id);
CREATE TABLE IF NOT EXISTS memberships (
    team_id BYTEA NOT NULL REFERENCES teams(id),
    device_id BYTEA NOT NULL REFERENCES devices(id),
    role TEXT NOT NULL,
    created_at BIGINT NOT NULL,
    revoked_at BIGINT,
    invited_by BYTEA,
    entered_epoch BIGINT,
    recovery BIGINT,
    PRIMARY KEY (team_id, device_id)
);
CREATE INDEX IF NOT EXISTS memberships_device ON memberships(device_id);
CREATE OR REPLACE VIEW members AS
    SELECT d.id AS id, m.team_id AS team_id, d.public_key AS public_key, m.role AS role,
           m.created_at AS created_at, COALESCE(m.revoked_at, d.revoked_at) AS revoked_at, d.seen_at AS seen_at
    FROM memberships m JOIN devices d ON d.id = m.device_id;
CREATE TABLE IF NOT EXISTS tokens (
    hash BYTEA PRIMARY KEY,
    kind BIGINT NOT NULL,
    team_id BYTEA,
    created_at BIGINT NOT NULL,
    expires_at BIGINT,
    used_at BIGINT,
    reused_at BIGINT,
    created_by BYTEA,
    asked_by BYTEA
);
CREATE TABLE IF NOT EXISTS team_entries (
    team_id BYTEA NOT NULL,
    seq BIGINT NOT NULL,
    kind BIGINT NOT NULL,
    epoch BIGINT,
    device_id BYTEA NOT NULL,
    at BIGINT NOT NULL,
    payload BYTEA NOT NULL,
    voided BIGINT NOT NULL DEFAULT 0,
    PRIMARY KEY (team_id, seq)
);
CREATE UNIQUE INDEX IF NOT EXISTS team_live_commits ON team_entries(team_id, epoch) WHERE kind = 1 AND voided = 0;
CREATE TABLE IF NOT EXISTS projects (
    team_id BYTEA NOT NULL,
    id BYTEA NOT NULL,
    seq BIGINT NOT NULL DEFAULT 0,
    commits BIGINT NOT NULL DEFAULT 0,
    reserved BIGINT NOT NULL DEFAULT 0,
    pruned BIGINT NOT NULL DEFAULT 0,
    PRIMARY KEY (team_id, id)
);
CREATE TABLE IF NOT EXISTS project_entries (
    team_id BYTEA NOT NULL,
    project_id BYTEA NOT NULL,
    seq BIGINT NOT NULL,
    kind BIGINT NOT NULL DEFAULT 0,
    epoch BIGINT,
    device_id BYTEA NOT NULL,
    at BIGINT NOT NULL,
    payload BYTEA NOT NULL,
    voided BIGINT NOT NULL DEFAULT 0,
    PRIMARY KEY (team_id, project_id, seq)
);
CREATE UNIQUE INDEX IF NOT EXISTS project_live_commits ON project_entries(team_id, project_id, epoch)
    WHERE kind = 1 AND voided = 0;
CREATE TABLE IF NOT EXISTS snapshots (
    team_id BYTEA NOT NULL,
    project_id BYTEA NOT NULL,
    upto BIGINT NOT NULL,
    device_id BYTEA NOT NULL,
    at BIGINT NOT NULL,
    payload BYTEA NOT NULL,
    flagged_by BYTEA,
    flagged_at BIGINT,
    PRIMARY KEY (team_id, project_id, upto)
);
CREATE TABLE IF NOT EXISTS files (
    team_id BYTEA NOT NULL,
    id BYTEA NOT NULL,
    size BIGINT NOT NULL,
    device_id BYTEA NOT NULL,
    at BIGINT NOT NULL,
    project_id BYTEA,
    PRIMARY KEY (team_id, id)
);
CREATE TABLE IF NOT EXISTS project_access (
    team_id BYTEA NOT NULL,
    project_id BYTEA NOT NULL,
    everyone BOOLEAN NOT NULL,
    devices BYTEA NOT NULL,
    PRIMARY KEY (team_id, project_id)
);
CREATE TABLE IF NOT EXISTS claims (
    team_id BYTEA NOT NULL,
    project_id BYTEA NOT NULL,
    ticket_id BYTEA NOT NULL,
    holder BYTEA,
    until BIGINT NOT NULL,
    token BIGINT NOT NULL,
    version BIGINT NOT NULL,
    claimed_at BIGINT NOT NULL,
    renewed_at BIGINT NOT NULL,
    last_holder BYTEA,
    handed_by BYTEA,
    PRIMARY KEY (team_id, project_id, ticket_id)
);
CREATE TABLE IF NOT EXISTS team_leases (
    team_id BYTEA NOT NULL,
    name TEXT NOT NULL,
    holder BYTEA,
    until BIGINT NOT NULL,
    token BIGINT NOT NULL,
    claimed_at BIGINT NOT NULL,
    renewed_at BIGINT NOT NULL,
    PRIMARY KEY (team_id, name)
);
CREATE TABLE IF NOT EXISTS project_keys (
    team_id BYTEA NOT NULL,
    project_id BYTEA NOT NULL,
    n BIGINT NOT NULL,
    PRIMARY KEY (team_id, project_id)
);
CREATE TABLE IF NOT EXISTS dropped_entries (
    id BIGSERIAL PRIMARY KEY,
    team_id BYTEA NOT NULL,
    project_id BYTEA,
    seq BIGINT NOT NULL,
    kind BIGINT NOT NULL,
    epoch BIGINT,
    device_id BYTEA NOT NULL,
    written_at BIGINT NOT NULL,
    size BIGINT NOT NULL,
    digest BYTEA NOT NULL,
    operator TEXT NOT NULL,
    at BIGINT NOT NULL
);
CREATE TABLE IF NOT EXISTS team_codes (
    team_id BYTEA PRIMARY KEY,
    lookup BYTEA NOT NULL UNIQUE,
    card BYTEA NOT NULL,
    role TEXT NOT NULL,
    expires_at BIGINT,
    set_at BIGINT NOT NULL
);
CREATE TABLE IF NOT EXISTS join_requests (
    team_id BYTEA NOT NULL,
    id BYTEA NOT NULL,
    account_id BYTEA NOT NULL,
    device_id BYTEA NOT NULL,
    generation BIGINT NOT NULL,
    key_package BYTEA NOT NULL,
    intro BYTEA NOT NULL,
    mac BYTEA NOT NULL,
    at BIGINT NOT NULL,
    state BIGINT NOT NULL,
    ended_at BIGINT,
    PRIMARY KEY (team_id, id)
);
CREATE INDEX IF NOT EXISTS join_requests_device ON join_requests(device_id);
CREATE INDEX IF NOT EXISTS join_requests_account ON join_requests(account_id);
CREATE TABLE IF NOT EXISTS join_blocks (
    team_id BYTEA NOT NULL,
    account_id BYTEA NOT NULL,
    at BIGINT NOT NULL,
    PRIMARY KEY (team_id, account_id)
);
CREATE INDEX IF NOT EXISTS join_blocks_account ON join_blocks(account_id);
CREATE INDEX IF NOT EXISTS dropped_team ON dropped_entries(team_id);
";

const CLAIM_COLUMNS: &str =
    "ticket_id, holder, until, token, version, claimed_at, renewed_at, last_holder, handed_by";

fn claim_row(r: &tokio_postgres::Row) -> Claim {
    let id = |v: Option<Vec<u8>>| v.and_then(|v| <Id>::try_from(v).ok());
    Claim {
        ticket: r.get(0),
        holder: id(r.get(1)),
        until: r.get(2),
        token: r.get::<_, i64>(3) as u64,
        version: r.get::<_, i64>(4) as u64,
        claimed_at: r.get(5),
        renewed_at: r.get(6),
        last_holder: id(r.get(7)),
        handed_by: id(r.get(8)),
    }
}

async fn claim_of(
    c: &impl tokio_postgres::GenericClient,
    team: &Id,
    project: &Id,
    ticket: &[u8],
) -> Result<Option<Claim>> {
    Ok(c
        .query_opt(
            &format!(
                "SELECT {CLAIM_COLUMNS} FROM claims WHERE team_id = $1 AND project_id = $2 AND ticket_id = $3"
            ),
            &[&team.as_slice(), &project.as_slice(), &ticket],
        )
        .await?
        .map(|r| claim_row(&r)))
}

async fn put_claim(
    c: &impl tokio_postgres::GenericClient,
    team: &Id,
    project: &Id,
    claim: &Claim,
) -> Result<()> {
    c.execute(
        "INSERT INTO claims (team_id, project_id, ticket_id, holder, until, token, version, claimed_at, renewed_at, last_holder, handed_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
         ON CONFLICT (team_id, project_id, ticket_id) DO UPDATE SET holder = excluded.holder, until = excluded.until,
           token = excluded.token, version = excluded.version, claimed_at = excluded.claimed_at,
           renewed_at = excluded.renewed_at, last_holder = excluded.last_holder, handed_by = excluded.handed_by",
        &[
            &team.as_slice(),
            &project.as_slice(),
            &claim.ticket.as_slice(),
            &claim.holder.as_ref().map(|h| h.as_slice()),
            &claim.until,
            &(claim.token as i64),
            &(claim.version as i64),
            &claim.claimed_at,
            &claim.renewed_at,
            &claim.last_holder.as_ref().map(|h| h.as_slice()),
            &claim.handed_by.as_ref().map(|h| h.as_slice()),
        ],
    )
    .await?;
    Ok(())
}

const LEASE_COLUMNS: &str = "name, holder, until, token, claimed_at, renewed_at";

fn lease_row(r: &tokio_postgres::Row) -> Lease {
    Lease {
        name: r.get(0),
        holder: r
            .get::<_, Option<Vec<u8>>>(1)
            .and_then(|v| <Id>::try_from(v).ok()),
        until: r.get(2),
        token: r.get::<_, i64>(3) as u64,
        claimed_at: r.get(4),
        renewed_at: r.get(5),
    }
}

async fn lease_of(
    c: &impl tokio_postgres::GenericClient,
    team: &Id,
    name: &str,
) -> Result<Option<Lease>> {
    Ok(c.query_opt(
        &format!("SELECT {LEASE_COLUMNS} FROM team_leases WHERE team_id = $1 AND name = $2"),
        &[&team.as_slice(), &name],
    )
    .await?
    .map(|r| lease_row(&r)))
}

async fn put_lease(c: &impl tokio_postgres::GenericClient, team: &Id, lease: &Lease) -> Result<()> {
    c.execute(
        "INSERT INTO team_leases (team_id, name, holder, until, token, claimed_at, renewed_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7)
         ON CONFLICT (team_id, name) DO UPDATE SET holder = excluded.holder, until = excluded.until,
           token = excluded.token, claimed_at = excluded.claimed_at, renewed_at = excluded.renewed_at",
        &[
            &team.as_slice(),
            &lease.name,
            &lease.holder.as_ref().map(|h| h.as_slice()),
            &lease.until,
            &(lease.token as i64),
            &lease.claimed_at,
            &lease.renewed_at,
        ],
    )
    .await?;
    Ok(())
}

/// Whether a lease's holder still holds: a machine of the team, not revoked.
async fn lease_holder_ok(
    c: &impl tokio_postgres::GenericClient,
    team: &Id,
    holder: Option<Id>,
) -> Result<bool> {
    let Some(holder) = holder else {
        return Ok(true);
    };
    let row = c
        .query_opt(
            "SELECT role, revoked_at FROM members WHERE id = $1 AND team_id = $2",
            &[&holder.as_slice(), &team.as_slice()],
        )
        .await?
        .map(|r| (r.get::<_, String>(0), r.get::<_, Option<i64>>(1)));
    Ok(matches!(row, Some((role, None)) if Role::parse(&role) == Role::Service))
}

async fn access_of(
    c: &impl tokio_postgres::GenericClient,
    team: &Id,
    project: &Id,
) -> Result<Option<Access>> {
    Ok(c.query_opt(
        "SELECT everyone, devices FROM project_access WHERE team_id = $1 AND project_id = $2",
        &[&team.as_slice(), &project.as_slice()],
    )
    .await?
    .map(|r| Access::from_parts(r.get(0), &r.get::<_, Vec<u8>>(1))))
}

/// Whether a holder still holds: a device of the team not revoked, with access to the project.
async fn holder_ok(
    c: &impl tokio_postgres::GenericClient,
    team: &Id,
    project: &Id,
    holder: Option<Id>,
) -> Result<bool> {
    let Some(holder) = holder else {
        return Ok(true);
    };
    let revoked = c
        .query_opt(
            "SELECT revoked_at FROM members WHERE id = $1 AND team_id = $2",
            &[&holder.as_slice(), &team.as_slice()],
        )
        .await?
        .map(|r| r.get::<_, Option<i64>>(0));
    if !matches!(revoked, Some(None)) {
        return Ok(false);
    }
    Ok(access_of(c, team, project)
        .await?
        .is_none_or(|a| a.admits(&holder)))
}

/// Makes `project` known to the server at its first write of any sort (an entry, its access, a claim, a number),
/// counted in the team's projects (SR2-04): beyond them, an unknown project is refused. The team's row is locked by the
/// caller.
async fn register_project(
    c: &impl tokio_postgres::GenericClient,
    team: &Id,
    project: &Id,
    quotas: &Quotas,
) -> Result<()> {
    let known = c
        .query_opt(
            "SELECT 1 FROM projects WHERE team_id = $1 AND id = $2",
            &[&team.as_slice(), &project.as_slice()],
        )
        .await?
        .is_some();
    if known {
        return Ok(());
    }
    let n: i64 = c
        .query_one(
            "SELECT COUNT(*) FROM projects WHERE team_id = $1",
            &[&team.as_slice()],
        )
        .await?
        .get(0);
    if n >= quotas.projects as i64 {
        return Err(StoreError::TooMany("projects"));
    }
    c.execute(
        "INSERT INTO projects (team_id, id) VALUES ($1, $2)",
        &[&team.as_slice(), &project.as_slice()],
    )
    .await?;
    Ok(())
}

/// Counts `bytes` more in the team's quota (fewer when negative), refused beyond it (SR2-04). The team's row is locked
/// by the caller.
async fn charge(
    c: &impl tokio_postgres::GenericClient,
    team: &Id,
    bytes: i64,
    quotas: &Quotas,
) -> Result<()> {
    let stored: i64 = c
        .query_one(
            "SELECT stored FROM teams WHERE id = $1",
            &[&team.as_slice()],
        )
        .await?
        .get(0);
    if bytes > 0 && (stored + bytes) as u64 > quotas.team_bytes {
        return Err(StoreError::Quota);
    }
    c.execute(
        "UPDATE teams SET stored = GREATEST(stored + $2, 0) WHERE id = $1",
        &[&team.as_slice(), &bytes],
    )
    .await?;
    Ok(())
}

pub struct Postgres {
    client: Mutex<Client>,
    loaded: Loaded,
}

fn backend(e: impl std::fmt::Display) -> StoreError {
    StoreError::Backend(e.to_string())
}

impl From<tokio_postgres::Error> for StoreError {
    /// Its code alone, never its text (SR2-10): a `DETAIL` of PostgreSQL can quote the value of a key.
    fn from(e: tokio_postgres::Error) -> Self {
        StoreError::Backend(match e.code() {
            Some(code) => format!("postgres: SQLSTATE {}", code.code()),
            None if e.is_closed() => "postgres: the connection is closed".into(),
            None => "postgres: a client error".into(),
        })
    }
}

fn id_of(v: Vec<u8>) -> Result<Id> {
    v.try_into()
        .map_err(|_| backend("an id of the wrong length"))
}

fn to_device(r: &tokio_postgres::Row) -> Result<Device> {
    Ok(Device {
        id: id_of(r.get(0))?,
        team: id_of(r.get(1))?,
        public_key: r
            .get::<_, Vec<u8>>(2)
            .try_into()
            .map_err(|_| backend("a key of the wrong length"))?,
        role: Role::parse(r.get(3)),
        created_at: r.get(4),
        revoked_at: r.get(5),
        seen_at: r.get(6),
        account: id_of(r.get(7))?,
    })
}

const DEVICE_COLUMNS: &str = "id, team_id, public_key, role, created_at, revoked_at, seen_at, \
     (SELECT account_id FROM devices d WHERE d.id = members.id)";

const ACCOUNT_DEVICE_COLUMNS: &str =
    "id, account_id, public_key, created_at, revoked_at, seen_at, pending_until";

fn to_account_device(r: &tokio_postgres::Row) -> Result<AccountDevice> {
    Ok(AccountDevice {
        id: id_of(r.get(0))?,
        account: id_of(r.get(1))?,
        public_key: r
            .get::<_, Vec<u8>>(2)
            .try_into()
            .map_err(|_| backend("a key of the wrong length"))?,
        created_at: r.get(3),
        revoked_at: r.get(4),
        seen_at: r.get(5),
        pending_until: r.get(6),
    })
}

/// A new account and its first device, in the transaction of `c`.
async fn new_account(
    c: &impl tokio_postgres::GenericClient,
    public_key: &[u8; 32],
    now: i64,
) -> Result<AccountDevice> {
    if c.query_opt(
        "SELECT 1 FROM devices WHERE public_key = $1",
        &[&public_key.as_slice()],
    )
    .await?
    .is_some()
    {
        return Err(StoreError::KeyTaken);
    }
    let (account, id): (Id, Id) = (random(), random());
    c.execute(
        "INSERT INTO accounts (id, created_at) VALUES ($1, $2)",
        &[&account.as_slice(), &now],
    )
    .await?;
    c.execute(
        "INSERT INTO devices (id, account_id, public_key, created_at) VALUES ($1, $2, $3, $4)",
        &[
            &id.as_slice(),
            &account.as_slice(),
            &public_key.as_slice(),
            &now,
        ],
    )
    .await?;
    Ok(AccountDevice {
        id,
        account,
        public_key: *public_key,
        created_at: now,
        revoked_at: None,
        seen_at: None,
        pending_until: None,
    })
}

async fn end_tokens(tx: &tokio_postgres::Transaction<'_>, team: &Id, device: &Id) -> Result<()> {
    let sql = END_TOKENS.replace("{team}", "$1").replace("{device}", "$2");
    tx.execute(&sql, &[&team.as_slice(), &device.as_slice()])
        .await?;
    Ok(())
}

/// Ends the place of devices in a team: their memberships, the tokens they made as administrators and their open
/// invitations, and their place in the projects kept to some members (ESC-914). The team's row is locked by the caller.
async fn take_out(
    tx: &tokio_postgres::Transaction<'_>,
    team: &Id,
    gone: &[Leaving],
    now: i64,
) -> Result<()> {
    let invitations = END_INVITATIONS
        .replace("{team}", "$1")
        .replace("{device}", "$2");
    for leaving in gone {
        tx.execute(
            "UPDATE memberships SET revoked_at = COALESCE(revoked_at, $3) WHERE device_id = $1 AND team_id = $2",
            &[&leaving.device.as_slice(), &team.as_slice(), &now],
        )
        .await?;
        if leaving.admin {
            end_tokens(tx, team, &leaving.device).await?;
        }
        tx.execute(
            &invitations,
            &[&team.as_slice(), &leaving.device.as_slice()],
        )
        .await?;
    }
    let mut freed: i64 = 0;
    let lists = tx
        .query(
            "SELECT project_id, devices FROM project_access WHERE team_id = $1 AND LENGTH(devices) > 0",
            &[&team.as_slice()],
        )
        .await?;
    for row in lists {
        let (project, list): (Vec<u8>, Vec<u8>) = (row.get(0), row.get(1));
        let Some(left) = Access::bytes_without(&list, gone) else {
            continue;
        };
        freed += (list.len() - left.len()) as i64;
        tx.execute(
            "UPDATE project_access SET devices = $3 WHERE team_id = $1 AND project_id = $2",
            &[&team.as_slice(), &project, &left],
        )
        .await?;
    }
    if freed > 0 {
        tx.execute(
            "UPDATE teams SET stored = GREATEST(stored - $2, 0) WHERE id = $1",
            &[&team.as_slice(), &freed],
        )
        .await?;
    }
    Ok(())
}

async fn places(tx: &tokio_postgres::Transaction<'_>, team: &Id) -> Result<Vec<Place>> {
    let rows = tx
        .query(&PLACES.replace("{team}", "$1"), &[&team.as_slice()])
        .await?;
    rows.iter()
        .map(|r| {
            Ok(Place {
                device: id_of(r.get(0))?,
                account: id_of(r.get(1))?,
                role: Role::parse(r.get(2)),
                over: r.get::<_, Option<i64>>(3).is_some(),
                invited_by: r.get::<_, Option<Vec<u8>>>(4).map(id_of).transpose()?,
            })
        })
        .collect()
}

async fn member_of(
    c: &impl tokio_postgres::GenericClient,
    team: &Id,
    device: &Id,
) -> Result<Option<Device>> {
    c.query_opt(
        &format!("SELECT {DEVICE_COLUMNS} FROM members WHERE team_id = $1 AND id = $2"),
        &[&team.as_slice(), &device.as_slice()],
    )
    .await?
    .as_ref()
    .map(to_device)
    .transpose()
}

impl Postgres {
    /// Connects, and works in `schema` if one is given (made if missing).
    pub async fn connect(url: &str, schema: Option<&str>) -> Result<Self> {
        let (client, connection) = tokio_postgres::connect(url, NoTls).await?;
        tokio::spawn(async move {
            if let Err(e) = connection.await {
                tracing::error!("postgres connection: {e}");
            }
        });
        if let Some(schema) = schema {
            if schema.is_empty()
                || !schema
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_')
            {
                return Err(backend("a schema is letters, digits and _"));
            }
            client
                .batch_execute(&format!(
                    "CREATE SCHEMA IF NOT EXISTS {schema}; SET search_path TO {schema}"
                ))
                .await?;
        }
        Ok(Postgres {
            client: Mutex::new(client),
            loaded: Loaded::default(),
        })
    }

    /// Drops a schema (the tests' cleanup).
    pub async fn drop_schema(&self, schema: &str) -> Result<()> {
        if !schema
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_')
        {
            return Err(backend("a schema is letters, digits and _"));
        }
        self.client
            .lock()
            .await
            .batch_execute(&format!("DROP SCHEMA IF EXISTS {schema} CASCADE"))
            .await?;
        Ok(())
    }
}

fn entry_of(r: &tokio_postgres::Row) -> Entry {
    Entry {
        seq: r.get::<_, i64>(0) as u64,
        kind: Kind::from_code(r.get(1)),
        epoch: r.get::<_, Option<i64>>(2).map(|e| e as u64),
        device: r.get(3),
        at: r.get(4),
        payload: r.get(5),
    }
}

/// An entry added to a stream, in the transaction of `tx`: its number, its epoch, the quota, the fences.
async fn append_in(
    tx: &tokio_postgres::Transaction<'_>,
    team: &Id,
    stream: Stream,
    entry: NewEntry,
    quotas: &Quotas,
    page: Page,
    loaded: &Loaded,
) -> Result<(Entry, u64)> {
    let row = tx
        .query_one(
            "SELECT seq, commits, stored, reserved FROM teams WHERE id = $1 FOR UPDATE",
            &[&team.as_slice()],
        )
        .await?;
    let (seq, commits, stored): (i64, i64, i64) = (row.get(0), row.get(1), row.get(2));
    let team_reserved = row.get::<_, i64>(3) != 0;
    let size = entry.payload.len() as i64;
    if (stored + size) as u64 > quotas.bytes_for(&entry) {
        return Err(StoreError::Quota);
    }
    // A write in the name of a lease's holder (OE-2) passes under its current token alone, its lease not over.
    if let Some(fence) = &entry.lease {
        lease_fenced(
            lease_of(tx, team, &fence.name).await?,
            fence,
            entry.device,
            entry.at,
        )?;
    }
    let stands: u64;
    let out = match stream {
        Stream::Team => {
            let is_commit = entry.kind == Kind::Commit;
            if entry.kind == Kind::Void {
                let asked = entry.epoch.unwrap_or(u64::MAX);
                if commits == 0 || asked != commits as u64 - 1 {
                    return Err(StoreError::Void(
                        "it is not for the epoch of the last commit",
                    ));
                }
                let n = tx
                    .execute(
                        "UPDATE team_entries SET voided = 1
                         WHERE team_id = $1 AND kind = 1 AND epoch = $2 AND voided = 0",
                        &[&team.as_slice(), &(asked as i64)],
                    )
                    .await?;
                if n == 0 {
                    return Err(StoreError::Void("the last commit is declared null already"));
                }
            }
            if is_commit {
                let asked = entry.epoch.unwrap_or(u64::MAX);
                if asked == commits as u64 && team_reserved && !entry.by_admin {
                    return Err(StoreError::Reserved);
                }
                if asked != commits as u64 {
                    let from = tx
                        .query_opt(
                            "SELECT seq FROM team_entries WHERE team_id = $1 AND kind = 1 AND epoch = $2 AND voided = 0",
                            &[&team.as_slice(), &(asked.min(i64::MAX as u64) as i64)],
                        )
                        .await?
                        .map(|r| r.get::<_, i64>(0));
                    let preceding = match from {
                        Some(from) => {
                            read_entries(tx, team, stream, from as u64, page, loaded)
                                .await?
                                .0
                        }
                        None => Vec::new(),
                    };
                    return Err(StoreError::EpochTaken {
                        asked,
                        expected: commits as u64,
                        preceding,
                    });
                }
            }
            stands = commits as u64;
            let seq = seq + 1;
            let epoch = entry
                .epoch
                .filter(|_| entry.kind != Kind::Message)
                .map(|e| e as i64);
            tx.execute(
                "INSERT INTO team_entries (team_id, seq, kind, epoch, device_id, at, payload)
                 VALUES ($1, $2, $3, $4, $5, $6, $7)",
                &[
                    &team.as_slice(),
                    &seq,
                    &entry.kind.code(),
                    &epoch,
                    &entry.device.as_slice(),
                    &entry.at,
                    &entry.payload,
                ],
            )
            .await?;
            let (step, reserved): (i64, bool) = match entry.kind {
                Kind::Commit => (1, false),
                Kind::Void => (-1, true),
                Kind::Message => (0, team_reserved),
            };
            tx.execute(
                "UPDATE teams SET seq = $2, commits = commits + $3, stored = stored + $4, reserved = $5 WHERE id = $1",
                &[&team.as_slice(), &seq, &step, &size, &(reserved as i64)],
            )
            .await?;
            Entry {
                seq: seq as u64,
                kind: entry.kind,
                epoch: entry.epoch.filter(|_| entry.kind != Kind::Message),
                device: entry.device.to_vec(),
                at: entry.at,
                payload: entry.payload,
            }
        }
        Stream::Project(project) => {
            let current = tx
                .query_opt(
                    "SELECT seq, commits, reserved FROM projects WHERE team_id = $1 AND id = $2 FOR UPDATE",
                    &[&team.as_slice(), &project.as_slice()],
                )
                .await?
                .map(|r| (r.get::<_, i64>(0), r.get::<_, i64>(1), r.get::<_, i64>(2) != 0));
            let is_commit = entry.kind == Kind::Commit;
            // A holder's write passes under the claim's current token alone (TS-6); the team's row is locked.
            if let Some(fence) = &entry.fence {
                let claim = claim_of(tx, team, &project, &fence.ticket).await?;
                let moved = fenced(claim, fence, entry.device)?;
                put_claim(tx, team, &project, &moved).await?;
            }
            let project_commits = current.map_or(0, |c| c.1);
            stands = project_commits as u64;
            let reserved = current.is_some_and(|c| c.2);
            if entry.kind == Kind::Void {
                let asked = entry.epoch.unwrap_or(u64::MAX);
                if project_commits == 0 || asked != project_commits as u64 - 1 {
                    return Err(StoreError::Void(
                        "it is not for the epoch of the last commit",
                    ));
                }
                let n = tx
                    .execute(
                        "UPDATE project_entries SET voided = 1
                         WHERE team_id = $1 AND project_id = $2 AND kind = 1 AND epoch = $3 AND voided = 0",
                        &[&team.as_slice(), &project.as_slice(), &(asked as i64)],
                    )
                    .await?;
                if n == 0 {
                    return Err(StoreError::Void("the last commit is declared null already"));
                }
            }
            if is_commit {
                let asked = entry.epoch.unwrap_or(u64::MAX);
                if asked == project_commits as u64 && reserved && !entry.by_admin {
                    return Err(StoreError::Reserved);
                }
                if asked != project_commits as u64 {
                    let from = tx
                        .query_opt(
                            "SELECT seq FROM project_entries
                             WHERE team_id = $1 AND project_id = $2 AND kind = 1 AND epoch = $3 AND voided = 0",
                            &[&team.as_slice(), &project.as_slice(), &(asked.min(i64::MAX as u64) as i64)],
                        )
                        .await?
                        .map(|r| r.get::<_, i64>(0));
                    let preceding = match from {
                        Some(from) => {
                            read_entries(tx, team, stream, from as u64, page, loaded)
                                .await?
                                .0
                        }
                        None => Vec::new(),
                    };
                    return Err(StoreError::EpochTaken {
                        asked,
                        expected: project_commits as u64,
                        preceding,
                    });
                }
            }
            let current = match current.map(|c| c.0) {
                Some(s) => s,
                None => {
                    register_project(tx, team, &project, quotas).await?;
                    0
                }
            };
            let seq = current + 1;
            let epoch = entry.epoch.filter(|_| entry.kind != Kind::Message);
            tx.execute(
                "INSERT INTO project_entries (team_id, project_id, seq, kind, epoch, device_id, at, payload)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
                &[
                    &team.as_slice(),
                    &project.as_slice(),
                    &seq,
                    &entry.kind.code(),
                    &epoch.map(|e| e as i64),
                    &entry.device.as_slice(),
                    &entry.at,
                    &entry.payload,
                ],
            )
            .await?;
            let (step, reserved): (i64, bool) = match entry.kind {
                Kind::Commit => (1, false),
                Kind::Void => (-1, true),
                Kind::Message => (0, reserved),
            };
            tx.execute(
                "UPDATE projects SET seq = $3, commits = commits + $4, reserved = $5 WHERE team_id = $1 AND id = $2",
                &[&team.as_slice(), &project.as_slice(), &seq, &step, &(reserved as i64)],
            )
            .await?;
            tx.execute(
                "UPDATE teams SET stored = stored + $2 WHERE id = $1",
                &[&team.as_slice(), &size],
            )
            .await?;
            Entry {
                seq: seq as u64,
                kind: entry.kind,
                epoch,
                device: entry.device.to_vec(),
                at: entry.at,
                payload: entry.payload,
            }
        }
    };
    Ok(with_epoch(out, stands))
}

/// The condition that takes one stream, the team the first parameter, its project the last of `n`.
fn of_stream(project: Option<&Id>, n: usize) -> String {
    match project {
        None => "team_id = $1".into(),
        Some(_) => format!("team_id = $1 AND project_id = ${n}"),
    }
}

type Param<'a> = &'a (dyn tokio_postgres::types::ToSql + Sync);

/// The entries of a stream from the number `from` on, a page at most, and whether more follow: their sizes are read
/// first (PostgreSQL gives them without the bytes), then the entries the page takes and no other.
async fn read_entries(
    c: &impl tokio_postgres::GenericClient,
    team: &Id,
    stream: Stream,
    from: u64,
    page: Page,
    loaded: &Loaded,
) -> Result<(Vec<Entry>, bool)> {
    let (table, project) = stream.place();
    let (team_id, project_id) = (team.as_slice(), project.map(|p| p.as_slice()));
    let (from, limit) = (from.min(i64::MAX as u64) as i64, page.entries as i64 + 1);
    let mut of: Vec<Param> = vec![&team_id, &from, &limit];
    of.extend(project_id.as_ref().map(|p| p as Param));
    let rows = c
        .query(
            &format!(
                "SELECT seq, octet_length(payload)::BIGINT FROM {table}
                 WHERE {} AND seq >= $2 ORDER BY seq LIMIT $3",
                of_stream(project, 4)
            ),
            &of,
        )
        .await?;
    let sizes: Vec<i64> = rows.iter().map(|r| r.get(1)).collect();
    let (fit, more) = page_of(&sizes, page);
    let Some(last) = fit.checked_sub(1) else {
        return Ok((Vec::new(), more));
    };
    let (first, last) = (rows[0].get(0), rows[last].get(0));
    let entries = entries_between(c, team, stream, first, last, i64::MAX, loaded).await?;
    Ok((entries, more))
}

/// The entries of a stream from the number `first` to `last`, without those larger than `max`.
async fn entries_between(
    c: &impl tokio_postgres::GenericClient,
    team: &Id,
    stream: Stream,
    first: i64,
    last: i64,
    max: i64,
    loaded: &Loaded,
) -> Result<Vec<Entry>> {
    let (table, project) = stream.place();
    let (team_id, project_id) = (team.as_slice(), project.map(|p| p.as_slice()));
    let mut of: Vec<Param> = vec![&team_id, &first, &last, &max];
    of.extend(project_id.as_ref().map(|p| p as Param));
    let rows = c
        .query(
            &format!(
                "SELECT seq, kind, epoch, device_id, at, payload FROM {table}
                 WHERE {} AND seq BETWEEN $2 AND $3 AND octet_length(payload)::BIGINT <= $4 ORDER BY seq",
                of_stream(project, 5)
            ),
            &of,
        )
        .await?;
    let entries: Vec<Entry> = rows.iter().map(entry_of).collect();
    loaded.add(entries.iter().map(|e| e.payload.len()).sum());
    Ok(entries)
}

#[async_trait]
impl Store for Postgres {
    async fn migrate(&self) -> Result<()> {
        let client = self.client.lock().await;
        // A base of protocol 1 is never changed in place (`docs/TEAM-MULTI.md` §11): its teams are exported, and the
        // server of protocol 2 starts on an empty volume. The schema of the search path (a test's own, or the base's).
        let old = client
            .query_one(
                "SELECT EXISTS (SELECT 1 FROM information_schema.columns
                   WHERE table_schema = current_schema() AND table_name = 'devices' AND column_name = 'team_id')",
                &[],
            )
            .await?
            .get::<_, bool>(0);
        if old {
            return Err(StoreError::OldBase);
        }
        client.batch_execute(SCHEMA).await?;
        client
            .batch_execute(
                &SERVER_SCHEMA
                    .replace("{BLOB}", "BYTEA")
                    .replace("{INT}", "BIGINT"),
            )
            .await?;
        // Added to a base of protocol 2 made before: a team suspended by the operator, and its own quota (MT-2); since
        // when an account is empty, and the bytes of a code counted in the quota (MT-9); who made a token; a device that
        // waits for its admission, and the token it entered with (ESC-909); whose invitation a token is, and by whose a
        // member came (ESC-914); the epoch a member came at, and whether by a recovery (ESC-917). One batch, one transaction.
        client
            .batch_execute(&format!(
                "ALTER TABLE teams ADD COLUMN IF NOT EXISTS suspended_at BIGINT;
                 ALTER TABLE teams ADD COLUMN IF NOT EXISTS quota BIGINT;
                 ALTER TABLE accounts ADD COLUMN IF NOT EXISTS idle_since BIGINT;
                 ALTER TABLE team_codes ADD COLUMN IF NOT EXISTS bytes BIGINT NOT NULL DEFAULT 0;
                 ALTER TABLE tokens ADD COLUMN IF NOT EXISTS created_by BYTEA;
                 ALTER TABLE tokens ADD COLUMN IF NOT EXISTS asked_by BYTEA;
                 ALTER TABLE memberships ADD COLUMN IF NOT EXISTS invited_by BYTEA;
                 ALTER TABLE memberships ADD COLUMN IF NOT EXISTS entered_epoch BIGINT;
                 ALTER TABLE memberships ADD COLUMN IF NOT EXISTS recovery BIGINT;
                 ALTER TABLE devices ADD COLUMN IF NOT EXISTS pending_until BIGINT;
                 ALTER TABLE devices ADD COLUMN IF NOT EXISTS grant_hash BYTEA;
                 {COUNT_CODES}"
            ))
            .await?;
        Ok(())
    }

    async fn ping(&self) -> Result<()> {
        self.client.lock().await.simple_query("SELECT 1").await?;
        Ok(())
    }

    async fn add_token(
        &self,
        hash: [u8; 32],
        kind: TokenKind,
        team: Option<Id>,
        by: Option<Maker>,
        expires_at: Option<i64>,
        now: i64,
    ) -> Result<()> {
        let kind: i64 = kind.code();
        let mut client = self.client.lock().await;
        let tx = client.transaction().await?;
        if let Some(maker) = &by {
            let team = team.as_ref().ok_or(StoreError::NotAdmin)?;
            // The team's row, locked: a role that ends counts before the token, or after it and ends it.
            lock_team(&tx, team).await?;
            let sql = IS_ADMIN.replace("{team}", "$1").replace("{device}", "$2");
            if tx
                .query_opt(&sql, &[&team.as_slice(), &maker.by.as_slice()])
                .await?
                .is_none()
            {
                return Err(StoreError::NotAdmin);
            }
            if let Some(asked) = &maker.asked {
                let asker = member_of(&tx, team, asked).await?;
                if asker.is_none_or(|m| m.revoked_at.is_some()) {
                    return Err(StoreError::AskerGone);
                }
            }
        }
        let team = team.map(|t| t.to_vec());
        let asked = by.and_then(|m| m.asked).map(|d| d.to_vec());
        let by = by.map(|m| m.by.to_vec());
        tx.execute(
            "INSERT INTO tokens (hash, kind, team_id, created_at, expires_at, created_by, asked_by)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
            &[
                &hash.as_slice(),
                &kind,
                &team,
                &now,
                &expires_at,
                &by,
                &asked,
            ],
        )
        .await?;
        tx.commit().await?;
        Ok(())
    }

    async fn tokens(&self, team: Id, now: i64) -> Result<Vec<TokenRow>> {
        let sql = LIVE_TOKENS.replace("{team}", "$1").replace("{now}", "$2");
        let rows = self
            .client
            .lock()
            .await
            .query(&sql, &[&team.as_slice(), &now])
            .await?;
        rows.iter()
            .map(|r| {
                Ok(TokenRow {
                    hash: r
                        .get::<_, Vec<u8>>(0)
                        .try_into()
                        .map_err(|_| backend("a hash of the wrong length"))?,
                    by: r.get::<_, Option<Vec<u8>>>(1).map(id_of).transpose()?,
                    created_at: r.get(2),
                    expires_at: r.get(3),
                })
            })
            .collect()
    }

    async fn cancel_token(&self, team: Id, hash: [u8; 32]) -> Result<bool> {
        let n = self
            .client
            .lock()
            .await
            .execute(
                "DELETE FROM tokens WHERE hash = $1 AND team_id = $2 AND kind = 1 AND used_at IS NULL",
                &[&hash.as_slice(), &team.as_slice()],
            )
            .await?;
        Ok(n > 0)
    }

    async fn enroll(
        &self,
        hash: [u8; 32],
        who: Enrollee,
        now: i64,
        quotas: Quotas,
    ) -> Result<(Device, TokenKind)> {
        let mut client = self.client.lock().await;
        let tx = client.transaction().await?;
        let Some(token) = tx
            .query_opt(
                "SELECT kind, team_id, expires_at, used_at, created_at, COALESCE(asked_by, created_by)
                 FROM tokens WHERE hash = $1 FOR UPDATE",
                &[&hash.as_slice()],
            )
            .await?
        else {
            return Err(StoreError::BadToken);
        };
        let kind: i64 = token.get(0);
        let team: Option<Vec<u8>> = token.get(1);
        let expires_at: Option<i64> = token.get(2);
        let used_at: Option<i64> = token.get(3);
        let invited_by: Option<Vec<u8>> = token.get(5);
        if used_at.is_some() {
            tx.execute(
                "UPDATE tokens SET reused_at = $2 WHERE hash = $1",
                &[&hash.as_slice(), &now],
            )
            .await?;
            tx.commit().await?;
            return Err(StoreError::TokenUsed(
                team.as_deref().and_then(|t| t.try_into().ok()),
            ));
        }
        if expires_at.is_some_and(|e| e <= now) {
            tx.execute("DELETE FROM tokens WHERE hash = $1", &[&hash.as_slice()])
                .await?;
            tx.commit().await?;
            return Err(StoreError::BadToken);
        }
        let team = id_of(team.ok_or(StoreError::BadToken)?)?;
        let kind = TokenKind::from_code(kind);
        // The team's row, locked: two enrolments count one after the other.
        tx.query_one(
            "SELECT 1 FROM teams WHERE id = $1 FOR UPDATE",
            &[&team.as_slice()],
        )
        .await?;
        let device = match who {
            Enrollee::New(key) => new_account(&tx, &key, now).await?.id,
            Enrollee::Signed(id) => id,
        };
        let before = member_of(&tx, &team, &device).await?;
        let account_out: Option<i64> = tx
            .query_opt(
                &ACCOUNT_OUT
                    .replace("{team}", "$1")
                    .replace("{device}", "$2"),
                &[&team.as_slice(), &device.as_slice()],
            )
            .await?
            .and_then(|r| r.get(0));
        if kept_out(before.as_ref(), account_out, kind, token.get(4)) {
            return Err(StoreError::BadToken);
        }
        let role = match before {
            // A member already: it keeps its role (a recovery token still names it an administrator).
            Some(m) if m.revoked_at.is_none() => {
                if kind == TokenKind::Recovery {
                    Role::Admin
                } else {
                    m.role
                }
            }
            _ => {
                // The revoked members are kept for the history, out of the count (SR2-12).
                let count: i64 = tx
                    .query_one(
                        "SELECT COUNT(*) FROM members WHERE team_id = $1 AND revoked_at IS NULL",
                        &[&team.as_slice()],
                    )
                    .await?
                    .get(0);
                if count >= quotas.devices as i64 {
                    return Err(StoreError::TooMany("devices"));
                }
                if kind == TokenKind::Recovery {
                    Role::Admin
                } else {
                    Role::Member
                }
            }
        };
        tx.execute(
            &enter_sql(),
            &[
                &team.as_slice(),
                &device.as_slice(),
                &role.as_str(),
                &now,
                &invited_by,
                &((kind == TokenKind::Recovery) as i64),
            ],
        )
        .await?;
        // Kept used, not deleted: a second use is told apart from an unknown token.
        tx.execute(
            "UPDATE tokens SET used_at = $2 WHERE hash = $1",
            &[&hash.as_slice(), &now],
        )
        .await?;
        let member = member_of(&tx, &team, &device)
            .await?
            .ok_or_else(|| backend("a membership just made"))?;
        tx.commit().await?;
        Ok((member, kind))
    }

    async fn create_account(&self, public_key: [u8; 32], now: i64) -> Result<AccountDevice> {
        let mut client = self.client.lock().await;
        let tx = client.transaction().await?;
        let device = new_account(&tx, &public_key, now).await?;
        tx.commit().await?;
        Ok(device)
    }

    async fn create_team(&self, team: Id, admin: Id, now: i64) -> Result<()> {
        let mut client = self.client.lock().await;
        let tx = client.transaction().await?;
        if tx
            .query_opt("SELECT 1 FROM teams WHERE id = $1", &[&team.as_slice()])
            .await?
            .is_some()
        {
            return Err(StoreError::Exists);
        }
        tx.execute(
            "INSERT INTO teams (id, created_at, created_by) VALUES ($1, $2, (SELECT account_id FROM devices WHERE id = $3))",
            &[&team.as_slice(), &now, &admin.as_slice()],
        )
        .await?;
        tx.execute(
            "INSERT INTO memberships (team_id, device_id, role, created_at) VALUES ($1, $2, 'admin', $3)",
            &[&team.as_slice(), &admin.as_slice(), &now],
        )
        .await?;
        tx.commit().await?;
        Ok(())
    }

    async fn team_exists(&self, team: Id) -> Result<bool> {
        Ok(self
            .client
            .lock()
            .await
            .query_opt("SELECT 1 FROM teams WHERE id = $1", &[&team.as_slice()])
            .await?
            .is_some())
    }

    async fn device(&self, id: Id) -> Result<Option<AccountDevice>> {
        let row = self
            .client
            .lock()
            .await
            .query_opt(
                &format!("SELECT {ACCOUNT_DEVICE_COLUMNS} FROM devices WHERE id = $1"),
                &[&id.as_slice()],
            )
            .await?;
        row.as_ref().map(to_account_device).transpose()
    }

    async fn account_devices(&self, account: Id) -> Result<Vec<AccountDevice>> {
        let rows = self
            .client
            .lock()
            .await
            .query(
                &format!(
                    "SELECT {ACCOUNT_DEVICE_COLUMNS} FROM devices WHERE account_id = $1 ORDER BY created_at, id"
                ),
                &[&account.as_slice()],
            )
            .await?;
        rows.iter().map(to_account_device).collect()
    }

    async fn member(&self, team: Id, device: Id) -> Result<Option<Device>> {
        member_of(&*self.client.lock().await, &team, &device).await
    }

    async fn memberships(&self, device: Id) -> Result<Vec<Membership>> {
        let rows = self
            .client
            .lock()
            .await
            .query(
                "SELECT team_id, role FROM members WHERE id = $1 AND revoked_at IS NULL ORDER BY created_at, team_id",
                &[&device.as_slice()],
            )
            .await?;
        rows.iter()
            .map(|r| {
                Ok(Membership {
                    team: id_of(r.get(0))?,
                    role: Role::parse(r.get(1)),
                })
            })
            .collect()
    }

    async fn devices(&self, team: Id) -> Result<Vec<Device>> {
        let rows = self
            .client
            .lock()
            .await
            .query(
                &format!("SELECT {DEVICE_COLUMNS} FROM members WHERE team_id = $1 ORDER BY created_at, id"),
                &[&team.as_slice()],
            )
            .await?;
        rows.iter().map(to_device).collect()
    }

    async fn revoke(&self, team: Id, device: Id, now: i64) -> Result<bool> {
        let mut client = self.client.lock().await;
        let tx = client.transaction().await?;
        // The team's row, locked: two revocations count one after the other.
        lock_team(&tx, &team).await?;
        let found = revoke_in(&tx, &team, device, now).await?;
        tx.commit().await?;
        Ok(found)
    }

    async fn entries(&self, team: Id) -> Result<Vec<Entered>> {
        let rows = self
            .client
            .lock()
            .await
            .query(&ENTRIES.replace("{team}", "$1"), &[&team.as_slice()])
            .await?;
        rows.iter()
            .map(|r| {
                Ok(Entered {
                    device: id_of(r.get(0))?,
                    entry: EntryOf {
                        epoch: r.get::<_, Option<i64>>(1).unwrap_or(0) as u64,
                        since: r.get(2),
                    },
                    by: r.get::<_, Option<Vec<u8>>>(3).map(id_of).transpose()?,
                    recovery: r.get::<_, Option<i64>>(4).unwrap_or(0) != 0,
                    waits: r.get::<_, Option<i64>>(5).is_some(),
                })
            })
            .collect()
    }

    async fn revoke_entry(
        &self,
        team: Id,
        by: Id,
        device: Id,
        entry: EntryOf,
        now: i64,
    ) -> Result<bool> {
        let mut client = self.client.lock().await;
        let tx = client.transaction().await?;
        lock_team(&tx, &team).await?;
        is_admin(&tx, &team, &by).await?;
        let there = tx
            .query_opt(
                &THAT_ENTRY
                    .replace("{team}", "$1")
                    .replace("{device}", "$2")
                    .replace("{epoch}", "$3")
                    .replace("{since}", "$4"),
                &[
                    &team.as_slice(),
                    &device.as_slice(),
                    &(entry.epoch as i64),
                    &entry.since,
                ],
            )
            .await?;
        if there.is_none() {
            return Err(StoreError::EnteredAgain);
        }
        let found = revoke_in(&tx, &team, device, now).await?;
        tx.commit().await?;
        Ok(found)
    }

    async fn add_account_device(
        &self,
        account: Id,
        public_key: [u8; 32],
        teams: Vec<Id>,
        waiting: Waiting,
        now: i64,
        quotas: Quotas,
    ) -> Result<AccountDevice> {
        let mut client = self.client.lock().await;
        let tx = client.transaction().await?;
        if tx
            .query_opt(
                "SELECT 1 FROM devices WHERE public_key = $1",
                &[&public_key.as_slice()],
            )
            .await?
            .is_some()
        {
            return Err(StoreError::KeyTaken);
        }
        let id: Id = random();
        tx.execute(
            "INSERT INTO devices (id, account_id, public_key, created_at, pending_until, grant_hash)
             VALUES ($1, $2, $3, $4, $5, $6)",
            &[
                &id.as_slice(),
                &account.as_slice(),
                &public_key.as_slice(),
                &now,
                &waiting.until,
                &waiting.grant.as_slice(),
            ],
        )
        .await?;
        for team in &teams {
            // The team's row, locked: two enrolments count one after the other.
            tx.query_one(
                "SELECT 1 FROM teams WHERE id = $1 FOR UPDATE",
                &[&team.as_slice()],
            )
            .await?;
            let opener = member_of(&tx, team, &waiting.by).await?;
            if opener.is_none_or(|m| m.revoked_at.is_some()) {
                continue;
            }
            let count: i64 = tx
                .query_one(
                    "SELECT COUNT(*) FROM members WHERE team_id = $1 AND revoked_at IS NULL",
                    &[&team.as_slice()],
                )
                .await?
                .get(0);
            if count >= quotas.devices as i64 {
                return Err(StoreError::TooMany("devices"));
            }
            tx.execute(
                &enter_sql(),
                &[
                    &team.as_slice(),
                    &id.as_slice(),
                    &Role::Member.as_str(),
                    &now,
                    &Some(waiting.by.to_vec()),
                    &0i64,
                ],
            )
            .await?;
        }
        tx.commit().await?;
        Ok(AccountDevice {
            id,
            account,
            public_key,
            created_at: now,
            revoked_at: None,
            seen_at: None,
            pending_until: Some(waiting.until),
        })
    }

    async fn device_of_grant(&self, account: Id, grant: [u8; 32]) -> Result<Option<AccountDevice>> {
        let row = self
            .client
            .lock()
            .await
            .query_opt(
                &format!(
                    "SELECT {ACCOUNT_DEVICE_COLUMNS} FROM devices WHERE account_id = $1 AND grant_hash = $2"
                ),
                &[&account.as_slice(), &grant.as_slice()],
            )
            .await?;
        row.as_ref().map(to_account_device).transpose()
    }

    async fn admit_account_device(
        &self,
        account: Id,
        by: Id,
        grant: [u8; 32],
        now: i64,
    ) -> Result<Option<Vec<Membership>>> {
        let mut client = self.client.lock().await;
        let tx = client.transaction().await?;
        let Some(row) = tx
            .query_opt(
                "SELECT id FROM devices WHERE account_id = $1 AND grant_hash = $2
                 AND revoked_at IS NULL AND pending_until > $3 FOR UPDATE",
                &[&account.as_slice(), &grant.as_slice(), &now],
            )
            .await?
        else {
            return Ok(None);
        };
        let device = id_of(row.get(0))?;
        tx.execute(
            &with_the_roles_of("$1", "$2"),
            &[&device.as_slice(), &by.as_slice()],
        )
        .await?;
        tx.execute(
            "UPDATE devices SET pending_until = NULL WHERE id = $1",
            &[&device.as_slice()],
        )
        .await?;
        let rows = tx
            .query(
                "SELECT team_id, role FROM members WHERE id = $1 AND revoked_at IS NULL ORDER BY team_id",
                &[&device.as_slice()],
            )
            .await?;
        let mut teams = Vec::new();
        for row in rows {
            let role: String = row.get(1);
            teams.push(Membership {
                team: id_of(row.get(0))?,
                role: Role::parse(&role),
            });
        }
        tx.commit().await?;
        Ok(Some(teams))
    }

    async fn waiting_over(&self, now: i64) -> Result<Vec<AccountDevice>> {
        let rows = self
            .client
            .lock()
            .await
            .query(
                &format!(
                    "SELECT {ACCOUNT_DEVICE_COLUMNS} FROM devices WHERE pending_until <= $1 AND revoked_at IS NULL"
                ),
                &[&now],
            )
            .await?;
        rows.iter().map(to_account_device).collect()
    }

    async fn revoke_account_device(
        &self,
        account: Id,
        device: Id,
        now: i64,
    ) -> Result<Option<Vec<Id>>> {
        let mut client = self.client.lock().await;
        let tx = client.transaction().await?;
        if tx
            .query_opt(
                "SELECT 1 FROM devices WHERE id = $1 AND account_id = $2 AND revoked_at IS NULL FOR UPDATE",
                &[&device.as_slice(), &account.as_slice()],
            )
            .await?
            .is_none()
        {
            return Ok(None);
        }
        let rows = tx
            .query(
                "SELECT team_id, role FROM members WHERE id = $1 AND revoked_at IS NULL ORDER BY team_id",
                &[&device.as_slice()],
            )
            .await?;
        let mut teams = Vec::new();
        for row in rows {
            let team = id_of(row.get(0))?;
            let role: String = row.get(1);
            teams.push((team, Role::parse(&role)));
        }
        // No team loses its last administrator on the server (SR2-13): another is named first.
        for (team, role) in &teams {
            tx.query_opt(
                "SELECT 1 FROM teams WHERE id = $1 FOR UPDATE",
                &[&team.as_slice()],
            )
            .await?;
            if *role == Role::Admin {
                let admins: i64 = tx
                    .query_one(
                        "SELECT COUNT(*) FROM members WHERE team_id = $1 AND role = 'admin' AND revoked_at IS NULL",
                        &[&team.as_slice()],
                    )
                    .await?
                    .get(0);
                if admins <= 1 {
                    return Err(StoreError::LastAdmin);
                }
            }
        }
        for (team, role) in &teams {
            let admin = *role == Role::Admin;
            take_out(&tx, team, &[Leaving { device, admin }], now).await?;
        }
        tx.execute(
            "UPDATE devices SET revoked_at = $2 WHERE id = $1",
            &[&device.as_slice(), &now],
        )
        .await?;
        tx.commit().await?;
        Ok(Some(teams.into_iter().map(|(t, _)| t).collect()))
    }

    async fn seen(&self, device: Id, day: i64) -> Result<()> {
        self.client
            .lock()
            .await
            .execute(
                "UPDATE devices SET seen_at = $2 WHERE id = $1 AND (seen_at IS NULL OR seen_at < $2)",
                &[&device.as_slice(), &day],
            )
            .await?;
        Ok(())
    }

    async fn set_role(&self, team: Id, device: Id, role: Role) -> Result<bool> {
        let mut client = self.client.lock().await;
        let tx = client.transaction().await?;
        // The team's row, locked: two changes of role count one after the other.
        tx.query_opt(
            "SELECT 1 FROM teams WHERE id = $1 FOR UPDATE",
            &[&team.as_slice()],
        )
        .await?;
        let Some(row) = tx
            .query_opt(
                "SELECT role, revoked_at FROM members WHERE id = $1 AND team_id = $2",
                &[&device.as_slice(), &team.as_slice()],
            )
            .await?
        else {
            return Ok(false);
        };
        let current: String = row.get(0);
        let revoked: Option<i64> = row.get(1);
        if Role::parse(&current) == Role::Admin && role != Role::Admin && revoked.is_none() {
            let admins: i64 = tx
                .query_one(
                    "SELECT COUNT(*) FROM members WHERE team_id = $1 AND role = 'admin' AND revoked_at IS NULL",
                    &[&team.as_slice()],
                )
                .await?
                .get(0);
            if admins <= 1 {
                return Err(StoreError::LastAdmin);
            }
        }
        tx.execute(
            "UPDATE memberships SET role = $3 WHERE device_id = $1 AND team_id = $2",
            &[&device.as_slice(), &team.as_slice(), &role.as_str()],
        )
        .await?;
        if Role::parse(&current) == Role::Admin && role != Role::Admin {
            end_tokens(&tx, &team, &device).await?;
        }
        tx.commit().await?;
        Ok(true)
    }

    async fn token_alerts(&self, team: Id) -> Result<Vec<TokenAlert>> {
        let rows = self
            .client
            .lock()
            .await
            .query(
                "SELECT hash, used_at, reused_at FROM tokens WHERE team_id = $1 AND reused_at IS NOT NULL ORDER BY reused_at",
                &[&team.as_slice()],
            )
            .await?;
        rows.iter()
            .map(|r| {
                let hash: Vec<u8> = r.get(0);
                Ok(TokenAlert {
                    hash: hash
                        .try_into()
                        .map_err(|_| StoreError::Backend("a hash of the wrong length".into()))?,
                    used_at: r.get(1),
                    reused_at: r.get(2),
                })
            })
            .collect()
    }

    async fn sweep_tokens(&self, now: i64) -> Result<()> {
        self.client
            .lock()
            .await
            .execute(
                "DELETE FROM tokens WHERE expires_at IS NOT NULL AND expires_at + 604800 <= $1",
                &[&now],
            )
            .await?;
        Ok(())
    }

    async fn append(
        &self,
        team: Id,
        stream: Stream,
        entry: NewEntry,
        quotas: Quotas,
        page: Page,
    ) -> Result<(Entry, u64)> {
        let mut client = self.client.lock().await;
        let tx = client.transaction().await?;
        let out = append_in(&tx, &team, stream, entry, &quotas, page, &self.loaded).await?;
        tx.commit().await?;
        Ok(out)
    }

    fn entry_bytes_read(&self) -> u64 {
        self.loaded.bytes()
    }

    async fn drop_entry(
        &self,
        team: Id,
        stream: Stream,
        seq: u64,
        operator: String,
        now: i64,
    ) -> Result<Option<Dropped>> {
        let mut client = self.client.lock().await;
        let tx = client.transaction().await?;
        let Some(team_commits) = tx
            .query_opt(
                "SELECT commits FROM teams WHERE id = $1 FOR UPDATE",
                &[&team.as_slice()],
            )
            .await?
            .map(|r| r.get::<_, i64>(0))
        else {
            return Err(StoreError::Drop("the base holds no such team"));
        };
        let page = Page {
            entries: 1,
            bytes: usize::MAX,
        };
        let Some(entry) = read_entries(&tx, &team, stream, seq, page, &self.loaded)
            .await?
            .0
            .into_iter()
            .next()
            .filter(|e| e.seq == seq)
        else {
            return Ok(None);
        };
        let is_commit = entry.kind == Kind::Commit;
        let project = match stream {
            Stream::Team => None,
            Stream::Project(p) => Some(p),
        };
        // A void and the commit it declared null stay together (SR2-02): the devices read on past them already.
        if entry.kind == Kind::Void {
            return Err(StoreError::Drop(
                "a void stays: the devices read on past it already",
            ));
        }
        if is_commit {
            let voided: i64 = match project {
                None => tx
                    .query_one(
                        "SELECT voided FROM team_entries WHERE team_id = $1 AND seq = $2",
                        &[&team.as_slice(), &(seq as i64)],
                    )
                    .await?
                    .get(0),
                Some(p) => tx
                    .query_one(
                        "SELECT voided FROM project_entries WHERE team_id = $1 AND project_id = $2 AND seq = $3",
                        &[&team.as_slice(), &p.as_slice(), &(seq as i64)],
                    )
                    .await?
                    .get(0),
            };
            if voided != 0 {
                return Err(StoreError::Drop(
                    "a commit declared null stays: the devices read on past it already",
                ));
            }
            let stream_commits = match project {
                None => team_commits,
                Some(p) => tx
                    .query_one(
                        "SELECT commits FROM projects WHERE team_id = $1 AND id = $2 FOR UPDATE",
                        &[&team.as_slice(), &p.as_slice()],
                    )
                    .await?
                    .get::<_, i64>(0),
            };
            if entry.epoch.map(|e| e as i64 + 1) != Some(stream_commits) {
                return Err(StoreError::Drop(
                    "a later commit follows this one: remove the later ones first",
                ));
            }
        }
        let size = entry.payload.len() as i64;
        let commit = is_commit as i64;
        match project {
            None => {
                tx.execute(
                    "DELETE FROM team_entries WHERE team_id = $1 AND seq = $2",
                    &[&team.as_slice(), &(seq as i64)],
                )
                .await?;
                tx.execute(
                    "UPDATE teams SET commits = commits - $2 WHERE id = $1",
                    &[&team.as_slice(), &commit],
                )
                .await?;
            }
            Some(p) => {
                tx.execute(
                    "DELETE FROM project_entries WHERE team_id = $1 AND project_id = $2 AND seq = $3",
                    &[&team.as_slice(), &p.as_slice(), &(seq as i64)],
                )
                .await?;
                tx.execute(
                    "UPDATE projects SET commits = commits - $3 WHERE team_id = $1 AND id = $2",
                    &[&team.as_slice(), &p.as_slice(), &commit],
                )
                .await?;
            }
        }
        tx.execute(
            "UPDATE teams SET stored = GREATEST(stored - $2, 0) WHERE id = $1",
            &[&team.as_slice(), &size],
        )
        .await?;
        let dropped = Dropped {
            project,
            seq,
            kind: entry.kind,
            epoch: entry.epoch,
            device: id_of(entry.device.clone())?,
            written_at: entry.at,
            size: size as u64,
            digest: entry_digest(&entry),
            operator,
            at: now,
        };
        let project_bytes = dropped.project.map(|p| p.to_vec());
        tx.execute(
            "INSERT INTO dropped_entries
             (team_id, project_id, seq, kind, epoch, device_id, written_at, size, digest, operator, at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
            &[
                &team.as_slice(),
                &project_bytes,
                &(seq as i64),
                &dropped.kind.code(),
                &dropped.epoch.map(|e| e as i64),
                &dropped.device.as_slice(),
                &dropped.written_at,
                &size,
                &dropped.digest.as_slice(),
                &dropped.operator,
                &now,
            ],
        )
        .await?;
        tx.commit().await?;
        Ok(Some(dropped))
    }

    async fn dropped(&self, team: Id) -> Result<Vec<Dropped>> {
        let rows = self
            .client
            .lock()
            .await
            .query(
                "SELECT project_id, seq, kind, epoch, device_id, written_at, size, digest, operator, at
                 FROM dropped_entries WHERE team_id = $1 ORDER BY at, id",
                &[&team.as_slice()],
            )
            .await?;
        rows.iter()
            .map(|r| {
                Ok(Dropped {
                    project: r.get::<_, Option<Vec<u8>>>(0).map(id_of).transpose()?,
                    seq: r.get::<_, i64>(1) as u64,
                    kind: Kind::from_code(r.get(2)),
                    epoch: r.get::<_, Option<i64>>(3).map(|e| e as u64),
                    device: id_of(r.get(4))?,
                    written_at: r.get(5),
                    size: r.get::<_, i64>(6) as u64,
                    digest: r
                        .get::<_, Vec<u8>>(7)
                        .try_into()
                        .map_err(|_| backend("a digest of the wrong length"))?,
                    operator: r.get(8),
                    at: r.get(9),
                })
            })
            .collect()
    }

    async fn put_snapshot(
        &self,
        team: Id,
        project: Id,
        snapshot: Snapshot,
        quotas: Quotas,
    ) -> Result<()> {
        let mut client = self.client.lock().await;
        let tx = client.transaction().await?;
        let stored: i64 = tx
            .query_one(
                "SELECT stored FROM teams WHERE id = $1 FOR UPDATE",
                &[&team.as_slice()],
            )
            .await?
            .get(0);
        let seq = tx
            .query_opt(
                "SELECT seq FROM projects WHERE team_id = $1 AND id = $2 FOR UPDATE",
                &[&team.as_slice(), &project.as_slice()],
            )
            .await?
            .map(|r| r.get::<_, i64>(0));
        if seq.is_none_or(|s| (s as u64) < snapshot.upto) || snapshot.upto == 0 {
            return Err(StoreError::Snapshot("beyond the project's stream"));
        }
        let last: Option<i64> = tx
            .query_one(
                "SELECT MAX(upto) FROM snapshots WHERE team_id = $1 AND project_id = $2",
                &[&team.as_slice(), &project.as_slice()],
            )
            .await?
            .get(0);
        if last.is_some_and(|upto| upto as u64 >= snapshot.upto) {
            return Err(StoreError::Snapshot("not after the one kept"));
        }
        let size = snapshot.payload.len() as i64;
        if (stored + size) as u64 > quotas.team_bytes {
            return Err(StoreError::Quota);
        }
        tx.execute(
            "INSERT INTO snapshots (team_id, project_id, upto, device_id, at, payload) VALUES ($1, $2, $3, $4, $5, $6)",
            &[
                &team.as_slice(),
                &project.as_slice(),
                &(snapshot.upto as i64),
                &snapshot.device.as_slice(),
                &snapshot.at,
                &snapshot.payload,
            ],
        )
        .await?;
        tx.execute(
            "UPDATE teams SET stored = stored + $2 WHERE id = $1",
            &[&team.as_slice(), &size],
        )
        .await?;
        tx.commit().await?;
        Ok(())
    }

    async fn snapshot(
        &self,
        team: Id,
        project: Id,
        before: Option<u64>,
    ) -> Result<Option<Snapshot>> {
        let before = before.map_or(i64::MAX, |b| b.min(i64::MAX as u64) as i64);
        let client = self.client.lock().await;
        let row = client
            .query_opt(
                "SELECT upto, device_id, at, payload FROM snapshots
                 WHERE team_id = $1 AND project_id = $2 AND upto < $3 ORDER BY upto DESC LIMIT 1",
                &[&team.as_slice(), &project.as_slice(), &before],
            )
            .await?;
        row.map(|r| {
            Ok(Snapshot {
                upto: r.get::<_, i64>(0) as u64,
                device: id_of(r.get(1))?,
                at: r.get(2),
                payload: r.get(3),
            })
        })
        .transpose()
    }

    async fn snapshot_upto(&self, team: Id, project: Id) -> Result<Option<u64>> {
        let client = self.client.lock().await;
        Ok(client
            .query_one(
                "SELECT MAX(upto) FROM snapshots WHERE team_id = $1 AND project_id = $2",
                &[&team.as_slice(), &project.as_slice()],
            )
            .await?
            .get::<_, Option<i64>>(0)
            .map(|u| u as u64))
    }

    async fn flag_snapshot(
        &self,
        team: Id,
        project: Id,
        upto: u64,
        device: Id,
        now: i64,
    ) -> Result<bool> {
        let upto = upto.min(i64::MAX as u64) as i64;
        let found = self
            .client
            .lock()
            .await
            .execute(
                "UPDATE snapshots SET flagged_by = COALESCE(flagged_by, $4), flagged_at = COALESCE(flagged_at, $5)
                 WHERE team_id = $1 AND project_id = $2 AND upto = $3",
                &[&team.as_slice(), &project.as_slice(), &upto, &device.as_slice(), &now],
            )
            .await?;
        Ok(found > 0)
    }

    async fn remove_snapshot(&self, team: Id, project: Id, upto: u64) -> Result<bool> {
        let upto = upto.min(i64::MAX as u64) as i64;
        let mut client = self.client.lock().await;
        let tx = client.transaction().await?;
        tx.query_one(
            "SELECT stored FROM teams WHERE id = $1 FOR UPDATE",
            &[&team.as_slice()],
        )
        .await?;
        let size = tx
            .query_opt(
                "SELECT length(payload)::BIGINT FROM snapshots WHERE team_id = $1 AND project_id = $2 AND upto = $3",
                &[&team.as_slice(), &project.as_slice(), &upto],
            )
            .await?
            .map(|r| r.get::<_, i64>(0));
        let Some(size) = size else {
            return Ok(false);
        };
        let pruned = tx
            .query_opt(
                "SELECT pruned FROM projects WHERE team_id = $1 AND id = $2",
                &[&team.as_slice(), &project.as_slice()],
            )
            .await?
            .map_or(0, |r| r.get::<_, i64>(0));
        if upto <= pruned {
            return Err(StoreError::Snapshot(
                "the stream was pruned to it: its messages are gone",
            ));
        }
        tx.execute(
            "DELETE FROM snapshots WHERE team_id = $1 AND project_id = $2 AND upto = $3",
            &[&team.as_slice(), &project.as_slice(), &upto],
        )
        .await?;
        tx.execute(
            "UPDATE teams SET stored = stored - $2 WHERE id = $1",
            &[&team.as_slice(), &size],
        )
        .await?;
        tx.commit().await?;
        Ok(true)
    }

    async fn unreadable_snapshots(&self, team: Id) -> Result<Vec<Unreadable>> {
        let rows = self
            .client
            .lock()
            .await
            .query(
                "SELECT project_id, upto, device_id, at, flagged_by, flagged_at FROM snapshots
                 WHERE team_id = $1 AND flagged_at IS NOT NULL ORDER BY flagged_at, project_id, upto",
                &[&team.as_slice()],
            )
            .await?;
        rows.iter()
            .map(|r| {
                Ok(Unreadable {
                    project: id_of(r.get(0))?,
                    upto: r.get::<_, i64>(1) as u64,
                    device: id_of(r.get(2))?,
                    at: r.get(3),
                    flagged_by: id_of(r.get(4))?,
                    flagged_at: r.get(5),
                })
            })
            .collect()
    }

    async fn prune_snapshots(&self, cut: i64) -> Result<u64> {
        let mut client = self.client.lock().await;
        // For each project, its last snapshot old enough that nobody flagged, when it is past what is pruned.
        let due = client
            .query(
                "SELECT s.team_id, s.project_id, MAX(s.upto) FROM snapshots s
                 JOIN projects p ON p.team_id = s.team_id AND p.id = s.project_id
                 WHERE s.at <= $1 AND s.flagged_at IS NULL AND s.upto > p.pruned
                 GROUP BY s.team_id, s.project_id",
                &[&cut],
            )
            .await?;
        let mut forgotten = 0u64;
        for row in due {
            let (team, project, upto): (Vec<u8>, Vec<u8>, i64) =
                (row.get(0), row.get(1), row.get(2));
            let tx = client.transaction().await?;
            tx.query_one(
                "SELECT stored FROM teams WHERE id = $1 FOR UPDATE",
                &[&team],
            )
            .await?;
            let r = tx
                .query_one(
                    "SELECT COUNT(*), COALESCE(SUM(length(payload)), 0)::BIGINT FROM project_entries
                     WHERE team_id = $1 AND project_id = $2 AND kind = 0 AND seq <= $3",
                    &[&team, &project, &upto],
                )
                .await?;
            let (messages, freed): (i64, i64) = (r.get(0), r.get(1));
            let older: i64 = tx
                .query_one(
                    "SELECT COALESCE(SUM(length(payload)), 0)::BIGINT FROM snapshots
                     WHERE team_id = $1 AND project_id = $2 AND upto < $3",
                    &[&team, &project, &upto],
                )
                .await?
                .get(0);
            tx.execute(
                "DELETE FROM project_entries WHERE team_id = $1 AND project_id = $2 AND kind = 0 AND seq <= $3",
                &[&team, &project, &upto],
            )
            .await?;
            tx.execute(
                "DELETE FROM snapshots WHERE team_id = $1 AND project_id = $2 AND upto < $3",
                &[&team, &project, &upto],
            )
            .await?;
            tx.execute(
                "UPDATE projects SET pruned = $3 WHERE team_id = $1 AND id = $2",
                &[&team, &project, &upto],
            )
            .await?;
            tx.execute(
                "UPDATE teams SET stored = stored - $2 WHERE id = $1",
                &[&team, &(freed + older)],
            )
            .await?;
            tx.commit().await?;
            forgotten += messages as u64;
        }
        Ok(forgotten)
    }

    async fn read(
        &self,
        team: Id,
        stream: Stream,
        since: u64,
        page: Page,
    ) -> Result<(Vec<Entry>, bool)> {
        let client = self.client.lock().await;
        let from = since.saturating_add(1);
        read_entries(&*client, &team, stream, from, page, &self.loaded).await
    }

    async fn last_entries(
        &self,
        team: Id,
        stream: Stream,
        count: u32,
        max: usize,
    ) -> Result<Vec<Entry>> {
        let client = self.client.lock().await;
        let (table, project) = stream.place();
        let (team_id, project_id) = (team.as_slice(), project.map(|p| p.as_slice()));
        let count = i64::from(count);
        let mut of: Vec<Param> = vec![&team_id, &count];
        of.extend(project_id.as_ref().map(|p| p as Param));
        let ends = client
            .query_one(
                &format!(
                    "SELECT MIN(seq), MAX(seq) FROM
                     (SELECT seq FROM {table} WHERE {} ORDER BY seq DESC LIMIT $2) AS newest",
                    of_stream(project, 3)
                ),
                &of,
            )
            .await?;
        let (Some(first), Some(last)) = (ends.get(0), ends.get(1)) else {
            return Ok(Vec::new());
        };
        let max = i64::try_from(max).unwrap_or(i64::MAX);
        entries_between(&*client, &team, stream, first, last, max, &self.loaded).await
    }

    #[allow(clippy::too_many_arguments)]
    async fn reserve_file(
        &self,
        team: Id,
        file: Id,
        project: Option<Id>,
        size: u64,
        device: Id,
        now: i64,
        quotas: Quotas,
    ) -> Result<()> {
        let mut client = self.client.lock().await;
        let tx = client.transaction().await?;
        let stored: i64 = tx
            .query_one(
                "SELECT stored FROM teams WHERE id = $1 FOR UPDATE",
                &[&team.as_slice()],
            )
            .await?
            .get(0);
        if tx
            .query_opt(
                "SELECT 1 FROM files WHERE team_id = $1 AND id = $2",
                &[&team.as_slice(), &file.as_slice()],
            )
            .await?
            .is_some()
        {
            return Err(StoreError::Exists);
        }
        if stored as u64 + size > quotas.team_bytes {
            return Err(StoreError::Quota);
        }
        tx.execute(
            "INSERT INTO files (team_id, id, size, device_id, at, project_id) VALUES ($1, $2, $3, $4, $5, $6)",
            &[
                &team.as_slice(),
                &file.as_slice(),
                &(size as i64),
                &device.as_slice(),
                &now,
                &project.as_ref().map(|p| p.as_slice()),
            ],
        )
        .await?;
        tx.execute(
            "UPDATE teams SET stored = stored + $2 WHERE id = $1",
            &[&team.as_slice(), &(size as i64)],
        )
        .await?;
        tx.commit().await?;
        Ok(())
    }

    async fn file(&self, team: Id, file: Id) -> Result<Option<StoredFile>> {
        let row = self
            .client
            .lock()
            .await
            .query_opt(
                "SELECT size, device_id, project_id FROM files WHERE team_id = $1 AND id = $2",
                &[&team.as_slice(), &file.as_slice()],
            )
            .await?;
        row.map(|r| {
            Ok(StoredFile {
                size: r.get::<_, i64>(0) as u64,
                device: id_of(r.get(1))?,
                project: r.get::<_, Option<Vec<u8>>>(2).map(id_of).transpose()?,
            })
        })
        .transpose()
    }

    async fn attach_file(&self, team: Id, file: Id, project: Id) -> Result<bool> {
        Ok(self
            .client
            .lock()
            .await
            .execute(
                "UPDATE files SET project_id = $3 WHERE team_id = $1 AND id = $2 AND project_id IS NULL",
                &[&team.as_slice(), &file.as_slice(), &project.as_slice()],
            )
            .await?
            == 1)
    }

    async fn delete_file(&self, team: Id, file: Id) -> Result<Option<u64>> {
        let mut client = self.client.lock().await;
        let tx = client.transaction().await?;
        let size = tx
            .query_opt(
                "DELETE FROM files WHERE team_id = $1 AND id = $2 RETURNING size",
                &[&team.as_slice(), &file.as_slice()],
            )
            .await?
            .map(|r| r.get::<_, i64>(0));
        if let Some(size) = size {
            tx.execute(
                "UPDATE teams SET stored = stored - $2 WHERE id = $1",
                &[&team.as_slice(), &size],
            )
            .await?;
        }
        tx.commit().await?;
        Ok(size.map(|s| s as u64))
    }

    async fn used_bytes(&self, team: Id) -> Result<u64> {
        Ok(self
            .client
            .lock()
            .await
            .query_opt(
                "SELECT stored FROM teams WHERE id = $1",
                &[&team.as_slice()],
            )
            .await?
            .map_or(0, |r| r.get::<_, i64>(0) as u64))
    }

    async fn counts(&self) -> Result<Counts> {
        let client = self.client.lock().await;
        let accounts: i64 = client
            .query_one("SELECT COUNT(*) FROM accounts", &[])
            .await?
            .get(0);
        let teams: i64 = client
            .query_one("SELECT COUNT(*) FROM teams", &[])
            .await?
            .get(0);
        let row = client
            .query_one("SELECT COUNT(*), COUNT(revoked_at) FROM devices", &[])
            .await?;
        let members = client
            .query_one("SELECT COUNT(*), COUNT(revoked_at) FROM memberships", &[])
            .await?;
        Ok(Counts {
            accounts: accounts as u64,
            teams: teams as u64,
            devices: row.get::<_, i64>(0) as u64,
            revoked_devices: row.get::<_, i64>(1) as u64,
            memberships: members.get::<_, i64>(0) as u64,
            revoked_memberships: members.get::<_, i64>(1) as u64,
        })
    }

    async fn access(&self, team: Id, project: Id) -> Result<Option<Access>> {
        let client = self.client.lock().await;
        access_of(&*client, &team, &project).await
    }

    async fn set_access(
        &self,
        team: Id,
        project: Id,
        access: Access,
        admin: bool,
        quotas: Quotas,
    ) -> Result<()> {
        let mut client = self.client.lock().await;
        let tx = client.transaction().await?;
        tx.query_one(
            "SELECT 1 FROM teams WHERE id = $1 FOR UPDATE",
            &[&team.as_slice()],
        )
        .await?;
        let before = access_of(&tx, &team, &project).await?;
        if before.is_some() && !admin {
            return Err(StoreError::NotAdmin);
        }
        register_project(&tx, &team, &project, &quotas).await?;
        let was = before.map_or(0, |a| a.devices_bytes().len() as i64);
        charge(
            &tx,
            &team,
            access.devices_bytes().len() as i64 - was,
            &quotas,
        )
        .await?;
        tx.execute(
            "INSERT INTO project_access (team_id, project_id, everyone, devices) VALUES ($1, $2, $3, $4)
             ON CONFLICT (team_id, project_id) DO UPDATE SET everyone = excluded.everyone, devices = excluded.devices",
            &[&team.as_slice(), &project.as_slice(), &access.everyone, &access.devices_bytes()],
        )
        .await?;
        tx.commit().await?;
        Ok(())
    }

    async fn open_access(&self, team: Id, project: Id) -> Result<()> {
        let client = self.client.lock().await;
        client
            .execute(
                "INSERT INTO project_access (team_id, project_id, everyone, devices) VALUES ($1, $2, TRUE, '')
                 ON CONFLICT (team_id, project_id) DO NOTHING",
                &[&team.as_slice(), &project.as_slice()],
            )
            .await?;
        Ok(())
    }

    async fn claim(
        &self,
        team: Id,
        project: Id,
        ticket: Id,
        device: Id,
        ask: ClaimAsk,
        now: i64,
        lease: i64,
        quotas: Quotas,
    ) -> Result<(Claim, Option<Claim>)> {
        let mut client = self.client.lock().await;
        let tx = client.transaction().await?;
        // The team's row locked: claims and holders' writes go one at a time, as on SQLite.
        tx.query_one(
            "SELECT 1 FROM teams WHERE id = $1 FOR UPDATE",
            &[&team.as_slice()],
        )
        .await?;
        let current = claim_of(&tx, &team, &project, &ticket).await?;
        if current.is_none() {
            register_project(&tx, &team, &project, &quotas).await?;
            charge(&tx, &team, ROW_BYTES as i64, &quotas).await?;
            let n: i64 = tx
                .query_one(
                    "SELECT COUNT(*) FROM claims WHERE team_id = $1 AND project_id = $2",
                    &[&team.as_slice(), &project.as_slice()],
                )
                .await?
                .get(0);
            if n >= MAX_CLAIMS {
                return Err(StoreError::TooMany("claims"));
            }
        }
        let ok = holder_ok(
            &tx,
            &team,
            &project,
            current.as_ref().and_then(|c| c.holder),
        )
        .await?;
        let to_ok = match ask {
            ClaimAsk::Hand { to, .. } => holder_ok(&tx, &team, &project, Some(to)).await?,
            _ => true,
        };
        let before = current.clone();
        let claim = decide_with(current, ticket, device, ask, now, lease, ok, to_ok)?;
        put_claim(&tx, &team, &project, &claim).await?;
        tx.commit().await?;
        Ok((claim, before))
    }

    async fn claims(&self, team: Id, project: Id) -> Result<Vec<Claim>> {
        let client = self.client.lock().await;
        Ok(client
            .query(
                &format!(
                    "SELECT {CLAIM_COLUMNS} FROM claims WHERE team_id = $1 AND project_id = $2 ORDER BY ticket_id"
                ),
                &[&team.as_slice(), &project.as_slice()],
            )
            .await?
            .iter()
            .map(claim_row)
            .collect())
    }

    #[allow(clippy::too_many_arguments)]
    async fn lease(
        &self,
        team: Id,
        name: &str,
        device: Id,
        ask: LeaseAsk,
        now: i64,
        length: i64,
        quotas: Quotas,
    ) -> Result<(Lease, Option<Lease>)> {
        let mut client = self.client.lock().await;
        let tx = client.transaction().await?;
        // The team's row locked: leases and their holders' writes go one at a time, as on SQLite.
        tx.query_one(
            "SELECT 1 FROM teams WHERE id = $1 FOR UPDATE",
            &[&team.as_slice()],
        )
        .await?;
        let current = lease_of(&tx, &team, name).await?;
        if current.is_none() {
            if ask != LeaseAsk::Take {
                return Err(StoreError::LeaseLost(Box::new(Lease::free(name))));
            }
            let n: i64 = tx
                .query_one(
                    "SELECT COUNT(*) FROM team_leases WHERE team_id = $1",
                    &[&team.as_slice()],
                )
                .await?
                .get(0);
            if n >= MAX_LEASES {
                return Err(StoreError::TooMany("leases"));
            }
            charge(&tx, &team, ROW_BYTES as i64, &quotas).await?;
        }
        let ok = lease_holder_ok(&tx, &team, current.as_ref().and_then(|l| l.holder)).await?;
        let before = current.clone();
        let lease = decide_lease(current, name, device, ask, now, length, ok)?;
        put_lease(&tx, &team, &lease).await?;
        tx.commit().await?;
        Ok((lease, before))
    }

    async fn lease_of(&self, team: Id, name: &str) -> Result<Lease> {
        let client = self.client.lock().await;
        Ok(lease_of(&*client, &team, name)
            .await?
            .unwrap_or_else(|| Lease::free(name)))
    }

    async fn next_key(&self, team: Id, project: Id, quotas: Quotas) -> Result<u64> {
        let mut client = self.client.lock().await;
        let tx = client.transaction().await?;
        tx.query_one(
            "SELECT 1 FROM teams WHERE id = $1 FOR UPDATE",
            &[&team.as_slice()],
        )
        .await?;
        register_project(&tx, &team, &project, &quotas).await?;
        let n: i64 = tx
            .query_one(
                "INSERT INTO project_keys (team_id, project_id, n) VALUES ($1, $2, 1)
                 ON CONFLICT (team_id, project_id) DO UPDATE SET n = project_keys.n + 1 RETURNING n",
                &[&team.as_slice(), &project.as_slice()],
            )
            .await?
            .get(0);
        tx.commit().await?;
        Ok(n as u64)
    }

    async fn claim_server(
        &self,
        public_key: [u8; 32],
        owner_key: Option<[u8; 32]>,
        recover: bool,
        now: i64,
    ) -> Result<AccountDevice> {
        let mut client = self.client.lock().await;
        let tx = client.transaction().await?;
        // Two claims at once: one waits for the other, and finds the owner.
        tx.batch_execute("LOCK TABLE server_roles IN EXCLUSIVE MODE")
            .await?;
        let owned = tx
            .query_opt("SELECT 1 FROM server_roles WHERE role = 'owner'", &[])
            .await?
            .is_some();
        if owned && !recover {
            return Err(StoreError::ServerTaken);
        }
        tx.execute("DELETE FROM server_roles WHERE role = 'owner'", &[])
            .await?;
        let device = new_account(&tx, &public_key, now).await?;
        tx.execute(
            "INSERT INTO server_roles (account_id, role, created_at) VALUES ($1, 'owner', $2)",
            &[&device.account.as_slice(), &now],
        )
        .await?;
        match owner_key {
            Some(k) => {
                tx.execute(
                    "INSERT INTO server_settings (name, value) VALUES ('owner_key', $1)
                     ON CONFLICT (name) DO UPDATE SET value = excluded.value",
                    &[&hex::encode(k)],
                )
                .await?
            }
            None => {
                tx.execute("DELETE FROM server_settings WHERE name = 'owner_key'", &[])
                    .await?
            }
        };
        tx.commit().await?;
        Ok(device)
    }

    async fn server_claim(&self) -> Result<(bool, Option<[u8; 32]>)> {
        let client = self.client.lock().await;
        let owned = client
            .query_opt("SELECT 1 FROM server_roles WHERE role = 'owner'", &[])
            .await?
            .is_some();
        let key = client
            .query_opt(
                "SELECT value FROM server_settings WHERE name = 'owner_key'",
                &[],
            )
            .await?
            .and_then(|r| hex::decode(r.get::<_, String>(0)).ok()?.try_into().ok());
        Ok((owned, key))
    }

    async fn server_roles(&self) -> Result<Vec<ServerRoleOf>> {
        let rows = self
            .client
            .lock()
            .await
            .query(
                "SELECT account_id, role, created_at FROM server_roles ORDER BY created_at, account_id",
                &[],
            )
            .await?;
        let mut out = Vec::new();
        for r in rows {
            if let Some(role) = ServerRole::parse(&r.get::<_, String>(1)) {
                out.push(ServerRoleOf {
                    account: id_of(r.get(0))?,
                    role,
                    since: r.get(2),
                });
            }
        }
        Ok(out)
    }

    async fn set_server_role(
        &self,
        account: Id,
        role: ServerRole,
        on: bool,
        now: i64,
    ) -> Result<bool> {
        let client = self.client.lock().await;
        let n = if on {
            if client
                .query_opt(
                    "SELECT 1 FROM accounts WHERE id = $1",
                    &[&account.as_slice()],
                )
                .await?
                .is_none()
            {
                return Ok(false);
            }
            client
                .execute(
                    "INSERT INTO server_roles (account_id, role, created_at) VALUES ($1, $2, $3)
                     ON CONFLICT (account_id, role) DO NOTHING",
                    &[&account.as_slice(), &role.as_str(), &now],
                )
                .await?
        } else {
            client
                .execute(
                    "DELETE FROM server_roles WHERE account_id = $1 AND role = $2",
                    &[&account.as_slice(), &role.as_str()],
                )
                .await?
        };
        Ok(n > 0)
    }

    async fn policy(&self) -> Result<Option<Policy>> {
        let row = self
            .client
            .lock()
            .await
            .query_opt(
                "SELECT value FROM server_settings WHERE name = 'policy'",
                &[],
            )
            .await?;
        row.map(|r| serde_json::from_str(&r.get::<_, String>(0)).map_err(backend))
            .transpose()
    }

    async fn set_policy(&self, policy: &Policy) -> Result<()> {
        let text = serde_json::to_string(policy).map_err(backend)?;
        self.client
            .lock()
            .await
            .execute(
                "INSERT INTO server_settings (name, value) VALUES ('policy', $1)
                 ON CONFLICT (name) DO UPDATE SET value = excluded.value",
                &[&text],
            )
            .await?;
        Ok(())
    }

    async fn server_teams(&self) -> Result<Vec<ServerTeam>> {
        let rows = self
            .client
            .lock()
            .await
            .query(
                "SELECT t.id, t.created_at, t.created_by, t.stored, t.suspended_at, t.quota,
                        (SELECT COUNT(DISTINCT d.account_id) FROM members m JOIN devices d ON d.id = m.id
                          WHERE m.team_id = t.id AND m.revoked_at IS NULL),
                        (SELECT COUNT(*) FROM members m WHERE m.team_id = t.id AND m.revoked_at IS NULL)
                 FROM teams t ORDER BY t.created_at, t.id",
                &[],
            )
            .await?;
        let mut out = Vec::new();
        for r in rows {
            out.push(ServerTeam {
                id: id_of(r.get(0))?,
                created_at: r.get(1),
                created_by: r
                    .get::<_, Option<Vec<u8>>>(2)
                    .and_then(|b| b.try_into().ok()),
                bytes: r.get::<_, i64>(3).max(0) as u64,
                suspended_at: r.get(4),
                quota: r.get::<_, Option<i64>>(5).map(|q| q.max(0) as u64),
                accounts: r.get::<_, i64>(6) as u64,
                devices: r.get::<_, i64>(7) as u64,
            });
        }
        Ok(out)
    }

    async fn set_team_suspended(&self, team: Id, at: Option<i64>) -> Result<bool> {
        Ok(self
            .client
            .lock()
            .await
            .execute(
                "UPDATE teams SET suspended_at = $2 WHERE id = $1",
                &[&team.as_slice(), &at],
            )
            .await?
            > 0)
    }

    async fn set_team_quota(&self, team: Id, quota: Option<u64>) -> Result<bool> {
        let quota = quota.map(|q| q.min(i64::MAX as u64) as i64);
        Ok(self
            .client
            .lock()
            .await
            .execute(
                "UPDATE teams SET quota = $2 WHERE id = $1",
                &[&team.as_slice(), &quota],
            )
            .await?
            > 0)
    }

    async fn delete_team(&self, team: Id) -> Result<Option<Vec<Id>>> {
        let mut client = self.client.lock().await;
        let tx = client.transaction().await?;
        if tx
            .query_opt(
                "SELECT 1 FROM teams WHERE id = $1 FOR UPDATE",
                &[&team.as_slice()],
            )
            .await?
            .is_none()
        {
            return Ok(None);
        }
        let mut files = Vec::new();
        for r in tx
            .query(
                "SELECT id FROM files WHERE team_id = $1",
                &[&team.as_slice()],
            )
            .await?
        {
            files.push(id_of(r.get(0))?);
        }
        for table in TEAM_TABLES {
            tx.execute(
                &format!("DELETE FROM {table} WHERE team_id = $1"),
                &[&team.as_slice()],
            )
            .await?;
        }
        tx.execute("DELETE FROM teams WHERE id = $1", &[&team.as_slice()])
            .await?;
        tx.commit().await?;
        Ok(Some(files))
    }

    async fn total_bytes(&self) -> Result<u64> {
        let n: i64 = self
            .client
            .lock()
            .await
            .query_one("SELECT COALESCE(SUM(stored), 0)::BIGINT FROM teams", &[])
            .await?
            .get(0);
        Ok(n.max(0) as u64)
    }

    async fn teams_made_by(&self, account: Id) -> Result<u64> {
        let n: i64 = self
            .client
            .lock()
            .await
            .query_one(
                "SELECT COUNT(*) FROM teams WHERE created_by = $1",
                &[&account.as_slice()],
            )
            .await?
            .get(0);
        Ok(n as u64)
    }

    async fn make_team(&self, team: Id, who: Enrollee, policy: Policy, now: i64) -> Result<Device> {
        let mut client = self.client.lock().await;
        let tx = client.transaction().await?;
        // The teams, locked: two creations count one after the other.
        tx.batch_execute("LOCK TABLE teams IN SHARE ROW EXCLUSIVE MODE")
            .await?;
        let maker = match who {
            Enrollee::New(key) => new_account(&tx, &key, now).await?,
            Enrollee::Signed(device) => tx
                .query_opt(
                    &format!(
                        "SELECT {ACCOUNT_DEVICE_COLUMNS} FROM devices WHERE id = $1 AND revoked_at IS NULL"
                    ),
                    &[&device.as_slice()],
                )
                .await?
                .as_ref()
                .map(to_account_device)
                .transpose()?
                .ok_or(StoreError::BadToken)?,
        };
        let role = tx
            .query(
                "SELECT role FROM server_roles WHERE account_id = $1",
                &[&maker.account.as_slice()],
            )
            .await?
            .iter()
            .filter_map(|r| ServerRole::parse(r.get(0)))
            .min();
        let counted = tx
            .query_one(
                "SELECT COUNT(*), COUNT(CASE WHEN created_by = $1 THEN 1 END) FROM teams",
                &[&maker.account.as_slice()],
            )
            .await?;
        let (teams, made): (i64, i64) = (counted.get(0), counted.get(1));
        may_make_team(&policy, role, made as u64, teams as u64)?;
        tx.execute(
            "INSERT INTO teams (id, created_at, created_by) VALUES ($1, $2, $3)",
            &[&team.as_slice(), &now, &maker.account.as_slice()],
        )
        .await?;
        tx.execute(
            "INSERT INTO memberships (team_id, device_id, role, created_at) VALUES ($1, $2, 'admin', $3)",
            &[&team.as_slice(), &maker.id.as_slice(), &now],
        )
        .await?;
        tx.commit().await?;
        Ok(Device {
            id: maker.id,
            account: maker.account,
            team,
            public_key: maker.public_key,
            role: Role::Admin,
            created_at: now,
            revoked_at: None,
            seen_at: maker.seen_at,
        })
    }

    async fn leave_team(&self, team: Id, account: Id, now: i64) -> Result<Vec<Id>> {
        let mut client = self.client.lock().await;
        let tx = client.transaction().await?;
        // The team's row, locked: two departures count one after the other.
        tx.query_opt(
            "SELECT 1 FROM teams WHERE id = $1 FOR UPDATE",
            &[&team.as_slice()],
        )
        .await?;
        let rows = tx
            .query(
                "SELECT m.id, m.role, d.account_id FROM members m JOIN devices d ON d.id = m.id
                 WHERE m.team_id = $1 AND m.revoked_at IS NULL ORDER BY m.id",
                &[&team.as_slice()],
            )
            .await?;
        let mut leaving = Vec::new();
        let mut admin = false;
        // An administrator of another account stays.
        let mut kept = false;
        for row in rows {
            let is_admin = Role::parse(row.get(1)) == Role::Admin;
            if row.get::<_, Vec<u8>>(2) == account {
                leaving.push(Leaving {
                    device: id_of(row.get(0))?,
                    admin: is_admin,
                });
                admin |= is_admin;
            } else {
                kept |= is_admin;
            }
        }
        if admin && !kept {
            return Err(StoreError::LastAdmin);
        }
        take_out(&tx, &team, &leaving, now).await?;
        tx.commit().await?;
        Ok(leaving.into_iter().map(|l| l.device).collect())
    }

    async fn remove_members(&self, team: Id, by: Id, named: Vec<Id>, now: i64) -> Result<Removal> {
        let mut client = self.client.lock().await;
        let tx = client.transaction().await?;
        // The team's row, locked: of two administrators who take each other out, the second is no longer one.
        lock_team(&tx, &team).await?;
        let (leaving, removal) = who_leaves(&places(&tx, &team).await?, &by, &named)?;
        take_out(&tx, &team, &leaving, now).await?;
        tx.commit().await?;
        Ok(removal)
    }

    async fn put_code(&self, team: Id, code: CodeRow, now: i64, quotas: Quotas) -> Result<bool> {
        let mut client = self.client.lock().await;
        let tx = client.transaction().await?;
        tx.query_opt(
            "SELECT 1 FROM teams WHERE id = $1 FOR UPDATE",
            &[&team.as_slice()],
        )
        .await?;
        let taken = tx
            .query_opt(
                "SELECT team_id FROM team_codes WHERE lookup = $1",
                &[&code.lookup.as_slice()],
            )
            .await?
            .map(|r| r.get::<_, Vec<u8>>(0));
        if taken.is_some_and(|t| t != team.as_slice()) {
            return Err(StoreError::Exists);
        }
        let before: Option<i64> = tx
            .query_opt(
                "SELECT bytes FROM team_codes WHERE team_id = $1",
                &[&team.as_slice()],
            )
            .await?
            .map(|r| r.get(0));
        let bytes = code.bytes();
        charge(&tx, &team, bytes - before.unwrap_or(0), &quotas).await?;
        tx.execute(
            "INSERT INTO team_codes (team_id, lookup, card, role, expires_at, set_at, bytes) VALUES ($1, $2, $3, $4, $5, $6, $7)
             ON CONFLICT (team_id) DO UPDATE SET lookup = EXCLUDED.lookup, card = EXCLUDED.card,
               role = EXCLUDED.role, expires_at = EXCLUDED.expires_at, set_at = EXCLUDED.set_at, bytes = EXCLUDED.bytes",
            &[
                &team.as_slice(),
                &code.lookup.as_slice(),
                &code.card,
                &code.role.as_str(),
                &code.expires_at,
                &now,
                &bytes,
            ],
        )
        .await?;
        tx.commit().await?;
        Ok(before.is_some())
    }

    async fn remove_code(&self, team: Id) -> Result<bool> {
        let mut client = self.client.lock().await;
        let tx = client.transaction().await?;
        lock_team(&tx, &team).await?;
        let Some(r) = tx
            .query_opt(
                "DELETE FROM team_codes WHERE team_id = $1 RETURNING bytes",
                &[&team.as_slice()],
            )
            .await?
        else {
            return Ok(false);
        };
        charge(&tx, &team, -r.get::<_, i64>(0), &NO_QUOTA).await?;
        tx.commit().await?;
        Ok(true)
    }

    async fn code_by_lookup(&self, lookup: [u8; 16], now: i64) -> Result<Option<(Id, CodeRow)>> {
        let client = self.client.lock().await;
        client
            .query_opt(
                "SELECT team_id, lookup, card, role, expires_at, set_at FROM team_codes
                 WHERE lookup = $1 AND (expires_at IS NULL OR expires_at > $2)",
                &[&lookup.as_slice(), &now],
            )
            .await?
            .map(|r| code_row(&r))
            .transpose()
    }

    async fn code_of(&self, team: Id) -> Result<Option<CodeRow>> {
        let client = self.client.lock().await;
        Ok(client
            .query_opt(
                "SELECT team_id, lookup, card, role, expires_at, set_at FROM team_codes WHERE team_id = $1",
                &[&team.as_slice()],
            )
            .await?
            .map(|r| code_row(&r))
            .transpose()?
            .map(|(_, c)| c))
    }

    async fn ask_recovery(&self, hash: [u8; 32], team: Id, now: i64) -> Result<bool> {
        let mut client = self.client.lock().await;
        let tx = client.transaction().await?;
        // Two requests at once: one waits for the other, so that the bounds hold.
        tx.batch_execute("LOCK TABLE server_recoveries IN EXCLUSIVE MODE")
            .await?;
        if tx
            .query_opt("SELECT 1 FROM teams WHERE id = $1", &[&team.as_slice()])
            .await?
            .is_none()
        {
            return Ok(false);
        }
        if tx
            .query_opt(
                "SELECT 1 FROM server_recoveries WHERE hash = $1",
                &[&hash.as_slice()],
            )
            .await?
            .is_some()
        {
            return Ok(true);
        }
        if tx
            .query_opt(
                "SELECT 1 FROM server_recoveries
                 WHERE substring(hash FROM 1 FOR $2) = $1 AND settled_at IS NULL LIMIT 1",
                &[&&hash[..CHECK_BYTES], &(CHECK_BYTES as i32)],
            )
            .await?
            .is_some()
        {
            return Ok(false);
        }
        let r = tx
            .query_one(
                "SELECT COUNT(*) FILTER (WHERE team_id = $1), COUNT(*) FROM server_recoveries
                 WHERE settled_at IS NULL",
                &[&team.as_slice()],
            )
            .await?;
        if r.get::<_, i64>(0) >= MAX_RECOVERIES_PER_TEAM || r.get::<_, i64>(1) >= MAX_RECOVERIES {
            return Err(StoreError::TooMany("recoveries that wait"));
        }
        tx.execute(
            "INSERT INTO server_recoveries (hash, team_id, at) VALUES ($1, $2, $3)",
            &[&hash.as_slice(), &team.as_slice(), &now],
        )
        .await?;
        tx.commit().await?;
        Ok(true)
    }

    async fn recovery(&self, hash: [u8; 32]) -> Result<Option<Recovery>> {
        self.client
            .lock()
            .await
            .query_opt(
                "SELECT hash, team_id, at, granted FROM server_recoveries WHERE hash = $1",
                &[&hash.as_slice()],
            )
            .await?
            .map(|r| recovery_of(&r))
            .transpose()
    }

    async fn recoveries(&self) -> Result<Vec<Recovery>> {
        self.client
            .lock()
            .await
            .query(
                "SELECT hash, team_id, at, granted FROM server_recoveries
                 WHERE settled_at IS NULL ORDER BY at, hash",
                &[],
            )
            .await?
            .iter()
            .map(recovery_of)
            .collect()
    }

    async fn settle_recovery(
        &self,
        hash: [u8; 32],
        grant: bool,
        expires_at: i64,
        now: i64,
    ) -> Result<Option<Recovery>> {
        let mut client = self.client.lock().await;
        let tx = client.transaction().await?;
        let Some(row) = tx
            .query_opt(
                "UPDATE server_recoveries SET settled_at = $2, granted = $3
                 WHERE hash = $1 AND settled_at IS NULL RETURNING hash, team_id, at, granted",
                &[&hash.as_slice(), &now, &(grant as i64)],
            )
            .await?
        else {
            return Ok(None);
        };
        let row = recovery_of(&row)?;
        if grant {
            tx.execute(
                "INSERT INTO tokens (hash, kind, team_id, created_at, expires_at) VALUES ($1, $2, $3, $4, $5)",
                &[
                    &hash.as_slice(),
                    &TokenKind::Recovery.code(),
                    &row.team.as_slice(),
                    &now,
                    &expires_at,
                ],
            )
            .await?;
        }
        tx.commit().await?;
        Ok(Some(row))
    }

    async fn report_entry(&self, report: Report) -> Result<()> {
        let mut client = self.client.lock().await;
        let tx = client.transaction().await?;
        tx.batch_execute("LOCK TABLE server_reports IN EXCLUSIVE MODE")
            .await?;
        let project = report.project.map(|p| p.to_vec()).unwrap_or_default();
        let seq = report.seq as i64;
        let n: i64 = tx
            .query_one(
                "SELECT COUNT(*) FROM server_reports WHERE team_id = $1 AND NOT (project_id = $2 AND seq = $3)",
                &[&report.team.as_slice(), &project, &seq],
            )
            .await?
            .get(0);
        if n >= MAX_REPORTS_PER_TEAM {
            return Err(StoreError::TooMany("entries to remove that wait"));
        }
        tx.execute(
            "INSERT INTO server_reports (team_id, project_id, seq, digest, device_id, at)
             VALUES ($1, $2, $3, $4, $5, $6) ON CONFLICT (team_id, project_id, seq) DO NOTHING",
            &[
                &report.team.as_slice(),
                &project,
                &seq,
                &report.digest.as_slice(),
                &report.device.as_slice(),
                &report.at,
            ],
        )
        .await?;
        tx.commit().await?;
        Ok(())
    }

    async fn reports(&self, team: Option<Id>) -> Result<Vec<Report>> {
        let rows = self
            .client
            .lock()
            .await
            .query(
                "SELECT team_id, project_id, seq, digest, device_id, at FROM server_reports
                 WHERE $1::BYTEA IS NULL OR team_id = $1 ORDER BY at, team_id, project_id, seq",
                &[&team.as_ref().map(|t| t.as_slice())],
            )
            .await?;
        rows.iter()
            .map(|r| {
                super::sqlite::report_of(r.get(0), r.get(1), r.get(2), r.get(3), r.get(4), r.get(5))
            })
            .collect()
    }

    async fn forget_report(&self, team: Id, project: Option<Id>, seq: u64) -> Result<bool> {
        let project = project.map(|p| p.to_vec()).unwrap_or_default();
        Ok(self
            .client
            .lock()
            .await
            .execute(
                "DELETE FROM server_reports WHERE team_id = $1 AND project_id = $2 AND seq = $3",
                &[&team.as_slice(), &project, &(seq as i64)],
            )
            .await?
            > 0)
    }

    async fn sweep_recoveries(&self, cut: i64) -> Result<()> {
        self.client
            .lock()
            .await
            .execute(
                "DELETE FROM server_recoveries WHERE COALESCE(settled_at, at) < $1",
                &[&cut],
            )
            .await?;
        Ok(())
    }

    async fn setting(&self, name: &str) -> Result<Option<String>> {
        Ok(self
            .client
            .lock()
            .await
            .query_opt(
                "SELECT value FROM server_settings WHERE name = $1",
                &[&name],
            )
            .await?
            .map(|r| r.get(0)))
    }

    async fn set_setting(&self, name: &str, value: &str) -> Result<()> {
        self.client
            .lock()
            .await
            .execute(
                "INSERT INTO server_settings (name, value) VALUES ($1, $2)
                 ON CONFLICT (name) DO UPDATE SET value = excluded.value",
                &[&name, &value],
            )
            .await?;
        Ok(())
    }

    async fn copy_to(&self, path: &std::path::Path) -> Result<()> {
        let mut copy = super::sqlite::new_copy(path)?;
        let mut client = self.client.lock().await;
        let tx = client
            .build_transaction()
            .isolation_level(tokio_postgres::IsolationLevel::RepeatableRead)
            .read_only(true)
            .start()
            .await?;
        for (table, columns) in COPIED {
            let all = format!("SELECT {} FROM {table}", column_list(columns));
            let rows = tx.query_raw(&all, std::iter::empty::<Param>()).await?;
            let mut rows = std::pin::pin!(rows);
            loop {
                let (mut cells, mut bytes, mut last) = (Vec::new(), 0, false);
                while !copy_is_full(cells.len(), bytes) {
                    let Some(r) = rows.try_next().await? else {
                        last = true;
                        break;
                    };
                    let row: Vec<Cell> = columns
                        .iter()
                        .enumerate()
                        .map(|(i, (_, kind))| match kind {
                            Col::Blob => Cell::Blob(r.get(i)),
                            Col::Int => Cell::Int(r.get(i)),
                            Col::Bool => Cell::Bool(r.get(i)),
                            Col::Text => Cell::Text(r.get(i)),
                        })
                        .collect();
                    bytes += row.iter().map(Cell::bytes).sum::<usize>();
                    cells.push(row);
                }
                copy = tokio::task::spawn_blocking(move || {
                    super::sqlite::write_rows(&mut copy, table, columns, cells).map(|()| copy)
                })
                .await
                .map_err(backend)??;
                if last {
                    break;
                }
            }
        }
        Ok(())
    }

    async fn restore_from(&self, path: &std::path::Path) -> Result<u64> {
        let path = path.to_path_buf();
        let (send, mut rows) = tokio::sync::mpsc::channel::<(usize, Vec<Cell>)>(RESTORE_ROWS);
        let reading = tokio::task::spawn_blocking(move || -> Result<()> {
            super::sqlite::check_copy(&path)?;
            let copy = rusqlite::Connection::open(&path)?;
            for (i, (table, columns)) in COPIED.iter().enumerate() {
                super::sqlite::read_rows(&copy, table, columns, &mut |row| {
                    send.blocking_send((i, row))
                        .map_err(|_| backend("the restoration stopped"))
                })?;
            }
            Ok(())
        });
        let mut client = self.client.lock().await;
        let tx = client.transaction().await?;
        tx.batch_execute("LOCK TABLE teams IN EXCLUSIVE MODE")
            .await?;
        if tx.query_opt("SELECT 1 FROM teams", &[]).await?.is_some() {
            return Err(StoreError::Exists);
        }
        let mut insert: Option<(usize, tokio_postgres::Statement)> = None;
        while let Some((i, row)) = rows.recv().await {
            let (table, columns) = COPIED[i];
            let statement = match &insert {
                Some((of, s)) if *of == i => s.clone(),
                _ => {
                    let marks = (1..=columns.len())
                        .map(|n| format!("${n}"))
                        .collect::<Vec<_>>()
                        .join(", ");
                    let replace = if table == "server_settings" {
                        " ON CONFLICT (name) DO UPDATE SET value = excluded.value"
                    } else {
                        ""
                    };
                    let s = tx
                        .prepare(&format!(
                            "INSERT INTO {table} ({}) VALUES ({marks}){replace}",
                            column_list(columns)
                        ))
                        .await?;
                    insert = Some((i, s.clone()));
                    s
                }
            };
            let values: Vec<&(dyn tokio_postgres::types::ToSql + Sync)> = row
                .iter()
                .map(|c| match c {
                    Cell::Blob(v) => v as &(dyn tokio_postgres::types::ToSql + Sync),
                    Cell::Int(v) => v,
                    Cell::Bool(v) => v,
                    Cell::Text(v) => v,
                })
                .collect();
            tx.execute(&statement, &values).await?;
        }
        // The archive read to its end, or nothing is kept.
        reading.await.map_err(backend)??;
        let teams: i64 = tx
            .query_one("SELECT COUNT(*) FROM teams", &[])
            .await?
            .get(0);
        tx.commit().await?;
        Ok(teams as u64)
    }

    async fn put_request(
        &self,
        team: Id,
        account: Id,
        device: Id,
        request: NewRequest,
        now: i64,
        bounds: RequestBounds,
    ) -> Result<i64> {
        let mut client = self.client.lock().await;
        let tx = client.transaction().await?;
        // The team's row, locked: its quota and its requests move one after the other.
        if tx
            .query_opt(
                "SELECT 1 FROM teams WHERE id = $1 FOR UPDATE",
                &[&team.as_slice()],
            )
            .await?
            .is_none()
            || tx
                .query_opt(
                    "SELECT 1 FROM team_codes WHERE team_id = $1 AND lookup = $2 AND (expires_at IS NULL OR expires_at > $3)",
                    &[&team.as_slice(), &request.lookup.as_slice(), &now],
                )
                .await?
                .is_none()
        {
            return Err(StoreError::NoCode);
        }
        if tx
            .query_opt(
                "SELECT 1 FROM join_blocks WHERE team_id = $1 AND account_id = $2",
                &[&team.as_slice(), &account.as_slice()],
            )
            .await?
            .is_some()
        {
            return Err(StoreError::Blocked);
        }
        if tx
            .query_opt(
                "SELECT 1 FROM memberships m JOIN devices d ON d.id = m.device_id
                 WHERE m.team_id = $1 AND d.account_id = $2 AND m.revoked_at IS NULL LIMIT 1",
                &[&team.as_slice(), &account.as_slice()],
            )
            .await?
            .is_some()
        {
            return Err(StoreError::InTeam);
        }
        if let Some(r) = tx
            .query_opt(
                "SELECT device_id, at, state FROM join_requests WHERE team_id = $1 AND id = $2",
                &[&team.as_slice(), &request.id.as_slice()],
            )
            .await?
        {
            let by: Vec<u8> = r.get(0);
            return if by == device.as_slice()
                && RequestState::from_code(r.get(2)) == RequestState::Waiting
            {
                Ok(r.get(1))
            } else {
                Err(StoreError::Exists)
            };
        }
        // Its account's request before this one, and those whose time is over, leave with their bytes.
        let gone =
            "team_id = $1 AND (account_id = $2 OR (state = 0 AND at <= $3) OR ended_at <= $3)";
        let cut = now - REQUEST_SECS;
        let freed: i64 = tx
            .query_one(
                &format!("SELECT COALESCE(SUM({REQUEST_BYTES}), 0)::BIGINT FROM join_requests WHERE {gone}"),
                &[&team.as_slice(), &account.as_slice(), &cut],
            )
            .await?
            .get(0);
        tx.execute(
            &format!("DELETE FROM join_requests WHERE {gone}"),
            &[&team.as_slice(), &account.as_slice(), &cut],
        )
        .await?;
        charge(&tx, &team, -freed, &bounds.quotas).await?;
        let r = tx
            .query_one(
                "SELECT COUNT(*), MIN(at) FROM join_requests WHERE account_id = $1 AND state = 0 AND at > $2",
                &[&account.as_slice(), &cut],
            )
            .await?;
        if let Some(retry) = room(r.get(0), r.get(1), bounds.per_account, now) {
            return Err(StoreError::AccountWaits(retry));
        }
        // Those an administrator sees, and may answer: not those of a device revoked since.
        let r = tx
            .query_one(
                "SELECT COUNT(*), MIN(r.at) FROM join_requests r JOIN devices d ON d.id = r.device_id
                 WHERE r.team_id = $1 AND r.state = 0 AND r.at > $2 AND d.revoked_at IS NULL",
                &[&team.as_slice(), &cut],
            )
            .await?;
        if let Some(retry) = room(r.get(0), r.get(1), bounds.per_team, now) {
            return Err(StoreError::TeamWaits(retry));
        }
        // The account is not empty any more; erased at this moment, it asks for nothing.
        let there = tx
            .execute(
                "UPDATE accounts SET idle_since = NULL WHERE id = $1",
                &[&account.as_slice()],
            )
            .await?;
        if there == 0 {
            return Err(StoreError::BadToken);
        }
        let size = request.key_package.len() + request.intro.len() + request.mac.len();
        charge(&tx, &team, size as i64, &bounds.quotas).await?;
        tx.execute(
            "INSERT INTO join_requests (team_id, id, account_id, device_id, generation, key_package, intro, mac, at, state)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, 0)",
            &[
                &team.as_slice(),
                &request.id.as_slice(),
                &account.as_slice(),
                &device.as_slice(),
                &(request.generation as i64),
                &request.key_package,
                &request.intro,
                &request.mac,
                &now,
            ],
        )
        .await?;
        tx.commit().await?;
        Ok(now)
    }

    async fn requests(&self, team: Id, now: i64) -> Result<Vec<RequestRow>> {
        let client = self.client.lock().await;
        client
            .query(
                "SELECT r.id, r.device_id, r.generation, r.key_package, r.intro, r.mac, r.at,
                   EXISTS (SELECT 1 FROM memberships m JOIN devices o ON o.id = m.device_id
                     WHERE o.account_id = r.account_id AND m.team_id <> r.team_id AND m.revoked_at IS NULL)
                 FROM join_requests r JOIN devices d ON d.id = r.device_id
                 WHERE r.team_id = $1 AND r.state = 0 AND r.at > $2 AND d.revoked_at IS NULL
                 ORDER BY r.at, r.id",
                &[&team.as_slice(), &(now - REQUEST_SECS)],
            )
            .await?
            .iter()
            .map(|r| {
                Ok(RequestRow {
                    id: id_of(r.get(0))?,
                    device: id_of(r.get(1))?,
                    generation: r.get::<_, i64>(2) as u32,
                    key_package: r.get(3),
                    intro: r.get(4),
                    mac: r.get(5),
                    at: r.get(6),
                    known: r.get(7),
                })
            })
            .collect()
    }

    async fn requests_of(&self, device: Id, now: i64) -> Result<Vec<OwnRequest>> {
        let client = self.client.lock().await;
        client
            .query(
                "SELECT team_id, id, at, state FROM join_requests
                 WHERE device_id = $1 AND ((state = 0 AND at > $2) OR ended_at > $2) ORDER BY at, id",
                &[&device.as_slice(), &(now - REQUEST_SECS)],
            )
            .await?
            .iter()
            .map(|r| {
                Ok(OwnRequest {
                    team: id_of(r.get(0))?,
                    id: id_of(r.get(1))?,
                    at: r.get(2),
                    state: RequestState::from_code(r.get(3)),
                })
            })
            .collect()
    }

    async fn accept_request(
        &self,
        team: Id,
        request: Id,
        entry: Entrance,
        now: i64,
        quotas: Quotas,
        page: Page,
    ) -> Result<Accepted> {
        let mut client = self.client.lock().await;
        let tx = client.transaction().await?;
        lock_team(&tx, &team).await?;
        // Read again here (ESC-917): an administrator taken out since the route let them through lets no one in.
        is_admin(&tx, &team, &entry.by).await?;
        let Some((device, _)) = waiting(&tx, &team, &request, now).await? else {
            return entered_already(&tx, &team, &request, &entry)
                .await?
                .ok_or(StoreError::NoRequest);
        };
        // The commit's epoch, not the team's once it is in: the newcomer's leaf comes with the next one.
        let entered = entry.epoch as i64;
        let (commit, welcome, role) = entry.entries(now);
        let (commit, _) = append_in(
            &tx,
            &team,
            Stream::Team,
            commit,
            &quotas,
            page,
            &self.loaded,
        )
        .await?;
        let (welcome, _) = append_in(
            &tx,
            &team,
            Stream::Team,
            welcome,
            &quotas,
            page,
            &self.loaded,
        )
        .await?;
        let count: i64 = tx
            .query_one(
                "SELECT COUNT(*) FROM members WHERE team_id = $1 AND revoked_at IS NULL",
                &[&team.as_slice()],
            )
            .await?
            .get(0);
        if count >= quotas.devices as i64 {
            return Err(StoreError::TooMany("devices"));
        }
        tx.execute(
            "INSERT INTO memberships (team_id, device_id, role, created_at, entered_epoch) VALUES ($1, $2, $3, $4, $5)
             ON CONFLICT (team_id, device_id) DO UPDATE SET role = excluded.role, revoked_at = NULL,
               created_at = excluded.created_at, entered_epoch = excluded.entered_epoch,
               invited_by = NULL, recovery = NULL",
            &[&team.as_slice(), &device.as_slice(), &role.as_str(), &now, &entered],
        )
        .await?;
        end_request(&tx, &team, &request, RequestState::Accepted, now).await?;
        tx.commit().await?;
        Ok(Accepted::Now(device, commit, welcome))
    }

    async fn refuse_request(
        &self,
        team: Id,
        request: Id,
        block: bool,
        now: i64,
    ) -> Result<Option<(Id, Id)>> {
        let mut client = self.client.lock().await;
        let tx = client.transaction().await?;
        lock_team(&tx, &team).await?;
        let Some((device, account)) = waiting(&tx, &team, &request, now).await? else {
            return Ok(None);
        };
        end_request(&tx, &team, &request, RequestState::Refused, now).await?;
        if block {
            tx.execute(
                "INSERT INTO join_blocks (team_id, account_id, at) VALUES ($1, $2, $3)
                 ON CONFLICT (team_id, account_id) DO NOTHING",
                &[&team.as_slice(), &account.as_slice(), &now],
            )
            .await?;
        }
        tx.commit().await?;
        Ok(Some((account, device)))
    }

    async fn cancel_request(&self, team: Id, request: Id, device: Id) -> Result<bool> {
        let mut client = self.client.lock().await;
        let tx = client.transaction().await?;
        let Some(r) = tx
            .query_opt(
                &format!(
                    "SELECT ({REQUEST_BYTES})::BIGINT FROM join_requests
                     WHERE team_id = $1 AND id = $2 AND device_id = $3 AND state = 0"
                ),
                &[&team.as_slice(), &request.as_slice(), &device.as_slice()],
            )
            .await?
        else {
            return Ok(false);
        };
        let size: i64 = r.get(0);
        lock_team(&tx, &team).await?;
        // Answered meanwhile (before the lock): not taken back.
        let n = tx
            .execute(
                "DELETE FROM join_requests WHERE team_id = $1 AND id = $2 AND state = 0",
                &[&team.as_slice(), &request.as_slice()],
            )
            .await?;
        if n == 0 {
            return Ok(false);
        }
        charge(&tx, &team, -size, &NO_QUOTA).await?;
        tx.commit().await?;
        Ok(true)
    }

    async fn sweep_requests(&self, now: i64) -> Result<u64> {
        let mut client = self.client.lock().await;
        let tx = client.transaction().await?;
        let over = REQUESTS_OVER.replace("{cut}", "$1");
        let cut = now - REQUEST_SECS;
        let freed = tx
            .query(
                &format!(
                    "SELECT team_id, SUM({REQUEST_BYTES})::BIGINT FROM join_requests WHERE {over}
                     GROUP BY team_id ORDER BY team_id"
                ),
                &[&cut],
            )
            .await?;
        if freed.is_empty() {
            return Ok(0);
        }
        let n = tx
            .execute(&format!("DELETE FROM join_requests WHERE {over}"), &[&cut])
            .await?;
        for r in freed {
            charge(&tx, &id_of(r.get(0))?, -r.get::<_, i64>(1), &NO_QUOTA).await?;
        }
        tx.commit().await?;
        Ok(n)
    }

    async fn sweep_accounts(&self, now: i64, empty: i64) -> Result<u64> {
        let mut client = self.client.lock().await;
        let tx = client.transaction().await?;
        tx.execute(
            &format!(
                "UPDATE accounts AS a SET idle_since = NULL
                 WHERE a.idle_since IS NOT NULL AND (NOT ({ACCOUNT_EMPTY}) OR {LEFT_SINCE})"
            ),
            &[],
        )
        .await?;
        tx.execute(
            &format!(
                "UPDATE accounts AS a SET idle_since = $1 WHERE a.idle_since IS NULL AND {ACCOUNT_EMPTY}"
            ),
            &[&now],
        )
        .await?;
        // What is noted now is empty: the two lines above left nothing else noted.
        let gone = tx
            .query(
                "SELECT id FROM accounts WHERE idle_since <= $1",
                &[&(now - empty)],
            )
            .await?;
        for r in &gone {
            let account: Vec<u8> = r.get(0);
            for sql in ERASE_ACCOUNT {
                tx.execute(&sql.replace("{id}", "$1"), &[&account]).await?;
            }
        }
        tx.commit().await?;
        Ok(gone.len() as u64)
    }
}

/// What a copy of the base holds at once, to one row more, whatever the size of a row.
const COPY_ROWS: usize = 500;
const COPY_BYTES: usize = 8 << 20;

fn copy_is_full(rows: usize, bytes: usize) -> bool {
    rows >= COPY_ROWS || bytes >= COPY_BYTES
}

/// The rows of an archive read ahead of their writing.
const RESTORE_ROWS: usize = 8;

fn recovery_of(r: &tokio_postgres::Row) -> Result<Recovery> {
    Ok(Recovery {
        hash: r
            .get::<_, Vec<u8>>(0)
            .try_into()
            .map_err(|_| backend("a hash of the wrong length"))?,
        team: id_of(r.get(1))?,
        at: r.get(2),
        granted: r.get::<_, Option<i64>>(3).map(|g| g != 0),
    })
}

/// The bytes of a request, as they count in the quota.
const REQUEST_BYTES: &str = "LENGTH(key_package) + LENGTH(intro) + LENGTH(mac)";

/// The statement that puts a device in a team by a token or by its account ([`ENTER`]).
fn enter_sql() -> String {
    ENTER
        .replace("{team}", "$1")
        .replace("{device}", "$2")
        .replace("{role}", "$3")
        .replace("{now}", "$4")
        .replace("{by}", "$5")
        .replace("{recovery}", "$6")
}

/// Whether `device` is an administrator of `team` now, else [`StoreError::NotAdmin`]. The team's row is locked before.
async fn is_admin(tx: &tokio_postgres::Transaction<'_>, team: &Id, device: &Id) -> Result<()> {
    tx.query_opt(
        &IS_ADMIN.replace("{team}", "$1").replace("{device}", "$2"),
        &[&team.as_slice(), &device.as_slice()],
    )
    .await?
    .map(|_| ())
    .ok_or(StoreError::NotAdmin)
}

/// Ends the place of a device in a team, whose row is locked; false when it never had one.
async fn revoke_in(
    tx: &tokio_postgres::Transaction<'_>,
    team: &Id,
    device: Id,
    now: i64,
) -> Result<bool> {
    let Some(row) = tx
        .query_opt(
            "SELECT role, revoked_at FROM members WHERE id = $1 AND team_id = $2",
            &[&device.as_slice(), &team.as_slice()],
        )
        .await?
    else {
        return Ok(false);
    };
    let admin = Role::parse(&row.get::<_, String>(0)) == Role::Admin;
    let revoked: Option<i64> = row.get(1);
    // The team's last administrator on the server stays (SR2-13): another is named first.
    if admin && revoked.is_none() {
        let admins: i64 = tx
            .query_one(
                "SELECT COUNT(*) FROM members WHERE team_id = $1 AND role = 'admin' AND revoked_at IS NULL",
                &[&team.as_slice()],
            )
            .await?
            .get(0);
        if admins <= 1 {
            return Err(StoreError::LastAdmin);
        }
    }
    take_out(tx, team, &[Leaving { device, admin }], now).await?;
    Ok(true)
}

/// The team's row, locked for the transaction.
async fn lock_team(tx: &tokio_postgres::Transaction<'_>, team: &Id) -> Result<()> {
    tx.query_opt(
        "SELECT 1 FROM teams WHERE id = $1 FOR UPDATE",
        &[&team.as_slice()],
    )
    .await?;
    Ok(())
}

/// A request that waits at `now`, its device not revoked: its device and its account.
async fn waiting(
    tx: &tokio_postgres::Transaction<'_>,
    team: &Id,
    request: &Id,
    now: i64,
) -> Result<Option<(Id, Id)>> {
    tx.query_opt(
        "SELECT r.device_id, r.account_id FROM join_requests r JOIN devices d ON d.id = r.device_id
         WHERE r.team_id = $1 AND r.id = $2 AND r.state = 0 AND r.at > $3 AND d.revoked_at IS NULL",
        &[&team.as_slice(), &request.as_slice(), &(now - REQUEST_SECS)],
    )
    .await?
    .map(|r| Ok((id_of(r.get(0))?, id_of(r.get(1))?)))
    .transpose()
}

/// Whether `entry` is the one that let this request in (SR7-01): its commit is the live one of its epoch, by the same
/// device, the same bytes, and its Welcome the entry after it.
async fn entered_already(
    tx: &tokio_postgres::Transaction<'_>,
    team: &Id,
    request: &Id,
    entry: &Entrance,
) -> Result<Option<Accepted>> {
    let found = tx
        .query_opt(
            "SELECT e.seq FROM team_entries e
             JOIN team_entries w ON w.team_id = e.team_id AND w.seq = e.seq + 1
             JOIN join_requests r ON r.team_id = e.team_id AND r.id = $2 AND r.state = $3
             WHERE e.team_id = $1 AND e.kind = 1 AND e.epoch = $4 AND e.voided = 0 AND e.device_id = $5
               AND e.payload = $6 AND w.kind = 0 AND w.device_id = $5 AND w.payload = $7",
            &[
                &team.as_slice(),
                &request.as_slice(),
                &RequestState::Accepted.code(),
                &(entry.epoch as i64),
                &entry.by.as_slice(),
                &entry.commit.as_slice(),
                &entry.welcome.as_slice(),
            ],
        )
        .await?;
    Ok(found.map(|r| {
        let seq: i64 = r.get(0);
        Accepted::Already {
            commit: seq as u64,
            welcome: seq as u64 + 1,
        }
    }))
}

/// A request answered: its bytes leave, its answer stays for the device that asked.
async fn end_request(
    tx: &tokio_postgres::Transaction<'_>,
    team: &Id,
    request: &Id,
    state: RequestState,
    now: i64,
) -> Result<()> {
    let size: i64 = tx
        .query_one(
            &format!(
                "SELECT ({REQUEST_BYTES})::BIGINT FROM join_requests WHERE team_id = $1 AND id = $2"
            ),
            &[&team.as_slice(), &request.as_slice()],
        )
        .await?
        .get(0);
    tx.execute(
        "UPDATE join_requests SET state = $3, ended_at = $4, key_package = '', intro = '', mac = ''
         WHERE team_id = $1 AND id = $2",
        &[&team.as_slice(), &request.as_slice(), &state.code(), &now],
    )
    .await?;
    charge(tx, team, -size, &NO_QUOTA).await
}

fn code_row(r: &tokio_postgres::Row) -> Result<(Id, CodeRow)> {
    let role: String = r.get(3);
    Ok((
        id_of(r.get(0))?,
        CodeRow {
            lookup: id_of(r.get(1))?,
            card: r.get(2),
            role: Role::parse(&role),
            expires_at: r.get(4),
            set_at: r.get(5),
        },
    ))
}
