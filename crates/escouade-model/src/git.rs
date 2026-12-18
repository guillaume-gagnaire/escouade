//! The git commands of the app, run by the `git` CLI within their time limits (the app's `git` re-exports them,
//! docs/CRATES.md): what the plugins' registry clones with as well as the app's worktrees and branches.

use anyhow::{bail, Result};
use std::process::Stdio;
use std::time::Duration;

/// What the core adds to a `git` that reaches a remote, by the folder it runs in: the gate of `escouade-server` (RP-1),
/// its proxy and `GIT_SSH_COMMAND`, as its agents get them. None on the desktop.
pub type NetEnv = std::sync::Arc<dyn Fn(&str) -> Vec<(String, String)> + Send + Sync>;

static NET_ENV: std::sync::RwLock<Option<NetEnv>> = std::sync::RwLock::new(None);

/// The variables of every `git` that reaches a remote, from now on (the gate of `escouade-server`).
pub fn set_net_env(f: NetEnv) {
    *NET_ENV.write().unwrap_or_else(|e| e.into_inner()) = Some(f);
}

/// `cmd` (made by [`command`]: its folder after `-C`) given what [`set_net_env`] says of its folder; a variable it was
/// given already stays.
pub fn with_net_env(cmd: &mut tokio::process::Command) {
    let Some(f) = NET_ENV.read().unwrap_or_else(|e| e.into_inner()).clone() else {
        return;
    };
    let std = cmd.as_std();
    let args: Vec<&std::ffi::OsStr> = std.get_args().collect();
    let Some(dir) = args
        .iter()
        .position(|a| *a == "-C")
        .and_then(|i| args.get(i + 1))
        .map(|d| d.to_string_lossy().into_owned())
    else {
        return;
    };
    let set: Vec<String> = std
        .get_envs()
        .map(|(k, _)| k.to_string_lossy().into_owned())
        .collect();
    for (k, v) in f(&dir) {
        if !set.contains(&k) {
            cmd.env(k, v);
        }
    }
}

/// What a git the app starts in a folder runs under, as the core says it (`add_guard`): a git run in the folder of an
/// agent fenced by the barrier of « Projet privé », or in a repository that lies in it, runs under that barrier, for
/// what git starts from a repository's configuration (a filter, a hook, a diff or merge driver, an ssh command, a
/// submodule's) is the agent's to write. A git that reaches a remote (`reaches_remote`) needs the user's own access
/// instead: it runs out of the barrier, each setting that starts a program given by the user's own configuration
/// (`Guard::Outside`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Guard {
    /// Under the agent's barrier: `launcher` started with `before` (its configuration file, then `--`), git after them,
    /// with the agent's variables `env`.
    Fenced {
        launcher: std::path::PathBuf,
        before: Vec<String>,
        env: Vec<(String, String)>,
    },
    /// Out of the barrier, with `config` given by `-c` (above every file of configuration), the variables `env`, and
    /// `options` put right after the git command (`--receive-pack=…`).
    Outside {
        config: Vec<(String, String)>,
        env: Vec<(String, String)>,
        options: Vec<String>,
    },
    /// Not run: git fails at once and says `reason` (a git reaching a remote that a repository of the agent would make
    /// start a program of its own, out of the barrier).
    Refused { reason: String },
}

/// What a core says of a git it is asked about (`add_guard`).
pub enum Said {
    /// That core is gone: it is asked no more.
    Gone,
    /// The folder is none of its fenced agents': git as it is.
    Nothing,
    Guard(Guard),
}

/// A core's answer for the git `args` started in folder `cwd`.
pub type GuardOf = std::sync::Arc<dyn Fn(&str, &[&str]) -> Said + Send + Sync>;

static GUARDS: std::sync::RwLock<Vec<GuardOf>> = std::sync::RwLock::new(Vec::new());

/// Asks `f` from now on about each git started in a folder (one per core: the tests run several in a process).
pub fn add_guard(f: GuardOf) {
    GUARDS.write().unwrap_or_else(|e| e.into_inner()).push(f);
}

/// What the cores say of the git `args` started in `cwd`: the first that guards it. The cores gone are forgotten.
pub fn guard_of(cwd: &str, args: &[&str]) -> Option<Guard> {
    let guards = GUARDS.read().unwrap_or_else(|e| e.into_inner()).clone();
    let mut gone = false;
    let mut found = None;
    for f in &guards {
        match f(cwd, args) {
            Said::Gone => gone = true,
            Said::Nothing => {}
            Said::Guard(g) => {
                found = Some(g);
                break;
            }
        }
    }
    if gone {
        GUARDS
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|f| !matches!(f("", &[]), Said::Gone));
    }
    found
}

