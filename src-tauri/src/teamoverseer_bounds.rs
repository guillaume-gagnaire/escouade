//! The bounds of the team's Overseer (OE-5, `docs/TEAM-OVERSEER.md` §8 and §9, page de spec « L'Overseer d'équipe »):
//! what needs no core. `teamoverseer_core` applies them at each pass.
//!
//! - **The keys `overseer.*`** of the team's `.escouade.yml` (and of the managed device), of the sort « restreindre »:
//!   they are the single list of the policies' (`escouade_policy::list`), so the engine of the layers and the lock
//!   (`locks.rs`) reads and crosses them as every other key, without a second path. [`Bounds::of`] reads them from the
//!   locks of the team.
//! - **What stops it** ([`stop_of`]): a circuit breaker that stops every agent of the team, the scope « Overseer
//!   d'équipe », the team that forbids it, its harness or its model taken out or not allowed, `escouade-server team
//!   overseer stop` on the machine, no contact with the team's server for an hour.
//! - **What holds its launches** ([`Bounds::engine_refusal`], the budgets): a ticket on a harness or a model it may not
//!   take is not launched; a budget crossed with `costs.stopAutopilot`, or its own `overseer.budget`, launches nothing.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::i18n::Lang;
use crate::locks::{LockedBy, Locks};
use crate::model::Project;
use crate::overseer::normalize;

pub use escouade_policy::list::{
    OVERSEER_BUDGET, OVERSEER_ENABLED, OVERSEER_ENGINES, OVERSEER_MAX_AGENTS, OVERSEER_MAY_APPROVE,
    OVERSEER_MODELS, OVERSEER_PROJECTS,
};

/// Its agents at the same time when no key says it (§8).
pub const MAX_AGENTS: usize = 3;
/// Without contact with the team's server for this long, the machine launches nothing (§9, N = 1 h).
pub const OFFLINE_HOURS: u64 = 1;
/// The board its own session is counted under in the team's costs (TS-16): « Overseer d'équipe », never a project.
pub const COST_BOARD: &str = "overseer";

/// What the team (rank 5) and the managed device (rank 6) bound it to.
#[derive(Debug, Clone, PartialEq)]
pub struct Bounds {
    /// Who forbids it (`overseer.enabled: false`).
    pub forbidden: Option<LockedBy>,
    /// The projects where it acts, by name or id (crossed); None: every project of its scope.
    pub projects: Option<Vec<String>>,
    pub max_agents: usize,
    /// Dollars a month, its agents and itself.
    pub budget: Option<f64>,
    pub models: Option<Vec<String>>,
    pub engines: Option<Vec<String>>,
    /// `overseer.mayApprove: false`: nothing goes out, even under an instruction.
    pub may_approve: bool,
}

impl Default for Bounds {
    fn default() -> Self {
        Bounds {
            forbidden: None,
            projects: None,
            max_agents: MAX_AGENTS,
            budget: None,
            models: None,
            engines: None,
            may_approve: true,
        }
    }
}

fn allowed(locks: &Locks, key: &str) -> Option<Vec<String>> {
    locks.get(key)?.allowed()
}

fn by_of(locks: &Locks, key: &str) -> Option<LockedBy> {
    locks.get(key)?.by.clone()
}

/// A model it asks, the same as one allowed: itself, behind a provider (`anthropic/claude-haiku-5-5`), or named by its
/// family (`haiku` allows `claude-haiku-5-5`).
fn same_model(asked: &str, allowed: &str) -> bool {
    let asked = asked.trim().to_lowercase();
    let allowed = allowed.trim().to_lowercase();
    if asked.is_empty() || allowed.is_empty() {
        return false;
    }
    let bare = asked.rsplit('/').next().unwrap_or(&asked);
    asked == allowed || bare == allowed || bare.split('-').any(|w| w == allowed)
}

impl Bounds {
    /// Its bounds from the locks of its team (`Core::team_locks`, the managed device's crossed in).
    pub fn of(locks: &Locks) -> Bounds {
        let flag_off = |key: &str| locks.value(key) == Some(&Value::Bool(false));
        Bounds {
            forbidden: flag_off(OVERSEER_ENABLED)
                .then(|| by_of(locks, OVERSEER_ENABLED))
                .flatten(),
            projects: allowed(locks, OVERSEER_PROJECTS),
            max_agents: locks
                .value(OVERSEER_MAX_AGENTS)
                .and_then(Value::as_u64)
                .map_or(MAX_AGENTS, |n| {
                    usize::try_from(n).unwrap_or(MAX_AGENTS).max(1)
                }),
            budget: locks
                .value(OVERSEER_BUDGET)
                .and_then(Value::as_f64)
                .filter(|b| b.is_finite() && *b > 0.0),
            models: allowed(locks, OVERSEER_MODELS),
            engines: allowed(locks, OVERSEER_ENGINES),
            may_approve: !flag_off(OVERSEER_MAY_APPROVE),
        }
    }

