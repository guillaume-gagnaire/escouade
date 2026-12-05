//! The team's thread (OE-4, `docs/TEAM-OVERSEER.md` §6): where the members speak to the team's Overseer, and where it
//! answers and says what it did.
//!
//! - **Where it lives**: a stream of the server of its own ([`THREAD_STREAM`], a project id no client draws), open to
//!   the whole team, as the team's list of projects (TS-8). Each entry is an object sealed under the team's key of its
//!   epoch and **signed by the leaf of the device that writes it**. A message may name a project of the team (the
//!   thread « of a project » is the same discussion, read for that project). The server sees that an entry was
//!   written, its size and its hour; never what it says.
//! - **Who writes what** ([`Body::writer`]), judged on every device at the reading, whatever the server keeps: a
//!   member or an administrator says ([`Body::Say`]), asks to undo ([`Body::Undo`]) and withdraws an instruction
//!   ([`Body::Withdraw`], its author or an administrator); an administrator alone switches the Overseer on a machine
//!   ([`Body::Switch`]); a machine of the team (role of service, OE-1) alone writes the Overseer's answers, actions,
//!   instructions admitted and states, and the server keeps them only under the token of the lease of the team (OE-2,
//!   [`write_leased`]): a machine that lost the lease speaks no more in the Overseer's name.
//! - **Refused at the reading**: an entry whose seal or signature does not hold (forged by the server: no leaf of the
//!   team signed it), one of a writer its kind does not allow, one that does not pass [`check`]. **A device no longer in
//!   the team** (revoked, or its member gone): its entries are kept for the history but marked
//!   ([`Item::revoked`]), and nothing obeys them (the core of the machine reads only what is not).
//! - **An instruction** ([`Body::Directive`]) is written by the machine only when it admitted it (the guard of
//!   `src-tauri/src/overseer.rs`: the words quoted, the negations, 24 h, the last 20 messages); every device checks
//!   again that the message it quotes is an administrator's of its epoch. Whether its author is still an administrator
//!   when an action is done is the machine's to check (`teamoverseer::gate`).
//! - **A lying server**: the device reads again the last entry it read before reading on. Gone, it is a rollback;
//!   changed, a rewritten entry: the reading stops and says it. What was read stays.

use std::collections::{BTreeMap, BTreeSet};

use escouade_team_crypto::content::SealedObject;
use escouade_team_crypto::{DeviceKind, Identity, MemberId, ObjectId, ProjectId, Role};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub use crate::settings::Alarm;
use crate::team::Team;
use crate::wire::LeaseFenceWire;
use crate::{wire, CryptoError, Error};

/// The stream of the team's thread: a project id no client draws (16 bytes).
pub const THREAD_STREAM: ProjectId = ProjectId(*b"escouade/threads");

/// Where this device keeps what it read of the stream, in the team's encrypted base.
const STATE: &str = "thread";

/// The longest text of a message, an answer, an action.
pub const TEXT_MAX: usize = 4_000;
/// The longest words quoted, a summary, a reason.
pub const LINE_MAX: usize = 500;
/// The longest id (an action's `a-…`, an instruction's `c-…`, a tool's name, a state).
pub const ID_MAX: usize = 64;
/// The longest name an entry is signed with.
pub const NAME_MAX: usize = 120;
/// The entries kept for the screen (the most recent).
const KEPT: usize = 500;
/// The refusals kept (the most recent).
const KEPT_REFUSALS: usize = 50;
/// The instructions withdrawn kept (the most recent).
const KEPT_WITHDRAWN: usize = 50;

