//! The turn to review of each agent (LR-1, ESC-53, `docs/LIVE-REVIEW.md` § 2.2, 3.2, 3.4, 5): for each file an agent
//! writes during its turn, the content it had **at the start of the turn** (kept when the write is seen before it is
//! made: a permission asked, the call of a writing tool told before its result; else made again by undoing the patch
//! the tool reports), in `~/.escouade/review/<agent>/`, never in the worktree; the blocks of the diff start → now and
//! their state (to review, kept, refused); the content's hash; what was written by the agent's own calls, so that a
//! change made by another (another agent, the user, a formatter) is said « modifié hors de son tour ».
//!
//! A refused block is undone on the disk at once, if the file is still the one the client saw (its hash); a refused
//! file goes back to its start (a new file is deleted, its content kept for « Annuler » during the session);
//! « Annuler » puts back what a refusal undid, for 10 s. A file too large, generated or binary is marked and is refused
//! whole only. The review of a turn is erased once all of it is reviewed (at the end of the turn), and a file fully
//! reviewed is forgotten when a new turn begins.

use crate::fsedit;
use anyhow::{anyhow, bail, Result};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

/// Past that size (either version), a file is « too large » to follow: marked, refused whole only (§ 5).
pub const MAX_BYTES: usize = 1024 * 1024;
/// Past that many lines (either version), the same.
pub const MAX_LINES: usize = 20_000;
/// How long « Annuler » can put back what a refusal undid.
pub const UNDO_MS: i64 = 10_000;
/// The edits a diff looks for at most (Myers' `D`) before it takes the rest as one change.
const MAX_EDITS: usize = 2_000;
/// A file kept before a write, at most (a bigger one is made again from the tool's patch).
const MAX_SNAPSHOT: u64 = 64 * 1024 * 1024;

// ---------------------------------------------------------------------------------------------------------------------
// Lines, the diff and the blocks.

/// The lines of `text`, each with its end (`\n` or `\r\n`; the last one may have none).
pub fn lines(text: &str) -> Vec<&str> {
    text.split_inclusive('\n').collect()
}

/// A line without its end.
fn body(line: &str) -> &str {
    line.strip_suffix('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .unwrap_or(line)
}

/// A change of a diff: the lines `old..old + old_len` of the old text become `new..new + new_len` of the new one
/// (from 0).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Change {
    pub old: usize,
    pub old_len: usize,
    pub new: usize,
    pub new_len: usize,
}

