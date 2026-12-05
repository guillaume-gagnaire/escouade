//! The team's thread on the machine (OE-4, `docs/TEAM-OVERSEER.md` §6, `escouade_team::thread` for the stream), a child
//! of `teamoverseer_core`:
//!
//! - **switched on from the window** ([`Core::team_overseer_switched`]): an administrator's last switch in the thread
//!   names the machine that runs the team's Overseer, or puts it off; it wins over the machine's setting (`team
//!   overseer on|off`), and no gesture in a terminal is needed;
//! - **its state said** ([`Core::team_overseer_announce`]): the machine that holds the lease writes « tourne sur
//!   build-1 » when it takes it, then every 10 minutes, and « éteint » when it gives it back: the window and the phone
//!   read it (a person's device does not read the lease);
//! - **the messages of the thread** wake it, one at a time, marked with their author and role (« [Message de Claire
//!   Martin · administrateur · m-17 · tapé] »), only from a device still in the team; its answer at the end of its turn,
//!   and each of its actions, go in the thread under the lease's token;
//! - **« Annuler »** ([`Core::team_overseer_take_undo`]): done for the member who asked for the action, or an
//!   administrator now, while it can be;
//! - **an instruction** ([`Core::team_overseer_add_directive`]): born of an administrator's message of the thread with
//!   the guard of a person's Overseer (the words quoted, the negations, 24 h, the last 20 messages), its author an
//!   administrator at the message and when an action is done (`teamoverseer::gate`); withdrawn by its author, an
//!   administrator, or the Overseer at their word.

use super::*;

use escouade_team::thread::{self as tt, Body, Item, View};

use crate::overseer::{check_source, undo_of, Outcome, UndoWhat, UserMessage, SOURCE_RECENT};
use crate::teamoverseer::{role_label, AdminDirective, Admitted};

/// How often the machine that holds the lease says so again in the thread.
const STATE_EVERY_MS: i64 = 10 * 60 * 1000;
/// At its first reading of the thread, the messages older than this are not taken in (they were said before it ran).
const FIRST_LOOK_MS: u64 = 10 * 60 * 1000;
/// The actions kept for « Annuler ».
const ACTIONS_KEPT: usize = 100;

/// What the machine keeps of the thread, with its team's state (flattened in `TeamState`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Kept {
    /// The last entry of the thread it took in (its seq): the messages after it wake it.
    pub thread_seen: u64,
    /// Its actions that can be undone, by their id (`a-3`).
    pub thread_actions: BTreeMap<String, KeptAction>,
    /// Its counters of actions and instructions.
    pub thread_next: u64,
}

/// An action of the Overseer that can be undone: what, until when, and the member whose message asked for it.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct KeptAction {
    pub what: Option<UndoWhat>,
    pub until: i64,
    pub asker: String,
    pub done: bool,
}

/// The thread of a team as the machine last read it, and what waits to be written in it.
#[derive(Debug, Default)]
pub struct Live {
    pub view: Option<View>,
    pub outbox: Vec<Body>,
    /// The message its agent is answering: its seq, its author (member hex), and how long its conversation was then.
    pub answering: Option<(u64, String, usize)>,
    /// When it last said it runs here.
    pub said_held: Option<i64>,
    /// When its pass last read the thread (ESC-615): again when a frame names it, not at each pass.
    pub read_at: Option<std::time::Instant>,
    /// Since it took the lease, the thread was read again from the last message a machine handled (OE-6, §7.1).
    pub resumed: bool,
}

/// The machine the lease is taken after (OE-6): the last state said in the thread, when another machine said it; its
/// name as it signed.
pub fn resumed_after(view: &View, me: &str) -> Option<String> {
    let last = view.machines.first()?;
    if last.member == me {
        return None;
    }
    let name = view
        .items
        .iter()
        .find(|i| i.seq == last.seq)
        .map(shown_name)
        .unwrap_or_else(|| last.member.chars().take(8).collect());
    Some(name)
}

