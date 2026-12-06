//! What the window says of the Windows barrier of « Projet privé » (WB-6, ESC-716; `docs/WINDOWS-ISOLATION.md` § 5.5).
//! Never inferred by the window: the core says it.
//!
//! - **Whether it holds** for a project (`Core::barrier_status`): native Windows, the launcher beside Escouade, the
//!   project's folder on a volume that keeps access rights and of the user, no pose refused for its agents
//!   (`barrier_refusals`); and, harness by harness, whether Escouade's harnesses run behind it (Copilot CLI is not
//!   started there). « Ses fichiers » says « Barrière » only then.
//! - **Its pose at the switching on of « Projet privé »** (W8, `Core::pose_on_private`): the refusals of each set that
//!   has agents posed at once, without a consent of its own, their progress told (`UiEvent::Barrier`).
//! - **What the conversation says**: a launch refused (W3) as the barrier's notice (`AgentRt::barrier_notice`); a tool
//!   Windows refused under it, once a turn, with where the agent writes (W4, `refused_by_windows`, `refused_notice`).

use crate::core::Core;
use crate::model::{EngineId, UiEvent};
use escouade_model::barrier::{Barrier, Reason, Refusal};
use serde::Serialize;
use std::sync::Arc;

/// What « Ses fichiers » shows of the barrier for a project (`Core::barrier_status`).
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BarrierStatus {
    /// The barrier applies on this machine: native Windows, as the app shipped poses it.
    pub applies: bool,
    /// It holds for the project's agents: its launcher is there, its folder can take its rules, no pose was refused.
    pub holds: bool,
    /// Why it cannot hold (W3), with the gesture, as an agent's launch would say it.
    pub refusal: Option<String>,
    /// The folder of that refusal when its owner is the Administrators group (ESC-82): « Prendre la propriété » gives
    /// it back to the user (`Core::barrier_take_ownership`), after their consent.
    pub take_ownership: Option<String>,
    /// Escouade's harnesses, each with how it runs in a private project here: « barrier » behind it, « refused »
    /// not started (Copilot CLI, without a network under the token). Empty when it does not apply.
    pub harnesses: Vec<HarnessBarrier>,
}

/// A harness of Escouade under the barrier (`BarrierStatus::harnesses`).
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct HarnessBarrier {
    pub id: EngineId,
    /// « barrier » or « refused ».
    pub kind: &'static str,
}

/// The words a refusal of Windows takes in a tool's output (a shell's, node's, PowerShell's, Rust's, in English or in
/// French), lower case.
const REFUSED: &[&str] = &[
    "access is denied",
    "access denied",
    "accès refusé",
    "acces refuse",
    "permission denied",
    "operation not permitted",
    "eacces",
    "eperm",
    "unauthorizedaccessexception",
    "access to the path",
    "os error 5)",
];

/// Whether a tool's output says Windows refused it (W4): read in its first lines alone.
pub(crate) fn refused_by_windows(output: &str) -> bool {
    let head: String = output.chars().take(4000).collect::<String>().to_lowercase();
    REFUSED.iter().any(|w| head.contains(w))
}

/// What the conversation says of a tool refused under the barrier (W4): it is the barrier, and where the agent writes
/// (`writes`: its folder, its temporary folder, its account's).
pub(crate) fn refused_notice(writes: &[String]) -> String {
    let get = |i: usize| writes.get(i).map(String::as_str).unwrap_or("");
    tr!(
        "Windows a refusé cet accès : c’est la barrière de « Projet privé ». Sous Windows, cet agent n’écrit que dans son dossier ({own}), son dossier temporaire ({temp}) et le dossier de son compte ({account}), et ne lit pas les dossiers des autres projets.",
        "Windows refused this access: it’s the “Private project” barrier. Under Windows, this agent writes only in its folder ({own}), its temporary folder ({temp}) and its account’s folder ({account}), and doesn’t read the other projects’ folders.",
        own = get(0),
        temp = get(1),
        account = get(2)
    )
}

