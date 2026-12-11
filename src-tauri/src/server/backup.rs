//! « Sauvegarder le serveur » (ESC-35, docs/REMOTE.md « Sauvegarder le serveur »): the server archives itself while
//! it runs, and streams the archive (`tar.gz`) to the computer that asked, through that computer's connection; the
//! computer seals it under a passphrase typed there (`backupseal`). Nothing of the archive is ever written on the
//! server: its bytes go from the walk to the connection through a few chunks in memory.
//!
//! **What it holds** ([`parts`]): Escouade's data folder (the state and its copies, the devices, `secrets.json`, the
//! conversations, the plugins), the harnesses' folders and their accounts, `.ssh` and git's settings of the server's
//! user, and, unless left out, the projects and their worktrees (the work not pushed with them). Not what is made
//! again: `node_modules`, a folder marked by `CACHEDIR.TAG` (cargo's `target`…), the data folder's caches and
//! temporary folders.
//!
//! **Consistent while it runs**: the state is saved first; each file is read whole, read again when it changed
//! during its reading, and said changed when it still did; a SQLite base is copied by SQLite itself (`VACUUM INTO`,
//! one read transaction), its `-wal` and `-shm` left out; git's lock files are left out (a write under way). What the
//! agents in a turn write meanwhile may be taken in the middle, as after a cut of power: the screen says it.

use flate2::write::GzEncoder;
use serde::Serialize;
use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::mpsc::{sync_channel, Receiver, RecvTimeoutError, SyncSender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The bytes of a chunk sent to the computer.
pub const CHUNK: usize = 1 << 20;
/// The chunks the walk may hold ahead of the computer.
const AHEAD: usize = 8;
/// How long a read waits for the next chunk.
const READ_WAIT: Duration = Duration::from_secs(120);
/// A backup no read for this long is let go (the computer left).
const STALE: Duration = Duration::from_secs(300);
/// A file read whole in memory, to be read again when it changed; a larger one is streamed.
const WHOLE: u64 = 32 << 20;
/// The names of files said changed, at most.
const MAX_CHANGED: usize = 20;

/// The entries of the server's home that go with it, when they are there: the harnesses' folders and their accounts,
/// the server's SSH keys and git's settings.
pub const HOME_ENTRIES: &[&str] = &[
    ".claude",
    ".claude.json",
    ".codex",
    ".copilot",
    ".gemini",
    ".cursor",
    ".grok",
    ".vibe",
    ".config/opencode",
    ".local/share/opencode",
    ".config/gh",
    ".config/glab-cli",
    ".config/git",
    ".ssh",
    ".gitconfig",
    ".git-credentials",
];

/// The data folder's own folders that are made again: caches, temporary folders, the programs it downloads.
pub const DATA_SKIPPED: &[&str] = &["cache", "plugin-temp", "agent-temp", "tools", TEMP];

/// Where a SQLite base is copied while it goes into the archive, in the data folder; emptied at each backup.
pub const TEMP: &str = "backup-temp";

/// A part of the archive: a folder or a file of the server, and its name in the archive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    pub path: PathBuf,
    pub name: String,
}

/// The name of `path` in the archive: `home/<path from the home>`, else `outside/<path without its root>`.
pub fn archive_name(home: &Path, path: &Path) -> String {
    let (prefix, rest) = match path.strip_prefix(home) {
        Ok(rest) => ("home", rest),
        Err(_) => ("outside", path),
    };
    let mut name = String::from(prefix);
    for c in rest.components() {
        if let Component::Normal(n) = c {
            name.push('/');
            name.push_str(&n.to_string_lossy());
        }
    }
    name
}

