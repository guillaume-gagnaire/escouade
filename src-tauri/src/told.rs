//! What an agent is told, held to what Escouade's MCP serves it (ESC-90): no instruction it is given names a tool of a
//! feature of the app switched off (Réglages › Fonctionnalités) or of a part of its project switched off, which the
//! server takes from its list then (`features::TOOLS`, `parts::of_tool`).
//!
//! Each instruction asks it where it is written: the Docs' (the spec to follow, the documents, the ticket's spec rule,
//! the answer that settles a decision) ask `Core::docs_served`, the Overseer's the features of the app. An agent keeps
//! the instructions it was made with (`AgentMeta::append_prompt`, given again at each of its starts): what they say of
//! the Docs is taken out at its start while they are not served ([`Core::told_now`]), so that an agent made before the
//! switch is never told to follow a spec it can no longer read, nor forbidden the old one.

use crate::core::Core;
use crate::features::Feature;
use crate::i18n::Lang;

/// The tools of the feature `f` (`features::TOOLS`) that `text` names, as whole words.
#[cfg_attr(not(test), allow(dead_code))]
pub fn named_of(text: &str, f: Feature) -> Vec<&'static str> {
    crate::features::TOOLS
        .iter()
        .filter(|(g, _)| *g == f)
        .flat_map(|(_, tools)| tools.iter().copied())
        .filter(|t| names(text, t))
        .collect()
}

/// Whether `text` names `tool`, not as a piece of a longer name (`get_ticket` in `get_ticket_file`).
#[cfg_attr(not(test), allow(dead_code))]
fn names(text: &str, tool: &str) -> bool {
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    text.match_indices(tool).any(|(i, _)| {
        !text[..i].chars().next_back().is_some_and(word)
            && !text[i + tool.len()..].chars().next().is_some_and(word)
    })
}

/// `prompt` without what it says of the Docs, in either language: the spec to follow and its old files
/// (`Space::follow_rule`), the documents (`memory::docs_line`), the ticket's spec rule (`board::spec_rule`).
pub fn without_docs(prompt: &str) -> String {
    let mut out = prompt.to_string();
    for lang in [Lang::Fr, Lang::En] {
        let head = crate::docsimport::follow_head(lang);
        let (before, after) = imports_around(lang);
        while let Some(i) = out.find(&head) {
            let mut end = i + head.len();
            if out[end..].starts_with(&before) {
                if let Some(j) = out[end + before.len()..].find(&after) {
                    end += before.len() + j + after.len();
                }
            }
            out = cut(&out, i, end);
        }
        for said in [
            crate::memory::docs_line(lang),
            crate::board::spec_rule(lang),
        ] {
            while let Some(i) = out.find(&said) {
                out = cut(&out, i, i + said.len());
            }
        }
    }
    out
}

/// The words of `docsimport::follow_imports` before and after the files it names.
fn imports_around(lang: Lang) -> (String, String) {
    const MARK: &str = "\u{1}";
    let s = crate::docsimport::follow_imports(lang, MARK);
    match s.split_once(MARK) {
        Some((before, after)) => (before.to_string(), after.to_string()),
        None => (s.clone(), String::new()),
    }
}

/// `text` without `text[from..to]`, and without one of the spaces around it.
fn cut(text: &str, from: usize, to: usize) -> String {
    let (mut left, mut right) = (&text[..from], &text[to..]);
    if left.ends_with(' ') && (right.is_empty() || right.starts_with(' ')) {
        left = &left[..left.len() - 1];
    } else if left.is_empty() && right.starts_with(' ') {
        right = &right[1..];
    }
    format!("{left}{right}")
}

impl Core {
    /// The instructions an agent of `project_id` made with `prompt` is started with: without a word of the Docs while
    /// they are not served to its project (`docs_served`). None when nothing is left.
    pub(crate) fn told_now(&self, project_id: &str, prompt: Option<String>) -> Option<String> {
        if self.docs_served(project_id) {
            return prompt;
        }
        prompt
            .map(|p| without_docs(&p))
            .filter(|p| !p.trim().is_empty())
    }
}
