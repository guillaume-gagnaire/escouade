//! La relecture en direct, avant écriture (LR-3, ESC-55; `docs/LIVE-REVIEW.md` § 3.1, decision LR7): what a request to
//! edit would write, file by file (the file now ↔ the content proposed), its blocks, and the answer when the user leaves
//! some blocks out.
//!
//! - **The content proposed**, from the request: Claude Code's `Write` (its `content`), `Edit` (its `old_string` replaced
//!   in the file), `MultiEdit` (its `edits`, one after the other); Codex's patch, every file of it (`changes`, given by
//!   its plugin with the card); a harness's diff (ACP: the whole new text) or the hunks of its card (Copilot CLI,
//!   OpenCode) applied to the file.
//! - **The blocks** are those of the review (`review::blocks`): a run of changed lines, its id the hash of what it
//!   changes.
//! - **Claude Code** takes the input changed (`updatedInput`): `Write` gets the content without the blocks left out,
//!   `Edit` its `new_string` made again, `MultiEdit` its `edits` removed (each edit whose blocks are all left out) or
//!   made again from the diff. A note then tells it which blocks were left out, and why.
//! - **The others** answer yes or no to the whole request: refused, with a message that says what to keep
//!   (`redo_message`).

use crate::i18n::Lang;
use crate::review::{self, lines};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap};

/// What a request carries besides its tool and input, kept with it while it waits (`agent::PendingReq`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Asked {
    /// The hunks of its card (`structuredPatch`): Copilot CLI, OpenCode, Codex's first file.
    pub hunks: Option<Value>,
    /// The write an ACP harness would make: its file, the text before (None: a new file) and after.
    pub diff: Option<(String, Option<String>, String)>,
}

/// A file a request would write: as it is now (empty when new), and as it would be.
#[derive(Debug, Clone, PartialEq)]
pub struct FileChange {
    /// As the request names it (absolute, as a rule).
    pub path: String,
    pub current: String,
    pub proposed: String,
    /// The file is not there yet.
    pub created: bool,
    /// The request deletes it.
    pub deleted: bool,
}

/// A block of a file proposed, as the editor shows it.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ProposedBlock {
    pub id: String,
    /// Its first line in the file now (from 1; with `oldLines` 0, the line it comes before).
    pub old_start: usize,
    pub old_lines: usize,
    /// Its first line in the content proposed (from 1; with `newLines` 0, the line it comes before).
    pub new_start: usize,
    pub new_lines: usize,
    /// Its lines, signed `-` and `+`, without their ends.
    pub lines: Vec<String>,
}

/// The blocks of `current → proposed`.
pub fn blocks_of(current: &str, proposed: &str) -> Vec<ProposedBlock> {
    let (a, b) = (lines(current), lines(proposed));
    review::blocks(&a, &b)
        .into_iter()
        .map(|(c, id, shown)| ProposedBlock {
            id,
            old_start: c.old + 1,
            old_lines: c.old_len,
            new_start: c.new + 1,
            new_lines: c.new_len,
            lines: shown,
        })
        .collect()
}

/// `current` with the blocks of `current → proposed` written, but those of `dropped` (their ids), left as they are.
pub fn without(current: &str, proposed: &str, dropped: &BTreeSet<String>) -> String {
    let (a, b) = (lines(current), lines(proposed));
    let mut out = String::with_capacity(proposed.len().max(current.len()));
    let mut at = 0usize;
    for (c, id, _) in review::blocks(&a, &b) {
        for l in &a[at..c.old] {
            out.push_str(l);
        }
        let side = if dropped.contains(&id) {
            &a[c.old..c.old + c.old_len]
        } else {
            &b[c.new..c.new + c.new_len]
        };
        for l in side {
            out.push_str(l);
        }
        at = c.old + c.old_len;
    }
    for l in &a[at.min(a.len())..] {
        out.push_str(l);
    }
    out
}

/// The text the patch `hunks` (`structuredPatch`: `oldStart`, `newStart`, lines signed ` `, `-`, `+`, `\`) makes of
/// `before`: each hunk's old side found nearest its `oldStart`, put as its new side. None when one is not there.
pub fn apply(before: &str, hunks: &[Value]) -> Option<String> {
    // `review::unapply` undoes a patch: the same patch, its sides swapped, does it.
    let swapped: Vec<Value> = hunks
        .iter()
        .map(|h| {
            let lines: Vec<Value> = h["lines"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|l| {
                    let s = l.as_str().unwrap_or_default();
                    json!(match s.chars().next() {
                        Some('+') => format!("-{}", &s[1..]),
                        Some('-') => format!("+{}", &s[1..]),
                        _ => s.to_string(),
                    })
                })
                .collect();
            json!({ "oldStart": h["newStart"], "newStart": h["oldStart"], "lines": lines })
        })
        .collect();
    review::unapply(before, &swapped)
}

