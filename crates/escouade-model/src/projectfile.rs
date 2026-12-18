//! What a project keeps of its `.escouade.yml` (`projectfile`, ESC-190): the keys set on this machine, the commands
//! trusted, and the file as last read.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Something of the file that was left out, or that the user should know.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Warning {
    /// From 1; none when it is the whole file's.
    pub line: Option<u32>,
    pub text: String,
}

/// Commands of the file the user has not trusted yet: inactive until then.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Pending {
    /// Their fingerprint: what « Faire confiance à ces commandes » trusts, no other.
    pub hash: String,
    /// By key (`worktrees.setup`, `launch`…), as the file writes them.
    pub commands: BTreeMap<String, Value>,
}

/// The file as the project last read it (never saved: read again at each start).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct SharedFile {
    /// The keys it sets.
    pub keys: Vec<String>,
    /// What the window says of each key (`get`): those kept on this machine show their file's value.
    pub values: BTreeMap<String, Value>,
    pub warnings: Vec<Warning>,
    /// Why it could not be read at all.
    pub error: Option<Warning>,
    pub version: u32,
    pub pending: Option<Pending>,
}

/// A project's own record of its file: saved with it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ProjectShared {
    /// The keys of the file set otherwise on this machine: their own value goes first.
    pub local: Vec<String>,
    /// The fingerprint of the file's commands the user trusted (`Pending::hash`).
    pub trusted: String,
    /// The file as last read: None while the project has none.
    #[serde(skip_deserializing)]
    pub file: Option<SharedFile>,
    /// The fingerprint of the text last read ("" for no file): a file the same is not read again.
    #[serde(skip)]
    pub seen: Option<String>,
    /// The team the file says the project belongs to (its key `team`, TS-7), as checked here: what the band of the
    /// invitation shows. Never saved: read again with the file.
    #[serde(skip_deserializing, skip_serializing_if = "Option::is_none")]
    pub team: Option<TeamHint>,
    /// « Ne plus proposer pour ce projet »: the fingerprint of the team the band named (its server and its id). A file
    /// that names another team shows the band again.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub team_dismissed: Option<String>,
    /// What the project's team sets on its plugins (TS-13, ESC-532): the keys `plugins.<id>.<key>` of its file, as the
    /// page Plugins of the project marks them. Never saved: read again with the file.
    #[serde(skip_deserializing, skip_serializing_if = "Option::is_none")]
    pub team_plugins: Option<TeamPlugins>,
    /// What the project's team says of its parts (ESC-658): the keys `parts.<id>` of its file, `enforced` before this
    /// device, `defaults` after the repository (`crate::parts::state`). Never saved: read again with the file.
    #[serde(skip_deserializing, skip_serializing_if = "Option::is_none")]
    pub team_parts: Option<TeamPlugins>,
    /// The settings its repository gives the harnesses (hooks, MCP servers, variables, permissions) wait for the user's
    /// trust (ESC-933): its agents start without them, and the mode and harness of its file are left out. False for a
    /// project of before (it had them already), one Escouade made empty, and once the user trusts them. A boolean, never
    /// written when false: the versions of before ignore it, and read the state as it was.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub repo_untrusted: bool,
    /// « Plus tard » on the band that asks for that trust: the band is not shown again (the choice stays in
    /// Réglages › Projets › Équipe).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub repo_band_dismissed: bool,
    /// What of those settings its folder carries now, by path (`.claude/settings.json`, `.mcp.json`…), and the address of
    /// an API they would set: what the band and the settings say. Never read back: read again with the file.
    #[serde(skip_deserializing, skip_serializing_if = "Option::is_none")]
    pub repo_settings: Option<RepoSettings>,
    /// What the trust was given to (ESC-945): the fingerprints of those files, by path, each version the user trusted. A
    /// file the folder carries with a fingerprint not among them asks for the trust again (a `git pull` that changed a
    /// hook, say); a file gone asks for nothing. None for a project of before, or one whose trust was taken back: the
    /// fingerprints of its folder are taken at its next reading, when it is trusted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repo_trusted_files: Option<BTreeMap<String, Vec<String>>>,
}

