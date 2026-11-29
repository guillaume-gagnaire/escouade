//! The facts of this station for its teams' audit (AU-4, `docs/TEAM-AUDIT.md` §1.3 to §1.6 and §3.3, S3): what only
//! happens here, said at its gesture, for the team whose space it touches, and only when that team switched its audit
//! on (`teams_audit.rs`, `escouade_team::audit::note`).
//!
//! - **What**: a write of what is locked refused by the core (`lock.refused`: its keys and the way it came, never its
//!   value); a permission given or refused to an agent (`permission.answered`: by whom, the tool, a command's program
//!   and fingerprint, **never its text**, A8-A); the repository's commands trusted or a team's command accepted, and
//!   taken back (`command.approved`, `command.revoked`); a sensitive key of the team accepted or refused
//!   (`settings.sensitive.answered`); a plugin installed, updated, removed or refused (`plugin.*`: its id, its origin,
//!   its version and what it may do); a ticket approved or sent back (`ticket.approved`, `ticket.rejected`: its key,
//!   never its title); an instruction of the Overseer added or withdrawn (`directive.*`: what it allows, its scope, the
//!   id of the message that gave it, never its words); a circuit breaker applied (`killswitch.applied`: its serial and
//!   how many agents it stopped).
//! - **Where it goes**: a project of a team, never private, says it to that team alone; a personal or private project
//!   to none. What is of the device (a plugin, a breaker's team, a setting the team imposes) to the team it concerns:
//!   a plugin of a team's store to that team; a plugin of elsewhere to each team of the device (a plugin runs for every
//!   project, the team's too); a setting of the device refused, to the teams that impose it.
//! - **How it is made**: each fact through the closed structures of `escouade-audit` (`Fact::from_parts`), whose words
//!   refuse a space, a path, a token or an e-mail address: a fact that would carry one is not made (logged), never sent
//!   cut. The actor is never set: the emitter takes it from the entry's signature.
//! - **No tool of the MCP** reads or drops these facts.

use std::sync::Arc;

use escouade_audit::Fact;
use serde_json::{json, Value};

use crate::core::Core;

/// The sorts of facts this station says (among `escouade_audit::event::STATION_EVENTS`): what Réglages › Équipe lists.
/// `team.fork`, `team.rollback` and `policy.applied` are of the list but not said yet.
pub const KINDS: &[&str] = &[
    "lock.refused",
    "permission.answered",
    "command.approved",
    "command.revoked",
    "settings.sensitive.answered",
    "plugin.installed",
    "plugin.updated",
    "plugin.removed",
    "plugin.refused",
    "ticket.approved",
    "ticket.rejected",
    "directive.added",
    "directive.revoked",
    "agent.mode.changed",
    "killswitch.applied",
];

/// A fact of the closed list, its actor left empty; None (logged) when a part is refused by its words.
pub fn fact(name: &str, target: Value, detail: Value) -> Option<Fact> {
    match Fact::from_parts(name, json!({}), target, detail) {
        Ok(f) => Some(f),
        Err(e) => {
            log::warn!("audit: a fact « {name} » not made: {e}");
            None
        }
    }
}

/// An id of the audit's words: a local id as it is when it is one (lower case letters, digits, `-`, `_`, `.`), else
/// `x-` and 16 hexadecimal digits of its SHA-256, never a piece of it (a piece of a name could say a file or a title).
pub fn id_of(s: &str) -> String {
    if escouade_audit::Id::new(s).is_ok() {
        return s.to_owned();
    }
    let d = escouade_audit::Digest::of(s.as_bytes());
    let hex = d.as_str().trim_start_matches("sha256:");
    format!("x-{}", &hex[..16])
}

/// The target of a ticket or an agent: its id, its project's journal, its key (never its title).
pub fn ticket_target(item: &str, project: Option<&str>, key: Option<&str>) -> Value {
    let mut t = json!({ "item": id_of(item) });
    if let Some(p) = project {
        t["project"] = json!(id_of(p));
    }
    if let Some(k) = key.filter(|k| escouade_audit::words::TicketKey::new(*k).is_ok()) {
        t["ticket"] = json!(k);
    }
    t
}

