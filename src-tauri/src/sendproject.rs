//! « Envoyer sur un serveur… » (ESC-8, `docs/REMOTE.md`, « Envoyer un projet sur un serveur »), the computer's side: what
//! the screen says before the send (`plan`: the address and the branch the server clones, the commits not pushed, the
//! tickets by column, the settings copied, who the user is), the Kanban as it leaves (`export`), the bytes of a joined
//! file or of a git bundle, and « Déplacer » (`mark`: each ticket sent is « Sur {serveur} » here and no longer starts).
//!
//! The window carries what these give to the server's own commands (`receiveproject`) through its connection to that
//! space: the Kanban goes by the remote API, in the tunnel, never by files of the repository. The server's side is a
//! computer's alone and journaled; no tool of the MCP server sends a project nor a Kanban.

use crate::core::Core;
use crate::model::*;
use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::path::Path;
use std::sync::Arc;

/// The largest git bundle sent (a repository without `origin`): under the remote API's largest raw body (64 MB).
pub const MAX_BUNDLE: u64 = 60 << 20;
/// The largest joined file (or image) sent with its ticket: a larger one stays on this computer, and its line says so.
pub const MAX_FILE: u64 = 20 << 20;

/// The keys of a project's settings kept by this computer's core that go with it (`Project`'s JSON): its name and
/// colour, its tile, its harness and the board's model, its parts, « Projet privé », its worktrees and branches. Not
/// its accounts (`account`, `remoteControl`), its integrations (their secrets), its chef (an agent of this computer),
/// its folders of agents, its logo nor its paths of this machine.
pub const COPIED: &[&str] = &[
    "name",
    "color",
    "tileLetters",
    "tileLabel",
    "tileLabelText",
    "userName",
    "shareNew",
    "worktreePerAgent",
    "runCommands",
    "board",
    "worktreeCopy",
    "worktreeSetup",
    "worktreeTeardown",
    "commitMode",
    "worktreeAtFirstMessage",
    "worktreeBase",
    "worktreeDir",
    "agentBranchPrefix",
    "ticketBranchPrefix",
    "engine",
    "private",
    "docsBranch",
    "sharedOnLimit",
    "workflowsInRepo",
    "workflowsAutoRead",
    "workflowsEnabled",
    "memoryReviewOff",
    "gitFetch",
    "parts",
];

/// Why a ticket sent with « Déplacer » does not start here.
pub fn sent_refusal(name: &str) -> String {
    tr!(
        "Ce ticket est sur {name} : il se lance là-bas. « Reprendre ici » le ramène sur ce poste.",
        "This ticket is on {name}: it runs there. “Take back here” brings it back to this computer."
    )
}

/// The columns the screen offers, « En revue » with « À tester ».
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Part {
    Todo,
    Doing,
    Review,
    Done,
}

pub fn part_of(c: Column) -> Part {
    match c {
        Column::Todo => Part::Todo,
        Column::Doing => Part::Doing,
        Column::Review | Column::Pr => Part::Review,
        Column::Done => Part::Done,
    }
}

/// Who the user is on this computer: the server adopts it, so that the tickets are the user's there too.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Identity {
    pub id: String,
    pub name: String,
}

/// The tickets of the project by column, as the screen counts them (`running`: « En cours » whose agent works here).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Counts {
    pub todo: u32,
    pub doing: u32,
    pub running: u32,
    pub review: u32,
    pub done: u32,
}

/// What the screen says before the send.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub project_id: String,
    pub name: String,
    pub color: String,
    /// The address of `origin`; none: the repository goes as a bundle.
    pub origin: Option<String>,
    /// The branch checked out, which the server checks out too.
    pub branch: String,
    /// Commits of the branch its remote does not have (as last fetched).
    pub ahead: u32,
    /// The branch was never pushed (no upstream, or one gone): the server clones the remote's default branch.
    pub unpublished: bool,
    /// Files changed and not committed.
    pub dirty: u32,
    /// A project of several repositories: not sent (one repository per project here).
    pub multi: bool,
    pub counts: Counts,
    /// Tickets that do not go by the API: shared through the repository (they follow it), the team's (they stay with
    /// the team), already on a server.
    pub shared: u32,
    pub team: u32,
    pub sent: u32,
    /// Joined files and images of the tickets, and how many stay here for their size.
    pub attachments: u32,
    pub kept: u32,
    pub identity: Identity,
    /// The settings that go (`COPIED`), as JSON.
    pub settings: Value,
    pub bundle_max: u64,
    pub file_max: u64,
}