/// What an entry of the thread says.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Body {
    /// A member's message to the Overseer (typed, or said by the voice), about the team or one of its projects (the
    /// id of its journal, hex).
    Say {
        text: String,
        #[serde(default)]
        said: bool,
        #[serde(default)]
        project: Option<String>,
    },
    /// The Overseer's answer, to a message (its seq) or of itself.
    Answer {
        text: String,
        #[serde(default)]
        to: Option<u64>,
    },
    /// An action of the Overseer: what it did (its tool, in a few words), at whose message (its seq), what became of it,
    /// and until when it can be undone (ms).
    Action {
        action: String,
        tool: String,
        text: String,
        outcome: String,
        #[serde(default)]
        why: Option<String>,
        #[serde(default)]
        request: Option<u64>,
        #[serde(default)]
        undo_until: Option<u64>,
        #[serde(default)]
        project: Option<String>,
    },
    /// « Annuler » an action, asked by a member (the machine undoes it only for its asker or an administrator).
    Undo { action: String },
    /// What the machine made of an « Annuler »: undone, or refused and why.
    Undone {
        action: String,
        done: bool,
        #[serde(default)]
        why: Option<String>,
    },
    /// An administrator's durable instruction, admitted by the machine: the message it is born of (its seq), the words
    /// of it that give it, the actions it lets go out, a project of the team, its end (ms).
    Directive {
        directive: String,
        message: u64,
        quote: String,
        summary: String,
        actions: Vec<String>,
        #[serde(default)]
        project: Option<String>,
        #[serde(default)]
        until: Option<u64>,
    },
    /// An instruction withdrawn: by its author, an administrator, or the Overseer at their word.
    Withdraw { directive: String },
    /// An administrator switches the team's Overseer on a machine of the team (its member, hex), or off.
    Switch {
        on: bool,
        #[serde(default)]
        machine: Option<String>,
    },
    /// What a machine says of the Overseer: `held` (it runs here), `off` (it gave the lease back); and the last message
    /// of the thread it handled (its seq, OE-6): the machine that takes the lease after it reads the thread from there.
    State {
        state: String,
        text: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        seen: Option<u64>,
    },
}

/// Who may write a kind of entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Writer {
    /// An administrator or a member (a person, never a machine; nor a reader, when the team has them).
    Person,
    /// An administrator of the team.
    Admin,
    /// A machine of the team (role of service), under the lease of the team.
    Machine,
    /// A person, or the machine at their word.
    PersonOrMachine,
}

impl Body {
    pub fn writer(&self) -> Writer {
        match self {
            Body::Say { .. } | Body::Undo { .. } => Writer::Person,
            Body::Switch { .. } => Writer::Admin,
            Body::Withdraw { .. } => Writer::PersonOrMachine,
            Body::Answer { .. }
            | Body::Action { .. }
            | Body::Undone { .. }
            | Body::Directive { .. }
            | Body::State { .. } => Writer::Machine,
        }
    }
}

/// An entry as it is sealed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    /// When it was written (ms, its writer's clock).
    pub at: u64,
    /// The name its writer signs with (« Claire Martin », « build-1 »): shown beside the role the registry gives.
    #[serde(default)]
    pub by: String,
    pub body: Body,
}

/// An entry as this device read it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    /// Its number in the stream: the id of a message (« m-17 »).
    pub seq: u64,
    pub at: u64,
    pub body: Body,
    /// The name they signed with.
    #[serde(default)]
    pub by: String,
    /// Who wrote it: their member and their device (hex).
    pub member: String,
    pub device: String,
    /// Their role at the epoch of the entry: `admin`, `member`, `service`.
    pub role: String,
    /// The device is no longer in the team now (revoked, or its member gone): kept for the history, obeyed by none.
    #[serde(default)]
    pub revoked: bool,
}

/// An instruction in force, or withdrawn.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Directive {
    pub directive: String,
    /// The message it is born of (its seq), and the administrator who wrote it (member hex).
    pub message: u64,
    pub author: String,
    pub quote: String,
    pub summary: String,
    pub actions: Vec<String>,
    pub project: Option<String>,
    pub until: Option<u64>,
    /// When the machine admitted it, and its entry.
    pub at: u64,
    pub seq: u64,
    /// The machine that admitted it (member hex).
    pub machine: String,
    /// Withdrawn: by whom (member hex) and when.
    #[serde(default)]
    pub withdrawn: Option<(String, u64)>,
}

/// The last switch of an administrator.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Switch {
    pub on: bool,
    pub machine: Option<String>,
    /// The administrator (member hex).
    pub by: String,
    pub at: u64,
    pub seq: u64,
}

/// What a machine last said of the Overseer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MachineState {
    pub member: String,
    pub device: String,
    pub state: String,
    pub text: String,
    pub at: u64,
    pub seq: u64,
}

