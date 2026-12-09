//! The product's spec, in the repository (ESC-256, ESC-848): `.escouade/spec/<subject>/<page>.md` of the folder where
//! the caller works, a Markdown page with a header (title, subject, sources, linked tickets and decisions, when it was
//! last compared to the code), as plain files the team shares by git (Escouade itself never commits nor pushes them).
//! The agents read and keep it (ESC-844, `docs/SPEC-AGENTS.md`) by the spec's tools or as files; Ctrl K searches it
//! (`specsearch`) and « Ce qui change » shows a ticket's changes of it (`spectouch`).
//!
//! `.escouade/decisions/` (the register of the decisions) and `.escouade/documents/` (the files the team dropped)
//! stay in the repository as they are: since Docs B5 (ESC-848, `docs/DOCS-B5.md`) the core neither writes nor serves
//! them, Ctrl K still reads the decisions.
//!
//! `Space` is the files of one folder, without the core: every path it reads or writes goes through `Space::dir` /
//! `Space::file`, which refuse a link on the way and anything that leaves the project (`workflowfiles::unsafe_dir`, as
//! the shared tickets do). The core finds the space (`Core::docs_space`): the folder the caller works in.
//!
//! The headers are one `key: value` per line, a value being JSON (a string, a list, a number),
//! which YAML reads: they read back as they were written (`front_write` / `front_read`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anyhow::{bail, Result};
use serde::Serialize;

use crate::workflowfiles::{reserved_stem, unsafe_dir};

// The data of the spec and the decisions, in `escouade-model` (docs/CRATES.md): what the agents and the tickets keep.
pub use escouade_model::docs::{line_delta, slug, Gap, Page, Ref};

pub const ROOT: &str = ".escouade";
pub const SPEC: &str = "spec";

/// The deepest a page's path goes (`subject/sub-subject/page`).
const MAX_DEPTH: usize = 4;
/// The deepest a document's folder goes.
const MAX_FOLDER_DEPTH: usize = 6;
/// A text page, a decision: the most Escouade reads of one file.
pub(crate) const MAX_TEXT: u64 = 2 * 1024 * 1024;
/// The most files a folder is listed with.
const MAX_FILES: usize = 5000;

// ---------- names ----------

/// A page's path as it is kept: `subject/page`, each segment a `slug`, a trailing `.md` dropped.
/// None when it is no path (empty, absolute, `..`, a drive, too deep, a name Windows keeps).
pub fn page_path(rel: &str) -> Option<String> {
    let rel = rel.trim();
    let rel = rel.strip_suffix(".md").unwrap_or(rel);
    if rel.is_empty() || rel.contains(['\\', ':']) || rel.starts_with('/') {
        return None;
    }
    let mut out = Vec::new();
    for seg in rel.split('/') {
        if seg == "." || seg == ".." {
            return None;
        }
        let s = slug(seg);
        if s.is_empty() || reserved_stem(&s) {
            return None;
        }
        out.push(s);
    }
    (out.len() <= MAX_DEPTH).then(|| out.join("/"))
}

/// A file under `.escouade/<sub>` whose path was judged before any reading or writing of the disk (SR3-01): the
/// only path `Space::raw_read`, `raw_write` and `raw_remove` take. Relative, `/` between its segments, none of
/// them empty, `.` or `..`, absolute, a drive or a share, and nothing in it that Windows reads as a way elsewhere.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocFile(String);

