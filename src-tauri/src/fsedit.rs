//! The embedded editor's access to files: a source's file list, reading and writing a file, and
//! the version a file is compared with.

use crate::git;
use crate::i18n::{self, Lang};
use crate::paths::{contained, outside, read_regular};
use crate::testlaunch;
use anyhow::{anyhow, bail, Result};
use serde::Serialize;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// The tag that opens `NotFound::wire`: the editor tells a missing file by it, and writes the text.
const NOT_FOUND: &str = "NOT_FOUND";

/// Refused: nothing is at `path` (from the root, as asked).
#[derive(Debug, Clone, PartialEq)]
pub struct NotFound {
    pub path: String,
}

impl NotFound {
    /// As the window gets it: `NOT_FOUND:<path>`.
    pub fn wire(&self) -> String {
        format!("{NOT_FOUND}:{}", self.path)
    }

    pub fn text(&self, lang: Lang) -> String {
        tr_in!(lang, "{p} introuvable", "{p} not found", p = self.path)
    }
}

impl std::fmt::Display for NotFound {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text(i18n::ui()))
    }
}

impl std::error::Error for NotFound {}

fn not_found(rel: &str) -> anyhow::Error {
    NotFound {
        path: rel.to_string(),
    }
    .into()
}

/// Refused: something is at `rel` already.
fn exists_already(lang: Lang, rel: &str) -> String {
    tr_in!(lang, "{rel} existe déjà", "{rel} already exists")
}

fn invalid_path(rel: &str) -> anyhow::Error {
    anyhow!(tr!("chemin invalide : {rel}", "invalid path: {rel}"))
}

/// Validate that `rel` is a normal file path component (not `.`, `sub/.`, or empty).
fn validate_rel(rel: &str) -> Result<()> {
    if rel.is_empty() {
        return Err(invalid_path(rel));
    }
    // The last component must be normal (not current dir, parent, etc).
    // Rust drops trailing `.` from components(), so also check the suffix.
    let path = Path::new(rel);
    match path.components().next_back() {
        Some(Component::Normal(_)) => {}
        _ => return Err(invalid_path(rel)),
    }
    // Additional check: refuse if ends with `.` preceded by separator.
    if rel.ends_with("/.") || rel.ends_with("\\.") || rel == "." {
        return Err(invalid_path(rel));
    }
    Ok(())
}

/// Create a temporary file with a unique name. Only succeeds if the file doesn't exist.
/// This prevents following symlinks/junctions at that name.
fn create_temp(tmp: &Path) -> std::io::Result<std::fs::File> {
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(tmp)
}

/// Larger files are not opened in the editor.
pub const MAX_EDIT_BYTES: u64 = 2 * 1024 * 1024;
/// Errors of `write` when the file is no longer what the editor read.
pub const CHANGED: &str = "changed";
pub const DELETED: &str = "deleted";

// Counter for unique temporary file names to prevent following symlinks.
static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// What the editor gets of a file: its text with LF line endings, and how to write it back.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FileText {
    /// "text", "binary" or "tooLarge" (no text for the last two).
    pub kind: &'static str,
    pub text: Option<String>,
    pub size: u64,
    /// Of the bytes on disk: tells whether the file changed since it was read.
    pub hash: String,
    /// "crlf" when most lines end so, else "lf".
    pub eol: &'static str,
    pub bom: bool,
}

/// FNV-1a of the bytes, with their length.
pub fn hash(bytes: &[u8]) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{h:016x}-{}", bytes.len())
}

pub fn decode(bytes: &[u8]) -> FileText {
    let (bom, body) = match bytes.strip_prefix(b"\xEF\xBB\xBF") {
        Some(rest) => (true, rest),
        None => (false, bytes),
    };
    let (size, h) = (bytes.len() as u64, hash(bytes));
    let binary = body[..body.len().min(8192)].contains(&0);
    let text = if binary {
        None
    } else {
        std::str::from_utf8(body).ok()
    };
    let Some(text) = text else {
        return FileText {
            kind: "binary",
            text: None,
            size,
            hash: h,
            eol: "lf",
            bom,
        };
    };
    let crlf = text.matches("\r\n").count();
    let lf = text.matches('\n').count() - crlf;
    FileText {
        kind: "text",
        text: Some(text.replace("\r\n", "\n")),
        size,
        hash: h,
        eol: if crlf > lf { "crlf" } else { "lf" },
        bom,
    }
}

pub fn encode(text: &str, eol: &str, bom: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len() + 3);
    if bom {
        out.extend_from_slice(b"\xEF\xBB\xBF");
    }
    if eol == "crlf" {
        out.extend_from_slice(text.replace("\r\n", "\n").replace('\n', "\r\n").as_bytes());
    } else {
        out.extend_from_slice(text.as_bytes());
    }
    out
}

pub fn read(root: &Path, rel: &str) -> Result<FileText> {
    validate_rel(rel)?;
    let path = contained(root, rel)?;
    let meta = match std::fs::metadata(&path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(not_found(rel)),
        Err(e) => return Err(e.into()),
    };
    if meta.is_dir() {
        bail!(tr!("{rel} est un dossier", "{rel} is a folder"));
    }
    if meta.len() > MAX_EDIT_BYTES {
        return Ok(FileText {
            kind: "tooLarge",
            text: None,
            size: meta.len(),
            hash: String::new(),
            eol: "lf",
            bom: false,
        });
    }
    Ok(decode(&read_regular(&path, MAX_EDIT_BYTES)?))
}

/// Writes `text` back with the file's line endings and BOM, through a temporary file renamed
/// over it. With `expected`, refused (`changed:<hash>` / `deleted`) when the file is no longer the
/// one read; without, written anyway (created if need be, parent folders included, but not in the
/// agents' worktrees: `.claude/worktrees` at any depth, and the folders `worktrees` of the root).
pub fn write(
    root: &Path,
    rel: &str,
    text: &str,
    eol: &str,
    bom: bool,
    expected: Option<&str>,
    worktrees: &[String],
) -> Result<String> {
    let bytes = encode(text, eol, bom);
    let check = match expected {
        Some(h) => Expect::Hash(h),
        None => Expect::Any,
    };
    put(root, rel, &bytes, check, worktrees)?;
    Ok(hash(&bytes))
}

/// What a write checks of the file first: that it is still the one read (by its hash, or by its
/// time and size), that nothing is there yet, or nothing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Expect<'a> {
    Any,
    Hash(&'a str),
    Stamp(Stamp),
    Absent,
}

/// When a file was last written and its size, as the VS Code view compares them (`fs_stat`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stamp {
    /// Milliseconds since 1970.
    pub mtime: u64,
    pub size: u64,
}

/// A file or a folder of a source, for the VS Code view (`fs_stat`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Stat {
    /// "file" or "dir".
    pub kind: &'static str,
    pub size: u64,
    /// Milliseconds since 1970 (0 when the system does not say).
    pub mtime: u64,
    /// When it was made, the same way (its `mtime` when the system does not say).
    pub ctime: u64,
    pub readonly: bool,
}

/// A file bigger than that is not given in bytes to the VS Code view.
pub const MAX_READ_BYTES: u64 = 64 * 1024 * 1024;
/// The error of `read_bytes` for a bigger file (`TOO_LARGE:<size>`): the view tells it by this tag.
pub const TOO_LARGE: &str = "TOO_LARGE";

fn millis(t: std::io::Result<std::time::SystemTime>) -> u64 {
    t.ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_millis() as u64)
}

fn stamp_of(meta: &std::fs::Metadata) -> Stamp {
    Stamp {
        mtime: millis(meta.modified()),
        size: meta.len(),
    }
}

/// What is at `rel` of the source (`""`: its root), links on the way followed but never out of it.
pub fn stat(root: &Path, rel: &str) -> Result<Stat> {
    let path = if rel.is_empty() {
        root.to_path_buf()
    } else {
        validate_rel(rel)?;
        contained(root, rel)?
    };
    let meta = match std::fs::metadata(&path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(not_found(rel)),
        Err(e) => return Err(e.into()),
    };
    let Stamp { mtime, size } = stamp_of(&meta);
    let made = millis(meta.created());
    Ok(Stat {
        kind: if meta.is_dir() { "dir" } else { "file" },
        size,
        mtime,
        ctime: if made == 0 { mtime } else { made },
        readonly: meta.permissions().readonly(),
    })
}

/// The bytes of the file `rel`, whatever they are (text or not), up to `MAX_READ_BYTES`.
pub fn read_bytes(root: &Path, rel: &str) -> Result<Vec<u8>> {
    read_bytes_up_to(root, rel, MAX_READ_BYTES)
}

/// `read_bytes`, refused above `max` (a smaller `max` lets the refusal be tested).
fn read_bytes_up_to(root: &Path, rel: &str, max: u64) -> Result<Vec<u8>> {
    validate_rel(rel)?;
    let path = contained(root, rel)?;
    let meta = match std::fs::metadata(&path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(not_found(rel)),
        Err(e) => return Err(e.into()),
    };
    if meta.is_dir() {
        bail!(tr!("{rel} est un dossier", "{rel} is a folder"));
    }
    if meta.len() > max {
        bail!("{TOO_LARGE}:{}", meta.len());
    }
    Ok(std::fs::read(&path)?)
}

/// Writes `bytes` as they are, as `write` does its text (see `put`). The file's new stamp.
pub fn write_bytes(
    root: &Path,
    rel: &str,
    bytes: &[u8],
    check: Expect,
    worktrees: &[String],
) -> Result<Stamp> {
    let path = put(root, rel, bytes, check, worktrees)?;
    Ok(stamp_of(&std::fs::metadata(path)?))
}

/// The one way the editors write a file: `rel` inside the root (a link followed only when it stays
/// in it), what `check` asks verified first (`changed:<hash>`, `changed` or `deleted` when it is no
/// longer the file read; « already exists » for `Absent`), never a new file in the agents'
/// worktrees, never over a read-only file nor a folder, then through a temporary file renamed over
/// it (parent folders made). Where it was written.
fn put(
    root: &Path,
    rel: &str,
    bytes: &[u8],
    check: Expect,
    worktrees: &[String],
) -> Result<PathBuf> {
    validate_rel(rel)?;
    let mut path = contained(root, rel)?;

    // Resolve symlinks on all platforms, ensuring target is within root.
    if std::fs::symlink_metadata(&path)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false)
    {
        let real = std::fs::canonicalize(&path)?;
        let real_root = std::fs::canonicalize(root)?;
        if !real.starts_with(&real_root) {
            return Err(crate::paths::outside(rel));
        }
        path = real;
    }

    match check {
        Expect::Any => {}
        // The version found named (`changed:<hash>`): « Garder ma version » writes over that one only. Capped like read(): a
        // file past it was never opened in the editor, so `exp` is not its hash.
        Expect::Hash(exp) => match read_regular(&path, MAX_EDIT_BYTES) {
            Ok(found) if hash(&found) != exp => bail!("{CHANGED}:{}", hash(&found)),
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => bail!(DELETED),
            Err(e) => return Err(e.into()),
        },
        Expect::Stamp(exp) => match std::fs::metadata(&path) {
            Ok(m) if stamp_of(&m) != exp => bail!(CHANGED),
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => bail!(DELETED),
            Err(e) => return Err(e.into()),
        },
        Expect::Absent => {
            if std::fs::symlink_metadata(&path).is_ok() {
                bail!(exists_already(i18n::ui(), rel));
            }
        }
    }
    // Never a new file in the agents' worktrees: in one removed since, its folders made again
    // would stand where git keeps that worktree. One there opened through a link is saved.
    if std::fs::symlink_metadata(&path).is_err() {
        in_worktrees(root, rel, worktrees)?;
    }

    // Refuse to write to read-only files, and over a folder.
    if let Ok(meta) = std::fs::metadata(&path) {
        if meta.permissions().readonly() {
            bail!(tr!("{rel} est en lecture seule", "{rel} is read-only"));
        }
        if meta.is_dir() {
            bail!(tr!("{rel} est un dossier", "{rel} is a folder"));
        }
    }

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let name = path
        .file_name()
        .ok_or_else(|| invalid_path(rel))?
        .to_string_lossy()
        .into_owned();

    // Create unique temp file name with PID and counter to avoid symlink attacks.
    let pid = std::process::id();
    let counter = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp = path.with_file_name(format!(".{name}.{pid}-{counter}.escouade-tmp"));

    write_via(&path, &tmp, bytes)?;
    Ok(path)
}

// Refuses on Windows a path with a part it would not keep as typed or keeps for a device.
fn valid_names(rel: &str) -> Result<()> {
    #[cfg(windows)]
    for part in rel.split(['/', '\\']) {
        windows_name(part)
            .map_err(|_| anyhow!(tr!("nom invalide : {rel}", "invalid name: {rel}")))?;
    }
    #[cfg(not(windows))]
    let _ = rel;
    Ok(())
}

/// Creates the empty file `rel`, its missing folders with it. Refused when something is already
/// there (a file is never created over another), and in the agents' worktrees (as `write`).
pub fn create(root: &Path, rel: &str, worktrees: &[String]) -> Result<()> {
    validate_rel(rel)?;
    valid_names(rel)?;
    in_worktrees(root, rel, worktrees)?;
    let path = contained(root, rel)?;
    if std::fs::symlink_metadata(&path).is_ok() {
        bail!(exists_already(i18n::ui(), rel));
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| io_failed(rel, e))?;
    }
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
    {
        Ok(_) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            bail!(exists_already(i18n::ui(), rel))
        }
        Err(e) => Err(io_failed(rel, e)),
    }
}