/// A ticket as it leaves: the ticket (made clean of what is this computer's alone), whether its agent works here, and
/// the joined files that stay here for their size.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SentTicket {
    pub ticket: Ticket,
    pub running: bool,
    pub kept: Vec<String>,
}

/// The Kanban as it leaves, and what stayed out of it.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Export {
    pub tickets: Vec<SentTicket>,
    pub shared: u32,
    pub team: u32,
    pub sent: u32,
}

/// The settings of `p` that go (`COPIED`).
pub fn settings_copy(p: &Project) -> Value {
    let all = serde_json::to_value(p).unwrap_or(Value::Null);
    let mut out = Map::new();
    if let Value::Object(m) = all {
        for k in COPIED {
            if let Some(v) = m.get(*k) {
                out.insert((*k).to_string(), v.clone());
            }
        }
    }
    Value::Object(out)
}

/// `p` with the settings `copy` brought (`COPIED` alone, whatever else it holds): its id, its folder and the rest stay.
/// The key's number never goes back.
pub fn with_settings(p: &Project, copy: &Value) -> Result<Project> {
    let mut all = serde_json::to_value(p)?;
    if let (Value::Object(m), Value::Object(c)) = (&mut all, copy) {
        for k in COPIED {
            if let Some(v) = c.get(*k) {
                m.insert((*k).to_string(), v.clone());
            }
        }
    }
    let mut out: Project = serde_json::from_value(all)?;
    out.board.next_number = out.board.next_number.max(p.board.next_number);
    Ok(out)
}

/// A ticket of the shared files (ESC-190), of a team's Kanban, or already sent: not by the API.
fn stays(t: &Ticket) -> Option<&'static str> {
    if t.sent_to.is_some() {
        Some("sent")
    } else if t.team.is_some() {
        Some("team")
    } else if t.shared.is_some() {
        Some("shared")
    } else {
        None
    }
}

/// The ticket as it goes: no agent, no account, nothing of an outside service, its pull request nor its share.
pub fn clean(t: &Ticket) -> Ticket {
    Ticket {
        agent_id: None,
        account: String::new(),
        account_lost: None,
        external: None,
        pr: None,
        pushed: None,
        shared: None,
        team: None,
        team_local: false,
        former_keys: Vec::new(),
        folder: None,
        scheduled: None,
        sent_to: None,
        step: None,
        forced: false,
        reminded: false,
        remote_off: false,
        ..t.clone()
    }
}

/// The size of a joined file of a ticket, none when it is gone.
fn size_of(dir: &Path, file: &str, image: bool) -> Option<u64> {
    let path = if image {
        crate::ticketimages::plain_name(file).then(|| dir.join(file))?
    } else {
        crate::ticketfiles::present(dir, file)?
    };
    std::fs::metadata(path).ok().map(|m| m.len())
}

