//! The spec of a project through the tools (ESC-256, ESC-844, `docs/SPEC-AGENTS.md`): its tree, a page, writing a page,
//! a search. They read and write `.escouade/spec/` of the folder the caller works in (`Core::docs_space`: an agent's own
//! worktree, else the project's folder), as the files an agent may read and write directly. Escouade writes the files and
//! does nothing else with them: nothing is committed nor pushed.
//!
//! The tools of the decisions, of the documents and of the sharing of the docs went with the Docs' core (ESC-848,
//! `docs/DOCS-B5.md`): called, they answer why (`mcp::retired`).
//!
//! The project is named through `resolve::project`, so a private project says nothing of its spec to the agents of the
//! others (`Sight`).

use super::read::json;
use super::resolve;
use super::tools::ToolError;
use super::Caller;
use crate::core::Core;
use crate::docs::{self, Space};
use crate::model::Project;
use serde::Deserialize;
use serde_json::json;

use rmcp::schemars;

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct DocsProjectArgs {
    #[schemars(description = "The project: its id, or its name in any case.")]
    pub project: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct SpecPageArgs {
    #[schemars(description = "The project: its id, or its name in any case.")]
    pub project: String,
    #[schemars(
        description = "The page's path in the specification, subject/page (a name is made a path: accents off, lower case, dashes), as get_spec_tree lists it."
    )]
    pub path: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct WriteSpecArgs {
    #[schemars(description = "The project: its id, or its name in any case.")]
    pub project: String,
    #[schemars(
        description = "The page's path, subject/page (up to 4 levels). A path with no folder goes under subject, else under general."
    )]
    pub path: String,
    #[schemars(
        description = "The page's title; kept when left out (a new page takes its first # heading)."
    )]
    pub title: Option<String>,
    #[schemars(description = "The subject of a new page when the path has no folder.")]
    pub subject: Option<String>,
    #[schemars(
        description = "The page's Markdown, without its header. A new page needs it; on an existing page it replaces the text, or is added at its end with append."
    )]
    pub body: Option<String>,
    #[schemars(description = "Add body at the end of the page instead of replacing the text.")]
    pub append: Option<bool>,
    #[schemars(
        description = "Where the page comes from (documents, files, links); replaces the list."
    )]
    pub sources: Option<Vec<String>>,
    #[schemars(
        description = "The keys of the tickets that implement or changed it; replaces the list."
    )]
    pub tickets: Option<Vec<String>>,
    #[schemars(
        description = "The decisions it follows, as list_decisions gives them: an accepted one by its number, a proposal by its id (it has no number until accepted); replaces the list."
    )]
    pub decisions: Option<Vec<docs::Ref>>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct SearchSpecArgs {
    #[schemars(description = "The project: its id, or its name in any case.")]
    pub project: String,
    #[schemars(description = "The words to find: a page must hold all of them (any case).")]
    pub query: String,
    #[schemars(description = "The most pages to give (10 by default, 50 at most).")]
    pub limit: Option<u32>,
}

fn failed(e: anyhow::Error) -> ToolError {
    ToolError::Failed(e.to_string())
}

/// The project asked for and its spec as the caller sees it.
async fn open(core: &Core, caller: &Caller, project: &str) -> Result<(Project, Space), ToolError> {
    let p = resolve::project(core, caller, project)?;
    let agent = match caller {
        Caller::Agent(id) => Some(id.as_str()),
        Caller::External => None,
    };
    let space = core.docs_space(&p.id, agent).await.map_err(failed)?;
    Ok((p, space))
}

pub(super) async fn tree(core: &Core, caller: &Caller, project: &str) -> Result<String, ToolError> {
    let (p, space) = open(core, caller, project).await?;
    let subjects = space.spec_tree();
    let pages: usize = subjects.iter().map(|s| s.pages.len()).sum();
    json(&json!({
        "project": p.name,
        "projectId": p.id,
        "pages": pages,
        "subjects": subjects,
    }))
}

pub(super) async fn page(
    core: &Core,
    caller: &Caller,
    args: SpecPageArgs,
) -> Result<String, ToolError> {
    let (_, space) = open(core, caller, &args.project).await?;
    let page = space.spec_read(&args.path).map_err(failed)?;
    json(&page)
}

pub(super) async fn write(
    core: &Core,
    caller: &Caller,
    args: WriteSpecArgs,
) -> Result<String, ToolError> {
    let (project, space) = open(core, caller, &args.project).await?;
    // Out of its project, an agent reads the spec but writes it only as that project's lead (ESC-942).
    super::act::may_write_in(core, caller, &project.id)?;
    // A path with no folder goes under its subject.
    let mut path = docs::page_path(&args.path).ok_or_else(|| {
        failed(anyhow::anyhow!(tr!(
            "« {} » n’est pas un chemin de page (sujet/page).",
            "“{}” is not a page path (subject/page).",
            args.path
        )))
    })?;
    if !path.contains('/') {
        let subject = args
            .subject
            .as_deref()
            .and_then(|s| docs::page_path(s).filter(|s| !s.contains('/')))
            .unwrap_or_else(|| "general".into());
        path = format!("{subject}/{path}");
    }
    let exists = space.spec_read(&path).is_ok();
    // A ticket's agent that writes a page: its ticket among the page's (ESC-263).
    let own = match caller {
        Caller::Agent(id) => core.ticket_key_of_agent(&project.id, id),
        _ => None,
    };
    if !exists && args.body.as_deref().is_none_or(|b| b.trim().is_empty()) {
        return Err(failed(anyhow::anyhow!(tr!(
            "Une page nouvelle a besoin de son texte (body).",
            "A new page needs its text (body)."
        ))));
    }
    let edit = |p: &mut docs::Page| {
        if let Some(t) = args.title.as_deref().filter(|t| !t.trim().is_empty()) {
            p.title = t.trim().to_string();
        }
        if let Some(s) = args.subject.as_deref().filter(|s| !s.trim().is_empty()) {
            if !exists {
                p.subject = s.trim().to_string();
            }
        }
        if let Some(b) = &args.body {
            if args.append == Some(true) && !p.body.is_empty() {
                p.body = format!("{}\n\n{}", p.body.trim_end(), b.trim());
            } else {
                p.body = b.clone();
            }
        }
        if let Some(v) = &args.sources {
            p.sources = v.clone();
        }
        if let Some(v) = &args.tickets {
            p.tickets = v.clone();
        }
        if let Some(v) = &args.decisions {
            p.decisions = v.iter().filter_map(docs::Ref::plain).collect();
        }
        if let Some(k) = &own {
            if !p.tickets.iter().any(|x| x.eq_ignore_ascii_case(k)) {
                p.tickets.push(k.clone());
            }
        }
    };
    let (page, added, removed) = space.spec_write(&path, edit).map_err(failed)?;
    json(&json!({
        "path": page.path,
        "title": page.title,
        "subject": page.subject,
        "created": !exists,
        "added": added,
        "removed": removed,
    }))
}

pub(super) async fn search(
    core: &Core,
    caller: &Caller,
    args: SearchSpecArgs,
) -> Result<String, ToolError> {
    let (_, space) = open(core, caller, &args.project).await?;
    let limit = args.limit.unwrap_or(10).clamp(1, 50) as usize;
    let hits = space.spec_search(&args.query, limit);
    json(&json!({ "hits": hits }))
}
