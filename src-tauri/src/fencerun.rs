//! « Projet privé » under native Windows, the wiring (WB-4, ESC-712; `docs/WINDOWS-ISOLATION.md` § 5.7): each launch
//! of a fenced agent of an Escouade harness goes through `escouade-fence-run.exe` (WB-2), once its barrier is posed
//! (WB-3), with its variables (W4).
//!
//! - **The program** (`Core::under_barrier`): the harness's becomes a `Program::Fenced`, which each `launch` puts
//!   behind the launcher. The agent's process, its terminal view, the texts written about it, what its harness is asked
//!   before it starts and its launch commands take it: all they start (its background tasks, its tools) is in the
//!   launcher's tree (W2).
//! - **Posed first**: the agent's barrier (`Core::agent_barrier`) posed by `barrier::win::pose`, then the launcher's
//!   file (`DataDir::fence_run_config`) written in the register's folder, refused to every set and never « bas ». A
//!   refusal (W3) stops the launch and is said: never a launch without the barrier.
//! - **Its variables** (W4, and what the trial of WB-1 showed): `TEMP` and `TMP` on its « bas » temporary folder,
//!   `npm_config_cache` under it, `DISABLE_AUTOUPDATER` (Claude Code), a TLS out of SChannel (which LSA refuses to any
//!   restricted token: `SSL_CERT_FILE`, `CODEX_CA_CERTIFICATE`, `NODE_EXTRA_CA_CERTS` on a file of roots, and
//!   `http.sslBackend=openssl` for git), the copy of Git of its set (Git Bash dies under the low integrity as soon as a
//!   Git Bash of the user runs) first in `PATH`, given to Claude Code (`CLAUDE_CODE_GIT_BASH_PATH`) and to OpenCode
//!   (`SHELL`). No secret in an argument: the launcher is given its file's path alone; `PWD` is not passed on (the
//!   launcher takes it out).
//! - **What does not go through it**: the terminals the user opens (W7), a sign-in to an account, what Escouade asks a
//!   harness out of any agent (its version, its models). An agent of WSL has Claude Code's sandbox (W6, ESC-710).
//!   Copilot CLI has no network under the token (SChannel): refused, and said. Codex runs without its own sandbox
//!   (`codex_args_unsandboxed`). The harnesses of third parties' plugins stay refused while a private project exists
//!   (W5).

use crate::core::Core;
use crate::engine::{Fenced, Program};
use crate::model::EngineId;
use anyhow::{bail, Result};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

/// Asks a debug build run by the end-to-end tests for the barrier (`Core::barrier_on`).
const E2E_BARRIER_VAR: &str = "ESCOUADE_E2E_BARRIER";

/// The launcher's name, beside the app's program.
pub(crate) const LAUNCHER: &str = if cfg!(windows) {
    "escouade-fence-run.exe"
} else {
    "escouade-fence-run"
};

/// `escouade-fence-run`, beside the app's program (where the installer puts it, and `cargo build` too). In the tests,
/// the program is the tests', in `deps`: one folder up.
pub(crate) fn launcher() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    let found = [Some(dir), dir.parent()]
        .into_iter()
        .flatten()
        .map(|d| d.join(LAUNCHER))
        .find(|p| p.is_file());
    found
}

/// What a launch under the barrier adds to the agent's: the account folders of another harness (the written texts')
/// and the files of its own it reads in a refused folder (the hooks' file of its terminal view).
#[derive(Debug, Clone, Default)]
pub(crate) struct Extra {
    pub homes: Vec<PathBuf>,
    pub readable: Vec<PathBuf>,
}

/// The variables of an agent under the barrier (W4): its temporary folder `temp`, its caches under it, Claude Code that
/// does not update itself, the file of roots `roots` for the TLS out of SChannel, the Git Bash `bash` of its set's copy.
pub(crate) fn barrier_env(
    temp: &Path,
    roots: Option<&Path>,
    bash: Option<&Path>,
) -> Vec<(String, String)> {
    let s = |p: &Path| p.to_string_lossy().into_owned();
    let mut env = vec![
        ("TEMP".to_string(), s(temp)),
        ("TMP".to_string(), s(temp)),
        ("npm_config_cache".to_string(), s(&temp.join("npm-cache"))),
        // Its update would write out of the agent's folders.
        ("DISABLE_AUTOUPDATER".to_string(), "1".to_string()),
    ];
    if let Some(roots) = roots {
        for var in [
            "SSL_CERT_FILE",
            "CODEX_CA_CERTIFICATE",
            "NODE_EXTRA_CA_CERTS",
        ] {
            env.push((var.to_string(), s(roots)));
        }
    }
    if let Some(bash) = bash {
        // Claude Code takes it there; OpenCode from `SHELL` (else the installation's, which dies under the token).
        env.push(("CLAUDE_CODE_GIT_BASH_PATH".to_string(), s(bash)));
        env.push(("SHELL".to_string(), s(bash)));
    }
    env
}