    /// Whether it acts in `p`: `overseer.projects` names it by its name (any case), its id or its journal.
    pub fn allows_project(&self, p: &Project) -> bool {
        let Some(list) = &self.projects else {
            return true;
        };
        list.iter().any(|x| {
            normalize(x) == normalize(&p.name)
                || x == &p.id
                || p.team_project
                    .as_deref()
                    .is_some_and(|j| j.eq_ignore_ascii_case(x))
        })
    }

    /// Why it may not run on `engine` and `model` (itself, or the agent of a ticket it launches): what the team's locks
    /// refuse (a harness or a model taken out by a circuit breaker, `harnesses.allowed`, `harnesses.allowedModels`),
    /// then what `overseer.engines` and `overseer.model` do not allow. An empty model (the harness's) passes the models.
    pub fn engine_refusal(
        &self,
        locks: &Locks,
        engine: &str,
        model: &str,
        lang: Lang,
    ) -> Option<String> {
        if let Err(e) = locks.check_engine(engine) {
            return Some(e.to_string());
        }
        if let Err(e) = locks.check_model(engine, model) {
            return Some(e.to_string());
        }
        if let Some(list) = &self.engines {
            if !list.iter().any(|e| e.eq_ignore_ascii_case(engine)) {
                return Some(tr_in!(
                    lang,
                    "Le harness « {engine} » n’est pas permis à l’Overseer d’équipe ({key} : {list}).",
                    "The harness “{engine}” is not allowed to the team’s Overseer ({key}: {list}).",
                    engine = engine,
                    key = OVERSEER_ENGINES,
                    list = list.join(", ")
                ));
            }
        }
        if let Some(list) = &self.models {
            if !model.is_empty() && !list.iter().any(|m| same_model(model, m)) {
                return Some(tr_in!(
                    lang,
                    "Le modèle « {model} » n’est pas permis à l’Overseer d’équipe ({key} : {list}).",
                    "The model “{model}” is not allowed to the team’s Overseer ({key}: {list}).",
                    model = model,
                    key = OVERSEER_MODELS,
                    list = list.join(", ")
                ));
            }
        }
        None
    }

    /// Why nothing goes out (`overseer.mayApprove: false`), even under an administrator's instruction.
    pub fn approve_refusal(&self, lang: Lang) -> Option<String> {
        (!self.may_approve).then(|| {
            tr_in!(
                lang,
                "Escouade refuse : l’équipe ne permet pas à l’Overseer d’équipe de valider ({key} : false), même sous consigne. Propose-le au membre qui a confié le ticket.",
                "Escouade refuses: the team does not let the team’s Overseer approve ({key}: false), even under an instruction. Propose it to the member who entrusted the ticket.",
                key = OVERSEER_MAY_APPROVE
            )
        })
    }
}

/// Why it is stopped: what the status says (`state`) and its words.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stop {
    /// `breaker` (every agent of the team), `overseerBreaker` (the scope « Overseer d'équipe »), `forbidden`,
    /// `engine`, `local` (`team overseer stop`), `offline`.
    pub kind: String,
    pub text: String,
}

impl Stop {
    fn new(kind: &str, text: String) -> Stop {
        Stop {
            kind: kind.into(),
            text,
        }
    }

    /// Whether it comes from the team (a breaker, the file): its return is said when it is lifted.
    pub fn told(&self) -> bool {
        self.kind != "offline"
    }
}

/// What it knows when it looks whether it is stopped.
pub struct Looked<'a> {
    pub locks: &'a Locks,
    pub bounds: &'a Bounds,
    pub engine: &'a str,
    pub model: &'a str,
    /// `escouade-server team overseer stop` on the machine.
    pub stopped_here: bool,
    /// When the team's server last answered (seconds), and now.
    pub last_contact: Option<u64>,
    pub now: u64,
}

