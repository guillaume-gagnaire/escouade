//! What waits in a core, at a glance (ESC-539, `docs/SERVER-UX.md` § 5 and 6; ESC-732, direction A): what the machine
//! of the title bar counts, its switcher and « Partout » show of a space the window is not on — the agents that wait for
//! an answer, those at work, the requests of the box « À toi » — without its conversations nor its whole state.
//!
//! The window asks it of each other space (`space_glance`, served: through the space's own connection), every few
//! seconds while it is connected. It is small on purpose: what three spaces cost a window is measured.
//!
//! **The policies**: a core whose own policy denies the aggregate view (`servers.aggregateView` to `false`, a work
//! server's) gives its numbers alone, never a text; one asked `counts` (this computer's policy denies the view for this
//! space) the same. `servers.contentlessNotifications` is said, for the window's notifications of this space.

use crate::core::Core;
use crate::locks::{AGGREGATE_VIEW, CONTENTLESS};
use crate::model::{now_ms, AgentStatus, AgentView, Column, PendingView, Ticket};
use crate::remoteapi::proto::Machine;
use serde::Serialize;
use serde_json::Value;

/// The most agents a glance names (the waiting ones first): the others are counted.
pub const MAX_AGENTS: usize = 40;
/// The most requests of the box it names.
pub const MAX_ASKS: usize = 20;
/// The most characters of a request's argument it carries: « Partout » shows two lines of it.
pub const MAX_ARG: usize = 400;
/// How long an agent that stopped stays in the phone's tab « Agents », « Au repos » (ESC-7): an hour since its last
/// activity (its creation, its last turn).
pub const RESTING_MS: i64 = 60 * 60 * 1000;
/// The most agents « Au repos » a glance names (the latest first).
pub const MAX_RESTING: usize = 20;

/// What waits in a core.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Glance {
    /// The machine it runs on (« escouade@vps.example.net »).
    pub machine: Option<Machine>,
    pub version: String,
    /// The agents that wait for an answer, and the requests of the box that wait for the user.
    pub waiting: usize,
    /// The agents at work.
    pub running: usize,
    /// Numbers alone: the texts and the gestures are not for another space's view.
    pub counts_only: bool,
    /// Its notifications say that something waits, never what (`servers.contentlessNotifications`).
    pub contentless: bool,
    /// Its policy denies Escouade in the car (`servers.carMode` to `false`, or the notifications without content: C5,
    /// `Core::car_refusal`): the phone greys its switch « Mode voiture » and says why (ESC-80).
    pub car_denied: bool,
    /// The colours of its first projects, for its pile in the rail.
    pub colors: Vec<String>,
    /// The projects of the agents and requests named.
    pub projects: Vec<GlanceProject>,
    pub agents: Vec<GlanceAgent>,
    /// The agents that stopped within `RESTING_MS` (ESC-7): the phone keeps them in its tab « Agents », « Au repos »,
    /// so that one just created never vanishes. Neither waiting nor running: not counted.
    pub resting: Vec<GlanceAgent>,
    pub asks: Vec<GlanceAsk>,
    /// The notice of a brutal stop of this space, until closed (ESC-81): numbers alone, its detail in the window.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub crash: Option<GlanceCrash>,
}

/// A brutal stop of the space, as the phone tells it (ESC-81): when, how many agents went on, how many wait for
/// « Reprendre ».
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GlanceCrash {
    pub at: i64,
    pub resumed: usize,
    /// Those to resume by hand (a crash loop, the setting off, a resume that failed): « Reprendre » resumes them.
    pub to_resume: usize,
}

