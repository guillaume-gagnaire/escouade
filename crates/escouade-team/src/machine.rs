//! The audit machine (AU-5, `docs/TEAM-AUDIT.md` §3.2, S2): a device of the team that holds the keys reads what the
//! blind server cannot, and names it (A3-B). It never signs anything of the team's: it reads.
//!
//! - **What it reads**: the team's MLS group (members, devices, roles, epochs: the team's stream, each commit judged by
//!   the records of the epochs before and after it), the encrypted directory (the names each device wrote in the
//!   projects, and the catalog's short names), the team's `.escouade.yml` and its chain of versions, the circuit
//!   breakers (TS-15), the declaration, the versions and the revocation list of the private store (TS-14), the
//!   passages (TS-17), the claims of the projects it may read, and the facts of the stations (AU-3, AU-4) it opens with
//!   the key of the audit. The memory and the costs' budgets are the core's to read (`src-tauri/src/teamauditor.rs`):
//!   their rules live there.
//! - **What it says** ([`Found`]): an event of the closed list (`escouade_audit::Fact`), named, never a title, a
//!   description, a criterion nor a text (A3-B): members, devices, projects by their short name, tickets by their key.
//! - **The anchor** (§5.2, link 3): an event born of an entry of a stream carries the stream (`team`, a stream of the
//!   team by its name with `.` for `/`, as the server writes it: AU-2), the entry's number, the epoch the server gives it
//!   (a commit's own; for a message, the commits the stream holds before it, voids taken off) and the SHA-256 of its
//!   bytes as the server serves them. An entry it reads and has nothing to name of goes out as the machine's
//!   `stream.written`, named: every entry the server says of a stream it follows has its event here, which is what the
//!   cross-check of `escouade-audit verify` needs (§5.3). The operations of the projects and the totals of the costs are
//!   their work: the server does not say them, nor does the machine.
//! - **What it does not see**: a project kept to some members it is not among ([`Pass::unfollowed`]): the screen says
//!   it (« 3 projets sur 12 ne sont pas suivis »); the server goes on saying their claims, under opaque ids.
//! - **The order**: each stream from where it stopped ([`save`] once what was found is in the outputs' buffers), what
//!   was found sorted by the hour of its entry: a device that emits only while it is open (an administrator's, A2-A's
//!   recourse) says at its return, in the journal's order, what happened while it was closed.

use std::collections::{BTreeMap, BTreeSet};

use escouade_audit::event::{
    Admission, Change, Claim, CommandChange, DeviceAdded, DeviceKind as AuditKind, DeviceRevoked,
    DeviceTarget, DigestChange, EpochCause, EpochOpened, Handoff, KeysTarget, KillSwitch,
    MemberChange, MemberTarget, NamespaceDeclared, NamespaceTarget, Plain, PlainChange,
    PluginPublished, PluginTarget, Recipient, Role as AuditRole, RoleChanged, RoleTarget, Scope,
    ScopeTarget, SettingsChanged, SignersChanged, StoreRevoked, StreamTarget, TicketTarget, Who,
};
use escouade_audit::words::{
    Namespace, PluginId, PublicKey, SettingKey, TicketKey, Version as AuditVersion,
};
use escouade_audit::{
    Actor, Anchor, CommandPrint, Digest, Fact, Id, List, Name, Nothing, Reason, Time, Token,
};
use escouade_team_crypto::{DeviceId, DeviceKind, MemberId, ProjectId};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::Digest as _;

use crate::keyring::{self, Opened};
use crate::team::Team;
use crate::wire::{Entry, Kind};
use crate::{audit, breaker, catalog, costs, plugins, proposals, settings, Error};

const STATE: &str = "machine";

/// The most changes of a setting in one event: a version that changes more goes out in several (each under 8 KiB in
/// syslog).
const CHANGES_AN_EVENT: usize = 8;

/// What the machine found, to emit: the event, the hour of its fact (ms), its anchor, whether it is a station's fact
/// it opened (S3, its `source` then `device`), and the hour the server received it (ms, a station's fact).
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub fact: Fact,
    pub at: i64,
    pub anchor: Option<Anchor>,
    pub station: bool,
    pub seen: Option<i64>,
}

/// A pass: what was found, the team's projects and those the machine does not follow, and where it would stop.
#[derive(Clone, Debug, Default)]
pub struct Pass {
    pub found: Vec<Found>,
    /// The team's projects (the catalog's, with a journal).
    pub projects: usize,
    /// Their short names when the machine does not follow them: kept to some members it is not among.
    pub unfollowed: Vec<String>,
    state: State,
}

/// Where a stream was read to: the last entry's number, and the commits it holds before the next (voids taken off).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Cursor {
    seq: u64,
    commits: u64,
}

/// A passage under way, as the machine saw it last: its claim, its ticket's object, the devices it goes from and to.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Offered {
    claim: String,
    ticket: String,
    from: String,
    to: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct State {
    /// By the stream's name.
    cursors: BTreeMap<String, Cursor>,
    /// By project (hex): the claims held (claim hex → (holder hex, token)).
    claims: BTreeMap<String, BTreeMap<String, (String, u64)>>,
    /// By project (hex): the offers of a passage (object hex).
    offers: BTreeMap<String, BTreeMap<String, Offered>>,
}

/// The names the machine knows: of the members and their devices (the directory each device writes in the projects),
/// and of the projects (their short name in the catalog).
#[derive(Clone, Debug, Default)]
pub struct Names {
    members: BTreeMap<MemberId, String>,
    devices: BTreeMap<[u8; 16], (MemberId, String)>,
    projects: BTreeMap<String, String>,
}

