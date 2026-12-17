//! What Escouade puts in the box « À toi » of its own (ESC-513, docs/INBOX.md § 5): views on what
//! already waits for the user elsewhere, never copies. The requests an agent stopped for
//! (permission, question, plan), the tickets « À tester » and the blocked ones and the reviews a
//! code host asks of the user are read from the state each time the box is read: settled elsewhere
//! (in the conversation, on the board),
//! a view is gone at once. Settled in the box (`inbox_view_act`), it is the same gesture as at its
//! source, through the same functions, on the view the user read: one settled meanwhile is refused,
//! never acted on again.
//!
//! « Plus tard » puts a view out of the box until a time without touching its source; a blocking
//! request is never put off (its agent waits). Like the box, the views exist only while the MCP
//! server is on: off, nothing of them shows, and every source keeps its place of today.

use crate::asks::{MarkKind, ViewMark};
use crate::core::Core;
use crate::model::{now_ms, Column, PendingView, Rhythm, UiEvent};
use anyhow::{anyhow, bail, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, Weak};

/// Where a view comes from.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ViewSource {
    /// A permission an agent stopped for.
    Permission,
    /// A question (`AskUserQuestion`).
    Question,
    /// A plan to approve (`ExitPlanMode`).
    Plan,
    /// A ticket « À tester »: « Ticket à valider ».
    TicketReview,
    /// A ticket that no longer moves on by itself (a conflict, failed tests, a refusal).
    TicketBlocked,
    /// A decision proposed, waiting to be accepted: never made since the Docs' core went (ESC-848), named for what was
    /// kept of the box before.
    Decision,
    /// The changes of a project's docs not shared yet: never made since ESC-848, as `Decision`.
    Docs,
    /// A pull request whose review the code host asks of the user (« Ta relecture »).
    Review,
    /// An agent a teammate passes to this machine (TS-17): « Alice te passe DEM-41 · Prendre ».
    Handoff,
    /// A ticket of the team assigned to the user with a teammate's text (ESC-645): « Bob t’assigne DEM-4 · Accepter ».
    TeamAccept,
    /// A scheduled task an agent made or changed, waiting for the user's go-ahead (ESC-647): « Claude programme
    /// Maintenance · Accepter ».
    Scheduled,
    /// A proposal of the team's Overseer (OE-3): « L'Overseer d'équipe te propose DEM-52 · Accepter · Refuser ».
    TeamProposal,
    /// A connector of a private network cut for more than 10 minutes that a project needs (RP-5, ESC-601): « Le réseau
    /// privé d'Acme est coupé depuis 14:32 ». One per connector, gone when it comes back.
    Connector,
    /// A project a member proposes to the team (TU-3), an administrator's: « Bob propose api à Acme · Accepter ·
    /// Restreindre l'accès… · Refuser ». Of no project of this device: its project is the team's name.
    TeamProject,
    /// A request to enter one of this device's teams by one of its invitations (TU-6), waiting for its six words to be
    /// compared: « Nouveau membre dans Acme · Faire entrer · Refuser ». Of no project of this device: its project is
    /// the team's name. Or a request by the team code (MT-6), proved by it on this device: « Malik Benali veut entrer
    /// dans Acme ».
    TeamAdmission,
    /// A recovery asked on a team server this computer's account owns or operates (MT-10): « Une récupération demandée ·
    /// Accorder · Refuser ». Of no project: its place is the server.
    ServerRecovery,
    /// An entry that blocks a team of such a server, its administrators asking to remove it (MT-10): « Retirer l'entrée ·
    /// Laisser ».
    ServerEntry,
}

/// A request to enter a team by one of this device's invitations (TU-6), as its line in « À toi » shows it.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TeamAdmissionAsk {
    pub team: String,
    pub team_name: String,
    pub admission: crate::teams::AdmissionView,
}

/// A recovery asked on a server (MT-10), as its line in « À toi » shows it.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ServerRecoveryAsk {
    pub server: String,
    pub recovery: crate::teams::RecoveryAskedView,
}

/// An entry to remove from a server (MT-10), as its line in « À toi » shows it.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ServerEntryAsk {
    pub server: String,
    pub entry: crate::teams::EntryAskedView,
}

/// The group a view goes in (§ 10.2): « Tes agents se sont arrêtés », « Aujourd'hui », « Plus tôt ».
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ViewGroup {
    Stopped,
    Today,
    Earlier,
}

/// A view, as the window shows it: one line of the list, and what its gestures name.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct InboxItem {
    /// What names it, for its gestures and « Plus tard »: `req:<agent>:<request>`, `ticket:<id>`,
    /// `blocked:<id>`, `decision:<project>:<id>`, `docs:<project>`, `review:<project>:<repo>:<n>`.
    pub key: String,
    pub source: ViewSource,
    pub group: ViewGroup,
    pub project_id: String,
    pub project_name: String,
    pub private: bool,
    /// What it is about, in one line: the command or the file asked for, the question, the ticket's
    /// title, the decision's, the pull request's; empty for the docs (the window says how many).
    pub title: String,
    /// Since when it waits (epoch ms); 0 when its source does not say.
    pub since: i64,
    pub agent_id: Option<String>,
    pub agent_name: Option<String>,
    pub ticket_id: Option<String>,
    pub ticket_key: Option<String>,
    /// Put off until then (« Plus tard »): out of the counts until it comes back.
    pub snoozed_until: Option<i64>,
    /// A request an agent stopped for, as its card in the conversation has it.
    pub request: Option<PendingView>,
    /// A ticket: its column, why it is blocked, whether by a conflict, sent without all its
    /// criteria.
    pub column: Option<Column>,
    pub blocked: Option<String>,
    pub conflict: bool,
    pub partial: bool,
    /// A ticket of its own target (ESC-552), when it is not the board's: « vers main » on its line.
    pub target: Option<String>,
    /// Its validation stopped for another line (ESC-552): the branch it came from, which
    /// « Choisir la cible » offers first.
    pub other_line: Option<String>,
    /// A decision: its id (how a proposal is cited).
    pub decision: Option<String>,
    /// The docs: how many files to share.
    pub files: u32,
    /// A pull request: its number, its link and the host's word (PR, MR).
    pub number: Option<u64>,
    pub url: Option<String>,
    pub word: Option<String>,
    /// A passage: who passes the agent, the harness it ran on (its id), and the branch pushed.
    pub by: Option<String>,
    pub engine: Option<String>,
    pub branch: Option<String>,
    /// What the squad lead said of it (ESC-557): « Le chef s'en occupe » (`claimed`) or « Réglé
    /// par … » (`settled`), with its note. Marked, it no longer counts as waiting for the user.
    pub mark: Option<ViewMark>,
    /// A scheduled task to accept (ESC-647): what the user reads before the go-ahead.
    pub scheduled: Option<ScheduledAsk>,
    /// What the Overseer recommends the user answers to a request it left to them (ESC-646): never an answer.
    pub advice: Option<crate::overseer::Advice>,
    /// A proposal of the team's Overseer (OE-3): what it proposes (`entrust`, `review`, `resume`, `setting`).
    pub proposal: Option<escouade_team::overseer::ProposalKind>,
    /// A connector cut (RP-5): its id, name, since when, and the projects that need it.
    pub connector: Option<crate::privatelist::DownConnector>,
    /// A project a member proposes (TU-3): the preview of the proposal, and the people « Restreindre l'accès… »
    /// offers.
    pub team_project: Option<crate::teampropose::TeamProjectAsk>,
    /// A request to enter a team (TU-6): its team, and the request with its six words to compare.
    pub team_admission: Option<TeamAdmissionAsk>,
    /// What a team asks of who runs its server (MT-10).
    pub server_recovery: Option<ServerRecoveryAsk>,
    pub server_entry: Option<ServerEntryAsk>,
    /// A request to enter a team by its code (MT-6): its team, who asks and what they say, as this device opened it.
    pub team_request: Option<crate::teams::TeamRequestAsk>,
    /// The state of its source, that a mark holds (`ViewMark::sign`): changed, the mark falls.
    #[serde(skip)]
    pub(crate) sign: String,
}

