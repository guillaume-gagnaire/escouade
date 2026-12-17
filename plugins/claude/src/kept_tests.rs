//! The folders of an agent's configuration (ESC-896): what asks, what goes on, and the rules of the terminal view. The same
//! cases were played on the real Claude Code 2.1.348 (docs/PROTOCOL.md, « Les dossiers de configuration d'agent »).

use super::*;
use serde_json::json;

const ROOT: &str = r"C:\wt";

fn file(tool: &str, path: &str) -> bool {
    asks(tool, &json!({ "file_path": path }), ROOT, ROOT)
}

fn bash(command: &str) -> bool {
    asks("Bash", &json!({ "command": command }), ROOT, ROOT)
}

fn powershell(command: &str) -> bool {
    asks("PowerShell", &json!({ "command": command }), ROOT, ROOT)
}

#[test]
fn a_write_in_each_configuration_folder_asks_and_one_in_src_goes_on() {
    for path in [
        r"C:\wt\.claude\settings.json",
        r"C:\wt\.claude\skills\x\SKILL.md",
        r"C:\wt\.gemini\settings.json",
        r"C:\wt\.husky\pre-commit",
        r"C:\wt\.mcp.json",
        r"C:\wt\.vibe\hooks.toml",
        r"C:\wt\.cursor\mcp.json",
        r"C:\wt\.opencode\plugin\x.ts",
        r"C:\wt\.agents\hooks.json",
        r"C:\wt\.githooks\pre-push",
        r"C:\wt\.goosehints",
        r"C:\wt\.goose\config.yaml",
        r"C:\wt\sous\.GEMINI\settings.json",
        r"C:\wt\src\..\.gemini\settings.json",
        "c:/wt/.Gemini/settings.json",
        ".gemini/settings.json",
    ] {
        for tool in ["Write", "Edit", "MultiEdit"] {
            assert!(file(tool, path), "{tool} {path}");
        }
        let notebook = json!({ "notebook_path": path });
        assert!(asks("NotebookEdit", &notebook, ROOT, ROOT), "{path}");
        assert!(!file("Read", path), "{path}");
    }
    for path in [
        r"C:\wt\src\a.rs",
        r"C:\wt\.github\workflows\ci.yml",
        r"C:\wt\gemini\a.ts",
        "src/a.rs",
    ] {
        assert!(!file("Write", path), "{path}");
    }
}

#[test]
fn a_worktree_under_claude_writes_its_own_files() {
    let root = r"C:\p\.claude\worktrees\x";
    let own = |path: &str| asks("Write", &json!({ "file_path": path }), root, root);
    assert!(!own(r"C:\p\.claude\worktrees\x\src\a.rs"));
    assert!(own(r"C:\p\.claude\worktrees\x\.claude\settings.json"));
    // As Git Bash spells it.
    let run = |command: &str| asks("Bash", &json!({ "command": command }), root, root);
    assert!(!run("cd /c/p/.claude/worktrees/x && cp src/a src/b"));
    assert!(!run(
        "cp /c/p/.claude/worktrees/x/a C:/p/.claude/worktrees/x/b"
    ));
    assert!(run("cp a /c/p/.claude/worktrees/x/.gemini/b"));
}

/// Where an agent of the main folder writes in a worktree under it: a subagent in `isolation: worktree`, a lead that mends
/// a ticket's file.
const IN_A_WORKTREE: [&str; 9] = [
    ".claude/worktrees/x/src/a.rs",
    ".claude/worktrees/x/a.rs",
    ".claude/worktrees/x/worktrees/a.rs",
    ".Claude/Worktrees/x/src/a.rs",
    ".claude/worktrees/x/src/../b.rs",
    ".claude/skills/../worktrees/x/src/a.rs",
    ".claude/worktrees/x/.claude/worktrees/y/src/a.rs",
    "sous/.claude/worktrees/x/src/a.rs",
    ".claude/worktrees/x/.github/ci.yml",
];

