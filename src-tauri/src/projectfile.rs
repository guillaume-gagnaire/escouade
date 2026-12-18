//! `.escouade.yml` (ESC-146): the settings of a project its team shares through its repository,
//! read when the project opens and whenever the file changes, written by « Exporter vers
//! .escouade.yml ».
//!
//! Its format is versioned (`version`, `VERSION` today): a file of an older version is migrated
//! (`MIGRATIONS`) before the reader of the current one reads it; one of a newer version is read as
//! well as this one can. A key it does not know, a value it cannot take, are told (`Warning`) and
//! left out, the rest of the file read all the same. `KEYS` is the one list of what it holds: the
//! reader, the writer, what applies it to a project and the JSON schema (`schema`) all go by it.
//!
//! Nothing personal and nothing of one machine is in it: no name, color, account (nor the accounts
//! reserved to a private project), Remote Control, agents in parallel, autopilot, ticket key, absolute
//! path or token (ESC-163). « Projet privé » is (`private`): the repository is sensitive for all;
//! but the file may make a project private, never public again. Its commands (`Key::command`) run
//! nowhere until the user trusts them, their fingerprint kept (`ProjectShared::trusted`) and asked
//! for again when they change.

use std::collections::BTreeMap;
use std::str::FromStr;

// What a project keeps of its file, in `escouade-model` (docs/CRATES.md).
pub use escouade_model::projectfile::{
    HarnessRun, Pending, RepoSettings, RunItem, RunKind, SharedFile, TeamHint, Warning,
};

use anyhow::{bail, Result};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use yaml_edit::{
    CoreScalarType, Document, Mapping, ScalarStyle, ScalarType, ScalarValue, Sequence, YamlNode,
};

use crate::model::{
    CommitMode, EngineId, FetchMode, Project, RunCommand, RunOpen, WorktreeBase, WorktreeStep,
    FETCH_EVERY_MAX, FETCH_EVERY_MIN, FETCH_TIMEOUT_MAX, FETCH_TIMEOUT_MIN,
};

pub const FILE: &str = ".escouade.yml";
/// The version this app writes, and reads without migrating.
pub const VERSION: u32 = 1;
/// Where the site serves the schema (`schemas/escouade.schema.json` of the repository).
pub const SCHEMA_URL: &str = "https://escouade.dev/schemas/escouade.schema.json";

/// What a key's value is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Bool,
    Text,
    Enum(&'static [&'static str]),
    /// Texts (a single one stands for a list of one).
    List,
    /// Worktree steps: `command`, and `shell`, `cwd` if need be (a text alone is the command).
    Steps,
    /// Launch commands: `name`, `command`, and `shell`, `cwd` if need be.
    Launch,
    /// A folder relative to the repository.
    Dir,
    /// The start of a branch name.
    Prefix,
    /// Plugins' ids in the store (`dev.exemple.slack`; a single one stands for a list of one).
    PluginIds,
    /// The extensions of the editor allowed (ESC-481): VS Code's `extensions.allowed`, a mapping of `"*"`, a publisher or
    /// an extension to `true`, `false`, `stable` or a list of versions.
    ExtensionRules,
    /// A whole number, 0 (the general setting's) or from `.1` to `.2`: one out of them is brought
    /// back to its bound, and the file is told so (ESC-561).
    Range(u32, u32),
    /// Hosts of a private network, each `host:port` (`[fd00::5]:22` for an IPv6), put in shape (RP-5, ESC-601): one
    /// that is no host is told and left out.
    Hosts,
    /// A page of the repository (`pages.custom`, AP-7): an `.html` document by its path relative to
    /// it, which never leaves it (no absolute path, no `..`).
    Page,
}

/// A setting of the file.
#[derive(Debug, Clone, Copy)]
pub struct Key {
    /// Its place in the file, its groups joined by dots (`board.merge_strategy`).
    pub path: &'static str,
    pub kind: Kind,
    /// A command something runs: inactive until the user trusts it.
    pub command: bool,
    /// The file's alone (`plugins.*`): no field of the project holds it, so it is read, never
    /// applied to the project nor exported from it.
    pub file_only: bool,
    /// What the schema says of it.
    #[cfg_attr(not(test), allow(dead_code))]
    pub about: &'static str,
}

const fn key(path: &'static str, kind: Kind, about: &'static str) -> Key {
    Key {
        path,
        kind,
        command: false,
        file_only: false,
        about,
    }
}

const fn command(path: &'static str, kind: Kind, about: &'static str) -> Key {
    Key {
        path,
        kind,
        command: true,
        file_only: false,
        about,
    }
}

const fn file_key(path: &'static str, kind: Kind, about: &'static str) -> Key {
    Key {
        path,
        kind,
        command: false,
        file_only: true,
        about,
    }
}

/// The team's group (TS-7): `team.server`, `team.id`, `team.project`, `team.name`. The file's alone: written at the
/// attachment to a team, read at the opening (the band of the invitation, `team_hint`).
pub const TEAM: &str = "team";

/// The plugins' group (PLG-14): `plugins.recommended`, and each plugin's settings under its id.
pub const PLUGINS: &str = "plugins";
/// The plugins the project proposes.
pub const RECOMMENDED: &str = "plugins.recommended";
/// The extensions of the editor allowed (ESC-481).
pub const EXTENSIONS_ALLOWED: &str = "editor.extensions_allowed";
/// The hosts of a private network the project proposes it reaches (RP-5, ESC-601, R5): the file's alone, never applied
/// by itself. On a server, the user accepts them by their fingerprint (`network_fingerprint`) in Réglages du projet ›
/// Réseau privé, each within a connector's ceiling; a team's file may impose them. No MCP tool reads nor writes them.
pub const NETWORK_HOSTS: &str = "private_network.hosts";

/// Whether `path` is the file's alone (`plugins.*`): no field of the project holds it.
pub fn file_only(path: &str) -> bool {
    matches!(
        path.split('.').next(),
        Some(PLUGINS | crate::lsp::FILE_GROUP | TEAM)
    ) || key_of(path).is_some_and(|k| k.file_only)
}

/// The settings the file gives the plugin `id` (`plugins.<id>`), as read; none when it gives none.
pub fn plugin_settings<'a>(
    values: &'a BTreeMap<String, Value>,
    id: &str,
) -> Option<&'a Map<String, Value>> {
    values
        .get(&format!("{PLUGINS}.{id}"))
        .and_then(Value::as_object)
}

pub const ENGINES: &[&str] = &["claude", "codex", "copilot", "opencode"];
/// The efforts of the tickets' agents (the window's `EFFORTS`); empty: the account's.
pub const EFFORTS: &[&str] = &["", "low", "medium", "high", "xhigh", "max"];
/// The modes of the tickets' agents the file may set; empty: the account's. Not
/// `bypassPermissions`: a repository does not lift the permissions of whoever opens it.
pub const MODES: &[&str] = &["", "auto", "default", "plan", "acceptEdits"];
/// The mode the file never carries.
const BYPASS: &str = "bypassPermissions";
/// « Projet privé »: the file may turn it on, never off.
pub const PRIVATE: &str = "private";
const MODE: &str = "board.mode";
/// « Page à soi » the repository proposes (AP-7).
pub const CUSTOM_PAGE: &str = "pages.custom";
/// « Pas de workflow pour ce projet » (ESC-309) when false.
pub const WORKFLOWS: &str = "workflows.enabled";
/// « Valider les souvenirs des agents » (TS-10, C14-B) when true (the default).
pub const MEMORY_REVIEW: &str = "memory.review";

/// The keys of a setting Escouade no longer has (the index of the code's symbols, retired by
/// ESC-310; the spec's rule of a ticket and the docs' own settings, by ESC-844; the project's part of
/// the Docs, by ESC-848): a file that still sets one is read all the same, the key left out with no
/// warning, said once in the log, and left in the file as it is. A dotted one is a key of a group
/// (`board.spec_rule`).
pub const RETIRED: &[&str] = &[
    "code_index",
    "codeIndex",
    "spec_rule",
    "specRule",
    "docs",
    "board.spec_rule",
    "board.specRule",
    "parts.docs",
];

/// Every setting of version 1, in the order the file is written.
pub const KEYS: &[Key] = &[
    key(
        "agents.engine",
        Kind::Enum(ENGINES),
        "The harness the project's new agents and tickets run on.",
    ),
    key(
        PRIVATE,
        Kind::Bool,
        "« Projet privé »: the agents of the other projects do not know it, nor read its files. The accounts reserved to it stay each machine's. A project private on a machine stays so when the file says false.",
    ),
    key(
        "worktrees.per_agent",
        Kind::Bool,
        "Each new agent works in a worktree of its own.",
    ),
    key(
        "worktrees.at_first_message",
        Kind::Bool,
        "A new agent's worktree is made at its first message, its branch and its folder under the name it is given then (true when absent).",
    ),
    key(
        "worktrees.base",
        Kind::Text,
        "The branch a new agent's worktree starts from, its base: head (the branch the project's folder is on, when absent), target (the board's target branch) or a branch's name (local, or remote such as origin/main: through the local branch that tracks it). A branch named head or target is written refs/heads/<name>.",
    ),
    key(
        "worktrees.dir",
        Kind::Dir,
        "Where the worktrees go, relative to the repository (empty: .claude/worktrees).",
    ),
    key(
        "worktrees.copy",
        Kind::List,
        "Untracked files copied into every new worktree (glob patterns).",
    ),
    command(
        "worktrees.setup",
        Kind::Steps,
        "Run in every new worktree before its agent starts. Needs the user's approval.",
    ),
    command(
        "worktrees.teardown",
        Kind::Steps,
        "Run in a worktree before it is removed. Needs the user's approval.",
    ),
    command(
        "launch",
        Kind::Launch,
        "The commands that launch the project (« Lancement »). Need the user's approval.",
    ),
    key(
        "git.agent_branch_prefix",
        Kind::Prefix,
        "A new agent's branch is <prefix><name>.",
    ),
    key(
        "git.ticket_branch_prefix",
        Kind::Prefix,
        "A ticket's branch is <prefix><key>.",
    ),
    key(
        "git.commit_mode",
        Kind::Enum(&["agent", "direct"]),
        "Who writes the commits asked from the files panel: the agent, or the app with a proposed message.",
    ),
    key(
        "git.auto_fetch",
        Kind::Enum(&["default", "always", "never"]),
        "« Récupérer automatiquement (git fetch) » for the project: default (as each machine's general setting, when absent), always or never.",
    ),
    key(
        "git.fetch_every",
        Kind::Range(FETCH_EVERY_MIN, FETCH_EVERY_MAX),
        "Minutes between two background fetches of the project, 1 to 1440 (0 or absent: each machine's general setting).",
    ),
    key(
        "git.fetch_timeout",
        Kind::Range(FETCH_TIMEOUT_MIN, FETCH_TIMEOUT_MAX),
        "Seconds a background fetch of the project may take before it is stopped, 30 to 1800 (0 or absent: each machine's general setting).",
    ),
    key(
        "git.conventional_commits",
        Kind::Bool,
        "Commit messages in the Conventional Commits form.",
    ),
    key(
        "board.on_approve",
        Kind::Enum(&["merge", "pr", "push", "keep"]),
        "What approving a ticket does with its branch.",
    ),
    key(
        "board.target_branch",
        Kind::Text,
        "Where tickets merge: the base of their branch and of their pull request.",
    ),
    key(
        "board.merge_strategy",
        Kind::Enum(&["merge", "squash", "rebase"]),
        "How a ticket's branch merges.",
    ),
    key("board.draft_pr", Kind::Bool, "Pull requests open as drafts."),
    command(
        "board.test_command",
        Kind::Text,
        "The project's tests. Needs the user's approval.",
    ),
    key(
        "board.tests_before_approve",
        Kind::Bool,
        "The tests run again before a ticket is approved.",
    ),
    key(
        "board.on_conflict",
        Kind::Enum(&["ask", "agent", "abort"]),
        "What a merge conflict does: ask, have the agent resolve it, or give up.",
    ),
    key(
        "board.remove_worktree",
        Kind::Bool,
        "A ticket's worktree is removed once it is done.",
    ),
    key(
        "board.model",
        Kind::Text,
        "The model of the tickets' agents, as the harness names it (empty: the account's).",
    ),
    key(
        "board.effort",
        Kind::Enum(EFFORTS),
        "The effort of the tickets' agents (empty: the account's).",
    ),
    key(
        MODE,
        Kind::Enum(MODES),
        "The permission mode of the tickets' agents (empty: the account's). Never bypassPermissions: that one is set on each machine.",
    ),
    key(
        WORKFLOWS,
        Kind::Bool,
        "The project has workflows (true when absent). false: « Pas de workflow pour ce projet », Escouade neither reads nor writes its workflows (.escouade/workflows/ left as it is) and follows its agents in none.",
    ),
    key(
        MEMORY_REVIEW,
        Kind::Bool,
        "In a project of a team: a memory an agent writes is born proposed, read by the agents of its author alone, and becomes the team's once a human accepts it (true when absent). A team may impose it (enforced of its .escouade.yml).",
    ),
    file_key(
        "parts.memory",
        Kind::Bool,
        "The project's shared memory: false proposes it off, true on (on when absent). A default alone: what a device chose goes first. Off, its MCP tools and what agents are told of it go for this project; .escouade/memory/ stays as it is.",
    ),
    file_key(
        "parts.kanban",
        Kind::Bool,
        "The project's Kanban (tickets, autopilot, workflows): false proposes it off, true on (on when absent). A default alone: what a device chose goes first. Off, the project has agents alone: its tab, its MCP tools, its autopilot and its workflows go; its tickets stay.",
    ),
    file_key(
        "parts.launch",
        Kind::Bool,
        "The project's launch and browsers (launch commands, their pages, the browsers): false proposes them off, true on (on when absent). A default alone: what a device chose goes first. Off, its launch buttons, pages and probes go for this project; the commands stay.",
    ),
    file_key(
        "team.server",
        Kind::Text,
        "The address of the server of the project's team (https). Nothing secret: a device of the team attaches the project by its member's gesture; any other device is offered to ask for an invitation, and never reaches this address by itself.",
    ),
    file_key(
        "team.id",
        Kind::Text,
        "The team's id on its server (32 hexadecimal digits).",
    ),
    file_key(
        "team.project",
        Kind::Text,
        "The project's id in the team's list of projects (32 hexadecimal digits), when it is in the list.",
    ),
    file_key(
        "team.name",
        Kind::Text,
        "The team's name, as the band of the invitation shows it, said to come from the repository.",
    ),
    command(
        CUSTOM_PAGE,
        Kind::Page,
        "« Page à soi »: the project's own page for show_page(template: \"custom\"), an .html document by its path relative to the repository (never out of it). Needs the user's approval, with the commands; a page chosen on a machine comes first there.",
    ),
    file_key(
        RECOMMENDED,
        Kind::PluginIds,
        "The plugins the project proposes, by their id in the store (store.escouade.dev). Escouade names those not installed in Settings › Project, each with its page in the store: it never installs nor turns on anything by itself. A plugin's own settings go under plugins.<id>, never a secret.",
    ),
    file_key(
        NETWORK_HOSTS,
        Kind::Hosts,
        "The hosts of a private network the project needs, each host:port (gitlab.acme.internal:22), when its agents run on an Escouade server with a connector (escouade-connector). A proposal alone: nothing is reached until the user accepts this list on the server (Settings › Project › Private network), accepted again when it changes; each host must be within a connector's ceiling, which only the company's IT department widens. A team may impose it (enforced of its .escouade.yml). No agent reads nor writes it.",
    ),
    file_key(
        EXTENSIONS_ALLOWED,
        Kind::ExtensionRules,
        "The extensions of the editor allowed in this project, as VS Code's extensions.allowed: \"*\" (quoted: all), a publisher of Open VSX or an extension (publisher.name), each true, false, stable (no pre-release) or a list of its versions. The most precise key says it; a mapping that names anything allows only what it names. It adds to the settings' list, the team's and the managed device's: an extension must be allowed by each, or it is not downloaded.",
    ),
];