/// git's configuration under the barrier: OpenSSL rather than SChannel, and the file of roots.
pub(crate) fn barrier_git_config(roots: Option<&Path>) -> Vec<(String, String)> {
    let mut c = vec![("http.sslBackend".to_string(), "openssl".to_string())];
    if let Some(r) = roots {
        c.push((
            "http.sslCAInfo".to_string(),
            r.to_string_lossy().replace('\\', "/"),
        ));
    }
    c
}

/// The folders of a copy of Git for Windows to put first in `PATH`.
pub(crate) fn git_path_first(git: &Path) -> Vec<PathBuf> {
    vec![
        git.join("cmd"),
        git.join("mingw64").join("bin"),
        git.join("usr").join("bin"),
    ]
}

/// Whether `harness` is an Escouade harness (the app's eight; in the tests, its bench harnesses too): a harness of a
/// third party's plugin is refused while a private project exists (W5).
pub(crate) fn escouade_harness(harness: EngineId) -> bool {
    crate::engine::registry::BUILT_IN
        .iter()
        .any(|e| e.id() == harness)
        || (cfg!(test)
            && crate::engine::written(harness)
            && !crate::engine::registry::added(harness))
}

/// Copilot CLI, refused under the barrier (in the language `lang`): SChannel, by which it reaches its network, is
/// refused to any restricted token.
pub(crate) fn copilot_refusal_in(lang: crate::i18n::Lang) -> String {
    tr_in!(
        lang,
        "Un projet privé existe sur ce poste : sous Windows, ses agents tournent derrière la barrière de « Projet privé », où Copilot CLI n’a pas de réseau (Windows refuse son TLS à un processus cloisonné). L’agent n’est pas lancé. Prends un autre harness d’Escouade, ou retire « Projet privé » de tes projets.",
        "A private project exists on this machine: under Windows, its agents run behind the “Private project” barrier, where Copilot CLI has no network (Windows refuses its TLS to a fenced process). The agent isn’t started. Choose another Escouade harness, or turn “Private project” off for your projects."
    )
}

/// The launcher missing (in the language `lang`): never a launch without the barrier.
pub(crate) fn no_launcher_in(lang: crate::i18n::Lang) -> String {
    tr_in!(
        lang,
        "La barrière de « Projet privé » ne peut pas tenir : son lanceur ({}) manque à côté d’Escouade. L’agent n’est pas lancé. Réinstalle Escouade, ou retire « Projet privé ».",
        "The “Private project” barrier can’t hold: its launcher ({}) is missing beside Escouade. The agent isn’t started. Reinstall Escouade, or turn “Private project” off.",
        LAUNCHER
    )
}

/// Codex under the barrier (WB-4): its own Windows sandbox makes a restricted token from its own, which Windows refuses
/// to a token already restricted (`CreateRestrictedToken failed: 87`, WB-1). It runs without it, the barrier its
/// fence: its arguments without Escouade's permissions profiles nor a sandbox of its own, `danger-full-access` said.
/// Its approvals stay its mode's: without a sandbox, `on-request` would ask nothing any more (a command is submitted
/// only to leave it), it becomes `untrusted`, which asks by itself (`codex_approval_unsandboxed`).
pub(crate) fn codex_args_unsandboxed(args: Vec<String>) -> Vec<String> {
    let mut out = Vec::with_capacity(args.len() + 2);
    let mut it = args.into_iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "-a" | "--ask-for-approval" => {
                out.push(a);
                if let Some(v) = it.next() {
                    out.push(codex_approval_unsandboxed(&v).to_string());
                }
            }
            "-s" | "--sandbox" => {
                out.push(a);
                if it.next().is_some() {
                    out.push(CODEX_UNSANDBOXED.into());
                }
            }
            "-c" | "--config" => match it.next() {
                Some(v)
                    if v.starts_with("default_permissions=")
                        || v.starts_with("permissions.")
                        || v.starts_with("sandbox_mode=")
                        || v.starts_with("windows.sandbox=") => {}
                Some(v) => {
                    out.push(a);
                    out.push(v);
                }
                None => out.push(a),
            },
            _ => out.push(a),
        }
    }
    out.extend(["-c".into(), format!("sandbox_mode='{CODEX_UNSANDBOXED}'")]);
    out
}

