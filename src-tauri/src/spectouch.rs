// « Ce qui change » (ESC-846, Docs B2, design/docs-etude-2-3/PROPOSITIONS.md § B): the pages of `.escouade/spec/` a
// ticket's work changes, read in its diff as code. The window shows them at the validation, each opening its diff.

use crate::core::Core;
use crate::git;
use anyhow::Result;
use serde::Serialize;
use std::path::Path;

/// The folder of the product's spec, in the project's repository.
pub(crate) const SPEC_DIR: &str = ".escouade/spec/";

/// The most changed lines a page brings for its excerpt.
const EXCERPT_MAX: usize = 5;

/// The longest line of an excerpt, in characters.
const LINE_MAX: usize = 160;

/// A page of the spec the ticket changes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpecTouch {
    /// From the repository's root (`.escouade/spec/a-distance/en-voiture.md`).
    pub path: String,
    pub added: u32,
    pub removed: u32,
    /// Its first changed lines, `+` or `-` first.
    pub excerpt: Vec<String>,
}

/// What the ticket's work changes of the spec: its pages, and their unified diff (what « Ce qui change » opens).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TicketSpec {
    pub pages: Vec<SpecTouch>,
    pub diff: String,
}

/// The pages of the spec in a unified diff, in its order, each once.
pub(crate) fn spec_pages(diff: &str) -> Vec<SpecTouch> {
    let mut pages: Vec<SpecTouch> = Vec::new();
    let mut in_hunk = false;
    for line in diff.lines() {
        if let Some(rest) = line.strip_prefix("diff --git ") {
            in_hunk = false;
            // `a/<old> b/<new>`: the new path (a rename's too).
            let path = rest.rsplit_once(" b/").map_or(rest, |(_, b)| b).to_string();
            pages.push(SpecTouch {
                path,
                added: 0,
                removed: 0,
                excerpt: Vec::new(),
            });
            continue;
        }
        let Some(page) = pages.last_mut() else {
            continue;
        };
        if line.starts_with("@@") {
            in_hunk = true;
            continue;
        }
        if !in_hunk {
            if let Some(to) = line.strip_prefix("+++ b/") {
                page.path = to.trim_end_matches('\t').to_string();
            }
            continue;
        }
        let sign = match line.as_bytes().first() {
            Some(b'+') => '+',
            Some(b'-') => '-',
            _ => continue,
        };
        if sign == '+' {
            page.added += 1;
        } else {
            page.removed += 1;
        }
        if page.excerpt.len() < EXCERPT_MAX {
            let text: String = line[1..].chars().take(LINE_MAX).collect();
            page.excerpt.push(format!("{sign} {}", text.trim_end()));
        }
    }
    pages.retain(|p| p.path.starts_with(SPEC_DIR) && p.path.ends_with(".md"));
    let mut seen = std::collections::HashSet::new();
    pages.retain(|p| seen.insert(p.path.clone()));
    pages
}

/// Where `head` left `target`, and `head`'s commit; none when a ref names no commit.
pub(crate) async fn fork_point(root: &str, head: &str, target: &str) -> Option<(String, String)> {
    let to = git::commit_of(root, head).await.ok()?;
    let base = git::commit_of(root, target).await.ok()?;
    let from = git::text(root, &["merge-base", &base, &to]).await.ok()?;
    (!from.is_empty()).then_some((from, to))
}

/// The spec's diff from the commit `from` to `to`, a commit, or the checkout `root` as it is (its new files too) when
/// none.
pub(crate) async fn spec_diff(root: &str, from: &str, to: Option<&str>) -> Result<String> {
    let mut args = vec!["diff", "--no-color", "--no-ext-diff", "-M", from];
    args.extend(to);
    args.extend(["--", SPEC_DIR]);
    let mut diff = git::read_diff(root, &args).await?;
    if to.is_none() {
        // The pages written and not added yet: git's diff leaves them out.
        let new: Vec<String> = git::status(root)
            .await?
            .entries
            .into_iter()
            .filter(|e| e.untracked && e.path.starts_with(SPEC_DIR))
            .map(|e| e.path)
            .collect();
        if !new.is_empty() {
            diff.push_str(&git::diff(root, &new).await?);
        }
    }
    Ok(diff)
}

impl Core {
    /// `ticket_spec`: the pages of the spec the ticket's work changes. In its agent's worktree while it is there, from
    /// where its branch left its target to the files as they are; else its branch; else, merged, its commit.
    pub async fn ticket_spec(&self, ticket_id: &str) -> Result<TicketSpec> {
        let ticket = self.ticket(ticket_id)?;
        let (project, root) = self.branch_repo(&ticket.project_id, None).await?;
        let worktree = ticket
            .agent_id
            .as_deref()
            .and_then(|a| self.agent(a).ok())
            .and_then(|h| h.lock().meta.worktree.clone())
            .filter(|w| !w.is_multi() && Path::new(&w.path).is_dir());
        let target = match ticket.target.trim() {
            t if !t.is_empty() => t.to_string(),
            _ => match &worktree {
                Some(w) if !w.base_branch.is_empty() => w.base_branch.clone(),
                _ => self.base_of(&project, &root).await,
            },
        };
        let branch = ticket.branch.trim();
        let diff = if let Some(w) = &worktree {
            match fork_point(&w.path, "HEAD", &target).await {
                Some((from, _)) => spec_diff(&w.path, &from, None).await?,
                None => String::new(),
            }
        } else if !branch.is_empty() && git::branch_exists(&root, branch).await {
            match fork_point(&root, branch, &target).await {
                Some((from, to)) => spec_diff(&root, &from, Some(&to)).await?,
                None => String::new(),
            }
        } else if let Some(c) = ticket
            .outcome_commit
            .as_deref()
            .filter(|c| !c.trim().is_empty())
        {
            match (
                git::commit_of(&root, c).await,
                git::commit_of(&root, &format!("{c}^")).await,
            ) {
                (Ok(to), Ok(from)) => spec_diff(&root, &from, Some(&to)).await?,
                _ => String::new(),
            }
        } else {
            String::new()
        };
        Ok(TicketSpec {
            pages: spec_pages(&diff),
            diff,
        })
    }
}

#[cfg(test)]
#[path = "spectouch_tests.rs"]
mod tests;