impl DocFile {
    /// A path found under the folder (listed by `md_files`), or one of Escouade's own names.
    pub fn of(rel: &str) -> Result<DocFile> {
        let segs: Vec<&str> = rel.split('/').collect();
        let ok = !rel.is_empty()
            && segs.len() <= MAX_FOLDER_DEPTH + 2
            && segs.iter().all(|s| {
                !s.is_empty()
                    && !s.starts_with("..")
                    && *s != "."
                    && !s.ends_with(['.', ' '])
                    && !s.chars().any(|c| {
                        c.is_control()
                            || matches!(c, '\\' | ':' | '<' | '>' | '"' | '|' | '?' | '*')
                    })
            });
        if !ok {
            return Err(crate::paths::outside(rel));
        }
        Ok(DocFile(rel.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

// ---------- headers ----------

fn front_value<T: Serialize + ?Sized>(v: &T) -> String {
    serde_json::to_string(v).unwrap_or_else(|_| "null".into())
}

/// `---`, a `key: value` line each, `---`, a blank line, the body.
fn front_write(lines: &[(&str, String)], body: &str) -> String {
    let mut out = String::from("---\n");
    for (k, v) in lines {
        out.push_str(&format!("{k}: {v}\n"));
    }
    out.push_str("---\n");
    let body = body.trim_end_matches(['\n', '\r']);
    if !body.is_empty() {
        out.push('\n');
        out.push_str(body);
        out.push('\n');
    }
    out
}

/// A file's header and body. None when it has no header.
fn front_read(text: &str) -> Option<(HashMap<String, serde_json::Value>, String)> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut lines = text.split_inclusive('\n');
    if lines.next()?.trim_end() != "---" {
        return None;
    }
    let mut head = HashMap::new();
    let mut used = 4;
    let mut closed = false;
    for l in lines {
        used += l.len();
        if l.trim_end() == "---" {
            closed = true;
            break;
        }
        if let Some((k, v)) = l.split_once(':') {
            let v = v.trim();
            let value = serde_json::from_str(v)
                .unwrap_or_else(|_| serde_json::Value::String(v.trim_matches(['"', '\'']).into()));
            head.insert(k.trim().to_string(), value);
        }
    }
    if !closed {
        return None;
    }
    let body = text.get(used..).unwrap_or_default();
    let body = body.strip_prefix('\n').unwrap_or(body);
    Some((head, body.trim_end_matches(['\n', '\r']).to_string()))
}

fn str_of(h: &HashMap<String, serde_json::Value>, k: &str) -> String {
    match h.get(k) {
        Some(serde_json::Value::String(s)) => s.clone(),
        Some(serde_json::Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

fn strs_of(h: &HashMap<String, serde_json::Value>, k: &str) -> Vec<String> {
    match h.get(k) {
        Some(serde_json::Value::Array(items)) => items
            .iter()
            .filter_map(|i| match i {
                serde_json::Value::String(s) => Some(s.clone()),
                serde_json::Value::Number(n) => Some(n.to_string()),
                _ => None,
            })
            .collect(),
        Some(serde_json::Value::String(s)) if !s.is_empty() => vec![s.clone()],
        _ => Vec::new(),
    }
}

fn refs_of(h: &HashMap<String, serde_json::Value>, k: &str) -> Vec<Ref> {
    strs_of(h, k).iter().filter_map(|s| Ref::of(s)).collect()
}

// ---------- the specification ----------

pub fn page_write(p: &Page) -> String {
    let compared = if p.compared.is_empty() {
        "null".to_string()
    } else {
        front_value(&p.compared)
    };
    let mut lines = vec![
        ("title", front_value(&p.title)),
        ("subject", front_value(&p.subject)),
        ("sources", front_value(&p.sources)),
        ("tickets", front_value(&p.tickets)),
        ("decisions", front_value(&p.decisions)),
        ("compared", compared),
    ];
    // Written only when set: a page without them reads as it always did.
    if !p.gaps.is_empty() {
        lines.push(("gaps", front_value(&p.gaps)));
    }
    if p.draft {
        lines.push(("draft", "true".into()));
    }
    if p.order > 0 {
        lines.push(("order", p.order.to_string()));
    }
    front_write(&lines, &p.body)
}

/// A page from its file's text. A file without a header (written by hand) is a page too: its
/// title is its first `# ` heading, else its name; its subject its folder.
pub fn page_read(path: &str, text: &str) -> Page {
    let subject_of = |path: &str| {
        path.split('/')
            .next()
            .filter(|_| path.contains('/'))
            .unwrap_or("general")
            .to_string()
    };
    let name = path.rsplit('/').next().unwrap_or(path).to_string();
    match front_read(text) {
        Some((h, body)) => {
            let title = Some(str_of(&h, "title"))
                .filter(|t| !t.is_empty())
                .unwrap_or_else(|| heading(&body).unwrap_or(name));
            let subject = Some(str_of(&h, "subject"))
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| subject_of(path));
            Page {
                path: path.into(),
                title,
                subject,
                sources: strs_of(&h, "sources"),
                tickets: strs_of(&h, "tickets"),
                decisions: refs_of(&h, "decisions"),
                compared: str_of(&h, "compared"),
                gaps: h
                    .get("gaps")
                    .and_then(|v| serde_json::from_value::<Vec<Gap>>(v.clone()).ok())
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|g| !g.text.trim().is_empty())
                    .collect(),
                draft: matches!(h.get("draft"), Some(serde_json::Value::Bool(true))),
                order: h
                    .get("order")
                    .and_then(|v| v.as_u64())
                    .map_or(0, |n| n.min(u32::MAX as u64) as u32),
                body,
            }
        }
        None => {
            let body = text.trim_end_matches(['\n', '\r']).to_string();
            Page {
                path: path.into(),
                title: heading(&body).unwrap_or(name),
                subject: subject_of(path),
                body,
                ..Default::default()
            }
        }
    }
}

fn heading(body: &str) -> Option<String> {
    body.lines()
        .find_map(|l| l.strip_prefix("# "))
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
}

/// A page as the tree lists it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PageInfo {
    pub path: String,
    pub title: String,
    pub compared: String,
    pub tickets: Vec<String>,
    pub decisions: Vec<Ref>,
    /// How many gaps with the code its last comparison found.
    pub gaps: u32,
    pub draft: bool,
}

/// The pages of a subject.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Subject {
    /// Its folder under `spec/`.
    pub name: String,
    /// The name it is shown under: the `subject` its pages give, else its folder.
    pub title: String,
    pub pages: Vec<PageInfo>,
}

/// What a search finds in a page.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Hit {
    pub path: String,
    pub title: String,
    /// The lines that hold the words, the first few.
    pub lines: Vec<String>,
}

// ---------- the space ----------

/// The docs of one branch: the folder that holds its `.escouade/`.
#[derive(Debug, Clone)]
pub struct Space {
    pub root: PathBuf,
    /// Where its pages and decisions are told written (PLG-5), with its project's id; None for
    /// a space the core did not hand out.
    pub facts: Option<(crate::facts::Emitter, String)>,
}

fn is_link(p: &Path) -> bool {
    std::fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_symlink())
}

