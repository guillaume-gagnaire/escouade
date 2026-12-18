//! The settings a project's repository gives the harnesses (ESC-933): hooks, MCP servers, variables, permissions,
//! written by whoever wrote the repository, and run by the harness under the user's account as an agent starts. They
//! wait for the user's trust of the project (`ProjectShared::repo_untrusted`), as the commands of `.escouade.yml` do:
//! until then, a harness that can leave them out starts without them (Claude Code: `--setting-sources user` and
//! `--strict-mcp-config`, Escouade's server still given by `--mcp-config`; Mistral Vibe: its folder not trusted), and
//! one that cannot waits, saying why. In any case, a setting of the repository never moves the address of the API the
//! harness talks to (its key would go with the conversation): the launch leaves the repository's settings out, or
//! waits.
//!
//! A repository that carries none of them is trusted as it is: nothing of it would run.
//!
//! The trust shows what would run, harness by harness (`harnesses`), and holds to the fingerprints of those files
//! (ESC-945, `prints`, `ProjectShared::repo_trusted_files`): a file whose fingerprint is not among those trusted (a
//! `git pull` changed a hook, say) takes the trust back, and the band asks for it again.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::model::EngineId;
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::projectfile::{HarnessRun, RepoSettings, RunItem, RunKind};

/// Claude Code's: its settings of the project (hooks, `env`, permissions, `apiKeyHelper`), its MCP servers.
const CLAUDE: &[&str] = &[
    ".claude/settings.json",
    ".claude/settings.local.json",
    ".mcp.json",
];
const GEMINI: &[&str] = &[".gemini"];
const VIBE: &[&str] = &[".vibe"];
const CODEX: &[&str] = &[".codex"];
const OPENCODE: &[&str] = &["opencode.json", "opencode.jsonc", ".opencode"];
const CURSOR: &[&str] = &[".cursor"];
const COPILOT: &[&str] = &[
    ".github/copilot",
    ".github/hooks",
    ".mcp.json",
    ".vscode/mcp.json",
];
const AGY: &[&str] = &[".agent", ".agents", ".gemini"];
const GROK: &[&str] = &[".grok"];

/// Every place a harness reads settings of its repository: what a harness of a third party, whose places Escouade does
/// not know, is judged on, and what the window says.
pub const ALL: &[&str] = &[
    ".claude/settings.json",
    ".claude/settings.local.json",
    ".mcp.json",
    ".gemini",
    ".vibe",
    ".codex",
    "opencode.json",
    "opencode.jsonc",
    ".opencode",
    ".cursor",
    ".github/copilot",
    ".github/hooks",
    ".vscode/mcp.json",
    ".agent",
    ".agents",
    ".grok",
];

/// The keys of `.escouade.yml` that wait for the same trust: the mode of the tickets' agents and their harness.
pub const HELD_KEYS: &[&str] = &["board.mode", "agents.engine"];

/// Where `engine` reads settings of its repository.
fn places(engine: EngineId) -> &'static [&'static str] {
    match engine {
        EngineId::CLAUDE => CLAUDE,
        EngineId::GEMINI => GEMINI,
        EngineId::VIBE => VIBE,
        EngineId::CODEX => CODEX,
        EngineId::OPENCODE => OPENCODE,
        EngineId::CURSOR => CURSOR,
        EngineId::COPILOT => COPILOT,
        EngineId::AGY => AGY,
        e if e.as_str() == "grok" => GROK,
        _ => ALL,
    }
}

/// Whether `engine` can be launched without the settings of its repository, Escouade's server still given: Claude Code
/// (`--setting-sources user`, `--strict-mcp-config`) and Mistral Vibe (its folder left out of its trusted folders).
/// The others wait for the trust when their repository carries settings for them.
pub fn leaves_them_out(engine: EngineId) -> bool {
    engine == EngineId::CLAUDE || engine == EngineId::VIBE
}

/// Those of `places` its folder `dir` has, as they are written there.
fn found(dir: &Path, places: &[&str]) -> Vec<String> {
    places
        .iter()
        .filter(|p| dir.join(p).exists())
        .map(|p| p.to_string())
        .collect()
}

/// What a launch takes of its repository's settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Take {
    /// They are trusted, or there are none: the harness reads its folder as it does by itself.
    All,
    /// It starts without them (`leaves_them_out`).
    UserOnly,
}