/// Why an entry of the stream was refused.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Refused {
    /// Its seal or its signature does not hold: forged, or of no device of the team.
    Unsigned,
    /// Its writer may not write it (a machine that says, a member who switches, a person who answers for the
    /// Overseer…).
    NotAllowed,
    /// What it says does not pass (`check`, or an instruction whose message is no administrator's).
    Bad { why: String },
    /// Its bytes do not decode.
    Unreadable { why: String },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Refusal {
    pub seq: u64,
    pub reason: Refused,
}

/// What this device keeps of the stream.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct State {
    items: Vec<Item>,
    directives: BTreeMap<String, Directive>,
    switch: Option<Switch>,
    machines: BTreeMap<String, MachineState>,
    refusals: Vec<Refusal>,
    cursor: u64,
    last: Option<(u64, [u8; 32])>,
    alarm: Option<Alarm>,
    handled: u64,
}

/// The thread as this device read it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    /// The entries, the oldest first (the last [`KEPT`]).
    pub items: Vec<Item>,
    /// The instructions in force, then those withdrawn (the most recent first).
    pub directives: Vec<Directive>,
    pub switch: Option<Switch>,
    /// What each machine last said, the most recent first.
    pub machines: Vec<MachineState>,
    pub refusals: Vec<Refusal>,
    pub alarm: Option<Alarm>,
    /// The highest seq read.
    pub cursor: u64,
    /// The last message a machine of the team said it handled (OE-6, §7.1): its answer's, its action's, its
    /// instruction's, or the mark of its state. The machine that takes the lease reads the thread from there.
    #[serde(default)]
    pub handled: u64,
}

fn view_of(state: &State, current: Option<&BTreeSet<[u8; 16]>>) -> View {
    let revoked = |device: &str| {
        current.is_some_and(|c| {
            let mut d = [0u8; 16];
            hex::decode_to_slice(device, &mut d).is_err() || !c.contains(&d)
        })
    };
    let items = state
        .items
        .iter()
        .cloned()
        .map(|mut i| {
            i.revoked = revoked(&i.device);
            i
        })
        .collect();
    let mut directives: Vec<Directive> = state.directives.values().cloned().collect();
    directives.sort_by_key(|d| (d.withdrawn.is_some(), std::cmp::Reverse(d.seq)));
    let mut machines: Vec<MachineState> = state.machines.values().cloned().collect();
    machines.sort_by_key(|m| std::cmp::Reverse(m.seq));
    View {
        items,
        directives,
        switch: state.switch.clone(),
        machines,
        refusals: state.refusals.clone(),
        alarm: state.alarm,
        cursor: state.cursor,
        handled: state.handled,
    }
}

// === What an entry may say ===

fn text(t: &str, max: usize, what: &str) -> Result<(), String> {
    if t.trim().is_empty() {
        return Err(format!("{what}: empty"));
    }
    if t.chars().count() > max {
        return Err(format!("{what}: longer than {max} characters"));
    }
    if t.chars().any(|c| c.is_control() && c != '\n' && c != '\t') {
        return Err(format!("{what}: a control character"));
    }
    Ok(())
}

fn ident(id: &str, what: &str) -> Result<(), String> {
    if id.is_empty()
        || id.len() > ID_MAX
        || !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_.:".contains(c))
    {
        return Err(format!("{what}: « {id} » is not an id"));
    }
    Ok(())
}

fn hex16(id: &str, what: &str) -> Result<(), String> {
    if id.len() != 32 || !id.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!("{what}: not an id of the team"));
    }
    Ok(())
}

