//! « Partager avec l'équipe » en un geste (TU-1, `docs/TEAM-UX.md` §5, « Commun aux trois »): a project of this
//! device made a project of a team by one gesture, after one preview. The four gestures of before, chained:
//!
//! 1. **List** (`list`): the project written in the team's list (`team_project_put`), its address read from the
//!    remotes of its repository (the `origin` by default, another of its remotes when chosen; never an address the
//!    window types). A project the list holds already (one of its remotes is there) is not written twice.
//! 2. **Attach** (`attach`): the project made the team's and the key `team` of its `.escouade.yml` written
//!    (`project_set_team`).
//! 3. **Kanban** (`board`): its Kanban made the team's (`project_link_team_board`): the one the list names, or a new
//!    journal written in the list's entry.
//! 4. **Pour** (`pour`): its tickets, and the docs when the team has none yet, poured (`project_team_pour`).
//!
//! - **Each step can be played again without a double**: it looks at what is done before it does it, and says
//!   « already » when nothing was left to do. Pouring twice writes the same objects (`teampour`).
//! - **The progress** goes out step by step (`UiEvent::TeamShare`: running, done or already, failed).
//! - **A stop** (offline, a refusal of the server) keeps the state of the gesture in `team-share.json` of the project's
//!   data: `team_share_resume`, or `team_share` called again, takes it up where it stopped. Done, the file goes.
//! - **What the user does after** is given, never done: commit `.escouade.yml` (with its diff) and take
//!   `.escouade/tickets/` out of the repository (`git rm`).
//! - **A member does not share** a project the list does not hold (the preview says so, the gesture is refused): they
//!   propose it (TU-3, `teampropose`). Once an administrator accepted it, the list holds it with its Kanban, and the
//!   member's device shares it: the first step is then « already ».

use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;

use anyhow::{anyhow, bail, Result};
use escouade_team::catalog::{self, Listed, Repo};
use serde::{Deserialize, Serialize};

use crate::core::Core;
use crate::model::{now_ms, Project, UiEvent};
use crate::projectfile::FILE;
use crate::team_projects::RepoView;
use crate::teampour::{PourPreview, Poured};

/// A step of the gesture, in its order.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "camelCase")]
pub enum ShareStep {
    List,
    Attach,
    Board,
    Pour,
}

pub const STEPS: [ShareStep; 4] = [
    ShareStep::List,
    ShareStep::Attach,
    ShareStep::Board,
    ShareStep::Pour,
];

/// How a step ended.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum StepStatus {
    Running,
    /// It did what it had to.
    Done,
    /// It was done already (played again): nothing written.
    Already,
    Failed,
}

/// A remote of a repository of the project, as the preview shows it.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RemoteView {
    /// Its name (`origin`, `upstream`…).
    pub name: String,
    #[serde(flatten)]
    pub repo: RepoView,
    /// An https or ssh address the team can clone; a local path, a `file://`… cannot.
    pub usable: bool,
}

/// A repository of the project and its remotes.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RepoRemotes {
    /// Its folder in the project (ESC-169); empty: the project's own.
    pub folder: String,
    pub remotes: Vec<RemoteView>,
    /// The address that goes in the list: the `origin`'s when it is usable, else the first usable one.
    pub address: Option<String>,
}

/// What stops the gesture, or a part of it.
#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum BlockKind {
    /// This device is not in the team.
    NotInTeam,
    /// A member proposes, an administrator shares (TU-3): « Proposer à l'équipe ».
    Member,
    /// A private project never leaves this device.
    Private,
    /// No remote in https or ssh: the team would not know where to clone it.
    NoRemote,
    /// The project is another team's.
    OtherTeam,
    /// The team keeps its shared memory in the repository: it does not go (the rest does). Its name kept from before
    /// ESC-848, when the spec went too.
    DocsInRepo,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Block {
    pub kind: BlockKind,
    pub reason: String,
    /// It stops the whole gesture (else only a part of what goes: the docs).
    pub stops: bool,
}

