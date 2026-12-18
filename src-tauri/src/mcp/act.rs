//! What the tools that act do (`tools`): what the window does, through the same functions of the
//! core (so the window is told, the external tickets kept in step and the board scheduled as for
//! an action made there), under the guardrails of the window and the autopilot:
//!
//! - a ticket or an agent is not started while the autopilot has no account to start it on: every
//!   account the project allows (the one it prefers, else any active one) is held back, by a quota
//!   window over the threshold, the pause after a usage limit or an agent waiting for its quota.
//!   One account free is enough. A message is not sent to an agent whose own account is held back.
//!   The refusal says until when;
//! - a project's most tickets in parallel (« En parallèle » in its Kanban settings) are not
//!   exceeded by a ticket launched, nor its most agents working at once by an agent created;
//! - a ticket that comes after tickets not done is launched by hand only once the user agreed in
//!   the window (a confirmation): here it is refused, and the refusal says which tickets;
//! - an agent never writes to nor stops itself, and reads where it sees (`resolve::Sight`): the
//!   agent of a project that is not private reads every project that is not private; a private
//!   project is not found by the agents of the others, and its own agents find no other. It
//!   writes in its own project, in another only as the lead the user chose for it (`may_write_in`);
//! - a project's Kanban settings are set as the window's form sets them (`set_board`, the same
//!   function of the core), under its checks; what runs without a question stays the user's, given
//!   in the window: the mode `bypassPermissions` (kept when the Kanban is on it already) and the
//!   test command, which tests first needs (the server sets none);
//! - a message sent to an agent, and the first one of an agent created, reach it under its author's
//!   name (« Message de <author> : »): never as the user's own words;
//! - an agent's request (a permission, a question, a plan) is answered as the window's card does,
//!   by any client but never for good (« Toujours autoriser » is refused: a lasting rule is the
//!   user's), never by the agent that asked, and only once: a request that no longer waits (the user
//!   or another client answered it, the agent stopped) or one of an agent in the Claude Code view
//!   (its interface asks in its terminal) is refused with the reason. The card of the conversation
//!   says who answered, and a refusal tells Claude who refused;
//! - the tools of the board's flow (`approve_ticket`, `reject_ticket`, `resume_ticket`,
//!   `resolve_conflict`, `dismiss_block`, `delete_ticket`) act as the window's buttons do and are
//!   refused where the window refuses, in its words (`delete_ticket` also while the ticket's approval
//!   runs: it would go on without it); all but the last answer the ticket and its `since`, for
//!   `wait_ticket`. An agent never approves nor sends back its own ticket, nor acts on it with the
//!   others: that is the user's, or another client's. What the flow sends to an agent (a ticket sent
//!   back, resumed, a conflict handed over) goes only while the agent's account is not held back, and
//!   a ticket sent back says who sent it back.
//!
//! A refusal (`ToolError::Refused`) is a guard saying no; a failure (`ToolError::Failed`) is
//! something asked that does not fit (a name, an empty title…). `report_progress` and
//! `split_ticket` are for the agents of Escouade alone.

use super::activity;
use super::files::{self, Drafted};
use super::images;
use super::read::{
    answerable, asked_questions, board_view, folder_rows, json, request_type, ticket_view,
    todo_keys, FolderRef, TicketView,
};
use super::resolve::{self, Sight};
use super::tools::{
    AnswerPermissionArgs, AnswerQuestionArgs, ApproveTicketArgs, CreateAgentArgs, CreateFolderArgs,
    CreateTicketArgs, DecisionArg, DeleteAgentArgs, DeleteFolderArgs, DeleteTicketArgs,
    DismissBlockArgs, MoveAgentArgs, MoveTicketArgs, PositionArg, QuestionAnswer, RejectTicketArgs,
    ReportProgressArgs, ResolveConflictArgs, ResumeTicketArgs, SendMessageArgs, SetBoardArgs,
    SplitTicketArgs, StartTicketArgs, StopAgentArgs, SubTicket, SwitchAgentAccountArgs, ToolError,
    UpdateFolderArgs, UpdateTicketArgs, SPLIT_MAX,
};
use super::wait;
use super::Caller;
use crate::accounts;
use crate::agent::Waiting;
use crate::board::{Held, MoveTo};
use crate::core::{AgentOptions, Core};
use crate::folders;
use crate::git;
use crate::i18n;
use crate::manual_switch::Switch;
use crate::model::{
    BoardSettings, Column, EngineId, PauseReason, Project, Ticket, PROGRESS_LINE_MAX,
};
use crate::telemetry::Event;
use crate::tickets::{
    comment_missing, only_todo_is_edited, ticket_agent_options, title_missing, Refusal, TicketDraft,
};
use serde::Serialize;
use serde_json::{json, Value};
use std::sync::Arc;

/// The longest title a ticket made here has, in characters.
const TITLE_MAX: usize = 200;
/// The longest description, and criterion, in characters; the most criteria.
const DESCRIPTION_MAX: usize = 10_000;
const CRITERION_MAX: usize = 500;
const CRITERIA_MAX: usize = 30;
/// The longest message `send_message` and `message_subagent` take, in characters.
const MESSAGE_MAX: usize = 32_000;

/// A guard said no.
pub(super) fn refusal(e: anyhow::Error) -> ToolError {
    ToolError::Refused(format!("{e:#}"))
}

/// Something asked does not fit.
pub(super) fn failure(e: anyhow::Error) -> ToolError {
    ToolError::Failed(format!("{e:#}"))
}

/// A tool for the agents of Escouade alone: the calling agent's id.
fn agent_only(caller: &Caller) -> Result<&str, ToolError> {
    match caller {
        Caller::Agent(id) => Ok(id),
        Caller::External => Err(ToolError::Refused(tr!(
            "Cet outil est réservé aux agents d’Escouade : Claude hors Escouade ne peut pas l’appeler.",
            "This tool is reserved to Escouade’s own agents: Claude outside Escouade cannot call it."
        ))),
    }
}

/// An agent of Escouade acts where it sees (`resolve::Sight`): the agent of a project that is not
/// private on every project that is not private, the agent of a private project on its own alone;
/// Claude outside Escouade acts on any. An agent the core no longer has acts nowhere. The refusal
/// names no project: one the agent does not see may be private, and is not said to be.
pub(super) fn may_act_on(core: &Core, caller: &Caller, project_id: &str) -> Result<(), ToolError> {
    let Caller::Agent(id) = caller else {
        return Ok(());
    };
    let Ok(h) = core.agent(id) else {
        return Err(ToolError::Refused(tr!(
            "L’agent {id} n’est plus dans Escouade : il n’agit plus.",
            "The agent {id} is no longer in Escouade: it no longer acts."
        )));
    };
    let name = h.lock().meta.name.clone();
    if Sight::of(core, caller).sees(project_id) {
        return Ok(());
    }
    Err(ToolError::Refused(tr!(
        "L’agent {name} n’agit pas sur ce projet : il ne le voit pas.",
        "The agent {name} does not act on this project: it does not see it."
    )))
}

/// Whether the caller may write in `project_id` (ESC-942): make, start, change or delete a ticket, an agent, a folder,
/// a memory or a spec page there, write to one of its agents or their subagents, stop one, move it to another account,
/// mark a line of the user's box. An agent reads every project it sees (`may_act_on`), but writes in its own; in
/// another one only as the squad lead the user chose for that project (`Project::chef`, the choice `may_steer` reads,
/// never the principal of a folder), whatever « Les agents peuvent répondre… » says. Claude outside Escouade, the
/// user's own token, always; the Overseer, under its own guards. The project is one the caller sees, and may be named.
pub(super) fn may_write_in(
    core: &Core,
    caller: &Caller,
    project_id: &str,
) -> Result<(), ToolError> {
    may_act_on(core, caller, project_id)?;
    let Caller::Agent(id) = caller else {
        return Ok(());
    };
    if core.overseer_calls(caller) {
        return Ok(());
    }
    let name = {
        let h = core.agent(id).map_err(failure)?;
        let rt = h.lock();
        if rt.meta.project_id == project_id {
            return Ok(());
        }
        rt.meta.name.clone()
    };
    let (chef, project) = core
        .project(project_id)
        .map(|p| (p.chef, p.name))
        .map_err(failure)?;
    if chef.as_deref() == Some(id.as_str()) {
        return Ok(());
    }
    Err(ToolError::Refused(tr!(
        "L’agent {name} n’écrit que dans son propre projet : dans « {project} », il lit, mais n’y crée, n’y lance, n’y change, n’y supprime et n’y arrête rien, et n’y écrit ni message ni souvenir. Seul le chef d’escouade que l’utilisateur a choisi pour « {project} » le peut, ou l’utilisateur. Le chef se choisit dans Réglages › Projets › Équipe.",
        "The agent {name} writes only in its own project: in “{project}” it reads, but makes, starts, changes, deletes and stops nothing there, and writes no message and no memory there. Only the squad lead the user chose for “{project}” may, or the user. The lead is chosen in Settings › Projects › Team."
    )))
}

/// Whether the caller may send a message to `to` (`send_message`): where it may write (`may_write_in`), and one link more
/// between neighbour projects: the squad lead the user chose for its own project writes to the lead the user chose for
/// another one, nothing else of that project. Answers the name of the caller's project when the message comes from
/// another one, for its heading.
fn may_message(
    core: &Core,
    caller: &Caller,
    to: &resolve::AgentRef,
) -> Result<Option<String>, ToolError> {
    let Caller::Agent(id) = caller else {
        return Ok(None);
    };
    let own = core
        .agent(id)
        .map(|h| h.lock().meta.project_id.clone())
        .ok()
        .filter(|p| *p != to.project_id && !core.overseer_calls(caller))
        .and_then(|p| core.project(&p).ok());
    let refused = match may_write_in(core, caller, &to.project_id) {
        Ok(()) => return Ok(own.map(|p| p.name)),
        Err(e) => e,
    };
    let lead_of = |project: &str| core.project(project).ok().and_then(|p| p.chef);
    match own {
        Some(p)
            if p.chef.as_deref() == Some(id.as_str())
                && lead_of(&to.project_id).as_deref() == Some(to.id.as_str()) =>
        {
            Ok(Some(p.name))
        }
        _ => Err(refused),
    }
}

/// Whether the caller may steer the Kanban of `project_id` (ESC-934): approve, send back, resume, resolve a
/// conflict, dismiss a block, delete a ticket, set the Kanban. Those commit the user (a merge, a push, what the next
/// agents may do), so they are not every agent's who sees the project: Claude outside Escouade, the user's own token,
/// always; the Overseer, under its own guards (its instructions, what a member holds); an agent only when it is the
/// squad lead the user chose for that project (`Project::chef`, the same choice `may_answer` reads, never the
/// principal of a folder), whatever « Les agents peuvent répondre… » says: that one is about answering requests.
/// With no lead, the gesture stays the user's. Called once `may_act_on` passed: the project is one the caller sees,
/// and may be named.
pub(super) fn may_steer(core: &Core, caller: &Caller, project_id: &str) -> Result<(), ToolError> {
    let Caller::Agent(id) = caller else {
        return Ok(());
    };
    if core.overseer_calls(caller) {
        return Ok(());
    }
    let (chef, project) = core
        .project(project_id)
        .map(|p| (p.chef, p.name))
        .map_err(failure)?;
    if chef.as_deref() == Some(id.as_str()) {
        return Ok(());
    }
    Err(ToolError::Refused(match chef {
        None => tr!(
            "Seul le chef d’escouade que l’utilisateur choisit pour « {project} » valide, renvoie, reprend, débloque ou supprime ses tickets, résout leurs conflits et règle son Kanban. Ce projet n’en a pas : c’est à l’utilisateur de le faire. Le chef se choisit dans Réglages › Projets › Équipe.",
            "Only the squad lead the user chooses for “{project}” approves, sends back, resumes, unblocks or deletes its tickets, resolves their conflicts and sets its Kanban. This project has none: the user does it. The lead is chosen in Settings › Projects › Team."
        ),
        Some(_) => tr!(
            "Seul le chef d’escouade que l’utilisateur a choisi pour « {project} » valide, renvoie, reprend, débloque ou supprime ses tickets, résout leurs conflits et règle son Kanban, et ce n’est pas toi : c’est à lui ou à l’utilisateur de le faire. Le chef se choisit dans Réglages › Projets › Équipe.",
            "Only the squad lead the user chose for “{project}” approves, sends back, resumes, unblocks or deletes its tickets, resolves their conflicts and sets its Kanban, and it is not you: the lead or the user does it. The lead is chosen in Settings › Projects › Team."
        ),
    }))
}

// ---------- what is asked ----------

/// The words of a message to an agent or a subagent (`send_message`, `message_subagent`): trimmed,
/// not blank, `MESSAGE_MAX` characters at most (counted as characters, not bytes). The refusal says
/// how long they are, never what they say.
pub(super) fn message_text(asked: &str) -> Result<&str, ToolError> {
    let text = asked.trim();
    if text.is_empty() {
        return Err(ToolError::Failed(tr!(
            "Écris le message à envoyer.",
            "Write the message to send."
        )));
    }
    let n = text.chars().count();
    if n > MESSAGE_MAX {
        return Err(ToolError::Failed(tr!(
            "Le message fait {n} caractères : {MESSAGE_MAX} au plus.",
            "The message is {n} characters long: {MESSAGE_MAX} at most."
        )));
    }
    Ok(text)
}

/// A title: on one line, not blank, `TITLE_MAX` characters at most.
pub(super) fn title(asked: &str) -> Result<String, ToolError> {
    let line = one_line(asked);
    if line.is_empty() {
        return Err(failure(title_missing()));
    }
    let n = line.chars().count();
    if n > TITLE_MAX {
        return Err(ToolError::Failed(tr!(
            "Le titre fait {n} caractères : {TITLE_MAX} au plus.",
            "The title is {n} characters long: {TITLE_MAX} at most."
        )));
    }
    Ok(line)
}

/// A description: trimmed, `DESCRIPTION_MAX` characters at most.
fn description(asked: &str) -> Result<String, ToolError> {
    let text = asked.trim();
    let n = text.chars().count();
    if n > DESCRIPTION_MAX {
        return Err(ToolError::Failed(tr!(
            "La description fait {n} caractères : {DESCRIPTION_MAX} au plus.",
            "The description is {n} characters long: {DESCRIPTION_MAX} at most."
        )));
    }
    Ok(text.to_string())
}

/// The criteria, one per line (as the window's form takes them), blank lines dropped.
pub(super) fn criteria(asked: &[String]) -> Result<Vec<String>, ToolError> {
    let lines: Vec<String> = asked
        .iter()
        .flat_map(|c| c.lines())
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect();
    if lines.len() > CRITERIA_MAX {
        return Err(ToolError::Failed(tr!(
            "{count} critères : {CRITERIA_MAX} au plus.",
            "{count} criteria: {CRITERIA_MAX} at most.",
            count = lines.len()
        )));
    }
    if let Some(long) = lines.iter().find(|l| l.chars().count() > CRITERION_MAX) {
        let n = long.chars().count();
        return Err(ToolError::Failed(tr!(
            "Un critère fait {n} caractères : {CRITERION_MAX} au plus.",
            "A criterion is {n} characters long: {CRITERION_MAX} at most."
        )));
    }
    Ok(lines)
}

/// The line that ends the description of a ticket made through the server, « Créé par <origin> via
/// Escouade »: the card shows it, and so does the protocol its agent is given, so that nobody
/// takes the ticket for the user's own. `origin` is the caller as the activity log names it.
pub(super) fn made_by(lang: i18n::Lang, origin: &str) -> String {
    let origin = one_line(origin);
    tr_in!(
        lang,
        "Créé par {origin} via Escouade",
        "Created by {origin} through Escouade"
    )
}

/// The line that ends the description of a ticket edited through the server, « Modifié par
/// <origin> via Escouade »: it takes the place of the one that was there (`without_origin`).
pub(super) fn changed_by(lang: i18n::Lang, origin: &str) -> String {
    let origin = one_line(origin);
    tr_in!(
        lang,
        "Modifié par {origin} via Escouade",
        "Modified by {origin} through Escouade"
    )
}

