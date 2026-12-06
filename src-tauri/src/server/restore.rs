//! « Restaurer une sauvegarde » (ESC-78, docs/REMOTE.md « Restaurer le serveur »): a backup of `backup` (ESC-35) put
//! back on a new server from a paired computer, without a terminal. The computer opens the sealed file with its
//! passphrase (`backupseal`, which never leaves it) and sends the `tar.gz` by chunks through its connection; the
//! server keeps it apart, checks it whole, writes it apart, then switches at its restart.
//!
//! - **A new server alone**: no project, no agent (the command checks, at the start and at the end). Its state never
//!   mixes with the backup's.
//! - **Apart** ([`staging`]: `<data>.restore`, beside the data folder, on its disk): the archive received
//!   (`archive.tar.gz`), then its tree (`tree/home/…`, `tree/outside/…`). Nothing of the live folders is touched
//!   until the restart.
//! - **Checked before anything is written** ([`verify`]): each name relative, of `home/` or `outside/`, without `..`;
//!   a file, a folder or a link alone (no hard link, no device); a link that stays in the server's home, its data
//!   folder or its own project; nothing under a link; a folder of `outside/` only a project's or a worktree's that
//!   the backup's state names, absent here, out of the system's folders; the size unpacked within the room left.
//! - **The switch** ([`on_start`], before the data folder is held): each part of the tree takes the place of its live
//!   one, which goes to `<data>.before-restore`; the devices paired on the new server and its journal are kept in the
//!   restored folder. The server started and serving ([`confirm`]), the folder of before is removed. A start that
//!   does not reach it is undone at the next one: the folders of before back in place, the restoration said failed.
//! - **Its outcome** ([`OUTCOME`], in the data folder): what was restored, read by the computer once reconnected.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// The folder apart, beside the data folder: `<data>.restore`.
pub const STAGE_SUFFIX: &str = ".restore";
/// The live folders of before, until the restored server started: `<data>.before-restore`.
pub const OLD_SUFFIX: &str = ".before-restore";
/// The outcome of the last restoration, in the data folder.
pub const OUTCOME: &str = "server-restore.json";
/// The plan of the switch, in the folder apart.
const MARK: &str = "restore.json";
const ARCHIVE: &str = "archive.tar.gz";
const TREE: &str = "tree";
/// The room kept besides what is written: 64 MiB, and a twentieth.
const MARGIN: u64 = 64 << 20;
/// An upload no written for this long is let go (the computer left).
const STALE: Duration = Duration::from_secs(300);
/// The largest state read to find the projects' folders.
const MAX_STATE: u64 = 256 << 20;
/// The system's folders, where nothing of `outside/` is ever written.
const SYSTEM: &[&str] = &[
    "/bin",
    "/boot",
    "/dev",
    "/etc",
    "/lib",
    "/lib32",
    "/lib64",
    "/libx32",
    "/proc",
    "/root",
    "/run",
    "/sbin",
    "/sys",
    "/usr",
    "/var/lib",
    "/var/log",
    "/var/run",
    "/var/spool",
];

/// Where the archive and its tree are kept apart: `<data>.restore`.
pub fn staging(data: &Path) -> PathBuf {
    sibling(data, STAGE_SUFFIX)
}

/// Where the live folders of before go at the switch: `<data>.before-restore`.
pub fn old_dir(data: &Path) -> PathBuf {
    sibling(data, OLD_SUFFIX)
}

fn sibling(data: &Path, suffix: &str) -> PathBuf {
    let mut name = data
        .file_name()
        .map(|n| n.to_os_string())
        .unwrap_or_else(|| "escouade".into());
    name.push(suffix);
    data.with_file_name(name)
}

fn needed(bytes: u64) -> u64 {
    bytes.saturating_add(bytes / 20).saturating_add(MARGIN)
}

fn room(path: &Path) -> Option<u64> {
    let mut at = path.to_path_buf();
    // The disk of the folder, or of its nearest parent that is there.
    while !at.exists() {
        if !at.pop() {
            return None;
        }
    }
    crate::serverfolders::disk_space(&at).map(|(free, _)| free)
}

fn no_room(need: u64, free: u64) -> String {
    tr!(
        "Pas assez de place sur le serveur : il faut {need} Mo, il en reste {free} Mo. Rien n’a été écrit.",
        "Not enough room on the server: {need} MB needed, {free} MB left. Nothing was written.",
        need = need >> 20,
        free = free >> 20
    )
}

// ---------- whether the server is new ----------

/// Whether this server may be restored, as Réglages › Général says it before the gesture.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Check {
    /// No project, no agent, no restoration under way.
    pub fresh: bool,
    pub projects: usize,
    pub agents: usize,
    /// A restoration checked, waiting for the restart.
    pub pending: bool,
    /// What starts it again (Docker, systemd): none, it waits for a hand.
    pub supervisor: Option<super::status::Supervisor>,
    /// The room left beside the data folder, in bytes.
    pub free: Option<u64>,
}