/// What goes in the archive: the data folder, the [`HOME_ENTRIES`] there, and with `projects` the projects' folders
/// and the agents' worktrees. A part inside another is left to it.
pub fn parts(home: &Path, data: &Path, projects: &[PathBuf], with_projects: bool) -> Vec<Part> {
    let mut paths: Vec<PathBuf> = vec![data.to_path_buf()];
    paths.extend(
        HOME_ENTRIES
            .iter()
            .map(|e| home.join(e))
            .filter(|p| p.symlink_metadata().is_ok()),
    );
    if with_projects {
        paths.extend(projects.iter().filter(|p| p.is_dir()).cloned());
    }
    // A part inside another, or said twice, is left to the other.
    let kept: Vec<PathBuf> = paths
        .iter()
        .enumerate()
        .filter(|(i, p)| {
            !paths
                .iter()
                .enumerate()
                .any(|(j, q)| (q != *p && p.starts_with(q)) || (q == *p && j < *i))
        })
        .map(|(_, p)| p.clone())
        .collect();
    kept.into_iter()
        .map(|path| Part {
            name: archive_name(home, &path),
            path,
        })
        .collect()
}

/// What a backup did, as the screen and the journal say it.
#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    /// Files archived.
    pub files: u64,
    /// Their bytes, before compression.
    pub bytes: u64,
    /// SQLite bases copied by SQLite.
    pub bases: u64,
    /// Folders left out as made again (`node_modules`, `CACHEDIR.TAG`).
    pub skipped: u64,
    /// Files that kept changing while read (their names, from the archive's root), the first [`MAX_CHANGED`].
    pub changed: Vec<String>,
    /// How many did.
    pub changed_count: u64,
    /// Files that could not be read (gone, refused), how many.
    pub unreadable: u64,
}

/// The walk's bounds: what it leaves out.
struct Walk<'a> {
    data: &'a Path,
    temp: PathBuf,
    /// Folders left out by their path (the projects, when they do not go).
    left: &'a [PathBuf],
    summary: Summary,
}

const SQLITE: &[u8; 16] = b"SQLite format 3\0";

fn is_sqlite(path: &Path) -> bool {
    let mut head = [0u8; 16];
    std::fs::File::open(path)
        .and_then(|mut f| f.read_exact(&mut head))
        .is_ok()
        && &head == SQLITE
}

/// A SQLite base's companion (`-wal`, `-shm`, `-journal`), its base beside it.
fn companion(path: &Path) -> bool {
    let name = path.file_name().map(|n| n.to_string_lossy().to_string());
    let Some(name) = name else { return false };
    ["-wal", "-shm", "-journal"].iter().any(|s| {
        name.strip_suffix(s)
            .is_some_and(|base| path.with_file_name(base).is_file())
    })
}

/// A lock of git's (`index.lock`, `HEAD.lock`…), inside a `.git` folder: a write under way.
fn git_lock(path: &Path) -> bool {
    path.extension().is_some_and(|e| e == "lock")
        && path.components().any(|c| c.as_os_str() == ".git")
}

/// A folder made again: `node_modules`, or one marked by `CACHEDIR.TAG`.
fn made_again(dir: &Path) -> bool {
    dir.file_name().is_some_and(|n| n == "node_modules") || dir.join("CACHEDIR.TAG").is_file()
}

fn stamp(meta: &std::fs::Metadata) -> (u64, Option<std::time::SystemTime>) {
    (meta.len(), meta.modified().ok())
}

/// A reader of exactly `len` bytes: zeros when the file grew shorter meanwhile.
struct Exact<R> {
    inner: R,
    left: u64,
    short: bool,
}

impl<R: Read> Read for Exact<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.left == 0 {
            return Ok(0);
        }
        let want = buf.len().min(self.left as usize);
        // A read refused mid-file (a file locked, a placeholder gone) ends it there, like a file cut short.
        let n = if self.short {
            0
        } else {
            self.inner.read(&mut buf[..want]).unwrap_or(0)
        };
        let n = if n == 0 {
            self.short = true;
            buf[..want].fill(0);
            want
        } else {
            n
        };
        self.left -= n as u64;
        Ok(n)
    }
}