impl InboxItem {
    fn new(key: String, source: ViewSource, group: ViewGroup, project: (&str, &str, bool)) -> Self {
        Self {
            key,
            source,
            group,
            project_id: project.0.to_string(),
            project_name: project.1.to_string(),
            private: project.2,
            title: String::new(),
            since: 0,
            agent_id: None,
            agent_name: None,
            ticket_id: None,
            ticket_key: None,
            snoozed_until: None,
            request: None,
            column: None,
            blocked: None,
            conflict: false,
            partial: false,
            target: None,
            other_line: None,
            decision: None,
            files: 0,
            number: None,
            url: None,
            word: None,
            by: None,
            engine: None,
            branch: None,
            mark: None,
            scheduled: None,
            advice: None,
            proposal: None,
            connector: None,
            team_project: None,
            team_admission: None,
            server_recovery: None,
            server_entry: None,
            team_request: None,
            sign: String::new(),
        }
    }

    pub fn blocking(&self) -> bool {
        self.group == ViewGroup::Stopped
    }

    /// It waits for the user: not put off, not marked by the squad lead.
    pub fn waiting(&self) -> bool {
        self.snoozed_until.is_none() && self.mark.is_none()
    }
}

/// A scheduled task waiting for the user's go-ahead (ESC-647), as its « À toi » line describes it: its project is the
/// view's, its author the view's `by` and `ticket_key`.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ScheduledAsk {
    pub task_id: String,
    pub rhythm: Rhythm,
    /// Its rhythm as a cron expression.
    pub cron: String,
    pub description: String,
    pub criteria: Vec<String>,
    pub catch_up: bool,
    /// Its next due time once accepted (epoch ms).
    pub next: Option<i64>,
}

/// The views as the window reads them.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct InboxViews {
    /// The MCP server is wanted: off, no box (and no view).
    pub enabled: bool,
    /// Of the project asked, or of all: the blocking first (the oldest first), then the others,
    /// the oldest first; those put off last.
    pub views: Vec<InboxItem>,
    /// The requests agents stopped for, every project (« N en attente »).
    pub blocking: usize,
    /// All that waits for the user in the box, every project: the views not put off and the
    /// requests open (not put off): what « à toi » counts.
    pub total: usize,
}

/// A gesture on a view: the same as at its source.
#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(tag = "act", rename_all = "camelCase")]
pub enum ViewAct {
    /// « Autoriser » a permission, or approve a plan.
    Allow,
    /// « Toujours autoriser », when the card offers it.
    Always,
    /// « Refuser », with a word for the agent.
    Deny { message: Option<String> },
    /// The answers to a question, by question.
    Answer { answers: serde_json::Value },
    /// « Valider » a ticket « À tester ».
    Approve,
    /// « Renvoyer à l'agent », with what to change.
    Reject { comment: String },
    /// « Reprendre » a blocked ticket « En cours ».
    Resume,
    /// « L'agent résout » a conflict.
    Resolve,
    /// « Annuler » a conflict.
    Dismiss,
    /// « Viser <branche> »: the ticket's target set to the branch its validation stopped for
    /// (ESC-552), or to another.
    Retarget { target: String },
    /// « Accepter »: a task an agent scheduled, a proposal, a project, an admission.
    Accept,
    /// « Partager » the docs, until ESC-848: refused.
    Share,
    /// « Prendre » an agent a teammate passes, on `engine` (its own when none).
    Take {
        engine: Option<crate::model::EngineId>,
    },
    /// « Refuser » a proposal of the team's Overseer (OE-3), or a project a member proposes (TU-3) with its reason.
    Decline {
        #[serde(default)]
        reason: Option<String>,
    },
    /// « Restreindre l'accès… » to a project a member proposes (TU-3): accepted, kept to these members (hex).
    Restrict { members: Vec<String> },
}

impl ViewAct {
    pub fn name(&self) -> &'static str {
        match self {
            Self::Allow => "allow",
            Self::Always => "always",
            Self::Deny { .. } => "deny",
            Self::Answer { .. } => "answer",
            Self::Approve => "approve",
            Self::Reject { .. } => "reject",
            Self::Resume => "resume",
            Self::Resolve => "resolve",
            Self::Dismiss => "dismiss",
            Self::Retarget { .. } => "retarget",
            Self::Accept => "accept",
            Self::Share => "share",
            Self::Take { .. } => "take",
            Self::Decline { .. } => "decline",
            Self::Restrict { .. } => "restrict",
        }
    }

    /// Whether this gesture is one of the view's source.
    fn fits(&self, v: &InboxItem) -> bool {
        use ViewSource as S;
        match (self, v.source) {
            (Self::Allow | Self::Deny { .. }, S::Permission | S::Plan) => true,
            (Self::Always, S::Permission) => v.request.as_ref().is_some_and(|r| r.can_always),
            (Self::Answer { .. }, S::Question) => true,
            (Self::Approve | Self::Reject { .. }, S::TicketReview) => true,
            (Self::Resume, S::TicketBlocked) => v.column == Some(Column::Doing) && !v.conflict,
            (Self::Resolve | Self::Dismiss, S::TicketBlocked) => v.conflict,
            (Self::Retarget { .. }, S::TicketBlocked) => v.other_line.is_some(),
            (Self::Accept, S::TeamAccept | S::Scheduled | S::TeamProposal) => true,
            (Self::Decline { .. }, S::TeamProposal | S::TeamProject) => true,
            (Self::Accept | Self::Restrict { .. }, S::TeamProject) => true,
            (Self::Accept | Self::Decline { .. }, S::TeamAdmission) => true,
            (Self::Accept | Self::Decline { .. }, S::ServerRecovery | S::ServerEntry) => true,
            (Self::Take { .. }, S::Handoff) => true,
            _ => false,
        }
    }
}