/// What stays a configuration around them.
const NOT_IN_A_WORKTREE: [&str; 23] = [
    ".claude/settings.json",
    ".claude/worktrees",
    ".claude/worktrees/x",
    ".claude/worktrees/x/",
    ".claude/worktrees/x/.",
    ".claude/worktrees/x/src/..",
    ".claude/worktrees/x/.claude",
    ".claude/worktrees/x/.claude/settings.json",
    ".claude/worktrees/x/.CLAUDE/settings.json",
    ".claude/worktrees/x/.gemini/settings.json",
    ".claude/worktrees/x/.mcp.json",
    ".claude/worktrees/x/sous/.husky/pre-commit",
    ".claude/worktrees/x/../../settings.json",
    ".claude/worktrees/x/src/../../../settings.json",
    ".claude/worktrees/../settings.json/a",
    ".claude/worktrees/x/.../.../settings.json",
    ".claude/worktrees/x/.. /.. /settings.json",
    ".claude/worktrees/x/.claude/worktrees/y/.gemini/a",
    ".claude/worktrees/x/.claude/worktrees/y",
    ".claude/worktrees/.gemini/settings.json",
    ".claude/worktreesx/y/src/a.rs",
    ".claude/worktrees./x/src/a.rs",
    ".gemini/.claude/worktrees/x/src/a.rs",
];

#[test]
fn an_agent_of_the_main_folder_writes_in_a_worktree_under_claude() {
    for (paths, want) in [(&IN_A_WORKTREE[..], false), (&NOT_IN_A_WORKTREE[..], true)] {
        for path in paths {
            assert_eq!(file("Write", path), want, "{path}");
            let whole = format!("C:/wt/{path}");
            assert_eq!(file("Edit", &whole), want, "{whole}");
            assert_eq!(file("Edit", &whole.replace('/', "\\")), want, "{whole}");
            let copy = format!("cp src/a \"{path}\"");
            assert_eq!(bash(&copy), want, "{copy}");
            assert_eq!(bash(&format!("echo x > '{path}'")), want, "{path}");
        }
    }
    // From the worktree it went into, and in one of another folder.
    let from = |path: &str| {
        let cwd = r"C:\wt\.claude\worktrees\x";
        asks("Write", &json!({ "file_path": path }), cwd, ROOT)
    };
    assert!(!from("src/a.rs"));
    assert!(from(".claude/settings.json"));
    assert!(from("../../settings.json"));
    assert!(!file("Write", "C:/autre/.claude/worktrees/x/src/a.rs"));
    assert!(file(
        "Write",
        "C:/autre/.claude/worktrees/x/.claude/settings.json"
    ));
    assert!(file("Write", "C:/autre/.claude/worktrees/x/.gemini/a"));
}

#[test]
fn a_worktree_beside_the_agents_is_judged_from_its_root() {
    let root = r"C:\p\.claude\worktrees\x";
    let at = |path: &str| asks("Write", &json!({ "file_path": path }), root, root);
    assert!(!at(r"C:\p\.claude\worktrees\y\src\a.rs"));
    assert!(at(r"C:\p\.claude\worktrees\y\.claude\settings.json"));
    assert!(at(r"C:\p\.claude\worktrees\y\.mcp.json"));
}

#[test]
fn an_agent_in_wsl_is_placed_by_the_paths_its_claude_sees() {
    for (root, seen) in [
        (r"C:\p\.claude\worktrees\x", "/mnt/c/p/.claude/worktrees/x"),
        (
            r"\\wsl.localhost\Ubuntu\home\u\.cursor\w",
            "/home/u/.cursor/w",
        ),
        (r"\\wsl$\Ubuntu\home\u\.cursor\w", "/home/u/.cursor/w"),
    ] {
        let at = |path: &str| {
            let path = format!("{seen}/{path}");
            asks("Write", &json!({ "file_path": path }), seen, root)
        };
        assert!(!at("src/a.rs"), "{root}");
        assert!(at(".gemini/settings.json"), "{root}");
    }
}

#[test]
fn claude_codes_own_folder_out_of_the_agents_is_left_to_it() {
    // Its plans and its memory, which it writes without a question.
    assert!(!file("Write", r"C:\Users\me\.claude\plans\a.md"));
    assert!(!file(
        "Write",
        r"C:\Users\me\.claude\projects\p\memory\a.md"
    ));
    assert!(file("Write", r"C:\Users\me\.gemini\settings.json"));
}

