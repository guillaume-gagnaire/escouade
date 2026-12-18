//! « Projet privé », its files (ESC-140): the paths an agent's harness is told to refuse it.
//!
//! The MCP server keeps a private project out of sight (`mcp::resolve::Sight`); its files are kept
//! out by the rules each harness takes at its start (`Spawn::fence`):
//! - an agent of a project that is not private: the folders of the private projects (their own,
//!   their worktrees', those of their agents), their data in Escouade's folder, and their sessions
//!   in the harnesses' folders;
//! - an agent of a private project: those of every other project, the same;
//! - both: the rest of Escouade's folder (`state.json` holds every project) but the folders of the
//!   files joined to messages and to tickets, and the sessions a harness keeps mixed, whatever
//!   their project (Codex's are by date).
//!
//! With no private project, nothing is refused. The paths are those of this machine: each harness
//! writes them its way (`Engine::fence_settings`, Codex's profiles, OpenCode's rules). What is on
//! the disk is read at the agent's start: a folder made after (an agent made since) is the next
//! start's.

// The paths refused and their rules, in `escouade-model` (docs/CRATES.md); what reads the projects and the agents stays.
pub use escouade_model::fence::*;

use escouade_model::barrier;
use std::path::PathBuf;

impl crate::core::Core {
    /// The fence of the agent `id` as the projects are now (`compute`); none for an agent the
    /// core does not have.
    pub(crate) fn agent_fence(&self, id: &str) -> Fence {
        self.agent_ground(id)
            .map(|g| compute(&g))
            .unwrap_or_default()
    }

    /// What the fence of the agent `id` is computed from (`agent_fence`, `agent_barrier`): None
    /// for an agent the core does not have, or with no private project.
    fn agent_ground(&self, id: &str) -> Option<Ground> {
        let h = self.agent(id).ok()?;
        let (own, cwd, ticket) = {
            let m = &h.lock().meta;
            (m.project_id.clone(), m.cwd.clone(), m.ticket_id.clone())
        };
        let projects = self.projects.read().clone();
        if !projects.iter().any(|p| p.private) {
            return None;
        }
        // Read apart: an agent's lock is never held with the list's.
        let handles: Vec<crate::agent::AgentHandle> =
            self.agents.read().values().cloned().collect();
        let agents: Vec<(String, String, String)> = handles
            .iter()
            .map(|h| {
                let m = &h.lock().meta;
                (m.id.clone(), m.project_id.clone(), m.cwd.clone())
            })
            .collect();
        let tickets: Vec<(String, String)> = self
            .tickets
            .read()
            .iter()
            .map(|t| (t.id.clone(), t.project_id.clone()))
            .collect();
        let sides = projects
            .iter()
            .map(|p| {
                let mut folders = vec![PathBuf::from(&p.path), p.worktrees_root()];
                let mut data = Vec::new();
                for (agent, project, cwd) in &agents {
                    if *project == p.id {
                        folders.push(PathBuf::from(cwd));
                        if crate::paths::is_agent_folder_id(agent) {
                            data.push(self.data.agent_files(agent));
                            // Its temporary folder under the Windows barrier (WB-3).
                            data.push(self.data.agent_temp(agent));
                        }
                    }
                }
                for (ticket, project) in &tickets {
                    if *project == p.id {
                        data.push(self.data.ticket_dir(ticket));
                    }
                }
                Side {
                    id: p.id.clone(),
                    private: p.private,
                    folders,
                    data,
                }
            })
            .collect();
        let mut keep = vec![
            PathBuf::from(&cwd),
            self.data.agent_files(id),
            self.data.agent_temp(id),
        ];
        if let Some(t) = &ticket {
            keep.push(self.data.ticket_dir(t));
        }
        let settings = self.settings.read().clone();
        let (homes, files) = homes(&settings);
        Some(Ground {
            own,
            projects: sides,
            data_root: self.data.root().to_path_buf(),
            keep,
            homes,
            files,
        })
    }

    /// The Windows barrier of the agent `id` (WB-3, docs/WINDOWS-ISOLATION.md): its fence taken as
    /// deny ACEs for the SID of its set (`barrier::set_sid`: its project's if private, else the
    /// public one), and the « bas » labels of where it writes (its folder, its temporary folder,
    /// its harness account's folder). Empty with no private project. Refused (W3, W4) when its
    /// account is the user's own (`~/.claude`…: a low folder there would let an agent put a hook
    /// in the user's own harness), or a path to label is one of the user's (`barrier::Guard`).
    /// Posed by WB-4 before each of its launches (`fencerun`, `barrier::win::pose`).
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn agent_barrier(&self, id: &str) -> anyhow::Result<barrier::Barrier> {
        self.agent_barrier_more(id, Vec::new(), Vec::new())
    }

    /// `agent_barrier`, with `homes` labeled « bas » too (the account of the harness that writes a text for it) and
    /// `readable` files of a refused folder it reads (its terminal view's). Its own configuration folder
    /// (`DataDir::agent_home`, Cursor's) is one of its homes, and the files its terminal view was given (`tui/<id>.*`)
    /// are readable (WB-4).
    pub(crate) fn agent_barrier_more(
        &self,
        id: &str,
        homes: Vec<PathBuf>,
        readable: Vec<PathBuf>,
    ) -> anyhow::Result<barrier::Barrier> {
        let Some((ground, places, guard)) = self.barrier_inputs(id, homes, readable)? else {
            return Ok(barrier::Barrier::default());
        };
        Ok(barrier::derive(&ground, &places, &guard)?)
    }

