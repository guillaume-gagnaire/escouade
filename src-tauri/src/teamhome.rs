//! « Ramener en local » (MT-0, `docs/TEAM-MULTI.md` §11): a project of a team brought back to its folder, the reverse
//! of « Partager avec l'équipe » (TU-1, `teamshare`). A member's gesture, after a confirmation that says what is written
//! and what is lost; it serves the passage of a team server of protocol 1 to one of protocol 2.
//!
//! - **What it reads**: this machine's copy of the team's project only, never the server. The Kanban (the tickets of
//!   the team this device holds, kept in step live with the journal), the memory this member reads of it
//!   (`team-memory.json`, with each memory's provenance) and the spec, the decisions and the documents of before Docs
//!   B5 (`team-docs/.escouade/`). **Nothing is written to the server, nothing removed from it**: no reading, no claim
//!   given back, no list changed. A server out of reach does not stop it.
//! - **What it writes** in the project's folder:
//!   - each ticket of the team in `.escouade/tickets/<id>.yml` (ESC-190), its id kept: the id of the file it was poured
//!     from (`teampour::object_of_file`), else one drawn from its object in the journal, the same at every pass. Its key,
//!     column, text, criteria and the images and files this machine has of it go with it;
//!   - the spec, the decisions and the documents the team's copy holds, under `.escouade/`, where the project has none
//!     (`docsmigrate::bring`: nothing is written over);
//!   - each memory in `.escouade/memory/`, its provenance (who, how, when, where it stood) in a note at its end.
//! - **Then the Kanban is local again**: the project is of no team, its tickets are its files' (`sharing`), the key
//!   `team` of `.escouade.yml` goes when it names that team. The rest of the team's state on this device stays as it is
//!   (« Retirer de cet appareil » is another gesture).
//! - **Again**: a second pass writes nothing that is there already the same; files are keyed by the ticket's id and
//!   memories by their name, so nothing is ever doubled.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use anyhow::{anyhow, bail, Result};
use serde::Serialize;

use crate::core::Core;
use crate::docsmigrate::{self, Journal, Left, Source};
use crate::memory::{self, Memory};
use crate::model::{now_ms, Column, Person, Project, Shared, Ticket, UiEvent};
use crate::sharing::{self, Read};
use crate::teammemory::{Entry, Standing};

/// The letters of a ticket's file id, as `sharing::new_share_id` draws them.
const ALPHABET: &[u8] = b"23456789abcdefghijkmnpqrstuvwxyz";

/// The id of the file of a team's ticket that has none: 8 letters drawn from its object in the journal (hex), the same
/// at every pass.
pub fn id_of_object(object: &str) -> String {
    let bytes = hex::decode(object).unwrap_or_else(|_| object.as_bytes().to_vec());
    let mut out: String = bytes
        .iter()
        .take(8)
        .map(|b| ALPHABET[(*b as usize) % ALPHABET.len()] as char)
        .collect();
    while out.len() < 8 {
        out.push('2');
    }
    out
}

/// The id of a team's ticket's file: the one it had (a file of ESC-190 it was poured from, found by its object), else
/// one drawn from its object.
pub fn file_id(t: &Ticket, poured_from: &BTreeMap<String, String>) -> String {
    if let Some(s) = t.shared.as_ref().filter(|s| sharing::plain_id(&s.id)) {
        return s.id.clone();
    }
    let object = t.team.as_ref().map(|tt| tt.object.as_str()).unwrap_or("");
    if let Some(id) = poured_from.get(object) {
        return id.clone();
    }
    if object.is_empty() {
        return id_of_object(&hex::encode(t.id.as_bytes()));
    }
    id_of_object(object)
}

/// The files of a folder of tickets by the object each was poured into (`teampour::object_of_file`).
pub fn poured_from(files: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    files
        .keys()
        .map(|id| (crate::teampour::object_of_file(id), id.clone()))
        .collect()
}

/// The day of a time in milliseconds (`2026-12-04`).
fn day_of(ms: i64) -> String {
    sharing::iso(ms).chars().take(10).collect()
}