/// A name as the model takes it: 80 characters at most.
fn name_of(s: &str) -> Option<Name> {
    let cut: String = s.trim().chars().take(80).collect();
    Name::new(cut).ok()
}

fn id_hex(bytes: &[u8]) -> Id {
    Id::new(hex::encode(bytes)).expect("hexadecimal is an id")
}

fn id_of(s: &str) -> Option<Id> {
    Id::new(s.to_ascii_lowercase()).ok()
}

impl Names {
    /// What this device read of the names, now.
    pub fn of(team: &mut Team) -> Names {
        let mut out = Names::default();
        let members: Vec<(MemberId, Vec<DeviceId>)> = team
            .members()
            .map(|ms| ms.into_iter().map(|(m, _, d)| (m, d)).collect())
            .unwrap_or_default();
        for p in team.projects() {
            let Ok(names) = team.names(p) else { continue };
            for (d, name) in names {
                if let Some((m, _)) = members.iter().find(|(_, ds)| ds.contains(&d)) {
                    out.members.entry(*m).or_insert_with(|| name.clone());
                    out.devices.insert(d.0, (*m, name));
                }
            }
        }
        if let Ok(c) = catalog::view(team) {
            for item in c.projects {
                if !item.project.board.is_empty() {
                    out.projects
                        .insert(item.project.board.to_ascii_lowercase(), item.project.name);
                }
            }
        }
        out
    }

    /// The members' names, by their id (hex).
    pub fn member_names(&self) -> BTreeMap<String, String> {
        self.members
            .iter()
            .map(|(m, n)| (hex::encode(m.0), n.clone()))
            .collect()
    }

    pub fn member(&self, m: &MemberId) -> Option<Name> {
        self.members.get(m).and_then(|n| name_of(n))
    }

    pub fn device(&self, d: &[u8; 16]) -> Option<Name> {
        self.devices.get(d).and_then(|(_, n)| name_of(n))
    }

    /// The short name of the project of the journal `hex`.
    pub fn project(&self, hex: &str) -> Option<Name> {
        self.projects
            .get(&hex.to_ascii_lowercase())
            .and_then(|n| name_of(n))
    }

    fn member_of_device(&self, d: &[u8; 16]) -> Option<MemberId> {
        self.devices.get(d).map(|(m, _)| *m)
    }
}

/// Who did it: the member and the device, named.
fn actor(team: &Team, names: &Names, member: Option<MemberId>, device: Option<[u8; 16]>) -> Actor {
    let member = member.or_else(|| {
        device.and_then(|d| {
            team.member_of(&DeviceId(d))
                .or_else(|| names.member_of_device(&d))
        })
    });
    Actor {
        member: member.map(|m| id_hex(&m.0)),
        name: member.and_then(|m| names.member(&m)),
        device: device.map(|d| id_hex(&d)),
        kind: member
            .filter(|m| team.is_machine(m))
            .map(|_| AuditKind::Machine),
        ip: None,
    }
}

fn role_of(team: &Team, epoch: u64, member: &MemberId) -> AuditRole {
    if team.is_machine(member) {
        AuditRole::Service
    } else if team.admins_at(epoch).is_some_and(|a| a.contains(member)) {
        AuditRole::Admin
    } else {
        AuditRole::Member
    }
}

fn ct_of(e: &Entry) -> Digest {
    Digest::of(&e.payload)
}

/// The name of a stream in the audit, as the server writes it (AU-2): `team`, or a stream of the team with `.` for `/`.
pub fn stream_name(stream: &ProjectId) -> String {
    String::from_utf8_lossy(&stream.0).replace('/', ".")
}

/// The anchor of `e`, read after `cur`; and the cursor after it.
fn anchor_of(stream: &str, cur: Cursor, e: &Entry) -> (Anchor, Cursor) {
    let anchor = Anchor {
        stream: Token::new(stream).expect("a stream's name is a word"),
        n: e.seq,
        epoch: cur.commits,
        ct: ct_of(e),
    };
    let commits = match e.kind {
        Kind::Commit => cur.commits + 1,
        Kind::Void => cur.commits.saturating_sub(1),
        Kind::Message => cur.commits,
    };
    (
        anchor,
        Cursor {
            seq: e.seq,
            commits,
        },
    )
}

/// The machine's word of an entry it has nothing to name of: who wrote it, where.
fn written(stream: &str, actor: Actor) -> Fact {
    Fact::StreamWritten {
        actor,
        target: StreamTarget {
            stream: Token::new(stream).expect("a stream's name is a word"),
        },
        detail: Nothing {},
    }
}

fn found(fact: Fact, at: i64, anchor: Anchor) -> Found {
    Found {
        fact,
        at,
        anchor: Some(anchor),
        station: false,
        seen: None,
    }
}

// ---------- the team's stream: the MLS group ----------

/// The devices (kind device) of an epoch's leaves, by member.
fn devices_of(team: &Team, epoch: u64) -> Option<BTreeMap<[u8; 16], MemberId>> {
    Some(
        team.leaves_at(epoch)?
            .into_iter()
            .filter(|i| i.kind == DeviceKind::Device)
            .map(|i| (i.device.0, i.member))
            .collect(),
    )
}