/// What the gesture chooses (the preview's checks). Left out: the `origin`, the files, the docs, no ticket of this
/// machine.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct ShareChoice {
    /// The address of the main repository, one of its remotes' (the preview's `address` when none).
    pub address: Option<String>,
    /// The project's name in the list; none: its own.
    pub name: Option<String>,
    /// The tickets of `.escouade/tickets/`.
    pub files: bool,
    /// The tickets of this machine that go (their ids).
    pub tickets: Vec<String>,
    /// The docs and the memory, when the team has none on its server yet.
    pub docs: bool,
}

impl Default for ShareChoice {
    fn default() -> Self {
        ShareChoice {
            address: None,
            name: None,
            files: true,
            tickets: Vec::new(),
            docs: true,
        }
    }
}

/// Where a gesture stopped.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Stopped {
    pub step: ShareStep,
    pub error: String,
}

/// The state of a gesture under way, kept until it is done (`team-share.json`).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ShareState {
    pub team: String,
    pub choice: ShareChoice,
    /// The project's entry in the team's list, once written.
    pub item: Option<String>,
    pub done: Vec<ShareStep>,
    pub stopped: Option<Stopped>,
    pub at: i64,
}

/// The one preview of the gesture.
#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SharePreview {
    pub project: String,
    pub name: String,
    pub team: String,
    pub team_name: String,
    /// The repositories of the project and their remotes.
    pub repos: Vec<RepoRemotes>,
    /// The address of the main repository that goes in the list (`origin` by default).
    pub address: Option<String>,
    /// What « Verser » would pour.
    pub pour: PourPreview,
    /// How many members the team has (devices left out).
    pub members: usize,
    /// This device's member is an administrator of the team.
    pub admin: bool,
    /// The entry of the team's list that holds the project already.
    pub listed: Option<String>,
    /// The four steps are done: the project is the team's.
    pub shared: bool,
    pub blocks: Vec<Block>,
    /// A gesture that stopped, to take up.
    pub resume: Option<ShareState>,
    /// A member's proposal of the project to this team (TU-3): waiting, accepted, or refused with its reason.
    pub proposal: Option<crate::teampropose::MyProposal>,
}

/// A step as the gesture ended it.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct StepReport {
    pub step: ShareStep,
    pub status: StepStatus,
}

/// `.escouade.yml` to commit: its diff.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CommitFile {
    pub path: String,
    /// The file is new to git (no diff to HEAD: all its lines are added).
    pub new: bool,
    pub diff: String,
}

/// `.escouade/tickets/` to take out of the repository.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RemoveTickets {
    /// From the project's folder.
    pub folder: String,
    /// Its files git follows (none: only on the disk).
    pub tracked: Vec<String>,
    /// What does it, for whoever types it (`git rm -r -- .escouade/tickets`).
    pub command: String,
}

/// What the user does after the gesture, given and never done.
#[derive(Clone, Debug, Serialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct FollowUps {
    pub commit: Option<CommitFile>,
    pub remove: Option<RemoveTickets>,
}

/// What the gesture did.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShareDone {
    pub project: Project,
    /// The project's entry in the team's list.
    pub item: String,
    pub steps: Vec<StepReport>,
    pub poured: Poured,
    pub follow_ups: FollowUps,
}

/// The projects whose gesture runs now: one at a time each.
static RUNNING: parking_lot::Mutex<Option<HashSet<String>>> = parking_lot::Mutex::new(None);

struct Running(String);

impl Running {
    fn take(project: &str) -> Result<Running> {
        let mut running = RUNNING.lock();
        if !running
            .get_or_insert_with(HashSet::new)
            .insert(project.to_string())
        {
            bail!(tr!(
                "Ce projet est déjà en train d’être partagé.",
                "This project is being shared already."
            ));
        }
        Ok(Running(project.to_string()))
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        if let Some(r) = RUNNING.lock().as_mut() {
            r.remove(&self.0);
        }
    }
}

