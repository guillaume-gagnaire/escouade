//! The one migration of Docs B5 (ESC-848, `docs/DOCS-B5.md`): a project whose spec, decisions and documents lived where
//! the core no longer serves them finds them in its own `.escouade/`, the folder the agents, Ctrl K and « Ce qui change »
//! read.
//!
//! - **Where they lived**: on the team server (TS-9; this machine's copy of the journal, `team-docs/.escouade/` of
//!   Escouade's data, when the team's choice last read was `server`), else on a fixed docs branch
//!   (`Project::docs_branch`): the folder where git has it checked out (Escouade's own worktree, `docs/` of the
//!   project's data, or another), else its last commit, local or remote-tracking, read by git without fetching.
//! - **Where they go**: `.escouade/spec/`, `decisions/` and `documents/` of the project's folder
//!   (`docsbranch::base_of`), on whatever branch it has checked out, never committed: git shows them, the user commits.
//! - **It erases nothing**: a file is written only where the project has none. One the project has already, the same,
//!   is skipped; one it has otherwise, or that cannot be read or written, stays where it was, said in the journal. The
//!   source is never touched. Neither are the drafts a ticket's agent wrote for a fixed branch or the team
//!   (`ticket-docs/<key>/work`): poured at a validation before, they stay there, named in the journal.
//! - **Once**: its journal (`docs-migration.json` of the project's data) is its mark: a project that has one is not
//!   migrated again. A project with nothing to migrate gets one too.
//! - **Offline**: git reads only what the repository holds; nothing reads the network.

use std::path::{Component, Path, PathBuf};

use anyhow::Result;
use serde::{Deserialize, Serialize};

use crate::core::Core;
use crate::docs::{ROOT, SPEC};
use crate::model::Project;

/// The journal, in the project's folder of Escouade's data.
pub const JOURNAL: &str = "docs-migration.json";

/// The folders of `.escouade/` that move.
pub const MOVED: [&str; 3] = [SPEC, "decisions", "documents"];

/// The most files one source gives, and the deepest a path goes.
const MAX_FILES: usize = 20_000;
const MAX_DEPTH: usize = 12;

/// What the migration did of a project, kept as its mark.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Journal {
    /// When (RFC 3339).
    pub at: String,
    /// Where the docs came from: `team` (the copy of the team server's), `branch` (a fixed branch's folder), `commit`
    /// (a fixed branch's last commit) or `none`.
    pub source: String,
    /// The source, said for a human: a folder, or a branch.
    pub from: String,
    /// Into: the folder that holds the project's `.escouade/`.
    pub into: String,
    /// The files written, relative to `.escouade/` (`spec/produit/regles.md`).
    pub copied: Vec<String>,
    /// The files the project had already, the same.
    pub same: usize,
    /// What stayed where it was, and why.
    pub left: Vec<Left>,
}

/// A file, or a whole source, left where it was.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Left {
    /// Relative to `.escouade/`, or the folder or branch when it is all of it.
    pub path: String,
    pub why: String,
}

/// Where the docs of a project come from.
#[derive(Debug, Clone, PartialEq)]
pub enum Source {
    /// A folder that holds `.escouade/` (the team's copy, or a fixed branch checked out).
    Folder { kind: &'static str, dir: PathBuf },
    /// A fixed branch checked out nowhere: its last commit, by git (`refname`, in `repo`).
    Commit { repo: PathBuf, refname: String },
    /// Nothing to bring: why.
    Nothing(String),
}

/// A file of a source: its path relative to `.escouade/`, with `/`.
fn rel_ok(rel: &str) -> bool {
    let segs: Vec<&str> = rel.split('/').collect();
    !rel.is_empty()
        && segs.len() <= MAX_DEPTH
        && MOVED.contains(&segs[0])
        && segs.len() > 1
        && segs.iter().all(|s| {
            !s.is_empty()
                && *s != "."
                && *s != ".."
                && !s.ends_with(['.', ' '])
                && !s.chars().any(|c| {
                    c.is_control() || matches!(c, '\\' | ':' | '<' | '>' | '"' | '|' | '?' | '*')
                })
                && !crate::workflowfiles::reserved_stem(
                    &s.split('.')
                        .next()
                        .unwrap_or_default()
                        .trim_end()
                        .to_lowercase(),
                )
        })
        && Path::new(rel)
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
}

fn is_link(p: &Path) -> bool {
    std::fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_symlink())
}