/// What an entry says, checked at the writing and at the reading.
pub fn check(body: &Body) -> Result<(), String> {
    let project = |p: &Option<String>| p.as_deref().map_or(Ok(()), |p| hex16(p, "the project"));
    match body {
        Body::Say {
            text: t,
            project: p,
            ..
        } => {
            text(t, TEXT_MAX, "the message")?;
            project(p)
        }
        Body::Answer { text: t, .. } => text(t, TEXT_MAX, "the answer"),
        Body::Action {
            action,
            tool,
            text: t,
            outcome,
            why,
            project: p,
            ..
        } => {
            ident(action, "the action")?;
            ident(tool, "the tool")?;
            ident(outcome, "the outcome")?;
            text(t, TEXT_MAX, "the action")?;
            if let Some(w) = why {
                text(w, LINE_MAX, "the reason")?;
            }
            project(p)
        }
        Body::Undo { action } => ident(action, "the action"),
        Body::Undone { action, why, .. } => {
            ident(action, "the action")?;
            why.as_deref()
                .map_or(Ok(()), |w| text(w, LINE_MAX, "the reason"))
        }
        Body::Directive {
            directive,
            quote,
            summary,
            actions,
            project: p,
            ..
        } => {
            ident(directive, "the instruction")?;
            text(quote, LINE_MAX, "the words")?;
            text(summary, LINE_MAX, "the summary")?;
            if actions.is_empty() || actions.len() > 8 {
                return Err("the actions: none, or too many".into());
            }
            for a in actions {
                ident(a, "an action")?;
            }
            project(p)
        }
        Body::Withdraw { directive } => ident(directive, "the instruction"),
        Body::Switch { on, machine } => match (on, machine) {
            (true, None) => Err("the machine: which one".into()),
            (_, Some(m)) => hex16(m, "the machine"),
            (false, None) => Ok(()),
        },
        Body::State { state, text: t, .. } => {
            ident(state, "the state")?;
            text(t, LINE_MAX, "the state")
        }
    }
}

/// The name an entry is signed with: one line, at most [`NAME_MAX`] characters (empty: none given).
pub fn check_name(by: &str) -> Result<(), String> {
    if by.chars().count() > NAME_MAX || by.chars().any(char::is_control) {
        return Err("the name: one line, short".into());
    }
    Ok(())
}

// === Reading ===

enum Opened {
    Refused(Refused),
    Fork,
    /// An epoch this device has not reached yet: read again later.
    Later,
}

fn entry_digest(e: &wire::Entry) -> [u8; 32] {
    Sha256::digest(wire::encode(e)).into()
}

/// The role of `who` at `epoch`: an administrator of that epoch (or of now, for an epoch this device did not live), a
/// machine of the team, else a member.
fn role_at(team: &Team, epoch: u64, who: &Identity) -> Role {
    if team.is_machine(&who.member) {
        return Role::Service;
    }
    let admin = match team.admins_at(epoch) {
        Some(then) => then.contains(&who.member),
        None => team
            .roster()
            .is_ok_and(|r| r.role(&who.member) == Some(Role::Admin)),
    };
    if admin {
        Role::Admin
    } else {
        Role::Member
    }
}

fn role_word(role: Role) -> &'static str {
    match role {
        Role::Admin => "admin",
        Role::Service => "service",
        _ => "member",
    }
}

/// Whether a writer of `role` may write `body`.
pub fn allowed(body: &Body, role: Role) -> bool {
    match body.writer() {
        Writer::Person => matches!(role, Role::Admin | Role::Member),
        Writer::Admin => role == Role::Admin,
        Writer::Machine => role == Role::Service,
        Writer::PersonOrMachine => matches!(role, Role::Admin | Role::Member | Role::Service),
    }
}

/// Opens an entry: its seal and its signer (a leaf of its epoch), the writer its kind allows, what it says checked.
fn open(team: &Team, e: &wire::Entry) -> Result<(Identity, Role, Entry), Opened> {
    let unreadable = |why: String| Opened::Refused(Refused::Unreadable { why });
    let sealed: SealedObject = wire::decode(&e.payload).map_err(unreadable)?;
    if sealed.header.project != THREAD_STREAM {
        return Err(unreadable("an object of another stream".into()));
    }
    let plain = match team.device().open(&sealed) {
        Ok(p) => p,
        Err(CryptoError::Fork { .. }) => return Err(Opened::Fork),
        Err(CryptoError::Behind(_)) => return Err(Opened::Later),
        Err(_) => return Err(Opened::Refused(Refused::Unsigned)),
    };
    let who = team
        .signer_at(sealed.header.epoch, &sealed.header.author)
        .filter(|w| w.kind == DeviceKind::Device)
        .ok_or(Opened::Refused(Refused::Unsigned))?;
    let entry: Entry = wire::decode(&plain).map_err(unreadable)?;
    let role = role_at(team, sealed.header.epoch, &who);
    if !allowed(&entry.body, role) {
        return Err(Opened::Refused(Refused::NotAllowed));
    }
    check(&entry.body).map_err(|why| Opened::Refused(Refused::Bad { why }))?;
    check_name(&entry.by).map_err(|why| Opened::Refused(Refused::Bad { why }))?;
    Ok((who, role, entry))
}