/// What the machine that takes the lease after `before` says in the thread (OE-6, §7.1).
pub fn takeover_text(
    lang: i18n::Lang,
    name: &str,
    before: &str,
    seen: u64,
    elsewhere: &[String],
) -> String {
    let mut out = if seen > 0 {
        tr_in!(
            lang,
            "L’Overseer d’équipe reprend sur la machine {name}, après {before} : le fil est relu depuis le dernier message traité ({id}).",
            "The team’s Overseer goes on on the machine {name}, after {before}: the thread is read again from the last message handled ({id}).",
            name = name,
            before = before,
            id = message_id(seen)
        )
    } else {
        tr_in!(
            lang,
            "L’Overseer d’équipe reprend sur la machine {name}, après {before}.",
            "The team’s Overseer goes on on the machine {name}, after {before}.",
            name = name,
            before = before
        )
    };
    out.push(' ');
    out.push_str(&if elsewhere.is_empty() {
        tr_in!(
            lang,
            "Rien de ce qui tourne ailleurs n’est relancé ici.",
            "Nothing that runs elsewhere is launched again here."
        )
    } else {
        tr_in!(
            lang,
            "Rien de ce qui tourne ailleurs n’est relancé ici ({keys}) : un agent d’avant ne vient ici que par un passage.",
            "Nothing that runs elsewhere is launched again here ({keys}): an agent of before comes here by a passage alone.",
            keys = elsewhere.join(", ")
        )
    });
    out
}

/// The id of a message of the thread (« m-17 ») and back.
pub fn message_id(seq: u64) -> String {
    format!("m-{seq}")
}

fn seq_of(id: &str) -> Option<u64> {
    id.trim().strip_prefix("m-")?.parse().ok()
}

/// The name a writer of the thread is shown by: the one they signed with, else the start of their member's id.
pub fn shown_name(item: &Item) -> String {
    if item.by.trim().is_empty() {
        item.member.chars().take(8).collect()
    } else {
        item.by.trim().to_string()
    }
}