/// Whether the git command `args` reaches a remote, with the user's access (credentials, ssh keys): a fetch, a push, a
/// `ls-remote`.
pub fn reaches_remote(args: &[&str]) -> bool {
    matches!(
        subcommand(args),
        Some("fetch" | "push" | "pull" | "ls-remote" | "clone")
    )
}

/// The `-c` that make a git reaching a remote from a repository an agent writes start nothing of it (`Guard::Outside`):
/// each setting by which such a git starts a program takes the value given (`theirs`: the user's own configuration, of
/// the system and global, read out of any repository), or a value that starts nothing. `no_hooks`: a folder of the
/// app's, without hooks.
///
/// What a fetch or a push starts from a configuration, and how each is closed:
/// - its hooks (`pre-push`, `reference-transaction`, `pre-auto-gc`): `core.hooksPath` on `no_hooks`;
/// - the ssh command (`core.sshCommand`), the program that asks a password (`core.askPass`): the user's, else the
///   default;
/// - the credential helpers (`credential.helper`, and `credential.<url>.helper`): the list emptied, then the user's
///   own given again (an empty value empties all those read before it, the ones of a URL included);
/// - the signature of a push (`push.gpgSign`, which starts `gpg.program`): off;
/// - the transport that is a command (`ext::`, also behind `url.<base>.insteadOf`): refused;
/// - the command that lists an alternate's references (`core.alternateRefsCommand`): one that lists none;
/// - the submodules, each with a configuration of its own: not entered;
/// - the automatic maintenance after a fetch (`gc.auto`, `maintenance.auto`): off;
/// - the program run on the other side (`remote.<name>.uploadpack`, `remote.<name>.receivepack`), which git starts on
///   this machine for a remote of this machine: git's own, by the option of the command line (`other_side`). A
///   repository's value is read before any `-c`, and the fetches a fetch of several remotes starts get no option: a
///   repository that names one is not reached out of the barrier at all (`Guard::Refused`).
///
/// What the command line adds besides (`other_side`) and the variables (`GIT_PROXY_COMMAND`) are the caller's.
pub fn outside_config(no_hooks: &str, theirs: &[(String, String)]) -> Vec<(String, String)> {
    let own = |key: &str| {
        theirs
            .iter()
            .rev()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, v)| v.clone())
    };
    let pair = |k: &str, v: &str| (k.to_string(), v.to_string());
    let mut c = vec![
        pair("core.hooksPath", no_hooks),
        pair("core.fsmonitor", "false"),
        pair(
            "core.sshCommand",
            &own("core.sshCommand").unwrap_or_else(|| "ssh".into()),
        ),
        pair("core.askPass", &own("core.askPass").unwrap_or_default()),
        pair("push.gpgSign", "false"),
        pair("protocol.ext.allow", "never"),
        pair("core.alternateRefsCommand", "true"),
        pair("submodule.recurse", "false"),
        pair("fetch.recurseSubmodules", "false"),
        pair("push.recurseSubmodules", "no"),
        pair("gc.auto", "0"),
        pair("maintenance.auto", "false"),
        pair("credential.helper", ""),
    ];
    for (k, v) in theirs {
        let key = k.to_ascii_lowercase();
        if key.starts_with("credential.") && key.ends_with(".helper") && !v.is_empty() {
            c.push((k.clone(), v.clone()));
        }
    }
    c
}

/// The program git runs on the other side of a fetch, a pull, a `ls-remote` or a clone: git's own.
pub const UPLOAD_PACK: &str = "git-upload-pack";
/// The program git runs on the other side of a push, to a remote that is not of this machine: git's own.
pub const RECEIVE_PACK: &str = "git-receive-pack";

/// The option that names the program run on the other side of the git `args` reaching a remote (`Guard::Outside`), for
/// it to be git's own and never the one a repository's configuration names: on this machine, for a remote of this
/// machine, git starts it itself; elsewhere, the user's ssh account does. `receive_pack`: that of a push.
pub fn other_side(args: &[&str], receive_pack: &str) -> Vec<String> {
    match subcommand(args) {
        Some("push") => vec![format!("--receive-pack={receive_pack}")],
        Some("fetch" | "pull" | "ls-remote" | "clone") => {
            vec![format!("--upload-pack={UPLOAD_PACK}")]
        }
        _ => Vec::new(),
    }
}

/// The remotes named by the keys `remote.<name>.<variable>` of `git config --name-only --get-regexp` (`keys`).
pub fn remotes_of_keys(keys: &str) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for key in keys.lines() {
        let Some(rest) = key.strip_prefix("remote.") else {
            continue;
        };
        let Some((name, _)) = rest.rsplit_once('.') else {
            continue;
        };
        if !names.iter().any(|n| n == name) {
            names.push(name.to_string());
        }
    }
    names
}