/// `description` followed, after a blank line, by the line `line` (alone when it has no text).
pub(super) fn with_origin(description: &str, line: &str) -> String {
    if description.is_empty() {
        line.to_string()
    } else {
        format!("{description}\n\n{line}")
    }
}

/// `description` without the line `with_origin` put at its end (« Créé par … via Escouade » or
/// « Modifié par … via Escouade », in either language: the interface's may have changed since) and
/// the blank line before it. Only a line set apart by a blank line, or alone, is one: the user's
/// own last line that looks like it stays.
pub(super) fn without_origin(description: &str) -> &str {
    const LINES: [(&str, &str); 4] = [
        ("Créé par ", " via Escouade"),
        ("Modifié par ", " via Escouade"),
        ("Created by ", " through Escouade"),
        ("Modified by ", " through Escouade"),
    ];
    let text = description.trim_end();
    let (before, last) = match text.rfind('\n') {
        Some(at) => (&text[..at], &text[at + 1..]),
        None => ("", text),
    };
    let is_origin = LINES.iter().any(|(start, end)| {
        last.len() > start.len() + end.len() && last.starts_with(start) && last.ends_with(end)
    });
    // `before` ends with the newline of the blank line, or is empty when the line is alone.
    if is_origin && ((before.is_empty() && text == last) || before.ends_with('\n')) {
        before.trim_end()
    } else {
        description
    }
}

/// The description of a ticket made through the server: what the caller wrote, then who made it.
/// The limit of `description` is on what was written, not on this line.
pub(super) fn described(core: &Core, caller: &Caller, written: &str) -> Result<String, ToolError> {
    let origin = activity::caller_name(core, Some(caller));
    Ok(with_origin(
        &description(written)?,
        &made_by(i18n::ui(), &origin),
    ))
}

/// `text` on one line: breaks, tabs and runs of spaces are single spaces.
fn one_line(text: &str) -> String {
    let spaced: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    spaced.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(crate) use escouade_base::text::visible_line;

/// The ids of the tickets of `project` the keys (or ids) name.
fn after_ids(
    core: &Core,
    caller: &Caller,
    project: &Project,
    asked: &[String],
) -> Result<Vec<String>, ToolError> {
    asked
        .iter()
        .map(|k| resolve::ticket_in(core, caller, k, Some(project)).map(|t| t.id))
        .collect()
}

/// The project a ticket is in.
fn project_of(core: &Core, project_id: &str) -> Result<Project, ToolError> {
    core.project(project_id).map_err(failure)
}

// ---------- guardrails ----------

/// A time as the refusals say it: "14:30" today, "2026-10-12 14:30" another day.
fn when(core: &Core, ms: i64) -> String {
    use chrono::TimeZone;
    let at = chrono::Local.timestamp_millis_opt(ms).single();
    let now = chrono::Local
        .timestamp_millis_opt(core.pause_now())
        .single();
    match (at, now) {
        (Some(at), Some(now)) if at.date_naive() == now.date_naive() => {
            at.format("%H:%M").to_string()
        }
        (Some(at), _) => at.format("%Y-%m-%d %H:%M").to_string(),
        _ => String::new(),
    }
}

/// What `held` says, and until when: the pause of the account (or of the first account to be free
/// again), else an agent waiting for its quota.
pub(crate) fn why(core: &Core, held: &Held) -> String {
    let p = &held.pause;
    let until = when(core, p.until);
    let pct = p.pct.map_or(0, |pct| pct.round() as i64);
    if held.by_agent {
        return tr!(
            "Un agent attend son quota et reprend à {until} : rien ne démarre d’ici là. Réessaie à ce moment-là.",
            "An agent is waiting for its quota and resumes at {until}: nothing starts until then. Try again then."
        );
    }
    match p.reason {
        PauseReason::Limit => tr!(
            "Le pilote auto est en pause jusqu’à {until} : la limite d’usage est atteinte. Réessaie à ce moment-là.",
            "The autopilot is paused until {until}: the usage limit is reached. Try again then."
        ),
        PauseReason::Window => {
            let window = crate::usage::window_name(i18n::ui(), p.minutes.unwrap_or_default());
            tr!(
                "Le pilote auto est en pause jusqu’à {until} : la fenêtre {window} est utilisée à {pct} %. Réessaie à ce moment-là.",
                "The autopilot is paused until {until}: the {window} window is {pct}% used. Try again then."
            )
        }
        PauseReason::Credits => tr!(
            "Le pilote auto est en pause jusqu’à {until} : les crédits du mois sont utilisés à {pct} %. Réessaie à ce moment-là.",
            "The autopilot is paused until {until}: the month’s credits are {pct}% used. Try again then."
        ),
        PauseReason::Budget => tr!(
            "Le pilote auto est en pause jusqu’à {until} : le budget du jour est atteint ({pct} %). Réessaie à ce moment-là, ou relève le budget dans Réglages › Comptes et harness.",
            "The autopilot is paused until {until}: the day’s budget is reached ({pct}%). Try again then, or raise the budget in Settings › Accounts and harnesses."
        ),
    }
}

/// A ticket, or a new agent, of the project does not start while every account it may go to is at
/// its usage limit (`Core::project_limit`: the one the project prefers, else any active one): one
/// that is free takes it, as the scheduler has it. Asked for by hand, it is not held by « Pause
/// au-delà du quota » nor by the day's budget, which hold back the autopilot alone. The refusal says
/// why, and until when.
fn not_held(core: &Core, project_id: &str, engine: EngineId) -> Result<(), ToolError> {
    match core.project_limit(project_id, engine) {
        Some(held) => Err(ToolError::Refused(why(core, &held))),
        None => Ok(()),
    }
}

/// A message to an agent does not go out while the agent's own account is at its usage limit
/// (`Core::account_limit`; « Pause au-delà du quota » holds back the autopilot alone). An agent on another account is not
/// held by it. The refusal says why, until when, and which account when there are several.
pub(super) fn account_not_held(core: &Core, agent: &resolve::AgentRef) -> Result<(), ToolError> {
    let Some(account) = core
        .agent(&agent.id)
        .ok()
        .map(|h| h.lock().meta.account.clone())
    else {
        return Ok(());
    };
    let Some(held) = core.account_limit(&account) else {
        return Ok(());
    };
    let mut refusal = why(core, &held);
    let settings = core.settings.read().clone();
    if settings.accounts.len() > 1 {
        let (name, account) = (
            &agent.name,
            accounts::name_in(i18n::ui(), &accounts::get(&settings, &account)),
        );
        refusal.push(' ');
        refusal.push_str(&tr!(
            "C’est le compte « {account} » de l’agent {name} ; un agent d’un autre compte peut encore recevoir un message.",
            "The agent {name} is on the “{account}” account; an agent on another account can still take a message."
        ));
    }
    Err(ToolError::Refused(refusal))
}

// ---------- tickets ----------

/// `create_ticket`: a ticket « À faire » at the end of the project's column.
pub(super) async fn create_ticket(
    core: &Arc<Core>,
    caller: &Caller,
    a: CreateTicketArgs,
) -> Result<String, ToolError> {
    let project = resolve::project(core, caller, &a.project)?;
    may_write_in(core, caller, &project.id)?;
    // The copies of the drafts the core does not move into the ticket go once the call is over.
    let mut drafted = Drafted::new(core);
    // The harness it is set on (ESC-13), one the project may use; the model and the effort fit the harness that will
    // carry them (ESC-248).
    let harness = harness_setting(core, &project, a.harness.as_deref())?;
    let account = account_setting(core, a.account.as_deref());
    let on = carrier_on(core, &project, None, account.as_deref(), harness);
    let (model, effort) = model_and_effort(core, &on, a.model.as_deref(), a.effort.as_deref())?;
    judge_choice(
        core,
        &project.id,
        &on,
        harness.is_some() || account.as_deref().is_some_and(|a| !a.is_empty()),
        model.as_deref(),
        effort.as_deref(),
    )?;
    let draft = TicketDraft {
        title: title(&a.title)?,
        description: described(core, caller, a.description.as_deref().unwrap_or_default())?,
        criteria: criteria(a.criteria.as_deref().unwrap_or_default())?,
        // The default number of loops, as the window's form starts with.
        max_loops: 0,
        after: after_ids(
            core,
            caller,
            &project,
            a.after.as_deref().unwrap_or_default(),
        )?,
        // Its own branch: the tools do not name an existing one.
        branch: String::new(),
        // Its own target (ESC-552): the board's when left out.
        target: a.target.clone(),
        // Last: files named by a path are read only once the rest is checked.
        images: match a.images {
            Some(list) => Some(images::drafts(core, caller, list, 0).await?),
            None => None,
        },
        // Then the other files, copied into the drafts as the form copies them.
        files: match a.files {
            Some(list) if !list.is_empty() => {
                Some(files::drafts(core, caller, list, 0, &mut drafted).await?)
            }
            _ => None,
        },
        // Left out or auto: the project's.
        engine: harness,
        account,
        model,
        effort,
        shared: a.shared,
        team_local: None,
        pages: None,
        decisions: None,
        scheduled: None,
    };
    // The team's Overseer's (OE-3): marked « créé par l'Overseer d'équipe », written under its lease. The Kanban's
    // reading waits until it is marked.
    let overseer = core.team_overseer_calls(caller);
    let _board = if overseer {
        Some(crate::teamboard::board_lock().await)
    } else {
        None
    };
    let made = core
        .ticket_create(&project.id, draft)
        .await
        .map_err(failure)?;
    let made = if overseer {
        core.edit_ticket(&made.id, |t| {
            if let Some(tt) = t.team.as_mut() {
                tt.by_overseer = true;
            }
            Ok(t.clone())
        })
        .unwrap_or(made)
    } else {
        made
    };
    json(&ticket_view(core, &made))
}

/// `update_ticket`: the fields given replace the ticket's; the others stay. Its images are added to
/// (`addImages`) or taken from (`removeImages`), the ones not named kept.
pub(super) async fn update_ticket(
    core: &Arc<Core>,
    caller: &Caller,
    a: UpdateTicketArgs,
) -> Result<String, ToolError> {
    let t = resolve::ticket(core, caller, &a.ticket)?;
    may_write_in(core, caller, &t.project_id)?;
    // The team's Overseer never touches what a member holds (OE-3, §5.1).
    core.overseers_bound(caller, &t)?;
    // An empty list is none given.
    let (add, remove) = (
        a.add_images.unwrap_or_default(),
        a.remove_images.unwrap_or_default(),
    );
    let (add_files, remove_files) = (
        a.add_files.unwrap_or_default(),
        a.remove_files.unwrap_or_default(),
    );
    if a.title.is_none()
        && a.description.is_none()
        && a.criteria.is_none()
        && a.after.is_none()
        && add.is_empty()
        && remove.is_empty()
        && add_files.is_empty()
        && remove_files.is_empty()
        && a.harness.is_none()
        && a.account.is_none()
        && a.model.is_none()
        && a.effort.is_none()
        && a.shared.is_none()
        && a.target.is_none()
    {
        return Err(ToolError::Failed(tr!(
            "Rien à modifier : donne au moins un des champs title, description, criteria, after, addImages, removeImages, addFiles, removeFiles, harness, account, model, effort, shared ou target.",
            "Nothing to change: give at least one of the fields title, description, criteria, after, addImages, removeImages, addFiles, removeFiles, harness, account, model, effort, shared or target."
        )));
    }
    // Shared or no longer, and nothing else (ESC-190): in any column.
    let only_shared = a.title.is_none()
        && a.description.is_none()
        && a.criteria.is_none()
        && a.after.is_none()
        && add.is_empty()
        && remove.is_empty()
        && add_files.is_empty()
        && remove_files.is_empty()
        && a.harness.is_none()
        && a.account.is_none()
        && a.model.is_none()
        && a.effort.is_none()
        && a.target.is_none();
    // Its target alone (ESC-552): in any column but « Terminé », as « Choisir la cible de ce ticket »,
    // the branch checked at once.
    let only_target = a.title.is_none()
        && a.description.is_none()
        && a.criteria.is_none()
        && a.after.is_none()
        && add.is_empty()
        && remove.is_empty()
        && add_files.is_empty()
        && remove_files.is_empty()
        && a.account.is_none()
        && a.model.is_none()
        && a.effort.is_none()
        && a.shared.is_none();
    if let (true, Some(target)) = (only_target, a.target.as_deref()) {
        let updated = core
            .ticket_set_target(&t.id, target)
            .await
            .map_err(refusal)?;
        return json(&ticket_view(core, &updated));
    }
    if let (true, Some(on)) = (only_shared, a.shared) {
        let (c, id) = (core.clone(), t.id.clone());
        let updated = tokio::task::spawn_blocking(move || c.ticket_share(&id, on))
            .await
            .map_err(|e| failure(e.into()))?
            .map_err(refusal)?;
        return json(&ticket_view(core, &updated));
    }
    let project = project_of(core, &t.project_id)?;
    // The words of the ticket changed (not its dependencies alone): the description ends with who
    // changed them, in the place of the line that was there (« Créé par… », or an earlier edit's).
    let edited = a.title.is_some() || a.description.is_some() || a.criteria.is_some();
    // A description given back as `get_ticket` answered it ends with that line too: it goes, and
    // the limit counts what is left.
    let written = match &a.description {
        Some(new) => description(without_origin(new))?,
        None if edited => without_origin(&t.description).to_string(),
        None => t.description.clone(),
    };
    let harness = harness_setting(core, &project, a.harness.as_deref())?;
    let account = account_setting(core, a.account.as_deref());
    let on = carrier_on(core, &project, Some(&t), account.as_deref(), harness);
    let (model, effort) = model_and_effort(core, &on, a.model.as_deref(), a.effort.as_deref())?;
    judge_choice(
        core,
        &project.id,
        &on,
        harness.is_some() || account.as_deref().is_some_and(|a| !a.is_empty()),
        model.as_deref(),
        effort.as_deref(),
    )?;
    // Moved to another harness: its model and its effort, of the one it leaves, go back to auto unless given.
    let (model, effort) = moved_on(core, &t, harness, model, effort);
    let mut draft = TicketDraft {
        title: match &a.title {
            Some(new) => title(new)?,
            None => t.title.clone(),
        },
        description: if edited {
            let origin = activity::caller_name(core, Some(caller));
            with_origin(&written, &changed_by(i18n::ui(), &origin))
        } else {
            written
        },
        criteria: match &a.criteria {
            Some(new) => criteria(new)?,
            None => t.criteria.iter().map(|c| c.text.clone()).collect(),
        },
        max_loops: t.max_loops,
        after: match &a.after {
            Some(new) => after_ids(core, caller, &project, new)?,
            None => t.after.clone(),
        },
        // Not the tools' to change: the ticket keeps the branch the window gave it.
        branch: t.branch.clone(),
        target: a.target.clone(),
        // Its images and its files stay as they are unless a list is built below.
        images: None,
        files: None,
        // Left out: the ticket keeps its harness; an account of the one it leaves goes back to auto (the core).
        engine: harness,
        account,
        model,
        effort,
        shared: a.shared,
        team_local: None,
        pages: None,
        decisions: None,
        scheduled: None,
    };
    let (images_given, files_given) = (
        !add.is_empty() || !remove.is_empty(),
        !add_files.is_empty() || !remove_files.is_empty(),
    );
    // The core refuses a ticket that has started too, but only once the files are read: said first,
    // as the core says it, before a file or a reference is looked at.
    if (images_given || files_given) && t.column != Column::Todo {
        return Err(refusal(only_todo_is_edited()));
    }
    if images_given {
        draft.images = Some(images::amended(core, caller, &t, add, &remove).await?);
    }
    // The copies of the drafts the core does not move into the ticket go once the call is over.
    let mut drafted = Drafted::new(core);
    if files_given {
        draft.files =
            Some(files::amended(core, caller, &t, add_files, &remove_files, &mut drafted).await?);
    }
    // It writes and removes the images' files: off the async workers, as the window's command does.
    let (c, id) = (core.clone(), t.id.clone());
    let updated = tokio::task::spawn_blocking(move || c.ticket_update(&id, draft))
        .await
        .map_err(|e| failure(e.into()))?
        .map_err(refusal)?;
    json(&ticket_view(core, &updated))
}

/// `move_ticket`: the ticket's place in « À faire »; answers the column's keys in their order.
pub(super) fn move_ticket(
    core: &Arc<Core>,
    caller: &Caller,
    a: MoveTicketArgs,
) -> Result<String, ToolError> {
    let t = resolve::ticket(core, caller, &a.ticket)?;
    may_write_in(core, caller, &t.project_id)?;
    // The team's Overseer never touches what a member holds (OE-3, §5.1).
    core.overseers_bound(caller, &t)?;
    let before = a.before.as_deref().map(str::trim).filter(|b| !b.is_empty());
    let target;
    let to = match (a.position, before) {
        (PositionArg::Top, None) => MoveTo::Top,
        (PositionArg::Bottom, None) => MoveTo::Bottom,
        (PositionArg::Before, Some(asked)) => {
            let project = project_of(core, &t.project_id)?;
            target = resolve::ticket_in(core, caller, asked, Some(&project))?.id;
            MoveTo::Before(&target)
        }
        (PositionArg::Before, None) => {
            return Err(ToolError::Failed(tr!(
                "Avec la position « before », donne aussi le ticket devant lequel placer celui-ci (argument before).",
                "With the position “before”, also give the ticket to put this one before (argument before)."
            )))
        }
        (_, Some(_)) => {
            return Err(ToolError::Failed(tr!(
                "L’argument before ne va qu’avec la position « before ».",
                "The argument before only goes with the position “before”."
            )))
        }
    };
    core.ticket_move(&t.id, to).map_err(refusal)?;
    json(&json!({ "ticket": t.key, "todo": todo_keys(core, &t.project_id) }))
}

/// How long `start_ticket` waits for the board to take the ticket up before it answers.
const START_WAIT: std::time::Duration = std::time::Duration::from_secs(15);

/// `start_ticket`: the window's « Lancer ». Refused where the window would not offer it, or ask
/// the user first.
pub(super) async fn start_ticket(
    core: &Arc<Core>,
    caller: &Caller,
    a: StartTicketArgs,
) -> Result<String, ToolError> {
    let t = resolve::ticket(core, caller, &a.ticket)?;
    may_write_in(core, caller, &t.project_id)?;
    // Another one's shared ticket is started by hand alone (ESC-190, choice 130).
    if let Some(why) = crate::sharing::start_refusal(i18n::ui(), &t) {
        return Err(ToolError::Refused(why));
    }
    // A ticket of the team a teammate holds (TS-6): refused with their name; else the start goes through the claim.
    if let Some(why) = crate::teamboard::start_refusal(&t) {
        return Err(ToolError::Refused(why));
    }
    // A member's own Overseer starts its member's tickets alone (OE-6, §7.3).
    core.overseers_bound(caller, &t)?;
    // Before anything: a model or an effort that does not fit starts nothing, writes nothing.
    let project = project_of(core, &t.project_id)?;
    let harness = harness_setting(core, &project, a.harness.as_deref())?;
    let account = account_setting(core, a.account.as_deref());
    let on = carrier_on(core, &project, Some(&t), account.as_deref(), harness);
    let (model, effort) = model_and_effort(core, &on, a.model.as_deref(), a.effort.as_deref())?;
    judge_choice(
        core,
        &project.id,
        &on,
        harness.is_some() || account.as_deref().is_some_and(|a| !a.is_empty()),
        model.as_deref(),
        effort.as_deref(),
    )?;
    let (model, effort) = moved_on(core, &t, harness, model, effort);
    // The ticket as it will start: on the harness chosen, if one is.
    let chosen = Ticket {
        engine: harness.unwrap_or(t.engine),
        ..t.clone()
    };
    // A ticket that left « À faire » is told so by the core.
    if t.column == Column::Todo {
        let project = project_of(core, &t.project_id)?;
        let engine = core.ticket_engine(&chosen);
        // Its harness off for the project (ESC-404): no tool turns it on, the user does.
        if let Some(why) = core.harness_refusal(engine, &project.id) {
            return Err(ToolError::Refused(why));
        }
        // The mode its harness would run its agent in, judged (SEC-09, ESC-489): the board's, else a new agent's. Its
        // start judges it again, as it is then.
        let mode = match project.board.mode.trim() {
            "" => {
                // The default mode imposed when one is (its team's for a project of a team, ESC-497).
                let chosen = core.settings.read().agent_mode.clone();
                let agent_mode = core.locks_for(&project.id).default_mode(&chosen);
                crate::accounts::defaults_with(None, engine, &agent_mode).mode
            }
            m => m.to_string(),
        };
        // The policies of the device and of the project's team judge that mode too (TS-11, ESC-497).
        if let Err(e) = core.judge_mode(&project.id, crate::engine::by_id(engine), &mode) {
            return Err(ToolError::Refused(e.to_string()));
        }
        // Set on an account (by this call or before), it waits for that one alone (ESC-153). One of the harness it
        // leaves goes back to auto.
        let same_harness = !t.account.is_empty()
            && accounts::find(&core.settings.read(), &t.account)
                .is_some_and(|x| x.engine == engine);
        let kept = if same_harness {
            t.account.clone()
        } else {
            String::new()
        };
        let pinned = Ticket {
            account: account.clone().unwrap_or(kept),
            ..chosen.clone()
        };
        match core.pinned(&project, &pinned, engine) {
            Some(id) => {
                if let Some(held) = core.account_limit(&id) {
                    return Err(ToolError::Refused(why(core, &held)));
                }
            }
            None => not_held(core, &t.project_id, engine)?,
        }
        let issue = core.board_issues.lock().get(&project.id).cloned();
        if let Some(issue) = issue {
            return Err(ToolError::Refused(tr!(
                "Le Kanban du projet {project} ne démarre rien pour l’instant : {issue}",
                "The project {project}’s board starts nothing for now: {issue}",
                project = project.name
            )));
        }
        let all = core.tickets.read().clone();
        let max = core.board_within(&project).max_parallel;
        let busy = all
            .iter()
            .filter(|x| {
                x.project_id == project.id && x.column == Column::Doing && x.blocked.is_none()
            })
            .count();
        if busy >= max as usize {
            return Err(ToolError::Refused(tr!(
                "Le maximum de tickets en parallèle du projet {project} est atteint ({max}, réglage « En parallèle » du Kanban) : réessaie quand l’un d’eux est fini.",
                "The most tickets in parallel for the project {project} is reached ({max}, the Kanban’s “In parallel” setting): try again when one is done.",
                project = project.name
            )));
        }
        let awaited: Vec<&str> = t
            .after
            .iter()
            .filter_map(|id| all.iter().find(|x| x.id == *id))
            .filter(|x| x.project_id == project.id && x.column != Column::Done)
            .map(|x| x.key.as_str())
            .collect();
        if !awaited.is_empty() {
            return Err(ToolError::Refused(tr!(
                "{key} vient après des tickets qui ne sont pas terminés : {awaited}. Le pilote auto le démarre quand ils le sont ; pour le lancer avant, retire ces dépendances avec update_ticket.",
                "{key} comes after tickets that are not done yet: {awaited}. The autopilot starts it once they are; to launch it sooner, take these dependencies off with update_ticket.",
                key = t.key,
                awaited = awaited.join(", ")
            )));
        }
    }
    // Told with `create_agent`'s: one at a time, so the two never make a folder each for a caller.
    let folder = if t.column == Column::Todo {
        let _one = core.mcp.acting.lock().await;
        let filed = core
            .auto_folder(&t.project_id, caller, a.folder.as_deref())
            .map_err(failure)?;
        let folder = filed.as_ref().map(|(id, _)| id.clone());
        let made_folder = filed.filter(|(_, made)| *made).map(|(id, _)| id);
        let before = t.folder.clone();
        let started = core
            .edit_ticket(&t.id, |x| {
                x.folder = folder.clone();
                Ok(())
            })
            .and_then(|_| core.ticket_start_as(&t.id, harness, account, model, effort));
        // Refused: the ticket keeps its folder, and none is left made for it.
        if let Err(e) = started {
            let _ = core.edit_ticket(&t.id, |x| {
                x.folder = before;
                Ok(())
            });
            if let Some(id) = &made_folder {
                let _ = core.folder_delete(&t.project_id, id);
            }
            return Err(refusal(e));
        }
        folder
    } else {
        core.ticket_start_as(&t.id, harness, account, model, effort)
            .map_err(refusal)?;
        None
    };
    // The pass of the board that takes it up may meet what the checks above did not (a usage
    // limit hit meanwhile): the answer says it, rather than `starting` for a ticket that stays.
    // Behind a launch under way it may not have come to it yet: queued, it goes in its turn.
    if let Err(why) = core.wait_started(&t.id, START_WAIT).await {
        return Err(ToolError::Refused(core.refusal_text(&why)));
    }
    // What its agent goes with: its ticket's own, else its Kanban's, else its account's.
    let started = core.ticket(&t.id).unwrap_or(t);
    let project = project_of(core, &started.project_id)?;
    let engine = started.engine.unwrap_or(project.engine());
    // Its mode is not said: the rule of `auto` matters not here.
    let defaults = core.new_agent_defaults(&project.id, engine);
    let (model, effort, _) = ticket_agent_options(&started, &project.board, &defaults, &|_| true);
    // The model its harness runs it on (a harness other than Claude Code: its own, by default).
    let model = core.model_for(engine, model);
    let mut answer = json!({
        "key": started.key,
        "starting": true,
        "harness": harness_word(started.engine),
        "engine": engine,
        "model": model,
    });
    answer["folder"] = json!(folder.and_then(|id| {
        let p = core.project(&started.project_id).ok()?;
        p.agent_folders
            .iter()
            .find(|f| f.id == id)
            .map(FolderRef::of)
    }));
    // A model that takes no effort (Haiku) goes without one: none is said.
    if crate::engine::by_id(engine).supports_effort(&model) {
        answer["effort"] = json!(effort);
    }
    json(&answer)
}

/// The model and the effort of a ticket moved to another harness (ESC-13): those given, else auto, as its account
/// goes back to auto (`Core::ticket_update`): a model of the harness it leaves is not one of the other's. Not moved:
/// as given.
fn moved_on(
    core: &Core,
    t: &Ticket,
    harness: Option<Option<EngineId>>,
    model: Option<String>,
    effort: Option<String>,
) -> (Option<String>, Option<String>) {
    let Some(chosen) = harness else {
        return (model, effort);
    };
    let now = core.ticket_engine(t);
    let then = core.ticket_engine(&Ticket {
        engine: chosen,
        ..t.clone()
    });
    if now == then {
        return (model, effort);
    }
    (
        model.or_else(|| Some(String::new())),
        effort.or_else(|| Some(String::new())),
    )
}

/// The harness, the model and the effort a tool chooses for a ticket or an agent of the project `project_id` (ESC-38),
/// judged by the policies of the device (a managed device's included) and of the project's team as the window's are
/// judged when its agent starts (TS-11, TS-12, TS-15, ESC-520): refused before anything is written, with who imposes it,
/// the key that refused it said to the audit of the project's team (AU-4), never what was asked. The harness `on`
/// carries them is judged when the call chooses it (`harness`, or an account of it); a model or an effort when one is
/// given (auto, empty, is the default, judged at the start).
fn judge_choice(
    core: &Core,
    project_id: &str,
    on: &Carrier,
    chosen: bool,
    model: Option<&str>,
    effort: Option<&str>,
) -> Result<(), ToolError> {
    let locks = core.locks_for(project_id);
    let engine = on.engine.as_str();
    let judged = if chosen {
        locks
            .check_engine(engine)
            .map_err(|e| (crate::locks::HARNESSES, e))
    } else {
        Ok(())
    }
    .and_then(|()| match model.filter(|m| !m.is_empty()) {
        Some(m) => locks
            .check_model(engine, m)
            .map_err(|e| (crate::locks::MODELS, e)),
        None => Ok(()),
    })
    .and_then(|()| match effort.filter(|e| !e.is_empty()) {
        Some(e) => locks
            .check_effort(e)
            .map_err(|e| (crate::locks::MAX_EFFORT, e)),
        None => Ok(()),
    });
    judged.map_err(|(key, e)| {
        core.audit_project(project_id, crate::teamaudit::lock_refused(&[key], "mcp"));
        ToolError::Refused(format!("{e:#}"))
    })
}

// ---------- the Kanban's settings ----------

/// The efforts Claude Code takes (`--effort`).
const EFFORTS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];
/// The modes a Kanban may be set to here: `bypassPermissions` is the user's to choose, in the
/// window (`mode_setting`).
const MODES: [&str; 4] = ["auto", "default", "plan", "acceptEdits"];
/// The most branches an error lists: a repository may have hundreds.
const BRANCHES_LISTED: usize = 20;

