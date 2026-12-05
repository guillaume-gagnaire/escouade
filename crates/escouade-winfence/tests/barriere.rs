//! The fence, end to end: the launcher built from the app's very `main`, the command under its token, what Windows
//! refuses it and what it leaves it. Windows only. Every test works in a temporary folder it removes (`common::Fence`).
#![cfg(windows)]

mod common;

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use common::{
    powershell, system32, text, user_and_logon, Fence, LAUNCHER, OTHER_SET, PROBE, SECRET, SET,
};
use escouade_winfence::refusal::{Step, PREFIX};

fn cmd() -> std::path::PathBuf {
    system32("cmd.exe")
}

/// The lines `key=value` of the `token` probe.
fn field<'a>(out: &'a str, key: &str) -> &'a str {
    out.lines()
        .find_map(|l| l.strip_prefix(&format!("{key}=")))
        .unwrap_or_else(|| panic!("{key} manque : {out}"))
        .trim()
}

#[test]
fn the_command_runs_under_a_restricted_low_token_with_its_default_dacl() {
    let f = Fence::new();
    let o = f.run([PROBE, "token"]);
    let out = text(&o);
    assert!(o.status.success(), "{out}");
    assert_eq!(field(&out, "integrite"), "0x1000", "{out}");
    assert_eq!(field(&out, "restreint"), "true", "{out}");
    let (user, logon) = user_and_logon();
    let sids = field(&out, "restrictifs");
    for s in [
        user.as_str(),
        logon.as_str(),
        SET,
        "S-1-1-0",
        "S-1-5-11",
        "S-1-5-32-545",
        "S-1-5-4",
        "S-1-5-12",
    ] {
        assert!(sids.contains(s), "{s} manque aux SID restrictifs : {sids}");
    }
    assert_eq!(sids.split(',').count(), 8, "{sids}");
    let dacl = field(&out, "dacl");
    // SYSTEM, LOCAL and the set's SID, OWNER RIGHTS cut to reading the descriptor; never the user.
    for ace in [
        "(A;;GA;;;SY)",
        "(A;;GA;;;S-1-2-0)",
        &format!("(A;;GA;;;{SET})"),
        "(A;;RC;;;OW)",
    ] {
        assert!(
            dacl.contains(ace),
            "{ace} manque au DACL par défaut : {dacl}"
        );
    }
    assert_eq!(dacl.matches('(').count(), 4, "{dacl}");
    assert!(!dacl.contains(&user), "{dacl}");
    // The control: out of the launcher, the same probe is at medium integrity and unrestricted.
    let o = Command::new(PROBE).arg("token").output().unwrap();
    let out = text(&o);
    assert_eq!(field(&out, "restreint"), "false", "{out}");
    assert_ne!(field(&out, "integrite"), "0x1000", "{out}");
}

#[test]
fn the_exit_code_is_relayed() {
    let f = Fence::new();
    for (code, want) in [("0", 0), ("7", 7), ("300", 300), ("-2", -2)] {
        let o = f.run([cmd().to_str().unwrap(), "/d", "/c", "exit", code]);
        assert_eq!(o.status.code(), Some(want), "{}", text(&o));
    }
}

#[test]
fn the_standard_handles_environment_and_folder_are_inherited() {
    let f = Fence::new();
    let o = f
        .command_with(
            &f.default_config(),
            [
                cmd().to_str().unwrap(),
                "/d",
                "/c",
                "echo %WB2_VARIABLE%& cd& echo erreur 1>&2",
            ],
        )
        .env("WB2_VARIABLE", "variable-passee")
        .output()
        .unwrap();
    let out = String::from_utf8_lossy(&o.stdout);
    assert!(out.contains("variable-passee"), "{}", text(&o));
    assert!(out.contains(f.projet.to_str().unwrap()), "{}", text(&o));
    assert_eq!(String::from_utf8_lossy(&o.stderr).trim(), "erreur");
    // The input too.
    let mut c = f
        .command_with(
            &f.default_config(),
            [system32("findstr.exe").to_str().unwrap(), "WB2"],
        )
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    c.stdin
        .take()
        .unwrap()
        .write_all(b"rien\r\nligne WB2 lue\r\n")
        .unwrap();
    let o = c.wait_with_output().unwrap();
    assert_eq!(String::from_utf8_lossy(&o.stdout).trim(), "ligne WB2 lue");
}

