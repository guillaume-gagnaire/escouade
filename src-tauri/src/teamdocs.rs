//! Where a team's project keeps its shared files: on the team server, or in the repository (TS-9, C4-B, `docs/TEAM-SERVER.md`
//! §2.2). Since Docs B5 (ESC-848, `docs/DOCS-B5.md`) the only such files on the server are the shared memory (TS-10,
//! `teammemory`): the spec, the decisions and the documents are no longer written to the team's journal nor read from
//! it. `docsmigrate` copied once the last copy this machine had of them into the repository's `.escouade/`.
//!
//! - **The choice** (« La mémoire sur le serveur d'équipe » or « dans le dépôt »): the team's, an object of the project's
//!   journal (`place`), as before; a teammate on an Escouade of before B5 reads it as the place of the docs too.
//! - **The copy on this machine**: `team-docs/.escouade/` of Escouade's data (`Core::team_docs_root`), where the memory
//!   of the journal is written for the agents (`teammemory`); its `spec/`, `decisions/` and `documents/`, from before B5,
//!   are left there as they are.
//! - **A pass** (`Core::team_docs_pass`): the team's choice read from the journal, then the memory settled.
//! - A private project never goes to the server.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};

use anyhow::{anyhow, bail, Result};
use escouade_team::crypto::ops::{OpBody, Value};
use escouade_team::crypto::{ObjectId, ProjectId};
use escouade_team::Team;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};

use crate::core::Core;
use crate::model::{Project, UiEvent};

/// The object that holds the team's choice for the project's shared files, and whether the repository's were imported.
const PLACE: &str = "place";

/// One pass of a project at a time.
static PASSES: LazyLock<parking_lot::Mutex<BTreeMap<String, Arc<tokio::sync::Mutex<()>>>>> =
    LazyLock::new(Default::default);

pub(crate) fn pass_lock(project_id: &str) -> Arc<tokio::sync::Mutex<()>> {
    PASSES
        .lock()
        .entry(project_id.to_string())
        .or_default()
        .clone()
}

/// An object of the project's journal, from its kind and key, inside the sealed operations (the server never sees it).
pub fn object(kind: &str, key: &str) -> ObjectId {
    let mut h = Sha256::new();
    h.update(b"escouade/team-docs/v1\0");
    h.update(kind.as_bytes());
    h.update(b"\0");
    h.update(key.as_bytes());
    let d = h.finalize();
    ObjectId(d[..16].try_into().expect("16 bytes"))
}

fn id_of(text: &str) -> Option<ObjectId> {
    let mut out = [0u8; 16];
    hex::decode_to_slice(text, &mut out).ok()?;
    Some(ObjectId(out))
}

/// What this machine keeps of the team's choice (`team-docs.json`). The fields of the docs it held before ESC-848 are
/// left in the file, unread.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Manifest {
    /// The team's choice as last read: `server` or `repo`. None: never read.
    pub place: Option<String>,
    /// The files of the repository's `.escouade/memory/` imported, left there for the user to remove (and commit).
    pub repo_files: Vec<String>,
}

impl Manifest {
    pub fn load(path: &Path) -> Manifest {
        std::fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    /// Written over the file as it is, so that what an Escouade of before kept there (its docs) stays.
    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let mut all: serde_json::Map<String, serde_json::Value> = std::fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        if let serde_json::Value::Object(mine) = serde_json::to_value(self)? {
            all.extend(mine);
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(&all)?)?;
        std::fs::rename(&tmp, path)?;
        Ok(())
    }
}

/// The files of the repository's memory (`.escouade/memory/*.md`), relative to the repository.
pub fn repo_memory_files(repo: &Path) -> Vec<String> {
    let dir = repo.join(crate::memory::DIR);
    let mut out: Vec<String> = std::fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|n| n.ends_with(".md"))
        .map(|n| format!("{}/{n}", crate::memory::DIR))
        .collect();
    out.sort();
    out
}

