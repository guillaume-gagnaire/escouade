//! A request to edit read in the editor before it writes (LR-3, ESC-55; `docs/LIVE-REVIEW.md` § 3.1): the content it
//! proposes, and its answer with blocks left out, the same request as the conversation's card.

use super::*;
use crate::proposal::{self, FileChange};
use std::collections::{BTreeSet, HashMap};

/// Past that size, a file is not shown before it is written (`review::MAX_BYTES`): its card answers it.
const MAX_SHOWN: u64 = crate::review::MAX_BYTES as u64;

/// What the agent is told of a refusal by its harness already (its plugin carries the message): Claude Code (the result
/// of its tool), Codex (`turn/steer`), OpenCode (`reject` + `message`), Copilot CLI (`feedback`), Vibe and Gemini (the
/// turn cut, the word sent once it ends). Any other is sent the message after the answer, which waits for the end of
/// its turn (an ACP harness: `reject_once` carries none).
fn carries_refusal(engine: EngineId) -> bool {
    [
        EngineId::CLAUDE,
        EngineId::CODEX,
        EngineId::OPENCODE,
        EngineId::COPILOT,
        EngineId::VIBE,
        EngineId::GEMINI,
    ]
    .contains(&engine)
}

/// What the agent is told once its request to edit is answered with blocks left out (`AgentRt::answer_edit`).
#[derive(Debug, Clone, PartialEq)]
pub enum EditTold {
    /// Allowed whole: nothing more.
    Nothing,
    /// Allowed without them (Claude Code): the note, to send as a message (queued during its turn).
    Note(String),
    /// Refused, the message said by its harness with the refusal.
    Refused,
    /// Refused, the message to send after (its harness carries none with a refusal).
    RefusedThenSay(String),
}

/// The file `path` of a request names, as the agent's source reads it (relative to its folder `cwd`): None for a path to
/// another machine (`safe_origin`), which Windows would join with the user's credentials as soon as the request shows,
/// unless it is in the agent's folder, itself on a share.
fn proposal_path(cwd: &str, path: &str) -> Option<std::path::PathBuf> {
    use std::path::{Component, Path};
    let p = Path::new(path);
    if !escouade_base::paths::safe_origin(path.trim())
        && !(p.starts_with(cwd) && p.components().all(|c| c != Component::ParentDir))
    {
        return None;
    }
    Some(if p.is_absolute() {
        p.to_path_buf()
    } else {
        Path::new(cwd).join(p)
    })
}

impl AgentRt {
    /// The file `path` of a request as the agent's source reads it (a path relative to its folder made absolute); None
    /// when it is not there; Err when it cannot be shown (too large, not text).
    fn read_for_proposal(&self, path: &str) -> Result<Option<String>, ()> {
        let p = proposal_path(&self.meta.cwd, path).ok_or(())?;
        match std::fs::metadata(&p) {
            Err(_) => Ok(None),
            Ok(m) if m.len() > MAX_SHOWN => Err(()),
            Ok(_) => std::fs::read(&p)
                .ok()
                .and_then(|b| String::from_utf8(b).ok())
                .map(Some)
                .ok_or(()),
        }
    }

    /// The files the waiting request `p` would write; None when it is not a write the editor shows.
    fn proposed_files(&self, p: &PendingReq) -> Option<Vec<FileChange>> {
        if p.view.kind != "permission" {
            return None;
        }
        let unshowable = std::cell::Cell::new(false);
        let read = |path: &str| match self.read_for_proposal(path) {
            Ok(t) => t,
            Err(()) => {
                unshowable.set(true);
                None
            }
        };
        let files = proposal::changes(&p.view.tool, &p.input, &p.asked, &read)?;
        if unshowable.get() || files.is_empty() {
            return None;
        }
        // Too large a proposal (a whole file written of 2 MB) is the card's.
        if files
            .iter()
            .any(|f| f.proposed.len() > crate::review::MAX_BYTES)
        {
            return None;
        }
        Some(files)
    }

    /// A path as the agent's source names it: relative to its folder, with `/` (absolute when it is outside).
    fn rel_in_source(&self, path: &str) -> String {
        crate::review::rel_of(&self.meta.cwd, path).unwrap_or_else(|| path.replace('\\', "/"))
    }

    /// Whether Claude Code can take the request `p` with blocks left out (its input made again).
    fn takes_part(&self, p: &PendingReq, files: &[FileChange]) -> bool {
        self.meta.engine == EngineId::CLAUDE
            && files.len() == 1
            && !files[0].deleted
            && proposal::takes_part(&p.view.tool, &p.input, &files[0].current)
    }

    /// The first request to edit that waits, as the editor shows it: its files now and proposed, and their blocks.
    pub fn proposal(&self) -> Option<proposal::View> {
        self.pending.iter().find_map(|p| {
            let files = self.proposed_files(p)?;
            Some(proposal::View {
                request: p.item_id.clone(),
                tool: p.view.tool.clone(),
                partial: self.takes_part(p, &files),
                files: files
                    .into_iter()
                    .map(|f| proposal::FileView {
                        path: self.rel_in_source(&f.path),
                        inside: crate::review::rel_of(&self.meta.cwd, &f.path).is_some(),
                        created: f.created,
                        deleted: f.deleted,
                        blocks: proposal::blocks_of(&f.current, &f.proposed),
                        current: f.current,
                        proposed: f.proposed,
                    })
                    .collect(),
            })
        })
    }

