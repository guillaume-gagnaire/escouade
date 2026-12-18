//! « Projet privé » under native Windows: the app's own git in the folder of a fenced agent (SR8C-02).
//!
//! What git starts it takes from the repository: a filter (`clean`, `smudge`, `process`), a hook (at a commit, a merge,
//! a rebase, a checkout), a diff or merge driver, a submodule with a configuration of its own, an ssh command. In the
//! folder of an agent fenced by the barrier (its worktree, or the project's folder it works in), all of these are the
//! agent's to write. So the git the app starts there by itself (the state of its files, a diff, the commit, merge or
//! rebase of a validation, what the window reads) runs **under that agent's barrier**, through the launcher of its
//! launch commands (`Core::launch_fence`): what it starts is refused what the agent is refused. A git whose repository
//! lies there (a worktree of a repository the agent works in) too.
//!
//! A git that reaches a remote (fetch, push) needs the user's access (credentials, ssh keys): it runs out of the
//! barrier, each setting by which git would start a program given the user's own value, or none
//! (`escouade_model::git::outside_config`), and the program run on the other side git's own, never the one the
//! repository names (`other_side`); a push to a repository of this machine runs its `receive-pack` without the hooks of
//! that repository.
//!
//! Nothing changes for an agent the barrier does not fence (no private project, a harness it does not run, an agent on
//! the user's own account), nor elsewhere than Windows: no core says anything (`barrier_on`).

use crate::core::Core;
use crate::engine::Fenced;
use escouade_model::fence::Privacy;
use escouade_model::git::{Guard, Said};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// What the app's git took for an agent: its folder and its projects' privacy when it was prepared, and the launcher.
pub(crate) type GitFences =
    parking_lot::Mutex<std::collections::HashMap<String, (String, Privacy, Fenced)>>;

/// How long the folder of an agent another task holds is waited for.
const AGENT_WAIT: std::time::Duration = std::time::Duration::from_secs(2);

impl Core {
    /// Puts each git the app starts under what `git_guard` says (once a core, at its load).
    pub(crate) fn guard_git(self: &Arc<Self>) {
        let weak = Arc::downgrade(self);
        escouade_model::git::add_guard(Arc::new(move |cwd: &str, args: &[&str]| {
            match weak.upgrade() {
                None => Said::Gone,
                Some(core) => match core.git_guard(cwd, args) {
                    Some(g) => Said::Guard(g),
                    None => Said::Nothing,
                },
            }
        }));
    }

    /// What the git `args` started in `cwd` runs under: under the barrier of the fenced agent whose folder holds `cwd`
    /// or its repository, or, when it reaches a remote, out of it without what the repository would start. None
    /// otherwise.
    pub(crate) fn git_guard(&self, cwd: &str, args: &[&str]) -> Option<Guard> {
        if cwd.is_empty() || !self.barrier_on() {
            return None;
        }
        if !self.projects.read().iter().any(|p| p.private) {
            return None;
        }
        let id = self.agent_holding(Path::new(cwd))?;
        let fenced = self.git_fence(&id)?;
        if escouade_model::git::reaches_remote(args) {
            return Some(self.outside_guard(cwd, args));
        }
        let launch = fenced.launch_of(Path::new("git"), &[], &[]);
        let mut before = launch.args;
        before.pop();
        Some(Guard::Fenced {
            launcher: launch.program,
            before,
            env: launch.env,
        })
    }

    /// The agent whose folder holds `cwd`, or the repository of `cwd` (its `.git` folder, or the common folder of a
    /// worktree): the one whose folder is the deepest. Each by its names and as the disk names it (`fence::real`,
    /// ESC-974): git spells a worktree's folders by their real paths, the agent's may be a short name or a junction.
    fn agent_holding(&self, cwd: &Path) -> Option<String> {
        let mut places = vec![cwd.to_path_buf()];
        places.extend(repository_of(cwd));
        let real: Vec<PathBuf> = places.iter().map(|p| crate::fence::real(p)).collect();
        places.extend(real);
        let handles: Vec<crate::agent::AgentHandle> =
            self.agents.read().values().cloned().collect();
        let mut best: Option<(usize, String)> = None;
        for h in handles {
            let Some(rt) = h.try_lock_for(AGENT_WAIT) else {
                log::warn!(
                    "git of the app in {}: an agent's folder not read",
                    cwd.display()
                );
                continue;
            };
            let (id, folder) = (rt.meta.id.clone(), rt.meta.cwd.clone());
            drop(rt);
            if folder.is_empty() {
                continue;
            }
            let key = crate::paths::folder_key(&folder);
            let real_key =
                crate::paths::folder_key(&crate::fence::real(Path::new(&folder)).to_string_lossy());
            let held = |k: &str| places.iter().any(|p| under(&p.to_string_lossy(), k));
            let len = key.len().max(real_key.len());
            if (held(&key) || held(&real_key)) && best.as_ref().is_none_or(|(l, _)| len > *l) {
                best = Some((len, id));
            }
        }
        best.map(|(_, id)| id)
    }