impl GlanceCrash {
    pub fn of(n: &crate::crash::Notice) -> Self {
        use crate::crash::State;
        let count = |f: &dyn Fn(State) -> bool| n.agents.iter().filter(|a| f(a.state)).count();
        GlanceCrash {
            at: n.at,
            resumed: count(&|s| matches!(s, State::Resumed | State::Queued | State::Waiting)),
            to_resume: count(&|s| matches!(s, State::Manual | State::Failed)),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GlanceProject {
    pub id: String,
    pub name: String,
    pub color: String,
}

/// An agent that waits or works (or rests, in `Glance::resting`).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GlanceAgent {
    pub id: String,
    pub project_id: String,
    pub name: String,
    /// `Waiting` too for an agent that waits for its account's sign-in (`sign_in`), whatever its own status.
    pub status: AgentStatus,
    /// The name of the account it waits to be signed in again (ESC-162, `AgentMeta::sign_in`): « Compte main à
    /// reconnecter », a gesture of the computer (Réglages de l'espace › Comptes et harness).
    pub sign_in: Option<String>,
    /// What it does now (« Lance npx vitest run src/sepa »).
    pub activity: Option<String>,
    pub last_activity: i64,
    /// The first request it waits on, its argument cut to `MAX_ARG`.
    pub request: Option<PendingView>,
}

/// A request of the box « À toi » that waits for the user.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GlanceAsk {
    pub id: String,
    pub project_id: String,
    pub title: String,
    pub created_at: i64,
}

/// `text` cut to `max` characters, « … » at its end when it was longer; whether it was.
fn cut(text: &str, max: usize) -> (String, bool) {
    match text.char_indices().nth(max) {
        Some((at, _)) => (format!("{}…", &text[..at]), true),
        None => (text.to_string(), false),
    }
}

impl Core {
    /// What waits here; `counts`: the numbers alone (the window's policy denies the aggregate view for this space).
    pub fn glance(&self, counts: bool) -> Glance {
        let locks = self.locks.read();
        let denied = locks.value(AGGREGATE_VIEW) == Some(&Value::Bool(false));
        let contentless = locks.value(CONTENTLESS) == Some(&Value::Bool(true));
        drop(locks);
        let car_denied = self.car_refusal(false).is_some();
        let counts_only = counts || denied;
        let now = now_ms();
        let mut agents = Vec::new();
        let mut resting = Vec::new();
        for a in self.agent_views().into_iter().filter(|a| !a.meta.archived) {
            if a.meta.status.is_active() || waits_for_sign_in(&a) {
                agents.push(a);
            } else if a.meta.last_activity >= now - RESTING_MS {
                resting.push(a);
            }
        }
        let waits = |a: &AgentView| a.meta.status == AgentStatus::Waiting || waits_for_sign_in(a);
        let waiting_agents = agents.iter().filter(|a| waits(a)).count();
        let running = agents.len() - waiting_agents;
        resting.sort_by_key(|a| -a.meta.last_activity);
        // The waiting first, the longest waiting first; then the latest at work.
        agents.sort_by_key(|a| {
            let waiting = waits(a);
            (
                !waiting,
                if waiting {
                    a.meta.last_activity
                } else {
                    -a.meta.last_activity
                },
            )
        });
        let asks: Vec<_> = if self.inbox_enabled() {
            let mut open: Vec<_> = self
                .asks_all()
                .into_iter()
                .filter(|a| a.state.waiting())
                .collect();
            open.sort_by_key(|a| a.created_at);
            open
        } else {
            Vec::new()
        };
        let mut g = Glance {
            machine: self.host.machine(),
            version: self.host.version(),
            waiting: waiting_agents + asks.len(),
            running,
            counts_only,
            contentless,
            car_denied,
            colors: self
                .projects
                .read()
                .iter()
                .take(3)
                .map(|p| p.color.clone())
                .collect(),
            crash: self.crash_notice().as_ref().map(GlanceCrash::of),
            ..Glance::default()
        };
        if counts_only {
            return g;
        }
        let lang = crate::i18n::ui();
        let account_name = |id: &str| {
            crate::accounts::find(&self.settings.read(), id)
                .map_or_else(|| id.to_string(), |a| crate::accounts::name_in(lang, a))
        };
        let glance_agent = |a: AgentView| {
            let sign_in = waits_for_sign_in(&a)
                .then(|| a.meta.sign_in.as_ref().map(|w| account_name(&w.account)))
                .flatten();
            GlanceAgent {
                request: a.requests.first().cloned().map(|mut r| {
                    let (arg, was_cut) = cut(&r.arg, MAX_ARG);
                    r.arg = arg;
                    r.cut |= was_cut;
                    r
                }),
                status: if sign_in.is_some() {
                    AgentStatus::Waiting
                } else {
                    a.meta.status
                },
                sign_in,
                id: a.meta.id,
                project_id: a.meta.project_id,
                name: a.meta.name,
                activity: a.activity,
                last_activity: a.meta.last_activity,
            }
        };
        g.agents = agents
            .into_iter()
            .take(MAX_AGENTS)
            .map(glance_agent)
            .collect();
        g.resting = resting
            .into_iter()
            .take(MAX_RESTING)
            .map(glance_agent)
            .collect();
        g.asks = asks
            .into_iter()
            .take(MAX_ASKS)
            .map(|a| GlanceAsk {
                id: a.id,
                project_id: a.project_id,
                title: cut(&a.title, 200).0,
                created_at: a.created_at,
            })
            .collect();
        let named: std::collections::HashSet<&str> = g
            .agents
            .iter()
            .chain(&g.resting)
            .map(|a| a.project_id.as_str())
            .chain(g.asks.iter().map(|a| a.project_id.as_str()))
            .collect();
        g.projects = self
            .projects
            .read()
            .iter()
            .filter(|p| named.contains(p.id.as_str()))
            .map(|p| GlanceProject {
                id: p.id.clone(),
                name: p.name.clone(),
                color: p.color.clone(),
            })
            .collect();
        g
    }
}

/// The agent waits for its account to sign in again (ESC-162): stopped, not at work again since.
fn waits_for_sign_in(a: &AgentView) -> bool {
    a.meta.sign_in.is_some() && a.meta.status != AgentStatus::Running
}

// ---------- The board of a project, for the phone (MO-7, `docs/MOBILE.md` § 3.7) ----------

/// The most tickets of « Terminé » a board glance names (the latest done); the others are counted.
pub const MAX_DONE: usize = 30;

/// A project's board as the phone's tab « Kanban » reads it (`board_glance`): the projects of the core, the one shown,
/// how many tickets each column holds and its tickets. Neither their text nor their conversations.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BoardGlance {
    /// Every project of the core, in its order.
    pub projects: Vec<GlanceProject>,
    /// The project shown: the one asked, else the first; none when the core has no project.
    pub project_id: Option<String>,
    pub counts: BoardCounts,
    /// The tickets of the project shown, each column in the board's order (« Terminé »: the `MAX_DONE` latest).
    pub tickets: Vec<BoardTicket>,
}