/// Codex's sandbox, none (`codex_args_unsandboxed`).
const CODEX_UNSANDBOXED: &str = "danger-full-access";

/// Codex's approval without its sandbox: `on-request` asks nothing there, `untrusted` asks before any command that is
/// not a safe reading. The others (the Bypass's `never`) stay as they are.
fn codex_approval_unsandboxed(policy: &str) -> &str {
    if policy == "on-request" {
        "untrusted"
    } else {
        policy
    }
}

/// A message to Codex's app-server under the barrier (`codex_args_unsandboxed`): a thread's or a turn's sandbox, or
/// Escouade's permissions profile in its place, made none. None when it says none of them.
pub(crate) fn codex_line_unsandboxed(line: &str) -> Option<String> {
    if !line.contains("\"sandbox")
        && !line.contains("\"permissions\"")
        && !line.contains("\"approvalPolicy\"")
    {
        return None;
    }
    let mut v: serde_json::Value = serde_json::from_str(line).ok()?;
    let method = v["method"].as_str().unwrap_or_default().to_string();
    let params = v.get_mut("params")?.as_object_mut()?;
    let profile = params.remove("permissions").is_some();
    let mut changed = profile;
    if let Some(policy) = params.get_mut("approvalPolicy") {
        let to = policy
            .as_str()
            .map(codex_approval_unsandboxed)
            .map(str::to_owned);
        if let Some(to) = to.filter(|to| policy.as_str() != Some(to.as_str())) {
            *policy = to.into();
            changed = true;
        }
    }
    if params.contains_key("sandboxPolicy") || (profile && !method.starts_with("thread/")) {
        params.insert(
            "sandboxPolicy".into(),
            serde_json::json!({ "type": "dangerFullAccess" }),
        );
        changed = true;
    }
    if params.contains_key("sandbox") || (profile && method.starts_with("thread/")) {
        params.insert("sandbox".into(), CODEX_UNSANDBOXED.into());
        changed = true;
    }
    changed.then(|| v.to_string())
}

impl Core {
    /// Whether the Windows barrier applies on this machine: native Windows; in the tests, only when a test asks for it
    /// (`barrier_forced`), its ACEs posed on its temporary folders.
    ///
    /// A debug build run in a folder of its own (`ESCOUADE_DATA_DIR`: the end-to-end tests) goes without it, unless
    /// `ESCOUADE_E2E_BARRIER=1` asks for it: its agents run on the fake harnesses' Principal, which the barrier refuses
    /// (the end-to-end tests of the barrier are WB-7's). Never a release build: the app shipped always poses it.
    pub(crate) fn barrier_on(&self) -> bool {
        if self.barrier_forced.load(Ordering::Relaxed) {
            return true;
        }
        let e2e = cfg!(debug_assertions)
            && crate::paths::sandbox_dir().is_some()
            && std::env::var_os(E2E_BARRIER_VAR).is_none_or(|v| v != "1");
        cfg!(windows) && !cfg!(test) && !e2e
    }

    /// Told to the process that reads an account (its models, its quota) while agents run under the barrier, which that
    /// process does not: its plugin loads none of the settings an agent may have written in the account's folder.
    pub(crate) fn barrier_env(&self) -> Option<(String, String)> {
        (self.barrier_on() && self.projects.read().iter().any(|p| p.private))
            .then(|| ("ESCOUADE_BARRIER".to_string(), "1".to_string()))
    }

    /// Where Escouade keeps what the barrier reads without writing it: the sets' copies of Git and the file of roots.
    /// Out of its data folder (refused to the sets), at the user's integrity level: an agent reads and runs them,
    /// without writing them.
    pub(crate) fn fence_tools(&self) -> PathBuf {
        if cfg!(test) {
            return self.data.root().with_file_name("fence-tools");
        }
        // A run in a folder of its own (`ESCOUADE_DATA_DIR`: the e2e tests, the demos): in the temporary folder, shared by
        // the runs (a copy of Git is made once), never in the user's data.
        if crate::paths::sandbox_dir().is_some() {
            return std::env::temp_dir().join("escouade-fence-tools");
        }
        dirs::data_local_dir()
            .map(|d| d.join("Escouade").join("fence"))
            .unwrap_or_else(|| self.data.root().with_file_name(".escouade-fence"))
    }

