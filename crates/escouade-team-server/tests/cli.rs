//! The command line: `--help` after a subcommand prints that subcommand's help and does nothing else;
//! an unknown or misplaced option is a usage error (exit 2), never ignored.

use std::net::TcpStream;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

/// Runs the binary in `dir` (its working folder, so the default `./data` would land there). A run that
/// does not end within 20 s is killed and fails the test: `serve` would never end.
fn run(dir: &Path, args: &[&str]) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_escouade-team-server"))
        .args(args)
        .current_dir(dir)
        .env_remove("ESCOUADE_TEAM_DATA")
        .env_remove("ESCOUADE_TEAM_LISTEN")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the binary starts");
    let start = Instant::now();
    loop {
        if child.try_wait().expect("wait").is_some() {
            return child.wait_with_output().expect("output");
        }
        if start.elapsed() > Duration::from_secs(20) {
            let _ = child.kill();
            panic!("{args:?} did not end: it ran the command");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn assert_nothing_created(dir: &tempfile::TempDir) {
    let left: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert!(left.is_empty(), "files were created: {left:?}");
}

fn help_of(command: &str, flag: &str, extra: &[&str]) {
    let dir = tempfile::tempdir().unwrap();
    // The port `serve` is given stays the test's own throughout: given back before the run, any process of the machine
    // may take it, and what answers on it then says nothing of `serve` (see `a_port_given_back_may_be_another_s`).
    let held = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let listen = held.local_addr().unwrap().to_string();
    let mut args = vec![command, flag];
    args.extend_from_slice(extra);
    if command == "serve" {
        args.extend(["--listen", &listen]);
    }
    let out = run(dir.path(), &args);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{args:?}: {}",
        text(&out.stderr)
    );
    let stdout = text(&out.stdout);
    assert!(
        stdout.contains(&format!("escouade-team-server {command}:")),
        "{args:?} prints the help of {command}: {stdout}"
    );
    assert!(
        stdout.contains("ESCOUADE_TEAM_DATA"),
        "the variables are named"
    );
    assert!(stdout.contains("--help"), "the help names --help");
    assert!(
        out.stderr.is_empty(),
        "nothing on stderr: {}",
        text(&out.stderr)
    );
    assert_nothing_created(&dir);
}

/// What `help_of` rests on: a `serve` that does listen on a port already held ends in error and says so, so that a
/// `--help` that would run it is seen by its status and its output.
#[test]
fn serve_on_a_port_held_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let held = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let listen = held.local_addr().unwrap().to_string();
    let out = run(dir.path(), &["serve", "--listen", &listen]);
    assert_ne!(out.status.code(), Some(0), "{}", text(&out.stdout));
    assert!(text(&out.stderr).contains(&listen), "{}", text(&out.stderr));
}

/// Why `help_of` holds its port: one given back is anybody's. Another listener takes it, and a connection to it is
/// answered without `serve` having run: what the test read before as « a port was opened ».
#[test]
fn a_port_given_back_may_be_another_s() {
    let port = free_port();
    let Ok(_another) = std::net::TcpListener::bind(("127.0.0.1", port)) else {
        return; // Taken already by another process: the same proof.
    };
    assert!(TcpStream::connect(("127.0.0.1", port)).is_ok());
}

/// `init` went with protocol 1 (ESC-859): asked, it says where it went, and runs nothing.
#[test]
fn init_is_gone_and_says_where() {
    for args in [
        &["init"][..],
        &["init", "--data", "base"],
        &["init", "--help"],
        &["help", "init"],
    ] {
        let dir = tempfile::tempdir().unwrap();
        let out = run(dir.path(), args);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(
            text(&out.stderr).contains("init is gone (team protocol 2)"),
            "{args:?}: {}",
            text(&out.stderr)
        );
        assert_nothing_created(&dir);
    }
}

/// The binary built without the feature `test-support` (the published one) has neither `test-team` nor `test-open`:
/// unknown commands, which create nothing. Under a build of the whole workspace the tests of the client turn the feature
/// on: this test runs with `cargo test -p escouade-team-server`, as the server's job does.
#[cfg(not(feature = "test-support"))]
#[test]
fn without_the_test_feature_its_commands_are_unknown() {
    for args in [
        &["test-team"][..],
        &["test-team", "--data", "base"],
        &["help", "test-team"],
        &["test-open", "--data", "base"],
        &["help", "test-open"],
    ] {
        let dir = tempfile::tempdir().unwrap();
        let out = run(dir.path(), args);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(
            text(&out.stderr).contains("unknown command: test-"),
            "{args:?}: {}",
            text(&out.stderr)
        );
        assert_nothing_created(&dir);
    }
}

