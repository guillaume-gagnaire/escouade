//! « Vue Grok Build » (GB-4, docs/GROK-BUILD.md §3.6): the launch of `grok`'s own interface in a terminal
//! (`terminal/launch`). The core checks it, writes its files and keeps the PTY.
//!
//! - Its session is the agent's, resumed from the `GROK_HOME` its process kept it in (`--resume <id>`); a new agent starts
//!   one under the id Escouade gives it (`--session-id <uuid>`). Its `GROK_HOME` is the agent's: its account's folder,
//!   where its sign-in and its sessions are (`TerminalParams::home`, the core's `TerminalView::home_is_account`).
//! - Its hooks are HTTP hooks to Escouade's server (`ESCOUADE_HOOK_URL`), in `<GROK_HOME>/hooks/escouade.json`: those of
//!   `GROK_HOME` are personal, they run with no trust of the folder to give. Never in the project's `.grok/hooks/` (whose
//!   hooks wait for the trust `--trust` gives, which Escouade never gives), never `--trust`. Their token is the variable
//!   of the interface's (`ESCOUADE_HOOK_TOKEN`), named in the file (`${…}`, `allowedEnvVars`, as Claude Code's HTTP hooks
//!   take it), never its value: an agent of the same account without it is refused by Escouade's server [à vérifier,
//!   GB-7: that `grok` expands it in a header]. The core takes the file away when the interface is over.
//! - No update of its own (`--no-auto-update`, `GROK_DISABLE_AUTOUPDATER`), nor the MCP servers and hooks of Claude Code
//!   and Cursor (the variables of its agents' launches).
//! - Escouade's MCP server is given to its agents by ACP (`session/new`) alone: its interface has no option for it that
//!   keeps the token out of a file of the account's, and goes without it, said as it opens.

use escouade_plugin_protocol::engine::{
    EnvVar, FileToWrite, Launch, TerminalLaunch, TerminalParams,
};
use serde_json::{json, Value};

/// The file of Escouade's hooks, under the agent's `GROK_HOME`.
pub const HOOKS_FILE: &str = "hooks/escouade.json";

/// The events Escouade listens to: the user's message, each tool before and after, what waits for the user, the end of
/// a turn, the end of the session.
pub const EVENTS: [&str; 6] = [
    "UserPromptSubmit",
    "PreToolUse",
    "PostToolUse",
    "Notification",
    "Stop",
    "SessionEnd",
];

/// How long a hook may take, in seconds: Escouade answers at once.
const HOOK_TIMEOUT: u64 = 5;

/// `dir` and `name`, by the separator `dir` is written with.
fn joined(dir: &str, name: &str) -> String {
    let sep = if dir.contains('\\') { "\\" } else { "/" };
    format!(
        "{}{sep}{}",
        dir.trim_end_matches(['/', '\\']),
        name.replace('/', sep)
    )
}

/// Its hooks: an HTTP call of each event to `url` (`?event=<name>`, the core's way to read an event its payload would
/// name otherwise), with the token of the variable `token_var`.
pub fn hooks(url: &str, token_var: &str) -> Value {
    let mut hooks = serde_json::Map::new();
    for event in EVENTS {
        hooks.insert(
            event.to_string(),
            json!([{ "hooks": [{
                "type": "http",
                "url": format!("{url}?event={event}"),
                "headers": { "Authorization": format!("Bearer ${{{token_var}}}") },
                "allowedEnvVars": [token_var],
                "timeout": HOOK_TIMEOUT,
            }] }]),
        );
    }
    json!({ "hooks": hooks })
}

/// Whether `value` can follow an option as it is: no option of its own, no line break.
fn plain(value: &str) -> bool {
    !value.trim().is_empty() && !value.starts_with('-') && !value.contains(['\n', '\r'])
}

/// The variables of its agents' launches, as its manifest gives them: no update of its own, nor the MCP servers and
/// hooks of Claude Code and Cursor.
fn agents_env() -> Vec<(String, String)> {
    escouade_acp::plugin::harnesses_of(crate::MANIFEST)
        .into_iter()
        .next()
        .and_then(|h| h.acp)
        .map(|acp| acp.env.into_iter().collect())
        .unwrap_or_default()
}

/// The arguments of its interface: its session, no update, its model and effort, its mode, the instructions added.
pub fn args(p: &TerminalParams) -> Vec<String> {
    let mut a: Vec<String> = Vec::new();
    match (&p.session, &p.fork_of, &p.new_session) {
        (Some(s), _, _) => a.extend(["--resume".into(), s.clone()]),
        (None, Some(f), _) => a.extend(["--resume".into(), f.clone(), "--fork-session".into()]),
        (None, None, Some(s)) => a.extend(["--session-id".into(), s.clone()]),
        (None, None, None) => {}
    }
    a.push("--no-auto-update".into());
    if plain(&p.model) {
        a.extend(["-m".into(), p.model.clone()]);
    }
    if plain(&p.effort) {
        a.extend(["--effort".into(), p.effort.clone()]);
    }
    match p.mode.as_str() {
        "plan" => a.push("--plan".into()),
        "acceptEdits" => a.extend(["--permission-mode".into(), "acceptEdits".into()]),
        // Held by the core unless « Autoriser le mode Bypass » (`bypass::BYPASS_ARGS`).
        "bypassPermissions" => a.push("--always-approve".into()),
        _ => {}
    }
    if let Some(text) = p.append_prompt.as_deref().filter(|t| !t.trim().is_empty()) {
        let one_line = text.split_whitespace().collect::<Vec<_>>().join(" ");
        a.extend(["--rules".into(), one_line]);
    }
    a
}

/// What its interface does not do, as it opens, in `lang`.
fn warn(p: &TerminalParams) -> Option<String> {
    p.escouade.as_ref()?;
    Some(match p.lang.as_str() {
        "en" => "In its terminal view, Grok Build has none of Escouade’s tools (its MCP server): back in Escouade’s view, \
                 the agent has them again."
            .to_string(),
        _ => "Dans sa vue terminal, Grok Build n’a pas les outils d’Escouade (son serveur MCP) : de retour dans la vue \
              d’Escouade, l’agent les retrouve."
            .to_string(),
    })
}

/// Its interface's launch, in the agent's `GROK_HOME` (`p.home`, its account's folder): its hooks written there.
pub fn launch(p: &TerminalParams) -> TerminalLaunch {
    let mut env = agents_env();
    env.push((p.hook_url_var.clone(), p.hook_url.clone()));
    let mut files = Vec::new();
    if let Some(home) = p.home.as_deref().filter(|h| !h.is_empty()) {
        env.push(("GROK_HOME".into(), home.to_string()));
        files.push(FileToWrite {
            path: joined(home, HOOKS_FILE),
            text: serde_json::to_string_pretty(&hooks(&p.hook_url, &p.hook_token_var))
                .unwrap_or_default(),
        });
    }
    TerminalLaunch {
        launch: Launch {
            args: args(p),
            env: env
                .into_iter()
                .map(|(name, value)| EnvVar { name, value })
                .collect(),
            // Nothing in its interface holds it read-only (a discussion of the Docs tab): never said held.
            files,
            ..Launch::default()
        },
        warn: warn(p),
        ..TerminalLaunch::default()
    }
}