/// The changes from `a` to `b`, line by line (a line's end counts): every run of changed lines is one change, two
/// changes are apart by one unchanged line at least. Myers' diff, bounded (`MAX_EDITS`): past it, what is between the
/// common start and end is one change.
pub fn diff(a: &[&str], b: &[&str]) -> Vec<Change> {
    let head = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let tail = a[head..]
        .iter()
        .rev()
        .zip(b[head..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let (ma, mb) = (&a[head..a.len() - tail], &b[head..b.len() - tail]);
    if ma.is_empty() && mb.is_empty() {
        return Vec::new();
    }
    let mut ids: HashMap<&str, u32> = HashMap::new();
    let mut ia: Vec<u32> = Vec::with_capacity(ma.len());
    let mut ib: Vec<u32> = Vec::with_capacity(mb.len());
    for (side, out) in [(ma, &mut ia), (mb, &mut ib)] {
        for l in side {
            let n = ids.len() as u32;
            out.push(*ids.entry(l).or_insert(n));
        }
    }
    let matches = myers(&ia, &ib, MAX_EDITS).unwrap_or_default();
    let mut out = Vec::new();
    let (mut pi, mut pj) = (0, 0);
    for (i, j) in matches.into_iter().chain([(ia.len(), ib.len())]) {
        if i > pi || j > pj {
            out.push(Change {
                old: head + pi,
                old_len: i - pi,
                new: head + pj,
                new_len: j - pj,
            });
        }
        (pi, pj) = (i + 1, j + 1);
    }
    out
}

/// The pairs of lines `a[i] == b[j]` a shortest edit script keeps, in order; None past `max` edits.
fn myers(a: &[u32], b: &[u32], max: usize) -> Option<Vec<(usize, usize)>> {
    let (n, m) = (a.len() as isize, b.len() as isize);
    let limit = (n + m) as usize;
    let off = limit as isize + 1;
    let mut v = vec![0isize; 2 * limit + 3];
    // The furthest x of each diagonal k (from -d to d) after step d.
    let mut trace: Vec<Vec<isize>> = Vec::new();
    for d in 0..=limit.min(max) as isize {
        let mut k = -d;
        let mut reached = false;
        while k <= d {
            let down = k == -d || (k != d && v[(off + k - 1) as usize] < v[(off + k + 1) as usize]);
            let mut x = if down {
                v[(off + k + 1) as usize]
            } else {
                v[(off + k - 1) as usize] + 1
            };
            let mut y = x - k;
            while x < n && y < m && a[x as usize] == b[y as usize] {
                x += 1;
                y += 1;
            }
            v[(off + k) as usize] = x;
            if x >= n && y >= m {
                reached = true;
            }
            k += 2;
        }
        trace.push(((-d)..=d).map(|k| v[(off + k) as usize]).collect());
        if reached {
            return Some(backtrack(a, b, &trace));
        }
    }
    None
}

fn backtrack(a: &[u32], b: &[u32], trace: &[Vec<isize>]) -> Vec<(usize, usize)> {
    let (mut x, mut y) = (a.len() as isize, b.len() as isize);
    let mut pairs = Vec::new();
    let at = |row: &Vec<isize>, d: isize, k: isize| row[(k + d) as usize];
    for d in (1..trace.len() as isize).rev() {
        let k = x - y;
        let prev = &trace[(d - 1) as usize];
        let down = k == -d || (k != d && at(prev, d - 1, k - 1) < at(prev, d - 1, k + 1));
        let pk = if down { k + 1 } else { k - 1 };
        let px = at(prev, d - 1, pk);
        let py = px - pk;
        let (sx, sy) = if down { (px, py + 1) } else { (px + 1, py) };
        while x > sx && y > sy {
            x -= 1;
            y -= 1;
            pairs.push((x as usize, y as usize));
        }
        (x, y) = (px, py);
    }
    while x > 0 && y > 0 {
        x -= 1;
        y -= 1;
        pairs.push((x as usize, y as usize));
    }
    pairs.reverse();
    pairs
}

/// The text `before` the patch `hunks` (Claude Code's `structuredPatch`: `oldStart`, `newStart`, `lines` signed with
/// ` `, `-`, `+` and `\` for « No newline at end of file ») made `after`: each hunk's new side found in `after`
/// (nearest its `newStart`, in order) and put back as its old side. None when a hunk's new side is not there.
pub fn unapply(after: &str, hunks: &[Value]) -> Option<String> {
    let cur = lines(after);
    let crlf = after.matches("\r\n").count() * 2 > after.matches('\n').count();
    let eol = if crlf { "\r\n" } else { "\n" };
    let mut out = String::with_capacity(after.len());
    let mut cursor = 0usize;
    for h in hunks {
        let signed: Vec<&str> = h["lines"]
            .as_array()?
            .iter()
            .map(|l| l.as_str().unwrap_or_default())
            .collect();
        // Each side's lines, with whether each ends (a `\` line after it says it does not).
        let mut old: Vec<(&str, bool)> = Vec::new();
        let mut new: Vec<(&str, bool)> = Vec::new();
        let mut last = ' ';
        for l in &signed {
            let (sign, text) = l.split_at(l.chars().next().map_or(0, char::len_utf8));
            match sign {
                " " => {
                    old.push((text, true));
                    new.push((text, true));
                }
                "-" => old.push((text, true)),
                "+" => new.push((text, true)),
                "\\" => {
                    if matches!(last, ' ' | '-') {
                        if let Some(o) = old.last_mut() {
                            o.1 = false;
                        }
                    }
                    if matches!(last, ' ' | '+') {
                        if let Some(n) = new.last_mut() {
                            n.1 = false;
                        }
                    }
                    continue;
                }
                // An empty line of a patch whose context lost its space.
                "" => {
                    old.push(("", true));
                    new.push(("", true));
                }
                _ => return None,
            }
            last = sign.chars().next().unwrap_or(' ');
        }
        let new_start = h["newStart"].as_u64().unwrap_or(0) as usize;
        let at = if new.is_empty() {
            // Nothing of it is left in `after`: where it was (after the line `newStart`).
            let at = new_start.min(cur.len());
            (at >= cursor).then_some(at)?
        } else {
            let expected = new_start.saturating_sub(1);
            let fits = |p: usize| {
                p + new.len() <= cur.len()
                    && new
                        .iter()
                        .enumerate()
                        .all(|(i, (t, _))| body(cur[p + i]) == *t)
            };
            (cursor..=cur.len().saturating_sub(new.len()))
                .filter(|p| fits(*p))
                .min_by_key(|p| p.abs_diff(expected))?
        };
        for l in &cur[cursor..at] {
            out.push_str(l);
        }
        let ends_of = |i: usize| -> &str {
            // The end of the line it replaces, else the file's.
            cur.get(at + i)
                .map(|l| &l[body(l).len()..])
                .filter(|e| !e.is_empty())
                .unwrap_or(eol)
        };
        for (i, (text, ends)) in old.iter().enumerate() {
            out.push_str(text);
            if *ends {
                out.push_str(ends_of(i));
            }
        }
        cursor = at + new.len();
    }
    for l in &cur[cursor.min(cur.len())..] {
        out.push_str(l);
    }
    Some(out)
}

/// A block of a file's diff, as the review shows it.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BlockView {
    /// What the commands name it by: the hash of what it changes (`~n` for its n-th twin in the file).
    pub id: String,
    /// "toReview", "kept" or "refused".
    pub state: &'static str,
    /// Its first line in the start of the turn (from 1; with `oldLines` 0, the line it comes before).
    pub old_start: usize,
    pub old_lines: usize,
    /// Its first line in the file now (from 1; with `newLines` 0, the line it comes before).
    pub new_start: usize,
    pub new_lines: usize,
    /// Its lines, signed `-` (gone) and `+` (written), without their ends.
    pub lines: Vec<String>,
}

/// The blocks of `start → now`, with their ids, in order.
pub(crate) fn blocks(start: &[&str], now: &[&str]) -> Vec<(Change, String, Vec<String>)> {
    let mut seen: HashMap<String, usize> = HashMap::new();
    diff(start, now)
        .into_iter()
        .map(|c| {
            let gone = &start[c.old..c.old + c.old_len];
            let written = &now[c.new..c.new + c.new_len];
            let mut key = Vec::new();
            for l in gone {
                key.extend_from_slice(l.as_bytes());
            }
            key.push(0);
            for l in written {
                key.extend_from_slice(l.as_bytes());
            }
            let mut id = fsedit::hash(&key);
            let n = seen.entry(id.clone()).or_default();
            if *n > 0 {
                id = format!("{id}~{n}");
            }
            *n += 1;
            let shown = gone
                .iter()
                .map(|l| format!("-{}", body(l)))
                .chain(written.iter().map(|l| format!("+{}", body(l))))
                .collect();
            (c, id, shown)
        })
        .collect()
}

// ---------------------------------------------------------------------------------------------------------------------
// What a file is: too large, generated, binary.

/// Why a file is refused whole only (§ 5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Mark {
    /// Past 1 Mo or 20 000 lines.
    TooLarge,
    /// A lock file, a file `.gitattributes` says generated or without diff, a known output folder.
    Generated,
    /// Not text.
    Binary,
    /// The agent deleted it.
    Deleted,
}

/// The lock files of the package managers.
const LOCKS: [&str; 20] = [
    "package-lock.json",
    "npm-shrinkwrap.json",
    "yarn.lock",
    "pnpm-lock.yaml",
    "bun.lockb",
    "bun.lock",
    "Cargo.lock",
    "Gemfile.lock",
    "poetry.lock",
    "Pipfile.lock",
    "uv.lock",
    "composer.lock",
    "go.sum",
    "flake.lock",
    "mix.lock",
    "Podfile.lock",
    "pubspec.lock",
    "packages.lock.json",
    "gradle.lockfile",
    "deno.lock",
];

/// The output folders whose files are generated.
const OUTPUTS: [&str; 3] = ["dist", "build", "target"];