/// Whether `data`'s server, of `projects` and `agents`, may be restored.
pub fn check(data: &Path, projects: usize, agents: usize) -> Check {
    let pending = read_mark(data).is_some_and(|m| m.phase == Phase::Ready);
    Check {
        fresh: projects == 0 && agents == 0 && !pending,
        projects,
        agents,
        pending,
        supervisor: super::status::supervisor(),
        free: room(data),
    }
}

/// Why `c` refuses a restoration, none when it takes one.
pub fn refusal(c: &Check) -> Option<String> {
    if c.pending {
        return Some(tr!(
            "Une restauration est déjà prête : le serveur bascule à son redémarrage.",
            "A restoration is ready already: the server switches at its restart."
        ));
    }
    if c.projects > 0 || c.agents > 0 {
        return Some(tr!(
            "Ce serveur est déjà en usage ({projects} projets, {agents} agents) : on ne restaure que sur un serveur neuf, pour que son état ne se mêle jamais à la sauvegarde. Installe un serveur neuf, appaire-le, puis restaure-le.",
            "This server is in use already ({projects} projects, {agents} agents): a backup goes back on a new server alone, so that its state never mixes with the backup's. Install a new server, pair it, then restore it.",
            projects = c.projects,
            agents = c.agents
        ));
    }
    None
}

// ---------- the archive received apart ----------

struct Upload {
    id: String,
    file: io::BufWriter<std::fs::File>,
    size: u64,
    written: u64,
    at: Instant,
    by: String,
}

static UPLOADS: Mutex<Option<HashMap<PathBuf, Upload>>> = Mutex::new(None);

fn uploads() -> std::sync::MutexGuard<'static, Option<HashMap<PathBuf, Upload>>> {
    UPLOADS.lock().unwrap_or_else(|e| e.into_inner())
}

fn unknown() -> String {
    tr!(
        "Cette restauration n’est plus en cours : recommence-la.",
        "This restoration is no longer under way: start it again."
    )
}

/// A restoration begun on `data`'s server for an archive of `size` bytes at most (the sealed file's): the folder
/// apart made anew, the room checked. Its id. Refused while another is received.
pub fn start(data: &Path, size: u64, by: &str) -> Result<String, String> {
    let mut all = uploads();
    let map = all.get_or_insert_with(HashMap::new);
    if let Some(u) = map.get(data) {
        if u.at.elapsed() < STALE {
            return Err(tr!(
                "Une restauration de ce serveur est déjà en cours.",
                "A restoration of this server is already under way."
            ));
        }
        map.remove(data);
    }
    if read_mark(data).is_some_and(|m| m.phase != Phase::Failed) {
        return Err(tr!(
            "Une restauration est déjà prête : le serveur bascule à son redémarrage.",
            "A restoration is ready already: the server switches at its restart."
        ));
    }
    let stage = staging(data);
    let _ = std::fs::remove_dir_all(&stage);
    if let Some(free) = room(data) {
        if free < needed(size) {
            return Err(no_room(needed(size), free));
        }
    }
    std::fs::create_dir_all(&stage).map_err(|e| format!("{}: {e}", stage.display()))?;
    let file = std::fs::File::create(stage.join(ARCHIVE)).map_err(|e| e.to_string())?;
    let id = uuid::Uuid::new_v4().simple().to_string();
    map.insert(
        data.to_path_buf(),
        Upload {
            id: id.clone(),
            file: io::BufWriter::with_capacity(1 << 20, file),
            size,
            written: 0,
            at: Instant::now(),
            by: by.to_string(),
        },
    );
    Ok(id)
}

/// Bytes of the archive `id`, written apart; the bytes so far. Past the size said: refused.
pub fn write(data: &Path, id: &str, bytes: &[u8]) -> Result<u64, String> {
    let mut all = uploads();
    let u = all
        .as_mut()
        .and_then(|m| m.get_mut(data))
        .filter(|u| u.id == id)
        .ok_or_else(unknown)?;
    if u.written + bytes.len() as u64 > u.size {
        return Err(tr!(
            "L’archive dépasse la taille annoncée : restauration refusée.",
            "The archive is past the size it said: restoration refused."
        ));
    }
    u.file.write_all(bytes).map_err(|e| e.to_string())?;
    u.written += bytes.len() as u64;
    u.at = Instant::now();
    Ok(u.written)
}

/// The restoration `id` let go: its folder apart removed.
pub fn cancel(data: &Path, id: &str) -> Result<(), String> {
    let u = {
        let mut all = uploads();
        let map = all.get_or_insert_with(HashMap::new);
        if map.get(data).is_none_or(|u| u.id != id) {
            return Err(unknown());
        }
        map.remove(data)
    };
    drop(u);
    let _ = std::fs::remove_dir_all(staging(data));
    Ok(())
}