/// What the box keeps of its views: their « Plus tard », and the squad lead's marks (ESC-557).
#[derive(Debug, Default)]
pub struct ViewSnoozes {
    pub until: BTreeMap<String, i64>,
    pub marks: BTreeMap<String, ViewMark>,
}

impl ViewSnoozes {
    /// A ticket moved (its column, a conflict): the marks on its views fall, whether the box was read between or not.
    /// Called by the move itself, under the tickets' lock (`Core::edit_ticket_with`), never by its fact: the bus
    /// hands a fact to its sinks later, on its own thread, and the fact of the move into « À tester » would drop the
    /// mark the squad lead left after it (ESC-621). Whether one fell.
    pub fn forget_ticket(&mut self, ticket_id: &str) -> bool {
        let ticket = self.marks.remove(&format!("ticket:{ticket_id}")).is_some();
        let blocked = self.marks.remove(&format!("blocked:{ticket_id}")).is_some();
        ticket || blocked
    }
}

/// The longest note of a mark, in characters.
pub const MARK_NOTE_MAX: usize = 200;

/// Who leaves a mark on a view: an agent of Escouade (its id), or Claude outside Escouade.
#[derive(Debug, Clone)]
pub struct Marker {
    pub agent: Option<String>,
    pub name: String,
}

/// Why the squad lead does not settle a view itself (`settle_inbox_view`), or does not take it in
/// hand (`claim_inbox_view`): what stays the user's gesture, or what is answered, not ticked.
pub(crate) fn not_markable(source: ViewSource, settle: bool) -> Option<String> {
    match source {
        ViewSource::TeamAccept => Some(tr!(
            "Accepter le texte qu’un collègue a écrit reste le geste de l’utilisateur : cette ligne n’est ni prise en charge ni cochée par un agent.",
            "Accepting a text a teammate wrote stays the user’s gesture: this line is neither taken in hand nor ticked by an agent."
        )),
        ViewSource::TeamProposal => Some(tr!(
            "Répondre à une proposition de l’Overseer d’équipe reste le geste de l’utilisateur : cette ligne n’est ni prise en charge ni cochée par un agent.",
            "Answering a proposal of the team’s Overseer stays the user’s gesture: this line is neither taken in hand nor ticked by an agent."
        )),
        ViewSource::TeamAdmission => Some(tr!(
            "Faire entrer quelqu’un dans l’équipe, ou le refuser, reste le geste d’un administrateur : cette ligne n’est ni prise en charge ni cochée par un agent.",
            "Letting someone into the team, or refusing them, stays an administrator’s gesture: this line is neither taken in hand nor ticked by an agent."
        )),
        ViewSource::ServerRecovery | ViewSource::ServerEntry => Some(tr!(
            "Répondre à ce qu’une équipe demande à son serveur reste le geste de qui le gère : cette ligne n’est ni prise en charge ni cochée par un agent.",
            "Answering what a team asks of its server stays the gesture of whoever manages it: this line is neither taken in hand nor ticked by an agent."
        )),
        ViewSource::TeamProject => Some(tr!(
            "Accepter ou refuser le projet qu’un membre propose à l’équipe reste le geste d’un administrateur : cette ligne n’est ni prise en charge ni cochée par un agent.",
            "Accepting or refusing the project a member proposes to the team stays an administrator’s gesture: this line is neither taken in hand nor ticked by an agent."
        )),
        ViewSource::Scheduled => Some(tr!(
            "Accepter une tâche programmée par un agent reste le geste de l’utilisateur : cette ligne n’est ni prise en charge ni cochée par un agent.",
            "Accepting a task an agent scheduled stays the user’s gesture: this line is neither taken in hand nor ticked by an agent."
        )),
        ViewSource::Review => Some(tr!(
            "Cette relecture, l’hébergeur la demande à l’utilisateur : elle reste la sienne, ni prise en charge ni cochée par un agent.",
            "The code host asks this review of the user: it stays theirs, neither taken in hand nor ticked by an agent."
        )),
        ViewSource::Permission | ViewSource::Question | ViewSource::Plan if settle => Some(tr!(
            "Un agent arrêté attend une réponse, pas une coche : réponds-y (answer_permission, answer_question) ou laisse-la à l’utilisateur.",
            "A stopped agent waits for an answer, not a tick: answer it (answer_permission, answer_question) or leave it to the user."
        )),
        _ => None,
    }
}

/// A mark's note, checked: one line, said, short, no secret.
fn mark_note(note: &str) -> Result<String> {
    let note = crate::asks::one_line(note);
    if note.is_empty() {
        bail!(tr!(
            "Dis en une phrase ce que tu fais ou comment c’est réglé (note) : l’utilisateur la lit dans sa boîte.",
            "Say in one sentence what you are doing or how it was settled (note): the user reads it in their box."
        ));
    }
    if note.chars().count() > MARK_NOTE_MAX {
        bail!(tr!(
            "La note tient en {MARK_NOTE_MAX} caractères.",
            "The note fits in {MARK_NOTE_MAX} characters."
        ));
    }
    if crate::asks::looks_secret(&note) {
        bail!(tr!(
            "Ce texte ressemble à un secret (une clé ou un jeton) : ne le mets pas dans la boîte.",
            "This text looks like a secret (a key or a token): don’t put it in the box."
        ));
    }
    Ok(note)
}

/// The first line that says something, cut to the 140 characters of a request's title.
pub(crate) fn first_line(s: &str) -> String {
    let line = s
        .lines()
        .map(|l| l.trim().trim_start_matches('#').trim())
        .find(|l| !l.is_empty())
        .unwrap_or("");
    let mut out: String = line.chars().take(140).collect();
    if line.chars().count() > 140 {
        out.pop();
        out.push('…');
    }
    out
}

fn kind_of(view: &PendingView) -> ViewSource {
    match (view.kind.as_str(), view.tool.as_str()) {
        ("question", _) => ViewSource::Question,
        (_, "ExitPlanMode") => ViewSource::Plan,
        _ => ViewSource::Permission,
    }
}

fn same_login(a: &str, b: &str) -> bool {
    !a.is_empty() && a.eq_ignore_ascii_case(b)
}

