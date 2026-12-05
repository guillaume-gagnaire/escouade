//! The team's thread on a member's device (OE-4, `docs/TEAM-OVERSEER.md` §6): what the screen « Overseer d'équipe »
//! of the team's space shows, on the window and the phone (the remote API), and what it sends.
//!
//! - **the discussion**: the members' messages, each with the name it is signed with and the role the registry gives
//!   its author (« administrateur », « membre »), and the Overseer's answers and actions; a device no longer in the team
//!   is marked;
//! - **« Annuler »** of an action, for the member who asked for it or an administrator, while it can be; the machine
//!   does it and says it;
//! - **the instructions** in force, with their author, and « Retirer » for their author or an administrator;
//! - **the lease**: « tourne sur build-1 », « en attente », « éteint », from what the machines and the administrators
//!   wrote in the thread (a person's device does not read the lease);
//! - **« Activer l'Overseer d'équipe »**: an administrator's alone, on a machine of the team, or « Éteindre ».

use std::collections::BTreeMap;

use escouade_team::crypto::{MemberId, Role};
use escouade_team::thread::{self, Body, Item, View};
use serde::Serialize;

use super::{say, Teams};

/// A held state older than this is not believed: the machine says it every 10 minutes while it holds the lease.
const HELD_FOR_MS: u64 = 15 * 60 * 1000;

/// A line of the discussion.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ThreadLine {
    pub seq: u64,
    /// « m-17 »: what the Overseer is told of it.
    pub id: String,
    pub at: u64,
    /// `say`, `answer`, `action`, `directive`, `withdraw`, `switch`, `state`.
    pub kind: String,
    /// The name its writer signs with, and their role (`admin`, `member`, `service`).
    pub by: String,
    pub role: String,
    pub mine: bool,
    /// Its device is no longer in the team: kept, obeyed by none.
    pub revoked: bool,
    pub text: String,
    pub said: bool,
    /// The project it is about (the id of its journal, hex).
    pub project: Option<String>,
    /// The message an answer answers, or an action was asked by (its seq).
    pub to: Option<u64>,
    pub action: Option<ActionLine>,
}

/// An action of the Overseer, with what became of its « Annuler ».
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ActionLine {
    pub id: String,
    pub tool: String,
    /// `done`, `refused`, `failed`.
    pub outcome: String,
    pub why: Option<String>,
    pub undo_until: Option<u64>,
    /// `none` (it does not undo), `open` (it can be), `asked`, `undone`, `refused` (the machine did not), `over`.
    pub undo: String,
    pub undo_why: Option<String>,
    /// This member may press « Annuler » now: they asked for it, or they are an administrator.
    pub can_undo: bool,
}

/// An instruction of an administrator.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DirectiveLine {
    pub id: String,
    pub summary: String,
    pub quote: String,
    pub message: u64,
    /// Its author's name, and whether they are an administrator now (else it no longer holds).
    pub author: String,
    pub author_admin: bool,
    pub actions: Vec<String>,
    pub project: Option<String>,
    pub until: Option<u64>,
    pub at: u64,
    pub withdrawn: Option<Withdrawn>,
    pub can_withdraw: bool,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Withdrawn {
    pub by: String,
    pub at: u64,
}

/// Where the team's Overseer runs, as the thread says it.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LeaseLine {
    /// `running` (« tourne sur build-1 »), `waiting` (switched on, the machine has not said it runs), `off`
    /// (switched off, or never switched on from the thread).
    pub state: String,
    /// The machine it runs on, or is to run on: its name and its member (hex).
    pub machine: Option<String>,
    pub machine_member: Option<String>,
    /// Since when it runs (ms), and when the machine last said it.
    pub since: Option<u64>,
    /// Who switched it, and when.
    pub switched_by: Option<String>,
    pub switched_at: Option<u64>,
}

/// A machine of the team (role of service), to run the Overseer on.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MachineLine {
    pub member: String,
    pub name: String,
}

/// What the screen « Overseer d'équipe » shows of a team.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OverseerScreen {
    pub team: String,
    pub name: String,
    /// This device is an administrator's: it switches, withdraws and undoes all.
    pub admin: bool,
    /// This device speaks in the thread (a member or an administrator; never a machine).
    pub speaks: bool,
    pub me: String,
    pub items: Vec<ThreadLine>,
    pub directives: Vec<DirectiveLine>,
    pub lease: LeaseLine,
    pub machines: Vec<MachineLine>,
    pub alarm: Option<thread::Alarm>,
    /// Entries refused at the reading (forged, or of a writer their kind does not allow).
    pub refused: usize,
    /// The name this device signs its messages with (the one of the team's settings).
    pub signer_name: String,
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