    /// What the register of the barrier keeps (WB-5): the union of today's barriers of every agent
    /// (`barrier::derive_lenient`: an agent on the user's own account, which is never started under the barrier, still
    /// keeps its set's rules on the other projects). Nothing with no private project left: all goes. An agent whose
    /// barrier can't be read keeps all of its set's (`Wanted::unsure`).
    #[cfg(windows)]
    pub(crate) fn barrier_wanted(&self) -> barrier::Wanted {
        let mut wanted = barrier::Wanted::nothing();
        let projects = self.projects.read().clone();
        if !projects.iter().any(|p| p.private) {
            return wanted;
        }
        let agents: Vec<(String, String)> = self
            .agents
            .read()
            .values()
            .map(|h| {
                let m = &h.lock().meta;
                (m.id.clone(), m.project_id.clone())
            })
            .collect();
        for (id, project) in agents {
            match self.barrier_inputs(&id, Vec::new(), Vec::new()) {
                Ok(Some((g, p, guard))) => wanted.add(&barrier::derive_lenient(&g, &p, &guard)),
                Ok(None) => {}
                Err(e) => {
                    log::warn!("barrier of agent {id} not read: its set's rules stay: {e:#}");
                    let private = projects.iter().any(|p| p.id == project && p.private);
                    wanted.unsure(&barrier::set_sid(&project, private));
                }
            }
        }
        wanted
    }

    /// The harness folders that serve other sets than `sid` alone (`barrier::Places::elsewhere`): the accounts reserved
    /// to projects none of which is of this set (« Réservé aux projets »), and the own folder of each agent of the
    /// others (`DataDir::agent_home`). An account no project reserves is shared, as its screen says.
    fn other_sets_homes(&self, sid: &str, settings: &crate::model::Settings) -> Vec<PathBuf> {
        let private: std::collections::HashSet<String> = self
            .projects
            .read()
            .iter()
            .filter(|p| p.private)
            .map(|p| p.id.clone())
            .collect();
        let of_set = |project: &str| barrier::set_sid(project, private.contains(project)) == sid;
        let accounts = settings
            .accounts
            .iter()
            .filter(|a| !a.projects.is_empty() && !a.projects.iter().any(|p| of_set(p)))
            .map(|a| crate::accounts::config_dir(a, settings));
        // Read apart: an agent's lock is never held with the list's.
        let handles: Vec<crate::agent::AgentHandle> =
            self.agents.read().values().cloned().collect();
        let homes = handles.iter().filter_map(|h| {
            let m = &h.lock().meta;
            (crate::paths::is_agent_folder_id(&m.id) && !of_set(&m.project_id))
                .then(|| self.data.agent_home(&m.id))
        });
        accounts.chain(homes).collect()
    }

    /// What the barrier of the agent `id` is derived from: None with no private project.
    fn barrier_inputs(
        &self,
        id: &str,
        homes: Vec<PathBuf>,
        readable: Vec<PathBuf>,
    ) -> anyhow::Result<Option<(Ground, barrier::Places, barrier::Guard)>> {
        let Some(ground) = self.agent_ground(id) else {
            return Ok(None);
        };
        let h = self.agent(id)?;
        let (project, cwd) = {
            let m = &h.lock().meta;
            (m.project_id.clone(), m.cwd.clone())
        };
        let (private, project_path) = self
            .projects
            .read()
            .iter()
            .find(|p| p.id == project)
            .map(|p| (p.private, p.path.clone()))
            .unwrap_or_default();
        let account = self.agent_account(&h)?;
        let settings = self.settings.read().clone();
        let mut harness_homes = vec![crate::accounts::config_dir(&account, &settings)];
        if crate::engine::of(&h.lock().meta).agent_home_var().is_some() {
            harness_homes.push(self.data.agent_home(id));
        }
        for home in homes {
            if !harness_homes.contains(&home) {
                harness_homes.push(home);
            }
        }
        let mut files = vec![self.data.fence_settings(id), self.data.mcp_agent_config(id)];
        files.extend(self.terminal_files(id));
        files.extend(readable);
        let sid = barrier::set_sid(&project, private);
        let elsewhere = self.other_sets_homes(&sid, &settings);
        // What git takes to commit in its folder, and what it keeps from it (SR8C-02): the app's git there runs under
        // this barrier (`gitfence`).
        let (git_low, kept) = git_parts(
            std::path::Path::new(&cwd),
            std::path::Path::new(&project_path),
        );
        let mut folders = vec![PathBuf::from(&cwd)];
        folders.extend(git_low);
        let places = barrier::Places {
            sid,
            folders,
            kept,
            temp: Some(self.data.agent_temp(id)),
            harness_homes,
            readable: files,
            elsewhere,
        };
        let guard = barrier::Guard {
            home: crate::accounts::app_env().1,
            system: system_dirs(),
            user_harness: principal_dirs(&settings),
        };
        Ok(Some((ground, places, guard)))
    }
}