impl Walk<'_> {
    /// An entry that could not be archived counted unreadable, the archive going on; a write refused (the computer
    /// gone, [`Chunks`]) stops it.
    fn kept(&mut self, done: io::Result<()>, name: &str) -> io::Result<()> {
        match done {
            Err(e) if e.kind() == io::ErrorKind::BrokenPipe => Err(e),
            Err(e) => {
                log::warn!("server backup: {name} not archived: {e}");
                self.summary.unreadable += 1;
                Ok(())
            }
            Ok(()) => Ok(()),
        }
    }

    fn changed(&mut self, name: &str) {
        self.summary.changed_count += 1;
        if self.summary.changed.len() < MAX_CHANGED {
            self.summary.changed.push(name.to_string());
        }
    }

    fn header(meta: &std::fs::Metadata) -> tar::Header {
        let mut h = tar::Header::new_gnu();
        h.set_metadata_in_mode(meta, tar::HeaderMode::Complete);
        h
    }

    fn file<W: Write>(
        &mut self,
        b: &mut tar::Builder<W>,
        path: &Path,
        name: &str,
    ) -> io::Result<()> {
        if is_sqlite(path) {
            return self.base(b, path, name);
        }
        let Ok(meta) = std::fs::metadata(path) else {
            self.summary.unreadable += 1;
            return Ok(());
        };
        if meta.len() <= WHOLE {
            // Read whole, again when it changed meanwhile (twice at most).
            let mut last = None;
            for _ in 0..3 {
                let Ok(before) = std::fs::metadata(path) else {
                    break;
                };
                let Ok(bytes) = std::fs::read(path) else {
                    break;
                };
                let after = std::fs::metadata(path).ok();
                let same = after
                    .as_ref()
                    .is_some_and(|a| stamp(a) == stamp(&before) && a.len() == bytes.len() as u64);
                last = Some((before, bytes));
                if same {
                    let (m, bytes) = last.take().unwrap();
                    return self.append(b, &m, name, &bytes);
                }
            }
            let Some((m, bytes)) = last else {
                self.summary.unreadable += 1;
                return Ok(());
            };
            self.changed(name);
            return self.append(b, &m, name, &bytes);
        }
        // Too large to hold: streamed at the size it had, said changed when it moved.
        let Ok(f) = std::fs::File::open(path) else {
            self.summary.unreadable += 1;
            return Ok(());
        };
        let mut h = Self::header(&meta);
        let mut reader = Exact {
            inner: f,
            left: meta.len(),
            short: false,
        };
        b.append_data(&mut h, name, &mut reader)?;
        let moved = std::fs::metadata(path)
            .map(|a| stamp(&a) != stamp(&meta))
            .unwrap_or(true);
        if moved || reader.short {
            self.changed(name);
        }
        self.summary.files += 1;
        self.summary.bytes += meta.len();
        Ok(())
    }

    fn append<W: Write>(
        &mut self,
        b: &mut tar::Builder<W>,
        meta: &std::fs::Metadata,
        name: &str,
        bytes: &[u8],
    ) -> io::Result<()> {
        let mut h = Self::header(meta);
        h.set_size(bytes.len() as u64);
        b.append_data(&mut h, name, bytes)?;
        self.summary.files += 1;
        self.summary.bytes += bytes.len() as u64;
        Ok(())
    }

    /// A SQLite base copied by SQLite (one read transaction), then archived and its copy removed.
    fn base<W: Write>(
        &mut self,
        b: &mut tar::Builder<W>,
        path: &Path,
        name: &str,
    ) -> io::Result<()> {
        let copy = self
            .temp
            .join(format!("{}.db", uuid::Uuid::new_v4().simple()));
        let made = (|| -> rusqlite::Result<()> {
            let c = rusqlite::Connection::open_with_flags(
                path,
                rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY
                    | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
            )?;
            c.busy_timeout(Duration::from_secs(10))?;
            c.execute("VACUUM INTO ?1", [copy.to_string_lossy().as_ref()])?;
            Ok(())
        })();
        let out = match made {
            Ok(()) => {
                let Ok(meta) = std::fs::metadata(path) else {
                    let _ = std::fs::remove_file(&copy);
                    self.summary.unreadable += 1;
                    return Ok(());
                };
                let bytes = std::fs::read(&copy);
                let _ = std::fs::remove_file(&copy);
                match bytes {
                    Ok(bytes) => {
                        self.summary.bases += 1;
                        self.append(b, &meta, name, &bytes)
                    }
                    Err(_) => {
                        self.summary.unreadable += 1;
                        Ok(())
                    }
                }
            }
            Err(e) => {
                let _ = std::fs::remove_file(&copy);
                log::warn!("server backup: {name} not copied by SQLite ({e}), read as a file");
                // Not a base SQLite opens (a header alone): as a file.
                let Ok(meta) = std::fs::metadata(path) else {
                    self.summary.unreadable += 1;
                    return Ok(());
                };
                match std::fs::read(path) {
                    Ok(bytes) => self.append(b, &meta, name, &bytes),
                    Err(_) => {
                        self.summary.unreadable += 1;
                        Ok(())
                    }
                }
            }
        };
        out
    }

    fn walk<W: Write>(
        &mut self,
        b: &mut tar::Builder<W>,
        path: &Path,
        name: &str,
    ) -> io::Result<()> {
        let Ok(meta) = std::fs::symlink_metadata(path) else {
            self.summary.unreadable += 1;
            return Ok(());
        };
        let ft = meta.file_type();
        if ft.is_symlink() {
            if let Ok(target) = std::fs::read_link(path) {
                let mut h = Self::header(&meta);
                h.set_entry_type(tar::EntryType::Symlink);
                h.set_size(0);
                if b.append_link(&mut h, name, &target).is_err() {
                    self.summary.unreadable += 1;
                }
            }
            return Ok(());
        }
        if ft.is_file() {
            if companion(path) || git_lock(path) || own_key(self.data, path) {
                return Ok(());
            }
            let done = self.file(b, path, name);
            return self.kept(done, name);
        }
        if !ft.is_dir() {
            // A socket, a pipe: nothing to keep.
            return Ok(());
        }
        if self.left.iter().any(|l| l == path) || made_again(path) {
            self.summary.skipped += 1;
            return Ok(());
        }
        if path.parent() == Some(self.data)
            && path
                .file_name()
                .is_some_and(|n| DATA_SKIPPED.iter().any(|s| n == *s))
        {
            return Ok(());
        }
        let mut h = Self::header(&meta);
        h.set_entry_type(tar::EntryType::Directory);
        h.set_size(0);
        let done = b.append_data(&mut h, format!("{name}/"), io::empty());
        self.kept(done, name)?;
        let mut entries: Vec<_> = match std::fs::read_dir(path) {
            Ok(r) => r.flatten().map(|e| e.path()).collect(),
            Err(_) => {
                self.summary.unreadable += 1;
                return Ok(());
            }
        };
        entries.sort();
        for e in entries {
            let child = format!(
                "{name}/{}",
                e.file_name().unwrap_or_default().to_string_lossy()
            );
            self.walk(b, &e, &child)?;
        }
        Ok(())
    }
}

