//! What a tool's arguments name: a project by its id or its name (any case), an agent by its id
//! or its name (in a project when one is given), a ticket by its id or its key (any case). A name
//! that fits none, or several, is an error the model reads, with the choices it has (`CHOICES`
//! at most): it asks again with one of them.
//!
//! Only among what the caller sees (`Sight`): a private project, its agents and its tickets are
//! named, listed and offered as choices to its own agents alone, and the agents of a private project
//! see nothing else. What a caller does not see is not found, in the same words as what does not
//! exist.

use super::tools::ToolError;
use super::Caller;
use crate::core::Core;
use crate::model::{AgentFolder, AgentMeta, Project, Ticket};
use std::collections::{HashMap, HashSet};

/// The projects a caller of the server sees (« Projet privé », ESC-139).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Sight {
    /// Claude outside Escouade: the user's own token, every project.
    All,
    /// An agent of a project that is not private: every project but the private ones.
    Shared { private: HashSet<String> },
    /// An agent of a private project: its own alone.
    Own(String),
    /// The team's Overseer (OE-3): the projects of its team in its scope alone (`Core::team_overseer_scope`), never a
    /// personal nor a private one.
    Team(HashSet<String>),
}

impl Sight {
    /// What `caller` sees, as the projects are now. An agent the core no longer has sees the
    /// projects that are not private.
    pub(crate) fn of(core: &Core, caller: &Caller) -> Self {
        let Caller::Agent(id) = caller else {
            return Self::All;
        };
        let own = core
            .agent(id)
            .ok()
            .map(|h| h.lock().meta.project_id.clone());
        if own.as_deref() == Some(crate::teamoverseer::PROJECT) {
            return Self::Team(core.team_overseer_scope_of(id).into_iter().collect());
        }
        let projects = core.projects.read();
        if let Some(own) = own.filter(|own| projects.iter().any(|p| p.id == *own && p.private)) {
            return Self::Own(own);
        }
        Self::Shared {
            private: projects
                .iter()
                .filter(|p| p.private)
                .map(|p| p.id.clone())
                .collect(),
        }
    }

    /// Whether the project `project_id` is seen. The Overseer's agent (ESC-462) is in none: no tool lists it, nor acts on it.
    pub(crate) fn sees(&self, project_id: &str) -> bool {
        if project_id == crate::overseer::PROJECT || project_id == crate::teamoverseer::PROJECT {
            return false;
        }
        match self {
            Self::All => true,
            Self::Shared { private } => !private.contains(project_id),
            Self::Own(own) => own == project_id,
            Self::Team(scope) => scope.contains(project_id),
        }
    }
}

/// The most choices an error lists.
pub(crate) const CHOICES: usize = 5;

/// The longest title a ticket's choice shows, in characters.
const TITLE_MAX: usize = 60;

/// The project `asked` names: its id, else its name in any case.
pub(crate) fn project(core: &Core, caller: &Caller, asked: &str) -> Result<Project, ToolError> {
    let asked = asked.trim();
    if asked.is_empty() {
        return Err(ToolError::Failed(tr!(
            "Donne un projet : son id ou son nom.",
            "Give a project: its id or its name."
        )));
    }
    let sight = Sight::of(core, caller);
    let mut projects = core.projects.read().clone();
    projects.retain(|p| sight.sees(&p.id));
    let label = |p: &Project| format!("{} (id {})", p.name, p.id);
    match named(&projects, asked, |p| &p.id, |p| &p.name) {
        Named::One(p) => Ok(p.clone()),
        Named::Several(found) => Err(ToolError::Failed(tr!(
            "Plusieurs projets s’appellent « {asked} » : {choices} Donne son id.",
            "Several projects are named “{asked}”: {choices} Give its id.",
            choices = listed(&found, asked, |p| &p.name, label)
        ))),
        Named::None if projects.is_empty() => Err(ToolError::Failed(tr!(
            "Aucun projet « {asked} » : Escouade n’en a aucun.",
            "No project “{asked}”: Escouade has none."
        ))),
        Named::None => Err(ToolError::Failed(tr!(
            "Aucun projet « {asked} ». Projets : {choices}",
            "No project “{asked}”. Projects: {choices}",
            choices = listed(
                &projects.iter().collect::<Vec<_>>(),
                asked,
                |p| &p.name,
                label
            )
        ))),
    }
}