impl crate::core::Core {
    /// Why the barrier can never label the project folder `path` « bas », where its agents write (`barrier::low_refusal`:
    /// the user's folder or above, one of its caches such as `AppData` and so its `TEMP`, a folder of the system, a
    /// harness's of the user's own): « Ses fichiers » says it as the launch does (WB-6, WB-7).
    pub(crate) fn project_low_refusal(&self, path: &std::path::Path) -> Option<barrier::Refusal> {
        let settings = self.settings.read().clone();
        let guard = barrier::Guard {
            home: crate::accounts::app_env().1,
            system: system_dirs(),
            user_harness: principal_dirs(&settings),
        };
        barrier::low_refusal(path, self.data.root(), &guard).map(|r| barrier::Refusal::new(path, r))
    }
}

/// The folders a program the user runs comes from (`barrier::Guard::system`): Windows's, the
/// programs', and those of the `PATH`. Never the machine's in the tests.
#[cfg_attr(not(test), allow(dead_code))]
fn system_dirs() -> Vec<PathBuf> {
    if cfg!(test) {
        return Vec::new();
    }
    let mut dirs: Vec<PathBuf> = [
        "SystemRoot",
        "ProgramFiles",
        "ProgramFiles(x86)",
        "ProgramData",
    ]
    .iter()
    .filter_map(std::env::var_os)
    .map(PathBuf::from)
    .collect();
    if let Some(path) = std::env::var_os("PATH") {
        dirs.extend(std::env::split_paths(&path).filter(|p| p.is_absolute()));
    }
    dirs
}

/// The folders of the user's own harnesses (`barrier::Guard::user_harness`): each one's
/// Principal's, which the user runs outside of Escouade too.
#[cfg_attr(not(test), allow(dead_code))]
fn principal_dirs(settings: &crate::model::Settings) -> Vec<PathBuf> {
    crate::engine::registry::all()
        .into_iter()
        .map(|e| crate::accounts::config_dir(&crate::accounts::principal_of(e.id()), settings))
        .collect()
}

impl crate::core::Core {
    /// What the agent `id` is fenced by of the projects' privacy, now (`Privacy`).
    pub(crate) fn agent_privacy(&self, id: &str) -> Privacy {
        let own = self
            .agent(id)
            .ok()
            .map(|h| h.lock().meta.project_id.clone())
            .unwrap_or_default();
        let projects = self.projects.read();
        let mut private: Vec<String> = projects
            .iter()
            .filter(|p| p.private)
            .map(|p| p.id.clone())
            .collect();
        private.sort();
        Privacy {
            own: private.contains(&own),
            private,
        }
    }

    /// Whether the live process of the agent `id` (`h`) was stopped to start again with its fence:
    /// a project made private, or no longer, since it started (`Privacy`), not a path made since. Only between its turns, as the idle
    /// stop does it (never one that must stay reachable, or whose process holds work): its session
    /// is kept, the next start resumes it. An agent at work keeps its fence until its turn is over.
    pub(crate) async fn refence(
        &self,
        h: &crate::agent::AgentHandle,
        id: &str,
    ) -> anyhow::Result<bool> {
        let now = self.agent_privacy(id);
        let stopped = {
            let mut rt = h.lock();
            let idle = rt.proc.is_some()
                && !rt.meta.remote_control
                && !rt.meta.status.is_active()
                && rt.setup.is_none()
                && !rt
                    .meta
                    .plan
                    .as_ref()
                    .is_some_and(|p| p.holds_process(crate::model::now_ms()));
            if !idle || rt.privacy == now {
                return Ok(false);
            }
            rt.detach()
        };
        let Some(p) = stopped else {
            return Ok(false);
        };
        log::info!("agent {id}: its fence changed, its process starts again");
        self.emit_agent(h);
        if !crate::accounts::ended(&p).await {
            anyhow::bail!(tr!(
                "Le process de l’agent ne s’arrête pas.",
                "The agent’s process won’t stop."
            ));
        }
        Ok(true)
    }

    /// Writes `settings` (`Engine::fence_settings`) as the agent `id`'s, and gives its path.
    pub(crate) fn write_fence_settings(
        &self,
        id: &str,
        settings: &serde_json::Value,
    ) -> anyhow::Result<PathBuf> {
        use anyhow::Context;
        let file = self.data.fence_settings(id);
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        crate::paths::write_atomic(&file, &serde_json::to_vec_pretty(settings)?)
            .with_context(|| format!("{} not written", file.display()))?;
        Ok(file)
    }
}

/// The folders where the harnesses keep their sessions, of every account and of the user's own
/// (`~/.claude`, `~/.codex`…), and Claude Code's `.claude.json` of each.
fn homes(settings: &crate::model::Settings) -> (Vec<Home>, Vec<PathBuf>) {
    let principals: Vec<_> = crate::engine::registry::all()
        .into_iter()
        .filter(|e| e.principal_sessions())
        .map(|e| crate::accounts::principal_of(e.id()))
        .collect();
    let mut homes = Vec::new();
    let mut files = Vec::new();
    for a in settings.accounts.iter().chain(principals.iter()) {
        // OpenCode's are in its data folder, not its configuration's (below).
        let Some(kind) = crate::engine::by_id(a.engine).session_home() else {
            continue;
        };
        homes.push(Home {
            kind,
            dir: crate::accounts::config_dir(a, settings),
        });
        if kind == HomeKind::Claude {
            files.push(crate::accounts::claude_json(a, settings));
        }
    }
    homes.push(Home {
        kind: HomeKind::Opencode,
        dir: opencode_data(),
    });
    (homes, files)
}