/// `lock.refused`: the keys a write asked for that are locked, and the way it came (`window`, `mcp`, `repository`,
/// `export`).
pub fn lock_refused(keys: &[&str], via: &str) -> Option<Fact> {
    let keys: Vec<&str> = keys
        .iter()
        .copied()
        .filter(|k| escouade_audit::words::SettingKey::new(*k).is_ok())
        .take(escouade_audit::event::MAX_LIST)
        .collect();
    if keys.is_empty() {
        return None;
    }
    fact(
        "lock.refused",
        json!({ "keys": keys }),
        json!({ "via": via }),
    )
}

/// Who answered a permission or approved a ticket: `member`, `overseer`, `rule`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decider {
    Member,
    Overseer,
    Rule,
}

impl Decider {
    /// A client of the MCP server: the Overseer, or a client acting for the member.
    pub fn of(overseer: bool) -> Decider {
        if overseer {
            Decider::Overseer
        } else {
            Decider::Member
        }
    }

    fn word(self) -> &'static str {
        match self {
            Decider::Member => "member",
            Decider::Overseer => "overseer",
            Decider::Rule => "rule",
        }
    }
}

/// The program and the fingerprint of a command (A8-A): never its text.
fn print(command: &str) -> Value {
    serde_json::to_value(escouade_audit::CommandPrint::of(command)).expect("a print is JSON")
}

/// A tool's name as a word of the audit (`Bash`, `mcp__escouade__get_board`), `unknown` when it is none.
fn token(s: &str) -> String {
    let t: String = s.chars().take(64).collect();
    if escouade_audit::Token::new(t.clone()).is_ok() {
        t
    } else {
        "unknown".into()
    }
}

/// `permission.answered`: an agent's permission answered by `by`, its tool, the program and fingerprint of the command
/// it would run (a shell's), and the answer (`allow`, `always`, `deny`).
pub fn permission(
    target: Value,
    by: Decider,
    tool: &str,
    command: Option<&str>,
    decision: &str,
) -> Option<Fact> {
    let answer = match decision {
        "allow" => "allow_once",
        "always" => "allow_always",
        _ => "deny",
    };
    let mut detail = json!({ "by": by.word(), "tool": token(tool), "answer": answer });
    if let Some(c) = command.filter(|c| !c.trim().is_empty()) {
        detail["command"] = print(c);
    }
    fact("permission.answered", target, detail)
}

/// The text of a command as a file writes it: a string, or a list of strings (one command a line).
pub fn command_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Array(a) => a
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join("\n"),
        other => other.to_string(),
    }
}

/// `command.approved` or `command.revoked`: the key that runs it, its program and fingerprint, its origin (`team`,
/// `repository`).
pub fn command(approved: bool, key: &str, text: &str, origin: &str) -> Option<Fact> {
    if escouade_audit::words::SettingKey::new(key).is_err() {
        return None;
    }
    fact(
        if approved {
            "command.approved"
        } else {
            "command.revoked"
        },
        json!({ "key": key, "command": print(text) }),
        json!({ "origin": origin }),
    )
}

/// `settings.sensitive.answered`: a sensitive key of the team accepted or refused on this device (never its value).
pub fn sensitive(key: &str, accepted: bool) -> Option<Fact> {
    fact(
        "settings.sensitive.answered",
        json!({ "keys": [key] }),
        json!({ "accepted": accepted }),
    )
}

/// The origin of a plugin as the audit says it: the store's, a team's store, or a repository (a folder too).
pub fn plugin_origin(origin: &crate::plugins::Origin) -> &'static str {
    use crate::plugins::Origin;
    match origin {
        Origin::Store { .. } | Origin::Workspace => "public_store",
        Origin::Team { .. } => "private_store",
        _ => "git",
    }
}

fn plugin_target(id: &str, version: Option<&str>) -> Value {
    let mut t = json!({ "plugin": id });
    if let Some(v) = version.filter(|v| escouade_audit::words::Version::new(*v).is_ok()) {
        t["version"] = json!(v);
    }
    t
}