    /// `program`, the program of the harness `harness` the agent `id` starts, under its barrier when it applies (native
    /// Windows, a private project exists): its barrier posed, the launcher's file written, its variables ready. As it
    /// is without a private project, elsewhere than Windows, or for a program of WSL (W6). A refusal (W3, a third
    /// party's harness, Copilot CLI, the launcher missing) says why: nothing is started.
    pub(crate) async fn under_barrier(
        &self,
        id: &str,
        program: Program,
        harness: EngineId,
        extra: Extra,
    ) -> Result<Program> {
        let r = self.under_barrier_in(id, program, harness, extra).await;
        self.barrier_noted(id, &r);
        r
    }

    async fn under_barrier_in(
        &self,
        id: &str,
        program: Program,
        harness: EngineId,
        extra: Extra,
    ) -> Result<Program> {
        let plan = match self.barrier_plan(id, program, harness, &extra)? {
            Plan::Keep(p) => return Ok(p),
            Plan::Fence(plan) => plan,
        };
        let started = std::time::Instant::now();
        let (plan, prepared) = tokio::task::spawn_blocking(move || {
            let prepared = plan.prepare();
            (plan, prepared)
        })
        .await?;
        let program = plan.program(prepared?);
        log::info!(
            "agent {id}: under the Windows barrier of {} ({} ms)",
            crate::engine::by_name(harness),
            started.elapsed().as_millis()
        );
        Ok(program)
    }

    /// `under_barrier`, from a thread that may wait (a command of the window that is no task).
    pub(crate) fn under_barrier_now(
        &self,
        id: &str,
        program: Program,
        harness: EngineId,
    ) -> Result<Program> {
        let r = match self.barrier_plan(id, program, harness, &Extra::default()) {
            Ok(Plan::Keep(p)) => Ok(p),
            Ok(Plan::Fence(plan)) => plan.prepare().map(|prepared| plan.program(prepared)),
            Err(e) => Err(e),
        };
        self.barrier_noted(id, &r);
        r
    }

    /// The barrier of an agent's launch command (`run_start`, `test_run_start`): its shell `shell` under the barrier
    /// of the agent `id` when it applies (WB-4).
    pub(crate) fn launch_fence(&self, id: &str, shell: &Path) -> Result<Option<Fenced>> {
        let harness = crate::engine::of(&self.agent(id)?.lock().meta).id();
        let p = self.under_barrier_now(id, Program::Native(shell.to_path_buf()), harness)?;
        Ok(p.fence().cloned())
    }

    /// What `under_barrier` does with `program`: keep it as it is, or put it under the barrier the plan says.
    fn barrier_plan(
        &self,
        id: &str,
        program: Program,
        harness: EngineId,
        extra: &Extra,
    ) -> Result<Plan> {
        if program.fenced() || program.wsl().is_some() || !self.barrier_on() {
            return Ok(Plan::Keep(program));
        }
        if !self.projects.read().iter().any(|p| p.private) {
            return Ok(Plan::Keep(program));
        }
        let lang = crate::i18n::ui();
        if !escouade_harness(harness) {
            bail!(crate::harness_scope::third_party_refusal(
                crate::engine::by_name(harness)
            ));
        }
        if harness == EngineId::COPILOT {
            bail!(copilot_refusal_in(lang));
        }
        let Some(path) = program.native_path().map(Path::to_path_buf) else {
            return Ok(Plan::Keep(program));
        };
        let barrier = self.agent_barrier_more(id, extra.homes.clone(), extra.readable.clone())?;
        if barrier.is_empty() {
            return Ok(Plan::Keep(program));
        }
        let Some(launcher) = launcher() else {
            bail!(no_launcher_in(lang));
        };
        Ok(Plan::Fence(Box::new(FencePlan {
            program: path,
            launcher,
            temp: self.data.agent_temp(id),
            config: self.data.fence_run_config(id),
            tools: self.fence_tools(),
            register: self.data.barrier_register(),
            barrier,
        })))
    }
}

/// What `under_barrier` does (`Core::barrier_plan`).
enum Plan {
    Keep(Program),
    Fence(Box<FencePlan>),
}

/// A launch to put under the barrier: what it takes, before anything is posed.
struct FencePlan {
    program: PathBuf,
    launcher: PathBuf,
    temp: PathBuf,
    config: PathBuf,
    tools: PathBuf,
    register: PathBuf,
    barrier: escouade_model::barrier::Barrier,
}