/// The private key of the server's own certificate (EX-0, § 4.5), and its files under way: never in a backup. A server
/// restored draws a new key, and its devices add it again (its certificate changed without a signature).
fn own_key(data: &Path, path: &Path) -> bool {
    path.parent() == Some(data.join(escouade_cert::own::DIR).as_path())
        && path.file_name().is_some_and(|n| {
            let n = n.to_string_lossy();
            n != escouade_cert::own::CERT_FILE
                && n != escouade_cert::own::ID_FILE
                && n != escouade_cert::own::NAMES_FILE
                && n != escouade_cert::own::ROTATIONS_FILE
        })
}

/// The archive of `parts` written to `out` as a `tar.gz`; what it did. `left`: folders left out (the projects, when
/// they do not go). A write refused (the computer left) stops it.
pub fn archive<W: Write>(
    out: W,
    data: &Path,
    parts: &[Part],
    left: &[PathBuf],
) -> io::Result<(Summary, W)> {
    let temp = data.join(TEMP);
    let _ = std::fs::remove_dir_all(&temp);
    std::fs::create_dir_all(&temp)?;
    let gz = GzEncoder::new(out, flate2::Compression::fast());
    let mut b = tar::Builder::new(gz);
    b.follow_symlinks(false);
    let mut w = Walk {
        data,
        temp: temp.clone(),
        left,
        summary: Summary::default(),
    };
    let walked = (|| {
        for p in parts {
            w.walk(&mut b, &p.path, &p.name)?;
        }
        b.into_inner()?.finish()
    })();
    let _ = std::fs::remove_dir_all(&temp);
    walked.map(|out| (w.summary, out))
}