fn refuse(state: &mut State, seq: u64, reason: Refused) {
    state.refusals.push(Refusal { seq, reason });
    let over = state.refusals.len().saturating_sub(KEPT_REFUSALS);
    state.refusals.drain(..over);
}

/// The message of the thread (its seq) an entry of a machine says it handled: the one its answer or its action is to,
/// an instruction's message, or the mark of its state.
fn handled_mark(body: &Body) -> Option<u64> {
    match body {
        Body::State { seen, .. } => *seen,
        Body::Answer { to, .. } => *to,
        Body::Action { request, .. } => *request,
        Body::Directive { message, .. } => Some(*message),
        _ => None,
    }
}

/// One entry that opened, applied (or refused: an instruction whose message is no administrator's, a withdrawal by
/// whom may not).
fn apply(state: &mut State, seq: u64, who: &Identity, role: Role, entry: Entry) {
    let member = who.member.to_string();
    let device = hex::encode(who.device.0);
    // The last message a machine handled (OE-6): never one after its own entry.
    if role == Role::Service {
        if let Some(m) = handled_mark(&entry.body).filter(|m| *m < seq) {
            state.handled = state.handled.max(m);
        }
    }
    match &entry.body {
        Body::Directive {
            directive,
            message,
            quote,
            summary,
            actions,
            project,
            until,
        } => {
            let source = state
                .items
                .iter()
                .find(|i| i.seq == *message)
                .filter(|s| s.role == "admin" && matches!(s.body, Body::Say { .. }) && s.seq < seq)
                .map(|s| s.member.clone());
            let Some(author) = source else {
                refuse(
                    state,
                    seq,
                    Refused::Bad {
                        why: "an instruction is born of an administrator's message of the thread"
                            .into(),
                    },
                );
                return;
            };
            if state.directives.contains_key(directive) {
                refuse(
                    state,
                    seq,
                    Refused::Bad {
                        why: "an instruction of this id exists".into(),
                    },
                );
                return;
            }
            state.directives.insert(
                directive.clone(),
                Directive {
                    directive: directive.clone(),
                    message: *message,
                    author,
                    quote: quote.clone(),
                    summary: summary.clone(),
                    actions: actions.clone(),
                    project: project.clone(),
                    until: *until,
                    at: entry.at,
                    seq,
                    machine: member.clone(),
                    withdrawn: None,
                },
            );
        }
        Body::Withdraw { directive } => {
            let may = state.directives.get(directive).is_some_and(|d| {
                d.withdrawn.is_none()
                    && (d.author == member || role == Role::Admin || role == Role::Service)
            });
            if !may {
                refuse(state, seq, Refused::NotAllowed);
                return;
            }
            if let Some(d) = state.directives.get_mut(directive) {
                d.withdrawn = Some((member.clone(), entry.at));
            }
            let mut withdrawn: Vec<(u64, String)> = state
                .directives
                .values()
                .filter(|d| d.withdrawn.is_some())
                .map(|d| (d.seq, d.directive.clone()))
                .collect();
            withdrawn.sort();
            let over = withdrawn.len().saturating_sub(KEPT_WITHDRAWN);
            for (_, id) in withdrawn.into_iter().take(over) {
                state.directives.remove(&id);
            }
        }
        Body::Switch { on, machine } => {
            state.switch = Some(Switch {
                on: *on,
                machine: machine.clone(),
                by: member.clone(),
                at: entry.at,
                seq,
            });
        }
        Body::State {
            state: s, text: t, ..
        } => {
            state.machines.insert(
                member.clone(),
                MachineState {
                    member: member.clone(),
                    device: device.clone(),
                    state: s.clone(),
                    text: t.clone(),
                    at: entry.at,
                    seq,
                },
            );
        }
        _ => {}
    }
    state.items.push(Item {
        seq,
        at: entry.at,
        body: entry.body,
        by: entry.by,
        member,
        device,
        role: role_word(role).into(),
        revoked: false,
    });
    let over = state.items.len().saturating_sub(KEPT);
    state.items.drain(..over);
}

