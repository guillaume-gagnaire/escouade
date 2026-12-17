//! The backup of the team server and its restoration, from « Gérer le serveur » › Sauvegarde (MT-10,
//! `docs/TEAM-MULTI.md` §13 and §4.5), for its owner alone.
//!
//! **The archive** (a tar): `escouade-team-backup.json` (its format, its version, when), `team.db` (the base as of one
//! instant, by `VACUUM INTO`, or copied from PostgreSQL in one transaction), and `files/<team>/<file>` (each file the
//! base names, from the disk or S3). Its content is what the server holds: already encrypted end to end. **It never
//! holds the private key of the server's certificate** (`tls/`), nor its audit key: the archive is built from the base
//! and the file store alone, and no other file of the data folder is read. The server that restores it has its own.
//!
//! **The restoration**, on a new server that has been taken: refused as soon as it holds a team. It takes the accounts,
//! the devices, the teams and everything of them, the operators and the policy; the owner stays the one who took this
//! server. The archive is read by its names (nothing is extracted by a path it gives), its base checked first, its files
//! put one by one, the base filled last in one transaction: a restoration that fails leaves a server without a team,
//! ready for another.
//!
//! Both are moved by pieces ([`PIECE`]), so that neither a proxy's time limit nor a cut connection loses a large one:
//! the server makes or reads the archive beside, in `<data>/transfer`, removed once done, at the next start, or after
//! an hour without a word.

use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use axum::body::Bytes;
use axum::extract::{Path as InPath, Request, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};

use crate::server::Manager;
use crate::transport::{body, Cbor, Problem};
use crate::util::{id_from_hex, now, Id};
use crate::{App, Shared};
use escouade_audit::event::ServerChange;

/// A piece of an archive as it travels, at most.
pub const PIECE: usize = 4 << 20;
/// An archive nobody asks for any more is forgotten.
const IDLE: Duration = Duration::from_secs(3600);
const FORMAT: u32 = 1;
const MANIFEST: &str = "escouade-team-backup.json";
const BASE: &str = "team.db";
const FILES: &str = "files";

#[derive(Debug, Serialize, Deserialize)]
struct Manifest {
    format: u32,
    /// The server that made it, and when (seconds since 1970).
    version: String,
    at: i64,
}

pub mod wire {
    use super::*;

    /// Where a backup or a restoration is.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum TransferStep {
        /// Nothing under way.
        #[default]
        None,
        /// The archive comes, by pieces (a restoration).
        Receiving,
        /// The server makes the archive, or puts its content in place.
        Working,
        /// The archive waits to be taken (a backup), or is in place (a restoration).
        Done,
        Failed,
    }

    #[derive(Clone, Debug, Default, Serialize, Deserialize)]
    pub struct ServerTransfer {
        pub step: TransferStep,
        /// The size of the archive, and what came of it.
        pub size: u64,
        pub received: u64,
        /// The teams a restoration put in place.
        pub teams: u64,
        /// Why it failed: a stable code.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub error: Option<String>,
    }

    #[derive(Debug, Serialize, Deserialize)]
    pub struct RestoreBegin {
        pub size: u64,
    }
}

use wire::*;

#[derive(Default)]
struct Under {
    state: ServerTransfer,
    touched: Option<Instant>,
}

/// The backup and the restoration under way, one at a time each.
pub struct Transfers {
    dir: PathBuf,
    backup: Mutex<Under>,
    restore: Mutex<Under>,
}

fn lock(m: &Mutex<Under>) -> std::sync::MutexGuard<'_, Under> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Transfers {
    /// What a start finds of before is removed.
    pub fn open(data: &Path) -> std::io::Result<Transfers> {
        let dir = data.join("transfer");
        match std::fs::remove_dir_all(&dir) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        Ok(Transfers {
            dir,
            backup: Default::default(),
            restore: Default::default(),
        })
    }

    fn file(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }

    fn make_dir(&self) -> std::io::Result<()> {
        let mut b = std::fs::DirBuilder::new();
        b.recursive(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt as _;
            b.mode(0o700);
        }
        b.create(&self.dir)
    }

    /// Forgets an archive left for an hour.
    pub fn sweep(&self) {
        for (m, file) in [(&self.backup, "backup.tar"), (&self.restore, "restore.tar")] {
            let mut u = lock(m);
            let left = u.touched.is_some_and(|t| t.elapsed() > IDLE);
            if left && u.state.step != TransferStep::Working {
                *u = Under::default();
                let _ = std::fs::remove_file(self.file(file));
            }
        }
    }
}

