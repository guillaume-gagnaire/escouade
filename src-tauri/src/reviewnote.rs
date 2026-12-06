//! The note a refusal of the live review sends the agent (LR-4, ESC-56, `docs/LIVE-REVIEW.md` § 3.2, 3.3): written in
//! the language of the texts for the agent, as coming from the user; it names the file, the lines, an excerpt and the
//! reason. The refusals of a file the window held together go in one note. « Annuler », once the note went, says what is
//! back on the disk. The window holds the note in the agent's outbox (modifiable, cancellable) and sends it as a message
//! (`review_send`), never an interruption: its item in the conversation carries `origin: "review"` and what the
//! conversation's line says of it (`ReviewMeta`).

use crate::i18n::Lang;
use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// What a part of a note says.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NoteKind {
    /// A block undone.
    #[default]
    Block,
    /// The whole file back to its start (a new file deleted).
    File,
    /// What a refusal undid, put back after the note went.
    PutBack,
}

/// A refusal the note tells, as the window saw it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct NotePart {
    pub kind: NoteKind,
    /// The lines of the block in the file the agent left (from 1); `to < from`: it wrote none there (lines removed).
    pub from: usize,
    pub to: usize,
    /// What the block took out and what it wrote (their first line is the excerpt).
    pub old: String,
    pub new: String,
    pub reason: String,
    /// For `File`: the file was new, it is deleted.
    pub created: bool,
}

/// What the conversation's line says of a note (the item's `review`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewMeta {
    pub file: String,
    /// "blocks", "file" or "putBack".
    pub kind: String,
    /// The blocks it tells.
    pub count: usize,
    pub reasons: Vec<String>,
    #[serde(default)]
    pub created: bool,
}

impl ReviewMeta {
    pub fn of(file: &str, parts: &[NotePart]) -> Self {
        let kind = if parts.iter().any(|p| p.kind == NoteKind::File) {
            "file"
        } else if parts.iter().all(|p| p.kind == NoteKind::PutBack) {
            "putBack"
        } else {
            "blocks"
        };
        ReviewMeta {
            file: file.to_string(),
            kind: kind.into(),
            count: parts.len(),
            reasons: parts
                .iter()
                .map(|p| p.reason.trim().to_string())
                .filter(|r| !r.is_empty())
                .collect(),
            created: parts.iter().any(|p| p.kind == NoteKind::File && p.created),
        }
    }
}

/// The characters an excerpt keeps at most.
const EXCERPT: usize = 48;

/// The first line of `text` that says something, trimmed, cut short (« … » when there is more), its backquotes made
/// quotes (it goes between backquotes).
pub fn excerpt(text: &str) -> String {
    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    let Some(first) = lines.next() else {
        return String::new();
    };
    let first = first.replace('`', "'");
    if first.chars().count() > EXCERPT {
        return format!("{}…", first.chars().take(EXCERPT).collect::<String>());
    }
    if lines.next().is_some() {
        format!("{first} …")
    } else {
        first
    }
}

fn lines(lang: Lang, p: &NotePart) -> String {
    let (l, ls) = match lang {
        Lang::Fr => ("l.", "l."),
        Lang::En => ("line", "lines"),
    };
    if p.to <= p.from {
        format!("{l} {}", p.from.max(1))
    } else {
        format!("{ls} {}-{}", p.from, p.to)
    }
}

/// « (`old` → `new`) », or the addition or the removal alone.
fn change(lang: Lang, p: &NotePart) -> String {
    let (old, new) = (excerpt(&p.old), excerpt(&p.new));
    match (old.is_empty(), new.is_empty()) {
        (true, true) => String::new(),
        (true, false) => tr_in!(lang, " (ajout de `{new}`)", " (added `{new}`)"),
        (false, true) => tr_in!(lang, " (retrait de `{old}`)", " (removed `{old}`)"),
        (false, false) => format!(" (`{old}` → `{new}`)"),
    }
}

fn reason(lang: Lang, p: &NotePart) -> String {
    let r = p.reason.trim();
    if r.is_empty() {
        return String::new();
    }
    tr_in!(lang, " Raison : « {r} »", " Reason: “{r}”")
}