/// Whether `rel` (from the source's root, with `/`) is generated: a lock file, under an output folder, or said
/// `linguist-generated`, `-diff` or `binary` by the root's `.gitattributes` (`attributes`, its text; the last line that
/// names the file wins).
pub fn generated(rel: &str, attributes: &str) -> bool {
    let parts: Vec<&str> = rel.split('/').collect();
    let name = parts.last().copied().unwrap_or_default();
    if LOCKS.iter().any(|l| l.eq_ignore_ascii_case(name)) {
        return true;
    }
    if parts[..parts.len().saturating_sub(1)]
        .iter()
        .any(|p| OUTPUTS.contains(p))
    {
        return true;
    }
    let opts = glob::MatchOptions {
        case_sensitive: true,
        require_literal_separator: true,
        require_literal_leading_dot: false,
    };
    let mut said = false;
    for line in attributes.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut words = line.split_whitespace();
        let Some(pattern) = words.next() else {
            continue;
        };
        let pattern = pattern.trim_end_matches('/');
        let (pattern, against) = match pattern.strip_prefix('/') {
            Some(p) => (p.to_string(), rel),
            None if pattern.contains('/') => (pattern.to_string(), rel),
            None => (pattern.to_string(), name),
        };
        let fits = glob::Pattern::new(&pattern).is_ok_and(|p| p.matches_with(against, opts))
            || (pattern.ends_with("/**") && rel.starts_with(pattern.trim_end_matches("**")));
        if !fits {
            continue;
        }
        for w in words {
            match w {
                "linguist-generated" | "linguist-generated=true" | "-diff" | "binary" => {
                    said = true
                }
                "-linguist-generated" | "linguist-generated=false" | "diff" => said = false,
                _ => {}
            }
        }
    }
    said
}

/// Whether `bytes` are not text (a NUL in their first 8 kB, or not UTF-8).
fn binary(bytes: &[u8]) -> bool {
    bytes[..bytes.len().min(8192)].contains(&0) || std::str::from_utf8(bytes).is_err()
}

fn too_large(bytes: &[u8]) -> bool {
    bytes.len() > MAX_BYTES || bytes.iter().filter(|b| **b == b'\n').count() >= MAX_LINES
}

// ---------------------------------------------------------------------------------------------------------------------
// The turn of an agent, kept.

/// How the start of the turn of a file was had.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Origin {
    /// Read before the write was made.
    Kept,
    /// Made again by undoing the tool's patch on the file after it.
    Reconstructed,
    /// Nothing made it again: the version of the branch's base (or nothing when it has none).
    Base,
}

/// A file of the turn.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TurnFile {
    /// The source it is in (the agent's worktree, or the project).
    root: String,
    /// From the root, with `/`.
    path: String,
    /// Its blob in the agent's folder (`<blob>.start`); None: it was not there at the start of the turn.
    blob: Option<u32>,
    origin: Origin,
    /// The hash of what the agent (or a decision of the review) last left in it; None: it left it deleted.
    known: Option<String>,
    /// The blocks kept, by id.
    kept: BTreeSet<String>,
    /// For a file refused whole only (marked): the hash of the content kept whole.
    kept_whole: Option<String>,
    /// The hash of the file when its review was last done (every block decided): a new turn that writes it again
    /// starts it afresh.
    #[serde(default)]
    reviewed_at: Option<String>,
    /// The blocks refused, undone on the disk.
    refused: Vec<Refused>,
    /// Refused whole: back to its start.
    refused_whole: bool,
    /// The turn that last wrote it.
    turn: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Refused {
    id: String,
    old_start: usize,
    old_lines: usize,
    /// Where its lines of the start are back in the file (from 1).
    at: usize,
    lines: Vec<String>,
}

/// The review of an agent's turn: what `turn.json` keeps.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AgentTurn {
    /// A turn is going on: the next write after its end begins a new one.
    open: bool,
    turn: u32,
    next_blob: u32,
    files: Vec<TurnFile>,
}

/// A file read before a write (in memory, until the write's result says whether it was the start).
#[derive(Debug, Clone)]
struct Before {
    bytes: Option<Vec<u8>>,
    /// Asked before it was made (a permission): the write waited. Else read when the call was told, which may be after.
    sure: bool,
}

/// What « Annuler » puts back.
#[derive(Debug, Clone)]
struct Undo {
    id: String,
    /// The file's entry as it was before the refusal, and its start.
    file: TurnFile,
    start: Option<Vec<u8>>,
    /// The file's bytes before the refusal (None: it was not there).
    before: Option<Vec<u8>>,
    /// The hash of what the refusal left (None: deleted).
    after: Option<String>,
    until: i64,
    /// A new file refused (deleted): kept for « Annuler » during the session.
    session: bool,
}

/// A file of the review, as `review_turn` gives it.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FileView {
    pub path: String,
    pub root: String,
    /// It was not there at the start of the turn.
    pub created: bool,
    /// It is not there now.
    pub deleted: bool,
    pub add: usize,
    pub del: usize,
    /// "toReview", "reviewed", "partlyRefused", "refused", "generated" or "outside" (« modifié hors de son tour »).
    pub state: &'static str,
    /// The hash of the file now (`fsedit::hash`, the editor's): what `review_refuse` expects. None: not there.
    pub hash: Option<String>,
    pub origin: Origin,
    /// Refused whole only, and why.
    pub mark: Option<Mark>,
    /// Its size now, in bytes (LR-6: a binary listed with it); None: not there.
    pub size: Option<u64>,
    /// Its blocks, in order (none for a marked file, nor for one modified out of the turn), the refused ones with them.
    pub blocks: Vec<BlockView>,
}

/// The review of an agent's turn.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TurnView {
    pub agent: String,
    /// Its turn is going on.
    pub open: bool,
    pub files: Vec<FileView>,
    pub reviewed: usize,
    pub total: usize,
}

/// What a refusal did.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Refusal {
    /// What `review_undo` takes to put it back.
    pub undo: String,
    /// Until when (ms since 1970); a new file deleted can be put back during the session.
    pub until: i64,
    pub turn: TurnView,
}

#[derive(Default)]
struct Inner {
    turns: HashMap<String, AgentTurn>,
    before: HashMap<String, HashMap<String, Before>>,
    undos: HashMap<String, Vec<Undo>>,
    next_undo: u64,
}

/// The reviews of the agents' turns (one `Reviews` in the core): their state on the disk under `dir`.
pub struct Reviews {
    dir: PathBuf,
    inner: Mutex<Inner>,
}