/// `text` with `old` replaced by `new` (all of them with `all`); None when `old` is not there (or empty).
fn replaced(text: &str, old: &str, new: &str, all: bool) -> Option<String> {
    if old.is_empty() || !text.contains(old) {
        return None;
    }
    Some(if all {
        text.replace(old, new)
    } else {
        text.replacen(old, new, 1)
    })
}

/// The edits of a `MultiEdit` applied to `text`, one after the other; None when one does not apply.
fn edited(text: &str, edits: &[Value]) -> Option<String> {
    edits.iter().try_fold(text.to_string(), |t, e| {
        replaced(
            &t,
            e["old_string"].as_str()?,
            e["new_string"].as_str()?,
            e["replace_all"] == true,
        )
    })
}

/// The path a request writes, as its input names it.
fn path_in(input: &Value) -> Option<String> {
    ["file_path", "filePath", "notebook_path", "path", "fileName"]
        .iter()
        .find_map(|k| input[*k].as_str())
        .filter(|p| !p.is_empty())
        .map(str::to_string)
}

/// What the request `tool` with `input` (and what came with it, `asked`) would write, file by file, `read` giving a
/// file's text now (None: not there). None: not a write the editor can show (a command, a notebook, a binary file…).
pub fn changes(
    tool: &str,
    input: &Value,
    asked: &Asked,
    read: &dyn Fn(&str) -> Option<String>,
) -> Option<Vec<FileChange>> {
    let file = |path: String, now: Option<String>, proposed: String, deleted: bool| FileChange {
        path,
        created: now.is_none(),
        current: now.unwrap_or_default(),
        proposed,
        deleted,
    };
    // Codex: every file of its patch, as its plugin gives them.
    if let Some(all) = input["changes"].as_array().filter(|a| !a.is_empty()) {
        let mut out = Vec::new();
        for c in all {
            let path = c["path"].as_str()?.to_string();
            let diff = c["diff"].as_str().unwrap_or_default();
            let now = read(&path);
            out.push(match c["kind"]["type"].as_str() {
                Some("add") => file(path, now, diff.to_string(), false),
                Some("delete") => file(path, now, String::new(), true),
                _ => {
                    let before = now.clone().unwrap_or_default();
                    let hunks = escouade_plugin_protocol::engine::hunks_of(diff);
                    let after = apply(&before, hunks.as_array()?)?;
                    file(path, now, after, false)
                }
            });
        }
        return Some(out);
    }
    if let Some((path, old, new)) = &asked.diff {
        let now = read(path).or_else(|| old.clone());
        return Some(vec![file(path.clone(), now, new.clone(), false)]);
    }
    let path = path_in(input)?;
    let now = read(&path);
    let before = now.clone().unwrap_or_default();
    let proposed = match tool {
        "Write" if input["content"].is_string() => input["content"].as_str()?.to_string(),
        "Edit" if input["old_string"].is_string() => replaced(
            &before,
            input["old_string"].as_str()?,
            input["new_string"].as_str()?,
            input["replace_all"] == true,
        )?,
        "MultiEdit" if input["edits"].is_array() => edited(&before, input["edits"].as_array()?)?,
        _ => {
            let hunks = asked.hunks.as_ref()?.as_array()?;
            if hunks.is_empty() {
                return None;
            }
            apply(&before, hunks)?
        }
    };
    Some(vec![file(path, now, proposed, false)])
}

/// Whether Claude Code's `tool` with `input` can be answered with blocks left out (its input made again), on `current`:
/// `Write`, `Edit` (but one that replaces several places at once), `MultiEdit`.
pub fn takes_part(tool: &str, input: &Value, current: &str) -> bool {
    match tool {
        "Write" | "MultiEdit" => true,
        "Edit" => {
            let old = input["old_string"].as_str().unwrap_or_default();
            input["replace_all"] != true || old.is_empty() || current.matches(old).count() <= 1
        }
        _ => false,
    }
}