/// What the commit from `epoch` to the next did, as the records of both epochs say; None when this device did not live
/// both (before it joined).
fn commit_facts(
    team: &Team,
    names: &Names,
    epoch: u64,
    by: Actor,
    by_member: Option<MemberId>,
) -> Option<Vec<Fact>> {
    let before = devices_of(team, epoch)?;
    let after = devices_of(team, epoch + 1)?;
    let members =
        |d: &BTreeMap<[u8; 16], MemberId>| -> BTreeSet<MemberId> { d.values().copied().collect() };
    let (mb, ma) = (members(&before), members(&after));
    let next = epoch + 1;
    let mut out = Vec::new();
    for m in ma.difference(&mb) {
        out.push(Fact::MemberAdded {
            actor: by.clone(),
            target: MemberTarget {
                member: id_hex(&m.0),
                name: names.member(m),
                role: role_of(team, next, m),
            },
            detail: MemberChange { epoch: next },
        });
    }
    for m in mb.difference(&ma) {
        out.push(Fact::MemberRemoved {
            actor: by.clone(),
            target: MemberTarget {
                member: id_hex(&m.0),
                name: names.member(m),
                role: role_of(team, epoch, m),
            },
            detail: MemberChange { epoch: next },
        });
    }
    let mut revoked = false;
    for (d, m) in &after {
        if before.contains_key(d) {
            continue;
        }
        let admitted_by = if by_member == Some(*m) {
            Admission::OwnDevice
        } else {
            Admission::Admin
        };
        out.push(Fact::DeviceAdded {
            actor: by.clone(),
            target: DeviceTarget {
                device: id_hex(d),
                kind: Some(if team.is_machine(m) {
                    AuditKind::Machine
                } else {
                    AuditKind::Desktop
                }),
                member: Some(id_hex(&m.0)),
                name: names.device(d),
            },
            detail: DeviceAdded { admitted_by },
        });
    }
    for (d, m) in &before {
        if after.contains_key(d) || !ma.contains(m) {
            continue;
        }
        revoked = true;
        out.push(Fact::DeviceRevoked {
            actor: by.clone(),
            target: DeviceTarget {
                device: id_hex(d),
                kind: None,
                member: Some(id_hex(&m.0)),
                name: names.device(d),
            },
            detail: DeviceRevoked { reason: None },
        });
    }
    let admin = |e: u64, m: &MemberId| team.admins_at(e).is_some_and(|a| a.contains(m));
    for m in ma.intersection(&mb) {
        let (was, is) = (admin(epoch, m), admin(next, m));
        if was != is && !team.is_machine(m) {
            let role = |a: bool| {
                if a {
                    AuditRole::Admin
                } else {
                    AuditRole::Member
                }
            };
            out.push(Fact::RoleChanged {
                actor: by.clone(),
                target: RoleTarget {
                    member: Some(id_hex(&m.0)),
                    device: None,
                    name: names.member(m),
                },
                detail: RoleChanged {
                    from: role(was),
                    to: role(is),
                },
            });
        }
    }
    let cause = if mb.difference(&ma).next().is_some() {
        EpochCause::Departure
    } else if revoked {
        EpochCause::Revocation
    } else {
        EpochCause::Rotation
    };
    out.push(Fact::EpochOpened {
        actor: by,
        target: Nothing {},
        detail: EpochOpened { epoch: next, cause },
    });
    Some(out)
}

async fn read_team_stream(
    team: &Team,
    names: &Names,
    state: &mut State,
    out: &mut Vec<Found>,
) -> Result<(), Error> {
    let name = "team";
    let mut cur = state.cursors.get(name).copied().unwrap_or_default();
    let held = team.epoch()?;
    'read: loop {
        let page = team.client().read_team(cur.seq, None).await?;
        for e in &page.entries {
            if e.seq <= cur.seq {
                break 'read;
            }
            if e.kind == Kind::Commit && e.epoch.is_none_or(|ep| ep + 1 > held) {
                // A commit this device has not applied yet: read again at the next pass.
                break 'read;
            }
            let (anchor, next) = anchor_of(name, cur, e);
            let author = names
                .member_of_device(&dev16(&e.device))
                .or_else(|| team.member_of(&DeviceId(dev16(&e.device))));
            let by = actor(team, names, author, Some(dev16(&e.device)));
            let at = e.at.saturating_mul(1000);
            let facts = match (e.kind, e.epoch) {
                (Kind::Commit, Some(epoch)) => commit_facts(team, names, epoch, by.clone(), author),
                _ => None,
            };
            match facts {
                Some(facts) => out.extend(facts.into_iter().map(|f| found(f, at, anchor.clone()))),
                None => out.push(found(written(name, by), at, anchor)),
            }
            cur = next;
        }
        if !page.more || page.entries.is_empty() {
            break;
        }
    }
    state.cursors.insert(name.to_owned(), cur);
    Ok(())
}

fn dev16(bytes: &[u8]) -> [u8; 16] {
    let mut d = [0u8; 16];
    let n = bytes.len().min(16);
    d[..n].copy_from_slice(&bytes[..n]);
    d
}

// ---------- the team's own streams ----------

/// The verified state of each stream of the team, read once a pass: an entry is named only when its module took it.
struct Verified {
    breakers: breaker::View,
    store: plugins::Store,
    settings: settings::View,
}