/// `asked` as `project` names it; without it, the calling agent's own project (Claude outside
/// Escouade is asked for one).
pub(crate) fn project_or_own(
    core: &Core,
    caller: &Caller,
    asked: Option<&str>,
) -> Result<Project, ToolError> {
    let own = match (asked, caller) {
        (Some(p), _) => p.to_string(),
        (None, Caller::Agent(id)) => core
            .agent(id)
            .map(|h| h.lock().meta.project_id.clone())
            .unwrap_or_default(),
        (None, Caller::External) => String::new(),
    };
    project(core, caller, &own)
}

/// The folder of `project` that `asked` names: its id, else its name in any case.
pub(crate) fn folder(
    core: &Core,
    caller: &Caller,
    asked: &str,
    project: &Project,
) -> Result<AgentFolder, ToolError> {
    let asked = asked.trim();
    if asked.is_empty() {
        return Err(ToolError::Failed(tr!(
            "Donne un dossier : son id ou son nom.",
            "Give a folder: its id or its name."
        )));
    }
    // What the caller does not see is not found, as what does not exist.
    let folders: &[AgentFolder] = if Sight::of(core, caller).sees(&project.id) {
        &project.agent_folders
    } else {
        &[]
    };
    let label = |f: &AgentFolder| format!("{} (id {})", f.name, f.id);
    match named(folders, asked, |f| &f.id, |f| &f.name) {
        Named::One(f) => Ok(f.clone()),
        Named::Several(found) => Err(ToolError::Failed(tr!(
            "Plusieurs dossiers s’appellent « {asked} » : {choices} Donne son id.",
            "Several folders are named “{asked}”: {choices} Give its id.",
            choices = listed(&found, asked, |f| &f.name, label)
        ))),
        Named::None if folders.is_empty() => Err(ToolError::Failed(tr!(
            "Aucun dossier « {asked} » dans le projet {project} : il n’en a aucun.",
            "No folder “{asked}” in the project {project}: it has none.",
            project = project.name
        ))),
        Named::None => Err(ToolError::Failed(tr!(
            "Aucun dossier « {asked} » dans le projet {project}. Dossiers : {choices}",
            "No folder “{asked}” in the project {project}. Folders: {choices}",
            project = project.name,
            choices = listed(
                &folders.iter().collect::<Vec<_>>(),
                asked,
                |f| &f.name,
                label
            )
        ))),
    }
}

/// An agent, as resolving a name finds it.
#[derive(Debug, Clone)]
pub(crate) struct AgentRef {
    pub id: String,
    pub name: String,
    pub project_id: String,
    pub archived: bool,
    pub created_at: i64,
}

impl AgentRef {
    pub(crate) fn of(m: &AgentMeta) -> Self {
        Self {
            id: m.id.clone(),
            name: m.name.clone(),
            project_id: m.project_id.clone(),
            archived: m.archived,
            created_at: m.created_at,
        }
    }
}