/// OpenCode's data folder: under `XDG_DATA_HOME` when the app has one (never in the tests), else
/// `~/.local/share/opencode`. An account of its own has its folders in Escouade's, refused whole.
fn opencode_data() -> PathBuf {
    let xdg = (!cfg!(test))
        .then(|| std::env::var_os("XDG_DATA_HOME"))
        .flatten()
        .filter(|v| !v.is_empty());
    match xdg {
        Some(v) => PathBuf::from(v).join("opencode"),
        None => crate::accounts::app_env().1.join(".local/share/opencode"),
    }
}

/// The paths of `fence` as `program` names them (its Linux ones for a harness of WSL).
pub(crate) fn spelled(fence: &Fence, program: &crate::engine::Program) -> Vec<String> {
    fence.paths().iter().map(|p| program.file_path(p)).collect()
}

/// `path`, as a harness spells it, in a rule of Claude Code's `Read(…)` and `Edit(…)`: `//`
/// then the path from the root, a Windows one in the form Claude Code matches (`C:\x` is
/// `/c/x`), its characters of a pattern taken literally.
pub(crate) fn claude_rule_path(path: &str) -> String {
    // A path of Windows (a POSIX one starts with `/`, and its `\` is a letter of a name).
    let slashed = if path.starts_with('/') {
        path.to_string()
    } else {
        path.replace('\\', "/")
    };
    let bytes = slashed.as_bytes();
    let posix = if bytes.len() >= 2 && bytes[1] == b':' && bytes[0].is_ascii_alphabetic() {
        format!(
            "/{}{}",
            (bytes[0] as char).to_ascii_lowercase(),
            &slashed[2..]
        )
    } else {
        slashed
    };
    let mut out = String::from("/");
    for c in posix.trim_end_matches('/').chars() {
        if matches!(c, '*' | '?' | '[' | ']' | '\\') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// Whether the agent fenced by `fence` runs its Claude Code in its sandbox, which Escouade turns on
/// (`claude_settings`): a fenced agent whose `claude` is one of WSL (W6, ESC-710).
pub(crate) fn sandboxed(fence: &Fence, program: &crate::engine::Program) -> bool {
    !fence.is_empty() && program.wsl().is_some()
}

/// What the conversation of an agent is told when its Claude Code of WSL starts in the sandbox
/// Escouade turned on (`sandboxed`): what it refuses, what it cuts, what it needs.
pub(crate) fn sandbox_notice() -> String {
    tr!(
        "Projet privé : Escouade a activé le bac à sable de Claude Code pour cet agent, dont le Claude Code tourne dans WSL. Toutes ses commandes se voient refuser les fichiers des autres projets, sans repli hors du bac à sable. Pour ses commandes, il coupe aussi : le réseau hors des domaines permis (une commande qui en joint un autre le demande, ou échoue), les sockets Unix (Docker, ssh-agent, et l’interop vers cmd.exe et powershell.exe), un serveur qu’il lance, joignable du bac à sable seul, et l’écriture hors du dossier de l’agent et du .git de son dépôt (le cache de npm ou de cargo, par exemple). Claude Code joint lui-même le serveur MCP d’Escouade, hors du bac à sable : il reste joignable, en réseau miroir de WSL seulement. Le bac à sable demande bubblewrap et socat dans la distribution (apt install bubblewrap socat) : sans eux, Claude Code ne démarre pas.",
        "Private project: Escouade turned on Claude Code’s sandbox for this agent, whose Claude Code runs in WSL. All its commands are refused the other projects’ files, with no fallback outside the sandbox. For its commands, it also cuts: the network outside the allowed domains (a command that reaches another one asks, or fails), Unix sockets (Docker, ssh-agent, and the interop to cmd.exe and powershell.exe), a server it starts, reachable from the sandbox alone, and writing outside the agent’s folder and its repository’s .git (npm’s or cargo’s cache, for instance). Claude Code reaches Escouade’s MCP server itself, outside the sandbox: it stays reachable, in WSL’s mirrored networking only. The sandbox needs bubblewrap and socat in the distribution (apt install bubblewrap socat): without them, Claude Code doesn’t start."
    )
}

/// The folder git writes a worktree's commits in, outside of it (its repository's `.git`): read
/// from the `.git` file of `cwd` (`gitdir:`, then that folder's `commondir`). None for a folder
/// whose `.git` is a folder (inside it already) or that has none.
pub(crate) fn git_common_dir(cwd: &std::path::Path) -> Option<PathBuf> {
    git_dirs(cwd).map(|(common, _)| common)
}

/// The `.git` of the repository of the worktree `cwd` (`git_common_dir`) and the worktree's own
/// folder in it (`gitdir:`), `..` resolved.
fn git_dirs(cwd: &std::path::Path) -> Option<(PathBuf, PathBuf)> {
    let text = std::fs::read_to_string(cwd.join(".git")).ok()?;
    let target = text.trim().strip_prefix("gitdir:")?.trim();
    let gitdir = resolved(&cwd.join(target));
    let common = match std::fs::read_to_string(gitdir.join("commondir")) {
        Ok(c) => resolved(&gitdir.join(c.trim())),
        Err(_) => gitdir.clone(),
    };
    common.is_dir().then_some((common, gitdir))
}

/// What the barrier of an agent whose folder is `cwd` (in the project folder `project`) adds for git (SR8C-02): the
/// folders it labels « bas » besides `cwd`, and those it keeps (`barrier::git_kept`).
///
/// - The repository of `cwd` (its `.git` folder, in `cwd` or above it within the project folder): its own. It is
///   labeled with `cwd` (or, above it, as a folder of its own); its configuration, hooks, `info`, `packed-refs`,
///   `modules`, `objects/info` and the configuration of each of its worktrees are kept.
/// - A worktree (its `.git` a file): its own folder in the common one (`.git/worktrees/<name>`, never another's: the
///   one whose `gitdir` points back to `cwd`), and the common `objects`, `refs` and `logs`, which a commit writes;
///   its `config.worktree` and `objects/info` kept. The common configuration and hooks are not labeled: they stay the
///   user's. A `.git` that points elsewhere (a folder of the agent's own making) adds nothing.
pub(crate) fn git_parts(
    cwd: &std::path::Path,
    project: &std::path::Path,
) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let within = |d: &std::path::Path| project.as_os_str().is_empty() || barrier_under(d, project);
    let mut dir = Some(cwd);
    while let Some(d) = dir.filter(|d| *d == cwd || within(d)) {
        let dot = d.join(".git");
        if dot.is_dir() {
            let mut kept = barrier::git_kept(&dot);
            if let Ok(it) = std::fs::read_dir(dot.join("worktrees")) {
                kept.extend(
                    it.flatten()
                        .filter(|e| e.path().is_dir())
                        .map(|e| e.path().join("config.worktree")),
                );
            }
            let low = if d == cwd { Vec::new() } else { vec![dot] };
            return (low, kept);
        }
        if dot.is_file() {
            return worktree_parts(d).unwrap_or_default();
        }
        dir = d.parent();
    }
    (Vec::new(), Vec::new())
}

/// Whether `path` is `root` or under it, as the disk names them (`real`; case ignored, as Windows).
fn barrier_under(path: &std::path::Path, root: &std::path::Path) -> bool {
    let k = |p: &std::path::Path| real(p).to_string_lossy().replace('\\', "/").to_lowercase();
    let (p, r) = (k(path), k(root));
    let r = r.trim_end_matches('/');
    p == r || p.starts_with(&format!("{r}/"))
}

/// `git_parts` of a worktree `wt`: None when its `.git` does not point to its own folder in a repository's common
/// folder.
fn worktree_parts(wt: &std::path::Path) -> Option<(Vec<PathBuf>, Vec<PathBuf>)> {
    let text = std::fs::read_to_string(wt.join(".git")).ok()?;
    let gitdir = resolved(&wt.join(text.trim().strip_prefix("gitdir:")?.trim()));
    let worktrees = gitdir.parent()?;
    if worktrees.file_name()? != "worktrees" || barrier_under(&gitdir, wt) {
        return None;
    }
    let common = worktrees.parent()?.to_path_buf();
    // Its own: the folder whose `gitdir` names this worktree's `.git`, which no agent of another one writes.
    let back = std::fs::read_to_string(gitdir.join("gitdir")).ok()?;
    let back = resolved(&gitdir.join(back.trim()));
    if !barrier_under(&back, &wt.join(".git")) || !barrier_under(&wt.join(".git"), &back) {
        return None;
    }
    if !common.join("objects").is_dir() || !common.join("refs").is_dir() {
        return None;
    }
    let low = vec![
        gitdir.clone(),
        common.join("objects"),
        common.join("refs"),
        common.join("logs"),
    ];
    let kept = vec![
        gitdir.join("config.worktree"),
        common.join("objects").join("info"),
    ];
    Some((low, kept))
}

/// `path` as the disk names it (ESC-974): its `..` resolved, and its short names (`RUNNER~1`) and the links of the
/// folders above it followed, as git writes the `gitdir` of a worktree. Two spellings of one folder (a `TEMP` in short
/// names, a project opened through a junction) compare alike. Only a folder that is no link is followed at `path`
/// itself: a `.git` the agent replaced by a link (symbolic or hard) to another worktree's keeps its own name. Without
/// `\\?\`; by its names where nothing exists.
pub(crate) fn real(path: &std::path::Path) -> PathBuf {
    let p = resolved(path);
    let folder = std::fs::symlink_metadata(&p).is_ok_and(|m| m.is_dir());
    if folder {
        if let Ok(c) = std::fs::canonicalize(&p) {
            return plain(c);
        }
    }
    match (p.parent(), p.file_name()) {
        (Some(up), Some(name)) => real(up).join(name),
        _ => p,
    }
}

/// A canonical path of Windows without its `\\?\` (`\\?\UNC\…` as `\\…`).
fn plain(p: PathBuf) -> PathBuf {
    let s = p.to_string_lossy();
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{rest}"));
    }
    match s.strip_prefix(r"\\?\") {
        Some(rest) => PathBuf::from(rest),
        None => p,
    }
}