/// A file named by the tool, from its source's root (with `/`); None when it is out of it.
pub fn rel_of(root: &str, path: &str) -> Option<String> {
    let rel = escouade_base::paths::relative_slash(root, path);
    let abs = rel.starts_with('/') || rel.chars().nth(1) == Some(':') || rel.starts_with("\\\\");
    (!rel.is_empty() && !abs && !rel.split('/').any(|p| p == "..")).then_some(rel)
}

/// The file `rel` of `root` now: None when it is not there.
fn read_now(root: &Path, rel: &str) -> Result<Option<Vec<u8>>> {
    let path = root.join(rel);
    if std::fs::symlink_metadata(&path).is_err() {
        return Ok(None);
    }
    fsedit::read_bytes(root, rel).map(Some)
}

fn hash_of(bytes: Option<&[u8]>) -> Option<String> {
    bytes.map(fsedit::hash)
}

fn valid_agent(agent: &str) -> Result<()> {
    if agent.is_empty()
        || agent.len() > 128
        || !agent
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        bail!(tr!("Agent inconnu : {agent}", "Unknown agent: {agent}"));
    }
    Ok(())
}

impl Reviews {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            inner: Mutex::new(Inner::default()),
        }
    }

    fn agent_dir(&self, agent: &str) -> PathBuf {
        self.dir.join(agent)
    }

    /// The agent's turn, read from its folder the first time.
    fn load<'a>(&self, inner: &'a mut Inner, agent: &str) -> &'a mut AgentTurn {
        inner.turns.entry(agent.to_string()).or_insert_with(|| {
            std::fs::read(self.agent_dir(agent).join("turn.json"))
                .ok()
                .and_then(|b| serde_json::from_slice(&b).ok())
                .unwrap_or_default()
        })
    }

    fn save(&self, agent: &str, turn: &AgentTurn) {
        let dir = self.agent_dir(agent);
        if turn.files.is_empty() {
            let _ = std::fs::remove_dir_all(&dir);
            return;
        }
        let _ = std::fs::create_dir_all(&dir);
        if let Ok(json) = serde_json::to_vec(turn) {
            let tmp = dir.join("turn.json.tmp");
            if std::fs::write(&tmp, json).is_ok() {
                let _ = std::fs::rename(&tmp, dir.join("turn.json"));
            }
        }
    }

    fn blob_path(&self, agent: &str, blob: u32) -> PathBuf {
        self.agent_dir(agent).join(format!("{blob}.start"))
    }

    fn start_of(&self, agent: &str, file: &TurnFile) -> Option<Vec<u8>> {
        file.blob
            .and_then(|b| std::fs::read(self.blob_path(agent, b)).ok())
    }

    fn put_blob(&self, agent: &str, turn: &mut AgentTurn, bytes: &[u8]) -> Result<u32> {
        let blob = turn.next_blob;
        turn.next_blob += 1;
        let dir = self.agent_dir(agent);
        std::fs::create_dir_all(&dir)?;
        std::fs::write(self.blob_path(agent, blob), bytes)?;
        Ok(blob)
    }

    fn drop_file(&self, agent: &str, file: &TurnFile) {
        if let Some(b) = file.blob {
            let _ = std::fs::remove_file(self.blob_path(agent, b));
        }
    }

    /// A write of `path` is coming (`sure`: the harness waits for its permission; else its call was told, the write
    /// may be made already): the file is read now, for the start of the turn if it is its first write.
    pub fn before(&self, agent: &str, root: &str, path: &str, sure: bool) {
        if valid_agent(agent).is_err() {
            return;
        }
        let Some(rel) = rel_of(root, path) else {
            return;
        };
        let mut inner = self.inner.lock();
        let turn = self.load(&mut inner, agent);
        if turn.open && turn.files.iter().any(|f| f.root == root && f.path == rel) {
            return;
        }
        let small =
            std::fs::metadata(Path::new(root).join(&rel)).map_or(true, |m| m.len() <= MAX_SNAPSHOT);
        if !small {
            return;
        }
        let Ok(bytes) = read_now(Path::new(root), &rel) else {
            return;
        };
        let kept = inner.before.entry(agent.to_string()).or_default();
        // A permission asked is surer than the call told after it.
        if kept.get(&rel).is_some_and(|b| b.sure && !sure) {
            return;
        }
        kept.insert(rel, Before { bytes, sure });
    }

    /// The agent's tool wrote `path` (`result`: its result as Claude Code tells it, `filePath`, `structuredPatch`,
    /// `type` "create", `originalFile`). Whether the review changed; with the file whose start nothing could make
    /// again (its base is to be read: `set_base`).
    pub fn wrote(&self, agent: &str, root: &str, result: &Value) -> (bool, Option<String>) {
        if valid_agent(agent).is_err() {
            return (false, None);
        }
        let Some(path) = result["filePath"].as_str() else {
            return (false, None);
        };
        let Some(rel) = rel_of(root, path) else {
            return (false, None);
        };
        let now = match read_now(Path::new(root), &rel) {
            Ok(n) => n,
            Err(e) => {
                log::debug!("the review does not read {rel}: {e}");
                return (false, None);
            }
        };
        let mut inner = self.inner.lock();
        let before = inner.before.get_mut(agent).and_then(|b| b.remove(&rel));
        let turn = self.load(&mut inner, agent);
        if !turn.open {
            self.new_turn(agent, turn);
        }
        let mut need_base = None;
        if let Some(f) = turn
            .files
            .iter_mut()
            .find(|f| f.root == root && f.path == rel)
        {
            // What the file was before this write: the refusals undone in it follow their lines (LR-6, § 5).
            if !f.refused.is_empty() {
                match previous(before, now.as_deref(), result) {
                    Some(prev) => {
                        let nt = String::from_utf8_lossy(now.as_deref().unwrap_or_default());
                        shift_refused(&mut f.refused, &prev, &nt);
                    }
                    // Nothing says where its lines went: no refusal shown at a wrong place.
                    None => f.refused.clear(),
                }
            }
            f.known = hash_of(now.as_deref());
            f.refused_whole = false;
            f.turn = turn.turn;
        } else {
            let (start, origin) = start_of_turn(before, now.as_deref(), result);
            let blob = match (&start, origin) {
                (Some(bytes), _) => match self.put_blob(agent, turn, bytes) {
                    Ok(b) => Some(b),
                    Err(e) => {
                        log::warn!("the start of {rel} not kept: {e}");
                        return (false, None);
                    }
                },
                (None, Origin::Base) => {
                    need_base = Some(rel.clone());
                    None
                }
                (None, _) => None,
            };
            turn.files.push(TurnFile {
                root: root.to_string(),
                path: rel,
                blob,
                origin,
                known: hash_of(now.as_deref()),
                kept: BTreeSet::new(),
                kept_whole: None,
                reviewed_at: None,
                refused: Vec::new(),
                refused_whole: false,
                turn: turn.turn,
            });
        }
        let snapshot = turn.clone();
        drop(inner);
        self.save(agent, &snapshot);
        (true, need_base)
    }

    /// The start of `rel` that nothing could make again: the version of the branch's base (None: not in it).
    pub fn set_base(&self, agent: &str, root: &str, rel: &str, base: Option<Vec<u8>>) -> bool {
        let mut inner = self.inner.lock();
        let turn = self.load(&mut inner, agent);
        let Some(i) = turn
            .files
            .iter()
            .position(|f| f.root == root && f.path == rel && f.origin == Origin::Base)
        else {
            return false;
        };
        if let Some(bytes) = base {
            match self.put_blob(agent, turn, &bytes) {
                Ok(b) => turn.files[i].blob = Some(b),
                Err(_) => return false,
            }
        }
        let snapshot = turn.clone();
        drop(inner);
        self.save(agent, &snapshot);
        true
    }

    /// A new turn: the files fully reviewed are forgotten (their start erased).
    fn new_turn(&self, agent: &str, turn: &mut AgentTurn) {
        turn.open = true;
        turn.turn += 1;
        let files = std::mem::take(&mut turn.files);
        for f in files {
            // Reviewed as the agent left it (the write that opens this turn may be made already).
            let done = f.reviewed_at.is_some() && f.reviewed_at == f.known;
            if done || is_reviewed(self.file_view(agent, &f).state) {
                self.drop_file(agent, &f);
            } else {
                turn.files.push(f);
            }
        }
    }

    /// Remembers whether the file `i` is reviewed now, and at which hash.
    fn note_reviewed(&self, agent: &str, turn: &mut AgentTurn, i: usize) {
        let view = self.file_view(agent, &turn.files[i]);
        turn.files[i].reviewed_at = if is_reviewed(view.state) {
            view.hash
        } else {
            None
        };
    }

    /// The agent's turn is over: all of it reviewed, its review is erased. Whether something changed.
    pub fn turn_ended(&self, agent: &str) -> bool {
        if valid_agent(agent).is_err() {
            return false;
        }
        let mut inner = self.inner.lock();
        inner.before.remove(agent);
        let turn = self.load(&mut inner, agent);
        if !turn.open {
            return false;
        }
        turn.open = false;
        self.erase_if_reviewed(agent, turn);
        let snapshot = turn.clone();
        drop(inner);
        self.save(agent, &snapshot);
        true
    }

    fn erase_if_reviewed(&self, agent: &str, turn: &mut AgentTurn) {
        if turn.open {
            return;
        }
        let all = turn
            .files
            .iter()
            .all(|f| is_reviewed(self.file_view(agent, f).state));
        if all {
            for f in std::mem::take(&mut turn.files) {
                self.drop_file(agent, &f);
            }
        }
    }

    /// The agent is gone: its review with it.
    pub fn forget(&self, agent: &str) {
        if valid_agent(agent).is_err() {
            return;
        }
        let mut inner = self.inner.lock();
        inner.turns.remove(agent);
        inner.before.remove(agent);
        inner.undos.remove(agent);
        drop(inner);
        let _ = std::fs::remove_dir_all(self.agent_dir(agent));
    }

    /// The review of the agent's turn.
    pub fn view(&self, agent: &str) -> Result<TurnView> {
        valid_agent(agent)?;
        let mut inner = self.inner.lock();
        let turn = self.load(&mut inner, agent).clone();
        drop(inner);
        Ok(self.turn_view(agent, &turn))
    }

    /// The start of the turn of `file` as text (LR-2: the left side of the editor's diff of the turn, `escouade-turn:`);
    /// None when it was not there at the start of the turn (a new file).
    pub fn start_text(&self, agent: &str, file: &str) -> Result<Option<String>> {
        valid_agent(agent)?;
        let mut inner = self.inner.lock();
        let turn = self.load(&mut inner, agent);
        let f = turn.files[find(turn, file)?].clone();
        drop(inner);
        Ok(self
            .start_of(agent, &f)
            .map(|b| String::from_utf8_lossy(&b).into_owned()))
    }

    /// The bytes of `file` of the turn (LR-6: an image shown before / after): at the start of the turn (`now` false) or
    /// on the disk now. None: not there. Only a file of the turn is served.
    pub fn bytes(&self, agent: &str, file: &str, now: bool) -> Result<Option<Vec<u8>>> {
        valid_agent(agent)?;
        let mut inner = self.inner.lock();
        let turn = self.load(&mut inner, agent);
        let f = turn.files[find(turn, file)?].clone();
        drop(inner);
        if now {
            read_now(Path::new(&f.root), &f.path)
        } else {
            Ok(self.start_of(agent, &f))
        }
    }

    fn turn_view(&self, agent: &str, turn: &AgentTurn) -> TurnView {
        let files: Vec<FileView> = turn
            .files
            .iter()
            .map(|f| self.file_view(agent, f))
            .collect();
        TurnView {
            agent: agent.to_string(),
            open: turn.open,
            reviewed: files.iter().filter(|f| is_reviewed(f.state)).count(),
            total: files.len(),
            files,
        }
    }

    fn file_view(&self, agent: &str, f: &TurnFile) -> FileView {
        let root = Path::new(&f.root);
        let now = read_now(root, &f.path).ok().flatten();
        let start = self.start_of(agent, f);
        let hash = hash_of(now.as_deref());
        let attributes = std::fs::read_to_string(root.join(".gitattributes")).unwrap_or_default();
        let mark = mark_of(&f.path, &attributes, start.as_deref(), now.as_deref());
        let outside = hash != f.known;
        let mut view = FileView {
            path: f.path.clone(),
            root: f.root.clone(),
            created: f.blob.is_none(),
            deleted: now.is_none(),
            add: 0,
            del: 0,
            state: "toReview",
            hash: hash.clone(),
            origin: f.origin,
            mark,
            size: now.as_ref().map(|b| b.len() as u64),
            blocks: Vec::new(),
        };
        let text = |b: &Option<Vec<u8>>| {
            b.as_deref()
                .map(|b| String::from_utf8_lossy(b).into_owned())
                .unwrap_or_default()
        };
        let (st, nt) = (text(&start), text(&now));
        if mark != Some(Mark::Binary) {
            let (sl, nl) = (lines(&st), lines(&nt));
            let found = blocks(&sl, &nl);
            view.add = found.iter().map(|b| b.0.new_len).sum();
            view.del = found.iter().map(|b| b.0.old_len).sum();
            if mark.is_none() && !outside {
                view.blocks = found
                    .into_iter()
                    .map(|(c, id, lines)| BlockView {
                        state: if f.kept.contains(&id) {
                            "kept"
                        } else {
                            "toReview"
                        },
                        id,
                        old_start: c.old + 1,
                        old_lines: c.old_len,
                        new_start: c.new + 1,
                        new_lines: c.new_len,
                        lines,
                    })
                    .collect();
            }
        }
        if mark.is_none() && !outside {
            view.blocks.extend(f.refused.iter().map(|r| BlockView {
                id: r.id.clone(),
                state: "refused",
                old_start: r.old_start,
                old_lines: r.old_lines,
                new_start: r.at,
                new_lines: r.old_lines,
                lines: r.lines.clone(),
            }));
            view.blocks
                .sort_by_key(|b| (b.new_start, b.state == "refused"));
        }
        let changed = start.as_deref() != now.as_deref();
        view.state = if outside {
            "outside"
        } else if f.refused_whole && !changed {
            "refused"
        } else if mark == Some(Mark::Generated) {
            "generated"
        } else if mark.is_some() {
            if changed && f.kept_whole.is_some() && f.kept_whole == hash {
                "reviewed"
            } else if changed {
                "toReview"
            } else {
                "reviewed"
            }
        } else if view.blocks.iter().any(|b| b.state == "toReview") {
            "toReview"
        } else if !f.refused.is_empty() {
            "partlyRefused"
        } else {
            "reviewed"
        };
        view
    }

    /// Keeps the block `block` of `file` (`"all"`: every block of it, and a marked file whole): reviewed, nothing changes
    /// on the disk.
    pub fn keep(&self, agent: &str, file: &str, block: &str) -> Result<TurnView> {
        valid_agent(agent)?;
        let mut inner = self.inner.lock();
        let turn = self.load(&mut inner, agent);
        let i = find(turn, file)?;
        let view = self.file_view(agent, &turn.files[i]);
        if view.state == "outside" {
            bail!(outside_text(file));
        }
        let f = &mut turn.files[i];
        if block == "all" {
            if view.mark.is_some() {
                f.kept_whole = view.hash.clone();
            }
            for b in view.blocks.iter().filter(|b| b.state != "refused") {
                f.kept.insert(b.id.clone());
            }
        } else {
            if view.mark.is_some() {
                bail!(whole_only(file));
            }
            let Some(b) = view
                .blocks
                .iter()
                .find(|b| b.id == block && b.state != "refused")
            else {
                bail!(changed_text());
            };
            f.kept.insert(b.id.clone());
        }
        // Only what is still there is remembered.
        let ids: BTreeSet<String> = view.blocks.iter().map(|b| b.id.clone()).collect();
        f.kept.retain(|k| ids.contains(k));
        self.note_reviewed(agent, turn, i);
        self.erase_if_reviewed(agent, turn);
        let snapshot = turn.clone();
        drop(inner);
        self.save(agent, &snapshot);
        Ok(self.turn_view(agent, &snapshot))
    }

    /// Refuses the block `block` of `file` (`"file"`: the whole file, back to its start; a new file deleted): undone on
    /// the disk if the file is still the one of `expected` (its hash, `""` for a file not there), else nothing is
    /// touched, the block is to review again and the refusal says « Le bloc a changé depuis : relis-le ».
    pub fn refuse(
        &self,
        agent: &str,
        file: &str,
        block: &str,
        expected: &str,
        now_ms: i64,
    ) -> Result<Refusal> {
        valid_agent(agent)?;
        let mut inner = self.inner.lock();
        let turn = self.load(&mut inner, agent);
        let i = find(turn, file)?;
        let entry = turn.files[i].clone();
        let view = self.file_view(agent, &entry);
        if view.state == "outside" {
            bail!(outside_text(file));
        }
        let root = PathBuf::from(&entry.root);
        let found = view.hash.clone().unwrap_or_default();
        if found != expected {
            // What the client saw is gone: the block is to review again.
            let f = &mut turn.files[i];
            f.kept.remove(block);
            f.kept_whole = None;
            let snapshot = turn.clone();
            drop(inner);
            self.save(agent, &snapshot);
            bail!(changed_text());
        }
        let start = self.start_of(agent, &entry);
        let before = read_now(&root, &entry.path)?;
        let f = &mut turn.files[i];
        let after: Option<Vec<u8>>;
        if block == "file" {
            after = start.clone();
            f.refused_whole = true;
            f.kept.clear();
            f.kept_whole = None;
        } else {
            if view.mark.is_some() {
                bail!(whole_only(file));
            }
            let st = String::from_utf8_lossy(start.as_deref().unwrap_or_default()).into_owned();
            let nt = String::from_utf8_lossy(before.as_deref().unwrap_or_default()).into_owned();
            let (sl, nl) = (lines(&st), lines(&nt));
            let Some((c, id, shown)) = blocks(&sl, &nl).into_iter().find(|b| b.1 == block) else {
                f.kept.remove(block);
                let snapshot = turn.clone();
                drop(inner);
                self.save(agent, &snapshot);
                bail!(changed_text());
            };
            let mut out = String::with_capacity(nt.len());
            for l in &nl[..c.new] {
                out.push_str(l);
            }
            for l in &sl[c.old..c.old + c.old_len] {
                out.push_str(l);
            }
            for l in &nl[c.new + c.new_len..] {
                out.push_str(l);
            }
            f.kept.remove(&id);
            f.refused.push(Refused {
                id,
                old_start: c.old + 1,
                old_lines: c.old_len,
                at: c.new + 1,
                lines: shown,
            });
            after = Some(out.into_bytes());
        }
        // On the disk.
        match &after {
            Some(bytes) => {
                let check = if before
                    .as_ref()
                    .is_some_and(|b| b.len() as u64 <= fsedit::MAX_EDIT_BYTES)
                {
                    fsedit::Expect::Hash(expected)
                } else {
                    fsedit::Expect::Any
                };
                if let Err(e) = fsedit::write_bytes(&root, &entry.path, bytes, check, &[]) {
                    turn.files[i] = entry;
                    bail!(write_failed(file, &e));
                }
            }
            None => {
                if before.is_some() {
                    if let Err(e) = fsedit::delete(&root, &entry.path, &[], |p| {
                        std::fs::remove_file(p).map_err(Into::into)
                    }) {
                        turn.files[i] = entry;
                        bail!(write_failed(file, &e));
                    }
                }
            }
        }
        turn.files[i].known = hash_of(after.as_deref());
        self.note_reviewed(agent, turn, i);
        let session = block == "file" && view.created;
        inner.next_undo += 1;
        let undo = Undo {
            id: format!("u{}", inner.next_undo),
            file: entry,
            start,
            before,
            after: hash_of(after.as_deref()),
            until: now_ms + UNDO_MS,
            session,
        };
        let refusal_undo = (undo.id.clone(), undo.until);
        inner.undos.entry(agent.to_string()).or_default().push(undo);
        let turn = self.load(&mut inner, agent);
        self.erase_if_reviewed(agent, turn);
        let snapshot = turn.clone();
        drop(inner);
        self.save(agent, &snapshot);
        Ok(Refusal {
            undo: refusal_undo.0,
            until: refusal_undo.1,
            turn: self.turn_view(agent, &snapshot),
        })
    }

    /// Puts back what the refusal `undo` undid (the last one when None): within 10 s of it (during the session for a
    /// new file deleted), and if the file is still what the refusal left.
    pub fn undo(&self, agent: &str, undo: Option<&str>, now_ms: i64) -> Result<TurnView> {
        valid_agent(agent)?;
        let mut inner = self.inner.lock();
        let undos = inner.undos.entry(agent.to_string()).or_default();
        undos.retain(|u| u.session || u.until >= now_ms);
        let at = match undo {
            Some(id) => undos.iter().rposition(|u| u.id == id),
            None => undos.len().checked_sub(1),
        };
        let Some(at) = at else {
            bail!(tr!(
                "Plus rien à annuler : le délai de 10 s est passé.",
                "Nothing left to undo: the 10 s are over."
            ));
        };
        let u = undos[at].clone();
        let root = PathBuf::from(&u.file.root);
        let now = read_now(&root, &u.file.path)?;
        if hash_of(now.as_deref()) != u.after {
            bail!(tr!(
                "{} a changé depuis le refus : rien n’est remis.",
                "{} changed since the refusal: nothing is put back.",
                u.file.path
            ));
        }
        match &u.before {
            Some(bytes) => {
                fsedit::write_bytes(&root, &u.file.path, bytes, fsedit::Expect::Any, &[])
                    .map(|_| ())
                    .map_err(|e| anyhow!(write_failed(&u.file.path, &e)))?
            }
            None => {
                if now.is_some() {
                    fsedit::delete(&root, &u.file.path, &[], |p| {
                        std::fs::remove_file(p).map_err(Into::into)
                    })?;
                }
            }
        }
        inner.undos.get_mut(agent).map(|v| v.remove(at));
        let turn = self.load(&mut inner, agent);
        let mut file = u.file.clone();
        file.known = hash_of(u.before.as_deref());
        // Its start again, if the review was erased meanwhile.
        if let Some(start) = &u.start {
            let gone = file.blob.is_none_or(|b| !self.blob_path(agent, b).exists());
            if gone {
                file.blob = Some(self.put_blob(agent, turn, start)?);
            }
        }
        match turn
            .files
            .iter()
            .position(|f| f.root == file.root && f.path == file.path)
        {
            Some(i) => turn.files[i] = file,
            None => turn.files.push(file),
        }
        if let Some(i) = turn
            .files
            .iter()
            .position(|f| f.root == u.file.root && f.path == u.file.path)
        {
            self.note_reviewed(agent, turn, i);
        }
        let snapshot = turn.clone();
        drop(inner);
        self.save(agent, &snapshot);
        Ok(self.turn_view(agent, &snapshot))
    }
}

