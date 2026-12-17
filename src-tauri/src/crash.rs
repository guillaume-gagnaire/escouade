//! The resume after a brutal stop (ESC-81, the spec's « Données et coupures › Arrêt brutal »): what does not need the
//! core. `crash_core` holds what the core does with it.
//!
//! - **The marker** (`running.json` in the data folder, `Marker`): posed as the core loads, taken away by the clean stop
//!   (`Core::shutdown`: « Quitter », an update, a restart asked for, the service of `escouade-server` stopped). Found at
//!   a start, the run before ended otherwise: a crash, `taskkill /F` or `kill -9`, a power cut, the system that fell.
//! - **The journal of the work**, in the marker: what each agent had under way (its turn, its background tasks and
//!   subagents, a question or a permission waiting), written by `paths::write_atomic` as soon as it changes, never for
//!   a line of output. Its sign of life (`alive_at`) is written again every `ALIVE_EVERY`: the hour of the stop told.
//! - **The verdict** of each agent cut (`judge`), **the message** it is sent (`message`), **the notice** the window
//!   shows until the user closes it (`Notice`, in `crash.json`), and the cause the journal knows (`cause_in`).

use crate::i18n::Lang;
use crate::model::{AgentMeta, AgentStatus};
use crate::plan::{BgKind, RunStatus};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The marker's file, in the data folder.
pub const MARKER: &str = "running.json";
/// The notice's file, in the data folder, until the user closes it.
pub const NOTICE: &str = "crash.json";
/// The marker's sign of life is written again this often: the hour of a stop is told within it.
pub const ALIVE_EVERY: Duration = Duration::from_secs(30);
/// The crash loop: a brutal stop less than this after an automatic resume began resumes nothing by itself.
pub const LOOP_WINDOW_MS: i64 = 10 * 60_000;
/// Between two resumes: one at a time, each started and given its message, then this pause before the next.
pub const GAP_MS: u64 = 10_000;
/// The line the journal gets as a marker is posed: what `cause_in` reads after.
pub const STARTED_LINE: &str = "brutal stop marker posed";

// ---------- the journal of the work ----------

/// What an agent waited for an answer to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Asked {
    Question,
    Permission,
}

/// What ran beside or under an agent's turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RunKind {
    Command,
    Monitor,
    Remote,
    Teammate,
    Subagent,
    Workflow,
}

/// One thing that ran: its kind, its title, the command of a command or a monitor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Running {
    pub kind: RunKind,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
}

/// What an agent had under way, as the journal keeps it: its name and its project's, to say it even when it is gone.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Work {
    pub name: String,
    pub project: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub project_name: String,
    /// Its turn was running (or waited for an answer).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub turn: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub asked: Option<Asked>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub running: Vec<Running>,
}

/// The most characters of a title or a command the journal keeps.
const MAX_TEXT: usize = 160;

fn clip(text: &str) -> String {
    let text = text.trim();
    match text.char_indices().nth(MAX_TEXT) {
        Some((at, _)) => format!("{}…", &text[..at]),
        None => text.to_string(),
    }
}