/// The order of the list: the blocking first, then the others, the oldest first; put off last.
fn ordered(views: &mut [InboxItem]) {
    views.sort_by(|a, b| {
        (
            a.snoozed_until.is_some(),
            a.mark.is_some(),
            !a.blocking(),
            a.since,
            &a.key,
        )
            .cmp(&(
                b.snoozed_until.is_some(),
                b.mark.is_some(),
                !b.blocking(),
                b.since,
                &b.key,
            ))
    });
}

impl Core {
    /// The views of every project, as the state has them now; their « Plus tard » applied, those
    /// whose time came back taken out of it.
    pub async fn inbox_view_items(self: &Arc<Self>) -> Vec<InboxItem> {
        let projects = self.projects.read().clone();
        let known: HashSet<&str> = projects.iter().map(|p| p.id.as_str()).collect();
        let of = |id: &str| {
            projects
                .iter()
                .find(|p| p.id == id)
                .map(|p| (p.id.clone(), p.name.clone(), p.private))
        };
        // The board's target branch of a project (ESC-552: a ticket's own is said when it differs).
        let board_of = |id: &str| {
            projects
                .iter()
                .find(|p| p.id == id)
                .map(|p| p.board.target.trim())
        };
        let mut views = Vec::new();

        // The requests agents stopped for, as their cards in the conversation have them: those of a
        // process that is still there (in the Claude Code view, its terminal asks).
        let keys: BTreeMap<String, String> = self
            .tickets
            .read()
            .iter()
            .map(|t| (t.id.clone(), t.key.clone()))
            .collect();
        let handles: Vec<_> = self.agents.read().values().cloned().collect();
        for h in handles {
            let rt = h.lock();
            let m = &rt.meta;
            if m.archived || m.terminal || rt.proc.is_none() {
                continue;
            }
            let Some((pid, pname, private)) = of(&m.project_id) else {
                continue;
            };
            for w in rt.waiting() {
                let source = kind_of(&w.view);
                let mut v = InboxItem::new(
                    format!("req:{}:{}", m.id, w.view.id),
                    source,
                    ViewGroup::Stopped,
                    (&pid, &pname, private),
                );
                v.title = match source {
                    ViewSource::Question => w
                        .view
                        .questions
                        .first()
                        .map(|q| first_line(&q.question))
                        .unwrap_or_default(),
                    _ => first_line(&w.view.arg),
                };
                v.since = w.since;
                v.agent_id = Some(m.id.clone());
                v.agent_name = Some(m.name.clone());
                v.ticket_id = m.ticket_id.clone();
                v.ticket_key = m.ticket_id.as_ref().and_then(|t| keys.get(t).cloned());
                v.request = Some(w.view);
                views.push(v);
            }
        }

        // The tickets « À tester » and the blocked ones, as the board shows them.
        let tickets = self.tickets.read().clone();
        // The agents a teammate passes to this machine (TS-17).
        for t in &tickets {
            let Some(h) = t
                .team
                .as_ref()
                .and_then(|x| x.handoff.as_ref())
                .filter(|h| h.incoming)
            else {
                continue;
            };
            let Some((pid, pname, private)) = of(&t.project_id) else {
                continue;
            };
            let mut v = InboxItem::new(
                format!("handoff:{}", t.id),
                ViewSource::Handoff,
                ViewGroup::Today,
                (&pid, &pname, private),
            );
            v.title = first_line(&t.title);
            v.since = h.at;
            v.ticket_id = Some(t.id.clone());
            v.ticket_key = Some(t.key.clone());
            v.column = Some(t.column);
            v.agent_name = Some(h.agent.clone());
            v.by = Some(h.from_name.clone());
            v.engine = Some(h.engine.clone());
            v.branch = Some(h.branch.clone());
            views.push(v);
        }
        // The tickets of the team assigned to the user with a teammate's text not accepted (ESC-645): its key names the
        // writes read, so that one changed meanwhile is refused, never accepted unread.
        for t in &tickets {
            let Some(tt) = t
                .team
                .as_ref()
                .filter(|x| t.column == Column::Todo && x.awaits_accept())
            else {
                continue;
            };
            let Some((pid, pname, private)) = of(&t.project_id) else {
                continue;
            };
            let sign = tt.foreign.join(",");
            let mut v = InboxItem::new(
                format!(
                    "accept:{}:{}",
                    t.id,
                    crate::teamboard::text_print(&tt.foreign)
                ),
                ViewSource::TeamAccept,
                ViewGroup::Today,
                (&pid, &pname, private),
            );
            v.title = first_line(&t.title);
            v.since = t.created_at;
            v.ticket_id = Some(t.id.clone());
            v.ticket_key = Some(t.key.clone());
            v.column = Some(t.column);
            v.by = Some(if tt.written_by.is_empty() {
                tr!("un collègue", "a teammate")
            } else {
                tt.written_by.join(", ")
            });
            v.sign = sign;
            views.push(v);
        }
        // The proposals of the team's Overseer to this member (OE-3), as the last reading of its Kanban found them.
        for (project_id, list) in self.team_proposals.lock().iter() {
            let Some((pid, pname, private)) = of(project_id) else {
                continue;
            };
            for pr in list {
                let mut v = InboxItem::new(
                    format!("proposal:{project_id}:{}", pr.object),
                    ViewSource::TeamProposal,
                    ViewGroup::Today,
                    (&pid, &pname, private),
                );
                v.title = first_line(&pr.text);
                v.since = pr.at;
                v.ticket_id = tickets
                    .iter()
                    .find(|t| {
                        t.project_id == *project_id
                            && !pr.ticket.is_empty()
                            && t.team.as_ref().is_some_and(|x| x.object == pr.ticket)
                    })
                    .map(|t| t.id.clone());
                v.ticket_key = (!pr.key.is_empty()).then(|| pr.key.clone());
                v.by = Some(pr.by.clone());
                v.proposal = Some(pr.kind);
                views.push(v);
            }
        }
        // A connector cut for more than 10 minutes that a project needs (RP-5): one view per connector, on the first
        // of its projects; its key holds since when, so that a new cut is a new view (its « Plus tard » not carried).
        let down = self.down_connectors_now();
        self.private_network.note_served(
            &down
                .iter()
                .map(|d| (d.id.clone(), d.since, d.projects.clone()))
                .collect::<Vec<_>>(),
        );
        for d in down {
            let Some((pid, pname, private)) = projects
                .iter()
                .find(|p| d.projects.contains(&p.id))
                .map(|p| (p.id.clone(), p.name.clone(), p.private))
            else {
                continue;
            };
            let mut v = InboxItem::new(
                format!("connector:{}:{}", d.id, d.since),
                ViewSource::Connector,
                ViewGroup::Today,
                (&pid, &pname, private),
            );
            v.title = first_line(&d.name);
            v.since = d.since as i64;
            v.sign = d.since.to_string();
            v.connector = Some(d);
            views.push(v);
        }
        // The scheduled tasks an agent made or changed (ESC-647): their key holds what the user reads, so that one
        // changed meanwhile is refused, never accepted unread.
        // The projects members propose to a team of this administrator (TU-3), as this device read them last: of no
        // project of this device, their place is the team.
        for ask in self.team_project_asks() {
            let mut v = InboxItem::new(
                format!("teamproject:{}:{}", ask.team, ask.proposal.id),
                ViewSource::TeamProject,
                ViewGroup::Today,
                ("", &ask.team_name, false),
            );
            v.title = first_line(&ask.proposal.name);
            v.since = i64::try_from(ask.proposal.at.saturating_mul(1000)).unwrap_or(0);
            v.by = (!ask.proposal.author.trim().is_empty()).then(|| ask.proposal.author.clone());
            v.sign = ask.proposal.id.clone();
            v.team_project = Some(ask);
            views.push(v);
        }
        // The requests to enter a team by one of this device's invitations (TU-6), as it read them last: of no project
        // of this device, their place is the team. Their key holds the six words: other words are another request.
        if let Some(teams) = self.teams_link() {
            // What waits on the servers this computer's account runs (MT-10), as it read them last.
            for s in teams.managed() {
                let place =
                    |v: &mut InboxItem, team: &str, name: &Option<String>, at: i64, id: &str| {
                        v.title = name.clone().unwrap_or_else(|| team.to_string());
                        v.since = at.saturating_mul(1000);
                        v.sign = id.to_string();
                    };
                for r in s.recoveries {
                    let mut v = InboxItem::new(
                        format!("serverrecovery:{}:{}", s.server, r.id),
                        ViewSource::ServerRecovery,
                        ViewGroup::Today,
                        ("", &s.server, false),
                    );
                    place(&mut v, &r.team, &r.team_name, r.at, &r.id);
                    v.server_recovery = Some(ServerRecoveryAsk {
                        server: s.server.clone(),
                        recovery: r,
                    });
                    views.push(v);
                }
                for e in s.entries {
                    let mut v = InboxItem::new(
                        format!("serverentry:{}:{}", s.server, e.id),
                        ViewSource::ServerEntry,
                        ViewGroup::Today,
                        ("", &s.server, false),
                    );
                    place(&mut v, &e.team, &e.team_name, e.asked_at, &e.id);
                    v.server_entry = Some(ServerEntryAsk {
                        server: s.server.clone(),
                        entry: e,
                    });
                    views.push(v);
                }
            }
            for t in teams.list_known() {
                for a in teams.admissions_view(&t.id).await {
                    let mut v = InboxItem::new(
                        format!(
                            "teamadmission:{}:{}:{}",
                            t.id,
                            a.invitation,
                            a.words.join("-")
                        ),
                        ViewSource::TeamAdmission,
                        ViewGroup::Today,
                        ("", &t.name, false),
                    );
                    v.title = t.name.clone();
                    v.sign = a.words.join(" ");
                    v.team_admission = Some(TeamAdmissionAsk {
                        team: t.id.clone(),
                        team_name: t.name.clone(),
                        admission: a,
                    });
                    views.push(v);
                }
                // Those by the team code (MT-6), an administrator's: shown once proved on this device.
                let server = teams.place_of(&t.id).map(|p| p.1).unwrap_or_default();
                for r in teams.requests_view(&t.id) {
                    let mut v = InboxItem::new(
                        crate::teams::request_key(&t.id, &r.id),
                        ViewSource::TeamAdmission,
                        ViewGroup::Today,
                        ("", &t.name, false),
                    );
                    v.title = first_line(&r.name);
                    v.since = r.at.saturating_mul(1000);
                    v.by = Some(r.name.clone());
                    v.sign = r.id.clone();
                    v.team_request = Some(crate::teams::TeamRequestAsk {
                        team: t.id.clone(),
                        team_name: t.name.clone(),
                        server: server.clone(),
                        request: r,
                    });
                    views.push(v);
                }
            }
        }
        for sv in self.scheduled_views() {
            let st = &sv.task;
            if !st.awaiting {
                continue;
            }
            let Some((pid, pname, private)) = of(&st.project_id) else {
                continue;
            };
            let print = crate::scheduled::scheduled_print(st);
            let mut v = InboxItem::new(
                format!("scheduled:{}:{print}", st.id),
                ViewSource::Scheduled,
                ViewGroup::Today,
                (&pid, &pname, private),
            );
            v.title = first_line(&st.title);
            v.since = st.author.as_ref().map_or(st.created_at, |a| a.at);
            v.agent_id = st.author.as_ref().map(|a| a.agent_id.clone());
            v.agent_name = st.author.as_ref().map(|a| a.agent_name.clone());
            v.by = v.agent_name.clone();
            v.ticket_key = st.author.as_ref().and_then(|a| a.ticket_key.clone());
            let next = crate::scheduled::parse(&st.rhythm).ok().and_then(|c| {
                crate::scheduled::next_after(&c, self.schedule_clock.now(), &chrono::Local)
            });
            v.scheduled = Some(ScheduledAsk {
                task_id: st.id.clone(),
                rhythm: st.rhythm.clone(),
                cron: crate::scheduled::cron_of(&st.rhythm)
                    .unwrap_or_else(|_| st.rhythm.cron.clone()),
                description: st.description.clone(),
                criteria: st.criteria.clone(),
                catch_up: st.catch_up,
                next,
            });
            v.sign = print;
            views.push(v);
        }
        for t in &tickets {
            if t.shared.as_ref().is_some_and(|s| s.hidden) || t.column == Column::Done {
                continue;
            }
            let Some((pid, pname, private)) = of(&t.project_id) else {
                continue;
            };
            let (source, key) = if t.blocked.is_some() {
                (ViewSource::TicketBlocked, format!("blocked:{}", t.id))
            } else if t.column == Column::Review {
                (ViewSource::TicketReview, format!("ticket:{}", t.id))
            } else {
                continue;
            };
            let mut v = InboxItem::new(key, source, ViewGroup::Today, (&pid, &pname, private));
            v.title = first_line(&t.title);
            v.since = t.review_at.or(t.started_at).unwrap_or(t.created_at);
            v.ticket_id = Some(t.id.clone());
            v.ticket_key = Some(t.key.clone());
            v.column = Some(t.column);
            v.blocked = t.blocked.clone();
            v.conflict = t.conflict;
            v.partial = t.partial;
            v.target = Some(t.target.trim().to_string())
                .filter(|own| !own.is_empty() && Some(own.as_str()) != board_of(&t.project_id));
            v.other_line = t.other_line.clone();
            // What a mark holds of it: its time « À tester » (it comes back with another), or its
            // block as it is.
            v.sign = match source {
                ViewSource::TicketReview => format!("review:{}", t.review_at.unwrap_or(0)),
                _ => format!(
                    "blocked:{:?}:{}:{}",
                    t.column,
                    t.conflict,
                    t.blocked.as_deref().unwrap_or_default()
                ),
            };
            if let Some(a) = t.agent_id.as_deref().and_then(|a| self.agent(a).ok()) {
                let rt = a.lock();
                v.agent_id = Some(rt.meta.id.clone());
                v.agent_name = Some(rt.meta.name.clone());
            }
            views.push(v);
        }

        // The reviews the host asks of the user, in the lists as they were last read (never read
        // for the box: it says what the views « Pull requests » and « Vue d’ensemble » last saw).
        let lists: Vec<(String, crate::prview::ProjectPrs)> = self
            .pr_lists
            .lock()
            .iter()
            .filter(|(p, _)| known.contains(p.as_str()))
            .filter_map(|(p, l)| l.read.as_ref().map(|r| (p.clone(), r.2.clone())))
            .collect();
        for (p, list) in lists {
            let Some((pid, pname, private)) = of(&p) else {
                continue;
            };
            for pr in &list.prs {
                let open = pr.state == crate::forge::PrState::Open && !pr.draft;
                let asked = pr.reviewers.iter().any(|r| same_login(r, &list.me));
                if !open || !asked || same_login(&pr.author, &list.me) {
                    continue;
                }
                let mut v = InboxItem::new(
                    format!("review:{pid}:{}:{}", pr.host_repo.to_lowercase(), pr.number),
                    ViewSource::Review,
                    ViewGroup::Today,
                    (&pid, &pname, private),
                );
                v.title = first_line(&pr.title);
                v.since = (pr.created as i64).saturating_mul(1000);
                v.number = Some(pr.number);
                v.url = Some(pr.url.clone());
                v.word = Some(list.word.clone());
                views.push(v);
            }
        }

        // « Plus tard »: those whose time came back return; those whose view went are forgotten.
        // The squad lead's marks (ESC-557) fall with their view, or once its source changed.
        let now = now_ms();
        let present: HashSet<String> = views.iter().map(|v| v.key.clone()).collect();
        let signs: HashMap<String, String> = views
            .iter()
            .map(|v| (v.key.clone(), v.sign.clone()))
            .collect();
        let changed = {
            let mut s = self.inbox_snoozes.lock();
            let before = (s.until.len(), s.marks.len());
            s.until.retain(|k, t| *t > now && present.contains(k));
            s.marks
                .retain(|k, m| signs.get(k).is_some_and(|sign| *sign == m.sign));
            for v in views.iter_mut() {
                if !v.blocking() {
                    v.snoozed_until = s.until.get(&v.key).copied();
                }
                v.mark = s.marks.get(&v.key).cloned();
            }
            before != (s.until.len(), s.marks.len())
        };
        if changed {
            self.request_save();
        }
        for v in views.iter_mut().filter(|v| v.request.is_some()) {
            v.advice = self.overseer_advice(&v.key);
        }
        ordered(&mut views);
        views
    }

