#![doc = include_str!("../README.md")]
//!
//! ## Internals
//!
//! The ACP client of Escouade (Agent Client Protocol v1: JSON-RPC 2.0, one message a line on the agent's input and
//! output), drawn from the one Cursor CLI was driven with (`engine/cursor/`, `agent/cursor.rs` of the app), with what is
//! Cursor's own (`cursor/*`) kept apart in `cursor` (docs/PLUGINS-DESIGN.md §1.1, PLG-6).
//!
//! It holds no process: `Agent` is a state machine that reads what the agent wrote (`Agent::frames`) and answers the
//! normalized items of the conversation (`escouade_plugin_protocol::engine::Item`) and the lines to write back to it
//! (`Item::Write`, or the `writes` of an answer), as the contract of the harnesses in process wants it (INT-9). The plugin
//! `dev.escouade.acp` runs one for each agent of a harness a manifest describes
//! (`contributes.harnesses[].acp`).
//!
//! `plugin` is the service of the protocol around them, which a plugin of a harness on this client runs.
//!
//! The helpers at the top are those of the ACP harnesses, and of Antigravity CLI, whose client puts its stream in the
//! form of this one (`plugins/antigravity`, INT-10.8).

pub mod agent;
pub mod cursor;
mod files;
pub mod gemini;
pub mod git;
pub mod grok;
pub mod limits;
pub mod paths;
pub mod plugin;
pub mod questions;
pub mod terminal;
mod texts;
pub mod tools;
pub mod vibe;
pub mod view;

pub use agent::Agent;
pub use tools::{call_id, content_text, diff_of, line_hunks, tool_of};

use serde_json::{json, Value};

/// The version of ACP Escouade speaks.
pub const PROTOCOL: u64 = 1;

/// The name of Escouade's MCP server, as its agents know it.
pub const SERVER: &str = "escouade";

/// What `session/new` and `session/load` are given of MCP servers: Escouade's (its address and token; the token in a
/// header, on the process's input, never its command line), or none. An entry of the user's of that name is replaced
/// by it (tried with Cursor CLI).
pub fn mcp_servers(escouade: Option<(&str, &str)>) -> Value {
    match escouade {
        Some((url, token)) => json!([{
            "type": "http", "name": SERVER, "url": url,
            "headers": [{ "name": "Authorization", "value": format!("Bearer {token}") }],
        }]),
        None => json!([]),
    }
}

/// The instructions added to an agent (a ticket's protocol), as they go before its first message: ACP has no system
/// message, and `session/load` keeps them (tried with Cursor CLI).
pub fn preamble(instructions: &str) -> String {
    format!("<instructions>\n{}\n</instructions>", instructions.trim())
}

/// What was said in the agent's own interface (« Vue Cursor », the core's relay), as it goes before its next message.
pub fn relayed(relay: &str) -> String {
    format!("<relais_escouade>\n{}\n</relais_escouade>", relay.trim())
}

/// The option of a permission (`session/request_permission`) of `kind` (`allow_once`, `allow_always`, `reject_once`),
/// by the id the agent gave it.
pub fn option_of(params: &Value, kind: &str) -> String {
    params["options"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|o| o["kind"] == kind)
        .and_then(|o| o["optionId"].as_str())
        .map(str::to_string)
        .unwrap_or_else(|| kind.replace('_', "-"))
}

/// Whether the system of `path` ignores the case of its paths. A module is compiled for no system and runs on all of them:
/// there, the path itself tells.
fn case_ignored(path: &str) -> bool {
    if cfg!(target_family = "wasm") {
        windows_path(path)
    } else {
        cfg!(windows)
    }
}

/// Whether `path` is a path of Windows: a drive, or the two backslashes of a share.
fn windows_path(path: &str) -> bool {
    let b = path.as_bytes();
    path.starts_with(r"\\") || (b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':')
}

/// Whether `text` (a path, a command) names `path` or a path under it, whatever its separators and, under Windows, its
/// case. A guard: a longer name that starts alike counts too.
pub fn names(text: &str, path: &str) -> bool {
    let folded = case_ignored(path);
    let norm = |s: &str| {
        let s = s.replace('\\', "/");
        let s = s.trim_end_matches('/').to_string();
        if folded {
            s.to_lowercase()
        } else {
            s
        }
    };
    let p = norm(path);
    !p.is_empty() && norm(text).contains(&p)
}