/// `plugin.installed`, `plugin.updated` or `plugin.removed`: its id, its version, its origin, the version it had, what
/// it may do.
pub fn plugin(
    event: &str,
    id: &str,
    version: Option<&str>,
    from: Option<&str>,
    origin: &str,
    asks: &[String],
) -> Option<Fact> {
    let permissions: Vec<String> = asks
        .iter()
        .filter(|a| escouade_audit::Token::new(a.as_str()).is_ok())
        .take(escouade_audit::event::MAX_LIST)
        .cloned()
        .collect();
    let mut detail = json!({ "origin": origin, "permissions": permissions });
    if let Some(f) = from.filter(|v| escouade_audit::words::Version::new(*v).is_ok()) {
        detail["from"] = json!(f);
    }
    fact(event, plugin_target(id, version), detail)
}

/// `plugin.refused`: an install refused by the team's policy (`team`) or the device's (`device`).
pub fn plugin_refused(id: &str, version: Option<&str>, origin: &str, by: &str) -> Option<Fact> {
    fact(
        "plugin.refused",
        plugin_target(id, version),
        json!({ "origin": origin, "by": by }),
    )
}

/// `ticket.approved` or `ticket.rejected`: by whom, what it did (`merge`, `pull_request`, `none`).
pub fn ticket(approved: bool, target: Value, by: Decider, outcome: &str) -> Option<Fact> {
    fact(
        if approved {
            "ticket.approved"
        } else {
            "ticket.rejected"
        },
        target,
        json!({ "by": by.word(), "outcome": outcome }),
    )
}

/// `directive.added` or `directive.revoked`: what it allows, its scope (`team`, `project`, `ticket`), its project, the
/// id of the message that gave it (never its words).
pub fn directive(
    added: bool,
    id: &str,
    allows: &[&str],
    scope: &str,
    project: Option<&str>,
    message: Option<&str>,
) -> Option<Fact> {
    let mut detail = json!({ "allows": allows, "scope": scope });
    if let Some(p) = project {
        detail["project"] = json!(id_of(p));
    }
    if let Some(m) = message {
        detail["message"] = json!(id_of(m));
    }
    fact(
        if added {
            "directive.added"
        } else {
            "directive.revoked"
        },
        json!({ "directive": id_of(id) }),
        detail,
    )
}

/// `agent.mode.changed`: an agent gone into a mode that allows more (`acceptEdits`, Bypass when it is allowed).
pub fn mode_changed(target: Value, from: &str, to: &str) -> Option<Fact> {
    let word = |m: &str| {
        if m.is_empty() {
            "default".to_owned()
        } else {
            token(m)
        }
    };
    fact(
        "agent.mode.changed",
        target,
        json!({ "from": word(from), "to": word(to) }),
    )
}

/// `killswitch.applied`: what the breaker takes out (its scope), its serial, how many agents it stopped here.
pub fn killswitch_applied(
    what: &escouade_team::breaker::What,
    serial: u64,
    stopped: u32,
) -> Option<Fact> {
    use escouade_team::breaker::What;
    let scope = match what {
        What::Plugin { id, .. } => json!({ "plugin": id }),
        What::Harness { id } => json!({ "harness": token(id) }),
        What::Model { id } => json!({ "model": token(id) }),
        What::Agents => json!("agents"),
        What::Overseer => json!("overseer"),
    };
    fact(
        "killswitch.applied",
        json!({ "scope": scope }),
        json!({ "serial": serial, "stopped": stopped }),
    )
}

impl Core {
    /// The team of a project whose space a fact of it touches: a project of a team, never a private one.
    pub(crate) fn audit_team_of(&self, project_id: &str) -> Option<String> {
        self.projects
            .read()
            .iter()
            .find(|p| p.id == project_id)
            .filter(|p| !p.private)
            .and_then(|p| p.team.clone())
    }

    /// The journal of a project of a team (its id in the team, hex): what a fact names of it, never its name.
    pub(crate) fn audit_journal_of(&self, project_id: &str) -> Option<String> {
        self.projects
            .read()
            .iter()
            .find(|p| p.id == project_id)
            .and_then(|p| p.team_project.clone())
    }

    /// `fact` to the teams `teams`, each queuing it when its audit is on: in the background, a gesture never waits for
    /// the server. Nothing without a team link.
    pub(crate) fn audit_to(&self, teams: Vec<String>, fact: Option<Fact>) {
        let (Some(fact), Some(link)) = (fact, self.teams_link()) else {
            return;
        };
        if teams.is_empty() {
            return;
        }
        let run = async move {
            for team in teams {
                if let Err(e) = link.audit_note(&team, &fact).await {
                    log::info!("audit: a fact not noted: {e}");
                }
            }
        };
        match tokio::runtime::Handle::try_current() {
            Ok(h) => {
                h.spawn(run);
            }
            Err(_) => {
                tauri::async_runtime::spawn(run);
            }
        }
    }

