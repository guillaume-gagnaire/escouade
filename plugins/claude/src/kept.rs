//! The folders of an agent's configuration (`.claude`, `.gemini`, `.husky`, `.mcp.json`…: the names of
//! `escouade_acp::in_config_folder`), where a write runs at the next start of some agent: its hooks, its MCP servers. Claude
//! Code asks by itself for `.claude`, `.mcp.json` and `.husky` alone; the others go through in « Édits auto » (ESC-896).
//!
//! In the stream, a hook `PreToolUse` of the session itself (`initialize`, no file written) tells this plugin each write and
//! each command before it runs, with the mode of that moment: `asks` says which must have their card. No rule of the user's
//! that allows, nor `disableAllHooks`, takes it away (tried on 2.1.348), and Bypass is left as it is. The terminal view has
//! nobody to answer such a hook: it is given rules « ask » in its private settings (`rules`), which see no redirection.

use serde_json::Value;

/// The tools told: those that write a file, those that run a command.
pub const MATCHER: &str = "Write|Edit|MultiEdit|NotebookEdit|Bash|PowerShell|Monitor";

/// The names of `escouade_acp::in_config_folder`, for the rules.
pub const NAMES: [&str; 10] = [
    ".claude",
    ".gemini",
    ".vibe",
    ".cursor",
    ".opencode",
    ".agents",
    ".husky",
    ".githooks",
    ".mcp.json",
    ".goose*",
];

/// The commands that write the files they name.
const WRITERS: [&str; 32] = [
    "cp",
    "mv",
    "mkdir",
    "touch",
    "rm",
    "rmdir",
    "unlink",
    "ln",
    "tee",
    "install",
    "rsync",
    "truncate",
    "dd",
    "copy",
    "move",
    "del",
    "md",
    "rd",
    "ni",
    "cpi",
    "mi",
    "ri",
    "set-content",
    "add-content",
    "clear-content",
    "out-file",
    "tee-object",
    "new-item",
    "copy-item",
    "move-item",
    "remove-item",
    "rename-item",
];

/// What stands before a command and runs it.
const WRAPPERS: [&str; 13] = [
    "sudo", "command", "builtin", "exec", "env", "nohup", "time", "xargs", "then", "do", "else",
    "if", "!",
];

/// Whether the call of `tool` with `input` must be asked: it writes in a folder of an agent's configuration. `cwd` is the
/// folder it runs from as Claude Code says it, `root` the agent's as Escouade does.
pub fn asks(tool: &str, input: &Value, cwd: &str, root: &str) -> bool {
    let (cwd, root) = (spelled(cwd), spelled(root));
    let kept = |path: &str| in_config(path, &cwd, &root);
    match tool {
        "Write" | "Edit" | "MultiEdit" | "NotebookEdit" => ["file_path", "notebook_path"]
            .iter()
            .filter_map(|k| input[*k].as_str())
            .any(kept),
        "Bash" | "Monitor" | "PowerShell" => {
            let text = input["command"].as_str().unwrap_or_default();
            commands(text, tool == "PowerShell").iter().any(|c| {
                c.targets.iter().any(|t| kept(t))
                    || (c.writes() && c.words.iter().any(|w| named(w).any(kept)))
            })
        }
        _ => false,
    }
}

/// The rules « ask » of the terminal view in `mode`: each folder for the tools that write, and for the commands Claude Code
/// lets through in « Édits auto ». None in Bypass, where a rule « ask » would still ask.
pub fn rules(mode: &str) -> Vec<String> {
    if mode == "bypassPermissions" {
        return Vec::new();
    }
    let commands = [
        "Bash(cp",
        "Bash(mv",
        "Bash(mkdir",
        "Bash(touch",
        "Bash(rm",
        "Bash(rmdir",
        "Bash(sed",
        "Bash(tee",
        "PowerShell(Set-Content",
        "PowerShell(Add-Content",
        "PowerShell(Clear-Content",
        "PowerShell(Remove-Item",
    ];
    // Not those Claude Code asks for by itself: a rule of a command reads its text alone, and `*.claude*` is every whole
    // path of a worktree (`.claude/worktrees/x/src/a`, tried).
    let others = NAMES
        .iter()
        .filter(|name| ![".claude", ".husky", ".mcp.json"].contains(name));
    let of_commands = others.flat_map(|name| {
        let bare = name.trim_end_matches('*');
        commands.iter().map(move |c| format!("{c} *{bare}*)"))
    });
    file_rules().into_iter().chain(of_commands).collect()
}

