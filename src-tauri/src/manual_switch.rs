//! Changing an agent's account by hand after its first message (the « Compte » chip,
//! `switch_agent_account`): the account asked for is kept (`pending_account`) and moved to as soon as
//! the agent is free (`apply_pending_account`), at once when it is at rest, its session with it as
//! « Changer de compte à » moves it. Never in the middle of a turn.

use crate::accounts::{self, name_in};
use crate::core::Core;
use crate::model::*;
use anyhow::{bail, Result};
use std::sync::Arc;

/// What became of an account asked for by hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Switch {
    /// The agent moved to it.
    Done,
    /// Kept: the agent moves to it as soon as it is free.
    Pending,
    /// Its own account asked for while another one waited: that one is dropped.
    Cancelled,
    /// Its own account asked for, nothing waiting: nothing to do.
    Unchanged,
}

impl Core {
    /// The account `account` the agent `id` may go to by hand (empty: « Auto », the account a new
    /// agent of its project would go to): one of its harness, active, serving its project, on the
    /// same side of WSL; never for an archived agent, one in the Claude Code view, nor on a harness
    /// whose sessions stay on their account.
    pub(crate) fn check_target(&self, id: &str, account: &str) -> Result<Account> {
        let h = self.agent(id)?;
        let (project, engine, current, archived, terminal) = {
            let rt = h.lock();
            let m = &rt.meta;
            (
                m.project_id.clone(),
                m.engine,
                m.account.clone(),
                m.archived,
                m.terminal,
            )
        };
        if !crate::engine::by_id(engine).caps().resume_other_account {
            bail!(tr!(
                "Le compte d’un agent ne change plus après son premier message.",
                "An agent’s account can’t change after its first message."
            ));
        }
        if archived {
            bail!(tr!(
                "L’agent est archivé : son compte ne change plus.",
                "The agent is archived: its account no longer changes."
            ));
        }
        if terminal {
            bail!(tr!(
                "L’agent tourne dans la vue Claude Code : son compte ne change pas sous elle.",
                "The agent runs in the Claude Code view: its account doesn’t change under it."
            ));
        }
        let wanted = match account.trim() {
            "" => self.account_for_new(&project, engine)?,
            id => id.to_string(),
        };
        let settings = self.settings.read().clone();
        let to = settings
            .accounts
            .iter()
            .find(|a| a.id == wanted && a.engine == engine)
            .cloned()
            .ok_or_else(|| accounts::unknown(&wanted))?;
        if !to.active {
            return Err(accounts::switched_off(&to));
        }
        if !to.serves(Some(&project)) {
            return Err(accounts::reserved(&to));
        }
        let in_wsl =
            |a: &Account| accounts::program(a, &settings).is_some_and(|p| p.wsl().is_some());
        if to.id != current && in_wsl(&accounts::get(&settings, &current)) != in_wsl(&to) {
            return Err(accounts::other_side(crate::i18n::ui(), &to, in_wsl(&to)));
        }
        Ok(to)
    }

    /// The account `account` asked for by hand for the agent `id` (empty: « Auto »): refused at
    /// once when it may not go there, else kept and moved to at once if the agent is free. Its own
    /// account drops what was asked before.
    pub async fn request_account(self: &Arc<Self>, id: &str, account: &str) -> Result<Switch> {
        let to = self.check_target(id, account)?;
        let h = self.agent(id)?;
        let own = {
            let mut rt = h.lock();
            if rt.meta.account == to.id {
                Some(rt.meta.pending_account.take().is_some())
            } else {
                // « Auto » is worked out again when it goes: the account a new agent would go to then.
                let auto = account.trim().is_empty();
                rt.meta.pending_account = Some(if auto { String::new() } else { to.id.clone() });
                None
            }
        };
        match own {
            Some(false) => return Ok(Switch::Unchanged),
            Some(true) => {
                self.emit_agent(&h);
                self.request_save();
                return Ok(Switch::Cancelled);
            }
            None => {}
        }
        self.emit_agent(&h);
        self.request_save();
        let moved = self.apply_pending_account(id, false).await;
        // A reading of its quota may have moved it meanwhile, by `switch_if_over`.
        let there = {
            let rt = h.lock();
            rt.meta.account == to.id && rt.meta.pending_account.is_none()
        };
        Ok(if moved || there {
            Switch::Done
        } else {
            Switch::Pending
        })
    }

