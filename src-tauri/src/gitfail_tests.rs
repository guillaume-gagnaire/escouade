//! A git that fails (ESC-40), as a loaded Windows makes it fail: it exits at once with
//! `0xc0000142` and prints nothing, it cannot be started at all (`os error 1455`), it prints
//! nothing, or it prints half of what it should. No path of Escouade that runs git panics, and the
//! failure is said.
//!
//! The failing git is `examples/fake_git.rs` (what `ESCOUADE_FAKE_GIT` says), put in git's place
//! by `git::FAKE_GIT`: for the whole process, which nextest gives each test.

use crate::core::SyncOp;
use crate::core_tests::{git, harness, Harness};
use crate::git as g;
use crate::paths::test_dir;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub(crate) const FAKE: &str = "ESCOUADE_FAKE_GIT";

/// The failing git (`examples/fake_git.rs`), built beside the tests by `cargo test`.
pub(crate) fn fake_git() -> std::ffi::OsString {
    let name = if cfg!(windows) {
        "fake_git.exe"
    } else {
        "fake_git"
    };
    std::env::current_exe()
        .unwrap()
        .ancestors()
        .skip(1)
        .take(3)
        .map(|d| d.join("examples").join(name))
        .find(|p| p.is_file())
        .expect("examples/fake_git is not built beside the tests: `cargo test` builds it, `cargo test --lib` does not")
        .into_os_string()
}

/// How git fails.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Failing {
    /// It exits at once with `0xc0000142` (`STATUS_DLL_INIT_FAILED`), printing nothing.
    NotStarted,
    /// It cannot be started: the system refuses the program.
    CannotLaunch,
    /// It succeeds and prints nothing.
    Empty,
    /// It succeeds and prints half of what it should.
    Cut,
}

/// Puts back the real git when the test ends, even by a panic.
pub(crate) struct RealGitBack;