#[test]
fn a_command_that_writes_in_a_configuration_folder_asks() {
    for command in [
        "cp a.json .gemini/settings.json",
        "cp a.json .claude/settings.json",
        "echo '{}' > .mcp.json",
        "echo x >> .gemini/settings.json",
        "echo x >.gemini/settings.json",
        "cat a 2> .vibe/log",
        "echo x &> .vibe/log",
        "echo x >| .vibe/log",
        "mkdir -p .githooks && cp a .githooks/pre-commit",
        "npm test; mv a .husky/pre-commit",
        "echo x | tee .goosehints",
        "sed -i s/a/b/ .cursor/mcp.json",
        "sed --in-place=.bak s/a/b/ .cursor/mcp.json",
        "sudo -u me cp a .agents/hooks.json",
        "X=1 cp a .agents/hooks.json",
        "cp --target-directory=.opencode a",
        "cp -t.opencode a",
        r#"cp a ".gemini/settings.json""#,
        r#"cp a .gem""ini/x"#,
        r"cp a .gem\ini/x",
        "cp a .GEMINI/x",
        "cp a {b,.gemini/x}",
        "{ cp a .gemini/x; }",
        "(cp a .gemini/x)",
        r#"echo "$(cp a .gemini/x)""#,
        "echo `cp a .gemini/x`",
        "/usr/bin/cp a .gemini/x",
        "cp a src/../.gemini/x",
        "rm -rf .gemini",
    ] {
        assert!(bash(command), "{command}");
        let monitor = json!({ "command": command });
        assert!(asks("Monitor", &monitor, ROOT, ROOT), "{command}");
    }
    for command in [
        r"Set-Content -Path .gemini\a -Value x",
        r"Set-Content -Path:.gemini\a x",
        r"'x' | Out-File .gemini/a",
        "'x' > .mcp.json",
        "Copy-Item a -Destination .husky/pre-commit",
        "New-Item -ItemType Directory .vibe",
        "if ($x) { Remove-Item .vibe -Recurse }",
        "ni .goosehints",
        "Copy-Item a,.gemini/b c",
        "Set-Content .gem`ini/a x",
    ] {
        assert!(powershell(command), "{command}");
    }
    // From a folder it went into.
    let relative = json!({ "command": "echo x > settings.json" });
    assert!(asks("Bash", &relative, r"C:\wt\.gemini", ROOT));
}

#[test]
fn a_command_that_writes_nothing_there_goes_on() {
    for command in [
        "cat .gemini/settings.json",
        "cat .gemini/settings.json 2>/dev/null",
        "cat .gemini/settings.json 2>&1 | head",
        "cat .gemini/settings.json > src/a.json",
        "sed -n 1,20p .gemini/settings.json",
        "ls .claude; cp src/a src/b",
        "git add .husky/pre-commit",
        r#"git commit -m "feat: cp .gemini/x > .mcp.json""#,
        "git show HEAD:.mcp.json > src/a.json",
        "echo x > src/a",
        "cp src/a src/b",
        "npm run build > out.log 2>&1",
        "",
        "'",
        "cp a \\",
    ] {
        assert!(!bash(command), "{command}");
    }
    for command in [
        r"Get-Content .gemini\a",
        r"Set-Content src\a x",
        "Get-Content .gemini/a | Select-Object -First 1",
    ] {
        assert!(!powershell(command), "{command}");
    }
}