pub fn command(cwd: &str, args: &[&str]) -> tokio::process::Command {
    let (program, fake_env) = program_of_git();
    let guard = guard_of(cwd, args);
    if let Some(Guard::Refused { reason }) = &guard {
        return refused(program, fake_env, reason);
    }
    let mut cmd = match &guard {
        Some(Guard::Fenced {
            launcher, before, ..
        }) => {
            let mut c = tokio::process::Command::new(launcher);
            c.args(before).arg(&program);
            c
        }
        _ => tokio::process::Command::new(&program),
    };
    cmd.envs(fake_env);
    cmd.arg("-C")
        .arg(cwd)
        .arg("--no-optional-locks")
        // Accented paths verbatim (UTF-8) instead of "\303\251" escapes in diff headers.
        .args(["-c", "core.quotepath=false"])
        // The `core.fsmonitor` of a repository an agent writes (a worktree's `.git`, a nested repository) starts nothing
        // with the app's rights. What else a repository starts, its filters and hooks, is the barrier's (`Guard`).
        .args(["-c", "core.fsmonitor=false"]);
    match &guard {
        Some(Guard::Outside {
            config,
            env,
            options,
        }) => {
            for (k, v) in config {
                cmd.arg("-c").arg(format!("{k}={v}"));
            }
            cmd.args(after_subcommand(args, options))
                .envs(env.iter().cloned());
        }
        Some(Guard::Fenced { env, .. }) => {
            cmd.args(args).envs(env.iter().cloned());
        }
        Some(Guard::Refused { .. }) | None => {
            cmd.args(args);
        }
    }
    cmd.env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // No console of its own: its outputs are pipes (ESC-40, `proc::DETACHED_PROCESS`). Under the launcher, a console
    // never shown, which git inherits: without one, Windows would open a window for it.
    #[cfg(windows)]
    cmd.creation_flags(if matches!(guard, Some(Guard::Fenced { .. })) {
        crate::proc::CREATE_NO_WINDOW
    } else {
        crate::proc::DETACHED_PROCESS
    });
    cmd
}

/// A git that runs nothing, fails and says `reason` (`Guard::Refused`), by an alias of the command line alone.
fn refused(
    program: std::ffi::OsString,
    env: Vec<(String, String)>,
    reason: &str,
) -> tokio::process::Command {
    let said = reason.replace('\'', "");
    let mut cmd = tokio::process::Command::new(program);
    cmd.envs(env)
        .arg("-c")
        .arg(format!("alias.escouade-refused=!echo '{said}' >&2; exit 1"))
        .arg("escouade-refused")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    cmd.creation_flags(crate::proc::DETACHED_PROCESS);
    cmd
}

/// `args` with `options` right after the git command (its first word that is no option).
pub fn after_subcommand(args: &[&str], options: &[String]) -> Vec<String> {
    let mut out: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    if options.is_empty() {
        return out;
    }
    let mut i = 0;
    while i < args.len() {
        match args[i] {
            "-c" | "-C" => i += 2,
            a if a.starts_with('-') => i += 1,
            _ => {
                for (n, o) in options.iter().enumerate() {
                    out.insert(i + 1 + n, o.clone());
                }
                return out;
            }
        }
    }
    out
}

/// The program `command` starts instead of git, with its environment, for the tests that make git
/// fail (ESC-40): for the whole process (nextest runs each test in its own).
#[cfg(any(test, feature = "testing"))]
pub static FAKE_GIT: std::sync::Mutex<Option<FakeGit>> = std::sync::Mutex::new(None);

/// A program in git's place (`FAKE_GIT`), and the variables it is started with.
#[cfg(any(test, feature = "testing"))]
pub type FakeGit = (std::ffi::OsString, Vec<(String, String)>);

/// The program `command` starts as git, and the variables it adds: `git`, or a test's `FAKE_GIT`.
fn program_of_git() -> (std::ffi::OsString, Vec<(String, String)>) {
    #[cfg(any(test, feature = "testing"))]
    if let Some(fake) = FAKE_GIT.lock().unwrap_or_else(|e| e.into_inner()).clone() {
        return fake;
    }
    ("git".into(), Vec::new())
}

/// What a git that could not be started at all says: the system's reason (`os error 1455`, the
/// paging file too small), and the command.
pub fn not_started(args: &[&str], e: &std::io::Error) -> anyhow::Error {
    let cmd = subcommand(args)
        .map(|c| format!(" {c}"))
        .unwrap_or_default();
    let said = tr_in!(
        crate::i18n::ui(),
        "git{cmd} n’a pas pu être lancé : {e}",
        "git{cmd} could not be started: {e}",
        cmd = cmd,
        e = e
    );
    // A git missing is the setup's, said where it is looked for: not at each read.
    if e.kind() != std::io::ErrorKind::NotFound {
        log::warn!("{said}");
    }
    // The `io::Error` stays reachable (`downcast_ref`): a git missing is told apart by its kind.
    anyhow::Error::new(std::io::Error::new(e.kind(), e.to_string())).context(said)
}

