//! SQLite, in WAL, by rusqlite: one connection, its calls on tokio's blocking threads. Writes take the base's lock
//! at their start (`BEGIN IMMEDIATE`), so two of them never interleave.

use std::path::Path;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use rusqlite::{params, Connection, OptionalExtension, ToSql, TransactionBehavior};

use super::*;
use crate::util::random;

/// The base of protocol 2 (`docs/TEAM-MULTI.md` §3.1): accounts, their devices, teams, and the memberships of the
/// devices in the teams. Everything of a team is keyed by its `team_id`. `members` is a device seen through its
/// membership of a team: the view the team's routes read.
const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS accounts (
    id BLOB PRIMARY KEY,
    created_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS teams (
    id BLOB PRIMARY KEY,
    created_at INTEGER NOT NULL,
    created_by BLOB REFERENCES accounts(id),
    seq INTEGER NOT NULL DEFAULT 0,
    commits INTEGER NOT NULL DEFAULT 0,
    stored INTEGER NOT NULL DEFAULT 0,
    reserved INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS devices (
    id BLOB PRIMARY KEY,
    account_id BLOB NOT NULL REFERENCES accounts(id),
    public_key BLOB NOT NULL UNIQUE,
    created_at INTEGER NOT NULL,
    revoked_at INTEGER,
    seen_at INTEGER,
    pending_until INTEGER,
    grant_hash BLOB
);
CREATE INDEX IF NOT EXISTS devices_account ON devices(account_id);
CREATE TABLE IF NOT EXISTS memberships (
    team_id BLOB NOT NULL REFERENCES teams(id),
    device_id BLOB NOT NULL REFERENCES devices(id),
    role TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    revoked_at INTEGER,
    invited_by BLOB,
    entered_epoch INTEGER,
    recovery INTEGER,
    PRIMARY KEY (team_id, device_id)
);
CREATE INDEX IF NOT EXISTS memberships_device ON memberships(device_id);
CREATE VIEW IF NOT EXISTS members AS
    SELECT d.id AS id, m.team_id AS team_id, d.public_key AS public_key, m.role AS role,
           m.created_at AS created_at, COALESCE(m.revoked_at, d.revoked_at) AS revoked_at, d.seen_at AS seen_at
    FROM memberships m JOIN devices d ON d.id = m.device_id;
CREATE TABLE IF NOT EXISTS tokens (
    hash BLOB PRIMARY KEY,
    kind INTEGER NOT NULL,
    team_id BLOB,
    created_at INTEGER NOT NULL,
    expires_at INTEGER,
    used_at INTEGER,
    reused_at INTEGER,
    created_by BLOB,
    asked_by BLOB
);
CREATE TABLE IF NOT EXISTS team_entries (
    team_id BLOB NOT NULL,
    seq INTEGER NOT NULL,
    kind INTEGER NOT NULL,
    epoch INTEGER,
    device_id BLOB NOT NULL,
    at INTEGER NOT NULL,
    payload BLOB NOT NULL,
    voided INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (team_id, seq)
);
CREATE TABLE IF NOT EXISTS projects (
    team_id BLOB NOT NULL,
    id BLOB NOT NULL,
    seq INTEGER NOT NULL DEFAULT 0,
    commits INTEGER NOT NULL DEFAULT 0,
    reserved INTEGER NOT NULL DEFAULT 0,
    pruned INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (team_id, id)
);
CREATE TABLE IF NOT EXISTS project_entries (
    team_id BLOB NOT NULL,
    project_id BLOB NOT NULL,
    seq INTEGER NOT NULL,
    kind INTEGER NOT NULL DEFAULT 0,
    epoch INTEGER,
    device_id BLOB NOT NULL,
    at INTEGER NOT NULL,
    payload BLOB NOT NULL,
    voided INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (team_id, project_id, seq)
);
CREATE TABLE IF NOT EXISTS snapshots (
    team_id BLOB NOT NULL,
    project_id BLOB NOT NULL,
    upto INTEGER NOT NULL,
    device_id BLOB NOT NULL,
    at INTEGER NOT NULL,
    payload BLOB NOT NULL,
    flagged_by BLOB,
    flagged_at INTEGER,
    PRIMARY KEY (team_id, project_id, upto)
);
CREATE TABLE IF NOT EXISTS files (
    team_id BLOB NOT NULL,
    id BLOB NOT NULL,
    size INTEGER NOT NULL,
    device_id BLOB NOT NULL,
    at INTEGER NOT NULL,
    project_id BLOB,
    PRIMARY KEY (team_id, id)
);
CREATE TABLE IF NOT EXISTS project_access (
    team_id BLOB NOT NULL,
    project_id BLOB NOT NULL,
    everyone INTEGER NOT NULL,
    devices BLOB NOT NULL,
    PRIMARY KEY (team_id, project_id)
);
CREATE TABLE IF NOT EXISTS claims (
    team_id BLOB NOT NULL,
    project_id BLOB NOT NULL,
    ticket_id BLOB NOT NULL,
    holder BLOB,
    until INTEGER NOT NULL,
    token INTEGER NOT NULL,
    version INTEGER NOT NULL,
    claimed_at INTEGER NOT NULL,
    renewed_at INTEGER NOT NULL,
    last_holder BLOB,
    handed_by BLOB,
    PRIMARY KEY (team_id, project_id, ticket_id)
);
CREATE TABLE IF NOT EXISTS team_leases (
    team_id BLOB NOT NULL,
    name TEXT NOT NULL,
    holder BLOB,
    until INTEGER NOT NULL,
    token INTEGER NOT NULL,
    claimed_at INTEGER NOT NULL,
    renewed_at INTEGER NOT NULL,
    PRIMARY KEY (team_id, name)
);
CREATE TABLE IF NOT EXISTS project_keys (
    team_id BLOB NOT NULL,
    project_id BLOB NOT NULL,
    n INTEGER NOT NULL,
    PRIMARY KEY (team_id, project_id)
);
CREATE TABLE IF NOT EXISTS dropped_entries (
    team_id BLOB NOT NULL,
    project_id BLOB,
    seq INTEGER NOT NULL,
    kind INTEGER NOT NULL,
    epoch INTEGER,
    device_id BLOB NOT NULL,
    written_at INTEGER NOT NULL,
    size INTEGER NOT NULL,
    digest BLOB NOT NULL,
    operator TEXT NOT NULL,
    at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS team_codes (
    team_id BLOB PRIMARY KEY,
    lookup BLOB NOT NULL UNIQUE,
    card BLOB NOT NULL,
    role TEXT NOT NULL,
    expires_at INTEGER,
    set_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS join_requests (
    team_id BLOB NOT NULL,
    id BLOB NOT NULL,
    account_id BLOB NOT NULL,
    device_id BLOB NOT NULL,
    generation INTEGER NOT NULL,
    key_package BLOB NOT NULL,
    intro BLOB NOT NULL,
    mac BLOB NOT NULL,
    at INTEGER NOT NULL,
    state INTEGER NOT NULL,
    ended_at INTEGER,
    PRIMARY KEY (team_id, id)
);
CREATE INDEX IF NOT EXISTS join_requests_device ON join_requests(device_id);
CREATE INDEX IF NOT EXISTS join_requests_account ON join_requests(account_id);
CREATE TABLE IF NOT EXISTS join_blocks (
    team_id BLOB NOT NULL,
    account_id BLOB NOT NULL,
    at INTEGER NOT NULL,
    PRIMARY KEY (team_id, account_id)
);
CREATE INDEX IF NOT EXISTS join_blocks_account ON join_blocks(account_id);
CREATE INDEX IF NOT EXISTS dropped_team ON dropped_entries(team_id);
CREATE UNIQUE INDEX IF NOT EXISTS team_live_commits ON team_entries(team_id, epoch)
    WHERE kind = 1 AND voided = 0;
CREATE UNIQUE INDEX IF NOT EXISTS project_live_commits ON project_entries(team_id, project_id, epoch)
    WHERE kind = 1 AND voided = 0;
";

const CLAIM_COLUMNS: &str =
    "ticket_id, holder, until, token, version, claimed_at, renewed_at, last_holder, handed_by";

fn claim_row(r: &rusqlite::Row) -> rusqlite::Result<Claim> {
    let id = |v: Option<Vec<u8>>| v.and_then(|v| <Id>::try_from(v).ok());
    Ok(Claim {
        ticket: r.get(0)?,
        holder: id(r.get(1)?),
        until: r.get(2)?,
        token: r.get::<_, i64>(3)? as u64,
        version: r.get::<_, i64>(4)? as u64,
        claimed_at: r.get(5)?,
        renewed_at: r.get(6)?,
        last_holder: id(r.get(7)?),
        handed_by: id(r.get(8)?),
    })
}

fn claim_of(c: &Connection, team: &Id, project: &Id, ticket: &[u8]) -> Result<Option<Claim>> {
    Ok(c.query_row(
        &format!(
            "SELECT {CLAIM_COLUMNS} FROM claims WHERE team_id = ?1 AND project_id = ?2 AND ticket_id = ?3"
        ),
        params![team.as_slice(), project.as_slice(), ticket],
        claim_row,
    )
    .optional()?)
}

fn put_claim(c: &Connection, team: &Id, project: &Id, claim: &Claim) -> Result<()> {
    c.execute(
        "INSERT INTO claims (team_id, project_id, ticket_id, holder, until, token, version, claimed_at, renewed_at, last_holder, handed_by)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
         ON CONFLICT (team_id, project_id, ticket_id) DO UPDATE SET holder = excluded.holder, until = excluded.until,
           token = excluded.token, version = excluded.version, claimed_at = excluded.claimed_at,
           renewed_at = excluded.renewed_at, last_holder = excluded.last_holder, handed_by = excluded.handed_by",
        params![
            team.as_slice(),
            project.as_slice(),
            claim.ticket,
            claim.holder.as_ref().map(|h| h.as_slice()),
            claim.until,
            claim.token as i64,
            claim.version as i64,
            claim.claimed_at,
            claim.renewed_at,
            claim.last_holder.as_ref().map(|h| h.as_slice()),
            claim.handed_by.as_ref().map(|h| h.as_slice())
        ],
    )?;
    Ok(())
}

const LEASE_COLUMNS: &str = "name, holder, until, token, claimed_at, renewed_at";

fn lease_row(r: &rusqlite::Row) -> rusqlite::Result<Lease> {
    Ok(Lease {
        name: r.get(0)?,
        holder: r
            .get::<_, Option<Vec<u8>>>(1)?
            .and_then(|v| <Id>::try_from(v).ok()),
        until: r.get(2)?,
        token: r.get::<_, i64>(3)? as u64,
        claimed_at: r.get(4)?,
        renewed_at: r.get(5)?,
    })
}

fn lease_of(c: &Connection, team: &Id, name: &str) -> Result<Option<Lease>> {
    Ok(c.query_row(
        &format!("SELECT {LEASE_COLUMNS} FROM team_leases WHERE team_id = ?1 AND name = ?2"),
        params![team.as_slice(), name],
        lease_row,
    )
    .optional()?)
}

fn put_lease(c: &Connection, team: &Id, lease: &Lease) -> Result<()> {
    c.execute(
        "INSERT INTO team_leases (team_id, name, holder, until, token, claimed_at, renewed_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT (team_id, name) DO UPDATE SET holder = excluded.holder, until = excluded.until,
           token = excluded.token, claimed_at = excluded.claimed_at, renewed_at = excluded.renewed_at",
        params![
            team.as_slice(),
            lease.name,
            lease.holder.as_ref().map(|h| h.as_slice()),
            lease.until,
            lease.token as i64,
            lease.claimed_at,
            lease.renewed_at
        ],
    )?;
    Ok(())
}

/// Whether a lease's holder still holds: a machine of the team, not revoked.
fn lease_holder_ok(c: &Connection, team: &Id, holder: Option<Id>) -> Result<bool> {
    let Some(holder) = holder else {
        return Ok(true);
    };
    let row: Option<(String, Option<i64>)> = c
        .query_row(
            "SELECT role, revoked_at FROM members WHERE id = ?1 AND team_id = ?2",
            params![holder.as_slice(), team.as_slice()],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    Ok(matches!(row, Some((role, None)) if Role::parse(&role) == Role::Service))
}

fn access_of(c: &Connection, team: &Id, project: &Id) -> Result<Option<Access>> {
    Ok(c.query_row(
        "SELECT everyone, devices FROM project_access WHERE team_id = ?1 AND project_id = ?2",
        params![team.as_slice(), project.as_slice()],
        |r| {
            Ok(Access::from_parts(
                r.get::<_, i64>(0)? != 0,
                &r.get::<_, Vec<u8>>(1)?,
            ))
        },
    )
    .optional()?)
}

/// Whether a holder still holds: a device of the team not revoked, with access to the project.
fn holder_ok(c: &Connection, team: &Id, project: &Id, holder: Option<Id>) -> Result<bool> {
    let Some(holder) = holder else {
        return Ok(true);
    };
    let revoked: Option<Option<i64>> = c
        .query_row(
            "SELECT revoked_at FROM members WHERE id = ?1 AND team_id = ?2",
            params![holder.as_slice(), team.as_slice()],
            |r| r.get(0),
        )
        .optional()?;
    if !matches!(revoked, Some(None)) {
        return Ok(false);
    }
    Ok(access_of(c, team, project)?.is_none_or(|a| a.admits(&holder)))
}

/// Makes `project` known to the server at its first write of any sort (an entry, its access, a claim, a number),
/// counted in the team's projects (SR2-04): beyond them, an unknown project is refused.
fn register_project(c: &Connection, team: &Id, project: &Id, quotas: &Quotas) -> Result<()> {
    let known = c
        .query_row(
            "SELECT 1 FROM projects WHERE team_id = ?1 AND id = ?2",
            params![team.as_slice(), project.as_slice()],
            |_| Ok(()),
        )
        .optional()?
        .is_some();
    if known {
        return Ok(());
    }
    let n: i64 = c.query_row(
        "SELECT COUNT(*) FROM projects WHERE team_id = ?1",
        [team.as_slice()],
        |r| r.get(0),
    )?;
    if n >= quotas.projects as i64 {
        return Err(StoreError::TooMany("projects"));
    }
    c.execute(
        "INSERT INTO projects (team_id, id) VALUES (?1, ?2)",
        params![team.as_slice(), project.as_slice()],
    )?;
    Ok(())
}

/// Counts `bytes` more in the team's quota (fewer when negative), refused beyond it (SR2-04).
fn charge(c: &Connection, team: &Id, bytes: i64, quotas: &Quotas) -> Result<()> {
    let stored: i64 = c.query_row(
        "SELECT stored FROM teams WHERE id = ?1",
        [team.as_slice()],
        |r| r.get(0),
    )?;
    if bytes > 0 && (stored + bytes) as u64 > quotas.team_bytes {
        return Err(StoreError::Quota);
    }
    c.execute(
        "UPDATE teams SET stored = MAX(stored + ?2, 0) WHERE id = ?1",
        params![team.as_slice(), bytes],
    )?;
    Ok(())
}

pub struct Sqlite {
    conn: Arc<Mutex<Connection>>,
    loaded: Arc<Loaded>,
}

fn backend(e: impl std::fmt::Display) -> StoreError {
    StoreError::Backend(e.to_string())
}

impl From<rusqlite::Error> for StoreError {
    /// Its kind alone, never its text (SR2-10): SQLite's can quote a value of the request.
    fn from(e: rusqlite::Error) -> Self {
        StoreError::Backend(match &e {
            rusqlite::Error::SqliteFailure(f, _) => {
                format!("sqlite: {:?} ({})", f.code, f.extended_code)
            }
            other => format!("sqlite: {}", kind_of(&format!("{other:?}"))),
        })
    }
}

fn id_of(v: Vec<u8>) -> Result<Id> {
    v.try_into()
        .map_err(|_| backend("an id of the wrong length"))
}

/// A row of `members`: id, team, key, role, created, revoked, seen.
type DeviceRow = (
    Vec<u8>,
    Vec<u8>,
    Vec<u8>,
    String,
    i64,
    Option<i64>,
    Option<i64>,
    Vec<u8>,
);

fn device_row(row: &rusqlite::Row) -> rusqlite::Result<DeviceRow> {
    Ok((
        row.get(0)?,
        row.get(1)?,
        row.get(2)?,
        row.get(3)?,
        row.get(4)?,
        row.get(5)?,
        row.get(6)?,
        row.get(7)?,
    ))
}

fn to_device(r: DeviceRow) -> Result<Device> {
    Ok(Device {
        id: id_of(r.0)?,
        team: id_of(r.1)?,
        public_key: r
            .2
            .try_into()
            .map_err(|_| backend("a key of the wrong length"))?,
        role: Role::parse(&r.3),
        created_at: r.4,
        revoked_at: r.5,
        seen_at: r.6,
        account: id_of(r.7)?,
    })
}

const DEVICE_COLUMNS: &str = "id, team_id, public_key, role, created_at, revoked_at, seen_at, \
     (SELECT account_id FROM devices d WHERE d.id = members.id)";

const ACCOUNT_DEVICE_COLUMNS: &str =
    "id, account_id, public_key, created_at, revoked_at, seen_at, pending_until";

fn account_device_row(r: &rusqlite::Row) -> rusqlite::Result<AccountDeviceRow> {
    Ok((
        r.get(0)?,
        r.get(1)?,
        r.get(2)?,
        r.get(3)?,
        r.get(4)?,
        r.get(5)?,
        r.get(6)?,
    ))
}

/// A row of `devices`: id, account, key, created, revoked, seen, waiting until.
type AccountDeviceRow = (
    Vec<u8>,
    Vec<u8>,
    Vec<u8>,
    i64,
    Option<i64>,
    Option<i64>,
    Option<i64>,
);

fn to_account_device(r: AccountDeviceRow) -> Result<AccountDevice> {
    Ok(AccountDevice {
        id: id_of(r.0)?,
        account: id_of(r.1)?,
        public_key: r
            .2
            .try_into()
            .map_err(|_| backend("a key of the wrong length"))?,
        created_at: r.3,
        revoked_at: r.4,
        seen_at: r.5,
        pending_until: r.6,
    })
}

/// Whether the base is one of protocol 1: its devices belong to a team (`devices.team_id`).
fn old_base(c: &Connection) -> Result<bool> {
    Ok(
        c.prepare("SELECT 1 FROM pragma_table_info('devices') WHERE name = 'team_id'")?
            .exists([])?,
    )
}

/// A new account and its first device, in the transaction of `c`.
fn new_account(c: &Connection, public_key: &[u8; 32], now: i64) -> Result<AccountDevice> {
    let taken = c
        .query_row(
            "SELECT 1 FROM devices WHERE public_key = ?1",
            [public_key.as_slice()],
            |_| Ok(()),
        )
        .optional()?
        .is_some();
    if taken {
        return Err(StoreError::KeyTaken);
    }
    let (account, id): (Id, Id) = (random(), random());
    c.execute(
        "INSERT INTO accounts (id, created_at) VALUES (?1, ?2)",
        params![account.as_slice(), now],
    )?;
    c.execute(
        "INSERT INTO devices (id, account_id, public_key, created_at) VALUES (?1, ?2, ?3, ?4)",
        params![
            id.as_slice(),
            account.as_slice(),
            public_key.as_slice(),
            now
        ],
    )?;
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

fn end_tokens(c: &Connection, team: &Id, device: &Id) -> Result<()> {
    let sql = END_TOKENS.replace("{team}", "?1").replace("{device}", "?2");
    c.execute(&sql, [team.as_slice(), device.as_slice()])?;
    Ok(())
}

/// Ends the place of devices in a team: their memberships, the tokens they made as administrators and their open
/// invitations, and their place in the projects kept to some members (ESC-914).
fn take_out(c: &Connection, team: &Id, gone: &[Leaving], now: i64) -> Result<()> {
    let invitations = END_INVITATIONS
        .replace("{team}", "?1")
        .replace("{device}", "?2");
    for leaving in gone {
        c.execute(
            "UPDATE memberships SET revoked_at = COALESCE(revoked_at, ?3) WHERE device_id = ?1 AND team_id = ?2",
            params![leaving.device.as_slice(), team.as_slice(), now],
        )?;
        if leaving.admin {
            end_tokens(c, team, &leaving.device)?;
        }
        c.execute(&invitations, [team.as_slice(), leaving.device.as_slice()])?;
    }
    let mut freed = 0;
    let lists: Vec<(Vec<u8>, Vec<u8>)> = c
        .prepare_cached(
            "SELECT project_id, devices FROM project_access WHERE team_id = ?1 AND LENGTH(devices) > 0",
        )?
        .query_map([team.as_slice()], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (project, list) in lists {
        let Some(left) = Access::bytes_without(&list, gone) else {
            continue;
        };
        freed += (list.len() - left.len()) as i64;
        c.execute(
            "UPDATE project_access SET devices = ?3 WHERE team_id = ?1 AND project_id = ?2",
            params![team.as_slice(), project, left],
        )?;
    }
    if freed > 0 {
        c.execute(
            "UPDATE teams SET stored = MAX(stored - ?2, 0) WHERE id = ?1",
            params![team.as_slice(), freed],
        )?;
    }
    Ok(())
}

/// Whether `device` is an administrator of `team` now, else [`StoreError::NotAdmin`].
fn is_admin(c: &Connection, team: &Id, device: &Id) -> Result<()> {
    c.query_row(
        &IS_ADMIN.replace("{team}", "?1").replace("{device}", "?2"),
        [team.as_slice(), device.as_slice()],
        |_| Ok(()),
    )
    .optional()?
    .ok_or(StoreError::NotAdmin)
}

/// Ends the place of a device in a team; false when it never had one.
fn revoke_in(c: &Connection, team: &Id, device: Id, now: i64) -> Result<bool> {
    let current: Option<(String, Option<i64>)> = c
        .query_row(
            "SELECT role, revoked_at FROM members WHERE id = ?1 AND team_id = ?2",
            params![device.as_slice(), team.as_slice()],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let Some((role, revoked)) = current else {
        return Ok(false);
    };
    let admin = Role::parse(&role) == Role::Admin;
    // The team's last administrator on the server stays (SR2-13): another is named first.
    if admin && revoked.is_none() {
        let admins: i64 = c.query_row(
            "SELECT COUNT(*) FROM members WHERE team_id = ?1 AND role = 'admin' AND revoked_at IS NULL",
            [team.as_slice()],
            |r| r.get(0),
        )?;
        if admins <= 1 {
            return Err(StoreError::LastAdmin);
        }
    }
    take_out(c, team, &[Leaving { device, admin }], now)?;
    Ok(true)
}

fn places(c: &Connection, team: &Id) -> Result<Vec<Place>> {
    let mut stmt = c.prepare_cached(&PLACES.replace("{team}", "?1"))?;
    let mut rows = stmt.query([team.as_slice()])?;
    let mut out = Vec::new();
    while let Some(r) = rows.next()? {
        out.push(Place {
            device: id_of(r.get(0)?)?,
            account: id_of(r.get(1)?)?,
            role: Role::parse(&r.get::<_, String>(2)?),
            over: r.get::<_, Option<i64>>(3)?.is_some(),
            invited_by: r.get::<_, Option<Vec<u8>>>(4)?.map(id_of).transpose()?,
        });
    }
    Ok(out)
}

fn member_of(c: &Connection, team: &Id, device: &Id) -> Result<Option<Device>> {
    c.query_row(
        &format!("SELECT {DEVICE_COLUMNS} FROM members WHERE team_id = ?1 AND id = ?2"),
        params![team.as_slice(), device.as_slice()],
        device_row,
    )
    .optional()?
    .map(to_device)
    .transpose()
}

impl Sqlite {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(backend)?;
        }
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        Ok(Sqlite {
            conn: Arc::new(Mutex::new(conn)),
            loaded: Arc::default(),
        })
    }

    /// The journal mode the base is in (`wal`).
    pub fn journal_mode(&self) -> Result<String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        Ok(conn.query_row("PRAGMA journal_mode", [], |r| r.get(0))?)
    }

    async fn run<T: Send + 'static>(
        &self,
        f: impl FnOnce(&mut Connection) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let conn = self.conn.clone();
        tokio::task::spawn_blocking(move || {
            let mut conn = conn.lock().unwrap_or_else(|e| e.into_inner());
            f(&mut conn)
        })
        .await
        .map_err(backend)?
    }
}

/// An entry added to a stream, in the transaction of `tx`: its number, its epoch, the quota, the fences.
fn append_in(
    tx: &Connection,
    team: &Id,
    stream: Stream,
    entry: NewEntry,
    quotas: &Quotas,
    page: Page,
    loaded: &Loaded,
) -> Result<(Entry, u64)> {
    let (seq, commits, stored, reserved): (i64, i64, i64, bool) = tx.query_row(
        "SELECT seq, commits, stored, reserved FROM teams WHERE id = ?1",
        [team.as_slice()],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get::<_, i64>(3)? != 0)),
    )?;
    let size = entry.payload.len() as i64;
    if (stored + size) as u64 > quotas.bytes_for(&entry) {
        return Err(StoreError::Quota);
    }
    // A write in the name of a lease's holder (OE-2) passes under its current token alone, its lease not over.
    if let Some(fence) = &entry.lease {
        lease_fenced(
            lease_of(tx, team, &fence.name)?,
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
                let n = tx.execute(
                    "UPDATE team_entries SET voided = 1 WHERE team_id = ?1 AND kind = 1 AND epoch = ?2 AND voided = 0",
                    params![team.as_slice(), asked as i64],
                )?;
                if n == 0 {
                    return Err(StoreError::Void("the last commit is declared null already"));
                }
            }
            if is_commit {
                let asked = entry.epoch.unwrap_or(u64::MAX);
                if asked == commits as u64 && reserved && !entry.by_admin {
                    return Err(StoreError::Reserved);
                }
                if asked != commits as u64 {
                    let from: Option<i64> = tx
                        .query_row(
                            "SELECT seq FROM team_entries WHERE team_id = ?1 AND kind = 1 AND epoch = ?2 AND voided = 0",
                            params![team.as_slice(), asked as i64],
                            |r| r.get(0),
                        )
                        .optional()?;
                    let preceding = match from {
                        Some(from) => read_entries(tx, team, stream, from as u64, page, loaded)?.0,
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
            tx.execute(
                "INSERT INTO team_entries (team_id, seq, kind, epoch, device_id, at, payload)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    team.as_slice(),
                    seq,
                    entry.kind.code(),
                    entry
                        .epoch
                        .filter(|_| entry.kind != Kind::Message)
                        .map(|e| e as i64),
                    entry.device.as_slice(),
                    entry.at,
                    entry.payload
                ],
            )?;
            let (step, reserved) = match entry.kind {
                Kind::Commit => (1, false),
                Kind::Void => (-1, true),
                Kind::Message => (0, reserved),
            };
            tx.execute(
                "UPDATE teams SET seq = ?2, commits = commits + ?3, stored = stored + ?4, reserved = ?5 WHERE id = ?1",
                params![team.as_slice(), seq, step, size, reserved as i64],
            )?;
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
            let current: Option<(i64, i64, bool)> = tx
                .query_row(
                    "SELECT seq, commits, reserved FROM projects WHERE team_id = ?1 AND id = ?2",
                    params![team.as_slice(), project.as_slice()],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, i64>(2)? != 0)),
                )
                .optional()?;
            let is_commit = entry.kind == Kind::Commit;
            // A holder's write passes under the claim's current token alone (TS-6).
            if let Some(fence) = &entry.fence {
                let claim = claim_of(tx, team, &project, &fence.ticket)?;
                let moved = fenced(claim, fence, entry.device)?;
                put_claim(tx, team, &project, &moved)?;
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
                let n = tx.execute(
                    "UPDATE project_entries SET voided = 1
                     WHERE team_id = ?1 AND project_id = ?2 AND kind = 1 AND epoch = ?3 AND voided = 0",
                    params![team.as_slice(), project.as_slice(), asked as i64],
                )?;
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
                    let from: Option<i64> = tx
                        .query_row(
                            "SELECT seq FROM project_entries
                             WHERE team_id = ?1 AND project_id = ?2 AND kind = 1 AND epoch = ?3 AND voided = 0",
                            params![team.as_slice(), project.as_slice(), asked.min(i64::MAX as u64) as i64],
                            |r| r.get(0),
                        )
                        .optional()?;
                    let preceding = match from {
                        Some(from) => read_entries(tx, team, stream, from as u64, page, loaded)?.0,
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
                    register_project(tx, team, &project, quotas)?;
                    0
                }
            };
            let seq = current + 1;
            let epoch = entry.epoch.filter(|_| entry.kind != Kind::Message);
            tx.execute(
                "INSERT INTO project_entries (team_id, project_id, seq, kind, epoch, device_id, at, payload)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    team.as_slice(),
                    project.as_slice(),
                    seq,
                    entry.kind.code(),
                    epoch.map(|e| e as i64),
                    entry.device.as_slice(),
                    entry.at,
                    entry.payload
                ],
            )?;
            let (step, reserved) = match entry.kind {
                Kind::Commit => (1, false),
                Kind::Void => (-1, true),
                Kind::Message => (0, reserved),
            };
            tx.execute(
                "UPDATE projects SET seq = ?3, commits = commits + ?4, reserved = ?5 WHERE team_id = ?1 AND id = ?2",
                params![team.as_slice(), project.as_slice(), seq, step, reserved as i64],
            )?;
            tx.execute(
                "UPDATE teams SET stored = stored + ?2 WHERE id = ?1",
                params![team.as_slice(), size],
            )?;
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
        None => "team_id = ?1".into(),
        Some(_) => format!("team_id = ?1 AND project_id = ?{n}"),
    }
}

/// The entries of a stream from the number `from` on, a page at most, and whether more follow: their sizes are read
/// first (SQLite gives them without the bytes), then the entries the page takes and no other.
fn read_entries(
    conn: &Connection,
    team: &Id,
    stream: Stream,
    from: u64,
    page: Page,
    loaded: &Loaded,
) -> Result<(Vec<Entry>, bool)> {
    let (table, project) = stream.place();
    let (team_id, project_id) = (team.as_slice(), project.map(|p| p.as_slice()));
    let (from, limit) = (from.min(i64::MAX as u64) as i64, page.entries as i64 + 1);
    let mut of: Vec<&dyn ToSql> = vec![&team_id, &from, &limit];
    of.extend(project_id.as_ref().map(|p| p as &dyn ToSql));
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT seq, length(payload) FROM {table} WHERE {} AND seq >= ?2 ORDER BY seq LIMIT ?3",
        of_stream(project, 4)
    ))?;
    let (seqs, sizes): (Vec<i64>, Vec<i64>) = stmt
        .query_map(of.as_slice(), |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<Vec<(i64, i64)>>>()?
        .into_iter()
        .unzip();
    let (fit, more) = page_of(&sizes, page);
    let Some(last) = fit.checked_sub(1) else {
        return Ok((Vec::new(), more));
    };
    let entries = entries_between(conn, team, stream, seqs[0], seqs[last], i64::MAX, loaded)?;
    Ok((entries, more))
}