    /// The barrier of the agent `id` for the app's git: its launch commands' (`launch_fence`), prepared once for its
    /// folder and its projects' privacy. None when the barrier does not fence it.
    fn git_fence(&self, id: &str) -> Option<Fenced> {
        let cwd = self
            .agent(id)
            .ok()?
            .try_lock_for(AGENT_WAIT)?
            .meta
            .cwd
            .clone();
        let privacy = self.agent_privacy(id);
        if let Some((c, p, f)) = self.git_fences.lock().get(id) {
            if *c == cwd && *p == privacy {
                return Some(f.clone());
            }
        }
        let fenced = waiting(|| self.launch_fence(id, Path::new("git")));
        let fenced = match fenced {
            Ok(Some(f)) => f,
            Ok(None) => return None,
            Err(e) => {
                log::info!("git of the app for agent {id}: not under its barrier: {e:#}");
                return None;
            }
        };
        self.git_fences
            .lock()
            .insert(id.to_string(), (cwd, privacy, fenced.clone()));
        Some(fenced)
    }

    /// A git that reaches a remote from the folder `cwd` of a fenced agent: out of the barrier, with the user's access,
    /// and without what the repository would start (`escouade_model::git::outside_config`). Refused when the repository
    /// names a program of its own for the other side of a remote, or cannot be read.
    fn outside_guard(&self, cwd: &str, args: &[&str]) -> Guard {
        match remotes_with_programs(cwd) {
            Some(named) if named.is_empty() => {}
            Some(named) => {
                log::warn!("git of the app in {cwd}: remotes {named:?} name their own program, not reached");
                return Guard::Refused {
                    reason: tr!(
                        "Escouade ne joint pas ce distant : le dépôt de l’agent nomme lui-même le programme lancé de l’autre côté (uploadpack, receivepack), qui tournerait hors de sa barrière.",
                        "Escouade does not reach this remote: the agent’s repository names the program run on the other side itself (uploadpack, receivepack), which would run out of its barrier."
                    )
                    .to_string(),
                };
            }
            None => {
                return Guard::Refused {
                    reason: tr!(
                        "Escouade ne joint pas ce distant : la configuration du dépôt de l’agent n’a pas pu être lue.",
                        "Escouade does not reach this remote: the configuration of the agent’s repository could not be read."
                    )
                    .to_string(),
                };
            }
        }
        let no_hooks = self
            .data
            .root()
            .join("git-without-hooks")
            .to_string_lossy()
            .replace('\\', "/");
        let theirs = users_git_config();
        let config = escouade_model::git::outside_config(&no_hooks, &theirs);
        let mut env = Vec::new();
        // A proxy command of `git://`, which only a variable sets above every file: none.
        if std::env::var_os("GIT_PROXY_COMMAND").is_none() {
            env.push(("GIT_PROXY_COMMAND".to_string(), String::new()));
        }
        // `GIT_SSH`, which `core.sshCommand` would hide: given as the command it stands for.
        let own_ssh = theirs
            .iter()
            .any(|(k, _)| k.eq_ignore_ascii_case("core.sshCommand"));
        if let (None, Some(ssh), false) = (
            std::env::var_os("GIT_SSH_COMMAND"),
            std::env::var_os("GIT_SSH"),
            own_ssh,
        ) {
            env.push((
                "GIT_SSH_COMMAND".to_string(),
                sh_quote(&ssh.to_string_lossy()),
            ));
        }
        // The program run on the other side: git's own, never the one a repository names (its remotes name none, above;
        // a URL given on the command line may still have one). To a repository of this machine, a push runs its
        // `receive-pack` here, without that repository's hooks.
        let push = escouade_model::git::subcommand(args) == Some("push");
        let receive = if push && push_is_local(cwd, args) {
            receive_pack(&no_hooks)
        } else {
            escouade_model::git::RECEIVE_PACK.to_string()
        };
        let options = escouade_model::git::other_side(args, &receive);
        Guard::Outside {
            config,
            env,
            options,
        }
    }
}

/// The remotes of `cwd`'s repository whose configuration names the program run on the other side
/// (`remote.<name>.uploadpack`, `remote.<name>.receivepack`), includes followed. Read by `git config`, which starts
/// nothing. None when git could not read it.
fn remotes_with_programs(cwd: &str) -> Option<Vec<String>> {
    let args = [
        "-C",
        cwd,
        "config",
        "--name-only",
        "--get-regexp",
        r"^remote\..*\.(uploadpack|receivepack)$",
    ];
    match crate::git::blocking_output(None, &args, true) {
        // 1: no such key.
        Ok(o) if matches!(o.status.code(), Some(0 | 1)) => Some(
            escouade_model::git::remotes_of_keys(&String::from_utf8_lossy(&o.stdout)),
        ),
        Ok(o) => {
            log::warn!(
                "git config in {cwd}: {}",
                String::from_utf8_lossy(&o.stderr).trim()
            );
            None
        }
        Err(e) => {
            log::warn!("git config in {cwd}: {e}");
            None
        }
    }
}