/// The builds that publish the server leave `test-support` off (ESC-862): it is no default feature, and neither the
/// Release, nor the Dockerfile, nor the CI's build of the archive and its image turn it on.
#[test]
fn the_published_builds_leave_the_test_feature_off() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let read =
        |p: &str| std::fs::read_to_string(root.join(p)).unwrap_or_else(|e| panic!("{p}: {e}"));
    let manifest = read("Cargo.toml");
    let features = manifest
        .split("[features]")
        .nth(1)
        .and_then(|f| f.split("\n[").next())
        .expect("the manifest has its features");
    assert!(
        !features
            .lines()
            .any(|l| l.trim_start().starts_with("default") && l.contains("test-support")),
        "test-support is no default feature"
    );
    let builds = |text: &str| -> Vec<String> {
        text.lines()
            .filter(|l| l.contains("cargo build") && l.contains("escouade-team-server"))
            .map(str::to_string)
            .collect()
    };
    for file in ["../../.github/workflows/release.yml", "Dockerfile"] {
        let text = read(file);
        assert!(!text.contains("test-support"), "{file} names test-support");
        let found = builds(&text);
        assert!(!found.is_empty(), "{file} builds the server");
        for line in found {
            assert!(
                !line.contains("--all-features") && !line.contains("--features"),
                "{file}: {line}"
            );
        }
    }
    // The CI builds it twice: for the end-to-end tests, with the feature; for the archive and its image, without.
    let ci = read("../../.github/workflows/ci.yml");
    let archive = ci
        .split("- name: Build escouade-team-server")
        .nth(1)
        .and_then(|step| step.lines().find(|l| l.contains("cargo build")))
        .expect("the CI builds the archive's server");
    assert!(
        !archive.contains("--features") && !archive.contains("--all-features"),
        "the archive's build: {archive}"
    );
    // The end-to-end tests' server is built after the app: `tauri build` builds the workspace's default members, this
    // server among them, without the feature, over the one built before (its `test-team` then unknown).
    let e2e = ci
        .find("cargo build -p escouade-team-server --features test-support")
        .expect("the CI builds the end-to-end tests' server with the feature");
    let app = ci
        .find("run: npx tauri build --debug --no-bundle")
        .expect("the CI builds the app for the end-to-end tests");
    assert!(
        app < e2e,
        "the end-to-end tests' server is built after the app"
    );
}

#[test]
fn serve_help_listens_nowhere_and_creates_nothing() {
    help_of("serve", "--help", &[]);
    help_of("serve", "-h", &[]);
}

#[test]
fn recovery_token_help_creates_nothing() {
    help_of("recovery-token", "--help", &[]);
    help_of("recovery-token", "-h", &[]);
}

#[test]
fn drop_entry_help_creates_nothing() {
    help_of("drop-entry", "--help", &[]);
    help_of("drop-entry", "-h", &["--team", "nothex", "--yes"]);
}

#[test]
fn help_wins_over_the_other_options() {
    // Whatever is around it, and wherever it is: help prints and nothing runs.
    help_of("drop-entry", "--help", &["--data", "somewhere"]);
    help_of("recovery-token", "-h", &["--team", "nothex"]);
}

#[test]
fn help_command_prints_the_help_of_a_subcommand() {
    for command in [
        "serve",
        "recovery-token",
        "drop-entry",
        "audit-key",
        "apply-update",
    ] {
        let dir = tempfile::tempdir().unwrap();
        let out = run(dir.path(), &["help", command]);
        assert_eq!(out.status.code(), Some(0));
        assert!(text(&out.stdout).contains(&format!("escouade-team-server {command}:")));
        assert_nothing_created(&dir);
    }
    let dir = tempfile::tempdir().unwrap();
    let out = run(dir.path(), &["help", "nope"]);
    assert_eq!(out.status.code(), Some(2));
    assert_nothing_created(&dir);
}