/// A gesture of this project runs now: the gestures it chains keep their toasts, its bubble says each step (TU-4).
pub fn sharing(project: &str) -> bool {
    RUNNING.lock().as_ref().is_some_and(|r| r.contains(project))
}

/// Called before each step in the tests: what makes the server unreachable, or refuses, between two steps.
#[cfg(test)]
pub(crate) type BeforeStep = Box<dyn Fn(&str, ShareStep) -> Result<()> + Send + Sync>;
#[cfg(test)]
pub(crate) static BEFORE_STEP: parking_lot::Mutex<Vec<(String, BeforeStep)>> =
    parking_lot::Mutex::new(Vec::new());

#[cfg(test)]
fn before_step(project: &str, step: ShareStep) -> Result<()> {
    let hooks = BEFORE_STEP.lock();
    for (p, f) in hooks.iter() {
        if p == project {
            f(project, step)?;
        }
    }
    Ok(())
}

#[cfg(not(test))]
fn before_step(_: &str, _: ShareStep) -> Result<()> {
    Ok(())
}

/// The remotes of a folder's repository.
async fn remotes_of(dir: &Path) -> Vec<RemoteView> {
    let dir = dir.to_string_lossy().to_string();
    let mut out = Vec::new();
    for name in crate::git::remotes(&dir).await {
        let Some(url) = crate::git::remote_url(&dir, &name).await else {
            continue;
        };
        out.push(RemoteView {
            usable: catalog::address(&url).is_ok(),
            repo: crate::team_projects::repo_view(&url, ""),
            name,
        });
    }
    out
}

/// The repositories of the project and their remotes (the main one first).
pub async fn repos_of(project: &Project) -> Vec<RepoRemotes> {
    let dirs = crate::team_projects::repo_dirs(project);
    let mut out = Vec::new();
    for (i, dir) in dirs.iter().enumerate() {
        let remotes = remotes_of(dir).await;
        let address = remotes
            .iter()
            .find(|r| r.usable && r.name == "origin")
            .or_else(|| remotes.iter().find(|r| r.usable))
            .map(|r| r.repo.url.clone());
        out.push(RepoRemotes {
            folder: project.repos.get(i).cloned().unwrap_or_default(),
            remotes,
            address,
        });
    }
    out
}

/// The repositories that go in the list: the main one at `address` (one of its usable remotes), the others at theirs.
pub(crate) fn listed_repos(repos: &[RepoRemotes], address: Option<&str>) -> Result<Vec<Repo>> {
    let mut out = Vec::new();
    for (i, r) in repos.iter().enumerate() {
        let url = match (i, address) {
            (0, Some(a)) => {
                let a = a.trim();
                let found = r.remotes.iter().find(|x| {
                    x.usable
                        && (x.repo.url == a
                            || catalog::key(&x.repo.url)
                                .is_some_and(|k| Some(k) == catalog::key(a)))
                });
                match found {
                    Some(x) => x.repo.url.clone(),
                    None => bail!(tr!(
                        "Cette adresse n’est pas celle d’un remote du dépôt : {a}",
                        "This address is not one of the repository’s remotes: {a}"
                    )),
                }
            }
            _ => match &r.address {
                Some(a) => a.clone(),
                None if i == 0 => bail!(no_remote()),
                None => continue,
            },
        };
        out.push(Repo {
            url,
            folder: r.folder.clone(),
        });
    }
    Ok(out)
}

fn no_remote() -> String {
    tr!(
        "Le dépôt n’a pas de remote https ou ssh : l’équipe ne saurait pas où le cloner.",
        "The repository has no https or ssh remote: the team would not know where to clone it."
    )
}

fn step_name(step: ShareStep) -> String {
    match step {
        ShareStep::List => tr!("ajouter à la liste", "add to the list"),
        ShareStep::Attach => tr!("rattacher", "attach"),
        ShareStep::Board => tr!("inscrire le Kanban", "register the Kanban"),
        ShareStep::Pour => tr!("verser", "pour"),
    }
}

