//! What the core does after a brutal stop (ESC-81, `crash`): its marker and the journal of the work kept up to date,
//! the agents the stop cut judged at the start, resumed one at a time, and the notice the window and the clients of
//! the remote API show until the user closes it.

use crate::core::Core;
use crate::crash::{self, Facts, Marker, Notice, NoticeAgent, State, Verdict, Work};
use crate::model::{AgentStatus, Column, UiEvent};
use crate::overseer;
use anyhow::{bail, Result};
use std::collections::{BTreeMap, HashSet};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

/// The marker of this run, and whether its clean stop took it away (nothing writes it again then).
#[derive(Default)]
pub(crate) struct Mark {
    pub(crate) marker: Marker,
    pub(crate) closed: bool,
    /// The marker's writes, for the tests: a line of output writes nothing.
    pub(crate) writes: u64,
}

/// What a start found of a run that stopped brutally, until `recover_after_crash` takes it.
#[derive(Debug, Clone)]
pub(crate) struct Found {
    pub(crate) before: Marker,
    pub(crate) work: BTreeMap<String, Work>,
    pub(crate) cause: Option<crash::Cause>,
    pub(crate) looped: bool,
}

/// At the load, before the agents are made (they close what ran): the run before stopped brutally when its marker is
/// still there; its journal, with the state saved for what it lacks (`merge_saved`), says what each agent had under
/// way. Then this run's marker is posed.
pub(crate) fn found_at_load(
    root: &std::path::Path,
    agents: &[crate::model::AgentMeta],
    projects: &[crate::model::Project],
) -> (Option<Found>, Marker) {
    let found = crash::read_marker(root).map(|before| {
        let mut work = before.work.clone();
        crash::merge_saved(&mut work, agents, |p| project_name_in(projects, p));
        let cause = crash::cause_of(root);
        log::warn!(
            "the run before stopped brutally (last sign of life at {}): {} agent(s) had work under way",
            before.alive_at,
            work.len()
        );
        Found {
            looped: crash::looped(&before),
            cause,
            before,
            work,
        }
    });
    let marker = Marker::new(std::process::id(), crate::model::now_ms());
    if let Err(e) = crash::write_marker(root, &marker) {
        log::error!("brutal stop marker not posed: {e}");
    }
    log::info!("{}", crash::STARTED_LINE);
    (found, marker)
}

fn project_name_in(projects: &[crate::model::Project], id: &str) -> String {
    if id == overseer::PROJECT {
        return overseer::NAME.into();
    }
    projects
        .iter()
        .find(|p| p.id == id)
        .map(|p| p.name.clone())
        .unwrap_or_default()
}

impl Core {
    /// The project's name, for the journal of the work (the Overseer's own).
    fn crash_project_name(&self, id: &str) -> String {
        project_name_in(&self.projects.read(), id)
    }

    /// The agent's work, as it is now, in the marker: written at once when it changed (its turn, what runs in its plan,
    /// a request waiting), never for a line of output.
    pub(crate) fn crash_track(&self, id: &str) {
        if self.quitting.load(Ordering::Acquire) {
            return;
        }
        let Ok(h) = self.agent(id) else { return };
        let project = h.lock().meta.project_id.clone();
        let name = self.crash_project_name(&project);
        let work = {
            let rt = h.lock();
            let asked = (rt.meta.status == AgentStatus::Waiting).then(|| {
                match rt.waiting().first().map(|w| w.view.kind.clone()).as_deref() {
                    Some("permission") => crash::Asked::Permission,
                    _ => crash::Asked::Question,
                }
            });
            Work::of(&rt.meta, asked, &name)
        };
        let mut mark = self.crash_mark.lock();
        if mark.closed || !mark.marker.set(id, work) {
            return;
        }
        mark.marker.alive_at = crate::model::now_ms();
        self.crash_write(&mut mark);
    }