/// The value of a setting as the model takes it: a flag, a number, a word or words; None for anything else (a free
/// text, a path, an address, which the key alone says).
fn plain(v: &Value) -> Option<Plain> {
    match v {
        Value::Bool(b) => Some(Plain::Flag(*b)),
        Value::Number(n) => n.as_i64().map(Plain::Number),
        Value::String(s) => Token::new(s.clone()).ok().map(Plain::Word),
        Value::Array(items) => {
            let words: Option<Vec<Token>> = items
                .iter()
                .map(|i| i.as_str().and_then(|s| Token::new(s).ok()))
                .collect();
            words.and_then(|w| List::new(w).ok()).map(Plain::Words)
        }
        _ => None,
    }
}

fn value_digest(v: &Value) -> Digest {
    Digest::of(serde_json::to_string(v).unwrap_or_default().as_bytes())
}

fn command_of(v: &Value) -> CommandPrint {
    match v {
        Value::String(s) => CommandPrint::of(s),
        other => CommandPrint::of(&other.to_string()),
    }
}

/// The changes from `prev` to `next`, by the sort of each key: a sensitive key by the fingerprints of its values, an
/// executable one by its program and fingerprint (A8-A), the others by their plain value when it is one.
fn changes(
    prev: Option<&settings::TeamFile>,
    next: &settings::TeamFile,
    classify: &dyn settings::Classify,
) -> Vec<Change> {
    let empty = settings::TeamFile::default();
    let prev = prev.unwrap_or(&empty);
    let mut out = Vec::new();
    for part in [
        settings::Part::Defaults,
        settings::Part::Enforced,
        settings::Part::Proposed,
    ] {
        let (a, b) = (prev.part(part), next.part(part));
        let keys: BTreeSet<&String> = a.keys().chain(b.keys()).collect();
        for k in keys {
            let (from, to) = (a.get(k), b.get(k));
            if from == to {
                continue;
            }
            let Ok(key) = SettingKey::new(k.clone()) else {
                continue;
            };
            let sort = classify.sort(k);
            out.push(match sort {
                Some(settings::Sort::Sensitive) => Change::Sensitive(DigestChange {
                    key,
                    from: from.map(value_digest),
                    to: to.map(value_digest),
                }),
                Some(settings::Sort::Executable) => Change::Executable(CommandChange {
                    key,
                    from: from.map(command_of),
                    to: to.map(command_of),
                }),
                Some(settings::Sort::Restrict) => Change::Restrict(PlainChange {
                    key,
                    from: from.and_then(plain),
                    to: to.and_then(plain),
                }),
                _ => Change::Value(PlainChange {
                    key,
                    from: from.and_then(plain),
                    to: to.and_then(plain),
                }),
            });
        }
    }
    out
}

fn change_key(c: &Change) -> &SettingKey {
    match c {
        Change::Restrict(p) | Change::Value(p) => &p.key,
        Change::Sensitive(d) => &d.key,
        Change::Executable(x) => &x.key,
    }
}

fn who_of(names: &Names, member_hex: &str) -> Option<Who> {
    let mut m = [0u8; 16];
    hex::decode_to_slice(member_hex, &mut m).ok()?;
    Some(Who {
        member: id_hex(&m),
        name: names.member(&MemberId(m)),
    })
}

fn signers_of(names: &Names, signers: &[String]) -> List<Who> {
    List::new(
        signers
            .iter()
            .filter_map(|s| who_of(names, s))
            .take(escouade_audit::event::MAX_LIST)
            .collect(),
    )
    .expect("32 at most")
}

fn settings_facts(
    v: &verified::Settings<'_>,
    names: &Names,
    by: &Actor,
    classify: &dyn settings::Classify,
) -> Vec<Fact> {
    let mut out = Vec::new();
    let all = changes(v.prev.map(|p| &p.file), &v.this.file, classify);
    let reason = Some(v.this.note.as_str())
        .filter(|n| !n.trim().is_empty())
        .and_then(|n| Reason::new(n).ok());
    let signers = signers_of(names, &v.this.signers);
    let chunks: Vec<&[Change]> = if all.is_empty() {
        vec![&[]]
    } else {
        all.chunks(CHANGES_AN_EVENT).collect()
    };
    for chunk in chunks {
        let keys =
            List::new(chunk.iter().map(|c| change_key(c).clone()).collect()).expect("8 at most");
        out.push(Fact::SettingsChanged {
            actor: by.clone(),
            target: KeysTarget { keys },
            detail: SettingsChanged {
                version: v.this.number,
                changes: List::new(chunk.to_vec()).expect("8 at most"),
                signers: signers.clone(),
                reason: reason.clone(),
            },
        });
    }
    let (prev_signers, prev_quorum) = v
        .prev
        .map(|p| (p.file.signers.clone(), p.file.quorum))
        .unwrap_or_default();
    if prev_signers != v.this.file.signers || prev_quorum != v.this.file.quorum {
        let listed: Vec<String> = v
            .this
            .file
            .signers
            .iter()
            .map(|m| hex::encode(m.0))
            .collect();
        out.push(Fact::SettingsSignersChanged {
            actor: by.clone(),
            target: Nothing {},
            detail: SignersChanged {
                signers: signers_of(names, &listed),
                quorum: if v.this.need >= 2 { 2 } else { 1 },
            },
        });
    }
    out
}

mod verified {
    /// A version of the settings the module took, and the one before it.
    pub struct Settings<'a> {
        pub this: &'a crate::settings::VersionView,
        pub prev: Option<&'a crate::settings::VersionView>,
    }
}