/// Whether `rules` ask for `path`, as Claude Code's matcher was seen to read them: any case, `**/` at any depth, `*` and `?`
/// within a name, a class of ranges, and all that is under what a pattern names.
fn asked_by(rules: &[String], path: &str) -> bool {
    fn part(p: &[char], w: &[char]) -> bool {
        match p.first() {
            None => w.is_empty(),
            Some('*') => (0..=w.len()).any(|i| part(&p[1..], &w[i..])),
            Some('?') => !w.is_empty() && part(&p[1..], &w[1..]),
            Some('[') => {
                let end = p.iter().position(|c| *c == ']').unwrap();
                let either = |c: char| [c.to_ascii_lowercase(), c.to_ascii_uppercase()];
                !w.is_empty()
                    && p[1..end].chunks(3).any(|r| {
                        assert!(r.len() == 3 && r[1] == '-' && r[0] <= r[2], "{r:?}");
                        either(w[0]).iter().any(|c| (r[0]..=r[2]).contains(c))
                    })
                    && part(&p[end + 1..], &w[1..])
            }
            Some(c) => {
                w.first().is_some_and(|w| w.eq_ignore_ascii_case(c)) && part(&p[1..], &w[1..])
            }
        }
    }
    let path: Vec<Vec<char>> = path.split('/').map(|p| p.chars().collect()).collect();
    rules.iter().any(|rule| {
        let Some(pattern) = rule
            .strip_prefix("Edit(**/")
            .and_then(|r| r.strip_suffix(')'))
        else {
            return false;
        };
        let pattern: Vec<Vec<char>> = pattern
            .trim_end_matches("/**")
            .split('/')
            .map(|p| p.chars().collect())
            .collect();
        fn from(p: &[Vec<char>], w: &[Vec<char>]) -> bool {
            match p.first() {
                None => true,
                Some(any) if any == &['*', '*'] => (0..=w.len()).any(|i| from(&p[1..], &w[i..])),
                Some(one) => w.first().is_some_and(|w| part(one, w)) && from(&p[1..], &w[1..]),
            }
        }
        (0..path.len()).any(|i| from(&pattern, &path[i..]))
    })
}

#[test]
fn the_rules_of_the_files_ask_for_claude_but_in_its_worktrees() {
    let rules = file_rules();
    // No class of negation: Claude Code reads `[!w]` and `[^w]` as « ! or w » (tried on 2.1.351).
    assert!(!rules.iter().any(|r| r.contains("[!") || r.contains("[^")));
    for path in [
        ".claude/settings.json",
        ".claude/skills/s/SKILL.md",
        ".claude/Worker/a",
        ".claude/w/a",
        ".claude/worktree/a",
        ".claude/worktrees2/a",
        ".claude/\u{e9}crit/a",
        "sous/.claude/hooks/a",
        ".claude/worktrees/x/.claude/settings.json",
        ".claude/worktrees/x/.mcp.json",
        ".claude/worktrees/x/.husky/pre-commit",
        ".claude/worktrees/x/.claude/worktrees/y/.gemini/a",
        ".claude/worktrees/x/CLAUDE~1/settings.json",
        ".claude/worktrees/x/sous/HUSKY~12/pre-commit",
    ] {
        assert!(asked_by(&rules, path), "{path}");
    }
    for path in IN_A_WORKTREE.iter().filter(|p| !p.contains("..")) {
        assert!(!asked_by(&rules, path), "{path}");
    }
    assert!(!asked_by(&rules, "src/a.rs"));
    assert!(!asked_by(&rules, ".claude/worktrees/x/src/a.rs~"));
}

#[test]
fn the_terminal_view_is_given_rules_for_each_folder_but_in_bypass() {
    assert!(rules("bypassPermissions").is_empty());
    for mode in ["default", "acceptEdits", "auto", "plan"] {
        let rules = rules(mode);
        for rule in [
            "Edit(**/.claude/worktrees?*)",
            "Edit(**/.gemini/**)",
            "Edit(**/.husky/**)",
            "Edit(**/.mcp.json)",
            "Edit(**/.goose*)",
            "Edit(**/.goose*/**)",
            "Bash(cp *.gemini*)",
            "PowerShell(Set-Content *.gemini*)",
        ] {
            assert!(rules.iter().any(|r| r == rule), "{mode}: {rule}");
        }
        // A command that names a file of its worktree by its whole path (`.claude/worktrees/x/src/a`) is no write there:
        // Claude Code asks by itself for a command in `.claude`, `.husky` and `.mcp.json`.
        for name in [".claude", ".husky", ".mcp.json"] {
            let over = rules
                .iter()
                .find(|r| !r.starts_with("Edit(") && r.contains(name));
            assert_eq!(over, None, "{mode}");
        }
    }
    // The names are those a write asks for.
    for name in NAMES {
        let path = format!(r"C:\wt\{}", name.trim_end_matches('*'));
        assert!(file("Write", &path), "{name}");
    }
}
