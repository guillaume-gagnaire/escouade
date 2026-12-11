//! What the core does with the team's Overseer (OE-3, `teamoverseer` for what needs no core). It runs in the core
//! without a window as in the app's, but only on a machine of the team in server mode (`Core::team_machine`), for the
//! teams this device is in under the role of service (OE-1), and only while it holds the lease of the team (OE-2).
//!
//! One pass every few seconds ([`Core::team_overseer_loop`]), team by team:
//! - **the lease** kept ([`escouade_team::LeaseKeeper`]): without it, its agent stops between two turns and the pass
//!   says on which machine it runs (« En attente : l'Overseer d'équipe tourne sur la machine build-2 »);
//! - **its agent** made, on the machine's harness accounts and its setting's model (Haiku by default), never a
//!   member's account, never `bypassPermissions`;
//! - **the administrators' instructions** of the machine's setting read once (their author an administrator then) and
//!   checked again at each action (`Core::team_overseer_gate`);
//! - **what it launches alone**: the tickets entrusted to the machine (`teamoverseer::confided`), a teammate's text
//!   accepted only as the team's rule `handoff.machineTakes` says (an administrator's by default);
//! - **what it proposes**: an interrupted ticket to take back on the machine, to whoever held it; the answers read,
//!   an accepted one acted on, then the proposal taken out, each write under the lease's token;
//! - **its wake-ups**: the events of its agents (the facts' bus) and of the team, gathered into one message.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Weak};
use std::time::Duration;

use anyhow::{bail, Context, Result};
use escouade_team::crypto::hlc::Hlc;
use escouade_team::crypto::{DeviceId, ProjectId, Role};
use escouade_team::lease::{self, LeaseKeeper, LeaseState};
use escouade_team::overseer::{Answer, Proposal, ProposalKind};
use escouade_team::wire::LeaseFenceWire;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};

use crate::agent::{AgentHandle, AgentRt};
use crate::core::Core;
use crate::facts::{Body, Fact};
use crate::i18n;
use crate::mcp::tools::ToolError;
use crate::mcp::Caller;
use crate::model::{new_id, now_ms, AgentMeta, Project};
use crate::overseer::{Event, Outgoing, Place};
use crate::paths;
use crate::teamboard::object_of;
use crate::teamoverseer::{
    self, confided, gate, in_scope, interrupted, read_directive, rule, Act, Config,
    DirectiveStatus, Holding, Read, Registry, Rule, Status, TeamEvent, TeamStatus,
};

/// What the machine keeps of its team's Overseer, team by team.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TeamState {
    /// Its agent.
    pub agent_id: Option<String>,
    /// The instructions of the setting as first read.
    pub read: BTreeMap<String, Read>,
    /// The proposals made, by what they are about (never twice).
    pub proposed: BTreeSet<String>,
    /// The tickets already told entrusted, and the answers already told.
    pub entrusted: BTreeSet<String>,
    pub answered: BTreeSet<String>,
    /// The keys of the tickets it launched, the last ones.
    pub launched: Vec<String>,
    /// Why it is stopped (OE-5), and what the stop interrupted: told once it runs again.
    pub stopped: Option<limits::Stopped>,
    /// What it said of a budget, once a month for each (`scope|month`).
    pub said: BTreeSet<String>,
    /// The thread of the team (OE-4): the last entry it took in, its actions that can be undone, its counters.
    #[serde(flatten)]
    pub thread: thread::Kept,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct HubState {
    pub teams: BTreeMap<String, TeamState>,
}

/// The launches kept in its state.
const LAUNCHED_KEPT: usize = 20;

/// What the core holds of the team's Overseer.
pub struct TeamHub {
    dir: PathBuf,
    teams_dir: PathBuf,
    pub(crate) state: Mutex<HubState>,
    keepers: Mutex<BTreeMap<String, Arc<LeaseKeeper>>>,
    /// The team's registry as last read (its administrators now, the names), by team.
    pub(crate) registries: Mutex<BTreeMap<String, Registry>>,
    /// The machine's setting as last read.
    pub(crate) config: Mutex<Config>,
    batch: Mutex<BTreeMap<String, Vec<TeamEvent>>>,
    status: Mutex<Status>,
    /// The scope of each team as last computed (project ids), for the tools of the MCP server.
    scopes: Mutex<BTreeMap<String, BTreeSet<String>>>,
    /// How many wake-up messages and passes went (the tests wait for them).
    pub(crate) wakes: AtomicU64,
    pub(crate) passes: AtomicU64,
    /// Its loop runs (one per core).
    started: std::sync::atomic::AtomicBool,
    /// One pass at a time (the loop's, a test's).
    pass_lock: tokio::sync::Mutex<()>,
    /// The teams this device is a machine of (the role of service), as the last pass read them (OE-5).
    services: Mutex<BTreeSet<String>>,
    /// What the machine starts no more, by team (OE-5): `team_gate` reads it before every start.
    gates: Mutex<BTreeMap<String, limits::Gate>>,
    /// The thread of each team as last read, and what waits to be written in it (OE-4).
    pub(crate) threads: Mutex<BTreeMap<String, thread::Live>>,
}

/// How often it looks, and how often its lease is renewed (the tests make both short).
pub fn every() -> Duration {
    Duration::from_millis(
        dev_ms("ESCOUADE_TEAM_OVERSEER_EVERY_MS").unwrap_or(teamoverseer::EVERY_MS),
    )
}

fn renew_every() -> Duration {
    dev_ms("ESCOUADE_TEAM_OVERSEER_RENEW_MS")
        .map(Duration::from_millis)
        .unwrap_or(lease::RENEW_EVERY)
}

fn dev_ms(var: &str) -> Option<u64> {
    std::env::var(var)
        .ok()
        .filter(|_| cfg!(debug_assertions))
        .and_then(|v| v.parse::<u64>().ok())
        .map(|ms| ms.max(100))
}

/// The machine's setting in the folder of the teams `teams_dir` (none: off).
pub fn read_config(teams_dir: &Path) -> Config {
    std::fs::read(teams_dir.join(teamoverseer::CONFIG))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

/// Writes the machine's setting (`escouade-server team overseer on|off`), readable by the service's user alone.
pub fn write_config(teams_dir: &Path, config: &Config) -> Result<()> {
    std::fs::create_dir_all(teams_dir)?;
    let bytes = serde_json::to_vec_pretty(config)?;
    paths::write_atomic(&teams_dir.join(teamoverseer::CONFIG), &bytes)
        .with_context(|| format!("{}", teams_dir.display()))
}

/// A gesture on the machine's setting: `escouade-server team overseer on|off|stop`, and the same from Escouade's
/// window on the server's space (ESC-34).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gesture {
    On,
    Off,
    /// Stopped here, without the server (OE-5), until `On`.
    Stop,
}