fn name_of(item: &Item) -> String {
    if item.by.trim().is_empty() {
        item.member.chars().take(8).collect()
    } else {
        item.by.trim().to_string()
    }
}

/// The screen made of a view of the thread: pure, for the tests. `admins` and `machines` are the registry now.
#[allow(clippy::too_many_arguments)]
pub fn screen_of(
    team: &str,
    name: &str,
    view: &View,
    me: &str,
    admin: bool,
    speaks: bool,
    admins: &[String],
    machines: Vec<MachineLine>,
    now: u64,
) -> OverseerScreen {
    let by_seq: BTreeMap<u64, &Item> = view.items.iter().map(|i| (i.seq, i)).collect();
    // What became of each « Annuler ».
    let mut asked: BTreeMap<String, ()> = BTreeMap::new();
    let mut undone: BTreeMap<String, (bool, Option<String>)> = BTreeMap::new();
    for i in &view.items {
        match &i.body {
            Body::Undo { action } if !i.revoked => {
                asked.insert(action.clone(), ());
            }
            Body::Undone { action, done, why } => {
                undone.insert(action.clone(), (*done, why.clone()));
            }
            _ => {}
        }
    }
    let mut items = Vec::new();
    let mut last_state: BTreeMap<String, String> = BTreeMap::new();
    for i in &view.items {
        let base = |kind: &str, text: String| ThreadLine {
            seq: i.seq,
            id: format!("m-{}", i.seq),
            at: i.at,
            kind: kind.into(),
            by: name_of(i),
            role: i.role.clone(),
            mine: i.member == me,
            revoked: i.revoked,
            text,
            said: false,
            project: None,
            to: None,
            action: None,
        };
        let line = match &i.body {
            Body::Say {
                text,
                said,
                project,
            } => ThreadLine {
                said: *said,
                project: project.clone(),
                ..base("say", text.clone())
            },
            Body::Answer { text, to } => ThreadLine {
                to: *to,
                ..base("answer", text.clone())
            },
            Body::Action {
                action,
                tool,
                text,
                outcome,
                why,
                request,
                undo_until,
                project,
            } => {
                let asker = request
                    .and_then(|r| by_seq.get(&r))
                    .map(|r| r.member.clone())
                    .unwrap_or_default();
                let open = undo_until.is_some_and(|u| now < u) && outcome == "done";
                let undo = match (undo_until, undone.get(action), asked.contains_key(action)) {
                    (None, _, _) => "none",
                    (_, Some((true, _)), _) => "undone",
                    (_, Some((false, _)), _) => "refused",
                    (_, None, true) => "asked",
                    _ if open => "open",
                    _ => "over",
                };
                ThreadLine {
                    to: *request,
                    project: project.clone(),
                    action: Some(ActionLine {
                        id: action.clone(),
                        tool: tool.clone(),
                        outcome: outcome.clone(),
                        why: why.clone(),
                        undo_until: *undo_until,
                        undo: undo.into(),
                        undo_why: undone.get(action).and_then(|u| u.1.clone()),
                        can_undo: undo == "open"
                            && speaks
                            && (admin || (!asker.is_empty() && asker == me)),
                    }),
                    ..base("action", text.clone())
                }
            }
            Body::Directive {
                directive, summary, ..
            } => base("directive", format!("{directive} · {summary}")),
            Body::Withdraw { directive } => base("withdraw", directive.clone()),
            Body::Switch { on, machine } => base(
                "switch",
                if *on {
                    machine.clone().unwrap_or_default()
                } else {
                    String::new()
                },
            ),
            // A state is said again every 10 minutes: shown when it changes.
            Body::State { state, text, .. } => {
                if last_state.get(&i.member) == Some(state) {
                    continue;
                }
                last_state.insert(i.member.clone(), state.clone());
                base("state", text.clone())
            }
            Body::Undo { .. } | Body::Undone { .. } => continue,
        };
        items.push(line);
    }
    let directives = view
        .directives
        .iter()
        .map(|d| {
            let author = by_seq
                .get(&d.message)
                .map(|i| name_of(i))
                .unwrap_or_else(|| d.author.chars().take(8).collect());
            let withdrawn = d.withdrawn.as_ref().map(|(who, at)| Withdrawn {
                by: view
                    .items
                    .iter()
                    .rev()
                    .find(|i| &i.member == who)
                    .map(name_of)
                    .unwrap_or_else(|| who.chars().take(8).collect()),
                at: *at,
            });
            DirectiveLine {
                id: d.directive.clone(),
                summary: d.summary.clone(),
                quote: d.quote.clone(),
                message: d.message,
                author,
                author_admin: admins.contains(&d.author),
                actions: d.actions.clone(),
                project: d.project.clone(),
                until: d.until,
                at: d.at,
                can_withdraw: withdrawn.is_none() && speaks && (admin || d.author == me),
                withdrawn,
            }
        })
        .collect();
    let machine_name = |member: &str| {
        machines
            .iter()
            .find(|m| m.member == member)
            .map(|m| m.name.clone())
    };
    let switched_by = view
        .switch
        .as_ref()
        .and_then(|s| by_seq.get(&s.seq).map(|i| name_of(i)));
    let held = view
        .machines
        .iter()
        .filter(|m| m.state == "held" && now.saturating_sub(m.at) < HELD_FOR_MS)
        .filter(|m| view.switch.as_ref().is_none_or(|s| m.seq > s.seq))
        .max_by_key(|m| m.seq);
    let lease = match (&view.switch, held) {
        (Some(s), _) if !s.on => LeaseLine {
            state: "off".into(),
            machine: None,
            machine_member: None,
            since: None,
            switched_by,
            switched_at: Some(s.at),
        },
        (_, Some(h)) => LeaseLine {
            state: "running".into(),
            machine: machine_name(&h.member).or_else(|| Some(h.member.chars().take(8).collect())),
            machine_member: Some(h.member.clone()),
            since: view
                .machines
                .iter()
                .find(|m| m.member == h.member)
                .map(|m| m.at),
            switched_by,
            switched_at: view.switch.as_ref().map(|s| s.at),
        },
        (Some(s), None) => LeaseLine {
            state: "waiting".into(),
            machine: s.machine.as_deref().and_then(machine_name),
            machine_member: s.machine.clone(),
            since: None,
            switched_by,
            switched_at: Some(s.at),
        },
        (None, None) => LeaseLine {
            state: "off".into(),
            machine: None,
            machine_member: None,
            since: None,
            switched_by: None,
            switched_at: None,
        },
    };
    OverseerScreen {
        team: team.into(),
        name: name.into(),
        admin,
        speaks,
        me: me.into(),
        items,
        directives,
        lease,
        machines,
        alarm: view.alarm,
        refused: view.refusals.len(),
        signer_name: String::new(),
    }
}