    /// A fact of a project: to its team, when it is a team's and not private.
    pub(crate) fn audit_project(&self, project_id: &str, fact: Option<Fact>) {
        let teams = self.audit_team_of(project_id).into_iter().collect();
        self.audit_to(teams, fact);
    }

    /// A fact of the device (a plugin): to every team it is in.
    pub(crate) fn audit_device(&self, fact: Option<Fact>) {
        let teams = self.teams_link().map(|l| l.ids()).unwrap_or_default();
        self.audit_to(teams, fact);
    }

    /// The ids of the teams named `name` on this device (a lock says its team by its name).
    pub(crate) fn audit_teams_named(&self, name: &str) -> Vec<String> {
        self.team_policies
            .read()
            .iter()
            .filter(|(_, p)| p.team == name)
            .map(|(id, _)| id.clone())
            .collect()
    }

    /// A write of the settings refused by a lock (`via`): to the teams that impose the keys refused.
    pub(crate) fn audit_settings_refused(&self, new: &crate::model::Settings, via: &str) {
        let locks = self.locks.read().clone();
        let mut clamped = new.clone();
        let keys = locks.clamp_settings(&mut clamped);
        let mut teams = Vec::new();
        for k in &keys {
            let Some(lock) = locks.get(k) else { continue };
            let names = lock
                .by
                .iter()
                .chain(lock.bounds.iter().map(|b| &b.by))
                .filter_map(team_name);
            for name in names {
                for id in self.audit_teams_named(name) {
                    if !teams.contains(&id) {
                        teams.push(id);
                    }
                }
            }
        }
        self.audit_to(teams, lock_refused(&keys, via));
    }

    /// A change of a project refused by a lock (`via`): to its team, the keys it asked for that are locked.
    pub(crate) fn audit_project_refused(
        &self,
        before: &crate::model::Project,
        after: &crate::model::Project,
        via: &str,
    ) {
        let locks = self.locks_for(&before.id);
        let mut keys = Vec::new();
        if after.board.mode != before.board.mode && locks.check_mode(&after.board.mode).is_err() {
            keys.push(crate::locks::MODES_KEY);
        }
        if after.engine() != before.engine() && locks.check_engine(after.engine().as_str()).is_err()
        {
            keys.push(crate::locks::HARNESSES);
        }
        if after.remote_control && !before.remote_control {
            keys.push(crate::locks::REMOTE);
        }
        if !after.private && before.private {
            keys.push(crate::locks::FORCE_PRIVATE);
        }
        if after.board.effort != before.board.effort
            && locks.check_effort(&after.board.effort).is_err()
        {
            keys.push(crate::locks::MAX_EFFORT);
        }
        if keys.is_empty() {
            keys.push(crate::locks::MODES_KEY);
        }
        self.audit_project(&before.id, lock_refused(&keys, via));
    }

    /// A permission answered to the agent `id` (`decision`: allow, always, deny) by `by`: to the team of its project.
    pub(crate) fn audit_permission(
        &self,
        agent_id: &str,
        tool: &str,
        command: Option<&str>,
        decision: &str,
        by: Decider,
    ) {
        let Some((project_id, ticket_id)) = self.agent(agent_id).ok().map(|h| {
            let rt = h.lock();
            (rt.meta.project_id.clone(), rt.meta.ticket_id.clone())
        }) else {
            return;
        };
        let key = ticket_id
            .as_deref()
            .and_then(|t| self.ticket(t).ok())
            .map(|t| t.key);
        let item = ticket_id.as_deref().unwrap_or(agent_id);
        let target = ticket_target(
            item,
            self.audit_journal_of(&project_id).as_deref(),
            key.as_deref(),
        );
        self.audit_project(&project_id, permission(target, by, tool, command, decision));
    }

