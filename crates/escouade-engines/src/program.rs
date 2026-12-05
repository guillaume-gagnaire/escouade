//! The program of a harness, run as a program of the system or, under Windows, as one installed
//! in WSL and run through `wsl.exe`.

use anyhow::{anyhow, Result};
use escouade_base::i18n::{self, Lang};
use escouade_model::wsl;
use serde::Serialize;
use std::path::{Path, PathBuf};

/// The `claude` an account runs: a program of the system, or, under Windows, one installed in WSL
/// and run through `wsl.exe`; or a program of the system run under the barrier of a private project
/// (Windows native, WB-4): `escouade-fence-run.exe` in front of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Program {
    Native(PathBuf),
    Wsl(wsl::Program),
    Fenced(Box<Fenced>),
}

/// A program of the system under the barrier of a private project (Windows native, WB-4 of
/// `docs/WINDOWS-ISOLATION.md`): every launch of it goes through the launcher, with the launcher's
/// configuration file (its path alone on the command line, never a SID nor a secret) and the
/// variables of its agent (W4: its temporary folder, its caches, its TLS out of SChannel, its copy of
/// Git) over those of the launch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fenced {
    /// The harness's own program (or a shell, a launch command's).
    pub program: PathBuf,
    /// `escouade-fence-run.exe`.
    pub launcher: PathBuf,
    /// The launcher's configuration file (`escouade_winfence::config::FenceConfig`).
    pub config: PathBuf,
    /// The agent's variables, over those of the launch.
    pub env: Vec<(String, String)>,
    /// The folders put first on its `PATH` (the copy of Git of its set).
    pub path_first: Vec<PathBuf>,
    /// Git's configuration given by `GIT_CONFIG_COUNT`/`KEY_n`/`VALUE_n`, after what the launch gives already
    /// (`http.sslBackend=openssl`: SChannel refuses a restricted token).
    pub git_config: Vec<(String, String)>,
}

impl Fenced {
    /// The program `program` under this barrier.
    pub fn with_program(&self, program: PathBuf) -> Fenced {
        Fenced {
            program,
            ..self.clone()
        }
    }

    /// The launch of `program` with `args`, under the barrier: the launcher in front, its configuration
    /// file, `--`, then the program and its arguments; the variables of the launch, then the agent's over
    /// them, its `PATH` with the copy of Git first, Git's configuration added after what the launch gives.
    pub fn launch_of(&self, program: &Path, args: &[String], env: &[(String, String)]) -> Launch {
        let mut out = vec![
            "--config".to_string(),
            self.config.to_string_lossy().into_owned(),
            "--".to_string(),
            program.to_string_lossy().into_owned(),
        ];
        out.extend(args.iter().cloned());
        let mut vars: Vec<(String, String)> = env
            .iter()
            .filter(|(k, _)| !self.env.iter().any(|(f, _)| f.eq_ignore_ascii_case(k)))
            .cloned()
            .collect();
        vars.extend(self.env.iter().cloned());
        if !self.path_first.is_empty() {
            let given = vars
                .iter()
                .position(|(k, _)| k.eq_ignore_ascii_case("PATH"))
                .map(|i| vars.remove(i).1);
            let rest = given
                .or_else(|| std::env::var("PATH").ok())
                .unwrap_or_default();
            let mut path: Vec<String> = self
                .path_first
                .iter()
                .map(|p| p.to_string_lossy().into_owned())
                .collect();
            if !rest.is_empty() {
                path.push(rest);
            }
            vars.push((
                "PATH".into(),
                path.join(if cfg!(windows) { ";" } else { ":" }),
            ));
        }
        if !self.git_config.is_empty() {
            let count_at = vars.iter().position(|(k, _)| k == "GIT_CONFIG_COUNT");
            let first: usize = count_at
                .map(|i| vars.remove(i).1)
                .or_else(|| std::env::var("GIT_CONFIG_COUNT").ok())
                .and_then(|n| n.trim().parse().ok())
                .unwrap_or(0);
            for (i, (key, value)) in self.git_config.iter().enumerate() {
                vars.push((format!("GIT_CONFIG_KEY_{}", first + i), key.clone()));
                vars.push((format!("GIT_CONFIG_VALUE_{}", first + i), value.clone()));
            }
            vars.push((
                "GIT_CONFIG_COUNT".into(),
                (first + self.git_config.len()).to_string(),
            ));
        }
        Launch {
            program: self.launcher.clone(),
            args: out,
            env: vars,
        }
    }
}

