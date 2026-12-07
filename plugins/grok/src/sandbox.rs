//! The fence of private projects for Grok Build (GB-5, ESC-25, docs/GROK-BUILD.md §3.7): Grok reads and writes files by
//! itself, not through Escouade, so the fence is held by its own sandbox (Landlock under Linux, Seatbelt under macOS).
//!
//! - **macOS and Linux** (WSL included): a profile of Escouade's own in `<GROK_HOME>/sandbox.toml`, the file `grok` reads
//!   its profiles in, and `--sandbox <profile>` on its launch. The profile `extends = "workspace"` and `deny`s every path
//!   of the fence, the folder and what it holds, in reading as in writing: the same paths refused to Claude Code and Codex,
//!   no more. `strict` was set aside (ESC-25): it cuts the network of the commands under Linux (`npm install`, `git push`)
//!   and reads nothing out of the agent's folder, where the `.git` of a worktree's repository is; the other harnesses'
//!   fence does neither. The `.git` of the repository, read in the worktree's `.git` file, is added in writing
//!   (`read_write`): `workspace` writes only in the agent's folder, `~/.grok/` and the temporary folder.
//! - **Windows**: Grok Build has no sandbox there; Escouade's barrier (WB-4) is not wired to the launches yet. The agent
//!   does not start in a private project, the reason said, as for a harness that holds no fence.
//!
//! `GROK_HOME` is the account's folder, which several agents may share with different fences: each fence has a profile of
//! its own (`escouade-<its hash>`), and the file keeps what it held besides (the user's profiles, the other agents'),
//! only that profile written again.

use escouade_plugin_protocol::engine::{FileToWrite, Launch, LaunchParams};
use std::path::Path;

/// The name of the file `grok` reads its profiles in, under its `GROK_HOME`.
pub const FILE: &str = "sandbox.toml";

/// The profile of Grok's that Escouade's extends.
pub const EXTENDS: &str = "workspace";

/// Whether `path` is spelled as Windows spells it (`C:\…`, `C:/…`, `\\server\…`): the harness runs on Windows natively.
pub fn windows_path(path: &str) -> bool {
    let b = path.as_bytes();
    (b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':') || path.starts_with("\\\\")
}

/// Whether the launch `p` is that of a `grok` on Windows natively: its folder, or a path of its fence, as its program
/// spells them (under WSL, `/mnt/c/…`).
pub fn on_windows(p: &LaunchParams) -> bool {
    windows_path(&p.cwd) || p.fence.iter().any(|f| windows_path(f))
}

/// Why an agent of a private project does not start under Windows.
pub fn refused_on_windows(lang: &str) -> String {
    if lang == "en" {
        "Grok Build has no sandbox on Windows: the fence of private projects wouldn’t hold, the agent doesn’t start in this private project.".into()
    } else {
        "Grok Build n’a pas de bac à sable sous Windows : la clôture des projets privés ne tiendrait pas, l’agent ne démarre pas dans ce projet privé.".into()
    }
}

/// Why it does not start when its account has no folder of its own, where the profile is written.
pub fn refused_without_home(lang: &str) -> String {
    if lang == "en" {
        "Grok Build keeps the sandbox that holds the fence of private projects in its account’s folder, and this account has none: the agent doesn’t start in this private project. Connect the account in Settings › Accounts and harnesses.".into()
    } else {
        "Grok Build garde le bac à sable qui tient la clôture des projets privés dans le dossier de son compte, et ce compte n’en a pas : l’agent ne démarre pas dans ce projet privé. Connecte le compte dans Réglages › Comptes et harness.".into()
    }
}