/// The rules « ask » of the tools that write a file, for each folder at any depth of the agent's. Those of `.claude` leave
/// `.claude/worktrees` alone, so that they may stay whatever is written next: none is taken away for a write in a worktree,
/// which another one of the same message could be decided without.
pub fn file_rules() -> Vec<String> {
    let others = NAMES.iter().filter(|name| **name != ".claude");
    claude_but_its_worktrees()
        .into_iter()
        .map(|name| format!("Edit(**/.claude/{name})"))
        // A short name of Windows in a worktree (`CLAUDE~1`), which Claude Code's classifier would decide of in Auto.
        .chain(["Edit(**/.claude/worktrees/*/**/*~[0-9]*)".to_string()])
        .chain(others.flat_map(|name| [format!("Edit(**/{name})"), format!("Edit(**/{name}/**)")]))
        .collect()
}

/// The patterns of every name but `worktrees`, a rule « ask » having no exception: those that leave it at each of its
/// letters (`[…]*`, `w[…]*`), those that stop before its end (`w`, `wo`), and those that go on after it.
///
/// Each class is the ranges around the letter, in both cases, the matcher knowing neither: Claude Code reads `[!w]` and
/// `[^w]` as « ! or w » (tried on 2.1.351).
fn claude_but_its_worktrees() -> Vec<String> {
    let name = "worktrees";
    let beside = |c: char, by: i32| char::from((c as i32 + by) as u8);
    let mut all = vec![format!("{name}?*")];
    for (at, c) in name.char_indices() {
        let (start, upper) = (&name[..at], c.to_ascii_uppercase());
        all.push(format!(
            "{start}[ -{}{}-{}{}-\u{FFEF}]*",
            beside(upper, -1),
            beside(upper, 1),
            beside(c, -1),
            beside(c, 1),
        ));
        if at > 0 {
            all.push(start.to_string());
        }
    }
    all
}

/// `path` with `/` alone, and as Windows spells it when a shell or WSL does otherwise: `/c/x`, `/mnt/c/x` and
/// `/cygdrive/c/x` are `c:/x`, `//wsl.localhost/Ubuntu/x` and `//wsl$/Ubuntu/x` are `/x`. The agent's folder and what
/// Claude Code names are then said the same way.
fn spelled(path: &str) -> String {
    let path = path.replace('\\', "/");
    for share in ["//wsl.localhost/", "//wsl$/"] {
        if let Some(rest) = path.strip_prefix(share) {
            return rest
                .split_once('/')
                .map_or_else(|| "/".into(), |(_, p)| format!("/{p}"));
        }
    }
    let rest = ["/mnt/", "/cygdrive/", "/"]
        .iter()
        .find_map(|p| path.strip_prefix(p));
    if let Some(rest) = rest {
        let (drive, rest) = rest.split_once('/').unwrap_or((rest, ""));
        if drive.len() == 1 && drive.as_bytes()[0].is_ascii_alphabetic() {
            return format!("{drive}:/{rest}");
        }
    }
    path
}

/// The parts of `path`, its `.` and `..` resolved, in lower case. None when it climbs over where it starts.
fn parts_of(path: &str) -> Option<Vec<String>> {
    let mut parts = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            part => parts.push(part.to_lowercase()),
        }
    }
    Some(parts)
}

/// Whether `path`, named from `cwd`, is in a folder of an agent's configuration. Out of the agent's folder `root`, `.claude`
/// is left to Claude Code, which keeps its plans and its memory there.
///
/// `.claude/worktrees/<name>/` is the root of a worktree, wherever it is: a subagent in `isolation: worktree` writes there,
/// and a lead that mends a ticket's file. What follows is judged as from that root. The crate's `in_config_folder` says so
/// from 0.1.11 on; this plugin builds on 0.1.10, which tells the names alone.
fn in_config(path: &str, cwd: &str, root: &str) -> bool {
    let path = spelled(path);
    let rooted = path.starts_with('/') || path.as_bytes().get(1) == Some(&b':');
    let path = if rooted {
        path
    } else {
        format!("{cwd}/{path}")
    };
    let (Some(p), Some(d)) = (parts_of(&path), parts_of(root)) else {
        return true;
    };
    let name = |part: &str| escouade_acp::in_config_folder(&format!("{root}/{part}"), root);
    let outside = !p.starts_with(&d);
    let mut rest = p.strip_prefix(d.as_slice()).unwrap_or(&p);
    let mut in_worktree = false;
    while let [part, after @ ..] = rest {
        match after {
            [worktrees, tree, inner @ ..]
                if part == ".claude"
                    && worktrees == "worktrees"
                    && !inner.is_empty()
                    && !name(tree)
                    && !doubtful(tree) =>
            {
                in_worktree = true;
                rest = inner;
            }
            _ if outside && !in_worktree && part == ".claude" => rest = after,
            _ if name(part) || (in_worktree && doubtful(part)) => return true,
            _ => rest = after,
        }
    }
    false
}