/// Why `seg`, a segment of a path asked under `.escouade/<sub>`, cannot be one, if it cannot.
/// Read from the text alone, before any access to the disk: what would lead elsewhere than to a
/// plain name inside the folder, on any of the systems the app runs on.
fn bad_segment(seg: &str) -> Option<String> {
    let why = if seg.is_empty() {
        // `a//b`, a trailing `/`, or a leading one (an absolute path).
        tr!(
            "un segment est vide (ou le chemin est absolu)",
            "a segment is empty (or the path is absolute)"
        )
    } else if seg == "." || seg == ".." {
        tr!("un segment est « {s} »", "a segment is “{s}”", s = seg)
    } else if seg.contains('\\') {
        // A Windows separator: a drive's root, a UNC or device prefix (`\\?\`, `\\.\`), `..`.
        tr!("un segment contient « \\ »", "a segment holds “\\”")
    } else if seg.contains(':') {
        // A drive (`C:`) or an NTFS stream (`page.md:x`).
        tr!(
            "un segment contient « : » (lecteur ou flux)",
            "a segment holds “:” (a drive or a stream)"
        )
    } else if seg.chars().any(char::is_control) {
        tr!(
            "un segment contient un caractère de contrôle",
            "a segment holds a control character"
        )
    } else if seg.ends_with(['.', ' ']) {
        // Windows drops them: `b.` would be `b`, `.. ` would be `..`.
        tr!(
            "un segment finit par un point ou une espace",
            "a segment ends with a dot or a space"
        )
    } else if crate::attachfiles::is_device(seg) {
        tr!(
            "« {s} » est un nom réservé de Windows",
            "“{s}” is a name Windows reserves",
            s = seg
        )
    } else if !Path::new(seg)
        .components()
        .all(|c| matches!(c, std::path::Component::Normal(_)))
    {
        tr!("un segment n'est pas un nom", "a segment is not a name")
    } else {
        return None;
    };
    Some(why)
}

/// The refusal of `rel`, with why: `paths::outside`, its reason after it.
fn refused(rel: &str, why: &str) -> anyhow::Error {
    anyhow::anyhow!("{} ({why})", crate::paths::outside(rel))
}

