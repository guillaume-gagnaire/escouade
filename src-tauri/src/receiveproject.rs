//! « Envoyer sur un serveur… » (ESC-8, `docs/REMOTE.md`, « Envoyer un projet sur un serveur »), the server's side: a
//! project of a computer arrives here by the remote API, never by files of its repository.
//!
//! - **`receive_probe`**: a project already here for that repository (same `origin`, or one this computer sent as a
//!   bundle before): « Déjà sur {serveur} »; else the folder its clone takes.
//! - **`receive_project`**: the repository cloned with this machine's own keys (its `origin`, on its branch), or from a
//!   git bundle sent before (`receive_bundle`); a refusal of access is said as such, with the host whose keys the
//!   screen helps set, never as a failure alone. The project made of it gets the computer's settings (`COPIED`).
//! - **`receive_board`**: the tickets made here, by their keys, with their criteria, their dependencies (made ours),
//!   their images and joined files to come (`receive_file`); as the user's own (no share, no team), so that the
//!   autopilot and the MCP server launch them. This machine takes the computer's identity when its own was drawn.
//!
//! Every gesture is a computer's alone (`remoteapi/list.rs`, checked again here) and goes in the journal
//! `received-projects.jsonl` of the data.

use crate::core::Core;
use crate::model::*;
use crate::sendproject::{Identity, SentTicket, MAX_BUNDLE, MAX_FILE};
use anyhow::{anyhow, bail, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The journal of what arrived.
pub fn journal_file(data: &Path) -> PathBuf {
    data.join("received-projects.jsonl")
}

/// The projects that arrived, by where they came from (`<device>/<project of the computer>`): a project sent as a
/// bundle has no `origin` to be found by.
fn marks_file(data: &Path) -> PathBuf {
    data.join("received-projects.json")
}

/// A line of the journal: when, the event, who (the device's name), what (names, addresses, counts).
pub fn journal(data: &Path, event: &str, who: &str, what: Value) {
    let line = serde_json::json!({
        "at": chrono::Utc::now().timestamp_millis(),
        "event": event,
        "who": who,
        "what": what,
    });
    let file = journal_file(data);
    let written = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&file)
        .and_then(|mut f| writeln!(f, "{line}"));
    if let Err(e) = written {
        log::warn!(
            "received projects: the journal {} not written: {e}",
            file.display()
        );
    }
    log::info!("received projects: {event} by {who}: {what}");
}

/// Who asks: the window, or a device of the scope `computer` (its id and its name); a phone refused, and journaled.
pub fn caller(core: &Core, what: &str) -> Result<(String, String)> {
    match crate::remoteapi::current_device() {
        None => Ok(("window".to_string(), "window".to_string())),
        Some(id) => {
            let devices =
                crate::remoteapi::devices::Devices::load(&core.data, core.secrets.clone());
            match devices.get(&id) {
                Some(d) if d.scope == crate::remoteapi::Scope::Computer => Ok((id, d.name.clone())),
                _ => {
                    journal(
                        core.data.root(),
                        "refused",
                        &id,
                        serde_json::json!({ "gesture": what }),
                    );
                    Err(anyhow!(tr!(
                        "Seul un poste envoie un projet sur un serveur : pas un téléphone.",
                        "Only a computer sends a project to a server: not a phone."
                    )))
                }
            }
        }
    }
}

/// A project already here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Existing {
    pub id: String,
    pub name: String,
    pub path: String,
}

/// What `receive_probe` finds.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Probe {
    pub existing: Option<Existing>,
    /// Where the clone goes: the folder and the name in it, free.
    pub parent: String,
    pub folder: String,
}

/// What `receive_project` is given.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Incoming {
    /// The project on the computer (its id): found again by it.
    pub source: String,
    pub origin: Option<String>,
    pub branch: String,
    /// A bundle sent before (`receive_bundle`), in place of `origin`.
    pub bundle: Option<String>,
    /// The folder of this machine the clone goes in (`receive_probe`'s); empty: its projects' folder.
    pub parent: String,
    pub folder: String,
    pub name: String,
    pub color: String,
    pub settings: Value,
}