/// The agent `asked` names, in `project` when one is given: its id (archived ones too), else its
/// name in any case among the agents not archived, else among the archived ones.
pub(crate) fn agent(
    core: &Core,
    caller: &Caller,
    asked: &str,
    project: Option<&Project>,
) -> Result<AgentRef, ToolError> {
    let asked = asked.trim();
    if asked.is_empty() {
        return Err(ToolError::Failed(tr!(
            "Donne un agent : son id ou son nom.",
            "Give an agent: its id or its name."
        )));
    }
    let sight = Sight::of(core, caller);
    let mut agents: Vec<AgentRef> = core
        .agents
        .read()
        .values()
        .map(|h| AgentRef::of(&h.lock().meta))
        .filter(|a| sight.sees(&a.project_id) && project.is_none_or(|p| a.project_id == p.id))
        .collect();
    agents.sort_by(|a, b| (a.created_at, &a.id).cmp(&(b.created_at, &b.id)));
    if let Some(a) = agents.iter().find(|a| a.id == asked) {
        return Ok(a.clone());
    }
    let projects = project_names(core);
    let label = |a: &AgentRef| {
        let project = projects.get(&a.project_id).cloned().unwrap_or_default();
        tr!(
            "{name} (projet {project}, id {id})",
            "{name} (project {project}, id {id})",
            name = a.name,
            id = a.id
        )
    };
    let (live, archived): (Vec<AgentRef>, Vec<AgentRef>) =
        agents.into_iter().partition(|a| !a.archived);
    let found = match named(&live, asked, |a| &a.id, |a| &a.name) {
        Named::None => named(&archived, asked, |a| &a.id, |a| &a.name),
        found => found,
    };
    match found {
        Named::One(a) => Ok(a.clone()),
        Named::Several(found) => Err(ToolError::Failed(tr!(
            "Plusieurs agents s’appellent « {asked} » : {choices} Donne son id ou son projet.",
            "Several agents are named “{asked}”: {choices} Give its id or its project.",
            choices = listed(&found, asked, |a| &a.name, label)
        ))),
        Named::None => {
            let choices = |list: &[AgentRef]| {
                listed(&list.iter().collect::<Vec<_>>(), asked, |a| &a.name, label)
            };
            Err(ToolError::Failed(
                match (project, live.is_empty(), archived.is_empty()) {
                    (Some(p), true, true) => tr!(
                        "Aucun agent « {asked} » dans le projet {project} : il n’en a aucun.",
                        "No agent “{asked}” in the project {project}: it has none.",
                        project = p.name
                    ),
                    // Only archived ones, none of that name: they are the choices.
                    (Some(p), true, false) => tr!(
                        "Aucun agent « {asked} » dans le projet {project} : ses agents sont tous archivés. Agents archivés : {choices}",
                        "No agent “{asked}” in the project {project}: its agents are all archived. Archived agents: {choices}",
                        project = p.name,
                        choices = choices(&archived)
                    ),
                    (Some(p), false, _) => tr!(
                        "Aucun agent « {asked} » dans le projet {project}. Agents : {choices}",
                        "No agent “{asked}” in the project {project}. Agents: {choices}",
                        project = p.name,
                        choices = choices(&live)
                    ),
                    (None, true, true) => tr!(
                        "Aucun agent « {asked} » : Escouade n’en a aucun.",
                        "No agent “{asked}”: Escouade has none."
                    ),
                    (None, true, false) => tr!(
                        "Aucun agent « {asked} » : ceux d’Escouade sont tous archivés. Agents archivés : {choices}",
                        "No agent “{asked}”: Escouade’s agents are all archived. Archived agents: {choices}",
                        choices = choices(&archived)
                    ),
                    (None, false, _) => tr!(
                        "Aucun agent « {asked} ». Agents : {choices}",
                        "No agent “{asked}”. Agents: {choices}",
                        choices = choices(&live)
                    ),
                },
            ))
        }
    }
}

/// The ticket `asked` names: its id, else its key in any case (a key may be in two projects whose
/// keys have the same prefix).
pub(crate) fn ticket(core: &Core, caller: &Caller, asked: &str) -> Result<Ticket, ToolError> {
    ticket_in(core, caller, asked, None)
}