impl Core {
    /// What the screen says before the send.
    pub async fn send_plan(self: &Arc<Self>, project_id: &str) -> Result<Plan> {
        self.ensure_identity().await;
        let p = self.project(project_id)?;
        let origin = crate::git::remote_url(&p.path, "origin")
            .await
            .filter(|u| !u.trim().is_empty());
        let branch = crate::git::current_branch(&p.path).await;
        let st = crate::git::status(&p.path).await.ok();
        let (ahead, unpublished, dirty) = match &st {
            Some(st) => {
                let unpublished = origin.is_some() && (st.upstream.is_none() || st.upstream_gone);
                (st.ahead, unpublished, st.entries.len() as u32)
            }
            None => (0, false, 0),
        };
        let tickets: Vec<Ticket> = self
            .tickets
            .read()
            .iter()
            .filter(|t| t.project_id == p.id)
            .cloned()
            .collect();
        let mut counts = Counts::default();
        let (mut shared, mut team, mut sent, mut attachments, mut kept) = (0, 0, 0, 0, 0);
        for t in &tickets {
            match stays(t) {
                Some("sent") => sent += 1,
                Some("team") => team += 1,
                Some(_) => shared += 1,
                None => {
                    match part_of(t.column) {
                        Part::Todo => counts.todo += 1,
                        Part::Doing => {
                            counts.doing += 1;
                            if self.running_here(t) {
                                counts.running += 1;
                            }
                        }
                        Part::Review => counts.review += 1,
                        Part::Done => counts.done += 1,
                    }
                    let dir = self.data.ticket_dir(&t.id);
                    let sizes = t
                        .images
                        .iter()
                        .map(|i| size_of(&dir, &i.file, true))
                        .chain(t.files.iter().map(|f| size_of(&dir, &f.file, false)));
                    for s in sizes.flatten() {
                        attachments += 1;
                        if s > MAX_FILE {
                            kept += 1;
                        }
                    }
                }
            }
        }
        let me = self.me_in(&p);
        let identity = Identity {
            id: self.settings.read().user_id.clone(),
            name: me.name,
        };
        Ok(Plan {
            project_id: p.id.clone(),
            name: p.name.clone(),
            color: p.color.clone(),
            origin,
            branch,
            ahead,
            unpublished,
            dirty,
            multi: p.is_multi(),
            counts,
            shared,
            team,
            sent,
            attachments,
            kept,
            identity,
            settings: settings_copy(&p),
            bundle_max: MAX_BUNDLE,
            file_max: MAX_FILE,
        })
    }

    /// « En cours » with its agent at work on this computer.
    fn running_here(&self, t: &Ticket) -> bool {
        t.column == Column::Doing
            && t.agent_id
                .as_deref()
                .and_then(|a| self.live_agent(a))
                .is_some_and(|m| !m.archived)
    }

    /// « Pousser d'abord »: the branch checked out pushed to its remote (published there when it never was).
    pub async fn send_push(&self, project_id: &str) -> Result<String> {
        let p = self.project(project_id)?;
        crate::git::push(&p.path).await
    }

    /// The Kanban as it leaves, the columns `parts` alone, in the board's order: its tickets clean of what is this
    /// computer's, their dependencies by their ids here (the server makes them its own), the joined files too large
    /// named.
    pub fn send_export(&self, project_id: &str, parts: &[Part]) -> Result<Export> {
        let p = self.project(project_id)?;
        let mut out = Export::default();
        let mut tickets: Vec<Ticket> = self
            .tickets
            .read()
            .iter()
            .filter(|t| t.project_id == p.id)
            .cloned()
            .collect();
        tickets.sort_by_key(|t| (t.column, t.rank, t.created_at));
        for t in tickets {
            match stays(&t) {
                Some("sent") => out.sent += 1,
                Some("team") => out.team += 1,
                Some(_) => out.shared += 1,
                None if parts.contains(&part_of(t.column)) => {
                    let dir = self.data.ticket_dir(&t.id);
                    let mut ticket = clean(&t);
                    let mut kept = Vec::new();
                    ticket
                        .images
                        .retain(|i| match size_of(&dir, &i.file, true) {
                            Some(s) if s <= MAX_FILE => true,
                            Some(_) => {
                                kept.push(i.name.clone());
                                false
                            }
                            None => false,
                        });
                    ticket
                        .files
                        .retain(|f| match size_of(&dir, &f.file, false) {
                            Some(s) if s <= MAX_FILE => true,
                            Some(_) => {
                                kept.push(f.name.clone());
                                false
                            }
                            None => false,
                        });
                    out.tickets.push(SentTicket {
                        running: self.running_here(&t),
                        ticket,
                        kept,
                    });
                }
                None => {}
            }
        }
        Ok(out)
    }