/// The entries of a stream from the number `first` to `last`, without those larger than `max`.
fn entries_between(
    conn: &Connection,
    team: &Id,
    stream: Stream,
    first: i64,
    last: i64,
    max: i64,
    loaded: &Loaded,
) -> Result<Vec<Entry>> {
    let (table, project) = stream.place();
    let (team_id, project_id) = (team.as_slice(), project.map(|p| p.as_slice()));
    let mut of: Vec<&dyn ToSql> = vec![&team_id, &first, &last, &max];
    of.extend(project_id.as_ref().map(|p| p as &dyn ToSql));
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT seq, kind, epoch, device_id, at, payload FROM {table}
         WHERE {} AND seq BETWEEN ?2 AND ?3 AND length(payload) <= ?4 ORDER BY seq",
        of_stream(project, 5)
    ))?;
    let mut rows = stmt.query(of.as_slice())?;
    let mut out = Vec::new();
    while let Some(r) = rows.next()? {
        let payload: Vec<u8> = r.get(5)?;
        loaded.add(payload.len());
        out.push(Entry {
            seq: r.get::<_, i64>(0)? as u64,
            kind: Kind::from_code(r.get(1)?),
            epoch: r.get::<_, Option<i64>>(2)?.map(|e| e as u64),
            device: r.get(3)?,
            at: r.get(4)?,
            payload,
        });
    }
    Ok(out)
}