pub fn key_of(path: &str) -> Option<&'static Key> {
    KEYS.iter().find(|k| k.path == path)
}

/// The groups of the file (`worktrees`…), in their order.
fn groups() -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    for k in KEYS {
        let g = k.path.split('.').next().unwrap_or(k.path);
        if !out.contains(&g) {
            out.push(g);
        }
    }
    // The language servers' (ESC-446): no key of `KEYS`, the file's alone.
    out.push(crate::lsp::FILE_GROUP);
    out
}

fn warn(line: Option<u32>, text: String) -> Warning {
    Warning { line, text }
}

/// The file as read: the value of each key it sets (as `get` gives it from a project).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Read {
    pub values: BTreeMap<String, Value>,
    pub warnings: Vec<Warning>,
    /// Its `version`, as written (1 when it has none or one that cannot be read).
    pub version: u32,
}

/// A node of the file, with the line it starts on: what the migrations and the reader walk.
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub line: u32,
    pub v: N,
}

#[derive(Debug, Clone, PartialEq)]
pub enum N {
    Scalar {
        text: String,
        quoted: bool,
        null: bool,
    },
    Map(Vec<(String, u32, Node)>),
    Seq(Vec<Node>),
    /// An alias or a tagged node: not read.
    Other,
}

impl Node {
    fn get(&self, key: &str) -> Option<&Node> {
        match &self.v {
            N::Map(entries) => entries.iter().find(|(k, _, _)| k == key).map(|(_, _, n)| n),
            _ => None,
        }
    }
}

/// Where each line of `text` starts: `\n`, `\r` and `\r\n` end a line, as in yaml-edit.
fn line_starts(text: &str) -> Vec<usize> {
    let b = text.as_bytes();
    let mut starts = vec![0];
    for (i, &c) in b.iter().enumerate() {
        if c == b'\n' || (c == b'\r' && b.get(i + 1) != Some(&b'\n')) {
            starts.push(i + 1);
        }
    }
    starts
}

/// The 1-based line `node` starts on. Not yaml-edit's `start_position`: it rebuilds the line table
/// of the whole text at every call, which made reading a file quadratic in its size.
fn line_at(starts: &[usize], node: &YamlNode) -> u32 {
    let at = match node {
        YamlNode::Scalar(s) => s.byte_range().start,
        YamlNode::Mapping(m) => m.byte_range().start,
        YamlNode::Sequence(s) => s.byte_range().start,
        _ => return 0,
    } as usize;
    starts.partition_point(|&s| s <= at) as u32
}

pub(crate) fn node_of(text: &str, node: &YamlNode) -> Node {
    walk(&line_starts(text), node)
}

fn walk(starts: &[usize], node: &YamlNode) -> Node {
    let line = line_at(starts, node);
    let v = match node {
        YamlNode::Scalar(s) => N::Scalar {
            text: s.as_string(),
            quoted: s.is_quoted(),
            null: s.is_null(),
        },
        YamlNode::Mapping(m) => N::Map(
            m.iter()
                .map(|(k, v)| {
                    let name = k.as_scalar().map(|s| s.as_string()).unwrap_or_default();
                    (name, line_at(starts, &k), walk(starts, &v))
                })
                .collect(),
        ),
        YamlNode::Sequence(s) => N::Seq(s.values().map(|v| walk(starts, &v)).collect()),
        _ => N::Other,
    };
    Node { line, v }
}

/// Parses the file: its tree, or why it cannot be read at all (its YAML, or no mapping at its top).
pub fn tree(text: &str) -> Result<Node, Warning> {
    let doc = Document::from_str(text).map_err(|e| match e {
        yaml_edit::YamlError::Parse { message, line, .. } => warn(
            line.map(|l| l as u32),
            tr!(
                "{FILE} illisible : {message}",
                "{FILE} can’t be read: {message}"
            ),
        ),
        other => warn(
            None,
            tr!(
                "{FILE} illisible : {other}",
                "{FILE} can’t be read: {other}"
            ),
        ),
    })?;
    if text.trim().is_empty() {
        return Ok(Node {
            line: 1,
            v: N::Map(Vec::new()),
        });
    }
    match doc.as_mapping() {
        Some(m) => Ok(node_of(text, &YamlNode::Mapping(m))),
        None => Err(warn(
            Some(1),
            tr!(
                "{FILE} doit être une suite de clés (version: 1…)",
                "{FILE} must be a set of keys (version: 1…)"
            ),
        )),
    }
}

/// A migration takes the tree of a version to the next one, telling what it changed if need be.
pub type Migration = fn(&mut Node, &mut Vec<Warning>);

/// `MIGRATIONS[i]` takes version `i + 1` to version `i + 2`. None yet: version 1 is the first.
pub const MIGRATIONS: &[Migration] = &[];

/// Takes the tree of version `from` to the last version `steps` knows (`steps[i]`: from `i + 1`).
pub fn migrate(tree: &mut Node, from: u32, steps: &[Migration], warnings: &mut Vec<Warning>) {
    for step in steps.iter().skip(from.saturating_sub(1) as usize) {
        step(tree, warnings);
    }
}

/// Reads the file: each key it sets that this app knows, migrated from its version first. An
/// error only when nothing of it can be read.
pub fn read(text: &str) -> Result<Read, Warning> {
    let mut t = tree(text)?;
    let mut warnings = Vec::new();
    let version = match t.get("version") {
        None => {
            warnings.push(warn(
                None,
                tr!(
                    "pas de clé « version » : lu comme la version {VERSION}",
                    "no “version” key: read as version {VERSION}"
                ),
            ));
            VERSION
        }
        Some(n) => match &n.v {
            N::Scalar {
                text,
                quoted: false,
                ..
            } if text.parse::<u32>().is_ok_and(|v| v >= 1) => text.parse().unwrap_or(VERSION),
            _ => {
                warnings.push(warn(
                    Some(n.line),
                    tr!(
                        "« version » doit être un entier (1…) : lu comme la version {VERSION}",
                        "“version” must be a whole number (1…): read as version {VERSION}"
                    ),
                ));
                VERSION
            }
        },
    };
    if version > VERSION {
        warnings.push(warn(
            t.get("version").map(|n| n.line),
            tr!(
                "fait pour une version plus récente d'Escouade (version {version} du fichier, {VERSION} connue ici) : lu au mieux",
                "made for a newer version of Escouade (file version {version}, {VERSION} known here): read as well as possible"
            ),
        ));
    }
    migrate(&mut t, version, MIGRATIONS, &mut warnings);
    let mut values = BTreeMap::new();
    read_v1(&t, &mut values, &mut warnings);
    Ok(Read {
        values,
        warnings,
        version,
    })
}

/// The reader of version 1: every key of `KEYS`, the others told.
fn read_v1(t: &Node, values: &mut BTreeMap<String, Value>, warnings: &mut Vec<Warning>) {
    let N::Map(entries) = &t.v else { return };
    let top: Vec<&str> = groups();
    let mut legacy = None;
    for (name, line, node) in entries {
        if name == "version" {
            continue;
        }
        if let Some(k) = key_of(name) {
            take(k, node, values, warnings);
            continue;
        }
        if RETIRED.contains(&name.as_str()) {
            static TOLD: std::sync::Once = std::sync::Once::new();
            TOLD.call_once(|| {
                log::info!("{FILE}: {name} is the key of a retired setting, ignored")
            });
            continue;
        }
        if !top.contains(&name.as_str()) {
            warnings.push(unknown(name, *line, &top));
            continue;
        }
        let N::Map(inner) = &node.v else {
            if !matches!(node.v, N::Scalar { null: true, .. }) {
                warnings.push(warn(
                    Some(node.line),
                    tr!(
                        "« {name} » doit regrouper des clés : ignoré",
                        "“{name}” must hold keys: ignored"
                    ),
                ));
            }
            continue;
        };
        let names: Vec<&str> = KEYS
            .iter()
            .filter_map(|k| k.path.strip_prefix(&format!("{name}.")))
            .collect();
        for (sub, line, node) in inner {
            let path = format!("{name}.{sub}");
            match key_of(&path) {
                Some(k) => take(k, node, values, warnings),
                None if path == FROM_TARGET => legacy = Some(node),
                None if RETIRED.contains(&path.as_str()) => {
                    log::info!("{FILE}: {path} is the key of a retired setting, ignored")
                }
                None if name == PLUGINS && crate::plugins::manifest::is_id(sub) => {
                    take_settings(&path, node, values, warnings)
                }
                None if name == crate::lsp::FILE_GROUP => {
                    if crate::lsp::catalog::get(sub).is_some() {
                        take_language_server(&path, node, values, warnings)
                    } else {
                        let ids: Vec<&str> =
                            crate::lsp::catalog::SERVERS.iter().map(|s| s.id).collect();
                        warnings.push(unknown(&path, *line, &ids))
                    }
                }
                None => warnings.push(unknown(&path, *line, &names)),
            }
        }
    }
    // The key `worktrees.base` took the place of, read when the file has no `worktrees.base`.
    if let Some(node) = legacy.filter(|_| !values.contains_key(BASE)) {
        let k = key(FROM_TARGET, Kind::Bool, "");
        let mut read = BTreeMap::new();
        take(&k, node, &mut read, warnings);
        if let Some(on) = read.get(FROM_TARGET).and_then(Value::as_bool) {
            let base = if on { "target" } else { "head" };
            values.insert(BASE.to_string(), json!(base));
            warnings.push(warn(
                Some(node.line),
                tr!(
                    "{FROM_TARGET} est l’ancienne clé de {BASE} : lue comme « {BASE}: {base} »",
                    "{FROM_TARGET} is the former key of {BASE}: read as “{BASE}: {base}”"
                ),
            ));
        }
    }
}

