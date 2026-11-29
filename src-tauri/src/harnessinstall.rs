//! « Installer » of a harness not found (ESC-733): the command its plugin's manifest gives (`contributes.harnesses[].
//! install`), for the system of the machine the core runs on — a server's, never the client's — run there, in its home
//! folder (`/data` in the image), as the account the core runs as (never root). Never a text the user typed: the
//! command is the manifest's, the window names only the harness. Its output goes to a file read while it runs (the
//! window follows it, `status`), and each run is written in the journal of the installations
//! (`harness-installs.jsonl` of the data: when, who, which command, from which plugin, how it ended). Once it ended,
//! the PATH of today is read again and the versions forgotten: the harness is found where it was put
//! (`syspath::install_folders`).

use crate::engine::registry::{self, Install};
use crate::model::EngineId;
use parking_lot::Mutex;
use serde::Serialize;
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};

/// The most of its output kept (its end).
const KEPT: usize = 64 * 1024;

/// The system the core runs on, as the window names it (`windows`, `mac`, `linux`): the one whose command is run.
pub fn this_os() -> &'static str {
    os_name(std::env::consts::OS)
}

/// `std::env::consts::OS` as the window names it.
pub fn os_name(os: &str) -> &'static str {
    match os {
        "windows" => "windows",
        "macos" => "mac",
        _ => "linux",
    }
}

/// The command that installs a harness on the system `os` (`windows`, `mac`, `linux`): Windows's, else the one of
/// macOS and Linux. Empty: its manifest gives none.
pub fn command_for(install: &Install, os: &str) -> &'static str {
    if os == "windows" {
        install.windows
    } else {
        install.unix
    }
}

/// The program and its arguments that run `command` on `os`: PowerShell under Windows (`irm … | iex`), `sh -c`
/// elsewhere (`curl … | bash`).
pub fn shell_for(os: &str, command: &str) -> (String, Vec<String>) {
    if os == "windows" {
        // Its output in UTF-8, not in the console's code page: the window reads it so.
        let command = format!(
            "[Console]::OutputEncoding = [System.Text.Encoding]::UTF8; $OutputEncoding = [System.Text.Encoding]::UTF8; {command}"
        );
        (
            "powershell.exe".into(),
            [
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-Command",
                command.as_str(),
            ]
            .map(String::from)
            .to_vec(),
        )
    } else {
        ("/bin/sh".into(), vec!["-c".into(), command.into()])
    }
}

/// Where a run stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum State {
    Running,
    Done,
    Failed,
}

/// A run of « Installer », as the window shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Run {
    pub engine: EngineId,
    pub state: State,
    /// The command run, as its manifest gives it.
    pub command: String,
    /// The plugin of anyone's that words it (SEC-30); none for the app's own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    /// The system it ran on.
    pub os: &'static str,
    /// Its output and its errors, without their colors (its end, past 64 KiB).
    pub output: String,
    /// How it ended (none: running, or stopped without a code).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<i32>,
    /// Why it did not start or end well, in a line.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub started_at: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ended_at: Option<i64>,
}

static RUNS: Mutex<Option<HashMap<EngineId, Run>>> = Mutex::new(None);

/// The file of the journal, in the data.
pub fn journal_file(data: &Path) -> PathBuf {
    data.join("harness-installs.jsonl")
}

/// The file of the output of a run of `engine`.
fn output_file(data: &Path, engine: EngineId) -> PathBuf {
    let name: String = engine
        .as_str()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    data.join("harness-install").join(format!("{name}.log"))
}

/// A line of the journal: `event` (`start`, `end`, `refused`), who asked, what.
pub fn journal(data: &Path, event: &str, who: &str, run: &Run) {
    let line = serde_json::json!({
        "at": run.ended_at.unwrap_or(run.started_at),
        "event": event,
        "who": who,
        "engine": run.engine,
        "os": run.os,
        "command": run.command,
        "from": run.from,
        "state": run.state,
        "code": run.code,
        "error": run.error,
    });
    let file = journal_file(data);
    let written = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&file)
        .and_then(|mut f| writeln!(f, "{line}"));
    if let Err(e) = written {
        log::warn!(
            "harness install: the journal {} not written: {e}",
            file.display()
        );
    }
    log::info!(
        "harness install: {event} of {} by {who} on {}: {}",
        engine_text(run.engine),
        run.os,
        run.command
    );
}

fn engine_text(e: EngineId) -> &'static str {
    e.as_str()
}

/// The core runs as root (Unix): it installs nothing then.
fn as_root() -> bool {
    #[cfg(unix)]
    {
        // SAFETY: geteuid cannot fail.
        unsafe { libc::geteuid() == 0 }
    }
    #[cfg(not(unix))]
    {
        false
    }
}

/// `text` without its colors, its end past `KEPT` bytes.
fn tidy(text: &str) -> String {
    let clean: String = text
        .lines()
        .map(crate::selfupdate::strip_ansi)
        .collect::<Vec<_>>()
        .join("\n");
    if clean.len() <= KEPT {
        return clean;
    }
    let mut from = clean.len() - KEPT;
    while !clean.is_char_boundary(from) {
        from += 1;
    }
    clean[from..].to_string()
}