/// Why it is stopped, the strongest first; None when it runs. The core opens it no turn while it is: it is not its
/// instructions that stop it, it is the machine (§9).
pub fn stop_of(l: &Looked, lang: Lang) -> Option<Stop> {
    if let Some(by) = &l.locks.halt {
        return Some(Stop::new(
            "breaker",
            tr_in!(
                lang,
                "arrêté avec tous les agents de l’équipe, {by}",
                "stopped with every agent of the team, {by}",
                by = by.by()
            ),
        ));
    }
    if let Some(by) = &l.locks.overseer_halt {
        return Some(Stop::new(
            "overseerBreaker",
            tr_in!(
                lang,
                "arrêté seul, {by} ; ses agents finissent leur tour puis s’arrêtent",
                "stopped alone, {by}; its agents finish their turn, then stop",
                by = by.by()
            ),
        ));
    }
    if l.stopped_here {
        return Some(Stop::new(
            "local",
            tr_in!(
                lang,
                "arrêté sur cette machine (escouade-server team overseer stop) ; « team overseer on » le relance",
                "stopped on this machine (escouade-server team overseer stop); “team overseer on” starts it again"
            ),
        ));
    }
    if let Some(by) = &l.bounds.forbidden {
        return Some(Stop::new(
            "forbidden",
            tr_in!(
                lang,
                "interdit {by} ({key} : false)",
                "forbidden {by} ({key}: false)",
                by = by.by(),
                key = OVERSEER_ENABLED
            ),
        ));
    }
    if let Some(why) = l.bounds.engine_refusal(l.locks, l.engine, l.model, lang) {
        return Some(Stop::new("engine", why));
    }
    let fresh = l
        .last_contact
        .is_some_and(|at| l.now.saturating_sub(at) <= OFFLINE_HOURS * 3600);
    if !fresh {
        return Some(Stop::new(
            "offline",
            tr_in!(
                lang,
                "pas de contact avec le serveur d’équipe depuis plus d’une heure : la machine ne lance plus rien",
                "no contact with the team server for more than an hour: the machine launches nothing more"
            ),
        ));
    }
    None
}

/// « Je ne lance plus rien dans api : le projet api a dépensé 104 % de son budget du mois (imposé par l’équipe Acme) »:
/// what it says of a budget that holds its launches. `project` None: everywhere.
pub fn budget_said(lang: Lang, project: Option<&str>, why: &str) -> String {
    match project {
        Some(p) => tr_in!(
            lang,
            "Je ne lance plus rien dans {p} : {why}",
            "I launch nothing more in {p}: {why}",
            p = p,
            why = why
        ),
        None => tr_in!(
            lang,
            "Je ne lance plus rien dans l’équipe : {why}",
            "I launch nothing more in the team: {why}",
            why = why
        ),
    }
}

/// « l’Overseer d’équipe a dépensé 104 % de son budget du mois (200 $, overseer.budget) ».
pub fn own_budget_text(lang: Lang, spent: f64, budget: f64) -> String {
    let pct = (spent / budget * 100.0).round() as i64;
    tr_in!(
        lang,
        "l’Overseer d’équipe a dépensé {pct} % de son budget du mois ({budget} $, {key}, imposé par l’équipe)",
        "the team’s Overseer spent {pct}% of its budget for the month (${budget}, {key}, imposed by the team)",
        pct = pct,
        budget = format!("{budget:.0}"),
        key = OVERSEER_BUDGET
    )
}

/// What it tells itself when it comes back (§9, « le retour »): why it was stopped, what was under way then, and that
/// it relaunches none of it alone.
pub fn back_text(lang: Lang, why: &str, interrupted: &BTreeSet<String>) -> String {
    let mut out = tr_in!(
        lang,
        "Tu repars : tu étais arrêté ({why}). Relis le fil depuis l’arrêt.",
        "You start again: you were stopped ({why}). Read the thread again since the stop.",
        why = crate::overseer::data(why)
    );
    if !interrupted.is_empty() {
        out.push(' ');
        out.push_str(&tr_in!(
            lang,
            "L’arrêt a interrompu : {keys}. Ne les relance pas seul : dis ce qui était en cours et propose de le reprendre.",
            "The stop interrupted: {keys}. Do not start them again on your own: say what was under way and propose to take it up again.",
            keys = interrupted.iter().cloned().collect::<Vec<_>>().join(", ")
        ));
    }
    out
}

#[cfg(test)]
#[path = "teamoverseer_bounds_tests.rs"]
mod tests;