fn state_of(m: &Mutex<Under>) -> ServerTransfer {
    lock(m).state.clone()
}

fn set(m: &Mutex<Under>, state: ServerTransfer) {
    *lock(m) = Under {
        state,
        touched: Some(Instant::now()),
    };
}

fn busy() -> Problem {
    Problem::new(
        StatusCode::CONFLICT,
        "busy",
        "a backup or a restoration is under way already",
    )
}

fn io(e: std::io::Error) -> Problem {
    tracing::error!("the archive: {}", e.kind());
    Problem::internal()
}

fn failed(code: &str) -> ServerTransfer {
    ServerTransfer {
        step: TransferStep::Failed,
        error: Some(code.into()),
        ..Default::default()
    }
}

const OWNER: &str = "makes a backup of it or restores one";

// ---------- the backup ----------

/// `POST /v2/server/backup`: the archive is made, beside; `GET` says when it is ready.
pub async fn make(
    State(app): State<Shared>,
    m: Manager,
) -> Result<(StatusCode, Cbor<ServerTransfer>), Problem> {
    m.owner(OWNER)?;
    {
        let mut u = lock(&app.transfers.backup);
        if u.state.step == TransferStep::Working
            || lock(&app.transfers.restore).state.step == TransferStep::Working
        {
            return Err(busy());
        }
        u.state = ServerTransfer {
            step: TransferStep::Working,
            ..Default::default()
        };
        u.touched = Some(Instant::now());
    }
    let (device, ip) = (m.signed.device.id, m.signed.ip);
    let shared = app.clone();
    tokio::spawn(async move {
        let state = match write_archive(&shared).await {
            Ok(size) => {
                shared
                    .audit
                    .server_changed(&device, ip, ServerChange::BackupMade, None, None);
                let at = now().to_string();
                if let Err(e) = shared
                    .store
                    .set_setting(crate::operate::BACKUP_AT, &at)
                    .await
                {
                    tracing::warn!("the hour of the backup: {e}");
                }
                tracing::info!(size, "a backup is made, for the server's owner");
                ServerTransfer {
                    step: TransferStep::Done,
                    size,
                    ..Default::default()
                }
            }
            Err(e) => {
                tracing::error!("the backup: {e}");
                let _ = std::fs::remove_file(shared.transfers.file("backup.tar"));
                failed(e.code())
            }
        };
        set(&shared.transfers.backup, state);
    });
    Ok((StatusCode::ACCEPTED, Cbor(state_of(&app.transfers.backup))))
}