/// What the window shows of where a team's project keeps its shared memory (Réglages › Projets › Git et worktrees).
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TeamDocsView {
    /// A project of a team (not private): it may choose.
    pub can_choose: bool,
    /// Its shared memory is on the team server (else in its repository).
    pub on_server: bool,
    /// The journal of the project (hex), once it has one.
    pub journal: Option<String>,
    /// Whether the server answered the last call; the changes of this machine waiting to go (every project of the
    /// team).
    pub online: Option<bool>,
    pub pending: usize,
    /// The repository's memory files imported, left there: the user may remove them and commit.
    pub repo_files: Vec<String>,
}

impl Core {
    /// The teams, once the app gave them (TS-6, TS-9).
    pub(crate) fn team_docs_teams(&self) -> Option<Arc<crate::teams::Teams>> {
        self.team_link.read().clone()
    }

    /// The folder of this machine's copy of a team's project files (it holds `.escouade/`).
    pub(crate) fn team_docs_root(&self, project_id: &str) -> PathBuf {
        self.data.project_files(project_id).join("team-docs")
    }

    fn team_docs_manifest_file(&self, project_id: &str) -> PathBuf {
        self.data.project_files(project_id).join("team-docs.json")
    }

    pub(crate) fn team_docs_manifest(&self, project_id: &str) -> Manifest {
        Manifest::load(&self.team_docs_manifest_file(project_id))
    }

    /// The team and the journal of a project whose files may go to the team server: a project of a team, with its
    /// journal, never a private one.
    fn team_docs_link(&self, project: &Project) -> Option<(String, ProjectId)> {
        if project.private {
            return None;
        }
        let team = project.team.clone()?;
        let pid = id_of(project.team_project.as_deref()?)?;
        Some((team, ProjectId(pid.0)))
    }

    /// Whether a project's shared files (its memory) are on the team server, as this machine last read the team's
    /// choice (offline too).
    pub(crate) fn team_docs_on(&self, project: &Project) -> bool {
        self.team_docs_link(project).is_some()
            && self.team_teams_known()
            && self.team_docs_manifest(&project.id).place.as_deref() == Some("server")
    }

    /// The team's choice as its journal says it (`server`, `repo`, none yet), for the preview of « Verser à l'équipe »
    /// (TS-7). None for a project with no journal, or private.
    pub(crate) async fn team_docs_state(&self, project: &Project) -> Option<Option<String>> {
        let (team_id, pid) = self.team_docs_link(project)?;
        let shared = self.team_docs_teams()?.team(&team_id).ok()?;
        let mut t = shared.lock().await;
        Some(place_of(&mut t, pid))
    }

    fn team_teams_known(&self) -> bool {
        self.team_docs_teams().is_some()
    }

    /// A pass of a project of a team: the team's choice read from the journal, then, on the server, the memory this
    /// member reads of it written to this machine's copy (TS-10).
    pub(crate) async fn team_docs_pass(&self, project_id: &str) -> Result<()> {
        let project = self.project(project_id)?;
        let Some((team_id, pid)) = self.team_docs_link(&project) else {
            return Ok(());
        };
        let teams = self.team_docs_teams().ok_or_else(|| anyhow!("no teams"))?;
        let shared = teams.team(&team_id).map_err(|e| anyhow!(e))?;
        let one = pass_lock(project_id);
        let _one = one.lock().await;
        let file = self.team_docs_manifest_file(project_id);
        let mut man = Manifest::load(&file);
        let mut t = shared.lock().await;
        if t.replica(&pid)
            .map_err(|e| anyhow!(e.to_string()))?
            .meta()
            .map_err(|e| anyhow!(e.to_string()))?
            .cursor
            == 0
        {
            let _ = t.sync_project(pid).await;
        }
        let Some(place) = place_of(&mut t, pid) else {
            // The team chose nothing: the repository's memory waits for a gesture (« Verser à l'équipe », TS-7).
            return Ok(());
        };
        man.place = Some(place.clone());
        if place == "server" {
            if let Err(err) = self.team_memory_settle(&project, &mut t, pid).await {
                log::warn!("team memory of {project_id}: {err:#}");
            }
        }
        drop(t);
        man.save(&file)?;
        self.hub.emit(UiEvent::TeamDocs {
            project_id: project_id.to_string(),
        });
        Ok(())
    }