impl FencePlan {
    /// Poses the barrier and writes what the launch reads (`prepare`): (the file of roots, the copy of Git).
    fn prepare(&self) -> Result<(Option<PathBuf>, Option<PathBuf>)> {
        prepare(
            &self.barrier,
            &self.register,
            &self.config,
            &self.tools,
            &self.barrier.sid,
        )
    }

    /// The program under the barrier, with what was prepared.
    fn program(&self, (roots, git): (Option<PathBuf>, Option<PathBuf>)) -> Program {
        let bash = git.as_ref().map(|g| g.join("bin").join("bash.exe"));
        Program::Fenced(Box::new(Fenced {
            program: self.program.clone(),
            launcher: self.launcher.clone(),
            config: self.config.clone(),
            env: barrier_env(&self.temp, roots.as_deref(), bash.as_deref()),
            path_first: git.as_deref().map(git_path_first).unwrap_or_default(),
            git_config: barrier_git_config(roots.as_deref()),
        }))
    }
}

/// Poses `b`, writes the launcher's file `config`, and prepares in `tools` the file of roots and the copy of Git of the
/// set `set`: what the launch takes, (roots, copy of Git).
#[cfg(windows)]
fn prepare(
    b: &escouade_model::barrier::Barrier,
    register: &Path,
    config: &Path,
    tools: &Path,
    set: &str,
) -> Result<(Option<PathBuf>, Option<PathBuf>)> {
    use escouade_model::barrier::win;
    // Its type kept (said the same): « Ses fichiers » reads why it cannot hold (`Core::barrier_noted`).
    win::pose(b, register, &mut |_| {}).map_err(anyhow::Error::new)?;
    // Its inheritance posed again where it was lost (WB-5): what was moved into a refused folder from the same volume
    // keeps its ACL, without the rule. The top of each refused path; « Réparer la barrière » goes through it whole.
    let fixed = win::reinherit(b, register).map_err(anyhow::Error::new)?;
    if !fixed.is_empty() {
        log::info!(
            "barrier: its inheritance posed again on {} moved object(s)",
            fixed.len()
        );
    }
    let own = escouade_winfence::sid::own_token().map_err(anyhow::Error::msg)?;
    let user = own.user().map_err(anyhow::Error::msg)?.to_string();
    let logon = own.logon().map_err(anyhow::Error::msg)?.to_string();
    let c = escouade_winfence::config::FenceConfig::new(&user, &logon, set);
    if let Some(dir) = config.parent() {
        std::fs::create_dir_all(dir)?;
    }
    crate::paths::write_atomic(config, &serde_json::to_vec_pretty(&c)?)?;
    let roots = match tools::roots(tools) {
        Ok(r) => Some(r),
        Err(e) => {
            log::warn!("barrier: no file of roots: {e:#}");
            None
        }
    };
    let git = match tools::git_copy(tools, set) {
        Ok(g) => g,
        Err(e) => {
            log::warn!("barrier: no copy of Git for {set}: {e:#}");
            None
        }
    };
    Ok((roots, git))
}

#[cfg(not(windows))]
fn prepare(
    _: &escouade_model::barrier::Barrier,
    _: &Path,
    _: &Path,
    _: &Path,
    _: &str,
) -> Result<(Option<PathBuf>, Option<PathBuf>)> {
    bail!("the barrier of a private project is Windows's")
}

#[cfg(windows)]
mod tools;

#[cfg(test)]
#[path = "fencerun_tests.rs"]
mod tests;

impl Core {
    /// Lets the agent `id` read `file`, which Escouade wrote for it in a folder refused to its set (an image pasted in
    /// its terminal view) once its barrier was posed: an ACE of reading to its set. Nothing when the barrier does not
    /// apply.
    pub(crate) fn let_read(&self, id: &str, file: &Path) -> Result<()> {
        if !self.barrier_on() {
            return Ok(());
        }
        let Some(project) = self
            .agent(id)
            .ok()
            .map(|h| h.lock().meta.project_id.clone())
        else {
            return Ok(());
        };
        let (any, private) = {
            let projects = self.projects.read();
            (
                projects.iter().any(|p| p.private),
                projects.iter().any(|p| p.id == project && p.private),
            )
        };
        if !any {
            return Ok(());
        }
        let sid = escouade_model::barrier::set_sid(&project, private);
        // Noted in the register first, to be taken away (WB-5).
        #[cfg(windows)]
        escouade_model::barrier::win::allow_read_noted(file, &sid, &self.data.barrier_register())
            .map_err(|r| anyhow::anyhow!(r.message()))?;
        #[cfg(not(windows))]
        let _ = (sid, file);
        Ok(())
    }
}