    /// The marker written, under its lock.
    fn crash_write(&self, mark: &mut Mark) {
        mark.writes += 1;
        if let Err(e) = crash::write_marker(self.data.root(), &mark.marker) {
            log::warn!("brutal stop marker not written: {e}");
        }
    }

    /// The marker's sign of life, with the agents that are no more dropped from its journal.
    pub(crate) fn crash_alive(&self) {
        if self.quitting.load(Ordering::Acquire) {
            return;
        }
        let ids: HashSet<String> = self.agents.read().keys().cloned().collect();
        let mut mark = self.crash_mark.lock();
        if mark.closed {
            return;
        }
        mark.marker.work.retain(|id, _| ids.contains(id));
        mark.marker.alive_at = crate::model::now_ms();
        self.crash_write(&mut mark);
    }

    /// The clean stop: the marker taken away, and written no more.
    pub(crate) fn crash_clean_stop(&self) {
        let mut mark = self.crash_mark.lock();
        mark.closed = true;
        crash::clear_marker(self.data.root());
    }

    /// The notice of the last brutal stop, until the user closes it.
    pub fn crash_notice(&self) -> Option<Notice> {
        self.crash_notice.lock().clone()
    }

    /// The notice changed: kept on disk, told to the window and the clients.
    fn crash_notice_set(&self, notice: Option<Notice>) {
        let root = self.data.root();
        let written = match &notice {
            Some(n) => crash::write_notice(root, n),
            None => crash::clear_notice(root),
        };
        if let Err(e) = written {
            log::warn!("brutal stop notice not written: {e}");
        }
        *self.crash_notice.lock() = notice.clone();
        self.hub.emit(UiEvent::Crash {
            notice: notice.map(Box::new),
        });
    }

    /// `f` on the notice's entry of `id`, if any.
    fn crash_entry(&self, id: &str, f: impl FnOnce(&mut NoticeAgent)) {
        let notice = {
            let mut n = self.crash_notice.lock();
            let Some(notice) = n.as_mut() else { return };
            let Some(a) = notice.agents.iter_mut().find(|a| a.id == id) else {
                return;
            };
            f(a);
            notice.clone()
        };
        self.crash_notice_set(Some(notice));
    }

    /// « Fermer » on the notice.
    pub fn dismiss_crash(&self) -> Result<()> {
        self.crash_notice_set(None);
        Ok(())
    }

    /// When the quota of the agent's account resets, while one of its windows is spent (as `plan_resume` reads it).
    pub(crate) fn quota_reset_of(&self, id: &str) -> Option<i64> {
        let now = crate::model::now_ms();
        let account = self.account_of(id);
        let family = self.agent_family(id);
        let u = self.usage.lock();
        let a = u.account(&account)?;
        a.meters
            .iter()
            .filter(|w| w.counts_for(family.as_deref()))
            .filter(|w| w.pct >= 100.0)
            .filter_map(|w| w.resets_at)
            .filter(|t| *t > now)
            .max()
    }

    /// What the core knows of the agent `id` the stop cut (`crash::judge`).
    fn crash_facts(&self, id: &str, w: &Work) -> (Facts, Option<String>) {
        let project_open = w.project == overseer::PROJECT
            || self.projects.read().iter().any(|p| p.id == w.project);
        let Ok(h) = self.agent(id) else {
            return (
                Facts {
                    project_open,
                    ..Default::default()
                },
                None,
            );
        };
        let meta = h.lock().meta.clone();
        let ticket = meta.ticket_id.as_deref().and_then(|t| self.ticket(t).ok());
        let elsewhere = ticket.as_ref().is_some_and(crate::sharing::elsewhere);
        let overseer = meta.project_id == overseer::PROJECT;
        let facts = Facts {
            exists: true,
            project_open,
            archived: meta.archived,
            // A ticket that never got its first message starts over (`recover_tickets`); an agent whose messages are typed
            // in its terminal view counts none, its session says it ran.
            never_started: elsewhere
                || (meta.prompts == 0 && (meta.ticket_id.is_some() || meta.session_id.is_none())),
            ticket_blocked: ticket.as_ref().is_some_and(|t| t.blocked.is_some()),
            harness_off: self.crash_harness_off(meta.engine, &meta.project_id),
            overseer_off: overseer && !self.overseer_wanted(),
            sign_in: meta.sign_in.is_some(),
            quota_at: meta.resume_at.or_else(|| self.quota_reset_of(id)),
            terminal: meta.terminal,
        };
        (facts, ticket.map(|t| t.key))
    }