/// Claude Code's input of `tool` made again so that it writes `current → proposed` without the blocks `dropped`. None
/// when it cannot be (the caller refuses then, saying what to keep).
pub fn recalculated(
    tool: &str,
    input: &Value,
    current: &str,
    proposed: &str,
    dropped: &BTreeSet<String>,
) -> Option<Value> {
    let target = without(current, proposed, dropped);
    if target == current {
        return None;
    }
    let mut out = input.clone();
    match tool {
        "Write" => {
            out["content"] = json!(target);
            Some(out)
        }
        "Edit" => {
            let old = input["old_string"].as_str()?;
            if !takes_part(tool, input, current) {
                return None;
            }
            let s = current.find(old)?;
            let (prefix, suffix) = (&current[..s], &current[s + old.len()..]);
            if target.len() < prefix.len() + suffix.len()
                || !target.starts_with(prefix)
                || !target.ends_with(suffix)
            {
                return None;
            }
            let new = &target[prefix.len()..target.len() - suffix.len()];
            out["new_string"] = json!(new);
            (replaced(current, old, new, false)? == target).then_some(out)
        }
        "MultiEdit" => {
            let edits = input["edits"].as_array()?;
            if let Some(kept) = edits_left(current, edits, dropped) {
                if edited(current, &kept).as_deref() == Some(target.as_str()) {
                    out["edits"] = json!(kept);
                    return Some(out);
                }
            }
            let made = edits_for(current, &target)?;
            (edited(current, &made).as_deref() == Some(target.as_str())).then(|| {
                out["edits"] = json!(made);
                out
            })
        }
        _ => None,
    }
}

/// The edits of a `MultiEdit` that are kept: each edit whose blocks (alone, on `current`) are all left out goes; None
/// when an edit has blocks both kept and left out.
fn edits_left(current: &str, edits: &[Value], dropped: &BTreeSet<String>) -> Option<Vec<Value>> {
    let mut kept = Vec::new();
    for e in edits {
        let alone = edited(current, std::slice::from_ref(e))?;
        let ids: Vec<String> = blocks_of(current, &alone)
            .into_iter()
            .map(|b| b.id)
            .collect();
        let out = ids.iter().filter(|i| dropped.contains(*i)).count();
        if out == 0 {
            kept.push(e.clone());
        } else if out < ids.len() {
            return None;
        }
    }
    Some(kept)
}

/// Edits that make `current` into `target`, one by changed run of lines, from the top, each with as many lines around
/// it as make it found once in the text it applies to.
fn edits_for(current: &str, target: &str) -> Option<Vec<Value>> {
    let (a, b) = (lines(current), lines(target));
    let mut text: Vec<String> = a.iter().map(|l| l.to_string()).collect();
    let mut shift: isize = 0;
    let mut out = Vec::new();
    for c in review::diff(&a, &b) {
        let start = (c.old as isize + shift) as usize;
        let end = start + c.old_len;
        let written: String = b[c.new..c.new + c.new_len].concat();
        let joined = text.concat();
        let mut found = None;
        for k in 0..=text.len() {
            let (from, to) = (start.saturating_sub(k), (end + k).min(text.len()));
            let old: String = text[from..to].concat();
            if !old.is_empty() && joined.matches(old.as_str()).count() == 1 {
                found = Some((from, to, old));
                break;
            }
            if from == 0 && to == text.len() {
                break;
            }
        }
        let (from, to, old) = found?;
        let new = format!(
            "{}{}{}",
            text[from..start].concat(),
            written,
            text[end..to].concat()
        );
        out.push(json!({ "old_string": old, "new_string": new }));
        let put: Vec<String> = b[c.new..c.new + c.new_len]
            .iter()
            .map(|l| l.to_string())
            .collect();
        text.splice(start..end, put);
        shift += c.new_len as isize - c.old_len as isize;
    }
    Some(out)
}

/// A block left out, as the agent is told it: its file, its lines in the content it proposed, its first line.
#[derive(Debug, Clone, PartialEq)]
pub struct Dropped {
    pub path: String,
    pub block: ProposedBlock,
}

fn where_of(d: &Dropped) -> String {
    let b = &d.block;
    let (from, n) = if b.new_lines > 0 {
        (b.new_start, b.new_lines)
    } else {
        (b.old_start, b.old_lines.max(1))
    };
    if n <= 1 {
        format!("{from}")
    } else {
        format!("{from}-{}", from + n - 1)
    }
}

/// Its first changed line, cut, to say which block it is.
fn gist(d: &Dropped) -> String {
    let first = d
        .block
        .lines
        .iter()
        .find(|l| l.starts_with('+'))
        .or_else(|| d.block.lines.first())
        .map(|l| l[1..].trim())
        .unwrap_or_default();
    let mut s: String = first.chars().take(60).collect();
    if first.chars().count() > 60 {
        s.push('…');
    }
    s
}