/// The archive `id` whole: checked ([`verify`]), its room checked, written apart, its switch planned for the
/// restart. What it holds. Refused: nothing kept apart, nothing of the live folders touched.
pub fn finish(data: &Path, home: &Path, id: &str) -> Result<Report, String> {
    let u = {
        let mut all = uploads();
        let map = all.get_or_insert_with(HashMap::new);
        if map.get(data).is_none_or(|u| u.id != id) {
            return Err(unknown());
        }
        map.remove(data).ok_or_else(unknown)?
    };
    let by = u.by.clone();
    let stage = staging(data);
    let done = (|| -> Result<Report, String> {
        let file = u.file.into_inner().map_err(|e| e.error().to_string())?;
        file.sync_all().map_err(|e| e.to_string())?;
        drop(file);
        let archive = stage.join(ARCHIVE);
        let opened = || {
            std::fs::File::open(&archive)
                .map(|f| flate2::read::GzDecoder::new(io::BufReader::new(f)))
                .map_err(|e| e.to_string())
        };
        let plan = verify(opened()?, home, data)?;
        if let Some(free) = room(data) {
            if free < needed(plan.report.bytes) {
                return Err(no_room(needed(plan.report.bytes), free));
            }
        }
        let tree = stage.join(TREE);
        extract(opened()?, &tree).map_err(|e| {
            tr!(
                "L’archive n’a pas pu s’écrire à part : {e}",
                "The archive could not be written apart: {e}"
            )
        })?;
        let _ = std::fs::remove_file(&archive);
        let units = units(&tree, &plan, home, data);
        let mark = Mark {
            phase: Phase::Ready,
            at: crate::model::now_ms(),
            by,
            report: plan.report.clone(),
            units,
            done: 0,
        };
        write_mark(data, &mark)?;
        Ok(plan.report)
    })();
    if done.is_err() {
        let _ = std::fs::remove_dir_all(&stage);
    }
    done
}

// ---------- what the archive is checked for ----------

/// What a restoration holds, as the screen and the journal say it.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    /// Files, their bytes unpacked, folders and links.
    pub files: u64,
    pub bytes: u64,
    pub folders: u64,
    pub links: u64,
    /// The projects the backup's state names.
    pub projects: u64,
    /// The harnesses' folders and the accounts restored (`.claude`, `.codex`…).
    pub harnesses: Vec<String>,
    /// The folders out of the server's home restored (a project's, absent here).
    pub outside: Vec<String>,
    /// The name of the data folder in the archive (`home/.escouade`).
    pub data: String,
}

/// The archive checked: what it holds, and where each of its names goes.
#[derive(Debug, Clone)]
pub struct Plan {
    pub report: Report,
    /// The names that had an entry of their own (a folder, a file, a link): a folder without one was made for what
    /// is under it, and merges.
    named: BTreeSet<String>,
    /// The folders of `outside/` taken, by their name in the archive.
    outside: Vec<String>,
}

fn refused(why: String) -> String {
    tr!(
        "Archive refusée, rien n’a été écrit : {why}",
        "Archive refused, nothing was written: {why}"
    )
}

/// `path` without its `.` and `..`, none when a `..` goes above its root.
fn normalize(path: &Path) -> Option<PathBuf> {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::ParentDir => {
                if !out.pop() || out.as_os_str().is_empty() {
                    return None;
                }
            }
            Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    Some(out)
}

/// The parts of a name, checked: relative, under `home/` or `outside/`, without `..`.
fn parts_of(name: &str) -> Result<Vec<&str>, String> {
    let bad = |why: &str| refused(format!("« {name} » : {why}"));
    if name.starts_with('/') || name.contains('\0') {
        return Err(bad(&tr!("chemin absolu", "an absolute path")));
    }
    #[cfg(windows)]
    if name.contains('\\') || name.contains(':') {
        return Err(bad(&tr!(
            "nom refusé sous Windows",
            "a name refused under Windows"
        )));
    }
    let parts: Vec<&str> = name
        .trim_end_matches('/')
        .split('/')
        .filter(|p| !p.is_empty() && *p != ".")
        .collect();
    if parts.contains(&"..") {
        return Err(bad(&tr!(
            "« .. » remonte hors de l’archive",
            "“..” goes out of the archive"
        )));
    }
    match parts.first() {
        Some(&"home") | Some(&"outside") if parts.len() >= 2 => Ok(parts),
        _ => Err(bad(&tr!(
            "ni sous home/ ni sous outside/",
            "neither under home/ nor under outside/"
        ))),
    }
}

/// Where the archive's names go on this server.
struct Places<'a> {
    home: &'a Path,
    data: &'a Path,
    /// The archive's data folder (`home/.escouade`): it goes to this server's.
    data_name: String,
}