/// The start of the turn of a file the turn did not touch yet: read before the write when that was surely before it,
/// else made again from the tool's patch, else Claude Code's `originalFile`; a new file has none. None with
/// `Origin::Base`: nothing made it again.
fn start_of_turn(
    before: Option<Before>,
    now: Option<&[u8]>,
    result: &Value,
) -> (Option<Vec<u8>>, Origin) {
    if let Some(b) = before {
        // Read when the call was told: the start only if the write had not been made yet.
        if b.sure || b.bytes.as_deref() != now {
            return (b.bytes, Origin::Kept);
        }
    }
    if result["type"] == "create" {
        return (None, Origin::Kept);
    }
    let text = now.map(|b| String::from_utf8_lossy(b).into_owned());
    if let (Some(hunks), true) = (
        result["structuredPatch"].as_array(),
        now.is_none_or(|b| std::str::from_utf8(b).is_ok()),
    ) {
        if !hunks.is_empty() {
            if let Some(start) = unapply(text.as_deref().unwrap_or_default(), hunks) {
                return (Some(start.into_bytes()), Origin::Reconstructed);
            }
        }
    }
    if let Some(original) = result["originalFile"].as_str() {
        let crlf = text.as_deref().is_some_and(|t| t.contains("\r\n")) && !original.contains('\r');
        let original = if crlf {
            original.replace('\n', "\r\n")
        } else {
            original.to_string()
        };
        return (Some(original.into_bytes()), Origin::Reconstructed);
    }
    (None, Origin::Base)
}