#[async_trait]
impl Store for Sqlite {
    async fn migrate(&self) -> Result<()> {
        self.run(|c| {
            // A base of protocol 1 is never changed in place (`docs/TEAM-MULTI.md` §11): its teams are exported, and the
            // server of protocol 2 starts on an empty volume.
            if old_base(c)? {
                return Err(StoreError::OldBase);
            }
            c.execute_batch(SCHEMA)?;
            c.execute_batch(
                &SERVER_SCHEMA
                    .replace("{BLOB}", "BLOB")
                    .replace("{INT}", "INTEGER"),
            )?;
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            add_columns(&tx)?;
            tx.execute_batch(COUNT_CODES)?;
            tx.commit()?;
            Ok(())
        })
        .await
    }

    async fn ping(&self) -> Result<()> {
        self.run(|c| Ok(c.query_row("SELECT 1", [], |_| Ok(()))?))
            .await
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
        let kind = kind.code();
        self.run(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            if let Some(maker) = &by {
                let team = team.as_ref().ok_or(StoreError::NotAdmin)?;
                let sql = IS_ADMIN.replace("{team}", "?1").replace("{device}", "?2");
                if !tx
                    .prepare_cached(&sql)?
                    .exists([team.as_slice(), maker.by.as_slice()])?
                {
                    return Err(StoreError::NotAdmin);
                }
                if let Some(asked) = &maker.asked {
                    if member_of(&tx, team, asked)?.is_none_or(|m| m.revoked_at.is_some()) {
                        return Err(StoreError::AskerGone);
                    }
                }
            }
            tx.execute(
                "INSERT INTO tokens (hash, kind, team_id, created_at, expires_at, created_by, asked_by)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    hash.as_slice(),
                    kind,
                    team.as_ref().map(|t| t.as_slice()),
                    now,
                    expires_at,
                    by.as_ref().map(|m| m.by.as_slice()),
                    by.as_ref().and_then(|m| m.asked.as_ref()).map(|d| d.as_slice())
                ],
            )?;
            tx.commit()?;
            Ok(())
        })
        .await
    }

    async fn tokens(&self, team: Id, now: i64) -> Result<Vec<TokenRow>> {
        self.run(move |c| {
            let sql = LIVE_TOKENS.replace("{team}", "?1").replace("{now}", "?2");
            let mut stmt = c.prepare_cached(&sql)?;
            let mut rows = stmt.query(params![team.as_slice(), now])?;
            let mut out = Vec::new();
            while let Some(r) = rows.next()? {
                out.push(TokenRow {
                    hash: r
                        .get::<_, Vec<u8>>(0)?
                        .try_into()
                        .map_err(|_| backend("a hash of the wrong length"))?,
                    by: r.get::<_, Option<Vec<u8>>>(1)?.map(id_of).transpose()?,
                    created_at: r.get(2)?,
                    expires_at: r.get(3)?,
                });
            }
            Ok(out)
        })
        .await
    }

    async fn cancel_token(&self, team: Id, hash: [u8; 32]) -> Result<bool> {
        self.run(move |c| {
            let n = c.execute(
                "DELETE FROM tokens WHERE hash = ?1 AND team_id = ?2 AND kind = 1 AND used_at IS NULL",
                params![hash.as_slice(), team.as_slice()],
            )?;
            Ok(n > 0)
        })
        .await
    }

    async fn enroll(
        &self,
        hash: [u8; 32],
        who: Enrollee,
        now: i64,
        quotas: Quotas,
    ) -> Result<(Device, TokenKind)> {
        self.run(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            type Row = (i64, Option<Vec<u8>>, Option<i64>, Option<i64>, i64, Option<Vec<u8>>);
            let token: Option<Row> = tx
                .query_row(
                    "SELECT kind, team_id, expires_at, used_at, created_at, COALESCE(asked_by, created_by)
                     FROM tokens WHERE hash = ?1",
                    [hash.as_slice()],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
                )
                .optional()?;
            let Some((kind, team, expires_at, used_at, created_at, invited_by)) = token else {
                return Err(StoreError::BadToken);
            };
            if used_at.is_some() {
                tx.execute("UPDATE tokens SET reused_at = ?2 WHERE hash = ?1", params![hash.as_slice(), now])?;
                tx.commit()?;
                return Err(StoreError::TokenUsed(team.as_deref().and_then(|t| t.try_into().ok())));
            }
            if expires_at.is_some_and(|e| e <= now) {
                tx.execute("DELETE FROM tokens WHERE hash = ?1", [hash.as_slice()])?;
                tx.commit()?;
                return Err(StoreError::BadToken);
            }
            let team = id_of(team.ok_or(StoreError::BadToken)?)?;
            let kind = TokenKind::from_code(kind);
            let role = if kind == TokenKind::Recovery { Role::Admin } else { Role::Member };
            let device = match who {
                Enrollee::New(key) => new_account(&tx, &key, now)?.id,
                Enrollee::Signed(id) => id,
            };
            let before = member_of(&tx, &team, &device)?;
            let account_out: Option<Option<i64>> = tx
                .query_row(
                    &ACCOUNT_OUT.replace("{team}", "?1").replace("{device}", "?2"),
                    [team.as_slice(), device.as_slice()],
                    |r| r.get(0),
                )
                .optional()?;
            if kept_out(before.as_ref(), account_out.flatten(), kind, created_at) {
                return Err(StoreError::BadToken);
            }
            let role = match &before {
                // A member already: it keeps its role (a recovery token still names it an administrator).
                Some(m) if m.revoked_at.is_none() => {
                    if kind == TokenKind::Recovery { Role::Admin } else { m.role }
                }
                _ => {
                    // The revoked members are kept for the history, out of the count (SR2-12).
                    let count: i64 = tx.query_row(
                        "SELECT COUNT(*) FROM members WHERE team_id = ?1 AND revoked_at IS NULL",
                        [team.as_slice()],
                        |r| r.get(0),
                    )?;
                    if count >= quotas.devices as i64 {
                        return Err(StoreError::TooMany("devices"));
                    }
                    role
                }
            };
            tx.execute(
                &ENTER
                    .replace("{team}", "?1")
                    .replace("{device}", "?2")
                    .replace("{role}", "?3")
                    .replace("{now}", "?4")
                    .replace("{by}", "?5")
                    .replace("{recovery}", "?6"),
                params![
                    team.as_slice(),
                    device.as_slice(),
                    role.as_str(),
                    now,
                    invited_by,
                    (kind == TokenKind::Recovery) as i64
                ],
            )?;
            // Kept used, not deleted: a second use is told apart from an unknown token.
            tx.execute("UPDATE tokens SET used_at = ?2 WHERE hash = ?1", params![hash.as_slice(), now])?;
            let member = member_of(&tx, &team, &device)?.ok_or_else(|| backend("a membership just made"))?;
            tx.commit()?;
            Ok((member, kind))
        })
        .await
    }

    async fn create_account(&self, public_key: [u8; 32], now: i64) -> Result<AccountDevice> {
        self.run(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let device = new_account(&tx, &public_key, now)?;
            tx.commit()?;
            Ok(device)
        })
        .await
    }

    async fn create_team(&self, team: Id, admin: Id, now: i64) -> Result<()> {
        self.run(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let exists = tx
                .query_row("SELECT 1 FROM teams WHERE id = ?1", [team.as_slice()], |_| Ok(()))
                .optional()?
                .is_some();
            if exists {
                return Err(StoreError::Exists);
            }
            tx.execute(
                "INSERT INTO teams (id, created_at, created_by) VALUES (?1, ?2, (SELECT account_id FROM devices WHERE id = ?3))",
                params![team.as_slice(), now, admin.as_slice()],
            )?;
            tx.execute(
                "INSERT INTO memberships (team_id, device_id, role, created_at) VALUES (?1, ?2, 'admin', ?3)",
                params![team.as_slice(), admin.as_slice(), now],
            )?;
            tx.commit()?;
            Ok(())
        })
        .await
    }

    async fn team_exists(&self, team: Id) -> Result<bool> {
        self.run(move |c| {
            Ok(c.query_row(
                "SELECT 1 FROM teams WHERE id = ?1",
                [team.as_slice()],
                |_| Ok(()),
            )
            .optional()?
            .is_some())
        })
        .await
    }

    async fn device(&self, id: Id) -> Result<Option<AccountDevice>> {
        self.run(move |c| {
            c.query_row(
                &format!("SELECT {ACCOUNT_DEVICE_COLUMNS} FROM devices WHERE id = ?1"),
                [id.as_slice()],
                account_device_row,
            )
            .optional()?
            .map(to_account_device)
            .transpose()
        })
        .await
    }

    async fn account_devices(&self, account: Id) -> Result<Vec<AccountDevice>> {
        self.run(move |c| {
            let mut stmt = c.prepare_cached(&format!(
                "SELECT {ACCOUNT_DEVICE_COLUMNS} FROM devices WHERE account_id = ?1 ORDER BY created_at, id"
            ))?;
            let rows = stmt.query_map([account.as_slice()], account_device_row)?;
            let mut out = Vec::new();
            for r in rows {
                out.push(to_account_device(r?)?);
            }
            Ok(out)
        })
        .await
    }

    async fn member(&self, team: Id, device: Id) -> Result<Option<Device>> {
        self.run(move |c| member_of(c, &team, &device)).await
    }

    async fn memberships(&self, device: Id) -> Result<Vec<Membership>> {
        self.run(move |c| {
            let mut stmt = c.prepare_cached(
                "SELECT team_id, role FROM members WHERE id = ?1 AND revoked_at IS NULL ORDER BY created_at, team_id",
            )?;
            let rows = stmt.query_map([device.as_slice()], |r| {
                Ok((r.get::<_, Vec<u8>>(0)?, r.get::<_, String>(1)?))
            })?;
            let mut out = Vec::new();
            for r in rows {
                let (team, role) = r?;
                out.push(Membership {
                    team: id_of(team)?,
                    role: Role::parse(&role),
                });
            }
            Ok(out)
        })
        .await
    }

    async fn devices(&self, team: Id) -> Result<Vec<Device>> {
        self.run(move |c| {
            let mut stmt = c.prepare_cached(&format!(
                "SELECT {DEVICE_COLUMNS} FROM members WHERE team_id = ?1 ORDER BY created_at, id"
            ))?;
            let rows = stmt.query_map([team.as_slice()], device_row)?;
            let mut out = Vec::new();
            for r in rows {
                out.push(to_device(r?)?);
            }
            Ok(out)
        })
        .await
    }

    async fn revoke(&self, team: Id, device: Id, now: i64) -> Result<bool> {
        self.run(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let found = revoke_in(&tx, &team, device, now)?;
            tx.commit()?;
            Ok(found)
        })
        .await
    }

    async fn entries(&self, team: Id) -> Result<Vec<Entered>> {
        self.run(move |c| {
            let mut stmt = c.prepare_cached(&ENTRIES.replace("{team}", "?1"))?;
            let mut rows = stmt.query([team.as_slice()])?;
            let mut out = Vec::new();
            while let Some(r) = rows.next()? {
                out.push(Entered {
                    device: id_of(r.get(0)?)?,
                    entry: EntryOf {
                        epoch: r.get::<_, Option<i64>>(1)?.unwrap_or(0) as u64,
                        since: r.get(2)?,
                    },
                    by: r.get::<_, Option<Vec<u8>>>(3)?.map(id_of).transpose()?,
                    recovery: r.get::<_, Option<i64>>(4)?.unwrap_or(0) != 0,
                    waits: r.get::<_, Option<i64>>(5)?.is_some(),
                });
            }
            Ok(out)
        })
        .await
    }

    async fn revoke_entry(
        &self,
        team: Id,
        by: Id,
        device: Id,
        entry: EntryOf,
        now: i64,
    ) -> Result<bool> {
        self.run(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            is_admin(&tx, &team, &by)?;
            let there = tx
                .query_row(
                    &THAT_ENTRY
                        .replace("{team}", "?1")
                        .replace("{device}", "?2")
                        .replace("{epoch}", "?3")
                        .replace("{since}", "?4"),
                    params![
                        team.as_slice(),
                        device.as_slice(),
                        entry.epoch as i64,
                        entry.since
                    ],
                    |_| Ok(()),
                )
                .optional()?
                .is_some();
            if !there {
                return Err(StoreError::EnteredAgain);
            }
            let found = revoke_in(&tx, &team, device, now)?;
            tx.commit()?;
            Ok(found)
        })
        .await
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
        self.run(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let taken = tx
                .query_row(
                    "SELECT 1 FROM devices WHERE public_key = ?1",
                    [public_key.as_slice()],
                    |_| Ok(()),
                )
                .optional()?
                .is_some();
            if taken {
                return Err(StoreError::KeyTaken);
            }
            let id: Id = random();
            tx.execute(
                "INSERT INTO devices (id, account_id, public_key, created_at, pending_until, grant_hash)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    id.as_slice(),
                    account.as_slice(),
                    public_key.as_slice(),
                    now,
                    waiting.until,
                    waiting.grant.as_slice()
                ],
            )?;
            for team in &teams {
                if member_of(&tx, team, &waiting.by)?.is_none_or(|m| m.revoked_at.is_some()) {
                    continue;
                }
                let count: i64 = tx.query_row(
                    "SELECT COUNT(*) FROM members WHERE team_id = ?1 AND revoked_at IS NULL",
                    [team.as_slice()],
                    |r| r.get(0),
                )?;
                if count >= quotas.devices as i64 {
                    return Err(StoreError::TooMany("devices"));
                }
                tx.execute(
                    &ENTER
                        .replace("{team}", "?1")
                        .replace("{device}", "?2")
                        .replace("{role}", "?3")
                        .replace("{now}", "?4")
                        .replace("{by}", "?5")
                        .replace("{recovery}", "0"),
                    params![
                        team.as_slice(),
                        id.as_slice(),
                        Role::Member.as_str(),
                        now,
                        waiting.by.as_slice()
                    ],
                )?;
            }
            tx.commit()?;
            Ok(AccountDevice {
                id,
                account,
                public_key,
                created_at: now,
                revoked_at: None,
                seen_at: None,
                pending_until: Some(waiting.until),
            })
        })
        .await
    }

    async fn device_of_grant(&self, account: Id, grant: [u8; 32]) -> Result<Option<AccountDevice>> {
        self.run(move |c| {
            c.query_row(
                &format!(
                    "SELECT {ACCOUNT_DEVICE_COLUMNS} FROM devices WHERE account_id = ?1 AND grant_hash = ?2"
                ),
                params![account.as_slice(), grant.as_slice()],
                account_device_row,
            )
            .optional()?
            .map(to_account_device)
            .transpose()
        })
        .await
    }

    async fn admit_account_device(
        &self,
        account: Id,
        by: Id,
        grant: [u8; 32],
        now: i64,
    ) -> Result<Option<Vec<Membership>>> {
        self.run(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let device: Option<Vec<u8>> = tx
                .query_row(
                    "SELECT id FROM devices WHERE account_id = ?1 AND grant_hash = ?2
                     AND revoked_at IS NULL AND pending_until > ?3",
                    params![account.as_slice(), grant.as_slice(), now],
                    |r| r.get(0),
                )
                .optional()?;
            let Some(device) = device else {
                return Ok(None);
            };
            tx.execute(&with_the_roles_of("?1", "?2"), params![device, by.as_slice()])?;
            tx.execute(
                "UPDATE devices SET pending_until = NULL WHERE id = ?1",
                params![device],
            )?;
            let mut teams = Vec::new();
            {
                let mut stmt = tx.prepare_cached(
                    "SELECT team_id, role FROM members WHERE id = ?1 AND revoked_at IS NULL ORDER BY team_id",
                )?;
                let rows = stmt.query_map(params![device], |r| {
                    Ok((r.get::<_, Vec<u8>>(0)?, r.get::<_, String>(1)?))
                })?;
                for r in rows {
                    let (team, role) = r?;
                    teams.push(Membership {
                        team: id_of(team)?,
                        role: Role::parse(&role),
                    });
                }
            }
            tx.commit()?;
            Ok(Some(teams))
        })
        .await
    }

    async fn waiting_over(&self, now: i64) -> Result<Vec<AccountDevice>> {
        self.run(move |c| {
            let mut stmt = c.prepare_cached(&format!(
                "SELECT {ACCOUNT_DEVICE_COLUMNS} FROM devices WHERE pending_until <= ?1 AND revoked_at IS NULL"
            ))?;
            let rows = stmt.query_map([now], account_device_row)?;
            let mut out = Vec::new();
            for r in rows {
                out.push(to_account_device(r?)?);
            }
            Ok(out)
        })
        .await
    }

    async fn revoke_account_device(
        &self,
        account: Id,
        device: Id,
        now: i64,
    ) -> Result<Option<Vec<Id>>> {
        self.run(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let found = tx
                .query_row(
                    "SELECT 1 FROM devices WHERE id = ?1 AND account_id = ?2 AND revoked_at IS NULL",
                    params![device.as_slice(), account.as_slice()],
                    |_| Ok(()),
                )
                .optional()?
                .is_some();
            if !found {
                return Ok(None);
            }
            let mut teams = Vec::new();
            {
                let mut stmt = tx.prepare_cached(
                    "SELECT team_id, role FROM members WHERE id = ?1 AND revoked_at IS NULL ORDER BY team_id",
                )?;
                let rows = stmt.query_map([device.as_slice()], |r| {
                    Ok((r.get::<_, Vec<u8>>(0)?, r.get::<_, String>(1)?))
                })?;
                for r in rows {
                    let (team, role) = r?;
                    teams.push((id_of(team)?, Role::parse(&role)));
                }
            }
            // No team loses its last administrator on the server (SR2-13): another is named first.
            for (team, role) in &teams {
                if *role == Role::Admin {
                    let admins: i64 = tx.query_row(
                        "SELECT COUNT(*) FROM members WHERE team_id = ?1 AND role = 'admin' AND revoked_at IS NULL",
                        [team.as_slice()],
                        |r| r.get(0),
                    )?;
                    if admins <= 1 {
                        return Err(StoreError::LastAdmin);
                    }
                }
            }
            for (team, role) in &teams {
                let admin = *role == Role::Admin;
                take_out(&tx, team, &[Leaving { device, admin }], now)?;
            }
            tx.execute(
                "UPDATE devices SET revoked_at = ?2 WHERE id = ?1",
                params![device.as_slice(), now],
            )?;
            tx.commit()?;
            Ok(Some(teams.into_iter().map(|(t, _)| t).collect()))
        })
        .await
    }

    async fn seen(&self, device: Id, day: i64) -> Result<()> {
        self.run(move |c| {
            c.execute(
                "UPDATE devices SET seen_at = ?2 WHERE id = ?1 AND (seen_at IS NULL OR seen_at < ?2)",
                params![device.as_slice(), day],
            )?;
            Ok(())
        })
        .await
    }

    async fn set_role(&self, team: Id, device: Id, role: Role) -> Result<bool> {
        self.run(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let current: Option<(String, Option<i64>)> = tx
                .query_row(
                    "SELECT role, revoked_at FROM members WHERE id = ?1 AND team_id = ?2",
                    params![device.as_slice(), team.as_slice()],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            let Some((current, revoked)) = current else {
                return Ok(false);
            };
            if Role::parse(&current) == Role::Admin && role != Role::Admin && revoked.is_none() {
                let admins: i64 = tx.query_row(
                    "SELECT COUNT(*) FROM members WHERE team_id = ?1 AND role = 'admin' AND revoked_at IS NULL",
                    [team.as_slice()],
                    |r| r.get(0),
                )?;
                if admins <= 1 {
                    return Err(StoreError::LastAdmin);
                }
            }
            tx.execute(
                "UPDATE memberships SET role = ?3 WHERE device_id = ?1 AND team_id = ?2",
                params![device.as_slice(), team.as_slice(), role.as_str()],
            )?;
            if Role::parse(&current) == Role::Admin && role != Role::Admin {
                end_tokens(&tx, &team, &device)?;
            }
            tx.commit()?;
            Ok(true)
        })
        .await
    }

    async fn token_alerts(&self, team: Id) -> Result<Vec<TokenAlert>> {
        self.run(move |c| {
            let mut stmt = c.prepare_cached(
                "SELECT hash, used_at, reused_at FROM tokens WHERE team_id = ?1 AND reused_at IS NOT NULL ORDER BY reused_at",
            )?;
            let rows = stmt.query_map([team.as_slice()], |r| {
                Ok((r.get::<_, Vec<u8>>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?))
            })?;
            let mut out = Vec::new();
            for row in rows {
                let (hash, used_at, reused_at) = row?;
                out.push(TokenAlert {
                    hash: hash.try_into().map_err(|_| backend("a hash of the wrong length"))?,
                    used_at,
                    reused_at,
                });
            }
            Ok(out)
        })
        .await
    }

    async fn sweep_tokens(&self, now: i64) -> Result<()> {
        self.run(move |c| {
            c.execute(
                "DELETE FROM tokens WHERE expires_at IS NOT NULL AND expires_at + 604800 <= ?1",
                [now],
            )?;
            Ok(())
        })
        .await
    }

    async fn append(
        &self,
        team: Id,
        stream: Stream,
        entry: NewEntry,
        quotas: Quotas,
        page: Page,
    ) -> Result<(Entry, u64)> {
        let loaded = self.loaded.clone();
        self.run(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let out = append_in(&tx, &team, stream, entry, &quotas, page, &loaded)?;
            tx.commit()?;
            Ok(out)
        })
        .await
    }

    async fn read(
        &self,
        team: Id,
        stream: Stream,
        since: u64,
        page: Page,
    ) -> Result<(Vec<Entry>, bool)> {
        let loaded = self.loaded.clone();
        self.run(move |c| read_entries(c, &team, stream, since.saturating_add(1), page, &loaded))
            .await
    }

    async fn last_entries(
        &self,
        team: Id,
        stream: Stream,
        count: u32,
        max: usize,
    ) -> Result<Vec<Entry>> {
        let loaded = self.loaded.clone();
        self.run(move |c| {
            let (table, project) = stream.place();
            let (team_id, project_id) = (team.as_slice(), project.map(|p| p.as_slice()));
            let mut of: Vec<&dyn ToSql> = vec![&team_id, &count];
            of.extend(project_id.as_ref().map(|p| p as &dyn ToSql));
            let ends: (Option<i64>, Option<i64>) = c
                .prepare_cached(&format!(
                    "SELECT MIN(seq), MAX(seq) FROM
                     (SELECT seq FROM {table} WHERE {} ORDER BY seq DESC LIMIT ?2)",
                    of_stream(project, 3)
                ))?
                .query_row(of.as_slice(), |r| Ok((r.get(0)?, r.get(1)?)))?;
            let (Some(first), Some(last)) = ends else {
                return Ok(Vec::new());
            };
            let max = i64::try_from(max).unwrap_or(i64::MAX);
            entries_between(c, &team, stream, first, last, max, &loaded)
        })
        .await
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
        let loaded = self.loaded.clone();
        self.run(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let commits: Option<i64> = tx
                .query_row("SELECT commits FROM teams WHERE id = ?1", [team.as_slice()], |r| r.get(0))
                .optional()?;
            let Some(team_commits) = commits else {
                return Err(StoreError::Drop("the base holds no such team"));
            };
            let page = Page { entries: 1, bytes: usize::MAX };
            let Some(entry) = read_entries(&tx, &team, stream, seq, page, &loaded)?.0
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
                return Err(StoreError::Drop("a void stays: the devices read on past it already"));
            }
            if is_commit {
                let voided: i64 = match project {
                    None => tx.query_row(
                        "SELECT voided FROM team_entries WHERE team_id = ?1 AND seq = ?2",
                        params![team.as_slice(), seq as i64],
                        |r| r.get(0),
                    )?,
                    Some(p) => tx.query_row(
                        "SELECT voided FROM project_entries WHERE team_id = ?1 AND project_id = ?2 AND seq = ?3",
                        params![team.as_slice(), p.as_slice(), seq as i64],
                        |r| r.get(0),
                    )?,
                };
                if voided != 0 {
                    return Err(StoreError::Drop("a commit declared null stays: the devices read on past it already"));
                }
                let stream_commits = match project {
                    None => team_commits,
                    Some(p) => tx.query_row(
                        "SELECT commits FROM projects WHERE team_id = ?1 AND id = ?2",
                        params![team.as_slice(), p.as_slice()],
                        |r| r.get(0),
                    )?,
                };
                if entry.epoch.map(|e| e as i64 + 1) != Some(stream_commits) {
                    return Err(StoreError::Drop(
                        "a later commit follows this one: remove the later ones first",
                    ));
                }
            }
            let size = entry.payload.len() as i64;
            match project {
                None => {
                    tx.execute(
                        "DELETE FROM team_entries WHERE team_id = ?1 AND seq = ?2",
                        params![team.as_slice(), seq as i64],
                    )?;
                    tx.execute(
                        "UPDATE teams SET commits = commits - ?2 WHERE id = ?1",
                        params![team.as_slice(), is_commit as i64],
                    )?;
                }
                Some(p) => {
                    tx.execute(
                        "DELETE FROM project_entries WHERE team_id = ?1 AND project_id = ?2 AND seq = ?3",
                        params![team.as_slice(), p.as_slice(), seq as i64],
                    )?;
                    tx.execute(
                        "UPDATE projects SET commits = commits - ?3 WHERE team_id = ?1 AND id = ?2",
                        params![team.as_slice(), p.as_slice(), is_commit as i64],
                    )?;
                }
            }
            tx.execute(
                "UPDATE teams SET stored = MAX(stored - ?2, 0) WHERE id = ?1",
                params![team.as_slice(), size],
            )?;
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
            tx.execute(
                "INSERT INTO dropped_entries
                 (team_id, project_id, seq, kind, epoch, device_id, written_at, size, digest, operator, at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                params![
                    team.as_slice(),
                    dropped.project.as_ref().map(|p| p.as_slice()),
                    seq as i64,
                    dropped.kind.code(),
                    dropped.epoch.map(|e| e as i64),
                    dropped.device.as_slice(),
                    dropped.written_at,
                    size,
                    dropped.digest.as_slice(),
                    dropped.operator,
                    now
                ],
            )?;
            tx.commit()?;
            Ok(Some(dropped))
        })
        .await
    }

    async fn dropped(&self, team: Id) -> Result<Vec<Dropped>> {
        self.run(move |c| {
            let mut stmt = c.prepare_cached(
                "SELECT project_id, seq, kind, epoch, device_id, written_at, size, digest, operator, at
                 FROM dropped_entries WHERE team_id = ?1 ORDER BY at, rowid",
            )?;
            type Row = (Option<Vec<u8>>, i64, i64, Option<i64>, Vec<u8>, i64, i64, Vec<u8>, String, i64);
            let rows = stmt.query_map([team.as_slice()], |r| -> rusqlite::Result<Row> {
                Ok((
                    r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?,
                    r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?,
                ))
            })?;
            let mut out = Vec::new();
            for row in rows {
                let (project, seq, kind, epoch, device, written_at, size, digest, operator, at) = row?;
                out.push(Dropped {
                    project: project.map(id_of).transpose()?,
                    seq: seq as u64,
                    kind: Kind::from_code(kind),
                    epoch: epoch.map(|e| e as u64),
                    device: id_of(device)?,
                    written_at,
                    size: size as u64,
                    digest: digest.try_into().map_err(|_| backend("a digest of the wrong length"))?,
                    operator,
                    at,
                });
            }
            Ok(out)
        })
        .await
    }

    async fn put_snapshot(
        &self,
        team: Id,
        project: Id,
        snapshot: Snapshot,
        quotas: Quotas,
    ) -> Result<()> {
        self.run(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let stored: i64 = tx.query_row(
                "SELECT stored FROM teams WHERE id = ?1",
                [team.as_slice()],
                |r| r.get(0),
            )?;
            let seq: Option<i64> = tx
                .query_row(
                    "SELECT seq FROM projects WHERE team_id = ?1 AND id = ?2",
                    params![team.as_slice(), project.as_slice()],
                    |r| r.get(0),
                )
                .optional()?;
            if seq.is_none_or(|s| (s as u64) < snapshot.upto) || snapshot.upto == 0 {
                return Err(StoreError::Snapshot("beyond the project's stream"));
            }
            let last: Option<i64> = tx.query_row(
                "SELECT MAX(upto) FROM snapshots WHERE team_id = ?1 AND project_id = ?2",
                params![team.as_slice(), project.as_slice()],
                |r| r.get(0),
            )?;
            if last.is_some_and(|upto| upto as u64 >= snapshot.upto) {
                return Err(StoreError::Snapshot("not after the one kept"));
            }
            let size = snapshot.payload.len() as i64;
            if (stored + size) as u64 > quotas.team_bytes {
                return Err(StoreError::Quota);
            }
            tx.execute(
                "INSERT INTO snapshots (team_id, project_id, upto, device_id, at, payload) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    team.as_slice(),
                    project.as_slice(),
                    snapshot.upto as i64,
                    snapshot.device.as_slice(),
                    snapshot.at,
                    snapshot.payload
                ],
            )?;
            tx.execute(
                "UPDATE teams SET stored = stored + ?2 WHERE id = ?1",
                params![team.as_slice(), size],
            )?;
            tx.commit()?;
            Ok(())
        })
        .await
    }

    async fn snapshot(
        &self,
        team: Id,
        project: Id,
        before: Option<u64>,
    ) -> Result<Option<Snapshot>> {
        self.run(move |c| {
            let before = before.map_or(i64::MAX, |b| b.min(i64::MAX as u64) as i64);
            let row: Option<(i64, Vec<u8>, i64, Vec<u8>)> = c
                .query_row(
                    "SELECT upto, device_id, at, payload FROM snapshots
                     WHERE team_id = ?1 AND project_id = ?2 AND upto < ?3 ORDER BY upto DESC LIMIT 1",
                    params![team.as_slice(), project.as_slice(), before],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )
                .optional()?;
            row.map(|(upto, device, at, payload)| {
                Ok(Snapshot {
                    upto: upto as u64,
                    device: id_of(device)?,
                    at,
                    payload,
                })
            })
            .transpose()
        })
        .await
    }

    async fn snapshot_upto(&self, team: Id, project: Id) -> Result<Option<u64>> {
        self.run(move |c| {
            Ok(c.query_row(
                "SELECT MAX(upto) FROM snapshots WHERE team_id = ?1 AND project_id = ?2",
                params![team.as_slice(), project.as_slice()],
                |r| r.get::<_, Option<i64>>(0),
            )?
            .map(|u| u as u64))
        })
        .await
    }

    async fn flag_snapshot(
        &self,
        team: Id,
        project: Id,
        upto: u64,
        device: Id,
        now: i64,
    ) -> Result<bool> {
        self.run(move |c| {
            let upto = upto.min(i64::MAX as u64) as i64;
            let found = c.execute(
                "UPDATE snapshots SET flagged_by = COALESCE(flagged_by, ?4), flagged_at = COALESCE(flagged_at, ?5)
                 WHERE team_id = ?1 AND project_id = ?2 AND upto = ?3",
                params![team.as_slice(), project.as_slice(), upto, device.as_slice(), now],
            )?;
            Ok(found > 0)
        })
        .await
    }

    async fn remove_snapshot(&self, team: Id, project: Id, upto: u64) -> Result<bool> {
        self.run(move |c| {
            let upto = upto.min(i64::MAX as u64) as i64;
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let size: Option<i64> = tx
                .query_row(
                    "SELECT length(payload) FROM snapshots WHERE team_id = ?1 AND project_id = ?2 AND upto = ?3",
                    params![team.as_slice(), project.as_slice(), upto],
                    |r| r.get(0),
                )
                .optional()?;
            let Some(size) = size else {
                return Ok(false);
            };
            let pruned: i64 = tx
                .query_row(
                    "SELECT pruned FROM projects WHERE team_id = ?1 AND id = ?2",
                    params![team.as_slice(), project.as_slice()],
                    |r| r.get(0),
                )
                .optional()?
                .unwrap_or(0);
            if upto <= pruned {
                return Err(StoreError::Snapshot(
                    "the stream was pruned to it: its messages are gone",
                ));
            }
            tx.execute(
                "DELETE FROM snapshots WHERE team_id = ?1 AND project_id = ?2 AND upto = ?3",
                params![team.as_slice(), project.as_slice(), upto],
            )?;
            tx.execute(
                "UPDATE teams SET stored = stored - ?2 WHERE id = ?1",
                params![team.as_slice(), size],
            )?;
            tx.commit()?;
            Ok(true)
        })
        .await
    }

    async fn unreadable_snapshots(&self, team: Id) -> Result<Vec<Unreadable>> {
        self.run(move |c| {
            let mut stmt = c.prepare_cached(
                "SELECT project_id, upto, device_id, at, flagged_by, flagged_at FROM snapshots
                 WHERE team_id = ?1 AND flagged_at IS NOT NULL ORDER BY flagged_at, project_id, upto",
            )?;
            let rows = stmt.query_map([team.as_slice()], |r| {
                Ok((
                    r.get::<_, Vec<u8>>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, Vec<u8>>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, Vec<u8>>(4)?,
                    r.get::<_, i64>(5)?,
                ))
            })?;
            let mut out = Vec::new();
            for row in rows {
                let (project, upto, device, at, flagged_by, flagged_at) = row?;
                out.push(Unreadable {
                    project: id_of(project)?,
                    upto: upto as u64,
                    device: id_of(device)?,
                    at,
                    flagged_by: id_of(flagged_by)?,
                    flagged_at,
                });
            }
            Ok(out)
        })
        .await
    }

    async fn prune_snapshots(&self, cut: i64) -> Result<u64> {
        self.run(move |c| {
            // For each project, its last snapshot old enough that nobody flagged, when it is past what is pruned.
            let due: Vec<(Vec<u8>, Vec<u8>, i64)> = {
                let mut stmt = c.prepare_cached(
                    "SELECT s.team_id, s.project_id, MAX(s.upto) FROM snapshots s
                     JOIN projects p ON p.team_id = s.team_id AND p.id = s.project_id
                     WHERE s.at <= ?1 AND s.flagged_at IS NULL AND s.upto > p.pruned
                     GROUP BY s.team_id, s.project_id",
                )?;
                let rows = stmt.query_map([cut], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
                rows.collect::<rusqlite::Result<_>>()?
            };
            let mut forgotten = 0u64;
            for (team, project, upto) in due {
                let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
                let (messages, freed): (i64, i64) = tx.query_row(
                    "SELECT COUNT(*), COALESCE(SUM(length(payload)), 0) FROM project_entries
                     WHERE team_id = ?1 AND project_id = ?2 AND kind = 0 AND seq <= ?3",
                    params![team, project, upto],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )?;
                let older: i64 = tx.query_row(
                    "SELECT COALESCE(SUM(length(payload)), 0) FROM snapshots
                     WHERE team_id = ?1 AND project_id = ?2 AND upto < ?3",
                    params![team, project, upto],
                    |r| r.get(0),
                )?;
                tx.execute(
                    "DELETE FROM project_entries WHERE team_id = ?1 AND project_id = ?2 AND kind = 0 AND seq <= ?3",
                    params![team, project, upto],
                )?;
                tx.execute(
                    "DELETE FROM snapshots WHERE team_id = ?1 AND project_id = ?2 AND upto < ?3",
                    params![team, project, upto],
                )?;
                tx.execute(
                    "UPDATE projects SET pruned = ?3 WHERE team_id = ?1 AND id = ?2",
                    params![team, project, upto],
                )?;
                tx.execute(
                    "UPDATE teams SET stored = stored - ?2 WHERE id = ?1",
                    params![team, freed + older],
                )?;
                tx.commit()?;
                forgotten += messages as u64;
            }
            Ok(forgotten)
        })
        .await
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
        self.run(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let exists = tx
                .query_row(
                    "SELECT 1 FROM files WHERE team_id = ?1 AND id = ?2",
                    params![team.as_slice(), file.as_slice()],
                    |_| Ok(()),
                )
                .optional()?
                .is_some();
            if exists {
                return Err(StoreError::Exists);
            }
            let stored: i64 = tx.query_row(
                "SELECT stored FROM teams WHERE id = ?1",
                [team.as_slice()],
                |r| r.get(0),
            )?;
            if stored as u64 + size > quotas.team_bytes {
                return Err(StoreError::Quota);
            }
            tx.execute(
                "INSERT INTO files (team_id, id, size, device_id, at, project_id) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    team.as_slice(),
                    file.as_slice(),
                    size as i64,
                    device.as_slice(),
                    now,
                    project.as_ref().map(|p| p.as_slice())
                ],
            )?;
            tx.execute(
                "UPDATE teams SET stored = stored + ?2 WHERE id = ?1",
                params![team.as_slice(), size as i64],
            )?;
            tx.commit()?;
            Ok(())
        })
        .await
    }

    async fn file(&self, team: Id, file: Id) -> Result<Option<StoredFile>> {
        self.run(move |c| {
            let row = c
                .query_row(
                    "SELECT size, device_id, project_id FROM files WHERE team_id = ?1 AND id = ?2",
                    params![team.as_slice(), file.as_slice()],
                    |r| {
                        Ok((
                            r.get::<_, i64>(0)?,
                            r.get::<_, Vec<u8>>(1)?,
                            r.get::<_, Option<Vec<u8>>>(2)?,
                        ))
                    },
                )
                .optional()?;
            row.map(|(size, device, project)| {
                Ok(StoredFile {
                    size: size as u64,
                    device: id_of(device)?,
                    project: project.map(id_of).transpose()?,
                })
            })
            .transpose()
        })
        .await
    }

    async fn attach_file(&self, team: Id, file: Id, project: Id) -> Result<bool> {
        self.run(move |c| {
            Ok(c.execute(
                "UPDATE files SET project_id = ?3 WHERE team_id = ?1 AND id = ?2 AND project_id IS NULL",
                params![team.as_slice(), file.as_slice(), project.as_slice()],
            )? == 1)
        })
        .await
    }

    async fn delete_file(&self, team: Id, file: Id) -> Result<Option<u64>> {
        self.run(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let size: Option<i64> = tx
                .query_row(
                    "SELECT size FROM files WHERE team_id = ?1 AND id = ?2",
                    params![team.as_slice(), file.as_slice()],
                    |r| r.get(0),
                )
                .optional()?;
            if let Some(size) = size {
                tx.execute(
                    "DELETE FROM files WHERE team_id = ?1 AND id = ?2",
                    params![team.as_slice(), file.as_slice()],
                )?;
                tx.execute(
                    "UPDATE teams SET stored = stored - ?2 WHERE id = ?1",
                    params![team.as_slice(), size],
                )?;
            }
            tx.commit()?;
            Ok(size.map(|s| s as u64))
        })
        .await
    }

    async fn used_bytes(&self, team: Id) -> Result<u64> {
        self.run(move |c| {
            Ok(c.query_row(
                "SELECT stored FROM teams WHERE id = ?1",
                [team.as_slice()],
                |r| r.get::<_, i64>(0),
            )
            .optional()?
            .unwrap_or(0) as u64)
        })
        .await
    }

    async fn counts(&self) -> Result<Counts> {
        self.run(|c| {
            let accounts: i64 = c.query_row("SELECT COUNT(*) FROM accounts", [], |r| r.get(0))?;
            let teams: i64 = c.query_row("SELECT COUNT(*) FROM teams", [], |r| r.get(0))?;
            let (devices, revoked): (i64, i64) =
                c.query_row("SELECT COUNT(*), COUNT(revoked_at) FROM devices", [], |r| {
                    Ok((r.get(0)?, r.get(1)?))
                })?;
            let (memberships, left): (i64, i64) = c.query_row(
                "SELECT COUNT(*), COUNT(revoked_at) FROM memberships",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            Ok(Counts {
                accounts: accounts as u64,
                teams: teams as u64,
                devices: devices as u64,
                revoked_devices: revoked as u64,
                memberships: memberships as u64,
                revoked_memberships: left as u64,
            })
        })
        .await
    }

    async fn access(&self, team: Id, project: Id) -> Result<Option<Access>> {
        self.run(move |c| access_of(c, &team, &project)).await
    }

    async fn set_access(
        &self,
        team: Id,
        project: Id,
        access: Access,
        admin: bool,
        quotas: Quotas,
    ) -> Result<()> {
        self.run(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let before = access_of(&tx, &team, &project)?;
            if before.is_some() && !admin {
                return Err(StoreError::NotAdmin);
            }
            register_project(&tx, &team, &project, &quotas)?;
            let was = before.map_or(0, |a| a.devices_bytes().len() as i64);
            charge(
                &tx,
                &team,
                access.devices_bytes().len() as i64 - was,
                &quotas,
            )?;
            tx.execute(
                "INSERT INTO project_access (team_id, project_id, everyone, devices) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (team_id, project_id) DO UPDATE SET everyone = excluded.everyone, devices = excluded.devices",
                params![team.as_slice(), project.as_slice(), access.everyone as i64, access.devices_bytes()],
            )?;
            tx.commit()?;
            Ok(())
        })
        .await
    }

    async fn open_access(&self, team: Id, project: Id) -> Result<()> {
        self.run(move |c| {
            c.execute(
                "INSERT OR IGNORE INTO project_access (team_id, project_id, everyone, devices) VALUES (?1, ?2, 1, x'')",
                params![team.as_slice(), project.as_slice()],
            )?;
            Ok(())
        })
        .await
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
        self.run(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let current = claim_of(&tx, &team, &project, &ticket)?;
            if current.is_none() {
                register_project(&tx, &team, &project, &quotas)?;
                charge(&tx, &team, ROW_BYTES as i64, &quotas)?;
                let n: i64 = tx.query_row(
                    "SELECT COUNT(*) FROM claims WHERE team_id = ?1 AND project_id = ?2",
                    params![team.as_slice(), project.as_slice()],
                    |r| r.get(0),
                )?;
                if n >= MAX_CLAIMS {
                    return Err(StoreError::TooMany("claims"));
                }
            }
            let ok = holder_ok(
                &tx,
                &team,
                &project,
                current.as_ref().and_then(|c| c.holder),
            )?;
            let to_ok = match ask {
                ClaimAsk::Hand { to, .. } => holder_ok(&tx, &team, &project, Some(to))?,
                _ => true,
            };
            let before = current.clone();
            let claim = decide_with(current, ticket, device, ask, now, lease, ok, to_ok)?;
            put_claim(&tx, &team, &project, &claim)?;
            tx.commit()?;
            Ok((claim, before))
        })
        .await
    }

    async fn claims(&self, team: Id, project: Id) -> Result<Vec<Claim>> {
        self.run(move |c| {
            let mut stmt = c.prepare_cached(&format!(
                "SELECT {CLAIM_COLUMNS} FROM claims WHERE team_id = ?1 AND project_id = ?2 ORDER BY ticket_id"
            ))?;
            let rows = stmt.query_map(params![team.as_slice(), project.as_slice()], claim_row)?;
            Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
        })
        .await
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
        let name = name.to_string();
        self.run(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let current = lease_of(&tx, &team, &name)?;
            if current.is_none() {
                if ask != LeaseAsk::Take {
                    return Err(StoreError::LeaseLost(Box::new(Lease::free(&name))));
                }
                let n: i64 = tx.query_row(
                    "SELECT COUNT(*) FROM team_leases WHERE team_id = ?1",
                    [team.as_slice()],
                    |r| r.get(0),
                )?;
                if n >= MAX_LEASES {
                    return Err(StoreError::TooMany("leases"));
                }
                charge(&tx, &team, ROW_BYTES as i64, &quotas)?;
            }
            let ok = lease_holder_ok(&tx, &team, current.as_ref().and_then(|l| l.holder))?;
            let before = current.clone();
            let lease = decide_lease(current, &name, device, ask, now, length, ok)?;
            put_lease(&tx, &team, &lease)?;
            tx.commit()?;
            Ok((lease, before))
        })
        .await
    }

    async fn lease_of(&self, team: Id, name: &str) -> Result<Lease> {
        let name = name.to_string();
        self.run(move |c| Ok(lease_of(c, &team, &name)?.unwrap_or_else(|| Lease::free(&name))))
            .await
    }

    async fn next_key(&self, team: Id, project: Id, quotas: Quotas) -> Result<u64> {
        self.run(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            register_project(&tx, &team, &project, &quotas)?;
            tx.execute(
                "INSERT INTO project_keys (team_id, project_id, n) VALUES (?1, ?2, 1)
                 ON CONFLICT (team_id, project_id) DO UPDATE SET n = n + 1",
                params![team.as_slice(), project.as_slice()],
            )?;
            let n: i64 = tx.query_row(
                "SELECT n FROM project_keys WHERE team_id = ?1 AND project_id = ?2",
                params![team.as_slice(), project.as_slice()],
                |r| r.get(0),
            )?;
            tx.commit()?;
            Ok(n as u64)
        })
        .await
    }

    async fn claim_server(
        &self,
        public_key: [u8; 32],
        owner_key: Option<[u8; 32]>,
        recover: bool,
        now: i64,
    ) -> Result<AccountDevice> {
        self.run(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let owned = tx
                .prepare("SELECT 1 FROM server_roles WHERE role = 'owner'")?
                .exists([])?;
            if owned && !recover {
                return Err(StoreError::ServerTaken);
            }
            tx.execute("DELETE FROM server_roles WHERE role = 'owner'", [])?;
            let device = new_account(&tx, &public_key, now)?;
            tx.execute(
                "INSERT INTO server_roles (account_id, role, created_at) VALUES (?1, 'owner', ?2)",
                params![device.account.as_slice(), now],
            )?;
            match owner_key {
                Some(k) => tx.execute(
                    "INSERT INTO server_settings (name, value) VALUES ('owner_key', ?1)
                     ON CONFLICT (name) DO UPDATE SET value = excluded.value",
                    [hex::encode(k)],
                )?,
                None => tx.execute("DELETE FROM server_settings WHERE name = 'owner_key'", [])?,
            };
            tx.commit()?;
            Ok(device)
        })
        .await
    }

    async fn server_claim(&self) -> Result<(bool, Option<[u8; 32]>)> {
        self.run(|c| {
            let owned = c
                .prepare("SELECT 1 FROM server_roles WHERE role = 'owner'")?
                .exists([])?;
            let key: Option<String> = c
                .query_row(
                    "SELECT value FROM server_settings WHERE name = 'owner_key'",
                    [],
                    |r| r.get(0),
                )
                .optional()?;
            Ok((
                owned,
                key.and_then(|k| hex::decode(k).ok()?.try_into().ok()),
            ))
        })
        .await
    }

    async fn server_roles(&self) -> Result<Vec<ServerRoleOf>> {
        self.run(|c| {
            let mut stmt = c.prepare_cached(
                "SELECT account_id, role, created_at FROM server_roles ORDER BY created_at, account_id",
            )?;
            let rows = stmt.query_map([], |r| {
                Ok((r.get::<_, Vec<u8>>(0)?, r.get::<_, String>(1)?, r.get(2)?))
            })?;
            let mut out = Vec::new();
            for row in rows {
                let (account, role, since) = row?;
                if let Some(role) = ServerRole::parse(&role) {
                    out.push(ServerRoleOf {
                        account: id_of(account)?,
                        role,
                        since,
                    });
                }
            }
            Ok(out)
        })
        .await
    }

    async fn set_server_role(
        &self,
        account: Id,
        role: ServerRole,
        on: bool,
        now: i64,
    ) -> Result<bool> {
        self.run(move |c| {
            let n = if on {
                let known = c
                    .prepare("SELECT 1 FROM accounts WHERE id = ?1")?
                    .exists([account.as_slice()])?;
                if !known {
                    return Ok(false);
                }
                c.execute(
                    "INSERT INTO server_roles (account_id, role, created_at) VALUES (?1, ?2, ?3)
                     ON CONFLICT (account_id, role) DO NOTHING",
                    params![account.as_slice(), role.as_str(), now],
                )?
            } else {
                c.execute(
                    "DELETE FROM server_roles WHERE account_id = ?1 AND role = ?2",
                    params![account.as_slice(), role.as_str()],
                )?
            };
            Ok(n > 0)
        })
        .await
    }

    async fn policy(&self) -> Result<Option<Policy>> {
        self.run(|c| {
            let text: Option<String> = c
                .query_row(
                    "SELECT value FROM server_settings WHERE name = 'policy'",
                    [],
                    |r| r.get(0),
                )
                .optional()?;
            text.map(|t| serde_json::from_str(&t).map_err(backend))
                .transpose()
        })
        .await
    }

    async fn set_policy(&self, policy: &Policy) -> Result<()> {
        let text = serde_json::to_string(policy).map_err(backend)?;
        self.run(move |c| {
            c.execute(
                "INSERT INTO server_settings (name, value) VALUES ('policy', ?1)
                 ON CONFLICT (name) DO UPDATE SET value = excluded.value",
                [text],
            )?;
            Ok(())
        })
        .await
    }

    async fn server_teams(&self) -> Result<Vec<ServerTeam>> {
        self.run(|c| {
            let mut stmt = c.prepare_cached(
                "SELECT t.id, t.created_at, t.created_by, t.stored, t.suspended_at, t.quota,
                        (SELECT COUNT(DISTINCT d.account_id) FROM members m JOIN devices d ON d.id = m.id
                          WHERE m.team_id = t.id AND m.revoked_at IS NULL),
                        (SELECT COUNT(*) FROM members m WHERE m.team_id = t.id AND m.revoked_at IS NULL)
                 FROM teams t ORDER BY t.created_at, t.id",
            )?;
            let rows = stmt.query_map([], |r| {
                Ok((
                    r.get::<_, Vec<u8>>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, Option<Vec<u8>>>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, Option<i64>>(4)?,
                    r.get::<_, Option<i64>>(5)?,
                    r.get::<_, i64>(6)?,
                    r.get::<_, i64>(7)?,
                ))
            })?;
            let mut out = Vec::new();
            for row in rows {
                let (id, created_at, by, bytes, suspended_at, quota, accounts, devices) = row?;
                out.push(ServerTeam {
                    id: id_of(id)?,
                    created_at,
                    created_by: by.and_then(|b| b.try_into().ok()),
                    accounts: accounts as u64,
                    devices: devices as u64,
                    bytes: bytes.max(0) as u64,
                    suspended_at,
                    quota: quota.map(|q| q.max(0) as u64),
                });
            }
            Ok(out)
        })
        .await
    }

    async fn set_team_suspended(&self, team: Id, at: Option<i64>) -> Result<bool> {
        self.run(move |c| {
            Ok(c.execute(
                "UPDATE teams SET suspended_at = ?2 WHERE id = ?1",
                params![team.as_slice(), at],
            )? > 0)
        })
        .await
    }

    async fn set_team_quota(&self, team: Id, quota: Option<u64>) -> Result<bool> {
        self.run(move |c| {
            Ok(c.execute(
                "UPDATE teams SET quota = ?2 WHERE id = ?1",
                params![
                    team.as_slice(),
                    quota.map(|q| q.min(i64::MAX as u64) as i64)
                ],
            )? > 0)
        })
        .await
    }

    async fn delete_team(&self, team: Id) -> Result<Option<Vec<Id>>> {
        self.run(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let exists = tx
                .prepare("SELECT 1 FROM teams WHERE id = ?1")?
                .exists([team.as_slice()])?;
            if !exists {
                return Ok(None);
            }
            let mut files = Vec::new();
            {
                let mut stmt = tx.prepare("SELECT id FROM files WHERE team_id = ?1")?;
                let rows = stmt.query_map([team.as_slice()], |r| r.get::<_, Vec<u8>>(0))?;
                for row in rows {
                    files.push(id_of(row?)?);
                }
            }
            for table in TEAM_TABLES {
                tx.execute(
                    &format!("DELETE FROM {table} WHERE team_id = ?1"),
                    [team.as_slice()],
                )?;
            }
            tx.execute("DELETE FROM teams WHERE id = ?1", [team.as_slice()])?;
            tx.commit()?;
            Ok(Some(files))
        })
        .await
    }

    async fn total_bytes(&self) -> Result<u64> {
        self.run(|c| {
            let n: i64 = c.query_row("SELECT COALESCE(SUM(stored), 0) FROM teams", [], |r| {
                r.get(0)
            })?;
            Ok(n.max(0) as u64)
        })
        .await
    }

    async fn teams_made_by(&self, account: Id) -> Result<u64> {
        self.run(move |c| {
            let n: i64 = c.query_row(
                "SELECT COUNT(*) FROM teams WHERE created_by = ?1",
                [account.as_slice()],
                |r| r.get(0),
            )?;
            Ok(n as u64)
        })
        .await
    }

    async fn make_team(&self, team: Id, who: Enrollee, policy: Policy, now: i64) -> Result<Device> {
        self.run(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let maker = match who {
                Enrollee::New(key) => new_account(&tx, &key, now)?,
                Enrollee::Signed(device) => tx
                    .query_row(
                        &format!(
                            "SELECT {ACCOUNT_DEVICE_COLUMNS} FROM devices WHERE id = ?1 AND revoked_at IS NULL"
                        ),
                        [device.as_slice()],
                        account_device_row,
                    )
                    .optional()?
                    .map(to_account_device)
                    .transpose()?
                    .ok_or(StoreError::BadToken)?,
            };
            let role = {
                let mut stmt =
                    tx.prepare_cached("SELECT role FROM server_roles WHERE account_id = ?1")?;
                let rows = stmt.query_map([maker.account.as_slice()], |r| r.get::<_, String>(0))?;
                let mut roles = Vec::new();
                for r in rows {
                    roles.extend(ServerRole::parse(&r?));
                }
                roles.into_iter().min()
            };
            let (teams, made): (i64, i64) = tx.query_row(
                "SELECT COUNT(*), COUNT(CASE WHEN created_by = ?1 THEN 1 END) FROM teams",
                [maker.account.as_slice()],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            may_make_team(&policy, role, made as u64, teams as u64)?;
            tx.execute(
                "INSERT INTO teams (id, created_at, created_by) VALUES (?1, ?2, ?3)",
                params![team.as_slice(), now, maker.account.as_slice()],
            )?;
            tx.execute(
                "INSERT INTO memberships (team_id, device_id, role, created_at) VALUES (?1, ?2, 'admin', ?3)",
                params![team.as_slice(), maker.id.as_slice(), now],
            )?;
            tx.commit()?;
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
        })
        .await
    }

    async fn leave_team(&self, team: Id, account: Id, now: i64) -> Result<Vec<Id>> {
        self.run(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let mut leaving = Vec::new();
            let mut admin = false;
            // An administrator of another account stays.
            let mut kept = false;
            {
                let mut stmt = tx.prepare_cached(
                    "SELECT m.id, m.role, d.account_id FROM members m JOIN devices d ON d.id = m.id
                     WHERE m.team_id = ?1 AND m.revoked_at IS NULL ORDER BY m.id",
                )?;
                let rows = stmt.query_map([team.as_slice()], |r| {
                    Ok((
                        r.get::<_, Vec<u8>>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, Vec<u8>>(2)?,
                    ))
                })?;
                for r in rows {
                    let (device, role, of) = r?;
                    let is_admin = Role::parse(&role) == Role::Admin;
                    if of == account {
                        leaving.push(Leaving {
                            device: id_of(device)?,
                            admin: is_admin,
                        });
                        admin |= is_admin;
                    } else {
                        kept |= is_admin;
                    }
                }
            }
            if admin && !kept {
                return Err(StoreError::LastAdmin);
            }
            take_out(&tx, &team, &leaving, now)?;
            tx.commit()?;
            Ok(leaving.into_iter().map(|l| l.device).collect())
        })
        .await
    }

    async fn remove_members(&self, team: Id, by: Id, named: Vec<Id>, now: i64) -> Result<Removal> {
        self.run(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let (leaving, removal) = who_leaves(&places(&tx, &team)?, &by, &named)?;
            take_out(&tx, &team, &leaving, now)?;
            tx.commit()?;
            Ok(removal)
        })
        .await
    }

    async fn put_code(&self, team: Id, code: CodeRow, now: i64, quotas: Quotas) -> Result<bool> {
        self.run(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let taken: Option<Vec<u8>> = tx
                .query_row(
                    "SELECT team_id FROM team_codes WHERE lookup = ?1",
                    params![code.lookup.as_slice()],
                    |r| r.get(0),
                )
                .optional()?;
            if taken.is_some_and(|t| t != team.as_slice()) {
                return Err(StoreError::Exists);
            }
            let before: Option<i64> = tx
                .query_row(
                    "SELECT bytes FROM team_codes WHERE team_id = ?1",
                    params![team.as_slice()],
                    |r| r.get(0),
                )
                .optional()?;
            let bytes = code.bytes();
            charge(&tx, &team, bytes - before.unwrap_or(0), &quotas)?;
            tx.execute(
                "INSERT INTO team_codes (team_id, lookup, card, role, expires_at, set_at, bytes) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                 ON CONFLICT (team_id) DO UPDATE SET lookup = excluded.lookup, card = excluded.card,
                   role = excluded.role, expires_at = excluded.expires_at, set_at = excluded.set_at, bytes = excluded.bytes",
                params![
                    team.as_slice(),
                    code.lookup.as_slice(),
                    code.card,
                    code.role.as_str(),
                    code.expires_at,
                    now,
                    bytes
                ],
            )?;
            tx.commit()?;
            Ok(before.is_some())
        })
        .await
    }

    async fn remove_code(&self, team: Id) -> Result<bool> {
        self.run(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let bytes: Option<i64> = tx
                .query_row(
                    "DELETE FROM team_codes WHERE team_id = ?1 RETURNING bytes",
                    params![team.as_slice()],
                    |r| r.get(0),
                )
                .optional()?;
            let Some(bytes) = bytes else { return Ok(false) };
            charge(&tx, &team, -bytes, &NO_QUOTA)?;
            tx.commit()?;
            Ok(true)
        })
        .await
    }

    async fn code_by_lookup(&self, lookup: [u8; 16], now: i64) -> Result<Option<(Id, CodeRow)>> {
        self.run(move |c| {
            let row = c
                .query_row(
                    "SELECT team_id, lookup, card, role, expires_at, set_at FROM team_codes
                     WHERE lookup = ?1 AND (expires_at IS NULL OR expires_at > ?2)",
                    params![lookup.as_slice(), now],
                    code_row,
                )
                .optional()?;
            Ok(row)
        })
        .await
    }

    async fn code_of(&self, team: Id) -> Result<Option<CodeRow>> {
        self.run(move |c| {
            let row = c
                .query_row(
                    "SELECT team_id, lookup, card, role, expires_at, set_at FROM team_codes WHERE team_id = ?1",
                    params![team.as_slice()],
                    code_row,
                )
                .optional()?;
            Ok(row.map(|(_, r)| r))
        })
        .await
    }

    async fn ask_recovery(&self, hash: [u8; 32], team: Id, now: i64) -> Result<bool> {
        self.run(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let known = tx
                .prepare("SELECT 1 FROM teams WHERE id = ?1")?
                .exists([team.as_slice()])?;
            if !known {
                return Ok(false);
            }
            if tx
                .prepare("SELECT 1 FROM server_recoveries WHERE hash = ?1")?
                .exists([hash.as_slice()])?
            {
                return Ok(true);
            }
            if tx
                .prepare(
                    "SELECT 1 FROM server_recoveries WHERE substr(hash, 1, ?2) = ?1 AND settled_at IS NULL",
                )?
                .exists(params![&hash[..CHECK_BYTES], CHECK_BYTES as i64])?
            {
                return Ok(false);
            }
            let (mine, all): (i64, i64) = tx.query_row(
                "SELECT COALESCE(SUM(team_id = ?1), 0), COUNT(*) FROM server_recoveries WHERE settled_at IS NULL",
                [team.as_slice()],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            if mine >= MAX_RECOVERIES_PER_TEAM || all >= MAX_RECOVERIES {
                return Err(StoreError::TooMany("recoveries that wait"));
            }
            tx.execute(
                "INSERT INTO server_recoveries (hash, team_id, at) VALUES (?1, ?2, ?3)",
                params![hash.as_slice(), team.as_slice(), now],
            )?;
            tx.commit()?;
            Ok(true)
        })
        .await
    }

    async fn recovery(&self, hash: [u8; 32]) -> Result<Option<Recovery>> {
        self.run(move |c| {
            c.query_row(
                "SELECT hash, team_id, at, granted FROM server_recoveries WHERE hash = ?1",
                [hash.as_slice()],
                recovery_row,
            )
            .optional()?
            .map(to_recovery)
            .transpose()
        })
        .await
    }

    async fn recoveries(&self) -> Result<Vec<Recovery>> {
        self.run(|c| {
            let mut stmt = c.prepare_cached(
                "SELECT hash, team_id, at, granted FROM server_recoveries
                 WHERE settled_at IS NULL ORDER BY at, hash",
            )?;
            let rows = stmt.query_map([], recovery_row)?;
            rows.map(|r| to_recovery(r?)).collect()
        })
        .await
    }

    async fn settle_recovery(
        &self,
        hash: [u8; 32],
        grant: bool,
        expires_at: i64,
        now: i64,
    ) -> Result<Option<Recovery>> {
        self.run(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let n = tx.execute(
                "UPDATE server_recoveries SET settled_at = ?2, granted = ?3 WHERE hash = ?1 AND settled_at IS NULL",
                params![hash.as_slice(), now, grant as i64],
            )?;
            if n == 0 {
                return Ok(None);
            }
            let row = to_recovery(tx.query_row(
                "SELECT hash, team_id, at, granted FROM server_recoveries WHERE hash = ?1",
                [hash.as_slice()],
                recovery_row,
            )?)?;
            if grant {
                tx.execute(
                    "INSERT INTO tokens (hash, kind, team_id, created_at, expires_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![
                        hash.as_slice(),
                        TokenKind::Recovery.code(),
                        row.team.as_slice(),
                        now,
                        expires_at
                    ],
                )?;
            }
            tx.commit()?;
            Ok(Some(row))
        })
        .await
    }

    async fn report_entry(&self, report: Report) -> Result<()> {
        self.run(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let project = report.project.map(|p| p.to_vec()).unwrap_or_default();
            let n: i64 = tx.query_row(
                "SELECT COUNT(*) FROM server_reports WHERE team_id = ?1 AND NOT (project_id = ?2 AND seq = ?3)",
                params![report.team.as_slice(), project, report.seq as i64],
                |r| r.get(0),
            )?;
            if n >= MAX_REPORTS_PER_TEAM {
                return Err(StoreError::TooMany("entries to remove that wait"));
            }
            tx.execute(
                "INSERT INTO server_reports (team_id, project_id, seq, digest, device_id, at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6) ON CONFLICT (team_id, project_id, seq) DO NOTHING",
                params![
                    report.team.as_slice(),
                    project,
                    report.seq as i64,
                    report.digest.as_slice(),
                    report.device.as_slice(),
                    report.at
                ],
            )?;
            tx.commit()?;
            Ok(())
        })
        .await
    }

    async fn reports(&self, team: Option<Id>) -> Result<Vec<Report>> {
        self.run(move |c| {
            let mut stmt = c.prepare_cached(
                "SELECT team_id, project_id, seq, digest, device_id, at FROM server_reports
                 WHERE ?1 IS NULL OR team_id = ?1 ORDER BY at, team_id, project_id, seq",
            )?;
            type Row = (Vec<u8>, Vec<u8>, i64, Vec<u8>, Vec<u8>, i64);
            let rows = stmt.query_map(
                params![team.as_ref().map(|t| t.as_slice())],
                |r| -> rusqlite::Result<Row> {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                    ))
                },
            )?;
            let mut out = Vec::new();
            for row in rows {
                let (team, project, seq, digest, device, at) = row?;
                out.push(report_of(team, project, seq, digest, device, at)?);
            }
            Ok(out)
        })
        .await
    }

    async fn forget_report(&self, team: Id, project: Option<Id>, seq: u64) -> Result<bool> {
        let project = project.map(|p| p.to_vec()).unwrap_or_default();
        self.run(move |c| {
            Ok(c.execute(
                "DELETE FROM server_reports WHERE team_id = ?1 AND project_id = ?2 AND seq = ?3",
                params![team.as_slice(), project, seq as i64],
            )? > 0)
        })
        .await
    }

    async fn sweep_recoveries(&self, cut: i64) -> Result<()> {
        self.run(move |c| {
            c.execute(
                "DELETE FROM server_recoveries WHERE COALESCE(settled_at, at) < ?1",
                [cut],
            )?;
            Ok(())
        })
        .await
    }

    async fn setting(&self, name: &str) -> Result<Option<String>> {
        let name = name.to_string();
        self.run(move |c| {
            Ok(c.query_row(
                "SELECT value FROM server_settings WHERE name = ?1",
                [name],
                |r| r.get(0),
            )
            .optional()?)
        })
        .await
    }

    async fn set_setting(&self, name: &str, value: &str) -> Result<()> {
        let (name, value) = (name.to_string(), value.to_string());
        self.run(move |c| {
            c.execute(
                "INSERT INTO server_settings (name, value) VALUES (?1, ?2)
                 ON CONFLICT (name) DO UPDATE SET value = excluded.value",
                params![name, value],
            )?;
            Ok(())
        })
        .await
    }

    async fn copy_to(&self, path: &Path) -> Result<()> {
        let to = path.to_string_lossy().into_owned();
        self.run(move |c| {
            c.execute("VACUUM INTO ?1", [&to])?;
            // What waits for the operator stays here: it is asked again on the server restored.
            let copy = Connection::open(&to)?;
            copy.execute_batch("DELETE FROM server_recoveries; DELETE FROM server_reports;")?;
            Ok(())
        })
        .await
    }

    async fn restore_from(&self, path: &Path) -> Result<u64> {
        check_copy(path)?;
        let from = path.to_string_lossy().into_owned();
        self.run(move |c| {
            c.execute("ATTACH DATABASE ?1 AS archive", [&from])?;
            let restored = (|| {
                let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
                if tx.prepare("SELECT 1 FROM main.teams")?.exists([])? {
                    return Err(StoreError::Exists);
                }
                for (table, columns) in COPIED {
                    let list = column_list(columns);
                    let keep = restored_where(table);
                    let replace = if *table == "server_settings" {
                        "INSERT OR REPLACE"
                    } else {
                        "INSERT"
                    };
                    tx.execute(
                        &format!(
                            "{replace} INTO main.{table} ({list}) SELECT {list} FROM archive.{table}{keep}"
                        ),
                        [],
                    )?;
                }
                let teams: i64 =
                    tx.query_row("SELECT COUNT(*) FROM main.teams", [], |r| r.get(0))?;
                tx.commit()?;
                Ok(teams as u64)
            })();
            let _ = c.execute_batch("DETACH DATABASE archive");
            restored
        })
        .await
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
        self.run(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let one = |sql: &str, p: &[&dyn rusqlite::ToSql]| -> Result<bool> {
                Ok(tx.query_row(sql, p, |_| Ok(())).optional()?.is_some())
            };
            let t = team.as_slice();
            if !one(
                "SELECT 1 FROM team_codes WHERE team_id = ?1 AND lookup = ?2 AND (expires_at IS NULL OR expires_at > ?3)",
                &[&t, &request.lookup.as_slice(), &now],
            )? {
                return Err(StoreError::NoCode);
            }
            if one(
                "SELECT 1 FROM join_blocks WHERE team_id = ?1 AND account_id = ?2",
                &[&t, &account.as_slice()],
            )? {
                return Err(StoreError::Blocked);
            }
            if one(
                "SELECT 1 FROM memberships m JOIN devices d ON d.id = m.device_id
                 WHERE m.team_id = ?1 AND d.account_id = ?2 AND m.revoked_at IS NULL",
                &[&t, &account.as_slice()],
            )? {
                return Err(StoreError::InTeam);
            }
            let before: Option<(Vec<u8>, i64, i64)> = tx
                .query_row(
                    "SELECT device_id, at, state FROM join_requests WHERE team_id = ?1 AND id = ?2",
                    params![t, request.id.as_slice()],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .optional()?;
            if let Some((by, at, state)) = before {
                return if by == device.as_slice() && RequestState::from_code(state) == RequestState::Waiting {
                    Ok(at)
                } else {
                    Err(StoreError::Exists)
                };
            }
            // Its account's request before this one, and those whose time is over, leave with their bytes.
            let gone = "team_id = ?1 AND (account_id = ?2 OR (state = 0 AND at <= ?3) OR ended_at <= ?3)";
            let cut = now - REQUEST_SECS;
            let freed: i64 = tx.query_row(
                &format!("SELECT COALESCE(SUM({REQUEST_BYTES}), 0) FROM join_requests WHERE {gone}"),
                params![t, account.as_slice(), cut],
                |r| r.get(0),
            )?;
            tx.execute(
                &format!("DELETE FROM join_requests WHERE {gone}"),
                params![t, account.as_slice(), cut],
            )?;
            charge(&tx, &team, -freed, &bounds.quotas)?;
            let count = |sql: &str, id: &[u8]| {
                tx.query_row(sql, params![id, cut], |r| {
                    Ok((r.get::<_, i64>(0)?, r.get::<_, Option<i64>>(1)?))
                })
            };
            let (waiting, oldest) = count(
                "SELECT COUNT(*), MIN(at) FROM join_requests WHERE account_id = ?1 AND state = 0 AND at > ?2",
                &account,
            )?;
            if let Some(retry) = room(waiting, oldest, bounds.per_account, now) {
                return Err(StoreError::AccountWaits(retry));
            }
            // Those an administrator sees, and may answer: not those of a device revoked since.
            let (waiting, oldest) = count(
                "SELECT COUNT(*), MIN(r.at) FROM join_requests r JOIN devices d ON d.id = r.device_id
                 WHERE r.team_id = ?1 AND r.state = 0 AND r.at > ?2 AND d.revoked_at IS NULL",
                t,
            )?;
            if let Some(retry) = room(waiting, oldest, bounds.per_team, now) {
                return Err(StoreError::TeamWaits(retry));
            }
            // The account is not empty any more; erased at this moment, it asks for nothing.
            let there = tx.execute(
                "UPDATE accounts SET idle_since = NULL WHERE id = ?1",
                [account.as_slice()],
            )?;
            if there == 0 {
                return Err(StoreError::BadToken);
            }
            let size = request.key_package.len() + request.intro.len() + request.mac.len();
            charge(&tx, &team, size as i64, &bounds.quotas)?;
            tx.execute(
                "INSERT INTO join_requests (team_id, id, account_id, device_id, generation, key_package, intro, mac, at, state)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 0)",
                params![
                    t,
                    request.id.as_slice(),
                    account.as_slice(),
                    device.as_slice(),
                    request.generation as i64,
                    request.key_package,
                    request.intro,
                    request.mac,
                    now
                ],
            )?;
            tx.commit()?;
            Ok(now)
        })
        .await
    }

    async fn requests(&self, team: Id, now: i64) -> Result<Vec<RequestRow>> {
        self.run(move |c| {
            let mut stmt = c.prepare(
                "SELECT r.id, r.device_id, r.generation, r.key_package, r.intro, r.mac, r.at,
                   EXISTS (SELECT 1 FROM memberships m JOIN devices o ON o.id = m.device_id
                     WHERE o.account_id = r.account_id AND m.team_id <> r.team_id AND m.revoked_at IS NULL)
                 FROM join_requests r JOIN devices d ON d.id = r.device_id
                 WHERE r.team_id = ?1 AND r.state = 0 AND r.at > ?2 AND d.revoked_at IS NULL
                 ORDER BY r.at, r.id",
            )?;
            let rows = stmt.query_map(params![team.as_slice(), now - REQUEST_SECS], |r| {
                Ok((
                    r.get::<_, Vec<u8>>(0)?,
                    r.get::<_, Vec<u8>>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                    r.get::<_, i64>(7)? != 0,
                ))
            })?;
            let mut out = Vec::new();
            for row in rows {
                let (id, device, generation, key_package, intro, mac, at, known) = row?;
                out.push(RequestRow {
                    id: id_of(id)?,
                    device: id_of(device)?,
                    generation: generation as u32,
                    key_package,
                    intro,
                    mac,
                    at,
                    known,
                });
            }
            Ok(out)
        })
        .await
    }

    async fn requests_of(&self, device: Id, now: i64) -> Result<Vec<OwnRequest>> {
        self.run(move |c| {
            let mut stmt = c.prepare(
                "SELECT team_id, id, at, state FROM join_requests
                 WHERE device_id = ?1 AND ((state = 0 AND at > ?2) OR ended_at > ?2) ORDER BY at, id",
            )?;
            let rows = stmt.query_map(params![device.as_slice(), now - REQUEST_SECS], |r| {
                Ok((
                    r.get::<_, Vec<u8>>(0)?,
                    r.get::<_, Vec<u8>>(1)?,
                    r.get(2)?,
                    r.get::<_, i64>(3)?,
                ))
            })?;
            let mut out = Vec::new();
            for row in rows {
                let (team, id, at, state) = row?;
                out.push(OwnRequest {
                    team: id_of(team)?,
                    id: id_of(id)?,
                    at,
                    state: RequestState::from_code(state),
                });
            }
            Ok(out)
        })
        .await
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
        let loaded = self.loaded.clone();
        self.run(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            // Read again here (ESC-917): an administrator taken out since the route let them through lets no one in.
            is_admin(&tx, &team, &entry.by)?;
            let Some((device, _)) = waiting(&tx, &team, &request, now)? else {
                return entered_already(&tx, &team, &request, &entry)?.ok_or(StoreError::NoRequest);
            };
            // The commit's epoch, not the team's once it is in: the newcomer's leaf comes with the next one.
            let entered = entry.epoch as i64;
            let (commit, welcome, role) = entry.entries(now);
            let (commit, _) = append_in(&tx, &team, Stream::Team, commit, &quotas, page, &loaded)?;
            let (welcome, _) = append_in(&tx, &team, Stream::Team, welcome, &quotas, page, &loaded)?;
            let count: i64 = tx.query_row(
                "SELECT COUNT(*) FROM members WHERE team_id = ?1 AND revoked_at IS NULL",
                [team.as_slice()],
                |r| r.get(0),
            )?;
            if count >= quotas.devices as i64 {
                return Err(StoreError::TooMany("devices"));
            }
            tx.execute(
                "INSERT INTO memberships (team_id, device_id, role, created_at, entered_epoch) VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT (team_id, device_id) DO UPDATE SET role = excluded.role, revoked_at = NULL,
                   created_at = excluded.created_at, entered_epoch = excluded.entered_epoch,
                   invited_by = NULL, recovery = NULL",
                params![team.as_slice(), device.as_slice(), role.as_str(), now, entered],
            )?;
            end_request(&tx, &team, &request, RequestState::Accepted, now)?;
            tx.commit()?;
            Ok(Accepted::Now(device, commit, welcome))
        })
        .await
    }

    async fn refuse_request(
        &self,
        team: Id,
        request: Id,
        block: bool,
        now: i64,
    ) -> Result<Option<(Id, Id)>> {
        self.run(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let Some((device, account)) = waiting(&tx, &team, &request, now)? else {
                return Ok(None);
            };
            end_request(&tx, &team, &request, RequestState::Refused, now)?;
            if block {
                tx.execute(
                    "INSERT INTO join_blocks (team_id, account_id, at) VALUES (?1, ?2, ?3)
                     ON CONFLICT (team_id, account_id) DO NOTHING",
                    params![team.as_slice(), account.as_slice(), now],
                )?;
            }
            tx.commit()?;
            Ok(Some((account, device)))
        })
        .await
    }

    async fn cancel_request(&self, team: Id, request: Id, device: Id) -> Result<bool> {
        self.run(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let mine: Option<i64> = tx
                .query_row(
                    &format!(
                        "SELECT {REQUEST_BYTES} FROM join_requests
                         WHERE team_id = ?1 AND id = ?2 AND device_id = ?3 AND state = 0"
                    ),
                    params![team.as_slice(), request.as_slice(), device.as_slice()],
                    |r| r.get(0),
                )
                .optional()?;
            let Some(size) = mine else { return Ok(false) };
            tx.execute(
                "DELETE FROM join_requests WHERE team_id = ?1 AND id = ?2",
                params![team.as_slice(), request.as_slice()],
            )?;
            charge(&tx, &team, -size, &NO_QUOTA)?;
            tx.commit()?;
            Ok(true)
        })
        .await
    }

    async fn sweep_requests(&self, now: i64) -> Result<u64> {
        self.run(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let over = REQUESTS_OVER.replace("{cut}", "?1");
            let cut = now - REQUEST_SECS;
            let freed: Vec<(Vec<u8>, i64)> = tx
                .prepare(&format!(
                    "SELECT team_id, SUM({REQUEST_BYTES}) FROM join_requests WHERE {over} GROUP BY team_id"
                ))?
                .query_map([cut], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<rusqlite::Result<_>>()?;
            if freed.is_empty() {
                return Ok(0);
            }
            let n = tx.execute(&format!("DELETE FROM join_requests WHERE {over}"), [cut])?;
            for (team, bytes) in freed {
                charge(&tx, &id_of(team)?, -bytes, &NO_QUOTA)?;
            }
            tx.commit()?;
            Ok(n as u64)
        })
        .await
    }

    async fn sweep_accounts(&self, now: i64, empty: i64) -> Result<u64> {
        self.run(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            tx.execute(
                &format!(
                    "UPDATE accounts AS a SET idle_since = NULL
                     WHERE a.idle_since IS NOT NULL AND (NOT ({ACCOUNT_EMPTY}) OR {LEFT_SINCE})"
                ),
                [],
            )?;
            tx.execute(
                &format!(
                    "UPDATE accounts AS a SET idle_since = ?1 WHERE a.idle_since IS NULL AND {ACCOUNT_EMPTY}"
                ),
                [now],
            )?;
            // What is noted now is empty: the two lines above left nothing else noted.
            let gone: Vec<Vec<u8>> = tx
                .prepare("SELECT id FROM accounts WHERE idle_since <= ?1")?
                .query_map([now - empty], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            for account in &gone {
                for sql in ERASE_ACCOUNT {
                    tx.execute(&sql.replace("{id}", "?1"), [account.as_slice()])?;
                }
            }
            tx.commit()?;
            Ok(gone.len() as u64)
        })
        .await
    }
}

