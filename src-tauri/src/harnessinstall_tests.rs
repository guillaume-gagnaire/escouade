//! « Installer » of a harness (ESC-733): the command of the core's system, run in its home folder, followed, journaled.

use crate::engine::registry::Install;
use crate::harnessinstall::{self, Ask, Run, State};
use crate::model::EngineId;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const CLAUDE: Install = Install {
    windows: "irm https://claude.ai/install.ps1 | iex",
    unix: "curl -fsSL https://claude.ai/install.sh | bash",
};

#[test]
fn the_command_is_the_one_of_the_system_of_the_core_not_of_the_client() {
    // A server under Linux (or macOS) runs its Unix command, whatever the system of the computer that asks.
    assert_eq!(
        harnessinstall::command_for(&CLAUDE, "linux"),
        "curl -fsSL https://claude.ai/install.sh | bash"
    );
    assert_eq!(harnessinstall::command_for(&CLAUDE, "mac"), CLAUDE.unix);
    assert_eq!(
        harnessinstall::command_for(&CLAUDE, "windows"),
        "irm https://claude.ai/install.ps1 | iex"
    );
    // Rust's names, as the window's.
    assert_eq!(harnessinstall::os_name("linux"), "linux");
    assert_eq!(harnessinstall::os_name("macos"), "mac");
    assert_eq!(harnessinstall::os_name("windows"), "windows");
    assert_eq!(harnessinstall::os_name("freebsd"), "linux");
    // The machine a server tells its clients in its handshake says its system.
    let machine = crate::remoteapi::this_machine();
    assert_eq!(machine.os, harnessinstall::this_os());
    assert_eq!(
        harnessinstall::this_os(),
        if cfg!(windows) {
            "windows"
        } else if cfg!(target_os = "macos") {
            "mac"
        } else {
            "linux"
        }
    );
    // And a server of before, which does not say it, is read as one that does not.
    let old: crate::remoteapi::proto::Machine =
        serde_json::from_value(serde_json::json!({ "host": "vps", "user": "escouade" })).unwrap();
    assert_eq!(old.os, "");
    assert!(!serde_json::to_string(&old).unwrap().contains("\"os\""));
}

#[test]
fn the_shell_of_each_system_runs_the_command_as_given() {
    let (program, args) = harnessinstall::shell_for("linux", CLAUDE.unix);
    assert_eq!(program, "/bin/sh");
    assert_eq!(args, vec!["-c".to_string(), CLAUDE.unix.to_string()]);
    let (program, args) = harnessinstall::shell_for("windows", CLAUDE.windows);
    assert_eq!(program, "powershell.exe");
    // Its output in UTF-8 (the window reads it so), then the command as given.
    let last = args.last().unwrap();
    assert!(last.starts_with("[Console]::OutputEncoding"), "{last}");
    assert!(last.ends_with(&format!("; {}", CLAUDE.windows)), "{last}");
    assert!(args.contains(&"-NonInteractive".to_string()));
}