impl Places<'_> {
    fn live(&self, parts: &[&str]) -> Option<PathBuf> {
        let d: Vec<&str> = self.data_name.split('/').collect();
        if parts.len() >= d.len() && parts[..d.len()] == d[..] {
            return Some(join(self.data, &parts[d.len()..]));
        }
        match parts.first() {
            Some(&"home") => Some(join(self.home, &parts[1..])),
            Some(&"outside") => outside_path(&parts[1..]),
            _ => None,
        }
    }

    fn in_data(&self, parts: &[&str]) -> bool {
        let d: Vec<&str> = self.data_name.split('/').collect();
        parts.len() >= d.len() && parts[..d.len()] == d[..]
    }
}

fn join(base: &Path, parts: &[&str]) -> PathBuf {
    let mut p = base.to_path_buf();
    for part in parts {
        p.push(part);
    }
    p
}

/// A folder of `outside/` on this server: under its root. Never under Windows, whose backups have no drive.
fn outside_path(parts: &[&str]) -> Option<PathBuf> {
    #[cfg(windows)]
    {
        let _ = parts;
        None
    }
    #[cfg(not(windows))]
    {
        Some(join(Path::new("/"), parts))
    }
}

/// The projects' and worktrees' folders the backup's state names.
fn named_folders(state: &[u8]) -> Vec<PathBuf> {
    let Ok(v) = serde_json::from_slice::<serde_json::Value>(state) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for p in v["projects"].as_array().into_iter().flatten() {
        if let Some(path) = p["path"].as_str() {
            out.push(PathBuf::from(path));
        }
    }
    for a in v["agents"].as_array().into_iter().flatten() {
        if let Some(path) = a["worktree"]["path"].as_str() {
            out.push(PathBuf::from(path));
        }
    }
    out
}

fn projects_of(state: &[u8]) -> u64 {
    serde_json::from_slice::<serde_json::Value>(state)
        .ok()
        .and_then(|v| v["projects"].as_array().map(|a| a.len() as u64))
        .unwrap_or(0)
}

/// What an entry is, as the check reads it.
enum Kind {
    Folder,
    File(u64),
    Link(PathBuf),
}