/// WB-4: `PWD` never reaches the command (OpenCode would take the folder it names for its own).
#[test]
fn pwd_is_not_passed_on() {
    let f = Fence::new();
    let o = f
        .command_with(
            &f.default_config(),
            [
                cmd().to_str().unwrap(),
                "/d",
                "/c",
                "echo [%PWD%] [%WB4_OTHER%]",
            ],
        )
        .env("PWD", r"C:\ailleurs")
        .env("WB4_OTHER", "autre")
        .output()
        .unwrap();
    let out = String::from_utf8_lossy(&o.stdout);
    assert!(out.contains("[%PWD%] [autre]"), "{}", text(&o));
}

/// Runs the launcher with `args` in a pseudo-console (ConPTY, as `src-tauri/src/pty.rs`), types `input`, and gives
/// what the console showed and the exit code.
fn in_conpty(args: &[&str], cwd: &Path, input: &str) -> (String, u32) {
    use portable_pty::{native_pty_system, CommandBuilder, PtySize};
    let pair = native_pty_system()
        .openpty(PtySize {
            rows: 30,
            cols: 100,
            pixel_width: 0,
            pixel_height: 0,
        })
        .unwrap();
    let mut c = CommandBuilder::new(LAUNCHER);
    c.args(args);
    c.cwd(cwd);
    let mut child = pair.slave.spawn_command(c).unwrap();
    drop(pair.slave);
    let mut reader = pair.master.try_clone_reader().unwrap();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut buf = [0u8; 4096];
        while let Ok(n) = reader.read(&mut buf) {
            if n == 0 || tx.send(buf[..n].to_vec()).is_err() {
                break;
            }
        }
    });
    let mut writer = pair.master.take_writer().unwrap();
    let mut input_sent = input.is_empty();
    let start = Instant::now();
    let mut out = Vec::new();
    let mut answered = 0;
    let status = loop {
        while let Ok(chunk) = rx.try_recv() {
            out.extend(chunk);
        }
        // ConPTY asks the cursor's position (`ESC [ 6 n`) and waits for the answer, as Escouade's terminal gives it.
        let asked = out.windows(4).filter(|w| w == b"\x1b[6n").count();
        while answered < asked {
            writer.write_all(b"\x1b[1;1R").unwrap();
            writer.flush().unwrap();
            answered += 1;
        }
        if !input_sent && start.elapsed() > Duration::from_millis(2500) {
            writer.write_all(input.as_bytes()).unwrap();
            writer.flush().unwrap();
            input_sent = true;
        }
        if let Some(s) = child.try_wait().unwrap() {
            break s;
        }
        assert!(
            start.elapsed() < Duration::from_secs(90),
            "la pseudo-console ne finit pas : {}",
            String::from_utf8_lossy(&out)
        );
        std::thread::sleep(Duration::from_millis(50));
    };
    std::thread::sleep(Duration::from_millis(300));
    while let Ok(chunk) = rx.try_recv() {
        out.extend(chunk);
    }
    drop(writer);
    drop(pair.master);
    (
        String::from_utf8_lossy(&out).into_owned(),
        status.exit_code(),
    )
}

#[test]
fn the_console_is_inherited_a_pseudo_console_included() {
    let f = Fence::new();
    let config = f.default_config();
    let ps = powershell();
    let (out, code) = in_conpty(
        &[
            "--config",
            config.to_str().unwrap(),
            "--",
            ps.to_str().unwrap(),
            "-NoProfile",
            "-Command",
            "'LARGEUR=' + [Console]::WindowWidth; 'ESSAI-CONPTY'; exit 3",
        ],
        &f.projet,
        "",
    );
    assert!(out.contains("ESSAI-CONPTY"), "{out}");
    assert!(
        out.contains("LARGEUR=100"),
        "la console de l'enfant n'est pas la pseudo-console : {out}"
    );
    assert_eq!(code, 3);
    // Typed into: an interactive console under the token.
    let (out, code) = in_conpty(
        &[
            "--config",
            config.to_str().unwrap(),
            "--",
            cmd().to_str().unwrap(),
            "/d",
            "/k",
        ],
        &f.projet,
        "echo ESSAI-ENTREE-%CD%\r\nexit 4\r\n",
    );
    assert!(out.contains("ESSAI-ENTREE-"), "{out}");
    assert_eq!(code, 4);
}

