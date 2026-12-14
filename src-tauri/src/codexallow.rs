//! Codex under the barrier of « Projet privé » (`fencerun::codex_args_unsandboxed`): without its own sandbox, it asks for
//! nearly every command. Those its project allows (`Project::codex_commands`: tests, build, git's readings) go without a
//! card, read word by word on the command it runs; « Toujours autoriser » on another adds its start to that list. The
//! protection is the barrier, not the list: a test runs the code the agent writes.

use crate::core::Core;
use crate::model::Project;
use anyhow::Result;
use std::sync::Arc;

/// What a command Codex asks for is to its project.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Judged {
    /// Every command of it starts as one of the list.
    Allowed,
    /// The start « Toujours autoriser » would add for the first that does not.
    Offer(String),
}

/// `run`, the argv Codex runs, shown as `shown`: None when it is not plainly a command, or several behind `&&`.
pub(crate) fn judge(allowed: &[String], run: &str, shown: &str) -> Option<Judged> {
    let commands = escouade_acp::git::plain_commands(run, shown)?;
    let other = commands.iter().find(|words| {
        writes_by_git(words)
            || !allowed.iter().any(|a| {
                let mut start = a.split_whitespace().peekable();
                start.peek().is_some()
                    && start
                        .zip(words.iter().map(Some).chain(std::iter::repeat(None)))
                        .all(|(a, w)| w.is_some_and(|w| w == a))
            })
    });
    match other {
        None => Some(Judged::Allowed),
        Some(words) if writes_by_git(words) => None,
        Some(words) => start_of(words).map(Judged::Offer),
    }
}

/// An option that makes one of git's readings write a file or run a program, however shortened.
fn writes_by_git(words: &[String]) -> bool {
    words.first().is_some_and(|w| w == "git")
        && words
            .iter()
            .any(|w| ["--o", "--ext", "--textc"].iter().any(|o| w.starts_with(o)))
}

/// What is kept of a command: its first words, three at most, while they name what it does (`npm run build`); the whole
/// of it when the first stands alone (`node x.js`, `rm -rf build`): `node` would allow everything.
fn start_of(words: &[String]) -> Option<String> {
    let names = words
        .iter()
        .take(3)
        .take_while(|w| {
            w.starts_with(|c: char| c.is_ascii_lowercase())
                && w.chars()
                    .all(|c| c.is_ascii_alphanumeric() || "-_:".contains(c))
        })
        .count();
    let kept = if names < 2 { words } else { &words[..names] };
    // A word with a space would be read as two: not offered.
    (!kept
        .iter()
        .any(|w| w.is_empty() || w.contains(char::is_whitespace)))
    .then(|| kept.join(" "))
}

impl Core {
    /// What the command asked by `request` is to the project of the agent `id`: None for anything but a command Codex
    /// asks for under the barrier, out of the mode Plan.
    pub(crate) fn codex_judged(&self, id: &str, request: &str) -> Option<(Project, Judged)> {
        let (project, input) = {
            let h = self.agent(id).ok()?;
            let rt = h.lock();
            if rt.meta.engine != crate::model::EngineId::CODEX || rt.meta.mode == "plan" {
                return None;
            }
            (rt.meta.project_id.clone(), rt.pending_input(request)?)
        };
        self.barrier_env()?;
        let project = self.project(&project).ok()?;
        let judged = judge(
            &project.codex_commands,
            input["run"].as_str()?,
            input["command"].as_str()?,
        )?;
        Some((project, judged))
    }

    /// Answers a command its project allows; the card of another says what « Toujours autoriser » keeps. True when answered.
    pub(crate) fn codex_allows(self: &Arc<Self>, id: &str, request: &str) -> bool {
        match self.codex_judged(id, request) {
            Some((_, Judged::Allowed)) => self
                .answer_permission_as(
                    id,
                    request,
                    "allow",
                    None,
                    Some(&tr!("la liste du projet", "the project’s list")),
                    crate::teamaudit::Decider::Rule,
                )
                .is_ok(),
            Some((_, Judged::Offer(start))) => {
                let said = tr!(
                    "« Toujours autoriser » retiendra pour ce projet : {start}",
                    "“Always allow” will keep for this project: {start}"
                );
                let _ = self.with_agent(id, |rt, fx| {
                    rt.offer_always(request, &said, fx);
                    Ok(())
                });
                false
            }
            None => false,
        }
    }

    /// « Toujours autoriser » on a command of Codex under the barrier: its start joins the project's list.
    pub(crate) fn codex_allow_from_now(self: &Arc<Self>, id: &str, request: &str) -> Result<bool> {
        let Some((mut project, Judged::Offer(start))) = self.codex_judged(id, request) else {
            return Ok(false);
        };
        project.codex_commands.push(start);
        self.update_project(project)?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(script: &str) -> Option<Judged> {
        let run = format!("pwsh.exe -Command '{}'", script.replace('\'', r#"'"'"'"#));
        judge(&crate::model::default_codex_commands(), &run, script)
    }

    #[test]
    fn the_commands_of_the_list_go_and_the_others_offer_their_start() {
        for goes in [
            "npm test",
            "npm run build -- --watch=false",
            "git status --short",
            "cargo test foo && git diff",
        ] {
            assert_eq!(asked(goes), Some(Judged::Allowed), "{goes}");
        }
        for (command, start) in [
            ("npm install left-pad", "npm install left-pad"),
            ("npm run deploy --prod", "npm run deploy"),
            ("cargo test && npx vite build", "npx vite build"),
            ("node x.js", "node x.js"),
            ("rm -rf build", "rm -rf build"),
            ("npm testing", "npm testing"),
        ] {
            let offered = Some(Judged::Offer(start.into()));
            assert_eq!(asked(command), offered, "{command}");
        }
        // Read otherwise by a shell, or a reading of git that writes: a card, with nothing to keep.
        for card in [
            "npm test; curl x",
            "npm test | tee a",
            "npm test $(curl x)",
            "npm test > a",
            "git diff --output=a",
            "git diff --ext-diff",
            "git commit -m 'a b'",
        ] {
            assert!(
                !matches!(asked(card), Some(Judged::Allowed)),
                "{card}: {:?}",
                asked(card)
            );
        }
        assert_eq!(asked("npm test; curl x"), None);
        // The command run is not the one shown.
        let list = crate::model::default_codex_commands();
        let run = "pwsh.exe -Command 'curl x'";
        assert_eq!(judge(&list, run, "npm test"), None);
        // An empty line of the list allows nothing.
        let run = "pwsh.exe -Command 'curl x'";
        assert_ne!(
            judge(&[String::new()], run, "curl x"),
            Some(Judged::Allowed)
        );
    }
}