fn scope_of(scope: &breaker::Scope, what: &breaker::What, names: &Names) -> Option<Scope> {
    Some(match (what, scope) {
        (breaker::What::Plugin { id, .. }, _) => Scope::Plugin(PluginId::new(id.clone()).ok()?),
        (breaker::What::Harness { id }, _) => Scope::Harness(Token::new(id.clone()).ok()?),
        (breaker::What::Model { id }, _) => Scope::Model(Token::new(id.clone()).ok()?),
        (breaker::What::Agents, breaker::Scope::Team) => Scope::Agents,
        // The scope « Overseer d'équipe » (OE-5): held for the team, or for a project, it is the Overseer's.
        (breaker::What::Overseer, _) => Scope::Overseer,
        (breaker::What::Agents, breaker::Scope::Project { project, name }) => {
            Scope::Project(escouade_audit::event::ProjectTarget {
                project: id_of(project)?,
                name: names.project(project).or_else(|| name_of(name)),
            })
        }
    })
}

/// The Ed25519 key of a minisign public key (its last 32 bytes), as the model writes keys.
fn minisign_key(public: &str) -> Option<PublicKey> {
    use base64::Engine as _;
    let raw = base64::engine::general_purpose::STANDARD
        .decode(public.trim())
        .ok()?;
    if raw.len() != 42 {
        return None;
    }
    PublicKey::new(format!(
        "ed25519:{}",
        base64::engine::general_purpose::STANDARD.encode(&raw[10..])
    ))
    .ok()
}

fn plugin_target(id: &str, version: Option<&str>) -> Option<PluginTarget> {
    Some(PluginTarget {
        plugin: PluginId::new(id).ok()?,
        version: version.and_then(|v| AuditVersion::new(v).ok()),
    })
}

/// The revoked entries of the team's revocation list: the plugin, its version when it names one.
fn revoked_of(json: &[u8]) -> Vec<(String, Option<String>, Option<String>)> {
    #[derive(Deserialize)]
    struct List {
        #[serde(default)]
        entries: Vec<Value>,
    }
    let Ok(l) = serde_json::from_slice::<List>(json) else {
        return Vec::new();
    };
    l.entries
        .into_iter()
        .filter_map(|e| {
            let id = e.get("id")?.as_str()?.to_owned();
            let version = match e.get("versions") {
                Some(Value::Array(v)) if v.len() == 1 => v[0].as_str().map(str::to_owned),
                _ => None,
            };
            let reason = e
                .get("reason")
                .and_then(|r| r.get("fr").or_else(|| r.get("en")))
                .and_then(Value::as_str)
                .map(str::to_owned);
            Some((id, version, reason))
        })
        .collect()
}

/// Who wrote an entry (its member and device, when its seal says it), and what it says, named.
type Named = (Option<(MemberId, [u8; 16])>, Vec<Fact>);