/// What `receive_project` did.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase", tag = "outcome")]
pub enum Arrived {
    /// The project is here.
    Ok { project: Existing },
    /// This machine has no access to the repository: its keys (`ssh`), or its git credentials (https). `host` and
    /// `port` name whose keys to set.
    NoAccess {
        error: String,
        host: String,
        port: u16,
        ssh: bool,
        unknown_host: bool,
    },
}

/// The tickets made here, by the ids they had on the computer.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Made {
    pub source: String,
    pub id: String,
    pub key: String,
}

/// What `receive_board` did: the tickets made, those already here (by their keys), and the joined files the computer is
/// to send (`receive_file`), each by the ticket made here.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BoardArrived {
    pub made: Vec<Made>,
    pub already: Vec<Made>,
    pub files: Vec<Wanted>,
    /// This machine took the computer's identity.
    pub identity: bool,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Wanted {
    /// The ticket on the computer, and here.
    pub source: String,
    pub ticket: String,
    pub file: String,
}

/// Where the server's new projects go: its `~/projets` (or its home), as « Nouveau projet » starts.
pub fn home() -> PathBuf {
    let test_home = cfg!(debug_assertions)
        .then(|| std::env::var_os("ESCOUADE_BROWSE_HOME").filter(|v| !v.is_empty()))
        .flatten()
        .map(PathBuf::from);
    test_home
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("/"))
}

/// A folder name free in `parent` from `want` (`facturation`, then `facturation-2`…), made a folder name.
pub fn free_folder(parent: &Path, want: &str) -> String {
    let base: String = want
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '-'
            }
        })
        .collect::<String>()
        .trim_matches(['-', '.'])
        .to_string();
    let base = if base.is_empty() {
        "projet".to_string()
    } else {
        base
    };
    let taken = |f: &str| {
        let d = parent.join(f);
        d.exists() && std::fs::read_dir(&d).is_ok_and(|mut e| e.next().is_some())
    };
    if !taken(&base) {
        return base;
    }
    (2..1000)
        .map(|n| format!("{base}-{n}"))
        .find(|f| !taken(f))
        .unwrap_or(base)
}

/// The host and the port of an address for its keys: `git@github.com:org/repo` → `github.com`, 22;
/// `ssh://git@host:2222/x` → `host`, 2222; whether it is an address of ssh.
pub fn host_of(url: &str) -> (String, u16, bool) {
    let u = url.trim();
    if let Some(rest) = u.strip_prefix("ssh://") {
        let auth = rest.split('/').next().unwrap_or("");
        let hp = auth.rsplit('@').next().unwrap_or(auth);
        let (h, p) = match hp.rsplit_once(':') {
            Some((h, p)) => (h, p.parse().unwrap_or(22)),
            None => (hp, 22),
        };
        return (h.to_ascii_lowercase(), p, true);
    }
    if let Some(rest) = u
        .strip_prefix("https://")
        .or_else(|| u.strip_prefix("http://"))
    {
        let auth = rest.split('/').next().unwrap_or("");
        let hp = auth.rsplit('@').next().unwrap_or(auth);
        let h = hp.split(':').next().unwrap_or(hp);
        return (h.to_ascii_lowercase(), 443, false);
    }
    // scp-like: [user@]host:path
    let before = u.split(':').next().unwrap_or("");
    let h = before.rsplit('@').next().unwrap_or(before);
    (h.to_ascii_lowercase(), 22, true)
}