/// The note to the agent of the refusals `parts` of `file`.
pub fn note(lang: Lang, file: &str, parts: &[NotePart]) -> String {
    let head = tr_in!(lang, "Relecture de l'utilisateur :", "The user's review:");
    if let Some(p) = parts.iter().find(|p| p.kind == NoteKind::File) {
        let did = if p.created {
            tr_in!(
                lang,
                "j'ai supprimé `{file}`, que tu avais créé pendant ce tour.",
                "I deleted `{file}`, which you created during this turn."
            )
        } else {
            tr_in!(
                lang,
                "j'ai remis `{file}` tel qu'il était au début de ton tour.",
                "I put `{file}` back as it was at the start of your turn."
            )
        };
        let then = if p.created {
            tr_in!(
                lang,
                "Ne le recrée pas sans me le demander.",
                "Don't create it again without asking me."
            )
        } else {
            tr_in!(
                lang,
                "Relis-le avant d'y revenir, et ne refais pas ce changement sans me le demander.",
                "Read it again before you go back to it, and don't make that change again without asking me."
            )
        };
        let r = reason(lang, p);
        return format!("{head} {did}{r} {then}");
    }
    if parts.iter().all(|p| p.kind == NoteKind::PutBack) && !parts.is_empty() {
        let at = parts
            .iter()
            .map(|p| lines(lang, p))
            .collect::<Vec<_>>()
            .join(", ");
        return tr_in!(
            lang,
            "{head} j'ai annulé mon refus, ton changement de `{file}`, {at}, est de nouveau sur le disque. Oublie ma note précédente sur ce bloc.",
            "{head} I took my refusal back, your change of `{file}`, {at}, is on the disk again. Forget my previous note about it."
        );
    }
    let blocks: Vec<&NotePart> = parts.iter().filter(|p| p.kind == NoteKind::Block).collect();
    if let [p] = blocks.as_slice() {
        let (at, c) = (lines(lang, p), change(lang, p));
        let r = reason(lang, p);
        let end = tr_in!(
            lang,
            "Le fichier sur le disque n'a plus ce bloc ; relis-le avant d'y revenir, et n'y remets pas ce bloc sans me le demander.",
            "The file on the disk no longer has that block; read it again before you go back to it, and don't put that block back without asking me."
        );
        let did = tr_in!(
            lang,
            "j'ai défait ton changement de `{file}`, {at}{c}.",
            "I undid your change of `{file}`, {at}{c}."
        );
        return format!("{head} {did}{r} {end}");
    }
    let n = blocks.len();
    let did = tr_in!(
        lang,
        "j'ai défait {n} de tes changements de `{file}` :",
        "I undid {n} of your changes of `{file}`:"
    );
    let list: String = blocks
        .iter()
        .map(|p| {
            let (at, c, r) = (lines(lang, p), change(lang, p), reason(lang, p));
            format!(
                "\n- {at}{c}{}",
                if r.is_empty() {
                    String::new()
                } else {
                    format!(".{r}")
                }
            )
        })
        .collect();
    let end = tr_in!(
        lang,
        "Le fichier sur le disque n'a plus ces blocs ; relis-le avant d'y revenir, et n'y remets pas ces blocs sans me le demander.",
        "The file on the disk no longer has those blocks; read it again before you go back to it, and don't put those blocks back without asking me."
    );
    format!("{head} {did}{list}\n{end}")
}

impl crate::core::Core {
    /// The note of a review sent to the agent `id` as a message (never an interruption: its harness reads it as it reads
    /// a message during a turn), its item marked `origin: "review"` with `meta` for the conversation's line.
    pub async fn send_review(
        self: &Arc<Self>,
        id: &str,
        text: String,
        meta: ReviewMeta,
    ) -> Result<()> {
        if text.trim().is_empty() {
            bail!(tr!("La note est vide.", "The note is empty."));
        }
        self.agent(id)?.lock().review_meta = Some(meta);
        let sent = self
            .send(
                id,
                None,
                text,
                Vec::new(),
                Vec::new(),
                false,
                false,
                Some("review"),
            )
            .await;
        // Not delivered: nothing kept for the next message.
        self.agent(id)?.lock().review_meta = None;
        sent
    }
}