    /// The account asked for by hand moved to, when the agent is free (`free_to_move`). One stopped
    /// by the usage limit (`at_limit`: its turn just ended there; or waiting for its reset) goes on
    /// at once, sent "continue", as « Reprendre sur <compte> ». One it may no longer go to is
    /// dropped, and its conversation says why. True when it moved.
    pub(crate) async fn apply_pending_account(self: &Arc<Self>, id: &str, at_limit: bool) -> bool {
        let Ok(h) = self.agent(id) else { return false };
        let Some(asked) = h.lock().meta.pending_account.clone() else {
            return false;
        };
        if !self.free_to_move(id, true) {
            return false;
        }
        let lang = crate::i18n::ui();
        let to = match self.check_target(id, &asked) {
            Ok(to) => to,
            Err(why) => {
                let name = name_in(lang, &accounts::get(&self.settings.read(), &asked));
                let _ = self.with_agent(id, |rt, fx| {
                    rt.meta.pending_account = None;
                    rt.notice(
                        "warn",
                        tr!(
                            "Le changement de compte vers {name} est annulé : {why}",
                            "The switch to the {name} account is cancelled: {why}"
                        ),
                        fx,
                    );
                    Ok(())
                });
                return false;
            }
        };
        let (current, waiting) = {
            let rt = h.lock();
            (
                rt.meta.account.clone(),
                at_limit || rt.meta.resume_at.is_some(),
            )
        };
        if to.id == current {
            let _ = self.with_agent(id, |rt, _| {
                rt.meta.pending_account = None;
                Ok(())
            });
            return false;
        }
        let kept = (!asked.is_empty()).then(|| to.id.clone());
        if waiting {
            // Stopped by the limit: it goes on there, sent "continue", as « Reprendre sur ».
            // Boxed: its "continue" reaches the end of a turn, which looks at the account asked for again.
            if let Err(e) = Box::pin(self.resume_on_account(id, &to.id)).await {
                log::warn!(
                    "agent {id}: no resume on the account {} asked for: {e:#}",
                    to.id
                );
                return false;
            }
            let _ = self.with_agent(id, |rt, _| {
                rt.meta.pending_account = None;
                rt.meta.kept_at = kept.as_ref().map(|_| now_ms());
                rt.meta.kept_account = kept;
                Ok(())
            });
            self.pin_ticket_account(id, &to.id);
            return true;
        }
        let moved = match self.move_session(id, &to.id).await {
            Ok(m) => m,
            Err(e) => {
                // Its turn begun meanwhile: the next time it is free looks again.
                log::warn!(
                    "agent {id}: no move to the account {} asked for: {e:#}",
                    to.id
                );
                return false;
            }
        };
        log::info!(
            "agent {id}: from the account {} to {}, asked by hand",
            moved.from.id,
            to.id
        );
        let (to_name, from_name) = (name_in(lang, &to), name_in(lang, &moved.from));
        let _ = self.with_agent(id, |rt, fx| {
            rt.meta.pending_account = None;
            rt.meta.kept_at = kept.as_ref().map(|_| now_ms());
                rt.meta.kept_account = kept;
            rt.notice(
                "switch",
                tr!(
                    "L’agent passe sur le compte {to_name}, à ta demande (il était sur {from_name}).",
                    "The agent goes on on the {to_name} account, as you asked (it was on {from_name})."
                ),
                fx,
            );
            Ok(())
        });
        self.pin_ticket_account(id, &to.id);
        self.warm(id);
        true
    }

    /// The ticket of the agent set on an account (« Compte », ESC-153) set on `account` too: the
    /// user moved its agent there, and so it goes on there when it is started again.
    pub(crate) fn pin_ticket_account(&self, agent_id: &str, account: &str) {
        let pinned = self
            .tickets
            .read()
            .iter()
            .find(|t| {
                t.agent_id.as_deref() == Some(agent_id)
                    && t.column != Column::Done
                    && !t.account.is_empty()
            })
            .map(|t| t.id.clone());
        if let Some(ticket) = pinned {
            if let Err(e) = self.edit_ticket(&ticket, |t| {
                t.account = account.to_string();
                Ok(())
            }) {
                log::warn!("ticket {ticket}: its account not set to {account}: {e:#}");
            }
        }
    }
}
