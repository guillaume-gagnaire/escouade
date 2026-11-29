//! The bounds of the team's Overseer in the core (OE-5, `teamoverseer_bounds` for what needs no core), a child of
//! `teamoverseer_core`:
//!
//! - **stopped** ([`Core::team_overseer_halt`]): by a circuit breaker (every agent, or the scope « Overseer d'équipe »),
//!   the team that forbids it, its harness or its model, `team overseer stop`, an hour without contact. Its agent opens
//!   no turn; by the scope « Overseer d'équipe » or a stop on the machine its agents finish their turn and then stop,
//!   and the machine starts none of them again ([`Core::team_overseer_refusal`], read by `team_gate` before every
//!   start). What the stop interrupted is kept, and told to it when it starts again, never relaunched alone;
//! - **its launches held** ([`Core::team_overseer_holds`]): a budget of TS-16 crossed with `costs.stopAutopilot` (a
//!   project's in that project, the team's everywhere), or its own `overseer.budget`: it launches nothing more there,
//!   its agents finish their turn and stop, it says it (« Je ne lance plus rien dans api : … ») and asks the
//!   administrators in their box « À toi », once a month;
//! - **its costs**: counted by TS-16 (`teamcosts`) under the machine's member, its own session under « Overseer
//!   d'équipe » ([`teamoverseer_bounds::COST_BOARD`]).

use super::*;

use crate::locks::Locks;
use crate::teamoverseer_bounds::{self as tb, Bounds, Looked, Stop};

/// What a stop interrupted, kept until it starts again.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Stopped {
    pub kind: String,
    pub why: String,
    /// The keys of the tickets its agents were running.
    pub interrupted: BTreeSet<String>,
}

/// What the machine starts no more, for a team: every agent of its projects of the team, or some projects.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Gate {
    pub all: Option<String>,
    /// By local project id.
    pub projects: BTreeMap<String, String>,
}

/// The stops after which its agents finish their turn and then stop (the others: every agent stopped already, or the
/// harness of the Overseer alone, or the machine offline, which `team_gate` holds by the hour).
fn holds_its_agents(kind: &str) -> bool {
    matches!(kind, "overseerBreaker" | "local" | "forbidden")
}