/// Whether `part`, in a worktree, may lead elsewhere than it says: dots and spaces alone, which Windows may read as `..`, or
/// a short name of Windows (`CLAUDE~1`), which 0.1.10 does not know.
fn doubtful(part: &str) -> bool {
    part.trim_end_matches(['.', ' ']).is_empty()
        || part
            .split('~')
            .skip(1)
            .any(|after| after.starts_with(|c: char| c.is_ascii_digit()))
}

/// What a word of a command may name: itself, and the value of an option (`--out=x`, `-Path:x`, `-tx/y`).
fn named(word: &str) -> impl Iterator<Item = &str> {
    let value = word
        .starts_with('-')
        .then(|| word.find(['.', '/', '\\', ':', '=']))
        .flatten()
        .map(|at| word[at..].trim_start_matches([':', '=']));
    let assigned = word.rsplit_once('=').map(|(_, v)| v);
    [Some(word), value, assigned].into_iter().flatten()
}

/// One command of a line: its words, and the files its output goes to.
#[derive(Default)]
struct Command {
    words: Vec<String>,
    targets: Vec<String>,
}

impl Command {
    /// Whether it writes the files it names.
    fn writes(&self) -> bool {
        // Past the variables it is given, what runs it, and the options of that.
        let words = self.words.iter().map(|w| {
            let name = w.rsplit(['/', '\\']).next().unwrap_or(w).to_lowercase();
            name.strip_suffix(".exe")
                .map(str::to_string)
                .unwrap_or(name)
        });
        let mut wrapped = false;
        for (at, name) in words.enumerate() {
            if WRITERS.contains(&name.as_str()) {
                return true;
            }
            if name == "sed" {
                return self.words[at..].iter().any(|w| {
                    w.starts_with("--in-place")
                        || (w.starts_with('-') && !w.starts_with("--") && w.contains('i'))
                });
            }
            if WRAPPERS.contains(&name.as_str()) {
                wrapped = true;
            } else if !wrapped && !self.words[at].contains('=') {
                return false;
            }
        }
        false
    }
}

/// The commands of `text`, read as a shell reads its words: quotes, escapes, redirections, what stands between two commands,
/// and those a text in double quotes runs (`"$(…)"`). What it names through a variable is not followed: Claude Code asks for
/// such a write by itself.
fn commands(text: &str, powershell: bool) -> Vec<Command> {
    let escape = if powershell { '`' } else { '\\' };
    let mut all = vec![Command::default()];
    let mut word: Option<String> = None;
    let mut target = false;
    let mut chars = text.chars().peekable();
    fn end(all: &mut [Command], word: &mut Option<String>, target: &mut bool) {
        if let (Some(word), Some(last)) = (word.take(), all.last_mut()) {
            if std::mem::take(target) {
                last.targets.push(word);
            } else {
                last.words.push(word);
            }
        }
    }
    while let Some(c) = chars.next() {
        match c {
            '\'' => {
                let word = word.get_or_insert_default();
                word.extend(chars.by_ref().take_while(|c| *c != '\''));
            }
            '"' => {
                let mut inner = String::new();
                while let Some(c) = chars.next() {
                    match c {
                        '"' => break,
                        // In bash, `\` is itself before anything else: `"C:\x"`.
                        c if c == escape
                            && (powershell
                                || chars.peek().is_some_and(|n| "\"\\$`".contains(*n))) =>
                        {
                            inner.extend(chars.next());
                        }
                        c => inner.push(c),
                    }
                }
                word.get_or_insert_default().push_str(&inner);
                if inner.contains("$(") || (!powershell && inner.contains('`')) {
                    // Before the command under way, which goes on.
                    let at = all.len() - 1;
                    all.splice(at..at, commands(&inner, powershell));
                }
            }
            c if c == escape => {
                if let Some(next) = chars.next().filter(|n| *n != '\n') {
                    word.get_or_insert_default().push(next);
                }
            }
            '>' => {
                // `2>`: the number is the output's.
                if word
                    .as_ref()
                    .is_some_and(|w| w.bytes().all(|b| b.is_ascii_digit()))
                {
                    word = None;
                }
                end(&mut all, &mut word, &mut target);
                while chars.next_if(|n| matches!(n, '>' | '|' | '&')).is_some() {}
                target = true;
            }
            '\n' | ';' | '|' | '&' | '(' | ')' | '`' => {
                end(&mut all, &mut word, &mut target);
                target = false;
                all.push(Command::default());
            }
            '{' | '}' if powershell => {
                end(&mut all, &mut word, &mut target);
                all.push(Command::default());
            }
            c if c.is_whitespace() || matches!(c, '<' | ',' | '{' | '}') => {
                end(&mut all, &mut word, &mut target);
            }
            c => word.get_or_insert_default().push(c),
        }
    }
    end(&mut all, &mut word, &mut target);
    all
}

#[cfg(test)]
#[path = "kept_tests.rs"]
mod tests;