    /// `inbox_views`: the views of a project or of all, and the counts of every project. Nothing
    /// while the MCP server is off.
    pub async fn inbox_views(self: &Arc<Self>, project_id: Option<&str>) -> InboxViews {
        if !self.inbox_enabled() {
            return InboxViews {
                enabled: false,
                views: Vec::new(),
                blocking: 0,
                total: 0,
            };
        }
        let all = self.inbox_view_items().await;
        let blocking = all.iter().filter(|v| v.blocking()).count();
        let asks = self
            .asks
            .lock()
            .list
            .iter()
            .filter(|a| a.state == crate::asks::AskState::Open)
            .count();
        let total = asks + all.iter().filter(|v| v.waiting()).count();
        InboxViews {
            enabled: true,
            views: all
                .into_iter()
                .filter(|v| project_id.is_none_or(|p| v.project_id == p))
                .collect(),
            blocking,
            total,
        }
    }

    /// The view `key` as it is now; an error that says it was settled elsewhere when it is gone.
    pub(crate) async fn inbox_view(self: &Arc<Self>, key: &str) -> Result<InboxItem> {
        if !self.inbox_enabled() {
            bail!(tr!(
                "La boîte « À toi » est fermée avec le serveur MCP : allume-le dans Réglages › Agents › Piloter Escouade.",
                "The “Your turn” box is closed with the MCP server: turn it on in Settings › Agents › Drive Escouade."
            ));
        }
        self.inbox_view_items()
            .await
            .into_iter()
            .find(|v| v.key == key)
            .ok_or_else(|| {
                anyhow!(tr!(
                    "C’est déjà réglé ailleurs : la boîte se met à jour.",
                    "It was already settled elsewhere: the box is updating."
                ))
            })
    }