/// The archive `input` (a `tar` read whole) checked for `home` and `data`, before anything is written: its plan.
pub fn verify<R: Read>(input: R, home: &Path, data: &Path) -> Result<Plan, String> {
    let mut a = tar::Archive::new(input);
    let mut entries: Vec<(String, Kind)> = Vec::new();
    let mut state: Option<Vec<u8>> = None;
    let mut data_name: Option<String> = None;
    for e in a.entries().map_err(|e| refused(e.to_string()))? {
        let mut e = e.map_err(|e| refused(e.to_string()))?;
        let raw = e.path_bytes().into_owned();
        let name = String::from_utf8(raw)
            .map_err(|_| refused(tr!("un nom qui n’est pas en UTF-8", "a name not in UTF-8")))?;
        let parts = parts_of(&name)?;
        let clean = parts.join("/");
        let kind = match e.header().entry_type() {
            tar::EntryType::Directory => Kind::Folder,
            tar::EntryType::Regular | tar::EntryType::Continuous => {
                Kind::File(e.header().size().map_err(|e| refused(e.to_string()))?)
            }
            tar::EntryType::Symlink => {
                let target = e
                    .link_name()
                    .ok()
                    .flatten()
                    .map(|t| t.into_owned())
                    .ok_or_else(|| refused(format!("« {name} » : {}", tr!("lien sans cible", "a link without a target"))))?;
                Kind::Link(target)
            }
            other => {
                return Err(refused(format!(
                    "« {name} » : {}",
                    tr!(
                        "type d’entrée refusé ({other:?}) : seuls des fichiers, des dossiers et des liens",
                        "an entry of a type refused ({other:?}): files, folders and links alone",
                        other = other
                    )
                )))
            }
        };
        if data_name.is_none() {
            // The data folder is the archive's first part (`backup::parts`).
            if !matches!(kind, Kind::Folder) {
                return Err(refused(tr!(
                    "elle ne commence pas par le dossier de données d’un serveur : ce n’est pas une sauvegarde d’Escouade",
                    "it does not start with a server's data folder: it is not a backup of Escouade"
                )));
            }
            data_name = Some(clean.clone());
        }
        if data_name
            .as_deref()
            .is_some_and(|d| clean == format!("{d}/state.json"))
        {
            if let Kind::File(size) = kind {
                if size <= MAX_STATE {
                    let mut b = Vec::new();
                    let _ = e.read_to_end(&mut b);
                    state = Some(b);
                }
            }
        }
        entries.push((clean, kind));
    }
    let Some(data_name) = data_name else {
        return Err(refused(tr!("l’archive est vide", "the archive is empty")));
    };
    let Some(state) = state else {
        return Err(refused(tr!(
            "l’état du serveur (state.json) n’y est pas : ce n’est pas une sauvegarde d’Escouade",
            "the server's state (state.json) is not in it: it is not a backup of Escouade"
        )));
    };
    let places = Places {
        home,
        data,
        data_name: data_name.clone(),
    };
    // The folders of `outside/` it may write: a project's or a worktree's the state names, absent here, out of the
    // system's folders, its parent there; never in the home nor in the data folder (they go by `home/`).
    let mut roots: Vec<PathBuf> = Vec::new();
    for f in named_folders(&state) {
        let Some(f) = normalize(&f) else { continue };
        if !f.is_absolute() || f.starts_with(home) || f.starts_with(data) {
            continue;
        }
        if SYSTEM.iter().any(|s| f.starts_with(s)) || f.parent().is_none_or(|p| p == Path::new("/"))
        {
            continue;
        }
        roots.push(f);
    }
    let mut report = Report {
        data: data_name.clone(),
        projects: projects_of(&state),
        ..Report::default()
    };
    let mut named = BTreeSet::new();
    let mut links: Vec<String> = Vec::new();
    let mut outside: BTreeSet<String> = BTreeSet::new();
    for (name, kind) in &entries {
        let parts: Vec<&str> = name.split('/').collect();
        if let Some(l) = links.iter().find(|l| name.starts_with(&format!("{l}/"))) {
            return Err(refused(format!(
                "« {name} » : {}",
                tr!(
                    "sous le lien « {l} » : rien ne s’écrit à travers un lien",
                    "under the link “{l}”: nothing is written through a link",
                    l = l
                )
            )));
        }
        let live = places.live(&parts).ok_or_else(|| {
            refused(format!(
                "« {name} » : {}",
                tr!("hors du serveur", "out of the server")
            ))
        })?;
        // Its own root: where its links may lead besides the home and the data folder.
        let mut own: Option<PathBuf> = None;
        if parts[0] == "outside" && !places.in_data(&parts) {
            let root = roots
                .iter()
                .filter(|r| live.starts_with(r))
                .min_by_key(|r| r.components().count());
            let Some(root) = root else {
                return Err(refused(format!(
                    "« {name} » : {}",
                    tr!(
                        "hors du dossier personnel du serveur, et d’aucun projet de la sauvegarde",
                        "out of the server's home, and of no project of the backup"
                    )
                )));
            };
            if root.symlink_metadata().is_ok() {
                return Err(refused(tr!(
                    "{root} existe déjà sur ce serveur : il ne serait plus neuf",
                    "{root} is on this server already: it would not be new",
                    root = root.display()
                )));
            }
            if !root.parent().is_some_and(Path::is_dir) {
                return Err(refused(tr!(
                    "le dossier qui doit contenir {root} n’existe pas sur ce serveur",
                    "the folder that should hold {root} is not on this server",
                    root = root.display()
                )));
            }
            outside.insert(crate::server::backup::archive_name(
                Path::new("/nowhere-home"),
                root,
            ));
            own = Some(root.clone());
        }
        match kind {
            Kind::Folder => report.folders += 1,
            Kind::File(size) => {
                report.files += 1;
                report.bytes = report.bytes.saturating_add(*size);
            }
            Kind::Link(target) => {
                let to = if target.is_absolute() {
                    normalize(target)
                } else {
                    live.parent().and_then(|p| normalize(&p.join(target)))
                };
                let inside = to.as_ref().is_some_and(|t| {
                    t.starts_with(home)
                        || t.starts_with(data)
                        || own.as_ref().is_some_and(|o| t.starts_with(o))
                });
                if !inside {
                    return Err(refused(format!(
                        "« {name} » → « {} » : {}",
                        target.display(),
                        tr!(
                            "ce lien sort du dossier personnel du serveur",
                            "this link goes out of the server's home"
                        )
                    )));
                }
                report.links += 1;
                links.push(name.clone());
            }
        }
        named.insert(name.clone());
    }
    for entry in crate::server::backup::HOME_ENTRIES {
        let n = format!("home/{entry}");
        if named.contains(&n) {
            report.harnesses.push((*entry).to_string());
        }
    }
    report.outside = outside.iter().cloned().collect();
    Ok(Plan {
        report,
        named,
        outside: outside.into_iter().collect(),
    })
}

/// The archive `input` (checked already) written into `tree`, each entry under it, never through a link.
fn extract<R: Read>(input: R, tree: &Path) -> io::Result<()> {
    std::fs::create_dir_all(tree)?;
    let mut a = tar::Archive::new(input);
    a.set_preserve_permissions(true);
    a.set_preserve_mtime(true);
    a.set_overwrite(true);
    a.set_unpack_xattrs(false);
    for e in a.entries()? {
        let mut e = e?;
        // `unpack_in` refuses a name out of `tree` and a parent reached through a link.
        if !e.unpack_in(tree)? {
            return Err(io::Error::other(tr!(
                "une entrée sortait du dossier à part",
                "an entry went out of the folder apart"
            )));
        }
    }
    Ok(())
}

// ---------- the switch ----------

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Phase {
    /// Checked and written apart: the switch at the next start.
    Ready,
    /// The switch under way, or made and not yet confirmed by a start that served.
    Switching,
    /// Refused or undone: nothing to switch.
    Failed,
}