/// The file before a write to a file already of the turn: read before it, or made again by undoing its patch.
fn previous(before: Option<Before>, now: Option<&[u8]>, result: &Value) -> Option<String> {
    if let Some(b) = before {
        if b.sure || b.bytes.as_deref() != now {
            return Some(
                String::from_utf8_lossy(b.bytes.as_deref().unwrap_or_default()).into_owned(),
            );
        }
    }
    let text = String::from_utf8_lossy(now?).into_owned();
    let hunks = result["structuredPatch"]
        .as_array()
        .filter(|h| !h.is_empty())?;
    unapply(&text, hunks)
}

/// The refusals of a file moved with their lines from `prev` to `now` (a write of the agent during the review); one
/// whose lines the write changed is dropped: what is there now is to review.
fn shift_refused(refused: &mut Vec<Refused>, prev: &str, now: &str) {
    let changes = diff(&lines(prev), &lines(now));
    refused.retain_mut(|r| {
        let start = r.at.saturating_sub(1);
        let end = start + r.old_lines;
        let mut delta: isize = 0;
        for c in &changes {
            let (cs, ce) = (c.old, c.old + c.old_len);
            let before = if c.old_len == 0 {
                cs <= start
            } else {
                ce <= start
            };
            if before {
                delta += c.new_len as isize - c.old_len as isize;
            } else if cs < end && (ce > start || c.old_len == 0) {
                // Its lines changed by the write.
                return false;
            }
        }
        r.at = (r.at as isize + delta).max(1) as usize;
        true
    });
}

