//! The audit machine in the core (AU-5, `docs/TEAM-AUDIT.md` §3.2, §4.4, §5.2): a device that emits the team's audit
//! (a machine of the team under the role of service, OE-1; an administrator's device when the team has none, A2-A)
//! reads what the server cannot (`escouade_team::machine`), names it, and writes it to its outputs (a file, the
//! standard output, syslog), each with its buffer on the disk, in one chain signed by its own Ed25519 key, inscribed in
//! the stream of the audit's key (§5.2, link 1).
//!
//! - **Where it is set**: `teams/audit-machine.json` ([`MachineConfig`]), written by `escouade-server team audit` on a
//!   machine of service, or by Réglages › Équipe › Audit on an administrator's device. The same outputs as the
//!   server's (AU-2): `--audit-file`, `--audit-stdout`, `--audit-syslog`, `--audit-syslog-ca`, `--audit-cef`.
//! - **Switched on**: the first pass writes « l'audit est allumé » in the team's journal (`audit::switch`), which every
//!   member sees in Réglages › Équipe, with what goes out; off, it writes the last checkpoint and « éteint ».
//! - **The pass** (every 15 s): the team's group, its streams, the facts of the stations, the claims and the passages
//!   (`machine::pass`), and here the memory (accepted, put in quarantine: `teammemory.rs`) and the budgets crossed
//!   (`teamcosts.rs`). An administrator's device emits while the app is open, and says at its return what happened
//!   while it was closed, in the journal's order.
//! - **The checkpoint** of the head (§5.2, link 4): every hour, and when it is switched off, an `audit.checkpoint` in
//!   the outputs and in the stream of the audit's key, signed by the leaf, which every member reads.
//! - **For `escouade-audit verify`**: `teams/audit/<team>/keys.json` (the emitters' keys and the server's, as the
//!   journal says them, signed by this machine's key) and `checkpoints.jsonl` (the checkpoints read from the team's
//!   stream), written at each pass; `escouade-server team audit --export-keys` copies them.
//! - **No tool of the MCP server** switches it, reads it nor exports it.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use escouade_audit::event::{BudgetCrossed, BudgetTarget, MemoryDetail, MemoryTarget};
use escouade_audit::words::TicketKey;
use escouade_audit::{Draft, Fact, Id, Limits, Name, OutputConfig, Outputs, Source, Time};
use serde::{Deserialize, Serialize};

use crate::core::Core;

/// Where the machine's audit is set, under `teams/`.
pub const CONFIG_FILE: &str = "audit-machine.json";
/// What each team's audit machine did last, under `teams/` (read by `escouade-server team audit --status` and the
/// window).
pub const STATUS_FILE: &str = "audit-machine-status.json";

/// The machine's audit, as set.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct MachineConfig {
    /// Emit the team's audit (and say so in its journal).
    pub on: bool,
    pub outputs: OutputConfig,
    /// The server's audit keys (`server-…` → `ed25519:…`) to inscribe in the journal (`escouade-team-server
    /// audit-key`).
    pub server_keys: BTreeMap<String, String>,
}

impl MachineConfig {
    pub fn check(&self) -> Result<(), String> {
        if self.on && !self.outputs.is_on() {
            return Err(tr!(
                "l’audit allumé va à une sortie au moins : un fichier, la sortie standard ou une adresse syslog",
                "the audit on goes to one output at least: a file, the standard output or a syslog address"
            ));
        }
        self.outputs.check()
    }
}

/// Where the audit machine is set: for one team (`teams/audit/<team>/config.json`, the window's), else for every team
/// this device emits the audit of (`teams/audit-machine.json`, `escouade-server team audit`'s).
pub fn config_path(teams: &Path, team: Option<&str>) -> PathBuf {
    match team {
        Some(t) => team_dir(teams, t).join("config.json"),
        None => teams.join(CONFIG_FILE),
    }
}

fn read_config(path: &Path) -> Option<MachineConfig> {
    std::fs::read(path)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
}