/// A folder of the tree and the live place it takes.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Unit {
    pub from: PathBuf,
    pub to: PathBuf,
    /// The live one of before was moved apart (`<data>.before-restore/<n>`).
    #[serde(default)]
    pub kept: bool,
}

/// The plan of the switch, in the folder apart.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Mark {
    phase: Phase,
    at: i64,
    by: String,
    report: Report,
    units: Vec<Unit>,
    /// The units switched so far.
    done: usize,
}

fn read_mark(data: &Path) -> Option<Mark> {
    let bytes = std::fs::read(staging(data).join(MARK)).ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn write_mark(data: &Path, mark: &Mark) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(mark).map_err(|e| e.to_string())?;
    crate::paths::write_atomic(&staging(data).join(MARK), &bytes).map_err(|e| e.to_string())
}

/// What the tree puts in place: the data folder whole, each part of the home whole (a folder of its own entry), a
/// folder made only for what is under it merged, each folder of `outside/`.
fn units(tree: &Path, plan: &Plan, home: &Path, data: &Path) -> Vec<Unit> {
    let mut out = vec![Unit {
        from: join(tree, &plan.report.data.split('/').collect::<Vec<_>>()),
        to: data.to_path_buf(),
        kept: false,
    }];
    fn walk(dir: &Path, name: &str, live: &Path, plan: &Plan, out: &mut Vec<Unit>) {
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        let mut children: Vec<_> = rd.flatten().collect();
        children.sort_by_key(|e| e.file_name());
        for c in children {
            let child = format!("{name}/{}", c.file_name().to_string_lossy());
            if child == plan.report.data {
                continue;
            }
            let to = live.join(c.file_name());
            // A folder without an entry of its own was made for what is under it: it merges.
            let merges = !plan.named.contains(&child) && c.file_type().is_ok_and(|t| t.is_dir());
            if merges {
                walk(&c.path(), &child, &to, plan, out);
            } else {
                out.push(Unit {
                    from: c.path(),
                    to,
                    kept: false,
                });
            }
        }
    }
    walk(&tree.join("home"), "home", home, plan, &mut out);
    for name in &plan.outside {
        let parts: Vec<&str> = name.split('/').collect();
        if let Some(to) = outside_path(&parts[1..]) {
            out.push(Unit {
                from: join(tree, &parts),
                to,
                kept: false,
            });
        }
    }
    out
}

/// `from` moved to `to` (its parents made): renamed, else copied then removed (another disk).
fn move_tree(from: &Path, to: &Path) -> io::Result<()> {
    if let Some(p) = to.parent() {
        std::fs::create_dir_all(p)?;
    }
    if std::fs::rename(from, to).is_ok() {
        return Ok(());
    }
    copy_tree(from, to)?;
    remove_any(from)
}

fn copy_tree(from: &Path, to: &Path) -> io::Result<()> {
    let meta = std::fs::symlink_metadata(from)?;
    if meta.file_type().is_symlink() {
        #[cfg(unix)]
        return std::os::unix::fs::symlink(std::fs::read_link(from)?, to);
        #[cfg(not(unix))]
        return Ok(());
    }
    if meta.is_dir() {
        std::fs::create_dir_all(to)?;
        for e in std::fs::read_dir(from)? {
            let e = e?;
            copy_tree(&e.path(), &to.join(e.file_name()))?;
        }
        std::fs::set_permissions(to, meta.permissions())?;
        return Ok(());
    }
    std::fs::copy(from, to).map(|_| ())
}