    /// `inbox_view_act`: a gesture on a view, the one of its source, on the view the user read
    /// (one settled meanwhile is refused). Its source then knows it: the agent goes on, the ticket
    /// moves, the decision is accepted, the docs are shared.
    pub async fn inbox_view_act(self: &Arc<Self>, key: &str, act: ViewAct) -> Result<()> {
        // From the car (CAR-1, § 7.1): refuse, answer a question, send back, cancel; never a green light.
        if !matches!(
            act,
            ViewAct::Deny { .. }
                | ViewAct::Answer { .. }
                | ViewAct::Reject { .. }
                | ViewAct::Dismiss
        ) {
            self.car_gate()?;
        }
        let v = self.inbox_view(key).await?;
        if !act.fits(&v) {
            bail!(tr!(
                "Ce geste ne va pas avec cette ligne de la boîte.",
                "This gesture doesn’t go with this line of the box."
            ));
        }
        let name = act.name();
        let ticket = || v.ticket_id.clone().unwrap_or_default();
        let request = || {
            (
                v.agent_id.clone().unwrap_or_default(),
                v.request.as_ref().map(|r| r.id.clone()).unwrap_or_default(),
            )
        };
        match act {
            ViewAct::Allow | ViewAct::Always => {
                let (agent, req) = request();
                let how = if act == ViewAct::Always {
                    "always"
                } else {
                    "allow"
                };
                self.answer_permission(&agent, &req, how, None)?;
            }
            ViewAct::Deny { message } => {
                let (agent, req) = request();
                self.answer_permission(&agent, &req, "deny", message)?;
            }
            ViewAct::Answer { answers } => {
                let (agent, req) = request();
                self.answer_question(&agent, &req, answers)?;
            }
            ViewAct::Approve => {
                self.ticket_approve(&ticket()).await?;
                self.telemetry
                    .track(crate::telemetry::Event::TicketApproved);
            }
            ViewAct::Reject { comment } => self.ticket_reject(&ticket(), &comment).await?,
            ViewAct::Resume => self.ticket_resume(&ticket()).await?,
            ViewAct::Resolve => self.ticket_resolve_conflict(&ticket()).await?,
            ViewAct::Dismiss => self.ticket_dismiss(&ticket())?,
            ViewAct::Retarget { target } => {
                self.ticket_set_target(&ticket(), &target).await?;
            }
            // A teammate's text accepted (ESC-645): the writes of this view, the ones the user read; changed since,
            // its key changed too and this one was refused above.
            ViewAct::Accept if v.source == ViewSource::TeamAccept => {
                let seen: Vec<String> = v
                    .sign
                    .split(',')
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .collect();
                self.team_accept(&ticket(), &seen)?;
            }
            // A task an agent scheduled (ESC-647), as the user read it: changed since, its key changed and this one
            // was refused above; the print is checked again under the tasks' lock.
            ViewAct::Accept if v.source == ViewSource::Scheduled => {
                let id = v
                    .scheduled
                    .as_ref()
                    .map(|s| s.task_id.clone())
                    .unwrap_or_default();
                self.scheduled_accept(&id, Some(&v.sign))?;
            }
            // A proposal of the team's Overseer (OE-3): the member's answer, written in the project's journal.
            ViewAct::Accept if v.source == ViewSource::TeamProposal => {
                self.team_proposal_answer(&v, true).await?;
            }
            // A project a member proposes (TU-3): an administrator's answer, written in the team's stream.
            ViewAct::Accept | ViewAct::Restrict { .. } | ViewAct::Decline { .. }
                if v.source == ViewSource::TeamProject =>
            {
                let ask = v
                    .team_project
                    .as_ref()
                    .ok_or_else(|| anyhow!("the proposal"))?;
                let answer = match act {
                    ViewAct::Decline { reason } => crate::teampropose::ProposalAnswer {
                        accept: false,
                        members: None,
                        reason,
                    },
                    ViewAct::Restrict { members } => crate::teampropose::ProposalAnswer {
                        accept: true,
                        members: Some(members),
                        reason: None,
                    },
                    _ => crate::teampropose::ProposalAnswer {
                        accept: true,
                        ..Default::default()
                    },
                };
                self.team_project_answer(&ask.team, &ask.proposal.id, answer)
                    .await?;
            }
            // A request to enter a team (TU-6): « Faire entrer » with the six words shown (the desktop's only, as
            // `team_admit`), or « Refuser ».
            ViewAct::Accept | ViewAct::Decline { .. } if v.source == ViewSource::TeamAdmission => {
                let teams = self.teams_link().ok_or_else(|| anyhow!("the teams"))?;
                let accept = matches!(act, ViewAct::Accept);
                if accept
                    && !matches!(
                        crate::remoteapi::current(),
                        crate::remoteapi::Client::Window
                    )
                {
                    bail!(tr!(
                        "On fait entrer quelqu’un depuis l’ordinateur.",
                        "Someone is let in from the computer."
                    ));
                }
                // By the team code (MT-6): one click, refused here when the team verifies each arrival (the words are
                // found on the request itself, `team_request_admit`).
                if let Some(ask) = v.team_request.as_ref() {
                    let id = &ask.request.id;
                    if accept {
                        escouade_team::client::patiently(teams.request_admit(&ask.team, id, None))
                            .await
                            .map_err(|e| anyhow!(e))?;
                    } else {
                        escouade_team::client::patiently(
                            teams.request_refuse(&ask.team, id, false),
                        )
                        .await
                        .map_err(|e| anyhow!(e))?;
                    }
                } else if let (Some(ask), true) = (v.team_admission.as_ref(), accept) {
                    let a = &ask.admission;
                    teams
                        .admit(&ask.team, &a.invitation, &a.words)
                        .await
                        .map_err(|e| anyhow!(e))?;
                } else {
                    let ask = v
                        .team_admission
                        .as_ref()
                        .ok_or_else(|| anyhow!("the request"))?;
                    teams
                        .refuse(&ask.team, &ask.admission.invitation)
                        .await
                        .map_err(|e| anyhow!(e))?;
                }
            }
            // What a team asks of the server this computer's account runs (MT-10): by its window alone, as an admission.
            ViewAct::Accept | ViewAct::Decline { .. }
                if matches!(
                    v.source,
                    ViewSource::ServerRecovery | ViewSource::ServerEntry
                ) =>
            {
                if !matches!(
                    crate::remoteapi::current(),
                    crate::remoteapi::Client::Window
                ) {
                    bail!(tr!(
                        "Un serveur d’équipe se gère depuis l’ordinateur de qui le gère.",
                        "A team server is managed from the computer of whoever manages it."
                    ));
                }
                let teams = self.teams_link().ok_or_else(|| anyhow!("the teams"))?;
                let (server, id) = match (&v.server_recovery, &v.server_entry) {
                    (Some(r), _) => (&r.server, &r.recovery.id),
                    (_, Some(e)) => (&e.server, &e.entry.id),
                    _ => bail!("the request"),
                };
                teams
                    .server_settle(server, id, matches!(act, ViewAct::Accept))
                    .await
                    .map_err(|e| anyhow!(e))?;
            }
            ViewAct::Decline { .. } => self.team_proposal_answer(&v, false).await?,
            // Only a project a member proposes is restricted (`fits` refused it above otherwise).
            ViewAct::Restrict { .. } => bail!("restrict"),
            // A decision to accept, the docs to share: gone with the Docs' core (ESC-848); `fits` refused them above.
            ViewAct::Accept | ViewAct::Share => bail!("{name}"),
            ViewAct::Take { engine } => {
                self.team_handoff_take(&ticket(), engine).await?;
            }
        }
        log::info!("inbox view {} {name}", v.source_name());
        self.telemetry
            .track(crate::telemetry::Event::InboxViewSettled {
                source: v.source_name(),
                act: name,
            });
        self.inbox_view_told(&v.project_id);
        Ok(())
    }