/// Whether the key of a folder `path` is that of `root` or under it.
fn under(path: &str, root: &str) -> bool {
    let p = crate::paths::folder_key(path);
    let r = root.trim_end_matches('/');
    p == r || p.starts_with(&format!("{r}/"))
}

/// The folders of `cwd`'s repository that a git there reads its configuration and hooks from: its `.git` folder, or a
/// worktree's own folder and the common one. By the files, without starting git.
fn repository_of(cwd: &Path) -> Vec<PathBuf> {
    let dot = cwd.join(".git");
    if dot.is_dir() {
        return vec![dot];
    }
    let Ok(text) = std::fs::read_to_string(&dot) else {
        return Vec::new();
    };
    let Some(target) = text.trim().strip_prefix("gitdir:") else {
        return Vec::new();
    };
    let gitdir = cwd.join(target.trim());
    let common = std::fs::read_to_string(gitdir.join("commondir"))
        .map(|c| gitdir.join(c.trim()))
        .unwrap_or_else(|_| gitdir.clone());
    vec![gitdir, common]
}

/// Runs `f`, which may wait on the disk (the barrier posed): on a runtime of several threads, the others go on.
fn waiting<T>(f: impl FnOnce() -> T) -> T {
    match tokio::runtime::Handle::try_current() {
        Ok(h) if h.runtime_flavor() == tokio::runtime::RuntimeFlavor::MultiThread => {
            tokio::task::block_in_place(f)
        }
        _ => f(),
    }
}

/// The user's own git settings that start a program and must stay theirs (the credential helpers, the ssh command, the
/// program that asks a password), of the system and global configuration, read out of any repository.
fn users_git_config() -> Vec<(String, String)> {
    let mut out = Vec::new();
    for scope in ["--system", "--global"] {
        let Ok(o) = crate::git::blocking_output(
            None,
            &[
                "config",
                scope,
                "--includes",
                "--get-regexp",
                r"^(credential\..*helper|core\.sshcommand|core\.askpass)$",
            ],
            true,
        ) else {
            continue;
        };
        for line in String::from_utf8_lossy(&o.stdout).lines() {
            if let Some((k, v)) = line.split_once(' ') {
                out.push((k.to_string(), v.to_string()));
            }
        }
    }
    out
}

/// `s` quoted for `sh`.
fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

/// The `receive-pack` a push to a repository of this machine runs, in that repository, without its hooks nor what its
/// configuration starts: git does not pass its `-c` to it.
fn receive_pack(no_hooks: &str) -> String {
    format!(
        "git -c {} -c core.fsmonitor=false -c core.alternateRefsCommand=true -c receive.autogc=false \
         -c receive.denyCurrentBranch=refuse -c gc.auto=0 -c maintenance.auto=false receive-pack",
        sh_quote(&format!("core.hooksPath={no_hooks}"))
    )
}

/// Whether the push `args` from `cwd` goes to a repository of this machine (a path, `file://`): its `receive-pack`
/// then runs here. Unknown, it is taken as one (its hooks off).
fn push_is_local(cwd: &str, args: &[&str]) -> bool {
    let read = |a: &[&str]| -> Option<String> {
        let o = crate::git::blocking_output(None, &[&["-C", cwd][..], a].concat(), true).ok()?;
        o.status
            .success()
            .then(|| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .filter(|s| !s.is_empty())
    };
    // The remote named after `push` and its options, else the one its branch pushes to.
    let mut after = args.iter().skip_while(|a| **a != "push").skip(1);
    let named = after.find(|a| !a.starts_with('-')).map(|s| s.to_string());
    let remote = named.or_else(|| {
        let branch = read(&["symbolic-ref", "--short", "HEAD"])?;
        read(&[
            "for-each-ref",
            "--format=%(push:remotename)",
            &format!("refs/heads/{branch}"),
        ])
    });
    let Some(remote) = remote else {
        return true;
    };
    let url = read(&["remote", "get-url", "--push", &remote]).unwrap_or(remote);
    is_local_url(&url)
}

/// Whether `url` names a repository of this machine: `file://`, or a path (`C:/…`, `/…`, `\\server\…`, relative), not
/// `scheme://…` nor `[user@]host:path`.
pub(crate) fn is_local_url(url: &str) -> bool {
    if url.starts_with("file://") {
        return true;
    }
    if url.contains("://") {
        return false;
    }
    let b = url.as_bytes();
    // A drive letter, `C:` then a separator or nothing.
    if b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' {
        return true;
    }
    // scp-like: a `:` before any `/`.
    match (url.find(':'), url.find(['/', '\\'])) {
        (Some(c), Some(s)) => s < c,
        (Some(_), None) => false,
        _ => true,
    }
}

#[cfg(test)]
#[path = "gitfence_tests.rs"]
mod tests;