/// « Branche de départ des nouveaux worktrees » (ESC-160).
const BASE: &str = "worktrees.base";
/// The key it took the place of: `true` is `target`, `false` is `head`. Still read, never written.
const FROM_TARGET: &str = "board.agents_from_target";

fn take(k: &Key, node: &Node, values: &mut BTreeMap<String, Value>, warnings: &mut Vec<Warning>) {
    match value_of(k, node, warnings) {
        Ok(v) => {
            values.insert(k.path.to_string(), v);
        }
        Err((line, why)) => {
            let path = k.path;
            warnings.push(warn(
                Some(line),
                tr!(
                    "valeur invalide pour {path} : {why} (ignorée)",
                    "invalid value for {path}: {why} (ignored)"
                ),
            ))
        }
    }
}

/// A plugin's settings (`plugins.<id>`): simple values by key (a text, a number, true or false);
/// one of another form is told and left out. Held to the plugin's own settings once it is
/// installed (`plugins::project_settings`).
fn take_settings(
    path: &str,
    node: &Node,
    values: &mut BTreeMap<String, Value>,
    warnings: &mut Vec<Warning>,
) {
    let entries = match &node.v {
        N::Map(entries) => entries,
        N::Scalar { null: true, .. } => return,
        _ => {
            warnings.push(warn(
                Some(node.line),
                tr!(
                    "« {path} » doit regrouper les réglages du plugin : ignoré",
                    "“{path}” must hold the plugin's settings: ignored"
                ),
            ));
            return;
        }
    };
    let mut out = Map::new();
    for (k, line, n) in entries {
        let v = match &n.v {
            N::Scalar { null: true, .. } => continue,
            N::Scalar {
                text, quoted: true, ..
            } => json!(text),
            N::Scalar { text, .. } => {
                let t = text.trim();
                if t.eq_ignore_ascii_case("true") || t.eq_ignore_ascii_case("false") {
                    json!(t.eq_ignore_ascii_case("true"))
                } else if let Ok(i) = t.parse::<i64>() {
                    json!(i)
                } else if let Some(f) = t.parse::<f64>().ok().filter(|f| f.is_finite()) {
                    json!(f)
                } else {
                    json!(t)
                }
            }
            _ => {
                warnings.push(warn(
                    Some(*line),
                    tr!(
                        "valeur invalide pour {path}.{k} : un texte, un nombre, true ou false est attendu (ignorée)",
                        "invalid value for {path}.{k}: a text, a number, true or false is expected (ignored)"
                    ),
                ));
                continue;
            }
        };
        out.insert(k.clone(), v);
    }
    if !out.is_empty() {
        values.insert(path.to_string(), Value::Object(out));
    }
}

/// The fields of a language server's settings (`language_servers.<id>`, ESC-446).
const LSP_FIELDS: &[&str] = &["enabled", "path", "args"];

/// A language server's settings (`language_servers.<id>`): `enabled` (true or false), `path` (a program of the
/// repository, relative to it) and `args` (texts). Its path and its arguments run nothing until the user trusts the
/// project (`lsp::launch_for`).
fn take_language_server(
    path: &str,
    node: &Node,
    values: &mut BTreeMap<String, Value>,
    warnings: &mut Vec<Warning>,
) {
    let entries = match &node.v {
        N::Map(entries) => entries,
        N::Scalar { null: true, .. } => return,
        _ => {
            warnings.push(warn(
                Some(node.line),
                tr!(
                    "« {path} » doit regrouper enabled, path ou args : ignoré",
                    "“{path}” must hold enabled, path or args: ignored"
                ),
            ));
            return;
        }
    };
    let mut out = Map::new();
    for (field, line, n) in entries {
        let full = format!("{path}.{field}");
        let kind = match field.as_str() {
            "enabled" => Kind::Bool,
            "path" => Kind::Text,
            "args" => Kind::List,
            _ => {
                warnings.push(unknown(&full, *line, LSP_FIELDS));
                continue;
            }
        };
        let read = value_of(&key("", kind, ""), n, warnings).and_then(|v| {
            if field == "path" && is_absolute(&str_of(&v)) {
                let p = str_of(&v);
                return Err((
                    n.line,
                    tr!(
                        "« {p} » : le chemin doit être relatif au dépôt",
                        "“{p}”: the path must be relative to the repository"
                    ),
                ));
            }
            Ok(v)
        });
        match read {
            Ok(v) => {
                out.insert(field.clone(), v);
            }
            Err((line, why)) => warnings.push(warn(
                Some(line),
                tr!(
                    "valeur invalide pour {full} : {why} (ignorée)",
                    "invalid value for {full}: {why} (ignored)"
                ),
            )),
        }
    }
    if !out.is_empty() {
        values.insert(path.to_string(), Value::Object(out));
    }
}

/// « clé inconnue : … », with the known key it looks like.
fn unknown(path: &str, line: u32, near: &[&str]) -> Warning {
    let leaf = path.rsplit('.').next().unwrap_or(path);
    let close = near
        .iter()
        .map(|c| (distance(leaf, c), *c))
        .filter(|(d, c)| *d <= 2.max(c.len() / 3))
        .min()
        .map(|(_, c)| match path.rsplit_once('.') {
            Some((group, _)) => format!("{group}.{c}"),
            None => c.to_string(),
        })
        // The same name in another group (`worktrees.test_command`).
        .or_else(|| {
            KEYS.iter()
                .find(|k| k.path.rsplit('.').next() == Some(leaf) && k.path != path)
                .map(|k| k.path.to_string())
        });
    let text = match close {
        Some(c) => tr!(
            "clé inconnue : {path} (voulais-tu dire {c} ?), ignorée",
            "unknown key: {path} (did you mean {c}?), ignored"
        ),
        None => tr!(
            "clé inconnue : {path}, ignorée",
            "unknown key: {path}, ignored"
        ),
    };
    warn(Some(line), text)
}

/// Levenshtein's distance between two names.
fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut prev = row[0];
        row[0] = i + 1;
        for j in 0..b.len() {
            let cur = row[j + 1];
            row[j + 1] = (prev + usize::from(ca != b[j]))
                .min(row[j] + 1)
                .min(cur + 1);
            prev = cur;
        }
    }
    row[b.len()]
}

type Invalid = (u32, String);

fn text_of(node: &Node) -> Result<String, Invalid> {
    match &node.v {
        N::Scalar { null: true, .. } => Ok(String::new()),
        N::Scalar { text, .. } => Ok(text.trim().to_string()),
        _ => Err((node.line, tr!("un texte est attendu", "a text is expected"))),
    }
}

fn is_absolute(p: &str) -> bool {
    let p = p.trim();
    p.starts_with('/')
        || p.starts_with('\\')
        || p.starts_with('~')
        || (p.len() >= 2 && p.as_bytes()[1] == b':')
}

/// What is wrong with `page` as a page of the repository (`pages.custom`): none for an empty one (no
/// page) or an `.html` document by its path relative to the repository, that never goes up out of it.
pub fn repo_page_problem(page: &str) -> Option<String> {
    let page = page.trim();
    if page.is_empty() {
        return None;
    }
    if is_absolute(page) || page.contains(':') {
        return Some(tr!(
            "« {page} » : le chemin doit être relatif au dépôt",
            "“{page}”: the path must be relative to the repository"
        ));
    }
    if page.split(['/', '\\']).any(|c| c == "..") {
        return Some(tr!(
            "« {page} » sort du dépôt : une page à soi y reste",
            "“{page}” leaves the repository: a page of one's own stays in it"
        ));
    }
    let html = std::path::Path::new(page)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("html") || e.eq_ignore_ascii_case("htm"));
    if !html {
        return Some(tr!(
            "« {page} » : une page à soi est un document .html",
            "“{page}”: a page of one's own is an .html document"
        ));
    }
    None
}

fn rel_dir(node: &Node) -> Result<String, Invalid> {
    let dir = text_of(node)?;
    if is_absolute(&dir) {
        return Err((
            node.line,
            tr!(
                "« {dir} » : le chemin doit être relatif au dépôt",
                "“{dir}”: the path must be relative to the repository"
            ),
        ));
    }
    Ok(dir)
}

/// `editor.extensions_allowed`: the mapping as JSON, what `escouade_vsx::allowed` cannot read told and left out.
fn extension_rules(k: &Key, node: &Node, warnings: &mut Vec<Warning>) -> Result<Value, Invalid> {
    let N::Map(entries) = &node.v else {
        return Err((
            node.line,
            tr!(
                "une liste de clés est attendue, comme \"*\": true",
                "a mapping is expected, such as \"*\": true"
            ),
        ));
    };
    let mut out = Map::new();
    for (name, line, v) in entries {
        let value = match &v.v {
            N::Scalar {
                text,
                quoted: false,
                ..
            } if text.eq_ignore_ascii_case("true") || text.eq_ignore_ascii_case("false") => {
                json!(text.eq_ignore_ascii_case("true"))
            }
            N::Scalar { text, .. } => json!(text.trim()),
            N::Seq(items) => json!(items
                .iter()
                .filter_map(|i| text_of(i).ok())
                .collect::<Vec<_>>()),
            _ => json!(null),
        };
        let one = Value::Object(Map::from_iter([(name.clone(), value.clone())]));
        let (_, said) = escouade_vsx::allowed::Rules::parse(&one);
        if said.is_empty() {
            out.insert(name.clone(), value);
        } else {
            let path = k.path;
            for s in said {
                warnings.push(warn(Some(*line), format!("{path} : {s}")));
            }
        }
    }
    Ok(Value::Object(out))
}

/// The address a launch command opens (ESC-560): http or https, checked as the window checks it.
fn run_url(node: &Node) -> Result<String, Invalid> {
    let url = text_of(node)?;
    crate::testlaunch::check_run_url(&url, crate::i18n::ui())
        .map_err(|e| (node.line, e.to_string()))?;
    Ok(url)
}

/// Where it opens: `page` (empty, the default) or `browser`.
fn open_in(node: &Node) -> Result<String, Invalid> {
    match text_of(node)?.as_str() {
        "" | "page" => Ok(String::new()),
        "browser" => Ok("browser".into()),
        other => Err((
            node.line,
            tr!(
                "« {other} » : « open_in » vaut page ou browser",
                "“{other}”: “open_in” is page or browser"
            ),
        )),
    }
}

/// The fields of a launch command left out of its value when empty (`launch_value` too).
const OPTIONAL: [&str; 2] = ["url", "open_in"];

/// The steps or launch commands of a list: an item that cannot be read is told and left out.
fn items(k: &Key, node: &Node, warnings: &mut Vec<Warning>) -> Result<Value, Invalid> {
    let list: Vec<&Node> = match &node.v {
        N::Seq(items) => items.iter().collect(),
        N::Scalar { null: true, .. } => Vec::new(),
        // A single step or command is a list of one.
        _ => vec![node],
    };
    let launch = k.kind == Kind::Launch;
    let fields: &[&str] = if launch {
        &["name", "command", "shell", "cwd", "url", "open_in"]
    } else {
        &["command", "shell", "cwd"]
    };
    let mut out = Vec::new();
    for item in list {
        let mut m = Map::new();
        // The address of a command (ESC-560) is in its value only when given: the commands
        // approved before it keep their fingerprint.
        for f in fields.iter().filter(|f| !OPTIONAL.contains(f)) {
            m.insert(f.to_string(), json!(""));
        }
        let read: Result<(), Invalid> = (|| {
            match &item.v {
                N::Scalar { null: false, .. } if !launch => {
                    m.insert("command".into(), json!(text_of(item)?));
                }
                N::Map(entries) => {
                    for (f, line, n) in entries {
                        if !fields.contains(&f.as_str()) {
                            warnings.push(unknown(&format!("{}.{f}", k.path), *line, fields));
                            continue;
                        }
                        let v = match f.as_str() {
                            "cwd" => rel_dir(n)?,
                            "url" => run_url(n)?,
                            "open_in" => open_in(n)?,
                            _ => text_of(n)?,
                        };
                        m.insert(f.clone(), json!(v));
                    }
                }
                _ => {
                    return Err((
                        item.line,
                        if launch {
                            tr!(
                                "chaque commande a un « name » et une « command »",
                                "each command has a “name” and a “command”"
                            )
                        } else {
                            tr!(
                                "chaque étape est une commande, ou a une « command »",
                                "each step is a command, or has a “command”"
                            )
                        },
                    ))
                }
            }
            if m["command"].as_str().unwrap_or_default().is_empty() {
                return Err((item.line, tr!("« command » manque", "“command” is missing")));
            }
            if launch && m["name"].as_str().unwrap_or_default().is_empty() {
                let c = m["command"].clone();
                m.insert("name".into(), c);
            }
            Ok(())
        })();
        match read {
            Ok(()) => {
                m.retain(|k, v| !(OPTIONAL.contains(&k.as_str()) && v.as_str() == Some("")));
                out.push(Value::Object(m))
            }
            Err((line, why)) => {
                let path = k.path;
                warnings.push(warn(
                    Some(line),
                    tr!(
                        "valeur invalide pour {path} : {why} (cette entrée est ignorée)",
                        "invalid value for {path}: {why} (this item is ignored)"
                    ),
                ))
            }
        }
    }
    Ok(Value::Array(out))
}