impl Core {
    fn share_file(&self, project_id: &str) -> std::path::PathBuf {
        self.data.project_files(project_id).join("team-share.json")
    }

    /// The gesture under way of a project, when one stopped.
    pub(crate) fn team_share_state(&self, project_id: &str) -> Option<ShareState> {
        let text = std::fs::read_to_string(self.share_file(project_id)).ok()?;
        serde_json::from_str(&text).ok()
    }

    /// The state of a gesture under way forgotten (« Ramener en local », MT-0: the project is of no team any more).
    pub(crate) fn team_share_forget(&self, project_id: &str) {
        self.share_save(project_id, None);
    }

    fn share_save(&self, project_id: &str, state: Option<&ShareState>) {
        let file = self.share_file(project_id);
        let done = match state {
            None => match std::fs::remove_file(&file) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            },
            Some(s) => file
                .parent()
                .map(std::fs::create_dir_all)
                .unwrap_or(Ok(()))
                .and_then(|_| {
                    std::fs::write(&file, serde_json::to_vec_pretty(s).unwrap_or_default())
                }),
        };
        if let Err(e) = done {
            log::warn!("team share of {project_id}: its state not kept: {e}");
        }
    }

    fn share_emit(
        &self,
        project_id: &str,
        team: &str,
        step: ShareStep,
        status: StepStatus,
        error: Option<String>,
    ) {
        self.hub.emit(UiEvent::TeamShare {
            project_id: project_id.to_string(),
            team: team.to_string(),
            step,
            status,
            error,
        });
    }

    /// The one preview of « Partager avec l'équipe »: the address read from the remotes, what would be poured, the
    /// team's members, and what stops it, with its reason. Offline, the team's list as this device read it last.
    pub(crate) async fn team_share_preview(
        self: &Arc<Self>,
        project_id: &str,
        team_id: &str,
    ) -> Result<SharePreview> {
        let project = self.project(project_id)?;
        let teams = self.teams_link().ok_or_else(|| anyhow!("no teams"))?;
        let mut blocks = Vec::new();
        let place = teams.place_of(team_id);
        let of = match place {
            Some(_) => Some(teams.catalog(team_id).await.map_err(|e| anyhow!(e))?),
            None => {
                blocks.push(Block {
                    kind: BlockKind::NotInTeam,
                    reason: tr!(
                        "Ce poste n’est pas dans cette équipe : demande une invitation.",
                        "This device is not in this team: ask for an invitation."
                    ),
                    stops: true,
                });
                None
            }
        };
        let team_name = place.map(|(_, _, n)| n).unwrap_or_default();
        let admin = of.as_ref().is_some_and(|o| o.admin);
        let listed = match &of {
            Some(o) => crate::teamjoin::item_holding(&o.catalog, &project).await,
            None => None,
        };
        // A member shares a project the list holds with its Kanban (an administrator accepted it, TU-3): attaching,
        // following and pouring are a member's gestures. Else they propose it.
        let accepted = listed.as_ref().is_some_and(|i| !i.project.board.is_empty());
        if of.is_some() && !admin && !accepted {
            blocks.push(Block {
                kind: BlockKind::Member,
                reason: tr!(
                    "Seul un administrateur de {team} partage un projet.",
                    "Only an administrator of {team} shares a project.",
                    team = team_name
                ),
                stops: true,
            });
        }
        if project.private {
            blocks.push(Block {
                kind: BlockKind::Private,
                reason: tr!(
                    "Projet privé : il ne quitte pas ce poste.",
                    "Private project: it does not leave this device."
                ),
                stops: true,
            });
        }
        if let Some(other) = project.team.as_deref().filter(|t| *t != team_id) {
            let name = teams
                .place_of(other)
                .map(|(_, _, n)| n)
                .unwrap_or_else(|| other.to_string());
            blocks.push(Block {
                kind: BlockKind::OtherTeam,
                reason: tr!(
                    "Ce projet est déjà partagé avec {name}.",
                    "This project is shared with {name} already.",
                    name = name
                ),
                stops: true,
            });
        }
        let repos = repos_of(&project).await;
        let address = repos.first().and_then(|r| r.address.clone());
        if address.is_none() {
            blocks.push(Block {
                kind: BlockKind::NoRemote,
                reason: no_remote(),
                stops: true,
            });
        }
        let linked = project.team.as_deref() == Some(team_id) && project.team_project.is_some();
        let pour = if linked {
            self.team_pour_preview(project_id).await?
        } else {
            self.team_pour_preview_before(&project).await?
        };
        if pour.docs.state == "repo" {
            blocks.push(Block {
                kind: BlockKind::DocsInRepo,
                reason: tr!(
                    "{team} garde sa mémoire partagée dans le dépôt : elle ne part pas, le reste oui.",
                    "{team} keeps its shared memory in the repository: it does not go, the rest does.",
                    team = team_name
                ),
                stops: false,
            });
        }
        let resume = self
            .team_share_state(project_id)
            .filter(|s| s.team == team_id);
        let shared = linked
            && resume.is_none()
            && listed
                .as_ref()
                .is_some_and(|i| Some(&i.project.board) == project.team_project.as_ref());
        Ok(SharePreview {
            project: project.id.clone(),
            name: project.name.clone(),
            team: team_id.to_string(),
            team_name,
            repos,
            address,
            pour,
            members: of.as_ref().map(|o| o.members.len()).unwrap_or(0),
            admin,
            listed: listed.map(|i| i.id),
            shared,
            blocks,
            resume,
            proposal: self
                .team_proposal_mine(project_id)
                .filter(|m| m.team == team_id),
        })
    }

    /// « Partager avec l'équipe »: the four steps (the module's doc), each played only when it has something left to
    /// do. `choice` none: the one the stopped gesture had, else the preview's defaults.
    pub(crate) async fn team_share(
        self: &Arc<Self>,
        project_id: &str,
        team_id: &str,
        choice: Option<ShareChoice>,
    ) -> Result<ShareDone> {
        let _running = Running::take(project_id)?;
        let preview = self.team_share_preview(project_id, team_id).await?;
        if let Some(b) = preview.blocks.iter().find(|b| b.stops) {
            bail!(b.reason.clone());
        }
        let mut state = preview.resume.clone().unwrap_or(ShareState {
            team: team_id.to_string(),
            choice: ShareChoice::default(),
            item: None,
            done: Vec::new(),
            stopped: None,
            at: now_ms(),
        });
        if let Some(c) = choice {
            state.choice = c;
        }
        let repos = listed_repos(
            &preview.repos,
            state
                .choice
                .address
                .as_deref()
                .or(preview.address.as_deref()),
        )?;
        state.stopped = None;
        state.at = now_ms();
        self.share_save(project_id, Some(&state));
        let mut steps = Vec::new();
        let mut poured = None;
        for step in STEPS {
            self.share_emit(project_id, team_id, step, StepStatus::Running, None);
            let ran = match before_step(project_id, step) {
                Err(e) => Err(e),
                Ok(()) => match step {
                    ShareStep::List => self.share_list(project_id, &mut state, &repos).await,
                    ShareStep::Attach => self.share_attach(project_id, &state).await,
                    ShareStep::Board => self.share_board(project_id, &state).await,
                    ShareStep::Pour => match self.share_pour(project_id, &state).await {
                        Ok((status, p)) => {
                            poured = Some(p);
                            Ok(status)
                        }
                        Err(e) => Err(e),
                    },
                },
            };
            match ran {
                Ok(status) => {
                    self.share_emit(project_id, team_id, step, status, None);
                    if !state.done.contains(&step) {
                        state.done.push(step);
                    }
                    self.share_save(project_id, Some(&state));
                    steps.push(StepReport { step, status });
                }
                Err(e) => {
                    let error = format!("{e:#}");
                    self.share_emit(
                        project_id,
                        team_id,
                        step,
                        StepStatus::Failed,
                        Some(error.clone()),
                    );
                    state.stopped = Some(Stopped {
                        step,
                        error: error.clone(),
                    });
                    self.share_save(project_id, Some(&state));
                    bail!(tr!(
                        "Le partage s’est arrêté à l’étape « {step} » : {error}. « Reprendre le partage » le reprend là.",
                        "Sharing stopped at the step “{step}”: {error}. “Resume sharing” takes it up there.",
                        step = step_name(step),
                        error = error
                    ));
                }
            }
        }
        self.share_save(project_id, None);
        let project = self.project(project_id)?;
        Ok(ShareDone {
            follow_ups: follow_ups(&project).await,
            item: state.item.unwrap_or_default(),
            project,
            steps,
            poured: poured.ok_or_else(|| anyhow!("the pour's step"))?,
        })
    }

    /// « Reprendre le partage »: the gesture that stopped, taken up with its choice.
    pub(crate) async fn team_share_resume(self: &Arc<Self>, project_id: &str) -> Result<ShareDone> {
        let state = self.team_share_state(project_id).ok_or_else(|| {
            anyhow!(tr!(
                "Aucun partage à reprendre pour ce projet.",
                "No sharing to resume for this project."
            ))
        })?;
        self.team_share(project_id, &state.team, None).await
    }

    /// Step 1: the project in the team's list, unless one of its remotes is there already.
    async fn share_list(
        self: &Arc<Self>,
        project_id: &str,
        state: &mut ShareState,
        repos: &[Repo],
    ) -> Result<StepStatus> {
        let teams = self.teams_link().ok_or_else(|| anyhow!("no teams"))?;
        let project = self.project(project_id)?;
        let of = teams.catalog(&state.team).await.map_err(|e| anyhow!(e))?;
        if let Some(item) = crate::teamjoin::item_holding(&of.catalog, &project).await {
            state.item = Some(item.id);
            return Ok(StepStatus::Already);
        }
        let listed = Listed {
            name: state
                .choice
                .name
                .clone()
                .filter(|n| !n.trim().is_empty())
                .unwrap_or_else(|| project.name.clone()),
            repos: repos.to_vec(),
            ..Default::default()
        };
        let (id, _) = teams
            .catalog_put(&state.team, None, listed)
            .await
            .map_err(|e| anyhow!(e))?;
        state.item = Some(id);
        Ok(StepStatus::Done)
    }

    /// Step 2: the project the team's, the key `team` of its file naming the entry of the list.
    async fn share_attach(
        self: &Arc<Self>,
        project_id: &str,
        state: &ShareState,
    ) -> Result<StepStatus> {
        let named = |p: &Project| {
            p.team.as_deref() == Some(state.team.as_str())
                && p.shared.team.as_ref().is_some_and(|h| {
                    h.team == state.team && h.project.is_some() && h.project == state.item
                })
        };
        if named(&self.project(project_id)?) {
            return Ok(StepStatus::Already);
        }
        let p = self.team_attach(project_id, &state.team).await?;
        if !named(&p) {
            bail!(tr!(
                "la clé « team » de {FILE} ne nomme pas le projet de la liste",
                "the key “team” of {FILE} does not name the project of the list"
            ));
        }
        Ok(StepStatus::Done)
    }

    /// Step 3: the project's Kanban the team's, the one the list names (or a new one, written in the list).
    async fn share_board(
        self: &Arc<Self>,
        project_id: &str,
        state: &ShareState,
    ) -> Result<StepStatus> {
        let teams = self.teams_link().ok_or_else(|| anyhow!("no teams"))?;
        let item_id = state
            .item
            .clone()
            .ok_or_else(|| anyhow!("the entry of the list"))?;
        let entry = |of: &crate::teams::CatalogOf| {
            of.catalog.get(&item_id).cloned().ok_or_else(|| {
                anyhow!(tr!(
                    "Ce projet n’est plus dans la liste de l’équipe.",
                    "This project is no longer in the team’s list."
                ))
            })
        };
        let item = entry(&teams.catalog(&state.team).await.map_err(|e| anyhow!(e))?)?;
        let project = self.project(project_id)?;
        let mut status = StepStatus::Already;
        let journal = match (&project.team_project, item.project.board_id()) {
            (Some(mine), _) if *mine == item.project.board => return Ok(StepStatus::Already),
            (Some(mine), None) => mine.clone(),
            (Some(_), Some(_)) => bail!(tr!(
                "Le Kanban de ce projet est déjà celui d’une équipe, un autre que celui de la liste.",
                "This project’s Kanban is a team’s already, another than the list’s."
            )),
            (None, Some(board)) => {
                self.link_team_board(project_id, Some(hex::encode(board.0)))
                    .await?;
                return Ok(StepStatus::Done);
            }
            (None, None) => {
                status = StepStatus::Done;
                self.link_team_board(project_id, None)
                    .await?
                    .team_project
                    .ok_or_else(|| anyhow!("the journal of the Kanban"))?
            }
        };
        // The journal in the list's entry: `link_team_board` writes it, unless the server was not reached then.
        let item = entry(&teams.catalog(&state.team).await.map_err(|e| anyhow!(e))?)?;
        if item.project.board != journal {
            let mut listed = item.project.clone();
            listed.board = journal;
            teams
                .catalog_put(&state.team, Some(&item_id), listed)
                .await
                .map_err(|e| anyhow!(e))?;
            status = StepStatus::Done;
        }
        Ok(status)
    }

    /// Step 4: the tickets (and the docs when they go) poured.
    async fn share_pour(
        self: &Arc<Self>,
        project_id: &str,
        state: &ShareState,
    ) -> Result<(StepStatus, Poured)> {
        let c = &state.choice;
        let poured = self
            .team_pour(project_id, c.files, c.tickets.clone(), c.docs)
            .await?;
        let nothing = poured.imported == 0 && poured.locals == 0 && poured.docs.is_empty();
        let status = if nothing && poured.already > 0 {
            StepStatus::Already
        } else {
            StepStatus::Done
        };
        Ok((status, poured))
    }
}

