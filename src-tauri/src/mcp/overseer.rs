//! The tools of the Overseer alone (ESC-462): its instructions (`add_directive`, `list_directives`,
//! `revoke_directive`), the undo of what it did (`undo_action`), and a request left to the user (`leave_to_user`).
//! Refused to anyone else. What they check is `overseer`'s and `overseer_core`'s: an instruction is born of a message of
//! the user only, by the user's own words.

use super::read::json;
use super::resolve;
use super::tools::{
    AddDirectiveArgs, LeaveToUserArgs, RevokeDirectiveArgs, ToolError, UndoActionArgs,
};
use super::Caller;
use crate::core::Core;
use crate::model::now_ms;
use crate::overseer::{Outgoing, Place, Scope};
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The Overseer calls, else the refusal.
fn overseer_only(core: &Core, caller: &Caller) -> Result<(), ToolError> {
    if core.personal_overseer_calls(caller) {
        return Ok(());
    }
    Err(ToolError::Refused(tr!(
        "Cet outil est réservé à l’Overseer d’Escouade.",
        "This tool is reserved to Escouade’s Overseer."
    )))
}

/// `team_propose` (OE-3): the team's Overseer's alone, in a project of its scope.
pub(super) async fn team_propose(
    core: &Arc<Core>,
    caller: &Caller,
    a: super::tools::TeamProposeArgs,
) -> Result<String, ToolError> {
    use super::tools::ProposalArg;
    use escouade_team::overseer::ProposalKind;
    if !core.team_overseer_calls(caller) {
        return Err(ToolError::Refused(tr!(
            "Cet outil est réservé à l’Overseer d’équipe.",
            "This tool is reserved to the team’s Overseer."
        )));
    }
    let project = resolve::project(core, caller, &a.project)?;
    let ticket = a
        .ticket
        .as_deref()
        .filter(|t| !t.trim().is_empty())
        .map(|t| resolve::ticket(core, caller, t))
        .transpose()?;
    if ticket.as_ref().is_some_and(|t| t.project_id != project.id) {
        return Err(ToolError::Failed(tr!(
            "Ce ticket n’est pas de ce projet.",
            "This ticket is not of this project."
        )));
    }
    let kind = match a.kind {
        ProposalArg::Entrust => ProposalKind::Entrust,
        ProposalArg::Review => ProposalKind::Review,
        ProposalArg::Resume => ProposalKind::Resume,
        ProposalArg::Setting => ProposalKind::Setting,
    };
    if kind != ProposalKind::Setting && ticket.is_none() {
        return Err(ToolError::Failed(tr!(
            "Nomme le ticket de ta proposition (ticket).",
            "Name the ticket of your proposal (ticket)."
        )));
    }
    let answer = core
        .team_overseer_propose(
            caller,
            &project,
            kind,
            a.to.as_deref(),
            ticket.as_ref(),
            &a.text,
        )
        .await?;
    json(&answer)
}

/// The actions named, as the tools take them.
pub(super) fn actions_of(asked: &[String]) -> Result<Vec<Outgoing>, ToolError> {
    asked
        .iter()
        .map(|a| {
            serde_json::from_value::<Outgoing>(json!(a.trim().to_lowercase())).map_err(|_| {
                ToolError::Failed(tr!(
                    "Action inconnue « {a} » : merge, push, tag, publish ou approve.",
                    "Unknown action “{a}”: merge, push, tag, publish or approve."
                ))
            })
        })
        .collect()
}

/// An end given as RFC 3339, or as a day (its end, in the machine's time).
fn until_of(asked: Option<&str>) -> Result<Option<i64>, ToolError> {
    let Some(text) = asked.map(str::trim).filter(|t| !t.is_empty()) else {
        return Ok(None);
    };
    if let Ok(at) = chrono::DateTime::parse_from_rfc3339(text) {
        return Ok(Some(at.timestamp_millis()));
    }
    if let Ok(day) = chrono::NaiveDate::parse_from_str(text, "%Y-%m-%d") {
        use chrono::TimeZone;
        let end = day.and_hms_opt(23, 59, 59).expect("a time of day");
        if let Some(at) = chrono::Local.from_local_datetime(&end).earliest() {
            return Ok(Some(at.timestamp_millis()));
        }
    }
    Err(ToolError::Failed(tr!(
        "Fin illisible « {text} » : une date et une heure RFC 3339, ou une date AAAA-MM-JJ.",
        "Unreadable end “{text}”: a date and time in RFC 3339, or a date YYYY-MM-DD."
    )))
}