/// The SQLite file of a backup as a restoration takes it: whole, a base of protocol 2, its tables ours (never a view).
/// A column a newer schema added is added to it, empty.
pub(crate) fn check_copy(path: &Path) -> Result<()> {
    let c = Connection::open_with_flags(
        path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    c.pragma_update(None, "trusted_schema", "OFF")?;
    let sound: String = c.query_row("PRAGMA integrity_check(1)", [], |r| r.get(0))?;
    if sound != "ok" {
        return Err(backend("the base of the archive is damaged"));
    }
    if old_base(&c)? {
        return Err(StoreError::OldBase);
    }
    for (table, columns) in COPIED {
        let ours = c
            .prepare("SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1")?
            .exists([table])?;
        if !ours {
            return Err(backend("the base of the archive misses a table"));
        }
        for (column, kind) in *columns {
            let has = c
                .prepare(&format!(
                    "SELECT 1 FROM pragma_table_info('{table}') WHERE name = '{column}'"
                ))?
                .exists([])?;
            if !has {
                let kind = match kind {
                    Col::Blob => "BLOB",
                    Col::Int | Col::Bool => "INTEGER",
                    Col::Text => "TEXT",
                };
                c.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN {column} {kind}"))?;
            }
        }
    }
    Ok(())
}

/// The columns added to a base of protocol 2 made before: a team suspended by the operator, and its own quota (MT-2);
/// since when an account is empty, and the bytes of a code counted in the quota (MT-9); who made a token; a device that
/// waits for its admission, and the token it entered with (ESC-909); whose invitation a token is, and by whose a member
/// came (ESC-914); the epoch a member came at, and whether by a recovery (ESC-917). The one list: a server's base
/// (`migrate`) and the copy of a PostgreSQL one (`new_copy`) get the same columns, those a backup carries (`COPIED`).
const ADDED: &[(&str, &str, &str)] = &[
    ("teams", "suspended_at", "INTEGER"),
    ("teams", "quota", "INTEGER"),
    ("accounts", "idle_since", "INTEGER"),
    ("team_codes", "bytes", "INTEGER NOT NULL DEFAULT 0"),
    ("tokens", "created_by", "BLOB"),
    ("tokens", "asked_by", "BLOB"),
    ("memberships", "invited_by", "BLOB"),
    ("memberships", "entered_epoch", "INTEGER"),
    ("memberships", "recovery", "INTEGER"),
    ("devices", "pending_until", "INTEGER"),
    ("devices", "grant_hash", "BLOB"),
];

fn add_columns(c: &Connection) -> Result<()> {
    for (table, column, kind) in ADDED {
        let has = c
            .prepare(&format!(
                "SELECT 1 FROM pragma_table_info('{table}') WHERE name = '{column}'"
            ))?
            .exists([])?;
        if !has {
            c.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN {column} {kind}"))?;
        }
    }
    Ok(())
}

/// A new SQLite file with the schema, empty: what the copy of a PostgreSQL base is written in.
pub(crate) fn new_copy(path: &Path) -> Result<Connection> {
    let c = Connection::open(path)?;
    c.execute_batch(SCHEMA)?;
    c.execute_batch(
        &SERVER_SCHEMA
            .replace("{BLOB}", "BLOB")
            .replace("{INT}", "INTEGER"),
    )?;
    add_columns(&c)?;
    Ok(c)
}

/// Writes rows of `table` in a copy, in one transaction.
pub(crate) fn write_rows(
    c: &mut Connection,
    table: &str,
    columns: &[(&str, Col)],
    rows: Vec<Vec<Cell>>,
) -> Result<()> {
    let marks = (1..=columns.len())
        .map(|i| format!("?{i}"))
        .collect::<Vec<_>>()
        .join(", ");
    let tx = c.transaction()?;
    {
        let mut stmt = tx.prepare_cached(&format!(
            "INSERT INTO {table} ({}) VALUES ({marks})",
            column_list(columns)
        ))?;
        for row in rows {
            stmt.execute(rusqlite::params_from_iter(row.into_iter().map(
                |cell| match cell {
                    Cell::Blob(v) => rusqlite::types::Value::from(v),
                    Cell::Int(v) => v.into(),
                    Cell::Bool(v) => v.map(i64::from).into(),
                    Cell::Text(v) => v.into(),
                },
            )))?;
        }
    }
    tx.commit()?;
    Ok(())
}

/// Reads the rows of `table` of a copy that a restoration takes, `some` at a time, to `each` (in the order of the
/// file).
pub(crate) fn read_rows(
    c: &Connection,
    table: &str,
    columns: &[(&str, Col)],
    each: &mut dyn FnMut(Vec<Cell>) -> Result<()>,
) -> Result<()> {
    let mut stmt = c.prepare(&format!(
        "SELECT {} FROM {table}{}",
        column_list(columns),
        restored_where(table)
    ))?;
    let mut rows = stmt.query([])?;
    while let Some(r) = rows.next()? {
        let mut row = Vec::with_capacity(columns.len());
        for (i, (_, kind)) in columns.iter().enumerate() {
            row.push(match kind {
                Col::Blob => Cell::Blob(r.get(i)?),
                Col::Int => Cell::Int(r.get(i)?),
                Col::Bool => Cell::Bool(r.get::<_, Option<i64>>(i)?.map(|v| v != 0)),
                Col::Text => Cell::Text(r.get(i)?),
            });
        }
        each(row)?;
    }
    Ok(())
}

type RecoveryRow = (Vec<u8>, Vec<u8>, i64, Option<i64>);

fn recovery_row(r: &rusqlite::Row) -> rusqlite::Result<RecoveryRow> {
    Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
}

fn to_recovery((hash, team, at, granted): RecoveryRow) -> Result<Recovery> {
    Ok(Recovery {
        hash: hash
            .try_into()
            .map_err(|_| backend("a hash of the wrong length"))?,
        team: id_of(team)?,
        at,
        granted: granted.map(|g| g != 0),
    })
}

/// A request to remove an entry, from its columns (an empty project: the team's stream).
pub(crate) fn report_of(
    team: Vec<u8>,
    project: Vec<u8>,
    seq: i64,
    digest: Vec<u8>,
    device: Vec<u8>,
    at: i64,
) -> Result<Report> {
    Ok(Report {
        team: id_of(team)?,
        project: (!project.is_empty()).then(|| id_of(project)).transpose()?,
        seq: seq as u64,
        digest: digest
            .try_into()
            .map_err(|_| backend("a digest of the wrong length"))?,
        device: id_of(device)?,
        at,
    })
}

/// The bytes of a request, as they count in the quota.
const REQUEST_BYTES: &str = "LENGTH(key_package) + LENGTH(intro) + LENGTH(mac)";

/// A request that waits at `now`, its device not revoked: its device and its account.
fn waiting(c: &Connection, team: &Id, request: &Id, now: i64) -> Result<Option<(Id, Id)>> {
    let row: Option<(Vec<u8>, Vec<u8>)> = c
        .query_row(
            "SELECT r.device_id, r.account_id FROM join_requests r JOIN devices d ON d.id = r.device_id
             WHERE r.team_id = ?1 AND r.id = ?2 AND r.state = 0 AND r.at > ?3 AND d.revoked_at IS NULL",
            params![team.as_slice(), request.as_slice(), now - REQUEST_SECS],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    row.map(|(d, a)| Ok((id_of(d)?, id_of(a)?))).transpose()
}

/// Whether `entry` is the one that let this request in (SR7-01): its commit is the live one of its epoch, by the same
/// device, the same bytes, and its Welcome the entry after it.
fn entered_already(
    c: &Connection,
    team: &Id,
    request: &Id,
    entry: &Entrance,
) -> Result<Option<Accepted>> {
    let seq: Option<i64> = c
        .query_row(
            "SELECT e.seq FROM team_entries e
             JOIN team_entries w ON w.team_id = e.team_id AND w.seq = e.seq + 1
             JOIN join_requests r ON r.team_id = e.team_id AND r.id = ?2 AND r.state = ?3
             WHERE e.team_id = ?1 AND e.kind = 1 AND e.epoch = ?4 AND e.voided = 0 AND e.device_id = ?5
               AND e.payload = ?6 AND w.kind = 0 AND w.device_id = ?5 AND w.payload = ?7",
            params![
                team.as_slice(),
                request.as_slice(),
                RequestState::Accepted.code(),
                entry.epoch as i64,
                entry.by.as_slice(),
                entry.commit,
                entry.welcome
            ],
            |r| r.get(0),
        )
        .optional()?;
    Ok(seq.map(|seq| Accepted::Already {
        commit: seq as u64,
        welcome: seq as u64 + 1,
    }))
}

/// A request answered: its bytes leave, its answer stays for the device that asked.
fn end_request(
    c: &Connection,
    team: &Id,
    request: &Id,
    state: RequestState,
    now: i64,
) -> Result<()> {
    let size: i64 = c.query_row(
        &format!("SELECT {REQUEST_BYTES} FROM join_requests WHERE team_id = ?1 AND id = ?2"),
        params![team.as_slice(), request.as_slice()],
        |r| r.get(0),
    )?;
    c.execute(
        "UPDATE join_requests SET state = ?3, ended_at = ?4, key_package = X'', intro = X'', mac = X''
         WHERE team_id = ?1 AND id = ?2",
        params![team.as_slice(), request.as_slice(), state.code(), now],
    )?;
    charge(c, team, -size, &NO_QUOTA)
}

fn code_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<(Id, CodeRow)> {
    let team: Vec<u8> = r.get(0)?;
    let lookup: Vec<u8> = r.get(1)?;
    let role: String = r.get(3)?;
    let bad = |i| rusqlite::Error::InvalidColumnType(i, "id".into(), rusqlite::types::Type::Blob);
    Ok((
        team.try_into().map_err(|_| bad(0))?,
        CodeRow {
            lookup: lookup.try_into().map_err(|_| bad(1))?,
            card: r.get(2)?,
            role: Role::parse(&role),
            expires_at: r.get(4)?,
            set_at: r.get(5)?,
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{ClaimAsk, Store, StoreError, MAX_CLAIMS};

    /// ESC-859: a base of protocol 1 (its devices in a team, `devices.team_id`) is refused as it is, with what to do,
    /// and nothing of it changes: no table of protocol 2 is made beside it.
    #[tokio::test]
    async fn a_base_of_protocol_1_is_refused_and_left_as_it_is() {
        let dir = tempfile::tempdir().unwrap();
        let store = Sqlite::open(&dir.path().join("team.db")).unwrap();
        store
            .run(move |c| {
                c.execute_batch(
                    "CREATE TABLE teams (id BLOB PRIMARY KEY, created_at INTEGER NOT NULL, seq INTEGER NOT NULL DEFAULT 0,
                        commits INTEGER NOT NULL DEFAULT 0, stored INTEGER NOT NULL DEFAULT 0);
                     CREATE TABLE devices (id BLOB PRIMARY KEY, team_id BLOB NOT NULL REFERENCES teams(id),
                        public_key BLOB NOT NULL UNIQUE, role TEXT NOT NULL, created_at INTEGER NOT NULL,
                        revoked_at INTEGER);",
                )?;
                Ok(())
            })
            .await
            .unwrap();
        let refused = store.migrate().await.unwrap_err();
        assert!(matches!(refused, StoreError::OldBase));
        assert_eq!(
            refused.to_string(),
            "base d'une version d'avant : exporte tes équipes, puis repars d'un volume vide"
        );
        let made: bool = store
            .run(|c| {
                Ok(c.prepare(
                    "SELECT 1 FROM sqlite_master WHERE name IN ('accounts', 'memberships', 'members')",
                )?
                .exists([])?)
            })
            .await
            .unwrap();
        assert!(!made);
        // A new base, then a base of protocol 2 opened again: no refusal.
        let fresh = Sqlite::open(&dir.path().join("fresh.db")).unwrap();
        fresh.migrate().await.unwrap();
        fresh.migrate().await.unwrap();
    }

    /// TU-2: a day kept never goes back, a later one replaces it; the members of a team see it.
    #[tokio::test]
    async fn the_last_passage_is_a_day_that_only_moves_on() {
        let dir = tempfile::tempdir().unwrap();
        let store = Sqlite::open(&dir.path().join("team.db")).unwrap();
        store.migrate().await.unwrap();
        let team = [1u8; 16];
        let device = store.create_account([3u8; 32], 0).await.unwrap().id;
        store.create_team(team, device, 0).await.unwrap();
        assert_eq!(store.device(device).await.unwrap().unwrap().seen_at, None);
        store.seen(device, 2 * 86_400).await.unwrap();
        store.seen(device, 86_400).await.unwrap();
        assert_eq!(
            store.device(device).await.unwrap().unwrap().seen_at,
            Some(2 * 86_400)
        );
        store.seen(device, 3 * 86_400).await.unwrap();
        let all = store.devices(team).await.unwrap();
        assert_eq!(all[0].seen_at, Some(3 * 86_400));
    }

    /// A project holds `MAX_CLAIMS` claims at most (TS-18): one more ticket is refused, one held already is still
    /// taken again. The claims are written straight into the base, as the routes would take long to make so many.
    #[tokio::test]
    async fn a_project_holds_a_bounded_number_of_claims() {
        let dir = tempfile::tempdir().unwrap();
        let store = Sqlite::open(&dir.path().join("team.db")).unwrap();
        store.migrate().await.unwrap();
        let (team, project, device) = ([1u8; 16], [2u8; 16], [3u8; 16]);
        store
            .run(move |c| {
                let tx = c.transaction()?;
                tx.execute(
                    "INSERT INTO teams (id, created_at) VALUES (?1, 0)",
                    [team.as_slice()],
                )?;
                {
                    let mut insert = tx.prepare(
                        "INSERT INTO claims (team_id, project_id, ticket_id, holder, until, token, version, claimed_at, renewed_at, last_holder)
                         VALUES (?1, ?2, ?3, NULL, 0, 1, 1, 0, 0, NULL)",
                    )?;
                    for i in 0..MAX_CLAIMS {
                        let mut ticket = [0u8; 16];
                        ticket[..8].copy_from_slice(&i.to_be_bytes());
                        insert.execute(params![team.as_slice(), project.as_slice(), ticket.as_slice()])?;
                    }
                }
                tx.commit()?;
                Ok(())
            })
            .await
            .unwrap();
        let take = ClaimAsk::Take { expected: None };
        let quotas = Quotas {
            team_bytes: 1 << 30,
            commit_bytes: 1 << 30,
            devices: 500,
            projects: 10,
        };
        let refused = store
            .claim(team, project, [9; 16], device, take, 10, 600, quotas)
            .await;
        assert!(
            matches!(refused, Err(StoreError::TooMany("claims"))),
            "{refused:?}"
        );
        // Another project has its own count.
        assert!(store
            .claim(team, [5; 16], [9; 16], device, take, 10, 600, quotas)
            .await
            .is_ok());
    }

    /// SR2-10: an error of the base is told by its kind alone, never by its text, which can quote a value of the
    /// request (an id).
    #[tokio::test]
    async fn an_error_of_the_base_quotes_no_value() {
        let dir = tempfile::tempdir().unwrap();
        let store = Sqlite::open(&dir.path().join("team.db")).unwrap();
        store.migrate().await.unwrap();
        let id = "abababababababababababababababab";
        let e = store
            .run(move |c| {
                c.execute(&format!("INSERT INTO nowhere VALUES (x'{id}')"), [])?;
                Ok(())
            })
            .await
            .unwrap_err();
        let text = e.to_string();
        assert!(!text.contains(id), "{text}");
        assert!(!text.contains("nowhere"), "{text}");
        assert!(text.starts_with("the base: sqlite: "), "{text}");
    }
}
