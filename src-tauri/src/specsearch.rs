//! The spec and the decisions in Ctrl+K (ESC-845, Docs B3): the pages of `.escouade/spec/` found
//! by their title and their text, the decisions of `.escouade/decisions/` by their number (« 5 »,
//! « #5 »), their title and their text. Read from the project's folder, as the editor shows it:
//! no agent, no network, and nothing of the Docs space (it works with `Feature::Docs` off, and
//! stays when the Docs core goes, B5). The files are kept folded in memory, read again only when
//! their size or their date changes: a search over a real repository (138 pages, 474 decisions)
//! takes a few milliseconds.

use crate::convsearch::{fold, locate, snippet};
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::SystemTime;

/// The folders searched, under the project's folder.
pub const SPEC_DIR: &str = ".escouade/spec";
pub const DECISIONS_DIR: &str = ".escouade/decisions";
/// The results a search gives at most, of each kind.
pub const MAX_HITS: usize = 30;
/// The most a file is read of: a page longer than this is not one of the spec's.
const MAX_FILE: u64 = 2 * 1024 * 1024;
/// The most files a folder is read of, and how deep.
const MAX_FILES: usize = 5000;
const MAX_DEPTH: usize = 6;

#[derive(Serialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum SpecKind {
    Page,
    Decision,
}

/// A page or a decision that matches.
#[derive(Serialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct SpecHit {
    pub kind: SpecKind,
    /// Its file, from the project's folder, with `/`: what the editor opens.
    pub path: String,
    pub title: String,
    /// A decision's number (none for a page, or a proposal without one).
    pub number: Option<u32>,
    /// The line found, cleared of its Markdown marks, around the match.
    pub snippet: String,
    /// Where the match is in `snippet`, in UTF-16 units; empty when the title alone matched.
    pub mark: [usize; 2],
    /// The line of the file the snippet comes from (1-based): where the reading opens.
    pub line: u32,
}

#[derive(Serialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct SpecFound {
    /// The best first: a decision asked by its number, then the titles, then the texts.
    pub hits: Vec<SpecHit>,
    /// More pages or decisions match than `MAX_HITS` of each.
    pub capped: bool,
}

/// A file as it is searched.
struct SpecDoc {
    kind: SpecKind,
    path: String,
    title: String,
    number: Option<u32>,
    /// The lines after the front matter: their number in the file (1-based) and their text, its
    /// Markdown marks cleared.
    lines: Vec<(u32, String)>,
    folded_title: String,
    /// The title and every line, folded, one space apart.
    folded: String,
}

struct SpecEntry {
    stamp: (u64, Option<SystemTime>),
    doc: SpecDoc,
}

type SpecCorpus = HashMap<String, SpecEntry>;

fn cache() -> &'static Mutex<HashMap<PathBuf, SpecCorpus>> {
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, SpecCorpus>>> = OnceLock::new();
    CACHE.get_or_init(Default::default)
}

/// Searches the spec and the decisions of the project in `root` for `text`.
pub fn search(root: &Path, text: &str) -> SpecFound {
    let query = text.trim();
    if query.is_empty() {
        return SpecFound::default();
    }
    let mut all = cache().lock().unwrap_or_else(|e| e.into_inner());
    let corpus = all.entry(root.to_path_buf()).or_default();
    refresh(root, corpus);
    let docs: Vec<&SpecDoc> = corpus.values().map(|e| &e.doc).collect();
    find(&docs, query)
}

/// The corpus made to match the folders: new and changed files read, gone ones dropped.
fn refresh(root: &Path, corpus: &mut SpecCorpus) {
    let mut seen = Vec::new();
    for (kind, dir) in [
        (SpecKind::Page, SPEC_DIR),
        (SpecKind::Decision, DECISIONS_DIR),
    ] {
        let mut files = Vec::new();
        walk(&root.join(dir), 0, &mut files);
        for (path, stamp) in files {
            let Ok(rel) = path.strip_prefix(root) else {
                continue;
            };
            let rel = rel.to_string_lossy().replace('\\', "/");
            seen.push(rel.clone());
            if corpus.get(&rel).is_some_and(|e| e.stamp == stamp) {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else {
                corpus.remove(&rel);
                continue;
            };
            let doc = read(kind, &rel, &text);
            corpus.insert(rel, SpecEntry { stamp, doc });
        }
    }
    if corpus.len() != seen.len() {
        let seen: std::collections::HashSet<_> = seen.into_iter().collect();
        corpus.retain(|k, _| seen.contains(k));
    }
}

/// The Markdown files under `dir`, with their size and date; never through a link.
fn walk(dir: &Path, depth: usize, out: &mut Vec<(PathBuf, (u64, Option<SystemTime>))>) {
    if depth > MAX_DEPTH {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if out.len() >= MAX_FILES {
            return;
        }
        let Ok(ty) = entry.file_type() else { continue };
        let path = entry.path();
        if ty.is_symlink() {
            continue;
        }
        if ty.is_dir() {
            walk(&path, depth + 1, out);
        } else if ty.is_file()
            && path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("md"))
        {
            let Ok(meta) = entry.metadata() else { continue };
            if meta.len() > MAX_FILE {
                continue;
            }
            out.push((path, (meta.len(), meta.modified().ok())));
        }
    }
}