fn remove_any(path: &Path) -> io::Result<()> {
    match std::fs::symlink_metadata(path) {
        Ok(m) if m.is_dir() => std::fs::remove_dir_all(path),
        Ok(_) => std::fs::remove_file(path),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

/// The outcome of the last restoration, in the data folder: what the computer reads once reconnected.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    /// `restored`, or `undone` (the restored server did not start: the one of before back).
    pub outcome: String,
    pub at: i64,
    /// The computer that asked.
    pub by: String,
    pub report: Report,
    /// The devices paired on the new server, kept in the restored one.
    #[serde(default)]
    pub devices_kept: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// The outcome of the last restoration of `data`'s server, none when it never was.
pub fn outcome(data: &Path) -> Option<Outcome> {
    serde_json::from_slice(&std::fs::read(data.join(OUTCOME)).ok()?).ok()
}

fn write_outcome(data: &Path, o: &Outcome) {
    if let Ok(bytes) = serde_json::to_vec_pretty(o) {
        if let Err(e) = crate::paths::write_atomic(&data.join(OUTCOME), &bytes) {
            log::warn!("server restore: {OUTCOME} not written: {e:#}");
        }
    }
}

/// The devices paired on the new server (its list `fresh`, its secrets `fresh_secrets`) kept in the restored data
/// folder `data`: the computer that restored reconnects with its token. How many were added.
fn keep_devices(fresh: &Path, data: &Path) -> u64 {
    use crate::remoteapi::devices::FILE;
    let read = |p: &Path| -> Option<serde_json::Value> {
        serde_json::from_slice(&std::fs::read(p).ok()?).ok()
    };
    let Some(serde_json::Value::Array(new)) = read(&fresh.join(FILE)) else {
        return 0;
    };
    let mut list = match read(&data.join(FILE)) {
        Some(serde_json::Value::Array(l)) => l,
        _ => Vec::new(),
    };
    let secrets_file = data.join(super::secrets::FILE);
    let mut secrets = match read(&secrets_file) {
        Some(serde_json::Value::Object(m)) => m,
        _ => serde_json::Map::new(),
    };
    let fresh_secrets = match read(&fresh.join(super::secrets::FILE)) {
        Some(serde_json::Value::Object(m)) => m,
        _ => serde_json::Map::new(),
    };
    let mut added = 0;
    for d in new {
        let Some(id) = d["id"].as_str().map(String::from) else {
            continue;
        };
        if list.iter().any(|k| k["id"].as_str() == Some(&id)) {
            continue;
        }
        for key in [
            format!("remote-device-{id}"),
            crate::remoteapi::devices::key_entry(&id),
            crate::remoteapi::devices::push_entry(&id),
        ] {
            if let Some(v) = fresh_secrets.get(&key) {
                secrets.entry(key).or_insert_with(|| v.clone());
            }
        }
        list.push(d);
        added += 1;
    }
    if added > 0 {
        let write = |p: &Path, v: serde_json::Value| {
            serde_json::to_vec_pretty(&v)
                .map_err(anyhow::Error::from)
                .and_then(|b| crate::paths::write_private(p, &b).map_err(anyhow::Error::from))
        };
        if let Err(e) = write(&secrets_file, serde_json::Value::Object(secrets)) {
            log::warn!("server restore: the new devices' secrets not kept: {e:#}");
        }
        if let Err(e) = write(&data.join(FILE), serde_json::Value::Array(list)) {
            log::warn!("server restore: the new devices not kept: {e:#}");
        }
    }
    added
}

/// The journal of the new server added at the end of the restored one: who restored stays written.
fn keep_journal(fresh: &Path, data: &Path) {
    let journal = super::admin::JOURNAL;
    let Ok(lines) = std::fs::read(fresh.join(journal)) else {
        return;
    };
    let mut f = match std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(data.join(journal))
    {
        Ok(f) => f,
        Err(e) => {
            log::warn!("server restore: the journal not kept: {e}");
            return;
        }
    };
    let _ = f.write_all(&lines);
}

/// At the start, before the data folder is held: a restoration ready switched in, one switched that never served
/// undone (the start before failed), a folder apart left by a cut removed. What it did, for the log once it is open.
pub fn on_start(data: &Path) -> Vec<String> {
    let stage = staging(data);
    if !stage.exists() {
        return Vec::new();
    }
    let Some(mut mark) = read_mark(data) else {
        let _ = std::fs::remove_dir_all(&stage);
        return vec!["server restore: a folder apart left by a cut, removed".into()];
    };
    match mark.phase {
        Phase::Failed => {
            let _ = std::fs::remove_dir_all(&stage);
            Vec::new()
        }
        Phase::Switching => {
            let said = undo(
                data,
                &mut mark,
                tr!(
                "le serveur restauré n’a pas démarré : le serveur neuf est revenu tel qu’il était",
                "the restored server did not start: the new server is back as it was"
            ),
            );
            vec![format!(
                "server restore: the restored server did not serve; undone: {said}"
            )]
        }
        Phase::Ready => switch(data, &mut mark),
    }
}

fn switch(data: &Path, mark: &mut Mark) -> Vec<String> {
    let old = old_dir(data);
    if old.exists() {
        // A folder of before still there (a restoration whose end was not cleaned): never mixed, never erased.
        let error = tr!(
            "{old} existe déjà : restauration abandonnée, rien n’a basculé",
            "{old} is there already: restoration given up, nothing switched",
            old = old.display()
        );
        fail(data, mark, &error);
        return vec![format!("server restore: {error}")];
    }
    mark.phase = Phase::Switching;
    if let Err(e) = std::fs::create_dir_all(&old)
        .map_err(|e| e.to_string())
        .and_then(|_| write_mark(data, mark))
    {
        fail(data, mark, &e);
        return vec![format!("server restore: not switched: {e}")];
    }
    for i in mark.done..mark.units.len() {
        let u = mark.units[i].clone();
        let moved = (|| -> io::Result<bool> {
            let kept = std::fs::symlink_metadata(&u.to).is_ok();
            if kept {
                move_tree(&u.to, &old.join(i.to_string()))?;
            }
            mark.units[i].kept = kept;
            if let Err(e) = move_tree(&u.from, &u.to) {
                if kept {
                    let _ = move_tree(&old.join(i.to_string()), &u.to);
                    mark.units[i].kept = false;
                }
                return Err(e);
            }
            Ok(kept)
        })();
        if let Err(e) = moved {
            let error = format!("{}: {e}", u.to.display());
            let said = undo(data, mark, error);
            return vec![format!("server restore: not switched, undone: {said}")];
        }
        mark.done = i + 1;
        let _ = write_mark(data, mark);
    }
    // The data folder of the new server is the first unit's: its devices and its journal kept.
    let fresh = old.join("0");
    let devices = if mark.units.first().is_some_and(|u| u.kept) {
        keep_journal(&fresh, data);
        keep_devices(&fresh, data)
    } else {
        0
    };
    write_outcome(
        data,
        &Outcome {
            outcome: "switching".into(),
            at: crate::model::now_ms(),
            by: mark.by.clone(),
            report: mark.report.clone(),
            devices_kept: devices,
            error: None,
        },
    );
    vec![format!(
        "server restore: switched ({} parts, {} files), the folders of before in {} until the server serves",
        mark.units.len(),
        mark.report.files,
        old.display()
    )]
}

/// The units switched put back, in reverse: the tree's back apart, those of before in place. The error said in the
/// outcome and the journal.
fn undo(data: &Path, mark: &mut Mark, error: String) -> String {
    let old = old_dir(data);
    // Idempotent: a folder of before is put back only while it is still apart, so an undo cut and made again never
    // removes what it put back.
    for i in (0..mark.units.len()).rev() {
        let u = &mark.units[i];
        let parked = old.join(i.to_string());
        if std::fs::symlink_metadata(&parked).is_ok() {
            let _ = remove_any(&u.to);
            if let Err(e) = move_tree(&parked, &u.to) {
                log::error!("server restore: {} not put back: {e}", u.to.display());
            }
        } else if i < mark.done && !u.kept {
            // Nothing was there before: the restored one goes.
            let _ = remove_any(&u.to);
        }
    }
    let _ = std::fs::remove_dir(&old);
    fail(data, mark, &error);
    error
}

fn fail(data: &Path, mark: &mut Mark, error: &str) {
    mark.phase = Phase::Failed;
    let o = Outcome {
        outcome: "undone".into(),
        at: crate::model::now_ms(),
        by: mark.by.clone(),
        report: mark.report.clone(),
        devices_kept: 0,
        error: Some(error.to_string()),
    };
    write_outcome(data, &o);
    super::admin::journal(
        data,
        "restore-undone",
        &mark.by,
        serde_json::json!({ "error": error }),
    );
    let _ = std::fs::remove_dir_all(staging(data));
}

/// The restored server serves: the switch confirmed, the folders of before and the folder apart removed (on a
/// thread of their own), the outcome written and journaled. Nothing when no switch was under way.
pub fn confirm(data: &Path) {
    let Some(mark) = read_mark(data) else { return };
    if mark.phase != Phase::Switching || mark.done < mark.units.len() {
        return;
    }
    let devices = outcome(data).map(|o| o.devices_kept).unwrap_or(0);
    let o = Outcome {
        outcome: "restored".into(),
        at: crate::model::now_ms(),
        by: mark.by.clone(),
        report: mark.report.clone(),
        devices_kept: devices,
        error: None,
    };
    write_outcome(data, &o);
    super::admin::journal(
        data,
        "restore",
        &mark.by,
        serde_json::json!({
            "files": mark.report.files,
            "bytes": mark.report.bytes,
            "projects": mark.report.projects,
            "harnesses": mark.report.harnesses,
            "outside": mark.report.outside,
            "devicesKept": devices,
        }),
    );
    // The mark first: a cut now never undoes a server that served.
    let _ = std::fs::remove_file(staging(data).join(MARK));
    let (stage, old) = (staging(data), old_dir(data));
    let _ = std::thread::Builder::new()
        .name("server-restore-clean".into())
        .spawn(move || {
            let _ = std::fs::remove_dir_all(&old);
            let _ = std::fs::remove_dir_all(&stage);
        });
    log::info!("server restore: the restored server serves; the folders of before removed");
}

// ---------- the restart ----------

static RESTARTS: Mutex<Option<HashMap<PathBuf, std::sync::Arc<tokio::sync::Notify>>>> =
    Mutex::new(None);

fn notify_of(data: &Path) -> std::sync::Arc<tokio::sync::Notify> {
    RESTARTS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert_with(HashMap::new)
        .entry(data.to_path_buf())
        .or_default()
        .clone()
}

/// The server of `data` asked to stop in a moment (its answer gone first), for its supervisor to start it again.
pub fn restart_soon(data: &Path) {
    let n = notify_of(data);
    let _ = std::thread::Builder::new()
        .name("server-restore-restart".into())
        .spawn(move || {
            std::thread::sleep(Duration::from_millis(1500));
            n.notify_one();
        });
}

/// Waits until a restoration asks the server of `data` to stop.
pub async fn restarting(data: &Path) {
    notify_of(data).notified().await
}

#[cfg(test)]
#[path = "restore_tests.rs"]
mod tests;