impl Teams {
    async fn overseer_screen_of(&self, id: &str, view: View) -> Result<OverseerScreen, String> {
        let known = self.known(id)?;
        let team = self.team(id)?;
        let mut t = team.lock().await;
        let me = t.identity().member.to_string();
        let members = t.members().map_err(|e| say(&e))?;
        let admins: Vec<String> = members
            .iter()
            .filter(|(_, r, _)| *r == Role::Admin)
            .map(|(m, _, _)| m.to_string())
            .collect();
        let mine = members
            .iter()
            .find(|(m, _, _)| m.to_string() == me)
            .map(|(_, r, _)| *r);
        let mut machines = Vec::new();
        for (m, r, devices) in &members {
            if *r != Role::Service {
                continue;
            }
            let said = view
                .items
                .iter()
                .rev()
                .find(|i| i.member == m.to_string() && !i.by.trim().is_empty())
                .map(|i| i.by.trim().to_string());
            let written = devices.iter().find_map(|d| t.machine_name(d));
            machines.push(MachineLine {
                member: m.to_string(),
                name: written
                    .or(said)
                    .unwrap_or_else(|| format!("machine {}", &m.to_string()[..8])),
            });
        }
        let admin = mine == Some(Role::Admin);
        let speaks = matches!(mine, Some(Role::Admin | Role::Member));
        // The name it signed with last, or « Ton nom » of the settings before its first message.
        let signer_name = if known.signer_name.trim().is_empty() {
            (self.settings)().user_name.trim().to_string()
        } else {
            known.signer_name
        };
        Ok(OverseerScreen {
            signer_name,
            ..screen_of(
                id,
                &known.name,
                &view,
                &me,
                admin,
                speaks,
                &admins,
                machines,
                now_ms(),
            )
        })
    }

    /// The name a message is signed with, kept for the next ones.
    fn overseer_signer(&self, id: &str, by: &str) -> Result<String, String> {
        let by = by.trim().to_string();
        if by.is_empty() {
            return Err(tr!("Dis qui tu es.", "Say who you are."));
        }
        let keep = by.clone();
        self.update(id, |k| k.signer_name = keep.clone());
        Ok(by)
    }