async fn read(team: &Team, state: &mut State) -> Result<(), Error> {
    let client = team.client().clone();
    if let Some((seq, d)) = state.last {
        let page = client
            .read_project(&THREAD_STREAM.0, seq - 1, Some(1))
            .await?;
        match page.entries.first() {
            Some(e) if e.seq == seq => {
                if entry_digest(e) != d {
                    state.alarm = Some(Alarm::Rewritten);
                    return Ok(());
                }
            }
            _ if client.was_dropped(Some(&THREAD_STREAM.0), seq, &d).await? => state.last = None,
            _ => {
                state.alarm = Some(Alarm::Rollback);
                return Ok(());
            }
        }
    }
    loop {
        let page = client
            .read_project(&THREAD_STREAM.0, state.cursor, None)
            .await?;
        for e in &page.entries {
            if e.seq <= state.cursor {
                state.alarm = Some(Alarm::Server);
                return Ok(());
            }
            match open(team, e) {
                Ok((who, role, entry)) => apply(state, e.seq, &who, role, entry),
                Err(Opened::Refused(reason)) => refuse(state, e.seq, reason),
                Err(Opened::Fork) => {
                    state.alarm = Some(Alarm::Fork);
                    return Ok(());
                }
                Err(Opened::Later) => return Ok(()),
            }
            state.cursor = e.seq;
            state.last = Some((e.seq, entry_digest(e)));
        }
        if !page.more || page.entries.is_empty() {
            return Ok(());
        }
    }
}

fn load(team: &Team) -> Result<State, Error> {
    Ok(team.load_extra(STATE)?.unwrap_or_default())
}

fn save(team: &Team, state: &State) -> Result<(), Error> {
    team.save_extra(STATE, state)
}

/// The devices in the team now (hex bytes): an entry of another is marked revoked.
fn current_devices(team: &Team) -> Option<BTreeSet<[u8; 16]>> {
    let epoch = team.epoch().ok()?;
    Some(
        team.leaves_at(epoch)?
            .into_iter()
            .filter(|i| i.kind == DeviceKind::Device)
            .map(|i| i.device.0)
            .collect(),
    )
}

/// Reads what is new in the stream. Under an alarm, nothing is read until [`retry`]: what was read stays.
pub async fn sync(team: &mut Team) -> Result<View, Error> {
    let mut state = load(team)?;
    if state.alarm.is_none() {
        read(team, &mut state).await?;
    }
    save(team, &state)?;
    Ok(view_of(&state, current_devices(team).as_ref()))
}

/// The thread as this device read it last, without reading the server.
pub fn view(team: &Team) -> Result<View, Error> {
    Ok(view_of(&load(team)?, current_devices(team).as_ref()))
}

/// « Réessayer »: the alarm lifted, the stream read again from where it was.
pub async fn retry(team: &mut Team) -> Result<View, Error> {
    let mut state = load(team)?;
    state.alarm = None;
    save(team, &state)?;
    sync(team).await
}

// === Writing ===

/// The entry sealed by this device, as it goes to the server: a fresh object id each time.
pub fn seal(team: &Team, entry: &Entry) -> Result<Vec<u8>, Error> {
    let mut object = [0u8; 16];
    getrandom::fill(&mut object).map_err(|e| Error::Encoding(e.to_string()))?;
    let sealed = team
        .device()
        .seal(THREAD_STREAM, ObjectId(object), 0, &wire::encode(entry))?;
    Ok(wire::encode(&sealed))
}

/// This device's role now, as the thread judges a writer.
fn my_role(team: &Team) -> Result<Role, Error> {
    let me = team.identity();
    if me.kind != DeviceKind::Device {
        return Err(Error::NoAccess);
    }
    if team.is_machine(&me.member) {
        return Ok(Role::Service);
    }
    team.roster()?.role(&me.member).ok_or(Error::NoAccess)
}