/// What « Réparer la barrière » did (WB-5), for the window.
#[derive(Debug, Clone, Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BarrierRepaired {
    /// The refused folders gone through whole.
    pub paths: usize,
    /// The objects in them.
    pub objects: u64,
    /// Those that could not be, with why.
    pub failed: Vec<String>,
}

impl Core {
    /// Takes away what the register of the barrier holds that today's barriers no longer want (WB-5): a project no
    /// longer private, removed, no private project left; at the start, what changed while Escouade was closed and a
    /// retreat cut short. In the background; nothing where the barrier does not apply.
    pub(crate) fn barrier_catch_up(self: &std::sync::Arc<Self>, why: &'static str) {
        if !self.barrier_on() {
            return;
        }
        let core = self.clone();
        tauri::async_runtime::spawn_blocking(move || {
            if let Err(e) = core.barrier_catch_up_now(why) {
                log::warn!("barrier ({why}): not taken away: {e:#}");
            }
        });
    }

    /// `barrier_catch_up`, on this thread.
    pub(crate) fn barrier_catch_up_now(&self, why: &str) -> Result<()> {
        #[cfg(windows)]
        {
            let register = self.data.barrier_register();
            if !register.is_file() {
                return Ok(());
            }
            let r = escouade_model::barrier::win::retire(
                &register,
                || self.barrier_wanted(),
                &mut |_| {},
            )?;
            if r != Default::default() {
                log::info!(
                    "barrier ({why}): {} taken away, {} gone, {} already so, {} failed{}",
                    r.removed.len(),
                    r.gone.len(),
                    r.absent.len(),
                    r.failed.len(),
                    r.failed
                        .first()
                        .map(|(p, e)| format!(" (first {}: {e})", p.display()))
                        .unwrap_or_default()
                );
            }
        }
        #[cfg(not(windows))]
        let _ = why;
        Ok(())
    }

    /// « Réparer la barrière » (WB-5): the inheritance of each rule of the register posed again on the whole folder,
    /// its progress said to the window (`UiEvent::BarrierRepair`, a few times a second at most). What was moved into
    /// a refused folder from the same volume takes its rule again.
    pub(crate) fn barrier_repair(&self) -> Result<BarrierRepaired> {
        #[cfg(windows)]
        {
            let register = self.data.barrier_register();
            let mut last = std::time::Instant::now() - std::time::Duration::from_secs(1);
            let r = escouade_model::barrier::win::repair(&register, &mut |p| {
                if p.done == p.total || last.elapsed() >= std::time::Duration::from_millis(150) {
                    last = std::time::Instant::now();
                    self.hub.emit(crate::model::UiEvent::BarrierRepair {
                        path: p.path.to_string_lossy().into_owned(),
                        done: p.done,
                        total: p.total,
                    });
                }
            })?;
            Ok(BarrierRepaired {
                paths: r.paths.len(),
                objects: r.objects,
                failed: r
                    .failed
                    .iter()
                    .map(|(p, e)| format!("{}: {e}", p.display()))
                    .collect(),
            })
        }
        #[cfg(not(windows))]
        bail!("the barrier of a private project is Windows's")
    }
}

/// The argument the uninstaller runs Escouade with (`remove_all_cli`).
pub(crate) const REMOVE_BARRIER: &str = "--remove-barrier";

/// `escouade --remove-barrier` (WB-5), run by the uninstaller before it removes the app, with the data kept or not:
/// all that the register of the barrier holds taken away, under the user (no administrator). Gives the exit code.
pub fn remove_all_cli(data: &Path) -> i32 {
    #[cfg(windows)]
    {
        let register = crate::paths::DataDir::new(data.to_path_buf()).barrier_register();
        if !register.is_file() {
            return 0;
        }
        match escouade_model::barrier::win::retire(
            &register,
            escouade_model::barrier::Wanted::nothing,
            &mut |_| {},
        ) {
            Ok(r) if r.failed.is_empty() => 0,
            Ok(r) => {
                for (p, e) in &r.failed {
                    eprintln!("{}: {e}", p.display());
                }
                1
            }
            Err(e) => {
                eprintln!("{e}");
                1
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = data;
        0
    }
}

#[cfg(all(test, windows))]
#[path = "fencerun_bench_tests.rs"]
mod bench_tests;

#[cfg(all(test, windows))]
#[path = "fencerun_retire_tests.rs"]
mod retire_tests;