    /// Why the harness of an agent cut cannot take it up again, None when it can: absent from this version (a plugin
    /// gone), refused by the policies, its plugin off or not installed, or not allowed in its project.
    fn crash_harness_off(
        &self,
        engine: crate::model::EngineId,
        project_id: &str,
    ) -> Option<String> {
        if !crate::engine::written(engine) {
            return Some(crate::engine::absent_line(engine, crate::i18n::ui()));
        }
        if let Err(e) = self.locks_for(project_id).check_engine(engine.as_str()) {
            return Some(format!("{e:#}"));
        }
        if !self.engine_plugged(engine) {
            return Some(tr!(
                "Le plugin de {name} est coupé ou n’est pas installé (Réglages › Plugins).",
                "{name}’s plugin is off or not installed (Settings › Plugins).",
                name = crate::engine::by_name(engine)
            ));
        }
        self.harness_refusal(engine, project_id)
    }

    /// At the start, after a brutal stop (`Found`): each agent it cut is judged (`crash::judge`); those to go on are
    /// resumed one at a time (`crash_run`), unless the stop came soon after an automatic resume (a crash loop) or
    /// « Reprendre les agents coupés par un arrêt brutal » is off, where « Reprendre » is the user's. A ticket « En
    /// cours » goes in it too, cut or idle (its turn's end not read): `recover_tickets` leaves it. The notice says it all.
    pub fn recover_after_crash(self: &Arc<Self>) {
        let Some(found) = self.crash_found.lock().take() else {
            return;
        };
        let mut work = found.work.clone();
        // The tickets « En cours » whose agents go on (`board::recovery`), their turn cut or not: one message, this one.
        let doing: Vec<String> = self
            .tickets
            .read()
            .iter()
            .filter(|t| t.column == Column::Doing && t.blocked.is_none())
            .filter(|t| !crate::sharing::elsewhere(t))
            .filter_map(|t| t.agent_id.clone())
            .collect();
        for a in doing {
            if work.contains_key(&a) {
                continue;
            }
            let Some(m) = self.live_agent(&a) else {
                continue;
            };
            if m.prompts == 0 {
                continue;
            }
            let project_name = self.crash_project_name(&m.project_id);
            work.insert(
                a,
                Work {
                    name: m.name.clone(),
                    project: m.project_id.clone(),
                    project_name,
                    ..Default::default()
                },
            );
        }
        let auto = self.settings.read().resume_after_crash;
        let manual = !auto || found.looped;
        let limit_resume = self.settings.read().auto_resume;
        let lang = self.lang().claude;
        let ui = crate::i18n::ui();
        let at = crash::when(lang, found.before.alive_at, crate::model::now_ms());
        let mut agents = Vec::new();
        let mut queue = Vec::new();
        let mut taken = HashSet::new();
        for (id, w) in &work {
            let (facts, ticket) = self.crash_facts(id, w);
            let verdict = crash::judge(&facts);
            if verdict == Verdict::Ignore {
                continue;
            }
            taken.insert(id.clone());
            let mut entry = NoticeAgent {
                id: id.clone(),
                name: w.name.clone(),
                project_id: w.project.clone(),
                project_name: w.project_name.clone(),
                ticket: ticket.clone(),
                overseer: w.project == overseer::PROJECT,
                terminal: facts.terminal,
                state: State::Skipped,
                why: None,
                at: None,
                note: None,
                lost: crash::lost(ui, w),
                work: w.clone(),
            };
            match verdict {
                Verdict::Resume | Verdict::Interface if manual => entry.state = State::Manual,
                Verdict::Resume | Verdict::Interface => {
                    entry.state = State::Queued;
                    queue.push(id.clone());
                }
                Verdict::Wait(reset) if !manual && limit_resume => {
                    // Its automatic resume takes it up at the reset, with this message in place of « continue ».
                    entry.state = State::Waiting;
                    entry.at = Some(reset);
                    let text = crash::message(lang, &at, ticket.as_deref(), w);
                    self.crash_texts.lock().insert(id.clone(), text);
                    let planned = self.agent(id).ok().and_then(|h| h.lock().meta.resume_at);
                    if planned.is_none() {
                        self.plan_resume(id, Some(reset));
                    }
                }
                Verdict::Wait(reset) => {
                    entry.state = State::Manual;
                    entry.at = Some(reset);
                }
                Verdict::Skip(why) => entry.why = Some(why),
                Verdict::Ignore => {}
            }
            log::info!(
                "brutal stop: agent {} ({id}) {:?}{}",
                w.name,
                entry.state,
                entry
                    .why
                    .as_ref()
                    .map(|w| format!(", {w:?}"))
                    .unwrap_or_default()
            );
            agents.push(entry);
        }
        *self.crash_taken.lock() = taken;
        if agents.is_empty() && found.cause.is_none() {
            return;
        }
        // Tickets first, then the free agents, the Overseer last: it finds its agents going on.
        let rank = |a: &NoticeAgent| (a.overseer, a.ticket.is_none(), a.name.to_lowercase());
        agents.sort_by_key(rank);
        queue.sort_by_key(|id| {
            agents
                .iter()
                .position(|a| &a.id == id)
                .unwrap_or(usize::MAX)
        });
        let notice = Notice {
            at: found.before.alive_at,
            cause: found.cause.clone(),
            looped: found.looped,
            auto,
            agents,
        };
        self.crash_notice_set(Some(notice));
        if found.looped {
            log::warn!("brutal stop soon after an automatic resume: nothing resumed by itself (crash loop)");
        } else if !auto {
            log::info!("brutal stop: the agents are not resumed by themselves (setting off)");
        }
        if queue.is_empty() {
            return;
        }
        {
            let mut mark = self.crash_mark.lock();
            if !mark.closed {
                mark.marker.resumed_at = Some(crate::model::now_ms());
                self.crash_write(&mut mark);
            }
        }
        let c = self.clone();
        tauri::async_runtime::spawn(async move { c.crash_run(queue).await });
    }