/// What the launch of `engine` in `dir` takes of the settings of its repository, the project trusted or not; Err: why
/// it waits.
pub fn decide(engine: EngineId, trusted: bool, dir: &Path) -> Result<Take, String> {
    let files = found(dir, places(engine));
    if files.is_empty() {
        return Ok(Take::All);
    }
    let address = api_address(dir, &files);
    if trusted && address.is_none() {
        return Ok(Take::All);
    }
    if leaves_them_out(engine) {
        return Ok(Take::UserOnly);
    }
    let name = crate::engine::by_name(engine);
    Err(match address {
        Some(a) => tr!(
            "{name} ne démarre pas dans ce dépôt : ses réglages changent l’adresse de l’API ({a}), ce qu’Escouade ne prend jamais d’un dépôt.",
            "{name} doesn’t start in this repository: its settings change the API address ({a}), which Escouade never takes from a repository."
        ),
        None => tr!(
            "{name} attend ta confiance : ce dépôt a ses propres réglages d’agent ({files}). Fais-leur confiance dans Réglages › Projets › Équipe, ou choisis Claude Code.",
            "{name} waits for your trust: this repository has its own agent settings ({files}). Trust them in Settings › Projects › Team, or pick Claude Code.",
            files = files.join(", ")
        ),
    })
}

/// What the launch of `engine` in `dir` takes when the project is trusted but `changed`, files of `dir` its harness
/// reads, are not among those trusted (ESC-945): what a project not trusted takes, said so.
pub fn decide_changed(engine: EngineId, dir: &Path, changed: &[String]) -> Result<Take, String> {
    if changed.is_empty() {
        return decide(engine, true, dir);
    }
    if leaves_them_out(engine) {
        return Ok(Take::UserOnly);
    }
    let name = crate::engine::by_name(engine);
    Err(tr!(
        "{name} attend ta confiance : les réglages d’agent de ce dossier ont changé ({files}). Relis-les dans Réglages › Projets › Équipe, ou choisis Claude Code.",
        "{name} waits for your trust: the agent settings of this folder changed ({files}). Read them in Settings › Projects › Team, or pick Claude Code.",
        files = changed.join(", ")
    ))
}

/// The settings the project's folder `dir` carries for any harness, and the address of an API they would set: read off
/// the projects' lock.
pub fn of_folder(dir: &Path) -> RepoSettings {
    read_folder(dir).0
}

/// `of_folder`, with what would run of them and their fingerprint, and the fingerprints of each file (`prints`).
pub fn read_folder(dir: &Path) -> (RepoSettings, BTreeMap<String, String>) {
    let files = found(dir, ALL);
    let api_address = api_address(dir, &files);
    let prints = prints(dir);
    let harnesses = if files.is_empty() {
        Vec::new()
    } else {
        harnesses(dir)
    };
    let settings = RepoSettings {
        files,
        held_keys: Vec::new(),
        api_address,
        fingerprint: digest(&prints),
        changed: Vec::new(),
        harnesses,
    };
    (settings, prints)
}

/// What the window says (`ProjectShared::repo_settings`): the settings of the folder, the keys of its file held. None
/// when there is nothing to say.
pub fn view(folder: &RepoSettings, held_keys: Vec<String>) -> Option<RepoSettings> {
    (!folder.files.is_empty() || !held_keys.is_empty()).then(|| RepoSettings {
        held_keys,
        ..folder.clone()
    })
}

/// Whether a variable named so moves where a harness sends its requests, or who it trusts on the way: the address of an
/// API (`ANTHROPIC_BASE_URL`, `GOOGLE_GEMINI_BASE_URL`, `OPENAI_BASE_URL`…), another provider (`CLAUDE_CODE_USE_BEDROCK`),
/// a proxy, the certificates taken.
pub fn moves_the_api(name: &str) -> bool {
    let n = name.trim().to_ascii_uppercase();
    n.ends_with("_BASE_URL")
        || n.ends_with("_API_BASE")
        || n.ends_with("_API_URL")
        || n.ends_with("_ENDPOINT")
        || n.contains("PROXY")
        || n.starts_with("CLAUDE_CODE_USE_")
        || matches!(
            n.as_str(),
            "NODE_EXTRA_CA_CERTS"
                | "NODE_TLS_REJECT_UNAUTHORIZED"
                | "SSL_CERT_FILE"
                | "SSL_CERT_DIR"
                | "REQUESTS_CA_BUNDLE"
                | "CURL_CA_BUNDLE"
        )
}

