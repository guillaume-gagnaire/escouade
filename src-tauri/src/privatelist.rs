//! What a project reaches of a private network, as Réglages du projet › Réseau privé shows it (RP-5, ESC-601,
//! `docs/PRIVATE-NETWORK.md` § 4.4, R4, R5; spec « Escouade à distance › Atteindre un réseau privé »), and the request of
//! the box « À toi » when a connector a project needs is cut (§ 4.8).
//!
//! - **The proposal** ([`Core::project_network`]): the hosts the repository's `.escouade.yml` proposes
//!   (`private_network.hosts`, `projectfile::NETWORK_HOSTS`), or the team's file when the repository says nothing (its
//!   `defaults`). Never applied by itself: the user accepts it by its fingerprint (`projectfile::network_fingerprint`),
//!   as the file's commands, and it is asked for again when it changes ([`Core::accept_network_proposal`]). Each host
//!   goes to the connector whose ceiling holds it; one that no ceiling holds is said, left out.
//! - **Imposed** by the team (its `enforced`): the list is the team's, written by the core whenever the project's file is
//!   read or its page shown ([`Core::settle_network_list`]), and the page cannot change it.
//! - **Never an agent** (R5): no MCP tool reads nor writes any of it; the commands are served to a computer's window.
//! - **The box** ([`down_connectors`]): a connector cut for more than [`DOWN_ASK_MS`] that a project's list needs is a
//!   view of the box, one per connector, gone when it comes back; a watch ([`Core::watch_down_connectors`]) tells the
//!   window when one comes or goes.

use crate::core::Core;
use crate::projectfile::{self, NETWORK_HOSTS};
use anyhow::Result;
use escouade_gate::{Allowed, Connectors, Known, Lists, Reach, Target};
use serde::Serialize;
use std::collections::BTreeSet;
use std::sync::Arc;

/// How long a connector a project needs may be cut before the box asks for it: 10 minutes.
pub const DOWN_ASK_MS: u64 = 10 * 60 * 1000;

/// The variable that shortens [`DOWN_ASK_MS`] in a build of development (the e2e of RP-8, ESC-605); never read in a
/// release.
pub const TEST_DOWN_ASK_VAR: &str = "ESCOUADE_TEST_DOWN_ASK_MS";

/// How long a connector may be cut before the box asks for it: [`DOWN_ASK_MS`], or in a build of development what
/// [`TEST_DOWN_ASK_VAR`] says (in milliseconds), so that an e2e sees the request without waiting 10 minutes.
pub fn down_ask_ms() -> u64 {
    #[cfg(debug_assertions)]
    if let Some(ms) = std::env::var(TEST_DOWN_ASK_VAR)
        .ok()
        .and_then(|v| v.trim().parse::<u64>().ok())
    {
        return ms;
    }
    DOWN_ASK_MS
}

/// The tests' clock ahead of the system's, so that 10 minutes pass at once (nextest runs each test in its own process).
#[cfg(test)]
pub static AHEAD_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn now() -> u64 {
    let now = crate::model::now_ms() as u64;
    #[cfg(test)]
    let now = now + AHEAD_MS.load(std::sync::atomic::Ordering::Relaxed);
    now
}

/// Where a proposal comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ProposedBy {
    /// The repository's `.escouade.yml`.
    Repository,
    /// The `.escouade.yml` of the project's team (TS-13), as a default.
    Team,
}

/// A host proposed, and the connector whose ceiling holds it (none: no ceiling does).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Proposed {
    pub host: String,
    pub port: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub connector: Option<String>,
}

/// The list a file proposes for the project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Proposal {
    pub by: ProposedBy,
    /// The team's name, when it comes from (or is imposed by) a team.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub team: Option<String>,
    /// Its fingerprint, which accepting it names.
    pub hash: String,
    pub hosts: Vec<Proposed>,
    /// Accepted already: its fingerprint is the one kept.
    pub accepted: bool,
}

/// A project's private network, as its page shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectNetwork {
    /// The hosts it reaches, each with its connector.
    pub hosts: Vec<Allowed>,
    /// What a file proposes, when one does and the list is not imposed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proposal: Option<Proposal>,
    /// The team that imposes the list: it cannot be changed here.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fixed_by: Option<String>,
    /// What the team imposes, when it does: its hosts, each with its connector (none: no ceiling holds it).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fixed: Option<Vec<Proposed>>,
}

/// The connector of `t`: the first, by name, whose ceiling holds it.
fn connector_of<'a>(known: &'a [Known], t: &Target) -> Option<&'a Known> {
    let mut fits: Vec<&Known> = known
        .iter()
        .filter(|k| k.ceiling.iter().any(|p| p.matches(t)))
        .collect();
    fits.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
    fits.into_iter().next()
}