/// The blocks left out, file by file, in words: « le bloc l. 22-25 de `a.ts` (`const x = …`) ».
fn listed(lang: Lang, dropped: &[Dropped], rel: &dyn Fn(&str) -> String) -> String {
    let mut by_file: Vec<(String, Vec<&Dropped>)> = Vec::new();
    for d in dropped {
        match by_file.iter_mut().find(|(p, _)| *p == d.path) {
            Some((_, v)) => v.push(d),
            None => by_file.push((d.path.clone(), vec![d])),
        }
    }
    by_file
        .iter()
        .map(|(path, ds)| {
            let file = rel(path);
            let parts: Vec<String> = ds
                .iter()
                .map(|d| {
                    let at = where_of(d);
                    let g = gist(d);
                    if g.is_empty() {
                        tr_in!(lang, "l. {at}", "l. {at}")
                    } else {
                        tr_in!(lang, "l. {at} (`{g}`)", "l. {at} (`{g}`)")
                    }
                })
                .collect();
            let n = ds.len();
            let parts = parts.join(", ");
            if n == 1 {
                tr_in!(
                    lang,
                    "le bloc {parts} de `{file}`",
                    "the block {parts} of `{file}`"
                )
            } else {
                tr_in!(
                    lang,
                    "les blocs {parts} de `{file}`",
                    "the blocks {parts} of `{file}`"
                )
            }
        })
        .collect::<Vec<_>>()
        .join(tr_in!(lang, " et ", " and ").as_str())
}

fn because(lang: Lang, reason: Option<&str>) -> String {
    match reason.map(str::trim).filter(|r| !r.is_empty()) {
        Some(r) => tr_in!(lang, " Raison : « {r} ».", " Reason: “{r}”."),
        None => String::new(),
    }
}

/// What a harness that answers the whole request only is told (Codex, OpenCode, Copilot CLI, ACP): refused, do it again
/// without those blocks, keep the rest.
pub fn redo_message(
    lang: Lang,
    dropped: &[Dropped],
    reason: Option<&str>,
    rel: &dyn Fn(&str) -> String,
) -> String {
    let what = listed(lang, dropped, rel);
    let why = because(lang, reason);
    tr_in!(
        lang,
        "Relecture : refais cette modification sans {what}, et garde tout le reste tel que tu l'as proposé.{why}",
        "Review: make this change again without {what}, and keep all the rest as you proposed it.{why}"
    )
}

/// The note Claude Code gets after its change was accepted with blocks left out.
pub fn kept_note(
    lang: Lang,
    dropped: &[Dropped],
    reason: Option<&str>,
    rel: &dyn Fn(&str) -> String,
) -> String {
    let what = listed(lang, dropped, rel);
    let why = because(lang, reason);
    tr_in!(
        lang,
        "Relecture : j'ai accepté ta modification sans {what} : ce bloc n'est pas écrit, le reste l'est.{why} N'y remets pas ce bloc sans me le demander.",
        "Review: I accepted your change without {what}: that block is not written, the rest is.{why} Do not put it back without asking me."
    )
}

/// The blocks `ids` of each file (`path` → ids) as `Dropped`, in the order of the files and of their blocks; an id no
/// block has is an error (the proposal changed since the client read it).
pub fn dropped_of(
    files: &[FileChange],
    ids: &HashMap<String, BTreeSet<String>>,
) -> Result<Vec<Dropped>, String> {
    let mut out = Vec::new();
    let mut found = 0usize;
    for f in files {
        let Some(want) = ids.get(&f.path) else {
            continue;
        };
        for b in blocks_of(&f.current, &f.proposed) {
            if want.contains(&b.id) {
                found += 1;
                out.push(Dropped {
                    path: f.path.clone(),
                    block: b,
                });
            }
        }
    }
    let asked: usize = ids.values().map(BTreeSet::len).sum();
    if found < asked {
        return Err("block".into());
    }
    Ok(out)
}

/// A request to edit as the editor shows it (`review_proposal`).
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct View {
    /// The request: the same as the conversation's card (`answer_permission`, `answer_edit`).
    pub request: String,
    pub tool: String,
    /// Blocks left out are left out of what is written (Claude Code); else the request is refused, the agent told what
    /// to keep.
    pub partial: bool,
    pub files: Vec<FileView>,
}

/// A file of a request to edit: as it is, as it would be, and the blocks between.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FileView {
    /// Relative to the agent's folder, with `/` (absolute when outside it).
    pub path: String,
    /// In the agent's folder (the editor can open it).
    pub inside: bool,
    pub created: bool,
    pub deleted: bool,
    pub current: String,
    pub proposed: String,
    pub blocks: Vec<ProposedBlock>,
}