/// The note at the end of a memory brought back: where it came from, who wrote it, how, when, and where it stood.
pub fn provenance_note(e: &Entry, team: &str) -> String {
    let p = &e.provenance;
    let who = if p.name.trim().is_empty() {
        tr!("un membre", "a member")
    } else {
        p.name.trim().to_string()
    };
    let day = day_of(p.at);
    let by = match &p.agent {
        Some(a) => {
            let mut what = vec![a.harness.clone(), a.model.clone()];
            what.retain(|s| !s.trim().is_empty());
            let ticket = a
                .ticket
                .as_deref()
                .map(|k| tr!(", ticket {k}", ", ticket {k}"))
                .unwrap_or_default();
            let what = if what.is_empty() {
                String::new()
            } else {
                format!(" ({})", what.join(", "))
            };
            tr!(
                "écrit par l’agent {agent}{ticket}{what} de {who} le {day}",
                "written by the agent {agent}{ticket}{what} of {who} on {day}",
                agent = a.name
            )
        }
        None if p.imported => tr!(
            "versé du dépôt par {who} le {day}",
            "poured from the repository by {who} on {day}"
        ),
        None => tr!(
            "écrit à la main par {who} le {day}",
            "written by hand by {who} on {day}"
        ),
    };
    let standing = match e.standing {
        Standing::Accepted if e.untrusted => tr!(
            "accepté, sans qu’un autre membre l’ait gardé",
            "accepted, kept by no other member"
        ),
        Standing::Accepted => tr!("accepté", "accepted"),
        Standing::Proposed => tr!("proposé, jamais validé", "proposed, never validated"),
        Standing::Rejected => tr!("écarté", "set aside"),
    };
    let third = if p.third_party {
        tr!(
            " ; l’agent avait lu des données de tiers",
            "; the agent had read a third party’s data"
        )
    } else {
        String::new()
    };
    tr!(
        "> Provenance : mémoire de l’équipe « {team} », {by} ; {standing}{third}. Ramené en local.",
        "> Provenance: memory of the team “{team}”, {by}; {standing}{third}. Brought back home."
    )
}

/// The memory of `e` as it is written in the project's folder: its text, then the note of its provenance.
pub fn memory_home(e: &Entry, team: &str) -> Memory {
    let body = e.body.trim_end();
    let note = provenance_note(e, team);
    Memory {
        name: e.name.clone(),
        description: e.description.clone(),
        kind: e.kind,
        body: if body.is_empty() {
            note
        } else {
            format!("{body}\n\n{note}")
        },
    }
}

/// A memory of the preview: its name, and whether the folder has it already the same.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HomeMemory {
    pub name: String,
    pub same: bool,
}

/// The memories of `entries` in `dir`: (name, its text, there already the same). One whose name is not a memory's name
/// (it would leave the folder) is left out.
fn memory_plan(dir: &Path, entries: &[Entry], team: &str) -> Vec<(String, String, bool)> {
    let mut out = Vec::new();
    for e in entries {
        if memory::name_of(&e.name).ok().as_deref() != Some(e.name.as_str()) {
            log::warn!("bring home: memory « {} » left out: not a name", e.name);
            continue;
        }
        let text = memory::render(&memory_home(e, team));
        let same = std::fs::read_to_string(dir.join(format!("{}.md", e.name)))
            .ok()
            .as_deref()
            == Some(text.as_str());
        out.push((e.name.clone(), text, same));
    }
    out
}

/// Writes the memories of `entries` in `dir`, each with its provenance; those there already the same are left. (written,
/// the same).
pub fn write_memories(dir: &Path, entries: &[Entry], team: &str) -> Result<(usize, usize)> {
    if let Some(why) = crate::workflowfiles::unsafe_dir(dir) {
        bail!(why);
    }
    let plan = memory_plan(dir, entries, team);
    let (mut written, mut same) = (0, 0);
    for (name, text, there) in &plan {
        if *there {
            same += 1;
            continue;
        }
        std::fs::create_dir_all(dir)?;
        crate::paths::write_atomic(&dir.join(format!("{name}.md")), text.as_bytes())?;
        written += 1;
    }
    if written > 0 || (!plan.is_empty() && !dir.join(memory::INDEX).exists()) {
        memory::write_index(dir)?;
    }
    Ok((written, same))
}

/// The files of `.escouade/spec/`, `decisions/` and `documents/` of the team's copy and what becomes of each: to write,
/// there already the same, left (the project has it otherwise).
fn docs_plan(from: &Path, into: &Path) -> (Vec<String>, usize, Vec<Left>) {
    let mut left = Vec::new();
    let (mut write, mut same) = (Vec::new(), 0);
    if !from.join(crate::docs::ROOT).is_dir() {
        return (write, same, left);
    }
    for rel in docsmigrate::folder_files(from, &mut left) {
        let theirs = std::fs::read(from.join(crate::docs::ROOT).join(&rel));
        let ours = std::fs::read(into.join(crate::docs::ROOT).join(&rel));
        match (theirs, ours) {
            (Err(e), _) => left.push(Left {
                path: rel,
                why: format!("not read: {e}"),
            }),
            (Ok(a), Ok(b)) if a == b => same += 1,
            (Ok(_), Ok(_)) => left.push(Left {
                path: rel,
                why: "the project has this file already, otherwise: left as it is".into(),
            }),
            (Ok(_), Err(_)) => write.push(rel),
        }
    }
    (write, same, left)
}