/// `hosts`, each tied to the connector whose ceiling holds it.
pub fn place(known: &[Known], hosts: &[Target]) -> Vec<Proposed> {
    hosts
        .iter()
        .map(|t| Proposed {
            host: t.host.clone(),
            port: t.port,
            connector: connector_of(known, t).map(|k| k.id.clone()),
        })
        .collect()
}

/// The hosts placed that a connector holds, as a list writes them.
fn allowed(placed: &[Proposed]) -> Vec<Allowed> {
    placed
        .iter()
        .filter_map(|p| {
            Some(Allowed {
                host: p.host.clone(),
                port: p.port,
                connector: p.connector.clone()?,
            })
        })
        .collect()
}

fn same_hosts(a: &[Allowed], b: &[Allowed]) -> bool {
    let set = |l: &[Allowed]| -> BTreeSet<(String, u16, String)> {
        l.iter()
            .map(|x| (x.host.clone(), x.port, x.connector.clone()))
            .collect()
    };
    set(a) == set(b)
}

/// A connector cut for more than [`DOWN_ASK_MS`] that a project needs, as the box says it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownConnector {
    pub id: String,
    pub name: String,
    /// Cut since (ms since 1970).
    pub since: u64,
    /// The projects whose list needs it (their ids, sorted).
    pub projects: Vec<String>,
}

/// The connectors cut for more than [`down_ask_ms`] at `now` that a project's list of `lists` needs: one each.
pub fn down_connectors(known: &[Known], lists: &Lists, now: u64) -> Vec<DownConnector> {
    let mut out: Vec<DownConnector> = known
        .iter()
        .filter_map(|k| {
            let Reach::Down { since_ms } = k.reach else {
                return None;
            };
            if now.saturating_sub(since_ms) < down_ask_ms() {
                return None;
            }
            let projects: Vec<String> = lists
                .projects
                .iter()
                .filter(|(_, l)| l.hosts.iter().any(|a| a.connector == k.id))
                .map(|(p, _)| p.clone())
                .collect();
            (!projects.is_empty()).then(|| DownConnector {
                id: k.id.clone(),
                name: k.name.clone(),
                since: since_ms,
                projects,
            })
        })
        .collect();
    out.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
    out
}

impl Core {
    fn known_connectors(&self) -> Vec<Known> {
        self.private_network
            .registry()
            .map(|r| r.known())
            .unwrap_or_default()
    }

    /// What the team of `project` imposes on its private network's list: the team's name and the hosts.
    fn network_imposed(&self, project: &str) -> Option<(String, Vec<Target>)> {
        let (team, layers) = self.team_layers_for(project)?;
        let hosts = projectfile::network_hosts(&layers.enforced)?;
        Some((team, hosts))
    }

    /// The team that imposes the private network's list of `project`, when one does.
    pub(crate) fn network_fixed_by(&self, project: &str) -> Option<String> {
        self.network_imposed(project).map(|(team, _)| team)
    }

    /// What a file proposes for `project`: the repository's `.escouade.yml`, else its team's as a default.
    fn network_proposed(&self, project: &str) -> Option<(ProposedBy, Option<String>, Vec<Target>)> {
        let p = self.project(project).ok()?;
        if let Some(hosts) = p
            .shared
            .file
            .as_ref()
            .and_then(|f| projectfile::network_hosts(&f.values))
        {
            return Some((ProposedBy::Repository, None, hosts));
        }
        let (team, layers) = self.team_layers_for(project)?;
        let hosts = projectfile::network_hosts(&layers.defaults)?;
        Some((ProposedBy::Team, Some(team), hosts))
    }

    /// The list the team imposes on `project` written, when it differs from the one kept (hosts that no ceiling holds
    /// left out: they come with the connector that holds them). Called when the project's file is read and when its
    /// page is shown. Whether it wrote.
    pub(crate) fn settle_network_list(&self, project: &str) -> bool {
        let Some((team, hosts)) = self.network_imposed(project) else {
            return false;
        };
        if self.private_network.registry().is_none() {
            return false;
        }
        let want = allowed(&place(&self.known_connectors(), &hosts));
        let hash = projectfile::network_fingerprint(&hosts);
        let now = self.project_hosts(project).unwrap_or_default();
        if same_hosts(&now.hosts, &want) && now.accepted == hash {
            return false;
        }
        match self.write_project_hosts(project, want, Some(hash)) {
            Ok(_) => {
                log::info!("private network: the list of the project {project} imposed by the team {team} written");
                true
            }
            Err(e) => {
                log::warn!("private network: the list the team {team} imposes on {project}: {e:#}");
                false
            }
        }
    }