impl Work {
    /// What `meta` has under way: its turn, the question or permission it waits for (`asked`, from its requests), what
    /// runs in its plan (background tasks, subagents, workflows). An archived agent has nothing.
    pub fn of(meta: &AgentMeta, asked: Option<Asked>, project_name: &str) -> Work {
        let mut w = Work {
            name: meta.name.clone(),
            project: meta.project_id.clone(),
            project_name: project_name.to_string(),
            ..Default::default()
        };
        if meta.archived {
            return w;
        }
        w.turn = meta.status.is_active();
        w.asked = asked.filter(|_| meta.status == AgentStatus::Waiting);
        if let Some(plan) = meta.plan.as_ref() {
            for t in plan
                .bg_tasks
                .iter()
                .filter(|t| t.status == RunStatus::Running)
            {
                let kind = match t.kind {
                    BgKind::Command => RunKind::Command,
                    BgKind::Monitor => RunKind::Monitor,
                    BgKind::Remote => RunKind::Remote,
                    BgKind::Teammate => RunKind::Teammate,
                };
                w.running.push(Running {
                    kind,
                    title: clip(&t.title),
                    command: t.command.as_deref().map(clip),
                });
            }
            for a in plan
                .agents
                .iter()
                .filter(|a| a.status == RunStatus::Running)
            {
                w.running.push(Running {
                    kind: RunKind::Subagent,
                    title: clip(&a.title),
                    command: None,
                });
            }
            for r in plan
                .workflows
                .iter()
                .filter(|r| r.status == RunStatus::Running)
            {
                w.running.push(Running {
                    kind: RunKind::Workflow,
                    title: clip(r.name.as_deref().unwrap_or(&r.title)),
                    command: None,
                });
            }
        }
        w
    }

    /// Something was under way: a brutal stop cut it.
    pub fn busy(&self) -> bool {
        self.turn || self.asked.is_some() || !self.running.is_empty()
    }
}

/// The marker of a run (`running.json`): posed as the core loads, taken away by its clean stop.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Marker {
    pub pid: u32,
    pub started_at: i64,
    /// Its last sign of life: written every `ALIVE_EVERY`, and with each change of the work.
    pub alive_at: i64,
    /// When this run began to resume by itself the agents a brutal stop cut: a stop soon after is a crash loop.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resumed_at: Option<i64>,
    /// The work of each agent that has some under way, by agent id.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub work: BTreeMap<String, Work>,
}

impl Marker {
    pub fn new(pid: u32, now: i64) -> Marker {
        Marker {
            pid,
            started_at: now,
            alive_at: now,
            ..Default::default()
        }
    }

    /// The agent's work is now `work`: kept while it is busy, dropped once it is not. Whether that changed anything.
    pub fn set(&mut self, id: &str, work: Work) -> bool {
        if work.busy() {
            if self.work.get(id) == Some(&work) {
                return false;
            }
            self.work.insert(id.to_string(), work);
            true
        } else {
            self.work.remove(id).is_some()
        }
    }
}

/// The marker's path in the data folder `root`.
pub fn marker_path(root: &Path) -> PathBuf {
    root.join(MARKER)
}

/// The notice's path in the data folder `root`.
pub fn notice_path(root: &Path) -> PathBuf {
    root.join(NOTICE)
}

/// What a start finds of the run before: None, it stopped cleanly (no marker); a marker that does not read (zeros
/// after a power cut on a system that lost the write, a file cut short, one another program holds) is a brutal stop all
/// the same, its work unknown (`Marker::default`: the state saved tells it).
pub fn read_marker(root: &Path) -> Option<Marker> {
    let path = marker_path(root);
    if matches!(path.try_exists(), Ok(false)) {
        return None;
    }
    let bytes = crate::paths::read_kept(&path).unwrap_or_default();
    Some(serde_json::from_slice(&bytes).unwrap_or_default())
}

/// The marker written, so that a cut leaves the one before or this one, whole.
pub fn write_marker(root: &Path, marker: &Marker) -> std::io::Result<()> {
    let bytes = serde_json::to_vec(marker).map_err(std::io::Error::other)?;
    crate::paths::write_atomic(&marker_path(root), &bytes)
}

/// The marker taken away: the run stops cleanly.
pub fn clear_marker(root: &Path) {
    match std::fs::remove_file(marker_path(root)) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => log::warn!("brutal stop marker not taken away: {e}"),
    }
}

/// The work found in the state saved (`state.json`) for the agents the journal does not have: a turn running, a
/// question waiting, what ran in its plan. The journal is newer when it has the agent.
pub fn merge_saved(
    journal: &mut BTreeMap<String, Work>,
    agents: &[AgentMeta],
    project_name: impl Fn(&str) -> String,
) {
    for m in agents {
        if journal.contains_key(&m.id) {
            continue;
        }
        // The state does not say what was asked: a question, most often.
        let asked = (m.status == AgentStatus::Waiting).then_some(Asked::Question);
        let w = Work::of(m, asked, &project_name(&m.project_id));
        if w.busy() {
            journal.insert(m.id.clone(), w);
        }
    }
}