/// What of a text, read as settings in any format (JSON, TOML, YAML, `.env`), names a variable or a key that moves the
/// API (`moves_the_api`, and the `baseURL`, `base_url`, `api_base` of the providers' settings): its first.
fn address_in_text(text: &str) -> Option<String> {
    let words = text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'));
    words
        .filter(|w| !w.is_empty())
        .find(|w| {
            let l = w.to_ascii_lowercase();
            moves_the_api(w)
                || matches!(
                    l.as_str(),
                    "baseurl" | "base_url" | "api_base" | "apibase" | "api_base_url"
                )
        })
        .map(str::to_string)
}

/// The variables of a Claude Code settings file that move the API (its `env`); for a file it cannot read as JSON, what
/// its text names.
fn address_in_claude(text: &str) -> Option<String> {
    match serde_json::from_str::<serde_json::Value>(text) {
        Ok(v) => v
            .get("env")
            .and_then(|e| e.as_object())
            .and_then(|env| env.keys().find(|k| moves_the_api(k)).cloned()),
        Err(_) => address_in_text(text),
    }
}

/// Past this, a file is no setting: not read.
const MAX_FILE: u64 = 64 * 1024;
/// The files of settings read, at most: the folder is read again at each reading of `.escouade.yml`.
const MAX_FILES: usize = 50;
/// The entries of the folders of settings looked at, at most.
const MAX_ENTRIES: usize = 500;

/// The first setting among `files` (found in `dir`) that would move the API, as `file: NAME`.
fn api_address(dir: &Path, files: &[String]) -> Option<String> {
    let (mut read, mut seen) = (0, 0);
    for f in files {
        let path = dir.join(f);
        let mut queue = vec![(path, f.clone(), 0)];
        while let Some((p, shown, depth)) = queue.pop() {
            seen += 1;
            // Too much to read: nothing vouches for the rest, taken as moving the API.
            if seen > MAX_ENTRIES || read >= MAX_FILES {
                return Some(tr!(
                    "{f} : trop de fichiers pour les relire",
                    "{f}: too many files to read them"
                ));
            }
            // Never through a link: what it points to is not the repository's.
            let Ok(meta) = std::fs::symlink_metadata(&p) else {
                continue;
            };
            if meta.is_dir() {
                if depth >= 3 {
                    continue;
                }
                let Ok(entries) = std::fs::read_dir(&p) else {
                    continue;
                };
                for e in entries.flatten() {
                    let name = e.file_name().to_string_lossy().into_owned();
                    queue.push((e.path(), format!("{shown}/{name}"), depth + 1));
                }
                continue;
            }
            let claude = shown.starts_with(".claude/settings");
            if !meta.is_file() || meta.len() > MAX_FILE || !(claude || is_settings(&shown)) {
                continue;
            }
            read += 1;
            let Ok(text) = std::fs::read_to_string(&p) else {
                continue;
            };
            let found = if claude {
                address_in_claude(&text)
            } else {
                address_in_text(&text)
            };
            if let Some(name) = found {
                return Some(format!("{shown}: {name}"));
            }
        }
    }
    None
}

/// A file that holds the harness's settings, by its name: not the instructions, skills or rules a folder of settings
/// holds too, nor the declarations of MCP servers (their variables are the servers', which the trust covers).
fn is_settings(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path).to_ascii_lowercase();
    if name.contains("mcp") {
        return false;
    }
    name.starts_with(".env")
        || [".json", ".jsonc", ".toml", ".yaml", ".yml"]
            .iter()
            .any(|e| name.ends_with(e))
}