/// A process to start: its program, its arguments and the variables it gets on top of the app's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Launch {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
}

/// The options whose value is a file or a folder Escouade made for Claude Code (in its data folder,
/// on Windows): a `claude` of WSL is given its Linux path. `--add-dir` is the folder of the files
/// joined to an agent's messages.
const PATH_OPTIONS: [&str; 3] = ["--mcp-config", "--settings", "--add-dir"];

/// Stands for an empty argument on `wsl.exe`'s command line, which it refuses (E_INVALIDARG):
/// `WSL_RUN` puts the empty argument back.
const WSL_EMPTY: &str = "escouade-empty-argument";

/// What `sh` runs in WSL: in the folder `$1` (or not at all: `wsl.exe` would fall back on the home
/// folder, or on `/`, without a word), the program (`$0`) with its arguments, empty ones put back,
/// and its own folder first on the PATH (an npm install under nvm finds its `node` beside it).
const WSL_RUN: &str = r#"p=$0; cd -- "$1" || exit 126; shift; n=$#; while [ "$n" -gt 0 ]; do a=$1; shift; [ "$a" = 'escouade-empty-argument' ] && a=; set -- "$@" "$a"; n=$((n - 1)); done; PATH="${p%/*}:$PATH" exec "$p" "$@""#;

impl Program {
    /// How to start it in the folder `cwd` with `args` and the variables `env` (the caller still
    /// starts the process in `cwd`). In WSL, a variable set on `wsl.exe` reaches Linux only when
    /// `WSLENV` names it, so each one is named there. The files Escouade wrote, `CLAUDE_CONFIG_DIR`
    /// and the folder are given by their Linux paths, and a folder WSL cannot reach is refused.
    /// Without a shell in between (`--exec`), nothing in the arguments is read as shell code.
    /// `WSL_UTF8` makes `wsl.exe` write its own messages in UTF-8 rather than UTF-16.
    pub fn launch(&self, cwd: &str, args: &[String], env: &[(String, String)]) -> Result<Launch> {
        let wsl = match self {
            Program::Native(path) => {
                return Ok(Launch {
                    program: path.clone(),
                    args: args.to_vec(),
                    env: env.to_vec(),
                })
            }
            Program::Fenced(f) => return Ok(f.launch_of(&f.program, args, env)),
            Program::Wsl(wsl) => wsl,
        };
        let dir = wsl
            .linux_path(cwd)
            .ok_or_else(|| anyhow!(out_of_wsl(i18n::ui(), cwd, &wsl.distro)))?;
        let linux = |value: &str| wsl.linux_path(value).unwrap_or_else(|| value.to_string());
        let mut vars: Vec<(String, String)> =
            env.iter()
                .map(|(k, v)| match k.as_str() {
                    escouade_model::accounts::CONFIG_DIR_VAR
                    | "CLAUDE_SECURESTORAGE_CONFIG_DIR" => (k.clone(), linux(v)),
                    _ => (k.clone(), v.clone()),
                })
                .collect();
        let names: Vec<&str> = vars.iter().map(|(k, _)| k.as_str()).collect();
        if let Some(listed) = wslenv(std::env::var("WSLENV").ok().as_deref(), &names) {
            vars.push(("WSLENV".into(), listed));
        }
        vars.push(("WSL_UTF8".into(), "1".into()));
        let mut out: Vec<String> = ["-d", &wsl.distro, "--exec", "/bin/sh", "-c", WSL_RUN]
            .map(String::from)
            .to_vec();
        out.extend([wsl.path.clone(), dir]);
        let mut path_next = false;
        for arg in args {
            let arg = if path_next {
                linux(arg)
            } else {
                match arg.split_once('=') {
                    Some((option, value)) if PATH_OPTIONS.contains(&option) => {
                        format!("{option}={}", linux(value))
                    }
                    _ => arg.clone(),
                }
            };
            path_next = PATH_OPTIONS.contains(&arg.as_str());
            out.push(if arg.is_empty() {
                WSL_EMPTY.into()
            } else {
                arg
            });
        }
        Ok(Launch {
            program: wsl.exe.clone(),
            args: out,
            env: vars,
        })
    }