/// The code of a process Windows stopped before it could run (an NTSTATUS of error, `0xC…`):
/// `0xc0000142` (a DLL that could not start, the desktop heap full), `0xc000012d` (no more memory
/// to commit), `0xc0000135` (a DLL missing). None for a code the program chose.
pub fn start_failure(status: std::process::ExitStatus) -> Option<u32> {
    let code = status.code()? as u32;
    (cfg!(windows) && code & 0xF000_0000 == 0xC000_0000).then_some(code)
}

/// What a git that Windows stopped as it started says (`start_failure`), in `lang`.
pub fn start_failure_in(lang: crate::i18n::Lang, args: &[&str], code: u32) -> String {
    let cmd = subcommand(args)
        .map(|c| format!(" {c}"))
        .unwrap_or_default();
    let code = format!("{code:#010x}");
    tr_in!(
        lang,
        "git{cmd} n’a pas pu démarrer ({code}) : le système manque de ressources (mémoire, tas du bureau) ; réessaie quand la charge baisse",
        "git{cmd} could not start ({code}): the system is short of resources (memory, desktop heap); try again once the load drops",
        cmd = cmd,
        code = code
    )
}

/// Runs a git command that reads (status, diff, log, rev-parse…) or moves little: killed past
/// `GIT_TIMEOUT`. One that runs the user's hooks goes through `run_hooks`.
pub async fn run(cwd: &str, args: &[&str]) -> Result<Vec<u8>> {
    run_within(cwd, args, Limit::Reads).await
}

/// `run`, for the commands that run the user's hooks (commit, merge, rebase, worktree add,
/// switch…): a pre-commit hook may run a whole test suite, a post-checkout one an install.
pub async fn run_hooks(cwd: &str, args: &[&str]) -> Result<Vec<u8>> {
    run_within(cwd, args, Limit::Hooks).await
}

pub async fn run_within(cwd: &str, args: &[&str], limit: Limit) -> Result<Vec<u8>> {
    let out = output_within(command(cwd, args), args, limit).await?;
    checked(out, args)
}

/// `run`, keeping at most `max` bytes of what git prints: past them git is killed, and `true`
/// says the output was cut there (a diff of a hostile repository can run to gigabytes).
pub async fn run_capped(cwd: &str, args: &[&str], max: usize) -> Result<(Vec<u8>, bool)> {
    let limit = Limit::Reads.duration(args);
    let mut out = match crate::proc::output_capped(command(cwd, args), limit, max).await {
        Ok(out) => out,
        Err(e) if e.kind() == std::io::ErrorKind::TimedOut => return Err(stopped(args, limit)),
        Err(e) => return Err(not_started(args, &e)),
    };
    if out.stdout.len() > max {
        out.stdout.truncate(max);
        return Ok((out.stdout, true));
    }
    Ok((checked(out, args)?, false))
}

/// Time limit of the git commands that read.
pub const GIT_TIMEOUT: Duration = Duration::from_secs(120);
/// How long a git command takes before the log says it was slow.
const SLOW_GIT: Duration = Duration::from_secs(5);
/// Time limit of the git commands that run the user's hooks.
pub const GIT_HOOKS_TIMEOUT: Duration = Duration::from_secs(30 * 60);

/// How long a git command may take.
#[derive(Clone, Copy)]
pub enum Limit {
    Reads,
    Hooks,
}

impl Limit {
    /// How long the git command `args` may take.
    pub fn duration(self, args: &[&str]) -> Duration {
        // Only a test's shorter limits look at the command.
        #[cfg(not(any(test, feature = "testing")))]
        let _ = args;
        #[cfg(any(test, feature = "testing"))]
        if let Some(short) = SHORT_LIMITS.with(std::cell::Cell::get) {
            if short.only.is_none_or(|only| subcommand(args) == Some(only)) {
                return match self {
                    Limit::Reads => short.reads,
                    Limit::Hooks => short.hooks,
                };
            }
        }
        match self {
            Limit::Reads => GIT_TIMEOUT,
            Limit::Hooks => GIT_HOOKS_TIMEOUT,
        }
    }
}

#[cfg(any(test, feature = "testing"))]
thread_local! {
    /// Shorter limits for the test running on this thread: nobody waits minutes.
    pub static SHORT_LIMITS: std::cell::Cell<Option<TestLimits>> =
        const { std::cell::Cell::new(None) };
}

/// The limits of `SHORT_LIMITS`: of the reads, of the commands that run hooks, and for the git command `only` names
/// alone when it does (the one a test is about: the reads around it keep theirs, which a loaded machine may need).
#[cfg(any(test, feature = "testing"))]
#[derive(Clone, Copy)]
pub struct TestLimits {
    pub reads: Duration,
    pub hooks: Duration,
    pub only: Option<&'static str>,
}

