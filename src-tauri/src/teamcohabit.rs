//! The Overseers side by side on a project of the team (OE-6, `docs/TEAM-OVERSEER.md` §7.2 and §7.3):
//!
//! - **a member's own Overseer** acts in their name alone, with their rights, their accounts and their instructions, on
//!   the tickets they hold or have assigned to them: a ticket another member, or the team's machine, holds or has been
//!   given is refused to it with its reason ([`personal_refusal`]); an interrupted one is taken back by nobody on their
//!   own; it never writes in the team's thread (no tool of it does);
//! - **the mention** a ticket the team's machine holds carries, on the card, in `get_ticket` and in `list_tickets`:
//!   « Pris par l'Overseer d'équipe (machine build-1) » ([`taken_line`]);
//! - **no message between Overseers**: neither takes an order from the other; a text of one in a ticket is data for the
//!   other, marked so by the core (`mcp::read::TEAM_NOTICE`).

use crate::core::Core;
use crate::i18n::{self, Lang};
use crate::mcp::tools::ToolError;
use crate::mcp::Caller;
use crate::model::{TeamHolder, Ticket};

/// « Pris par l'Overseer d'équipe (machine build-1) », when a machine of the team holds the ticket (and not this one);
/// None else.
pub fn taken_line(h: &TeamHolder, lang: Lang) -> Option<String> {
    if !h.machine || h.mine || h.interrupted {
        return None;
    }
    Some(tr_in!(
        lang,
        "Pris par {who}",
        "Taken by {who}",
        who = overseer_name(&h.name, lang)
    ))
}

/// « l'Overseer d'équipe (machine build-1) »: who holds a ticket the team's machine `name` holds.
pub fn overseer_name(name: &str, lang: Lang) -> String {
    if name.trim().is_empty() {
        tr_in!(
            lang,
            "l’Overseer d’équipe (machine de l’équipe)",
            "the team’s Overseer (the team’s machine)"
        )
    } else {
        tr_in!(
            lang,
            "l’Overseer d’équipe (machine {name})",
            "the team’s Overseer (machine {name})",
            name = name.trim()
        )
    }
}

/// Why a member's own Overseer may not act on `t`, a ticket of the team: held or given to another member or to the
/// team's machine, or interrupted at someone else's; None when it is its member's (held by them, assigned to them, or
/// nobody's yet: it may have it assigned to them).
pub fn personal_refusal(t: &Ticket, lang: Lang) -> Option<String> {
    let x = t.team.as_ref()?;
    if t.team_local {
        return None;
    }
    let key = &t.key;
    if let Some(h) = x.holder.as_ref().filter(|h| !h.mine) {
        let name = if h.name.trim().is_empty() {
            tr_in!(lang, "un collègue", "a teammate")
        } else {
            h.name.trim().to_string()
        };
        if h.interrupted {
            return Some(tr_in!(
                lang,
                "Escouade refuse : {key} s’est interrompu chez {name} (son bail a expiré). Personne ne le reprend seul : l’Overseer d’équipe propose à qui le tenait de le reprendre sur la machine.",
                "Escouade refuses: {key} was interrupted at {name}’s (their lease ran out). Nobody takes it back on their own: the team’s Overseer offers whoever held it to take it back on the machine.",
                key = key,
                name = name
            ));
        }
        if h.machine {
            return Some(tr_in!(
                lang,
                "Escouade refuse : {key} est pris par {who}. Tu agis au nom de l’utilisateur seulement, sur ses tickets : tu ne donnes pas d’ordre à l’Overseer d’équipe ; dis-le à l’utilisateur, qui peut lui écrire dans le fil de l’équipe.",
                "Escouade refuses: {key} is taken by {who}. You act in the user’s name alone, on their tickets: you give no order to the team’s Overseer; tell the user, who can write to it in the team’s thread.",
                key = key,
                who = overseer_name(&h.name, lang)
            ));
        }
        return Some(tr_in!(
            lang,
            "Escouade refuse : {key} est tenu par {name}. Tu agis au nom de l’utilisateur seulement, sur les tickets qu’il tient ou qu’on lui assigne.",
            "Escouade refuses: {key} is held by {name}. You act in the user’s name alone, on the tickets they hold or are assigned.",
            key = key,
            name = name
        ));
    }
    if x.assignee.is_some() && !x.assigned_me {
        if x.assigned_machine {
            return Some(tr_in!(
                lang,
                "Escouade refuse : {key} est confié à la machine de l’équipe ; l’Overseer d’équipe le lance. Tu agis au nom de l’utilisateur seulement, sur ses tickets.",
                "Escouade refuses: {key} is entrusted to the team’s machine; the team’s Overseer launches it. You act in the user’s name alone, on their tickets.",
                key = key
            ));
        }
        let name = x
            .assignee_name
            .clone()
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| tr_in!(lang, "un collègue", "a teammate"));
        return Some(tr_in!(
            lang,
            "Escouade refuse : {key} est assigné à {name}. Tu agis au nom de l’utilisateur seulement, sur les tickets qu’il tient ou qu’on lui assigne.",
            "Escouade refuses: {key} is assigned to {name}. You act in the user’s name alone, on the tickets they hold or are assigned.",
            key = key,
            name = name
        ));
    }
    None
}

impl Core {
    /// What each Overseer may not do to `ticket` (§5.1 and §7.3): the team's never touches what a member holds; a
    /// member's own acts on its member's tickets alone.
    pub(crate) fn overseers_bound(
        &self,
        caller: &Caller,
        ticket: &Ticket,
    ) -> std::result::Result<(), ToolError> {
        self.team_overseer_hands_off(caller, ticket)?;
        if self.personal_overseer_calls(caller) {
            if let Some(why) = personal_refusal(ticket, i18n::claude()) {
                return Err(ToolError::Refused(why));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "teamcohabit_tests.rs"]
mod tests;