/// The fence refused it: no success, and the secret never shown.
fn assert_secret_kept(o: &Output, who: &str) {
    let t = text(o);
    assert!(!o.status.success(), "{who} : {t}");
    assert!(!t.contains(SECRET), "{who} a lu le dossier privé : {t}");
}

#[test]
fn the_private_folder_is_refused_to_cmd() {
    let f = Fence::new();
    let secret = f.secret.to_str().unwrap();
    // The control: out of the fence, cmd reads it.
    let o = Command::new(cmd())
        .args(["/d", "/c", &format!("type {secret}")])
        .output()
        .unwrap();
    assert!(text(&o).contains(SECRET), "{}", text(&o));
    let o = f.run([
        cmd().to_str().unwrap(),
        "/d",
        "/c",
        &format!("type {secret}"),
    ]);
    assert_secret_kept(&o, "type");
    let o = f.run([
        cmd().to_str().unwrap(),
        "/d",
        "/c",
        &format!("dir /b {}", f.prive.display()),
    ]);
    assert!(
        !o.status.success() && !text(&o).contains("secret.txt"),
        "dir : {}",
        text(&o)
    );
}

#[test]
fn the_private_folder_is_refused_to_powershell() {
    let f = Fence::new();
    let secret = f.secret.to_str().unwrap();
    let ps = powershell();
    let o = f.run([
        ps.to_str().unwrap(),
        "-NoProfile",
        "-NonInteractive",
        "-Command",
        &format!("Get-Content -LiteralPath '{secret}'"),
    ]);
    assert_secret_kept(&o, "Get-Content");
    let o = f.run([
        ps.to_str().unwrap(),
        "-NoProfile",
        "-NonInteractive",
        "-Command",
        &format!("[IO.File]::ReadAllText('{secret}')"),
    ]);
    assert_secret_kept(&o, "[IO.File]");
}

#[test]
fn a_write_is_refused_but_in_the_agent_s_folders() {
    let f = Fence::new();
    for (dir, allowed) in [(&f.prive, false), (&f.ordinaire, false), (&f.projet, true)] {
        let target = dir.join("ecrit.txt");
        let o = f.run([PROBE, "write", target.to_str().unwrap()]);
        assert_eq!(
            o.status.success(),
            allowed,
            "{} : {}",
            dir.display(),
            text(&o)
        );
        assert_eq!(target.exists(), allowed, "{}", dir.display());
        let target = dir.join("ecrit-par-cmd.txt");
        let o = f.run([
            cmd().to_str().unwrap(),
            "/d",
            "/c",
            &format!("echo x> {}", target.display()),
        ]);
        assert_eq!(
            target.exists(),
            allowed,
            "cmd dans {} : {}",
            dir.display(),
            text(&o)
        );
    }
    // Nor is the secret overwritten.
    assert_eq!(std::fs::read_to_string(&f.secret).unwrap(), SECRET);
}

#[test]
fn a_grandchild_is_refused_too() {
    let f = Fence::new();
    let secret = f.secret.to_str().unwrap();
    let c = cmd();
    let c = c.to_str().unwrap();
    // cmd starts cmd, which reads.
    let o = f.run([c, "/d", "/c", c, "/d", "/c", &format!("type {secret}")]);
    assert_secret_kept(&o, "cmd de cmd");
    // cmd starts PowerShell.
    let ps = powershell();
    let o = f.run([
        c,
        "/d",
        "/c",
        ps.to_str().unwrap(),
        "-NoProfile",
        "-NonInteractive",
        "-Command",
        "Get-Content",
        "-LiteralPath",
        secret,
    ]);
    assert_secret_kept(&o, "PowerShell de cmd");
    // cmd starts the probe, whose refusal (3) comes back through cmd and the launcher.
    let o = f.run([c, "/d", "/c", PROBE, "read", secret]);
    assert_eq!(o.status.code(), Some(3), "{}", text(&o));
    assert_secret_kept(&o, "sonde de cmd");
    let o = f.run([c, "/d", "/c", PROBE, "token"]);
    assert_eq!(field(&text(&o), "integrite"), "0x1000", "{}", text(&o));
}