/// `add_directive`.
pub(super) fn add(core: &Core, caller: &Caller, a: AddDirectiveArgs) -> Result<String, ToolError> {
    overseer_only(core, caller)?;
    let actions = actions_of(&a.actions)?;
    let project = a
        .project
        .as_deref()
        .filter(|p| !p.trim().is_empty())
        .map(|p| resolve::project(core, caller, p))
        .transpose()?;
    let ticket = a
        .ticket
        .as_deref()
        .filter(|t| !t.trim().is_empty())
        .map(|t| resolve::ticket(core, caller, t))
        .transpose()?;
    let scope = Scope {
        project_id: project.as_ref().map(|p| p.id.clone()),
        ticket_id: ticket.as_ref().map(|t| t.id.clone()),
        release: a
            .release
            .map(|r| r.trim().to_string())
            .filter(|r| !r.is_empty()),
        until: until_of(a.until.as_deref())?,
        once: a.once.unwrap_or(false),
    };
    let d = core.overseer_add_directive(&a.message, &a.quote, &a.summary, actions, scope)?;
    json(&json!({
        "id": d.id,
        "summary": d.summary,
        "actions": d.actions,
        "project": project.map(|p| p.name),
        "ticket": ticket.map(|t| t.key),
        "release": d.scope.release,
        "until": d.scope.until,
        "once": d.scope.once,
        "source": d.source,
    }))
}

/// `list_directives`: the active instructions, and the latest actions with what can still be undone.
pub(super) fn list(core: &Core, caller: &Caller) -> Result<String, ToolError> {
    overseer_only(core, caller)?;
    let view = core.overseer_view();
    let actions: Vec<_> = view
        .actions
        .iter()
        .rev()
        .take(20)
        .map(|a| {
            json!({
                "id": a.action.id, "tool": a.action.tool, "text": a.action.text,
                "outcome": a.action.outcome, "undoable": a.undoable,
            })
        })
        .collect();
    json(&json!({ "directives": view.directives, "actions": actions }))
}

/// `revoke_directive`: one by its id, or every one that allows the actions given.
pub(super) fn revoke(
    core: &Core,
    caller: &Caller,
    a: RevokeDirectiveArgs,
) -> Result<String, ToolError> {
    overseer_only(core, caller)?;
    let ids: Vec<String> = match (
        a.directive
            .as_deref()
            .map(str::trim)
            .filter(|d| !d.is_empty()),
        a.actions,
    ) {
        (Some(id), _) => vec![id.to_string()],
        (None, Some(actions)) => {
            let actions = actions_of(&actions)?;
            let now = now_ms();
            core.overseer
                .state
                .lock()
                .active(now)
                .iter()
                .filter(|d| actions.iter().any(|x| d.names(*x)))
                .map(|d| d.id.clone())
                .collect()
        }
        (None, None) => {
            return Err(ToolError::Failed(tr!(
                "Donne la consigne (directive) ou les actions à ne plus permettre.",
                "Give the instruction (directive) or the actions no longer to allow."
            )))
        }
    };
    let mut withdrawn = Vec::new();
    for id in ids {
        let d = core
            .overseer_revoke(&id)
            .map_err(|e| ToolError::Failed(format!("{e:#}")))?;
        withdrawn.push(json!({ "id": d.id, "summary": d.summary }));
    }
    json(&json!({ "withdrawn": withdrawn }))
}

/// `undo_action`.
pub(super) async fn undo(
    core: &Arc<Core>,
    caller: &Caller,
    a: UndoActionArgs,
) -> Result<String, ToolError> {
    overseer_only(core, caller)?;
    core.overseer_undo(a.action.trim())
        .await
        .map_err(|e| ToolError::Refused(format!("{e:#}")))?;
    json(&json!({ "action": a.action.trim(), "undone": true }))
}

/// `leave_to_user`.
pub(super) fn leave(
    core: &Arc<Core>,
    caller: &Caller,
    a: LeaveToUserArgs,
) -> Result<String, ToolError> {
    overseer_only(core, caller)?;
    let scope = a
        .project
        .as_deref()
        .map(|p| resolve::project(core, caller, p))
        .transpose()?;
    let found = resolve::agent(core, caller, &a.agent, scope.as_ref())?;
    let request = super::act::waiting_request(core, &found, &a.request)?
        .view
        .id;
    let recommend = a.recommend.map(|r| r.name());
    core.overseer_leave(
        &found.id,
        &found.name,
        &found.project_id,
        &request,
        a.why.trim(),
        recommend,
    );
    json(&json!({ "agent": found.name, "request": request, "left": true, "recommend": recommend }))
}