/// « Projet privé » (ESC-140): whether the permission an agent asks (`params` of `session/request_permission`) names a
/// path of `fence` (as its program names them): its command, its title, the files it writes or reads. A command can
/// reach a path it does not name: a guard, not a barrier; what holds is the files read and written through the client
/// (`Agent`, `fs/*`).
pub fn fenced(params: &Value, fence: &[String]) -> bool {
    if fence.is_empty() {
        return false;
    }
    let tc = &params["toolCall"];
    let mut texts: Vec<&str> = tc["title"].as_str().into_iter().collect();
    for v in tc["rawInput"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(_, v)| v)
    {
        texts.extend(v.as_str());
    }
    for k in ["content", "locations"] {
        texts.extend(
            tc[k]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|c| c["path"].as_str()),
        );
    }
    texts.iter().any(|t| fence.iter().any(|p| names(t, p)))
}

/// A path as `inside` reads it: whether it starts at a root, and its parts with its `.` and `..` resolved. None when it climbs
/// over where it starts.
fn parts_of(path: &str, windows: bool) -> Option<(bool, Vec<String>)> {
    let path = path.replace('\\', "/");
    let path = if windows { path.to_lowercase() } else { path };
    let mut parts = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            part => parts.push(part.to_string()),
        }
    }
    Some((path.starts_with('/'), parts))
}

/// Whether `path` is in the folder `dir` (or is it), whatever its slashes and, under Windows, its case. Read from its words
/// alone, a module having no disk to ask: `dir/../other` is not in `dir`, and a link is not followed. What it says lets a
/// write through without a card: a path it cannot place is in nothing.
pub fn inside(path: &str, dir: &str) -> bool {
    let windows = windows_path(path) || windows_path(dir);
    let (Some((rooted, p)), Some((root, d))) = (parts_of(path, windows), parts_of(dir, windows))
    else {
        return false;
    };
    !d.is_empty() && rooted == root && p.starts_with(&d)
}

/// Whether `path` is in the git folder of a folder under `dir`, the agent's: `.git` whatever its case, the file `.git` of a
/// worktree too, and the names Windows takes for it (`.git.`, `.git::$INDEX_ALLOCATION`, `git~1`). A write there is no
/// work of the agent's: it runs with what `git` runs next (`hooks`, `config`). What cannot be placed is in it.
pub fn in_git_folder(path: &str, dir: &str) -> bool {
    let (Some((_, p)), Some((_, d))) = (parts_of(path, true), parts_of(dir, true)) else {
        return true;
    };
    let name = |part: &String| {
        let part = part.split(':').next().unwrap_or(part);
        let part = part.trim_end_matches(['.', ' ']);
        part == ".git" || part == "git~1"
    };
    p.strip_prefix(d.as_slice()).unwrap_or(&p).iter().any(name)
}

/// Whether `path` is in a folder (or is a file) of an agent's own configuration under `dir`: its hooks, its MCP servers and
/// its skills, run at the next start of any agent in that folder (`.vibe`, `.gemini`, `.claude`, `.husky`…). A write there
/// is no work of the agent's, even in a mode that lets its edits through: it asks. Names folded as `in_git_folder` does,
/// and the short names Windows gives them (`CLAUDE~1`, `MCP~1.JSO`); what cannot be placed is in it.
///
/// `.claude/worktrees/<name>/` is the root of a worktree, where a subagent or a lead works on files: what follows is judged
/// as from there (`.claude/worktrees/x/src/a` is none, `.claude/worktrees/x/.gemini/a` is).
pub fn in_config_folder(path: &str, dir: &str) -> bool {
    let (Some((_, p)), Some((_, d))) = (parts_of(path, true), parts_of(dir, true)) else {
        return true;
    };
    let name = |part: &str| {
        let part = part.split(':').next().unwrap_or(part);
        let part = part.trim_end_matches(['.', ' ']);
        CONFIG_NAMES.contains(&part) || part.starts_with(".goose") || short_config_name(part)
    };
    let mut rest = p.strip_prefix(d.as_slice()).unwrap_or(&p);
    let mut in_worktree = false;
    while let [part, after @ ..] = rest {
        match after {
            [worktrees, root, inner @ ..]
                if part == ".claude"
                    && worktrees == "worktrees"
                    && !inner.is_empty()
                    && !name(root)
                    && !climbs(root) =>
            {
                in_worktree = true;
                rest = inner;
            }
            _ if name(part) || (in_worktree && climbs(part)) => return true,
            _ => rest = after,
        }
    }
    false
}