/// A writer that sends its bytes by chunks to the computer's reads; refused once they stopped.
struct Chunks {
    tx: SyncSender<Vec<u8>>,
    buf: Vec<u8>,
}

impl Write for Chunks {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.buf.extend_from_slice(bytes);
        if self.buf.len() >= CHUNK {
            self.flush()?;
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        if self.buf.is_empty() {
            return Ok(());
        }
        let chunk = std::mem::replace(&mut self.buf, Vec::with_capacity(CHUNK));
        self.tx
            .send(chunk)
            .map_err(|_| io::Error::new(io::ErrorKind::BrokenPipe, "the backup was let go"))
    }
}

/// The home of the server whose data folder is `data`: the user's (`HOME`), the e2e's in a build of development
/// (`ESCOUADE_BROWSE_HOME`). In the crate's tests, the one a test gave, or none: never the user's.
pub fn home(data: &Path) -> PathBuf {
    #[cfg(test)]
    {
        test_homes()
            .as_ref()
            .and_then(|m| m.get(data).cloned())
            .unwrap_or_else(|| data.join("no-home"))
    }
    #[cfg(not(test))]
    {
        let _ = data;
        crate::receiveproject::home()
    }
}

#[cfg(test)]
static TEST_HOMES: Mutex<Option<HashMap<PathBuf, PathBuf>>> = Mutex::new(None);

#[cfg(test)]
fn test_homes() -> std::sync::MutexGuard<'static, Option<HashMap<PathBuf, PathBuf>>> {
    TEST_HOMES.lock().unwrap_or_else(|e| e.into_inner())
}

/// The home of the server of `data` in a test of the crate.
#[cfg(test)]
pub fn set_test_home(data: &Path, home: &Path) {
    test_homes()
        .get_or_insert_with(HashMap::new)
        .insert(data.to_path_buf(), home.to_path_buf());
}

/// A backup under way: the chunks the walk sends, and its outcome once it ends.
struct Session {
    id: String,
    rx: Arc<Mutex<Receiver<Vec<u8>>>>,
    outcome: Arc<Mutex<Option<Result<Summary, String>>>>,
    read_at: Arc<Mutex<Instant>>,
    sent: Arc<Mutex<u64>>,
}

/// The backups under way, one per data folder (a server has one; the tests, several cores in one process).
static SESSIONS: Mutex<Option<HashMap<PathBuf, Session>>> = Mutex::new(None);

fn sessions() -> std::sync::MutexGuard<'static, Option<HashMap<PathBuf, Session>>> {
    SESSIONS.lock().unwrap_or_else(|e| e.into_inner())
}

/// A backup started: its id, and the names of its parts in the archive.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Started {
    pub id: String,
    pub parts: Vec<String>,
}

