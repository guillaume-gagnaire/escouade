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

use std::path::Path;
use std::sync::Arc;

use crate::model::EngineId;
use crate::projectfile::RepoSettings;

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

/// The settings the project's folder `dir` carries for any harness, and the address of an API they would set: read off
/// the projects' lock.
pub fn of_folder(dir: &Path) -> RepoSettings {
    let files = found(dir, ALL);
    let api_address = api_address(dir, &files);
    RepoSettings {
        files,
        held_keys: Vec::new(),
        api_address,
    }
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
        let Ok(p) = self.project(project_id) else {
            return Ok(Take::All);
        };
        if p.shared.repo_untrusted {
            self.read_shared(project_id, false);
        }
        let take =
            decide(engine, !p.shared.repo_untrusted, Path::new(cwd)).map_err(anyhow::Error::msg)?;
        if take == Take::UserOnly {
            log::info!(
                "{}: started without the settings of its repository ({cwd})",
                engine.as_str()
            );
        }
        Ok(take)
    }
}