    /// « Reprendre » on the notice: the agent `agent` (all those not resumed when None), one at a time.
    pub fn crash_resume(self: &Arc<Self>, agent: Option<&str>) -> Result<()> {
        let mut ids = Vec::new();
        let notice = {
            let mut n = self.crash_notice.lock();
            let Some(notice) = n.as_mut() else {
                bail!(tr!(
                    "Aucun arrêt brutal à reprendre.",
                    "No brutal stop to resume."
                ));
            };
            for a in notice.agents.iter_mut() {
                let wanted = agent.is_none_or(|id| id == a.id);
                if wanted && matches!(a.state, State::Manual | State::Failed) {
                    a.state = State::Queued;
                    a.note = None;
                    ids.push(a.id.clone());
                }
            }
            notice.clone()
        };
        if ids.is_empty() {
            bail!(tr!("Rien à reprendre.", "Nothing to resume."));
        }
        self.crash_notice_set(Some(notice));
        let c = self.clone();
        tauri::async_runtime::spawn(async move { c.crash_run(ids).await });
        Ok(())
    }

    /// The pause between two resumes (`crash::GAP_MS`; the tests' shorter).
    fn crash_gap(&self) -> Duration {
        Duration::from_millis(self.crash_gap_ms.load(Ordering::Relaxed))
    }