/// Applies `gesture` to the machine's setting in `teams_dir` and writes it: a server that runs reads it again within
/// its pass, and judges it by the policies (`overseer.enabled`, its harnesses and models) as it does any setting.
/// `engine` and `model` count for `On` alone; an empty model is the default one.
pub fn apply(
    teams_dir: &Path,
    gesture: Gesture,
    engine: Option<&str>,
    model: Option<&str>,
) -> Result<Config> {
    let mut config = read_config(teams_dir);
    match gesture {
        Gesture::On => {
            config.enabled = true;
            config.stopped = false;
            if let Some(m) = model {
                config.model = m.trim().to_string();
            }
            if let Some(e) = engine.map(str::trim).filter(|e| !e.is_empty()) {
                config.engine = Some(crate::model::EngineId::new(e));
            }
        }
        Gesture::Off => config.enabled = false,
        Gesture::Stop => config.stopped = true,
    }
    write_config(teams_dir, &config)?;
    Ok(config)
}

/// What the server last said of its team's Overseer.
pub fn read_status(teams_dir: &Path) -> Status {
    std::fs::read(teams_dir.join(teamoverseer::STATUS))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

impl TeamHub {
    pub fn load(data: &crate::paths::DataDir) -> Self {
        let dir = data.root().join("team-overseer");
        let state: HubState = std::fs::read(dir.join("state.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        Self {
            dir,
            teams_dir: data.root().join("teams"),
            state: Mutex::new(state),
            keepers: Mutex::default(),
            registries: Mutex::default(),
            config: Mutex::default(),
            batch: Mutex::default(),
            status: Mutex::default(),
            scopes: Mutex::default(),
            wakes: AtomicU64::new(0),
            passes: AtomicU64::new(0),
            started: std::sync::atomic::AtomicBool::new(false),
            pass_lock: tokio::sync::Mutex::const_new(()),
            services: Mutex::default(),
            gates: Mutex::default(),
            threads: Mutex::default(),
        }
    }

    fn save(&self) {
        let Ok(bytes) = serde_json::to_vec_pretty(&*self.state.lock()) else {
            return;
        };
        let written = std::fs::create_dir_all(&self.dir)
            .and_then(|()| paths::write_atomic(&self.dir.join("state.json"), &bytes));
        if let Err(e) = written {
            log::warn!("team overseer: state not saved: {e:#}");
        }
    }

    fn team_dir(&self, team: &str) -> PathBuf {
        self.dir.join(team)
    }

    pub(crate) fn teams_dir(&self) -> &Path {
        &self.teams_dir
    }

    fn push(&self, team: &str, e: TeamEvent) {
        let mut b = self.batch.lock();
        let list = b.entry(team.to_string()).or_default();
        if !list.contains(&e) {
            list.push(e);
        }
        if list.len() > crate::overseer::BATCH_MAX {
            list.remove(0);
        }
    }

    /// The lease's token of `team`, while this machine holds it.
    pub(crate) fn fence(&self, team: &str) -> Option<LeaseFenceWire> {
        self.keepers.lock().get(team).and_then(|k| k.fence())
    }
}

/// The facts' sink that wakes it.
pub struct TeamSink(pub Weak<Core>);

impl crate::facts::Sink for TeamSink {
    fn take(&self, fact: &Arc<Fact>) {
        if let Some(core) = self.0.upgrade() {
            core.team_overseer_fact(fact);
        }
    }
}

impl Core {
    /// Whether the agent `id` is a team's Overseer.
    pub fn is_team_overseer(&self, id: &str) -> bool {
        self.agent(id)
            .is_ok_and(|h| h.lock().meta.project_id == teamoverseer::PROJECT)
    }

    /// Whether `caller` is a team's Overseer.
    pub fn team_overseer_calls(&self, caller: &Caller) -> bool {
        matches!(caller, Caller::Agent(id) if self.is_team_overseer(id))
    }

    /// The team of the team's Overseer `agent_id`.
    pub(crate) fn team_overseer_team_of(&self, agent_id: &str) -> Option<String> {
        self.team_overseer
            .state
            .lock()
            .teams
            .iter()
            .find(|(_, s)| s.agent_id.as_deref() == Some(agent_id))
            .map(|(t, _)| t.clone())
    }

    /// The projects the team's Overseer `agent_id` sees: those of its team in its scope (never personal nor private),
    /// none when it is no team's Overseer.
    pub(crate) fn team_overseer_scope_of(&self, agent_id: &str) -> Vec<String> {
        let Some(team) = self.team_overseer_team_of(agent_id) else {
            return Vec::new();
        };
        self.team_overseer_scope(&team)
            .into_iter()
            .map(|p| p.id)
            .collect()
    }

    /// The projects of `team` in its scope (`teamoverseer::in_scope`), within `overseer.projects` (OE-5).
    pub(crate) fn team_overseer_scope(&self, team: &str) -> Vec<Project> {
        let bounds = self.team_overseer_bounds(team);
        self.projects
            .read()
            .iter()
            .filter(|p| in_scope(p, team) && bounds.allows_project(p))
            .cloned()
            .collect()
    }

    /// The lease's token of `team`, while this machine holds it and runs its Overseer: what its writes carry.
    pub(crate) fn team_overseer_fence(&self, team: &str) -> Option<LeaseFenceWire> {
        self.team_overseer.fence(team)
    }

    // ---------- the pass ----------

    /// While the core runs: a pass every few seconds (the module's doc).
    pub(crate) async fn team_overseer_loop(self: Arc<Self>) {
        if self.team_overseer.started.swap(true, Ordering::AcqRel) {
            return;
        }
        loop {
            if self.quitting.load(Ordering::Acquire) {
                self.team_overseer_stop_all().await;
                return;
            }
            self.team_overseer_pass().await;
            tokio::time::sleep(every()).await;
        }
    }

    /// Every lease given back and every agent stopped between two turns (the server stops, the setting turned off).
    pub(crate) async fn team_overseer_stop_all(self: &Arc<Self>) {
        let keepers: Vec<(String, Arc<LeaseKeeper>)> =
            std::mem::take(&mut *self.team_overseer.keepers.lock())
                .into_iter()
                .collect();
        for (team, k) in keepers {
            self.team_overseer_give_back(&team, k).await;
            self.team_overseer_rest(&team);
        }
    }

    /// One pass over the teams of this device.
    pub(crate) async fn team_overseer_pass(self: &Arc<Self>) {
        let _one = self.team_overseer.pass_lock.lock().await;
        let config = read_config(self.team_overseer.teams_dir());
        *self.team_overseer.config.lock() = config.clone();
        let machine = self.team_machine.load(Ordering::Relaxed);
        let lang = i18n::ui();
        let mut status = Status {
            enabled: config.enabled,
            at: now_ms(),
            teams: Vec::new(),
        };
        let Some(teams) = self.teams_link() else {
            self.team_overseer_status(status);
            return;
        };
        let views = teams.list().await;
        let known: BTreeSet<String> = views.iter().map(|v| v.id.clone()).collect();
        // A team this device left: its lease given back.
        let gone: Vec<(String, Arc<LeaseKeeper>)> = {
            let mut k = self.team_overseer.keepers.lock();
            let ids: Vec<String> = k.keys().filter(|t| !known.contains(*t)).cloned().collect();
            ids.into_iter()
                .filter_map(|t| k.remove(&t).map(|x| (t, x)))
                .collect()
        };
        for (team, k) in gone {
            k.stop().await;
            self.team_overseer_rest(&team);
            self.team_overseer.threads.lock().remove(&team);
        }
        self.team_overseer.set_services(
            views
                .iter()
                .filter(|v| machine && v.joined && v.role == "service")
                .map(|v| v.id.clone())
                .collect(),
        );
        for v in views {
            let mut ts = TeamStatus {
                team: v.id.clone(),
                name: v.name.clone(),
                engine: config.engine().as_str().to_string(),
                model: config.model(),
                ..Default::default()
            };
            let off = |ts: &mut TeamStatus, state: &str, text: String| {
                ts.state = state.into();
                ts.text = text;
            };
            // An administrator's switch in the team's thread (OE-4) wins over the machine's setting: on this machine,
            // off, or on another one.
            let service = machine && v.joined && v.role == "service";
            let switched = if service {
                self.team_overseer_switched(&teams, &v.id).await
            } else {
                None
            };
            let enabled = switched.unwrap_or(config.enabled);
            status.enabled |= enabled;
            if !enabled {
                let text = match switched {
                    Some(false) => self
                        .team_overseer_switch_text(&v.id)
                        .unwrap_or_else(|| tr_in!(lang, "éteint", "off")),
                    _ => tr_in!(lang, "éteint", "off"),
                };
                off(&mut ts, "off", text);
            } else if !machine {
                off(
                    &mut ts,
                    "notMachine",
                    tr_in!(
                        lang,
                        "il ne tourne que sur une machine en mode serveur (escouade-server)",
                        "it runs only on a machine in server mode (escouade-server)"
                    ),
                );
            } else if !v.joined || v.role != "service" {
                off(
                    &mut ts,
                    "notService",
                    tr_in!(
                        lang,
                        "cette machine n’est pas une machine de l’équipe (escouade-server team pair) : l’Overseer d’équipe ne tourne que sous le rôle de service",
                        "this machine is no machine of the team (escouade-server team pair): the team’s Overseer runs only under the role of service"
                    ),
                );
            }
            if !ts.state.is_empty() {
                let k = self.team_overseer.keepers.lock().remove(&v.id);
                if let Some(k) = k {
                    self.team_overseer_give_back(&v.id, k).await;
                }
                self.team_overseer_rest(&v.id);
                self.team_overseer.set_gate(&v.id, None);
                status.teams.push(ts);
                continue;
            }
            self.team_overseer_team(&teams, &v.id, &v.name, &config, &mut ts)
                .await;
            status.teams.push(ts);
        }
        self.team_overseer.passes.fetch_add(1, Ordering::AcqRel);
        self.team_overseer_status(status);
    }

    fn team_overseer_status(&self, status: Status) {
        let changed = {
            let mut s = self.team_overseer.status.lock();
            let mut a = s.clone();
            a.at = status.at;
            let changed = a != status;
            *s = status.clone();
            changed
        };
        let _ = changed;
        if let Ok(bytes) = serde_json::to_vec_pretty(&status) {
            let dir = self.team_overseer.teams_dir();
            if std::fs::create_dir_all(dir).is_ok() {
                let _ = paths::write_atomic(&dir.join(teamoverseer::STATUS), &bytes);
            }
        }
    }

    /// Its agent stopped between two turns (no lease, off): its session kept.
    fn team_overseer_rest(&self, team: &str) {
        // Not holding the lease: taking it again, it reads the thread from the last message handled and says so (OE-6).
        if let Some(live) = self.team_overseer.threads.lock().get_mut(team) {
            live.resumed = false;
            live.said_held = None;
        }
        let id = self
            .team_overseer
            .state
            .lock()
            .teams
            .get(team)
            .and_then(|s| s.agent_id.clone());
        let Some(h) = id.and_then(|id| self.agent(&id).ok()) else {
            return;
        };
        let stopped = {
            let mut rt = h.lock();
            if rt.meta.status.is_active() {
                None
            } else {
                rt.detach()
            }
        };
        if let Some(p) = stopped {
            p.close_input();
            self.emit_agent(&h);
        }
        self.team_overseer.batch.lock().remove(team);
    }

    /// One team, under the role of service: the lease, then what it does while it holds it.
    async fn team_overseer_team(
        self: &Arc<Self>,
        teams: &Arc<crate::teams::Teams>,
        team_id: &str,
        team_name: &str,
        config: &Config,
        ts: &mut TeamStatus,
    ) {
        let lang = i18n::ui();
        let Ok(shared) = teams.team(team_id) else {
            ts.state = "unknown".into();
            ts.text = tr_in!(
                lang,
                "équipe fermée sur cette machine",
                "team closed on this machine"
            );
            return;
        };
        // Its bounds (OE-5): stopped by a circuit breaker, the team, its harness, the machine or an hour offline, it
        // opens no turn; its agents follow as the stop says.
        let (bounds, stop) = self.team_overseer_stop_of(team_id, config);
        ts.max_agents = bounds.max_agents;
        if let Some(stop) = stop {
            if stop.told() {
                let k = self.team_overseer.keepers.lock().remove(team_id);
                if let Some(k) = k {
                    self.team_overseer_give_back(team_id, k).await;
                }
            }
            let scope = self.team_overseer_scope(team_id);
            ts.projects = scope.iter().map(|p| p.name.clone()).collect();
            self.team_overseer_halt(team_id, &stop, &scope);
            ts.state.clone_from(&stop.kind);
            ts.text = stop.text;
            return;
        }
        let keeper = {
            let existing = self.team_overseer.keepers.lock().get(team_id).cloned();
            match existing {
                Some(k) => k,
                None => {
                    let client = shared.lock().await.client().clone();
                    let k = LeaseKeeper::start(client, lease::OVERSEER, renew_every());
                    self.team_overseer
                        .keepers
                        .lock()
                        .insert(team_id.to_string(), k.clone());
                    k
                }
            }
        };
        // The registry now: the administrators and the names.
        let registry = {
            let mut team = shared.lock().await;
            registry_of(&mut team)
        };
        self.team_overseer
            .registries
            .lock()
            .insert(team_id.to_string(), registry.clone());
        let scope = self.team_overseer_scope(team_id);
        self.team_overseer.scopes.lock().insert(
            team_id.to_string(),
            scope.iter().map(|p| p.id.clone()).collect(),
        );
        ts.projects = scope.iter().map(|p| p.name.clone()).collect();
        self.team_overseer_directives(team_id, config, &registry, ts);
        match keeper.state() {
            LeaseState::Held { .. } => {}
            LeaseState::Waiting { holder, .. } => {
                // Looked at again at each pass: a lease given back is taken at once, not at the end of the other's.
                keeper.poke();
                let name = shared.lock().await.machine_name(&DeviceId(holder));
                ts.state = "waiting".into();
                ts.text = lease::waiting_text(name.as_deref());
                self.team_overseer_rest(team_id);
                return;
            }
            LeaseState::NotServed => {
                // A team server of before the leases (ESC-856): said, never an error.
                ts.state = "unknown".into();
                ts.text = tr_in!(
                    lang,
                    "l’Overseer d’équipe demande un serveur d’équipe plus récent : son administrateur doit le mettre à jour",
                    "the team's Overseer needs a newer team server: its administrator has to update it"
                );
                self.team_overseer_rest(team_id);
                return;
            }
            LeaseState::Unknown | LeaseState::Stopped => {
                ts.state = "unknown".into();
                ts.text = tr_in!(
                    lang,
                    "en attente du bail d’équipe (le serveur d’équipe n’a pas encore répondu)",
                    "waiting for the lease of the team (the team server has not answered yet)"
                );
                self.team_overseer_rest(team_id);
                return;
            }
        }
        ts.state = "held".into();
        ts.text = tr_in!(
            lang,
            "il tourne sur cette machine (bail d’équipe tenu)",
            "it runs on this machine (lease of the team held)"
        );
        match self.team_overseer_agent(team_id, team_name, config) {
            Ok(h) => {
                // It reads the folders of the projects of its scope and their copy of the team server, never another.
                let roots: Vec<PathBuf> = scope
                    .iter()
                    .flat_map(|p| [PathBuf::from(p.path.trim()), self.team_docs_root(&p.id)])
                    .filter(|p| !p.as_os_str().is_empty())
                    .collect();
                let mut rt = h.lock();
                rt.read_roots = roots;
                ts.agent = Some(rt.meta.id.clone());
            }
            Err(e) => {
                ts.text = tr_in!(
                    lang,
                    "bail tenu, mais son agent ne se fait pas : {e}",
                    "lease held, but its agent is not made: {e}",
                    e = format!("{e:#}")
                );
                return;
            }
        }
        self.team_overseer_back(team_id);
        // What holds its launches (a budget, the scope « Overseer d'équipe » on a project).
        let open = self.team_overseer_holds(team_id, &bounds, &scope, ts).await;
        for p in &scope {
            if open.iter().any(|o| o.id == p.id) {
                self.team_overseer_launch(team_id, &shared, p, &bounds)
                    .await;
            }
            self.team_overseer_propose_resumes(team_id, &shared, p)
                .await;
            ts.proposals += self.team_overseer_answers(team_id, &shared, p).await;
        }
        ts.launched = self
            .team_overseer
            .state
            .lock()
            .teams
            .get(team_id)
            .map(|s| s.launched.clone())
            .unwrap_or_default();
        // The thread (OE-4): it says it runs here, takes in the new messages and the « Annuler », writes what waits.
        let name = self.team_overseer_signer(&shared).await;
        let me = shared.lock().await.identity().member.to_string();
        let tickets = self.tickets.read().clone();
        let elsewhere: Vec<String> = scope
            .iter()
            .flat_map(|p| teamoverseer::elsewhere(&tickets, &p.id))
            .map(|t| t.key.clone())
            .collect();
        self.team_overseer_announce(team_id, &name, &me, &elsewhere);
        self.team_overseer_thread_work(team_id, &shared, &registry)
            .await;
        self.team_overseer_flush(team_id).await;
    }

    /// The instructions of the machine's setting: each read once (its author an administrator then, else refused for
    /// good), as `status` lists them.
    fn team_overseer_directives(
        &self,
        team_id: &str,
        config: &Config,
        registry: &Registry,
        ts: &mut TeamStatus,
    ) {
        let lang = i18n::ui();
        let now = now_ms();
        let mut changed = false;
        {
            let mut st = self.team_overseer.state.lock();
            let s = st.teams.entry(team_id.to_string()).or_default();
            for d in &config.directives {
                let read = s.read.entry(d.id.clone()).or_insert_with(|| {
                    changed = true;
                    read_directive(d, registry, now, lang)
                });
                let (admitted, why) = match read {
                    Read::Admitted(a) if registry.admins.contains(&a.member) => (true, None),
                    Read::Admitted(a) => (
                        false,
                        Some(tr_in!(
                            lang,
                            "{name} n’est plus administrateur : elle ne vaut plus",
                            "{name} is no longer an administrator: it no longer holds",
                            name = a.name
                        )),
                    ),
                    Read::Refused { why } => (false, Some(why.clone())),
                };
                ts.directives.push(DirectiveStatus {
                    id: d.id.clone(),
                    by: d.by.clone(),
                    actions: d.actions.clone(),
                    admitted,
                    why,
                });
            }
        }
        if changed {
            self.team_overseer.save();
        }
        // Those of the thread (OE-4): admitted while their author is an administrator.
        let (from_thread, read) = self.team_overseer_thread_directives(team_id);
        for d in from_thread {
            let (admitted, why) = match read.get(&d.id) {
                Some(Read::Admitted(a)) if registry.admins.contains(&a.member) => (true, None),
                Some(Read::Admitted(a)) => (
                    false,
                    Some(tr_in!(
                        lang,
                        "{name} n’est plus administrateur : elle ne vaut plus",
                        "{name} is no longer an administrator: it no longer holds",
                        name = a.name
                    )),
                ),
                _ => (false, None),
            };
            ts.directives.push(DirectiveStatus {
                id: d.id.clone(),
                by: match read.get(&d.id) {
                    Some(Read::Admitted(a)) => a.name.clone(),
                    _ => d.by.clone(),
                },
                actions: d.actions.clone(),
                admitted,
                why,
            });
        }
    }

    /// Its agent for `team_id`: made if it is not, in step with the setting otherwise (taken while it is at rest).
    fn team_overseer_agent(
        self: &Arc<Self>,
        team_id: &str,
        team_name: &str,
        config: &Config,
    ) -> Result<AgentHandle> {
        let engine = config.engine();
        let dir = self.team_overseer.team_dir(team_id);
        std::fs::create_dir_all(&dir).with_context(|| format!("{} not made", dir.display()))?;
        let lang = i18n::claude();
        let prompt = Some(teamoverseer::instructions(
            lang,
            team_name,
            self.feature_on(crate::features::Feature::Overseer),
        ));
        let existing = self
            .team_overseer
            .state
            .lock()
            .teams
            .get(team_id)
            .and_then(|s| s.agent_id.clone())
            .and_then(|id| self.agent(&id).ok());
        let model = self.model_for(engine, config.model());
        if let Some(h) = existing {
            let changed = {
                let mut rt = h.lock();
                let m = &mut rt.meta;
                let differs = m.engine != engine
                    || m.model != model
                    || m.effort != config.effort
                    || m.append_prompt != prompt
                    || m.archived;
                if differs && !m.status.is_active() {
                    if m.engine != engine {
                        m.session_id = None;
                        m.last_entry = None;
                        m.engine = engine;
                        m.account = String::new();
                    }
                    m.model = model.clone();
                    m.effort = config.effort.clone();
                    m.append_prompt = prompt.clone();
                    m.archived = false;
                    if let Some(p) = rt.detach() {
                        p.close_input();
                    }
                    true
                } else {
                    false
                }
            };
            if changed {
                if h.lock().meta.account.is_empty() {
                    let account = self.account_for_new(teamoverseer::PROJECT, engine)?;
                    h.lock().meta.account = account;
                }
                self.emit_agent(&h);
                self.request_save();
            }
            return Ok(h);
        }
        if !crate::engine::written(engine) {
            bail!(crate::engine::absent_line(engine, i18n::ui()));
        }
        // The machine's accounts alone: those of its settings that serve it (the first usable, the switch at the limit).
        let account = self.account_for_new(teamoverseer::PROJECT, engine)?;
        let meta = AgentMeta {
            id: new_id(),
            project_id: teamoverseer::PROJECT.into(),
            name: format!("{} · {team_name}", teamoverseer::NAME),
            named: true,
            engine,
            model,
            effort: config.effort.clone(),
            // Its tools are Escouade's; what it would write or run is refused. Never `bypassPermissions`.
            mode: "default".into(),
            account,
            cwd: dir.to_string_lossy().into_owned(),
            created_at: now_ms(),
            last_activity: now_ms(),
            append_prompt: prompt,
            ..Default::default()
        };
        let id = meta.id.clone();
        let h: AgentHandle = Arc::new(parking_lot::Mutex::new(AgentRt::new(
            meta,
            &self.data.conversations(),
        )));
        self.agents.write().insert(id.clone(), h.clone());
        self.team_overseer
            .state
            .lock()
            .teams
            .entry(team_id.to_string())
            .or_default()
            .agent_id = Some(id);
        self.team_overseer.save();
        self.emit_agent(&h);
        self.request_save();
        Ok(h)
    }

    /// The tickets entrusted to the machine in `p`, launched up to its places (O3-A): a teammate's text accepted only
    /// as the team's rule says (`handoff.machineTakes`, an administrator's by default); the Overseer told of each
    /// one the first time.
    async fn team_overseer_launch(
        self: &Arc<Self>,
        team_id: &str,
        shared: &crate::teams::Shared,
        p: &Project,
        bounds: &crate::teamoverseer_bounds::Bounds,
    ) {
        let tickets = self.tickets.read().clone();
        let running = tickets
            .iter()
            .filter(|t| {
                t.column == crate::model::Column::Doing
                    && Holding::of(t) == Holding::Machine
                    && t.team
                        .as_ref()
                        .is_some_and(|x| x.assigned_machine || x.assignee.is_none())
            })
            .count();
        let mut free = bounds.max_agents.saturating_sub(running);
        let locks = self.locks_for(&p.id);
        let entrusted: Vec<crate::model::Ticket> =
            confided(&tickets, &p.id, p.board.team_take_todo)
                .into_iter()
                .cloned()
                .collect();
        let rule = self.team_machine_takes(team_id);
        for t in entrusted {
            let Some(tt) = t.team.clone() else { continue };
            let first = self
                .team_overseer
                .state
                .lock()
                .teams
                .entry(team_id.to_string())
                .or_default()
                .entrusted
                .insert(t.id.clone());
            if first {
                self.team_overseer.push(
                    team_id,
                    TeamEvent::Entrusted {
                        ticket: t.key.clone(),
                        title: t.title.clone(),
                        project: p.name.clone(),
                        written_by: tt.written_by.clone(),
                    },
                );
                self.team_overseer.save();
            }
            if free == 0 || self.ticket(&t.id).is_ok_and(|x| x.forced) {
                continue;
            }
            // Its harness and its model (`overseer.engines`, `overseer.model`, crossed with the team's).
            let engine = t
                .engine
                .or(p.engine)
                .unwrap_or(crate::model::EngineId::CLAUDE);
            let model = if t.model.is_empty() {
                p.board.model.clone()
            } else {
                t.model.clone()
            };
            if let Some(why) = bounds.engine_refusal(&locks, engine.as_str(), &model, i18n::ui()) {
                log::info!("team overseer: {} not launched: {why}", t.key);
                continue;
            }
            // Its text written by other members: accepted on the machine only as the team's rule lets it.
            let unaccepted: Vec<String> = tt
                .foreign
                .iter()
                .filter(|s| !tt.accepted.contains(s))
                .cloned()
                .collect();
            if !unaccepted.is_empty() {
                let trusted = {
                    let team = shared.lock().await;
                    let roster = team.roster().ok();
                    unaccepted.iter().all(|s| {
                        let Some(device) = hex::decode(s)
                            .ok()
                            .and_then(|b| Hlc::from_bytes(&b))
                            .map(|h| h.device)
                        else {
                            return false;
                        };
                        let admin = team
                            .member_of(&device)
                            .and_then(|m| roster.as_ref().and_then(|r| r.role(&m)))
                            == Some(Role::Admin);
                        rule.takes(admin)
                    })
                };
                if !trusted {
                    log::info!(
                        "team overseer: {} waits for « Accepter » on the machine (a member's text)",
                        t.key
                    );
                    continue;
                }
                if let Err(e) = self.team_accept(&t.id, &tt.foreign) {
                    log::info!("team overseer: {} not accepted: {e:#}", t.key);
                    continue;
                }
            }
            match self.ticket_start_with(&t.id, None, None) {
                Ok(()) => {
                    free -= 1;
                    {
                        let mut st = self.team_overseer.state.lock();
                        let s = st.teams.entry(team_id.to_string()).or_default();
                        s.launched.retain(|k| k != &t.key);
                        s.launched.push(t.key.clone());
                        if s.launched.len() > LAUNCHED_KEPT {
                            s.launched.remove(0);
                        }
                    }
                    self.team_overseer.save();
                    log::info!("team overseer: {} launched on the machine", t.key);
                }
                Err(e) => log::info!("team overseer: {} not launched: {e:#}", t.key),
            }
        }
    }

    /// An interrupted ticket of `p` (its holder's lease ran out): « Reprendre sur la machine » proposed to whoever
    /// held it, once; never taken back alone.
    async fn team_overseer_propose_resumes(
        self: &Arc<Self>,
        team_id: &str,
        shared: &crate::teams::Shared,
        p: &Project,
    ) {
        let tickets = self.tickets.read().clone();
        let Some(pid) = p
            .team_project
            .as_deref()
            .and_then(object_of)
            .map(|o| ProjectId(o.0))
        else {
            return;
        };
        let lang = i18n::ui();
        let mut known: Option<Vec<(ProposalKind, String, i64)>> = None;
        for t in interrupted(&tickets, &p.id) {
            let Some(tt) = t.team.as_ref() else { continue };
            let Some(h) = tt.holder.as_ref() else {
                continue;
            };
            let key = format!("resume:{}:{}", tt.object, h.since);
            if self
                .team_overseer
                .state
                .lock()
                .teams
                .get(team_id)
                .is_some_and(|s| s.proposed.contains(&key))
            {
                continue;
            }
            // Proposed already by the machine that held the lease before (OE-6): not twice in the member's box.
            if known.is_none() {
                known = Some(
                    shared
                        .lock()
                        .await
                        .proposals(pid)
                        .map(|list| {
                            list.into_iter()
                                .map(|x| (x.proposal.kind, x.proposal.ticket, x.proposal.at))
                                .collect()
                        })
                        .unwrap_or_default(),
                );
            }
            if teamoverseer::proposed_before(known.as_deref().unwrap_or(&[]), &tt.object, h.since) {
                self.team_overseer
                    .state
                    .lock()
                    .teams
                    .entry(team_id.to_string())
                    .or_default()
                    .proposed
                    .insert(key);
                self.team_overseer.save();
                continue;
            }
            let Some(fence) = self.team_overseer_fence(team_id) else {
                return;
            };
            let proposal = Proposal {
                kind: ProposalKind::Resume,
                to: h.member.clone(),
                ticket: tt.object.clone(),
                key: t.key.clone(),
                text: tr_in!(
                    lang,
                    "{key} s’est interrompu chez toi (ton bail a expiré) : je peux le reprendre sur la machine de l’équipe.",
                    "{key} was interrupted at yours (your lease ran out): I can take it back on the team’s machine.",
                    key = t.key
                ),
                at: now_ms(),
            };
            let written = shared.lock().await.propose(pid, &proposal, fence).await;
            match written {
                Ok(_) => {
                    self.team_overseer
                        .state
                        .lock()
                        .teams
                        .entry(team_id.to_string())
                        .or_default()
                        .proposed
                        .insert(key);
                    self.team_overseer.save();
                    self.team_overseer.push(
                        team_id,
                        TeamEvent::Interrupted {
                            ticket: t.key.clone(),
                            project: p.name.clone(),
                            holder: h.name.clone(),
                        },
                    );
                }
                Err(e) => log::info!("team overseer: no proposal for {}: {e}", t.key),
            }
        }
    }

    /// The answers to its proposals in `p`: each told once, an accepted « reprendre » acted on (the ticket taken back
    /// on the machine), then the proposal taken out. How many still wait.
    async fn team_overseer_answers(
        self: &Arc<Self>,
        team_id: &str,
        shared: &crate::teams::Shared,
        p: &Project,
    ) -> usize {
        let Some(pid) = p
            .team_project
            .as_deref()
            .and_then(object_of)
            .map(|o| ProjectId(o.0))
        else {
            return 0;
        };
        let (proposals, names, me) = {
            let mut team = shared.lock().await;
            let me = DeviceId(team.client().device());
            let names = registry_of(&mut team).names;
            (team.proposals(pid).unwrap_or_default(), names, me)
        };
        let mut waiting = 0;
        for pr in proposals.into_iter().filter(|x| x.by == me) {
            let Some(answer) = pr.answer else {
                waiting += 1;
                continue;
            };
            let object = hex::encode(pr.object.0);
            let first = self
                .team_overseer
                .state
                .lock()
                .teams
                .entry(team_id.to_string())
                .or_default()
                .answered
                .insert(object.clone());
            if first {
                let accepted = answer == Answer::Accepted;
                let who = names
                    .get(&pr.proposal.to)
                    .cloned()
                    .unwrap_or_else(|| tr!("un administrateur", "an administrator"));
                self.team_overseer.push(
                    team_id,
                    TeamEvent::Answered {
                        ticket: pr.proposal.key.clone(),
                        project: p.name.clone(),
                        who,
                        accepted,
                        what: pr.proposal.text.clone(),
                    },
                );
                self.team_overseer.save();
                if accepted && pr.proposal.kind == ProposalKind::Resume {
                    let local = self
                        .tickets
                        .read()
                        .iter()
                        .find(|t| {
                            t.project_id == p.id
                                && t.team
                                    .as_ref()
                                    .is_some_and(|x| x.object == pr.proposal.ticket)
                        })
                        .map(|t| t.id.clone());
                    if let Some(id) = local {
                        if let Err(e) = self.team_resume(&id) {
                            log::info!("team overseer: {} not taken back: {e:#}", pr.proposal.key);
                        }
                    }
                }
            }
            if let Some(fence) = self.team_overseer_fence(team_id) {
                let ended = shared
                    .lock()
                    .await
                    .end_proposal(pid, pr.object, fence)
                    .await;
                if let Err(e) = ended {
                    log::info!("team overseer: a proposal not taken out: {e}");
                }
            }
        }
        waiting
    }

    /// A proposal of the team's Overseer `caller` (`team_propose`): to a member, or the administrators, in its
    /// project, under the lease's token. Never an order.
    pub(crate) async fn team_overseer_propose(
        self: &Arc<Self>,
        caller: &Caller,
        project: &Project,
        kind: ProposalKind,
        to: Option<&str>,
        ticket: Option<&crate::model::Ticket>,
        text: &str,
    ) -> std::result::Result<serde_json::Value, ToolError> {
        let lang = i18n::claude();
        let Caller::Agent(agent) = caller else {
            return Err(ToolError::Refused(only(lang)));
        };
        let Some(team_id) = self.team_overseer_team_of(agent) else {
            return Err(ToolError::Refused(only(lang)));
        };
        if !in_scope(project, &team_id) {
            return Err(ToolError::Refused(tr_in!(
                lang,
                "Ce projet n’est pas de ton équipe.",
                "This project is not your team’s."
            )));
        }
        let (Some(teams), Some(pid)) = (
            self.teams_link(),
            project
                .team_project
                .as_deref()
                .and_then(object_of)
                .map(|o| ProjectId(o.0)),
        ) else {
            return Err(ToolError::Failed("no team".into()));
        };
        let registry = self
            .team_overseer
            .registries
            .lock()
            .get(&team_id)
            .cloned()
            .unwrap_or_default();
        let to = match kind {
            ProposalKind::Setting => escouade_team::overseer::ADMINS.to_string(),
            _ => {
                let asked = to.unwrap_or_default();
                let found = registry
                    .member(asked)
                    .filter(|m| registry.names.contains_key(m));
                let held_by = ticket
                    .and_then(|t| t.team.as_ref())
                    .and_then(|x| x.holder.as_ref())
                    .map(|h| h.member.clone())
                    .filter(|m| !m.is_empty());
                match found.or(held_by) {
                    Some(m) => m,
                    None => {
                        return Err(ToolError::Failed(tr_in!(
                            lang,
                            "À qui ? Donne le nom d’un membre de l’équipe (to).",
                            "To whom? Give the name of a member of the team (to)."
                        )))
                    }
                }
            }
        };
        let text = text.trim();
        if text.is_empty() {
            return Err(ToolError::Failed(tr_in!(
                lang,
                "Écris la proposition (text).",
                "Write the proposal (text)."
            )));
        }
        let Some(fence) = self.team_overseer_fence(&team_id) else {
            return Err(ToolError::Refused(tr_in!(
                lang,
                "Cette machine ne tient plus le bail d’équipe : elle ne parle plus au nom de l’Overseer d’équipe.",
                "This machine no longer holds the lease of the team: it no longer speaks in the name of the team’s Overseer."
            )));
        };
        let proposal = Proposal {
            kind,
            to: to.clone(),
            ticket: ticket
                .and_then(|t| t.team.as_ref())
                .map(|x| x.object.clone())
                .unwrap_or_default(),
            key: ticket.map(|t| t.key.clone()).unwrap_or_default(),
            text: text.to_string(),
            at: now_ms(),
        };
        let shared = teams.team(&team_id).map_err(ToolError::Failed)?;
        let object = shared
            .lock()
            .await
            .propose(pid, &proposal, fence)
            .await
            .map_err(|e| ToolError::Failed(crate::teams::say(&e)))?;
        Ok(serde_json::json!({
            "proposal": hex::encode(object.0),
            "to": registry.names.get(&to).cloned().unwrap_or_else(|| to.clone()),
            "kind": kind,
        }))
    }

    // ---------- its wake-ups ----------

    /// A fact of the bus: an event for the team's Overseer whose scope holds its project.
    pub(crate) fn team_overseer_fact(&self, fact: &Fact) {
        let agent_id = fact
            .agent
            .as_ref()
            .map(|a| a.id.clone())
            .unwrap_or_default();
        if !agent_id.is_empty() && self.is_team_overseer(&agent_id) {
            // Its own turn ended: what it said goes in the thread (OE-4).
            if matches!(fact.body, Body::TurnEnded { .. }) {
                self.team_overseer_turn_ended(&agent_id);
            }
            return;
        }
        let Some(p) = fact.project.as_ref().filter(|p| !p.private) else {
            return;
        };
        let team = {
            let scopes = self.team_overseer.scopes.lock();
            scopes
                .iter()
                .find(|(t, s)| s.contains(&p.id) && self.team_overseer.fence(t).is_some())
                .map(|(t, _)| t.clone())
        };
        let Some(team) = team else { return };
        // Its agents alone: those of the machine on the projects of its scope.
        let agent = fact
            .agent
            .as_ref()
            .map(|a| a.name.clone())
            .unwrap_or_default();
        let key = fact.ticket.as_ref().map(|t| t.key.clone());
        let project = p.name.clone();
        let event = match &fact.body {
            Body::TurnEnded { end, error } => Some(Event::Turn {
                agent,
                project,
                ticket: key,
                end: end.clone(),
                error: error.clone(),
            }),
            Body::RequestPermission {
                request_id,
                tool,
                arg,
            } => Some(Event::Permission {
                agent,
                agent_id,
                project,
                request: request_id.clone(),
                tool: tool.clone(),
                arg: arg.clone(),
            }),
            Body::RequestQuestion {
                request_id,
                questions,
            } => Some(Event::Question {
                agent,
                agent_id,
                project,
                request: request_id.clone(),
                questions: questions.clone(),
            }),
            Body::TicketColumn { to, .. } if to == "review" || to == "done" => {
                fact.ticket.as_ref().map(|t| Event::Column {
                    ticket: t.key.clone(),
                    title: t.title.clone(),
                    project,
                    to: to.clone(),
                })
            }
            Body::TestsResult { passed: false } => key.map(|ticket| Event::Blocked {
                ticket,
                project,
                why: tr_in!(i18n::claude(), "tests en échec", "tests failed"),
            }),
            _ => None,
        };
        if let Some(event) = event {
            self.team_overseer.push(&team, TeamEvent::Agent { event });
        }
    }

    /// A budget of the team crossed, a circuit breaker, a message of the thread (OE-4): for its Overseer.
    #[allow(dead_code)]
    pub(crate) fn team_overseer_note(&self, team: &str, e: TeamEvent) {
        if self.team_overseer.fence(team).is_some() {
            self.team_overseer.push(team, e);
        }
    }

    /// What was gathered for `team`, sent to its agent in one message when it is at rest.
    async fn team_overseer_flush(self: &Arc<Self>, team: &str) {
        let Some(id) = self
            .team_overseer
            .state
            .lock()
            .teams
            .get(team)
            .and_then(|s| s.agent_id.clone())
        else {
            return;
        };
        let Ok(h) = self.agent(&id) else { return };
        if h.lock().meta.status.is_active() {
            return;
        }
        // A message of the thread (OE-4) goes alone, marked with its author, as a person's to their Overseer; the
        // events of the team, gathered, after it.
        let thread = {
            let mut b = self.team_overseer.batch.lock();
            let list = b.entry(team.to_string()).or_default();
            list.iter()
                .position(|e| matches!(e, TeamEvent::Thread { .. }))
                .map(|i| list.remove(i))
        };
        if let Some(TeamEvent::Thread {
            author,
            role,
            id,
            text,
            said,
        }) = thread
        {
            let len = h.lock().conv.items().len();
            self.team_overseer_answering(team, &id, len);
            let text = teamoverseer::thread_text(i18n::claude(), &author, &role, &id, said, &text);
            self.team_overseer.wakes.fetch_add(1, Ordering::AcqRel);
            if let Err(e) = self.send_by_app(&id_of_agent(&h), text).await {
                log::warn!("team overseer: the thread's message not given: {e:#}");
            }
            return;
        }
        let events = self
            .team_overseer
            .batch
            .lock()
            .remove(team)
            .unwrap_or_default();
        if events.is_empty() {
            return;
        }
        let text = teamoverseer::wake_text(i18n::claude(), &events);
        self.team_overseer.wakes.fetch_add(1, Ordering::AcqRel);
        if let Err(e) = self.send_by_app(&id, text).await {
            log::warn!("team overseer: not woken: {e:#}");
        }
    }

    // ---------- the guard ----------

    /// The guard of the actions that go out, for the team's Overseer (O5-A, `teamoverseer::gate`): the ticket's
    /// holder from this machine, the instructions of the setting and the registry as last read.
    pub(crate) fn team_overseer_gate(
        &self,
        caller: &Caller,
        actions: &[Outgoing],
        place: &Place,
    ) -> std::result::Result<(), ToolError> {
        let lang = i18n::claude();
        let Caller::Agent(agent) = caller else {
            return Ok(());
        };
        let Some(team) = self.team_overseer_team_of(agent) else {
            return Err(ToolError::Refused(only(lang)));
        };
        let holding = match &place.ticket_id {
            Some(id) => self
                .ticket(id)
                .map(|t| Holding::of(&t))
                .unwrap_or(Holding::Nobody),
            None => Holding::Nobody,
        };
        // Its line of the table (§5.1): a ticket validated, or a push, a tag, a publication for its agents.
        let act = match (&place.ticket_id, &holding) {
            (Some(_), Holding::Member(_)) => Act::TouchMemberTicket,
            (Some(_), _) => Act::ApproveMachineTicket,
            (None, _) => Act::PushTagPublish,
        };
        match rule(act) {
            Rule::Alone => return Ok(()),
            Rule::UnderAdminDirective => {}
            // A member's ticket: `gate` says why, never.
            Rule::Never | Rule::OnlyProposing => {}
        }
        // `overseer.mayApprove: false` (OE-5): nothing goes out, even under an instruction.
        if let Some(why) = self.team_overseer_bounds(&team).approve_refusal(lang) {
            return Err(ToolError::Refused(why));
        }
        let config = self.team_overseer.config.lock().clone();
        let mut read = self
            .team_overseer
            .state
            .lock()
            .teams
            .get(&team)
            .map(|s| s.read.clone())
            .unwrap_or_default();
        // The instructions of the setting, then those of the thread (OE-4).
        let mut directives = config.directives.clone();
        let (from_thread, thread_read) = self.team_overseer_thread_directives(&team);
        directives.extend(from_thread);
        read.extend(thread_read);
        let registry = self
            .team_overseer
            .registries
            .lock()
            .get(&team)
            .cloned()
            .unwrap_or_default();
        let projects: BTreeMap<String, String> = self
            .projects
            .read()
            .iter()
            .map(|p| (p.id.clone(), p.name.clone()))
            .collect();
        gate(
            &directives,
            &read,
            &registry,
            &projects,
            actions,
            place,
            &holding,
            now_ms(),
            lang,
        )
        .map(|_| ())
        .map_err(ToolError::Refused)
    }

    /// What the team's Overseer never does to a ticket a member holds: approve it, send it back, move it (§5.1).
    pub(crate) fn team_overseer_hands_off(
        &self,
        caller: &Caller,
        ticket: &crate::model::Ticket,
    ) -> std::result::Result<(), ToolError> {
        if !self.team_overseer_calls(caller) {
            return Ok(());
        }
        if let (Holding::Member(name), Rule::Never) =
            (Holding::of(ticket), rule(Act::TouchMemberTicket))
        {
            return Err(ToolError::Refused(tr_in!(
                i18n::claude(),
                "Escouade refuse : {key} est tenu par {name}. L’Overseer d’équipe ne valide, ne renvoie, ne déplace ni n’arrête jamais ce qu’un membre tient : un mot dans le fil, ou une proposition (team_propose).",
                "Escouade refuses: {key} is held by {name}. The team’s Overseer never approves, sends back, moves nor stops what a member holds: a word in the thread, or a proposal (team_propose).",
                key = ticket.key,
                name = name
            )));
        }
        Ok(())
    }
}

/// A proposal of the team's Overseer to this device's member, as the box « À toi » shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProposalView {
    /// Its object in the journal (hex).
    pub object: String,
    pub kind: ProposalKind,
    /// The ticket's object (hex) and key; empty for a setting.
    pub ticket: String,
    pub key: String,
    pub text: String,
    pub at: i64,
    /// The machine that wrote it, by its name (« Overseer d'équipe · build-1 »).
    pub by: String,
}

/// The proposals of the team's Overseer in the project `pid` for this device's member (or the administrators, when it
/// is one), not answered yet: only those a machine of the team wrote (`Team::proposals`).
pub(crate) fn proposals_for_me(
    team: &mut escouade_team::Team,
    pid: ProjectId,
) -> Vec<ProposalView> {
    let me = hex::encode(team.identity().member.0);
    let admin = team.is_admin().unwrap_or(false);
    let Ok(list) = team.proposals(pid) else {
        return Vec::new();
    };
    list.into_iter()
        .filter(|p| p.answer.is_none())
        .filter(|p| {
            p.proposal.to == me || (p.proposal.to == escouade_team::overseer::ADMINS && admin)
        })
        .map(|p| {
            let machine = team.name_of(pid, &p.by).unwrap_or_default();
            ProposalView {
                object: hex::encode(p.object.0),
                kind: p.proposal.kind,
                ticket: p.proposal.ticket,
                key: p.proposal.key,
                text: p.proposal.text,
                at: p.proposal.at,
                by: if machine.is_empty() {
                    teamoverseer::NAME.to_string()
                } else {
                    format!("{} · {machine}", teamoverseer::NAME)
                },
            }
        })
        .collect()
}

impl Core {
    /// The proposals to this member in `project_id`, as a reading found them: the box told when they changed.
    pub(crate) fn set_team_proposals(&self, project_id: &str, list: Vec<ProposalView>) {
        let changed = {
            let mut all = self.team_proposals.lock();
            let before = all.get(project_id).cloned().unwrap_or_default();
            if list.is_empty() {
                all.remove(project_id);
            } else {
                all.insert(project_id.to_string(), list.clone());
            }
            before != list
        };
        if changed {
            self.inbox_view_told(project_id);
        }
    }

    /// « Accepter » or « Refuser » a proposal of the team's Overseer (OE-3): the answer written in the project's
    /// journal (the member's own field of it); accepted, a ticket entrusted becomes this member's (their autopilot
    /// takes it if they run one). The Overseer reads the answer at its next pass.
    pub(crate) async fn team_proposal_answer(
        self: &Arc<Self>,
        v: &crate::inboxviews::InboxItem,
        accepted: bool,
    ) -> Result<()> {
        let object = v
            .key
            .rsplit(':')
            .next()
            .and_then(object_of)
            .ok_or_else(|| {
                anyhow::anyhow!(tr!("Proposition introuvable.", "Proposal not found."))
            })?;
        let project = self.project(&v.project_id)?;
        let Some((teams, team_id, pid)) = self.team_project_of(&project) else {
            bail!(tr!(
                "Ce projet n’est plus celui d’une équipe.",
                "This project is no longer a team’s."
            ));
        };
        let shared = teams.team(&team_id).map_err(|e| anyhow::anyhow!(e))?;
        {
            let mut team = shared.lock().await;
            let answer = if accepted {
                Answer::Accepted
            } else {
                Answer::Declined
            };
            team.answer_proposal(pid, object, answer)
                .map_err(|e| anyhow::anyhow!(crate::teams::say(&e)))?;
            let _ = team.flush_project(pid).await;
        }
        if accepted && v.proposal == Some(ProposalKind::Entrust) {
            if let Some(id) = &v.ticket_id {
                self.team_assign(id, true).await?;
            }
        }
        {
            let mut all = self.team_proposals.lock();
            if let Some(list) = all.get_mut(&v.project_id) {
                list.retain(|p| p.object != hex::encode(object.0));
            }
        }
        self.team_boards_soon();
        Ok(())
    }
}

fn id_of_agent(h: &AgentHandle) -> String {
    h.lock().meta.id.clone()
}

fn only(lang: crate::i18n::Lang) -> String {
    tr_in!(
        lang,
        "Cet outil est réservé à l’Overseer d’équipe.",
        "This tool is reserved to the team’s Overseer."
    )
}

/// The team's registry now: its administrators, and the names its members wrote in the projects.
pub(crate) fn registry_of(team: &mut escouade_team::Team) -> Registry {
    let mut r = Registry::default();
    let members = team.members().unwrap_or_default();
    for (m, role, _) in &members {
        if *role == Role::Admin {
            r.admins.insert(hex::encode(m.0));
        }
    }
    for p in team.projects() {
        for (d, name) in team.names(p).unwrap_or_default() {
            if let Some(m) = members
                .iter()
                .find(|(_, _, ds)| ds.contains(&d))
                .map(|(m, _, _)| *m)
            {
                r.names.entry(hex::encode(m.0)).or_insert(name);
            }
        }
    }
    for (m, _, _) in &members {
        r.names.entry(hex::encode(m.0)).or_default();
    }
    r
}

#[cfg(test)]
#[path = "teamoverseer_core_tests.rs"]
mod tests;

#[path = "teamoverseer_limits.rs"]
mod limits;

#[path = "teamoverseer_thread.rs"]
pub(crate) mod thread;

#[cfg(test)]
#[path = "teamcohabit_core_tests.rs"]
mod cohabit_tests;