    /// The bytes of the joined file (or image) `file` of a ticket of `project_id`: one it lists, never a path out of
    /// its folder, never one above `MAX_FILE`.
    pub fn send_file(&self, project_id: &str, ticket_id: &str, file: &str) -> Result<Vec<u8>> {
        let t = self.ticket(ticket_id)?;
        if t.project_id != project_id {
            bail!(crate::tickets::ticket_not_found());
        }
        let dir = self.data.ticket_dir(&t.id);
        let path = if t.images.iter().any(|i| i.file == file) {
            crate::ticketimages::plain_name(file).then(|| dir.join(file))
        } else if t.files.iter().any(|f| f.file == file) {
            crate::ticketfiles::present(&dir, file)
        } else {
            None
        };
        let Some(path) = path else {
            bail!(tr!(
                "Ce fichier n’est pas joint à ce ticket.",
                "This file isn’t joined to this ticket."
            ));
        };
        let size = std::fs::metadata(&path)?.len();
        if size > MAX_FILE {
            bail!(too_big_file(size));
        }
        Ok(std::fs::read(path)?)
    }

    /// The repository as a git bundle (every branch and tag), for a project without `origin`: refused above
    /// `MAX_BUNDLE`.
    pub async fn send_bundle(&self, project_id: &str) -> Result<Vec<u8>> {
        let p = self.project(project_id)?;
        let dir = self.data.root().join("tmp");
        std::fs::create_dir_all(&dir)?;
        let file = dir.join(format!("send-{}.bundle", new_id()));
        let path = file.to_string_lossy().to_string();
        let made = crate::git::run(&p.path, &["bundle", "create", &path, "--all"]).await;
        let out = (|| -> Result<Vec<u8>> {
            made?;
            let size = std::fs::metadata(&file)?.len();
            if size > MAX_BUNDLE {
                bail!(too_big_bundle(size));
            }
            Ok(std::fs::read(&file)?)
        })();
        let _ = std::fs::remove_file(&file);
        out
    }

    /// « Déplacer »: each ticket of `ids` (of `project_id`) is « Sur {name} » here and no longer starts; one whose agent
    /// works here goes on to the end of its turn, never started again. How many were marked.
    pub fn send_mark(
        self: &Arc<Self>,
        project_id: &str,
        ids: &[String],
        server: &str,
        name: &str,
    ) -> Result<u32> {
        let at = now_ms();
        let mut n = 0;
        for id in ids {
            let r = self.edit_ticket(id, |t| {
                if t.project_id != project_id {
                    bail!(crate::tickets::ticket_not_found());
                }
                t.sent_to = Some(SentTo {
                    server: server.to_string(),
                    name: name.to_string(),
                    at,
                });
                t.forced = false;
                Ok(())
            });
            if r.is_ok() {
                n += 1;
            }
        }
        self.schedule();
        Ok(n)
    }

    /// « Reprendre ici »: a ticket sent with « Déplacer » is this board's again.
    pub fn ticket_take_back(&self, id: &str) -> Result<Ticket> {
        let t = self.edit_ticket(id, |t| {
            t.sent_to = None;
            Ok(t.clone())
        })?;
        Ok(t)
    }
}

fn mb(bytes: u64) -> String {
    format!("{:.1}", bytes as f64 / (1024.0 * 1024.0))
}

pub fn too_big_bundle(size: u64) -> String {
    let (size, max) = (mb(size), MAX_BUNDLE >> 20);
    tr!(
        "Le dépôt fait {size} Mo en bundle, au-delà de {max} Mo : donne-lui un origin et pousse-le, le serveur le clonera.",
        "The repository is {size} MB as a bundle, over {max} MB: give it an origin and push it, the server will clone it."
    )
}

pub fn too_big_file(size: u64) -> String {
    let (size, max) = (mb(size), MAX_FILE >> 20);
    tr!(
        "Ce fichier fait {size} Mo, au-delà de {max} Mo : il reste sur ce poste.",
        "This file is {size} MB, over {max} MB: it stays on this computer."
    )
}