/// A model given for a Kanban's agents or a ticket's: `None` when left out, an empty one when it
/// goes back to the default, else one the app offers (`model`).
fn model_setting(
    core: &Core,
    on: &Carrier,
    asked: Option<&str>,
) -> Result<Option<String>, ToolError> {
    asked
        .map(|m| model(core, on, Some(m)).map(Option::unwrap_or_default))
        .transpose()
}

/// The model and the effort a tool sets, each checked against the harness that carries them.
pub(super) fn model_and_effort(
    core: &Core,
    on: &Carrier,
    model: Option<&str>,
    effort: Option<&str>,
) -> Result<(Option<String>, Option<String>), ToolError> {
    let model = model_setting(core, on, auto_off(model))?;
    check_effort(core, on, model.as_deref(), auto_off(effort))?;
    let effort = effort_setting(i18n::ui(), auto_off(effort))?;
    Ok((model, effort))
}

/// `auto` (in any case) as a ticket's account, model or effort has it: empty, its default.
fn auto_off(asked: Option<&str>) -> Option<&str> {
    asked.map(|v| {
        if v.trim().eq_ignore_ascii_case("auto") {
            ""
        } else {
            v
        }
    })
}

/// The account a tool names for a ticket (ESC-153): `None` when left out, an empty one for
/// `auto`, else the id of the account of that name (in any case) or of that id; one there is no
/// account of is given as it is, for the core to refuse it, saying so.
pub(super) fn account_setting(core: &Core, asked: Option<&str>) -> Option<String> {
    let asked = auto_off(asked)?.trim();
    let settings = core.settings.read();
    let named = |a: &&crate::model::Account| {
        a.id == asked
            || a.name.trim().eq_ignore_ascii_case(asked)
            || accounts::name_in(i18n::ui(), a).eq_ignore_ascii_case(asked)
    };
    Some(
        settings
            .accounts
            .iter()
            .find(named)
            .map_or_else(|| asked.to_string(), |a| a.id.clone()),
    )
}

/// An effort given for a Kanban's agents or a ticket's: `None` when left out, an empty one when it
/// goes back to the default, else one of `EFFORTS` (in any case).
fn effort_setting(lang: i18n::Lang, asked: Option<&str>) -> Result<Option<String>, ToolError> {
    let Some(asked) = asked.map(str::trim) else {
        return Ok(None);
    };
    if asked.is_empty() {
        return Ok(Some(String::new()));
    }
    match EFFORTS.iter().find(|e| e.eq_ignore_ascii_case(asked)) {
        Some(effort) => Ok(Some(effort.to_string())),
        None => Err(ToolError::Failed(tr_in!(
            lang,
            "Effort « {asked} » inconnu. Efforts : {choices}.",
            "Unknown effort “{asked}”. Efforts: {choices}.",
            choices = EFFORTS.join(", ")
        ))),
    }
}