impl Core {
    /// What « Ses fichiers » shows of the barrier for the project `id` (`BarrierStatus`), as if it were private (the
    /// window asks while its switch is on, before it is saved).
    pub(crate) fn barrier_status(&self, id: &str) -> anyhow::Result<BarrierStatus> {
        let project = self.project(id)?;
        if !self.barrier_on() {
            return Ok(BarrierStatus {
                applies: false,
                holds: false,
                refusal: None,
                take_ownership: None,
                harnesses: Vec::new(),
            });
        }
        let lang = crate::i18n::ui();
        let (refusal, take_ownership) = match crate::fencerun::launcher() {
            None => (Some(crate::fencerun::no_launcher_in(lang)), None),
            Some(_) => {
                let r = folder_refusal(std::path::Path::new(&project.path))
                    .or_else(|| self.project_low_refusal(std::path::Path::new(&project.path)))
                    .or_else(|| self.barrier_refusals.lock().get(id).cloned());
                let take = r
                    .as_ref()
                    .filter(|r| matches!(r.reason, Reason::AdminsOwner { .. }))
                    .map(|r| r.path.to_string_lossy().into_owned());
                (r.map(|r| r.message_in(lang)), take)
            }
        };
        let harnesses = crate::engine::registry::BUILT_IN
            .iter()
            .map(|e| HarnessBarrier {
                id: e.id(),
                kind: if e.id() == EngineId::COPILOT {
                    "refused"
                } else {
                    "barrier"
                },
            })
            .collect();
        Ok(BarrierStatus {
            applies: true,
            holds: refusal.is_none(),
            refusal,
            take_ownership,
            harnesses,
        })
    }

    /// « Prendre la propriété » (ESC-82), the user's gesture after their consent: the folder `path` that « Ses
    /// fichiers » of the project `id` says is the Administrators group's (`BarrierStatus::take_ownership`) becomes the
    /// user's, its top only, nothing else changed. Any other path is refused. The refusals of that folder are
    /// forgotten: the next pose checks it again.
    pub(crate) fn barrier_take_ownership(&self, id: &str, path: &str) -> anyhow::Result<()> {
        let shown = self.barrier_status(id)?.take_ownership;
        anyhow::ensure!(
            shown.as_deref() == Some(path),
            tr!(
                "« Prendre la propriété » ne vaut que pour le dossier que « Ses fichiers » dit au groupe Administrateurs.",
                "“Take ownership” only applies to the folder “Its files” says belongs to the Administrators group."
            )
        );
        take_ownership(std::path::Path::new(path))?;
        let key = std::path::PathBuf::from(path);
        self.barrier_refusals.lock().retain(|_, r| r.path != key);
        Ok(())
    }

    /// Notes what a launch under the barrier of the agent `id` gave (`under_barrier`): posed, its project's refusal
    /// forgotten; refused by a rule that does not hold for its project (W3), kept for « Ses fichiers ». A refusal of
    /// the agent's own (its account is the user's own harness's: `Reason::UserHarness`) is not its project's.
    pub(crate) fn barrier_noted(&self, id: &str, r: &anyhow::Result<crate::engine::Program>) {
        let Some(project) = self
            .agent(id)
            .ok()
            .map(|h| h.lock().meta.project_id.clone())
        else {
            return;
        };
        match r {
            Ok(p) if p.fenced() => {
                self.barrier_refusals.lock().remove(&project);
            }
            Ok(_) => {}
            Err(e) => {
                if let Some(refusal) = e
                    .downcast_ref::<Refusal>()
                    .filter(|r| r.reason != Reason::UserHarness)
                {
                    self.barrier_refusals
                        .lock()
                        .insert(project, refusal.clone());
                }
            }
        }
    }

    /// W8: « Projet privé » switched on for the project `id`, under Windows: the refusals of each set that has agents
    /// posed now, without a consent of their own (the switch is the gesture), their progress told (`UiEvent::Barrier`).
    /// An agent's launch poses the rest of its barrier (its folders labeled « bas »), as before.
    pub(crate) fn pose_on_private(self: &Arc<Self>, id: &str) {
        if !self.barrier_on() {
            return;
        }
        let barriers = self.set_barriers();
        let core = self.clone();
        let id = id.to_string();
        tauri::async_runtime::spawn(async move {
            let (c, project) = (core.clone(), id.clone());
            let posed =
                tokio::task::spawn_blocking(move || pose_all(&c, &project, &barriers)).await;
            let refusal = match posed {
                Ok(Ok(())) => {
                    core.barrier_refusals.lock().remove(&id);
                    None
                }
                Ok(Err(r)) => {
                    let said = r.message();
                    if r.reason != Reason::UserHarness {
                        core.barrier_refusals.lock().insert(id.clone(), r.clone());
                    }
                    Some(said)
                }
                Err(e) => Some(e.to_string()),
            };
            core.hub.emit(UiEvent::Barrier {
                project_id: id,
                path: None,
                done: 0,
                total: 0,
                finished: true,
                refusal,
            });
        });
    }

