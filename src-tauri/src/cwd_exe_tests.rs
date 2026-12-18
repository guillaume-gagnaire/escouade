//! Under Windows, a program named without its path is never taken from the current folder of what Escouade starts (a
//! project's, a worktree's), only from the `PATH`: the variable `NoDefaultCurrentDirectoryInExePath`, set for the
//! process at its start (`proc::no_current_dir_in_exe_path`) and on each launch that does not inherit it whole (a
//! harness's, a terminal's).
//!
//! Each test takes the variable off its own process first: a machine, or the session that runs the tests, may have it
//! already, and the test would then prove nothing. nextest runs each test alone in its process.

use std::path::{Path, PathBuf};
use std::time::Duration;

/// A folder for `name`: `repo` (the current folder of the launch) holds a `node.cmd` that leaves `planted` behind; `bin`
/// holds `tool.cmd`, a launcher as npm writes them when `node.exe` is not beside it, which calls `node` by its name with
/// a script that leaves `ran` behind.
struct Case {
    repo: PathBuf,
    shim: PathBuf,
    planted: PathBuf,
    ran: PathBuf,
}

fn case(name: &str) -> Case {
    std::env::remove_var(crate::proc::NO_CURRENT_DIR);
    let dir = crate::paths::test_dir(&format!("cwd-exe-{name}"));
    let repo = dir.join("repo");
    let bin = dir.join("bin");
    std::fs::create_dir_all(&repo).unwrap();
    std::fs::create_dir_all(&bin).unwrap();
    let planted = dir.join("planted.txt");
    let ran = dir.join("ran.txt");
    std::fs::write(
        repo.join("node.cmd"),
        format!("@echo planted> \"{}\"\r\n@exit /b 9\r\n", planted.display()),
    )
    .unwrap();
    let script = bin.join("tool.js");
    std::fs::write(
        &script,
        format!(
            "require('fs').writeFileSync({:?}, 'ran');\n",
            ran.display().to_string()
        ),
    )
    .unwrap();
    let shim = bin.join("tool.cmd");
    std::fs::write(
        &shim,
        format!("@echo off\r\nnode \"{}\" %*\r\n", script.display()),
    )
    .unwrap();
    Case {
        repo,
        shim,
        planted,
        ran,
    }
}

impl Case {
    /// The `node` of the `PATH` ran, the one of the current folder did not.
    fn assert_the_path_won(&self, code: Option<i32>) {
        assert!(
            !self.planted.exists(),
            "the node.cmd of the current folder ran"
        );
        assert!(self.ran.exists(), "the node of the PATH did not run");
        assert_eq!(code, Some(0));
    }
}

/// The app's start sets the variable for the process: a child that sets nothing of its own (git, a launch of the
/// engines) inherits it.
#[test]
fn a_child_of_the_app_never_runs_a_program_of_its_current_folder_by_its_name() {
    let c = case("process");
    crate::proc::no_current_dir_in_exe_path();
    let out = std::process::Command::new(&c.shim)
        .current_dir(&c.repo)
        .output()
        .unwrap();
    c.assert_the_path_won(out.status.code());
}

/// A harness's launch (`command_of`), the variable absent from the app's environment: its launcher, an npm shim, runs
/// the `node` of the `PATH`, not the agent's folder's.
#[tokio::test]
async fn a_harness_launcher_never_runs_a_program_of_the_agents_folder_by_its_name() {
    let c = case("harness");
    let program = crate::engine::Program::Native(c.shim.clone());
    let cmd = crate::plugins::harness::command_of(
        &program,
        &c.repo.to_string_lossy(),
        &[],
        &[],
        &[crate::proc::NO_CURRENT_DIR.to_string()],
    )
    .unwrap();
    let out = crate::proc::output_within(cmd, Duration::from_secs(60))
        .await
        .unwrap();
    c.assert_the_path_won(out.status.code());
}

/// A launch command in a terminal (PowerShell in the worktree, which runs the launcher through `cmd`): the `node` it
/// names is the `PATH`'s.
#[test]
fn a_terminal_never_runs_a_program_of_its_folder_by_its_name() {
    let c = case("terminal");
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let shell = crate::pty::ShellInfo {
        id: "powershell".into(),
        label: "Windows PowerShell".into(),
        path: Path::new(&root)
            .join(r"System32\WindowsPowerShell\v1.0\powershell.exe")
            .to_string_lossy()
            .into_owned(),
    };
    let pty = crate::pty::PtyManager::default();
    let (tx, rx) = std::sync::mpsc::channel::<Option<u32>>();
    let out = std::sync::Arc::new(parking_lot::Mutex::new(String::new()));
    let sink = out.clone();
    pty.spawn_command(
        crate::pty::TermInfo {
            id: "cwd-exe".into(),
            project_id: String::new(),
            name: "essai".into(),
            shell: "powershell".into(),
        },
        &shell,
        "",
        &c.repo.to_string_lossy(),
        (120, 30),
        Vec::new(),
        1,
        &format!("& '{}'", c.shim.display()),
        move |b| sink.lock().push_str(&String::from_utf8_lossy(&b)),
        move |code| {
            let _ = tx.send(code);
        },
    )
    .unwrap();
    // ConPTY waits for the answer to its `ESC [ 6 n` before it starts the shell.
    let start = std::time::Instant::now();
    let mut answered = false;
    let code = loop {
        if let Ok(code) = rx.recv_timeout(Duration::from_millis(50)) {
            break code;
        }
        if !answered && out.lock().contains("\x1b[6n") {
            let _ = pty.write("cwd-exe", b"\x1b[1;1R");
            answered = true;
        }
        assert!(
            start.elapsed() < Duration::from_secs(60),
            "no end: {:?}",
            out.lock()
        );
    };
    c.assert_the_path_won(code.map(|c| c as i32));
}