/// The settings a project's repository gives the harnesses (ESC-933), as found in its folder.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct RepoSettings {
    /// Their paths, relative to the folder, `/` between their parts.
    pub files: Vec<String>,
    /// The keys of its `.escouade.yml` left out until the trust (`board.mode`, `agents.engine`).
    pub held_keys: Vec<String>,
    /// A setting that would change the address of the API (`ANTHROPIC_BASE_URL`…), as `file: NAME`: never taken.
    pub api_address: Option<String>,
    /// The fingerprint of those files as read (ESC-945): what « Leur faire confiance » sends back, refused when the
    /// folder changed since.
    pub fingerprint: String,
    /// The files whose fingerprint is not among those trusted (ESC-945): changed since the trust, asked again.
    pub changed: Vec<String>,
    /// What would run, harness by harness (ESC-945): the commands of the hooks, the servers, the variables.
    pub harnesses: Vec<HarnessRun>,
}

/// What a harness would run of the settings its repository gives it (ESC-945).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct HarnessRun {
    /// Its id (`claude`, `gemini`…).
    pub engine: String,
    /// Its name, as the window says it.
    pub name: String,
    /// The files of the repository it reads, as `RepoSettings::files` says them.
    pub files: Vec<String>,
    /// What they set that would run, or would change what runs.
    pub items: Vec<RunItem>,
    /// How many more were left out of `items`, past what the window shows.
    pub more: usize,
}

/// One thing a harness would run, or that would change what runs (ESC-945).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct RunItem {
    pub kind: RunKind,
    /// The event of a hook, the name of a server, of a variable, the key of a command; for a program, its path.
    pub name: String,
    /// The command as written (its arguments after it), the address of a server; empty for a variable (its value is
    /// not shown: it may be a secret of the machine).
    pub detail: String,
    /// The file it is set in.
    pub file: String,
}

/// What a `RunItem` is.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum RunKind {
    /// A command run on an event of the harness (`SessionStart`…).
    #[default]
    Hook,
    /// An MCP server, started by the harness or reached at an address.
    Server,
    /// A variable of the harness's environment.
    Variable,
    /// Another command the settings name (`apiKeyHelper`, `statusLine`, `notify`, a formatter…).
    Command,
    /// A plugin the settings enable.
    Plugin,
    /// A program of a folder of settings (a script, a plugin's code).
    Program,
    /// Permissions given to the agent's tools.
    Permission,
}

/// The keys `plugins.<id>.<key>` a team's file sets on its projects (TS-13, ESC-532), by their whole key: `defaults`
/// recommends (rank 2, under the repository's file and this machine), `enforced` imposes (rank 5, over them). Judged
/// against each plugin's manifest where they are read: a secret, a profile, a value imported, what is kept off the files
/// (`repo: false`), a key unknown or of a wrong type is said and ignored.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct TeamPlugins {
    /// The team's name, as the lock says it.
    pub team: String,
    pub defaults: BTreeMap<String, Value>,
    pub enforced: BTreeMap<String, Value>,
}

/// The key `team` of a repository's `.escouade.yml` (TS-7): where the project's team is, nothing secret. It comes from
/// the repository, so nothing of it is trusted: its name is cleaned, its address checked, and nothing goes to that
/// address before the user's gesture.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct TeamHint {
    /// The server's base (`https://team.acme.fr`), and its host as the band names it (`team.acme.fr`).
    pub server: String,
    pub host: String,
    /// The team's id (hex, 32 digits).
    pub team: String,
    /// The id of the project in the team's list (hex), when the file gives one.
    pub project: Option<String>,
    /// The team's name, as the file says it (cleaned: no control or direction character, 60 characters at most).
    pub name: String,
    /// The fingerprint the band's « Ne plus proposer » keeps.
    pub fingerprint: String,
}