/// A file read as it is searched: its front matter's title and number, its lines.
pub(crate) fn read_doc(
    kind: SpecKind,
    rel: &str,
    text: &str,
) -> (String, Option<u32>, Vec<(u32, String)>) {
    let mut title = String::new();
    let mut number = None;
    let mut lines = Vec::new();
    let mut all = text.lines().enumerate();
    let mut front = false;
    if text.starts_with("---") {
        all.next();
        front = true;
    }
    for (i, line) in all {
        if front {
            if line.trim_end() == "---" {
                front = false;
                continue;
            }
            if let Some((key, value)) = line.split_once(':') {
                let value = value.trim();
                let value = if value.starts_with('"') {
                    serde_json::from_str::<String>(value)
                        .unwrap_or_else(|_| value.trim_matches('"').to_string())
                } else {
                    value.to_string()
                };
                match key.trim() {
                    "title" => title = value,
                    "number" => number = value.parse().ok(),
                    _ => {}
                }
            }
            continue;
        }
        let clean = clear(line);
        if !clean.is_empty() {
            lines.push((i as u32 + 1, clean));
        }
    }
    if title.is_empty() {
        title = text
            .lines()
            .find_map(|l| l.strip_prefix("# "))
            .map(clear)
            .unwrap_or_else(|| {
                rel.rsplit('/')
                    .next()
                    .unwrap_or(rel)
                    .trim_end_matches(".md")
                    .to_string()
            });
    }
    if kind == SpecKind::Page {
        number = None;
    }
    (title, number, lines)
}

fn read(kind: SpecKind, rel: &str, text: &str) -> SpecDoc {
    let (title, number, lines) = read_doc(kind, rel, text);
    let folded_title = fold(&title);
    let mut folded = folded_title.clone();
    for (_, l) in &lines {
        folded.push(' ');
        folded.push_str(&fold(l));
    }
    SpecDoc {
        kind,
        path: rel.to_string(),
        title,
        number,
        lines,
        folded_title,
        folded,
    }
}

/// A line of Markdown as it is read: its heading, quote and list marks, its bold and its code
/// ticks taken away.
pub(crate) fn clear(line: &str) -> String {
    let mut s = line.trim();
    loop {
        let before = s;
        s = s.trim_start_matches('#').trim_start();
        s = s.strip_prefix('>').map_or(s, str::trim_start);
        for mark in ["- ", "* ", "+ "] {
            s = s.strip_prefix(mark).unwrap_or(s);
        }
        if let Some(dot) = s.find(". ") {
            if dot > 0 && dot <= 3 && s[..dot].bytes().all(|b| b.is_ascii_digit()) {
                s = &s[dot + 2..];
            }
        }
        if s == before {
            break;
        }
    }
    if s.chars()
        .all(|c| matches!(c, '-' | '*' | '_' | '|' | ':' | ' '))
    {
        return String::new();
    }
    s.replace("**", "").replace("__", "").replace('`', "")
}

/// The number a query asks for: « 5 », « #5 », « n° 5 », « décision 5 ».
pub(crate) fn number_of(query: &str) -> Option<u32> {
    let q = fold(query);
    let q = q.trim();
    let rest = ["decision", "n°", "no", "#"]
        .iter()
        .find_map(|p| q.strip_prefix(p))
        .unwrap_or(q)
        .trim_start_matches(['#', ' ', '.', '°']);
    if rest.is_empty() || rest.len() > 6 || !rest.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    rest.parse().ok()
}