/// A mode given for a Kanban's agents: `None` when left out, an empty one when it goes back to the
/// default, else one of `MODES`. `bypassPermissions` (no permission request at all) is the user's
/// decision, taken in the window: refused, unless `current`, the Kanban's own, already is it.
fn mode_setting(
    lang: i18n::Lang,
    current: &str,
    asked: Option<&str>,
) -> Result<Option<String>, ToolError> {
    let Some(asked) = asked.map(str::trim) else {
        return Ok(None);
    };
    if asked.is_empty() {
        return Ok(Some(String::new()));
    }
    if asked.eq_ignore_ascii_case("bypassPermissions") {
        if current == "bypassPermissions" {
            return Ok(Some(current.to_string()));
        }
        return Err(ToolError::Refused(tr_in!(
            lang,
            "Lancer des agents sans aucune demande de permission est une décision de l’utilisateur : le mode bypassPermissions se règle dans la fenêtre (Réglages › Kanban).",
            "Running agents with no permission request at all is the user’s decision: set the mode bypassPermissions in the window (Settings › Kanban)."
        )));
    }
    match MODES.iter().find(|m| m.eq_ignore_ascii_case(asked)) {
        Some(mode) => Ok(Some(mode.to_string())),
        None => Err(ToolError::Failed(tr_in!(
            lang,
            "Mode « {asked} » inconnu. Modes : {choices}.",
            "Unknown mode “{asked}”. Modes: {choices}.",
            choices = MODES.join(", ")
        ))),
    }
}

/// A target branch given for a Kanban: `None` when left out or when it leaves the Kanban's as it
/// is, else one of the project's local `branches`, trimmed. It leaves it as it is when it is the
/// Kanban's own (`kept`, even a branch deleted since, or none) or what `get_board` shows while the
/// Kanban has none (`current`, the branch the project is on): giving back what `get_board` said
/// is no change, nor a refusal.
fn target_setting(
    lang: i18n::Lang,
    kept: &str,
    current: &str,
    branches: &[String],
    asked: Option<&str>,
) -> Result<Option<String>, ToolError> {
    let Some(asked) = asked.map(str::trim) else {
        return Ok(None);
    };
    if asked == kept || (kept.is_empty() && asked == current) {
        return Ok(None);
    }
    if asked.is_empty() {
        return Err(ToolError::Failed(tr_in!(
            lang,
            "La branche cible ne peut pas être vide : donne une branche locale du projet, ou laisse target de côté pour garder l’actuelle.",
            "The target branch cannot be empty: give a local branch of the project, or leave target out to keep the current one."
        )));
    }
    if branches.iter().any(|b| b == asked) {
        return Ok(Some(asked.to_string()));
    }
    let listed = branches
        .iter()
        .take(BRANCHES_LISTED)
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(", ");
    let choices = match branches.len() {
        n if n > BRANCHES_LISTED => {
            tr_in!(
                lang,
                "{listed}, … ({n} au total)",
                "{listed}, … ({n} in all)"
            )
        }
        _ => listed,
    };
    Err(ToolError::Failed(tr_in!(
        lang,
        "« {asked} » n’est pas une branche locale du projet. Branches : {choices}.",
        "“{asked}” is not a local branch of the project. Branches: {choices}."
    )))
}

/// The Kanban settings `a` asks for, over `board`: only the fields given change. Checked as the
/// window's form is (the model through `model_setting`, given as `model`: empty is the app's), and
/// what is the user's alone stays so (`mode_setting`, and tests first, which needs a test command
/// the server does not set). `branches` are the project's local ones and `current` the one it is on
/// (empty on a detached HEAD): git is read only for a target that is not the Kanban's (`set_board`).
/// Nothing is returned for a change when one field is refused.
pub(super) fn board_change(
    lang: i18n::Lang,
    board: &BoardSettings,
    branches: &[String],
    current: &str,
    a: &SetBoardArgs,
    model: Option<String>,
) -> Result<BoardSettings, ToolError> {
    let nothing = a.action.is_none()
        && a.target.is_none()
        && a.strategy.is_none()
        && a.draft.is_none()
        && a.cleanup.is_none()
        && a.conventional.is_none()
        && a.conflict.is_none()
        && a.max_parallel.is_none()
        && a.autopilot.is_none()
        && model.is_none()
        && a.effort.is_none()
        && a.mode.is_none()
        && a.tests_first.is_none();
    if nothing {
        return Err(ToolError::Failed(tr_in!(
            lang,
            "Donne au moins un réglage à changer : action, target, strategy, draft, cleanup, conventional, conflict, maxParallel, autopilot, model, effort, mode ou testsFirst.",
            "Give at least one setting to change: action, target, strategy, draft, cleanup, conventional, conflict, maxParallel, autopilot, model, effort, mode or testsFirst."
        )));
    }
    let effort = effort_setting(lang, a.effort.as_deref())?;
    let mode = mode_setting(lang, &board.mode, a.mode.as_deref())?;
    let target = target_setting(lang, &board.target, current, branches, a.target.as_deref())?;
    // Only turning it on needs a command: one already on (the window shows it off with no command,
    // as `get_board` does) is taken as it is.
    if a.tests_first == Some(true) && !board.tests_first && board.test_command.trim().is_empty() {
        return Err(ToolError::Refused(tr_in!(
            lang,
            "Le Kanban n’a pas de commande de test, et le serveur n’en lance aucune : règle-la dans la fenêtre (Réglages › Kanban), puis active « Relancer les tests avant ».",
            "The Kanban has no test command, and the server runs none: set it in the window (Settings › Kanban), then turn on “Re-run the tests first”."
        )));
    }
    let mut s = board.clone();
    if let Some(action) = a.action {
        s.action = action.name().into();
    }
    if let Some(target) = target {
        s.target = target;
    }
    if let Some(strategy) = a.strategy {
        s.strategy = strategy.name().into();
    }
    if let Some(conflict) = a.conflict {
        s.conflict = conflict.name().into();
    }
    s.draft = a.draft.unwrap_or(s.draft);
    s.cleanup = a.cleanup.unwrap_or(s.cleanup);
    s.conventional = a.conventional.unwrap_or(s.conventional);
    s.max_parallel = a.max_parallel.unwrap_or(s.max_parallel);
    s.autopilot = a.autopilot.unwrap_or(s.autopilot);
    // Asked as `get_board` shows it: left as it is.
    if let Some(on) = a.tests_first.filter(|on| *on != board.tests_first_on()) {
        s.tests_first = on;
    }
    if let Some(model) = model {
        s.model = model;
    }
    if let Some(effort) = effort {
        s.effort = effort;
    }
    if let Some(mode) = mode {
        s.mode = mode;
    }
    Ok(s)
}

/// What `after` changes of `before`, as the activity log says it: each setting `set_board` sets that
/// has changed, « name: before → after », in the order of the tool's arguments; else that nothing
/// did. A model, an effort or a mode left empty is the app's (« (défaut) »), a target left empty
/// is none. Tests first is the one `get_board` shows: on only with a test command to run.
pub(super) fn board_changes(
    lang: i18n::Lang,
    before: &BoardSettings,
    after: &BoardSettings,
) -> String {
    let default = tr_in!(lang, "(défaut)", "(default)");
    let none = tr_in!(lang, "(aucune)", "(none)");
    let said = |value: &str, empty: &str| match value {
        "" => empty.to_string(),
        value => value.to_string(),
    };
    let on = |b: &BoardSettings| b.tests_first_on().to_string();
    let rows = [
        ("action", before.action.clone(), after.action.clone()),
        (
            "target",
            said(&before.target, &none),
            said(&after.target, &none),
        ),
        ("strategy", before.strategy.clone(), after.strategy.clone()),
        ("draft", before.draft.to_string(), after.draft.to_string()),
        (
            "cleanup",
            before.cleanup.to_string(),
            after.cleanup.to_string(),
        ),
        (
            "conventional",
            before.conventional.to_string(),
            after.conventional.to_string(),
        ),
        ("conflict", before.conflict.clone(), after.conflict.clone()),
        (
            "maxParallel",
            before.max_parallel.to_string(),
            after.max_parallel.to_string(),
        ),
        (
            "autopilot",
            before.autopilot.to_string(),
            after.autopilot.to_string(),
        ),
        (
            "model",
            said(&before.model, &default),
            said(&after.model, &default),
        ),
        (
            "effort",
            said(&before.effort, &default),
            said(&after.effort, &default),
        ),
        (
            "mode",
            said(&before.mode, &default),
            said(&after.mode, &default),
        ),
        ("testsFirst", on(before), on(after)),
    ];
    let changed: Vec<String> = rows
        .into_iter()
        .filter(|(_, from, to)| from != to)
        .map(|(name, from, to)| format!("{name}: {from} → {to}"))
        .collect();
    if changed.is_empty() {
        return tr_in!(
            lang,
            "Aucun changement : le Kanban était déjà réglé ainsi.",
            "No change: the Kanban was already set so."
        );
    }
    changed.join(" · ")
}

/// `set_board`: the window's Settings › Kanban, through the same function of the core (the window
/// is told, the board saved and scheduled again). Answers the settings as `get_board` does, and
/// what changed, for the activity log (`board_changes`).
pub(super) async fn set_board(
    core: &Arc<Core>,
    caller: &Caller,
    a: SetBoardArgs,
) -> Result<(String, String), ToolError> {
    let project = resolve::project(core, caller, &a.project)?;
    may_act_on(core, caller, &project.id)?;
    // Its lead alone, among the agents (ESC-934): what the next agents of the project may do is the user's to set.
    may_steer(core, caller, &project.id)?;
    let on = carrier(core, &project, None, None);
    let model = model_setting(core, &on, a.model.as_deref())?;
    check_effort(core, &on, model.as_deref(), a.effort.as_deref())?;
    // Git is read only for a target that is not the Kanban's own: giving that one back needs no
    // repository at all.
    let kept = core.project(&project.id).map_err(failure)?.board.target;
    let (branches, current) = match a.target.as_deref().map(str::trim) {
        Some(asked) if asked != kept => (
            git::branches(&project.path).await.map_err(failure)?,
            git::head_branch(&project.path).await,
        ),
        _ => (Vec::new(), String::new()),
    };
    // The Kanban as it is now: what the window changed meanwhile is not written over.
    let board = core.project(&project.id).map_err(failure)?.board;
    // Within its bound (ESC-620): 16 on a desktop, 64 on a server, under a ceiling imposed.
    if let Some(n) = a.max_parallel {
        core.check_parallel(&project.id, n)
            .map_err(|e| ToolError::Failed(format!("{e:#}")))?;
    }
    let changed = board_change(i18n::ui(), &board, &branches, &current, &a, model)?;
    let saved = core.board_set(&project.id, changed).map_err(failure)?;
    let changes = board_changes(i18n::ui(), &board, &saved.board);
    Ok((json(&board_view(core, &saved).await)?, changes))
}

// ---------- the board's flow ----------

/// An agent does not act on its own ticket: the one it works on (its ticket names it, or its own
/// record names the ticket). `why` says it, in the words of the tool.
pub(super) fn not_own_ticket(
    core: &Core,
    caller: &Caller,
    t: &Ticket,
    why: String,
) -> Result<(), ToolError> {
    let Caller::Agent(id) = caller else {
        return Ok(());
    };
    let own = t.agent_id.as_deref() == Some(id.as_str())
        || core
            .agent(id)
            .is_ok_and(|h| h.lock().meta.ticket_id.as_deref() == Some(t.id.as_str()));
    if own {
        return Err(ToolError::Refused(why));
    }
    Ok(())
}

/// What an agent is told when it acts on its own ticket with a tool of the flow that is neither the
/// approval nor the sending back.
fn own_ticket_with_this_tool() -> String {
    tr!(
        "Un agent n’agit pas sur son propre ticket avec cet outil : c’est à l’utilisateur ou à un autre client de le faire.",
        "An agent does not act on its own ticket with this tool: the user or another client does."
    )
}

/// The ticket's agent, unless it is gone or archived: the one a message of the flow reaches.
fn live_agent_of(core: &Core, t: &Ticket) -> Option<resolve::AgentRef> {
    let h = core.agent(t.agent_id.as_deref()?).ok()?;
    let rt = h.lock();
    (!rt.meta.archived).then(|| resolve::AgentRef::of(&rt.meta))
}

/// The agent is at work: the core refuses first, in the window's words, held account or not.
fn at_work(core: &Core, agent: &resolve::AgentRef) -> bool {
    core.agent(&agent.id)
        .is_ok_and(|h| h.lock().meta.status.is_active())
}

/// The error of a call of the core that ends by sending the ticket's agent a message
/// (`Core::send_or_block`): the ticket moves first (sent back, unblocked, handed over), then is
/// blocked with the reason when the message fails. Once it differs from `before` in its column or
/// its block, the call is told as taken into account; else it is the refusal it looks like.
fn unsent(core: &Core, before: &Ticket, e: anyhow::Error) -> ToolError {
    let moved = core
        .ticket(&before.id)
        .is_ok_and(|now| now.column != before.column || now.blocked != before.blocked);
    if !moved {
        return refusal(e);
    }
    // (The error's own full stop is the sentence's.)
    let (key, e) = (&before.key, format!("{e:#}"));
    let e = e.trim_end().trim_end_matches('.');
    ToolError::Failed(tr!(
        "{key} a été pris en compte, mais son agent n’a pas reçu le message : {e}. Le ticket est bloqué avec cette raison.",
        "{key} was taken into account, but its agent did not get the message: {e}. The ticket is blocked with that reason."
    ))
}

/// What an action of the flow answers: the ticket as `get_ticket` gives it, and its `since`.
#[derive(Serialize)]
struct Answered {
    #[serde(flatten)]
    ticket: TicketView,
    since: String,
}

/// The ticket as `get_ticket` answers it now, once the core did what was asked, and `since`: the
/// `wait_ticket` cursor of the ticket as it was before (`wait::since`). What the action sets off
/// may be over before the client waits for it (a quick approval): from this cursor the wait is told
/// of it all the same.
fn answer(core: &Core, id: &str, since: String) -> Result<String, ToolError> {
    let ticket = ticket_view(core, &core.ticket(id).map_err(failure)?);
    json(&Answered { ticket, since })
}

/// What approving `t` does that goes out (ESC-462): the approval itself, and the merge or the push of its board.
fn approve_actions(core: &Core, t: &crate::model::Ticket) -> Vec<crate::overseer::Outgoing> {
    use crate::overseer::Outgoing;
    let mut actions = vec![Outgoing::Approve];
    match core
        .project(&t.project_id)
        .map(|p| p.board.action)
        .as_deref()
    {
        Ok("merge") => actions.push(Outgoing::Merge),
        Ok("pr" | "push") => actions.push(Outgoing::Push),
        _ => {}
    }
    actions
}

/// `approve_ticket`: the window's « Valider… ». Answers once the approval has started: its tests,
/// commit, merge or push go on in the background, and are followed on the ticket.
pub(super) fn approve_ticket(
    core: &Arc<Core>,
    caller: &Caller,
    a: ApproveTicketArgs,
) -> Result<String, ToolError> {
    let t = resolve::ticket(core, caller, &a.ticket)?;
    may_act_on(core, caller, &t.project_id)?;
    // The team's Overseer never touches what a member holds (OE-3, §5.1).
    core.overseers_bound(caller, &t)?;
    // Its own work merged without a review: that is the user's call.
    not_own_ticket(
        core,
        caller,
        &t,
        tr!(
            "Un agent ne valide pas son propre ticket : il fusionnerait son travail sans relecture.",
            "An agent does not approve its own ticket: it would merge its work without a review."
        ),
    )?;
    // Its lead alone, among the agents (ESC-934): approving merges or pushes what nobody else reviewed.
    may_steer(core, caller, &t.project_id)?;
    // The Overseer approves under an instruction of the user alone (ESC-462): to approve, or what its board then does.
    core.overseer_gate(
        caller,
        &approve_actions(core, &t),
        &crate::overseer::Place {
            project_id: Some(t.project_id.clone()),
            ticket_id: Some(t.id.clone()),
            release: None,
        },
    )?;
    let since = wait::since(core, &t);
    core.ticket_approve_detached_by(
        &t.id,
        crate::teamaudit::Decider::of(core.overseer_calls(caller)),
    )
    .map_err(refusal)?;
    // Counted in the usage statistics once it started, as the window's.
    core.track(Event::TicketApproved);
    answer(core, &t.id, since)
}