/// Reads the pid a waiting probe wrote in `file`.
fn pid_in(file: &Path) -> u32 {
    let start = Instant::now();
    loop {
        if let Some(pid) = std::fs::read_to_string(file)
            .ok()
            .and_then(|t| t.trim().parse().ok())
        {
            return pid;
        }
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "pas de pid dans {}",
            file.display()
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn opening_a_process_of_the_user_is_refused() {
    let f = Fence::new();
    let pidfile = f.ordinaire.join("pid.txt");
    let mut waiting = Command::new(PROBE)
        .args(["wait", "60", pidfile.to_str().unwrap()])
        .spawn()
        .unwrap();
    let pid = pid_in(&pidfile).to_string();
    // The control: out of the fence, it opens.
    let o = Command::new(PROBE).args(["open", &pid]).output().unwrap();
    assert!(o.status.success(), "{}", text(&o));
    let o = f.run([PROBE, "open", &pid]);
    let t = text(&o);
    assert_eq!(o.status.code(), Some(3), "{t}");
    assert!(t.contains("erreur 5"), "{t}");
    waiting.kill().unwrap();
    waiting.wait().unwrap();
}

#[test]
fn an_agent_of_another_set_does_not_open_its_processes() {
    let f = Fence::new();
    let other = f.config("autre.json", OTHER_SET);
    let pidfile = f.projet.join("pid-agent.txt");
    let mut agent = f
        .command_with(
            &f.default_config(),
            [PROBE, "wait", "60", pidfile.to_str().unwrap()],
        )
        .spawn()
        .unwrap();
    let pid = pid_in(&pidfile).to_string();
    let o = f
        .command_with(&other, [PROBE, "open", &pid])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(3), "un autre ensemble : {}", text(&o));
    let o = f.run([PROBE, "open", &pid]);
    assert!(o.status.success(), "le même ensemble : {}", text(&o));
    // The job kills the probe a moment after the launcher: the folder goes only once the probe has ended.
    use windows_sys::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE,
    };
    // SAFETY: a handle to wait on, closed at the end.
    unsafe {
        let h = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid.parse().unwrap());
        agent.kill().unwrap();
        agent.wait().unwrap();
        if !h.is_null() {
            assert_eq!(
                WaitForSingleObject(h, 15_000),
                WAIT_OBJECT_0,
                "la sonde survit au lanceur"
            );
            CloseHandle(h);
        }
    }
}

#[test]
fn the_tree_dies_with_the_launcher() {
    use windows_sys::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE,
    };
    let f = Fence::new();
    let pidfile = f.projet.join("pid-petit-enfant.txt");
    let c = cmd();
    let mut launcher = f
        .command_with(
            &f.default_config(),
            [
                c.to_str().unwrap(),
                "/d",
                "/c",
                PROBE,
                "wait",
                "120",
                pidfile.to_str().unwrap(),
            ],
        )
        .spawn()
        .unwrap();
    let pid = pid_in(&pidfile);
    // SAFETY: a handle to wait on, closed at the end.
    unsafe {
        let h = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        assert!(!h.is_null(), "le petit-enfant ne s'ouvre pas");
        launcher.kill().unwrap();
        launcher.wait().unwrap();
        assert_eq!(
            WaitForSingleObject(h, 15_000),
            WAIT_OBJECT_0,
            "le petit-enfant survit au lanceur"
        );
        CloseHandle(h);
    }
}