/// What an entry of a stream of the team says, named, when its module took it.
fn named_of(
    stream: ProjectId,
    payload: &[u8],
    seq: u64,
    team: &Team,
    names: &Names,
    v: &Verified,
    classify: &dyn settings::Classify,
) -> Result<Named, ()> {
    let all = |_: &Team, _: u64, _: &escouade_team_crypto::Identity| true;
    macro_rules! opened {
        ($t:ty) => {
            match keyring::open::<$t>(team, stream, payload, &all) {
                Opened::Ok(m, d, e) => (Some((m, d)), Some(e)),
                Opened::Later => return Err(()),
                _ => (None, None),
            }
        };
    }
    let by =
        |who: Option<(MemberId, [u8; 16])>| actor(team, names, who.map(|w| w.0), who.map(|w| w.1));
    if stream == breaker::BREAKER_STREAM {
        let (who, entry) = opened!(breaker::Entry);
        let facts = match entry {
            Some(breaker::Entry::Set {
                id,
                serial,
                scope,
                what,
                reason,
                ..
            }) => {
                let took = v
                    .breakers
                    .active
                    .iter()
                    .chain(v.breakers.lifted.iter().map(|l| &l.breaker))
                    .any(|b| b.id == hex::encode(id) && b.seq == seq);
                match (took, scope_of(&scope, &what, names)) {
                    (true, Some(scope)) => vec![Fact::KillswitchRaised {
                        actor: by(who),
                        target: ScopeTarget { scope },
                        detail: KillSwitch {
                            serial,
                            reason: Reason::new(reason).ok(),
                        },
                    }],
                    _ => vec![],
                }
            }
            Some(breaker::Entry::Lift { id, serial, .. }) => v
                .breakers
                .lifted
                .iter()
                .find(|l| l.breaker.id == hex::encode(id))
                .and_then(|l| scope_of(&l.breaker.scope, &l.breaker.what, names))
                .map(|scope| Fact::KillswitchLifted {
                    actor: by(who),
                    target: ScopeTarget { scope },
                    detail: KillSwitch {
                        serial,
                        reason: None,
                    },
                })
                .into_iter()
                .collect(),
            None => vec![],
        };
        return Ok((who, facts));
    }
    if stream == plugins::PLUGINS_STREAM {
        let (who, entry) = opened!(plugins::Entry);
        let facts = match entry {
            Some(plugins::Entry::Key {
                keys, namespace, ..
            }) if v.store.key.as_ref().is_some_and(|k| k.seq == seq) => {
                match (
                    Namespace::new(namespace).ok(),
                    keys.first().and_then(|k| minisign_key(k)),
                ) {
                    (Some(namespace), Some(key)) => vec![Fact::StoreNamespaceDeclared {
                        actor: by(who),
                        target: NamespaceTarget { namespace },
                        detail: NamespaceDeclared { key },
                    }],
                    _ => vec![],
                }
            }
            Some(plugins::Entry::Publish { .. }) => v
                .store
                .published
                .iter()
                .find(|p| p.seq == seq)
                .and_then(|p| {
                    let key = v.store.key.as_ref().and_then(|k| {
                        k.keys
                            .iter()
                            .find(|key| {
                                crate::signing::key_id(key).as_deref() == Some(p.signer.as_str())
                            })
                            .or(k.keys.first())
                            .and_then(|key| minisign_key(key))
                    })?;
                    Some(Fact::StorePluginPublished {
                        actor: by(who),
                        target: plugin_target(&p.statement.id, Some(&p.statement.version))?,
                        detail: PluginPublished {
                            archive: Digest::new(format!(
                                "sha256:{}",
                                p.statement.archive_sha256.to_ascii_lowercase()
                            ))
                            .ok()?,
                            permissions: List::new(Vec::new()).expect("empty"),
                            key,
                        },
                    })
                })
                .into_iter()
                .collect(),
            Some(plugins::Entry::Revocations { .. })
                if v.store.revocations.as_ref().is_some_and(|r| r.seq == seq) =>
            {
                let r = v.store.revocations.as_ref().expect("matched");
                revoked_of(&r.json)
                    .into_iter()
                    .filter_map(|(id, version, reason)| {
                        Some(Fact::StorePluginRevoked {
                            actor: by(who),
                            target: plugin_target(&id, version.as_deref())?,
                            detail: StoreRevoked {
                                serial: r.serial,
                                reason: reason.and_then(|r| Reason::new(r).ok()),
                            },
                        })
                    })
                    .take(escouade_audit::event::MAX_LIST)
                    .collect()
            }
            _ => vec![],
        };
        return Ok((who, facts));
    }
    if stream == settings::SETTINGS_STREAM {
        let (who, entry) = opened!(settings::Entry);
        let facts = match entry {
            Some(settings::Entry::Version { body }) => {
                let digest = hex::encode(settings::digest(&body));
                let taken = |s: &settings::Status| {
                    matches!(s, settings::Status::Applied | settings::Status::Superseded)
                };
                match v
                    .settings
                    .versions
                    .iter()
                    .find(|x| x.digest == digest && taken(&x.status))
                {
                    Some(this) => {
                        let prev = v
                            .settings
                            .versions
                            .iter()
                            .filter(|x| x.number < this.number && taken(&x.status))
                            .max_by_key(|x| x.number);
                        settings_facts(
                            &verified::Settings { this, prev },
                            names,
                            &by(who),
                            classify,
                        )
                    }
                    None => vec![],
                }
            }
            _ => vec![],
        };
        return Ok((who, facts));
    }
    // Another stream of the team (the catalog, the proposals, the costs' and the audit's keys): who wrote, nothing to name.
    match keyring::open::<serde::de::IgnoredAny>(team, stream, payload, &all) {
        Opened::Ok(m, d, _) => Ok((Some((m, d)), vec![])),
        Opened::Later => Err(()),
        _ => Ok((None, vec![])),
    }
}

/// The streams of the team the machine reads entry by entry; the totals of the costs are each station's work and the
/// facts of the stations go by [`audit::take`].
const STREAMS: [ProjectId; 7] = [
    settings::SETTINGS_STREAM,
    proposals::PROPOSAL_STREAM,
    catalog::CATALOG_STREAM,
    costs::KEY_STREAM,
    plugins::PLUGINS_STREAM,
    breaker::BREAKER_STREAM,
    audit::KEY_STREAM,
];

async fn read_own_streams(
    team: &mut Team,
    names: &Names,
    state: &mut State,
    out: &mut Vec<Found>,
    classify: &dyn settings::Classify,
) -> Result<(), Error> {
    let verified = Verified {
        breakers: breaker::sync(team).await.or_else(|_| breaker::view(team))?,
        store: plugins::sync(team).await.or_else(|_| plugins::view(team))?,
        settings: settings::sync(team, classify)
            .await
            .or_else(|_| settings::view(team, classify))?,
    };
    let _ = catalog::sync(team).await;
    for stream in STREAMS {
        let name = stream_name(&stream);
        let mut cur = state.cursors.get(&name).copied().unwrap_or_default();
        'read: loop {
            let page = team.client().read_project(&stream.0, cur.seq, None).await?;
            for e in &page.entries {
                if e.seq <= cur.seq {
                    break 'read;
                }
                let Ok((who, facts)) =
                    named_of(stream, &e.payload, e.seq, team, names, &verified, classify)
                else {
                    break 'read;
                };
                let (anchor, next) = anchor_of(&name, cur, e);
                let at = e.at.saturating_mul(1000);
                if facts.is_empty() {
                    let by = match who {
                        Some((m, d)) => actor(team, names, Some(m), Some(d)),
                        None => actor(team, names, None, Some(dev16(&e.device))),
                    };
                    out.push(found(written(&name, by), at, anchor));
                } else {
                    out.extend(facts.into_iter().map(|f| found(f, at, anchor.clone())));
                }
                cur = next;
            }
            if !page.more || page.entries.is_empty() {
                break;
            }
        }
        state.cursors.insert(name, cur);
    }
    Ok(())
}

// ---------- the facts of the stations ----------

