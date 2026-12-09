//! What an agent is told, held to what Escouade's MCP serves it (ESC-90): no instruction it is given names a tool of a
//! feature of the app switched off (Réglages › Fonctionnalités) or of a part of its project switched off, which the
//! server takes from its list then (`features::TOOLS`, `parts::of_tool`).
//!
//! Each instruction asks it where it is written: the Docs' (the documents, the answer that settles a decision) ask
//! `Core::docs_served`, the Overseer's the features of the app. The spec is not the Docs' any more (ESC-844): its one
//! line (`docsimport::follow_head`) names the folder of the repository, no tool, and is said whatever they are. An agent
//! keeps the instructions it was made with (`AgentMeta::append_prompt`, given again at each of its starts): at its
//! start, what an agent made before ESC-844 was told of the spec becomes that line, without the decision it was asked
//! at each ticket, and what they say of the Docs is taken out while they are not served ([`Core::told_now`]).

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

/// `prompt` without what it says of the Docs, in either language: the documents (`memory::docs_line`). The spec's line
/// (`docsimport::follow_head`) is not the Docs' any more (ESC-844): it stays.
pub fn without_docs(prompt: &str) -> String {
    let mut out = prompt.to_string();
    for lang in [Lang::Fr, Lang::En] {
        let said = crate::memory::docs_line(lang);
        while let Some(i) = out.find(&said) {
            out = cut(&out, i, i + said.len());
        }
    }
    out
}

/// What an agent was told of the spec before ESC-844, kept word for word to be found in the instructions of an agent
/// made then: the head of `Space::follow_rule`, which named the Docs' tools and the decisions.
pub(crate) fn former_head(lang: Lang) -> String {
    tr_in!(
        lang,
        "La spec et les décisions de ce projet sont dans Escouade (get_spec_tree, read_spec_page, search_spec, \
         list_decisions, read_decision) : ce sont les seules à suivre.",
        "This project's spec and decisions are in Escouade (get_spec_tree, read_spec_page, search_spec, \
         list_decisions, read_decision): they are the only ones to follow."
    )
}

/// And the ticket's spec rule of then (ESC-263), which asked a decision at each ticket.
pub(crate) fn former_spec_rule(lang: Lang) -> String {
    tr_in!(
        lang,
        "Si ce ticket change le comportement du produit, tiens la spec à jour avant de le rendre : \
         mets à jour les pages qu'il touche (search_spec, read_spec_page puis write_spec_page d'Escouade) \
         et laisse une décision qui dit ce qui a changé et pourquoi (propose_decision), acceptée à la validation du ticket.",
        "If this ticket changes how the product behaves, keep the spec up to date before handing it in: \
         update the pages it touches (Escouade's search_spec, read_spec_page then write_spec_page) \
         and leave a decision that says what changed and why (propose_decision), accepted when the ticket is approved."
    )
}

/// `prompt`, made before ESC-844, told of the spec as an agent is now: the former head of the rule to follow becomes
/// the spec's line (the old files it names after it kept), the ticket's spec rule goes, with the decision it asked.
/// What was made since is untouched.
pub fn brought_up(prompt: &str) -> String {
    let mut out = prompt.to_string();
    for lang in [Lang::Fr, Lang::En] {
        let (old, new) = (former_head(lang), crate::docsimport::follow_head(lang));
        if out.contains(&old) {
            out = out.replace(&old, &new);
        }
        let rule = former_spec_rule(lang);
        while let Some(i) = out.find(&rule) {
            out = cut(&out, i, i + rule.len());
        }
    }
    out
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
    /// The instructions an agent of `project_id` made with `prompt` is started with: told of the spec as now
    /// (`brought_up`, ESC-844), and without a word of the Docs while they are not served to its project
    /// (`docs_served`). None when nothing is left.
    pub(crate) fn told_now(&self, project_id: &str, prompt: Option<String>) -> Option<String> {
        let served = self.docs_served(project_id);
        prompt
            .map(|p| brought_up(&p))
            .map(|p| if served { p } else { without_docs(&p) })
            .filter(|p| !p.trim().is_empty())
    }
}