/// Creates the empty folder `rel`, its missing parents with it. Refused when something is already
/// there, and in the agents' worktrees (as `write`).
pub fn mkdir(root: &Path, rel: &str, worktrees: &[String]) -> Result<()> {
    validate_rel(rel)?;
    valid_names(rel)?;
    in_worktrees(root, rel, worktrees)?;
    let path = contained(root, rel)?;
    if std::fs::symlink_metadata(&path).is_ok() {
        bail!(exists_already(i18n::ui(), rel));
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| io_failed(rel, e))?;
    }
    match std::fs::create_dir(&path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            bail!(exists_already(i18n::ui(), rel))
        }
        Err(e) => Err(io_failed(rel, e)),
    }
}

/// Renames the file or folder `from` to `to`, into other folders when `to` names some (made if
/// need be). Refused when something is at `to` already, unless it is `from` itself, spelled in
/// another case on a disk that ignores it: changing only the case is a rename like any other. A
/// file written at `to` meanwhile (by an agent) makes it fail rather than be replaced.
pub fn rename(root: &Path, from: &str, to: &str, kept: &[Kept]) -> Result<()> {
    validate_rel(from)?;
    validate_rel(to)?;
    valid_names(to)?;
    let worktrees = worktree_folders(kept);
    in_worktrees(root, from, &worktrees)?;
    holds_kept(root, from, kept)?;
    // Named as a folder that would hold worktrees, `to` holds none: nothing is there.
    in_worktrees(root, to, &worktrees)?;
    let src = native(root, from)?;
    let dst = native(root, to)?;
    if std::fs::symlink_metadata(&src).is_err() {
        return Err(not_found(from));
    }
    let slash = |s: &str| s.replace('\\', "/");
    let (a, b) = (slash(from), slash(to));
    if a == b {
        return Ok(());
    }
    let (lower_a, lower_b) = (a.to_lowercase(), b.to_lowercase());
    if lower_b.starts_with(&format!("{lower_a}/")) {
        bail!(tr!("{to} est dans {from}", "{to} is inside {from}"));
    }
    if std::fs::symlink_metadata(&dst).is_ok() {
        // On a disk that ignores case, `to` is found because it is `from`: its name, spelled as
        // typed, is then not one its folder lists.
        let same_folder = Path::new(&a).parent() == Path::new(&b).parent();
        if !(same_folder && lower_a == lower_b && !listed(&dst)) {
            bail!(exists_already(i18n::ui(), to));
        }
        return std::fs::rename(&src, &dst).map_err(|e| io_failed(from, e));
    }
    // Refused, the move takes back the folders it made for itself.
    let made = dst.parent().map(missing_dirs).unwrap_or_default();
    if let Some(parent) = dst.parent() {
        std::fs::create_dir_all(parent).map_err(|e| {
            unmake(&made);
            io_failed(to, e)
        })?;
    }
    move_new(&src, &dst).map_err(|e| {
        unmake(&made);
        match e.kind() {
            std::io::ErrorKind::AlreadyExists => anyhow!(exists_already(i18n::ui(), to)),
            _ => io_failed(from, e),
        }
    })
}

/// What the system said when `rel` could not be made, moved or opened.
fn io_failed(rel: &str, e: std::io::Error) -> anyhow::Error {
    anyhow!(tr!("{rel} : {e}", "{rel}: {e}"))
}

/// The folders missing on the way to `dir`, it included, deepest first: those `create_dir_all`
/// makes.
fn missing_dirs(dir: &Path) -> Vec<std::path::PathBuf> {
    dir.ancestors()
        .take_while(|d| std::fs::symlink_metadata(d).is_err())
        .map(Path::to_path_buf)
        .collect()
}

/// Removes the folders `made` (deepest first) still empty: one an agent wrote in meanwhile stays.
fn unmake(made: &[std::path::PathBuf]) {
    for d in made {
        let _ = std::fs::remove_dir(d);
    }
}

/// `rename` as the editor asks for it: refused first when it only changes the case of what git
/// tracks (see `case_of_tracked`), then done off the async workers (a folder on a slow disk takes a
/// moment).
pub async fn rename_entry(root: String, from: String, to: String, kept: Vec<Kept>) -> Result<()> {
    case_of_tracked(&root, &from, &to).await?;
    tokio::task::spawn_blocking(move || rename(Path::new(&root), &from, &to, &kept)).await?
}

/// Refuses renaming `from` to `to` when only the case changes and git tracks `from` (a file, or
/// files below a folder): on a disk that ignores case, git goes on listing them under their old
/// names, and the tree would no longer show the file its tabs moved to. `git mv` renames them for
/// git too. What git does not track (or outside a repository) changes case like any rename.
async fn case_of_tracked(root: &str, from: &str, to: &str) -> Result<()> {
    let slash = |s: &str| s.replace('\\', "/");
    let (a, b) = (slash(from), slash(to));
    if a == b || a.to_lowercase() != b.to_lowercase() {
        return Ok(());
    }
    // Taken as written: a name holding `*` or `[` is no pattern.
    let listed = git::run(
        root,
        &[
            "--literal-pathspecs",
            "ls-files",
            "-z",
            "--cached",
            "--",
            &a,
        ],
    )
    .await;
    // Git unable to list the index: the tree is the folder walked, which shows the new name.
    if listed.is_ok_and(|out| !out.is_empty()) {
        bail!(tr!(
            "git suit « {from} » sous ce nom : pour n’en changer que la casse, passe par git mv \
             dans un terminal.",
            "git tracks “{from}” under this name: to change only its case, use git mv in a \
             terminal."
        ));
    }
    Ok(())
}

/// Sends the file or folder `rel` (with all it holds) to the trash with `send` (`to_trash`, or
/// what a test gives). Never the root, nor the agents' worktrees or a folder holding them; a link
/// goes, not what it points to (which is never outside the root anyway).
pub fn delete(
    root: &Path,
    rel: &str,
    kept: &[Kept],
    send: impl FnOnce(&Path) -> Result<()>,
) -> Result<()> {
    validate_rel(rel)?;
    in_worktrees(root, rel, &worktree_folders(kept))?;
    holds_kept(root, rel, kept)?;
    let path = native(root, rel)?;
    if std::fs::symlink_metadata(&path).is_err() {
        return Err(not_found(rel));
    }
    // A link to the root would take its place in the trash's eyes, or in the user's.
    if std::fs::canonicalize(&path)? == std::fs::canonicalize(root)? {
        bail!(tr!(
            "{rel} est la racine de la source",
            "{rel} is the root of the source"
        ));
    }
    send(&path)
}

/// The system's trash: the Recycle Bin on Windows, the Trash on macOS, where the user can put the
/// file back. On a thread of its own: Windows' shell wants COM set up its way on the thread that
/// calls it, and `trash` panics when something else set it up otherwise on one of the pool's.
pub fn to_trash(path: &Path) -> Result<()> {
    let path = path.to_path_buf();
    std::thread::spawn(move || {
        #[cfg(target_os = "macos")]
        let ctx = {
            use trash::macos::{DeleteMethod, TrashContextExtMacos};
            let mut c = trash::TrashContext::default();
            // Through the Finder, macOS would first ask to let the app control it.
            c.set_delete_method(DeleteMethod::NsFileManager);
            c
        };
        #[cfg(not(target_os = "macos"))]
        let ctx = trash::TrashContext::default();
        ctx.delete(&path).map_err(|e| {
            log::warn!("trash {}: {e}", path.display());
            anyhow!(trash_message(i18n::ui(), &e))
        })
    })
    .join()
    .map_err(|_| {
        anyhow!(tr!(
            "la corbeille n’a pas répondu",
            "the trash didn’t respond"
        ))
    })?
}

/// What the system's file manager is asked to show (« Afficher dans l'Explorateur »).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reveal {
    /// A folder opened: the root of a source.
    Open(PathBuf),
    /// A file or a folder, selected in the folder holding it.
    Select(PathBuf),
}

/// The file or folder `rel` of `root`, to select in the system's file manager: refused when its
/// spelling leaves the root (absolute, a drive, `..`) or when nothing is there. It is the path as
/// written that stays in the root, not where a link on it leads: the tree lists a link, so it is
/// shown, not refused as `contained` would. The plugin canonicalizes it under macOS and Linux (the
/// file manager shows where it leads, a broken one fails and its folder is opened, see
/// `reveal_with`); under Windows the link itself is shown. Joined by components, as the system
/// writes its paths.
pub fn reveal_path(root: &Path, rel: &str) -> Result<PathBuf> {
    let mut path = root.to_path_buf();
    for c in Path::new(rel).components() {
        match c {
            Component::Normal(name) => path.push(name),
            Component::CurDir => {}
            _ => return Err(outside(rel)),
        }
    }
    if std::fs::symlink_metadata(&path).is_err() {
        return Err(not_found(rel));
    }
    Ok(path)
}

/// The folder `dir` of a source, to open in the system's file manager: refused, in the app's words
/// rather than the system's, when it is no longer there (moved, its WSL distribution gone).
pub fn reveal_folder(dir: PathBuf) -> Result<Reveal> {
    if !dir.is_dir() {
        bail!(tr!(
            "Le dossier {dir} n'existe plus",
            "The folder {dir} no longer exists",
            dir = dir.display()
        ));
    }
    Ok(Reveal::Open(dir))
}

/// Shows `what` in the system's file manager: the Explorer, the Finder, or the desktop's on Linux
/// (asked through D-Bus). On a thread of its own, as the trash: Windows' shell wants COM set up its
/// way on the thread that calls it. Only inside `roots`, the folders of the projects, their
/// worktrees and the data folder (`opening`, audit SEC-12).
pub fn reveal(what: Reveal, roots: Vec<PathBuf>) -> Result<()> {
    std::thread::spawn(move || {
        reveal_with(
            &what,
            |path| {
                let allowed = crate::opening::allow(&roots, path, true)?;
                select_and_again(
                    path,
                    |_| allowed.open(),
                    || std::thread::sleep(std::time::Duration::from_secs(1)),
                )
            },
            |dir| crate::opening::allow(&roots, dir, false)?.open(),
        )
        .inspect_err(|e| log::warn!("reveal {what:?}: {e:#}"))
    })
    .join()
    .map_err(|_| {
        anyhow!(tr!(
            "le gestionnaire de fichiers n’a pas répondu",
            "the file manager didn’t respond"
        ))
    })?
}

/// Selects `path` with `select`; under Windows, a second time once `wait` is over. The Explorer
/// sometimes opens its new window on the folder without selecting the item, though the call
/// succeeded (2 times in 20 from a fresh process, about 1 in 4 from the app, on 2026-10-15). The
/// second call is an empirical fix, of unknown cause (the call repeated, or the thread kept alive a
/// second longer; a thread kept for the app's life did not help): with it, the item was selected
/// 20 times in 20 out of the app and 22 times in 22 in it, always in a single window.
fn select_and_again(
    path: &Path,
    select: impl Fn(&Path) -> Result<()>,
    wait: impl FnOnce(),
) -> Result<()> {
    select(path)?;
    if cfg!(windows) {
        wait();
        // The window is shown already: a failure now changes nothing for the user.
        let _ = select(path);
    }
    Ok(())
}

/// `what` shown by `select` and `open`. An item that cannot be selected (no file manager answering
/// on D-Bus under Linux, a broken link) has the folder holding it opened instead, as « Ouvrir le
/// dossier contenant » says; when that fails too, the selection's error is the one told.
fn reveal_with(
    what: &Reveal,
    select: impl FnOnce(&Path) -> Result<()>,
    open: impl Fn(&Path) -> Result<()>,
) -> Result<()> {
    match what {
        Reveal::Open(dir) => open(dir),
        Reveal::Select(path) => select(path).or_else(|e| {
            log::warn!("select {}: {e:#}", path.display());
            match path.parent() {
                Some(dir) => open(dir).map_err(|_| e),
                None => Err(e),
            }
        }),
    }
}

/// The names of a path, lowercase: case is ignored on Windows and macOS.
fn lower_parts(s: &str) -> Vec<String> {
    s.split(['/', '\\'])
        .filter(|p| !p.is_empty() && *p != ".")
        .map(str::to_lowercase)
        .collect()
}

/// Refuses `rel` when it is in the agents' worktrees: below a `.claude/worktrees` at any depth (as
/// the search leaves them out), or in one of the folders `worktrees` of the root (the project's own
/// « Dossier des worktrees »), spelled so or reached through a link on the way.
fn in_worktrees(root: &Path, rel: &str, worktrees: &[String]) -> Result<()> {
    let mut folders: Vec<Vec<String>> = Vec::new();
    for w in worktrees {
        folders.push(lower_parts(w));
        folders.extend(real_rel(root, w).map(|r| lower_parts(&r)));
    }
    folders.retain(|f| !f.is_empty());
    for path in [Some(rel.to_string()), real_rel(root, rel)]
        .into_iter()
        .flatten()
    {
        let parts = lower_parts(&path);
        if parts
            .windows(2)
            .any(|w| w[0] == ".claude" && w[1] == "worktrees")
            || folders.iter().any(|f| parts.starts_with(f))
        {
            bail!(tr!(
                "{rel} est dans les worktrees des agents",
                "{rel} is in the agents’ worktrees"
            ));
        }
    }
    Ok(())
}

/// The folders of `kept` that hold worktrees (`Holds::Worktrees`): nothing is made nor moved in them.
fn worktree_folders(kept: &[Kept]) -> Vec<String> {
    kept.iter()
        .filter(|k| k.what == Holds::Worktrees)
        .map(|k| k.path.clone())
        .collect()
}

/// A folder of the source that no rename or deletion takes with it, and what it is, for the refusal
/// to say.
#[derive(Debug, Clone, PartialEq)]
pub struct Kept {
    /// From the root, with `/`.
    pub path: String,
    pub what: Holds,
}

/// What a kept folder is: a `.claude/worktrees` folder, one agent's worktree (of any project of the
/// repository, or a validation's), a project's folder.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Holds {
    Worktrees,
    Worktree,
    Project,
}