/// Whether the stop the marker `before` tells is a crash loop: it came less than `LOOP_WINDOW_MS` after an automatic
/// resume of that run began.
pub fn looped(before: &Marker) -> bool {
    before
        .resumed_at
        .is_some_and(|r| before.alive_at.max(r) - r <= LOOP_WINDOW_MS)
}

// ---------- the verdict ----------

/// What the core knows of an agent the stop cut, for its verdict.
#[derive(Debug, Clone, Default)]
pub struct Facts {
    /// It is still there (not deleted, its project not closed).
    pub exists: bool,
    /// Its project is open (its agents are there): false, the project was closed since.
    pub project_open: bool,
    pub archived: bool,
    /// It never got its first message (a start the stop cut): its ticket starts again (`recover_tickets`).
    pub never_started: bool,
    /// Its ticket is blocked.
    pub ticket_blocked: bool,
    /// Why its harness may not run it in its project now (switched off, its plugin off, not allowed).
    pub harness_off: Option<String>,
    /// It is the Overseer, and the Overseer is off.
    pub overseer_off: bool,
    /// It waits for a new sign-in of its account.
    pub sign_in: bool,
    /// When its account's quota resets, while it is spent (its planned resume, or its account's window).
    pub quota_at: Option<i64>,
    /// It runs in its harness's own interface (« Vue terminal »).
    pub terminal: bool,
}

/// Why an agent the stop cut is not resumed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Why {
    Gone,
    ProjectClosed,
    Archived,
    TicketBlocked,
    HarnessOff { reason: String },
    OverseerOff,
    SignIn,
}

/// What becomes of an agent the stop cut.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// Its process starts again on its session, and it is sent the message.
    Resume,
    /// Its interface starts again in the background on its session (« Vue terminal »).
    Interface,
    /// Its quota is spent: the automatic resume takes it up at its reset, with the message.
    Wait(i64),
    /// Not resumed, for this reason.
    Skip(Why),
    /// Nothing to say: it never started (its ticket starts again).
    Ignore,
}

/// The verdict of an agent the stop cut, from what the core knows of it.
pub fn judge(f: &Facts) -> Verdict {
    if !f.exists {
        return Verdict::Skip(if f.project_open {
            Why::Gone
        } else {
            Why::ProjectClosed
        });
    }
    if f.archived {
        return Verdict::Skip(Why::Archived);
    }
    if f.never_started {
        return Verdict::Ignore;
    }
    if f.ticket_blocked {
        return Verdict::Skip(Why::TicketBlocked);
    }
    if f.overseer_off {
        return Verdict::Skip(Why::OverseerOff);
    }
    if let Some(reason) = &f.harness_off {
        return Verdict::Skip(Why::HarnessOff {
            reason: reason.clone(),
        });
    }
    if f.sign_in {
        return Verdict::Skip(Why::SignIn);
    }
    if let Some(at) = f.quota_at {
        return Verdict::Wait(at);
    }
    if f.terminal {
        return Verdict::Interface;
    }
    Verdict::Resume
}

// ---------- the message ----------

/// When the stop came, as the message and the notice say it: the hour, and the day when it is not today's.
pub fn when(lang: Lang, at: i64, now: i64) -> String {
    use chrono::TimeZone;
    let local = |ms: i64| chrono::Local.timestamp_millis_opt(ms).single();
    let (Some(at), Some(now)) = (local(at), local(now)) else {
        return String::new();
    };
    let hour = at.format("%H:%M").to_string();
    if at.date_naive() == now.date_naive() {
        return tr_in!(lang, "à {hour}", "at {hour}");
    }
    let day = at.format("%d/%m").to_string();
    let en_day = at.format("%b %-d").to_string();
    match lang {
        Lang::Fr => format!("le {day} à {hour}"),
        Lang::En => format!("on {en_day} at {hour}"),
    }
}