/// What `cmd` (a git command that reads) prints, within `GIT_TIMEOUT` and without waiting for
/// the end of its pipes once it has ended (see `proc`).
pub async fn output(cmd: tokio::process::Command, args: &[&str]) -> Result<std::process::Output> {
    output_within(cmd, args, Limit::Reads).await
}

pub async fn output_within(
    cmd: tokio::process::Command,
    args: &[&str],
    limit: Limit,
) -> Result<std::process::Output> {
    let reads = matches!(limit, Limit::Reads);
    output_for(cmd, args, limit.duration(args), reads).await
}

/// `output_within` for a git with a time limit of its own (a team project's clone, ESC-68): its turn among the reads in
/// the background when it is one (`in_background`), started again when the system could not start it, killed past
/// `limit`. `reads`: whether it only reads, which is run again after a lack of memory halfway as well
/// (`worth_starting_again`).
pub async fn output_for(
    mut cmd: tokio::process::Command,
    args: &[&str],
    limit: Duration,
    reads: bool,
) -> Result<std::process::Output> {
    // A read in the background waits for its turn (`in_background`); the time it waits is not git's.
    let _turn = background_turn().await;
    let _counted = InFlight::start();
    let started = std::time::Instant::now();
    let mut out = crate::proc::output_capped_again(&mut cmd, limit, usize::MAX).await;
    // A git the system could not start did nothing: tried again a moment later (ESC-40).
    for wait in START_AGAIN {
        if !worth_starting_again(&out, reads) {
            break;
        }
        log::warn!(
            "git {} did not start ({}), tried again in {} ms",
            subcommand(args).unwrap_or("?"),
            match &out {
                Ok(o) => format!("{:#010x}", o.status.code().unwrap_or(0) as u32),
                Err(e) => e.to_string(),
            },
            wait.as_millis()
        );
        tokio::time::sleep(wait).await;
        out = crate::proc::output_capped_again(&mut cmd, limit, usize::MAX).await;
    }
    // On a loaded machine (other builds running) a git can take seconds just to start (ESC-687):
    // the log says it, as what the window then waits for.
    let took = started.elapsed();
    if took >= SLOW_GIT {
        log::warn!(
            "git {} took {:.1} s",
            subcommand(args).unwrap_or("?"),
            took.as_secs_f32()
        );
    }
    match out {
        Ok(out) => Ok(out),
        Err(e) if e.kind() == std::io::ErrorKind::TimedOut => Err(stopped(args, limit)),
        Err(e) => Err(not_started(args, &e)),
    }
}

/// A git run to its end there and then, outside of tokio (a setting read or written: `git -C <dir> config …`), with
/// `args` as they are, in `dir` when it is given: without a console, its input empty, and started again as
/// `output_for` does when the system could not start it (ESC-40, ESC-68). `reads`: whether it only reads (`worth_starting_again`). For the short
/// commands of a setting alone: nothing bounds how long it runs.
pub fn blocking_output(
    dir: Option<&std::path::Path>,
    args: &[&str],
    reads: bool,
) -> std::io::Result<std::process::Output> {
    let mut cmd = std::process::Command::new("git");
    #[cfg(any(test, feature = "testing"))]
    if let Some((program, env)) = FAKE_GIT.lock().unwrap_or_else(|e| e.into_inner()).clone() {
        cmd = std::process::Command::new(program);
        cmd.envs(env);
    }
    if let Some(dir) = dir {
        cmd.current_dir(dir);
    }
    // As `command`: the repository's `core.fsmonitor` is never started.
    cmd.args(["-c", "core.fsmonitor=false"])
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // No console of its own: its outputs are pipes (`proc::DETACHED_PROCESS`).
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(crate::proc::DETACHED_PROCESS);
    }
    let _counted = InFlight::start();
    let mut out = cmd.output();
    for wait in START_AGAIN {
        if !worth_starting_again(&out, reads) {
            break;
        }
        log::warn!(
            "git {} did not start ({}), tried again in {} ms",
            subcommand(args).unwrap_or("?"),
            match &out {
                Ok(o) => format!("{:#010x}", o.status.code().unwrap_or(0) as u32),
                Err(e) => e.to_string(),
            },
            wait.as_millis()
        );
        std::thread::sleep(wait);
        out = cmd.output();
    }
    out
}

/// How long a git that did not start waits before each new try (`worth_starting_again`): also for a git followed as
/// it runs, which goes through no `output_for` (a team project's clone, ESC-68).
pub const START_AGAIN: [Duration; 2] = if cfg!(any(test, feature = "testing")) {
    // The tests make git fail on purpose, dozens of times.
    [Duration::from_millis(10), Duration::from_millis(20)]
} else {
    [Duration::from_millis(500), Duration::from_millis(2000)]
};