/// The audit machine of the team `team`: its own setting, else the one of every team.
pub fn load_config(teams: &Path, team: &str) -> MachineConfig {
    read_config(&config_path(teams, Some(team)))
        .or_else(|| read_config(&config_path(teams, None)))
        .unwrap_or_default()
}

pub fn save_config(teams: &Path, team: Option<&str>, config: &MachineConfig) -> Result<(), String> {
    config.check()?;
    let path = config_path(teams, team);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let bytes = serde_json::to_vec_pretty(config).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &path).map_err(|e| e.to_string())
}

/// What the audit machine of a team did last.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct MachineStatus {
    /// This device emits the team's audit (its machine, or an administrator's when it has none).
    pub emitter: bool,
    /// It emits now: an emitter, the audit set on.
    pub emitting: bool,
    /// Its emitter's id in the audit (the device, hex).
    pub device: String,
    /// The outputs (`file`, `stdout`, `syslog`), and those that do not answer, with why.
    pub outputs: Vec<String>,
    pub failing: Vec<String>,
    /// The events emitted since the start, those waiting in the buffers, the chain's number.
    pub events: u64,
    pub waiting: usize,
    pub seq: u64,
    /// When the last pass ended, and the last checkpoint (ms).
    pub last_pass: Option<i64>,
    pub checkpoint_at: Option<i64>,
    pub error: Option<String>,
    /// The team's projects, and the short names of those it does not follow.
    pub projects: usize,
    pub unfollowed: Vec<String>,
}

impl MachineStatus {
    /// The status of an emitter whose audit was just switched off.
    fn off(self) -> MachineStatus {
        MachineStatus {
            emitting: false,
            ..self
        }
    }
}

/// An emitter's outputs and where its checkpoints stand, by team.
struct Running {
    outputs: Outputs,
    config: OutputConfig,
    checkpoint_at: i64,
    events: u64,
}

type Runners = Mutex<BTreeMap<PathBuf, BTreeMap<String, Running>>>;

/// The outputs open, by the teams' folder (a test runs several cores in one process) and team.
fn runners() -> &'static Runners {
    static R: OnceLock<Runners> = OnceLock::new();
    R.get_or_init(Default::default)
}

/// How often the pass runs: 15 s, or `ESCOUADE_TEAM_AUDIT_EVERY_MS` in a build of development (the e2e).
pub fn every_ms() -> u64 {
    std::env::var("ESCOUADE_TEAM_AUDIT_EVERY_MS")
        .ok()
        .filter(|_| cfg!(debug_assertions))
        .and_then(|v| v.parse::<u64>().ok())
        .map_or(15_000, |ms| ms.max(200))
}

/// How often a checkpoint goes: an hour, or `ESCOUADE_TEAM_AUDIT_CHECKPOINT_MS` in a build of development.
pub fn checkpoint_ms() -> i64 {
    std::env::var("ESCOUADE_TEAM_AUDIT_CHECKPOINT_MS")
        .ok()
        .filter(|_| cfg!(debug_assertions))
        .and_then(|v| v.parse::<i64>().ok())
        .map_or(3_600_000, |ms| ms.max(200))
}

fn audit_team(id: &str, name: &str) -> escouade_audit::Team {
    escouade_audit::Team {
        id: Id::new(id.to_ascii_lowercase()).unwrap_or_else(|_| Id::new("team").expect("a word")),
        name: Name::new(name.chars().take(80).collect::<String>()).ok(),
    }
}

/// The folder of a team's audit (its buffers, its exports), under `teams/audit/<team>`.
pub fn team_dir(teams: &Path, team: &str) -> PathBuf {
    teams.join("audit").join(team)
}

/// What the core says beside the machine's pass: the memories accepted or put in quarantine, the budgets crossed.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Told {
    memories: BTreeSet<String>,
    rules: BTreeSet<String>,
    budgets: BTreeSet<String>,
}

fn told_path(teams: &Path, team: &str) -> PathBuf {
    team_dir(teams, team).join("told.json")
}