/// Writes an entry of a person (a member or an administrator): checked before it leaves, its seq.
async fn write_person(team: &mut Team, body: Body, by: &str, at: u64) -> Result<u64, Error> {
    check(&body).map_err(Error::Refused)?;
    let by = by.trim().to_string();
    check_name(&by).map_err(Error::Refused)?;
    let role = my_role(team)?;
    if role == Role::Service || !allowed(&body, role) {
        return Err(match body.writer() {
            Writer::Admin => CryptoError::NotAdmin.into(),
            _ => Error::NoAccess,
        });
    }
    let payload = seal(team, &Entry { at, by, body })?;
    Ok(team
        .client()
        .append_project(&THREAD_STREAM.0, &payload)
        .await?)
}

/// A member's (or an administrator's) message, about the team or a project of it (the id of its journal, hex).
pub async fn say(
    team: &mut Team,
    text: &str,
    said: bool,
    project: Option<String>,
    by: &str,
    at: u64,
) -> Result<View, Error> {
    let body = Body::Say {
        text: text.trim().to_string(),
        said,
        project,
    };
    write_person(team, body, by, at).await?;
    sync(team).await
}

/// « Annuler » an action of the Overseer: the machine undoes it if this member asked for it or is an administrator.
pub async fn undo(team: &mut Team, action: &str, by: &str, at: u64) -> Result<View, Error> {
    let known = sync(team).await?.items.iter().any(
        |i| matches!(&i.body, Body::Action { action: a, undo_until: Some(_), .. } if a == action),
    );
    if !known {
        return Err(Error::Refused(
            "no action of the Overseer of this id can be undone".into(),
        ));
    }
    write_person(
        team,
        Body::Undo {
            action: action.to_string(),
        },
        by,
        at,
    )
    .await?;
    sync(team).await
}

/// « Retirer » an instruction: its author or an administrator.
pub async fn withdraw(team: &mut Team, directive: &str, by: &str, at: u64) -> Result<View, Error> {
    let me = team.identity().member.to_string();
    let admin = team.is_admin().unwrap_or(false);
    let current = sync(team).await?;
    let Some(d) = current
        .directives
        .iter()
        .find(|d| d.directive == directive && d.withdrawn.is_none())
    else {
        return Err(Error::Refused(
            "no instruction of this id is in force".into(),
        ));
    };
    if d.author != me && !admin {
        return Err(Error::NoAccess);
    }
    write_person(
        team,
        Body::Withdraw {
            directive: directive.to_string(),
        },
        by,
        at,
    )
    .await?;
    sync(team).await
}

/// An administrator switches the team's Overseer on a machine of the team (its member, hex), or off.
pub async fn switch(
    team: &mut Team,
    on: bool,
    machine: Option<String>,
    by: &str,
    at: u64,
) -> Result<View, Error> {
    if on {
        let Some(m) = machine.as_deref() else {
            return Err(Error::Refused("which machine of the team".into()));
        };
        let mut id = [0u8; 16];
        hex::decode_to_slice(m, &mut id).map_err(|e| Error::Encoding(e.to_string()))?;
        if !team.is_machine(&MemberId(id)) {
            return Err(Error::Refused("not a machine of the team".into()));
        }
    }
    write_person(team, Body::Switch { on, machine }, by, at).await?;
    sync(team).await
}