/// A ticket of the preview.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HomeTicket {
    /// The id of its file (`<id>.yml`).
    pub id: String,
    pub key: String,
    pub title: String,
    pub column: Column,
    /// Its file says it already (a pass before).
    pub same: bool,
}

/// What « Ramener en local » would do, before it does anything.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HomePreview {
    pub project: String,
    pub name: String,
    pub team: String,
    pub team_name: String,
    /// The folder of the tickets' files, from the project's (`.escouade/tickets`).
    pub folder: String,
    pub tickets: Vec<HomeTicket>,
    /// The tickets « Ne pas partager » of this machine: they stay here, as before.
    pub locals: usize,
    /// The spec, the decisions and the documents written (relative to `.escouade/`), those there the same, those left.
    pub docs: Vec<String>,
    pub docs_same: usize,
    pub docs_left: Vec<Left>,
    /// The memories written in `.escouade/memory/`, each with its provenance.
    pub memories: Vec<HomeMemory>,
    /// The key `team` of `.escouade.yml` names this team: it goes.
    pub team_key: bool,
    /// What is lost (§11): it lives on the server alone, and is no content to keep.
    pub lost: Vec<String>,
    /// Nothing at all to write: a pass before did it.
    pub nothing: bool,
}

/// What it did.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BroughtHome {
    pub project: Project,
    pub folder: String,
    /// Tickets' files written, and those there already the same.
    pub tickets: usize,
    pub tickets_same: usize,
    /// The spec, the decisions and the documents written (relative to `.escouade/`), those the same, those left.
    pub docs: Vec<String>,
    pub docs_same: usize,
    pub docs_left: Vec<Left>,
    /// Memories written, and those there already the same.
    pub memories: usize,
    pub memories_same: usize,
    /// The key `team` of `.escouade.yml` was taken out.
    pub team_key: bool,
}

/// What the gesture loses (§11 of `docs/TEAM-MULTI.md`): what lives on the server alone.
pub fn lost() -> Vec<String> {
    vec![
        tr!(
            "l’historique des opérations du journal : le Kanban garde son état, pas chaque changement",
            "the history of the journal’s operations: the Kanban keeps its state, not each change"
        ),
        tr!(
            "les prises en cours : qui tient quel ticket",
            "the claims under way: who holds which ticket"
        ),
        tr!(
            "les commits nuls et les invitations",
            "the void commits and the invitations"
        ),
        tr!("les coûts envoyés à l’équipe", "the costs sent to the team"),
        tr!(
            "le fil de l’Overseer d’équipe",
            "the thread of the team’s Overseer"
        ),
        tr!(
            "les images et fichiers des tickets d’un collègue : ils n’ont jamais quitté son poste",
            "the images and files of a teammate’s tickets: they never left their machine"
        ),
    ]
}

/// A ticket of the team made one of its file: its team's state gone, its file's said.
fn made_shared(t: &Ticket, id: String, me: &Person) -> Ticket {
    let mut t = t.clone();
    let s = t.shared.take().unwrap_or_default();
    t.shared = Some(Shared {
        id,
        key: t.key.clone(),
        author: if s.author.name.is_empty() {
            me.clone()
        } else {
            s.author
        },
        mine: true,
        created: if s.created.is_empty() {
            sharing::iso(t.created_at)
        } else {
            s.created
        },
        ..Default::default()
    });
    t.team = None;
    t.team_local = false;
    t
}

/// The tickets of the project made its files': each with the text of its file and whether the file says it already.
struct TicketsPlan {
    /// (ticket, its file's id, its file's text, there already the same)
    items: Vec<(Ticket, String, String, bool)>,
    locals: usize,
}