    /// The private network of `project`, as Réglages du projet › Réseau privé shows it: its list, what a file proposes,
    /// what its team imposes (written first, when it changed).
    pub fn project_network(&self, project: &str) -> Result<ProjectNetwork> {
        self.project(project)?;
        self.settle_network_list(project);
        let list = self.project_hosts(project)?;
        let known = self.known_connectors();
        if let Some((team, hosts)) = self.network_imposed(project) {
            return Ok(ProjectNetwork {
                hosts: list.hosts,
                proposal: None,
                fixed_by: Some(team),
                fixed: Some(place(&known, &hosts)),
            });
        }
        let proposal = self.network_proposed(project).map(|(by, team, hosts)| {
            let hash = projectfile::network_fingerprint(&hosts);
            Proposal {
                by,
                team,
                accepted: hash == list.accepted,
                hash,
                hosts: place(&known, &hosts),
            }
        });
        Ok(ProjectNetwork {
            hosts: list.hosts,
            proposal,
            fixed_by: None,
            fixed: None,
        })
    }

    /// « Accepter cette liste »: the list a file proposes for `project`, if it is still the one the user read (`hash`),
    /// becomes its list, each host with the connector whose ceiling holds it (one that none holds left out, said by the
    /// page); its fingerprint kept, so that it is asked for again only when it changes.
    pub fn accept_network_proposal(&self, project: &str, hash: &str) -> Result<ProjectNetwork> {
        if let Some(team) = self.network_fixed_by(project) {
            anyhow::bail!(tr!(
                "La liste du réseau privé de ce projet est imposée par l’équipe {team} : il n’y a rien à accepter.",
                "The private network's list of this project is imposed by the team {team}: there is nothing to accept."
            ));
        }
        let Some((_, _, hosts)) = self.network_proposed(project) else {
            anyhow::bail!(tr!(
                "Aucun {NETWORK_HOSTS} n’est proposé pour ce projet.",
                "No {NETWORK_HOSTS} is proposed for this project."
            ));
        };
        if projectfile::network_fingerprint(&hosts) != hash {
            anyhow::bail!(tr!(
                "La liste proposée a changé depuis : relis-la.",
                "The list proposed changed since: read it again."
            ));
        }
        let want = allowed(&place(&self.known_connectors(), &hosts));
        self.write_project_hosts(project, want, Some(hash.to_string()))?;
        self.project_network(project)
    }

    /// The connectors cut for more than 10 minutes that a project needs, now.
    pub(crate) fn down_connectors_now(&self) -> Vec<DownConnector> {
        let Some(registry) = self.private_network.registry() else {
            return Vec::new();
        };
        let lists = Lists::read(&self.lists_file()).unwrap_or_default();
        down_connectors(&registry.known(), &lists, now())
    }

    /// Tells the window to read the box again whenever a connector a project needs passes its 10 minutes cut, or comes
    /// back: checked every 15 s while the server serves a private network. One the box served cut is told when it comes
    /// back, even if the watch never saw it cut (the window read it between two looks, ESC-72).
    pub(crate) fn watch_down_connectors(self: &Arc<Self>) {
        let weak = Arc::downgrade(self);
        tokio::spawn(async move {
            let mut was: Vec<Down> = Vec::new();
            loop {
                tokio::time::sleep(std::time::Duration::from_secs(15)).await;
                let Some(core) = weak.upgrade() else {
                    return;
                };
                let now: Vec<Down> = core
                    .down_connectors_now()
                    .into_iter()
                    .map(|d| (d.id, d.since, d.projects))
                    .collect();
                let served = core.private_network.take_served();
                for p in projects_to_tell(&was, &served, &now) {
                    core.inbox_view_told(&p);
                }
                was = now;
            }
        });
    }
}

/// A connector cut as the watch compares it: its id, since when (ms), the projects that need it.
pub(crate) type Down = (String, u64, Vec<String>);

/// The projects whose box the watch tells to read again, from what it saw at its last look (`was`), what the box
/// served meanwhile (`served`) and what is cut `now`: those of every connector cut or back since its last look, and
/// those of a connector the box served that is no longer cut (a window shows it, the watch may never have seen it).
pub(crate) fn projects_to_tell(was: &[Down], served: &[Down], now: &[Down]) -> BTreeSet<String> {
    let changed = was != now;
    was.iter()
        .chain(now)
        .filter(|_| changed)
        .chain(served.iter().filter(|d| !now.contains(d)))
        .flat_map(|(_, _, p)| p.iter().cloned())
        .collect()
}