/// The fact with its actor named.
fn named(fact: Fact, names: &Names) -> Fact {
    let (actor, target, detail) = fact.parts();
    let mut a: Actor = serde_json::from_value(actor).unwrap_or_default();
    if a.name.is_none() {
        let member = a.member.as_ref().and_then(|m| {
            let mut b = [0u8; 16];
            hex::decode_to_slice(m.as_str(), &mut b)
                .ok()
                .map(|()| MemberId(b))
        });
        a.name = member.and_then(|m| names.member(&m));
    }
    let actor = serde_json::to_value(a).unwrap_or_default();
    Fact::from_parts(fact.name(), actor, target, detail).unwrap_or(fact)
}

async fn read_facts(team: &mut Team, names: &Names, out: &mut Vec<Found>) -> Result<(), Error> {
    if !audit::emitters(team)?.contains_key(&hex::encode(team.identity().device.0)) {
        return Ok(());
    }
    let taken = audit::take(team).await?;
    let name = stream_name(&audit::FACTS_STREAM);
    for entry in &taken.entries {
        let anchor = Anchor {
            stream: Token::new(name.clone()).expect("a word"),
            n: entry.seq,
            epoch: 0,
            ct: Digest::new(format!("sha256:{}", hex::encode(entry.ct))).expect("a digest"),
        };
        if entry.facts == 0 {
            let mut d = [0u8; 16];
            let _ = hex::decode_to_slice(&entry.device, &mut d);
            out.push(found(
                written(&name, actor(team, names, None, Some(d))),
                entry.seen,
                anchor,
            ));
            continue;
        }
        for r in taken.facts.iter().filter(|r| r.seq == entry.seq) {
            out.push(Found {
                fact: named(r.fact.clone(), names),
                at: r.at,
                anchor: Some(anchor.clone()),
                station: true,
                seen: Some(r.seen),
            });
        }
    }
    Ok(())
}

// ---------- the projects: claims and passages ----------

/// The key of the ticket whose claim is `claim` (hex), in the project's copy.
fn ticket_key(
    team: &mut Team,
    project: ProjectId,
    claim: &str,
    object: Option<&str>,
) -> Option<TicketKey> {
    let r = team.replica(&project).ok()?;
    r.objects(Some("ticket"))
        .ok()?
        .into_iter()
        .find(|o| {
            object.is_some_and(|x| hex::encode(o.id.0) == x)
                || o.fields.get("claim").and_then(Value::as_str) == Some(claim)
        })
        .and_then(|o| {
            o.fields
                .get("key")
                .and_then(Value::as_str)
                .map(str::to_owned)
        })
        .and_then(|k| TicketKey::new(k).ok())
}

/// Whether this device may read the project (open to the team, or kept to devices it is among; the server refuses
/// its access to the others): None when the server does not answer.
async fn followed(team: &Team, project: &ProjectId) -> Option<bool> {
    match team.client().access(&project.0).await {
        Ok(access) => {
            let me = team.identity().device.0;
            Some(access.everyone || access.devices.iter().any(|d| d.as_slice() == me.as_slice()))
        }
        Err(e) if e.code().is_some() => Some(false),
        Err(_) => None,
    }
}