    /// A pass of every project of a team: after a reading of the team.
    pub(crate) async fn team_docs_after_read(&self, team_id: &str) {
        let ids: Vec<String> = self
            .projects
            .read()
            .iter()
            .filter(|p| {
                p.team.as_deref() == Some(team_id)
                    && self.team_docs_link(p).is_some()
                    && self.team_teams_known()
                    && self.team_docs_manifest(&p.id).place.as_deref() != Some("repo")
            })
            .map(|p| p.id.clone())
            .collect();
        for id in ids {
            if let Err(err) = self.team_docs_pass(&id).await {
                log::warn!("team files of {id}: {err:#}");
            }
        }
    }

    /// What the window shows of where a team's project keeps its shared memory.
    pub(crate) async fn team_docs_view(&self, project_id: &str) -> Result<TeamDocsView> {
        let project = self.project(project_id)?;
        let mut view = TeamDocsView {
            can_choose: project.team.is_some() && !project.private,
            journal: project.team_project.clone(),
            on_server: self.team_docs_on(&project),
            ..TeamDocsView::default()
        };
        if let (Some(teams), Some(team)) = (self.team_docs_teams(), project.team.as_deref()) {
            if let Ok(s) = teams.status(team).await {
                view.online = s.online;
                view.pending = s.pending;
            }
        }
        if view.on_server {
            let repo = crate::docsbranch::base_of(&project);
            view.repo_files = self
                .team_docs_manifest(project_id)
                .repo_files
                .into_iter()
                .filter(|f| repo.join(f).is_file())
                .collect();
        }
        Ok(view)
    }

    /// « La mémoire sur le serveur d'équipe » (`server`) or « dans le dépôt »: the team's choice for the project. To
    /// the server, the repository's memory is imported once for the team (nothing is removed from the repository);
    /// back to the repository, the memories the team accepted are written in its `.escouade/memory/` (git shows what
    /// changes, the user commits), and the server keeps them. A project of a team without its journal yet gets one
    /// (`journal`: a teammate's to follow, else a new one).
    pub(crate) async fn team_docs_choose(
        &self,
        project_id: &str,
        server: bool,
        journal: Option<String>,
    ) -> Result<TeamDocsView> {
        let project = self.project(project_id)?;
        if project.private {
            bail!(tr!(
                "Un projet privé ne part jamais sur le serveur d’équipe.",
                "A private project never goes to the team server."
            ));
        }
        let team_id = project.team.clone().ok_or_else(|| {
            anyhow!(tr!(
                "Ce projet n’est d’aucune équipe : coche-le d’abord dans l’écran de l’équipe.",
                "This project is of no team: check it first in the team’s screen."
            ))
        })?;
        let teams = self.team_docs_teams().ok_or_else(|| anyhow!("no teams"))?;
        let shared = teams.team(&team_id).map_err(|e| anyhow!(e))?;
        let pid = match self.team_docs_link(&project) {
            Some((_, pid)) => pid,
            None => {
                let mut t = shared.lock().await;
                let pid = match journal.as_deref() {
                    Some(hex_id) => {
                        let o = id_of(hex_id.trim())
                            .ok_or_else(|| anyhow!("an id of 32 hexadecimal digits"))?;
                        let pid = ProjectId(o.0);
                        t.follow(pid).map_err(|e| anyhow!(e.to_string()))?;
                        t.sync_project(pid)
                            .await
                            .map_err(|e| anyhow!(crate::teams::say(&e)))?;
                        pid
                    }
                    None => t
                        .create_project(None)
                        .await
                        .map_err(|e| anyhow!(crate::teams::say(&e)))?,
                };
                drop(t);
                let p = {
                    let mut projects = self.projects.write();
                    let p = projects
                        .iter_mut()
                        .find(|p| p.id == project_id)
                        .ok_or_else(crate::core::project_not_found)?;
                    p.team_project = Some(hex::encode(pid.0));
                    p.clone()
                };
                self.hub.emit(UiEvent::Project { project: p });
                self.request_save();
                pid
            }
        };
        let file = self.team_docs_manifest_file(project_id);
        if server {
            {
                let mut t = shared.lock().await;
                set_place(&mut t, pid, "server")?;
                let mut man = Manifest::load(&file);
                man.place = Some("server".into());
                // The repository's memory, once for the team (TS-10); back from the repository, what the team does
                // not hold already.
                let again = memory_imported(&mut t, pid);
                self.team_memory_import(&project, &mut t, pid, again)
                    .await?;
                man.repo_files = repo_memory_files(&crate::docsbranch::base_of(&project));
                man.save(&file)?;
                let _ = t.sync_project(pid).await;
            }
            self.team_docs_pass(project_id).await?;
        } else {
            let mut t = shared.lock().await;
            set_place(&mut t, pid, "repo")?;
            let _ = t.sync_project(pid).await;
            drop(t);
            // Nothing lost: the memory the team accepted written in the repository (TS-10).
            let accepted = self.team_memory_manifest(project_id).memories;
            let into = crate::memory::dir_of(&project);
            for e in accepted
                .values()
                .filter(|e| e.standing == crate::teammemory::Standing::Accepted)
            {
                let draft = crate::memory::Draft {
                    name: e.name.clone(),
                    description: e.description.clone(),
                    kind: e.kind,
                    body: e.body.clone(),
                };
                if let Err(err) = crate::memory::write(&into, draft) {
                    log::warn!("team memory: « {} » not written back: {err:#}", e.name);
                }
            }
            let mut man = Manifest::load(&file);
            man.place = Some("repo".into());
            man.repo_files.clear();
            man.save(&file)?;
        }
        self.hub.emit(UiEvent::TeamDocs {
            project_id: project_id.to_string(),
        });
        self.team_docs_view(project_id).await
    }
}