fn tickets_plan(
    project_id: &str,
    all: &[Ticket],
    files: &BTreeMap<String, String>,
    me: &Person,
    now: &str,
) -> TicketsPlan {
    let from = poured_from(files);
    let mut converted: Vec<Ticket> = Vec::new();
    let mut locals = 0;
    for t in all.iter().filter(|t| t.project_id == project_id) {
        if t.team.is_some() && !t.team_local {
            converted.push(made_shared(t, file_id(t, &from), me));
        } else if t.team_local {
            locals += 1;
        }
    }
    // The tickets as they will be: the order of each (`after`) names its files.
    let mut after_all: Vec<Ticket> = all
        .iter()
        .filter(|t| !converted.iter().any(|c| c.id == t.id))
        .cloned()
        .collect();
    after_all.extend(converted.iter().cloned());
    let mut items = Vec::new();
    for t in converted {
        let id = t.shared.as_ref().map(|s| s.id.clone()).unwrap_or_default();
        let doc = sharing::file_of(&t, &after_all, me, now);
        let (text, same) = match files.get(&id) {
            Some(have) if !sharing::is_frozen(have) => match sharing::read(have) {
                Read::Ok(f, _) if f.same(&doc) => (have.clone(), true),
                _ => (sharing::write(&doc), false),
            },
            _ => (sharing::write(&doc), false),
        };
        items.push((t, id, text, same));
    }
    TicketsPlan { items, locals }
}

impl Core {
    /// The project of a team, as « Ramener en local » takes it: its team and its journal; refused for another.
    fn team_home_project(&self, project_id: &str) -> Result<(Project, String)> {
        let project = self.project(project_id)?;
        match (&project.team, &project.team_project) {
            (Some(team), Some(_)) => {
                let team = team.clone();
                Ok((project, team))
            }
            _ => bail!(tr!(
                "« {name} » n’est pas un projet d’équipe : son Kanban est déjà local.",
                "“{name}” is not a team’s project: its Kanban is local already.",
                name = project.name
            )),
        }
    }