    /// The path it reads a file Escouade wrote by: its Linux one in WSL.
    pub fn file_path(&self, file: &Path) -> String {
        let path = file.to_string_lossy();
        match self {
            Program::Wsl(wsl) => wsl.linux_path(&path),
            Program::Native(_) | Program::Fenced(_) => None,
        }
        .unwrap_or_else(|| path.into_owned())
    }

    /// What the user knows it by, in messages: its path, and its distribution for one of WSL.
    pub fn describe(&self) -> String {
        match self {
            Program::Native(path) => path.display().to_string(),
            Program::Wsl(wsl) => format!("{} (WSL {})", wsl.path, wsl.distro),
            Program::Fenced(f) => f.program.display().to_string(),
        }
    }

    /// The program of WSL, for one that runs there.
    pub fn wsl(&self) -> Option<&wsl::Program> {
        match self {
            Program::Wsl(wsl) => Some(wsl),
            Program::Native(_) | Program::Fenced(_) => None,
        }
    }

    /// The path of a program of the system: its own, under the barrier too. None for one of WSL.
    pub fn native_path(&self) -> Option<&Path> {
        match self {
            Program::Native(path) => Some(path),
            Program::Fenced(f) => Some(&f.program),
            Program::Wsl(_) => None,
        }
    }

    /// The program of the system `path` in place of this one, under its barrier when it has one: what
    /// runs a launcher's own program (Cursor's `node`, Vibe's interface) never leaves the barrier.
    pub fn with_native(&self, path: PathBuf) -> Program {
        match self {
            Program::Fenced(f) => Program::Fenced(Box::new(f.with_program(path))),
            _ => Program::Native(path),
        }
    }

    /// Whether it runs under the barrier of a private project.
    pub fn fenced(&self) -> bool {
        matches!(self, Program::Fenced(_))
    }

    /// The barrier it runs under, if any.
    pub fn fence(&self) -> Option<&Fenced> {
        match self {
            Program::Fenced(f) => Some(f),
            _ => None,
        }
    }
}

/// Where the program of a setting is, as the line under its field tells it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Located {
    /// Its path (its Linux path for one of WSL); None when it is not found.
    pub path: Option<String>,
    /// Its distribution, for one of WSL.
    pub wsl: Option<String>,
    /// For one of WSL: WSL does not share the network of Windows (`wsl::mirrored`), so Escouade's
    /// MCP server and the hooks of the Claude Code view, on 127.0.0.1 of Windows, are out of its
    /// reach.
    pub nat: bool,
    /// A program of WSL may be named (under Windows).
    pub can_wsl: bool,
}

impl Located {
    /// Where `found` is, told as the settings show it.
    pub fn of(found: Option<Program>) -> Self {
        let located = match found {
            Some(Program::Native(path)) => Located {
                path: Some(path.display().to_string()),
                ..Default::default()
            },
            Some(Program::Fenced(f)) => Located {
                path: Some(f.program.display().to_string()),
                ..Default::default()
            },
            Some(Program::Wsl(wsl)) => Located {
                path: Some(wsl.path),
                wsl: Some(wsl.distro),
                nat: !wsl::mirrored_here(),
                ..Default::default()
            },
            None => Located::default(),
        };
        Located {
            can_wsl: cfg!(windows),
            ..located
        }
    }
}

/// `WSLENV` naming the variables `names` for Linux after those the app's (`existing`) names; None
/// when there is none to name.
fn wslenv(existing: Option<&str>, names: &[&str]) -> Option<String> {
    let all: Vec<&str> = existing
        .into_iter()
        .flat_map(|e| e.split(':'))
        .chain(names.iter().copied())
        .filter(|n| !n.is_empty())
        .collect();
    (!all.is_empty()).then(|| all.join(":"))
}

