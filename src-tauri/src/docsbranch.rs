//! Where the spec of a project lives: `.escouade/` of the folder where the caller works (ESC-256, ESC-848).
//!
//! An agent reads and writes in its own folder (the worktree of its ticket), so a ticket's spec changes go in its branch
//! and merge with its code; the window, and a client outside Escouade, work on the project's folder.
//!
//! Before ESC-848 (Docs B5, `docs/DOCS-B5.md`) the docs could live on a fixed branch (`Project::docs_branch`, its own
//! worktree under Escouade's data) or on the team server (TS-9). Neither is served any more: `docsmigrate` copies them
//! once into the project's `.escouade/`, and `Project::docs_branch` is read by it alone.

use std::path::{Path, PathBuf};

use anyhow::Result;

use crate::core::Core;
use crate::docs::Space;
use crate::i18n::Lang;
use crate::model::Project;

/// The folder that holds a project's `.escouade/` for the files shared with the team: its
/// folder, or its first repository's when it has several (as the shared tickets, ESC-169).
pub fn base_of(project: &Project) -> PathBuf {
    let root = Path::new(&project.path);
    match project.repos.first() {
        Some(first) if !first.is_empty() => root.join(first),
        _ => root.to_path_buf(),
    }
}

impl Core {
    /// What an agent launched on `project` is told when it has a spec (ESC-278): None otherwise. Whatever its Docs,
    /// in the app or in the project (ESC-844): the spec is the repository's, its line names no tool of theirs.
    pub(crate) async fn docs_follow(&self, project: &Project, lang: Lang) -> Option<String> {
        self.docs_space(&project.id, None)
            .await
            .ok()?
            .follow_rule(lang)
    }

    /// Where Escouade made the worktree of a project's fixed docs branch, before ESC-848: read by the migration alone.
    pub(crate) fn docs_worktrees(&self, project_id: &str) -> PathBuf {
        self.data.project_files(project_id).join("docs")
    }

    /// The spec of `project` as `agent` (the id of an agent of Escouade, or None for the window and Claude outside
    /// Escouade) sees it: `.escouade/` of the folder it works in.
    pub async fn docs_space(&self, project_id: &str, agent: Option<&str>) -> Result<Space> {
        let project = self.project(project_id)?;
        let mut space = Space::new(self.docs_current(&project, agent));
        space.facts = Some((self.facts.emitter(), project_id.to_string()));
        Ok(space)
    }

    /// The key of the ticket agent `agent_id` works on in this project (in progress or to test): a page it writes
    /// names it (ESC-263).
    pub(crate) fn ticket_key_of_agent(&self, project_id: &str, agent_id: &str) -> Option<String> {
        self.tickets
            .read()
            .iter()
            .find(|t| {
                t.agent_id.as_deref() == Some(agent_id)
                    && t.project_id == project_id
                    && matches!(
                        t.column,
                        crate::model::Column::Doing | crate::model::Column::Review
                    )
            })
            .map(|t| t.key.clone())
    }

    /// The folder the branch checked out where the caller works holds: the agent's own (a worktree
    /// of its ticket) when it works in this project, else the project's.
    fn docs_current(&self, project: &Project, agent: Option<&str>) -> PathBuf {
        let own = agent
            .and_then(|id| self.agent(id).ok())
            .map(|h| {
                let m = h.lock().meta.clone();
                (m.project_id, m.cwd)
            })
            .filter(|(pid, cwd)| *pid == project.id && !cwd.is_empty() && Path::new(cwd).is_dir())
            .map(|(_, cwd)| PathBuf::from(cwd));
        let Some(cwd) = own else {
            return base_of(project);
        };
        // A project of several repositories: the first one's, as its folder.
        match project.repos.first() {
            Some(first) if !first.is_empty() && cwd.join(first).is_dir() => cwd.join(first),
            _ => cwd,
        }
    }
}