    fn team_home_team_name(&self, team: &str) -> String {
        self.teams_link()
            .and_then(|t| t.list_known().into_iter().find(|v| v.id == team))
            .map(|v| v.name)
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| team.to_string())
    }

    /// The memories this member reads of the team's project, with their provenance, as this machine keeps them.
    fn team_home_memories(&self, project_id: &str) -> Vec<Entry> {
        self.team_memory_manifest(project_id)
            .memories
            .into_values()
            .filter(|e| !e.removed)
            .collect()
    }

    /// Whether `.escouade.yml` names this team (its key `team` goes with the gesture).
    fn team_home_names_team(project: &Project, team: &str) -> bool {
        project.shared.team.as_ref().is_some_and(|h| h.team == team)
    }

    /// The confirmation of « Ramener en local » (MT-0): what is written, what is lost. Nothing is done, nothing read
    /// from the server.
    pub(crate) async fn team_home_preview(&self, project_id: &str) -> Result<HomePreview> {
        let (project, team) = self.team_home_project(project_id)?;
        let team_name = self.team_home_team_name(&team);
        let dir = sharing::dir_of(&project);
        if let Some(why) = crate::workflowfiles::unsafe_dir(&dir) {
            bail!(why);
        }
        let files = sharing::read_dir(&dir).ok_or_else(|| anyhow!(sharing::too_many_files()))?;
        let me = self.me_in(&project);
        let all = self.tickets.read().clone();
        let plan = tickets_plan(project_id, &all, &files, &me, &sharing::iso(now_ms()));
        let tickets: Vec<HomeTicket> = plan
            .items
            .iter()
            .map(|(t, id, _, same)| HomeTicket {
                id: id.clone(),
                key: t.key.clone(),
                title: t.title.clone(),
                column: t.column,
                same: *same,
            })
            .collect();
        let (docs, docs_same, docs_left) = docs_plan(
            &self.team_docs_root(project_id),
            &crate::docsbranch::base_of(&project),
        );
        let memories: Vec<HomeMemory> = memory_plan(
            &memory::dir_of(&project),
            &self.team_home_memories(project_id),
            &team_name,
        )
        .into_iter()
        .map(|(name, _, same)| HomeMemory { name, same })
        .collect();
        let nothing =
            tickets.iter().all(|t| t.same) && docs.is_empty() && memories.iter().all(|m| m.same);
        Ok(HomePreview {
            project: project.id.clone(),
            name: project.name.clone(),
            team_name,
            folder: crate::teampour::relative_folder(&project),
            tickets,
            locals: plan.locals,
            docs,
            docs_same,
            docs_left,
            memories,
            team_key: Self::team_home_names_team(&project, &team),
            lost: lost(),
            nothing,
            team,
        })
    }

    /// « Ramener en local » (MT-0): the team's project written into its folder from this machine's copy, then its Kanban
    /// made local. The server is neither read nor written.
    pub(crate) async fn team_home(self: &Arc<Self>, project_id: &str) -> Result<BroughtHome> {
        // No pass of the team's Kanban nor of its docs meanwhile: what they hold is what goes.
        let _board = crate::teamboard::board_lock().await;
        let one = crate::teamdocs::pass_lock(project_id);
        let _docs = one.lock().await;
        let (project, team) = self.team_home_project(project_id)?;
        let team_name = self.team_home_team_name(&team);
        let dir = sharing::dir_of(&project);
        if let Some(why) = crate::workflowfiles::unsafe_dir(&dir) {
            bail!(why);
        }
        let files = sharing::read_dir(&dir).ok_or_else(|| anyhow!(sharing::too_many_files()))?;
        let me = self.me_in(&project);
        let all = self.tickets.read().clone();
        let plan = tickets_plan(project_id, &all, &files, &me, &sharing::iso(now_ms()));

        // 1. The tickets' files, before the project leaves its team: its files are then read again (`sync_shared`),
        //    and must say its tickets already.
        let (mut written, mut same) = (0, 0);
        for (_, id, text, there) in &plan.items {
            if *there {
                same += 1;
                continue;
            }
            std::fs::create_dir_all(&dir)?;
            crate::paths::write_atomic(&dir.join(format!("{id}.yml")), text.as_bytes())?;
            written += 1;
        }

        // 2. The spec, the decisions and the documents of the team's copy, where the project has none.
        let root = self.team_docs_root(project_id);
        let mut j = Journal::default();
        if root.join(crate::docs::ROOT).is_dir() {
            docsmigrate::bring(
                &Source::Folder {
                    kind: "team",
                    dir: root,
                },
                &crate::docsbranch::base_of(&project),
                &mut j,
            )
            .await;
        }

        // 3. The memory, each with its provenance.
        let (memories, memories_same) = write_memories(
            &memory::dir_of(&project),
            &self.team_home_memories(project_id),
            &team_name,
        )?;

        // 4. The Kanban made local: the tickets their files', the project of no team.
        let changed: Vec<String> = {
            let mut tickets = self.tickets.write();
            let mut changed = Vec::new();
            for (conv, _, text, _) in &plan.items {
                if let Some(t) = tickets.iter_mut().find(|t| t.id == conv.id) {
                    let mut s = conv.shared.clone().unwrap_or_default();
                    s.seen = sharing::fingerprint(text);
                    t.shared = Some(s);
                    t.team = None;
                    t.team_local = false;
                    changed.push(t.id.clone());
                }
            }
            for t in tickets
                .iter_mut()
                .filter(|t| t.project_id == project_id && t.team_local)
            {
                t.team_local = false;
                changed.push(t.id.clone());
            }
            changed
        };
        let named = Self::team_home_names_team(&project, &team);
        let project = {
            let mut projects = self.projects.write();
            let p = projects
                .iter_mut()
                .find(|p| p.id == project_id)
                .ok_or_else(crate::core::project_not_found)?;
            p.team = None;
            p.team_project = None;
            p.shared.seen = None;
            p.clone()
        };
        let mut team_key = false;
        if named {
            match self.write_team_key(project_id, None) {
                Ok(done) => team_key = done,
                Err(e) => log::warn!("bring home: the key team not taken out: {e:#}"),
            }
        }
        self.team_share_forget(project_id);
        self.hub.emit(UiEvent::Project {
            project: project.clone(),
        });
        for id in &changed {
            if let Ok(ticket) = self.ticket(id) {
                self.hub.emit(UiEvent::Ticket { ticket });
            }
        }
        // The images and files this machine has of each, beside its file.
        for (conv, id, text, _) in &plan.items {
            if let Err(e) = self.write_shared_file(&dir, id, text, &conv.id) {
                log::warn!("bring home: {id}: its images not copied: {e:#}");
            }
        }
        self.request_save();
        self.settle_locks();
        self.memory_changed(project_id);
        self.sync_shared(project_id);
        Ok(BroughtHome {
            project: self.project(project_id)?,
            folder: crate::teampour::relative_folder(&project),
            tickets: written,
            tickets_same: same,
            docs: j.copied,
            docs_same: j.same,
            docs_left: j.left,
            memories,
            memories_same,
            team_key,
        })
    }
}

/// A ticket's file as `sharing` would read it, for the tests.
#[cfg(test)]
pub(crate) fn read_file(dir: &Path, id: &str) -> Option<sharing::TicketDoc> {
    let text = std::fs::read_to_string(dir.join(format!("{id}.yml"))).ok()?;
    match sharing::read(&text) {
        Read::Ok(f, _) => Some(*f),
        _ => None,
    }
}

#[cfg(test)]
#[path = "teamhome_tests.rs"]
mod tests;