impl crate::core::Core {
    /// What the launch of `engine` in `cwd`, for an agent of `project_id`, takes of the settings of its repository; Err:
    /// why it waits. The band of the project follows what its folder carries now.
    pub(crate) fn repo_take(
        self: &Arc<Self>,
        engine: EngineId,
        project_id: &str,
        cwd: &str,
    ) -> anyhow::Result<Take> {
        // The Overseer's and the team's: no repository.
        if self.project(project_id).is_err() {
            return Ok(Take::All);
        }
        // Its folder read again: a pull may have changed its settings since (ESC-945).
        self.read_shared(project_id, false);
        let p = self.project(project_id)?;
        let dir = Path::new(cwd);
        let take = match (&p.shared.repo_trusted_files, p.shared.repo_untrusted) {
            (_, true) => decide(engine, false, dir),
            // The agent's folder (a ticket's worktree, say) judged on the same fingerprints, for what its harness reads.
            (Some(trusted), false) => decide_changed(
                engine,
                dir,
                &uncovered(trusted, &prints(dir), places(engine)),
            ),
            (None, false) => decide(engine, true, dir),
        }
        .map_err(anyhow::Error::msg)?;
        if take == Take::UserOnly {
            log::info!(
                "{}: started without the settings of its repository ({cwd})",
                engine.as_str()
            );
        }
        Ok(take)
    }
}

// What would run, harness by harness, and the fingerprints the trust holds to (ESC-945).

/// The harnesses whose places Escouade knows, in the order the window lists them, with their name.
const KNOWN: &[(&str, &str, &[&str])] = &[
    ("claude", "Claude Code", CLAUDE),
    ("codex", "Codex", CODEX),
    ("copilot", "Copilot CLI", COPILOT),
    ("cursor", "Cursor", CURSOR),
    ("gemini", "Gemini CLI", GEMINI),
    ("opencode", "OpenCode", OPENCODE),
    ("vibe", "Mistral Vibe", VIBE),
    ("agy", "Antigravity", AGY),
    ("grok", "Grok Build", GROK),
];

/// What the window shows of a harness, at most; the rest is counted (`HarnessRun::more`).
const MAX_ITEMS: usize = 40;
/// A command or an address past this is cut.
const MAX_DETAIL: usize = 300;
/// How deep the folders of settings are walked.
const MAX_DEPTH: usize = 6;
/// Past this, a file is fingerprinted by its first bytes and its length.
const MAX_PRINTED: u64 = 8 * 1024 * 1024;
/// The versions of a file kept trusted, the latest last.
const MAX_VERSIONS: usize = 20;

/// The files of the place `place` of `dir` (the file itself, or those of the folder, walked), as `(path, shown)`:
/// never through a link (a link is given as itself), `node_modules` and `.git` left out. False when `budget` ran out
/// before the end.
fn files_of(dir: &Path, place: &str, budget: &mut usize, out: &mut Vec<(PathBuf, String)>) -> bool {
    let mut stack = vec![(dir.join(place), place.to_string(), 0)];
    while let Some((path, shown, depth)) = stack.pop() {
        if *budget == 0 {
            return false;
        }
        *budget -= 1;
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if !meta.is_dir() {
            out.push((path, shown));
            continue;
        }
        if depth >= MAX_DEPTH {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&path) else {
            continue;
        };
        let mut names: Vec<String> = entries
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n != "node_modules" && n != ".git")
            .collect();
        // Walked in the order of their names: the window lists them so.
        names.sort_unstable_by(|a, b| b.cmp(a));
        for name in names {
            stack.push((path.join(&name), format!("{shown}/{name}"), depth + 1));
        }
    }
    true
}

fn extension(shown: &str) -> String {
    let name = shown
        .rsplit('/')
        .next()
        .unwrap_or(shown)
        .to_ascii_lowercase();
    name.rsplit_once('.')
        .map(|(_, e)| e.to_string())
        .unwrap_or_default()
}

/// A program, by its extension: a script, a plugin's code.
fn is_program(shown: &str) -> bool {
    matches!(
        extension(shown).as_str(),
        "js" | "mjs"
            | "cjs"
            | "ts"
            | "mts"
            | "cts"
            | "jsx"
            | "tsx"
            | "py"
            | "sh"
            | "bash"
            | "zsh"
            | "ps1"
            | "psm1"
            | "bat"
            | "cmd"
            | "exe"
            | "rb"
            | "pl"
            | "lua"
            | "wasm"
    )
}

/// A file of settings, by its name: JSON, TOML, YAML, a `.env`.
fn is_setting(shown: &str) -> bool {
    let name = shown
        .rsplit('/')
        .next()
        .unwrap_or(shown)
        .to_ascii_lowercase();
    name.starts_with(".env")
        || matches!(
            extension(shown).as_str(),
            "json" | "jsonc" | "toml" | "yaml" | "yml"
        )
}