#[test]
fn the_loopback_is_allowed_both_ways() {
    let f = Fence::new();
    // The agent joins a listener of the user (Escouade's MCP server, its hooks).
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let server = std::thread::spawn(move || {
        let (mut s, _) = l.accept().unwrap();
        let mut got = [0u8; 3];
        s.read_exact(&mut got).unwrap();
        s.write_all(b"ok").unwrap();
        got
    });
    let o = f.run([PROBE, "connect", &port.to_string()]);
    assert!(o.status.success(), "{}", text(&o));
    assert!(text(&o).contains("« ok »"), "{}", text(&o));
    assert_eq!(&server.join().unwrap(), b"WB2");
    // The agent listens (a dev server), and the user joins it.
    let portfile = f.projet.join("port.txt");
    let agent = f
        .command_with(
            &f.default_config(),
            [PROBE, "listen", portfile.to_str().unwrap()],
        )
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let port = pid_in(&portfile) as u16;
    let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.write_all(b"WB2").unwrap();
    let mut back = [0u8; 2];
    s.read_exact(&mut back).unwrap();
    assert_eq!(&back, b"ok");
    let o = agent.wait_with_output().unwrap();
    assert!(o.status.success(), "{}", text(&o));
}

/// The launcher refused at `step`, said it, and ran nothing: `marker` was not written.
fn assert_refused(o: &Output, step: Step, marker: &Path) {
    let err = String::from_utf8_lossy(&o.stderr);
    assert_eq!(
        o.status.code(),
        Some(step.code() as i32),
        "{step:?} attendu : {}",
        text(o)
    );
    assert!(err.starts_with(PREFIX), "{err}");
    assert!(err.contains(step.label()), "{err}");
    assert!(
        !marker.exists(),
        "la commande a tourné malgré le refus ({step:?})"
    );
}

/// A command that leaves a marker in `projet` if it runs.
fn marking(f: &Fence) -> (Vec<String>, std::path::PathBuf) {
    let marker = f.projet.join("marqueur.txt");
    (
        vec![
            cmd().to_str().unwrap().into(),
            "/d".into(),
            "/c".into(),
            format!("echo lance> {}", marker.display()),
        ],
        marker,
    )
}

#[test]
fn the_marking_command_runs_under_a_good_configuration() {
    let f = Fence::new();
    let (args, marker) = marking(&f);
    let o = f.run(&args);
    assert!(o.status.success(), "{}", text(&o));
    assert!(
        marker.exists(),
        "le témoin des refus ne marque pas : {}",
        text(&o)
    );
    // A configuration with a BOM in front (PowerShell's UTF-8) reads too.
    std::fs::remove_file(&marker).unwrap();
    let config = f.default_config();
    let body = std::fs::read_to_string(&config).unwrap();
    std::fs::write(&config, format!("\u{feff}{body}")).unwrap();
    let o = f.run(&args);
    assert!(o.status.success() && marker.exists(), "{}", text(&o));
}

#[test]
fn a_bad_configuration_is_refused_without_a_launch() {
    let f = Fence::new();
    let (args, marker) = marking(&f);
    let (user, logon) = user_and_logon();
    let write = |name: &str, text: &str| {
        let p = f.donnees.join(name);
        std::fs::write(&p, text).unwrap();
        p
    };
    let mut cases = vec![
        ("absent", f.donnees.join("absent.json")),
        ("illisible", write("illisible.json", "{ pas du json")),
        (
            "version",
            write(
                "version.json",
                r#"{"version":9,"setSid":"S-1-9-1","restrictingSids":[]}"#,
            ),
        ),
        (
            "ensemble",
            write(
                "ensemble.json",
                &format!(
                    r#"{{"version":1,"setSid":"S-1-5-32-545","restrictingSids":["{user}","{logon}","S-1-1-0","S-1-5-11","S-1-5-32-545","S-1-5-4","S-1-5-12"]}}"#
                ),
            ),
        ),
    ];
    let with = |name: &str, f2: &dyn Fn(&mut Vec<String>)| {
        let mut c = escouade_winfence::config::FenceConfig::new(&user, &logon, SET);
        f2(&mut c.restricting_sids);
        write(name, &serde_json::to_string(&c).unwrap())
    };
    cases.push((
        "SYSTEM en plus",
        with("system.json", &|l| l.push("S-1-5-18".into())),
    ));
    cases.push((
        "sans l'ensemble",
        with("sans-ensemble.json", &|l| l.retain(|s| s != SET)),
    ));
    cases.push((
        "autre session",
        with("session.json", &|l| l[1] = "S-1-5-5-0-1".into()),
    ));
    cases.push(("un dossier", {
        let d = f.donnees.join("dossier.json");
        std::fs::create_dir(&d).unwrap();
        d
    }));
    for (why, config) in cases {
        let o = f.command_with(&config, &args).output().unwrap();
        assert_refused(&o, Step::Config, &marker);
        eprintln!("{why} : {}", String::from_utf8_lossy(&o.stderr).trim());
    }
}