/// What `start` needs to know of the harness and of the machine (given by a test).
pub struct Ask<'a> {
    pub data: &'a Path,
    pub engine: EngineId,
    /// Who asked: « la fenêtre » or the device's name, for the journal.
    pub who: &'a str,
    pub os: &'static str,
    /// The folder it runs in: the home folder.
    pub home: PathBuf,
}

/// Starts the installation of `ask.engine` with the command of its manifest for `ask.os`; its run as it starts, or why
/// it does not (no such harness, no command, root, one already running). Each start and each refusal is journaled.
pub fn start(ask: Ask<'_>) -> Result<Run, String> {
    let Some(engine) = registry::find(ask.engine) else {
        return Err(tr!(
            "Ce harness n’est apporté par aucun plugin installé.",
            "No installed plugin brings this harness."
        ));
    };
    start_with(ask, &engine.install(), engine.commands_from())
}

/// `start` with what the manifest of the harness says: its commands, the plugin of anyone's that words them.
pub fn start_with(ask: Ask<'_>, install: &Install, from: Option<String>) -> Result<Run, String> {
    let command = command_for(install, ask.os).trim().to_string();
    let mut run = Run {
        engine: ask.engine,
        state: State::Failed,
        command: command.clone(),
        from,
        os: ask.os,
        output: String::new(),
        code: None,
        error: None,
        started_at: crate::model::now_ms(),
        ended_at: None,
    };
    let refuse = |mut run: Run, why: String| {
        run.error = Some(why.clone());
        run.ended_at = Some(run.started_at);
        journal(ask.data, "refused", ask.who, &run);
        Err(why)
    };
    if command.is_empty() {
        return refuse(
            run,
            tr!(
                "Son plugin ne donne pas de commande d’installation pour ce système.",
                "Its plugin gives no install command for this system."
            ),
        );
    }
    if as_root() {
        return refuse(
            run,
            tr!(
                "Escouade tourne en root : il n’installe rien ainsi. Lance-le sous un compte sans privilèges.",
                "Escouade runs as root: it installs nothing that way. Run it under an account without privileges."
            ),
        );
    }
    // Checked and started under one lock: two clicks start one run.
    let mut guard = RUNS.lock();
    let runs = guard.get_or_insert_with(HashMap::new);
    if runs
        .get(&ask.engine)
        .is_some_and(|r| r.state == State::Running)
    {
        return refuse(
            run,
            tr!(
                "Son installation est déjà en cours.",
                "Its installation is already running."
            ),
        );
    }
    let out = output_file(ask.data, ask.engine);
    let spawned = out
        .parent()
        .map(std::fs::create_dir_all)
        .unwrap_or(Ok(()))
        .and_then(|_| spawn(ask.os, &command, &ask.home, &out));
    let mut child = match spawned {
        Ok(c) => c,
        Err(e) => return refuse(run, e.to_string()),
    };
    run.state = State::Running;
    journal(ask.data, "start", ask.who, &run);
    runs.insert(ask.engine, run.clone());
    drop(guard);
    let (data, who, engine_id) = (ask.data.to_path_buf(), ask.who.to_string(), ask.engine);
    std::thread::spawn(move || {
        let ended = child.wait();
        let said = read(&out);
        let mut runs = RUNS.lock();
        let Some(run) = runs.get_or_insert_with(HashMap::new).get_mut(&engine_id) else {
            return;
        };
        run.output = said;
        run.ended_at = Some(crate::model::now_ms());
        match ended {
            Ok(exit) => {
                run.code = exit.code();
                run.state = if exit.success() {
                    State::Done
                } else {
                    State::Failed
                };
                if !exit.success() {
                    run.error = Some(match exit.code() {
                        Some(c) => format!("exit code {c}"),
                        None => "stopped".into(),
                    });
                }
            }
            Err(e) => {
                run.state = State::Failed;
                run.error = Some(e.to_string());
            }
        }
        let done = run.clone();
        drop(runs);
        // Found where it was put: the PATH of today, the versions read again, its own asked (ESC-424).
        crate::syspath::refresh();
        registry::forget();
        registry::gesture(engine_id);
        journal(&data, "end", &who, &done);
    });
    Ok(run)
}

/// `command` started on `os` in `home`, its output and errors in `out`, nothing on its input, no window.
fn spawn(os: &str, command: &str, home: &Path, out: &Path) -> std::io::Result<std::process::Child> {
    let file = std::fs::File::create(out)?;
    let (program, args) = shell_for(os, command);
    let mut cmd = std::process::Command::new(program);
    cmd.args(args)
        .current_dir(home)
        .stdin(std::process::Stdio::null())
        .stdout(file.try_clone()?)
        .stderr(file);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(crate::proc::CREATE_NO_WINDOW);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    cmd.spawn()
}

fn read(out: &Path) -> String {
    tidy(
        &std::fs::read(out)
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .unwrap_or_default(),
    )
}

/// The last run of `engine` since the core started, its output as it is now; none.
pub fn status(data: &Path, engine: EngineId) -> Option<Run> {
    let mut run = RUNS.lock().as_ref()?.get(&engine)?.clone();
    if run.state == State::Running {
        run.output = read(&output_file(data, engine));
    }
    Some(run)
}