/// How many tickets each column holds.
#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BoardCounts {
    pub todo: usize,
    pub doing: usize,
    pub review: usize,
    pub pr: usize,
    pub done: usize,
}

/// A ticket, as a line of the phone's Kanban says it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BoardTicket {
    pub id: String,
    pub key: String,
    pub title: String,
    pub column: Column,
    /// The name of its agent, once started.
    pub agent: Option<String>,
    /// n of « boucle n/max » (0 before the start).
    pub iteration: u32,
    pub max_loops: u32,
    /// Its criteria, met or not: the squares of its line.
    pub criteria: Vec<bool>,
    /// Sent to « À tester » without all its criteria.
    pub partial: bool,
    /// Why it no longer moves on by itself.
    pub blocked: Option<String>,
    /// The block is a merge conflict: « L'agent résout ».
    pub conflict: bool,
    /// The validation step running (« Merge… »).
    pub step: Option<String>,
}

impl Core {
    /// The board of `project` (the first project when it is none or unknown), for the phone.
    pub fn board_glance(&self, project: Option<&str>) -> BoardGlance {
        // Projects before tickets (the lock order of `Core`), each guard dropped at its statement's end.
        let projects: Vec<GlanceProject> = self
            .projects
            .read()
            .iter()
            .map(|p| GlanceProject {
                id: p.id.clone(),
                name: p.name.clone(),
                color: p.color.clone(),
            })
            .collect();
        let shown = project
            .and_then(|id| projects.iter().find(|p| p.id == id))
            .or(projects.first())
            .map(|p| p.id.clone());
        let Some(id) = shown.clone() else {
            return BoardGlance {
                projects,
                ..BoardGlance::default()
            };
        };
        let mut tickets: Vec<Ticket> = self
            .tickets
            .read()
            .iter()
            .filter(|t| t.project_id == id && !t.shared.as_ref().is_some_and(|s| s.hidden))
            .cloned()
            .collect();
        let mut counts = BoardCounts::default();
        for t in &tickets {
            *match t.column {
                Column::Todo => &mut counts.todo,
                Column::Doing => &mut counts.doing,
                Column::Review => &mut counts.review,
                Column::Pr => &mut counts.pr,
                Column::Done => &mut counts.done,
            } += 1;
        }
        // The board's order (`src/lib/board.ts`, `columnTickets`): « À faire » by priority, « Terminé » the latest
        // first, « À tester » and « En revue » by their arrival there, « En cours » by its start.
        tickets.sort_by_key(|t| {
            let when = match t.column {
                Column::Todo => t.rank,
                Column::Doing => t.started_at.unwrap_or(0),
                Column::Review | Column::Pr => t.review_at.unwrap_or(0),
                Column::Done => -t.done_at.unwrap_or(0),
            };
            (t.column, when, t.created_at)
        });
        let names: std::collections::HashMap<String, String> = self
            .agent_views()
            .into_iter()
            .map(|a| (a.meta.id, a.meta.name))
            .collect();
        let mut done = 0;
        let tickets = tickets
            .into_iter()
            .filter(|t| {
                if t.column != Column::Done {
                    return true;
                }
                done += 1;
                done <= MAX_DONE
            })
            .map(|t| BoardTicket {
                agent: t.agent_id.as_ref().and_then(|a| names.get(a).cloned()),
                criteria: t.criteria.iter().map(|c| c.ok).collect(),
                title: cut(&t.title, 200).0,
                id: t.id,
                key: t.key,
                column: t.column,
                iteration: t.iteration,
                max_loops: t.max_loops,
                partial: t.partial,
                blocked: t.blocked,
                conflict: t.conflict,
                step: t.step,
            })
            .collect();
        BoardGlance {
            projects,
            project_id: shown,
            counts,
            tickets,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::cut;

    #[test]
    fn a_long_text_is_cut_on_a_character() {
        assert_eq!(cut("abc", 5), ("abc".to_string(), false));
        assert_eq!(cut("éàüöî", 3), ("éàü…".to_string(), true));
    }
}