    /// The refusals to pose for each set (`barrier::set_sid`) that has agents: those of one of its agents whose barrier
    /// can be derived, without its folders labeled « bas » nor its files to read (its launch poses them).
    fn set_barriers(&self) -> Vec<Barrier> {
        let private: std::collections::HashMap<String, bool> = self
            .projects
            .read()
            .iter()
            .map(|p| (p.id.clone(), p.private))
            .collect();
        let handles: Vec<crate::agent::AgentHandle> =
            self.agents.read().values().cloned().collect();
        let mut by_set: Vec<(String, Vec<String>)> = Vec::new();
        for h in handles {
            let (agent, project) = {
                let m = &h.lock().meta;
                (m.id.clone(), m.project_id.clone())
            };
            let Some(p) = private.get(&project) else {
                continue;
            };
            let set = escouade_model::barrier::set_sid(&project, *p);
            match by_set.iter_mut().find(|(s, _)| *s == set) {
                Some((_, agents)) => agents.push(agent),
                None => by_set.push((set, vec![agent])),
            }
        }
        by_set.sort();
        by_set
            .into_iter()
            .filter_map(|(_, mut agents)| {
                agents.sort();
                agents.iter().find_map(|a| self.agent_barrier(a).ok())
            })
            .filter(|b| !b.deny.is_empty())
            .map(|b| Barrier {
                low: Vec::new(),
                readable: Vec::new(),
                ..b
            })
            .collect()
    }
}

/// Why the barrier cannot hold on the project's folder `path` (W3): a volume without access rights, a network share,
/// a folder of another account. None elsewhere than Windows.
#[cfg(windows)]
fn folder_refusal(path: &std::path::Path) -> Option<Refusal> {
    use escouade_model::barrier::win;
    if let Err(r) = win::check_volume(path) {
        return Some(Refusal::new(path, r));
    }
    if !path.exists() {
        return None;
    }
    let user = win::current_user().ok()?;
    win::check_owner(path, &user)
        .err()
        .map(|r| Refusal::new(path, r))
}

#[cfg(not(windows))]
fn folder_refusal(_: &std::path::Path) -> Option<Refusal> {
    None
}

/// « Prendre la propriété » under Windows (`barrier::win::take_ownership`); refused elsewhere, where the barrier does
/// not apply.
#[cfg(windows)]
fn take_ownership(path: &std::path::Path) -> anyhow::Result<()> {
    escouade_model::barrier::win::take_ownership(path).map_err(|e| {
        anyhow::anyhow!(tr!(
            "Windows n’a pas laissé Escouade prendre la propriété de {path} ({error}). Fais-le dans Propriétés › Sécurité › Avancé, en administrateur.",
            "Windows didn’t let Escouade take ownership of {path} ({error}). Do it in Properties › Security › Advanced, as administrator.",
            path = path.display(),
            error = e
        ))
    })
}

#[cfg(not(windows))]
fn take_ownership(_: &std::path::Path) -> anyhow::Result<()> {
    anyhow::bail!("the barrier applies under Windows only")
}

/// Poses `barriers` (`set_barriers`), their progress told to the window, at most every 150 ms and at each path's end.
#[cfg(windows)]
fn pose_all(core: &Arc<Core>, project: &str, barriers: &[Barrier]) -> Result<(), Refusal> {
    use escouade_model::barrier::win;
    let register = core.data.barrier_register();
    let mut last = std::time::Instant::now();
    for b in barriers {
        win::pose(b, &register, &mut |p| {
            let end = p.done >= p.total;
            if !end && last.elapsed() < std::time::Duration::from_millis(150) {
                return;
            }
            last = std::time::Instant::now();
            core.hub.emit(UiEvent::Barrier {
                project_id: project.to_string(),
                path: Some(p.path.to_string_lossy().into_owned()),
                done: p.done,
                total: p.total,
                finished: false,
                refusal: None,
            });
        })?;
    }
    Ok(())
}

#[cfg(not(windows))]
fn pose_all(_: &Arc<Core>, _: &str, _: &[Barrier]) -> Result<(), Refusal> {
    Ok(())
}

#[cfg(test)]
#[path = "barrierview_tests.rs"]
mod tests;