#[derive(Debug, thiserror::Error)]
enum ArchiveError {
    #[error(transparent)]
    Store(Box<crate::db::StoreError>),
    #[error(transparent)]
    Blobs(#[from] crate::files::BlobError),
    /// Said by its kind: a path holds ids.
    #[error("{}", .0.kind())]
    Io(#[from] std::io::Error),
    #[error("the archive is not a backup of a team server: {0}")]
    Shape(&'static str),
    #[error("the archive comes from a newer server")]
    Newer,
}

impl From<crate::db::StoreError> for ArchiveError {
    fn from(e: crate::db::StoreError) -> Self {
        Self::Store(Box::new(e))
    }
}

impl ArchiveError {
    fn code(&self) -> &'static str {
        use crate::db::StoreError as S;
        match self {
            ArchiveError::Store(e) => match **e {
                S::Exists => "not_new",
                S::OldBase => "old_base",
                _ => "base",
            },
            ArchiveError::Blobs(_) => "files",
            ArchiveError::Io(e) if e.kind() == std::io::ErrorKind::StorageFull => "disk_full",
            ArchiveError::Io(_) => "disk",
            ArchiveError::Shape(_) => "not_a_backup",
            ArchiveError::Newer => "newer",
        }
    }
}

fn header(size: u64, at: i64) -> tar::Header {
    let mut h = tar::Header::new_gnu();
    h.set_size(size);
    h.set_mode(0o600);
    h.set_mtime(at.max(0) as u64);
    h.set_entry_type(tar::EntryType::Regular);
    h.set_cksum();
    h
}

/// The archive in `<data>/transfer/backup.tar`: its size.
async fn write_archive(app: &App) -> Result<u64, ArchiveError> {
    let t = &app.transfers;
    t.make_dir()?;
    let copy = t.file("backup.db");
    let _ = std::fs::remove_file(&copy);
    let archive = t.file("backup.tar");
    let made = async {
        app.store.copy_to(&copy).await?;
        let files = files_of(&copy)?;
        let at = now();
        let manifest = serde_json::to_vec_pretty(&Manifest {
            format: FORMAT,
            version: app.update.current().to_string(),
            at,
        })
        .map_err(std::io::Error::other)?;
        let from = copy.clone();
        let to = archive.clone();
        let mut tar = tokio::task::spawn_blocking(move || -> std::io::Result<_> {
            let mut tar = tar::Builder::new(std::io::BufWriter::new(private(&to)?));
            tar.append_data(
                &mut header(manifest.len() as u64, at),
                MANIFEST,
                &manifest[..],
            )?;
            let mut base = std::fs::File::open(&from)?;
            let size = base.metadata()?.len();
            tar.append_data(&mut header(size, at), BASE, &mut base)?;
            Ok(tar)
        })
        .await
        .map_err(std::io::Error::other)??;
        for (team, file) in files {
            // A file whose bytes are not there (its sending cut, or removed meanwhile) is left out.
            let Some(bytes) = app.blobs.get(&team, &file).await? else {
                continue;
            };
            let name = format!("{FILES}/{}", crate::files::key(&team, &file));
            tar = tokio::task::spawn_blocking(move || -> std::io::Result<_> {
                tar.append_data(&mut header(bytes.len() as u64, at), name, &bytes[..])?;
                Ok(tar)
            })
            .await
            .map_err(std::io::Error::other)??;
        }
        let size = tokio::task::spawn_blocking(move || -> std::io::Result<u64> {
            let out = tar.into_inner()?;
            let out = out.into_inner().map_err(|e| e.into_error())?;
            out.sync_all()?;
            Ok(out.metadata()?.len())
        })
        .await
        .map_err(std::io::Error::other)??;
        Ok(size)
    }
    .await;
    let _ = std::fs::remove_file(&copy);
    made
}

/// A new file nobody else on the machine reads.
fn private(path: &Path) -> std::io::Result<std::fs::File> {
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        o.mode(0o600);
    }
    o.open(path)
}

/// The files the copy of the base names.
fn files_of(copy: &Path) -> Result<Vec<(Id, Id)>, ArchiveError> {
    let c = rusqlite::Connection::open(copy).map_err(crate::db::StoreError::from)?;
    let mut stmt = c
        .prepare("SELECT team_id, id FROM files ORDER BY team_id, id")
        .map_err(crate::db::StoreError::from)?;
    let rows = stmt
        .query_map([], |r| {
            Ok((r.get::<_, Vec<u8>>(0)?, r.get::<_, Vec<u8>>(1)?))
        })
        .map_err(crate::db::StoreError::from)?;
    let mut out = Vec::new();
    for row in rows {
        let (team, file) = row.map_err(crate::db::StoreError::from)?;
        if let (Ok(team), Ok(file)) = (team.try_into(), file.try_into()) {
            out.push((team, file));
        }
    }
    Ok(out)
}

/// `GET /v2/server/backup`.
pub async fn backup_state(
    State(app): State<Shared>,
    m: Manager,
) -> Result<Cbor<ServerTransfer>, Problem> {
    m.owner(OWNER)?;
    Ok(Cbor(state_of(&app.transfers.backup)))
}

/// `GET /v2/server/backup/{offset}`: a piece of the archive, from its byte `offset`.
pub async fn piece(
    State(app): State<Shared>,
    m: Manager,
    InPath(offset): InPath<u64>,
) -> Result<Response, Problem> {
    m.owner(OWNER)?;
    {
        let mut u = lock(&app.transfers.backup);
        if u.state.step != TransferStep::Done || offset > u.state.size {
            return Err(Problem::not_found());
        }
        u.touched = Some(Instant::now());
    }
    let path = app.transfers.file("backup.tar");
    let bytes = tokio::task::spawn_blocking(move || -> std::io::Result<Vec<u8>> {
        let mut f = std::fs::File::open(path)?;
        f.seek(SeekFrom::Start(offset))?;
        let mut out = Vec::new();
        f.take(PIECE as u64).read_to_end(&mut out)?;
        Ok(out)
    })
    .await
    .map_err(|_| Problem::internal())?
    .map_err(io)?;
    Ok((
        [(
            axum::http::header::CONTENT_TYPE,
            axum::http::HeaderValue::from_static("application/octet-stream"),
        )],
        bytes,
    )
        .into_response())
}

/// `DELETE /v2/server/backup`: the archive taken, or no longer wanted.
pub async fn forget(State(app): State<Shared>, m: Manager) -> Result<StatusCode, Problem> {
    m.owner(OWNER)?;
    let mut u = lock(&app.transfers.backup);
    if u.state.step == TransferStep::Working {
        return Err(busy());
    }
    *u = Under::default();
    let _ = std::fs::remove_file(app.transfers.file("backup.tar"));
    Ok(StatusCode::NO_CONTENT)
}

// ---------- the restoration ----------

fn not_new() -> Problem {
    Problem::new(
        StatusCode::CONFLICT,
        "not_new",
        "this server holds teams already: a backup is restored on a new server alone",
    )
}

/// `POST /v2/server/restore` `{size}`: the archive is about to come, by pieces. Refused when the server holds a team.
pub async fn begin_restore(
    State(app): State<Shared>,
    m: Manager,
    Cbor(req): Cbor<RestoreBegin>,
) -> Result<Cbor<ServerTransfer>, Problem> {
    m.owner(OWNER)?;
    let teams = app
        .store
        .counts()
        .await
        .map_err(crate::api::store_problem)?
        .teams;
    if teams > 0 {
        return Err(not_new());
    }
    if req.size == 0 || req.size > 1 << 50 {
        return Err(Problem::bad_request("bad_size", "an archive has a size"));
    }
    let mut u = lock(&app.transfers.restore);
    if u.state.step == TransferStep::Working {
        return Err(busy());
    }
    app.transfers.make_dir().map_err(io)?;
    private(&app.transfers.file("restore.tar")).map_err(io)?;
    u.state = ServerTransfer {
        step: TransferStep::Receiving,
        size: req.size,
        ..Default::default()
    };
    u.touched = Some(Instant::now());
    Ok(Cbor(u.state.clone()))
}

/// `PUT /v2/server/restore/{offset}`: a piece of the archive, at the byte the server is at; a piece sent again after a
/// cut takes the place of the same one.
pub async fn put_piece(
    State(app): State<Shared>,
    m: Manager,
    InPath(offset): InPath<u64>,
    req: Request,
) -> Result<Cbor<ServerTransfer>, Problem> {
    m.owner(OWNER)?;
    let bytes: Bytes = body::read(req, PIECE).await?;
    let mut u = lock(&app.transfers.restore);
    let s = &u.state;
    let end = offset.saturating_add(bytes.len() as u64);
    if s.step != TransferStep::Receiving || offset > s.received || end > s.size {
        return Err(Problem::new(
            StatusCode::CONFLICT,
            "bad_piece",
            "this piece is not the one the server waits for",
        ));
    }
    (|| -> std::io::Result<()> {
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .open(app.transfers.file("restore.tar"))?;
        f.set_len(offset)?;
        f.seek(SeekFrom::End(0))?;
        f.write_all(&bytes)
    })()
    .map_err(io)?;
    u.state.received = end;
    u.touched = Some(Instant::now());
    Ok(Cbor(u.state.clone()))
}

/// `GET /v2/server/restore`.
pub async fn restore_state(
    State(app): State<Shared>,
    m: Manager,
) -> Result<Cbor<ServerTransfer>, Problem> {
    m.owner(OWNER)?;
    Ok(Cbor(state_of(&app.transfers.restore)))
}

/// `POST /v2/server/restore/apply`: the archive came whole: its content put in place, beside; `GET` says when it is.
pub async fn apply(
    State(app): State<Shared>,
    m: Manager,
) -> Result<(StatusCode, Cbor<ServerTransfer>), Problem> {
    m.owner(OWNER)?;
    {
        let backup = lock(&app.transfers.backup);
        let mut u = lock(&app.transfers.restore);
        if backup.state.step == TransferStep::Working || u.state.step == TransferStep::Working {
            return Err(busy());
        }
        if u.state.step != TransferStep::Receiving || u.state.received != u.state.size {
            return Err(Problem::new(
                StatusCode::CONFLICT,
                "bad_piece",
                "the archive did not come whole",
            ));
        }
        u.state.step = TransferStep::Working;
    }
    let (device, ip) = (m.signed.device.id, m.signed.ip);
    let shared = app.clone();
    tokio::spawn(async move {
        let state = match read_archive(&shared).await {
            Ok(teams) => {
                shared.server.reload(&shared).await;
                shared
                    .audit
                    .server_changed(&device, ip, ServerChange::BackupRestored, None, None);
                tracing::info!(teams, "a backup is restored on this new server");
                ServerTransfer {
                    step: TransferStep::Done,
                    teams,
                    ..Default::default()
                }
            }
            Err(e) => {
                tracing::error!("the restoration: {e}");
                failed(e.code())
            }
        };
        let _ = std::fs::remove_file(shared.transfers.file("restore.tar"));
        let _ = std::fs::remove_file(shared.transfers.file("restore.db"));
        set(&shared.transfers.restore, state);
    });
    Ok((StatusCode::ACCEPTED, Cbor(state_of(&app.transfers.restore))))
}

/// What an entry of the archive is, by its exact name: anything else is refused.
enum Named {
    Manifest,
    Base,
    File(Id, Id),
}

fn named(path: &Path) -> Option<Named> {
    let text = path.to_str()?;
    match text {
        MANIFEST => Some(Named::Manifest),
        BASE => Some(Named::Base),
        _ => {
            let (folder, rest) = text.split_once('/')?;
            let (team, file) = rest.split_once('/')?;
            if folder != FILES {
                return None;
            }
            Some(Named::File(id_from_hex(team)?, id_from_hex(file)?))
        }
    }
}

/// Reads the archive in `<data>/transfer/restore.tar` and puts its content in place: how many teams.
async fn read_archive(app: &App) -> Result<u64, ArchiveError> {
    let archive = app.transfers.file("restore.tar");
    let copy = app.transfers.file("restore.db");
    // First pass: what it is, its base, the files it names. Nothing of the server moves.
    let (from, base) = (archive.clone(), copy.clone());
    tokio::task::spawn_blocking(move || check_archive(&from, &base))
        .await
        .map_err(std::io::Error::other)??;
    let known: std::collections::HashSet<(Id, Id)> = files_of(&copy)?.into_iter().collect();

    // Second pass: its files, one by one in the store; then its base, at once.
    let (send, mut files) = tokio::sync::mpsc::channel::<((Id, Id), Vec<u8>)>(2);
    let max = app.limits.max_file.max(MAX_RESTORED_FILE) as u64;
    let reading = tokio::task::spawn_blocking(move || -> Result<(), ArchiveError> {
        let mut tar = tar::Archive::new(std::io::BufReader::new(std::fs::File::open(&archive)?));
        for entry in tar.entries()? {
            let entry = entry?;
            let path = entry.path()?.into_owned();
            if let Some(Named::File(team, file)) = named(&path) {
                if !known.contains(&(team, file)) {
                    continue;
                }
                if entry.size() > max {
                    return Err(ArchiveError::Shape("a file too large"));
                }
                let mut bytes = Vec::new();
                entry.take(max).read_to_end(&mut bytes)?;
                if send.blocking_send(((team, file), bytes)).is_err() {
                    return Ok(());
                }
            }
        }
        Ok(())
    });
    let mut put = Vec::new();
    let filled = async {
        while let Some(((team, file), bytes)) = files.recv().await {
            app.blobs.put(&team, &file, Bytes::from(bytes)).await?;
            put.push((team, file));
        }
        reading.await.map_err(std::io::Error::other)??;
        Ok::<u64, ArchiveError>(app.store.restore_from(&copy).await?)
    }
    .await;
    if filled.is_err() {
        for (team, file) in put {
            let _ = app.blobs.delete(&team, &file).await;
        }
    }
    filled
}

/// The largest file a restoration reads whole: past what any server takes of a device.
const MAX_RESTORED_FILE: usize = 64 << 20;

/// The manifest read, the base of the archive written at `copy`, every entry known by its name.
fn check_archive(archive: &Path, copy: &Path) -> Result<(), ArchiveError> {
    let mut tar = tar::Archive::new(std::io::BufReader::new(std::fs::File::open(archive)?));
    let (mut manifest, mut base) = (false, false);
    for entry in tar
        .entries()
        .map_err(|_| ArchiveError::Shape("not a tar"))?
    {
        let mut entry = entry.map_err(|_| ArchiveError::Shape("not a tar"))?;
        if !entry.header().entry_type().is_file() {
            return Err(ArchiveError::Shape("an entry that is no file"));
        }
        let path = entry
            .path()
            .map_err(|_| ArchiveError::Shape("a name"))?
            .into_owned();
        match named(&path) {
            Some(Named::Manifest) if !manifest => {
                let mut text = Vec::new();
                entry.take(64 << 10).read_to_end(&mut text)?;
                let m: Manifest = serde_json::from_slice(&text)
                    .map_err(|_| ArchiveError::Shape("its manifest"))?;
                if m.format > FORMAT {
                    return Err(ArchiveError::Newer);
                }
                manifest = true;
            }
            Some(Named::Base) if manifest && !base => {
                std::io::copy(&mut entry, &mut private(copy)?)?;
                base = true;
            }
            Some(Named::File(..)) if base => {}
            _ => return Err(ArchiveError::Shape("an entry of another name")),
        }
    }
    if !(manifest && base) {
        return Err(ArchiveError::Shape("no base"));
    }
    crate::db::check_copy(copy)?;
    Ok(())
}