impl Core {
    /// This machine's name, as it signs in the thread: the one written in the team's projects, else its user's.
    pub(crate) async fn team_overseer_signer(&self, shared: &crate::teams::Shared) -> String {
        let mut team = shared.lock().await;
        let me = escouade_team::crypto::DeviceId(team.client().device());
        team.machine_name(&me)
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| self.settings.read().user_name.clone())
    }

    /// The thread of `team_id` read now, on a machine of the team: whether an administrator switched the Overseer on
    /// this machine (Some(true)), off or on another one (Some(false)), or never (None: the machine's setting holds).
    pub(crate) async fn team_overseer_switched(
        self: &Arc<Self>,
        teams: &Arc<crate::teams::Teams>,
        team_id: &str,
    ) -> Option<bool> {
        let shared = teams.team(team_id).ok()?;
        // With a live feed, read again when it named the thread (or everything), the first time, or once a minute (a
        // frame lost): not at each pass, every few seconds (ESC-615). Without one, nothing tells: at each pass.
        let (kept, read_at) = self
            .team_overseer
            .threads
            .lock()
            .get(team_id)
            .map_or((None, None), |l| (l.view.clone(), l.read_at));
        let heard = teams.thread_heard(team_id);
        let due = !teams.live_runs(team_id)
            || read_at.is_none_or(|at| at.elapsed() >= crate::teams::heard_full_every());
        let (view, me) = {
            let mut team = shared.lock().await;
            let me = team.identity().member.to_string();
            match kept {
                Some(v) if !heard && !due => (v, me),
                _ => {
                    let view = match tt::sync(&mut team).await {
                        Ok(v) => {
                            self.team_overseer
                                .threads
                                .lock()
                                .entry(team_id.to_string())
                                .or_default()
                                .read_at = Some(std::time::Instant::now());
                            v
                        }
                        Err(e) => {
                            log::warn!("team overseer: thread not read: {}", crate::teams::say(&e));
                            teams.thread_again(team_id);
                            tt::view(&team).ok()?
                        }
                    };
                    (view, me)
                }
            }
        };
        let switched = view
            .switch
            .as_ref()
            .map(|s| s.on && s.machine.as_deref() == Some(me.as_str()));
        self.team_overseer
            .threads
            .lock()
            .entry(team_id.to_string())
            .or_default()
            .view = Some(view);
        switched
    }

    /// Why it is off by the thread, for `status`: « éteint depuis la fenêtre par Claire Martin », « un administrateur
    /// l'a mis sur une autre machine ».
    pub(crate) fn team_overseer_switch_text(&self, team_id: &str) -> Option<String> {
        let lang = i18n::ui();
        let threads = self.team_overseer.threads.lock();
        let view = threads.get(team_id)?.view.as_ref()?;
        let s = view.switch.as_ref()?;
        let by = view
            .items
            .iter()
            .find(|i| i.seq == s.seq)
            .map(shown_name)
            .unwrap_or_default();
        Some(if s.on {
            tr_in!(
                lang,
                "un administrateur ({by}) l’a mis sur une autre machine de l’équipe",
                "an administrator ({by}) put it on another machine of the team",
                by = by
            )
        } else {
            tr_in!(
                lang,
                "éteint depuis l’écran « Overseer d’équipe » par {by}",
                "switched off from the screen “Team’s Overseer” by {by}",
                by = by
            )
        })
    }

    /// The machine holds the lease: it says so in the thread when it takes it, then every 10 minutes, with the last
    /// message it handled. Taking it after another machine (OE-6, §7.1), it reads the thread from the last message a
    /// machine handled (written in the thread by the one before), and says so: what runs elsewhere (`elsewhere`, the
    /// keys of the tickets another machine holds) is not launched again here; an agent of before comes here by a passage
    /// alone (TS-17).
    pub(crate) fn team_overseer_announce(
        &self,
        team_id: &str,
        name: &str,
        me: &str,
        elsewhere: &[String],
    ) {
        let now = now_ms();
        let lang = i18n::ui();
        let resume = {
            let mut threads = self.team_overseer.threads.lock();
            let live = threads.entry(team_id.to_string()).or_default();
            if live.resumed || live.view.is_none() {
                None
            } else {
                live.resumed = true;
                Some(live.view.clone())
            }
        };
        let mut takeover = None;
        if let Some(view) = resume {
            let handled = view.as_ref().map_or(0, |v| v.handled);
            let seen = {
                let mut st = self.team_overseer.state.lock();
                let s = st.teams.entry(team_id.to_string()).or_default();
                s.thread.thread_seen = s.thread.thread_seen.max(handled);
                s.thread.thread_seen
            };
            self.team_overseer.save();
            takeover = view
                .as_ref()
                .and_then(|v| resumed_after(v, me))
                .map(|before| takeover_text(lang, name, &before, seen, elsewhere));
        }
        let seen = self
            .team_overseer
            .state
            .lock()
            .teams
            .get(team_id)
            .map_or(0, |s| s.thread.thread_seen);
        let mut threads = self.team_overseer.threads.lock();
        let live = threads.entry(team_id.to_string()).or_default();
        if takeover.is_none() && live.said_held.is_some_and(|at| now - at < STATE_EVERY_MS) {
            return;
        }
        live.said_held = Some(now);
        let text = takeover.unwrap_or_else(|| {
            tr_in!(
                lang,
                "L’Overseer d’équipe tourne sur la machine {name}.",
                "The team’s Overseer runs on the machine {name}.",
                name = name
            )
        });
        live.outbox.push(Body::State {
            state: "held".into(),
            text,
            seen: (seen > 0).then_some(seen),
        });
    }

    /// The machine gives the lease back (off, switched elsewhere, stopped): « éteint » in the thread, under the lease
    /// while it still holds it, then the lease given back.
    pub(crate) async fn team_overseer_give_back(
        self: &Arc<Self>,
        team_id: &str,
        keeper: Arc<LeaseKeeper>,
    ) {
        if let (Some(fence), Some(teams)) = (keeper.fence(), self.teams_link()) {
            if let Ok(shared) = teams.team(team_id) {
                let name = self.team_overseer_signer(&shared).await;
                let lang = i18n::ui();
                let seen = self
                    .team_overseer
                    .state
                    .lock()
                    .teams
                    .get(team_id)
                    .map_or(0, |s| s.thread.thread_seen);
                let body = Body::State {
                    state: "off".into(),
                    text: tr_in!(
                        lang,
                        "L’Overseer d’équipe s’est arrêté sur la machine {name}.",
                        "The team’s Overseer stopped on the machine {name}.",
                        name = name
                    ),
                    seen: (seen > 0).then_some(seen),
                };
                let mut team = shared.lock().await;
                if let Err(e) =
                    tt::write_leased(&mut team, body, fence, &name, now_ms() as u64).await
                {
                    log::warn!(
                        "team overseer: its stop not said: {}",
                        crate::teams::say(&e)
                    );
                }
            }
        }
        if let Some(live) = self.team_overseer.threads.lock().get_mut(team_id) {
            live.said_held = None;
            live.resumed = false;
            live.outbox.clear();
            live.answering = None;
        }
        keeper.stop().await;
    }

    /// While it holds the lease: the new messages of the thread taken in (each wakes it), the « Annuler » done for who
    /// may, then what waits written under the lease's token.
    pub(crate) async fn team_overseer_thread_work(
        self: &Arc<Self>,
        team_id: &str,
        shared: &crate::teams::Shared,
        registry: &Registry,
    ) {
        let lang = i18n::claude();
        let view = self
            .team_overseer
            .threads
            .lock()
            .get(team_id)
            .and_then(|l| l.view.clone());
        if let Some(view) = view {
            let seen = self
                .team_overseer
                .state
                .lock()
                .teams
                .get(team_id)
                .map_or(0, |s| s.thread.thread_seen);
            let first = seen == 0;
            let now = now_ms() as u64;
            let mut undos = Vec::new();
            for item in view.items.iter().filter(|i| i.seq > seen) {
                if item.revoked || (first && now.saturating_sub(item.at) > FIRST_LOOK_MS) {
                    continue;
                }
                match &item.body {
                    Body::Say { text, said, .. } if item.role != "service" => {
                        self.team_overseer.push(
                            team_id,
                            TeamEvent::Thread {
                                author: shown_name(item),
                                role: role_label(lang, &item.role),
                                id: message_id(item.seq),
                                text: text.clone(),
                                said: *said,
                            },
                        );
                    }
                    Body::Undo { action } => undos.push((action.clone(), item.member.clone())),
                    _ => {}
                }
            }
            if view.cursor > seen {
                if let Some(s) = self.team_overseer.state.lock().teams.get_mut(team_id) {
                    s.thread.thread_seen = view.cursor;
                }
                self.team_overseer.save();
            }
            for (action, asker) in undos {
                let body = self
                    .team_overseer_take_undo(team_id, &action, &asker, registry)
                    .await;
                self.team_overseer_queue(team_id, body);
            }
        }
        self.team_overseer_write_out(team_id, shared).await;
    }

    fn team_overseer_queue(&self, team_id: &str, body: Body) {
        self.team_overseer
            .threads
            .lock()
            .entry(team_id.to_string())
            .or_default()
            .outbox
            .push(body);
    }

    /// What waits written in the thread under the lease's token; refused (the lease lost), dropped: nothing more is
    /// said in the Overseer's name.
    async fn team_overseer_write_out(
        self: &Arc<Self>,
        team_id: &str,
        shared: &crate::teams::Shared,
    ) {
        let out = std::mem::take(
            &mut self
                .team_overseer
                .threads
                .lock()
                .entry(team_id.to_string())
                .or_default()
                .outbox,
        );
        if out.is_empty() {
            return;
        }
        let Some(fence) = self.team_overseer.fence(team_id) else {
            return;
        };
        let name = self.team_overseer_signer(shared).await;
        let mut team = shared.lock().await;
        for body in out {
            if let Err(e) =
                tt::write_leased(&mut team, body, fence.clone(), &name, now_ms() as u64).await
            {
                log::warn!(
                    "team overseer: not written in the thread: {}",
                    crate::teams::say(&e)
                );
                return;
            }
        }
        if let Ok(view) = tt::sync(&mut team).await {
            if let Some(live) = self.team_overseer.threads.lock().get_mut(team_id) {
                live.view = Some(view);
            }
        }
    }

    /// The message of the thread its agent is given now (one at a time): kept to mark its answer.
    pub(crate) fn team_overseer_answering(&self, team_id: &str, id: &str, conv_len: usize) {
        let Some(seq) = seq_of(id) else { return };
        let member = self
            .team_overseer
            .threads
            .lock()
            .get(team_id)
            .and_then(|l| l.view.as_ref())
            .and_then(|v| v.items.iter().find(|i| i.seq == seq))
            .map(|i| i.member.clone())
            .unwrap_or_default();
        self.team_overseer
            .threads
            .lock()
            .entry(team_id.to_string())
            .or_default()
            .answering = Some((seq, member, conv_len));
    }

    /// Its turn ended: what it said goes in the thread (to the message it answered), but « RAS » on a wake-up of events.
    pub(crate) fn team_overseer_turn_ended(&self, agent_id: &str) {
        let Some(team_id) = self.team_overseer_team_of(agent_id) else {
            return;
        };
        if self.team_overseer.fence(&team_id).is_none() {
            return;
        }
        let answering = self
            .team_overseer
            .threads
            .lock()
            .get_mut(&team_id)
            .and_then(|l| l.answering.take());
        let Ok(h) = self.agent(agent_id) else { return };
        let items = h.lock().conv.items();
        let from = answering.as_ref().map_or(0, |a| a.2);
        let text = items
            .iter()
            .skip(from)
            .filter(|i| i["kind"] == "text")
            .filter_map(|i| i["text"].as_str())
            .next_back()
            .unwrap_or_default()
            .trim()
            .to_string();
        let nothing = ["RAS", "Nothing new", "Rien de neuf"]
            .iter()
            .any(|w| text.trim_end_matches('.').eq_ignore_ascii_case(w));
        if text.is_empty() || (answering.is_none() && nothing) {
            return;
        }
        self.team_overseer_queue(
            &team_id,
            Body::Answer {
                text: text.chars().take(tt::TEXT_MAX).collect(),
                to: answering.map(|a| a.0),
            },
        );
    }

    /// What its call of `tool` did, in the thread: an action, with what can be undone of it and until when.
    pub(crate) fn team_overseer_record(
        &self,
        caller: &Caller,
        tool: &str,
        summary: &str,
        result: &std::result::Result<String, ToolError>,
    ) {
        let Caller::Agent(agent) = caller else { return };
        if crate::overseer::reads_only(tool)
            || matches!(tool, "add_directive" | "revoke_directive" | "undo_action")
        {
            return;
        }
        let Some(team_id) = self.team_overseer_team_of(agent) else {
            return;
        };
        let now = now_ms();
        let (outcome, why, undo) = match result {
            Ok(text) => {
                let answer: serde_json::Value = serde_json::from_str(text).unwrap_or_default();
                (Outcome::Done, None, undo_of(tool, &answer, now))
            }
            Err(ToolError::Refused(m)) => (Outcome::Refused, Some(m.clone()), None),
            Err(ToolError::Failed(m)) => (Outcome::Failed, Some(m.clone()), None),
        };
        let (request, asker) = self
            .team_overseer
            .threads
            .lock()
            .get(&team_id)
            .and_then(|l| l.answering.clone())
            .map_or((None, String::new()), |a| (Some(a.0), a.1));
        let id = {
            let mut st = self.team_overseer.state.lock();
            let s = st.teams.entry(team_id.clone()).or_default();
            s.thread.thread_next += 1;
            let id = format!("a-{}", s.thread.thread_next);
            if let Some(u) = &undo {
                s.thread.thread_actions.insert(
                    id.clone(),
                    KeptAction {
                        what: Some(u.what.clone()),
                        until: u.until,
                        asker: asker.clone(),
                        done: false,
                    },
                );
                while s.thread.thread_actions.len() > ACTIONS_KEPT {
                    let oldest = s.thread.thread_actions.keys().next().cloned();
                    if let Some(k) = oldest {
                        s.thread.thread_actions.remove(&k);
                    }
                }
            }
            id
        };
        self.team_overseer.save();
        let outcome = match outcome {
            Outcome::Done => "done",
            Outcome::Refused => "refused",
            _ => "failed",
        };
        self.team_overseer_queue(
            &team_id,
            Body::Action {
                action: id,
                tool: tool.to_string(),
                text: if summary.trim().is_empty() {
                    tool.to_string()
                } else {
                    summary.trim().chars().take(tt::TEXT_MAX).collect()
                },
                outcome: outcome.into(),
                why: why.map(|w| w.chars().take(tt::LINE_MAX).collect()),
                request,
                undo_until: undo.map(|u| u.until.max(0) as u64),
                project: None,
            },
        );
    }

    /// « Annuler » asked in the thread by `asker` (member hex): done for the member whose message asked for the action
    /// or an administrator now, while it can be. What to write back.
    pub(crate) async fn team_overseer_take_undo(
        self: &Arc<Self>,
        team_id: &str,
        action: &str,
        asker: &str,
        registry: &Registry,
    ) -> Body {
        let lang = i18n::ui();
        let refused = |why: String| Body::Undone {
            action: action.to_string(),
            done: false,
            why: Some(why),
        };
        let kept = self
            .team_overseer
            .state
            .lock()
            .teams
            .get(team_id)
            .and_then(|s| s.thread.thread_actions.get(action).cloned());
        let Some(kept) = kept else {
            return refused(tr_in!(
                lang,
                "Cette action ne s’annule pas.",
                "This action cannot be undone."
            ));
        };
        if !(kept.asker == asker || registry.admins.contains(asker)) {
            return refused(tr_in!(
                lang,
                "Seuls l’auteur de la demande et un administrateur l’annulent.",
                "Only whoever asked for it and an administrator undo it."
            ));
        }
        if kept.done || now_ms() >= kept.until {
            return refused(tr_in!(
                lang,
                "Cette action ne s’annule plus.",
                "This action can no longer be undone."
            ));
        }
        let Some(what) = kept.what else {
            return refused(String::new());
        };
        let done: Result<()> = match &what {
            UndoWhat::Message { .. } => Ok(()),
            UndoWhat::Directive { directive_id } => {
                self.team_overseer_queue(
                    team_id,
                    Body::Withdraw {
                        directive: directive_id.clone(),
                    },
                );
                Ok(())
            }
            UndoWhat::Agent { agent_id } => {
                let _ = self.interrupt(agent_id).await;
                self.archive_agent(agent_id, true).await
            }
            UndoWhat::Ticket { ticket_id } => match self.ticket(ticket_id) {
                Ok(t) if t.column == crate::model::Column::Todo && t.agent_id.is_none() => {
                    self.ticket_delete(ticket_id).await
                }
                Ok(t) => Err(anyhow::anyhow!(tr_in!(
                    lang,
                    "Le ticket {key} a démarré : il ne s’annule plus.",
                    "The ticket {key} has started: it can no longer be undone.",
                    key = t.key
                ))),
                Err(e) => Err(e),
            },
            UndoWhat::Scheduled { task_id } => self.scheduled_delete(task_id),
        };
        match done {
            Ok(()) => {
                if let Some(a) = self
                    .team_overseer
                    .state
                    .lock()
                    .teams
                    .get_mut(team_id)
                    .and_then(|s| s.thread.thread_actions.get_mut(action))
                {
                    a.done = true;
                }
                self.team_overseer.save();
                Body::Undone {
                    action: action.to_string(),
                    done: true,
                    why: None,
                }
            }
            Err(e) => refused(format!("{e:#}").chars().take(tt::LINE_MAX).collect()),
        }
    }

    // ---------- the instructions of the thread ----------

    /// The instructions of the thread in force for the guard (`teamoverseer::gate`): each born of an administrator's
    /// message of a device still in the team, its author admitted then (the thread checked their role at its epoch);
    /// whether they still are one is the gate's to check, at the action. `projects`: a journal's id → the local
    /// project's id.
    pub(crate) fn team_overseer_thread_directives(
        &self,
        team_id: &str,
    ) -> (Vec<AdminDirective>, BTreeMap<String, Read>) {
        let threads = self.team_overseer.threads.lock();
        let Some(view) = threads.get(team_id).and_then(|l| l.view.as_ref()) else {
            return Default::default();
        };
        let local: BTreeMap<String, String> = self
            .projects
            .read()
            .iter()
            .filter_map(|p| Some((p.team_project.clone()?.to_lowercase(), p.id.clone())))
            .collect();
        let mut ds = Vec::new();
        let mut read = BTreeMap::new();
        for d in view.directives.iter().filter(|d| d.withdrawn.is_none()) {
            let Some(source) = view.items.iter().find(|i| i.seq == d.message) else {
                continue;
            };
            if source.revoked {
                continue;
            }
            let actions: Vec<Outgoing> = d
                .actions
                .iter()
                .filter_map(|a| serde_json::from_value(serde_json::json!(a)).ok())
                .collect();
            ds.push(AdminDirective {
                id: d.directive.clone(),
                by: d.author.clone(),
                words: d.quote.clone(),
                actions,
                project: d.project.as_ref().map(|j| {
                    local
                        .get(&j.to_lowercase())
                        .cloned()
                        .unwrap_or_else(|| j.clone())
                }),
                until: d.until.map(|u| u as i64),
            });
            read.insert(
                d.directive.clone(),
                Read::Admitted(Admitted {
                    member: d.author.clone(),
                    name: shown_name(source),
                    at: d.at as i64,
                }),
            );
        }
        (ds, read)
    }

    /// `add_directive` of the team's Overseer: an instruction born of a message of the thread (`message`, « m-17 »),
    /// by its author's words (`quote`), with the guard of a person's Overseer; refused unless its author is an
    /// administrator (at the message, and now) of a device still in the team. Written in the thread under the lease.
    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn team_overseer_add_directive(
        self: &Arc<Self>,
        caller: &Caller,
        message: &str,
        quote: &str,
        summary: &str,
        actions: Vec<Outgoing>,
        project: Option<&Project>,
        until: Option<i64>,
    ) -> std::result::Result<serde_json::Value, ToolError> {
        let lang = i18n::claude();
        let Caller::Agent(agent) = caller else {
            return Err(ToolError::Refused(only(lang)));
        };
        let Some(team_id) = self.team_overseer_team_of(agent) else {
            return Err(ToolError::Refused(only(lang)));
        };
        let view = self
            .team_overseer
            .threads
            .lock()
            .get(&team_id)
            .and_then(|l| l.view.clone())
            .unwrap_or_default();
        let says: Vec<&Item> = view
            .items
            .iter()
            .filter(|i| matches!(i.body, Body::Say { .. }) && !i.revoked)
            .collect();
        let recent = &says[says.len().saturating_sub(SOURCE_RECENT)..];
        let messages: Vec<UserMessage> = recent
            .iter()
            .map(|i| UserMessage {
                id: message_id(i.seq),
                text: match &i.body {
                    Body::Say { text, .. } => text.clone(),
                    _ => String::new(),
                },
                said: matches!(i.body, Body::Say { said: true, .. }),
                // A message of the thread is typed or dictated on a device of the team, never from the car (CAR-1).
                origin: if matches!(i.body, Body::Say { said: true, .. }) {
                    crate::car::Origin::Dictated
                } else {
                    crate::car::Origin::Typed
                },
                at: i.at as i64,
            })
            .collect();
        let now = now_ms();
        let found = check_source(&messages, message, quote, &actions, now)
            .map_err(|r| ToolError::Refused(r.text(lang)))?
            .clone();
        let seq = seq_of(&found.id).unwrap_or_default();
        let source = recent.iter().find(|i| i.seq == seq).copied();
        let registry = self
            .team_overseer
            .registries
            .lock()
            .get(&team_id)
            .cloned()
            .unwrap_or_default();
        let Some(source) =
            source.filter(|s| s.role == "admin" && registry.admins.contains(&s.member))
        else {
            let name = source.map(shown_name).unwrap_or_default();
            return Err(ToolError::Refused(tr_in!(
                lang,
                "Escouade refuse : {name} n’est pas administrateur de l’équipe. Seul un administrateur donne une consigne durable à l’Overseer d’équipe ; une demande d’un membre se fait dans ses droits, une fois. Dis-le-lui dans ta réponse.",
                "Escouade refuses: {name} is no administrator of the team. Only an administrator gives the team’s Overseer a durable instruction; a member’s request is done within their rights, once. Tell them in your answer.",
                name = name
            )));
        };
        let journal = match project {
            Some(p) if in_scope(p, &team_id) => p.team_project.clone(),
            Some(_) => {
                return Err(ToolError::Refused(tr_in!(
                    lang,
                    "Ce projet n’est pas de ton équipe.",
                    "This project is not your team’s."
                )))
            }
            None => None,
        };
        let Some(fence) = self.team_overseer_fence(&team_id) else {
            return Err(ToolError::Refused(tr_in!(
                lang,
                "Cette machine ne tient plus le bail d’équipe : elle ne parle plus au nom de l’Overseer d’équipe.",
                "This machine no longer holds the lease of the team: it no longer speaks in the name of the team’s Overseer."
            )));
        };
        let id = {
            let mut st = self.team_overseer.state.lock();
            let s = st.teams.entry(team_id.clone()).or_default();
            s.thread.thread_next += 1;
            format!("c-{}", s.thread.thread_next)
        };
        self.team_overseer.save();
        let mut words: Vec<String> = actions
            .iter()
            .filter_map(|a| serde_json::to_value(a).ok()?.as_str().map(str::to_string))
            .collect();
        words.dedup();
        let body = Body::Directive {
            directive: id.clone(),
            message: seq,
            quote: quote.trim().chars().take(tt::LINE_MAX).collect(),
            summary: summary.trim().chars().take(200).collect(),
            actions: words.clone(),
            project: journal,
            until: until.map(|u| u.max(0) as u64),
        };
        let teams = self
            .teams_link()
            .ok_or_else(|| ToolError::Failed("no team".into()))?;
        let shared = teams.team(&team_id).map_err(ToolError::Failed)?;
        let name = self.team_overseer_signer(&shared).await;
        {
            let mut team = shared.lock().await;
            tt::write_leased(&mut team, body, fence, &name, now as u64)
                .await
                .map_err(|e| ToolError::Failed(crate::teams::say(&e)))?;
            if let Ok(view) = tt::sync(&mut team).await {
                self.team_overseer
                    .threads
                    .lock()
                    .entry(team_id.clone())
                    .or_default()
                    .view = Some(view);
            }
        }
        Ok(serde_json::json!({
            "id": id,
            "summary": summary.trim(),
            "actions": words,
            "project": project.map(|p| p.name.clone()),
            "until": until,
            "source": { "message": found.id, "quote": quote.trim(), "author": shown_name(source) },
        }))
    }

    /// `revoke_directive` of the team's Overseer, at a member's word: by its id, or every one in force that allows the
    /// actions given. Written in the thread under the lease.
    pub(crate) async fn team_overseer_revoke(
        self: &Arc<Self>,
        caller: &Caller,
        directive: Option<&str>,
        actions: Option<Vec<Outgoing>>,
    ) -> std::result::Result<serde_json::Value, ToolError> {
        let lang = i18n::claude();
        let Caller::Agent(agent) = caller else {
            return Err(ToolError::Refused(only(lang)));
        };
        let Some(team_id) = self.team_overseer_team_of(agent) else {
            return Err(ToolError::Refused(only(lang)));
        };
        let (ds, _) = self.team_overseer_thread_directives(&team_id);
        let ids: Vec<String> = match (directive, actions) {
            (Some(id), _) => ds
                .iter()
                .filter(|d| d.id == id.trim())
                .map(|d| d.id.clone())
                .collect(),
            (None, Some(actions)) => ds
                .iter()
                .filter(|d| actions.iter().any(|a| d.actions.contains(a)))
                .map(|d| d.id.clone())
                .collect(),
            (None, None) => Vec::new(),
        };
        if ids.is_empty() {
            return Err(ToolError::Failed(tr_in!(
                lang,
                "Aucune consigne en vigueur ne correspond.",
                "No instruction in force matches."
            )));
        }
        for id in &ids {
            self.team_overseer_queue(
                &team_id,
                Body::Withdraw {
                    directive: id.clone(),
                },
            );
        }
        if let Some(teams) = self.teams_link() {
            if let Ok(shared) = teams.team(&team_id) {
                self.team_overseer_write_out(&team_id, &shared).await;
            }
        }
        Ok(
            serde_json::json!({ "withdrawn": ids.iter().map(|id| serde_json::json!({ "id": id })).collect::<Vec<_>>() }),
        )
    }

    /// `list_directives` of the team's Overseer: the instructions of the thread in force, their author and words.
    pub(crate) fn team_overseer_list(
        &self,
        caller: &Caller,
    ) -> std::result::Result<serde_json::Value, ToolError> {
        let lang = i18n::claude();
        let Caller::Agent(agent) = caller else {
            return Err(ToolError::Refused(only(lang)));
        };
        let Some(team_id) = self.team_overseer_team_of(agent) else {
            return Err(ToolError::Refused(only(lang)));
        };
        let (ds, read) = self.team_overseer_thread_directives(&team_id);
        let out: Vec<serde_json::Value> = ds
            .iter()
            .map(|d| {
                let by = match read.get(&d.id) {
                    Some(Read::Admitted(a)) => a.name.clone(),
                    _ => String::new(),
                };
                serde_json::json!({ "id": d.id, "by": by, "words": d.words, "actions": d.actions, "until": d.until })
            })
            .collect();
        Ok(serde_json::json!({ "directives": out }))
    }
}

#[cfg(test)]
#[path = "teamoverseer_thread_tests.rs"]
mod tests;