async fn read_projects(
    team: &mut Team,
    names: &Names,
    state: &mut State,
    out: &mut Vec<Found>,
) -> (usize, Vec<String>) {
    let items = catalog::view(team).map(|c| c.projects).unwrap_or_default();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64);
    let mut count = 0;
    let mut unfollowed = Vec::new();
    for item in items {
        let board = item.project.board.to_ascii_lowercase();
        let mut p = [0u8; 16];
        if hex::decode_to_slice(&board, &mut p).is_err() {
            continue;
        }
        count += 1;
        let pid = ProjectId(p);
        if followed(team, &pid).await == Some(false) {
            unfollowed.push(item.project.name.clone());
            continue;
        }
        let project = Some(id_hex(&p));
        // The claims: taken, given back, taken by another.
        if let Ok(claims) = team.claims(pid).await {
            let now_held: BTreeMap<String, (String, u64)> = claims
                .claims
                .iter()
                .filter_map(|c| {
                    Some((
                        hex::encode(&c.ticket),
                        (hex::encode(c.holder.as_ref()?), c.token),
                    ))
                })
                .collect();
            let was = state.claims.get(&board).cloned().unwrap_or_default();
            for (claim, (holder, token)) in &now_held {
                if was.get(claim) == Some(&(holder.clone(), *token)) {
                    continue;
                }
                let mut d = [0u8; 16];
                let _ = hex::decode_to_slice(holder, &mut d);
                let Some(item) = id_of(claim) else { continue };
                out.push(Found {
                    fact: Fact::ClaimTaken {
                        actor: actor(team, names, None, Some(d)),
                        target: TicketTarget {
                            item,
                            project: project.clone(),
                            ticket: ticket_key(team, pid, claim, None),
                        },
                        detail: Claim { token: *token },
                    },
                    at: now,
                    anchor: None,
                    station: false,
                    seen: None,
                });
            }
            for (claim, (holder, token)) in &was {
                if now_held.contains_key(claim) {
                    continue;
                }
                let mut d = [0u8; 16];
                let _ = hex::decode_to_slice(holder, &mut d);
                let Some(item) = id_of(claim) else { continue };
                out.push(Found {
                    fact: Fact::ClaimReleased {
                        actor: actor(team, names, None, Some(d)),
                        target: TicketTarget {
                            item,
                            project: project.clone(),
                            ticket: ticket_key(team, pid, claim, None),
                        },
                        detail: Claim { token: *token },
                    },
                    at: now,
                    anchor: None,
                    station: false,
                    seen: None,
                });
            }
            state.claims.insert(board.clone(), now_held);
        }
        // The passages: offered, then taken or withdrawn.
        if let Ok(offers) = team.handoffs(pid) {
            let now_offered: BTreeMap<String, Offered> = offers
                .iter()
                .map(|(o, f)| {
                    (
                        hex::encode(o.0),
                        Offered {
                            claim: f.claim.clone(),
                            ticket: f.ticket.clone(),
                            from: f.from.clone(),
                            to: f.to.clone(),
                        },
                    )
                })
                .collect();
            let branches: BTreeMap<String, String> = offers
                .iter()
                .map(|(o, f)| (hex::encode(o.0), f.branch.clone()))
                .collect();
            let was = state.offers.get(&board).cloned().unwrap_or_default();
            let holders = state.claims.get(&board).cloned().unwrap_or_default();
            let target = |team: &mut Team, o: &Offered| -> Option<TicketTarget> {
                Some(TicketTarget {
                    item: id_of(&o.claim)?,
                    project: project.clone(),
                    ticket: ticket_key(team, pid, &o.claim, Some(&o.ticket)),
                })
            };
            let device = |h: &str| {
                let mut d = [0u8; 16];
                hex::decode_to_slice(h, &mut d).ok().map(|()| d)
            };
            for (object, o) in &now_offered {
                if was.contains_key(object) {
                    continue;
                }
                let Some(t) = target(team, o) else { continue };
                let to = device(&o.to);
                out.push(Found {
                    fact: Fact::HandoffOffered {
                        actor: actor(team, names, None, device(&o.from)),
                        target: t,
                        detail: Handoff {
                            to: Some(Recipient {
                                member: to
                                    .and_then(|d| team.member_of(&DeviceId(d)))
                                    .map(|m| id_hex(&m.0)),
                                device: to.map(|d| id_hex(&d)),
                                name: to.and_then(|d| names.device(&d)),
                            }),
                            branch: branches.get(object).map(|b| Digest::of(b.as_bytes())),
                        },
                    },
                    at: now,
                    anchor: None,
                    station: false,
                    seen: None,
                });
            }
            for (object, o) in &was {
                if now_offered.contains_key(object) {
                    continue;
                }
                let Some(t) = target(team, o) else { continue };
                let taken = holders.get(&o.claim).is_some_and(|(h, _)| *h == o.to);
                let detail = Handoff {
                    to: None,
                    branch: None,
                };
                let fact = if taken {
                    Fact::HandoffTaken {
                        actor: actor(team, names, None, device(&o.to)),
                        target: t,
                        detail,
                    }
                } else {
                    Fact::HandoffWithdrawn {
                        actor: actor(team, names, None, device(&o.from)),
                        target: t,
                        detail,
                    }
                };
                out.push(Found {
                    fact,
                    at: now,
                    anchor: None,
                    station: false,
                    seen: None,
                });
            }
            state.offers.insert(board, now_offered);
        }
    }
    (count, unfollowed)
}

/// Follows and reads the projects of the team's catalog it may read (the names the devices wrote there, the tickets'
/// keys, the passages): an audit machine writes nothing in them.
async fn follow_projects(team: &mut Team) {
    let _ = catalog::sync(team).await;
    let items = catalog::view(team).map(|c| c.projects).unwrap_or_default();
    for item in items {
        let mut p = [0u8; 16];
        if hex::decode_to_slice(item.project.board.to_ascii_lowercase(), &mut p).is_err() {
            continue;
        }
        let pid = ProjectId(p);
        if followed(team, &pid).await == Some(false) {
            continue;
        }
        if team.follow(pid).is_ok() {
            if let Err(e) = team.read_project(pid).await {
                log::debug!("audit machine: a project of the catalog not read: {e}");
            }
        }
    }
}

// ---------- the pass ----------

/// Reads what happened since the last [`save`], and names it: the team's group, its own streams, the facts of the
/// stations, the claims and the passages of the projects it follows. Nothing is kept until [`save`]: a pass whose
/// events did not reach the outputs' buffers is read again.
pub async fn pass(team: &mut Team, classify: &dyn settings::Classify) -> Result<Pass, Error> {
    let mut state: State = team.load_extra(STATE)?.unwrap_or_default();
    follow_projects(team).await;
    let names = Names::of(team);
    let mut found = Vec::new();
    read_team_stream(team, &names, &mut state, &mut found).await?;
    read_own_streams(team, &names, &mut state, &mut found, classify).await?;
    read_facts(team, &names, &mut found).await?;
    let (projects, unfollowed) = read_projects(team, &names, &mut state, &mut found).await;
    found.sort_by_key(|f| f.at);
    Ok(Pass {
        found,
        projects,
        unfollowed,
        state,
    })
}

/// Keeps where the pass stopped: what it found is in the outputs' buffers.
pub fn save(team: &Team, pass: &Pass) -> Result<(), Error> {
    team.save_extra(STATE, &pass.state)
}

/// The hour of a found event, as the model writes it.
pub fn time(ms: i64) -> Time {
    Time::from_millis(ms)
}

/// The SHA-256 of `bytes`, as a fixed array (the tests).
pub fn sha256(bytes: &[u8]) -> [u8; 32] {
    sha2::Sha256::digest(bytes).into()
}