    /// The screen « Overseer d'équipe »: the thread read now (what was read last when the server does not answer).
    pub async fn overseer_screen(&self, id: &str) -> Result<OverseerScreen, String> {
        let team = self.team(id)?;
        let view = {
            let mut t = team.lock().await;
            match thread::sync(&mut t).await {
                Ok(v) => {
                    self.touch(id);
                    v
                }
                Err(e) => {
                    log::warn!("teams: the thread not read: {}", say(&e));
                    thread::view(&t).map_err(|e| say(&e))?
                }
            }
        };
        self.overseer_screen_of(id, view).await
    }

    /// A message to the team's Overseer, signed by this device under `by` (its user's name), about the team or one of
    /// its projects (the id of its journal).
    pub async fn overseer_say(
        &self,
        id: &str,
        text: &str,
        said: bool,
        project: Option<String>,
        by: &str,
    ) -> Result<OverseerScreen, String> {
        self.unblocked(id)?;
        let by = &self.overseer_signer(id, by)?;
        if text.trim().is_empty() {
            return Err(tr!("Écris ton message.", "Write your message."));
        }
        let team = self.team(id)?;
        let view = {
            let mut t = team.lock().await;
            thread::say(&mut t, text, said, project, by, now_ms())
                .await
                .map_err(|e| refusal(&e))?
        };
        self.overseer_screen_of(id, view).await
    }

    /// « Annuler » an action of the Overseer: the machine does it for its asker or an administrator.
    pub async fn overseer_undo(
        &self,
        id: &str,
        action: &str,
        by: &str,
    ) -> Result<OverseerScreen, String> {
        self.unblocked(id)?;
        let by = &self.overseer_signer(id, by)?;
        let team = self.team(id)?;
        let view = {
            let mut t = team.lock().await;
            thread::undo(&mut t, action, by, now_ms())
                .await
                .map_err(|e| refusal(&e))?
        };
        self.overseer_screen_of(id, view).await
    }

    /// « Retirer » an instruction: its author or an administrator.
    pub async fn overseer_withdraw(
        &self,
        id: &str,
        directive: &str,
        by: &str,
    ) -> Result<OverseerScreen, String> {
        self.unblocked(id)?;
        let by = &self.overseer_signer(id, by)?;
        let team = self.team(id)?;
        let view = {
            let mut t = team.lock().await;
            thread::withdraw(&mut t, directive, by, now_ms())
                .await
                .map_err(|e| refusal(&e))?
        };
        self.overseer_screen_of(id, view).await
    }

    /// « Activer l'Overseer d'équipe » on a machine of the team (`machine`, its member), or « Éteindre » (None): an
    /// administrator's alone.
    pub async fn overseer_switch(
        &self,
        id: &str,
        machine: Option<String>,
        by: &str,
    ) -> Result<OverseerScreen, String> {
        self.unblocked(id)?;
        let by = &self.overseer_signer(id, by)?;
        let team = self.team(id)?;
        let view = {
            let mut t = team.lock().await;
            if !t.is_admin().unwrap_or(false) {
                return Err(tr!(
                    "Seul un administrateur de l’équipe active ou éteint l’Overseer d’équipe.",
                    "Only an administrator of the team switches the team’s Overseer on or off."
                ));
            }
            if let Some(m) = machine.as_deref() {
                let mut b = [0u8; 16];
                if hex::decode_to_slice(m, &mut b).is_err() || !t.is_machine(&MemberId(b)) {
                    return Err(tr!(
                        "Choisis une machine de l’équipe.",
                        "Choose a machine of the team."
                    ));
                }
            }
            thread::switch(&mut t, machine.is_some(), machine, by, now_ms())
                .await
                .map_err(|e| refusal(&e))?
        };
        self.overseer_screen_of(id, view).await
    }

    /// « Réessayer » after an alarm of the thread.
    pub async fn overseer_retry(&self, id: &str) -> Result<OverseerScreen, String> {
        let team = self.team(id)?;
        let view = {
            let mut t = team.lock().await;
            thread::retry(&mut t).await.map_err(|e| say(&e))?
        };
        self.overseer_screen_of(id, view).await
    }
}

/// What a refusal of the thread says to a member.
fn refusal(e: &escouade_team::Error) -> String {
    match e {
        escouade_team::Error::NoAccess => tr!(
            "Ton rôle dans l’équipe ne te le permet pas.",
            "Your role in the team does not allow it."
        ),
        escouade_team::Error::Crypto(escouade_team::CryptoError::NotAdmin) => tr!(
            "Seul un administrateur de l’équipe le fait.",
            "Only an administrator of the team does it."
        ),
        other => say(other),
    }
}

#[cfg(test)]
#[path = "teams_thread_tests.rs"]
mod tests;
