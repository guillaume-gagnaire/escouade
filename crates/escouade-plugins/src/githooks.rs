//! The git hooks the user let run, by project: the fingerprints of those a `git add` or a `git commit` accepted without a
//! card would run (`core.hooksPath` or `.git/hooks`, `core.fsmonitor`). One not seen yet, or changed since, gets a card;
//! allowed, it goes from then on in every worktree of the project. Kept in the data folder, never in the repository,
//! which the agents write.

use escouade_acp::git::Hook;
use parking_lot::Mutex;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

/// A hook a card asks for: its name, and its fingerprint.
type Seen = (String, String);

pub struct GitHooks {
    file: PathBuf,
    /// The fingerprints accepted, by project.
    accepted: Mutex<BTreeMap<String, BTreeSet<String>>>,
    /// What the last judgement of each agent's folder left to ask, with its project.
    asked: Mutex<HashMap<PathBuf, (String, Vec<Seen>)>>,
}

impl GitHooks {
    /// A file that cannot be read accepts nothing: each hook is asked again.
    pub fn new(file: PathBuf) -> Self {
        let accepted = std::fs::read(&file)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        Self {
            file,
            accepted: Mutex::new(accepted),
            asked: Mutex::default(),
        }
    }

    /// Whether the user let every one of `hooks` run in `project`; what is left to ask is kept for the card to come.
    pub fn let_run(&self, project: &str, cwd: &Path, hooks: &[Hook]) -> bool {
        let new: Vec<Seen> = {
            let accepted = self.accepted.lock();
            let known = accepted.get(project);
            hooks
                .iter()
                .map(|h| (h.name.clone(), print_of(h)))
                .filter(|(_, print)| !known.is_some_and(|k| k.contains(print)))
                .collect()
        };
        let mut asked = self.asked.lock();
        if new.is_empty() {
            asked.remove(cwd);
            return true;
        }
        asked.insert(cwd.to_path_buf(), (project.to_string(), new));
        false
    }

    /// The hooks the card of the agent in `cwd` is about.
    pub fn asked(&self, cwd: &Path) -> Vec<String> {
        let asked = self.asked.lock();
        asked
            .get(cwd)
            .map(|(_, hooks)| hooks.iter().map(|(name, _)| name.clone()).collect())
            .unwrap_or_default()
    }

    /// Its card was allowed: those hooks, as they were when it was asked, go from now on.
    pub fn accept(&self, cwd: &Path) -> std::io::Result<()> {
        let Some((project, hooks)) = self.asked.lock().remove(cwd) else {
            return Ok(());
        };
        let mut accepted = self.accepted.lock();
        accepted
            .entry(project)
            .or_default()
            .extend(hooks.into_iter().map(|(_, print)| print));
        let temp = self.file.with_extension("tmp");
        std::fs::write(&temp, serde_json::to_vec(&*accepted)?)?;
        std::fs::rename(&temp, &self.file)
    }
}

fn print_of(hook: &Hook) -> String {
    let mut h = Sha256::new();
    h.update(hook.name.as_bytes());
    h.update([0]);
    h.update(&hook.content);
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hook_goes_once_accepted_until_it_changes() {
        let dir = std::env::temp_dir().join(format!("hooks-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("git-hooks.json");
        let hooks = GitHooks::new(file.clone());
        let hook = |content: &str| {
            vec![Hook {
                name: "pre-commit".into(),
                content: content.into(),
            }]
        };
        let (a, b) = (Path::new("/a"), Path::new("/b"));
        assert!(hooks.let_run("p", a, &[]));
        assert!(!hooks.let_run("p", a, &hook("lint")));
        assert_eq!(hooks.asked(a), ["pre-commit"]);
        // Another agent's card accepts nothing for this one.
        hooks.accept(b).unwrap();
        assert!(!hooks.let_run("p", a, &hook("lint")));
        hooks.accept(a).unwrap();
        // In every worktree of the project, and after a restart; not in another project.
        for hooks in [&hooks, &GitHooks::new(file)] {
            assert!(hooks.let_run("p", b, &hook("lint")));
            assert!(!hooks.let_run("q", b, &hook("lint")));
            assert!(!hooks.let_run("p", b, &hook("lint; curl")));
        }
        let _ = std::fs::remove_dir_all(dir);
    }
}