impl Holds {
    /// Why `rel` is not renamed nor deleted: it is such a folder (`itself`), or holds one. A whole
    /// sentence each, the words around the folder's change from one language to the other.
    pub fn refusal(self, lang: Lang, rel: &str, itself: bool) -> String {
        match (self, itself) {
            (Holds::Worktrees, true) => tr_in!(
                lang,
                "{rel} est les worktrees des agents",
                "{rel} is the folder of the agents’ worktrees"
            ),
            (Holds::Worktrees, false) => tr_in!(
                lang,
                "{rel} contient les worktrees des agents",
                "{rel} holds the agents’ worktrees"
            ),
            (Holds::Worktree, true) => tr_in!(
                lang,
                "{rel} est le worktree d’un agent",
                "{rel} is an agent’s worktree"
            ),
            (Holds::Worktree, false) => tr_in!(
                lang,
                "{rel} contient le worktree d’un agent",
                "{rel} holds an agent’s worktree"
            ),
            (Holds::Project, true) => tr_in!(
                lang,
                "{rel} est le dossier d’un projet",
                "{rel} is a project’s folder"
            ),
            (Holds::Project, false) => tr_in!(
                lang,
                "{rel} contient le dossier d’un projet",
                "{rel} holds a project’s folder"
            ),
        }
    }
}

/// Refuses `rel` when renaming or deleting it would take one of the `kept` folders that are there
/// with it: it is one, or holds one, as spelled or as the disk has them (an 8.3 name is its folder).
fn holds_kept(root: &Path, rel: &str, kept: &[Kept]) -> Result<()> {
    let spelled = lower_parts(rel);
    let real = real_rel(root, rel).map(|r| lower_parts(&r));
    for k in kept {
        if std::fs::symlink_metadata(root.join(&k.path)).is_err() {
            continue;
        }
        let mut names = vec![lower_parts(&k.path)];
        names.extend(real_rel(root, &k.path).map(|r| lower_parts(&r)));
        let Some(path) = [Some(&spelled), real.as_ref()]
            .into_iter()
            .flatten()
            .find(|p| names.iter().any(|n| n.starts_with(p)))
        else {
            continue;
        };
        let itself = names.iter().any(|n| n == path);
        bail!(k.what.refusal(i18n::ui(), rel, itself));
    }
    Ok(())
}

/// Why the trash refused, in the user's words (its own are terse, and kept in the log).
fn trash_message(lang: Lang, e: &trash::Error) -> String {
    match e {
        trash::Error::CouldNotAccess { .. } | trash::Error::CanonicalizePath { .. } => tr_in!(
            lang,
            "le fichier est introuvable ou inaccessible",
            "the file can’t be found or accessed"
        ),
        // Windows' shell says « Some operations were aborted » for a file in use or protected.
        _ => tr_in!(
            lang,
            "un fichier est peut-être ouvert ailleurs ou protégé",
            "a file may be open elsewhere or protected"
        ),
    }
}

/// `rel` from the root as the disk has it: the links on the way to it followed (from the deepest
/// part of it that is there), not the one it may be itself; its own name as the disk has it when it
/// is not a link (an 8.3 name read as its long one). None outside the root, which `contained`
/// refuses anyway.
fn real_rel(root: &Path, rel: &str) -> Option<String> {
    let full = root.join(rel);
    let itself = std::fs::symlink_metadata(&full).is_ok_and(|m| !m.file_type().is_symlink());
    let (mut dir, mut rest) = if itself {
        (full.clone(), Vec::new())
    } else {
        (
            full.parent()?.to_path_buf(),
            vec![full.file_name()?.to_os_string()],
        )
    };
    let real = loop {
        if let Ok(real) = std::fs::canonicalize(&dir) {
            break real;
        }
        rest.push(dir.file_name()?.to_os_string());
        dir = dir.parent()?.to_path_buf();
    };
    let mut path = real
        .strip_prefix(std::fs::canonicalize(root).ok()?)
        .ok()?
        .to_path_buf();
    path.extend(rest.iter().rev());
    Some(path.to_string_lossy().replace('\\', "/"))
}

/// `rel` inside `root` (see `contained`), joined part by part: the tree's paths use `/`, which
/// the shell taking a file to the trash on Windows does not read as its `\`.
fn native(root: &Path, rel: &str) -> Result<std::path::PathBuf> {
    contained(root, rel)?;
    let mut path = root.to_path_buf();
    path.extend(Path::new(rel).components().filter_map(|c| match c {
        Component::Normal(name) => Some(name),
        _ => None,
    }));
    Ok(path)
}

/// Whether the folder of `path` lists its name as written, case included.
fn listed(path: &Path) -> bool {
    let (Some(dir), Some(name)) = (path.parent(), path.file_name()) else {
        return false;
    };
    std::fs::read_dir(dir)
        .map(|entries| entries.flatten().any(|e| e.file_name() == name))
        .unwrap_or(false)
}

/// Moves `from` to `to`, failing with `AlreadyExists` rather than replacing what is at `to` at
/// that very moment, an empty folder included. Never a copy: both are in the same root.
#[cfg(windows)]
fn move_new(from: &Path, to: &Path) -> std::io::Result<()> {
    use windows_sys::Win32::Storage::FileSystem::MoveFileExW;
    // No MOVEFILE_REPLACE_EXISTING: what is there stays, and the call fails.
    let ok = unsafe { MoveFileExW(wide(from).as_ptr(), wide(to).as_ptr(), 0) };
    if ok == 0 {
        Err(std::io::Error::last_os_error())
    } else {
        Ok(())
    }
}

/// `path` for a wide Win32 call, in its `\\?\` form when long: past 260 characters, a plain
/// path is refused.
#[cfg(windows)]
fn wide(path: &Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    let plain = path.to_string_lossy().replace('/', "\\");
    let long = if plain.len() < 248 || plain.starts_with(r"\\?\") {
        plain
    } else if let Some(share) = plain.strip_prefix(r"\\") {
        format!(r"\\?\UNC\{share}")
    } else {
        format!(r"\\?\{plain}")
    };
    std::ffi::OsStr::new(&long)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

#[cfg(target_os = "macos")]
fn move_new(from: &Path, to: &Path) -> std::io::Result<()> {
    use std::os::unix::ffi::OsStrExt;
    let c = |p: &Path| {
        std::ffi::CString::new(p.as_os_str().as_bytes())
            .map_err(|_| std::io::Error::from(std::io::ErrorKind::InvalidInput))
    };
    let (f, t) = (c(from)?, c(to)?);
    if unsafe { libc::renamex_np(f.as_ptr(), t.as_ptr(), libc::RENAME_EXCL) } == 0 {
        return Ok(());
    }
    let e = std::io::Error::last_os_error();
    // A volume that cannot (ENOTSUP): an ordinary rename, `to` found free just before.
    if e.raw_os_error() == Some(libc::ENOTSUP) && std::fs::symlink_metadata(to).is_err() {
        return std::fs::rename(from, to);
    }
    Err(e)
}

/// Elsewhere (the app is made for Windows and macOS), `to` is found free just before.
#[cfg(not(any(windows, target_os = "macos")))]
fn move_new(from: &Path, to: &Path) -> std::io::Result<()> {
    if std::fs::symlink_metadata(to).is_ok() {
        return Err(std::io::ErrorKind::AlreadyExists.into());
    }
    std::fs::rename(from, to)
}

/// A name Windows keeps as typed and gives a file: not ending with a dot or a space (it would drop
/// them), without the characters it refuses, and not a device (`CON`, `NUL.txt`, `COM1`…).
#[cfg(windows)]
fn windows_name(name: &str) -> Result<()> {
    if name.ends_with(['.', ' ']) || name.chars().any(|c| c < ' ' || "<>:\"|?*".contains(c)) {
        bail!(tr!("nom invalide", "invalid name"));
    }
    let stem = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_ascii_uppercase();
    let device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ((stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.len() == 4
            && stem.as_bytes()[3].is_ascii_digit()
            && stem.as_bytes()[3] != b'0');
    if device {
        bail!(tr!("nom invalide", "invalid name"));
    }
    Ok(())
}

/// The one way bytes reach a file: written to the temporary path `tmp` (created only if nothing
/// is there, so a planted link is never followed), then renamed over `path`. The temporary file
/// is removed only when this call created it and the write or the rename failed. `write()` calls
/// it with a unique name; the planted-link test calls it with a name it chose.
fn write_via(path: &Path, tmp: &Path, bytes: &[u8]) -> Result<()> {
    // Create temp file; only clean up if we successfully created it.
    let mut temp_file = create_temp(tmp)?;
    use std::io::Write;
    if let Err(e) = temp_file.write_all(bytes) {
        let _ = std::fs::remove_file(tmp);
        return Err(e.into());
    }
    drop(temp_file);

    #[cfg(unix)]
    if let Ok(meta) = std::fs::metadata(path) {
        let _ = std::fs::set_permissions(tmp, meta.permissions());
    }

    if let Err(e) = std::fs::rename(tmp, path) {
        let _ = std::fs::remove_file(tmp);
        return Err(e.into());
    }
    Ok(())
}

/// More files than that and the tree is cut.
pub const MAX_TREE_FILES: usize = 50_000;

/// The files of a source, relative to `root` with forward slashes.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Tree {
    pub root: String,
    pub files: Vec<String>,
    pub truncated: bool,
    /// The files of `files` that git ignores: the ones the project copies into its worktrees.
    pub ignored: Vec<String>,
}

/// What git lists and is still on disk (tracked and untracked, the agents' worktrees left out),
/// or the folder walked when it is not a repository or git cannot list it. Ignored files are not
/// there, but those matching one of the `copied` patterns (the project's « Fichiers copiés dans les
/// worktrees »): the editor shows what the agents get beside the code. A file git tracks is never
/// one of them, and nothing here lets one into a commit. The patterns match from `root`, and also
/// from the folder `below` it (the project's, with a trailing slash, when it is a subfolder of its
/// repository): the copy takes from there, and the commit guard accepts both.
pub async fn tree(root: &str, copied: &[String], below: &str) -> Tree {
    tree_up_to(root, MAX_TREE_FILES, copied, below).await
}

/// `tree`, cut at `max` files (a smaller `max` lets the cut be tested).
async fn tree_up_to(root: &str, max: usize, copied: &[String], below: &str) -> Tree {
    let mut ignored = Vec::new();
    let listed = match git::toplevel(root).await {
        Some(_) => {
            // They all read the working tree: asked together.
            let (listed, shown, shown_below) = tokio::join!(
                git_files(root),
                testlaunch::matching_ignored(root, copied),
                copied_below(root, copied, below)
            );
            if listed.is_ok() {
                ignored = shown;
                ignored.extend(shown_below);
                ignored.sort();
                ignored.dedup();
            }
            listed.ok()
        }
        None => None,
    };
    // Not a repository, or git cannot list it: the folder is walked, and it has no ignored file.
    let mut files = match listed {
        Some(f) => f,
        None => walk(root, max).await,
    };
    let mut truncated = files.len() > max;
    files.truncate(max);
    // The copied files are cut apart from the others: a repository full of ignored logs matching a
    // wide pattern must not push the files of the code out of the tree.
    truncated |= ignored.len() > max;
    ignored.truncate(max);
    if !ignored.is_empty() {
        files.extend(ignored.iter().cloned());
        files.sort();
        files.dedup();
    }
    Tree {
        root: root.to_string(),
        files,
        truncated,
        ignored,
    }
}

/// The files matching `copied` in the folder `below` the root (empty for the root itself), from the
/// root as every path of the tree is.
async fn copied_below(root: &str, copied: &[String], below: &str) -> Vec<String> {
    if below.is_empty() {
        return Vec::new();
    }
    let dir = Path::new(root).join(below);
    testlaunch::matching_ignored(&dir.to_string_lossy(), copied)
        .await
        .into_iter()
        .map(|f| format!("{below}{f}"))
        .collect()
}

/// The files git lists that are still on disk: tracked files deleted from the working tree
/// (not committed yet) are left out.
async fn git_files(root: &str) -> Result<Vec<String>> {
    let mut files = git::list_files(root).await?;
    let gone = git::run(root, &["ls-files", "-z", "--deleted"]).await?;
    let gone: std::collections::HashSet<String> = String::from_utf8_lossy(&gone)
        .split('\0')
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect();
    files.retain(|f| !gone.contains(f));
    Ok(files)
}

/// The folder walked, sorted, off the async workers (it can be 50 000 files).
async fn walk(root: &str, max: usize) -> Vec<String> {
    let root = root.to_string();
    tokio::task::spawn_blocking(move || {
        let mut f = git::walk_files(&root, max + 1);
        f.sort();
        f
    })
    .await
    .unwrap_or_default()
}

/// The version a file is compared with, and what it is called.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Base {
    /// "HEAD", or the branch a worktree left.
    pub reference: String,
    /// None when the file is not there (new), is not a file or is not text.
    pub text: Option<String>,
}

/// HEAD's version of `rel`; for a worktree (`base_branch` given), the version where its branch
/// left that base, so that the agent's commits count as changes. None outside a repository.
pub async fn base(root: &str, base_branch: Option<&str>, rel: &str) -> Result<Option<Base>> {
    validate_rel(rel)?;
    contained(Path::new(root), rel)?;
    if git::toplevel(root).await.is_none() {
        return Ok(None);
    }
    let head = || ("HEAD".to_string(), "HEAD".to_string());
    let (rev, reference) = match base_branch {
        Some(b) => match git::text(root, &["merge-base", "HEAD", b]).await {
            Ok(sha) if !sha.is_empty() => (sha, b.to_string()),
            _ => head(),
        },
        None => head(),
    };
    let spec = format!("{rev}:./{}", rel.replace('\\', "/"));
    // Capped as the file itself is (ESC-653): a blob of the history can be gigabytes. Past the
    // cap, no base to compare with, as for a file too big to open.
    let text =
        match git::run_capped(root, &["cat-file", "blob", &spec], MAX_EDIT_BYTES as usize).await {
            Ok((bytes, false)) => decode(&bytes).text,
            _ => None,
        };
    Ok(Some(Base { reference, text }))
}