fn marks(data: &Path) -> HashMap<String, String> {
    std::fs::read(marks_file(data))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

fn mark(data: &Path, from: &str, project: &str) {
    let mut m = marks(data);
    m.insert(from.to_string(), project.to_string());
    if let Ok(bytes) = serde_json::to_vec_pretty(&m) {
        if let Err(e) = crate::paths::write_atomic(&marks_file(data), &bytes) {
            log::warn!("received projects: the marks not written: {e}");
        }
    }
}

fn from_of(device: &str, source: &str) -> String {
    format!("{device}/{source}")
}

/// The number of a key (`ESC-12` → 12).
fn number_of(key: &str) -> Option<u32> {
    key.rsplit_once('-').and_then(|(_, n)| n.parse().ok())
}

/// The bundles received, waiting for their project.
fn bundles_dir(data: &Path) -> PathBuf {
    data.join("tmp").join("received-bundles")
}

impl Core {
    /// « Déjà sur {serveur} », or where a clone of it goes.
    pub async fn receive_probe(
        self: &Arc<Self>,
        origin: Option<&str>,
        source: &str,
        name: &str,
    ) -> Result<Probe> {
        let (device, who) = caller(self, "probe")?;
        let want = origin.and_then(escouade_team::catalog::key);
        let marked = marks(self.data.root())
            .get(&from_of(&device, source))
            .cloned();
        let projects: Vec<Project> = self.projects.read().clone();
        let mut existing = None;
        for p in &projects {
            if marked.as_deref() == Some(p.id.as_str()) {
                existing = Some(p);
                break;
            }
            if let Some(want) = &want {
                if let Some(url) = crate::git::remote_url(&p.path, "origin").await {
                    if escouade_team::catalog::key(&url).as_ref() == Some(want) {
                        existing = Some(p);
                        break;
                    }
                }
            }
        }
        let parent = crate::serverfolders::start(&home());
        let wanted = origin
            .map(crate::serverfolders::folder_of)
            .filter(|f| !f.is_empty())
            .unwrap_or_else(|| name.to_string());
        let folder = free_folder(&parent, &wanted);
        journal(
            self.data.root(),
            "probe",
            &who,
            serde_json::json!({ "origin": origin, "name": name, "existing": existing.map(|p| &p.id) }),
        );
        Ok(Probe {
            existing: existing.map(|p| Existing {
                id: p.id.clone(),
                name: p.name.clone(),
                path: p.path.clone(),
            }),
            parent: parent.to_string_lossy().to_string(),
            folder,
        })
    }

    /// A git bundle of a computer's repository (its raw bytes), kept until `receive_project` clones it: its handle.
    pub fn receive_bundle(&self, bytes: &[u8]) -> Result<String> {
        let (_, who) = caller(self, "bundle")?;
        if bytes.len() as u64 > MAX_BUNDLE {
            bail!(crate::sendproject::too_big_bundle(bytes.len() as u64));
        }
        if !(bytes.starts_with(b"# v2 git bundle") || bytes.starts_with(b"# v3 git bundle")) {
            bail!(tr!(
                "Ce n’est pas un bundle git.",
                "This isn’t a git bundle."
            ));
        }
        let dir = bundles_dir(self.data.root());
        std::fs::create_dir_all(&dir)?;
        let handle = new_id();
        std::fs::write(dir.join(format!("{handle}.bundle")), bytes)?;
        journal(
            self.data.root(),
            "bundle",
            &who,
            serde_json::json!({ "bytes": bytes.len() }),
        );
        Ok(handle)
    }

    /// The repository cloned here (its `origin` on its branch with this machine's keys, or a bundle), the project made
    /// of it with the computer's settings.
    pub async fn receive_project(
        self: &Arc<Self>,
        r: Incoming,
        config: &[String],
    ) -> Result<Arrived> {
        let (device, who) = caller(self, "project")?;
        let parent = match r.parent.trim() {
            "" => crate::serverfolders::start(&home()),
            p => PathBuf::from(p),
        };
        if !parent.is_dir() {
            let p = parent.display();
            bail!(tr!("{p} n’est pas un dossier.", "{p} is not a folder."));
        }
        let branch = r.branch.trim();
        if branch.starts_with('-') {
            bail!(tr!("Branche refusée.", "Branch refused."));
        }
        let dest = match (&r.origin, &r.bundle) {
            (Some(origin), _) => {
                let (address, dest) = crate::serverfolders::checked(origin, &parent, &r.folder)?;
                let mut tried =
                    crate::team_projects::clone_one(&address, branch, &dest, config).await;
                // A branch the remote does not have (never pushed): its default one.
                if let Err((false, why)) = &tried {
                    if !branch.is_empty() && why.to_ascii_lowercase().contains("remote branch") {
                        tried = crate::team_projects::clone_one(&address, "", &dest, config).await;
                    }
                }
                if let Err((no_access, why)) = tried {
                    journal(
                        self.data.root(),
                        "clone-failed",
                        &who,
                        serde_json::json!({ "origin": origin, "noAccess": no_access }),
                    );
                    if no_access {
                        let (host, port, ssh) = host_of(origin);
                        let unknown_host = why
                            .to_ascii_lowercase()
                            .contains("host key verification failed");
                        return Ok(Arrived::NoAccess {
                            error: crate::serverfolders::clone_failure(true, &why),
                            host,
                            port,
                            ssh,
                            unknown_host,
                        });
                    }
                    bail!(crate::serverfolders::clone_failure(false, &why));
                }
                dest
            }
            (None, Some(handle)) => {
                if handle.is_empty()
                    || !handle
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '-')
                {
                    bail!(tr!("Bundle inconnu.", "Unknown bundle."));
                }
                let file = bundles_dir(self.data.root()).join(format!("{handle}.bundle"));
                if !file.is_file() {
                    bail!(tr!("Bundle inconnu.", "Unknown bundle."));
                }
                let folder = match r.folder.trim() {
                    "" => free_folder(&parent, &r.name),
                    f => f.to_string(),
                };
                if !crate::team_projects::folder_ok(&folder) {
                    bail!(tr!(
                        "« {folder} » n’est pas un nom de dossier.",
                        "“{folder}” is not a folder name."
                    ));
                }
                let dest = parent.join(&folder);
                if dest.exists() && std::fs::read_dir(&dest).is_ok_and(|mut d| d.next().is_some()) {
                    let p = dest.display();
                    bail!(tr!(
                        "{p} existe déjà : choisis un autre dossier.",
                        "{p} already exists: choose another folder."
                    ));
                }
                let (bundle, out) = (
                    file.to_string_lossy().to_string(),
                    dest.to_string_lossy().to_string(),
                );
                let parent_s = parent.to_string_lossy().to_string();
                let mut args = vec!["clone", "--origin", "bundle"];
                if !branch.is_empty() {
                    args.extend(["--branch", branch]);
                }
                args.extend(["--", bundle.as_str(), out.as_str()]);
                let cloned = crate::git::run(&parent_s, &args).await;
                let _ = std::fs::remove_file(&file);
                cloned.map_err(|e| {
                    anyhow!(crate::serverfolders::clone_failure(
                        false,
                        &format!("{e:#}")
                    ))
                })?;
                // The bundle's file is gone: its remote too. The branches it brought stay local branches.
                let _ = crate::git::run(&out, &["remote", "remove", "bundle"]).await;
                dest
            }
            (None, None) => bail!(tr!(
                "Ni adresse ni bundle à cloner.",
                "Neither an address nor a bundle to clone."
            )),
        };
        let path = dest.to_string_lossy().to_string();
        let name = if r.name.trim().is_empty() {
            dest.file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default()
        } else {
            r.name.trim().to_string()
        };
        let (made, _) = self
            .add_project(&path, &name, &r.color, false, None, false, None)
            .await
            .map_err(|e| {
                anyhow!(tr!(
                    "Cloné dans {path}, mais le projet n’a pas été créé : {e:#}",
                    "Cloned into {path}, but the project was not made: {e:#}"
                ))
            })?;
        if r.settings.is_object() {
            match crate::sendproject::with_settings(&made, &r.settings) {
                Ok(p) => match self.update_project(p) {
                    // What `update_project` leaves to other screens (its Kanban, its parts, its shares…):
                    // the project being new, nothing of it runs yet, so they are set as they came.
                    Ok(()) => {
                        let mut projects = self.projects.write();
                        if let Some(cur) = projects.iter_mut().find(|x| x.id == made.id) {
                            match crate::sendproject::with_settings(cur, &r.settings) {
                                Ok(all) => *cur = all,
                                Err(e) => log::warn!(
                                    "received project {}: its settings not read: {e:#}",
                                    made.id
                                ),
                            }
                        }
                        drop(projects);
                        self.request_save();
                    }
                    Err(e) => log::warn!(
                        "received project {}: its settings not all copied: {e:#}",
                        made.id
                    ),
                },
                Err(e) => log::warn!("received project {}: its settings not read: {e:#}", made.id),
            }
        }
        mark(self.data.root(), &from_of(&device, &r.source), &made.id);
        journal(
            self.data.root(),
            "project",
            &who,
            serde_json::json!({
                "project": made.id,
                "origin": r.origin,
                "bundle": r.bundle.is_some(),
                "branch": branch,
                "path": path,
            }),
        );
        let p = self.project(&made.id)?;
        Ok(Arrived::Ok {
            project: Existing {
                id: p.id,
                name: p.name,
                path: p.path,
            },
        })
    }

    /// The tickets of a computer's Kanban made here, as the user's own; those whose key is here already left as they
    /// are. Their dependencies are made ours; their joined files come next (`receive_file`).
    pub fn receive_board(
        self: &Arc<Self>,
        project_id: &str,
        sent: Vec<SentTicket>,
        identity: Identity,
    ) -> Result<BoardArrived> {
        let (_, who) = caller(self, "board")?;
        let project = self.project(project_id)?;
        let adopted = self.adopt_identity(&identity);
        let lang = crate::i18n::ui();
        let mut out = BoardArrived {
            identity: adopted,
            ..Default::default()
        };
        let mut made: Vec<Ticket> = Vec::new();
        {
            let mut tickets = self.tickets.write();
            let mut rank = tickets
                .iter()
                .filter(|t| t.project_id == project_id)
                .map(|t| t.rank)
                .max()
                .unwrap_or(0);
            // The ids of the computer → ours (made now, or here already by their key).
            let mut ids: HashMap<String, String> = HashMap::new();
            for s in &sent {
                let src = &s.ticket;
                if let Some(here) = tickets
                    .iter()
                    .find(|t| t.project_id == project_id && !src.key.is_empty() && t.key == src.key)
                {
                    ids.insert(src.id.clone(), here.id.clone());
                    out.already.push(Made {
                        source: src.id.clone(),
                        id: here.id.clone(),
                        key: here.key.clone(),
                    });
                    continue;
                }
                let id = new_id();
                ids.insert(src.id.clone(), id.clone());
                rank += 1;
                let mut t = crate::sendproject::clean(src);
                t.id = id;
                t.project_id = project_id.to_string();
                t.rank = rank;
                t.images
                    .retain(|i| crate::ticketimages::plain_name(&i.file));
                t.files
                    .retain(|f| crate::ticketfiles::valid_file(&f.file).is_some());
                match t.column {
                    // Stopped: its agent stays on the computer. « Reprendre » starts it here.
                    Column::Doing => {
                        t.blocked = Some(tr_in!(
                            lang,
                            "Arrivé du poste, arrêté : « Reprendre » le lance ici.",
                            "Arrived from the computer, stopped: “Resume” runs it here."
                        ));
                    }
                    // Its pull request stays with the computer's accounts.
                    Column::Pr => t.column = Column::Review,
                    _ => {}
                }
                if t.key.is_empty() {
                    t.key = format!("{}-{}", project.board.prefix, rank);
                }
                for i in &t.images {
                    out.files.push(Wanted {
                        source: src.id.clone(),
                        ticket: t.id.clone(),
                        file: i.file.clone(),
                    });
                }
                for f in &t.files {
                    out.files.push(Wanted {
                        source: src.id.clone(),
                        ticket: t.id.clone(),
                        file: f.file.clone(),
                    });
                }
                made.push(t);
            }
            for t in &mut made {
                t.after = t
                    .after
                    .iter()
                    .filter_map(|a| ids.get(a).cloned())
                    .filter(|a| *a != t.id)
                    .collect();
                out.made.push(Made {
                    source: sent
                        .iter()
                        .find(|s| ids.get(&s.ticket.id) == Some(&t.id))
                        .map(|s| s.ticket.id.clone())
                        .unwrap_or_default(),
                    id: t.id.clone(),
                    key: t.key.clone(),
                });
            }
            tickets.extend(made.iter().cloned());
        }
        // The keys go on after the highest one that came.
        {
            let mut projects = self.projects.write();
            if let Some(p) = projects.iter_mut().find(|p| p.id == project_id) {
                let top = made
                    .iter()
                    .filter_map(|t| number_of(&t.key))
                    .max()
                    .unwrap_or(0);
                p.board.next_number = p.board.next_number.max(top + 1);
                if p.board.prefix.is_empty() {
                    if let Some((prefix, _)) = made.first().and_then(|t| t.key.rsplit_once('-')) {
                        p.board.prefix = prefix.to_string();
                    }
                }
            }
        }
        self.emit_project(project_id);
        for t in &made {
            self.hub.emit(UiEvent::Ticket { ticket: t.clone() });
            self.facts.emit(
                crate::facts::Body::TicketCreated {
                    column: crate::facts::column_word(t.column),
                },
                crate::facts::About::ticket(&t.id),
            );
        }
        self.request_save();
        self.schedule();
        journal(
            self.data.root(),
            "board",
            &who,
            serde_json::json!({
                "project": project_id,
                "made": out.made.len(),
                "already": out.already.len(),
                "files": out.files.len(),
                "identity": adopted,
            }),
        );
        Ok(out)
    }

    /// The bytes of a joined file (or image) of a ticket that arrived: one its ticket lists and that is not here yet,
    /// never a path out of its folder.
    pub fn receive_file(&self, ticket_id: &str, file: &str, bytes: &[u8]) -> Result<()> {
        let (_, who) = caller(self, "file")?;
        if bytes.len() as u64 > MAX_FILE {
            bail!(crate::sendproject::too_big_file(bytes.len() as u64));
        }
        let t = self.ticket(ticket_id)?;
        let dir = self.data.ticket_dir(&t.id);
        let path =
            if t.images.iter().any(|i| i.file == file) && crate::ticketimages::plain_name(file) {
                dir.join(file)
            } else if t.files.iter().any(|f| f.file == file) {
                crate::ticketfiles::path_of(&dir, file)
                    .ok_or_else(|| anyhow!(tr!("Nom de fichier refusé.", "File name refused.")))?
            } else {
                bail!(tr!(
                    "Ce fichier n’est pas joint à ce ticket.",
                    "This file isn’t joined to this ticket."
                ));
            };
        if path.exists() {
            bail!(tr!("Ce fichier est déjà là.", "This file is already here."));
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        crate::paths::write_atomic(&path, bytes)?;
        journal(
            self.data.root(),
            "file",
            &who,
            serde_json::json!({ "ticket": t.key, "bytes": bytes.len() }),
        );
        Ok(())
    }

    /// This machine takes the computer's identity (`user_id`), so that its tickets, shared ones too, are the user's here:
    /// when it has none, or one drawn at random (none from its own git e-mail). Whether it took it.
    pub(crate) fn adopt_identity(&self, identity: &Identity) -> bool {
        let id = identity.id.trim();
        if id.is_empty() {
            return false;
        }
        let ours = self.settings.read().user_id.clone();
        if ours == id {
            return false;
        }
        if !ours.is_empty() {
            // Started again when the system could not start it (ESC-68).
            let email = crate::git::blocking_output(
                None,
                &["config", "--global", "--get", "user.email"],
                true,
            )
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .unwrap_or_default();
            if crate::sharing::person_id(&email).as_deref() == Some(ours.as_str()) {
                return false;
            }
        }
        let _one = self.settings_writing.lock();
        let bytes = {
            let mut s = self.settings.write();
            s.user_id = id.to_string();
            if s.user_name.trim().is_empty() && !identity.name.trim().is_empty() {
                s.user_name = identity.name.trim().to_string();
            }
            serde_json::to_vec_pretty(&*s)
        };
        if let Ok(bytes) = bytes {
            if let Err(e) = crate::paths::write_atomic(&self.data.settings_file(), &bytes) {
                log::warn!("settings: the user's id not saved: {e}");
            }
        }
        true
    }
}