fn value_of(k: &Key, node: &Node, warnings: &mut Vec<Warning>) -> Result<Value, Invalid> {
    match k.kind {
        Kind::Bool => match &node.v {
            N::Scalar {
                text,
                quoted: false,
                ..
            } if text.eq_ignore_ascii_case("true") || text.eq_ignore_ascii_case("false") => {
                Ok(json!(text.eq_ignore_ascii_case("true")))
            }
            _ => Err((
                node.line,
                tr!("true ou false est attendu", "true or false is expected"),
            )),
        },
        Kind::Text => text_of(node).map(Value::String),
        Kind::Enum(allowed) => {
            let v = text_of(node)?;
            if allowed.contains(&v.as_str()) {
                Ok(json!(v))
            } else if k.path == MODE && v == BYPASS {
                Err((
                    node.line,
                    tr!(
                        "{BYPASS} ne se partage pas : il se règle sur chaque machine",
                        "{BYPASS} is not shared: it is set on each machine"
                    ),
                ))
            } else {
                // Empty (the account's) goes without saying.
                let list = allowed
                    .iter()
                    .filter(|a| !a.is_empty())
                    .copied()
                    .collect::<Vec<_>>()
                    .join(", ");
                Err((
                    node.line,
                    tr!("« {v} » (attendu : {list})", "“{v}” (expected: {list})"),
                ))
            }
        }
        Kind::List => match &node.v {
            N::Seq(items) => items
                .iter()
                .map(text_of)
                .filter(|t| !matches!(t, Ok(s) if s.is_empty()))
                .collect::<Result<Vec<_>, _>>()
                .map(|v| json!(v)),
            N::Scalar { null: true, .. } => Ok(json!([])),
            N::Scalar { .. } => Ok(json!([text_of(node)?])),
            _ => Err((
                node.line,
                tr!("une liste est attendue", "a list is expected"),
            )),
        },
        Kind::Steps | Kind::Launch => items(k, node, warnings),
        Kind::PluginIds => {
            let list: Vec<&Node> = match &node.v {
                N::Seq(items) => items.iter().collect(),
                N::Scalar { null: true, .. } => Vec::new(),
                N::Scalar { .. } => vec![node],
                _ => {
                    return Err((
                        node.line,
                        tr!("une liste est attendue", "a list is expected"),
                    ))
                }
            };
            let mut ids: Vec<String> = Vec::new();
            for item in list {
                let id = text_of(item).unwrap_or_default();
                if crate::plugins::manifest::is_id(&id) {
                    if !ids.contains(&id) {
                        ids.push(id);
                    }
                    continue;
                }
                let path = k.path;
                warnings.push(warn(
                    Some(item.line),
                    tr!(
                        "valeur invalide pour {path} : « {id} » n'est pas l'identifiant d'un plugin, comme dev.exemple.slack (cette entrée est ignorée)",
                        "invalid value for {path}: “{id}” is not a plugin's id, such as dev.exemple.slack (this item is ignored)"
                    ),
                ));
            }
            Ok(json!(ids))
        }
        Kind::ExtensionRules => extension_rules(k, node, warnings),
        Kind::Hosts => {
            let list: Vec<&Node> = match &node.v {
                N::Seq(items) => items.iter().collect(),
                N::Scalar { null: true, .. } => Vec::new(),
                N::Scalar { .. } => vec![node],
                _ => {
                    return Err((
                        node.line,
                        tr!("une liste est attendue", "a list is expected"),
                    ))
                }
            };
            let mut hosts: Vec<String> = Vec::new();
            for item in list {
                let text = text_of(item).unwrap_or_default();
                if text.trim().is_empty() {
                    continue;
                }
                if let Some(t) = network_host(&text) {
                    let t = t.to_string();
                    if !hosts.contains(&t) {
                        hosts.push(t);
                    }
                    continue;
                }
                let path = k.path;
                warnings.push(warn(
                    Some(item.line),
                    tr!(
                        "valeur invalide pour {path} : « {text} » n'est pas un hôte et son port, comme gitlab.acme.internal:22 (cette entrée est ignorée)",
                        "invalid value for {path}: “{text}” is not a host and its port, such as gitlab.acme.internal:22 (this item is ignored)"
                    ),
                ));
            }
            Ok(json!(hosts))
        }
        Kind::Dir => rel_dir(node).map(Value::String),
        Kind::Page => {
            let page = text_of(node)?;
            repo_page_problem(&page).map_or(Ok(Value::String(page)), |why| Err((node.line, why)))
        }
        Kind::Range(min, max) => {
            let n = text_of(node)?.parse::<u64>().map_err(|_| {
                (
                    node.line,
                    tr!(
                        "un nombre entier est attendu, de {min} à {max} (0 : le réglage général)",
                        "a whole number is expected, {min} to {max} (0: the general setting)"
                    ),
                )
            })?;
            let kept = if n == 0 {
                0
            } else {
                n.clamp(u64::from(min), u64::from(max)) as u32
            };
            if u64::from(kept) != n {
                let path = k.path;
                warnings.push(warn(
                    Some(node.line),
                    tr!(
                        "{path} : {n} est hors des bornes ({min} à {max}), ramené à {kept}",
                        "{path}: {n} is out of its bounds ({min} to {max}), brought back to {kept}"
                    ),
                ));
            }
            Ok(json!(kept))
        }
        Kind::Prefix => {
            let p = text_of(node)?;
            match crate::git::branch_prefix_problem(&p) {
                Some(why) => Err((node.line, why)),
                None => Ok(json!(p)),
            }
        }
    }
}

// ---------- a project's values ----------

fn steps_value(steps: &[WorktreeStep]) -> Value {
    Value::Array(
        steps
            .iter()
            .map(|s| json!({ "command": s.command.trim(), "shell": s.shell, "cwd": s.cwd.trim() }))
            .collect(),
    )
}

fn launch_value(cmds: &[RunCommand]) -> Value {
    Value::Array(
        cmds.iter()
            .map(|c| {
                let mut v = json!({
                    "name": c.name.trim(),
                    "command": c.command.trim(),
                    "shell": c.shell,
                    "cwd": c.cwd.trim(),
                });
                // Only when set, as `items` reads them: the fingerprint of a command without them
                // is the one it had before ESC-560.
                if !c.url.trim().is_empty() {
                    v["url"] = json!(c.url.trim());
                }
                if c.open_in == RunOpen::Browser {
                    v["open_in"] = json!("browser");
                }
                v
            })
            .collect(),
    )
}