/// A backup started for the data folder `data`: the walk runs on a thread of its own, its chunks wait for the reads.
/// Refused while another is read; one left unread for [`STALE`] is let go.
pub fn start(data: &Path, parts: Vec<Part>, left: Vec<PathBuf>) -> Result<Started, String> {
    let mut all = sessions();
    let map = all.get_or_insert_with(HashMap::new);
    if let Some(s) = map.get(data) {
        let idle = s.read_at.lock().map(|t| t.elapsed()).unwrap_or_default();
        let ended = s.outcome.lock().map(|o| o.is_some()).unwrap_or(true);
        if idle < STALE && !ended {
            return Err(tr!(
                "Une sauvegarde de ce serveur est déjà en cours.",
                "A backup of this server is already under way."
            ));
        }
        map.remove(data);
    }
    let (tx, rx) = sync_channel::<Vec<u8>>(AHEAD);
    let id = uuid::Uuid::new_v4().simple().to_string();
    let outcome = Arc::new(Mutex::new(None));
    let names = parts.iter().map(|p| p.name.clone()).collect();
    {
        let outcome = outcome.clone();
        let data = data.to_path_buf();
        std::thread::Builder::new()
            .name("server-backup".into())
            .spawn(move || {
                // Kept until the outcome is set: the reads see the end only once they can tell how it went.
                let held = tx.clone();
                let out = Chunks {
                    tx,
                    buf: Vec::with_capacity(CHUNK),
                };
                let done = archive(out, &data, &parts, &left).and_then(|(summary, mut out)| {
                    out.flush()?;
                    Ok(summary)
                });
                if let Err(e) = &done {
                    log::warn!("server backup: stopped: {e}");
                }
                *outcome.lock().unwrap_or_else(|e| e.into_inner()) =
                    Some(done.map_err(|e| e.to_string()));
                drop(held);
            })
            .map_err(|e| e.to_string())?;
    }
    map.insert(
        data.to_path_buf(),
        Session {
            id: id.clone(),
            rx: Arc::new(Mutex::new(rx)),
            outcome,
            read_at: Arc::new(Mutex::new(Instant::now())),
            sent: Arc::new(Mutex::new(0)),
        },
    );
    Ok(Started { id, parts: names })
}

fn unknown() -> String {
    tr!(
        "Cette sauvegarde n’est plus en cours : recommence-la.",
        "This backup is no longer under way: start it again."
    )
}

/// The next chunk of the backup `id`; empty once the archive is whole. Its failure, when the walk failed.
pub fn read(data: &Path, id: &str) -> Result<Vec<u8>, String> {
    let (rx, outcome, read_at, sent) = {
        let all = sessions();
        let s = all
            .as_ref()
            .and_then(|m| m.get(data))
            .filter(|s| s.id == id)
            .ok_or_else(unknown)?;
        (
            s.rx.clone(),
            s.outcome.clone(),
            s.read_at.clone(),
            s.sent.clone(),
        )
    };
    *read_at.lock().unwrap_or_else(|e| e.into_inner()) = Instant::now();
    let got = rx
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .recv_timeout(READ_WAIT);
    *read_at.lock().unwrap_or_else(|e| e.into_inner()) = Instant::now();
    match got {
        Ok(chunk) => {
            *sent.lock().unwrap_or_else(|e| e.into_inner()) += chunk.len() as u64;
            Ok(chunk)
        }
        Err(RecvTimeoutError::Disconnected) => {
            match outcome.lock().unwrap_or_else(|e| e.into_inner()).clone() {
                Some(Ok(_)) => Ok(Vec::new()),
                Some(Err(e)) => Err(tr!(
                    "La sauvegarde a échoué : {e}",
                    "The backup failed: {e}"
                )),
                None => Err(unknown()),
            }
        }
        Err(RecvTimeoutError::Timeout) => Err(tr!(
            "Le serveur n’a rien envoyé depuis deux minutes : sauvegarde arrêtée.",
            "The server sent nothing for two minutes: backup stopped."
        )),
    }
}