    /// The resumes of `ids`, one at a time: each started and given its message, then a pause before the next. One run
    /// at a time: « Reprendre » during the automatic one waits for it.
    async fn crash_run(self: Arc<Self>, ids: Vec<String>) {
        let _one = self.crash_runs.lock().await;
        for (i, id) in ids.iter().enumerate() {
            if i > 0 {
                tokio::time::sleep(self.crash_gap()).await;
            }
            if self.quitting.load(Ordering::Acquire) {
                return;
            }
            let outcome = self.crash_resume_one(id).await;
            let name = self
                .agent(id)
                .map(|h| h.lock().meta.name.clone())
                .unwrap_or_default();
            match &outcome {
                Ok(note) => {
                    log::info!("brutal stop: agent {name} ({id}) resumed");
                    let note = note.clone();
                    self.crash_entry(id, |a| {
                        a.state = State::Resumed;
                        a.note = note;
                    });
                }
                Err(e) => {
                    log::warn!("brutal stop: agent {name} ({id}) not resumed: {e:#}");
                    let note = format!("{e:#}");
                    self.crash_entry(id, |a| {
                        a.state = State::Failed;
                        a.note = Some(note);
                    });
                }
            }
        }
    }

    /// One agent resumed: its process (or its interface, « Vue terminal ») started again on its session and given the
    /// message; for an agent in its terminal that cannot be told, a note for the notice. An agent that went on
    /// meanwhile (a message of the user) is left as it is.
    async fn crash_resume_one(self: &Arc<Self>, id: &str) -> Result<Option<String>> {
        let h = self.agent(id)?;
        let (active, terminal, ticket, project) = {
            let rt = h.lock();
            (
                rt.meta.status.is_active(),
                rt.meta.terminal,
                rt.meta.ticket_id.clone(),
                rt.meta.project_id.clone(),
            )
        };
        if active {
            return Ok(None);
        }
        let Some((work, stopped)) = self.crash_notice.lock().as_ref().and_then(|n| {
            let a = n.agents.iter().find(|a| a.id == id)?;
            Some((a.work.clone(), n.at))
        }) else {
            bail!(tr!(
                "Cet agent n’est plus dans l’annonce.",
                "This agent is no longer in the notice."
            ));
        };
        let key = ticket
            .as_deref()
            .and_then(|t| self.ticket(t).ok())
            .map(|t| t.key);
        let lang = self.lang().claude;
        let at = crash::when(lang, stopped, crate::model::now_ms());
        let text = crash::message(lang, &at, key.as_deref(), &work);
        if project == overseer::PROJECT {
            self.overseer_ensure()?;
        }
        if terminal {
            self.start_interface_with(id, true).await?;
            self.wait_interface_ready(&h, Duration::from_secs(30)).await;
            return Ok(match self.send_by_app(id, text).await {
                Ok(()) => None,
                Err(e) => Some(tr!(
                    "Son interface est relancée en fond, mais rien n’a pu lui être dit ({e}) : dis-le-lui.",
                    "Its interface is started again in the background, but nothing could be told to it ({e}): tell it.",
                    e = format!("{e:#}")
                )),
            });
        }
        match self.doing_ticket_of(id) {
            Some(ticket_id) => self.send_or_block(&ticket_id, id, text).await?,
            None => self.send_by_app(id, text).await?,
        }
        Ok(None)
    }

    /// The message an agent waiting for its quota after a brutal stop is sent in place of « continue », if any; its
    /// entry of the notice is resumed then.
    pub(crate) fn crash_text_for(&self, id: &str) -> Option<String> {
        self.crash_texts.lock().remove(id)
    }

    /// Its automatic resume after the quota took it up.
    pub(crate) fn crash_waited_resumed(&self, id: &str) {
        self.crash_entry(id, |a| {
            if a.state == State::Waiting {
                a.state = State::Resumed;
            }
        });
    }

    /// The agents the resume after a brutal stop takes (`recover_tickets` leaves them).
    pub(crate) fn crash_takes(&self, id: &str) -> bool {
        self.crash_taken.lock().contains(id)
    }
}