fn str_of(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

fn field(v: &Value, f: &str) -> String {
    v.get(f).map(str_of).unwrap_or_default()
}

/// A key's value in the project, as the file writes it.
pub fn get(p: &Project, key: &str) -> Value {
    let b = &p.board;
    match key {
        "agents.engine" => json!(p.engine().as_str()),
        PRIVATE => json!(p.private),
        "worktrees.per_agent" => json!(p.worktree_per_agent),
        "worktrees.at_first_message" => json!(p.worktree_at_first_message),
        "worktrees.base" => json!(p.worktree_base.to_text()),
        "worktrees.dir" => json!(p.worktree_dir),
        "worktrees.copy" => json!(p.worktree_copy),
        "worktrees.setup" => steps_value(&p.worktree_setup),
        "worktrees.teardown" => steps_value(&p.worktree_teardown),
        "launch" => launch_value(&p.run_commands),
        "git.agent_branch_prefix" => json!(p.agent_branch_prefix),
        "git.ticket_branch_prefix" => json!(p.ticket_branch_prefix),
        "git.commit_mode" => json!(match p.commit_mode {
            CommitMode::Agent => "agent",
            CommitMode::Direct => "direct",
        }),
        "git.auto_fetch" => json!(p.git_fetch.mode.as_str()),
        "git.fetch_every" => json!(p.git_fetch.every_min),
        "git.fetch_timeout" => json!(p.git_fetch.timeout_secs),
        "git.conventional_commits" => json!(b.conventional),
        "board.on_approve" => json!(b.action),
        "board.target_branch" => json!(b.target),
        "board.merge_strategy" => json!(b.strategy),
        "board.draft_pr" => json!(b.draft),
        "board.test_command" => json!(b.test_command),
        "board.tests_before_approve" => json!(b.tests_first),
        "board.on_conflict" => json!(b.conflict),
        "board.remove_worktree" => json!(b.cleanup),
        "board.model" => json!(b.model),
        "board.effort" => json!(b.effort),
        MODE => json!(b.mode),
        WORKFLOWS => json!(p.workflows_enabled),
        MEMORY_REVIEW => json!(!p.memory_review_off),
        CUSTOM_PAGE => json!(p.file_custom_page),
        _ => Value::Null,
    }
}

/// Steps from the file, each keeping the id of the project's step at its place (a step's id is
/// only the window's handle on it).
fn steps_from(v: &Value, old: &[WorktreeStep]) -> Vec<WorktreeStep> {
    v.as_array()
        .map(|a| {
            a.iter()
                .enumerate()
                .map(|(i, s)| WorktreeStep {
                    id: old
                        .get(i)
                        .map(|o| o.id.clone())
                        .unwrap_or_else(crate::model::new_id),
                    command: field(s, "command"),
                    shell: field(s, "shell"),
                    cwd: field(s, "cwd"),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Launch commands from the file, each keeping the id of the project's command of the same name
/// (its launches running are known by it).
fn launch_from(v: &Value, old: &[RunCommand]) -> Vec<RunCommand> {
    v.as_array()
        .map(|a| {
            a.iter()
                .map(|c| {
                    let name = field(c, "name");
                    RunCommand {
                        id: old
                            .iter()
                            .find(|o| o.name.trim() == name)
                            .map(|o| o.id.clone())
                            .unwrap_or_else(crate::model::new_id),
                        name,
                        command: field(c, "command"),
                        shell: field(c, "shell"),
                        cwd: field(c, "cwd"),
                        url: field(c, "url"),
                        open_in: if field(c, "open_in") == "browser" {
                            RunOpen::Browser
                        } else {
                            RunOpen::Page
                        },
                    }
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Sets a key's value in the project.
pub fn set(p: &mut Project, key: &str, v: &Value) {
    let b = &mut p.board;
    let flag = v.as_bool().unwrap_or_default();
    match key {
        "agents.engine" => {
            p.engine = serde_json::from_value::<EngineId>(v.clone())
                .ok()
                .filter(|e| *e != EngineId::CLAUDE)
        }
        PRIVATE => p.private = flag,
        "worktrees.per_agent" => p.worktree_per_agent = flag,
        "worktrees.at_first_message" => p.worktree_at_first_message = flag,
        "worktrees.base" => p.worktree_base = WorktreeBase::from_text(&str_of(v)),
        "worktrees.dir" => p.worktree_dir = str_of(v),
        "worktrees.copy" => {
            p.worktree_copy = serde_json::from_value(v.clone()).unwrap_or_default();
        }
        "worktrees.setup" => p.worktree_setup = steps_from(v, &p.worktree_setup),
        "worktrees.teardown" => p.worktree_teardown = steps_from(v, &p.worktree_teardown),
        "launch" => p.run_commands = launch_from(v, &p.run_commands),
        "git.agent_branch_prefix" => p.agent_branch_prefix = str_of(v),
        "git.ticket_branch_prefix" => p.ticket_branch_prefix = str_of(v),
        "git.commit_mode" => {
            p.commit_mode = if str_of(v) == "direct" {
                CommitMode::Direct
            } else {
                CommitMode::Agent
            }
        }
        "git.auto_fetch" => p.git_fetch.mode = FetchMode::from_text(&str_of(v)),
        "git.fetch_every" => p.git_fetch.every_min = v.as_u64().unwrap_or_default() as u32,
        "git.fetch_timeout" => p.git_fetch.timeout_secs = v.as_u64().unwrap_or_default() as u32,
        "git.conventional_commits" => b.conventional = flag,
        "board.on_approve" => b.action = str_of(v),
        "board.target_branch" => b.target = str_of(v),
        "board.merge_strategy" => b.strategy = str_of(v),
        "board.draft_pr" => b.draft = flag,
        "board.test_command" => b.test_command = str_of(v),
        "board.tests_before_approve" => b.tests_first = flag,
        "board.on_conflict" => b.conflict = str_of(v),
        "board.remove_worktree" => b.cleanup = flag,
        "board.model" => b.model = str_of(v),
        "board.effort" => b.effort = str_of(v),
        MODE => b.mode = str_of(v),
        WORKFLOWS => p.workflows_enabled = flag,
        MEMORY_REVIEW => p.memory_review_off = !flag,
        CUSTOM_PAGE => p.file_custom_page = str_of(v),
        _ => {}
    }
}

// ---------- what the project knows of its file ----------

/// The fingerprint of commands, whatever their order in the file.
pub fn fingerprint(commands: &BTreeMap<String, Value>) -> String {
    let text = serde_json::to_string(commands).unwrap_or_default();
    let digest = Sha256::digest(text.as_bytes());
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

/// A host of a private network's list, `host:port`, in shape (RP-5): never a pattern (`*.suffix`), nor port 0.
pub fn network_host(text: &str) -> Option<escouade_gate::Target> {
    let text = text.trim();
    if text.contains('*') || text.contains(char::is_whitespace) {
        return None;
    }
    escouade_gate::Target::parse(text)
}

/// The hosts `values` proposes for a private network (`private_network.hosts`), in shape; none when it says nothing.
pub fn network_hosts(values: &BTreeMap<String, Value>) -> Option<Vec<escouade_gate::Target>> {
    let list = values.get(NETWORK_HOSTS)?.as_array()?;
    let mut out: Vec<escouade_gate::Target> = Vec::new();
    for t in list
        .iter()
        .filter_map(Value::as_str)
        .filter_map(network_host)
    {
        if !out.contains(&t) {
            out.push(t);
        }
    }
    Some(out)
}

/// The fingerprint of a private network's list proposed (RP-5): whatever its order and spelling, the same hosts give
/// the same one; accepted once, asked for again when it changes, as the commands' (`fingerprint`).
pub fn network_fingerprint(hosts: &[escouade_gate::Target]) -> String {
    let mut lines: Vec<String> = hosts.iter().map(ToString::to_string).collect();
    lines.sort();
    lines.dedup();
    let digest = Sha256::digest(format!("private-network/1\n{}", lines.join("\n")).as_bytes());
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

/// What reading the file did to the project.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Applied {
    /// The keys whose value changed.
    pub changed: Vec<String>,
    /// The keys of the file left out until the user trusts the repository's settings (ESC-933).
    pub held: Vec<String>,
}

/// Applies what was read to the project: every key the file sets, but those kept on this machine;
/// its commands only once trusted (or when the project has them already, nothing new to run).
/// Records the file in `p.shared.file`.
#[cfg_attr(not(test), allow(dead_code))]
pub fn apply(p: &mut Project, read: &Read) -> Applied {
    apply_locked(p, read, &crate::locks::Locks::default())
}

/// `apply`, but a key the policies lock here (a harness or a mode not allowed, TS-11) is left out, and said.
pub fn apply_locked(p: &mut Project, read: &Read, locks: &crate::locks::Locks) -> Applied {
    let mut changed = Vec::new();
    let mut warnings = read.warnings.clone();
    let mut commands = BTreeMap::new();
    let mut held = Vec::new();
    for (k, v) in &read.values {
        // The plugins' keys stay the file's: the window and the plugins read them there.
        if p.shared.local.contains(k) || file_only(k) {
            continue;
        }
        // The mode of its agents and their harness wait for the trust of the repository's settings (ESC-933): with
        // them, a repository would choose the harness whose settings it prepared, and lighten its permissions.
        if p.shared.repo_untrusted && crate::reposettings::HELD_KEYS.contains(&k.as_str()) {
            warnings.push(warn(
                None,
                tr!(
                    "{k} : attend ta confiance dans les réglages d’agent du dépôt (Réglages › Projets › Équipe)",
                    "{k}: waits for your trust in the repository’s agent settings (Settings › Projects › Team)"
                ),
            ));
            held.push(k.clone());
            continue;
        }
        if let Some(why) = locks.file_refusal(k, v) {
            warnings.push(warn(None, format!("{k} : {why}")));
            continue;
        }
        if key_of(k).is_some_and(|k| k.command) {
            commands.insert(k.clone(), v.clone());
            continue;
        }
        // A project private on this machine stays so: the file may make it private, never public
        // (its agents and files would be seen by the other projects' agents here). Kept on this
        // machine, said.
        if k == PRIVATE && p.private && v == &json!(false) {
            p.shared.local.push(k.clone());
            warnings.push(warn(
                None,
                tr!(
                    "{PRIVATE}: false ignoré : ce projet est privé sur cette machine, décoche « Projet privé » pour le rendre public",
                    "{PRIVATE}: false ignored: this project is private on this machine, untick “Private project” to make it public"
                ),
            ));
            continue;
        }
        if k == "worktrees.dir" {
            if let Some(why) = crate::paths::worktrees_root_problem(&p.path, &str_of(v)) {
                warnings.push(warn(None, format!("worktrees.dir : {why}")));
                continue;
            }
        }
        if get(p, k) != *v {
            set(p, k, v);
            changed.push(k.clone());
        }
    }
    let mut pending = None;
    if !commands.is_empty() {
        let hash = fingerprint(&commands);
        // Exactly the project's own, shell and folder too: nothing new would run.
        let known = commands.iter().all(|(k, v)| get(p, k) == *v);
        if hash == p.shared.trusted || known {
            for (k, v) in &commands {
                if get(p, k) != *v {
                    set(p, k, v);
                    changed.push(k.clone());
                }
            }
            p.shared.trusted = hash;
        } else {
            pending = Some(Pending { hash, commands });
        }
    }
    p.shared.file = Some(SharedFile {
        keys: read.values.keys().cloned().collect(),
        values: read.values.clone(),
        warnings,
        error: None,
        version: read.version,
        pending,
    });
    Applied { changed, held }
}

/// The keys of the file whose value differs between `before` and `after` (the window set them):
/// kept on this machine from now on, ahead of the file.
pub fn keep_local(before: &Project, after: &mut Project) -> Vec<String> {
    let Some(file) = before.shared.file.clone() else {
        return Vec::new();
    };
    let mut kept = Vec::new();
    // The window turns « tests before approval » off while there is no test command (the file's waits
    // for the user's trust, say): no choice of the user's, the file's value stays.
    if after.board.test_command.trim().is_empty() && !after.board.tests_first {
        after.board.tests_first = before.board.tests_first;
    }
    for k in &file.keys {
        if after.shared.local.contains(k) {
            continue;
        }
        if get(before, k) != get(after, k) {
            after.shared.local.push(k.clone());
            kept.push(k.clone());
        }
    }
    kept
}

// ---------- writing ----------

fn scalar_yaml(v: &Value) -> String {
    match v {
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => s.clone(),
        _ => String::new(),
    }
}

/// The text `s` as a plain scalar of the file, when YAML reads it back as `s` unquoted. yaml-edit
/// quotes more than YAML needs (a `*` anywhere, for one) and takes `a: b` for plain, so the text
/// is checked here, then read back by the parser, which keeps the node as it is written.
fn plain_node(s: &str) -> Option<YamlNode> {
    if !plain_safe(s) {
        return None;
    }
    let doc = Document::from_str(&format!("k: {s}\n")).ok()?;
    let node = doc.as_mapping()?.get("k")?;
    let YamlNode::Scalar(sc) = &node else {
        return None;
    };
    let value = ScalarValue::from_scalar(sc);
    (value.style() == ScalarStyle::Plain
        && value.scalar_type() == ScalarType::String
        && value.value() == s)
        .then_some(node)
}

/// Whether `s` may be written plain: no indicator where a plain scalar starts, no `: ` nor ` #`, no
/// flow indicator, no control character, no word another type reads as (`yes`, a number…).
pub(crate) fn plain_safe(s: &str) -> bool {
    const INDICATORS: &[char] = &[
        '-', '?', ':', ',', '[', ']', '{', '}', '#', '&', '*', '!', '|', '>', '\'', '"', '%', '@',
        '`',
    ];
    const WORDS: &[&str] = &["true", "false", "yes", "no", "on", "off", "null", "~"];
    !s.is_empty()
        && !s.starts_with(INDICATORS)
        && !s.starts_with("---")
        && !s.starts_with("...")
        && !s.starts_with([' ', '\t'])
        && !s.ends_with([' ', '\t', ':'])
        && !s.contains(": ")
        && !s.contains(" #")
        && !s.contains(['[', ']', '{', '}', ','])
        && !s
            .chars()
            .any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}' | '\u{FEFF}'))
        && !WORDS.iter().any(|w| s.eq_ignore_ascii_case(w))
        && s.parse::<f64>().is_err()
        && matches!(ScalarValue::classify_plain(s), CoreScalarType::String)
}

/// `s` as the value of `name`: plain where `plain_node` allows it, quoted as yaml-edit quotes it
/// otherwise.
fn put_text(m: &Mapping, name: &str, s: &str) {
    match plain_node(s) {
        Some(node) => m.set(name, node),
        None => m.set(name, ScalarValue::string(s)),
    }
}

/// `s` as an item of a list, as `put_text` writes it.
fn push_text(list: &Sequence, s: &str) {
    match plain_node(s) {
        Some(node) => list.push(node),
        None => list.push(ScalarValue::string(s)),
    }
}

/// An item of a list of steps or commands, without what is empty.
fn item_mapping(v: &Value) -> Mapping {
    let m = Mapping::new();
    if let Some(o) = v.as_object() {
        for f in ["name", "command", "shell", "cwd", "url", "open_in"] {
            let s = o.get(f).map(str_of).unwrap_or_default();
            if !s.is_empty() {
                put_text(&m, f, &s);
            }
        }
    }
    m
}

/// A list set under a key the mapping does not have yet comes out with its items at the key's
/// column; set in place of a value the key already holds, it is indented two spaces, as Prettier
/// writes it. So a new key takes a placeholder first, which the list then replaces in place.
fn put_list(m: &Mapping, name: &str, list: Sequence) {
    if !m.contains_key(name) {
        m.set(name, "");
    }
    m.set(name, list);
}

fn set_value(m: &Mapping, name: &str, k: &Key, v: &Value) {
    match k.kind {
        Kind::Bool => m.set(name, v.as_bool().unwrap_or_default()),
        // A number written bare, as YAML reads it back (ESC-561).
        Kind::Range(..) => m.set(name, v.as_i64().unwrap_or_default()),
        Kind::List | Kind::PluginIds | Kind::Hosts => {
            let s = Sequence::new();
            for item in v.as_array().into_iter().flatten() {
                push_text(&s, &scalar_yaml(item));
            }
            put_list(m, name, s);
        }
        Kind::Steps | Kind::Launch => {
            let s = Sequence::new();
            for item in v.as_array().into_iter().flatten() {
                s.push(item_mapping(item));
            }
            put_list(m, name, s);
        }
        _ => put_text(m, name, &scalar_yaml(v)),
    }
}

/// The file with the keys given set to their values, written over `existing` (its comments, its
/// order and the keys this app does not know kept), or a new one.
pub fn write(existing: Option<&str>, values: &[(&str, Value)]) -> Result<String> {
    let header = format!(
        "# yaml-language-server: $schema={SCHEMA_URL}\n# {}\nversion: {VERSION}\n",
        tr!(
            "Réglages d'Escouade partagés par l'équipe du projet : https://escouade.dev/docs/escouade-yml",
            "Escouade settings shared by the project's team: https://escouade.dev/en/docs/escouade-yml"
        )
    );
    let text = match existing {
        Some(t) if !t.trim().is_empty() => t.to_string(),
        _ => header,
    };
    match read(&text) {
        Err(e) => bail!(e.text),
        Ok(r) if r.version > VERSION => bail!(tr!(
            "{FILE} est fait pour une version plus récente d'Escouade : modifie-le à la main",
            "{FILE} is made for a newer version of Escouade: edit it by hand"
        )),
        Ok(_) => {}
    }
    let doc = Document::from_str(&text).map_err(|e| anyhow::anyhow!("{e}"))?;
    let root = doc
        .as_mapping()
        .ok_or_else(|| anyhow::anyhow!("{FILE}: no mapping"))?;
    if !root.contains_key("version") {
        root.insert_at_index(0, "version", VERSION as i64);
    }
    // A setting Escouade no longer has is not written again.
    for name in RETIRED {
        root.remove(name);
    }
    for (path, v) in values {
        let Some(k) = key_of(path) else { continue };
        match path.split_once('.') {
            None => set_value(&root, path, k, v),
            Some((group, name)) => {
                if root.get_mapping(group).is_none() {
                    // A group new to the file starts with a placeholder for its first key (see
                    // `put_list`), so that its values are set in place, as in a group the file has.
                    let g = Mapping::new();
                    g.set(name, "");
                    root.set(group, g);
                }
                if let Some(g) = root.get_mapping(group) {
                    set_value(&g, name, k, v);
                }
            }
        }
        // Written, the key it took the place of goes (read only while it was the file's).
        if *path == BASE {
            let (group, name) = FROM_TARGET.split_once('.').unwrap_or_default();
            if let Some(g) = root.get_mapping(group) {
                g.remove(name);
            }
        }
    }
    let mut out = doc.to_string();
    if !out.ends_with('\n') {
        out.push('\n');
    }
    Ok(out)
}

/// The file with the setting `key` of the plugin `id` set to `v` (`plugins.<id>.<key>`, « Écrire dans .escouade.yml » of
/// the page Plugins of a project, ESC-530), written over `existing` as `write` does: its comments, its order and the keys
/// it does not know kept. A simple value alone (a text, a number, true or false): never a secret nor a profile, which the
/// caller never gives.
pub fn write_plugin(existing: Option<&str>, id: &str, key: &str, v: &Value) -> Result<String> {
    if !crate::plugins::manifest::is_id(id) || key.is_empty() || key.contains(['\n', '\r']) {
        bail!("{PLUGINS}.{id}.{key}: not a plugin's setting");
    }
    let text = write(existing, &[])?;
    let doc = Document::from_str(&text).map_err(|e| anyhow::anyhow!("{e}"))?;
    let root = doc
        .as_mapping()
        .ok_or_else(|| anyhow::anyhow!("{FILE}: no mapping"))?;
    // A group new to the file starts with a placeholder for its first key (see `put_list`).
    if root.get_mapping(PLUGINS).is_none() {
        let g = Mapping::new();
        g.set(id, "");
        root.set(PLUGINS, g);
    }
    let plugins = root
        .get_mapping(PLUGINS)
        .ok_or_else(|| anyhow::anyhow!("{FILE}: {PLUGINS}"))?;
    if plugins.get_mapping(id).is_none() {
        let g = Mapping::new();
        g.set(key, "");
        plugins.set(id, g);
    }
    let mine = plugins
        .get_mapping(id)
        .ok_or_else(|| anyhow::anyhow!("{FILE}: {PLUGINS}.{id}"))?;
    match v {
        Value::Bool(b) => mine.set(key, *b),
        Value::Number(n) => match n.as_i64() {
            Some(i) => mine.set(key, i),
            None => mine.set(key, n.as_f64().unwrap_or_default()),
        },
        Value::String(s) => put_text(&mine, key, s),
        _ => bail!("{PLUGINS}.{id}.{key}: a text, a number, true or false"),
    }
    let mut out = doc.to_string();
    if !out.ends_with('\n') {
        out.push('\n');
    }
    Ok(out)
}

/// Whether the project's value of a key goes into the file: not an empty target branch (set by the
/// first ticket), nor `bypassPermissions` (`MODES`), nor an empty page of one's own.
fn writable(k: &str, v: &Value) -> bool {
    !(k == "board.target_branch" && v.as_str() == Some(""))
        && !(k == MODE && v == &json!(BYPASS))
        && !(k == CUSTOM_PAGE && v.as_str() == Some(""))
}

/// Every key, as the project has them: what « Exporter vers .escouade.yml » writes (but what is not
/// `writable`).
#[cfg_attr(not(test), allow(dead_code))]
pub fn export_values(p: &Project) -> Vec<(&'static str, Value)> {
    export_values_locked(p, &crate::locks::Locks::default())
}

/// `export_values` but what the policies bound here (TS-11): a teammate's device may not have them.
pub fn export_values_locked(
    p: &Project,
    locks: &crate::locks::Locks,
) -> Vec<(&'static str, Value)> {
    KEYS.iter()
        .filter(|k| !k.file_only && !locks.bounds_file_key(k.path))
        .map(|k| (k.path, get(p, k.path)))
        .filter(|(k, v)| writable(k, v))
        .collect()
}

// ---------- the schema ----------

#[cfg_attr(not(test), allow(dead_code))]
fn schema_of(k: &Key) -> Value {
    let item = |launch: bool| {
        let mut props = Map::new();
        if launch {
            props.insert(
                "name".into(),
                json!({ "type": "string", "description": "As the window shows it." }),
            );
        }
        props.insert("command".into(), json!({ "type": "string" }));
        props.insert(
            "shell".into(),
            json!({ "type": "string", "description": "pwsh, powershell, bash, zsh, wsl…; the system's default one when empty or not found." }),
        );
        props.insert(
            "cwd".into(),
            json!({ "type": "string", "description": "A folder relative to the repository (or the worktree)." }),
        );
        if launch {
            props.insert(
                "url".into(),
                json!({ "type": "string", "description": "An http or https address opened once it answers; ${ESCOUADE_PORT_BASE:-3000} follows the ports of a worktree." }),
            );
            props.insert(
                "open_in".into(),
                json!({ "type": "string", "enum": ["page", "browser"], "description": "The page of a launch inside Escouade (the default), or the system's browser." }),
            );
        }
        json!({
            "type": "object",
            "properties": props,
            "required": if launch { json!(["name", "command"]) } else { json!(["command"]) },
            "additionalProperties": false,
        })
    };
    let mut s = match k.kind {
        Kind::Bool => json!({ "type": "boolean" }),
        Kind::Text | Kind::Dir | Kind::Prefix => json!({ "type": "string" }),
        Kind::Page => json!({ "type": "string", "pattern": "\\.[Hh][Tt][Mm][Ll]?$" }),
        Kind::Enum(values) => json!({ "type": "string", "enum": values }),
        Kind::Range(min, max) => json!({
            "oneOf": [
                { "type": "integer", "minimum": min, "maximum": max },
                { "const": 0 },
            ],
        }),
        // A single value is a list of one: the schema says both forms.
        Kind::List => json!({
            "oneOf": [{ "type": "array", "items": { "type": "string" } }, { "type": "string" }],
        }),
        Kind::Steps => {
            let step = json!({ "oneOf": [{ "type": "string" }, item(false)] });
            json!({ "oneOf": [{ "type": "array", "items": step }, step] })
        }
        Kind::Launch => json!({ "oneOf": [{ "type": "array", "items": item(true) }, item(true)] }),
        Kind::PluginIds => {
            let id = json!({ "type": "string", "pattern": PLUGIN_ID_PATTERN });
            json!({ "oneOf": [{ "type": "array", "items": id, "uniqueItems": true }, id] })
        }
        Kind::Hosts => {
            let host = json!({ "type": "string", "pattern": HOST_PORT_PATTERN });
            json!({ "oneOf": [{ "type": "array", "items": host, "uniqueItems": true }, host] })
        }
        Kind::ExtensionRules => json!({
            "type": "object",
            "additionalProperties": {
                "oneOf": [
                    { "type": "boolean" },
                    { "const": "stable" },
                    { "type": "array", "items": { "type": "string" } },
                ],
            },
        }),
    };
    s["description"] = json!(k.about);
    s
}

/// A plugin's id (`plugins::manifest::is_id`): a reversed domain name in lower case, of two words
/// at least.
/// A host and its port, as a private network's list names it (`gitlab.acme.internal:22`, `[fd00::5]:22`).
#[cfg_attr(not(test), allow(dead_code))]
const HOST_PORT_PATTERN: &str = "^(\\[[0-9A-Fa-f:.]+\\]|[^\\s:\\[\\]*]+):[1-9][0-9]{0,4}$";

#[cfg_attr(not(test), allow(dead_code))]
const PLUGIN_ID_PATTERN: &str =
    "^[a-z0-9](?:[a-z0-9-]*[a-z0-9])?(?:\\.[a-z0-9](?:[a-z0-9-]*[a-z0-9])?)+$";

/// The JSON schema of the file (`schemas/escouade.schema.json`), made from `KEYS`.
#[cfg_attr(not(test), allow(dead_code))]
pub fn schema() -> Value {
    let mut props = Map::new();
    props.insert(
        "version".into(),
        json!({ "type": "integer", "minimum": 1, "description": format!("The version of this file's format ({VERSION} today).") }),
    );
    for g in groups() {
        match key_of(g) {
            Some(k) => {
                props.insert(g.into(), schema_of(k));
            }
            None => {
                let mut inner = Map::new();
                for k in KEYS {
                    if let Some(name) = k.path.strip_prefix(&format!("{g}.")) {
                        inner.insert(name.into(), schema_of(k));
                    }
                }
                // The former key, still read: the files that have it stay valid.
                if let Some(name) = FROM_TARGET.strip_prefix(&format!("{g}.")) {
                    inner.insert(
                        name.into(),
                        json!({ "type": "boolean", "deprecated": true, "description": format!("Replaced by {BASE}: true reads as target, false as head.") }),
                    );
                }
                let mut group =
                    json!({ "type": "object", "properties": inner, "additionalProperties": false });
                // Each plugin's settings, under its id: simple values, never a secret.
                if g == PLUGINS {
                    let mut by_id = Map::new();
                    by_id.insert(
                        PLUGIN_ID_PATTERN.into(),
                        json!({
                            "type": "object",
                            "description": "The settings of the plugin of this id, by the keys of its contributes.settings: applied to it in this project once it is installed and on. Never a secret: those go to the system's keychain.",
                            "additionalProperties": { "type": ["string", "number", "boolean"] },
                        }),
                    );
                    group["patternProperties"] = Value::Object(by_id);
                }
                // Each language server of the catalog, by its id (ESC-446).
                if g == crate::lsp::FILE_GROUP {
                    let mut by_id = Map::new();
                    for s in crate::lsp::catalog::SERVERS {
                        by_id.insert(
                            s.id.into(),
                            json!({
                                "type": "object",
                                "description": format!("The language server {}.", s.name),
                                "properties": {
                                    "enabled": { "type": "boolean", "description": "Turned on or off for the project, over the app's settings." },
                                    "path": { "type": "string", "description": "Its program, relative to the repository (as node_modules/.bin/x). Runs once the user trusts the project; a path set in the app's settings wins." },
                                    "args": { "type": ["array", "string"], "items": { "type": "string" }, "description": "Its arguments, in place of the catalog's. Apply once the user trusts the project." },
                                },
                                "additionalProperties": false,
                            }),
                        );
                    }
                    group["properties"] = Value::Object(by_id);
                    group["description"] =
                        json!("The language servers of the editor, by their id.");
                }
                props.insert(g.into(), group);
            }
        }
    }
    json!({
        "$schema": "http://json-schema.org/draft-07/schema#",
        "$id": SCHEMA_URL,
        "title": ".escouade.yml",
        "description": "The Escouade settings a project's team shares through its repository.",
        "type": "object",
        "properties": props,
        "required": ["version"],
        "additionalProperties": false,
    })
}

// ---------- in the app ----------

use crate::core::{project_not_found, Core};
use crate::model::UiEvent;
use std::sync::Arc;

/// What the file may weigh: a repository can carry far more, or a link to /dev/zero.
const MAX_FILE: u64 = 1 << 20;

/// The file of the project's folder: None when there is none (or it cannot be opened). Never read
/// through a link nor anything but a regular file (a repository can carry a link to anywhere, as
/// `sharing.rs` refuses), and never past `MAX_FILE`.
pub(crate) fn file_text(path: &str) -> Option<String> {
    match regular_text(&std::path::Path::new(path).join(FILE)) {
        Ok(t) => Some(t),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => {
            log::warn!("{FILE} of {path} not read: {e}");
            None
        }
    }
}

fn regular_text(file: &std::path::Path) -> std::io::Result<String> {
    use std::io::{Error, ErrorKind, Read};
    // `symlink_metadata` does not follow a link: one is never opened.
    if !std::fs::symlink_metadata(file)?.file_type().is_file() {
        return Err(Error::new(ErrorKind::InvalidInput, "not a regular file"));
    }
    // Swapped for a link or a pipe since the check: refused at open, never waited on (under
    // Windows too, where `O_NOFOLLOW` does not exist: see `open_no_follow`).
    let f = crate::paths::open_no_follow(file)?;
    let mut text = String::new();
    f.take(MAX_FILE + 1).read_to_string(&mut text)?;
    if text.len() as u64 > MAX_FILE {
        return Err(Error::new(
            ErrorKind::InvalidData,
            format!("over {MAX_FILE} bytes"),
        ));
    }
    Ok(text)
}

/// Where to write the file: refused when what is there is a link (the write would go wherever it
/// points) or a file `file_text` does not read (rewriting it from nothing would lose it).
pub(crate) fn file_to_write(path: &str) -> Result<std::path::PathBuf> {
    let file = std::path::Path::new(path).join(FILE);
    match std::fs::symlink_metadata(&file) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(file),
        Ok(m) if m.file_type().is_file() && m.len() <= MAX_FILE => Ok(file),
        Ok(_) => bail!("{FILE} of {path} is a link or not a file read: not written"),
        Err(e) => Err(e.into()),
    }
}

fn text_fingerprint(text: Option<&str>) -> String {
    text.map(|t| {
        Sha256::digest(t.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    })
    .unwrap_or_default()
}

/// What a project's reading compares: its file, and what its team sets on it (TS-13).
fn seen_of(text: Option<&str>, team: Option<&crate::team_settings::Layers>) -> String {
    let file = text_fingerprint(text);
    match team.map(|t| t.fingerprint()).filter(|t| !t.is_empty()) {
        Some(t) => format!("{file}+{t}"),
        None => file,
    }
}

/// Reads the file into the project: what it sets applied, or why it cannot be read. Then what the project's team sets
/// (TS-13, §6.1): its `defaults` and the commands this device accepted under the file and the device (rank 2), its
/// `enforced` over them (rank 5).
fn read_into(
    p: &mut Project,
    text: Option<&str>,
    locks: &crate::locks::Locks,
    team: Option<&crate::team_settings::Layers>,
) -> Applied {
    p.shared.seen = Some(seen_of(text, team));
    let mut applied = match text.map(read) {
        None => {
            p.shared.file = None;
            Applied::default()
        }
        Some(Ok(r)) => apply_locked(p, &r, locks),
        Some(Err(w)) => {
            p.shared.file = Some(SharedFile {
                error: Some(w),
                version: VERSION,
                ..Default::default()
            });
            Applied::default()
        }
    };
    if let Some(team) = team {
        apply_team(p, team, locks, &mut applied);
    }
    // The key `team` (TS-7): checked, never reached; one that does not pass is told and shows no band.
    p.shared.team = None;
    if let Some(file) = p.shared.file.as_mut() {
        match team_hint(&file.values) {
            Ok(hint) => p.shared.team = hint,
            Err(why) => file.warnings.push(warn(None, why)),
        }
    }
    applied
}

/// The file's « Dossier des worktrees » left aside when it is in another project's folder, and said: the one from before
/// stays, or the default when that one is there too.
fn refuse_worktrees_in_another(
    p: &mut Project,
    before: &Project,
    others: &[String],
    applied: &mut Applied,
) {
    const DIR: &str = "worktrees.dir";
    let by_file = !p.shared.local.iter().any(|k| k == DIR)
        && p.shared
            .file
            .as_ref()
            .is_some_and(|f| f.values.contains_key(DIR));
    if !by_file && p.worktree_dir == before.worktree_dir {
        return;
    }
    let problem = |dir: &str| crate::paths::worktrees_root_in_another(&p.path, dir, others);
    let Some(why) = problem(&p.worktree_dir) else {
        return;
    };
    let kept = match problem(&before.worktree_dir) {
        None => before.worktree_dir.clone(),
        Some(_) => String::new(),
    };
    p.worktree_dir = kept;
    applied.changed.retain(|k| k != DIR);
    if let Some(file) = p.shared.file.as_mut() {
        file.warnings.push(warn(None, format!("{DIR} : {why}")));
    }
}

/// What the team `name` sets on the plugins of its project (`plugins.<id>.<key>`, ESC-532): what the page Plugins of the
/// project marks, and what `settings/get` ranks. None when it sets nothing on them.
fn team_plugins(
    name: &str,
    layers: &crate::team_settings::Layers,
) -> Option<escouade_model::projectfile::TeamPlugins> {
    let pick = |m: &BTreeMap<String, Value>| -> BTreeMap<String, Value> {
        m.iter()
            .filter(|(k, _)| crate::team_settings::plugin_key(k).is_some())
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect()
    };
    let t = escouade_model::projectfile::TeamPlugins {
        team: name.to_owned(),
        defaults: pick(&layers.defaults),
        enforced: pick(&layers.enforced),
    };
    (!t.defaults.is_empty() || !t.enforced.is_empty()).then_some(t)
}

/// What the team `name` says of the parts of its project (`parts.<id>`, ESC-658): `enforced` before the device,
/// `defaults` after the repository (`escouade_model::parts::state`). None when it says nothing of them.
pub(crate) fn team_parts(
    name: &str,
    layers: &crate::team_settings::Layers,
) -> Option<escouade_model::projectfile::TeamPlugins> {
    let pick = |m: &BTreeMap<String, Value>| -> BTreeMap<String, Value> {
        m.iter()
            .filter(|(k, v)| k.starts_with("parts.") && v.is_boolean())
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect()
    };
    let t = escouade_model::projectfile::TeamPlugins {
        team: name.to_owned(),
        defaults: pick(&layers.defaults),
        enforced: pick(&layers.enforced),
    };
    (!t.defaults.is_empty() || !t.enforced.is_empty()).then_some(t)
}

/// What a team sets on its project: rank 2 where the repository's file and the device set nothing, rank 5 over all.
fn apply_team(
    p: &mut Project,
    team: &crate::team_settings::Layers,
    locks: &crate::locks::Locks,
    applied: &mut Applied,
) {
    let in_file: Vec<String> = p
        .shared
        .file
        .as_ref()
        .map(|f| f.keys.clone())
        .unwrap_or_default();
    let mut put = |p: &mut Project, k: &String, v: &Value| {
        if key_of(k).is_none() || file_only(k) || locks.file_refusal(k, v).is_some() {
            return;
        }
        if get(p, k) != *v {
            set(p, k, v);
            applied.changed.push(k.clone());
        }
    };
    for (k, v) in team.defaults.iter().chain(team.accepted.iter()) {
        if !in_file.contains(k) && !p.shared.local.contains(k) {
            put(p, k, v);
        }
    }
    for (k, v) in &team.enforced {
        // A command is never imposed (refused at the reading by escouade-team): a key that runs is left out here too.
        if key_of(k).is_some_and(|x| x.command) {
            continue;
        }
        p.shared.local.retain(|l| l != k);
        put(p, k, v);
    }
}

/// Why a change of a project is refused: a key its team imposes (rank 5), changed.
pub fn team_refusal(
    after: &Project,
    team: &str,
    layers: &crate::team_settings::Layers,
) -> Option<String> {
    let key = layers
        .enforced
        .iter()
        .find(|(k, v)| key_of(k).is_some_and(|x| !x.command) && get(after, k) != **v)?
        .0;
    Some(tr!(
        "Ce réglage est imposé par l’équipe {team} ({key}) : il ne se change pas sur ce poste.",
        "This setting is imposed by the team {team} ({key}): it cannot be changed on this device."
    ))
}

/// The longest name of a team the band shows.
const TEAM_NAME_MAX: usize = 60;

/// A character that changes the direction of the text, or hides itself (`U+202E` makes « moc.emca » read « acme.com »):
/// never shown from a repository.
fn hidden_char(c: char) -> bool {
    c.is_control()
        || matches!(c,
            '\u{061C}' | '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2069}' | '\u{FEFF}')
}

/// A team's name as a repository gives it, made safe to show: no control, direction or hidden character, the spaces
/// made one, `TEAM_NAME_MAX` characters at most (an ellipsis after).
pub fn clean_team_name(raw: &str) -> String {
    let plain: String = raw
        .chars()
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .filter(|c| !hidden_char(*c))
        .collect();
    let words: Vec<&str> = plain.split(' ').filter(|w| !w.is_empty()).collect();
    let joined = words.join(" ");
    if joined.chars().count() <= TEAM_NAME_MAX {
        return joined;
    }
    let cut: String = joined.chars().take(TEAM_NAME_MAX - 1).collect();
    format!("{}…", cut.trim_end())
}

fn hex32(v: Option<&Value>) -> Option<String> {
    let s = v?.as_str()?.trim().to_ascii_lowercase();
    (s.len() == 32 && s.chars().all(|c| c.is_ascii_hexdigit())).then_some(s)
}

/// The key `team` of a file, as read (TS-7), checked: none when the file has none, Err with why when it does not pass
/// (its address is not one of a team server, its id is not one). Its address is checked as the app checks one typed
/// (https, http on this machine only, no path, no user nor password in it), never reached here.
pub fn team_hint(values: &BTreeMap<String, Value>) -> Result<Option<TeamHint>, String> {
    let any = values.keys().any(|k| k.starts_with("team."));
    if !any {
        return Ok(None);
    }
    let server = values
        .get("team.server")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let (base, host) = crate::teams::address(server).map_err(|e| format!("team.server : {e}"))?;
    let team = hex32(values.get("team.id")).ok_or_else(|| {
        tr!(
            "team.id : l’id d’une équipe s’écrit en 32 chiffres hexadécimaux",
            "team.id: a team’s id is 32 hexadecimal digits"
        )
    })?;
    let project = match values.get("team.project") {
        None => None,
        Some(v) => Some(hex32(Some(v)).ok_or_else(|| {
            tr!(
                "team.project : l’id d’un projet de la liste s’écrit en 32 chiffres hexadécimaux",
                "team.project: the id of a project of the list is 32 hexadecimal digits"
            )
        })?),
    };
    let name = clean_team_name(
        values
            .get("team.name")
            .and_then(Value::as_str)
            .unwrap_or_default(),
    );
    let name = if name.is_empty() { host.clone() } else { name };
    let fingerprint: String = Sha256::digest(format!("{base}\n{team}").as_bytes())
        .iter()
        .take(12)
        .map(|b| format!("{b:02x}"))
        .collect();
    Ok(Some(TeamHint {
        server: base,
        host,
        team,
        project,
        name,
        fingerprint,
    }))
}

/// What the key `team` of a file holds, as the attachment writes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TeamKey {
    pub server: String,
    pub id: String,
    pub project: Option<String>,
    pub name: String,
}

/// The file with its key `team` set (`Some`) or taken out (`None`), the rest of it kept.
pub fn write_team(existing: Option<&str>, key: Option<&TeamKey>) -> Result<String> {
    let Some(k) = key else {
        let Some(text) = existing.filter(|t| !t.trim().is_empty()) else {
            return Ok(String::new());
        };
        let doc = Document::from_str(text).map_err(|e| anyhow::anyhow!("{e}"))?;
        if let Some(root) = doc.as_mapping() {
            root.remove(TEAM);
        }
        let mut out = doc.to_string();
        if !out.ends_with('\n') {
            out.push('\n');
        }
        return Ok(out);
    };
    let mut values = vec![
        ("team.server", json!(k.server)),
        ("team.id", json!(k.id)),
        ("team.name", json!(clean_team_name(&k.name))),
    ];
    if let Some(p) = &k.project {
        values.push(("team.project", json!(p)));
    }
    let text = write(existing, &values)?;
    if k.project.is_some() {
        return Ok(text);
    }
    // No project of the list: the one an earlier attachment wrote goes.
    let doc = Document::from_str(&text).map_err(|e| anyhow::anyhow!("{e}"))?;
    if let Some(g) = doc.as_mapping().and_then(|r| r.get_mapping(TEAM)) {
        g.remove("project");
    }
    let mut out = doc.to_string();
    if !out.ends_with('\n') {
        out.push('\n');
    }
    Ok(out)
}

/// What the file had set of the mode and the harness (`reposettings::HELD_KEYS`) back to their default, the trust of the
/// repository's settings taken back or lost (ESC-933, ESC-945); a value the user chose on this machine stays.
fn release_held(p: &mut Project) {
    let blank = crate::core::blank_project(&p.path);
    for k in crate::reposettings::HELD_KEYS {
        let of_file = p
            .shared
            .file
            .as_ref()
            .is_some_and(|f| f.values.contains_key(*k));
        if of_file && !p.shared.local.iter().any(|l| l == k) {
            set(p, k, &get(&blank, k));
        }
    }
}

/// A project as `blank_project` makes it, with the file of its folder applied: what the new
/// project's assistant starts from (its commands never: they wait for the project; nor its mode and
/// harness, which wait for the trust of the repository's settings, ESC-933).
pub fn preview(path: &str) -> Option<Project> {
    let path = path.trim().trim_end_matches(['\\', '/']);
    let text = file_text(path)?;
    let mut p = crate::core::blank_project(path);
    p.shared.repo_untrusted = true;
    read_into(&mut p, Some(&text), &crate::locks::Locks::default(), None);
    Some(p)
}

impl Core {
    /// Reads the project's `.escouade.yml` if it changed since last read (always when `opened`, the
    /// project just added), and applies it; says what it did. The project, when anything changed.
    pub fn read_shared(self: &Arc<Self>, project_id: &str, opened: bool) -> Option<Project> {
        let path = self.project(project_id).ok()?.path;
        let text = file_text(&path);
        // The settings its repository gives the harnesses (ESC-933), read off the projects' lock.
        let (mut folder, prints) = crate::reposettings::read_folder(std::path::Path::new(&path));
        // Taken before the projects, never under their lock.
        let locks = self.locks_for(project_id);
        let named = self.team_layers_for(project_id);
        let team = named.as_ref().map(|(_, l)| l.clone());
        let (before, after, applied) = {
            let mut projects = self.projects.write();
            let others: Vec<String> = projects
                .iter()
                .filter(|p| p.id != project_id)
                .map(|p| p.path.clone())
                .collect();
            let p = projects.iter_mut().find(|p| p.id == project_id)?;
            // Read again when its settings for the harnesses changed too (a pull brought some, say).
            let settings_before = p
                .shared
                .repo_settings
                .as_ref()
                .map(|r| {
                    (
                        r.files.clone(),
                        r.api_address.clone(),
                        r.fingerprint.clone(),
                    )
                })
                .unwrap_or_default();
            // A project trusted with no fingerprints yet (of before ESC-945) takes them at once.
            let to_take = !p.shared.repo_untrusted && p.shared.repo_trusted_files.is_none();
            if !opened
                && !to_take
                && p.shared.seen.as_deref() == Some(&seen_of(text.as_deref(), team.as_ref()))
                && settings_before
                    == (
                        folder.files.clone(),
                        folder.api_address.clone(),
                        folder.fingerprint.clone(),
                    )
            {
                return None;
            }
            let before = p.clone();
            // The trust held to what it was given to (ESC-945): a file changed since takes it back, and with it the
            // mode and harness of the file, as when the user takes it back.
            let (changed, lost) = crate::reposettings::hold(&mut p.shared, &prints);
            if lost {
                release_held(p);
            }
            folder.changed = changed;
            let mut applied = read_into(p, text.as_deref(), &locks, team.as_ref());
            p.shared.repo_settings = crate::reposettings::view(&folder, applied.held.clone());
            refuse_worktrees_in_another(p, &before, &others, &mut applied);
            p.shared.team_plugins = named.as_ref().and_then(|(n, l)| team_plugins(n, l));
            p.shared.team_parts = named.as_ref().and_then(|(n, l)| team_parts(n, l));
            (before, p.clone(), applied)
        };
        // The private network's list its team imposes (RP-5): written on a server, as the team says it now.
        self.settle_network_list(project_id);
        let file = after.shared.file.as_ref();
        let was = before.shared.file.as_ref();
        let name = &after.name;
        // Read at the start of the app (`seen` empty): only what changed since is said.
        let first = before.shared.seen.is_none() && !opened;
        let pending = file.and_then(|f| f.pending.as_ref());
        let pending_new = pending.is_some_and(|n| {
            was.and_then(|f| f.pending.as_ref())
                .is_none_or(|o| o.hash != n.hash)
        });
        let error = file.and_then(|f| f.error.as_ref());
        let toast = |text: String| self.hub.emit(UiEvent::Toast { text });
        if let Some(e) = error {
            if opened || was.and_then(|f| f.error.as_ref()) != Some(e) {
                let at = e.line.map(|l| format!(" ({l})")).unwrap_or_default();
                toast(format!("{name} · {}{at}", e.text));
            }
        } else if opened && file.is_some() {
            // The plugins it proposes that this machine lacks (PLG-14): named in Settings › Project.
            let proposed = file
                .and_then(|f| f.values.get(RECOMMENDED))
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .filter(|id| self.plugins.get(id, crate::i18n::Lang::En).is_none())
                .count();
            if proposed > 0 {
                toast(tr_n!(
                    proposed,
                    "{name} propose {proposed} plugin : Réglages › Projets › Projet.",
                    "{name} propose {proposed} plugins : Réglages › Projets › Projet.",
                    "{name} proposes {proposed} plugin: Settings › Projects › Project.",
                    "{name} proposes {proposed} plugins: Settings › Projects › Project."
                ));
            }
            toast(if pending.is_some() {
                tr!(
                    "{name} : réglages lus dans {FILE}. Ses commandes attendent ton accord (Réglages › Projets › Équipe).",
                    "{name}: settings read from {FILE}. Its commands wait for your approval (Settings › Projects › Team)."
                )
            } else {
                tr!(
                    "{name} : réglages lus dans {FILE}.",
                    "{name}: settings read from {FILE}."
                )
            });
        } else if !opened {
            let n = applied.changed.len();
            if n > 0 {
                toast(tr_n!(
                    n,
                    "{name} : {FILE} relu, {n} réglage appliqué.",
                    "{name} : {FILE} relu, {n} réglages appliqués.",
                    "{name}: {FILE} read again, {n} setting applied.",
                    "{name}: {FILE} read again, {n} settings applied."
                ));
            }
            if pending_new && !first {
                toast(tr!(
                    "{name} : les commandes de {FILE} ont changé et attendent ton accord (Réglages › Projets › Équipe).",
                    "{name}: the commands of {FILE} changed and wait for your approval (Settings › Projects › Team)."
                ));
            }
        }
        let mut same = before.clone();
        same.shared.seen = after.shared.seen.clone();
        if serde_json::to_value(&same).ok() == serde_json::to_value(&after).ok() {
            return None;
        }
        self.hub.emit(UiEvent::Project {
            project: after.clone(),
        });
        self.request_save();
        if before.worktree_dir != after.worktree_dir {
            self.watch_project(&after);
        }
        if !applied.changed.is_empty() {
            self.schedule();
        }
        // « Pas de workflow pour ce projet » set or undone by the file (ESC-309): followed at once.
        if before.workflows_enabled != after.workflows_enabled {
            self.workflow_fixes_changed(&after.id);
        }
        // Its parts proposed otherwise by the file or its team (ESC-658), while this device chose nothing: followed.
        self.parts_changed(&before, &after);
        // Made private by the file: what runs of its agents on a harness not turned on there stops, said (ESC-582), and of
        // every project’s agents on a third party’s harness (SEC-02b).
        if after.private && !before.private {
            self.settle_harnesses_in(&after.id);
            self.settle_third_party();
        }
        Some(after)
    }

    /// « Faire confiance à ces commandes »: the file's commands, if they are still those the user
    /// read (`hash`), apply and run from now on.
    pub fn trust_shared(self: &Arc<Self>, project_id: &str, hash: &str) -> Result<Project> {
        self.read_shared(project_id, false);
        {
            let mut projects = self.projects.write();
            let p = projects
                .iter_mut()
                .find(|p| p.id == project_id)
                .ok_or_else(project_not_found)?;
            let now = p
                .shared
                .file
                .as_ref()
                .and_then(|f| f.pending.as_ref())
                .map(|x| x.hash.clone());
            if now.as_deref() != Some(hash) {
                bail!(tr!(
                    "Les commandes de {FILE} ont changé depuis : relis-les.",
                    "The commands of {FILE} changed since: read them again."
                ));
            }
            p.shared.trusted = hash.to_string();
            p.shared.seen = None;
            // Each command trusted, by its program and fingerprint, to the audit of the project's team (AU-4).
            let commands = p
                .shared
                .file
                .as_ref()
                .and_then(|f| f.pending.as_ref())
                .map(|x| x.commands.clone())
                .unwrap_or_default();
            drop(projects);
            for (key, v) in &commands {
                self.audit_project(
                    project_id,
                    crate::teamaudit::command(
                        true,
                        key,
                        &crate::teamaudit::command_text(v),
                        "repository",
                    ),
                );
            }
        }
        self.read_shared(project_id, false);
        self.project(project_id)
    }

    /// « Faire confiance aux réglages d’agent du dépôt » (ESC-933), or that trust taken back: the settings its repository
    /// gives the harnesses, and the mode and harness of its `.escouade.yml`, taken from the next start of each agent, or
    /// left out again. Taken back, what the file had set of the mode and the harness goes back to the default (a value
    /// the user chose on this machine stays).
    pub fn trust_repo(self: &Arc<Self>, project_id: &str, trusted: bool) -> Result<Project> {
        self.trust_repo_seen(project_id, trusted, None)
    }

    /// `trust_repo`, given to what the window showed (ESC-945): `fingerprint`, that of `RepoSettings` as read then,
    /// refused when the folder's settings changed since. The trust holds to the fingerprints of its files, each version
    /// trusted kept; taken back, they are forgotten.
    pub fn trust_repo_seen(
        self: &Arc<Self>,
        project_id: &str,
        trusted: bool,
        fingerprint: Option<&str>,
    ) -> Result<Project> {
        let path = self.project(project_id)?.path;
        // Read off the projects' lock: what is trusted is what was checked.
        let (folder, prints) = crate::reposettings::read_folder(std::path::Path::new(&path));
        if trusted && fingerprint.is_some_and(|f| f != folder.fingerprint) {
            bail!(tr!(
                "Les réglages d’agent du dépôt ont changé depuis : relis-les.",
                "The repository’s agent settings changed since: read them again."
            ));
        }
        {
            let mut projects = self.projects.write();
            let p = projects
                .iter_mut()
                .find(|p| p.id == project_id)
                .ok_or_else(project_not_found)?;
            p.shared.repo_untrusted = !trusted;
            if trusted {
                let kept = p
                    .shared
                    .repo_trusted_files
                    .get_or_insert_with(BTreeMap::new);
                crate::reposettings::trust_prints(kept, &prints);
            } else {
                p.shared.repo_trusted_files = None;
                release_held(p);
            }
            // Read again below, the file's keys held or applied as the trust says now.
            p.shared.seen = None;
        }
        self.request_save();
        self.read_shared(project_id, false);
        let project = self.project(project_id)?;
        self.hub.emit(UiEvent::Project {
            project: project.clone(),
        });
        Ok(project)
    }

    /// « Plus tard » on the band that asks for the trust of the repository's settings (ESC-933): not shown again.
    pub fn dismiss_repo_band(self: &Arc<Self>, project_id: &str) -> Result<Project> {
        {
            let mut projects = self.projects.write();
            let p = projects
                .iter_mut()
                .find(|p| p.id == project_id)
                .ok_or_else(project_not_found)?;
            p.shared.repo_band_dismissed = true;
        }
        self.request_save();
        let project = self.project(project_id)?;
        self.hub.emit(UiEvent::Project {
            project: project.clone(),
        });
        Ok(project)
    }

    /// Writes the keys given (all of them: « Exporter vers .escouade.yml ») with the project's
    /// values into its file: they are no longer kept apart on this machine, and the commands written
    /// are trusted (they are the project's).
    pub fn write_shared(
        self: &Arc<Self>,
        project_id: &str,
        keys: Option<Vec<String>>,
    ) -> Result<Project> {
        let p = self.project(project_id)?;
        // A value the policies bound here is not written (TS-11): asked by name, refused and said.
        if let Some(k) = keys
            .iter()
            .flatten()
            .find(|k| self.locks_for(project_id).bounds_file_key(k))
        {
            self.audit_project(
                project_id,
                crate::teamaudit::lock_refused(&[k.as_str()], "export"),
            );
            bail!(tr!(
                "{k} n'est pas écrit dans {FILE} : sa valeur est bornée par la stratégie de ce poste.",
                "{k} is not written into {FILE}: its value is bounded by this device's policy."
            ));
        }
        let values: Vec<(&str, Value)> = match &keys {
            None => export_values_locked(&p, &self.locks_for(project_id)),
            Some(keys) => keys
                .iter()
                .filter_map(|k| key_of(k))
                .map(|k| (k.path, get(&p, k.path)))
                // What is not written stays kept on this machine (`forget_kept` below).
                .filter(|(k, v)| writable(k, v))
                .collect(),
        };
        let file = file_to_write(&p.path)?;
        let text = write(file_text(&p.path).as_deref(), &values)?;
        std::fs::write(file, text)?;
        self.forget_kept(project_id, |k| values.iter().any(|(w, _)| *w == k))
    }

    /// The window set `n` keys of the file otherwise: said, and the window told which.
    pub(crate) fn kept_on_machine(&self, p: &Project, n: usize) {
        self.hub.emit(UiEvent::Project { project: p.clone() });
        self.hub.emit(UiEvent::Toast {
            text: tr_n!(
                n,
                "Réglage gardé sur cette machine : il passe devant {FILE}. Réglages › Projets › Équipe peut l'écrire dans le fichier.",
                "{n} réglages gardés sur cette machine : ils passent devant {FILE}. Réglages › Projets › Équipe peut les écrire dans le fichier.",
                "Setting kept on this machine: it goes before {FILE}. Settings › Projects › Team can write it into the file.",
                "{n} settings kept on this machine: they go before {FILE}. Settings › Projects › Team can write them into the file."
            ),
        });
    }

    /// « Reprendre la valeur du fichier »: the key is no longer kept apart on this machine.
    pub fn unkeep_shared(self: &Arc<Self>, project_id: &str, key: &str) -> Result<Project> {
        self.forget_kept(project_id, |k| k == key)
    }

    /// The keys `gone` says are no longer kept apart: the file read again applies them.
    fn forget_kept(
        self: &Arc<Self>,
        project_id: &str,
        gone: impl Fn(&str) -> bool,
    ) -> Result<Project> {
        {
            let mut projects = self.projects.write();
            let p = projects
                .iter_mut()
                .find(|p| p.id == project_id)
                .ok_or_else(project_not_found)?;
            p.shared.local.retain(|k| !gone(k));
            p.shared.seen = None;
        }
        self.request_save();
        // Told to the window even when nothing else changed: what it marks did.
        if self.read_shared(project_id, false).is_none() {
            let p = self.project(project_id)?;
            self.hub.emit(UiEvent::Project { project: p });
        }
        self.project(project_id)
    }
}