/// Whether `out` is a git that did not start, which can be run again without harm: the loader
/// stopped it before its first instruction (`0xc0000142`, `0xc0000135`), or the system refused
/// to create it (not a git missing). A read is run again too when it ran out of memory to commit
/// (`0xc000012d`, which may come later in its run): a command that writes is not.
pub fn worth_starting_again(out: &std::io::Result<std::process::Output>, reads: bool) -> bool {
    match out {
        Ok(out) => match start_failure(out.status) {
            Some(0xc000_0142 | 0xc000_0135) => true,
            Some(_) => reads,
            None => false,
        },
        Err(e) => !matches!(
            e.kind(),
            std::io::ErrorKind::NotFound
                | std::io::ErrorKind::TimedOut
                | std::io::ErrorKind::PermissionDenied
        ),
    }
}

/// How many git the reads in the background (`in_background`) run at once at most, whatever the
/// number of projects and worktrees (ESC-40): each git is a process to start, which a loaded system
/// can refuse (`0xc0000142`, `0xc000012d`). The user's own commands do not wait for them.
pub const BACKGROUND_READS: usize = 4;

static BACKGROUND: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(BACKGROUND_READS);

tokio::task_local! {
    /// Set over a read in the background (`in_background`).
    static IN_BACKGROUND: ();
}

/// Runs `work` as a read in the background: each git command it runs (`output_within`) waits for
/// one of the `BACKGROUND_READS` turns. Only the task that runs `work` is concerned, not those it
/// spawns.
pub async fn in_background<F: std::future::Future>(work: F) -> F::Output {
    IN_BACKGROUND.scope((), work).await
}

/// A turn of the reads in the background, when the caller is one; nothing to wait for otherwise.
async fn background_turn() -> Option<tokio::sync::SemaphorePermit<'static>> {
    if IN_BACKGROUND.try_with(|_| ()).is_err() {
        return None;
    }
    BACKGROUND.acquire().await.ok()
}

/// The git commands of the process running at this moment (`output_within`), and the most there
/// were at once: what ESC-40 measured.
static IN_FLIGHT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static MOST_IN_FLIGHT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// One git command counted in `IN_FLIGHT` while it lives.
struct InFlight;

impl InFlight {
    fn start() -> Self {
        use std::sync::atomic::Ordering::Relaxed;
        let now = IN_FLIGHT.fetch_add(1, Relaxed) + 1;
        MOST_IN_FLIGHT.fetch_max(now, Relaxed);
        InFlight
    }
}

impl Drop for InFlight {
    fn drop(&mut self) {
        IN_FLIGHT.fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
    }
}

/// The most git commands that ran at once since the last call, which starts counting again from
/// those running now.
pub fn most_in_flight() -> usize {
    use std::sync::atomic::Ordering::Relaxed;
    MOST_IN_FLIGHT.swap(IN_FLIGHT.load(Relaxed), Relaxed)
}

/// A command killed for not being done within `limit`.
pub fn stopped(args: &[&str], limit: Duration) -> anyhow::Error {
    anyhow::anyhow!(stopped_in(crate::i18n::ui(), args, limit))
}

/// What `stopped` says: the git command (its subcommand) and the limit it ran into, in seconds up
/// to two minutes and in minutes past that (a commit running hooks has half an hour).
pub fn stopped_in(lang: crate::i18n::Lang, args: &[&str], limit: Duration) -> String {
    let secs = limit.as_secs();
    let after = if secs > 120 && secs.is_multiple_of(60) {
        format!("{} min", secs / 60)
    } else {
        format!("{secs} s")
    };
    let cmd = subcommand(args)
        .map(|c| format!(" {c}"))
        .unwrap_or_default();
    tr_in!(
        lang,
        "git{cmd} interrompu : toujours pas terminé après {after}",
        "git{cmd} stopped: still not done after {after}",
        cmd = cmd,
        after = after
    )
}

/// The git command `args` run: the first word that is no option (`--literal-pathspecs`,
/// `-c key=value`...).
pub fn subcommand<'a>(args: &[&'a str]) -> Option<&'a str> {
    let mut args = args.iter().copied();
    while let Some(arg) = args.next() {
        match arg {
            // These two take a value.
            "-c" | "-C" => {
                args.next();
            }
            _ if arg.starts_with('-') => {}
            _ => return Some(arg),
        }
    }
    None
}

/// Time limits of the commands that reach a remote.
pub const NET_TIMEOUT: Duration = Duration::from_secs(180);
pub const NET_TIMEOUT_BACKGROUND: Duration = Duration::from_secs(60);

/// Nothing may ask for credentials in the background: no Git Credential Manager window, no
/// askpass program (GIT_ASKPASS set but empty also skips core.askPass and SSH_ASKPASS), no ssh
/// passphrase prompt.
pub fn never_prompt(cmd: &mut tokio::process::Command) {
    cmd.env("GCM_INTERACTIVE", "never")
        .env("GIT_ASKPASS", "")
        .env_remove("SSH_ASKPASS")
        .env("SSH_ASKPASS_REQUIRE", "never");
}