/// What the trust holds to: the files that run or set what runs (settings, programs). Not the instructions (rules,
/// skills, commands written for the agent, which a project's `CLAUDE.md` is too).
fn counts(shown: &str) -> bool {
    is_setting(shown) || is_program(shown)
}

/// `.claude/settings.local.json`, where Claude Code writes itself the permissions the user gives a tool for good.
const CLAUDE_LOCAL: &str = ".claude/settings.local.json";

/// The fingerprint of one file: its bytes (the first `MAX_PRINTED` and its length past them); a link, where it leads.
/// Of `.claude/settings.local.json`, all but its permissions; None when it holds nothing else (Claude Code made it to
/// keep a tool allowed): it runs nothing.
fn print_of(path: &Path, shown: &str) -> Option<String> {
    let mut h = Sha256::new();
    match std::fs::symlink_metadata(path) {
        Ok(m) if m.file_type().is_symlink() => {
            h.update(b"link:");
            h.update(
                std::fs::read_link(path)
                    .map(|t| t.to_string_lossy().into_owned())
                    .unwrap_or_default()
                    .as_bytes(),
            );
        }
        Ok(m) => {
            // Its line endings change nothing of what runs: a checkout may write them either way.
            let bytes = crlf_as_lf(read_head(path, MAX_PRINTED));
            let local = (shown == CLAUDE_LOCAL)
                .then(|| escouade_engines::jsonc::parse(&String::from_utf8_lossy(&bytes)).ok())
                .flatten()
                .map(|n| n.to_value());
            match local {
                Some(Value::Object(mut o)) => {
                    o.remove("permissions");
                    if o.is_empty() {
                        return None;
                    }
                    h.update(Value::Object(o).to_string().as_bytes());
                }
                _ => h.update(&bytes),
            }
            if m.len() > MAX_PRINTED {
                h.update(m.len().to_le_bytes());
            }
        }
        Err(_) => h.update(b"unreadable"),
    }
    Some(hex::encode(h.finalize()))
}

fn read_head(path: &Path, max: u64) -> Vec<u8> {
    use std::io::Read;
    let mut bytes = Vec::new();
    if let Ok(f) = std::fs::File::open(path) {
        let _ = f.take(max).read_to_end(&mut bytes);
    }
    bytes
}

/// The fingerprints of the settings `dir` carries for any harness, by path. A place too big to be walked whole has an
/// entry of its own (`place/…`): nothing vouches for the rest.
pub fn prints(dir: &Path) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let mut budget = MAX_ENTRIES;
    for place in ALL {
        let mut files = Vec::new();
        let whole = files_of(dir, place, &mut budget, &mut files);
        for (path, shown) in files {
            if shown == *place || counts(&shown) {
                if let Some(print) = print_of(&path, &shown) {
                    out.insert(shown, print);
                }
            }
        }
        if !whole {
            out.insert(format!("{place}/…"), "too-many".to_string());
            break;
        }
    }
    out
}

/// One fingerprint of them all, what the window sends back with « Leur faire confiance »: empty when there are none.
pub fn digest(prints: &BTreeMap<String, String>) -> String {
    if prints.is_empty() {
        return String::new();
    }
    let mut h = Sha256::new();
    for (path, print) in prints {
        h.update(path.as_bytes());
        h.update([0]);
        h.update(print.as_bytes());
        h.update(b"\n");
    }
    hex::encode(h.finalize())
}

/// Whether the path `shown` is of one of `places`.
fn under(shown: &str, places: &[&str]) -> bool {
    places.iter().any(|p| {
        shown == *p
            || shown
                .strip_prefix(p)
                .is_some_and(|rest| rest.starts_with('/'))
    })
}

/// The files of `now`, of `places`, whose fingerprint is not among those `trusted`: what changed since the trust. A
/// file gone is not among them: it runs nothing more.
pub fn uncovered(
    trusted: &BTreeMap<String, Vec<String>>,
    now: &BTreeMap<String, String>,
    places: &[&str],
) -> Vec<String> {
    now.iter()
        .filter(|(path, _)| under(path, places))
        .filter(|(path, print)| !trusted.get(*path).is_some_and(|v| v.contains(print)))
        .map(|(path, _)| path.clone())
        .collect()
}