/// Whether Windows may read `part` as `..`: dots and spaces alone (`...`, `.. `). In a worktree, it may lead out of it.
fn climbs(part: &str) -> bool {
    part.trim_end_matches(['.', ' ']).is_empty()
}

/// The names of `in_config_folder`, `.goose*` aside.
const CONFIG_NAMES: [&str; 9] = [
    ".vibe",
    ".gemini",
    ".agents",
    ".husky",
    ".githooks",
    ".claude",
    ".cursor",
    ".opencode",
    ".mcp.json",
];

/// Whether `part` (lower case) is a short name (8.3) Windows may have given a name of `in_config_folder`: its first
/// letters without the dot, `~` and a number (`claude~1`, `githoo~1`, `claud~10`), or, once four of a kind are taken, its
/// first two letters and four hexadecimal digits (`cl3a9f~1`); then the first three letters of its extension (`mcp~1.jso`).
fn short_config_name(part: &str) -> bool {
    let (stem, ext) = part.split_once('.').unwrap_or((part, ""));
    let Some((head, number)) = stem.rsplit_once('~') else {
        return false;
    };
    if head.len() < 2 || number.is_empty() || !number.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    let hashed = |long: &str| {
        head.len() == 6
            && head
                .strip_prefix(&long[..2])
                .is_some_and(|hash| hash.bytes().all(|b| b.is_ascii_hexdigit()))
    };
    // `.goose*`: whatever follows, its extension included.
    if head.starts_with("goose") || hashed("goose") {
        return true;
    }
    CONFIG_NAMES.iter().any(|name| {
        let name = name.trim_start_matches('.');
        let (long, long_ext) = name.split_once('.').unwrap_or((name, ""));
        ext == &long_ext[..long_ext.len().min(3)] && (long.starts_with(head) || hashed(long))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_configuration_folders_of_the_agents_are_told() {
        for path in [
            "/w/proj/.vibe/hooks.toml",
            "/w/proj/.gemini/settings.json",
            "/w/proj/.Claude/settings.json",
            "/w/proj/sous/.husky/pre-commit",
            "/w/proj/.mcp.json",
            "/w/proj/.goosehints",
            r"C:\w\proj\.gemini.\settings.json",
        ] {
            assert!(in_config_folder(path, "/w/proj"), "{path}");
        }
        for path in [
            "/w/proj/src/main.rs",
            "/w/proj/vibe/a.txt",
            "/w/proj/.github/ci.yml",
        ] {
            assert!(!in_config_folder(path, "/w/proj"), "{path}");
        }
    }

    #[test]
    fn the_configuration_folders_are_told_by_their_short_names_too() {
        // As Windows gives them (`dir /x`), the second of a kind and the hashed ones it goes on with included.
        for path in [
            r"C:\w\proj\CLAUDE~1\settings.json",
            r"C:\w\proj\claude~2\settings.json",
            r"C:\w\proj\CLAUD~12\settings.json",
            r"C:\w\proj\CL3A9F~1\settings.json",
            r"C:\w\proj\CLAUDE~1.\settings.json",
            r"C:\w\proj\CLAUDE~1::$INDEX_ALLOCATION\settings.json",
            r"C:\w\proj\sous\HUSKY~1\pre-commit",
            "c:/w/proj/GITHOO~1/pre-push",
            "c:/w/proj/GEMINI~1/settings.json",
            "c:/w/proj/VIBE~1/hooks.toml",
            "c:/w/proj/CURSOR~1/mcp.json",
            "c:/w/proj/OPENCO~1/plugin/x.ts",
            "c:/w/proj/AGENTS~1/hooks.json",
            "c:/w/proj/MCP~1.JSO",
            "c:/w/proj/GOOSE~1/config.yaml",
            "c:/w/proj/GOOSEH~1",
            "GEMINI~1/settings.json",
        ] {
            assert!(in_config_folder(path, r"C:\w\proj"), "{path}");
        }
        for path in [
            "c:/w/proj/src/main.rs",
            "c:/w/proj/PROGRA~1/a.txt",
            "c:/w/proj/GITHUB~1/ci.yml",
            "c:/w/proj/MCP~1.TXT",
            "c:/w/proj/claude~",
            "c:/w/proj/claude~ancien/a.txt",
            "c:/w/proj/~1",
            "c:/w/proj/é~1",
        ] {
            assert!(!in_config_folder(path, r"C:\w\proj"), "{path}");
        }
    }

    #[test]
    fn a_worktree_under_claude_is_judged_from_its_root() {
        let there = |path: &str| in_config_folder(&format!("/w/proj/{path}"), "/w/proj");
        for path in [
            ".claude/worktrees/x/src/a.rs",
            ".claude/worktrees/x/a.rs",
            ".Claude/Worktrees/x/src/a.rs",
            ".claude/worktrees/x/src/../b.rs",
            ".claude/worktrees/x/.claude/worktrees/y/src/a.rs",
            "sous/.claude/worktrees/x/src/a.rs",
        ] {
            assert!(!there(path), "{path}");
        }
        for path in [
            ".claude/settings.json",
            ".claude/worktrees",
            ".claude/worktrees/x",
            ".claude/worktrees/x/src/..",
            ".claude/worktrees/x/.claude/settings.json",
            ".claude/worktrees/x/CLAUDE~1/settings.json",
            ".claude/worktrees/x/.gemini/settings.json",
            ".claude/worktrees/x/.mcp.json",
            ".claude/worktrees/x/../../settings.json",
            ".claude/worktrees/x/.../.../settings.json",
            ".claude/worktrees/x/.. /.. /settings.json",
            ".claude/worktrees/x/.claude/worktrees/y/.gemini/a",
            ".claude/worktrees/.gemini/settings.json",
            ".claude/worktreesx/y/src/a.rs",
            ".claude/worktrees./x/src/a.rs",
            ".gemini/.claude/worktrees/x/src/a.rs",
            "CLAUDE~1/worktrees/x/src/a.rs",
        ] {
            assert!(there(path), "{path}");
        }
        // Out of the agent's folder: a worktree beside its own.
        let dir = r"C:\p\.claude\worktrees\x";
        assert!(!in_config_folder(r"C:\p\.claude\worktrees\y\src\a.rs", dir));
        assert!(in_config_folder(r"C:\p\.claude\worktrees\y\.mcp.json", dir));
    }

    #[test]
    fn the_folder_of_the_agent_itself_is_no_configuration() {
        let dir = r"C:\p\.claude\worktrees\x";
        assert!(!in_config_folder(r"C:\p\.claude\worktrees\x\src\a.rs", dir));
        assert!(in_config_folder(
            r"C:\p\.claude\worktrees\x\CLAUDE~1\a",
            dir
        ));
    }

    #[test]
    fn the_git_folder_is_told_whatever_it_is_called() {
        for path in [
            "/w/proj/.git",
            "/w/proj/.git/hooks/pre-commit",
            "/w/proj/.GIT/config",
            "/w/proj/sous/.git/config",
            "/w/proj/a/../.git/config",
            r"C:\w\proj\.Git\config",
            r"C:\w\proj\.git.\config",
            r"C:\w\proj\.git \config",
            r"C:\w\proj\.git::$INDEX_ALLOCATION\config",
            r"C:\w\proj\GIT~1\config",
            "/../../x",
        ] {
            assert!(in_git_folder(path, "/w/proj"), "{path}");
        }
        for path in [
            "/w/proj/.gitignore",
            "/w/proj/.github/ci.yml",
            "/w/proj/.gitattributes",
            "/w/proj/git/config",
            "/w/proj/a.git/config",
        ] {
            assert!(!in_git_folder(path, "/w/proj"), "{path}");
        }
        // A folder of a worktree under a `.git` of its own is not the agent's git folder.
        assert!(!in_git_folder("/p/.git/x/a.txt", "/p/.git/x"));
    }

    #[test]
    fn a_path_that_climbs_out_of_the_folder_is_not_in_it() {
        assert!(!inside("/w/proj/../other/a.txt", "/w/proj"));
        assert!(!inside("/w/proj/sub/../../other", "/w/proj"));
        assert!(!inside(r"C:\w\proj\..\other\a.txt", r"C:\w\proj"));
        assert!(!inside(
            &tools::absolute("../other/a.txt", "/w/proj"),
            "/w/proj"
        ));
        assert!(!inside(
            &tools::absolute(r"..\other\a.txt", r"C:\w\proj"),
            r"C:\w\proj"
        ));
        assert!(!inside("/../../w/proj/a", "/w/proj"), "over its root");
    }

    #[test]
    fn a_path_that_stays_in_the_folder_is_in_it() {
        assert!(inside("/w/proj/a/../b.txt", "/w/proj"));
        assert!(inside("/w/proj/./a.txt", "/w/proj"));
        assert!(inside("/w//proj/a.txt", "/w/proj/"));
        assert!(inside("/w/proj", "/w/proj/"));
        assert!(inside(&tools::absolute("a/b.txt", "/w/proj"), "/w/proj"));
    }

    #[test]
    fn under_windows_a_folder_is_the_same_whatever_its_slashes_and_case() {
        assert!(inside("c:/W/Proj/a.txt", r"C:\w\proj"));
        assert!(inside(r"\\Serveur\Partage\a", "//serveur/partage"));
    }

    #[test]
    fn a_neighbour_is_not_the_folder() {
        assert!(
            !inside("/w/proj2/a.txt", "/w/proj"),
            "its name starts alike"
        );
        assert!(
            !inside("/w/Proj/a.txt", "/w/proj"),
            "a disk that reads case"
        );
        assert!(!inside("w/proj/a.txt", "/w/proj"), "not at the root");
        assert!(!inside("/w/proj/a.txt", ""), "no folder");
        assert!(
            !inside("/w/proj/a.txt", "/"),
            "the root is no agent's folder"
        );
    }

    #[test]
    fn a_path_tells_whether_it_is_of_windows() {
        for path in ["C:\\Prive", "c:/prive", r"\\serveur\partage"] {
            assert!(windows_path(path), "{path}");
        }
        for path in ["/home/moi", "prive", ""] {
            assert!(!windows_path(path), "{path}");
        }
    }

    #[test]
    fn the_token_goes_in_a_header_never_elsewhere() {
        let s = mcp_servers(Some(("http://127.0.0.1:1/mcp", "s3cr3t")));
        assert_eq!(s[0]["url"], "http://127.0.0.1:1/mcp");
        assert_eq!(s[0]["headers"][0]["value"], "Bearer s3cr3t");
        assert_eq!(mcp_servers(None), json!([]));
    }

    #[test]
    fn a_permission_naming_a_fenced_path_is_fenced() {
        let p = json!({ "toolCall": { "title": "cat C:\\Prive\\a.txt", "locations": [] } });
        assert!(
            fenced(&p, &["c:/prive".into()]) == cfg!(windows) || fenced(&p, &["C:\\Prive".into()])
        );
        assert!(!fenced(&p, &[]));
        let q = json!({ "toolCall": { "locations": [{ "path": "/srv/secret/x" }] } });
        assert!(fenced(&q, &["/srv/secret".into()]));
        assert!(!fenced(&q, &["/srv/other".into()]));
    }

    #[test]
    fn an_option_is_found_by_its_kind_or_named_after_it() {
        let p = json!({ "options": [{ "kind": "allow_once", "optionId": "yes" }] });
        assert_eq!(option_of(&p, "allow_once"), "yes");
        assert_eq!(option_of(&p, "reject_once"), "reject-once");
    }
}