/// Runs a command that reaches a remote, killed past its time limit. A background one never
/// asks for credentials and dies with everything it started (credential helper, ssh…). The
/// user's may ask: Git Credential Manager can then start a browser, which must outlive the
/// command, so no job object for those.
pub async fn run_net(cwd: &str, args: &[&str], background: bool) -> Result<Vec<u8>> {
    run_net_command(command(cwd, args), args, background).await
}

/// `cmd` with git's messages in English, whatever the system's language: for the commands whose
/// refusals are told apart by their text.
pub fn in_english(mut cmd: tokio::process::Command) -> tokio::process::Command {
    cmd.env("LC_ALL", "C");
    cmd
}

/// `run_hooks`, with git's messages in English (`in_english`): switch and merge run hooks.
pub async fn run_english_hooks(cwd: &str, args: &[&str]) -> Result<Vec<u8>> {
    let out = output_within(in_english(command(cwd, args)), args, Limit::Hooks).await?;
    checked(out, args)
}

/// `run_net`, with git's messages in English (`in_english`).
pub async fn run_net_english(cwd: &str, args: &[&str], background: bool) -> Result<Vec<u8>> {
    run_net_command(in_english(command(cwd, args)), args, background).await
}

pub async fn run_net_command(
    cmd: tokio::process::Command,
    args: &[&str],
    background: bool,
) -> Result<Vec<u8>> {
    let limit = if background {
        NET_TIMEOUT_BACKGROUND
    } else {
        NET_TIMEOUT
    };
    run_net_command_within(cmd, args, background, limit).await
}

/// `run_net_command` within `limit` (the background fetch's own, ESC-561).
pub async fn run_net_command_within(
    mut cmd: tokio::process::Command,
    args: &[&str],
    background: bool,
    limit: Duration,
) -> Result<Vec<u8>> {
    with_net_env(&mut cmd);
    cmd.kill_on_drop(true);
    if background {
        never_prompt(&mut cmd);
        crate::job::isolate(&mut cmd);
    }
    let child = cmd.spawn().map_err(|e| not_started(args, &e))?;
    let job = if background {
        crate::job::Job::for_child(&child)
    } else {
        None
    };
    match tokio::time::timeout(limit, crate::proc::wait_output(child)).await {
        Ok(out) => checked(out?, args),
        Err(_) => {
            if let Some(j) = &job {
                j.terminate();
            }
            Err(stopped(args, limit))
        }
    }
}

pub fn checked(out: std::process::Output, args: &[&str]) -> Result<Vec<u8>> {
    if let Some(code) = start_failure(out.status) {
        let said = start_failure_in(crate::i18n::ui(), args, code);
        log::warn!("{said}");
        bail!(said);
    }
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        let msg = if err.is_empty() {
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        } else {
            err
        };
        bail!(if msg.is_empty() {
            tr_in!(
                crate::i18n::ui(),
                "git {a} a échoué",
                "git {a} failed",
                a = args.join(" ")
            )
        } else {
            msg
        });
    }
    Ok(out.stdout)
}

pub async fn text(cwd: &str, args: &[&str]) -> Result<String> {
    Ok(String::from_utf8_lossy(&run(cwd, args).await?)
        .trim()
        .to_string())
}

/// A file opened, or closed unwritten: nothing changed in it (the watchers of the repositories and of the plugins).
pub fn is_read(ev: &::notify::Event) -> bool {
    matches!(ev.kind, ::notify::EventKind::Access(_))
}

#[cfg(test)]
mod net_env_tests {
    use super::*;

    /// The gate of `escouade-server` (RP-1): a `git` that reaches a remote gets what the core says of its folder, and
    /// keeps a variable it was given (the ssh of Windows for a background fetch).
    #[test]
    fn a_net_git_gets_the_variables_of_its_folder_and_keeps_its_own() {
        let mut before = command("/srv/p", &["fetch"]);
        with_net_env(&mut before);
        assert_eq!(
            before.as_std().get_envs().count(),
            1,
            "nothing before the core says"
        );
        set_net_env(std::sync::Arc::new(|dir: &str| {
            vec![
                (
                    "HTTPS_PROXY".to_string(),
                    format!("http://t@127.0.0.1:1/{dir}"),
                ),
                (
                    "GIT_SSH_COMMAND".to_string(),
                    "ssh -o ProxyCommand=x".to_string(),
                ),
            ]
        }));
        let mut cmd = command("/srv/p", &["fetch"]);
        cmd.env("GIT_SSH_COMMAND", "windows-ssh");
        with_net_env(&mut cmd);
        let envs: Vec<(String, String)> = cmd
            .as_std()
            .get_envs()
            .map(|(k, v)| {
                (
                    k.to_string_lossy().into_owned(),
                    v.map(|v| v.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                )
            })
            .collect();
        assert!(envs.contains(&("HTTPS_PROXY".into(), "http://t@127.0.0.1:1//srv/p".into())));
        assert!(envs.contains(&("GIT_SSH_COMMAND".into(), "windows-ssh".into())));
    }

    /// The `core.fsmonitor` of a repository an agent writes does not run: every git of the core turns it off.
    #[test]
    fn every_git_turns_the_repository_fsmonitor_off() {
        let cmd = command("/srv/p", &["status"]);
        let args: Vec<String> = cmd
            .as_std()
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        let at = args.iter().position(|a| a == "core.fsmonitor=false");
        assert!(at.is_some_and(|i| args[i - 1] == "-c"), "{args:?}");
        assert_eq!(args.last().map(String::as_str), Some("status"));
    }
}

#[cfg(test)]
mod guard_tests {
    use super::*;