/// The lines of the journal of `data`.
fn journal(data: &Path) -> Vec<serde_json::Value> {
    std::fs::read_to_string(harnessinstall::journal_file(data))
        .unwrap_or_default()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

/// The run of `engine` once it ended.
fn ended(data: &Path, engine: EngineId) -> Run {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let run = harnessinstall::status(data, engine).expect("a run");
        // Its end is journaled after it is told: wait for both.
        let journaled = journal(data)
            .iter()
            .any(|l| l["event"] == "end" && l["engine"] == engine.as_str());
        if run.state != State::Running && journaled {
            return run;
        }
        assert!(Instant::now() < deadline, "still running: {run:?}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn ask<'a>(data: &'a Path, engine: EngineId, home: PathBuf) -> Ask<'a> {
    Ask {
        data,
        engine,
        who: "Poste de test",
        os: harnessinstall::this_os(),
        home,
    }
}

#[test]
fn installing_runs_the_command_in_the_home_folder_its_output_followed_and_journaled() {
    let dir = crate::paths::test_dir("esc733-install-done");
    let (data, home) = (dir.join("data"), dir.join("home"));
    std::fs::create_dir_all(&data).unwrap();
    std::fs::create_dir_all(&home).unwrap();
    let engine = EngineId::new("plugin:dev.example.inst:done");
    // It puts a program in the home folder's ~/.local/bin, as Claude Code's installer does, and says so.
    let install = Install {
        windows: "New-Item -ItemType Directory -Force .local\\bin | Out-Null; Set-Content .local\\bin\\inst.cmd '@echo 1.0.0'; Write-Output 'installé dans ~/.local/bin'",
        unix: "mkdir -p .local/bin && printf '#!/bin/sh\\necho 1.0.0\\n' > .local/bin/inst && chmod +x .local/bin/inst && echo 'installé dans ~/.local/bin'",
    };
    let run = harnessinstall::start_with(
        ask(&data, engine, home.clone()),
        &install,
        Some("dev.example.inst".into()),
    )
    .unwrap();
    assert_eq!(run.state, State::Running);
    assert_eq!(
        run.command,
        harnessinstall::command_for(&install, harnessinstall::this_os())
    );
    assert_eq!(run.from.as_deref(), Some("dev.example.inst"));
    let run = ended(&data, engine);
    assert_eq!(run.state, State::Done, "{run:?}");
    assert_eq!(run.code, Some(0));
    assert!(run.output.contains("installé dans ~/.local/bin"), "{run:?}");
    let program =
        home.join(".local")
            .join("bin")
            .join(if cfg!(windows) { "inst.cmd" } else { "inst" });
    assert!(program.is_file(), "{program:?}");
    // Its folder is one the PATH of today gains: the harness is found with no setting.
    assert!(
        crate::syspath::install_folders(Some(&home), None, None, None)
            .contains(&home.join(".local").join("bin"))
    );
    // Journaled: who, what, from which plugin, how it ended.
    let lines = journal(&data);
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert_eq!(lines[0]["event"], "start");
    assert_eq!(lines[0]["who"], "Poste de test");
    assert_eq!(lines[0]["command"], run.command);
    assert_eq!(lines[0]["from"], "dev.example.inst");
    assert_eq!(lines[1]["event"], "end");
    assert_eq!(lines[1]["state"], "done");
    assert_eq!(lines[1]["code"], 0);
}

#[test]
fn a_failed_installation_says_its_output_and_its_code() {
    let dir = crate::paths::test_dir("esc733-install-failed");
    let (data, home) = (dir.join("data"), dir.join("home"));
    std::fs::create_dir_all(&data).unwrap();
    std::fs::create_dir_all(&home).unwrap();
    let engine = EngineId::new("plugin:dev.example.inst:failed");
    let install = Install {
        windows: "Write-Output 'npm ERR! EACCES'; exit 3",
        unix: "echo 'npm ERR! EACCES' >&2; exit 3",
    };
    harnessinstall::start_with(ask(&data, engine, home), &install, None).unwrap();
    let run = ended(&data, engine);
    assert_eq!(run.state, State::Failed, "{run:?}");
    assert_eq!(run.code, Some(3));
    assert!(run.output.contains("npm ERR! EACCES"), "{run:?}");
    assert_eq!(run.error.as_deref(), Some("exit code 3"));
    let lines = journal(&data);
    assert_eq!(lines[1]["state"], "failed");
    assert_eq!(lines[1]["code"], 3);
}

#[test]
fn a_harness_without_a_command_for_the_system_is_refused_and_journaled() {
    let dir = crate::paths::test_dir("esc733-install-none");
    let data = dir.join("data");
    std::fs::create_dir_all(&data).unwrap();
    let engine = EngineId::new("plugin:dev.example.inst:none");
    let refused =
        harnessinstall::start_with(ask(&data, engine, dir.clone()), &Install::default(), None)
            .unwrap_err();
    assert!(!refused.is_empty());
    assert!(harnessinstall::status(&data, engine).is_none());
    let lines = journal(&data);
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0]["event"], "refused");
    // And one no plugin brings: refused before anything runs.
    let unknown = EngineId::new("plugin:dev.example.inst:unknown");
    assert!(harnessinstall::start(ask(&data, unknown, dir)).is_err());
}

#[test]
fn a_second_start_while_one_runs_is_refused() {
    let dir = crate::paths::test_dir("esc733-install-twice");
    let (data, home) = (dir.join("data"), dir.join("home"));
    std::fs::create_dir_all(&data).unwrap();
    std::fs::create_dir_all(&home).unwrap();
    let engine = EngineId::new("plugin:dev.example.inst:twice");
    let install = Install {
        windows: "Start-Sleep -Seconds 2",
        unix: "sleep 2",
    };
    harnessinstall::start_with(ask(&data, engine, home.clone()), &install, None).unwrap();
    assert!(harnessinstall::start_with(ask(&data, engine, home), &install, None).is_err());
    assert_eq!(ended(&data, engine).state, State::Done);
}

#[test]
fn a_harness_in_the_servers_home_is_found_in_its_local_bin_or_npm_global_with_no_setting() {
    // The image of escouade-server: HOME is /data, npm's prefix /data/.npm-global.
    let data = Path::new("/data");
    let unix = crate::syspath::folders_of(true, Some(data), None, None, None, None);
    assert!(unix.contains(&data.join(".local").join("bin")), "{unix:?}");
    assert!(
        unix.contains(&data.join(".npm-global").join("bin")),
        "{unix:?}"
    );
    // NPM_CONFIG_PREFIX (the image's), and a prefix of ~/.npmrc under the home folder.
    let unix = crate::syspath::folders_of(
        true,
        Some(data),
        None,
        None,
        Some(Path::new("/data/.npm-global")),
        Some("prefix=~/.npm-packages\n"),
    );
    assert_eq!(unix[0], data.join(".npm-global").join("bin"));
    assert!(
        unix.contains(&data.join(".npm-packages").join("bin")),
        "{unix:?}"
    );
    // And on the disk: only the folders that are there, the home folder's included.
    let dir = crate::paths::test_dir("esc733-home-folders");
    let home = dir.join("home");
    std::fs::create_dir_all(home.join(".local").join("bin")).unwrap();
    std::fs::create_dir_all(home.join(".npm-global").join("bin")).unwrap();
    let found = crate::syspath::install_folders(Some(&home), None, None, None);
    assert!(
        found.contains(&home.join(".local").join("bin")),
        "{found:?}"
    );
    if cfg!(unix) {
        assert!(
            found.contains(&home.join(".npm-global").join("bin")),
            "{found:?}"
        );
    }
}