/// `reject_ticket`: the window's « Renvoyer », the comment going to the ticket's agent followed by
/// who sent the ticket back.
pub(super) async fn reject_ticket(
    core: &Arc<Core>,
    caller: &Caller,
    a: RejectTicketArgs,
) -> Result<String, ToolError> {
    let t = resolve::ticket(core, caller, &a.ticket)?;
    may_act_on(core, caller, &t.project_id)?;
    // The team's Overseer never touches what a member holds (OE-3, §5.1).
    core.overseers_bound(caller, &t)?;
    not_own_ticket(
        core,
        caller,
        &t,
        tr!(
            "Un agent ne renvoie pas son propre ticket.",
            "An agent does not send back its own ticket."
        ),
    )?;
    may_steer(core, caller, &t.project_id)?;
    let said = a.comment.trim().trim_end_matches('.').trim_end();
    if said.is_empty() {
        return Err(failure(comment_missing()));
    }
    // Where the window would go ahead, the comment reaches the agent: not while its account is held,
    // unless the agent works, which the core refuses first.
    if t.column == Column::Review && t.step.is_none() {
        if let Some(agent) = live_agent_of(core, &t).filter(|a| !at_work(core, a)) {
            account_not_held(core, &agent)?;
        }
    }
    // Under its author's name: the agent is not to take it for the user's own words.
    let origin = activity::caller_name(core, Some(caller));
    let comment = tr_in!(
        core.lang().claude,
        "{said} (renvoyé par {origin} via Escouade)",
        "{said} (sent back by {origin} through Escouade)"
    );
    let since = wait::since(core, &t);
    core.ticket_reject_by(
        &t.id,
        &comment,
        crate::teamaudit::Decider::of(core.overseer_calls(caller)),
    )
    .await
    .map_err(|e| unsent(core, &t, e))?;
    answer(core, &t.id, since)
}

/// `resume_ticket`: the window's « Reprendre » on a blocked ticket « En cours ».
pub(super) async fn resume_ticket(
    core: &Arc<Core>,
    caller: &Caller,
    a: ResumeTicketArgs,
) -> Result<String, ToolError> {
    let t = resolve::ticket(core, caller, &a.ticket)?;
    may_act_on(core, caller, &t.project_id)?;
    // The team's Overseer never touches what a member holds (OE-3, §5.1).
    core.overseers_bound(caller, &t)?;
    not_own_ticket(core, caller, &t, own_ticket_with_this_tool())?;
    may_steer(core, caller, &t.project_id)?;
    // Where the window would go ahead: a message to the ticket's agent, else a new agent. One that
    // waits for its quota is refused by the core, which says until when.
    if t.column == Column::Doing && t.blocked.is_some() {
        match live_agent_of(core, &t) {
            Some(agent) => {
                let waits = core
                    .agent(&agent.id)
                    .is_ok_and(|h| h.lock().meta.resume_at.is_some());
                if !waits {
                    account_not_held(core, &agent)?;
                }
            }
            None => not_held(core, &t.project_id, core.ticket_engine(&t))?,
        }
    }
    let since = wait::since(core, &t);
    core.ticket_resume(&t.id)
        .await
        .map_err(|e| unsent(core, &t, e))?;
    answer(core, &t.id, since)
}

/// `resolve_conflict`: the window's « L'agent résout » on a ticket « À tester » stopped on a
/// conflict.
pub(super) async fn resolve_conflict(
    core: &Arc<Core>,
    caller: &Caller,
    a: ResolveConflictArgs,
) -> Result<String, ToolError> {
    let t = resolve::ticket(core, caller, &a.ticket)?;
    may_act_on(core, caller, &t.project_id)?;
    // The team's Overseer never touches what a member holds (OE-3, §5.1).
    core.overseers_bound(caller, &t)?;
    not_own_ticket(core, caller, &t, own_ticket_with_this_tool())?;
    may_steer(core, caller, &t.project_id)?;
    if t.column != Column::Review {
        return Err(refusal(Refusal::NotInReview.into()));
    }
    if t.step.is_some() {
        return Err(refusal(Refusal::ApprovingAlready.into()));
    }
    if !t.conflict {
        return Err(ToolError::Refused(tr!(
            "Ce ticket n’a pas de conflit à résoudre.",
            "This ticket has no conflict to resolve."
        )));
    }
    // Not while its account is held, unless the agent works, which the core refuses first.
    if let Some(agent) = live_agent_of(core, &t).filter(|a| !at_work(core, a)) {
        account_not_held(core, &agent)?;
    }
    let since = wait::since(core, &t);
    core.ticket_resolve_conflict(&t.id)
        .await
        .map_err(|e| unsent(core, &t, e))?;
    answer(core, &t.id, since)
}

/// `dismiss_block`: the window's « Annuler » on a blocked ticket « À tester ».
pub(super) fn dismiss_block(
    core: &Arc<Core>,
    caller: &Caller,
    a: DismissBlockArgs,
) -> Result<String, ToolError> {
    let t = resolve::ticket(core, caller, &a.ticket)?;
    may_act_on(core, caller, &t.project_id)?;
    // The team's Overseer never touches what a member holds (OE-3, §5.1).
    core.overseers_bound(caller, &t)?;
    not_own_ticket(core, caller, &t, own_ticket_with_this_tool())?;
    may_steer(core, caller, &t.project_id)?;
    if t.column != Column::Review {
        return Err(refusal(Refusal::NotInReview.into()));
    }
    // The block of a step under way is not there yet, or is the last try's.
    if t.step.is_some() {
        return Err(refusal(Refusal::ApprovingAlready.into()));
    }
    if t.blocked.is_none() && !t.conflict {
        return Err(ToolError::Refused(tr!(
            "Ce ticket n’est pas bloqué.",
            "This ticket isn’t blocked."
        )));
    }
    let since = wait::since(core, &t);
    core.ticket_dismiss(&t.id).map_err(refusal)?;
    answer(core, &t.id, since)
}

/// `delete_ticket`: the window's « Supprimer », whatever the ticket's column.
pub(super) async fn delete_ticket(
    core: &Arc<Core>,
    caller: &Caller,
    a: DeleteTicketArgs,
) -> Result<String, ToolError> {
    let t = resolve::ticket(core, caller, &a.ticket)?;
    may_act_on(core, caller, &t.project_id)?;
    // The team's Overseer never touches what a member holds (OE-3, §5.1).
    core.overseers_bound(caller, &t)?;
    not_own_ticket(core, caller, &t, own_ticket_with_this_tool())?;
    may_steer(core, caller, &t.project_id)?;
    // Another one's shared ticket: hidden or deleted for the team by hand alone (ESC-190).
    if let Some(s) = t.shared.as_ref().filter(|s| !s.mine) {
        let who = s.author.name.clone();
        return Err(ToolError::Refused(tr!(
            "{} est partagé par {who} : seul l’utilisateur le masque ou le supprime pour l’équipe, depuis le Kanban.",
            "{} is shared by {who}: only the user hides it or deletes it for the team, from the Kanban.",
            t.key
        )));
    }
    // Its approval would go on without it: merging a ticket that is gone.
    if t.step.is_some() {
        return Err(ToolError::Refused(tr!(
            "La validation de ce ticket est en cours : attends sa fin pour le supprimer.",
            "This ticket is being approved: wait for the end of its approval to delete it."
        )));
    }
    // A ticket under way has its agent archived with it; one done and left in its worktree too,
    // when the board removes the worktrees (ESC-143).
    let agent = live_agent_of(core, &t);
    core.ticket_delete(&t.id).await.map_err(failure)?;
    // Said as it is: an agent that could not be archived is only logged by the core.
    let archived = agent.is_some_and(|a| core.agent(&a.id).is_ok_and(|h| h.lock().meta.archived));
    json(&json!({ "key": t.key, "deleted": true, "agentArchived": archived }))
}

// ---------- agents ----------

/// The harness that will carry what a tool sets (ESC-248), and the account whose catalog says its
/// models: the harness the call names through its account, else the ticket's own, else its
/// account's, else the project's.
pub(super) struct Carrier {
    engine: EngineId,
    account: Option<String>,
}

/// The harness of a model or an effort given for `project`, for its `ticket` when there is one, and
/// for `account` (`account_setting`: the call's, `Some("")` for auto) when the call names one.
pub(super) fn carrier(
    core: &Core,
    project: &Project,
    ticket: Option<&Ticket>,
    account: Option<&str>,
) -> Carrier {
    carrier_on(core, project, ticket, account, None)
}

/// `carrier` on the harness the call chooses (`harness_setting`, ESC-13): Some(Some), that one; Some(None), auto,
/// the project's; None, left out, as `carrier` finds it.
fn carrier_on(
    core: &Core,
    project: &Project,
    ticket: Option<&Ticket>,
    account: Option<&str>,
    harness: Option<Option<EngineId>>,
) -> Carrier {
    let named = account
        .filter(|a| !a.is_empty())
        .or_else(|| ticket.map(|t| t.account.as_str()).filter(|a| !a.is_empty()))
        .map(str::to_string);
    let settings = core.settings.read();
    let of_account = named
        .as_deref()
        .and_then(|id| accounts::find(&settings, id))
        .map(|a| a.engine);
    let engine = match harness {
        Some(chosen) => chosen.unwrap_or(project.engine()),
        None => ticket
            .and_then(|t| t.engine)
            .or(of_account)
            .unwrap_or(project.engine()),
    };
    drop(settings);
    // No account named, or of another harness: the one a new agent of the harness would go to.
    let account = named
        .filter(|id| accounts::find(&core.settings.read(), id).is_some_and(|a| a.engine == engine))
        .or_else(|| core.account_for_new(&project.id, engine).ok());
    Carrier { engine, account }
}

/// A model its harness offers, as the menu of the account lists it.
struct Offered {
    id: String,
    label: String,
    efforts: Vec<String>,
}

/// The models of a harness other than Claude Code, for the account that will take them: what it
/// listed (ESC-124, ESC-186), else what its harness listed for any account, else what it declares.
fn offered(core: &Core, on: &Carrier) -> Vec<Offered> {
    let told = |m: &crate::engine::registry::ToldModel| Offered {
        id: m.id.clone(),
        label: m.label.clone(),
        efforts: m.efforts.clone(),
    };
    let by_account = on
        .account
        .as_deref()
        .and_then(|id| core.account_models.read().get(id).cloned())
        .map(|m| m.catalog)
        .filter(|c| !c.is_empty());
    if let Some(list) = by_account {
        return list.iter().map(told).collect();
    }
    if let Some(list) = core
        .engine_models
        .read()
        .get(&on.engine)
        .filter(|c| !c.is_empty())
    {
        return list.iter().map(told).collect();
    }
    crate::engine::by_id(on.engine)
        .models()
        .into_iter()
        .map(|m| Offered {
            id: m.id.to_string(),
            label: m.label.to_string(),
            efforts: Vec::new(),
        })
        .collect()
}

/// Where a harness other than Claude Code is named in an error: « Codex (compte Perso) ».
fn carrier_name(core: &Core, on: &Carrier) -> String {
    let name = crate::engine::by_id(on.engine).name();
    let settings = core.settings.read();
    match on
        .account
        .as_deref()
        .and_then(|id| accounts::find(&settings, id))
    {
        Some(a) => tr!(
            "{name} (compte {account})",
            "{name} (account {account})",
            account = accounts::name_in(i18n::ui(), a)
        ),
        None => name.to_string(),
    }
}

/// The harness of `project`, and the models and efforts it takes for the account that would carry
/// a new agent (`list_projects`, ESC-248): what `create_agent`, `set_board` and the tickets check
/// their `model` and `effort` against.
pub(super) fn harness_choices(
    core: &Core,
    project: &Project,
) -> (EngineId, Vec<String>, Vec<String>) {
    harness_choices_on(core, project, project.engine())
}

/// `harness_choices` for `engine`, one the project may use or not.
fn harness_choices_on(
    core: &Core,
    project: &Project,
    engine: EngineId,
) -> (EngineId, Vec<String>, Vec<String>) {
    let on = carrier_on(core, project, None, None, Some(Some(engine)));
    let efforts = crate::engine::by_id(on.engine)
        .efforts()
        .iter()
        .map(|e| e.to_string())
        .collect();
    if !crate::engine::by_id(on.engine).models_by_alias() {
        let ids = offered(core, &on).into_iter().map(|k| k.id).collect();
        return (on.engine, ids, efforts);
    }
    let mut ids: Vec<String> = core.models.read().iter().map(|m| m.value.clone()).collect();
    for told in core.account_models.read().values() {
        for m in &told.models {
            if !ids.contains(&m.value) {
                ids.push(m.value.clone());
            }
        }
    }
    (on.engine, ids, efforts)
}

/// The harnesses of the registry for `project`, as `list_projects` gives them (ESC-13): those a tool may choose
/// (`harness` of `create_ticket`, `update_ticket`, `start_ticket`, `create_agent`), each with its models, its efforts
/// and the accounts of it the project may use, then the others, each with why it is refused. Its models and its efforts
/// are those the policies of the device and of the project's team leave (ESC-38): a tool is refused the others.
pub(super) fn harnesses_of(core: &Core, project: &Project) -> (Vec<Value>, Vec<Value>) {
    let (mut allowed, mut refused) = (Vec::new(), Vec::new());
    let locks = core.locks_for(&project.id);
    for e in crate::engine::registry::all() {
        let engine = e.id();
        match core.harness_choice_refusal(engine, &project.id) {
            None => {
                let (_, models, efforts) = harness_choices_on(core, project, engine);
                let models: Vec<String> = models
                    .into_iter()
                    .filter(|m| locks.check_model(engine.as_str(), m).is_ok())
                    .collect();
                let efforts: Vec<String> = efforts
                    .into_iter()
                    .filter(|x| locks.check_effort(x).is_ok())
                    .collect();
                let accounts: Vec<Value> =
                    accounts::for_project_of(&core.settings.read(), engine, project)
                        .accounts
                        .iter()
                        .filter(|a| a.active && a.engine == engine)
                        .map(|a| json!({ "id": a.id, "name": accounts::name_in(i18n::ui(), a) }))
                        .collect();
                allowed.push(json!({
                    "id": engine,
                    "name": e.name(),
                    "default": engine == project.engine(),
                    "models": models,
                    "efforts": efforts,
                    "accounts": accounts,
                }));
            }
            Some(why) => refused.push(json!({ "id": engine, "name": e.name(), "why": why })),
        }
    }
    (allowed, refused)
}

/// The harness a tool names for a ticket or an agent of `project` (ESC-13): None when left out, Some(None) for `auto`
/// or an empty one (the project's), else one the project may use, by its id or its name in any case. One it may not
/// use is refused with why (`Core::harness_choice_refusal`); one unknown, with those it may.
fn harness_setting(
    core: &Core,
    project: &Project,
    asked: Option<&str>,
) -> Result<Option<Option<EngineId>>, ToolError> {
    let Some(asked) = auto_off(asked).map(str::trim) else {
        return Ok(None);
    };
    if asked.is_empty() {
        return Ok(Some(None));
    }
    let found = crate::engine::registry::all().into_iter().find(|e| {
        e.id().as_str().eq_ignore_ascii_case(asked) || e.name().eq_ignore_ascii_case(asked)
    });
    let Some(e) = found else {
        let (allowed, _) = harnesses_of(core, project);
        let mut choices = vec!["auto".to_string()];
        choices.extend(
            allowed
                .iter()
                .filter_map(|h| h["id"].as_str().map(str::to_string)),
        );
        return Err(ToolError::Failed(tr!(
            "Harness « {asked} » inconnu. Harness permis pour le projet {project} : {choices}.",
            "Unknown harness “{asked}”. Harnesses the project {project} may use: {choices}.",
            project = project.name,
            choices = choices.join(", ")
        )));
    };
    let engine = e.id();
    if let Some(why) = core.harness_choice_refusal(engine, &project.id) {
        // A harness the policies take out, said to the audit of the project's team (AU-4), as a model or an effort.
        if core
            .locks_for(&project.id)
            .check_engine(engine.as_str())
            .is_err()
        {
            core.audit_project(
                &project.id,
                crate::teamaudit::lock_refused(&[crate::locks::HARNESSES], "mcp"),
            );
        }
        return Err(ToolError::Refused(tr!(
            "{name} n’est pas permis pour le projet {project} : {why}",
            "{name} may not be used for the project {project}: {why}",
            name = e.name(),
            project = project.name
        )));
    }
    Ok(Some(Some(engine)))
}