impl Drop for RealGitBack {
    fn drop(&mut self) {
        *g::FAKE_GIT.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

/// From now on, git fails as `how` says (`dir`: where to write what it needs).
pub(crate) fn make_git_fail(how: Failing, dir: &Path) -> RealGitBack {
    let me = fake_git();
    let fake = |mode: String| Some((me.clone(), vec![(FAKE.to_string(), mode)]));
    let set = match how {
        Failing::NotStarted => fake("exit:c0000142".into()),
        Failing::CannotLaunch => {
            // A file that is no program: Windows refuses it (os error 193), Unix too (not executable).
            let p = dir.join("git-that-cannot-start.exe");
            std::fs::write(&p, "not a program").unwrap();
            Some((p.into_os_string(), vec![]))
        }
        Failing::Empty => {
            let p = dir.join("empty-output");
            std::fs::write(&p, "").unwrap();
            fake(format!("out:{}", p.display()))
        }
        Failing::Cut => fake("cut".into()),
    };
    *g::FAKE_GIT.lock().unwrap() = set;
    RealGitBack
}

/// A repository with a commit, a second branch, a bare remote it tracks, a worktree and a change.
pub(crate) fn repo_with_everything(dir: &Path) -> (String, String) {
    let r = dir.join("repo");
    std::fs::create_dir_all(&r).unwrap();
    git(&r, &["init", "-q", "-b", "main"]);
    git(&r, &["config", "user.email", "t@t"]);
    git(&r, &["config", "user.name", "t"]);
    git(&r, &["config", "commit.gpgsign", "false"]);
    std::fs::write(r.join("a.txt"), "un\ndeux\n").unwrap();
    git(&r, &["add", "-A"]);
    git(&r, &["commit", "-qm", "premier"]);
    git(&r, &["branch", "feat/x"]);
    let bare = dir.join("remote.git").to_string_lossy().to_string();
    git(dir, &["init", "-q", "--bare", "-b", "main", &bare]);
    git(&r, &["remote", "add", "origin", &bare]);
    git(&r, &["push", "-qu", "origin", "main"]);
    let wt = dir.join("wt").to_string_lossy().to_string();
    git(&r, &["worktree", "add", "-q", &wt, "feat/x"]);
    std::fs::write(r.join("a.txt"), "un\ntrois\n").unwrap();
    std::fs::write(r.join("nouveau.txt"), "x\n").unwrap();
    (r.to_string_lossy().to_string(), wt)
}

/// Every read of `git.rs` the app runs in the background or for the window, on `repo` (and its
/// worktree `wt`): what each gives, as text, so that a failure that is not one can be seen.
async fn every_read(repo: &str, wt: &str) -> Vec<(&'static str, String)> {
    let mut said = vec![
        ("toplevel", format!("{:?}", g::toplevel(repo).await)),
        ("repo_root", format!("{:?}", g::repo_root(repo).await)),
        ("current_branch", g::current_branch(repo).await),
        ("head_branch", g::head_branch(wt).await),
        ("status", format!("{:?}", g::status(repo).await)),
        ("status (worktree)", format!("{:?}", g::status(wt).await)),
        ("numstat", format!("{:?}", g::numstat(repo).await)),
        ("file_changes", format!("{:?}", g::file_changes(repo).await)),
        (
            "diff",
            format!("{:?}", g::diff(repo, &["a.txt".to_string()]).await),
        ),
        (
            "read_diff",
            format!("{:?}", g::read_diff(repo, &["diff", "HEAD"]).await),
        ),
        ("log", format!("{:?}", g::log(repo, 50).await)),
        ("show", format!("{:?}", g::show(repo, "HEAD").await)),
        ("list_files", format!("{:?}", g::list_files(repo).await)),
        ("branches", format!("{:?}", g::branches(repo).await)),
        ("branch_list", format!("{:?}", g::branch_list(repo).await)),
        (
            "branch_head",
            format!("{:?}", g::branch_head(repo, "main").await),
        ),
        ("has_commit", format!("{:?}", g::has_commit(repo).await)),
        (
            "worktree_paths",
            format!("{:?}", g::worktree_paths(repo).await),
        ),
        (
            "checkout_of",
            format!("{:?}", g::checkout_of(repo, "feat/x").await),
        ),
        (
            "ahead_of",
            format!("{:?}", g::ahead_of(repo, "main", "feat/x").await),
        ),
        (
            "upstream_of",
            format!("{:?}", g::upstream_of(repo, "main").await),
        ),
        (
            "operation_in_progress",
            format!("{:?}", g::operation_in_progress(repo).await),
        ),
        (
            "detached_commits",
            format!("{:?}", g::detached_commits(wt).await),
        ),
        (
            "merged_into",
            format!("{:?}", g::merged_into(repo, "main").await),
        ),
        (
            "diff_refs",
            format!("{:?}", g::diff_refs(repo, "main", "feat/x").await),
        ),
        ("unmerged", format!("{:?}", g::unmerged(repo).await)),
        (
            "has_tracked_changes",
            format!("{:?}", g::has_tracked_changes(repo).await),
        ),
        (
            "is_pushed",
            format!("{:?}", g::is_pushed(repo, "main").await),
        ),
        ("remotes", format!("{:?}", g::remotes(repo).await)),
        (
            "default_branches",
            format!("{:?}", g::default_branches(repo).await),
        ),
        (
            "remote_url",
            format!("{:?}", g::remote_url(repo, "origin").await),
        ),
        ("last_fetch", format!("{:?}", g::last_fetch(repo))),
    ];
    // The fetch of the background and the user's.
    said.push((
        "fetch (background)",
        format!("{:?}", g::fetch(repo, true).await),
    ));
    said.push(("fetch", format!("{:?}", g::fetch(repo, false).await)));
    said
}

/// What git says, in the app's language, when Windows stopped it as it started, without the
/// command (the first that failed says it: `git remote`, `git status`…).
pub(crate) fn not_started_said() -> String {
    let said = g::start_failure_in(crate::i18n::ui(), &[], 0xc000_0142);
    said.trim_start_matches("git").to_string()
}

/// Every read of `git.rs` with git failing as `how` says: nothing panics, and what is said is the
/// failure, or what an empty or half answer gives.
async fn reads_fail(how: Failing) {
    let dir = test_dir(&format!("gitfail-reads-{how:?}"));
    let (repo, wt) = repo_with_everything(&dir);
    let back = make_git_fail(how, &dir);
    let said = every_read(&repo, &wt).await;
    drop(back);
    let of = |name: &str| said.iter().find(|(n, _)| *n == name).unwrap().1.clone();
    let (status, fetch) = (of("status"), of("fetch"));
    match how {
        Failing::NotStarted if cfg!(windows) => {
            assert!(
                status.contains(&format!("git status{}", not_started_said())),
                "{status}"
            );
            // Not « no remote »: git could not say its remotes.
            assert!(fetch.contains(&not_started_said()), "{fetch}");
        }
        Failing::NotStarted => assert!(status.starts_with("Err("), "{status}"),
        Failing::CannotLaunch => {
            let started = g::not_started(&["status"], &std::io::Error::other("x")).to_string();
            let prefix = started.split(':').next().unwrap();
            assert!(status.contains(prefix), "{status}");
            assert!(fetch.starts_with("Err(git remote"), "{fetch}");
        }
        // Read as an empty state, or a half one.
        Failing::Empty | Failing::Cut => assert!(status.starts_with("Ok("), "{status}"),
    }
}

#[tokio::test]
async fn no_read_of_git_panics_when_git_does_not_start() {
    reads_fail(Failing::NotStarted).await;
}

#[tokio::test]
async fn no_read_of_git_panics_when_git_cannot_be_launched() {
    reads_fail(Failing::CannotLaunch).await;
}

#[tokio::test]
async fn no_read_of_git_panics_when_git_prints_nothing() {
    reads_fail(Failing::Empty).await;
}

#[tokio::test]
async fn no_read_of_git_panics_when_what_git_prints_is_cut() {
    reads_fail(Failing::Cut).await;
}

/// A project whose agent works in a worktree, its repository with a remote, and its folder.
async fn project_with_agent(h: &Harness) -> (crate::model::Project, String, PathBuf) {
    let (p, r) = h.project(true).await;
    let bare = h.dir.join("remote.git").to_string_lossy().to_string();
    git(&h.dir, &["init", "-q", "--bare", "-b", "main", &bare]);
    git(&r, &["remote", "add", "origin", &bare]);
    git(&r, &["push", "-qu", "origin", "main"]);
    let id = h.core.create_agent(&p.id, None).await.unwrap().meta.id;
    std::fs::write(r.join("src").join("app.ts"), "const a = 9;\n").unwrap();
    (p, id, r)
}

/// What the window and the background run on a project, git failing as `how` says: the git pass
/// of the background, the automatic fetch, the panels' reads, the branches, the user's fetch.
/// Nothing panics, the user's fetch says why, and with git back all is read again.
async fn core_fails(how: Failing) {
    let h = harness(&format!("gitfail-core-{how:?}"));
    let (p, id, _r) = project_with_agent(&h).await;
    h.core.compute_git(&p.id).await;
    assert!(h.core.git_cache.read()[&p.id].is_repo);
    let back = make_git_fail(how, &h.dir);
    g::in_background(h.core.compute_git(&p.id)).await;
    g::in_background(h.core.fetch_all()).await;
    let files = h.core.git_files(&p.id, None).await;
    let agent_files = h.core.git_files(&p.id, Some(id.clone())).await;
    let diff = h.core.git_diff(&p.id, Some(id.clone()), vec![]).await;
    let project_diff = h.core.git_project_diff(&p.id).await;
    let log = h.core.git_log(&p.id, None, None).await;
    let branches = h.core.branches(&p.id).await;
    let merged = h.core.branches_merged(&p.id).await;
    let refs = h.core.diff_refs(&p.id, "main", "HEAD").await;
    let fetched = h.core.git_sync(&p.id, SyncOp::Fetch).await;
    drop(back);
    let said = format!(
        "{files:?}\n{agent_files:?}\n{diff:?}\n{project_diff:?}\n{log:?}\n{branches:?}\n{merged:?}\n{refs:?}\n{fetched:?}"
    );
    if matches!(how, Failing::NotStarted) && cfg!(windows) {
        let e = format!("{:#}", fetched.unwrap_err());
        assert!(e.contains(&not_started_said()), "{e}\n{said}");
    }
    h.core.compute_git(&p.id).await;
    let info = h.core.git_cache.read()[&p.id].clone();
    assert!(info.is_repo && info.has_remote, "{how:?}: {info:?}");
}

#[tokio::test]
async fn no_path_of_the_core_panics_when_git_does_not_start() {
    core_fails(Failing::NotStarted).await;
}

#[tokio::test]
async fn no_path_of_the_core_panics_when_git_cannot_be_launched() {
    core_fails(Failing::CannotLaunch).await;
}

#[tokio::test]
async fn no_path_of_the_core_panics_when_git_prints_nothing() {
    core_fails(Failing::Empty).await;
}

#[tokio::test]
async fn no_path_of_the_core_panics_when_what_git_prints_is_cut() {
    core_fails(Failing::Cut).await;
}

/// A git that did not start the first time (the fake git's `once`): a read and a command that writes
/// are both run again, and answer.
async fn did_not_start_once() {
    let dir = test_dir("gitfail-once");
    let (repo, _) = repo_with_everything(&dir);
    let marker = dir.join("not-started-once");
    let me = fake_git();
    *g::FAKE_GIT.lock().unwrap() = Some((
        me,
        vec![(FAKE.to_string(), format!("once:{}", marker.display()))],
    ));
    let _back = RealGitBack;
    // A read, and a command that writes: neither did anything the first time.
    let st = g::status(&repo).await.unwrap();
    assert!(marker.exists(), "it failed once");
    assert_eq!(st.branch, "main");
    std::fs::remove_file(&marker).unwrap();
    g::run_hooks(&repo, &["add", "-A"]).await.unwrap();
    assert!(marker.exists());
}

#[tokio::test]
async fn a_git_that_did_not_start_is_run_again_and_answers() {
    // Only Windows tells a process that did not start by its exit status (0xc0000142): elsewhere the
    // fake git's code is cut to 8 bits and reads as git's own failure, never run again.
    if cfg!(windows) {
        did_not_start_once().await;
    }
    // Out of memory to commit (0xc000012d) halfway: a read is run again, a write is not.
    let failed = |code: u32| {
        Ok(std::process::Output {
            status: exit_status(code),
            stdout: vec![],
            stderr: vec![],
        })
    };
    assert_eq!(
        g::worth_starting_again(&failed(0xc000_012d), true),
        cfg!(windows)
    );
    assert!(!g::worth_starting_again(&failed(0xc000_012d), false));
    assert_eq!(
        g::worth_starting_again(&failed(0xc000_0142), false),
        cfg!(windows)
    );
    assert!(!g::worth_starting_again(&failed(1), true));
    let missing = std::io::Error::from(std::io::ErrorKind::NotFound);
    assert!(!g::worth_starting_again(&Err(missing), true));
    let refused = std::io::Error::from_raw_os_error(1455);
    assert!(g::worth_starting_again(&Err(refused), false));
}

/// The status of a process that exited with `code`.
fn exit_status(code: u32) -> std::process::ExitStatus {
    #[cfg(windows)]
    {
        use std::os::windows::process::ExitStatusExt;
        std::process::ExitStatus::from_raw(code)
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        std::process::ExitStatus::from_raw(((code & 0xff) as i32) << 8)
    }
}

#[tokio::test]
async fn the_reads_in_the_background_run_four_git_at_most_at_once() {
    let dir = test_dir("gitfail-bound");
    let r = dir.to_string_lossy().to_string();
    let me = fake_git();
    *g::FAKE_GIT.lock().unwrap() = Some((me, vec![(FAKE.to_string(), "sleep:400".into())]));
    let _back = RealGitBack;
    // Twelve projects read at once, in the background.
    g::most_in_flight();
    let started = Instant::now();
    let reads = (0..12).map(|_| g::in_background(g::status(&r)));
    let done = futures_util::future::join_all(reads).await;
    assert!(done.iter().all(Result::is_ok));
    let most = g::most_in_flight();
    assert!(
        (1..=g::BACKGROUND_READS).contains(&most),
        "{most} git at once"
    );
    // Three rounds of four, not one of twelve.
    assert!(
        started.elapsed() >= Duration::from_millis(1100),
        "{:?}",
        started.elapsed()
    );
    // The user's own commands do not take turns.
    let reads = (0..12).map(|_| g::status(&r));
    futures_util::future::join_all(reads).await;
    assert!(g::most_in_flight() > g::BACKGROUND_READS);
}

/// A program of Windows that cannot start: it needs a DLL that does not exist
/// (`esc40-absent.dll`), and the loader stops it before its first instruction (`0xc0000135`), as it
/// stops a `git.exe` the system lacks the resources for (`0xc0000142`). Made by hand: a header,
/// one section with the import of that DLL and a `ret`.
#[cfg(windows)]
fn program_that_cannot_start(path: &Path) {
    let mut b = vec![0u8; 0x400];
    let put16 =
        |b: &mut Vec<u8>, at: usize, v: u16| b[at..at + 2].copy_from_slice(&v.to_le_bytes());
    let put32 =
        |b: &mut Vec<u8>, at: usize, v: u32| b[at..at + 4].copy_from_slice(&v.to_le_bytes());
    let put64 =
        |b: &mut Vec<u8>, at: usize, v: u64| b[at..at + 8].copy_from_slice(&v.to_le_bytes());
    b[0..2].copy_from_slice(b"MZ");
    put32(&mut b, 0x3c, 0x40);
    b[0x40..0x44].copy_from_slice(b"PE\0\0");
    let coff = 0x44;
    put16(&mut b, coff, 0x8664); // x64
    put16(&mut b, coff + 2, 1); // one section
    put16(&mut b, coff + 16, 0xF0); // size of the optional header
    put16(&mut b, coff + 18, 0x23); // no relocations, executable, large addresses
    let opt = coff + 20;
    put16(&mut b, opt, 0x20B); // PE32+
    put32(&mut b, opt + 16, 0x1000); // entry point
    put64(&mut b, opt + 24, 0x1_4000_0000); // image base
    put32(&mut b, opt + 32, 0x1000); // section alignment
    put32(&mut b, opt + 36, 0x200); // file alignment
    put16(&mut b, opt + 40, 6); // OS version
    put16(&mut b, opt + 48, 6); // subsystem version
    put32(&mut b, opt + 56, 0x2000); // size of the image
    put32(&mut b, opt + 60, 0x200); // size of the headers
    put16(&mut b, opt + 68, 3); // console
    put64(&mut b, opt + 72, 0x10_0000); // stack reserve
    put64(&mut b, opt + 80, 0x1000); // stack commit
    put64(&mut b, opt + 88, 0x10_0000); // heap reserve
    put64(&mut b, opt + 96, 0x1000); // heap commit
    put32(&mut b, opt + 108, 16); // data directories
    put32(&mut b, opt + 112 + 8, 0x1010); // imports: where
    put32(&mut b, opt + 112 + 12, 40); // imports: size
    let sec = opt + 0xF0;
    b[sec..sec + 5].copy_from_slice(b".text");
    put32(&mut b, sec + 8, 0x1000);
    put32(&mut b, sec + 12, 0x1000);
    put32(&mut b, sec + 16, 0x200);
    put32(&mut b, sec + 20, 0x200);
    put32(&mut b, sec + 36, 0xE000_0060); // code, data, read, write, execute
    let text = 0x200;
    b[text] = 0xC3; // ret
    put32(&mut b, text + 0x10, 0x1040); // names of the imports
    put32(&mut b, text + 0x10 + 12, 0x1080); // the DLL's name
    put32(&mut b, text + 0x10 + 16, 0x1050); // their addresses
    put64(&mut b, text + 0x40, 0x1060);
    put64(&mut b, text + 0x50, 0x1060);
    b[text + 0x62..text + 0x66].copy_from_slice(b"Nope");
    b[text + 0x80..text + 0x90].copy_from_slice(b"esc40-absent.dll");
    std::fs::write(path, b).unwrap();
}

/// Escouade's error mode, which its children inherit: a program that cannot start exits at once
/// with its code instead of waiting behind a box of the system (« Erreur d'application ») until
/// someone closes it. Escouade's own crashes still go to Windows Error Reporting (its dumps).
#[cfg(windows)]
#[test]
fn a_child_that_cannot_start_exits_at_once_without_a_box_of_the_system() {
    use windows_sys::Win32::System::Diagnostics::Debug::{
        GetErrorMode, SetErrorMode, SEM_NOGPFAULTERRORBOX,
    };
    let dir = test_dir("gitfail-error-mode");
    let exe = dir.join("cannot-start.exe");
    program_that_cannot_start(&exe);
    // As the app starts from the Explorer: no mode inherited.
    let before = unsafe { SetErrorMode(0) };
    crate::crashlog::quiet_child_errors();
    let mode = unsafe { GetErrorMode() };
    let started = Instant::now();
    let mut child = std::process::Command::new(&exe).spawn().unwrap();
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break Some(status);
        }
        if started.elapsed() > Duration::from_secs(10) {
            let _ = child.kill();
            break None;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    unsafe { SetErrorMode(before) };
    assert_eq!(
        mode & crate::crashlog::CHILD_ERROR_MODE,
        crate::crashlog::CHILD_ERROR_MODE
    );
    assert_eq!(mode & SEM_NOGPFAULTERRORBOX, 0, "the app's own dumps stay");
    let status = status.expect("still running after 10 s: a box of the system holds it");
    assert_eq!(status.code().map(|c| c as u32), Some(0xc000_0135));
    // And what git says of such a code.
    assert_eq!(g::start_failure(status), Some(0xc000_0135));
}