    /// « Plus tard » on a view: out of the box until `until` (ms), its source untouched; None
    /// brings it back now. Never a request an agent stopped for: its agent waits.
    pub async fn inbox_view_snooze(self: &Arc<Self>, key: &str, until: Option<i64>) -> Result<()> {
        let v = self.inbox_view(key).await?;
        if v.blocking() {
            bail!(tr!(
                "Ton agent s’est arrêté pour cette demande : elle ne se reporte pas, elle attend ta réponse.",
                "Your agent stopped for this request: it is not put off, it waits for your answer."
            ));
        }
        {
            let mut s = self.inbox_snoozes.lock();
            match until {
                Some(t) if t > now_ms() => {
                    s.until.insert(key.to_string(), t);
                }
                _ => {
                    s.until.remove(key);
                }
            }
        }
        self.request_save();
        self.inbox_view_told(&v.project_id);
        Ok(())
    }

    /// `claim_inbox_view` (ESC-557): the squad lead takes the view in hand, with what it does (« vérification en
    /// cours, chaîne de tests »). It no longer counts as waiting for the user and shows apart, its note and its time;
    /// the user may still act on it. It falls once its source changes, or given back (`inbox_view_release`).
    pub async fn inbox_view_claim(
        self: &Arc<Self>,
        key: &str,
        by: &Marker,
        note: &str,
    ) -> Result<InboxItem> {
        let v = self.inbox_view(key).await?;
        if let Some(why) = not_markable(v.source, false) {
            bail!(why);
        }
        if v.mark.as_ref().is_some_and(|m| m.kind == MarkKind::Settled) {
            bail!(tr!(
                "Cette ligne est déjà cochée comme réglée : elle n’attend plus personne.",
                "This line is already ticked as settled: it no longer waits for anyone."
            ));
        }
        self.inbox_mark(v, by, note, MarkKind::Claimed)
    }