fn load_told(teams: &Path, team: &str) -> Told {
    std::fs::read(told_path(teams, team))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

fn save_told(teams: &Path, team: &str, told: &Told) {
    if let Ok(b) = serde_json::to_vec(told) {
        let _ = std::fs::create_dir_all(team_dir(teams, team));
        let _ = std::fs::write(told_path(teams, team), b);
    }
}

fn id_or(s: &str) -> Option<Id> {
    Id::new(s.to_ascii_lowercase()).ok()
}

/// The memories accepted and the quarantines, once each (`teammemory.rs` judges them as every device does).
pub(crate) fn memory_facts(
    resolved: &crate::teammemory::Resolved,
    names: &BTreeMap<String, String>,
    told: &mut BTreeSet<String>,
    rules_told: &mut BTreeSet<String>,
) -> Vec<Fact> {
    let mut out = Vec::new();
    let named = |m: &str| {
        names
            .get(m)
            .and_then(|n| Name::new(n.chars().take(80).collect::<String>()).ok())
    };
    for e in &resolved.entries {
        if e.standing != crate::teammemory::Standing::Accepted || !told.insert(e.id.clone()) {
            continue;
        }
        let by = e.reviewed_by.clone().unwrap_or_default();
        out.push(Fact::MemoryAccepted {
            actor: escouade_audit::Actor {
                member: id_or(&by),
                name: named(&by),
                ..Default::default()
            },
            target: MemoryTarget {
                memory: id_or(&e.id),
                ticket: e
                    .provenance
                    .agent
                    .as_ref()
                    .and_then(|a| a.ticket.as_deref())
                    .and_then(|k| TicketKey::new(k).ok()),
            },
            detail: MemoryDetail {
                provenance: id_or(&e.provenance.device),
                count: 1,
            },
        });
    }
    for r in &resolved.rules {
        if !rules_told.insert(r.id.clone()) {
            continue;
        }
        out.push(Fact::MemoryQuarantined {
            actor: escouade_audit::Actor {
                member: id_or(&r.by),
                name: named(&r.by)
                    .or_else(|| Name::new(r.by_name.chars().take(80).collect::<String>()).ok()),
                ..Default::default()
            },
            target: MemoryTarget {
                memory: None,
                ticket: r
                    .rule
                    .ticket
                    .as_deref()
                    .and_then(|k| TicketKey::new(k).ok()),
            },
            detail: MemoryDetail {
                provenance: r
                    .rule
                    .device
                    .as_deref()
                    .or(r.rule.member.as_deref())
                    .and_then(id_or),
                count: r.count as u32,
            },
        });
    }
    out
}

/// The budgets of TS-16 at 80 % or 100 %, once a month and threshold.
pub(crate) fn budget_facts(
    budgets: &[crate::teamcosts::BudgetState],
    stops: bool,
    month: &str,
    told: &mut BTreeSet<String>,
) -> Vec<Fact> {
    let mut out = Vec::new();
    for b in budgets {
        let threshold: u8 = if b.pct >= 100.0 {
            100
        } else if b.pct >= crate::teamcosts::WARN_PCT {
            80
        } else {
            continue;
        };
        let key = format!("{month}|{}:{}|{threshold}", b.scope, b.of);
        if !told.insert(key) {
            continue;
        }
        let budget = format!(
            "{}-{}",
            b.scope,
            if b.of.is_empty() { "team" } else { &b.of }
        );
        let Some(budget) = id_or(&budget.chars().take(96).collect::<String>()) else {
            continue;
        };
        out.push(Fact::BudgetCrossed {
            actor: Default::default(),
            target: BudgetTarget {
                budget,
                name: Name::new(b.name.chars().take(80).collect::<String>()).ok(),
            },
            detail: BudgetCrossed {
                percent: threshold,
                autopilot_stopped: stops && threshold == 100,
            },
        });
    }
    out
}

/// What one pass found to emit, with the team's name and where to write it.
pub(crate) struct Emitted {
    pub team: String,
    pub name: String,
    pub key: escouade_audit::SigningKey,
    pub device: String,
    pub found: Vec<escouade_team::machine::Found>,
    pub extra: Vec<Fact>,
    pub projects: usize,
    pub unfollowed: Vec<String>,
    pub keys_json: String,
    pub heads: Vec<String>,
}

/// Writes what a pass found to the team's outputs (opened at the first, again when the outputs changed), and the
/// checkpoint when it is due (`force`: now). Blocking (a file, syslog): on a thread of its own. Answers the status,
/// and the line of the checkpoint written, if one was.
pub(crate) fn write(
    teams: &Path,
    config: &OutputConfig,
    e: Emitted,
    force_checkpoint: bool,
) -> (MachineStatus, Option<String>) {
    let mut status = MachineStatus {
        emitter: true,
        emitting: true,
        device: e.device.clone(),
        projects: e.projects,
        unfollowed: e.unfollowed.clone(),
        ..MachineStatus::default()
    };
    let team = audit_team(&e.team, &e.name);
    let dir = team_dir(teams, &e.team);
    let mut all = runners().lock().unwrap_or_else(|p| p.into_inner());
    let open = all.entry(teams.to_path_buf()).or_default();
    if open.get(&e.team).is_some_and(|r| r.config != *config) {
        open.remove(&e.team);
    }
    if !open.contains_key(&e.team) {
        let device = match Id::new(e.device.clone()) {
            Ok(d) => d,
            Err(err) => {
                status.error = Some(err.to_string());
                return (status, None);
            }
        };
        match Outputs::open(
            config,
            &dir.join("out"),
            escouade_audit::outputs::Signer {
                key: e.key.clone(),
                device,
                source: Source::Machine,
                team: team.clone(),
            },
            env!("CARGO_PKG_VERSION"),
            Limits::default(),
        ) {
            Ok(outputs) => {
                open.insert(
                    e.team.clone(),
                    Running {
                        outputs,
                        config: config.clone(),
                        checkpoint_at: crate::model::now_ms(),
                        events: 0,
                    },
                );
            }
            Err(err) => {
                status.error = Some(err.to_string());
                return (status, None);
            }
        }
    }
    let r = open.get_mut(&e.team).expect("opened");
    let mut errors = Vec::new();
    for f in e.found {
        let source = if f.station {
            Source::Device
        } else {
            Source::Machine
        };
        let draft = Draft {
            fact: f.fact,
            at: Time::from_millis(f.at),
            anchor: f.anchor,
        };
        match r.outputs.push(source, team.clone(), draft) {
            Ok(_) => r.events += 1,
            Err(err) => errors.push(err.to_string()),
        }
    }
    let now = crate::model::now_ms();
    for fact in e.extra {
        let draft = Draft {
            fact,
            at: Time::from_millis(now),
            anchor: None,
        };
        match r.outputs.push(Source::Machine, team.clone(), draft) {
            Ok(_) => r.events += 1,
            Err(err) => errors.push(err.to_string()),
        }
    }
    let mut checkpoint = None;
    let due = now - r.checkpoint_at >= checkpoint_ms();
    if (due || force_checkpoint) && r.outputs.chain().seq > 0 {
        let chain = r.outputs.chain().clone();
        if let Some(head) = chain.prev.clone() {
            let draft = Draft {
                fact: Fact::AuditCheckpoint {
                    actor: Default::default(),
                    target: escouade_audit::Nothing {},
                    detail: escouade_audit::event::Checkpoint {
                        seq: chain.seq,
                        head,
                    },
                },
                at: Time::from_millis(now),
                anchor: None,
            };
            match r.outputs.push(Source::Machine, team.clone(), draft) {
                Ok(sealed) => {
                    r.events += 1;
                    r.checkpoint_at = now;
                    checkpoint = Some(sealed.line);
                }
                Err(err) => errors.push(err.to_string()),
            }
        }
    }
    let failed = r.outputs.send(&team, false);
    status.outputs = [
        config.file.as_ref().map(|_| "file"),
        config.stdout.then_some("stdout"),
        config.syslog.as_ref().map(|_| "syslog"),
    ]
    .into_iter()
    .flatten()
    .map(str::to_owned)
    .collect();
    status.failing = failed
        .into_iter()
        .map(|(o, why)| format!("{o}: {why}"))
        .collect();
    status.events = r.events;
    status.waiting = r.outputs.waiting();
    status.seq = r.outputs.chain().seq;
    status.last_pass = Some(now);
    status.checkpoint_at = Some(r.checkpoint_at);
    status.error = errors.into_iter().next();
    drop(all);
    // The exports of `escouade-audit verify`.
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(dir.join("keys.json"), &e.keys_json);
    let mut heads = e.heads.join("\n");
    if !heads.is_empty() {
        heads.push('\n');
    }
    let _ = std::fs::write(dir.join("checkpoints.jsonl"), heads);
    (status, checkpoint)
}

/// Closes a team's outputs (the audit switched off, or this device no longer emits), after a last send.
pub(crate) fn close(teams: &Path, team: &str) {
    let mut all = runners().lock().unwrap_or_else(|p| p.into_inner());
    if let Some(open) = all.get_mut(teams) {
        if let Some(mut r) = open.remove(team) {
            let t = escouade_audit::Team {
                id: Id::new("team").expect("a word"),
                name: None,
            };
            let _ = r.outputs.send(&t, true);
        }
    }
}

pub fn load_status(teams: &Path) -> BTreeMap<String, MachineStatus> {
    std::fs::read(teams.join(STATUS_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

fn save_status(teams: &Path, all: &BTreeMap<String, MachineStatus>) {
    if let Ok(b) = serde_json::to_vec_pretty(all) {
        let tmp = teams.join(STATUS_FILE).with_extension("tmp");
        if std::fs::write(&tmp, b).is_ok() {
            let _ = std::fs::rename(&tmp, teams.join(STATUS_FILE));
        }
    }
}

impl Core {
    /// Starts the pass of the audit machine (with the teams, at the start): every 15 s.
    pub(crate) fn start_team_auditor(self: &Arc<Self>) {
        let me = Arc::downgrade(self);
        tauri::async_runtime::spawn(async move {
            let tick = std::time::Duration::from_millis(every_ms());
            loop {
                tokio::time::sleep(tick).await;
                let Some(core) = me.upgrade() else { break };
                core.team_auditor_pass().await;
            }
        });
    }

    /// One pass of the audit machine over the teams this device emits for.
    pub async fn team_auditor_pass(self: &Arc<Self>) {
        let Some(teams) = self.teams_link() else {
            return;
        };
        let root = teams.audit_root();
        let mut all = load_status(&root);
        for id in teams.ids() {
            let config = load_config(&root, &id);
            let status = self
                .team_auditor_once(&teams, &root, &id, &config, false)
                .await;
            all.insert(id, status);
        }
        save_status(&root, &all);
    }

    /// One pass for the team `id`; `closing`: the audit is being switched off (the last checkpoint goes).
    pub(crate) async fn team_auditor_once(
        self: &Arc<Self>,
        teams: &Arc<crate::teams::Teams>,
        root: &Path,
        id: &str,
        config: &MachineConfig,
        closing: bool,
    ) -> MachineStatus {
        // One pass at a time (the watch's and a gesture's of the window): a pass reads from where the last stopped.
        static ONE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
        let _one = ONE.lock().await;
        let mut told = load_told(root, id);
        let read = teams
            .audit_machine_pass(id, config, &mut told.memories, &mut told.rules)
            .await;
        let (emitted, pass) = match read {
            Ok(Some(e)) => e,
            Ok(None) => {
                close(root, id);
                let emitter = teams.audit_emitter(id).await;
                return MachineStatus {
                    emitter,
                    ..MachineStatus::default()
                };
            }
            Err(error) => {
                return MachineStatus {
                    emitter: true,
                    error: Some(error),
                    ..MachineStatus::default()
                };
            }
        };
        // The budgets crossed, as this device weighs them (when it holds the costs' summary).
        let mut emitted = emitted;
        if let Ok(costs) = self.team_costs_view(id).await {
            emitted.extra.extend(budget_facts(
                &costs.budgets,
                costs.rules.stop,
                &crate::teams::month_now(),
                &mut told.budgets,
            ));
        }
        save_told(root, id, &told);
        let (root2, outputs, team) = (root.to_path_buf(), config.outputs.clone(), id.to_owned());
        let force = closing || !config.on;
        let written =
            tokio::task::spawn_blocking(move || write(&root2, &outputs, emitted, force)).await;
        let (status, checkpoint) = match written {
            Ok(w) => w,
            Err(e) => {
                return MachineStatus {
                    emitter: true,
                    error: Some(e.to_string()),
                    ..MachineStatus::default()
                }
            }
        };
        // What was found is in the buffers: the pass is kept (an output that could not open keeps nothing, and the
        // next pass reads it again).
        if status.error.is_none() || status.events > 0 {
            if let Err(e) = teams.audit_machine_save(&team, &pass).await {
                log::info!("team audit: where the pass stopped is not kept: {e}");
            }
        }
        if let Some(line) = checkpoint {
            if let Err(e) = teams.audit_write_head(&team, &line).await {
                log::info!("team audit: the checkpoint is not in the team's stream: {e}");
            }
        }
        if !config.on {
            // Switched off: the last checkpoint went, « éteint » goes in the journal.
            if let Err(e) = teams.audit_switch(&team, false).await {
                log::info!("team audit: not switched off in the journal: {e}");
            }
            close(root, id);
            return MachineStatus {
                emitter: true,
                ..status
            }
            .off();
        }
        if closing {
            close(root, id);
        }
        status
    }
}

/// The exports of `escouade-audit verify`: the keys (`--keys`) and the checkpoints (`--checkpoints`).
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Exports {
    pub keys: String,
    pub checkpoints: String,
}

/// Réglages › Équipe › Audit (AU-5): what every member sees (on or off, who switched it, what goes out), and what the
/// device that emits it sets and did.
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MachineView {
    pub team: String,
    pub screen: crate::teams::AuditScreen,
    /// The events of the closed list (`docs/TEAM-AUDIT.md` §1): what goes out, at most.
    pub kinds: Vec<&'static str>,
    /// This device's outputs, as set (its own, when it emits).
    pub config: MachineConfig,
    pub status: MachineStatus,
}

/// The view of the screen for the team `team`.
pub async fn machine_view(core: &Arc<Core>, team: &str) -> Result<MachineView, String> {
    let teams = core
        .teams_link()
        .ok_or_else(|| "Les équipes ne sont pas prêtes.".to_string())?;
    let screen = teams.audit_screen(team).await?;
    let root = teams.audit_root();
    let mut status = load_status(&root).remove(team).unwrap_or_default();
    status.emitter = screen.emitter;
    Ok(MachineView {
        team: team.to_owned(),
        kinds: Fact::NAMES.to_vec(),
        config: if screen.emitter {
            load_config(&root, team)
        } else {
            MachineConfig::default()
        },
        status,
        screen,
    })
}

/// Sets this device's audit machine (its outputs, on or off) and runs a pass at once: an emitter's device alone.
pub async fn machine_set(
    core: &Arc<Core>,
    team: &str,
    config: MachineConfig,
) -> Result<MachineView, String> {
    let teams = core
        .teams_link()
        .ok_or_else(|| "Les équipes ne sont pas prêtes.".to_string())?;
    if !teams.audit_emitter(team).await {
        return Err(tr!(
            "seul l’appareil qui émet l’audit de l’équipe le règle : sa machine, ou un administrateur quand elle n’en a pas",
            "only the device that emits the team's audit sets it: its machine, or an administrator when it has none"
        ));
    }
    let root = teams.audit_root();
    save_config(&root, Some(team), &config)?;
    let status = core
        .team_auditor_once(&teams, &root, team, &config, false)
        .await;
    let mut all = load_status(&root);
    all.insert(team.to_owned(), status);
    save_status(&root, &all);
    machine_view(core, team).await
}