/// The pages and the decisions of `docs` that match `query`, the best first.
fn find(docs: &[&SpecDoc], query: &str) -> SpecFound {
    let mut found = SpecFound::default();
    if let Some(n) = number_of(query) {
        // A number asks for its decision, and for nothing else: every other page holds some digits.
        // Without that decision, the number is searched as a word.
        if let Some(d) = docs
            .iter()
            .find(|d| d.kind == SpecKind::Decision && d.number == Some(n))
        {
            found.hits.push(first_lines(d));
            return found;
        }
    }
    let phrase = fold(query).trim().to_string();
    let words: Vec<&str> = phrase.split(' ').filter(|w| !w.is_empty()).collect();
    if words.is_empty() {
        return found;
    }
    let mut scored: Vec<(u32, &SpecDoc)> = docs
        .iter()
        .filter(|d| words.iter().all(|w| d.folded.contains(w)))
        .filter(|d| !found.hits.iter().any(|h| h.path == d.path))
        .map(|d| {
            let mut score = 0;
            if d.folded_title.contains(&phrase) {
                score += 100;
            }
            if words.iter().all(|w| d.folded_title.contains(w)) {
                score += 50;
            }
            score += 5 * words.iter().filter(|w| d.folded_title.contains(*w)).count() as u32;
            if words.len() > 1 && d.folded.contains(&phrase) {
                score += 20;
            }
            (score, *d)
        })
        .collect();
    // Equal, the newest decisions and the pages in their order.
    scored.sort_by(|(a, x), (b, y)| {
        b.cmp(a)
            .then_with(|| y.number.cmp(&x.number))
            .then_with(|| x.path.cmp(&y.path))
    });
    let mut counts = [0usize; 2];
    for (_, d) in scored {
        let k = d.kind as usize;
        if counts[k] >= MAX_HITS {
            found.capped = true;
            continue;
        }
        counts[k] += 1;
        found.hits.push(best_line(d, &phrase, &words));
    }
    found
}

/// The hit of `doc` at the line that holds the phrase, else the most words; at its first lines
/// when only its title matched.
fn best_line(doc: &SpecDoc, phrase: &str, words: &[&str]) -> SpecHit {
    let mut best: Option<(usize, usize)> = None;
    for (i, (_, line)) in doc.lines.iter().enumerate() {
        let folded = fold(line);
        let score = if folded.contains(phrase) {
            1000
        } else {
            words.iter().filter(|w| folded.contains(*w)).count()
        };
        if score > 0 && best.is_none_or(|(s, _)| score > s) {
            best = Some((score, i));
            if score == 1000 {
                break;
            }
        }
    }
    let Some((score, i)) = best else {
        return first_lines(doc);
    };
    let (line, text) = &doc.lines[i];
    let needle = if score == 1000 {
        phrase
    } else {
        // The longest word of the line: the one that says the most.
        let folded = fold(text);
        words
            .iter()
            .filter(|w| folded.contains(*w))
            .max_by_key(|w| w.len())
            .copied()
            .unwrap_or(phrase)
    };
    let (snippet, mark) = match locate(text, needle) {
        Some((start, end)) => snippet("", text, start, end),
        None => snippet("", text, 0, 0),
    };
    hit(doc, snippet, mark, *line)
}

/// The hit of `doc` at its first line of text (a decision at its « Décision »), nothing marked.
fn first_lines(doc: &SpecDoc) -> SpecHit {
    let start = if doc.kind == SpecKind::Decision {
        doc.lines
            .iter()
            .position(|(_, l)| matches!(fold(l).as_str(), "decision" | "decision:"))
            .map_or(0, |i| i + 1)
    } else {
        0
    };
    // The title is not shown twice.
    let folded_title = &doc.folded_title;
    let at = doc.lines[start.min(doc.lines.len())..]
        .iter()
        .find(|(_, l)| fold(l) != *folded_title)
        .or(doc.lines.first());
    match at {
        Some((line, text)) => {
            let (s, _) = snippet("", text, 0, 0);
            hit(doc, s, [0, 0], *line)
        }
        None => hit(doc, String::new(), [0, 0], 1),
    }
}

fn hit(doc: &SpecDoc, snippet: String, mark: [usize; 2], line: u32) -> SpecHit {
    SpecHit {
        kind: doc.kind,
        path: doc.path.clone(),
        title: doc.title.clone(),
        number: doc.number,
        snippet,
        mark,
        line,
    }
}

#[cfg(test)]
pub(crate) fn forget(root: &Path) {
    cache().lock().unwrap().remove(root);
}