/// The stops after which its agent is stopped at once, opening no turn.
fn halts_it(kind: &str) -> bool {
    matches!(kind, "breaker" | "overseerBreaker" | "local")
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

impl TeamHub {
    /// Whether this device is a machine of `team` (the role of service), as its last pass read it.
    pub(crate) fn is_service(&self, team: &str) -> bool {
        self.services.lock().contains(team)
    }

    pub(super) fn set_services(&self, teams: BTreeSet<String>) {
        *self.services.lock() = teams;
    }

    pub(super) fn set_gate(&self, team: &str, gate: Option<Gate>) {
        let mut g = self.gates.lock();
        match gate {
            Some(x) if x != Gate::default() => {
                g.insert(team.to_owned(), x);
            }
            _ => {
                g.remove(team);
            }
        }
    }
}

impl Core {
    /// The locks of `team` (ranks 5 and 6, its circuit breakers), the app's when it has none.
    pub(crate) fn team_overseer_locks(&self, team: &str) -> Locks {
        self.team_locks
            .read()
            .get(team)
            .cloned()
            .unwrap_or_else(|| self.locks.read().clone())
    }

    /// Its bounds in `team` (`overseer.*`).
    pub(crate) fn team_overseer_bounds(&self, team: &str) -> Bounds {
        Bounds::of(&self.team_overseer_locks(team))
    }

    /// The agent of the team's Overseer of `team` on this machine.
    pub(crate) fn team_overseer_agent_of(&self, team: &str) -> Option<String> {
        self.team_overseer
            .state
            .lock()
            .teams
            .get(team)
            .and_then(|s| s.agent_id.clone())
    }

    /// Why no agent of `project_id` (of `team`) starts on this machine (`team_gate`): its Overseer stopped by the scope
    /// « Overseer d'équipe » or on the machine, a budget that holds its launches, or no contact with the team's server
    /// for an hour. None elsewhere than on a machine of the team.
    pub(crate) fn team_overseer_refusal(&self, team: &str, project_id: &str) -> Option<String> {
        if !self.team_machine.load(Ordering::Relaxed) || !self.team_overseer.is_service(team) {
            return None;
        }
        let lang = i18n::ui();
        if let Some(g) = self.team_overseer.gates.lock().get(team) {
            if let Some(why) = g.all.as_ref().or_else(|| g.projects.get(project_id)) {
                return Some(tr_in!(
                    lang,
                    "La machine de l’équipe ne lance plus d’agent ici : {why}.",
                    "The team’s machine starts no more agents here: {why}.",
                    why = why
                ));
            }
        }
        let last = self.teams_link().and_then(|t| t.last_contact(team));
        let fresh =
            last.is_some_and(|at| now_secs().saturating_sub(at) <= tb::OFFLINE_HOURS * 3600);
        (!fresh).then(|| {
            tr_in!(
                lang,
                "La machine de l’équipe ne lance plus d’agent : pas de contact avec le serveur d’équipe depuis plus d’une heure.",
                "The team’s machine starts no more agents: no contact with the team server for more than an hour."
            )
        })
    }

    /// Why it is stopped in `team` now (`teamoverseer_bounds::stop_of`), with its locks and bounds.
    pub(super) fn team_overseer_stop_of(
        &self,
        team: &str,
        config: &Config,
    ) -> (Bounds, Option<Stop>) {
        let locks = self.team_overseer_locks(team);
        let bounds = Bounds::of(&locks);
        let engine = config.engine();
        let model = self.model_for(engine, config.model());
        let last = self.teams_link().and_then(|t| t.last_contact(team));
        let stop = tb::stop_of(
            &Looked {
                locks: &locks,
                bounds: &bounds,
                engine: engine.as_str(),
                model: &model,
                stopped_here: config.stopped,
                last_contact: last,
                now: now_secs(),
            },
            i18n::ui(),
        );
        (bounds, stop)
    }

    /// Its agents in the projects `projects` (local ids): those of the tickets the machine holds « En cours », with the
    /// ticket's key.
    pub(super) fn team_overseer_its_agents(
        &self,
        projects: &BTreeSet<String>,
    ) -> Vec<(String, String)> {
        self.tickets
            .read()
            .iter()
            .filter(|t| {
                projects.contains(&t.project_id)
                    && t.column == crate::model::Column::Doing
                    && Holding::of(t) == Holding::Machine
            })
            .filter_map(|t| Some((t.agent_id.clone()?, t.key.clone())))
            .collect()
    }

    fn runs(&self, agent: &str) -> bool {
        self.agent(agent).is_ok_and(|h| {
            let rt = h.lock();
            rt.proc.is_some() || rt.tui.is_some() || rt.meta.status.is_active()
        })
    }

    /// Stopped (`stop`): what its agents were running kept (once), its agent stopped at once or between two turns,
    /// its agents at the end of their turn when the stop holds them, and what the machine starts no more.
    pub(super) fn team_overseer_halt(self: &Arc<Self>, team: &str, stop: &Stop, scope: &[Project]) {
        let projects: BTreeSet<String> = scope.iter().map(|p| p.id.clone()).collect();
        let agents = self.team_overseer_its_agents(&projects);
        let first = {
            let mut st = self.team_overseer.state.lock();
            let s = st.teams.entry(team.to_owned()).or_default();
            match &mut s.stopped {
                Some(was) => {
                    was.kind.clone_from(&stop.kind);
                    was.why.clone_from(&stop.text);
                    false
                }
                None => {
                    s.stopped = Some(Stopped {
                        kind: stop.kind.clone(),
                        why: stop.text.clone(),
                        interrupted: agents
                            .iter()
                            .filter(|(a, _)| self.runs(a))
                            .map(|(_, k)| k.clone())
                            .collect(),
                    });
                    true
                }
            }
        };
        if first {
            log::info!("team overseer: stopped ({})", stop.kind);
            self.team_overseer.save();
        }
        // Its agent: no turn opened.
        let lang = i18n::ui();
        let why = tr_in!(
            lang,
            "L’Overseer d’équipe est {why}.",
            "The team’s Overseer is {why}.",
            why = stop.text
        );
        match self.team_overseer_agent_of(team) {
            Some(id) if halts_it(&stop.kind) && self.runs(&id) => {
                self.halt_agent(&id, &why);
            }
            _ => self.team_overseer_rest(team),
        }
        self.team_overseer.batch.lock().remove(team);
        // Its agents: their turn finished, then stopped; none started again.
        if holds_its_agents(&stop.kind) {
            for (id, _) in &agents {
                self.stop_out_of_rule(id, &why);
            }
            self.team_overseer.set_gate(
                team,
                Some(Gate {
                    all: Some(stop.text.clone()),
                    projects: BTreeMap::new(),
                }),
            );
        } else {
            self.team_overseer.set_gate(team, None);
        }
    }

    /// It runs again: what stopped it, and what the stop interrupted, told to it once (never relaunched alone).
    pub(super) fn team_overseer_back(&self, team: &str) {
        let stopped = self
            .team_overseer
            .state
            .lock()
            .teams
            .get_mut(team)
            .and_then(|s| s.stopped.take());
        let Some(s) = stopped else { return };
        self.team_overseer.save();
        log::info!("team overseer: runs again after a stop ({})", s.kind);
        if s.kind != "offline" || !s.interrupted.is_empty() {
            self.team_overseer.push(
                team,
                TeamEvent::Back {
                    why: s.why,
                    interrupted: s.interrupted,
                },
            );
        }
    }

    /// This machine's spending of the month in `team`: its agents in the team's projects, and its Overseer's session.
    pub(super) fn team_overseer_month(&self, team: &str) -> f64 {
        self.team_month_spent(team)
    }

    /// What holds its launches in `team` this pass (a budget, the scope « Overseer d'équipe » on a project): said once
    /// a month, asked of the administrators, its agents there stopped between two turns, and kept for `team_gate`.
    /// The projects of `scope` it may launch in.
    pub(super) async fn team_overseer_holds(
        self: &Arc<Self>,
        team: &str,
        bounds: &Bounds,
        scope: &[Project],
        ts: &mut TeamStatus,
    ) -> Vec<Project> {
        let lang = i18n::ui();
        let mut gate = Gate::default();
        // The team's budget, or its own.
        let mut all = self
            .team_cost_team_stop(team)
            .map(|why| ("team".to_string(), tb::budget_said(lang, None, &why)));
        if all.is_none() {
            if let Some(budget) = bounds.budget {
                let spent = self.team_overseer_month(team);
                if spent >= budget {
                    let why = tb::own_budget_text(lang, spent, budget);
                    all = Some(("overseer".to_string(), tb::budget_said(lang, None, &why)));
                }
            }
        }
        let first = scope.first().cloned();
        if let Some((key, said)) = &all {
            gate.all = Some(said.clone());
            if let Some(p) = &first {
                self.team_overseer_say(team, key, said, p).await;
            }
            ts.held.push(said.clone());
        }
        let mut open = Vec::new();
        for p in scope {
            let why = self.team_cost_stop(&p.id).or_else(|| {
                self.locks_for(&p.id).overseer_halt.as_ref().map(|by| {
                    tr_in!(
                        lang,
                        "l’Overseer d’équipe y est arrêté {by}",
                        "the team’s Overseer is stopped there {by}",
                        by = by.by()
                    )
                })
            });
            match why {
                Some(why) => {
                    let said = tb::budget_said(lang, Some(&p.name), &why);
                    if all.is_none() {
                        self.team_overseer_say(team, &format!("project:{}", p.id), &said, p)
                            .await;
                        ts.held.push(said.clone());
                    }
                    gate.projects.insert(p.id.clone(), said);
                }
                None if all.is_none() => open.push(p.clone()),
                None => {}
            }
        }
        // Its agents where it launches nothing: their turn finished, then stopped.
        let held: BTreeSet<String> = scope
            .iter()
            .filter(|p| gate.all.is_some() || gate.projects.contains_key(&p.id))
            .map(|p| p.id.clone())
            .collect();
        for (id, _) in self.team_overseer_its_agents(&held) {
            let why = gate
                .all
                .clone()
                .or_else(|| {
                    self.agent(&id)
                        .ok()
                        .and_then(|h| gate.projects.get(&h.lock().meta.project_id).cloned())
                })
                .unwrap_or_default();
            self.stop_out_of_rule(&id, &why);
        }
        self.team_overseer.set_gate(team, Some(gate));
        open
    }

    /// What it says of a budget, once a month for each: to itself (its wake-up) and to the administrators who hold the
    /// budget, in their box « À toi » (a proposal to change a setting, under the lease's token).
    async fn team_overseer_say(self: &Arc<Self>, team: &str, key: &str, said: &str, p: &Project) {
        let once = format!("{key}|{}", crate::teams::month_now());
        let new = self
            .team_overseer
            .state
            .lock()
            .teams
            .entry(team.to_owned())
            .or_default()
            .said
            .insert(once);
        if !new {
            return;
        }
        self.team_overseer.save();
        log::info!("team overseer: {said}");
        self.team_overseer.push(
            team,
            TeamEvent::Budget {
                text: said.to_owned(),
            },
        );
        let Some(agent) = self.team_overseer_agent_of(team) else {
            return;
        };
        let lang = i18n::ui();
        let text = tr_in!(
            lang,
            "{said}. Relever le budget (costs.budgets, overseer.budget du fichier de l’équipe), ou le laisser arrêter mes lancements ?",
            "{said}. Raise the budget (costs.budgets, overseer.budget of the team’s file), or let it stop my launches?",
            said = said
        );
        if let Err(e) = self
            .team_overseer_propose(
                &Caller::Agent(agent),
                p,
                ProposalKind::Setting,
                None,
                None,
                &text,
            )
            .await
        {
            log::info!("team overseer: the administrators not asked: {e:?}");
        }
    }

    /// The circuit breakers that stop its agent at once (every agent of the team, the scope « Overseer d'équipe »),
    /// applied with each change of the locks (`settle_breakers`), before its next pass.
    pub(crate) fn team_overseer_settle_breakers(self: &Arc<Self>) {
        let agents: Vec<(String, String)> = self
            .team_overseer
            .state
            .lock()
            .teams
            .iter()
            .filter_map(|(t, s)| Some((t.clone(), s.agent_id.clone()?)))
            .collect();
        for (team, id) in agents {
            let locks = self.team_overseer_locks(&team);
            let by = locks.halt.as_ref().or(locks.overseer_halt.as_ref());
            if let Some(by) = by {
                if self.runs(&id) {
                    self.halt_agent(&id, &crate::team_breakers::asked_by(by));
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "teamoverseer_limits_tests.rs"]
mod tests;