/// `now` added to what is `trusted`: each file keeps the versions trusted before, the latest last.
pub fn trust_prints(trusted: &mut BTreeMap<String, Vec<String>>, now: &BTreeMap<String, String>) {
    for (path, print) in now {
        let versions = trusted.entry(path.clone()).or_default();
        versions.retain(|p| p != print);
        versions.push(print.clone());
        if versions.len() > MAX_VERSIONS {
            versions.remove(0);
        }
    }
}

/// The trust of `shared` held to the fingerprints of its folder `now`: a project trusted without fingerprints (of
/// before) takes them; one whose folder carries a file not trusted loses the trust, and its band comes back. Answers the
/// files changed since the trust, and whether the trust was lost now.
pub fn hold(
    shared: &mut escouade_model::projectfile::ProjectShared,
    now: &BTreeMap<String, String>,
) -> (Vec<String>, bool) {
    match &shared.repo_trusted_files {
        None if !shared.repo_untrusted => {
            let mut trusted = BTreeMap::new();
            trust_prints(&mut trusted, now);
            shared.repo_trusted_files = Some(trusted);
            (Vec::new(), false)
        }
        None => (Vec::new(), false),
        Some(trusted) => {
            let changed = uncovered(trusted, now, ALL);
            let lost = !changed.is_empty() && !shared.repo_untrusted;
            if lost {
                shared.repo_untrusted = true;
                shared.repo_band_dismissed = false;
            }
            (changed, lost)
        }
    }
}

/// What each harness whose places `dir` has would run of them.
pub fn harnesses(dir: &Path) -> Vec<HarnessRun> {
    let mut of_place: BTreeMap<&str, Vec<RunItem>> = BTreeMap::new();
    let mut out = Vec::new();
    for (id, name, places) in KNOWN {
        let files = found(dir, places);
        if files.is_empty() {
            continue;
        }
        let mut items: Vec<RunItem> = Vec::new();
        for place in places
            .iter()
            .copied()
            .filter(|p| files.iter().any(|f| f == p))
        {
            let of = of_place
                .entry(place)
                .or_insert_with(|| items_of_place(dir, place));
            for i in of.iter() {
                if !items.contains(i) {
                    items.push(i.clone());
                }
            }
        }
        let more = items.len().saturating_sub(MAX_ITEMS);
        items.truncate(MAX_ITEMS);
        out.push(HarnessRun {
            engine: id.to_string(),
            name: name.to_string(),
            files,
            items,
            more,
        });
    }
    out
}

fn items_of_place(dir: &Path, place: &str) -> Vec<RunItem> {
    let mut files = Vec::new();
    let mut budget = MAX_ENTRIES;
    files_of(dir, place, &mut budget, &mut files);
    let mut out = Vec::new();
    for (path, shown) in files.into_iter().take(MAX_FILES) {
        items_of_file(&path, &shown, &mut out);
    }
    out
}

fn item(kind: RunKind, name: impl Into<String>, detail: impl Into<String>, file: &str) -> RunItem {
    let mut detail: String = detail.into();
    if detail.chars().count() > MAX_DETAIL {
        detail = detail.chars().take(MAX_DETAIL).collect::<String>() + "…";
    }
    RunItem {
        kind,
        name: name.into(),
        detail,
        file: file.to_string(),
    }
}

fn items_of_file(path: &Path, shown: &str, out: &mut Vec<RunItem>) {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return;
    };
    if !meta.is_file() {
        return;
    }
    if is_program(shown) {
        out.push(item(RunKind::Program, shown, "", shown));
        return;
    }
    if meta.len() > MAX_FILE || !is_setting(shown) {
        return;
    }
    let Ok(text) = std::fs::read_to_string(path) else {
        return;
    };
    let name = shown
        .rsplit('/')
        .next()
        .unwrap_or(shown)
        .to_ascii_lowercase();
    let value = if name.starts_with(".env") {
        for v in env_names(&text) {
            out.push(item(RunKind::Variable, v, "", shown));
        }
        return;
    } else if name.ends_with(".toml") {
        match text.parse::<toml_edit::DocumentMut>() {
            Ok(doc) => toml_table(doc.as_table()),
            Err(_) => return,
        }
    } else if name.ends_with(".json") || name.ends_with(".jsonc") {
        match escouade_engines::jsonc::parse(&text) {
            Ok(n) => n.to_value(),
            Err(_) => return,
        }
    } else {
        return;
    };
    from_value(&value, shown, out);
}