/// `path` with its `..` resolved by its names (no `\\?\` of a canonical path of Windows), as the
/// sandbox takes a path.
fn resolved(path: &std::path::Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            std::path::Component::ParentDir => {
                out.pop();
            }
            std::path::Component::CurDir => {}
            c => out.push(c),
        }
    }
    out
}

/// What of the `.git` of `cwd`'s repository stays refused in writing although the sandbox writes
/// there (`git_common_dir`): its hooks and its configuration (`core.hooksPath`, `core.fsmonitor`),
/// which git of Windows would run outside of the sandbox. Empty for a folder that is no worktree
/// (Claude Code keeps the `.git/hooks` and `.git/config` of its own folder itself).
fn git_kept(cwd: &std::path::Path) -> Vec<PathBuf> {
    git_dirs(cwd)
        .map(|(common, gitdir)| {
            vec![
                common.join("hooks"),
                common.join("config"),
                gitdir.join("config.worktree"),
            ]
        })
        .unwrap_or_default()
}

/// What Claude Code is told of `fence` in its settings: `permissions.deny` for its tools that read
/// (`Read`: Read, Grep, Glob, and the commands of its Bash that it reads the paths of) and write
/// (`Edit`: Edit, Write), and, where its sandbox runs (macOS, Linux, WSL2; not native Windows),
/// `sandbox.filesystem`: what holds for every command once the user turned it on.
///
/// For a `claude` of WSL (`sandboxed`), Escouade turns its sandbox on itself, closed (W6,
/// ESC-710): no command outside of it (`allowUnsandboxedCommands`), no start without it
/// (`failIfUnavailable`), its filter of the Unix sockets kept on (`allowAllUnixSockets`: open, it
/// lets a command start `cmd.exe` through WSL's interop, a process of Windows that reads the paths
/// refused), and no weaker nesting. These values of a `--settings` file come before the user's and
/// the project's. It writes in the agent's folder, and in the `.git` of its repository
/// (`git_common_dir` of `cwd`) for a worktree's commits.
pub(crate) fn claude_settings(
    fence: &Fence,
    program: &crate::engine::Program,
    cwd: &std::path::Path,
) -> serde_json::Value {
    let paths = spelled(fence, program);
    let deny: Vec<String> = paths
        .iter()
        .flat_map(|p| {
            let r = claude_rule_path(p);
            [
                format!("Read({r})"),
                format!("Read({r}/**)"),
                format!("Edit({r})"),
                format!("Edit({r}/**)"),
            ]
        })
        .collect();
    let mut v = serde_json::json!({ "permissions": { "deny": deny } });
    if sandboxed(fence, program) {
        let write: Vec<String> = git_common_dir(cwd)
            .map(|c| program.file_path(&c))
            .into_iter()
            .collect();
        // Before `allowWrite`: its hooks and its configuration stay out of reach.
        let deny_write: Vec<String> = paths
            .iter()
            .cloned()
            .chain(git_kept(cwd).iter().map(|p| program.file_path(p)))
            .collect();
        v["sandbox"] = serde_json::json!({
            "enabled": true,
            "failIfUnavailable": true,
            "allowUnsandboxedCommands": false,
            "enableWeakerNestedSandbox": false,
            "network": { "allowAllUnixSockets": false },
            "filesystem": { "denyRead": paths, "denyWrite": deny_write, "allowWrite": write },
        });
    } else if !cfg!(windows) {
        v["sandbox"] =
            serde_json::json!({ "filesystem": { "denyRead": paths, "denyWrite": paths } });
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A repository `<test dir>/<name>/projet-au-nom-long/repo`, a worktree of it made by git through `through(project
    /// folder)` (another spelling of that folder), and what `git_parts` says of the worktree under that spelling: git
    /// writes the `gitdir` of each side by its real path.
    fn worktree_spelled(
        name: &str,
        through: impl Fn(&std::path::Path) -> Option<PathBuf>,
    ) -> Option<(PathBuf, Vec<PathBuf>, Vec<PathBuf>)> {
        let dir = crate::paths::test_dir(name);
        let long = dir.join("projet-au-nom-long");
        crate::core_tests::repo(&long);
        let other = through(&long)?;
        let (repo, wt) = (other.join("repo"), other.join("dem-1"));
        crate::core_tests::git(&repo, &["worktree", "add", "-q", &wt.to_string_lossy()]);
        let common = long.join("repo").join(".git");
        let text = std::fs::read_to_string(wt.join(".git")).unwrap();
        assert!(
            text.contains("projet-au-nom-long"),
            "git wrote it by its real path: {text}"
        );
        let (low, kept) = git_parts(&wt, &repo);
        Some((common, low, kept))
    }

    /// What a worktree's commit writes is labeled, whatever spelling its folder is reached by; its configuration and
    /// `objects/info` stay kept, the common configuration and hooks are not labeled.
    fn assert_worktree_parts(common: &std::path::Path, low: &[PathBuf], kept: &[PathBuf]) {
        let key = |p: &PathBuf| on_disk(p);
        let keys: Vec<String> = low.iter().map(key).collect();
        let want = |p: PathBuf| key(&p);
        assert_eq!(
            keys,
            vec![
                want(common.join("worktrees").join("dem-1")),
                want(common.join("objects")),
                want(common.join("refs")),
                want(common.join("logs")),
            ],
            "{low:?}"
        );
        let kept: Vec<String> = kept.iter().map(key).collect();
        assert_eq!(
            kept,
            vec![
                want(common.join("worktrees/dem-1/config.worktree")),
                want(common.join("objects").join("info")),
            ]
        );
    }

    /// `p` as the disk names it, case ignored (a file not there by its parent's).
    fn on_disk(p: &std::path::Path) -> String {
        let c = std::fs::canonicalize(p).unwrap_or_else(|_| {
            std::fs::canonicalize(p.parent().unwrap())
                .unwrap()
                .join(p.file_name().unwrap())
        });
        c.to_string_lossy().to_lowercase()
    }

    /// ESC-974 : un worktree que git a fait par une jonction (ou un lien) vers le dossier du projet : git écrit son
    /// `gitdir` par le chemin réel, Escouade l'atteint par la jonction. Sans ses parties de git étiquetées, ni l'agent
    /// ni le git de l'app sous sa barrière ne commitent (« Permission denied » sur son `index.lock`).
    #[test]
    fn a_worktree_reached_through_a_junction_keeps_what_its_commit_writes() {
        let (common, low, kept) = worktree_spelled("esc974-jonction", |long| {
            let link = long.with_file_name("acces");
            crate::paths::make_dir_link(long, &link).then_some(link)
        })
        .expect("a junction");
        assert_worktree_parts(&common, &low, &kept);
    }

    /// ESC-974 : le `TEMP` des runners Windows est en nom court (`C:\Users\RUNNER~1\…`), le `gitdir` que git écrit en
    /// nom long. Passé (avec un mot) sur un volume qui ne crée pas de noms courts.
    #[cfg(windows)]
    #[test]
    fn a_worktree_reached_by_its_short_name_keeps_what_its_commit_writes() {
        let found = worktree_spelled("esc974-nom-court", |long| {
            use std::os::windows::ffi::{OsStrExt, OsStringExt};
            let wide: Vec<u16> = long.as_os_str().encode_wide().chain([0]).collect();
            let mut buf = vec![0u16; 1024];
            // SAFETY: `wide` ends with a zero; `buf` has its length.
            let n = unsafe {
                windows_sys::Win32::Storage::FileSystem::GetShortPathNameW(
                    wide.as_ptr(),
                    buf.as_mut_ptr(),
                    buf.len() as u32,
                )
            } as usize;
            let short = PathBuf::from(std::ffi::OsString::from_wide(buf.get(..n)?));
            (n > 0 && short.is_dir() && short.file_name() != long.file_name()).then_some(short)
        });
        match found {
            Some((common, low, kept)) => assert_worktree_parts(&common, &low, &kept),
            None => eprintln!("no short names on this volume: not checked"),
        }
    }

    /// Un `.git` que l'agent remplace par un lien vers celui du worktree d'un autre ne lui ouvre pas le dossier git de
    /// cet autre : le lien n'est pas suivi.
    #[test]
    fn a_git_file_linked_to_another_worktree_s_opens_nothing() {
        let dir = crate::paths::test_dir("esc974-lien-git");
        let repo = crate::core_tests::repo(&dir);
        let (mine, theirs) = (dir.join("dem-1"), dir.join("dem-2"));
        for wt in [&mine, &theirs] {
            crate::core_tests::git(&repo, &["worktree", "add", "-q", &wt.to_string_lossy()]);
        }
        std::fs::remove_file(mine.join(".git")).unwrap();
        if !crate::paths::make_file_link(&theirs.join(".git"), &mine.join(".git")) {
            eprintln!("no file link on this machine: not checked");
            return;
        }
        let (low, kept) = git_parts(&mine, &repo);
        assert!(low.is_empty() && kept.is_empty(), "{low:?} {kept:?}");
        assert!(!git_parts(&theirs, &repo).0.is_empty());
    }

    #[test]
    fn claude_code_reads_a_path_from_the_root_in_its_form() {
        assert_eq!(
            claude_rule_path(r"C:\Users\me\Secret"),
            "//c/Users/me/Secret"
        );
        assert_eq!(claude_rule_path("/home/me/secret/"), "//home/me/secret");
        // A character of a pattern, literal.
        assert_eq!(claude_rule_path("/home/me/a[1]*"), r"//home/me/a\[1\]\*");
    }

    #[test]
    fn claude_code_is_refused_reading_and_writing_each_path() {
        let path = if cfg!(windows) {
            r"C:\code\secret"
        } else {
            "/code/secret"
        };
        let rule = claude_rule_path(path);
        let program = crate::engine::Program::Native(PathBuf::from("claude"));
        let v = claude_settings(
            &Fence::new(vec![PathBuf::from(path)]),
            &program,
            std::path::Path::new("."),
        );
        let deny: Vec<&str> = v["permissions"]["deny"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r.as_str().unwrap())
            .collect();
        assert_eq!(
            deny,
            [
                format!("Read({rule})"),
                format!("Read({rule}/**)"),
                format!("Edit({rule})"),
                format!("Edit({rule}/**)"),
            ]
        );
        // Its sandbox where it runs: not on native Windows, where it would be a setting it does
        // not know the paths of.
        if cfg!(windows) {
            assert!(v.get("sandbox").is_none());
        } else {
            assert_eq!(v["sandbox"]["filesystem"]["denyRead"][0], path);
            assert_eq!(v["sandbox"]["filesystem"]["denyWrite"][0], path);
        }
        // Not turned on by Escouade for a `claude` of the system (ESC-710): the user's choice.
        assert!(v["sandbox"].get("enabled").is_none(), "{v:#}");
        assert!(!sandboxed(&Fence::new(vec![PathBuf::from(path)]), &program));
    }

    fn ubuntu() -> crate::engine::Program {
        crate::engine::Program::Wsl(crate::wsl::Program {
            exe: PathBuf::from(r"C:\Windows\System32\wsl.exe"),
            distro: "Ubuntu".into(),
            path: "/home/me/.local/bin/claude".into(),
            home: "/home/me".into(),
            mount_root: "/mnt/".into(),
        })
    }

    #[test]
    fn a_fenced_claude_code_of_wsl_runs_in_its_sandbox_turned_on_and_closed() {
        let fence = Fence::new(vec![PathBuf::from(r"C:\code\secret")]);
        let program = ubuntu();
        assert!(sandboxed(&fence, &program));
        let v = claude_settings(&fence, &program, std::path::Path::new("."));
        let s = &v["sandbox"];
        assert_eq!(s["enabled"], true, "{v:#}");
        // No start without it, no command outside of it, nor a weaker one.
        assert_eq!(s["failIfUnavailable"], true);
        assert_eq!(s["allowUnsandboxedCommands"], false);
        assert_eq!(s["enableWeakerNestedSandbox"], false);
        // Its filter of the Unix sockets on: open, `cmd.exe` would start through WSL's interop.
        assert_eq!(s["network"]["allowAllUnixSockets"], false);
        // The paths as Linux names them.
        assert_eq!(s["filesystem"]["denyRead"][0], "/mnt/c/code/secret");
        assert_eq!(s["filesystem"]["denyWrite"][0], "/mnt/c/code/secret");
        assert_eq!(s["filesystem"]["allowWrite"], serde_json::json!([]));
        // Its tools refused them too.
        assert_eq!(v["permissions"]["deny"][0], "Read(//mnt/c/code/secret)");
    }

    #[test]
    fn a_claude_code_of_wsl_with_no_fence_is_left_as_it_was() {
        let program = ubuntu();
        assert!(!sandboxed(&Fence::default(), &program));
        let v = claude_settings(&Fence::default(), &program, std::path::Path::new("."));
        assert!(
            v.get("sandbox").is_none() || v["sandbox"].get("enabled").is_none(),
            "{v:#}"
        );
    }

    #[test]
    fn a_worktree_writes_its_commits_in_its_repository_s_git() {
        let dir = std::env::temp_dir().join(format!("esc710-gitdir-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let common = dir.join("repo").join(".git");
        let gitdir = common.join("worktrees").join("a");
        std::fs::create_dir_all(&gitdir).unwrap();
        std::fs::write(gitdir.join("commondir"), "../..\n").unwrap();
        let wt = dir.join("repo").join(".claude").join("worktrees").join("a");
        std::fs::create_dir_all(&wt).unwrap();
        // Relative, as Escouade writes it for git of WSL (`git::relative_gitdir`).
        std::fs::write(wt.join(".git"), "gitdir: ../../../.git/worktrees/a\n").unwrap();
        assert_eq!(git_common_dir(&wt), Some(common.clone()));
        // Absolute, as git writes it.
        std::fs::write(
            wt.join(".git"),
            format!("gitdir: {}\n", gitdir.to_string_lossy()),
        )
        .unwrap();
        assert_eq!(git_common_dir(&wt), Some(common.clone()));
        // A repository's own folder: its `.git` is in it already.
        assert_eq!(git_common_dir(&dir.join("repo")), None);
        let fence = Fence::new(vec![PathBuf::from(r"C:\code\secret")]);
        let v = claude_settings(&fence, &ubuntu(), &wt);
        let write = v["sandbox"]["filesystem"]["allowWrite"].as_array().unwrap();
        assert_eq!(write.len(), 1, "{v:#}");
        // Its hooks and its configuration refused all the same: git of Windows would run them
        // outside of the sandbox.
        let denied: Vec<&str> = v["sandbox"]["filesystem"]["denyWrite"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p.as_str().unwrap())
            .collect();
        assert_eq!(denied.len(), 4, "{v:#}");
        assert_eq!(denied[0], "/mnt/c/code/secret");
        let slashed = |p: &str| p.replace('\\', "/");
        assert!(slashed(denied[1]).ends_with("/repo/.git/hooks"), "{v:#}");
        assert!(slashed(denied[2]).ends_with("/repo/.git/config"), "{v:#}");
        assert!(
            slashed(denied[3]).ends_with("/repo/.git/worktrees/a/config.worktree"),
            "{v:#}"
        );
        if cfg!(windows) {
            // Its Linux path.
            assert!(write[0].as_str().unwrap().starts_with("/mnt/"), "{v:#}");
            assert!(write[0].as_str().unwrap().ends_with("/repo/.git"), "{v:#}");
            assert!(denied[1].starts_with("/mnt/"), "{v:#}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