/// FNV-1a, 64 bits: a name stable from one launch to the next, from one version of Rust to the next.
fn fnv(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// The name of the profile of the fence `fence` with the repository's `.git` `git`.
pub fn profile_name(fence: &[String], git: Option<&str>) -> String {
    let mut sorted: Vec<&str> = fence.iter().map(String::as_str).collect();
    sorted.sort_unstable();
    sorted.dedup();
    let key = format!("{}\n--\n{}", sorted.join("\n"), git.unwrap_or_default());
    format!("escouade-{:016x}", fnv(&key))
}

/// `s` as a basic string of TOML.
fn quoted(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if c.is_control() => out.push_str(&format!("\\u{:04X}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The characters that make an entry of `deny` a glob.
const GLOB: [char; 4] = ['*', '?', '[', ']'];

/// What `deny` holds for the fence: each path, and what it holds (a glob, `<path>/**`). A path with a character of a glob
/// (`*`, `?`, `[`) would be read as one and miss itself: it goes besides with each of them as `?` (any character, itself
/// included), which denies it and perhaps a neighbour, never less.
pub fn denied(fence: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut add = |p: String| {
        if !out.contains(&p) {
            out.push(p);
        }
    };
    for f in fence {
        let p = f.trim_end_matches('/');
        let p = if p.is_empty() { "/" } else { p };
        let under = |p: &str| format!("{}/**", p.trim_end_matches('/'));
        add(p.to_string());
        add(under(p));
        if p.contains(GLOB) {
            let any: String = p
                .chars()
                .map(|c| if GLOB.contains(&c) { '?' } else { c })
                .collect();
            add(any.clone());
            add(under(&any));
        }
    }
    out
}

/// The section of the profile `name`.
pub fn section(name: &str, fence: &[String], git: Option<&str>) -> String {
    let list = |v: &[String]| v.iter().map(|s| quoted(s)).collect::<Vec<_>>().join(", ");
    let mut s = format!(
        "# Escouade: the fence of private projects for its agents of Grok Build, written at each launch.\n[profiles.{name}]\nextends = \"{EXTENDS}\"\ndeny = [{}]\n",
        list(&denied(fence))
    );
    if let Some(git) = git {
        s.push_str(&format!("read_write = [{}]\n", list(&[git.to_string()])));
    }
    s
}

/// `existing` with the profile `name` written again as `section` (added at its end when it had none). Each line that
/// opens a table (`[…]`) ends the one before; the comment Escouade writes before its own goes with it.
pub fn merged(existing: &str, name: &str, section: &str) -> String {
    let header = format!("[profiles.{name}]");
    let ours = "# Escouade: the fence of private projects";
    let lines: Vec<&str> = existing.lines().collect();
    let mut kept: Vec<&str> = Vec::new();
    let mut skipping = false;
    for (i, line) in lines.iter().enumerate() {
        let t = line.trim();
        if t.starts_with('[') {
            skipping = t == header;
        } else if t.starts_with(ours) && lines.get(i + 1).is_some_and(|next| next.trim() == header)
        {
            continue;
        }
        if !skipping {
            kept.push(line);
        }
    }
    while kept.last().is_some_and(|l| l.trim().is_empty()) {
        kept.pop();
    }
    let mut out = kept.join("\n");
    if !out.is_empty() {
        out.push_str("\n\n");
    }
    out.push_str(section);
    out
}

/// The `.git` of the repository of a worktree in `cwd`, as its `.git` file says it (`gitdir: <repo>/.git/worktrees/<name>`):
/// out of the agent's folder, where git writes its commits. None for a folder that holds its `.git` itself (it is in the
/// agent's folder) or no repository.
pub fn repository_git(cwd: &str) -> Option<String> {
    let text = escouade_plugin_protocol::turn::read_file(&Path::new(cwd).join(".git"))?;
    let dir = text
        .lines()
        .find_map(|l| l.trim().strip_prefix("gitdir:"))?
        .trim();
    let dir = dir.replace('\\', "/");
    let dir = if dir.starts_with('/') || windows_path(&dir) {
        dir
    } else {
        format!("{}/{dir}", cwd.trim_end_matches('/'))
    };
    match dir.find("/.git/worktrees/") {
        Some(i) => Some(dir[..i + "/.git".len()].to_string()),
        // Another layout: its `commondir`, else the folder it names.
        None => {
            let common =
                escouade_plugin_protocol::turn::read_file(&Path::new(&dir).join("commondir"))
                    .map(|c| c.trim().replace('\\', "/"));
            Some(match common {
                Some(c) if c.starts_with('/') => c,
                Some(c) if !c.is_empty() => format!("{dir}/{c}"),
                _ => dir,
            })
        }
    }
}

/// The launch `launch` of the client, for the agent of `p` fenced: its profile written under its `GROK_HOME` (`home`),
/// `--sandbox <profile>` on its command line. The core then finds every path of the fence in the file it writes
/// (`fence_applied`, `check_launch`).
pub fn fenced(launch: Launch, p: &LaunchParams, home: &str) -> Launch {
    fence_launch(launch, &p.fence, &p.cwd, home)
}

/// `fenced` for any launch of `grok`, its interface's too (GB-4): the agent in `cwd` fenced from `fence`, its profile
/// under `home`.
pub fn fence_launch(mut launch: Launch, fence: &[String], cwd: &str, home: &str) -> Launch {
    let git = repository_git(cwd);
    let name = profile_name(fence, git.as_deref());
    let path = format!("{}/{FILE}", home.trim_end_matches(['/', '\\']));
    let existing = escouade_plugin_protocol::turn::read_file(Path::new(&path)).unwrap_or_default();
    let text = merged(&existing, &name, &section(&name, fence, git.as_deref()));
    // An option of `grok` itself: refused after `agent stdio` (2.0.13), so before `agent`, or at the end of the
    // interface's own (which has no subcommand).
    let at = launch
        .args
        .windows(2)
        .position(|w| w[0] == "agent" && w[1] == "stdio")
        .unwrap_or(launch.args.len());
    launch.args.splice(at..at, ["--sandbox".to_string(), name]);
    launch.files.push(FileToWrite { path, text });
    launch.fence_applied = true;
    launch.fence_by_client = false;
    launch
}