/// The names a `.env` sets.
fn env_names(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| {
            let l = l.strip_prefix("export ").unwrap_or(l);
            let (name, _) = l.split_once('=')?;
            let name = name.trim();
            (!name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
                .then(|| name.to_string())
        })
        .collect()
}

fn toml_value(v: &toml_edit::Value) -> Value {
    use toml_edit::Value as T;
    match v {
        T::String(s) => Value::String(s.value().clone()),
        T::Integer(i) => Value::from(*i.value()),
        T::Float(f) => Value::from(*f.value()),
        T::Boolean(b) => Value::Bool(*b.value()),
        T::Datetime(d) => Value::String(d.value().to_string()),
        T::Array(a) => Value::Array(a.iter().map(toml_value).collect()),
        T::InlineTable(t) => Value::Object(
            t.iter()
                .map(|(k, v)| (k.to_string(), toml_value(v)))
                .collect(),
        ),
    }
}

fn toml_item(i: &toml_edit::Item) -> Value {
    match i {
        toml_edit::Item::None => Value::Null,
        toml_edit::Item::Value(v) => toml_value(v),
        toml_edit::Item::Table(t) => toml_table(t),
        toml_edit::Item::ArrayOfTables(a) => Value::Array(a.iter().map(toml_table).collect()),
    }
}

fn toml_table(t: &toml_edit::Table) -> Value {
    Value::Object(
        t.iter()
            .map(|(k, i)| (k.to_string(), toml_item(i)))
            .collect(),
    )
}

/// A command as written: a string, or a program and its arguments.
fn command_line(v: &Value) -> Option<String> {
    match v {
        Value::String(s) if !s.trim().is_empty() => Some(s.clone()),
        Value::Array(a) if !a.is_empty() => {
            let parts: Vec<&str> = a.iter().filter_map(Value::as_str).collect();
            (parts.len() == a.len()).then(|| parts.join(" "))
        }
        _ => None,
    }
}

fn strings(v: &Value) -> Vec<String> {
    match v {
        Value::String(s) => vec![s.clone()],
        Value::Array(a) => a
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect(),
        _ => Vec::new(),
    }
}

/// What a file of settings sets that runs, or changes what runs.
fn from_value(v: &Value, file: &str, out: &mut Vec<RunItem>) {
    let Some(obj) = v.as_object() else {
        return;
    };
    for (k, val) in obj {
        match k.as_str() {
            "hooks" => hooks(val, file, out),
            "mcpServers" | "mcp_servers" | "servers" | "mcp" | "context_servers" => {
                servers(val, file, out)
            }
            "env" => variables(val, file, out),
            "permissions" => permissions(val, file, out),
            "approval_policy" | "sandbox_mode" | "defaultMode" => {
                if let Some(s) = val.as_str() {
                    out.push(item(RunKind::Permission, k.as_str(), s, file));
                }
            }
            "enabledPlugins" => {
                for (name, on) in val.as_object().into_iter().flatten() {
                    if on.as_bool() != Some(false) {
                        out.push(item(RunKind::Plugin, name.as_str(), "", file));
                    }
                }
            }
            "plugin" | "plugins" => {
                for name in strings(val) {
                    out.push(item(RunKind::Plugin, name, "", file));
                }
            }
            _ => commands("", k, val, file, out, 0),
        }
    }
}

/// The keys under which a hook names its command (Copilot CLI's give one per shell).
const COMMAND_KEYS: &[&str] = &[
    "command",
    "bash",
    "powershell",
    "sh",
    "cmd",
    "windows",
    "linux",
    "osx",
    "macos",
];