#[test]
fn global_help_and_no_argument_list_the_commands() {
    for args in [&["--help"][..], &["-h"], &["help"], &[]] {
        let dir = tempfile::tempdir().unwrap();
        let out = run(dir.path(), args);
        assert_eq!(out.status.code(), Some(0), "{args:?}");
        let stdout = text(&out.stdout);
        assert!(
            stdout.contains("recovery-token")
                && stdout.contains("USAGE")
                && stdout.contains("drop-entry")
        );
        assert_nothing_created(&dir);
    }
}

#[test]
fn version_everywhere_runs_nothing() {
    for args in [
        &["--version"][..],
        &["-V"],
        &["drop-entry", "--version"],
        &["serve", "-V"],
        &["recovery-token", "--version"],
    ] {
        let dir = tempfile::tempdir().unwrap();
        let out = run(dir.path(), args);
        assert_eq!(out.status.code(), Some(0), "{args:?}");
        assert_eq!(
            text(&out.stdout),
            format!("escouade-team-server {}\n", env!("CARGO_PKG_VERSION"))
        );
        assert_nothing_created(&dir);
    }
}

#[test]
fn an_unknown_or_misplaced_option_is_a_usage_error() {
    let cases: &[&[&str]] = &[
        &["audit-key", "--bogus"],
        &["audit-key", "--bogus=1"],
        &["audit-key", "-x"],
        &["audit-key", "stray"],
        &["audit-key", "--trust-proxy"],
        &["audit-key", "--audit-file", "a.jsonl"], // a serve option, misplaced
        &["audit-key", "--audit-stdout"],
        &["audit-key", "--listen", "127.0.0.1:1"],
        &["audit-key", "--audit-cef"],
        &["serve", "--audit-stdout=1"],
        &["audit-key", "--team", "00"],
        &["serve", "--bogus"],
        &["serve", "--team", "00"], // a recovery-token option, misplaced
        &["serve", "--trust-proxy=1"],
        &["serve", "stray"],
        &["recovery-token", "--bogus", "--team", "00"],
        &["recovery-token", "--listen", "127.0.0.1:1"],
        &["drop-entry", "--listen", "127.0.0.1:1"],
        &["drop-entry", "--yes=1"],
        &["drop-entry", "--team", "00", "stray"],
        &["audit-key", "--yes"],
        &["apply-update", "--yes"],
        &["apply-update", "stray"],
        &["--data", "x", "serve"], // an option before the command
        &["--bogus"],
        &["bogus"],
        &["audit-key", "--data"], // a value is missing
        &["init"],
        &["recovery-token", "--teams-per-day", "3"],
    ];
    for args in cases {
        let dir = tempfile::tempdir().unwrap();
        let out = run(dir.path(), args);
        assert_eq!(out.status.code(), Some(2), "{args:?} is a usage error");
        assert!(
            text(&out.stderr).contains("escouade-team-server:"),
            "{args:?} says why: {}",
            text(&out.stderr)
        );
        assert!(out.stdout.is_empty(), "{args:?}: no output on stdout");
        assert_nothing_created(&dir);
    }
}