    /// What goes after the git command (`--receive-pack=…`) lands right after it, the options before it kept.
    #[test]
    fn options_go_right_after_the_git_command() {
        let got = after_subcommand(
            &["-c", "a=b", "push", "-u", "origin", "x"],
            &["--receive-pack=r".to_string()],
        );
        assert_eq!(
            got,
            ["-c", "a=b", "push", "--receive-pack=r", "-u", "origin", "x"]
        );
        assert_eq!(after_subcommand(&["status"], &[]), ["status"]);
    }

    /// Out of the barrier, a fetch or a push from an agent's repository starts nothing it wrote: its hooks, its ssh and
    /// password commands, its credential helpers, a transport that is a command, its submodules; the user's own helpers
    /// and ssh command stay, after the list is emptied.
    #[test]
    fn a_remote_s_git_out_of_the_barrier_keeps_the_user_s_programs_only() {
        let theirs = vec![
            ("credential.helper".to_string(), "manager".to_string()),
            (
                "credential.https://example.invalid.helper".to_string(),
                "store".to_string(),
            ),
            ("core.sshcommand".to_string(), "ssh -i cle".to_string()),
        ];
        let c = outside_config("D:/app/sans-hooks", &theirs);
        let at = |k: &str, v: &str| c.iter().position(|(a, b)| a == k && b == v);
        assert!(at("core.hooksPath", "D:/app/sans-hooks").is_some());
        assert!(at("core.sshCommand", "ssh -i cle").is_some());
        assert!(at("core.askPass", "").is_some());
        assert!(at("protocol.ext.allow", "never").is_some());
        assert!(at("fetch.recurseSubmodules", "false").is_some());
        assert!(at("push.gpgSign", "false").is_some());
        let emptied = at("credential.helper", "").unwrap();
        assert!(at("credential.helper", "manager").unwrap() > emptied);
        assert!(at("credential.https://example.invalid.helper", "store").unwrap() > emptied);
        let none = outside_config("D:/x", &[]);
        assert!(none.contains(&("core.sshCommand".to_string(), "ssh".to_string())));
    }

    #[test]
    fn the_program_on_the_other_side_is_git_s_own_for_every_command_reaching_a_remote() {
        let up = vec!["--upload-pack=git-upload-pack".to_string()];
        for cmd in ["fetch", "pull", "ls-remote", "clone"] {
            assert_eq!(other_side(&[cmd, "origin"], "x"), up, "{cmd}");
        }
        assert_eq!(
            other_side(&["push", "origin", "main"], "git-receive-pack"),
            ["--receive-pack=git-receive-pack"]
        );
        assert!(other_side(&["status"], "x").is_empty());

        // Each remote that names its own, a name with dots or `=` kept whole.
        let keys =
            "remote.origin.uploadpack\nremote.a.b=c.receivepack\nremote.origin.receivepack\n";
        assert_eq!(remotes_of_keys(keys), ["origin", "a.b=c"]);
    }

    /// A git the core refuses runs nothing of what it was asked: it fails at once and says why.
    #[test]
    fn a_refused_git_fails_and_says_why() {
        let dir = std::env::temp_dir().join(format!("escouade-refus-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let cwd = dir.to_string_lossy().into_owned();
        let at = cwd.clone();
        add_guard(std::sync::Arc::new(move |c: &str, _: &[&str]| {
            if c == at {
                Said::Guard(Guard::Refused {
                    reason: "refused by the test".to_string(),
                })
            } else {
                Said::Nothing
            }
        }));
        let cmd = command(&cwd, &["fetch", "origin"]);
        let std = cmd.as_std();
        let args: Vec<String> = std
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert!(
            !args.iter().any(|a| a == "fetch" || a == "origin"),
            "{args:?}"
        );
        let out = std::process::Command::new(std.get_program())
            .args(std.get_args())
            .output()
            .unwrap();
        assert!(!out.status.success());
        assert!(String::from_utf8_lossy(&out.stderr).contains("refused by the test"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