/// What the Overseer may allow of an agent's request (ESC-646, SR4-02): a read or a search of files (`AGENT_READS`)
/// that lands in the folder of the agent's project or of its worktree, its links followed, and in no place of
/// credentials or keys. Anything else stays the user's: the Overseer leaves it to them (`leave_to_user`), with what it
/// recommends, or refuses it.
pub(super) fn may_allow(
    core: &Core,
    found: &resolve::AgentRef,
    waiting: &crate::agent::Waiting,
) -> Result<(), ToolError> {
    use crate::overseer_reads::{read_within, Refusal, AGENT_READS};
    let cwd = core
        .agent(&found.id)
        .map(|h| h.lock().meta.cwd.clone())
        .unwrap_or_default();
    let project = core
        .project(&found.project_id)
        .map(|p| p.path)
        .unwrap_or_default();
    let base = if cwd.trim().is_empty() {
        &project
    } else {
        &cwd
    };
    let roots = [PathBuf::from(cwd.trim()), PathBuf::from(project.trim())];
    let home = dirs::home_dir();
    let tool = waiting.view.tool.as_str();
    let why = match read_within(
        &AGENT_READS,
        tool,
        &waiting.input,
        Path::new(base.trim()),
        &roots,
        home.as_deref(),
    ) {
        Ok(()) => return Ok(()),
        Err(Refusal::NotRead) => tr!(
            "ce n’est pas une lecture ({tool})",
            "it is not a read ({tool})"
        ),
        Err(Refusal::Secret(_)) => tr!(
            "elle lit des identifiants ou une clé",
            "it reads credentials or a key"
        ),
        Err(Refusal::Outside(_)) => tr!(
            "elle lit hors du dossier du projet de l’agent et de son worktree",
            "it reads outside the folder of the agent’s project and of its worktree"
        ),
        Err(Refusal::Unjudged) => tr!(
            "Escouade ne peut pas dire sûrement où elle lit",
            "Escouade cannot tell for sure where it reads"
        ),
    };
    Err(ToolError::Refused(tr!(
        "L’Overseer n’accorde que les lectures et les recherches de fichiers (Read, Grep, Glob) dans le dossier du projet de l’agent ou de son worktree, et cette demande n’en est pas une : {why}. Elle reste à l’utilisateur : laisse-la-lui avec leave_to_user, en disant en une phrase ce qu’elle fait et ce que tu recommandes (recommend : allow ou deny) ; ou refuse-la (decision deny).",
        "The Overseer allows only reads and searches of files (Read, Grep, Glob) in the folder of the agent’s project or of its worktree, and this request is none: {why}. It stays the user’s: leave it to them with leave_to_user, saying in one sentence what it does and what you recommend (recommend: allow or deny); or deny it (decision deny)."
    )))
}

/// Where the agent `id` works: its project and its ticket.
pub(super) fn place_of_agent(core: &Core, id: &str) -> Place {
    let Ok(h) = core.agent(id) else {
        return Place::default();
    };
    let m = &h.lock().meta;
    Place {
        project_id: Some(m.project_id.clone()),
        ticket_id: m.ticket_id.clone(),
        release: None,
    }
}

/// The guard of a text the Overseer sends an agent (a message, an answer, a first message): the commands that go out
/// in it (`git push`, `gh pr merge`…) pass only under an instruction that covers them where the agent works.
pub(super) fn gate_text(
    core: &Core,
    caller: &Caller,
    agent_id: &str,
    project_id: &str,
    text: &str,
) -> Result<(), ToolError> {
    if !core.overseer_calls(caller) {
        return Ok(());
    }
    let mut place = if agent_id.is_empty() {
        Place::default()
    } else {
        place_of_agent(core, agent_id)
    };
    if place.project_id.is_none() {
        place.project_id = Some(project_id.to_string());
    }
    for (action, release) in crate::overseer::outgoing_in(text) {
        let at = Place {
            release,
            ..place.clone()
        };
        core.overseer_gate(caller, &[action], &at)?;
    }
    Ok(())
}

// ---------- the team's Overseer (OE-4): its instructions come from the team's thread ----------

/// `add_directive` of the team's Overseer: born of an administrator's message of the team's thread (`m-17`), by its
/// words; written in the thread under the lease of the team.
pub(super) async fn team_add(
    core: &Arc<Core>,
    caller: &Caller,
    a: AddDirectiveArgs,
) -> Result<String, ToolError> {
    let actions = actions_of(&a.actions)?;
    let project = a
        .project
        .as_deref()
        .filter(|p| !p.trim().is_empty())
        .map(|p| resolve::project(core, caller, p))
        .transpose()?;
    let until = until_of(a.until.as_deref())?;
    let answer = core
        .team_overseer_add_directive(
            caller,
            &a.message,
            &a.quote,
            &a.summary,
            actions,
            project.as_ref(),
            until,
        )
        .await?;
    json(&answer)
}

/// `revoke_directive` of the team's Overseer, at a member's word in the thread.
pub(super) async fn team_revoke(
    core: &Arc<Core>,
    caller: &Caller,
    a: RevokeDirectiveArgs,
) -> Result<String, ToolError> {
    let actions = a.actions.as_deref().map(actions_of).transpose()?;
    let directive = a
        .directive
        .as_deref()
        .map(str::trim)
        .filter(|d| !d.is_empty());
    let answer = core
        .team_overseer_revoke(caller, directive, actions)
        .await?;
    json(&answer)
}

/// `list_directives` of the team's Overseer: the instructions of the thread in force.
pub(super) fn team_list(core: &Core, caller: &Caller) -> Result<String, ToolError> {
    json(&core.team_overseer_list(caller)?)
}

/// `undo_action` of the team's Overseer: « Annuler » is the gesture of who asked for the action or an administrator,
/// in the thread.
pub(super) fn team_undo() -> Result<String, ToolError> {
    Err(ToolError::Refused(tr!(
        "« Annuler » une action de l’Overseer d’équipe se fait dans le fil, par qui l’a demandée ou un administrateur.",
        "“Undo” of an action of the team’s Overseer is done in the thread, by whoever asked for it or an administrator."
    )))
}