/// `ticket`, among the tickets of `project` when one is given: a ticket comes after, or goes
/// before, one of its own project.
pub(crate) fn ticket_in(
    core: &Core,
    caller: &Caller,
    asked: &str,
    project: Option<&Project>,
) -> Result<Ticket, ToolError> {
    let asked = asked.trim();
    if asked.is_empty() {
        return Err(ToolError::Failed(tr!(
            "Donne un ticket : sa clé ou son id.",
            "Give a ticket: its key or its id."
        )));
    }
    let sight = Sight::of(core, caller);
    let mut tickets = core.tickets.read().clone();
    tickets.retain(|t| sight.sees(&t.project_id) && project.is_none_or(|p| t.project_id == p.id));
    // The newest first among the choices.
    tickets.sort_by(|a, b| (b.created_at, &b.id).cmp(&(a.created_at, &a.id)));
    let projects = project_names(core);
    let label = |t: &Ticket| {
        let project = projects.get(&t.project_id).cloned().unwrap_or_default();
        let title = short(&t.title);
        tr!(
            "{key} « {title} » (projet {project}, id {id})",
            "{key} “{title}” (project {project}, id {id})",
            key = t.key,
            id = t.id
        )
    };
    if let Some(t) = tickets.iter().find(|t| t.id == asked) {
        return Ok(t.clone());
    }
    // Those of that key, the oldest first.
    let wanted = asked.to_lowercase();
    let mut by_key: Vec<&Ticket> = tickets
        .iter()
        .filter(|t| t.key.to_lowercase() == wanted)
        .collect();
    // A key it had before it was poured into its team's Kanban (TS-7) finds it still.
    if by_key.is_empty() {
        by_key = tickets
            .iter()
            .filter(|t| t.former_keys.iter().any(|k| k.to_lowercase() == wanted))
            .collect();
    }
    by_key.reverse();
    match by_key.len() {
        1 => Ok(by_key[0].clone()),
        0 => {
            let choices = listed(
                &tickets.iter().collect::<Vec<_>>(),
                asked,
                |t| &t.key,
                label,
            );
            Err(ToolError::Failed(match project {
                Some(p) if tickets.is_empty() => tr!(
                    "Aucun ticket « {asked} » dans le projet {project} : il n’en a aucun.",
                    "No ticket “{asked}” in the project {project}: it has none.",
                    project = p.name
                ),
                Some(p) => tr!(
                    "Aucun ticket « {asked} » dans le projet {project}. Tickets : {choices}",
                    "No ticket “{asked}” in the project {project}. Tickets: {choices}",
                    project = p.name
                ),
                None if tickets.is_empty() => tr!(
                    "Aucun ticket « {asked} » : Escouade n’en a aucun.",
                    "No ticket “{asked}”: Escouade has none."
                ),
                None => tr!(
                    "Aucun ticket « {asked} ». Tickets : {choices}",
                    "No ticket “{asked}”. Tickets: {choices}"
                ),
            }))
        }
        _ => Err(ToolError::Failed(tr!(
            "Plusieurs tickets ont la clé « {asked} » : {choices} Donne son id.",
            "Several tickets have the key “{asked}”: {choices} Give its id.",
            choices = listed(&by_key, asked, |t| &t.key, label)
        ))),
    }
}

/// Each project's name, by id.
fn project_names(core: &Core) -> HashMap<String, String> {
    core.projects
        .read()
        .iter()
        .map(|p| (p.id.clone(), p.name.clone()))
        .collect()
}

/// What a name or an id names among some items.
enum Named<'a, T> {
    One(&'a T),
    Several(Vec<&'a T>),
    None,
}

/// The item whose id is `asked`, else those whose name is `asked` in any case.
fn named<'a, T>(
    items: &'a [T],
    asked: &str,
    id: impl Fn(&T) -> &str,
    name: impl Fn(&T) -> &str,
) -> Named<'a, T> {
    if let Some(t) = items.iter().find(|t| id(t) == asked) {
        return Named::One(t);
    }
    let wanted = asked.to_lowercase();
    let found: Vec<&T> = items
        .iter()
        .filter(|t| name(t).to_lowercase() == wanted)
        .collect();
    match found.len() {
        0 => Named::None,
        1 => Named::One(found[0]),
        _ => Named::Several(found),
    }
}

/// `CHOICES` of `items` at most, as `label` says them, those whose name holds `asked` (in any
/// case) first: « a, b, c. », or « a, b, c, d, e, … » when there are more.
fn listed<T>(
    items: &[&T],
    asked: &str,
    name: impl Fn(&T) -> &str,
    label: impl Fn(&T) -> String,
) -> String {
    let wanted = asked.to_lowercase();
    let (like, rest): (Vec<&T>, Vec<&T>) = items
        .iter()
        .copied()
        .partition(|t| name(t).to_lowercase().contains(&wanted));
    let shown: Vec<String> = like
        .into_iter()
        .chain(rest)
        .take(CHOICES)
        .map(&label)
        .collect();
    if items.len() > CHOICES {
        format!("{}, …", shown.join(", "))
    } else {
        format!("{}.", shown.join(", "))
    }
}

/// A title as a choice shows it: on one line, `TITLE_MAX` characters at most.
fn short(title: &str) -> String {
    let line: String = title
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    if line.chars().count() <= TITLE_MAX {
        return line;
    }
    let mut cut: String = line.chars().take(TITLE_MAX - 1).collect();
    cut.push('…');
    cut
}