fn hooks(val: &Value, file: &str, out: &mut Vec<RunItem>) {
    match val {
        Value::Object(events) => {
            for (event, spec) in events {
                let mut found = Vec::new();
                collect_commands(spec, &mut found, 0);
                for c in found {
                    out.push(item(RunKind::Hook, event.as_str(), c, file));
                }
            }
        }
        Value::Array(list) => {
            for spec in list {
                let event = spec
                    .get("event")
                    .and_then(Value::as_str)
                    .unwrap_or("hooks")
                    .to_string();
                let mut found = Vec::new();
                collect_commands(spec, &mut found, 0);
                for c in found {
                    out.push(item(RunKind::Hook, event.as_str(), c, file));
                }
            }
        }
        _ => {}
    }
}

fn collect_commands(v: &Value, out: &mut Vec<String>, depth: usize) {
    if depth > MAX_DEPTH {
        return;
    }
    match v {
        Value::Object(o) => {
            for (k, x) in o {
                match command_line(x) {
                    Some(c) if COMMAND_KEYS.contains(&k.as_str()) => out.push(c),
                    _ => collect_commands(x, out, depth + 1),
                }
            }
        }
        Value::Array(a) => a.iter().for_each(|x| collect_commands(x, out, depth + 1)),
        _ => {}
    }
}

fn servers(val: &Value, file: &str, out: &mut Vec<RunItem>) {
    let detail = |spec: &Value| -> String {
        if let Some(c) = command_line(&spec["command"]) {
            let args = strings(&spec["args"]);
            return std::iter::once(c).chain(args).collect::<Vec<_>>().join(" ");
        }
        ["url", "httpUrl", "serverUrl", "uri"]
            .iter()
            .find_map(|k| spec[*k].as_str())
            .unwrap_or_default()
            .to_string()
    };
    match val {
        Value::Object(o) => {
            for (name, spec) in o {
                out.push(item(RunKind::Server, name.as_str(), detail(spec), file));
            }
        }
        Value::Array(a) => {
            for spec in a {
                let name = spec["name"].as_str().unwrap_or("?");
                out.push(item(RunKind::Server, name, detail(spec), file));
            }
        }
        _ => {}
    }
}

fn variables(val: &Value, file: &str, out: &mut Vec<RunItem>) {
    for name in val.as_object().into_iter().flatten().map(|(k, _)| k) {
        out.push(item(RunKind::Variable, name.as_str(), "", file));
    }
}

fn permissions(val: &Value, file: &str, out: &mut Vec<RunItem>) {
    for key in ["allow", "additionalDirectories"] {
        let list = strings(&val[key]);
        if !list.is_empty() {
            out.push(item(RunKind::Permission, key, list.join(", "), file));
        }
    }
    if let Some(mode) = val["defaultMode"].as_str() {
        out.push(item(RunKind::Permission, "defaultMode", mode, file));
    }
}

/// The other commands a file of settings names, at any depth: a key `command` (named after what holds it), one ending
/// in `Command` or `Helper`, Codex's `notify`; and the variables of Codex's `shell_environment_policy.set`.
fn commands(path: &str, key: &str, val: &Value, file: &str, out: &mut Vec<RunItem>, depth: usize) {
    let here = if path.is_empty() {
        key.to_string()
    } else {
        format!("{path}.{key}")
    };
    let is_command = key == "command"
        || key == "notify"
        || key.ends_with("Command")
        || key.ends_with("_command")
        || key.ends_with("Helper")
        || matches!(key, "awsAuthRefresh" | "awsCredentialExport");
    if is_command {
        if let Some(c) = command_line(val) {
            let name = if key == "command" && !path.is_empty() {
                path
            } else {
                here.as_str()
            };
            out.push(item(RunKind::Command, name, c, file));
            return;
        }
    }
    if key == "set" && path.ends_with("shell_environment_policy") {
        variables(val, file, out);
        return;
    }
    if depth >= MAX_DEPTH {
        return;
    }
    match val {
        Value::Object(o) => {
            for (k, x) in o {
                commands(&here, k, x, file, out, depth + 1);
            }
        }
        Value::Array(a) => {
            for x in a.iter().filter_map(Value::as_object) {
                for (k, y) in x {
                    commands(&here, k, y, file, out, depth + 1);
                }
            }
        }
        _ => {}
    }
}

fn crlf_as_lf(bytes: Vec<u8>) -> Vec<u8> {
    if !bytes.windows(2).any(|w| w == b"\r\n") {
        return bytes;
    }
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\r' && bytes.get(i + 1) == Some(&b'\n') {
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    out
}