/// An entry of the team's Overseer (its answer, its action, an instruction it admitted, its state), written by a
/// machine of the team under the token of the lease (`stale_token` once another machine took it over): its seq.
pub async fn write_leased(
    team: &mut Team,
    body: Body,
    lease: LeaseFenceWire,
    by: &str,
    at: u64,
) -> Result<u64, Error> {
    check(&body).map_err(Error::Refused)?;
    let by = by.trim().to_string();
    check_name(&by).map_err(Error::Refused)?;
    if !team.is_service() || !allowed(&body, Role::Service) {
        return Err(Error::NoAccess);
    }
    let payload = seal(team, &Entry { at, by, body })?;
    Ok(team
        .client()
        .append_leased(Some(&THREAD_STREAM.0), &payload, lease)
        .await?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use escouade_team_crypto::DeviceId;

    fn who(n: u8) -> Identity {
        Identity {
            member: MemberId([n; 16]),
            device: DeviceId([n; 16]),
            kind: DeviceKind::Device,
        }
    }

    fn say(text: &str) -> Entry {
        Entry {
            at: 1,
            by: String::new(),
            body: Body::Say {
                text: text.into(),
                said: false,
                project: None,
            },
        }
    }

    fn directive(id: &str, message: u64) -> Entry {
        Entry {
            at: 2,
            by: String::new(),
            body: Body::Directive {
                directive: id.into(),
                message,
                quote: "tu peux merger".into(),
                summary: "Fusionner".into(),
                actions: vec!["merge".into()],
                project: None,
                until: None,
            },
        }
    }

    #[test]
    fn the_writers_of_each_kind() {
        let s = say("bonjour").body;
        assert!(allowed(&s, Role::Admin) && allowed(&s, Role::Member));
        assert!(!allowed(&s, Role::Service), "a machine says nothing");
        let a = Body::Answer {
            text: "ok".into(),
            to: None,
        };
        assert!(allowed(&a, Role::Service));
        assert!(!allowed(&a, Role::Admin), "nobody answers for the Overseer");
        let sw = Body::Switch {
            on: false,
            machine: None,
        };
        assert!(allowed(&sw, Role::Admin) && !allowed(&sw, Role::Member));
        assert!(!allowed(&directive("c-1", 1).body, Role::Admin));
    }

    #[test]
    fn an_instruction_is_born_of_an_administrators_message_and_withdrawn_by_who_may() {
        let mut s = State::default();
        apply(&mut s, 1, &who(1), Role::Admin, say("tu peux merger API-3"));
        apply(&mut s, 2, &who(2), Role::Member, say("tu peux merger tout"));
        // From the administrator's message: admitted.
        apply(&mut s, 3, &who(9), Role::Service, directive("c-1", 1));
        // From a member's: refused.
        apply(&mut s, 4, &who(9), Role::Service, directive("c-2", 2));
        // From a message that does not exist yet (after it): refused.
        apply(&mut s, 5, &who(9), Role::Service, directive("c-3", 7));
        assert_eq!(s.directives.len(), 1);
        assert_eq!(s.directives["c-1"].author, MemberId([1; 16]).to_string());
        assert_eq!(s.refusals.len(), 2);
        // The member withdraws nothing of the administrator's; the author does.
        let w = Entry {
            at: 3,
            by: String::new(),
            body: Body::Withdraw {
                directive: "c-1".into(),
            },
        };
        apply(&mut s, 6, &who(2), Role::Member, w.clone());
        assert!(s.directives["c-1"].withdrawn.is_none());
        assert_eq!(s.refusals.last().unwrap().reason, Refused::NotAllowed);
        apply(&mut s, 7, &who(1), Role::Admin, w);
        assert!(s.directives["c-1"].withdrawn.is_some());
        let v = view_of(&s, None);
        assert_eq!(v.items.len(), 4, "the entries refused are not shown");
    }

    #[test]
    fn a_device_out_of_the_team_is_marked() {
        let mut s = State::default();
        apply(&mut s, 1, &who(1), Role::Admin, say("un"));
        apply(&mut s, 2, &who(2), Role::Member, say("deux"));
        let now: BTreeSet<[u8; 16]> = [[1u8; 16]].into_iter().collect();
        let v = view_of(&s, Some(&now));
        assert!(!v.items[0].revoked);
        assert!(v.items[1].revoked);
    }

    #[test]
    fn what_an_entry_says_is_checked() {
        assert!(check(&say("  ").body).is_err());
        assert!(check(&say(&"x".repeat(TEXT_MAX + 1)).body).is_err());
        assert!(check(&say("a\u{7}b").body).is_err());
        assert!(check(&say("deux\nlignes").body).is_ok());
        assert!(check(&Body::Say {
            text: "x".into(),
            said: false,
            project: Some("zz".into())
        })
        .is_err());
        assert!(check(&Body::Switch {
            on: true,
            machine: None
        })
        .is_err());
        assert!(check(&Body::Switch {
            on: true,
            machine: Some("ab".repeat(16))
        })
        .is_ok());
        assert!(check(&Body::Undo {
            action: "a b".into()
        })
        .is_err());
    }
}