/// The backup `id` let go: what it did when its archive was whole (none when it was stopped before), and the bytes
/// sent.
pub fn end(data: &Path, id: &str) -> Result<(Option<Summary>, u64), String> {
    let s = {
        let mut all = sessions();
        let map = all.get_or_insert_with(HashMap::new);
        if map.get(data).is_none_or(|s| s.id != id) {
            return Err(unknown());
        }
        map.remove(data).ok_or_else(unknown)?
    };
    let sent = *s.sent.lock().unwrap_or_else(|e| e.into_inner());
    // Its receiver dropped: a walk still going stops at its next chunk.
    let outcome = s.outcome.lock().unwrap_or_else(|e| e.into_inner()).clone();
    drop(s);
    Ok((outcome.and_then(Result::ok), sent))
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::read::GzDecoder;

    fn entries(bytes: &[u8]) -> HashMap<String, Vec<u8>> {
        let mut a = tar::Archive::new(GzDecoder::new(bytes));
        let mut out = HashMap::new();
        for e in a.entries().unwrap() {
            let mut e = e.unwrap();
            let name = e.path().unwrap().to_string_lossy().replace('\\', "/");
            let mut b = Vec::new();
            e.read_to_end(&mut b).unwrap();
            out.insert(name.trim_end_matches('/').to_string(), b);
        }
        out
    }

    #[test]
    fn a_read_refused_mid_file_ends_the_file_and_not_the_archive() {
        struct Refusing(u8);
        impl Read for Refusing {
            fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
                if self.0 == 0 {
                    return Err(io::Error::other("locked"));
                }
                self.0 -= 1;
                buf[0] = b'a';
                Ok(1)
            }
        }
        let mut r = Exact {
            inner: Refusing(2),
            left: 5,
            short: false,
        };
        let mut got = Vec::new();
        r.read_to_end(&mut got).unwrap();
        assert_eq!(got, b"aa   ");
        assert!(r.short);
    }

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    #[test]
    fn the_parts_are_the_data_the_harnesses_and_the_projects_each_once() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        let data = home.join(".escouade");
        std::fs::create_dir_all(&data).unwrap();
        std::fs::create_dir_all(home.join(".claude")).unwrap();
        write(&home.join(".claude.json"), "{}");
        let inside = data.join("worktrees").join("a");
        let project = home.join("projets").join("p");
        let elsewhere = dir.path().join("srv").join("q");
        for p in [&inside, &project, &elsewhere] {
            std::fs::create_dir_all(p).unwrap();
        }
        let wt = project.join(".claude").join("worktrees").join("x");
        std::fs::create_dir_all(&wt).unwrap();
        let all = [inside.clone(), project.clone(), elsewhere.clone(), wt];
        let names: Vec<String> = parts(&home, &data, &all, true)
            .into_iter()
            .map(|p| p.name)
            .collect();
        let outside = archive_name(&home, &elsewhere);
        assert!(
            outside.starts_with("outside/") && outside.ends_with("/srv/q"),
            "{outside}"
        );
        assert_eq!(
            names,
            vec![
                "home/.escouade",
                "home/.claude",
                "home/.claude.json",
                "home/projets/p",
                outside.as_str(),
            ]
        );
        let without: Vec<String> = parts(&home, &data, &all, false)
            .into_iter()
            .map(|p| p.name)
            .collect();
        assert_eq!(
            without,
            vec!["home/.escouade", "home/.claude", "home/.claude.json"]
        );
    }

    #[test]
    fn the_archive_keeps_what_is_not_made_again_and_copies_a_base_by_sqlite() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        let data = home.join(".escouade");
        write(&data.join("state.json"), "{\"projects\":[]}");
        write(&data.join("secrets.json"), "{}");
        write(
            &data.join("cache").join("plugins-wasm").join("m.cwasm"),
            "big",
        );
        write(&data.join("agent-temp").join("a").join("t"), "tmp");
        let project = home.join("p");
        write(&project.join("src").join("main.rs"), "fn main() {}");
        write(&project.join(".git").join("HEAD"), "ref: refs/heads/main");
        write(&project.join(".git").join("index.lock"), "half");
        write(&project.join("node_modules").join("x").join("i.js"), "x");
        write(
            &project.join("target").join("CACHEDIR.TAG"),
            "Signature: 8a477f597d28d172789f06886806bc55",
        );
        write(&project.join("target").join("debug").join("bin"), "bin");
        write(&project.join("Cargo.lock"), "lock of cargo");
        // A base in WAL, written by an open connection.
        let base = data.join("stats.db");
        let c = rusqlite::Connection::open(&base).unwrap();
        c.execute_batch("PRAGMA journal_mode=WAL; CREATE TABLE t(x); INSERT INTO t VALUES (42);")
            .unwrap();
        let ps = parts(&home, &data, std::slice::from_ref(&project), true);
        let (summary, bytes) = archive(Vec::new(), &data, &ps, &[]).unwrap();
        let e = entries(&bytes);
        assert_eq!(e["home/.escouade/state.json"], b"{\"projects\":[]}");
        assert!(e.contains_key("home/.escouade/secrets.json"));
        assert!(e.contains_key("home/p/src/main.rs"));
        assert!(e.contains_key("home/p/.git/HEAD"));
        assert!(e.contains_key("home/p/Cargo.lock"));
        for gone in [
            "home/.escouade/cache",
            "home/.escouade/agent-temp",
            "home/p/.git/index.lock",
            "home/p/node_modules",
            "home/p/target",
            "home/.escouade/stats.db-wal",
            "home/.escouade/backup-temp",
        ] {
            assert!(
                !e.keys().any(|k| k.starts_with(gone)),
                "{gone}: {:?}",
                e.keys()
            );
        }
        assert_eq!(summary.skipped, 2);
        assert_eq!(summary.bases, 1);
        // The base's copy holds what the WAL had, still open.
        let out = dir.path().join("out.db");
        std::fs::write(&out, &e["home/.escouade/stats.db"]).unwrap();
        let x: i64 = rusqlite::Connection::open(&out)
            .unwrap()
            .query_row("SELECT x FROM t", [], |r| r.get(0))
            .unwrap();
        assert_eq!(x, 42);
        drop(c);
        assert!(!data.join(TEMP).exists());

        // Without the projects: left out by their path.
        let (summary, bytes) = archive(
            Vec::new(),
            &data,
            &parts(&home, &data, &[], false),
            std::slice::from_ref(&project),
        )
        .unwrap();
        assert!(!entries(&bytes).keys().any(|k| k.starts_with("home/p")));
        assert_eq!(summary.changed_count, 0);
    }

    #[test]
    fn a_backup_streams_by_chunks_and_ends_with_its_summary() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        // Bytes that do not compress: several chunks.
        let mut big = vec![0u8; 3 * CHUNK];
        getrandom::fill(&mut big).unwrap();
        std::fs::create_dir_all(&data).unwrap();
        std::fs::write(data.join("big.bin"), &big).unwrap();
        let ps = vec![Part {
            path: data.clone(),
            name: "home/.escouade".into(),
        }];
        let s = start(&data, ps.clone(), vec![]).unwrap();
        assert!(start(&data, ps.clone(), vec![]).is_err(), "one at a time");
        assert!(read(&data, "autre").is_err());
        let mut all = Vec::new();
        let mut chunks = 0;
        loop {
            let c = read(&data, &s.id).unwrap();
            if c.is_empty() {
                break;
            }
            assert!(c.len() <= CHUNK + 64 * 1024);
            chunks += 1;
            all.extend(c);
        }
        assert!(chunks >= 3);
        assert_eq!(entries(&all)["home/.escouade/big.bin"], big);
        let (summary, sent) = end(&data, &s.id).unwrap();
        assert_eq!(summary.unwrap().files, 1);
        assert_eq!(sent, all.len() as u64);
        assert!(end(&data, &s.id).is_err());

        // Let go before its end: the walk stops, another may start.
        let s = start(&data, ps.clone(), vec![]).unwrap();
        assert!(!read(&data, &s.id).unwrap().is_empty());
        let (summary, _) = end(&data, &s.id).unwrap();
        assert!(summary.is_none());
        let again = start(&data, ps, vec![]).unwrap();
        end(&data, &again.id).unwrap();
    }

    #[test]
    fn a_file_read_while_it_grows_shorter_keeps_its_size() {
        let mut r = Exact {
            inner: &b"abc"[..],
            left: 5,
            short: false,
        };
        let mut out = Vec::new();
        r.read_to_end(&mut out).unwrap();
        assert_eq!(out, b"abc\0\0");
        assert!(r.short);
    }
}