fn mark_of(rel: &str, attributes: &str, start: Option<&[u8]>, now: Option<&[u8]>) -> Option<Mark> {
    let versions = [start, now];
    if versions.iter().flatten().any(|b| binary(b)) {
        return Some(Mark::Binary);
    }
    if generated(rel, attributes) {
        return Some(Mark::Generated);
    }
    if versions.iter().flatten().any(|b| too_large(b)) {
        return Some(Mark::TooLarge);
    }
    if now.is_none() && start.is_some() {
        return Some(Mark::Deleted);
    }
    None
}

fn is_reviewed(state: &str) -> bool {
    matches!(
        state,
        "reviewed" | "partlyRefused" | "refused" | "generated"
    )
}

fn find(turn: &AgentTurn, file: &str) -> Result<usize> {
    let file = file.replace('\\', "/");
    turn.files
        .iter()
        .position(|f| f.path == file)
        .ok_or_else(|| {
            anyhow!(tr!(
                "{file} n’est pas dans le tour à relire.",
                "{file} is not in the turn to review."
            ))
        })
}

fn changed_text() -> String {
    tr!(
        "Le bloc a changé depuis : relis-le.",
        "The block changed since: read it again."
    )
}

fn outside_text(file: &str) -> String {
    tr!(
        "{file} a été modifié hors du tour de l’agent : rien n’y est défait.",
        "{file} was modified outside the agent's turn: nothing is undone in it."
    )
}