    /// The request to edit `request_id` answered from the editor: allowed, but the blocks `dropped` (by file, as the
    /// proposal names it, then their ids) left out, `reason` why. Claude Code is allowed with its input made again, and
    /// told which blocks are not written (`EditTold::Note`); the others are refused, told what to keep. Nothing left
    /// out: allowed whole.
    pub fn answer_edit(
        &mut self,
        request_id: &str,
        dropped: HashMap<String, BTreeSet<String>>,
        reason: Option<String>,
        takes_auto: bool,
        fx: &mut Effects,
    ) -> Result<EditTold> {
        let dropped: HashMap<String, BTreeSet<String>> = dropped
            .into_iter()
            .filter(|(_, ids)| !ids.is_empty())
            .collect();
        if dropped.is_empty() {
            self.answer_permission_in(request_id, "allow", None, None, takes_auto, fx)?;
            return Ok(EditTold::Nothing);
        }
        let Some(i) = self.pending.iter().position(|p| p.item_id == request_id) else {
            bail!(if self.was_answered(request_id) {
                already_answered()
            } else {
                tr!("demande introuvable", "request not found")
            });
        };
        let files = self.proposed_files(&self.pending[i]).ok_or_else(|| {
            anyhow!(tr!(
                "demande sans fichier à écrire",
                "a request without a file to write"
            ))
        })?;
        // The proposal's names (relative to the source) back to the request's.
        let mut by_path: HashMap<String, BTreeSet<String>> = HashMap::new();
        for (name, ids) in dropped {
            let f = files
                .iter()
                .find(|f| self.rel_in_source(&f.path) == name || f.path == name)
                .ok_or_else(|| anyhow!(changed_since()))?;
            by_path.entry(f.path.clone()).or_default().extend(ids);
        }
        let left_out =
            proposal::dropped_of(&files, &by_path).map_err(|_| anyhow!(changed_since()))?;
        let lang = i18n::claude();
        let reason = reason.filter(|r| !r.trim().is_empty());
        let rel = |p: &str| self.rel_in_source(p);
        let made = if self.takes_part(&self.pending[i], &files) {
            let f = &files[0];
            proposal::recalculated(
                &self.pending[i].view.tool,
                &self.pending[i].input,
                &f.current,
                &f.proposed,
                &by_path.get(&f.path).cloned().unwrap_or_default(),
            )
        } else {
            None
        };
        let n = left_out.len();
        match made {
            Some(input) => {
                let note = proposal::kept_note(lang, &left_out, reason.as_deref(), &rel);
                self.pending[i].input = input;
                self.answer_permission_in(request_id, "allow", None, None, takes_auto, fx)?;
                self.patch(request_id, json!({ "dropped": n, "note": note }), fx);
                Ok(EditTold::Note(note))
            }
            None => {
                let message = proposal::redo_message(lang, &left_out, reason.as_deref(), &rel);
                self.answer_permission_in(
                    request_id,
                    "deny",
                    Some(message.clone()),
                    None,
                    takes_auto,
                    fx,
                )?;
                self.patch(request_id, json!({ "dropped": n, "redo": true }), fx);
                Ok(if carries_refusal(self.meta.engine) {
                    EditTold::Refused
                } else {
                    EditTold::RefusedThenSay(message)
                })
            }
        }
    }
}

fn changed_since() -> String {
    tr!(
        "la demande a changé depuis : relis-la",
        "the request changed since: read it again"
    )
}

#[cfg(test)]
mod tests {
    use super::proposal_path;
    use std::path::Path;

    #[test]
    fn a_request_on_another_machine_is_never_read_for_its_proposal() {
        let cwd = if cfg!(windows) { "C:/w" } else { "/w" };
        for path in [
            r"\\server\share\a.rs",
            "//server/share/a.rs",
            r"\\?\UNC\server\share\a.rs",
            r"\??\UNC\server\share\a.rs",
        ] {
            assert_eq!(proposal_path(cwd, path), None, "{path}");
        }
        assert_eq!(
            proposal_path(cwd, "src/a.rs"),
            Some(Path::new(cwd).join("src/a.rs"))
        );
        let elsewhere = if cfg!(windows) {
            "D:/z/a.rs"
        } else {
            "/z/a.rs"
        };
        assert_eq!(proposal_path(cwd, elsewhere), Some(elsewhere.into()));
        // A project kept on a share: its own files are read there, never another share's.
        if cfg!(windows) {
            let share = r"\\nas\projects\p";
            let mine = r"\\nas\projects\p\src\a.rs";
            assert_eq!(proposal_path(share, mine), Some(mine.into()));
            assert_eq!(
                proposal_path(share, "src/a.rs"),
                Some(Path::new(share).join("src/a.rs"))
            );
            assert_eq!(proposal_path(share, r"\\nas\projects\p\..\q\a.rs"), None);
            assert_eq!(proposal_path(share, r"\\other\share\a.rs"), None);
        }
    }
}