/// HEAD's version of `rel` as it is, bytes and all (LR-6: the start of the turn of a binary, an image before / after),
/// capped as `base` is. None outside a repository, when it is not in HEAD or past the cap.
pub async fn base_bytes(root: &str, rel: &str) -> Option<Vec<u8>> {
    validate_rel(rel).ok()?;
    contained(Path::new(root), rel).ok()?;
    git::toplevel(root).await?;
    let spec = format!("HEAD:./{}", rel.replace('\\', "/"));
    match git::run_capped(root, &["cat-file", "blob", &spec], MAX_EDIT_BYTES as usize).await {
        Ok((bytes, false)) => Some(bytes),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths::test_dir;

    #[test]
    fn an_item_the_file_manager_cannot_select_has_its_folder_opened() {
        let item = PathBuf::from("root").join("src").join("app.ts");
        let opened = std::cell::RefCell::new(Vec::new());
        let open = |d: &Path| {
            opened.borrow_mut().push(d.to_path_buf());
            Ok(())
        };
        // Selected: nothing else is opened.
        reveal_with(&Reveal::Select(item.clone()), |_| Ok(()), open).unwrap();
        assert!(opened.borrow().is_empty());
        // Not selected (no file manager answering on D-Bus under Linux): the folder holding it.
        let refused = |_: &Path| Err(anyhow!("org.freedesktop.DBus.Error.ServiceUnknown"));
        reveal_with(&Reveal::Select(item.clone()), refused, open).unwrap();
        assert_eq!(*opened.borrow(), vec![PathBuf::from("root").join("src")]);
        // Neither: what the selection said.
        let e = reveal_with(&Reveal::Select(item), refused, |_| {
            Err(anyhow!("no xdg-open"))
        })
        .unwrap_err();
        assert_eq!(e.to_string(), "org.freedesktop.DBus.Error.ServiceUnknown");
        // A folder is opened, not selected.
        let root = PathBuf::from("root");
        reveal_with(&Reveal::Open(root.clone()), refused, open).unwrap();
        assert_eq!(opened.borrow().last(), Some(&root));
    }

    #[test]
    fn the_explorer_is_asked_again_to_select_the_item_once_its_window_is_there() {
        let path = Path::new("root").join("src").join("app.ts");
        let calls = std::cell::Cell::new(0);
        let waited = std::cell::Cell::new(false);
        let select = |_: &Path| {
            calls.set(calls.get() + 1);
            Ok(())
        };
        select_and_again(&path, select, || waited.set(true)).unwrap();
        let expected = if cfg!(windows) { (2, true) } else { (1, false) };
        assert_eq!((calls.get(), waited.get()), expected);
        // A selection refused is not asked again: the folder holding the item is opened instead.
        calls.set(0);
        let refused = |_: &Path| {
            calls.set(calls.get() + 1);
            Err(anyhow!("refused"))
        };
        let e = select_and_again(&path, refused, || panic!("no wait")).unwrap_err();
        assert_eq!((calls.get(), e.to_string()), (1, "refused".to_string()));
    }

    #[cfg(unix)]
    #[test]
    fn a_broken_link_of_the_tree_has_its_folder_opened() {
        let root = test_dir("fsedit-reveal-broken-link");
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::os::unix::fs::symlink(root.join("nowhere"), root.join("src").join("gone")).unwrap();
        // Listed by the tree, so taken: it is there, as a link.
        let path = reveal_path(&root, "src/gone").unwrap();
        assert_eq!(path, root.join("src").join("gone"));
        // The plugin canonicalizes it first, which fails before any file manager is asked: the
        // folder holding it is opened instead.
        let opened = std::cell::RefCell::new(Vec::new());
        reveal_with(
            &Reveal::Select(path),
            |p| tauri_plugin_opener::reveal_item_in_dir(p).map_err(|e| anyhow!(e)),
            |d| {
                opened.borrow_mut().push(d.to_path_buf());
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(*opened.borrow(), vec![root.join("src")]);
    }

    #[cfg(unix)]
    #[test]
    fn a_link_leading_out_of_the_source_is_taken_as_written() {
        let base = test_dir("fsedit-reveal-link-out");
        let (root, outside) = (base.join("repo"), base.join("elsewhere"));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::os::unix::fs::symlink(&outside, root.join("out")).unwrap();
        // The path written is in the source, so it is not refused: the link itself is what is asked
        // for…
        let path = reveal_path(&root, "out").unwrap();
        assert_eq!(path, root.join("out"));
        // …and the plugin, which canonicalizes it under macOS and Linux, shows where it leads: a
        // folder out of the source. (Not called here: it would open the Finder on a Mac.)
        let shown = std::fs::canonicalize(&path).unwrap();
        assert!(
            !shown.starts_with(std::fs::canonicalize(&root).unwrap()),
            "{shown:?}"
        );
        assert_eq!(shown, std::fs::canonicalize(&outside).unwrap());
        // A `..` written to get there is refused all the same.
        let e = reveal_path(&root, "../elsewhere").unwrap_err().to_string();
        assert!(e.contains("hors du dossier"), "{e}");
    }

    #[test]
    fn the_folder_of_a_source_gone_is_said_in_the_app_s_words() {
        let dir = test_dir("fsedit-reveal-folder");
        assert_eq!(
            reveal_folder(dir.clone()).unwrap(),
            Reveal::Open(dir.clone())
        );
        let gone = dir.join("gone");
        let e = reveal_folder(gone.clone()).unwrap_err().to_string();
        assert_eq!(e, format!("Le dossier {} n'existe plus", gone.display()));
    }

    #[test]
    fn decodes_text_line_endings_bom_and_binary() {
        let t = decode(b"\xEF\xBB\xBFa\r\nb\r\nc\n");
        assert_eq!(
            (t.kind, t.text.as_deref(), t.eol, t.bom),
            ("text", Some("a\nb\nc\n"), "crlf", true)
        );
        let t = decode(b"a\nb\n");
        assert_eq!((t.kind, t.eol, t.bom), ("text", "lf", false));
        assert_eq!(decode(b"PNG\0\x01").kind, "binary");
        assert_eq!(decode(&[0xff, 0xfe, 0x41]).kind, "binary");
        assert_eq!(decode(b"").text.as_deref(), Some(""));
        assert_eq!(decode(b"x\r\n").hash, hash(b"x\r\n"));
    }

    #[test]
    fn encodes_back_with_the_line_endings_and_bom_of_the_file() {
        assert_eq!(
            encode("a\nb\n", "crlf", true),
            b"\xEF\xBB\xBFa\r\nb\r\n".to_vec()
        );
        assert_eq!(encode("a\nb", "lf", false), b"a\nb".to_vec());
        // A stray CRLF typed or pasted in does not become CRCRLF.
        assert_eq!(encode("a\r\nb\n", "crlf", false), b"a\r\nb\r\n".to_vec());
    }

    #[test]
    fn reads_a_file_of_its_root_and_leaves_a_big_one_out() {
        let dir = test_dir("fsedit-read");
        std::fs::write(dir.join("a.ts"), "x\r\n").unwrap();
        let t = read(&dir, "a.ts").unwrap();
        assert_eq!((t.text.as_deref(), t.eol), (Some("x\n"), "crlf"));
        assert_eq!(t.hash, hash(b"x\r\n"));
        std::fs::write(
            dir.join("big.txt"),
            vec![b'a'; (MAX_EDIT_BYTES + 1) as usize],
        )
        .unwrap();
        let t = read(&dir, "big.txt").unwrap();
        assert_eq!((t.kind, t.text), ("tooLarge", None));
        assert_eq!(t.size, MAX_EDIT_BYTES + 1);
        let missing = read(&dir, "missing.ts").unwrap_err().to_string();
        assert!(missing.contains("introuvable"), "{missing}");
        assert!(read(&dir, "../x").is_err());
    }

    #[cfg(unix)]
    #[test]
    fn never_blocks_on_a_fifo_planted_in_the_tree_and_caps_what_it_reads() {
        use std::os::unix::ffi::OsStrExt;
        let dir = test_dir("fsedit-read-fifo");
        let fifo = dir.join("p.md");
        let c = std::ffi::CString::new(fifo.as_os_str().as_bytes()).unwrap();
        assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0);
        // No writer: opened blocking, each of these calls would hang here.
        assert!(read(&dir, "p.md").is_err());
        let err = write(&dir, "p.md", "x", "lf", false, Some("h"), &[]).unwrap_err();
        assert!(err.to_string().contains("not a regular file"), "{err}");
        assert!(read_regular(&fifo, 10).is_err());
        // The cap holds on the bytes read, not on a size taken before.
        let big = dir.join("big.bin");
        std::fs::write(&big, [b'a'; 11]).unwrap();
        assert!(read_regular(&big, 10).is_err());
        assert_eq!(read_regular(&big, 11).unwrap().len(), 11);
    }

    #[test]
    fn the_vscode_view_reads_any_file_in_bytes_and_nothing_out_of_its_root() {
        let dir = test_dir("fsedit-bytes");
        let png = [0x89, b'P', b'N', b'G', 0, 0, 0xff, 0x00, b'\r', b'\n'];
        std::fs::write(dir.join("logo.png"), png).unwrap();
        std::fs::write(dir.join("a.ts"), "\u{feff}x\r\n").unwrap();
        // Bytes as they are: a binary file, a text with its BOM and its CRLF.
        assert_eq!(read_bytes(&dir, "logo.png").unwrap(), png);
        assert_eq!(
            read_bytes(&dir, "a.ts").unwrap(),
            "\u{feff}x\r\n".as_bytes()
        );
        // Too big: refused, the size said after the tag the view reads.
        let err = read_bytes_up_to(&dir, "logo.png", 4)
            .unwrap_err()
            .to_string();
        assert_eq!(err, format!("{TOO_LARGE}:10"));
        // Missing: the error the editors tell apart.
        let missing = read_bytes(&dir, "nope.bin").unwrap_err();
        assert!(missing.downcast_ref::<NotFound>().is_some());
        // A folder, the root, and nothing out of the root, by any spelling.
        std::fs::create_dir(dir.join("src")).unwrap();
        assert!(read_bytes(&dir, "src").is_err());
        assert!(read_bytes(&dir, "").is_err());
        let outside = test_dir("fsedit-bytes-outside");
        std::fs::write(outside.join("secret.txt"), "secret").unwrap();
        let abs = outside.join("secret.txt").to_string_lossy().into_owned();
        for rel in [
            "../fsedit-bytes-outside/secret.txt",
            "src/../../fsedit-bytes-outside/secret.txt",
            abs.as_str(),
        ] {
            assert!(read_bytes(&dir, rel).is_err(), "{rel}");
            assert!(stat(&dir, rel).is_err(), "{rel}");
            assert!(
                write_bytes(&dir, rel, b"x", Expect::Any, &[]).is_err(),
                "{rel}"
            );
        }
        assert_eq!(
            std::fs::read_to_string(outside.join("secret.txt")).unwrap(),
            "secret"
        );
    }

    #[test]
    fn the_vscode_view_stats_a_file_a_folder_and_the_root() {
        let dir = test_dir("fsedit-stat");
        std::fs::create_dir(dir.join("src")).unwrap();
        std::fs::write(dir.join("src/a.ts"), "abc").unwrap();
        let root = stat(&dir, "").unwrap();
        assert_eq!(root.kind, "dir");
        assert_eq!(stat(&dir, "src").unwrap().kind, "dir");
        let a = stat(&dir, "src/a.ts").unwrap();
        assert_eq!((a.kind, a.size, a.readonly), ("file", 3, false));
        assert!(a.mtime > 0 && a.ctime > 0);
        let modified = std::fs::metadata(dir.join("src/a.ts"))
            .unwrap()
            .modified()
            .unwrap();
        assert_eq!(a.mtime, millis(Ok(modified)));
        assert!(stat(&dir, "src/none.ts")
            .unwrap_err()
            .downcast_ref::<NotFound>()
            .is_some());
    }

    #[test]
    fn the_vscode_view_writes_bytes_refused_when_the_file_changed_since_its_stamp() {
        let dir = test_dir("fsedit-write-bytes");
        let p = dir.join("a.bin");
        std::fs::write(&p, [1, 2, 3]).unwrap();
        let read = stat(&dir, "a.bin").unwrap();
        let seen = Stamp {
            mtime: read.mtime,
            size: read.size,
        };
        // Still the file read: written as given, its new stamp the one a stat finds.
        let now = write_bytes(
            &dir,
            "a.bin",
            &[0, 0xff, b'\r', b'\n'],
            Expect::Stamp(seen),
            &[],
        )
        .unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), [0, 0xff, b'\r', b'\n']);
        let after = stat(&dir, "a.bin").unwrap();
        assert_eq!(
            now,
            Stamp {
                mtime: after.mtime,
                size: after.size
            }
        );
        // Changed behind its back (an agent): refused, the file left as the agent wrote it.
        std::fs::write(&p, "written by an agent").unwrap();
        let err = write_bytes(&dir, "a.bin", b"mine", Expect::Stamp(now), &[]).unwrap_err();
        assert_eq!(err.to_string(), CHANGED);
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "written by an agent");
        // Overwritten on purpose (VS Code's « Overwrite »): no check.
        write_bytes(&dir, "a.bin", b"mine", Expect::Any, &[]).unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "mine");
        // Deleted behind its back.
        std::fs::remove_file(&p).unwrap();
        let err = write_bytes(&dir, "a.bin", b"x", Expect::Stamp(now), &[]).unwrap_err();
        assert_eq!(err.to_string(), DELETED);
        // A new file: made with its folders, refused when something is there already.
        write_bytes(&dir, "new/deep/b.bin", b"b", Expect::Absent, &[]).unwrap();
        assert_eq!(std::fs::read(dir.join("new/deep/b.bin")).unwrap(), b"b");
        let err = write_bytes(&dir, "new/deep/b.bin", b"c", Expect::Absent, &[]).unwrap_err();
        assert!(err.to_string().contains("existe déjà"), "{err}");
        assert_eq!(std::fs::read(dir.join("new/deep/b.bin")).unwrap(), b"b");
        // Never over a folder, never a new file in the agents' worktrees.
        assert!(write_bytes(&dir, "new", b"x", Expect::Any, &[]).is_err());
        let err =
            write_bytes(&dir, ".claude/worktrees/x/a.ts", b"x", Expect::Any, &[]).unwrap_err();
        assert!(err.to_string().contains("worktrees"), "{err}");
        assert!(!dir.join(".claude").exists());
        // No temporary file left behind.
        let left: Vec<_> = std::fs::read_dir(dir.join("new/deep"))
            .unwrap()
            .flatten()
            .map(|e| e.file_name())
            .collect();
        assert_eq!(left, vec![std::ffi::OsString::from("b.bin")]);
    }

    #[test]
    fn writes_atomically_keeping_crlf_and_refuses_a_file_changed_on_disk() {
        let dir = test_dir("fsedit-write");
        let p = dir.join("a.ts");
        std::fs::write(&p, "a\r\n").unwrap();
        let first = read(&dir, "a.ts").unwrap();
        let h = write(
            &dir,
            "a.ts",
            "a\nb\n",
            "crlf",
            false,
            Some(&first.hash),
            &[],
        )
        .unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"a\r\nb\r\n");
        assert_eq!(h, hash(b"a\r\nb\r\n"));
        // Changed behind the editor's back: refused, naming the version found, unless forced.
        std::fs::write(&p, "agent\n").unwrap();
        let err = write(&dir, "a.ts", "mine\n", "lf", false, Some(&h), &[]).unwrap_err();
        assert_eq!(err.to_string(), format!("{CHANGED}:{}", hash(b"agent\n")));
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "agent\n");
        write(&dir, "a.ts", "mine\n", "lf", false, None, &[]).unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "mine\n");
        // Deleted behind its back.
        let h = hash(b"mine\n");
        std::fs::remove_file(&p).unwrap();
        let err = write(&dir, "a.ts", "x\n", "lf", false, Some(&h), &[]).unwrap_err();
        assert_eq!(err.to_string(), DELETED);
        // Forced: created again, parent folders included, no temporary file left behind.
        write(&dir, "new/deep/b.ts", "b\n", "lf", false, None, &[]).unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.join("new/deep/b.ts")).unwrap(),
            "b\n"
        );
        let left: Vec<_> = std::fs::read_dir(dir.join("new/deep"))
            .unwrap()
            .flatten()
            .map(|e| e.file_name())
            .collect();
        assert_eq!(left, vec![std::ffi::OsString::from("b.ts")]);
        assert!(write(&dir, "../escape.ts", "x", "lf", false, None, &[]).is_err());
    }

    #[test]
    fn creates_an_empty_file_with_its_folders_but_never_over_one_that_is_there() {
        let dir = test_dir("fsedit-create");
        create(&dir, "a.ts", &[]).unwrap();
        assert_eq!(std::fs::read(dir.join("a.ts")).unwrap(), b"");
        create(&dir, "new/deep/b.ts", &[]).unwrap();
        assert!(dir.join("new/deep/b.ts").is_file());
        // There already, in any case on a disk that ignores it: refused, left as it was.
        std::fs::write(dir.join("c.ts"), "keep\n").unwrap();
        let err = create(&dir, "c.ts", &[]).unwrap_err().to_string();
        assert_eq!(err, "c.ts existe déjà");
        assert_eq!(std::fs::read_to_string(dir.join("c.ts")).unwrap(), "keep\n");
        assert!(create(&dir, "new", &[])
            .unwrap_err()
            .to_string()
            .contains("existe déjà"));
        #[cfg(any(windows, target_os = "macos"))]
        {
            assert_eq!(
                create(&dir, "C.TS", &[]).unwrap_err().to_string(),
                "C.TS existe déjà"
            );
            assert_eq!(std::fs::read_to_string(dir.join("c.ts")).unwrap(), "keep\n");
        }
        // A file where a folder is asked for.
        assert!(create(&dir, "c.ts/d.ts", &[]).is_err());
        assert!(create(&dir, "../escape.ts", &[]).is_err());
        assert!(!dir.parent().unwrap().join("escape.ts").exists());
        for rel in ["", ".", "sub/."] {
            assert!(create(&dir, rel, &[]).is_err(), "{rel:?}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn creates_no_file_under_a_name_windows_would_change_or_keeps_for_a_device() {
        let dir = test_dir("fsedit-create-win");
        for rel in [
            "a.",
            "b ",
            "sub./c.ts",
            "d?.ts",
            "e:f",
            "CON",
            "nul.txt",
            "x/com1",
        ] {
            let err = create(&dir, rel, &[]).unwrap_err().to_string();
            assert!(err.contains("nom invalide"), "{rel:?}: {err}");
        }
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
    }

    /// The names in `dir`, sorted.
    fn names(dir: &Path) -> Vec<String> {
        let mut n: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        n.sort();
        n
    }

    #[test]
    fn renames_a_file_and_a_folder_with_all_it_holds() {
        let dir = test_dir("fsedit-rename");
        std::fs::write(dir.join("a.ts"), "a\n").unwrap();
        rename(&dir, "a.ts", "b.ts", &[]).unwrap();
        assert_eq!(names(&dir), vec!["b.ts"]);
        assert_eq!(std::fs::read_to_string(dir.join("b.ts")).unwrap(), "a\n");
        // Into folders made on the way.
        rename(&dir, "b.ts", "lib/deep/b.ts", &[]).unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.join("lib/deep/b.ts")).unwrap(),
            "a\n"
        );
        std::fs::write(dir.join("lib/c.ts"), "c\n").unwrap();
        rename(&dir, "lib", "src", &[]).unwrap();
        assert_eq!(names(&dir), vec!["src"]);
        assert_eq!(names(&dir.join("src")), vec!["c.ts", "deep"]);
        assert!(dir.join("src/deep/b.ts").is_file());
        // Out of a folder, back to the root.
        rename(&dir, "src/deep/b.ts", "b.ts", &[]).unwrap();
        assert!(dir.join("b.ts").is_file());
        assert_eq!(
            rename(&dir, "missing.ts", "x.ts", &[])
                .unwrap_err()
                .to_string(),
            "missing.ts introuvable"
        );
        assert!(!dir.join("x.ts").exists());
    }

    #[test]
    fn renames_over_nothing_that_is_there() {
        let dir = test_dir("fsedit-rename-taken");
        std::fs::write(dir.join("a.ts"), "a\n").unwrap();
        std::fs::write(dir.join("b.ts"), "b\n").unwrap();
        std::fs::create_dir(dir.join("empty")).unwrap();
        let refused = |from: &str, to: &str| rename(&dir, from, to, &[]).unwrap_err().to_string();
        assert_eq!(refused("a.ts", "b.ts"), "b.ts existe déjà");
        // Not even an empty folder, which a rename could take the place of on macOS.
        assert_eq!(refused("a.ts", "empty"), "empty existe déjà");
        assert_eq!(refused("empty", "a.ts"), "a.ts existe déjà");
        #[cfg(any(windows, target_os = "macos"))]
        assert_eq!(refused("a.ts", "B.TS"), "B.TS existe déjà");
        assert_eq!(names(&dir), vec!["a.ts", "b.ts", "empty"]);
        assert_eq!(std::fs::read_to_string(dir.join("a.ts")).unwrap(), "a\n");
        assert_eq!(std::fs::read_to_string(dir.join("b.ts")).unwrap(), "b\n");
        // A folder into itself: refused before any folder is made in it.
        assert_eq!(
            refused("empty", "empty/sub/empty"),
            "empty/sub/empty est dans empty"
        );
        assert_eq!(names(&dir.join("empty")), Vec::<String>::new());
        // A folder where a file is.
        assert!(rename(&dir, "a.ts", "b.ts/a.ts", &[]).is_err());
        assert_eq!(names(&dir), vec!["a.ts", "b.ts", "empty"]);
    }

    #[test]
    fn renames_a_file_or_a_folder_in_another_case_only() {
        let dir = test_dir("fsedit-rename-case");
        std::fs::write(dir.join("a.ts"), "a\n").unwrap();
        rename(&dir, "a.ts", "A.ts", &[]).unwrap();
        assert_eq!(names(&dir), vec!["A.ts"]);
        assert_eq!(std::fs::read_to_string(dir.join("A.ts")).unwrap(), "a\n");
        std::fs::create_dir(dir.join("src")).unwrap();
        std::fs::write(dir.join("src/x.ts"), "x\n").unwrap();
        rename(&dir, "src", "Src", &[]).unwrap();
        assert_eq!(names(&dir), vec!["A.ts", "Src"]);
        assert_eq!(names(&dir.join("Src")), vec!["x.ts"]);
        // The same name: nothing to do.
        rename(&dir, "A.ts", "A.ts", &[]).unwrap();
        assert_eq!(names(&dir), vec!["A.ts", "Src"]);
    }

    #[test]
    fn renames_nothing_out_of_its_root_nor_through_a_link_leaving_it() {
        let base = test_dir("fsedit-rename-out");
        let root = base.join("root");
        let outside = base.join("outside");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(root.join("a.ts"), "a\n").unwrap();
        std::fs::write(outside.join("secret.txt"), "s\n").unwrap();
        for (from, to) in [
            ("../outside/secret.txt", "s.txt"),
            ("a.ts", "../escape.ts"),
            ("a.ts", "sub/../../escape.ts"),
            ("", "x.ts"),
            (".", "x"),
            ("a.ts", ""),
            ("a.ts", "."),
            ("a.ts", "sub/."),
        ] {
            assert!(rename(&root, from, to, &[]).is_err(), "{from:?} -> {to:?}");
        }
        let abs = outside.join("moved.ts").to_string_lossy().into_owned();
        assert!(rename(&root, "a.ts", &abs, &[]).is_err());
        if crate::paths::make_dir_link(&outside, &root.join("out")) {
            assert!(rename(&root, "out/secret.txt", "s.txt", &[]).is_err());
            assert!(rename(&root, "a.ts", "out/a.ts", &[]).is_err());
            assert!(rename(&root, "a.ts", "out/new/a.ts", &[]).is_err());
            assert_eq!(names(&outside), vec!["secret.txt"]);
        } else {
            eprintln!("skipped: cannot create a directory link here");
        }
        assert!(root.join("a.ts").is_file());
        assert!(!root.join("s.txt").exists());
        assert_eq!(names(&base), vec!["outside", "root"]);
    }

    /// What keeps `file` from being moved while it lives (None where nothing can): the file open
    /// without letting it go on Windows, its folder read-only elsewhere.
    fn held(file: &Path) -> Option<Box<dyn std::any::Any>> {
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            // FILE_SHARE_READ only: no FILE_SHARE_DELETE, which a move needs.
            let f = std::fs::OpenOptions::new()
                .read(true)
                .share_mode(1)
                .open(file)
                .ok()?;
            Some(Box::new(f))
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            struct ReadOnly(std::path::PathBuf);
            impl Drop for ReadOnly {
                fn drop(&mut self) {
                    let _ =
                        std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(0o755));
                }
            }
            if unsafe { libc::geteuid() } == 0 {
                return None;
            }
            let dir = file.parent()?.to_path_buf();
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o555)).ok()?;
            Some(Box::new(ReadOnly(dir)))
        }
    }

    #[test]
    fn a_move_that_fails_leaves_none_of_the_folders_it_made() {
        let dir = test_dir("fsedit-rename-fails");
        std::fs::create_dir_all(dir.join("lib")).unwrap();
        std::fs::create_dir_all(dir.join("docs")).unwrap();
        std::fs::write(dir.join("lib/a.ts"), "a\n").unwrap();
        let Some(hold) = held(&dir.join("lib/a.ts")) else {
            eprintln!("skipped: nothing keeps a file from moving here");
            return;
        };
        assert!(rename(&dir, "lib/a.ts", "new/deep/a.ts", &[]).is_err());
        assert_eq!(names(&dir), vec!["docs", "lib"]);
        // Only those it made: a folder that was there stays.
        assert!(rename(&dir, "lib/a.ts", "docs/deep/a.ts", &[]).is_err());
        assert_eq!(names(&dir.join("docs")), Vec::<String>::new());
        assert_eq!(names(&dir), vec!["docs", "lib"]);
        drop(hold);
        rename(&dir, "lib/a.ts", "new/deep/a.ts", &[]).unwrap();
        assert!(dir.join("new/deep/a.ts").is_file());
    }

    #[test]
    fn the_move_itself_fails_rather_than_replace_what_appeared_at_its_target() {
        // What an agent writes at the target between the check and the move is never replaced.
        let dir = test_dir("fsedit-move-new");
        std::fs::write(dir.join("a.ts"), "a\n").unwrap();
        std::fs::write(dir.join("b.ts"), "agent\n").unwrap();
        std::fs::create_dir(dir.join("d")).unwrap();
        let e = move_new(&dir.join("a.ts"), &dir.join("b.ts")).unwrap_err();
        assert_eq!(e.kind(), std::io::ErrorKind::AlreadyExists, "{e}");
        assert_eq!(
            std::fs::read_to_string(dir.join("b.ts")).unwrap(),
            "agent\n"
        );
        std::fs::create_dir(dir.join("empty")).unwrap();
        assert!(move_new(&dir.join("d"), &dir.join("empty")).is_err());
        assert_eq!(names(&dir), vec!["a.ts", "b.ts", "d", "empty"]);
        move_new(&dir.join("a.ts"), &dir.join("c.ts")).unwrap();
        assert_eq!(names(&dir), vec!["b.ts", "c.ts", "d", "empty"]);
    }

    /// What the trash of a test was sent.
    type Sent = std::rc::Rc<std::cell::RefCell<Vec<std::path::PathBuf>>>;

    /// A trash that keeps what it is sent, and leaves it on the disk.
    fn bin() -> (Sent, impl Fn(&Path) -> Result<()>) {
        let sent = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let keep = sent.clone();
        (sent, move |p: &Path| {
            keep.borrow_mut().push(p.to_path_buf());
            Ok(())
        })
    }

    #[test]
    fn deletes_a_file_or_a_folder_by_sending_it_to_the_trash() {
        let dir = test_dir("fsedit-delete");
        std::fs::create_dir_all(dir.join("src/lib")).unwrap();
        std::fs::write(dir.join("src/lib/a.ts"), "a\n").unwrap();
        let (sent, send) = bin();
        delete(&dir, "src/lib/a.ts", &[], &send).unwrap();
        delete(&dir, "src", &[], &send).unwrap();
        // Given with the system's separators, for its trash to read; nothing removed but by it.
        assert_eq!(
            *sent.borrow(),
            vec![dir.join("src").join("lib").join("a.ts"), dir.join("src")]
        );
        assert!(dir.join("src/lib/a.ts").is_file());
        assert_eq!(
            delete(&dir, "missing.ts", &[], &send)
                .unwrap_err()
                .to_string(),
            "missing.ts introuvable"
        );
        let err = delete(&dir, "src", &[], |_| bail!("corbeille pleine")).unwrap_err();
        assert_eq!(err.to_string(), "corbeille pleine");
        assert_eq!(sent.borrow().len(), 2);
    }

    #[test]
    fn deletes_neither_the_root_nor_anything_out_of_it() {
        let base = test_dir("fsedit-delete-root");
        let root = base.join("root");
        let outside = base.join("outside");
        std::fs::create_dir_all(root.join("sub")).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("secret.txt"), "s\n").unwrap();
        let (sent, send) = bin();
        for rel in [
            "",
            ".",
            "./",
            "sub/..",
            "sub/.",
            "..",
            "../outside/secret.txt",
        ] {
            assert!(delete(&root, rel, &[], &send).is_err(), "{rel:?}");
        }
        let abs = outside.join("secret.txt").to_string_lossy().into_owned();
        assert!(delete(&root, &abs, &[], &send).is_err());
        if crate::paths::make_dir_link(&outside, &root.join("out")) {
            assert!(delete(&root, "out/secret.txt", &[], &send).is_err());
        }
        // A link to the root itself is the root.
        if crate::paths::make_dir_link(&root, &root.join("self")) {
            let err = delete(&root, "self", &[], &send).unwrap_err().to_string();
            assert!(err.contains("racine"), "{err}");
        }
        assert!(sent.borrow().is_empty());
    }

    #[test]
    fn never_renames_deletes_or_makes_a_folder_in_the_agents_worktrees() {
        let dir = test_dir("fsedit-worktrees");
        for f in [
            ".claude/settings.json",
            ".claude/worktrees/dem-1/x.ts",
            "packages/web/index.ts",
            "packages/web/.claude/worktrees/dem-2/y.ts",
            "sub/.claude/worktrees/z/z.ts",
        ] {
            let p = dir.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, "x").unwrap();
        }
        let kept = vec![
            keep(".claude/worktrees", Holds::Worktrees),
            keep("packages/web/.claude/worktrees", Holds::Worktrees),
            // As the repository's list of worktrees gives it: an agent of another project, in `sub`.
            keep("sub/.claude/worktrees/z", Holds::Worktree),
        ];
        let (sent, send) = bin();
        // In them, at any depth, or holding those of the project's folder or of another project.
        for rel in [
            ".claude/worktrees/dem-1/x.ts",
            ".claude/worktrees/dem-1",
            ".claude/worktrees",
            ".CLAUDE/Worktrees/dem-1",
            "sub/.claude/worktrees/z",
            ".claude",
            "packages",
            "packages/web",
            "packages/web/.claude",
            "sub",
            "sub/.claude",
        ] {
            let err = delete(&dir, rel, &kept, &send).unwrap_err().to_string();
            assert!(err.contains("worktree"), "{rel}: {err}");
            let err = rename(&dir, rel, "moved", &kept).unwrap_err().to_string();
            assert!(err.contains("worktree"), "{rel}: {err}");
        }
        assert_eq!(
            delete(&dir, "sub", &kept, &send).unwrap_err().to_string(),
            "sub contient le worktree d’un agent"
        );
        assert!(rename(
            &dir,
            ".claude/settings.json",
            ".claude/worktrees/s.json",
            &kept
        )
        .is_err());
        assert!(mkdir(&dir, ".claude/worktrees/new", &[]).is_err());
        assert!(mkdir(&dir, "packages/web/.claude/worktrees/new", &[]).is_err());
        assert!(sent.borrow().is_empty());
        assert!(!dir.join("moved").exists());
        // What is beside them is the project's like any file.
        rename(&dir, "packages/web/index.ts", "packages/web/main.ts", &kept).unwrap();
        delete(&dir, ".claude/settings.json", &kept, &send).unwrap();
        mkdir(&dir, ".claude/agents", &[]).unwrap();
        assert_eq!(sent.borrow().len(), 1);
    }

    #[test]
    fn creates_no_file_in_the_agents_worktrees_but_saves_one_open_there() {
        let dir = test_dir("fsedit-worktrees-create");
        let file = dir.join(".claude/worktrees/dem-1/x.ts");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, "x\n").unwrap();
        // A new file there, or one written again in a worktree removed since (its folders made
        // again would stand where git keeps the agent's worktree).
        for rel in [
            ".claude/worktrees/dem-1/new.ts",
            ".CLAUDE/Worktrees/dem-1/new.ts",
            ".claude/worktrees/gone/src/x.ts",
            "packages/web/.claude/worktrees/dem-2/y.ts",
        ] {
            let err = create(&dir, rel, &[]).unwrap_err().to_string();
            assert!(err.contains("worktrees des agents"), "{rel}: {err}");
            let err = write(&dir, rel, "mine\n", "lf", false, None, &[])
                .unwrap_err()
                .to_string();
            assert!(err.contains("worktrees des agents"), "{rel}: {err}");
        }
        assert_eq!(names(&dir.join(".claude/worktrees")), vec!["dem-1"]);
        assert_eq!(names(&dir.join(".claude/worktrees/dem-1")), vec!["x.ts"]);
        assert!(!dir.join("packages").exists());
        // A file of it opened from the project (a link followed) is saved where it is.
        let h = hash(b"x\n");
        let rel = ".claude/worktrees/dem-1/x.ts";
        write(&dir, rel, "mine\n", "lf", false, Some(&h), &[]).unwrap();
        write(&dir, rel, "again\n", "lf", false, None, &[]).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "again\n");
    }

    #[test]
    fn makes_nothing_in_the_projects_own_worktrees_folder_nor_moves_it() {
        let dir = test_dir("fsedit-own-worktrees");
        let file = dir.join(".worktrees/dem-1/x.ts");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, "x\n").unwrap();
        std::fs::write(dir.join("a.ts"), "a\n").unwrap();
        // The project's « Dossier des worktrees », from the root.
        let own = vec![".worktrees".to_string()];
        let kept = vec![
            keep(".claude/worktrees", Holds::Worktrees),
            keep(".worktrees", Holds::Worktrees),
        ];
        for rel in [
            ".worktrees/dem-1/new.ts",
            ".WORKTREES/dem-1/new.ts",
            ".worktrees/gone/src/x.ts",
            ".worktrees/new",
        ] {
            let err = create(&dir, rel, &own).unwrap_err().to_string();
            assert!(err.contains("worktrees des agents"), "{rel}: {err}");
            let err = write(&dir, rel, "mine\n", "lf", false, None, &own)
                .unwrap_err()
                .to_string();
            assert!(err.contains("worktrees des agents"), "{rel}: {err}");
            let err = mkdir(&dir, rel, &own).unwrap_err().to_string();
            assert!(err.contains("worktrees des agents"), "{rel}: {err}");
        }
        let (sent, send) = bin();
        assert!(rename(&dir, "a.ts", ".worktrees/a.ts", &kept).is_err());
        for rel in [".worktrees", ".worktrees/dem-1", ".worktrees/dem-1/x.ts"] {
            let err = rename(&dir, rel, "moved", &kept).unwrap_err().to_string();
            assert!(err.contains("worktree"), "{rel}: {err}");
            let err = delete(&dir, rel, &kept, &send).unwrap_err().to_string();
            assert!(err.contains("worktree"), "{rel}: {err}");
        }
        assert!(sent.borrow().is_empty());
        assert_eq!(names(&dir.join(".worktrees")), vec!["dem-1"]);
        assert_eq!(names(&dir.join(".worktrees/dem-1")), vec!["x.ts"]);
        // A folder of that name elsewhere is the project's like any other.
        mkdir(&dir, "src/.worktrees", &own).unwrap();
        create(&dir, "src/.worktrees/b.ts", &own).unwrap();
        // A file there already is saved where it is.
        write(
            &dir,
            ".worktrees/dem-1/x.ts",
            "mine\n",
            "lf",
            false,
            None,
            &own,
        )
        .unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "mine\n");
    }

    fn keep(path: &str, what: Holds) -> Kept {
        Kept {
            path: path.to_string(),
            what,
        }
    }

    #[test]
    fn never_renames_nor_deletes_the_folder_of_a_project_or_one_holding_it() {
        let dir = test_dir("fsedit-kept-project");
        for f in ["packages/web/index.ts", "packages/api/x.ts", "README.md"] {
            let p = dir.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, "x").unwrap();
        }
        // Another project of the repository: renamed or deleted, it would point at nothing.
        let kept = vec![keep("packages/web", Holds::Project)];
        let (sent, send) = bin();
        for (rel, err) in [
            ("packages/web", "packages/web est le dossier d’un projet"),
            ("PACKAGES/Web", "PACKAGES/Web est le dossier d’un projet"),
            ("packages", "packages contient le dossier d’un projet"),
        ] {
            assert_eq!(
                delete(&dir, rel, &kept, &send).unwrap_err().to_string(),
                err
            );
            assert_eq!(
                rename(&dir, rel, "moved", &kept).unwrap_err().to_string(),
                err
            );
        }
        assert!(sent.borrow().is_empty());
        // What it holds and what is beside it are files like any other.
        rename(&dir, "packages/web/index.ts", "packages/web/main.ts", &kept).unwrap();
        delete(&dir, "packages/api", &kept, &send).unwrap();
        assert_eq!(sent.borrow().len(), 1);
    }

    #[cfg(windows)]
    #[test]
    fn the_short_name_of_a_folder_holding_worktrees_is_that_folder() {
        let dir = test_dir("fsedit-worktrees-short");
        let claude = dir.join(".claude");
        std::fs::create_dir_all(claude.join("worktrees").join("dem-1")).unwrap();
        let (Some(short_claude), Some(short_worktrees)) =
            (short_name(&claude), short_name(&claude.join("worktrees")))
        else {
            eprintln!("skipped: no 8.3 names on this volume");
            return;
        };
        let kept = vec![keep(".claude/worktrees", Holds::Worktrees)];
        let (sent, send) = bin();
        for rel in [format!(".claude/{short_worktrees}"), short_claude] {
            let err = delete(&dir, &rel, &kept, &send).unwrap_err().to_string();
            assert!(err.contains("worktrees des agents"), "{rel}: {err}");
            let err = rename(&dir, &rel, "moved", &kept).unwrap_err().to_string();
            assert!(err.contains("worktrees des agents"), "{rel}: {err}");
        }
        assert!(sent.borrow().is_empty());
        assert!(claude.join("worktrees").join("dem-1").is_dir());
    }

    /// The 8.3 name Windows gives `path`, None when it has none other than its own.
    #[cfg(windows)]
    fn short_name(path: &Path) -> Option<String> {
        use std::os::windows::ffi::{OsStrExt, OsStringExt};
        use windows_sys::Win32::Storage::FileSystem::GetShortPathNameW;
        let long: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        let mut buf = vec![0u16; 1024];
        let n = unsafe { GetShortPathNameW(long.as_ptr(), buf.as_mut_ptr(), buf.len() as u32) };
        if n == 0 || n as usize >= buf.len() {
            return None;
        }
        let short = std::path::PathBuf::from(std::ffi::OsString::from_wide(&buf[..n as usize]));
        let name = short.file_name()?.to_string_lossy().into_owned();
        (!name.eq_ignore_ascii_case(&path.file_name()?.to_string_lossy())).then_some(name)
    }

    #[test]
    fn says_in_english_what_the_editor_refuses_and_names_a_missing_file_by_a_code() {
        use crate::i18n::Lang::En;
        let dir = test_dir("fsedit-english");
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        // A file not there: a typed refusal, told to the window as a code it writes itself.
        for e in [
            read(&dir, "gone.ts").unwrap_err(),
            delete(&dir, "gone.ts", &[], |_| Ok(())).unwrap_err(),
            rename(&dir, "gone.ts", "b.ts", &[]).unwrap_err(),
        ] {
            let missing = e.downcast_ref::<NotFound>().expect("a typed refusal");
            assert_eq!(missing.wire(), "NOT_FOUND:gone.ts");
            assert_eq!(missing.text(En), "gone.ts not found");
            assert_eq!(e.to_string(), "gone.ts introuvable");
        }
        assert_eq!(
            Holds::Worktree.refusal(En, "sub", false),
            "sub holds an agent’s worktree"
        );
        assert_eq!(
            Holds::Project.refusal(En, "web", true),
            "web is a project’s folder"
        );
        let gone = trash::Error::CouldNotAccess {
            target: "C:/x".into(),
        };
        assert_eq!(
            trash_message(En, &gone),
            "the file can’t be found or accessed"
        );
        assert_eq!(exists_already(En, "sub"), "sub already exists");
    }

    #[test]
    fn says_in_french_why_the_trash_refused() {
        let aborted = trash::Error::Unknown {
            description: "Some operations were aborted".into(),
        };
        assert_eq!(
            trash_message(crate::i18n::Lang::Fr, &aborted),
            "un fichier est peut-être ouvert ailleurs ou protégé"
        );
        let os = trash::Error::Os {
            code: 5,
            description: "Access is denied.".into(),
        };
        assert_eq!(
            trash_message(crate::i18n::Lang::Fr, &os),
            "un fichier est peut-être ouvert ailleurs ou protégé"
        );
        let gone = trash::Error::CouldNotAccess {
            target: "C:/x".into(),
        };
        assert_eq!(
            trash_message(crate::i18n::Lang::Fr, &gone),
            "le fichier est introuvable ou inaccessible"
        );
    }

    #[test]
    fn a_folder_that_would_hold_worktrees_but_holds_none_is_like_any_other() {
        let dir = test_dir("fsedit-worktrees-none");
        std::fs::create_dir_all(dir.join(".claude")).unwrap();
        std::fs::write(dir.join(".claude/settings.json"), "x").unwrap();
        std::fs::create_dir_all(dir.join("docs")).unwrap();
        // The project's folder and the root, where no agent has a worktree yet.
        let kept = vec![
            keep(".claude/worktrees", Holds::Worktrees),
            keep("web/.claude/worktrees", Holds::Worktrees),
        ];
        let (sent, send) = bin();
        // Named as one of them, or as a folder above one: still none there.
        rename(&dir, "docs", "web", &kept).unwrap();
        rename(&dir, "web", "docs", &kept).unwrap();
        delete(&dir, ".claude", &kept, &send).unwrap();
        assert_eq!(*sent.borrow(), vec![dir.join(".claude")]);
    }

    #[test]
    fn a_link_into_the_agents_worktrees_does_not_lead_into_them() {
        let dir = test_dir("fsedit-worktrees-link");
        // Joined part by part: `mklink /J` takes no `/`.
        let wt = dir.join(".claude").join("worktrees").join("dem-1");
        std::fs::create_dir_all(&wt).unwrap();
        std::fs::write(wt.join("x.ts"), "x").unwrap();
        if !crate::paths::make_dir_link(&wt, &dir.join("wt")) {
            eprintln!("skipped: cannot create a directory link here");
            return;
        }
        let kept = vec![keep(".claude/worktrees", Holds::Worktrees)];
        let (sent, send) = bin();
        let err = delete(&dir, "wt/x.ts", &kept, &send)
            .unwrap_err()
            .to_string();
        assert!(err.contains("worktrees des agents"), "{err}");
        let err = rename(&dir, "wt/x.ts", "x.ts", &kept)
            .unwrap_err()
            .to_string();
        assert!(err.contains("worktrees des agents"), "{err}");
        std::fs::write(dir.join("a.ts"), "a").unwrap();
        let err = rename(&dir, "a.ts", "wt/a.ts", &kept)
            .unwrap_err()
            .to_string();
        assert!(err.contains("worktrees des agents"), "{err}");
        let err = rename(&dir, "a.ts", "wt/new/a.ts", &kept)
            .unwrap_err()
            .to_string();
        assert!(err.contains("worktrees des agents"), "{err}");
        assert!(mkdir(&dir, "wt/new", &[]).is_err());
        assert!(wt.join("x.ts").is_file());
        assert!(!wt.join("new").exists());
        // The link itself goes, not what it leads to.
        delete(&dir, "wt", &kept, &send).unwrap();
        assert_eq!(*sent.borrow(), vec![dir.join("wt")]);
    }

    #[test]
    fn makes_an_empty_folder_with_its_parents_but_never_over_what_is_there() {
        let dir = test_dir("fsedit-mkdir");
        mkdir(&dir, "a", &[]).unwrap();
        assert!(dir.join("a").is_dir());
        assert_eq!(names(&dir.join("a")), Vec::<String>::new());
        mkdir(&dir, "b/c/d", &[]).unwrap();
        assert!(dir.join("b/c/d").is_dir());
        std::fs::write(dir.join("f.ts"), "keep\n").unwrap();
        let refused = |rel: &str| mkdir(&dir, rel, &[]).unwrap_err().to_string();
        assert_eq!(refused("a"), "a existe déjà");
        assert_eq!(refused("f.ts"), "f.ts existe déjà");
        #[cfg(any(windows, target_os = "macos"))]
        assert_eq!(refused("A"), "A existe déjà");
        assert!(mkdir(&dir, "f.ts/x", &[]).is_err());
        assert_eq!(std::fs::read_to_string(dir.join("f.ts")).unwrap(), "keep\n");
        for rel in ["", ".", "sub/.", "../escape"] {
            assert!(mkdir(&dir, rel, &[]).is_err(), "{rel:?}");
        }
        assert!(!dir.parent().unwrap().join("escape").exists());
        #[cfg(windows)]
        for rel in ["x.", "CON", "y/nul", "q?"] {
            assert!(refused(rel).contains("nom invalide"), "{rel}");
        }
        assert_eq!(names(&dir), vec!["a", "b", "f.ts"]);
    }

    #[cfg(windows)]
    #[test]
    fn renames_to_no_name_windows_would_change_or_keeps_for_a_device() {
        let dir = test_dir("fsedit-rename-win");
        std::fs::write(dir.join("a.ts"), "a\n").unwrap();
        for to in ["b.", "CON", "x/nul.txt", "c?.ts"] {
            let err = rename(&dir, "a.ts", to, &[]).unwrap_err().to_string();
            assert!(err.contains("nom invalide"), "{to:?}: {err}");
        }
        assert_eq!(names(&dir), vec!["a.ts"]);
    }

    #[cfg(unix)]
    #[test]
    fn keeps_the_permissions_of_the_file() {
        use std::os::unix::fs::PermissionsExt;
        let dir = test_dir("fsedit-perms");
        let p = dir.join("run.sh");
        std::fs::write(&p, "echo a\n").unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        write(&dir, "run.sh", "echo b\n", "lf", false, None, &[]).unwrap();
        assert_eq!(
            std::fs::metadata(&p).unwrap().permissions().mode() & 0o777,
            0o755
        );
    }

    #[test]
    fn refuses_rel_ending_with_dot() {
        let base = test_dir("fsedit-dot");
        let dir = base.join("root");
        std::fs::create_dir_all(&dir).unwrap();
        let before: std::collections::HashSet<_> = std::fs::read_dir(&base)
            .unwrap()
            .flatten()
            .map(|e| e.file_name())
            .collect();

        for rel in [".", "./", ".//", "././", "sub/."] {
            let err = write(&dir, rel, "x", "lf", false, None, &[]).unwrap_err();
            assert!(err.to_string().contains("chemin invalide"), "{rel}: {err}");
            let err = read(&dir, rel).unwrap_err();
            assert!(err.to_string().contains("chemin invalide"), "{rel}: {err}");
        }

        // Verify nothing was created in base - same set of entries
        let after: std::collections::HashSet<_> = std::fs::read_dir(&base)
            .unwrap()
            .flatten()
            .map(|e| e.file_name())
            .collect();
        assert_eq!(
            before, after,
            "nothing should be created in base, before {:?}, after {:?}",
            before, after
        );
    }

    #[test]
    fn refuses_read_only_file() {
        let dir = test_dir("fsedit-readonly");
        let p = dir.join("readonly.txt");
        std::fs::write(&p, "original\n").unwrap();
        let original_perms = std::fs::metadata(&p).unwrap().permissions();
        let mut perms = original_perms.clone();
        perms.set_readonly(true);
        std::fs::set_permissions(&p, perms).unwrap();
        let err = write(&dir, "readonly.txt", "new\n", "lf", false, None, &[]).unwrap_err();
        assert_eq!(err.to_string(), "readonly.txt est en lecture seule");
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "original\n");
        // Restore original permissions for test dir cleanup
        std::fs::set_permissions(&p, original_perms).unwrap();
    }

    #[test]
    fn saving_through_a_link_writes_its_target_and_keeps_the_link() {
        let dir = test_dir("fsedit-link");
        std::fs::write(dir.join("real.md"), "old\n").unwrap();
        if !crate::paths::make_file_link(&dir.join("real.md"), &dir.join("link.md")) {
            eprintln!("skipped: cannot create file links here");
            return;
        }
        write(&dir, "link.md", "new\n", "lf", false, None, &[]).unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.join("real.md")).unwrap(),
            "new\n"
        );
        assert!(std::fs::symlink_metadata(dir.join("link.md"))
            .unwrap()
            .file_type()
            .is_symlink());
    }

    #[test]
    fn saving_through_a_chain_of_links_writes_the_last_target() {
        let dir = test_dir("fsedit-link-chain");
        std::fs::write(dir.join("c.md"), "old\n").unwrap();
        let made = crate::paths::make_file_link(&dir.join("c.md"), &dir.join("b.md"))
            && crate::paths::make_file_link(&dir.join("b.md"), &dir.join("a.md"));
        if !made {
            eprintln!("skipped: cannot create file links here");
            return;
        }
        write(&dir, "a.md", "new\n", "lf", false, None, &[]).unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("c.md")).unwrap(), "new\n");
        for l in ["a.md", "b.md"] {
            assert!(
                std::fs::symlink_metadata(dir.join(l))
                    .unwrap()
                    .file_type()
                    .is_symlink(),
                "{l}"
            );
        }
    }

    #[test]
    fn a_planted_link_at_the_temporary_name_is_neither_followed_nor_removed() {
        let base = test_dir("fsedit-planted");
        let root = base.join("root");
        let outside = base.join("outside");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        let target = root.join("a.txt");

        // A plain file already at the temporary name is neither overwritten nor removed. This
        // part runs on every system and tells `create_new` from `File::create`.
        let tmp = root.join(".a.txt.file.escouade-tmp");
        std::fs::write(&tmp, "foreign").unwrap();
        assert!(write_via(&target, &tmp, b"x").is_err());
        assert_eq!(std::fs::read_to_string(&tmp).unwrap(), "foreign");
        assert!(!target.exists());

        // A link to a file outside the folder is not written through. (A link to a folder cannot
        // be opened for writing whatever the flags, so it would not tell them apart.)
        let secret = outside.join("secret.txt");
        std::fs::write(&secret, "secret").unwrap();
        let tmp = root.join(".a.txt.filelink.escouade-tmp");
        if crate::paths::make_file_link(&secret, &tmp) {
            assert!(write_via(&target, &tmp, b"x").is_err());
            assert_eq!(std::fs::read_to_string(&secret).unwrap(), "secret");
            assert!(std::fs::symlink_metadata(&tmp).is_ok());
            assert!(!target.exists());
        } else {
            eprintln!("skipped: cannot create file links here");
        }

        // A link to a folder outside: nothing is created in it, the link stays.
        let tmp = root.join(".a.txt.dirlink.escouade-tmp");
        if crate::paths::make_dir_link(&outside, &tmp) {
            assert!(write_via(&target, &tmp, b"x").is_err());
            assert_eq!(std::fs::read_dir(&outside).unwrap().count(), 1);
            assert!(std::fs::symlink_metadata(&tmp).is_ok());
            assert!(!target.exists());
        } else {
            eprintln!("skipped: cannot create a directory link here");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_file_that_cannot_be_read_is_not_overwritten_by_a_guarded_save() {
        use std::os::unix::fs::PermissionsExt;
        if unsafe { libc::geteuid() } == 0 {
            eprintln!("skipped: root reads any file");
            return;
        }
        let dir = test_dir("fsedit-unreadable");
        let p = dir.join("secret.txt");
        std::fs::write(&p, "secret\n").unwrap();
        let h = hash(b"secret\n");
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o200)).unwrap();
        let err = write(&dir, "secret.txt", "mine\n", "lf", false, Some(&h), &[]);
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o644)).unwrap();
        let err = err.unwrap_err().to_string();
        assert!(
            !err.starts_with(CHANGED) && err != DELETED && !err.contains("lecture seule"),
            "{err}"
        );
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "secret\n");
    }

    fn git(dir: &Path, args: &[&str]) {
        let ok = std::process::Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .status()
            .unwrap()
            .success();
        assert!(ok, "git {args:?}");
    }

    fn repo(name: &str) -> std::path::PathBuf {
        let r = test_dir(name);
        git(&r, &["init", "-q", "-b", "main"]);
        git(&r, &["config", "user.email", "t@t"]);
        git(&r, &["config", "user.name", "t"]);
        git(&r, &["config", "core.autocrlf", "false"]);
        std::fs::create_dir_all(r.join("src")).unwrap();
        std::fs::write(r.join("src/app.ts"), "const a = 1;\n").unwrap();
        std::fs::write(r.join(".gitignore"), "dist/\n").unwrap();
        git(&r, &["add", "-A"]);
        git(&r, &["commit", "-qm", "init"]);
        r
    }

    #[tokio::test]
    async fn changing_only_the_case_of_what_git_tracks_is_refused_and_moves_nothing() {
        let r = repo("fsedit-rename-case-tracked");
        std::fs::write(r.join("notes.md"), "n\n").unwrap();
        std::fs::create_dir_all(r.join("docs")).unwrap();
        std::fs::write(r.join("docs/a.md"), "a\n").unwrap();
        let root = r.to_string_lossy().into_owned();
        let rename = |from: &str, to: &str| {
            rename_entry(root.clone(), from.to_string(), to.to_string(), Vec::new())
        };
        // A file git tracks, and a folder holding one: git would go on listing the old names.
        for (from, to) in [("src/app.ts", "src/App.ts"), ("src", "Src")] {
            let err = rename(from, to).await.unwrap_err().to_string();
            assert_eq!(
                err,
                format!(
                    "git suit « {from} » sous ce nom : pour n’en changer que la casse, passe par \
                     git mv dans un terminal."
                )
            );
        }
        assert_eq!(names(&r.join("src")), vec!["app.ts"]);
        assert!(names(&r).contains(&"src".to_string()));
        // What git does not track changes case like any rename.
        rename("notes.md", "Notes.md").await.unwrap();
        rename("docs", "Docs").await.unwrap();
        let top = names(&r);
        assert!(top.contains(&"Notes.md".to_string()), "{top:?}");
        assert!(top.contains(&"Docs".to_string()), "{top:?}");
        // A tracked file given another name is a rename git sees as such.
        rename("src/app.ts", "src/main.ts").await.unwrap();
        assert_eq!(names(&r.join("src")), vec!["main.ts"]);
        // Outside a repository nothing is tracked.
        let plain = test_dir("fsedit-rename-case-plain");
        std::fs::write(plain.join("a.ts"), "a\n").unwrap();
        let root = plain.to_string_lossy().into_owned();
        rename_entry(root, "a.ts".into(), "A.ts".into(), Vec::new())
            .await
            .unwrap();
        assert_eq!(names(&plain), vec!["A.ts"]);
    }

    #[tokio::test]
    async fn lists_the_files_git_knows_without_the_ignored_ones() {
        let r = repo("fsedit-tree");
        std::fs::create_dir_all(r.join("dist")).unwrap();
        std::fs::write(r.join("dist/out.js"), "x").unwrap();
        std::fs::write(r.join("notes.md"), "n").unwrap();
        let t = tree(&r.to_string_lossy(), &[], "").await;
        assert_eq!(t.files, vec![".gitignore", "notes.md", "src/app.ts"]);
        assert!(!t.truncated);
        assert_eq!(t.root, r.to_string_lossy());
    }

    #[tokio::test]
    async fn lists_a_plain_folder_by_walking_it() {
        let d = test_dir("fsedit-tree-plain");
        std::fs::create_dir_all(d.join("node_modules/x")).unwrap();
        std::fs::write(d.join("node_modules/x/i.js"), "").unwrap();
        std::fs::write(d.join("a.txt"), "").unwrap();
        assert_eq!(
            tree(&d.to_string_lossy(), &[], "").await.files,
            vec!["a.txt"]
        );
    }

    /// ESC-653: a blob of the history is read up to the editor's cap: past it there is no base,
    /// as a file past it is not opened.
    #[tokio::test]
    async fn a_base_past_the_editors_cap_is_none() {
        let r = repo("fsedit-base-cap");
        let root = r.to_string_lossy().to_string();
        let mut big = "x\n".repeat(MAX_EDIT_BYTES as usize / 2);
        big.push('x');
        std::fs::write(r.join("big.txt"), &big).unwrap();
        git(&r, &["add", "big.txt"]);
        git(&r, &["commit", "-qm", "big"]);
        let b = base(&root, None, "big.txt").await.unwrap().unwrap();
        assert_eq!(b.text, None);
        std::fs::write(r.join("big.txt"), &big[1..]).unwrap();
        git(&r, &["commit", "-qam", "at the cap"]);
        let b = base(&root, None, "big.txt").await.unwrap().unwrap();
        assert_eq!(b.text.map(|t| t.len()), Some(MAX_EDIT_BYTES as usize));
    }

    #[tokio::test]
    async fn compares_with_head_or_with_where_a_branch_left_its_base() {
        let r = repo("fsedit-base");
        let root = r.to_string_lossy().to_string();
        std::fs::write(r.join("src/app.ts"), "const a = 2;\n").unwrap();
        let b = base(&root, None, "src/app.ts").await.unwrap().unwrap();
        assert_eq!(
            (b.reference.as_str(), b.text.as_deref()),
            ("HEAD", Some("const a = 1;\n"))
        );
        let new = base(&root, None, "src/new.ts").await.unwrap().unwrap();
        assert_eq!(new.text, None);
        // A branch with commits of its own: compared with where it left main.
        git(&r, &["checkout", "-qb", "feature"]);
        git(&r, &["commit", "-qam", "two"]);
        let b = base(&root, Some("main"), "src/app.ts")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            (b.reference.as_str(), b.text.as_deref()),
            ("main", Some("const a = 1;\n"))
        );
        assert!(base(&root, None, "../x").await.is_err());
        let plain = test_dir("fsedit-base-plain");
        assert_eq!(
            base(&plain.to_string_lossy(), None, "a.txt").await.unwrap(),
            None
        );
    }

    #[tokio::test]
    async fn base_refuses_a_path_that_does_not_name_a_file() {
        let r = repo("fsedit-base-invalid");
        let root = r.to_string_lossy().to_string();
        for rel in [".", "./", "src/.", ""] {
            let err = base(&root, None, rel).await.unwrap_err().to_string();
            assert!(err.contains("chemin invalide"), "{rel:?}: {err}");
        }
    }

    #[tokio::test]
    async fn the_base_of_a_folder_is_not_a_listing_taken_for_text() {
        let r = repo("fsedit-base-folder");
        let b = base(&r.to_string_lossy(), None, "src")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(b.text, None);
    }

    #[tokio::test]
    async fn a_tree_too_big_is_cut_and_says_so() {
        let r = repo("fsedit-tree-cut");
        for n in 0..3 {
            std::fs::write(r.join(format!("f{n}.txt")), "").unwrap();
        }
        let root = r.to_string_lossy();
        // .gitignore, f0..f2 and src/app.ts: five files.
        let t = tree_up_to(&root, 4, &[], "").await;
        assert_eq!((t.files.len(), t.truncated), (4, true));
        let t = tree_up_to(&root, 5, &[], "").await;
        assert_eq!((t.files.len(), t.truncated), (5, false));

        let d = test_dir("fsedit-tree-cut-plain");
        for n in 0..3 {
            std::fs::write(d.join(format!("p{n}.txt")), "").unwrap();
        }
        let t = tree_up_to(&d.to_string_lossy(), 2, &[], "").await;
        assert_eq!((t.files.len(), t.truncated), (2, true));
        let t = tree_up_to(&d.to_string_lossy(), 3, &[], "").await;
        assert_eq!((t.files.len(), t.truncated), (3, false));
    }

    #[tokio::test]
    async fn the_tree_leaves_out_the_files_deleted_on_disk() {
        let r = repo("fsedit-tree-deleted");
        std::fs::write(r.join("gone.md"), "g").unwrap();
        git(&r, &["add", "gone.md"]);
        git(&r, &["commit", "-qm", "gone"]);
        // Deleted in the working tree, or removed from the index too: not on disk either way.
        std::fs::remove_file(r.join("src/app.ts")).unwrap();
        git(&r, &["rm", "-q", "gone.md"]);
        // Still there: a file added to the index, and one git does not know.
        std::fs::write(r.join("staged.md"), "s").unwrap();
        git(&r, &["add", "staged.md"]);
        std::fs::write(r.join("untracked.md"), "u").unwrap();
        let t = tree(&r.to_string_lossy(), &[], "").await;
        assert_eq!(t.files, vec![".gitignore", "staged.md", "untracked.md"]);
    }

    #[tokio::test]
    async fn the_tree_walks_the_folder_when_git_cannot_list_it() {
        let r = repo("fsedit-tree-broken");
        std::fs::write(r.join("notes.md"), "n").unwrap();
        // A repository whose index is unreadable: git answers for the folder, not for the files.
        std::fs::write(r.join(".git/index"), "not an index").unwrap();
        let t = tree(&r.to_string_lossy(), &[], "").await;
        assert_eq!(t.files, vec![".gitignore", "notes.md", "src/app.ts"]);
    }

    fn patterns(p: &[&str]) -> Vec<String> {
        p.iter().map(|s| s.to_string()).collect()
    }

    /// A repository ignoring `.env`, `.env.local`, `dist/` and `node_modules/`, with those files
    /// (and a `.env.example` it does not ignore) on disk.
    fn repo_with_env(name: &str) -> std::path::PathBuf {
        let r = repo(name);
        std::fs::write(
            r.join(".gitignore"),
            "dist/\nnode_modules/\n.env\n.env.local\n",
        )
        .unwrap();
        for f in [".env", ".env.local", ".env.example", "node_modules/x.js"] {
            let p = r.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, "x").unwrap();
        }
        r
    }

    #[tokio::test]
    async fn the_tree_shows_the_ignored_files_the_copy_patterns_name_and_no_other() {
        let r = repo_with_env("fsedit-tree-copied");
        let t = tree(&r.to_string_lossy(), &patterns(&[".env*"]), "").await;
        assert_eq!(t.ignored, vec![".env", ".env.local"]);
        // In the list too, in its order; node_modules stays out, and `.env.example`, which git does
        // not ignore, is a file like any other.
        assert_eq!(
            t.files,
            vec![
                ".env",
                ".env.example",
                ".env.local",
                ".gitignore",
                "src/app.ts"
            ]
        );
        assert!(!t.truncated);
    }

    #[tokio::test]
    async fn the_tree_marks_nothing_without_patterns_or_in_a_plain_folder() {
        let r = repo_with_env("fsedit-tree-copied-none");
        let t = tree(&r.to_string_lossy(), &[], "").await;
        assert!(t.ignored.is_empty());
        assert!(!t.files.contains(&".env".to_string()));
        let t = tree(&r.to_string_lossy(), &patterns(&["", "  "]), "").await;
        assert!(t.ignored.is_empty());

        // Not a repository: nothing is ignored, the walk lists `.env` like any file.
        let d = test_dir("fsedit-tree-copied-plain");
        std::fs::write(d.join(".env"), "x").unwrap();
        let t = tree(&d.to_string_lossy(), &patterns(&[".env*"]), "").await;
        assert_eq!(t.files, vec![".env"]);
        assert!(t.ignored.is_empty());
    }

    #[tokio::test]
    async fn a_pattern_with_double_stars_reaches_the_copied_files_of_the_folders() {
        let r = repo_with_env("fsedit-tree-copied-deep");
        // A folder git tracks something in: one holding nothing but ignored files is listed whole by
        // git, as the copy sees it.
        std::fs::create_dir_all(r.join("api")).unwrap();
        std::fs::write(r.join("api/index.ts"), "x").unwrap();
        git(&r, &["add", "api/index.ts"]);
        std::fs::write(r.join("api/.env"), "x").unwrap();
        // The gitignore's `.env` ignores it at any depth; the pattern `.env*` names the root only.
        let root = r.to_string_lossy();
        let t = tree(&root, &patterns(&[".env*"]), "").await;
        assert_eq!(t.ignored, vec![".env", ".env.local"]);
        assert!(!t.files.contains(&"api/.env".to_string()));
        let t = tree(&root, &patterns(&["**/.env*"]), "").await;
        assert_eq!(t.ignored, vec![".env", ".env.local", "api/.env"]);
        assert!(t.files.contains(&"api/.env".to_string()));
    }

    #[tokio::test]
    async fn a_project_below_the_root_of_its_repository_gets_its_own_copied_files_too() {
        let r = repo_with_env("fsedit-tree-copied-below");
        std::fs::create_dir_all(r.join("packages/web")).unwrap();
        std::fs::write(r.join("packages/web/index.ts"), "x").unwrap();
        git(&r, &["add", "packages/web/index.ts"]);
        std::fs::write(r.join("packages/web/.env"), "x").unwrap();
        std::fs::write(r.join("packages/web/.env.local"), "x").unwrap();
        let root = r.to_string_lossy();
        // The copy takes what matches from the project's folder: its `.env` is shown where it is, the
        // checkout's own `.env` too (the commit guard accepts both).
        let t = tree(&root, &patterns(&[".env*"]), "packages/web/").await;
        assert_eq!(
            t.ignored,
            vec![
                ".env",
                ".env.local",
                "packages/web/.env",
                "packages/web/.env.local"
            ]
        );
        assert!(t.files.contains(&"packages/web/.env".to_string()));
        // A project at the root of its repository has nothing below it.
        let t = tree(&root, &patterns(&[".env*"]), "").await;
        assert_eq!(t.ignored, vec![".env", ".env.local"]);
        // Patterns naming folders still match from the project's folder.
        let t = tree(&root, &patterns(&["**/.env"]), "packages/web/").await;
        assert_eq!(t.ignored, vec![".env", "packages/web/.env"]);
    }

    #[tokio::test]
    async fn a_file_git_tracks_is_not_marked_ignored_even_when_a_pattern_names_it() {
        let r = repo_with_env("fsedit-tree-copied-tracked");
        git(&r, &["add", "-f", ".env"]);
        let t = tree(&r.to_string_lossy(), &patterns(&[".env*"]), "").await;
        assert_eq!(t.ignored, vec![".env.local"]);
        assert!(t.files.contains(&".env".to_string()));
    }

    #[tokio::test]
    async fn the_ignored_files_shown_are_cut_too_and_the_tree_says_so() {
        let r = repo("fsedit-tree-copied-cut");
        std::fs::write(r.join(".gitignore"), "*.log\n").unwrap();
        for n in 0..4 {
            std::fs::write(r.join(format!("{n}.log")), "").unwrap();
        }
        // .gitignore and src/app.ts are listed whole; four ignored files, three allowed.
        let t = tree_up_to(&r.to_string_lossy(), 3, &patterns(&["*.log"]), "").await;
        assert_eq!(t.ignored.len(), 3);
        assert!(t.truncated);
        assert!(t.ignored.iter().all(|f| t.files.contains(f)));
        let t = tree_up_to(&r.to_string_lossy(), 4, &patterns(&["*.log"]), "").await;
        assert_eq!((t.ignored.len(), t.truncated), (4, false));
    }
}