/// Why `at`, under `base` lexically, leaves it on the disk, if it does: the deepest of its
/// folders that exists (the file itself left out, its own link refused apart), links resolved,
/// is not under `base` resolved. None when `base` is not there yet (nothing under it is).
fn leaves(base: &Path, at: &Path) -> Option<String> {
    let real_base = base.canonicalize().ok()?;
    let mut probe = at.parent();
    while let Some(p) = probe {
        if !p.starts_with(base) {
            break;
        }
        if let Ok(real) = p.canonicalize() {
            return (!real.starts_with(&real_base))
                .then(|| tr!("il mène hors du dossier", "it leads out of the folder"));
        }
        if p.symlink_metadata().is_ok() {
            // There, but not resolved: a dangling link, or a folder that cannot be read.
            return Some(tr!(
                "un dossier du chemin ne se résout pas",
                "a folder of the path does not resolve"
            ));
        }
        probe = p.parent();
    }
    None
}

fn refuse_link(p: &Path) -> anyhow::Error {
    anyhow::anyhow!(tr!(
        "{p} est un lien symbolique : ignoré",
        "{p} is a symbolic link: ignored",
        p = p.display()
    ))
}

/// The files of a folder, depth first, sorted: relative paths with `/`. Links are skipped, never
/// followed (a link can point anywhere).
fn walk(base: &Path, ext_ok: impl Fn(&str) -> bool, limit: usize) -> Vec<(String, u64)> {
    fn go(
        base: &Path,
        dir: &Path,
        ext_ok: &dyn Fn(&str) -> bool,
        out: &mut Vec<(String, u64)>,
        limit: usize,
        depth: usize,
    ) {
        if depth > MAX_FOLDER_DEPTH + 1 || out.len() >= limit {
            return;
        }
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        let mut entries: Vec<_> = entries.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            if out.len() >= limit {
                return;
            }
            let Ok(t) = e.file_type() else { continue };
            let name = e.file_name().to_string_lossy().to_string();
            if t.is_symlink() || name.starts_with('.') {
                continue;
            }
            if t.is_dir() {
                go(base, &e.path(), ext_ok, out, limit, depth + 1);
            } else if t.is_file() && ext_ok(&name) {
                let rel = e
                    .path()
                    .strip_prefix(base)
                    .map(|r| r.to_string_lossy().replace('\\', "/"))
                    .unwrap_or_default();
                let size = e.metadata().map(|m| m.len()).unwrap_or(0);
                out.push((rel, size));
            }
        }
    }
    let mut out = Vec::new();
    go(base, base, &ext_ok, &mut out, limit, 0);
    out
}

fn md_name(n: &str) -> bool {
    n.to_lowercase().ends_with(".md")
}