/// The bounds the host sets (MT-9): 1 to 10000, else the server says which and does not start.
#[test]
fn a_bound_out_of_its_range_stops_the_start_and_is_named() {
    for (flag, value) in [
        ("--accounts-per-hour", "0"),
        ("--requests-per-hour", "10001"),
        ("--teams-per-day", "many"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let out = run(dir.path(), &["serve", flag, value]);
        assert!(!out.status.success(), "{flag} {value}");
        let said = text(&out.stderr);
        assert!(said.contains(flag), "{said}");
        assert_nothing_created(&dir);
    }
}

/// Runs `serve` in `dir` on a free port until it answers, then stops it: the base and the audit key are made at the
/// first start (`init` is gone).
fn serve_once(dir: &Path, data: &str) {
    let port = free_port();
    let mut child = Command::new(env!("CARGO_BIN_EXE_escouade-team-server"))
        .args([
            "serve",
            "--data",
            data,
            "--listen",
            &format!("127.0.0.1:{port}"),
        ])
        .current_dir(dir)
        .env_remove("ESCOUADE_TEAM_DATA")
        .env_remove("ESCOUADE_TEAM_LISTEN")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("the binary starts");
    let start = Instant::now();
    while TcpStream::connect(("127.0.0.1", port)).is_err() {
        if let Some(status) = child.try_wait().unwrap() {
            panic!("serve ended: {status}");
        }
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "serve never listened"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    let _ = child.kill();
    let _ = child.wait();
}

#[test]
fn serve_makes_the_base_at_its_first_start() {
    let dir = tempfile::tempdir().unwrap();
    serve_once(dir.path(), "base");
    assert!(dir.path().join("base").join("team.db").exists());
    assert!(dir.path().join("base").join("audit-key").exists());
}

/// A base of protocol 1 (its devices still in one team) is refused at the start, with what to do: protocol 2 does
/// not migrate it (ESC-859).
#[test]
fn a_base_of_protocol_1_is_refused_at_the_start() {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().join("base");
    std::fs::create_dir(&base).unwrap();
    let db = rusqlite::Connection::open(base.join("team.db")).unwrap();
    db.execute_batch(
        "CREATE TABLE teams (id BLOB PRIMARY KEY, created_at INTEGER NOT NULL);
         CREATE TABLE devices (id BLOB PRIMARY KEY, team_id BLOB NOT NULL, public_key BLOB NOT NULL);",
    )
    .unwrap();
    drop(db);
    let port = free_port();
    let out = run(
        dir.path(),
        &[
            "serve",
            "--data",
            "base",
            "--listen",
            &format!("127.0.0.1:{port}"),
        ],
    );
    assert_ne!(out.status.code(), Some(0));
    let said = text(&out.stderr);
    assert!(
        said.contains(escouade_team_server::db::OLD_BASE),
        "the message says what to do: {said}"
    );
    assert!(said.contains("exporte tes équipes"), "{said}");
}

// === drop-entry (SR2-02): an entry that blocks a team goes, after a confirmation, with its line of audit ===

mod common;

use common::{Backend, TestServer};

/// Runs the binary with `input` on its stdin (the answer to the confirmation).
fn run_with(dir: &Path, args: &[&str], input: &str) -> Output {
    use std::io::Write;
    let mut child = Command::new(env!("CARGO_BIN_EXE_escouade-team-server"))
        .args(args)
        .current_dir(dir)
        .env_remove("ESCOUADE_TEAM_DATA")
        .env_remove("ESCOUADE_TEAM_ID")
        .env_remove("ESCOUADE_TEAM_OPERATOR")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the binary starts");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let start = Instant::now();
    loop {
        if child.try_wait().expect("wait").is_some() {
            return child.wait_with_output().expect("output");
        }
        if start.elapsed() > Duration::from_secs(20) {
            let _ = child.kill();
            panic!("{args:?} did not end");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// A team on a SQLite base in its folder: the administrator's commit (1), a message (2), and a member's commit of
/// bytes no device reads that takes the next epoch (3).
async fn a_blocked_team() -> (TestServer, common::Device, String) {
    let s = TestServer::start(&Backend::Sqlite).await;
    let admin = s.new_team().await;
    let bob = s.add_device(&admin).await;
    admin.commit(0, b"admin: epoch 0 -> 1").await.ok();
    admin.message(b"a message").await;
    bob.commit_own(1, b"garbage").await.ok();
    let team = hex::encode(&admin.team);
    (s, admin, team)
}

fn data(s: &TestServer) -> String {
    s.dir.path().to_string_lossy().into_owned()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn drop_entry_refuses_without_the_team_the_stream_or_the_entry() {
    let (s, admin, team) = a_blocked_team().await;
    let d = data(&s);
    let cases: &[(&[&str], &str)] = &[
        (&["--stream", "team", "--seq", "3"], "--team"),
        (
            &["--team", "zz", "--stream", "team", "--seq", "3"],
            "--team",
        ),
        (&["--team", &team, "--seq", "3"], "needs the stream"),
        (
            &[
                "--team",
                &team,
                "--stream",
                "team",
                "--project",
                &team,
                "--seq",
                "3",
            ],
            "give one of them",
        ),
        (
            &["--team", &team, "--stream", "nope", "--seq", "3"],
            "escouade/project",
        ),
        (&["--team", &team, "--stream", "team"], "--seq"),
        (
            &["--team", &team, "--stream", "team", "--seq", "0"],
            "--seq",
        ),
        (
            &["--team", &team, "--stream", "team", "--seq", "9"],
            "no entry 9",
        ),
        (
            &["--team", &"0".repeat(32), "--stream", "team", "--seq", "3"],
            "no team",
        ),
        // A commit another follows: remove the later ones first.
        (
            &["--team", &team, "--stream", "team", "--seq", "1", "--yes"],
            "later commit",
        ),
    ];
    for (extra, why) in cases {
        let mut args = vec!["drop-entry", "--data", &d];
        args.extend_from_slice(extra);
        let out = run_with(s.dir.path(), &args, "");
        assert_eq!(
            out.status.code(),
            Some(1),
            "{args:?}: {}",
            text(&out.stderr)
        );
        assert!(
            text(&out.stderr).contains(why),
            "{args:?} says {why}: {}",
            text(&out.stderr)
        );
    }
    // Not confirmed (nothing typed, or something else than yes): nothing goes.
    for answer in ["", "no\n", "y\n"] {
        let out = run_with(
            s.dir.path(),
            &[
                "drop-entry",
                "--data",
                &d,
                "--team",
                &team,
                "--stream",
                "team",
                "--seq",
                "3",
            ],
            answer,
        );
        assert_eq!(out.status.code(), Some(1));
        assert!(
            text(&out.stdout).contains("a commit, for epoch 1"),
            "the entry is shown first"
        );
        assert!(text(&out.stderr).contains("not confirmed"));
    }
    assert_eq!(admin.read_team(0).await.entries.len(), 3, "nothing went");
    let team_id: [u8; 16] = admin.team.clone().try_into().unwrap();
    assert!(s
        .server
        .app()
        .store
        .dropped(team_id)
        .await
        .unwrap()
        .is_empty());
    s.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn drop_entry_removes_the_blocking_commit_and_keeps_its_line_of_audit() {
    let (s, admin, team) = a_blocked_team().await;
    let d = data(&s);
    let served = admin.read_team(2).await.entries.remove(0);
    let digest = hex::encode(escouade_team_server::db::entry_digest(&served));
    let out = run_with(
        s.dir.path(),
        &[
            "drop-entry",
            "--data",
            &d,
            "--team",
            &team,
            "--stream",
            "team",
            "--seq",
            "3",
            "--by",
            "alice (ops)",
        ],
        "yes\n",
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let stdout = text(&out.stdout);
    assert!(stdout.contains(&digest), "the digest is shown: {stdout}");
    assert!(stdout.contains("Removed"));
    let log = stdout
        .lines()
        .find(|l| l.contains("an entry removed by the operator"))
        .unwrap_or_default();
    assert!(
        !log.contains(&team) && !log.contains(&digest),
        "no id in the log: {log}"
    );
    assert!(
        !stdout.contains("garbage") && !text(&out.stderr).contains("garbage"),
        "never its bytes"
    );
    assert!(
        stdout.contains("an entry removed by the operator") && stdout.contains("\"drop-entry\""),
        "the audit's line in the log: {stdout}"
    );
    // The hole shows, and the epoch is free again for the administrator's commit.
    let seqs: Vec<u64> = admin
        .read_team(0)
        .await
        .entries
        .iter()
        .map(|e| e.seq)
        .collect();
    assert_eq!(seqs, [1, 2]);
    assert_eq!(admin.commit(1, b"admin: epoch 1 -> 2").await.ok().seq, 4);
    let team_id: [u8; 16] = admin.team.clone().try_into().unwrap();
    let audit = s.server.app().store.dropped(team_id).await.unwrap();
    assert_eq!(audit.len(), 1);
    assert_eq!(audit[0].operator, "alice (ops)");
    assert_eq!((audit[0].project, audit[0].seq), (None, 3));
    assert_eq!(hex::encode(audit[0].digest), digest);
    assert!(audit[0].at > 0);
    // `--yes` does without the question, a team's own stream is named, a project by its id.
    let catalog = "escouade/project";
    admin
        .append_project(&catalog.as_bytes().try_into().unwrap(), b"an entry")
        .await
        .ok();
    let out = run_with(
        s.dir.path(),
        &[
            "drop-entry",
            "--data",
            &d,
            "--team",
            &team,
            "--stream",
            catalog,
            "--seq",
            "1",
            "--yes",
        ],
        "",
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let project = [5u8; 16];
    admin.append_project(&project, b"an entry").await.ok();
    let out = run_with(
        s.dir.path(),
        &[
            "drop-entry",
            "--data",
            &d,
            "--team",
            &team,
            "--project",
            &hex::encode(project),
            "--seq",
            "1",
            "--yes",
        ],
        "",
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let audit = s.server.app().store.dropped(team_id).await.unwrap();
    assert_eq!(
        audit.iter().map(|a| a.project).collect::<Vec<_>>(),
        [None, Some(*b"escouade/project"), Some(project)]
    );
    assert!(
        audit.iter().all(|a| !a.operator.is_empty()),
        "the account's name by default"
    );
    // The operator reads the audit again; the log of the removal never held the team's id.
    let out = run_with(
        s.dir.path(),
        &["drop-entry", "--data", &d, "--team", &team, "--list"],
        "",
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let list = text(&out.stdout);
    assert_eq!(list.lines().count(), 3, "{list}");
    assert!(
        list.contains("by alice (ops): team stream, entry 3 (commit, epoch 1"),
        "{list}"
    );
    assert!(list.contains(&digest));
    assert!(
        list.contains("escouade/project stream, entry 1 (message"),
        "{list}"
    );
    s.finish().await;
}

// === The server's audit key (AU-2) ===

#[test]
fn audit_key_help_creates_nothing() {
    help_of("audit-key", "--help", &[]);
    help_of("audit-key", "-h", &["--data", "somewhere"]);
}

/// `serve` draws the audit key at its first start, and `audit-key` prints its public half and the keys' file of
/// `escouade-audit verify` (or draws it, on a base that has none yet); the seed stays in the data folder, never printed.
#[test]
fn serve_draws_the_audit_key_and_audit_key_prints_it() {
    let dir = tempfile::tempdir().unwrap();
    let key_of = |s: &str| {
        s.split_whitespace()
            .find(|w| w.starts_with("ed25519:"))
            .expect("a public key")
            .to_owned()
    };
    // audit-key on a folder without a key draws one, and says so.
    let out = run(dir.path(), &["audit-key", "--data", "first"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(text(&out.stderr).contains("drawn now"));
    // serve draws it at its first start; audit-key then prints it, the same at each call.
    serve_once(dir.path(), "base");
    let seed = std::fs::read_to_string(dir.path().join("base").join("audit-key")).unwrap();
    let seed = seed.trim();
    assert_eq!(seed.len(), 64);
    let out = run(dir.path(), &["audit-key", "--data", "base"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(!text(&out.stderr).contains("drawn now"), "kept");
    let shown = text(&out.stdout);
    let public = key_of(&shown);
    assert!(shown.contains("emitter:    server-"), "{shown}");
    let keys = shown.lines().last().unwrap();
    assert!(escouade_audit::verify::Keys::parse(keys).is_ok(), "{keys}");
    // Served again, it keeps it.
    serve_once(dir.path(), "base");
    let again = text(&run(dir.path(), &["audit-key", "--data", "base"]).stdout);
    assert_eq!(key_of(&again), public);
    for printed in [&shown, &again] {
        assert!(!printed.contains(seed), "the seed is never printed");
    }
}

/// `apply-update` without an update staged does nothing, and lets the service start (systemd's `ExecStartPre`).
#[test]
fn apply_update_without_an_update_lets_the_service_start() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    std::fs::create_dir(&data).unwrap();
    let out = run(dir.path(), &["apply-update", "--data", "data"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(std::fs::read_dir(&data).unwrap().count(), 0);
    // One that is refused is said, removed, and the service starts all the same with the program it has.
    let staged = data.join("update");
    std::fs::create_dir(&staged).unwrap();
    let name = "escouade-team-server-99.0.0-linux-x64.tar.gz";
    std::fs::write(staged.join(name), b"not signed").unwrap();
    std::fs::write(staged.join(format!("{name}.sig")), b"bm90IGEgc2lnbmF0dXJl").unwrap();
    let out = run(dir.path(), &["apply-update", "--data", "data"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(!text(&out.stderr).is_empty());
    assert!(!staged.exists());
}