// === The team's choice, in the journal ===

fn place_object() -> ObjectId {
    object("docs", PLACE)
}

/// The team's choice for the project's shared files: `server` or `repo`; None when no one chose.
fn place_of(t: &mut Team, pid: ProjectId) -> Option<String> {
    let view = t.replica(&pid).ok()?.object(&place_object()).ok()??;
    view.fields
        .get(PLACE)
        .and_then(Value::as_str)
        .map(str::to_string)
}

/// Whether the repository's memory was imported to the server (TS-10, by any device of the team).
pub(crate) fn memory_imported(t: &mut Team, pid: ProjectId) -> bool {
    t.replica(&pid)
        .ok()
        .and_then(|r| r.object(&place_object()).ok().flatten())
        .is_some_and(|v| v.fields.get("memoryImported") == Some(&Value::Bool(true)))
}

/// The repository's memory imported (TS-10): said in the team's choice, so that no device imports it again.
pub(crate) fn set_memory_imported(t: &mut Team, pid: ProjectId) -> Result<()> {
    let e = |e: escouade_team::Error| anyhow!(crate::teams::say(&e));
    if t.replica(&pid)
        .map_err(e)?
        .object(&place_object())
        .map_err(e)?
        .is_none()
    {
        set_place(t, pid, "server")?;
    }
    t.set_field(pid, place_object(), "memoryImported", json!(true))
        .map_err(e)
}

/// The team's choice written. A new object says the repository's docs were not imported (`imported`: an Escouade of
/// before ESC-848 then imports its own, which this one no longer reads); an existing one keeps what it said.
fn set_place(t: &mut Team, pid: ProjectId, place: &str) -> Result<()> {
    let e = |e: escouade_team::Error| anyhow!(crate::teams::say(&e));
    let obj = place_object();
    let exists = t
        .replica(&pid)
        .map_err(e)?
        .object(&obj)
        .map_err(e)?
        .is_some();
    if exists {
        t.set_field(pid, obj, PLACE, json!(place)).map_err(e)?;
    } else {
        t.write(
            pid,
            OpBody::Create {
                object: obj,
                kind: "docs".into(),
                fields: [
                    (PLACE.to_string(), json!(place)),
                    ("imported".to_string(), json!(false)),
                ]
                .into_iter()
                .collect(),
            },
        )
        .map_err(e)?;
    }
    Ok(())
}