impl Space {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            facts: None,
        }
    }

    /// Tells `body` of this space's project, when the core handed it out.
    fn fact(&self, body: crate::facts::Body) {
        if let Some((e, project)) = &self.facts {
            e.emit(body, crate::facts::About::project(project));
        }
    }

    /// `.escouade/<sub>`, refused when it (or `.escouade`) is a link or leaves the project.
    pub fn dir(&self, sub: &str) -> Result<PathBuf> {
        let dir = self.root.join(ROOT).join(sub);
        if let Some(why) = unsafe_dir(&dir) {
            bail!(why);
        }
        Ok(dir)
    }

    /// `rel` under `.escouade/<sub>`, with no link on the way (the file itself included when it
    /// is there). Its callers hand it a path `page_path` or `document_path` accepted, but it holds
    /// alone (ESC-643): each segment is checked before any access to the disk (`bad_segment`),
    /// the whole is then under the folder lexically, and the part of it that exists, canonically.
    /// A parent that is not there yet skips nothing.
    pub(crate) fn file(&self, sub: &str, rel: &str) -> Result<PathBuf> {
        if let Some(why) = rel.split('/').find_map(bad_segment) {
            return Err(refused(rel, &why));
        }
        let base = self.dir(sub)?;
        let mut at = base.clone();
        for seg in rel.split('/') {
            at.push(seg);
            if is_link(&at) {
                return Err(refuse_link(&at));
            }
        }
        // Lexically: nothing but plain names between the folder and the file.
        let plain = at.strip_prefix(&base).is_ok_and(|r| {
            r.components()
                .all(|c| matches!(c, std::path::Component::Normal(_)))
        });
        if !plain {
            return Err(refused(
                rel,
                &tr!("il sort du dossier", "it leaves the folder"),
            ));
        }
        // Canonically, for the part that exists: its deepest folder there stays under the folder.
        if let Some(why) = leaves(&base, &at) {
            return Err(refused(rel, &why));
        }
        Ok(at)
    }

    fn write(&self, path: &Path, bytes: &[u8]) -> Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        // Made now, the folders are checked again: none of them may be a link, and the file's
        // folder, as it is on the disk, stays under `.escouade`.
        let mut at = path.parent();
        while let Some(p) = at {
            if p.ends_with(ROOT) {
                if let Some(why) = leaves(p, path) {
                    return Err(refused(&path.display().to_string(), &why));
                }
                break;
            }
            if is_link(p) {
                return Err(refuse_link(p));
            }
            at = p.parent();
        }
        crate::paths::write_atomic(path, bytes)?;
        Ok(())
    }

    fn read_text(&self, path: &Path) -> Result<String> {
        if is_link(path) {
            return Err(refuse_link(path));
        }
        let meta = std::fs::metadata(path)?;
        if meta.len() > MAX_TEXT {
            bail!(tr!(
                "{p} est trop gros pour être lu comme une page",
                "{p} is too big to be read as a page",
                p = path.display()
            ));
        }
        Ok(String::from_utf8_lossy(&std::fs::read(path)?).into_owned())
    }

    // ----- the files as they are (ESC-263: a ticket's copy, poured at its validation) -----

    pub(crate) fn raw_read(&self, sub: &str, rel: &DocFile) -> Result<String> {
        let file = self.file(sub, rel.as_str())?;
        self.read_text(&file)
    }

    // ----- spec -----

    pub(crate) fn pages(&self) -> Vec<Page> {
        let Ok(dir) = self.dir(SPEC) else {
            return Vec::new();
        };
        walk(&dir, md_name, MAX_FILES)
            .into_iter()
            .filter_map(|(rel, _)| {
                let path = rel.strip_suffix(".md")?.to_string();
                let text = self.read_text(&dir.join(&rel)).ok()?;
                Some(page_read(&path, &text))
            })
            .collect()
    }

    /// The pages by subject (the first folder of their path), in order.
    /// Pages and subjects placed by their `order` first (an import keeps its spec's), then by name.
    pub fn spec_tree(&self) -> Vec<Subject> {
        // Each subject with the smallest order of its pages (0 counts as unplaced).
        let mut subjects: Vec<(u32, Subject, Vec<u32>)> = Vec::new();
        for p in self.pages() {
            let name = if p.path.contains('/') {
                p.path.split('/').next().unwrap_or_default().to_string()
            } else {
                p.subject.clone()
            };
            let rank = if p.order == 0 { u32::MAX } else { p.order };
            let title = p.subject.trim().to_string();
            let info = PageInfo {
                path: p.path,
                title: p.title,
                compared: p.compared,
                tickets: p.tickets,
                decisions: p.decisions,
                gaps: p.gaps.len() as u32,
                draft: p.draft,
            };
            match subjects.iter_mut().find(|(_, s, _)| s.name == name) {
                Some((r, s, ranks)) => {
                    *r = (*r).min(rank);
                    if s.title == s.name && !title.is_empty() {
                        s.title = title;
                    }
                    s.pages.push(info);
                    ranks.push(rank);
                }
                None => subjects.push((
                    rank,
                    Subject {
                        title: if title.is_empty() {
                            name.clone()
                        } else {
                            title
                        },
                        name,
                        pages: vec![info],
                    },
                    vec![rank],
                )),
            }
        }
        subjects.sort_by(|a, b| (a.0, &a.1.name).cmp(&(b.0, &b.1.name)));
        subjects
            .into_iter()
            .map(|(_, mut s, ranks)| {
                let mut both: Vec<(u32, PageInfo)> = ranks.into_iter().zip(s.pages).collect();
                both.sort_by(|a, b| (a.0, &a.1.path).cmp(&(b.0, &b.1.path)));
                s.pages = both.into_iter().map(|(_, p)| p).collect();
                s
            })
            .collect()
    }

    pub fn spec_read(&self, rel: &str) -> Result<Page> {
        let path = page_path(rel).ok_or_else(|| bad_page(rel))?;
        let file = self.file(SPEC, &format!("{path}.md"))?;
        if !file.is_file() {
            bail!(tr!(
                "Aucune page « {path} » dans la spécification.",
                "No page “{path}” in the specification."
            ));
        }
        Ok(page_read(&path, &self.read_text(&file)?))
    }

    /// Creates or changes a page: what `edit` leaves of the page as it was (an empty one for a new
    /// page) is written. Returns the page and the lines it added and removed.
    /// With `checks`, the time and gaps `edit` changes go there (a discussion settles a gap) and
    /// the page's header keeps its own.
    pub fn spec_write(&self, rel: &str, edit: impl FnOnce(&mut Page)) -> Result<(Page, u32, u32)> {
        let (page, added, removed) = self.spec_edit(rel, None, edit)?;
        let file = self.file(SPEC, &format!("{}.md", page.path))?;
        self.write(&file, page_write(&page).as_bytes())?;
        self.fact(crate::facts::Body::DocsWritten {
            page: page.path.clone(),
        });
        Ok((page, added, removed))
    }

    /// What `spec_write` would write, without writing it: the page `edit` leaves of `current`
    /// (a discussion's proposal, ESC-261) or of the page as it is, and the lines it adds and
    /// removes from it.
    pub fn spec_edit(
        &self,
        rel: &str,
        current: Option<Page>,
        edit: impl FnOnce(&mut Page),
    ) -> Result<(Page, u32, u32)> {
        let path = page_path(rel).ok_or_else(|| bad_page(rel))?;
        let file = self.file(SPEC, &format!("{path}.md"))?;
        let before = match current {
            Some(p) => Some(p),
            None if file.is_file() => Some(page_read(&path, &self.read_text(&file)?)),
            None => None,
        };
        let mut page = before.clone().unwrap_or_else(|| Page {
            path: path.clone(),
            ..Default::default()
        });
        edit(&mut page);
        page.path = path.clone();
        if page.title.trim().is_empty() {
            page.title = heading(&page.body)
                .unwrap_or_else(|| path.rsplit('/').next().unwrap_or(&path).replace('-', " "));
        }
        if page.subject.trim().is_empty() {
            page.subject = path.split('/').next().unwrap_or("general").to_string();
        }
        page.body = page.body.trim_end_matches(['\n', '\r']).to_string();
        let (added, removed) = line_delta(before.as_ref().map_or("", |b| &b.body), &page.body);
        Ok((page, added, removed))
    }

    /// The pages that hold all the words (any case), their titles first.
    pub fn spec_search(&self, query: &str, limit: usize) -> Vec<Hit> {
        let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
        if words.is_empty() {
            return Vec::new();
        }
        let mut hits: Vec<(usize, Hit)> = Vec::new();
        for p in self.pages() {
            let hay = format!("{}\n{}", p.title, p.body).to_lowercase();
            if !words.iter().all(|w| hay.contains(w.as_str())) {
                continue;
            }
            let in_title = words
                .iter()
                .filter(|w| p.title.to_lowercase().contains(w.as_str()))
                .count();
            let lines: Vec<String> = p
                .body
                .lines()
                .filter(|l| {
                    let l = l.to_lowercase();
                    words.iter().any(|w| l.contains(w.as_str()))
                })
                .take(3)
                .map(|l| l.trim().chars().take(200).collect())
                .collect();
            hits.push((
                in_title,
                Hit {
                    path: p.path,
                    title: p.title,
                    lines,
                },
            ));
        }
        hits.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.path.cmp(&b.1.path)));
        hits.into_iter().map(|(_, h)| h).take(limit).collect()
    }
}

fn bad_page(rel: &str) -> anyhow::Error {
    anyhow::anyhow!(tr!(
        "« {rel} » n’est pas un chemin de page (sujet/page, sans « .. » ni lettre de lecteur).",
        "“{rel}” is not a page path (subject/page, with no “..” nor drive letter)."
    ))
}