/// The files of `.escouade/<moved>` under `dir`, relative to `.escouade/`, links left out (each said in `left`).
pub(crate) fn folder_files(dir: &Path, left: &mut Vec<Left>) -> Vec<String> {
    fn go(base: &Path, at: &Path, out: &mut Vec<String>, left: &mut Vec<Left>, depth: usize) {
        if depth > MAX_DEPTH || out.len() >= MAX_FILES {
            return;
        }
        let Ok(entries) = std::fs::read_dir(at) else {
            return;
        };
        let mut entries: Vec<_> = entries.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            let p = e.path();
            let rel = p
                .strip_prefix(base)
                .map(|r| r.to_string_lossy().replace('\\', "/"))
                .unwrap_or_default();
            let Ok(t) = e.file_type() else { continue };
            if t.is_symlink() {
                left.push(Left {
                    path: rel,
                    why: "a link: never followed".into(),
                });
            } else if t.is_dir() {
                go(base, &p, out, left, depth + 1);
            } else if t.is_file() {
                out.push(rel);
            }
        }
    }
    let base = dir.join(ROOT);
    let mut out = Vec::new();
    if is_link(&base) {
        left.push(Left {
            path: base.display().to_string(),
            why: "a link: never followed".into(),
        });
        return out;
    }
    for sub in MOVED {
        let d = base.join(sub);
        if is_link(&d) {
            left.push(Left {
                path: sub.into(),
                why: "a link: never followed".into(),
            });
        } else if d.is_dir() {
            go(&base, &d, &mut out, left, 1);
        }
    }
    out
}

/// The files of `.escouade/<moved>` in the commit `refname`, relative to `.escouade/`.
async fn commit_files(repo: &str, refname: &str) -> Result<Vec<String>> {
    let mut args = vec!["ls-tree", "-r", "-z", "--name-only", refname, "--"];
    let paths: Vec<String> = MOVED.iter().map(|m| format!("{ROOT}/{m}")).collect();
    args.extend(paths.iter().map(String::as_str));
    let out = crate::git::run(repo, &args).await?;
    Ok(out
        .split(|b| *b == 0)
        .filter(|p| !p.is_empty())
        .filter_map(|p| std::str::from_utf8(p).ok())
        .filter_map(|p| p.strip_prefix(&format!("{ROOT}/")))
        .take(MAX_FILES)
        .map(str::to_string)
        .collect())
}

/// Writes `bytes` at `rel` of `into`'s `.escouade/` when it has no such file: `Ok(true)` written, `Ok(false)` the same
/// there already, `Err` with why it stays where it was.
fn put(into: &Path, rel: &str, bytes: &[u8]) -> std::result::Result<bool, String> {
    if !rel_ok(rel) {
        return Err("not a path of the docs".into());
    }
    let base = into.join(ROOT);
    let target = base.join(rel);
    // No link on the way, the target's own folders included.
    let mut at = base.clone();
    if is_link(&at) {
        return Err("`.escouade` of the project is a link".into());
    }
    for seg in rel.split('/') {
        at.push(seg);
        if is_link(&at) {
            return Err("a link on the way in the project".into());
        }
    }
    if let Some(why) = target.parent().and_then(crate::workflowfiles::unsafe_dir) {
        return Err(why);
    }
    match std::fs::read(&target) {
        Ok(have) if have == bytes => return Ok(false),
        Ok(_) => return Err("the project has this file already, otherwise: left as it is".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("the project's file can't be read: {e}")),
    }
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    // Never over a file that came meanwhile.
    use std::io::Write;
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&target)
        .map_err(|e| e.to_string())?;
    f.write_all(bytes).map_err(|e| e.to_string())?;
    Ok(true)
}

/// Brings the files of `source` into `into`'s `.escouade/`, said in `j`.
pub async fn bring(source: &Source, into: &Path, j: &mut Journal) {
    j.into = into.display().to_string();
    match source {
        Source::Nothing(why) => {
            j.source = "none".into();
            j.from = why.clone();
        }
        Source::Folder { kind, dir } => {
            j.source = (*kind).into();
            j.from = dir.display().to_string();
            for rel in folder_files(dir, &mut j.left) {
                let file = dir.join(ROOT).join(&rel);
                let got = std::fs::read(&file).map_err(|e| format!("not read: {e}"));
                match got.and_then(|b| put(into, &rel, &b)) {
                    Ok(true) => j.copied.push(rel),
                    Ok(false) => j.same += 1,
                    Err(why) => j.left.push(Left { path: rel, why }),
                }
            }
        }
        Source::Commit { repo, refname } => {
            j.source = "commit".into();
            j.from = refname.clone();
            let repo_s = repo.to_string_lossy().to_string();
            let files = match commit_files(&repo_s, refname).await {
                Ok(f) => f,
                Err(e) => {
                    j.left.push(Left {
                        path: refname.clone(),
                        why: format!("git can't list it: {e:#}"),
                    });
                    return;
                }
            };
            for rel in files {
                let spec = format!("{refname}:{ROOT}/{rel}");
                let got = crate::git::run(&repo_s, &["cat-file", "blob", &spec])
                    .await
                    .map_err(|e| format!("not read by git: {e:#}"));
                match got.and_then(|b| put(into, &rel, &b)) {
                    Ok(true) => j.copied.push(rel),
                    Ok(false) => j.same += 1,
                    Err(why) => j.left.push(Left { path: rel, why }),
                }
            }
        }
    }
}