/// What the user does after the gesture: commit `.escouade.yml` (changed or new to git), take the files of
/// `.escouade/tickets/` out of the repository. Nothing is done here.
pub async fn follow_ups(project: &Project) -> FollowUps {
    let dir = project.path.as_str();
    let commit = match crate::git::text(dir, &["status", "--porcelain", "--", FILE]).await {
        Ok(s) if !s.is_empty() => {
            let new = s.starts_with("??") || s.starts_with('A');
            let diff = if s.starts_with("??") {
                None
            } else {
                crate::git::run(dir, &["diff", "HEAD", "--", FILE])
                    .await
                    .ok()
                    .map(|b| String::from_utf8_lossy(&b).to_string())
                    .filter(|d| !d.is_empty())
            };
            let diff = diff.unwrap_or_else(|| {
                let text = std::fs::read_to_string(Path::new(dir).join(FILE)).unwrap_or_default();
                let mut d = format!("--- /dev/null\n+++ b/{FILE}\n");
                for l in text.lines() {
                    d.push('+');
                    d.push_str(l);
                    d.push('\n');
                }
                d
            });
            Some(CommitFile {
                path: FILE.to_string(),
                new,
                diff,
            })
        }
        _ => None,
    };
    let folder = crate::teampour::relative_folder(project);
    let tracked: Vec<String> = crate::git::text(dir, &["ls-files", "--", &folder])
        .await
        .map(|s| s.lines().map(str::to_string).collect())
        .unwrap_or_default();
    let on_disk = std::fs::read_dir(crate::sharing::dir_of(project))
        .map(|r| r.flatten().next().is_some())
        .unwrap_or(false);
    let remove = (!tracked.is_empty() || on_disk).then(|| RemoveTickets {
        command: if tracked.is_empty() {
            String::new()
        } else {
            format!("git rm -r -- {folder}")
        },
        folder,
        tracked,
    });
    FollowUps { commit, remove }
}

#[cfg(test)]
#[path = "teamshare_tests.rs"]
pub(crate) mod tests;