fn whole_only(file: &str) -> String {
    tr!(
        "{file} se refuse en entier seulement (trop gros, généré ou binaire).",
        "{file} can only be refused whole (too large, generated or binary)."
    )
}

fn write_failed(file: &str, e: &anyhow::Error) -> String {
    tr!(
        "{file} n’a pas pu être écrit : {e}",
        "{file} could not be written: {e}"
    )
}

/// What an agent's items tell the review (`agent::Effects::review`), applied by the core once the agent is released.
#[derive(Debug, Clone, PartialEq)]
pub enum Signal {
    /// A write of `path` (as the tool names it) is coming in the source `root` (`sure`: its permission is asked).
    Before {
        root: String,
        path: String,
        sure: bool,
    },
    /// A tool wrote a file: its result (`filePath`, `structuredPatch`…).
    Wrote { root: String, result: Value },
}

/// Whether the call `name` with `input` writes a file, and which (`file_path`, `filePath`, `notebook_path`, `path`).
pub fn written_by(name: &str, input: &Value) -> Option<String> {
    let writes = matches!(
        name.to_ascii_lowercase().as_str(),
        "write" | "edit" | "multiedit" | "notebookedit" | "create" | "str_replace" | "apply_patch"
    );
    if !writes {
        return None;
    }
    ["file_path", "filePath", "notebook_path", "path"]
        .iter()
        .find_map(|k| input[*k].as_str())
        .map(str::to_string)
}

impl crate::core::Core {
    /// What the agent's items told the review (`Effects::review`), and the end of its turn (`ended`): the review
    /// changed is told to the windows (`review` event).
    pub(crate) fn review_signals(
        self: &std::sync::Arc<Self>,
        agent: &str,
        signals: Vec<Signal>,
        ended: bool,
    ) {
        let mut changed = false;
        for s in signals {
            match s {
                Signal::Before { root, path, sure } => {
                    self.reviews.before(agent, &root, &path, sure)
                }
                Signal::Wrote { root, result } => {
                    let (c, base) = self.reviews.wrote(agent, &root, &result);
                    changed |= c;
                    if let Some(rel) = base {
                        self.review_base_soon(agent, root, rel);
                    }
                }
            }
        }
        if ended {
            changed |= self.reviews.turn_ended(agent);
        }
        if changed {
            self.emit_review(agent);
        }
    }

    /// The start of a file nothing could make again: the version of its branch (HEAD), read in the background.
    fn review_base_soon(self: &std::sync::Arc<Self>, agent: &str, root: String, rel: String) {
        let (core, agent) = (self.clone(), agent.to_string());
        tauri::async_runtime::spawn(async move {
            let base = crate::fsedit::base(&root, None, &rel)
                .await
                .ok()
                .flatten()
                .and_then(|b| b.text)
                .map(String::into_bytes);
            // Not text (an image): its bytes as they are (LR-6).
            let base = match base {
                Some(b) => Some(b),
                None => crate::fsedit::base_bytes(&root, &rel).await,
            };
            if core.reviews.set_base(&agent, &root, &rel, base) {
                core.emit_review(&agent);
            }
        });
    }

    /// The `review` event of the agent: its review changed.
    pub(crate) fn emit_review(&self, agent: &str) {
        if let Ok(v) = self.reviews.view(agent) {
            self.hub.emit(crate::model::UiEvent::Review {
                agent_id: agent.to_string(),
                total: v.total,
                reviewed: v.reviewed,
            });
        }
    }
}

// « Tout garder » (LR-5, ESC-57): every file listed kept whole, at the hash the window showed.
#[path = "review_all.rs"]
mod all;
pub use all::KeptAll;