fn same_dir(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

impl Core {
    /// Where the docs of `project` lived before ESC-848 (the module's doc).
    pub(crate) async fn docs_source(&self, project: &Project) -> Source {
        let into = crate::docsbranch::base_of(project);
        // On the team server: this machine's copy, as last read.
        if !project.private
            && project.team.is_some()
            && self.team_docs_manifest(&project.id).place.as_deref() == Some("server")
        {
            let dir = self.team_docs_root(&project.id);
            return Source::Folder { kind: "team", dir };
        }
        let branch = project.docs_branch.trim().to_string();
        if branch.is_empty() {
            return Source::Nothing("the docs were in the project's folder".into());
        }
        let repo = into.to_string_lossy().to_string();
        if let Ok(Some(at)) = crate::git::checkout_of(&repo, &branch).await {
            let at = PathBuf::from(at);
            if same_dir(&at, &into) {
                return Source::Nothing(format!(
                    "the docs branch “{branch}” is the one checked out in the project's folder"
                ));
            }
            if at.is_dir() {
                return Source::Folder {
                    kind: "branch",
                    dir: at,
                };
            }
        }
        // Escouade's own worktree, its folder there though git forgot it.
        let own = self.docs_worktrees(&project.id);
        if let Ok(entries) = std::fs::read_dir(&own) {
            for e in entries.flatten() {
                let p = e.path();
                if p.join(ROOT).is_dir()
                    && crate::git::current_branch(&p.to_string_lossy()).await == branch
                {
                    return Source::Folder {
                        kind: "branch",
                        dir: p,
                    };
                }
            }
        }
        for refname in [
            format!("refs/heads/{branch}"),
            format!("refs/remotes/origin/{branch}"),
        ] {
            if crate::git::ref_exists(&repo, &refname).await {
                return Source::Commit {
                    repo: into.clone(),
                    refname,
                };
            }
        }
        Source::Nothing(format!(
            "the docs branch “{branch}” is in neither the repository nor its remote-tracking branches"
        ))
    }

    /// The migration of one project, once (the module's doc): None when it was done already.
    pub(crate) async fn docs_migrate(&self, project_id: &str) -> Result<Option<Journal>> {
        let mark = self.data.project_files(project_id).join(JOURNAL);
        if mark.exists() {
            return Ok(None);
        }
        let project = self.project(project_id)?;
        let into = crate::docsbranch::base_of(&project);
        let mut j = Journal {
            at: chrono::Local::now().to_rfc3339(),
            ..Journal::default()
        };
        if into.is_dir() {
            let source = self.docs_source(&project).await;
            bring(&source, &into, &mut j).await;
        } else {
            j.source = "none".into();
            j.from = "the project's folder is not there".into();
        }
        // The drafts of the tickets, never poured: named, left where they are.
        let drafts = self.data.project_files(project_id).join("ticket-docs");
        if let Ok(entries) = std::fs::read_dir(&drafts) {
            for e in entries.flatten() {
                if e.path().join("work").is_dir() {
                    j.left.push(Left {
                        path: e.path().join("work").display().to_string(),
                        why: format!(
                            "the draft of ticket {} for its docs, never poured: left there",
                            e.file_name().to_string_lossy()
                        ),
                    });
                }
            }
        }
        if let Some(dir) = mark.parent() {
            std::fs::create_dir_all(dir)?;
        }
        crate::paths::write_atomic(&mark, &serde_json::to_vec_pretty(&j)?)?;
        if !j.copied.is_empty() || !j.left.is_empty() {
            log::info!(
                "docs of {project_id} migrated from {} ({}): {} copied, {} the same, {} left (see {})",
                j.source,
                j.from,
                j.copied.len(),
                j.same,
                j.left.len(),
                mark.display()
            );
        }
        Ok(Some(j))
    }

    /// The migration of every project not migrated yet, at the start.
    pub(crate) async fn docs_migrate_all(&self) {
        let ids: Vec<String> = self.projects.read().iter().map(|p| p.id.clone()).collect();
        for id in ids {
            if let Err(err) = self.docs_migrate(&id).await {
                log::warn!("docs of {id}: not migrated: {err:#}");
            }
        }
    }
}