    /// `settle_inbox_view` (ESC-557): the squad lead ticks as settled a view it settled another way (a ticket merged by
    /// hand, the decision of such a ticket), with how. Out of the box, into its trace, whence the user puts it back
    /// (`inbox_view_reopen`); its source untouched. Never what stays the user's gesture.
    pub async fn inbox_view_settle(
        self: &Arc<Self>,
        key: &str,
        by: &Marker,
        note: &str,
    ) -> Result<InboxItem> {
        let v = self.inbox_view(key).await?;
        if let Some(why) = not_markable(v.source, true) {
            bail!(why);
        }
        self.inbox_mark(v, by, note, MarkKind::Settled)
    }

    fn inbox_mark(
        self: &Arc<Self>,
        mut v: InboxItem,
        by: &Marker,
        note: &str,
        kind: MarkKind,
    ) -> Result<InboxItem> {
        let mark = ViewMark {
            kind,
            note: mark_note(note)?,
            by: by.agent.clone(),
            by_name: by.name.clone(),
            at: now_ms(),
            sign: v.sign.clone(),
        };
        self.inbox_snoozes
            .lock()
            .marks
            .insert(v.key.clone(), mark.clone());
        v.mark = Some(mark);
        self.request_save();
        log::info!(
            "inbox view {} {}",
            v.source_name(),
            match kind {
                MarkKind::Claimed => "claimed",
                MarkKind::Settled => "settled",
            }
        );
        self.inbox_view_told(&v.project_id);
        Ok(v)
    }

    /// The squad lead gives back a view it took in hand: it waits for the user again.
    pub async fn inbox_view_release(self: &Arc<Self>, key: &str) -> Result<InboxItem> {
        let mut v = self.inbox_view(key).await?;
        if v.mark.as_ref().is_none_or(|m| m.kind != MarkKind::Claimed) {
            bail!(tr!(
                "Personne ne s’occupe de cette ligne : il n’y a rien à rendre.",
                "Nobody is on this line: there is nothing to give back."
            ));
        }
        self.inbox_unmark(&v);
        v.mark = None;
        log::info!("inbox view {} released", v.source_name());
        Ok(v)
    }

    /// `inbox_view_reopen`: the user puts back in the box a view the squad lead marked (« Remettre dans la boîte »).
    pub async fn inbox_view_reopen(self: &Arc<Self>, key: &str) -> Result<()> {
        let v = self.inbox_view(key).await?;
        if v.mark.is_none() {
            return Ok(());
        }
        self.inbox_unmark(&v);
        log::info!("inbox view {} put back", v.source_name());
        Ok(())
    }

    fn inbox_unmark(&self, v: &InboxItem) {
        self.inbox_snoozes.lock().marks.remove(&v.key);
        self.request_save();
        self.inbox_view_told(&v.project_id);
    }

    /// The window reads the box again: a view of this project changed.
    pub(crate) fn inbox_view_told(&self, project_id: &str) {
        self.hub.emit(UiEvent::Inbox {
            project_id: project_id.to_string(),
        });
    }
}

impl InboxItem {
    /// Its source, as the log and the statistics say it.
    pub fn source_name(&self) -> &'static str {
        match self.source {
            ViewSource::Permission => "permission",
            ViewSource::Question => "question",
            ViewSource::Plan => "plan",
            ViewSource::TicketReview => "ticketReview",
            ViewSource::TicketBlocked => "ticketBlocked",
            ViewSource::Decision => "decision",
            ViewSource::Docs => "docs",
            ViewSource::Review => "review",
            ViewSource::Handoff => "handoff",
            ViewSource::TeamAccept => "teamAccept",
            ViewSource::Scheduled => "scheduled",
            ViewSource::TeamProposal => "teamProposal",
            ViewSource::Connector => "connector",
            ViewSource::TeamProject => "teamProject",
            ViewSource::TeamAdmission => "teamAdmission",
            ViewSource::ServerRecovery => "serverRecovery",
            ViewSource::ServerEntry => "serverEntry",
        }
    }
}

/// The facts that change a view's source tell the window to read the box again: a request asked
/// or answered, an agent's status, a ticket's column or conflict, a decision proposed or accepted,
/// the docs written. The board's and the conversation's own events still tell their places.
pub struct ViewsSink {
    pub core: Weak<Core>,
}

impl crate::facts::Sink for ViewsSink {
    fn take(&self, fact: &Arc<crate::facts::Fact>) {
        use crate::facts::Body as B;
        let moves = matches!(
            fact.body,
            B::AgentStatus { .. }
                | B::AgentStopped { .. }
                | B::RequestPermission { .. }
                | B::RequestQuestion { .. }
                | B::RequestAnswered { .. }
                | B::TicketColumn { .. }
                | B::TicketApproved {}
                | B::TicketRejected { .. }
                | B::TicketConflict { .. }
                | B::TestsResult { .. }
                | B::DecisionProposed { .. }
                | B::DecisionAccepted { .. }
                | B::DocsWritten { .. }
                | B::DocsFiled { .. }
        );
        let Some(project) = fact.project.as_ref().filter(|_| moves) else {
            return;
        };
        // What the squad lead said of a ticket's views falls with its move itself (`ViewSnoozes::forget_ticket`), not
        // here: this fact comes later, and may come after a mark left on the view the move made (ESC-621).
        if let Some(core) = self.core.upgrade() {
            if core.inbox_enabled() {
                core.inbox_view_told(&project.id);
            }
        }
    }
}