/// One thing that ran, as the message names it.
fn running_text(lang: Lang, r: &Running) -> String {
    let title = &r.title;
    let base = match r.kind {
        RunKind::Command => tr_in!(lang, "la commande « {title} »", "the command “{title}”"),
        RunKind::Monitor => tr_in!(lang, "la surveillance « {title} »", "the monitor “{title}”"),
        RunKind::Remote => tr_in!(
            lang,
            "l’agent distant « {title} »",
            "the remote agent “{title}”"
        ),
        RunKind::Teammate => tr_in!(lang, "le coéquipier « {title} »", "the teammate “{title}”"),
        RunKind::Subagent => tr_in!(lang, "le sous-agent « {title} »", "the subagent “{title}”"),
        RunKind::Workflow => tr_in!(lang, "le workflow « {title} »", "the workflow “{title}”"),
    };
    match r
        .command
        .as_deref()
        .filter(|c| !c.is_empty() && *c != title)
    {
        Some(c) => format!("{base} (`{c}`)"),
        None => base,
    }
}

/// What was lost, in a sentence or two (none when only a turn ran): what ran in the background, the request waiting.
pub fn lost(lang: Lang, w: &Work) -> String {
    let mut out = Vec::new();
    if !w.running.is_empty() {
        let list: Vec<String> = w.running.iter().map(|r| running_text(lang, r)).collect();
        let list = list.join(", ");
        out.push(tr_in!(
            lang,
            "Ce qui tournait en fond est arrêté : {list}.",
            "What ran in the background is stopped: {list}."
        ));
    }
    match w.asked {
        Some(Asked::Question) => out.push(tr_in!(
            lang,
            "Ta question en attente est perdue : repose-la.",
            "Your pending question is lost: ask it again."
        )),
        Some(Asked::Permission) => out.push(tr_in!(
            lang,
            "Ta demande de permission en attente est perdue : refais l’action pour la redemander.",
            "Your pending permission request is lost: do the action again to ask for it."
        )),
        None => {}
    }
    out.join(" ")
}

/// The message of an agent resumed after a brutal stop at `at` (`when`), in `lang`: the hour, what was lost, to read
/// where its work is before it goes on; for a ticket's agent (`key`), the report to end with, as `restart_message`.
pub fn message(lang: Lang, at: &str, key: Option<&str>, w: &Work) -> String {
    let mut s = match key {
        Some(key) => tr_in!(
            lang,
            "Escouade s’est arrêtée brutalement {at} pendant ton travail sur {key}.",
            "Escouade stopped abruptly {at} while you were working on {key}."
        ),
        None => tr_in!(
            lang,
            "Escouade s’est arrêtée brutalement {at} pendant ton travail.",
            "Escouade stopped abruptly {at} while you were working."
        ),
    };
    let lost = lost(lang, w);
    if !lost.is_empty() {
        s.push(' ');
        s.push_str(&lost);
    }
    s.push(' ');
    s.push_str(&match key {
        Some(_) => tr_in!(
            lang,
            "Relis où en est ton travail (git status, ce que tu attendais), reprends là où tu en étais, puis termine par le bilan.",
            "Check where your work stands (git status, what you were waiting for), pick up where you left off, then end with the report."
        ),
        None => tr_in!(
            lang,
            "Relis où en est ton travail (git status, ce que tu attendais), puis reprends là où tu en étais.",
            "Check where your work stands (git status, what you were waiting for), then pick up where you left off."
        ),
    });
    s
}

// ---------- the notice ----------