/// What the tools say of a harness chosen (ESC-13): its id, or `auto` for the project's.
pub(super) fn harness_word(chosen: Option<EngineId>) -> String {
    chosen.map_or_else(|| "auto".to_string(), |e| e.as_str().to_string())
}

/// A model as its harness names it, one the window offers when it knows the list: for Claude Code
/// what a `claude` last reported, or that of an account told (ESC-124: a model of one account
/// only); for another harness the catalog of the account that will take it (ESC-248). Its id, in the
/// case its harness has it.
fn model(core: &Core, on: &Carrier, asked: Option<&str>) -> Result<Option<String>, ToolError> {
    let Some(m) = asked.map(str::trim).filter(|m| !m.is_empty()) else {
        return Ok(None);
    };
    // It rides on its harness's command line: nothing a flag could be made of.
    let shaped = m.chars().count() <= 100
        && m.starts_with(|c: char| c.is_ascii_alphanumeric())
        && m.chars()
            .all(|c| c.is_ascii_alphanumeric() || "._-:[]/".contains(c));
    if !shaped {
        return Err(ToolError::Failed(tr!(
            "« {m} » n’est pas un nom de modèle.",
            "“{m}” is not a model name."
        )));
    }
    if !crate::engine::by_id(on.engine).models_by_alias() {
        let known = offered(core, on);
        if known.is_empty() {
            return Ok(Some(m.to_string()));
        }
        if let Some(k) = known
            .iter()
            .find(|k| k.id.eq_ignore_ascii_case(m) || k.label.eq_ignore_ascii_case(m))
        {
            return Ok(Some(k.id.clone()));
        }
        let choices = known
            .iter()
            .map(|k| k.id.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        let harness = carrier_name(core, on);
        return Err(ToolError::Failed(tr!(
            "Modèle « {m} » inconnu de {harness}. Modèles : {choices}.",
            "Unknown model “{m}” for {harness}. Models: {choices}."
        )));
    }
    let mut known = core.models.read().clone();
    for told in core.account_models.read().values() {
        for m in &told.models {
            if !known.iter().any(|k| k.value == m.value) {
                known.push(m.clone());
            }
        }
    }
    if known.is_empty() {
        return Ok(Some(m.to_string()));
    }
    if let Some(k) = known.iter().find(|k| k.value.eq_ignore_ascii_case(m)) {
        return Ok(Some(k.value.clone()));
    }
    if known
        .iter()
        .any(|k| k.resolved_model.eq_ignore_ascii_case(m))
    {
        return Ok(Some(m.to_string()));
    }
    let choices = known
        .iter()
        .map(|k| k.value.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    Err(ToolError::Failed(tr!(
        "Modèle « {m} » inconnu. Modèles : {choices}.",
        "Unknown model “{m}”. Models: {choices}."
    )))
}

/// An effort given for a harness other than Claude Code checked against its own: the levels the
/// model takes when its account lists them, else those of the harness (ESC-248). Claude Code's are
/// checked by `effort_setting`; an empty effort, the default, always fits.
fn check_effort(
    core: &Core,
    on: &Carrier,
    model: Option<&str>,
    asked: Option<&str>,
) -> Result<(), ToolError> {
    let Some(asked) = asked.map(str::trim).filter(|e| !e.is_empty()) else {
        return Ok(());
    };
    if crate::engine::by_id(on.engine).models_by_alias() {
        return Ok(());
    }
    let per_model = model
        .filter(|m| !m.is_empty())
        .and_then(|m| offered(core, on).into_iter().find(|k| k.id == m))
        .map(|k| k.efforts)
        .filter(|e| !e.is_empty());
    let allowed: Vec<String> = per_model.unwrap_or_else(|| {
        crate::engine::by_id(on.engine)
            .efforts()
            .iter()
            .map(|e| e.to_string())
            .collect()
    });
    if allowed.is_empty() || allowed.iter().any(|e| e.eq_ignore_ascii_case(asked)) {
        return Ok(());
    }
    let harness = carrier_name(core, on);
    let choices = allowed.join(", ");
    Err(ToolError::Failed(tr!(
        "Effort « {asked} » inconnu de {harness}. Efforts : {choices}.",
        "Unknown effort “{asked}” for {harness}. Efforts: {choices}."
    )))
}

/// `create_agent`: a new agent of the project, and its first message. The window's selection is
/// the user's: the agent is not selected.
pub(super) async fn create_agent(
    core: &Arc<Core>,
    caller: &Caller,
    a: CreateAgentArgs,
) -> Result<String, ToolError> {
    let project = resolve::project(core, caller, &a.project)?;
    may_write_in(core, caller, &project.id)?;
    let message = a.message.trim();
    if message.is_empty() {
        return Err(ToolError::Failed(tr!(
            "Écris le message qui lance l’agent.",
            "Write the message that starts the agent."
        )));
    }
    super::overseer::gate_text(core, caller, "", &project.id, message)?;
    // The harness it runs on (ESC-13): one the project may use, else the project's.
    let harness = harness_setting(core, &project, a.harness.as_deref())?;
    let engine = harness.flatten().unwrap_or(project.engine());
    // An account of that harness it may use (ESC-153's checks), else the automatic choice.
    let account = account_setting(core, a.account.as_deref()).filter(|id| !id.is_empty());
    if let Some(id) = &account {
        let refusal = core
            .reservation_refusal(&project.id, engine, Some(id))
            .or_else(|| accounts::ticket_refusal(&core.settings.read(), &project, engine, id));
        if let Some(e) = refusal {
            return Err(ToolError::Refused(format!("{e:#}")));
        }
    }
    let on = carrier_on(core, &project, None, account.as_deref(), harness);
    let model = model(core, &on, auto_off(a.model.as_deref()))?;
    check_effort(core, &on, model.as_deref(), auto_off(a.effort.as_deref()))?;
    // Auto (empty) is no effort asked: its account's.
    let effort =
        effort_setting(i18n::ui(), auto_off(a.effort.as_deref()))?.filter(|e| !e.is_empty());
    // The harness it runs on or that of the account it chose, the model and the effort it asked for: judged by the
    // policies of the device and of the project's team (TS-11, TS-12, ESC-520, ESC-38) before anything is made, refused
    // with who imposes it. An effort left to its account comes down under their ceiling (`create_agent_with`), as for
    // any other creation.
    judge_choice(
        core,
        &project.id,
        &on,
        true,
        model.as_deref(),
        effort.as_deref(),
    )?;
    match &account {
        // Asked for by name, it waits for that one alone.
        Some(id) => {
            if let Some(held) = core.account_limit(id) {
                return Err(ToolError::Refused(why(core, &held)));
            }
        }
        None => not_held(core, &project.id, engine)?,
    }
    // One at a time from the count to the first message: two calls at once do not both find a
    // place free.
    let _one = core.mcp.acting.lock().await;
    let max = core.board_within(&project).max_parallel as usize;
    let working = core
        .agents
        .read()
        .values()
        .filter(|h| {
            let rt = h.lock();
            rt.meta.project_id == project.id && !rt.meta.archived && rt.meta.status.is_active()
        })
        .count();
    if working >= max {
        return Err(ToolError::Refused(tr!(
            "Le maximum d’agents qui travaillent en même temps dans le projet {project} est atteint ({max}, réglage « En parallèle » du Kanban) : réessaie quand l’un d’eux a fini son tour.",
            "The most agents working at once in the project {project} is reached ({max}, the Kanban’s “In parallel” setting): try again when one has finished its turn.",
            project = project.name
        )));
    }
    let filed = core
        .auto_folder(&project.id, caller, a.folder.as_deref())
        .map_err(failure)?;
    let folder = filed.as_ref().map(|(id, _)| id.clone());
    let view = core
        .create_agent_with(
            &project.id,
            AgentOptions {
                engine: harness.flatten(),
                model,
                effort,
                isolated: a.worktree,
                folder,
                // The one asked for, else the project's, else the first usable one: one of those
                // `not_held` found free.
                account,
                // The one agent that may ask for it to be deleted (`delete_agent`).
                created_by: match caller {
                    Caller::Agent(id) => Some(id.clone()),
                    Caller::External => None,
                },
                // Refused before anything is made when its mode is (ESC-489).
                judge: true,
                ..Default::default()
            },
        )
        .await;
    let view = match view {
        Ok(v) => v,
        Err(e) => {
            // Nothing was made: the folder made for it goes, its caller back where it was.
            if let Some((id, true)) = &filed {
                let _ = core.folder_delete(&project.id, id);
            }
            return Err(failure(e));
        }
    };
    let (id, name) = (view.meta.id, view.meta.name);
    // What it took, the defaults of its account included: what the caller asked or left out.
    let account = accounts::name_in(
        i18n::ui(),
        &accounts::get(&core.settings.read(), &view.meta.account),
    );
    // A model that takes no effort (Haiku) runs without one, as a ticket's agent: none is said.
    let effort = core
        .takes_effort(view.meta.engine, &view.meta.account, &view.meta.model)
        .then_some(view.meta.effort);
    let model = view.meta.model;
    let ran_on = view.meta.engine;
    // Under its author's name, as every message from the server: not taken for the user's words.
    let origin = activity::caller_name(core, Some(caller));
    if let Err(e) = core
        .send_message_from(&id, Some(&origin), message.to_string(), vec![])
        .await
    {
        return Err(ToolError::Failed(tr!(
            "L’agent {name} (id {id}) est créé, mais son message n’a pas pu être envoyé : {e:#}",
            "The agent {name} (id {id}) is created, but its message could not be sent: {e:#}"
        )));
    }
    json(&json!({
        "id": id,
        "name": name,
        "folder": folder_ref(core, &project.id, &id),
        "harness": harness_word(harness.flatten()),
        "engine": ran_on,
        "account": account,
        "model": model,
        "effort": effort,
    }))
}

/// The folder holding `agent`, as the tools that file agents say it; null when loose.
fn folder_ref(core: &Core, project_id: &str, agent: &str) -> Option<FolderRef> {
    let p = core.project(project_id).ok()?;
    folders::folder_of(&p, agent).map(FolderRef::of)
}

/// The agent `asked` names (in the project `project` when given), who is not the caller and,
/// for an agent calling, is in a project it acts on (`may_act_on`).
pub(super) fn other_agent(
    core: &Core,
    caller: &Caller,
    asked: &str,
    project: Option<&str>,
    itself: String,
) -> Result<resolve::AgentRef, ToolError> {
    let scope = project
        .map(|p| resolve::project(core, caller, p))
        .transpose()?;
    let found = resolve::agent(core, caller, asked, scope.as_ref())?;
    if matches!(caller, Caller::Agent(id) if *id == found.id) {
        return Err(ToolError::Refused(itself));
    }
    may_act_on(core, caller, &found.project_id)?;
    Ok(found)
}

/// `send_message`: a message to an agent, delivered under its author's name (« Message de
/// <author> : »), never as the user's own words.
pub(super) async fn send_message(
    core: &Arc<Core>,
    caller: &Caller,
    a: SendMessageArgs,
) -> Result<String, ToolError> {
    let found = other_agent(
        core,
        caller,
        &a.agent,
        a.project.as_deref(),
        tr!(
            "Un agent ne s’envoie pas de message à lui-même.",
            "An agent does not send a message to itself."
        ),
    )?;
    let from = may_message(core, caller, &found)?;
    if found.archived {
        let name = &found.name;
        return Err(ToolError::Refused(tr!(
            "L’agent {name} est archivé : il ne reçoit plus de message.",
            "The agent {name} is archived: it no longer takes messages."
        )));
    }
    let text = message_text(&a.text)?;
    account_not_held(core, &found)?;
    // The team's Overseer (OE-3): what goes out in it under an administrator's instruction alone.
    if core.team_overseer_calls(caller) {
        super::overseer::gate_text(core, caller, &found.id, &found.project_id, text)?;
    }
    // The Overseer's (ESC-462): what goes out in it under an instruction alone, then held a moment, « Annuler » meanwhile.
    if core.personal_overseer_calls(caller) {
        super::overseer::gate_text(core, caller, &found.id, &found.project_id, text)?;
        let action = core.overseer_hold(&found.id, &found.name, text);
        let secs = core
            .overseer
            .hold_ms
            .load(std::sync::atomic::Ordering::Relaxed)
            / 1000;
        return json(
            &json!({ "id": found.id, "name": found.name, "held": true, "action": action, "sendsInSeconds": secs }),
        );
    }
    // A message sent to an agent at work waits for the end of its turn.
    let queued = core
        .agent(&found.id)
        .is_ok_and(|h| h.lock().meta.status.is_active());
    // From a turn born in the car (CAR-1, § 7.2): the agent's turn is too, no green light from it either.
    if let Caller::Agent(id) = caller {
        if core.car_turn(id) {
            core.car_mark(&found.id, true);
        }
    }
    // Under its author's name: the agent and the conversation tell it from the user's words.
    let name = activity::caller_name(core, Some(caller));
    // From another project, the project it comes from: the agent reads it as news from there, not as its own work.
    let origin = match from {
        Some(project) => tr!(
            "{name}, du projet « {project} »",
            "{name}, of the project “{project}”"
        ),
        None => name,
    };
    core.send_message_from(&found.id, Some(&origin), text.to_string(), vec![])
        .await
        .map_err(failure)?;
    json(&json!({ "id": found.id, "name": found.name, "queued": queued }))
}

/// `stop_agent`: the agent's running turn is interrupted, as the window's stop button does.
pub(super) async fn stop_agent(
    core: &Arc<Core>,
    caller: &Caller,
    a: StopAgentArgs,
) -> Result<String, ToolError> {
    let found = other_agent(
        core,
        caller,
        &a.agent,
        a.project.as_deref(),
        tr!(
            "Un agent ne peut pas arrêter son propre tour.",
            "An agent cannot stop its own turn."
        ),
    )?;
    may_write_in(core, caller, &found.project_id)?;
    let interrupted = core
        .agent(&found.id)
        .is_ok_and(|h| h.lock().meta.status.is_active());
    core.interrupt(&found.id).await.map_err(failure)?;
    json(&json!({ "id": found.id, "name": found.name, "interrupted": interrupted }))
}

/// `switch_agent_account`: the agent goes on on the account asked for, its session with it, as the
/// « Compte » chip moves it: at once at rest, else at the end of its turn (`Core::request_account`).
/// An agent may move itself: it goes once its own turn is over.
pub(super) async fn switch_agent_account(
    core: &Arc<Core>,
    caller: &Caller,
    a: SwitchAgentAccountArgs,
) -> Result<String, ToolError> {
    let scope = a
        .project
        .as_deref()
        .map(|p| resolve::project(core, caller, p))
        .transpose()?;
    let found = resolve::agent(core, caller, &a.agent, scope.as_ref())?;
    may_write_in(core, caller, &found.project_id)?;
    // `auto`: empty, the account a new agent of its project would go to.
    let account = account_setting(core, Some(&a.account)).unwrap_or_default();
    let state = core
        .request_account(&found.id, &account)
        .await
        .map_err(|e| ToolError::Refused(e.to_string()))?;
    let now = core
        .agent(&found.id)
        .map(|h| {
            let rt = h.lock();
            rt.meta
                .pending_account
                .clone()
                .filter(|p| !p.is_empty())
                .unwrap_or_else(|| rt.meta.account.clone())
        })
        .unwrap_or_default();
    let state = match state {
        Switch::Done => "done",
        Switch::Pending => "pending",
        Switch::Cancelled => "cancelled",
        Switch::Unchanged => "unchanged",
    };
    json(&json!({ "id": found.id, "name": found.name, "account": now, "state": state }))
}

/// `delete_agent`: the user is asked, in the window, to delete an agent the caller made
/// (`AgentMeta::created_by`). Nothing is deleted here: the window's own modal does it, the user
/// confirming, one asked for after another.
pub(super) async fn delete_agent(
    core: &Arc<Core>,
    caller: &Caller,
    a: DeleteAgentArgs,
) -> Result<String, ToolError> {
    let me = agent_only(caller)?;
    let found = other_agent(
        core,
        caller,
        &a.agent,
        a.project.as_deref(),
        tr!(
            "Un agent ne peut pas demander sa propre suppression.",
            "An agent cannot ask for its own deletion."
        ),
    )?;
    may_write_in(core, caller, &found.project_id)?;
    let made_by = core
        .agent(&found.id)
        .ok()
        .and_then(|h| h.lock().meta.created_by.clone());
    if made_by.as_deref() != Some(me) {
        let name = &found.name;
        return Err(ToolError::Refused(tr!(
            "Tu ne peux demander la suppression que des agents que tu as créés (create_agent) : {name} n’en est pas un.",
            "You may only ask for the deletion of agents you made (create_agent): {name} is not one."
        )));
    }
    // Kept on its card until the user answers, across restarts (ESC-511): no modal opens by itself.
    core.ask_delete(me, &found.id, a.worktree)
        .map_err(|e| ToolError::Refused(format!("{e:#}")))?;
    json(&json!({
        "id": found.id,
        "name": found.name,
        "asked": true,
        "note": tr!(
            "La suppression est demandée à l’utilisateur, sur la carte de l’agent : il l’accepte ou la refuse quand il veut. Acceptée, l’agent n’est plus dans list_agents ; refusée, tu le lis avec ton prochain message.",
            "The deletion is asked of the user, on the agent’s card: they accept or refuse it when they wish. Accepted, the agent is no longer in list_agents; refused, you read it with your next message."
        ),
    }))
}

// ---------- the requests of the agents ----------

/// The request `asked` of the agent `found`, still waiting for an answer. Refused when it no longer
/// waits (the user answered it in the window, or another client did, or the agent stopped), and
/// for an agent in the Claude Code view, whose requests are in its terminal.
pub(super) fn waiting_request(
    core: &Core,
    found: &resolve::AgentRef,
    asked: &str,
) -> Result<Waiting, ToolError> {
    let name = &found.name;
    let h = core.agent(&found.id).map_err(|_| {
        ToolError::Failed(tr!(
            "L’agent {name} n’existe plus.",
            "The agent {name} is gone."
        ))
    })?;
    let rt = h.lock();
    if rt.meta.terminal {
        return Err(ToolError::Refused(tr!(
            "L’agent {name} est en vue Claude Code : ses demandes sont dans son terminal, c’est là qu’on y répond.",
            "The agent {name} is in the Claude Code view: its requests are in its terminal, where they are answered."
        )));
    }
    let asked = asked.trim();
    let mut waiting = answerable(&rt);
    let Some(i) = waiting.iter().position(|w| w.view.id == asked) else {
        // The ones that wait are told: an id mistyped is no answer someone else gave.
        let ids = waiting
            .iter()
            .map(|w| w.view.id.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        let ids = if ids.is_empty() {
            tr!("aucune", "none")
        } else {
            ids
        };
        return Err(ToolError::Refused(tr!(
            "Cette demande n’attend plus de réponse : l’utilisateur ou un autre client y a déjà répondu, ou l’agent ne tourne plus (ou ce n’est pas l’identifiant d’une de ses demandes). Demandes de l’agent {name} qui attendent : {ids}.",
            "This request no longer waits for an answer: the user or another client has already answered it, or the agent no longer runs (or it is not the id of one of its requests). Requests of the agent {name} that wait: {ids}."
        )));
    };
    Ok(waiting.swap_remove(i))
}

/// Why the core could not answer `request` of `found`: it no longer waits (the user, or another
/// client, answered it between the check and the answer), else what the core said.
pub(super) fn not_answered(
    core: &Core,
    found: &resolve::AgentRef,
    request: &str,
    why: anyhow::Error,
) -> ToolError {
    match waiting_request(core, found, request) {
        Err(gone) => gone,
        Ok(_) => refusal(why),
    }
}

/// Whether the caller may answer a permission or a question of `found` (ESC-423): Claude outside
/// Escouade always; an agent as « Les agents peuvent répondre aux questions et aux permissions des
/// autres agents » says (`Settings::agents_answer`): nobody, the chef the user chose for the
/// project of the agent that asks (`Project::chef`, never the principal of a folder), or all.
pub(super) fn may_answer(
    core: &Core,
    caller: &Caller,
    found: &resolve::AgentRef,
) -> Result<(), ToolError> {
    let Caller::Agent(id) = caller else {
        return Ok(());
    };
    // The Overseer answers in the user's place (ESC-462): what it lets go out is guarded apart.
    if core.overseer_calls(caller) {
        return Ok(());
    }
    let chef = core.project(&found.project_id).ok().and_then(|p| p.chef);
    // The same rule as for the requests of the box the user leaves to an agent (ESC-513).
    let setting = core.settings.read().agents_answer;
    match crate::delegation::may_answer(setting, chef.as_deref(), id) {
        Ok(()) => Ok(()),
        Err(crate::delegation::Refusal::NotTheChef) => Err(ToolError::Refused(tr!(
            "Seul le chef d’escouade que l’utilisateur a choisi pour ce projet répond aux permissions et aux questions des autres agents, et ce n’est pas toi : la demande attend la réponse de l’utilisateur. Le chef se choisit dans Réglages › Projets › Équipe (« Chef d’escouade »).",
            "Only the squad lead the user chose for this project answers the other agents’ permissions and questions, and it is not you: the request waits for the user’s answer. The lead is chosen in Settings › Projects › Team (“Squad lead”)."
        ))),
        Err(crate::delegation::Refusal::Nobody) => Err(ToolError::Refused(tr!(
            "Un agent ne répond pas aux permissions ni aux questions d’un autre agent : la demande attend la réponse de l’utilisateur. Seul l’utilisateur peut le permettre, dans Réglages › Agents › Piloter Escouade (« Les agents peuvent répondre aux demandes des autres agents »).",
            "An agent does not answer another agent’s permissions or questions: the request waits for the user’s answer. Only the user can allow it, in Settings › Agents › Drive Escouade (“Agents can answer the other agents’ requests”)."
        ))),
    }
}

/// `answer_permission`: the window's « Autoriser » or « Refuser » for a permission, or the approval
/// of a plan. Never « Toujours autoriser ».
pub(super) fn answer_permission(
    core: &Arc<Core>,
    caller: &Caller,
    a: AnswerPermissionArgs,
) -> Result<String, ToolError> {
    if a.decision == DecisionArg::Always {
        return Err(ToolError::Refused(tr!(
            "« Toujours autoriser » n’est pas offert par le serveur : une règle de permission qui dure reste la décision de l’utilisateur, à prendre dans la fenêtre d’Escouade. Réponds allow ou deny, pour cette demande seulement.",
            "“Always allow” is not offered by the server: a lasting permission rule stays the user’s decision, to make in Escouade’s window. Answer allow or deny, for this request only."
        )));
    }
    let found = other_agent(
        core,
        caller,
        &a.agent,
        a.project.as_deref(),
        tr!(
            "Un agent ne répond pas à ses propres demandes.",
            "An agent does not answer its own requests."
        ),
    )?;
    may_answer(core, caller, &found)?;
    let waiting = waiting_request(core, &found, &a.request)?;
    let request = waiting.view.id.clone();
    if waiting.view.kind != "permission" {
        return Err(ToolError::Failed(tr!(
            "La demande {request} est une question : réponds-y avec answer_question.",
            "The request {request} is a question: answer it with answer_question."
        )));
    }
    let message = a
        .message
        .as_deref()
        .map(str::trim)
        .filter(|m| !m.is_empty())
        .map(str::to_string);
    if a.decision == DecisionArg::Allow && message.is_some() {
        return Err(ToolError::Failed(tr!(
            "Un message ne va qu’avec un refus (decision deny) : l’agent n’en reçoit pas quand tu autorises.",
            "A message only goes with a refusal (decision deny): the agent gets none when you allow."
        )));
    }
    // The Overseer allows nothing but a read in the agent's project or worktree (ESC-646, SR4-02): a command, a write,
    // the web, another server's tool stays the user's, whatever its text says. No instruction changes it.
    if a.decision == DecisionArg::Allow && core.overseer_calls(caller) {
        super::overseer::may_allow(core, &found, &waiting)?;
    }
    // Under its author's name: the card and, for a refusal, Claude are told who answered.
    let origin = activity::caller_name(core, Some(caller));
    let decision = a.decision.name();
    let decider = if core.overseer_calls(caller) {
        crate::teamaudit::Decider::Overseer
    } else {
        crate::teamaudit::Decider::Member
    };
    core.answer_permission_as(
        &found.id,
        &request,
        decision,
        message,
        Some(&origin),
        decider,
    )
    .map_err(|e| not_answered(core, &found, &request, e))?;
    json(&json!({
        "id": found.id, "name": found.name, "request": request, "decision": decision,
    }))
}

/// `answer_question`: what the window's question card sends, `{ <question>: <answer> }`, for the
/// answers given.
pub(super) fn answer_question(
    core: &Arc<Core>,
    caller: &Caller,
    a: AnswerQuestionArgs,
) -> Result<String, ToolError> {
    let found = other_agent(
        core,
        caller,
        &a.agent,
        a.project.as_deref(),
        tr!(
            "Un agent ne répond pas à ses propres demandes.",
            "An agent does not answer its own requests."
        ),
    )?;
    may_answer(core, caller, &found)?;
    let waiting = waiting_request(core, &found, &a.request)?;
    let request = waiting.view.id.clone();
    if request_type(&waiting.view) != "question" {
        return Err(ToolError::Failed(tr!(
            "La demande {request} est une demande de permission (ou un plan) : réponds-y avec answer_permission.",
            "The request {request} is a permission (or a plan): answer it with answer_permission."
        )));
    }
    let answers = question_answers(&waiting.input, &a.answers)?;
    // An answer of the Overseer that tells the agent to push, merge or publish goes under an instruction alone (ESC-462).
    let said: Vec<String> = answers
        .values()
        .map(|v| v.as_str().map_or_else(|| v.to_string(), str::to_string))
        .collect();
    super::overseer::gate_text(core, caller, &found.id, &found.project_id, &said.join("\n"))?;
    let origin = activity::caller_name(core, Some(caller));
    core.answer_question_by(
        &found.id,
        &request,
        serde_json::Value::Object(answers.clone()),
        Some(&origin),
    )
    .map_err(|e| not_answered(core, &found, &request, e))?;
    json(&json!({
        "id": found.id, "name": found.name, "request": request, "answers": answers,
    }))
}

/// The answers of a question card as the window sends them (`{ <question>: <answer> }`, the
/// question as Claude Code asked it, the labels of several options joined by « , »): every question
/// answered once, by options it offers (several only where it allows them) or by a free text.
fn question_answers(
    input: &serde_json::Value,
    given: &[QuestionAnswer],
) -> Result<serde_json::Map<String, serde_json::Value>, ToolError> {
    let questions = asked_questions(input);
    let n = questions.len();
    let all = questions
        .iter()
        .map(|q| format!("« {} »", q.question))
        .collect::<Vec<_>>()
        .join(", ");
    if n == 0 {
        return Err(ToolError::Failed(tr!(
            "Cette demande ne pose aucune question.",
            "This request asks no question."
        )));
    }
    if given.is_empty() {
        return Err(ToolError::Failed(tr!(
            "Donne une réponse à chaque question de la demande : elle en pose {n}. Questions : {all}",
            "Give an answer to each question of the request: it asks {n}. Questions: {all}"
        )));
    }
    let mut picked: Vec<Option<String>> = vec![None; n];
    for answer in given {
        let named = answer
            .question
            .as_deref()
            .map(str::trim)
            .filter(|q| !q.is_empty());
        let i = match named {
            None if n == 1 => 0,
            None => {
                return Err(ToolError::Failed(tr!(
                    "La demande pose {n} questions : donne la question de chaque réponse (argument question). Questions : {all}",
                    "The request asks {n} questions: give the question each answer is for (argument question). Questions: {all}"
                )))
            }
            Some(text) => {
                let lower = text.to_lowercase();
                questions
                    .iter()
                    .position(|q| q.question.trim() == text)
                    .or_else(|| {
                        questions
                            .iter()
                            .position(|q| q.question.trim().to_lowercase() == lower)
                    })
                    .ok_or_else(|| {
                        ToolError::Failed(tr!(
                            "Aucune question « {text} » dans la demande. Questions : {all}",
                            "No question “{text}” in the request. Questions: {all}"
                        ))
                    })?
            }
        };
        let q = &questions[i];
        let question = &q.question;
        if picked[i].is_some() {
            return Err(ToolError::Failed(tr!(
                "Deux réponses à la question « {question} » : une seule suffit.",
                "Two answers to the question “{question}”: one is enough."
            )));
        }
        let text = answer
            .text
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty());
        let choices = answer.choices.as_deref().filter(|c| !c.is_empty());
        picked[i] = Some(match (choices, text) {
            (None, Some(text)) => text.to_string(),
            (Some(choices), None) => {
                // The options named, as the question gave them, each once.
                let mut labels: Vec<&str> = Vec::new();
                for c in choices {
                    let c = c.trim();
                    let lower = c.to_lowercase();
                    let option = q.options.iter().find(|o| o.label.trim() == c).or_else(|| {
                        q.options
                            .iter()
                            .find(|o| o.label.trim().to_lowercase() == lower)
                    });
                    let Some(option) = option else {
                        let options = q
                            .options
                            .iter()
                            .map(|o| o.label.as_str())
                            .collect::<Vec<_>>()
                            .join(", ");
                        return Err(ToolError::Failed(tr!(
                            "« {c} » n’est pas une option de la question « {question} ». Options : {options}. Pour une réponse libre, donne text.",
                            "“{c}” is not an option of the question “{question}”. Options: {options}. For a free answer, give text."
                        )));
                    };
                    if !labels.contains(&option.label.as_str()) {
                        labels.push(&option.label);
                    }
                }
                if labels.len() > 1 && !q.multi_select {
                    let count = labels.len();
                    return Err(ToolError::Failed(tr!(
                        "La question « {question} » n’accepte qu’un choix ({count} donnés).",
                        "The question “{question}” takes one choice only ({count} given)."
                    )));
                }
                labels.join(", ")
            }
            _ => {
                return Err(ToolError::Failed(tr!(
                    "La réponse à la question « {question} » doit donner choices ou text, un seul des deux.",
                    "The answer to the question “{question}” must give choices or text, one of the two."
                )))
            }
        });
    }
    let mut answers = serde_json::Map::new();
    for (q, answer) in questions.iter().zip(picked) {
        let Some(answer) = answer else {
            let question = &q.question;
            return Err(ToolError::Failed(tr!(
                "La question « {question} » n’a pas de réponse : chaque question en veut une.",
                "The question “{question}” has no answer: each question needs one."
            )));
        };
        answers.insert(q.question.clone(), serde_json::Value::String(answer));
    }
    Ok(answers)
}

/// What the activity log says `answer_question` was asked: each answer, « question → answer » (the
/// answer alone when the question is not named), one after the other.
pub(super) fn answers_summary(answers: &[QuestionAnswer]) -> String {
    answers
        .iter()
        .map(|a| {
            let said = match (&a.choices, &a.text) {
                (Some(choices), _) if !choices.is_empty() => choices.join(", "),
                (_, Some(text)) => text.trim().to_string(),
                _ => String::new(),
            };
            match a
                .question
                .as_deref()
                .map(str::trim)
                .filter(|q| !q.is_empty())
            {
                Some(question) => format!("{question} → {said}"),
                None => said,
            }
        })
        .collect::<Vec<_>>()
        .join(" | ")
}

// ---------- for the agents of Escouade ----------

/// `report_progress`: the status line on the agent's card and its ticket's, until its next call.
pub(super) fn report_progress(
    core: &Arc<Core>,
    caller: &Caller,
    a: ReportProgressArgs,
) -> Result<String, ToolError> {
    let id = agent_only(caller)?;
    // As the window would show it, nothing hidden in it: a direction override could reverse how
    // a line reads on the cards, a zero-width mark hide part of it.
    let line = visible_line(&a.line);
    let n = line.chars().count();
    if n > PROGRESS_LINE_MAX {
        return Err(ToolError::Failed(tr!(
            "La ligne d’état fait {n} caractères : {PROGRESS_LINE_MAX} au plus. Raccourcis-la.",
            "The status line is {n} characters long: {PROGRESS_LINE_MAX} at most. Shorten it."
        )));
    }
    let h = core.agent(id).map_err(failure)?;
    let line = (!line.is_empty()).then_some(line);
    h.lock().meta.progress_line = line.clone();
    core.emit_agent(&h);
    core.request_save();
    json(&json!({ "line": line }))
}

/// One of `split_ticket`'s tickets, checked: its draft.
fn sub_draft(
    core: &Core,
    caller: &Caller,
    sub: &SubTicket,
    after: Vec<String>,
) -> Result<TicketDraft, ToolError> {
    Ok(TicketDraft {
        title: title(&sub.title)?,
        description: described(core, caller, sub.description.as_deref().unwrap_or_default())?,
        criteria: criteria(sub.criteria.as_deref().unwrap_or_default())?,
        max_loops: 0,
        after,
        branch: String::new(),
        target: None,
        images: None,
        files: None,
        // The harness of the tickets of the list: their project's, and « Auto » for the rest.
        engine: None,
        account: None,
        model: None,
        effort: None,
        shared: None,
        team_local: None,
        pages: None,
        decisions: None,
        scheduled: None,
    })
}

/// `e` as the `n`th ticket of `split_ticket`'s list.
fn of_list(n: usize, e: ToolError) -> ToolError {
    match e {
        ToolError::Failed(why) | ToolError::Refused(why) => ToolError::Failed(tr!(
            "Ticket {n} de la liste : {why}",
            "Ticket {n} of the list: {why}"
        )),
    }
}

/// `split_ticket`: tickets « À faire » after the calling agent's own, one after the other (`chain`,
/// the default) or all after it alone; answers their keys. Each gets copies of the images of the
/// agent's ticket it asked for, all of them by default: by default an image whose file is gone is
/// left out and said (the answer is then the keys with a note for each), while one that is named
/// and cannot be copied fails the call.
pub(super) async fn split_ticket(
    core: &Arc<Core>,
    caller: &Caller,
    a: SplitTicketArgs,
) -> Result<String, ToolError> {
    let agent_id = agent_only(caller)?;
    let (name, ticket_id) = {
        let h = core.agent(agent_id).map_err(failure)?;
        let rt = h.lock();
        (rt.meta.name.clone(), rt.meta.ticket_id.clone())
    };
    let own = ticket_id
        .and_then(|id| core.ticket(&id).ok())
        .ok_or_else(|| {
            ToolError::Refused(tr!(
                "L’agent {name} n’a pas de ticket : il n’a rien à découper.",
                "The agent {name} has no ticket: it has nothing to split."
            ))
        })?;
    may_act_on(core, caller, &own.project_id)?;
    let count = a.tickets.len();
    if count == 0 {
        return Err(ToolError::Failed(tr!(
            "Donne au moins un ticket à créer.",
            "Give at least one ticket to make."
        )));
    }
    if count > SPLIT_MAX {
        return Err(ToolError::Failed(tr!(
            "{SPLIT_MAX} tickets au plus par appel ({count} donnés).",
            "{SPLIT_MAX} tickets at most per call ({count} given)."
        )));
    }
    // All checked before any is made: their words, the images of the ticket they take, and those
    // images' files, which are read once.
    let mut drafts = Vec::with_capacity(count);
    let mut picks = Vec::with_capacity(count);
    let mut file_picks = Vec::with_capacity(count);
    for (i, sub) in a.tickets.iter().enumerate() {
        let n = i + 1;
        drafts.push(sub_draft(core, caller, sub, Vec::new()).map_err(|e| of_list(n, e))?);
        picks.push(images::chosen(&own.images, sub.images.as_deref()).map_err(|e| of_list(n, e))?);
        file_picks
            .push(files::chosen(&own.files, sub.files.as_deref()).map_err(|e| of_list(n, e))?);
    }
    let handed = images::hand_down(core, &own, &picks)
        .await
        .map_err(|(i, e)| of_list(i + 1, e))?;
    // The other files are looked at once too (there, within the settings), and copied for each
    // ticket as it is made: they may be big, and a copy is moved into the ticket that takes it.
    let files_handed = files::hand_down(core, &own, &file_picks)
        .await
        .map_err(|(i, e)| of_list(i + 1, e))?;
    let chain = a.chain.unwrap_or(true);
    let mut previous = own.id.clone();
    let mut made: Vec<String> = Vec::with_capacity(count);
    // The images taken by default whose files are gone, said one by one.
    let mut skipped: Vec<String> = Vec::new();
    let failed_after = |made: &[String], e: String| {
        let done = made.join(", ");
        ToolError::Failed(tr!(
            "Tickets créés avant l’échec : {done}. Les suivants ne le sont pas : {e}",
            "Tickets made before the failure: {done}. The next ones are not: {e}"
        ))
    };
    for ((mut draft, pick), file_pick) in drafts.into_iter().zip(&picks).zip(&file_picks) {
        draft.after = vec![if chain {
            previous.clone()
        } else {
            own.id.clone()
        }];
        // Copies of its own: the core writes files in its folder.
        draft.images = Some(handed.copies(pick)).filter(|copies| !copies.is_empty());
        // The copies of the drafts the core does not move go once this ticket is made, or not.
        let mut drafted = Drafted::new(core);
        let (copies, missed) = match files_handed
            .copies(core, &own, file_pick, &mut drafted)
            .await
        {
            Ok(copied) => copied,
            Err(ToolError::Failed(e) | ToolError::Refused(e)) => {
                return Err(failed_after(&made, e));
            }
        };
        draft.files = Some(copies).filter(|copies| !copies.is_empty());
        match core.ticket_create(&own.project_id, draft).await {
            Ok(t) => {
                skipped.extend(handed.left_out(&own, pick, &t.key));
                skipped.extend(files_handed.left_out(&own, file_pick, &t.key, &missed));
                previous = t.id;
                made.push(t.key);
            }
            Err(e) => return Err(failed_after(&made, format!("{e:#}"))),
        }
    }
    // The keys alone when every image went; what was left out is said beside them otherwise.
    if skipped.is_empty() {
        json(&made)
    } else {
        json(&json!({ "tickets": made, "skipped": skipped }))
    }
}

// ---------- the agents' folders ----------

/// The project's folder `id` as `list_folders` gives it.
fn folder_answer(core: &Core, project_id: &str, id: &str) -> Result<String, ToolError> {
    let project = core.project(project_id).map_err(failure)?;
    let row = folder_rows(core, &project).into_iter().find(|r| r.id == id);
    json(&row)
}

/// The stored index that puts `item` at `rank` of what the read tools list at a level (a folder's
/// agents, or the project's list when `folder` is None) apart from what has a fixed place there:
/// the agents that wait (they come first, or under the principal) and the folder's principal.
/// Archived agents are not counted either, and a rank past the end is the bottom. `item_move`
/// counts the level once `item` is taken out.
fn stored_index(
    core: &Core,
    project_id: &str,
    folder: Option<&str>,
    item: &str,
    rank: u32,
) -> Result<usize, ToolError> {
    let mut p = core.project(project_id).map_err(failure)?;
    let owned = core.folder_members(project_id);
    let members: Vec<_> = owned.iter().map(folders::OwnedMember::as_member).collect();
    folders::settle(&mut p, &members);
    let (level, principal): (&[String], Option<&String>) = match folder {
        Some(f) => p
            .agent_folders
            .iter()
            .find(|x| x.id == f)
            .map_or((&[], None), |x| (&x.agents, x.principal.as_ref())),
        None => (&p.agent_order, None),
    };
    let rest: Vec<&String> = level.iter().filter(|i| *i != item).collect();
    // Folders and live agents that do not wait only: an archived agent, an id that is no agent,
    // a waiting agent or the principal has no rank.
    let listed = |i: &&String| {
        Some(*i) != principal
            && (p.agent_folders.iter().any(|f| f.id == **i)
                || owned
                    .iter()
                    .any(|m| !m.archived && !m.waiting && m.id == **i))
    };
    Ok(rest
        .iter()
        .enumerate()
        .filter(|(_, i)| listed(i))
        .nth(rank as usize)
        .map_or(rest.len(), |(at, _)| at))
}

/// `create_folder`: the window's « Nouveau dossier » (a folder at the bottom of the list, holding
/// `agents`), through the core. Answers the folder as `list_folders` does.
pub(super) fn create_folder(
    core: &Core,
    caller: &Caller,
    a: CreateFolderArgs,
) -> Result<(String, String), ToolError> {
    let project = resolve::project_or_own(core, caller, a.project.as_deref())?;
    may_write_in(core, caller, &project.id)?;
    let named = |asked: &String| resolve::agent(core, caller, asked, Some(&project)).map(|f| f.id);
    let agents = a
        .agents
        .iter()
        .flatten()
        .map(named)
        .collect::<Result<Vec<_>, _>>()?;
    let principal = a.principal.as_ref().map(named).transpose()?;
    let made = core
        .folder_create(
            &project.id,
            Some(&a.name),
            &agents,
            principal.as_deref(),
            None,
        )
        .map_err(failure)?;
    let (name, count) = (&made.name, agents.len());
    let changed = tr_n!(
        count,
        "Dossier « {name} » créé avec {count} agent.",
        "Dossier « {name} » créé avec {count} agents.",
        "Folder “{name}” created with {count} agent.",
        "Folder “{name}” created with {count} agents."
    );
    Ok((folder_answer(core, &project.id, &made.id)?, changed))
}

/// `update_folder`: the window's rename, principal and drag of a folder. What is asked is checked
/// before anything changes.
pub(super) fn update_folder(
    core: &Core,
    caller: &Caller,
    a: UpdateFolderArgs,
) -> Result<(String, String), ToolError> {
    let project = resolve::project_or_own(core, caller, a.project.as_deref())?;
    may_write_in(core, caller, &project.id)?;
    let folder = resolve::folder(core, caller, &a.folder, &project)?;
    let name = a.name.as_deref().map(str::trim);
    if name == Some("") {
        return Err(ToolError::Failed(tr!("nom vide", "empty name")));
    }
    if name.is_none() && a.principal.is_none() && a.position.is_none() {
        return Err(ToolError::Failed(tr!(
            "Rien à changer : donne un nom, un principal ou une position.",
            "Nothing to change: give a name, a principal or a position."
        )));
    }
    // `Some(None)`: no principal.
    let principal = match a.principal.as_deref().map(str::trim) {
        None => None,
        Some("") => Some(None),
        Some(asked) => {
            let found = resolve::agent(core, caller, asked, Some(&project))?;
            if !folder.agents.contains(&found.id) {
                let (agent, folder) = (&found.name, &folder.name);
                return Err(ToolError::Failed(tr!(
                    "L’agent {agent} n’est pas dans le dossier {folder}.",
                    "The agent {agent} is not in the folder {folder}."
                )));
            }
            Some(Some(found.id))
        }
    };
    let mut changes = Vec::new();
    if let Some(name) = name {
        core.folder_rename(&project.id, &folder.id, name)
            .map_err(failure)?;
        changes.push(tr!("renommé « {name} »", "renamed “{name}”"));
    }
    if let Some(principal) = principal {
        core.folder_principal(&project.id, &folder.id, principal.as_deref())
            .map_err(failure)?;
        changes.push(match principal {
            Some(_) => tr!("principal changé", "principal changed"),
            None => tr!("sans principal", "no principal"),
        });
    }
    if let Some(position) = a.position {
        let at = stored_index(core, &project.id, None, &folder.id, position)?;
        core.item_move(&project.id, &folder.id, None, Some(at))
            .map_err(failure)?;
        changes.push(tr!("rang {position}", "rank {position}"));
    }
    let (old, changes) = (&folder.name, changes.join(", "));
    let changed = tr!(
        "Dossier « {old} » : {changes}.",
        "Folder “{old}”: {changes}."
    );
    Ok((folder_answer(core, &project.id, &folder.id)?, changed))
}

/// `delete_folder`: the window's deletion of a folder; its agents go out of it, none is touched.
pub(super) fn delete_folder(
    core: &Core,
    caller: &Caller,
    a: DeleteFolderArgs,
) -> Result<(String, String), ToolError> {
    let project = resolve::project_or_own(core, caller, a.project.as_deref())?;
    may_write_in(core, caller, &project.id)?;
    let folder = resolve::folder(core, caller, &a.folder, &project)?;
    core.folder_delete(&project.id, &folder.id)
        .map_err(failure)?;
    let (name, count) = (&folder.name, folder.agents.len());
    let changed = tr_n!(
        count,
        "Dossier « {name} » supprimé : son agent est hors dossier.",
        "Dossier « {name} » supprimé : ses {count} agents sont hors dossier.",
        "Folder “{name}” deleted: its agent is out of any folder.",
        "Folder “{name}” deleted: its {count} agents are out of any folder."
    );
    let answer = json(&json!({ "id": folder.id, "name": folder.name, "deleted": true }))?;
    Ok((answer, changed))
}

/// `move_agent`: the window's drag of an agent into a folder, out of it, or to another rank. Without
/// `folder` it stays where it is (a folder, or the list).
pub(super) fn move_agent(
    core: &Core,
    caller: &Caller,
    a: MoveAgentArgs,
) -> Result<(String, String), ToolError> {
    let scope = a
        .project
        .as_deref()
        .map(|p| resolve::project(core, caller, p))
        .transpose()?;
    let found = resolve::agent(core, caller, &a.agent, scope.as_ref())?;
    may_write_in(core, caller, &found.project_id)?;
    let project = core.project(&found.project_id).map_err(failure)?;
    let target: Option<String> = match a.folder.as_deref().map(str::trim) {
        None => folders::folder_of(&project, &found.id).map(|f| f.id.clone()),
        Some("") => None,
        Some(asked) => Some(resolve::folder(core, caller, asked, &project)?.id),
    };
    let at = a
        .position
        .map(|p| stored_index(core, &project.id, target.as_deref(), &found.id, p))
        .transpose()?;
    core.item_move(&project.id, &found.id, target.as_deref(), at)
        .map_err(failure)?;
    let project = core.project(&project.id).map_err(failure)?;
    let folder = target
        .as_deref()
        .and_then(|t| project.agent_folders.iter().find(|f| f.id == t));
    let agent = &found.name;
    let changed = match folder {
        Some(f) => {
            let folder = &f.name;
            tr!(
                "{agent} est dans le dossier « {folder} ».",
                "{agent} is in the folder “{folder}”."
            )
        }
        None => tr!("{agent} est hors dossier.", "{agent} is out of any folder."),
    };
    let answer = json(&json!({
        "id": found.id,
        "name": found.name,
        "folder": folder.map(FolderRef::of),
    }))?;
    Ok((answer, changed))
}