    /// A ticket approved or sent back, by `by`: to the team of its project.
    pub(crate) fn audit_ticket(&self, t: &crate::model::Ticket, approved: bool, by: Decider) {
        let outcome = if !approved {
            "none"
        } else {
            match self
                .project(&t.project_id)
                .map(|p| p.board.action)
                .unwrap_or_default()
                .as_str()
            {
                "merge" => "merge",
                "pr" => "pull_request",
                _ => "none",
            }
        };
        let target = ticket_target(
            &t.id,
            self.audit_journal_of(&t.project_id).as_deref(),
            Some(&t.key),
        );
        self.audit_project(&t.project_id, ticket(approved, target, by, outcome));
    }

    /// An instruction of the Overseer added or withdrawn: to the team of its project (of its ticket's), or to every team
    /// of the device when it holds for every project.
    pub(crate) fn audit_directive(&self, d: &crate::overseer::Directive, added: bool) {
        let allows: Vec<&str> = d.actions.iter().map(|a| outgoing_word(*a)).collect();
        let project = d.scope.project_id.clone().or_else(|| {
            d.scope
                .ticket_id
                .as_deref()
                .and_then(|t| self.ticket(t).ok())
                .map(|t| t.project_id)
        });
        let scope = if d.scope.ticket_id.is_some() {
            "ticket"
        } else if project.is_some() {
            "project"
        } else {
            "team"
        };
        let journal = project.as_deref().and_then(|p| self.audit_journal_of(p));
        let fact = directive(
            added,
            &d.id,
            &allows,
            scope,
            journal.as_deref(),
            Some(&d.source.message),
        );
        match project {
            Some(p) => self.audit_project(&p, fact),
            None => self.audit_device(fact),
        }
    }

    /// A plugin installed, updated or removed: to the team of its store, or to every team of the device.
    pub(crate) fn audit_plugin(
        &self,
        event: &str,
        view: &crate::plugins::PluginView,
        from: Option<&str>,
    ) {
        let fact = plugin(
            event,
            &view.id,
            Some(&view.version),
            from,
            plugin_origin(&view.origin),
            &view.asks,
        );
        match view.origin.team() {
            Some(team) => self.audit_to(vec![team.to_owned()], fact),
            None => self.audit_device(fact),
        }
    }
}

/// The team a lock names, by its name.
fn team_name(by: &crate::locks::LockedBy) -> Option<&str> {
    use crate::locks::LockedBy;
    match by {
        LockedBy::Device { .. } => None,
        LockedBy::Team { team }
        | LockedBy::Breaker { team, .. }
        | LockedBy::Withdrawn { team, .. } => Some(team),
    }
}

/// An action an instruction allows, as the audit says it.
fn outgoing_word(a: crate::overseer::Outgoing) -> &'static str {
    use crate::overseer::Outgoing;
    match a {
        Outgoing::Merge => "merge",
        Outgoing::Push => "push",
        Outgoing::Tag => "tag",
        Outgoing::Publish => "publish",
        Outgoing::Approve => "approve",
    }
}

/// What Réglages › Équipe shows of a team's audit on this station (AU-4): whether it is on, the sorts of facts, what
/// waits, and the last that went, as they went (their event, their hour, their target and detail).
#[derive(Clone, Debug, Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditOf {
    pub on: bool,
    pub kinds: Vec<&'static str>,
    pub pending: usize,
    pub sent: Vec<SentFact>,
}

#[derive(Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SentFact {
    pub event: String,
    pub at: i64,
    pub target: Value,
    pub detail: Value,
}

impl AuditOf {
    pub fn of(view: &escouade_team::audit::View) -> AuditOf {
        AuditOf {
            on: view.on,
            kinds: KINDS.to_vec(),
            pending: view.pending,
            sent: view
                .sent
                .iter()
                .rev()
                .map(|f| SentFact {
                    event: f.event.clone(),
                    at: f.at,
                    target: f.target.clone(),
                    detail: f.detail.clone(),
                })
                .collect(),
        }
    }
}

/// The view of a team's audit for the window.
pub async fn audit_of(core: &Arc<Core>, team: &str) -> Result<AuditOf, String> {
    let link = core
        .teams_link()
        .ok_or_else(|| "Les équipes ne sont pas prêtes.".to_string())?;
    link.audit_of(team).await.map(|v| AuditOf::of(&v))
}