/// Where an agent of the notice is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum State {
    /// In the queue of the resumes, its turn to come.
    Queued,
    /// Resumed: its process (or its interface) started again, its message given.
    Resumed,
    /// Its resume failed (`note` says why); « Reprendre » tries again.
    Failed,
    /// Not resumed by itself (a crash loop, or the setting off): « Reprendre » is the user's.
    Manual,
    /// Waits for its quota's reset: the automatic resume takes it up then.
    Waiting,
    /// Not resumed (`why`).
    Skipped,
}

/// An agent of the notice.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NoticeAgent {
    pub id: String,
    pub name: String,
    pub project_id: String,
    #[serde(default)]
    pub project_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ticket: Option<String>,
    #[serde(default)]
    pub overseer: bool,
    #[serde(default)]
    pub terminal: bool,
    pub state: State,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<Why>,
    /// When it is waited for (`Waiting`): its quota's reset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<i64>,
    /// What went wrong, or what could not be said to it (« Vue terminal »).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// What was lost, as it was told (or not, in its terminal), in the interface's language.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub lost: String,
    /// What it had under way: its message is written from it, a « Reprendre » after a restart included.
    #[serde(default)]
    pub work: Work,
}

/// What the journal knows of the cause.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Cause {
    /// The system lacked memory: an allocation refused (`crashlog::Retrying`).
    Memory,
    /// A panic, with its message.
    Panic { message: String },
}

/// The notice of a brutal stop, until the user closes it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Notice {
    /// The stop's hour: the run's last sign of life.
    pub at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cause: Option<Cause>,
    /// A second brutal stop soon after an automatic resume: nothing was resumed by itself.
    #[serde(default)]
    pub looped: bool,
    /// « Reprendre les agents coupés par un arrêt brutal » was on.
    #[serde(default)]
    pub auto: bool,
    pub agents: Vec<NoticeAgent>,
}

pub fn read_notice(root: &Path) -> Option<Notice> {
    let bytes = std::fs::read(notice_path(root)).ok()?;
    serde_json::from_slice(&bytes).ok()
}

pub fn write_notice(root: &Path, notice: &Notice) -> std::io::Result<()> {
    let bytes = serde_json::to_vec_pretty(notice).map_err(std::io::Error::other)?;
    crate::paths::write_atomic(&notice_path(root), &bytes)
}

pub fn clear_notice(root: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(notice_path(root)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

// ---------- the cause ----------

/// The cause of the stop in the journal `text` (the run's lines and those after): the last panic or refused
/// allocation written after the last marker posed (`STARTED_LINE`), the run that stopped. None when it says nothing.
pub fn cause_in(text: &str) -> Option<Cause> {
    let from = text.rfind(STARTED_LINE)?;
    let mut found = None;
    for line in text[from..].lines() {
        if line.contains("ERROR allocation impossible") {
            found = Some(Cause::Memory);
        } else if let Some(at) = line.find("ERROR panique du fil") {
            let message = line[at..]
                .split_once(" : ")
                .map(|(_, m)| m.trim().to_string())
                .unwrap_or_default();
            found = Some(Cause::Panic {
                message: clip(&message),
            });
        }
    }
    found
}

/// The most bytes read at the end of each journal.
const TAIL: u64 = 512 * 1024;

fn tail(path: &Path) -> String {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut f) = std::fs::File::open(path) else {
        return String::new();
    };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    let _ = f.seek(SeekFrom::Start(len.saturating_sub(TAIL)));
    let mut bytes = Vec::new();
    let _ = f.take(TAIL).read_to_end(&mut bytes);
    String::from_utf8_lossy(&bytes).into_owned()
}

/// The cause in the journals of the data folder `root`: the app's (`app.old.log` then `app.log`), the server's
/// (`server.1.log` then `server.log`).
pub fn cause_of(root: &Path) -> Option<Cause> {
    [["app.old.log", "app.log"], ["server.1.log", "server.log"]]
        .iter()
        .find_map(|files| {
            let text: String = files.iter().map(|f| tail(&root.join(f))).collect();
            cause_in(&text)
        })
}
