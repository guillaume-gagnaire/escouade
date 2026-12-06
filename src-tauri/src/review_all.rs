//! « Tout garder » (LR-5, ESC-57, `docs/LIVE-REVIEW.md` § 4): every file of the turn the window listed kept whole, at
//! the hash it showed. A file the agent wrote since is left to review (its new blocks were never seen), and so is one
//! modified out of the agent's turn (nothing of it is the agent's to keep). Nothing changes on the disk.

use super::{valid_agent, Reviews, TurnView};
use anyhow::Result;
use serde::Serialize;
use std::collections::{BTreeSet, HashMap};

/// What « Tout garder » did.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct KeptAll {
    /// The files kept by it (those reviewed already are not counted).
    pub kept: usize,
    /// The files left to review: changed since the window read them, or modified out of the turn.
    pub left: Vec<String>,
    pub turn: TurnView,
}

impl Reviews {
    /// Keeps whole every file of `expected` (its path → the hash the window showed, `""` for a file not there) that is
    /// still that file: its blocks kept, a marked one kept whole. The others are left as they are, and listed.
    pub fn keep_all(&self, agent: &str, expected: &HashMap<String, String>) -> Result<KeptAll> {
        valid_agent(agent)?;
        let mut inner = self.inner.lock();
        let turn = self.load(&mut inner, agent);
        let (mut kept, mut left) = (0, Vec::new());
        for i in 0..turn.files.len() {
            let Some(want) = expected.get(&turn.files[i].path) else {
                continue;
            };
            let view = self.file_view(agent, &turn.files[i]);
            if super::is_reviewed(view.state) {
                continue;
            }
            if view.state == "outside" || view.hash.as_deref().unwrap_or("") != want {
                left.push(view.path);
                continue;
            }
            let f = &mut turn.files[i];
            if view.mark.is_some() {
                f.kept_whole = view.hash.clone();
            }
            let ids: BTreeSet<String> = view.blocks.iter().map(|b| b.id.clone()).collect();
            f.kept.retain(|k| ids.contains(k));
            for b in view.blocks.iter().filter(|b| b.state != "refused") {
                f.kept.insert(b.id.clone());
            }
            self.note_reviewed(agent, turn, i);
            kept += 1;
        }
        self.erase_if_reviewed(agent, turn);
        let snapshot = turn.clone();
        drop(inner);
        self.save(agent, &snapshot);
        Ok(KeptAll {
            kept,
            left,
            turn: self.turn_view(agent, &snapshot),
        })
    }
}