/// Refused, in `lang`: the folder `cwd` has no path in WSL (a network share, another
/// distribution's folder), where the `claude` of `distro` would run in another one.
fn out_of_wsl(lang: Lang, cwd: &str, distro: &str) -> String {
    tr_in!(
        lang,
        "Le dossier {cwd} n’est pas joignable depuis WSL ({distro}) : le Claude Code qui y est installé ne peut pas y travailler.",
        "The folder {cwd} can’t be reached from WSL ({distro}): the Claude Code installed there can’t work in it."
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    fn ubuntu_claude() -> wsl::Program {
        wsl::Program {
            exe: PathBuf::from(r"C:\Windows\System32\wsl.exe"),
            distro: "Ubuntu-24.04".into(),
            path: "/home/me/.local/bin/claude".into(),
            home: "/home/me".into(),
            mount_root: "/mnt/".into(),
        }
    }

    #[test]
    fn a_file_escouade_wrote_is_given_to_a_claude_of_wsl_by_its_linux_path() {
        let file = Path::new(r"C:\Users\Jean Dupont\.escouade\tui\pastes\4f2a.png");
        assert_eq!(
            Program::Wsl(ubuntu_claude()).file_path(file),
            "/mnt/c/Users/Jean Dupont/.escouade/tui/pastes/4f2a.png"
        );
        assert_eq!(
            Program::Native(PathBuf::from(r"C:\bin\claude.exe")).file_path(file),
            r"C:\Users\Jean Dupont\.escouade\tui\pastes\4f2a.png"
        );
    }

    #[test]
    fn a_claude_of_wsl_runs_through_wsl_exe_its_files_and_variables_in_linux() {
        let launch = Program::Wsl(ubuntu_claude())
            .launch(
                r"C:\Users\me\proj",
                &strings(&[
                    "-p",
                    "--mcp-config",
                    r"C:\Users\me\.escouade\mcp\a1.json",
                    r"--settings=C:\Users\me\.escouade\tui\a1.json",
                    "--tools",
                    "",
                    "--system-prompt",
                    "l'été, $HOME et `ls` restent du texte\n",
                    "--settings",
                    r#"{"hooks":{}}"#,
                ]),
                &[
                    (
                        "CLAUDE_CONFIG_DIR".into(),
                        r"C:\Users\me\.escouade\claude\pro".into(),
                    ),
                    ("HTTPS_PROXY".into(), "http://proxy:3128".into()),
                ],
            )
            .unwrap();
        assert_eq!(
            launch.program,
            PathBuf::from(r"C:\Windows\System32\wsl.exe")
        );
        assert_eq!(
            launch.args,
            strings(&[
                "-d",
                "Ubuntu-24.04",
                "--exec",
                "/bin/sh",
                "-c",
                WSL_RUN,
                "/home/me/.local/bin/claude",
                // The folder it works in, which the script goes into or refuses.
                "/mnt/c/Users/me/proj",
                "-p",
                "--mcp-config",
                "/mnt/c/Users/me/.escouade/mcp/a1.json",
                "--settings=/mnt/c/Users/me/.escouade/tui/a1.json",
                "--tools",
                WSL_EMPTY,
                "--system-prompt",
                "l'été, $HOME et `ls` restent du texte\n",
                // Settings given inline are no file.
                "--settings",
                r#"{"hooks":{}}"#,
            ])
        );
        // The variables reach Linux by WSLENV, not on the command line (a token, a proxy's
        // password), and wsl.exe says what it has to say in UTF-8.
        let names = ["CLAUDE_CONFIG_DIR", "HTTPS_PROXY"];
        assert_eq!(
            launch.env,
            vec![
                (
                    "CLAUDE_CONFIG_DIR".to_string(),
                    "/mnt/c/Users/me/.escouade/claude/pro".to_string()
                ),
                ("HTTPS_PROXY".into(), "http://proxy:3128".into()),
                (
                    "WSLENV".into(),
                    wslenv(std::env::var("WSLENV").ok().as_deref(), &names).unwrap()
                ),
                ("WSL_UTF8".into(), "1".into()),
            ]
        );
        assert!(WSL_RUN.contains(&format!("'{WSL_EMPTY}'")));
    }

    #[test]
    fn the_folder_of_the_joined_files_is_given_to_a_claude_of_wsl_by_its_linux_path_in_both_forms()
    {
        let launch = Program::Wsl(ubuntu_claude())
            .launch(
                r"C:\Users\me\proj",
                &strings(&[
                    r"--add-dir=C:\Users\Jean Dupont\.escouade\attachments\a1",
                    "-p",
                    "--add-dir",
                    r"C:\Users\me\.escouade\attachments\a2",
                    "--tools",
                    "",
                ]),
                &[],
            )
            .unwrap();
        let tail = &launch.args[8..];
        assert_eq!(
            tail,
            strings(&[
                "--add-dir=/mnt/c/Users/Jean Dupont/.escouade/attachments/a1",
                "-p",
                "--add-dir",
                "/mnt/c/Users/me/.escouade/attachments/a2",
                "--tools",
                WSL_EMPTY,
            ])
        );
        // A claude of the system is given the folder as it is.
        let args = strings(&[r"--add-dir=C:\x\attachments\a1"]);
        let native = Program::Native(PathBuf::from(r"C:\tools\claude.exe"))
            .launch(r"C:\p", &args, &[])
            .unwrap();
        assert_eq!(native.args, args);
    }

    #[test]
    fn a_folder_wsl_cannot_reach_is_refused_rather_than_another_used() {
        let refused = Program::Wsl(ubuntu_claude())
            .launch(r"\\server\share\proj", &[], &[])
            .unwrap_err();
        assert!(
            refused.to_string().contains(r"\\server\share\proj"),
            "{refused}"
        );
        assert_eq!(
            out_of_wsl(Lang::En, r"\\server\share\proj", "Ubuntu"),
            r"The folder \\server\share\proj can’t be reached from WSL (Ubuntu): the Claude Code installed there can’t work in it."
        );
    }

    #[test]
    fn wslenv_names_the_variables_after_those_the_app_names() {
        assert_eq!(wslenv(None, &["A", "B"]).as_deref(), Some("A:B"));
        assert_eq!(
            wslenv(Some("USERPROFILE/p:"), &["A"]).as_deref(),
            Some("USERPROFILE/p:A")
        );
        assert_eq!(wslenv(Some(""), &[]), None);
    }

    #[test]
    fn a_program_of_the_system_starts_as_it_is() {
        let path = PathBuf::from(r"C:\tools\claude.exe");
        let args = strings(&["--tools", "", "--mcp-config", r"C:\x.json"]);
        let env = vec![("CLAUDE_CONFIG_DIR".to_string(), r"C:\cfg".to_string())];
        assert_eq!(
            Program::Native(path.clone())
                .launch(r"\\server\share", &args, &env)
                .unwrap(),
            Launch {
                program: path,
                args,
                env
            }
        );
    }

    fn fenced() -> Fenced {
        Fenced {
            program: PathBuf::from(r"C:\tools\claude.exe"),
            launcher: PathBuf::from(r"C:\Program Files\Escouade\escouade-fence-run.exe"),
            config: PathBuf::from(r"C:\Users\me\.escouade\barrier\run\a1.json"),
            env: vec![
                ("TEMP".into(), r"C:\Users\me\.escouade\agent-temp\a1".into()),
                ("TMP".into(), r"C:\Users\me\.escouade\agent-temp\a1".into()),
            ],
            path_first: vec![PathBuf::from(r"C:\git\cmd")],
            git_config: vec![("http.sslBackend".into(), "openssl".into())],
        }
    }

    /// WB-4: a program under the barrier starts through the launcher, its configuration file named by its path
    /// alone, the program and its arguments after `--` as they were; the agent's variables over the launch's,
    /// its copy of Git first on the `PATH`, Git's configuration after what the launch gave.
    #[test]
    fn a_program_under_the_barrier_starts_through_the_launcher_with_the_agents_variables() {
        let p = Program::Fenced(Box::new(fenced()));
        let args = strings(&["-p", "--settings", r"C:\x.json", ""]);
        let env = vec![
            ("CLAUDE_CONFIG_DIR".to_string(), r"C:\cfg".to_string()),
            ("temp".to_string(), r"C:\Windows\Temp".to_string()),
            ("PATH".to_string(), r"C:\bin".to_string()),
            ("GIT_CONFIG_COUNT".to_string(), "1".to_string()),
            (
                "GIT_CONFIG_KEY_0".to_string(),
                "core.sshCommand".to_string(),
            ),
            ("GIT_CONFIG_VALUE_0".to_string(), "ssh -i k".to_string()),
        ];
        let launch = p.launch(r"C:\p", &args, &env).unwrap();
        assert_eq!(
            launch.program,
            PathBuf::from(r"C:\Program Files\Escouade\escouade-fence-run.exe")
        );
        assert_eq!(
            launch.args,
            strings(&[
                "--config",
                r"C:\Users\me\.escouade\barrier\run\a1.json",
                "--",
                r"C:\tools\claude.exe",
                "-p",
                "--settings",
                r"C:\x.json",
                "",
            ])
        );
        let get = |k: &str| {
            launch
                .env
                .iter()
                .filter(|(n, _)| n.eq_ignore_ascii_case(k))
                .map(|(_, v)| v.clone())
                .collect::<Vec<_>>()
        };
        // The agent's temporary folder, once, in place of the launch's (whatever its case).
        assert_eq!(get("TEMP"), [r"C:\Users\me\.escouade\agent-temp\a1"]);
        assert_eq!(get("CLAUDE_CONFIG_DIR"), [r"C:\cfg"]);
        let sep = if cfg!(windows) { ";" } else { ":" };
        assert_eq!(get("PATH"), [format!(r"C:\git\cmd{sep}C:\bin")]);
        // Git's configuration after the launch's own.
        assert_eq!(get("GIT_CONFIG_COUNT"), ["2"]);
        assert_eq!(get("GIT_CONFIG_KEY_0"), ["core.sshCommand"]);
        assert_eq!(get("GIT_CONFIG_KEY_1"), ["http.sslBackend"]);
        assert_eq!(get("GIT_CONFIG_VALUE_1"), ["openssl"]);
        // Nothing of the barrier on the command line but the configuration file's path.
        assert!(!launch.args.iter().any(|a| a.starts_with("S-1-")));
    }

    #[test]
    fn a_program_put_in_place_of_one_under_the_barrier_stays_under_it() {
        let p = Program::Fenced(Box::new(fenced()));
        assert!(p.fenced());
        assert_eq!(p.native_path(), Some(Path::new(r"C:\tools\claude.exe")));
        assert_eq!(p.describe(), r"C:\tools\claude.exe");
        assert!(p.wsl().is_none());
        let node = p.with_native(PathBuf::from(r"C:\node\node.exe"));
        let launch = node.launch(r"C:\p", &strings(&["index.js"]), &[]).unwrap();
        assert_eq!(launch.program, fenced().launcher);
        assert_eq!(
            launch.args[3..],
            strings(&[r"C:\node\node.exe", "index.js"])
        );
        // A program of the system stays one.
        let plain = Program::Native(PathBuf::from("a")).with_native(PathBuf::from("b"));
        assert_eq!(plain, Program::Native(PathBuf::from("b")));
        assert!(!plain.fenced());
        // Without a count given, Git's configuration starts after the app's own.
        let launch = p.launch(r"C:\p", &[], &[]).unwrap();
        let base: usize = std::env::var("GIT_CONFIG_COUNT")
            .ok()
            .and_then(|n| n.parse().ok())
            .unwrap_or(0);
        assert!(launch.env.contains(&(
            format!("GIT_CONFIG_KEY_{base}"),
            "http.sslBackend".to_string()
        )));
    }
}