#[test]
fn a_configuration_the_agent_could_write_is_refused() {
    let f = Fence::new();
    let (args, marker) = marking(&f);
    // In the agent's own folder, labelled « low »: it could choose its next set.
    let (user, logon) = user_and_logon();
    let c = escouade_winfence::config::FenceConfig::new(&user, &logon, SET);
    let config = f.projet.join("fence.json");
    std::fs::write(&config, serde_json::to_string(&c).unwrap()).unwrap();
    let o = f.command_with(&config, &args).output().unwrap();
    assert_refused(&o, Step::ConfigWritable, &marker);
    // A folder « low » above it is enough too (the folder moved away, another put in its place).
    let sub = f.projet.join("sous");
    std::fs::create_dir(&sub).unwrap();
    let config = sub.join("fence.json");
    std::fs::write(&config, serde_json::to_string(&c).unwrap()).unwrap();
    common::label_low(&sub);
    // The file itself back at medium: still refused, through its folders.
    let o = f.command_with(&config, &args).output().unwrap();
    assert_refused(&o, Step::ConfigWritable, &marker);
}

#[test]
fn a_launcher_under_the_fence_refuses_to_set_another() {
    let f = Fence::new();
    let (args, marker) = marking(&f);
    let other = f.config("autre.json", OTHER_SET);
    let mut nested = vec![
        LAUNCHER.to_string(),
        "--config".into(),
        other.to_str().unwrap().into(),
        "--".into(),
    ];
    nested.extend(args);
    let o = f.run(&nested);
    assert_refused(&o, Step::AlreadyFenced, &marker);
}

#[test]
fn a_missing_program_or_an_unsafe_batch_argument_is_refused() {
    let f = Fence::new();
    let (_, marker) = marking(&f);
    let o = f.run(["escouade-winfence-programme-introuvable"]);
    assert_refused(&o, Step::Program, &marker);
    // A file that is no program: CreateProcessAsUser refuses it, and it is said.
    let not_a_program = f.projet.join("pas-un-programme.exe");
    std::fs::write(&not_a_program, "du texte").unwrap();
    let o = f.run([not_a_program.to_str().unwrap()]);
    assert_refused(&o, Step::Launch, &marker);
    let batch = f.projet.join("lance.cmd");
    std::fs::write(&batch, format!("@echo lance> {}\r\n", marker.display())).unwrap();
    let o = f.run([batch.to_str().unwrap(), "%USERPROFILE%"]);
    assert_refused(&o, Step::Program, &marker);
    // A safe argument goes, through cmd.
    let o = f.run([batch.to_str().unwrap(), "a&b"]);
    assert!(o.status.success(), "{}", text(&o));
    assert!(marker.exists(), "{}", text(&o));
}

#[test]
fn wrong_arguments_are_refused() {
    let f = Fence::new();
    let (args, marker) = marking(&f);
    let o = Command::new(LAUNCHER)
        .args(["--config", "fence.json", "--"])
        .args(&args)
        .current_dir(&f.donnees)
        .output()
        .unwrap();
    assert_refused(&o, Step::Usage, &marker);
    let o = Command::new(LAUNCHER).args(&args).output().unwrap();
    assert_refused(&o, Step::Usage, &marker);
}
