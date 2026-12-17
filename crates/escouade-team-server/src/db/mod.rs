//! The base, behind `Store`: SQLite in WAL by default (rusqlite), PostgreSQL as an option (tokio-postgres).
//!
//! **Why not sqlx** (`docs/TEAM-SERVER.md` §14 proposed it for both): `libsqlite3-sys` declares `links = "sqlite3"`,
//! so a workspace holds one version of it. The app's lock holds 0.39.1 (rusqlite 0.41); sqlx 0.8.6 asks for 0.30.1
//! and sqlx 0.9.0 for `>=0.30.1, <0.38`. The server therefore takes rusqlite at the app's version for SQLite, and
//! tokio-postgres for PostgreSQL, both behind this trait.
//!
//! What it keeps is what `docs/TEAM-SERVER.md` §3.8 lets the server see, and nothing more: opaque ids, public keys,
//! roles, sizes, hours, which device wrote, the encrypted bytes. Tokens are kept as their SHA-256.

pub mod postgres;
pub mod sqlite;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::util::Id;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Admin,
    Member,
    /// A machine of the team (OE-1): the server sees only that sort, beside the device's opaque id. It keeps it off
    /// the administrators' routes and off the team's own streams; the devices refuse what it signs out of its role
    /// (`escouade_team_crypto::policy::may_sign`).
    Service,
}

impl Role {
    pub fn as_str(self) -> &'static str {
        match self {
            Role::Admin => "admin",
            Role::Member => "member",
            Role::Service => "service",
        }
    }

    pub fn parse(s: &str) -> Role {
        match s {
            "admin" => Role::Admin,
            "service" => Role::Service,
            _ => Role::Member,
        }
    }
}

/// A device as a member of a team (protocol 2, `docs/TEAM-MULTI.md` §3.1): the device of an account, seen through its
/// membership of `team`. Its role is the membership's; it is revoked when its membership, or the device itself, is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    pub id: Id,
    pub team: Id,
    pub public_key: [u8; 32],
    pub role: Role,
    /// When it entered the team.
    pub created_at: i64,
    pub revoked_at: Option<i64>,
    /// The day it last opened a session (TU-2): seconds since the epoch at midnight UTC, the day alone. None before
    /// its first session since the server kept it.
    pub seen_at: Option<i64>,
    /// The account it belongs to.
    pub account: Id,
}

/// A device of an account (protocol 2): the key it signs in with, for every team of its account. It belongs to an
/// account, never to a team; its teams are its memberships.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccountDevice {
    pub id: Id,
    pub account: Id,
    pub public_key: [u8; 32],
    pub created_at: i64,
    pub revoked_at: Option<i64>,
    /// The day it last opened a session (TU-2), midnight UTC.
    pub seen_at: Option<i64>,
    /// Added to its account, its words not compared yet (ESC-909): until then, the server gives it nothing but its
    /// request to enter ([`crate::auth::Signed`]); past this hour, it is refused and swept. None: admitted.
    pub pending_until: Option<i64>,
}

impl AccountDevice {
    /// Whether it may open a session at `now`: not revoked, and not left waiting past its time.
    pub fn may_sign_in(&self, now: i64) -> bool {
        self.revoked_at.is_none() && self.pending_until.is_none_or(|until| until > now)
    }
}

/// How a device added to an account waits for its admission (ESC-909).
#[derive(Clone, Copy, Debug)]
pub struct Waiting {
    pub until: i64,
    /// The SHA-256 of the token it entered with: what the device that added it knows it by.
    pub grant: [u8; 32],
    /// The device that added it: the new one goes in no team this one is no longer in (ESC-914).
    pub by: Id,
}

/// Who makes an enrolment token: the administrator's device that registers it, and the device it is of when that is
/// another one (the invitation of a member, ESC-914).
#[derive(Clone, Copy, Debug)]
pub struct Maker {
    pub by: Id,
    pub asked: Option<Id>,
}

impl From<Id> for Maker {
    fn from(by: Id) -> Maker {
        Maker { by, asked: None }
    }
}

/// What a removal did (ESC-914): the devices that were still in the team, and those still in it that came by an
/// invitation of the person taken out (the administrator's app knows whether the team's group took them).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Removal {
    pub removed: Vec<Id>,
    pub invited: Vec<Id>,
}

/// A device whose place in a team ends, and whether it was one of its administrators.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Leaving {
    pub device: Id,
    pub admin: bool,
}

/// A device's place in a team, over or not, as a removal reads it ([`PLACES`]).
pub(crate) struct Place {
    pub device: Id,
    pub account: Id,
    pub role: Role,
    pub over: bool,
    pub invited_by: Option<Id>,
}

/// The places of a team ({team}).
pub(crate) const PLACES: &str =
    "SELECT m.device_id, d.account_id, m.role, COALESCE(m.revoked_at, d.revoked_at), m.invited_by
    FROM memberships m JOIN devices d ON d.id = m.device_id WHERE m.team_id = {team} ORDER BY m.device_id";

/// Who leaves the team with the devices `named`, asked by the administrator's device `by`: every device of their
/// accounts, the places over included. A device the team never had is passed over, its answer the same.
pub(crate) fn who_leaves(
    places: &[Place],
    by: &Id,
    named: &[Id],
) -> Result<(Vec<Leaving>, Removal)> {
    let admin = places
        .iter()
        .find(|p| p.device == *by && !p.over && p.role == Role::Admin)
        .ok_or(StoreError::NotAdmin)?;
    let accounts: std::collections::HashSet<Id> = places
        .iter()
        .filter(|p| named.contains(&p.device))
        .map(|p| p.account)
        .collect();
    if accounts.contains(&admin.account) {
        return Err(StoreError::Themself);
    }
    let (theirs, others): (Vec<&Place>, Vec<&Place>) =
        places.iter().partition(|p| accounts.contains(&p.account));
    let leaving = theirs
        .iter()
        .map(|p| Leaving {
            device: p.device,
            admin: !p.over && p.role == Role::Admin,
        })
        .collect();
    let theirs_by = |by: Option<Id>| by.is_some_and(|by| theirs.iter().any(|t| t.device == by));
    let removal = Removal {
        removed: theirs
            .iter()
            .filter(|p| !p.over)
            .map(|p| p.device)
            .collect(),
        invited: others
            .iter()
            .filter(|p| !p.over && theirs_by(p.invited_by))
            .map(|p| p.device)
            .collect(),
    };
    Ok((leaving, removal))
}

/// The entry of a device in a team, told from another entry of the same device: the epoch of the team's stream then (0
/// for its first device, and for one that came before the server kept it), and the hour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EntryOf {
    pub epoch: u64,
    pub since: i64,
}

/// How a device came into a team (ESC-917): what an administrator's device compares the server's list to the group with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entered {
    pub device: Id,
    pub entry: EntryOf,
    /// The device whose invitation, or whose account's code, it came by. None by the team code, by the operator's token,
    /// and for the team's first.
    pub by: Option<Id>,
    /// By the operator's token, to recover the team: its leaf in the group has another id than the server's.
    pub recovery: bool,
    /// Added to its account, its words not compared yet (ESC-909).
    pub waits: bool,
}

/// The entries of the devices of {team} that are in it.
pub(crate) const ENTRIES: &str =
    "SELECT m.device_id, m.entered_epoch, m.created_at, m.invited_by, m.recovery, d.pending_until
    FROM memberships m JOIN devices d ON d.id = m.device_id
    WHERE m.team_id = {team} AND m.revoked_at IS NULL AND d.revoked_at IS NULL ORDER BY m.device_id";

/// The entry of {device} in {team}, if it is still the one of {epoch} and {since}.
pub(crate) const THAT_ENTRY: &str = "SELECT 1 FROM memberships
    WHERE team_id = {team} AND device_id = {device} AND COALESCE(entered_epoch, 0) = {epoch} AND created_at = {since}";

/// Puts {device} in {team} by a token, or by its account: each use of a token is a new entry, for a device that was
/// there too.
pub(crate) const ENTER: &str =
    "INSERT INTO memberships (team_id, device_id, role, created_at, invited_by, entered_epoch, recovery)
    VALUES ({team}, {device}, {role}, {now}, {by}, (SELECT commits FROM teams WHERE id = {team}), {recovery})
    ON CONFLICT (team_id, device_id) DO UPDATE SET role = excluded.role, revoked_at = NULL,
      created_at = excluded.created_at, invited_by = excluded.invited_by,
      entered_epoch = excluded.entered_epoch, recovery = excluded.recovery";

/// A team a device is a member of, with its role there on the server (in step with the team's MLS roster).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Membership {
    pub team: Id,
    pub role: Role,
}

/// Who a token enrols: a new device (its account made with it), or a device already signed in, which joins the
/// token's team with its own account.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Enrollee {
    New([u8; 32]),
    Signed(Id),
}

/// A role of an account on the server itself (MT-2, `docs/TEAM-MULTI.md` §3.2), apart from any team: its owner (the
/// account that took it), its operators (the owner's rights, but naming others), the accounts the policy lets make
/// teams (M1-C). None of them enters a team by it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServerRole {
    Owner,
    Operator,
    Creator,
}

impl ServerRole {
    pub fn as_str(self) -> &'static str {
        match self {
            ServerRole::Owner => "owner",
            ServerRole::Operator => "operator",
            ServerRole::Creator => "creator",
        }
    }

    pub fn parse(s: &str) -> Option<ServerRole> {
        match s {
            "owner" => Some(ServerRole::Owner),
            "operator" => Some(ServerRole::Operator),
            "creator" => Some(ServerRole::Creator),
            _ => None,
        }
    }

    /// The owner and the operators manage the server.
    pub fn manages(self) -> bool {
        matches!(self, ServerRole::Owner | ServerRole::Operator)
    }
}

/// An account's role on the server, since when.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ServerRoleOf {
    pub account: Id,
    pub role: ServerRole,
    pub since: i64,
}

/// Who makes teams (M1-C): the owner, the operators and the accounts they allow one by one (closed, the default), or
/// every account under the ceilings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Creators {
    #[default]
    Allowed,
    Anyone,
}

/// Who signs up (M2-A, decided on 2026-12-11): an account is born only of a gesture that needs it (the claim, an
/// invitation or a recovery token, and with MT-4 to MT-6 a team made by an allowed account or a request with a valid
/// team code), never empty: no route makes an account without one of these proofs. The other options of M2 were set
/// aside; the field keeps the place of a choice to come.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Signup {
    #[default]
    Gesture,
}

/// The server's policy and quotas (M1-C, M2-A, M8-C), kept in the base; the configuration gives the values until the
/// owner sets them. A ceiling of 0 is none.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Policy {
    pub creators: Creators,
    pub signup: Signup,
    /// The quota of a team that has none of its own (its files and streams).
    pub team_bytes: u64,
    /// The bytes of every team together (the server's ceiling): 0, none.
    pub server_bytes: u64,
    /// The teams of the server: 0, none.
    pub max_teams: u32,
    /// The teams an account makes.
    pub teams_per_account: u32,
    /// The largest file a device puts (MT-10); None: the configuration's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_file: Option<u64>,
}

/// The teams an account makes by default (§9).
pub const TEAMS_PER_ACCOUNT: u32 = 3;

impl Policy {
    /// The policy of a server whose owner set none: closed (M1-A), by gesture (M2-A), the configuration's quota.
    pub fn default_with(team_bytes: u64) -> Policy {
        Policy {
            creators: Creators::Allowed,
            signup: Signup::Gesture,
            team_bytes,
            server_bytes: 0,
            max_teams: 0,
            teams_per_account: TEAMS_PER_ACCOUNT,
            max_file: None,
        }
    }
}

/// Whether an account of `role` on the server, which made `made` teams, may make one more when the server holds `teams`
/// (M1-C, M8-C): the owner, the operators and the accounts allowed (every account when the policy is open), under the
/// teams per account and the teams of the server. The reason of a refusal, an error's code: `not_allowed`,
/// `teams_per_account`, `max_teams`. The same for both bases, in the transaction that makes the team.
pub(crate) fn may_make_team(
    policy: &Policy,
    role: Option<ServerRole>,
    made: u64,
    teams: u64,
) -> Result<()> {
    if policy.creators == Creators::Allowed && role.is_none() {
        return Err(StoreError::NoTeam("not_allowed"));
    }
    // The owner and the operators are not bounded by the teams per account: they run the server.
    if !role.is_some_and(ServerRole::manages) && made >= policy.teams_per_account as u64 {
        return Err(StoreError::NoTeam("teams_per_account"));
    }
    if policy.max_teams > 0 && teams >= policy.max_teams as u64 {
        return Err(StoreError::NoTeam("max_teams"));
    }
    Ok(())
}

/// A team as the owner and the operators see it (§3.2): what the server keeps already, never a name nor a content.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerTeam {
    pub id: Id,
    pub created_at: i64,
    /// The account that made it.
    pub created_by: Option<Id>,
    /// Its accounts and devices, not revoked.
    pub accounts: u64,
    pub devices: u64,
    /// The bytes it keeps.
    pub bytes: u64,
    pub suspended_at: Option<i64>,
    /// Its own quota (None: the policy's).
    pub quota: Option<u64>,
}

/// What a stream entry is, for the server: an MLS commit (ordered by epoch, the first one wins: the team's group in the
/// team's stream, a project's own group in its stream), the void of the commit that won an epoch (SR2-02: an
/// administrator's device says it is null, the epoch is free again) or anything else.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Commit,
    Message,
    Void,
}

impl Kind {
    pub fn code(self) -> i64 {
        match self {
            Kind::Commit => 1,
            Kind::Message => 0,
            Kind::Void => 2,
        }
    }

    pub fn from_code(c: i64) -> Kind {
        match c {
            1 => Kind::Commit,
            2 => Kind::Void,
            _ => Kind::Message,
        }
    }
}

/// One entry of a stream, as kept and as served.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub seq: u64,
    pub kind: Kind,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub epoch: Option<u64>,
    #[serde(with = "serde_bytes")]
    pub device: Vec<u8>,
    pub at: i64,
    #[serde(with = "serde_bytes")]
    pub payload: Vec<u8>,
}

/// A project's snapshot (TS-5): the encrypted state of the project at `upto`, made by a device of the team.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub upto: u64,
    pub device: Id,
    pub at: i64,
    pub payload: Vec<u8>,
}

/// Where an entry goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stream {
    Team,
    Project(Id),
}

impl Stream {
    /// Where its entries are: the table, and the project it is the stream of.
    fn place(&self) -> (&'static str, Option<&Id>) {
        match self {
            Stream::Team => ("team_entries", None),
            Stream::Project(p) => ("project_entries", Some(p)),
        }
    }
}

#[derive(Clone, Debug)]
pub struct NewEntry {
    pub kind: Kind,
    pub epoch: Option<u64>,
    pub device: Id,
    pub at: i64,
    pub payload: Vec<u8>,
    /// A write of a ticket's holder (TS-6): refused when its claim token is no longer the current one.
    pub fence: Option<Fence>,
    /// A write that says it is the holder's of a lease of the team (OE-2): refused when its token is no longer the
    /// current one, or its lease is over.
    pub lease: Option<LeaseFence>,
    /// The device is an administrator's on the server: after a void, the epoch is kept to the administrators until
    /// their next commit (SR2-02).
    pub by_admin: bool,
}

/// Who reads and writes a project on the server (TS-6, `docs/TEAM-SERVER.md` §2.6): every device of the team, or
/// those listed. A project the server never heard of is open to every device of the team until its first write,
/// which makes it so (an administrator restricts it).
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Access {
    pub everyone: bool,
    pub devices: Vec<Id>,
}

impl Access {
    pub fn admits(&self, device: &Id) -> bool {
        self.everyone || self.devices.contains(device)
    }

    pub(crate) fn devices_bytes(&self) -> Vec<u8> {
        self.devices.concat()
    }

    /// The bytes of a list without the devices `gone`; None when none of them was there.
    pub(crate) fn bytes_without(bytes: &[u8], gone: &[Leaving]) -> Option<Vec<u8>> {
        let mut access = Access::from_parts(false, bytes);
        let before = access.devices.len();
        access
            .devices
            .retain(|d| !gone.iter().any(|g| g.device == *d));
        (access.devices.len() < before).then(|| access.devices_bytes())
    }

    pub(crate) fn from_parts(everyone: bool, bytes: &[u8]) -> Access {
        Access {
            everyone,
            devices: bytes.as_chunks::<16>().0.to_vec(),
        }
    }
}

/// The claim of a ticket (TS-6, §4.2), by its opaque id: which device holds it, until when, under which token. The
/// server knows nothing else of the ticket: neither its title, nor its key, nor its column.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Claim {
    #[serde(with = "serde_bytes")]
    pub ticket: Vec<u8>,
    /// The device that holds it; still there once its lease is over, until another one takes it (« interrompu »).
    #[serde(default, with = "opt_id", skip_serializing_if = "Option::is_none")]
    pub holder: Option<Id>,
    /// The end of the lease (seconds); 0 when it was given back.
    pub until: i64,
    /// Grows at each claim: a write of the holder carries it, and one under an older token is refused.
    pub token: u64,
    /// Grows at each claim, release and write of the holder: what a claim expects, to take a ticket as it saw it.
    pub version: u64,
    pub claimed_at: i64,
    /// The holder's last renewal: its device no longer answers when it is long past.
    pub renewed_at: i64,
    /// The device that held it last, after a release or a take-over.
    #[serde(default, with = "opt_id", skip_serializing_if = "Option::is_none")]
    pub last_holder: Option<Id>,
    /// The device that handed it to its holder (TS-17, §11), while the holder has not taken it yet: it may take it back.
    #[serde(default, with = "opt_id", skip_serializing_if = "Option::is_none")]
    pub handed_by: Option<Id>,
}

mod opt_id {
    pub fn serialize<S: serde::Serializer>(v: &Option<[u8; 16]>, s: S) -> Result<S::Ok, S::Error> {
        match v {
            Some(b) => s.serialize_bytes(b),
            None => s.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: serde::Deserializer<'de>>(
        d: D,
    ) -> Result<Option<[u8; 16]>, D::Error> {
        let v: Option<serde_bytes::ByteBuf> = serde::Deserialize::deserialize(d)?;
        v.map(|b| {
            b.into_vec()
                .try_into()
                .map_err(|_| serde::de::Error::custom("an id is 16 bytes"))
        })
        .transpose()
    }
}

impl Claim {
    pub fn free(ticket: Id) -> Claim {
        Claim {
            ticket: ticket.to_vec(),
            holder: None,
            until: 0,
            token: 0,
            version: 0,
            claimed_at: 0,
            renewed_at: 0,
            last_holder: None,
            handed_by: None,
        }
    }
}

/// A holder's write: the ticket's claim and the token it holds it under.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fence {
    pub ticket: Id,
    pub token: u64,
}

/// What a device asks of a ticket's claim.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClaimAsk {
    /// Take it (free, its lease over, its holder gone, or already this device's: a new token), as it was at
    /// `expected` (its version) when given.
    Take { expected: Option<u64> },
    /// Keep it a lease longer, under its token (also once its lease is over, while nobody took it).
    Renew { token: u64 },
    /// Give it back.
    Release { token: u64 },
    /// Hand it to another device of the project (TS-17, §11), under its token: that device holds it at once, under a new
    /// token, for a longer lease, until it takes it (a new token again) or gives it back.
    Hand { token: u64, to: Id },
    /// Take back a ticket this device handed, under the token of the hand, while its new holder has not taken it.
    Withdraw { token: u64 },
}

/// The most claims a project keeps (one per ticket ever taken).
pub const MAX_CLAIMS: i64 = 100_000;

/// What a claim becomes (the same for both bases): `holder_ok` says its holder is still a device of the project (not
/// revoked, still with access); a holder gone holds nothing.
#[cfg(test)]
pub(crate) fn decide(
    current: Option<Claim>,
    ticket: Id,
    device: Id,
    ask: ClaimAsk,
    now: i64,
    lease: i64,
    holder_ok: bool,
) -> Result<Claim> {
    decide_with(current, ticket, device, ask, now, lease, holder_ok, true)
}

/// [`decide`], `to_ok` saying whether the device a hand goes to is one of the project (TS-17).
#[allow(clippy::too_many_arguments)]
pub(crate) fn decide_with(
    current: Option<Claim>,
    ticket: Id,
    device: Id,
    ask: ClaimAsk,
    now: i64,
    lease: i64,
    holder_ok: bool,
    to_ok: bool,
) -> Result<Claim> {
    let c = current.unwrap_or_else(|| Claim::free(ticket));
    let held_by_other = c.holder.is_some_and(|h| h != device) && c.until > now && holder_ok;
    match ask {
        ClaimAsk::Take { expected } => {
            if held_by_other {
                return Err(StoreError::Taken(c));
            }
            if expected.is_some_and(|v| v != c.version) {
                return Err(StoreError::StaleVersion(c));
            }
            Ok(Claim {
                holder: Some(device),
                until: now + lease,
                token: c.token + 1,
                version: c.version + 1,
                claimed_at: now,
                renewed_at: now,
                last_holder: c.holder.filter(|h| *h != device).or(c.last_holder),
                handed_by: None,
                ..c
            })
        }
        ClaimAsk::Renew { token } => {
            if c.holder != Some(device) || c.token != token {
                return Err(StoreError::ClaimLost(c));
            }
            Ok(Claim {
                until: now + lease,
                renewed_at: now,
                ..c
            })
        }
        ClaimAsk::Release { token } => {
            if c.holder != Some(device) || c.token != token {
                return Err(StoreError::ClaimLost(c));
            }
            Ok(Claim {
                holder: None,
                until: 0,
                version: c.version + 1,
                renewed_at: now,
                last_holder: Some(device),
                handed_by: None,
                ..c
            })
        }
        ClaimAsk::Hand { token, to } => {
            if c.holder != Some(device) || c.token != token {
                return Err(StoreError::ClaimLost(c));
            }
            if to == device || !to_ok {
                return Err(StoreError::NotInProject(c));
            }
            Ok(Claim {
                holder: Some(to),
                until: now + lease,
                token: c.token + 1,
                version: c.version + 1,
                claimed_at: now,
                renewed_at: now,
                last_holder: Some(device),
                handed_by: Some(device),
                ..c
            })
        }
        ClaimAsk::Withdraw { token } => {
            if c.handed_by != Some(device) || c.token != token || c.holder.is_none() {
                return Err(StoreError::ClaimLost(c));
            }
            Ok(Claim {
                holder: Some(device),
                until: now + lease,
                token: c.token + 1,
                version: c.version + 1,
                claimed_at: now,
                renewed_at: now,
                last_holder: c.holder,
                handed_by: None,
                ..c
            })
        }
    }
}

/// Whether a holder's write passes: its token is the claim's current one, and it is its holder's. It moves the
/// claim's version on.
pub(crate) fn fenced(current: Option<Claim>, fence: &Fence, device: Id) -> Result<Claim> {
    let c = current.unwrap_or_else(|| Claim::free(fence.ticket));
    if c.holder != Some(device) || c.token != fence.token {
        return Err(StoreError::StaleToken(c));
    }
    Ok(Claim {
        version: c.version + 1,
        ..c
    })
}

/// A lease of the team (OE-2, `docs/TEAM-OVERSEER.md` §7.1): one machine of the team holds it at a time (the team's
/// Overseer, `overseer`), the others wait. The server sees a name, a device and hours, and the token, nothing else.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lease {
    pub name: String,
    /// The device that holds it; still there once its lease is over, until another one takes it.
    #[serde(default, with = "opt_id", skip_serializing_if = "Option::is_none")]
    pub holder: Option<Id>,
    /// The end of the lease (seconds); 0 when it was given back.
    pub until: i64,
    /// Grows at each take: a write that says it is the holder's carries it, and one under an older token is refused.
    pub token: u64,
    /// When its holder took it (« depuis »).
    pub claimed_at: i64,
    /// Its holder's last renewal.
    pub renewed_at: i64,
}

impl Lease {
    pub fn free(name: &str) -> Lease {
        Lease {
            name: name.to_string(),
            holder: None,
            until: 0,
            token: 0,
            claimed_at: 0,
            renewed_at: 0,
        }
    }
}

/// What a machine asks of a lease of the team.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LeaseAsk {
    /// Take it: free, its lease over, its holder gone, or already this device's (a new token, which retires the old).
    Take,
    /// Keep it a lease longer, under its token (also once its lease is over, while nobody took it).
    Renew { token: u64 },
    /// Give it back.
    Release { token: u64 },
}

/// A write that says it is the holder's of a lease (an entry of the team's Overseer): its name and token.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LeaseFence {
    pub name: String,
    pub token: u64,
}

/// The most leases a team keeps (one per name: `overseer`, later one per project, O6-B).
pub const MAX_LEASES: i64 = 256;

/// Whether a name is one of a lease: 1 to 64 characters among `a-z`, `0-9`, `.`, `_`, `-`, a letter or a digit first.
pub fn lease_name_ok(name: &str) -> bool {
    let b = name.as_bytes();
    (1..=64).contains(&b.len())
        && b[0].is_ascii_alphanumeric()
        && b.iter().all(|c| {
            c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'.' | b'_' | b'-')
        })
}

/// What a lease becomes (the same for both bases): `holder_ok` says its holder is still a machine of the team (not
/// revoked); a holder gone holds nothing.
pub(crate) fn decide_lease(
    current: Option<Lease>,
    name: &str,
    device: Id,
    ask: LeaseAsk,
    now: i64,
    length: i64,
    holder_ok: bool,
) -> Result<Lease> {
    let l = current.unwrap_or_else(|| Lease::free(name));
    let held_by_other = l.holder.is_some_and(|h| h != device) && l.until > now && holder_ok;
    match ask {
        LeaseAsk::Take => {
            if held_by_other {
                return Err(StoreError::LeaseTaken(Box::new(l)));
            }
            Ok(Lease {
                holder: Some(device),
                until: now + length,
                token: l.token + 1,
                claimed_at: now,
                renewed_at: now,
                ..l
            })
        }
        LeaseAsk::Renew { token } => {
            if l.holder != Some(device) || l.token != token {
                return Err(StoreError::LeaseLost(Box::new(l)));
            }
            Ok(Lease {
                until: now + length,
                renewed_at: now,
                ..l
            })
        }
        LeaseAsk::Release { token } => {
            if l.holder != Some(device) || l.token != token {
                return Err(StoreError::LeaseLost(Box::new(l)));
            }
            Ok(Lease {
                holder: None,
                until: 0,
                renewed_at: now,
                ..l
            })
        }
    }
}

/// Whether a write under a lease passes: its token is the current one, it is its holder's, and the lease is not over
/// (a machine back from a cut renews before it speaks again in the name of the Overseer).
pub(crate) fn lease_fenced(
    current: Option<Lease>,
    fence: &LeaseFence,
    device: Id,
    now: i64,
) -> Result<()> {
    let l = current.unwrap_or_else(|| Lease::free(&fence.name));
    if l.holder != Some(device) || l.token != fence.token || l.until <= now {
        return Err(StoreError::StaleLease(Box::new(l)));
    }
    Ok(())
}

/// What a row with no payload of its own (a ticket's claim) is counted in its team's quota (SR2-04), so that the quota
/// bounds every row a device makes. An access list counts its devices' bytes; a project's counter and its access row
/// are one per project, bounded by `max_projects`.
pub const ROW_BYTES: u64 = 128;

/// The tables keyed by a team (`team_id`), which an erased team leaves (MT-2), before its row of `teams`.
pub(crate) const TEAM_TABLES: &[&str] = &[
    "team_entries",
    "project_entries",
    "projects",
    "snapshots",
    "files",
    "project_access",
    "claims",
    "team_leases",
    "project_keys",
    "dropped_entries",
    "memberships",
    "tokens",
    // The team code (MT-5): its lookup and its card go with the team.
    "team_codes",
    // What its people asked the server's operator (MT-10).
    "server_recoveries",
    "server_reports",
    // The requests to enter by the code, and the accounts that may no longer ask (MT-6).
    "join_requests",
    "join_blocks",
];

/// The schema of the server's own (MT-2), the same words on both bases: the roles of the accounts on the server, and
/// its settings (`policy`, in JSON; `owner_key`, the key of `ESCOUADE_OWNER` that took it).
pub(crate) const SERVER_SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS server_roles (
    account_id {BLOB} NOT NULL REFERENCES accounts(id),
    role TEXT NOT NULL,
    created_at {INT} NOT NULL,
    PRIMARY KEY (account_id, role)
);
CREATE TABLE IF NOT EXISTS server_settings (
    name TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS server_recoveries (
    hash {BLOB} PRIMARY KEY,
    team_id {BLOB} NOT NULL,
    at {INT} NOT NULL,
    settled_at {INT},
    granted {INT}
);
CREATE TABLE IF NOT EXISTS server_reports (
    team_id {BLOB} NOT NULL,
    project_id {BLOB} NOT NULL,
    seq {INT} NOT NULL,
    digest {BLOB} NOT NULL,
    device_id {BLOB} NOT NULL,
    at {INT} NOT NULL,
    PRIMARY KEY (team_id, project_id, seq)
);
";

/// The recoveries that wait at most for one team, and for the whole server (MT-10): asked without a session, they are
/// bounded.
pub const MAX_RECOVERIES_PER_TEAM: i64 = 5;
pub const MAX_RECOVERIES: i64 = 200;
/// The bytes of a recovery's hash its code to compare shows (`escouade_team::server::check_of`).
pub const CHECK_BYTES: usize = 4;
/// The entries an operator is asked to remove, at most at once for one team.
pub const MAX_REPORTS_PER_TEAM: i64 = 20;

/// A recovery asked by the holder of a team's recovery key (MT-10, `docs/TEAM-MULTI.md` §13): the SHA-256 of the token
/// their device drew, never the token. Granted, the token enrols that device, and nobody else ever saw it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recovery {
    pub hash: [u8; 32],
    pub team: Id,
    pub at: i64,
    /// Granted or refused; None while it waits.
    pub granted: Option<bool>,
}

/// An entry an administrator of a team asks the operator to remove (MT-10): which one, its digest as the device read it,
/// who asks and when.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    pub team: Id,
    /// The project's stream, None for the team's.
    pub project: Option<Id>,
    pub seq: u64,
    pub digest: [u8; 32],
    pub device: Id,
    pub at: i64,
}

/// What a column holds, to copy a base into the archive of a backup and back (MT-10): the same on both bases.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Col {
    Blob,
    Int,
    /// 0 or 1 in SQLite, a boolean in PostgreSQL.
    Bool,
    Text,
}

/// A value of a row copied.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Cell {
    Blob(Option<Vec<u8>>),
    Int(Option<i64>),
    Bool(Option<bool>),
    Text(Option<String>),
}

impl Cell {
    /// What it weighs in memory beside its own place.
    fn bytes(&self) -> usize {
        match self {
            Cell::Blob(v) => v.as_ref().map_or(0, Vec::len),
            Cell::Text(v) => v.as_ref().map_or(0, String::len),
            Cell::Int(_) | Cell::Bool(_) => 0,
        }
    }
}

/// The tables a backup carries, each after those it refers to, with their columns. A column added to the schema goes
/// here too (a test reads the schema). `server_roles` and `server_settings` have their own rule at a restoration.
pub(crate) const COPIED: &[(&str, &[(&str, Col)])] = &[
    (
        "accounts",
        &[
            ("id", Col::Blob),
            ("created_at", Col::Int),
            ("idle_since", Col::Int),
        ],
    ),
    (
        "teams",
        &[
            ("id", Col::Blob),
            ("created_at", Col::Int),
            ("created_by", Col::Blob),
            ("seq", Col::Int),
            ("commits", Col::Int),
            ("stored", Col::Int),
            ("reserved", Col::Int),
            ("suspended_at", Col::Int),
            ("quota", Col::Int),
        ],
    ),
    (
        "devices",
        &[
            ("id", Col::Blob),
            ("account_id", Col::Blob),
            ("public_key", Col::Blob),
            ("created_at", Col::Int),
            ("revoked_at", Col::Int),
            ("seen_at", Col::Int),
            ("pending_until", Col::Int),
            ("grant_hash", Col::Blob),
        ],
    ),
    (
        "memberships",
        &[
            ("team_id", Col::Blob),
            ("device_id", Col::Blob),
            ("role", Col::Text),
            ("created_at", Col::Int),
            ("revoked_at", Col::Int),
            ("invited_by", Col::Blob),
            ("entered_epoch", Col::Int),
            ("recovery", Col::Int),
        ],
    ),
    (
        "tokens",
        &[
            ("hash", Col::Blob),
            ("kind", Col::Int),
            ("team_id", Col::Blob),
            ("created_at", Col::Int),
            ("expires_at", Col::Int),
            ("used_at", Col::Int),
            ("reused_at", Col::Int),
            // Without it, a token would outlive the administrator who made it on the server restored.
            ("created_by", Col::Blob),
            // The same for the member whose invitation it is.
            ("asked_by", Col::Blob),
        ],
    ),
    (
        "team_entries",
        &[
            ("team_id", Col::Blob),
            ("seq", Col::Int),
            ("kind", Col::Int),
            ("epoch", Col::Int),
            ("device_id", Col::Blob),
            ("at", Col::Int),
            ("payload", Col::Blob),
            ("voided", Col::Int),
        ],
    ),
    (
        "projects",
        &[
            ("team_id", Col::Blob),
            ("id", Col::Blob),
            ("seq", Col::Int),
            ("commits", Col::Int),
            ("reserved", Col::Int),
            ("pruned", Col::Int),
        ],
    ),
    (
        "project_entries",
        &[
            ("team_id", Col::Blob),
            ("project_id", Col::Blob),
            ("seq", Col::Int),
            ("kind", Col::Int),
            ("epoch", Col::Int),
            ("device_id", Col::Blob),
            ("at", Col::Int),
            ("payload", Col::Blob),
            ("voided", Col::Int),
        ],
    ),
    (
        "snapshots",
        &[
            ("team_id", Col::Blob),
            ("project_id", Col::Blob),
            ("upto", Col::Int),
            ("device_id", Col::Blob),
            ("at", Col::Int),
            ("payload", Col::Blob),
            ("flagged_by", Col::Blob),
            ("flagged_at", Col::Int),
        ],
    ),
    (
        "files",
        &[
            ("team_id", Col::Blob),
            ("id", Col::Blob),
            ("size", Col::Int),
            ("device_id", Col::Blob),
            ("at", Col::Int),
            ("project_id", Col::Blob),
        ],
    ),
    (
        "project_access",
        &[
            ("team_id", Col::Blob),
            ("project_id", Col::Blob),
            ("everyone", Col::Bool),
            ("devices", Col::Blob),
        ],
    ),
    (
        "claims",
        &[
            ("team_id", Col::Blob),
            ("project_id", Col::Blob),
            ("ticket_id", Col::Blob),
            ("holder", Col::Blob),
            ("until", Col::Int),
            ("token", Col::Int),
            ("version", Col::Int),
            ("claimed_at", Col::Int),
            ("renewed_at", Col::Int),
            ("last_holder", Col::Blob),
            ("handed_by", Col::Blob),
        ],
    ),
    (
        "team_leases",
        &[
            ("team_id", Col::Blob),
            ("name", Col::Text),
            ("holder", Col::Blob),
            ("until", Col::Int),
            ("token", Col::Int),
            ("claimed_at", Col::Int),
            ("renewed_at", Col::Int),
        ],
    ),
    (
        "project_keys",
        &[
            ("team_id", Col::Blob),
            ("project_id", Col::Blob),
            ("n", Col::Int),
        ],
    ),
    (
        "dropped_entries",
        &[
            ("team_id", Col::Blob),
            ("project_id", Col::Blob),
            ("seq", Col::Int),
            ("kind", Col::Int),
            ("epoch", Col::Int),
            ("device_id", Col::Blob),
            ("written_at", Col::Int),
            ("size", Col::Int),
            ("digest", Col::Blob),
            ("operator", Col::Text),
            ("at", Col::Int),
        ],
    ),
    (
        "team_codes",
        &[
            ("team_id", Col::Blob),
            ("lookup", Col::Blob),
            ("card", Col::Blob),
            ("role", Col::Text),
            ("expires_at", Col::Int),
            ("set_at", Col::Int),
            // Already in `teams.stored`: left out, the code would be counted a second time ([`COUNT_CODES`], MT-9).
            ("bytes", Col::Int),
        ],
    ),
    // A request that waits still waits on the server restored, and a blocked account stays blocked (MT-6).
    (
        "join_requests",
        &[
            ("team_id", Col::Blob),
            ("id", Col::Blob),
            ("account_id", Col::Blob),
            ("device_id", Col::Blob),
            ("generation", Col::Int),
            ("key_package", Col::Blob),
            ("intro", Col::Blob),
            ("mac", Col::Blob),
            ("at", Col::Int),
            ("state", Col::Int),
            ("ended_at", Col::Int),
        ],
    ),
    (
        "join_blocks",
        &[
            ("team_id", Col::Blob),
            ("account_id", Col::Blob),
            ("at", Col::Int),
        ],
    ),
    (
        "server_roles",
        &[
            ("account_id", Col::Blob),
            ("role", Col::Text),
            ("created_at", Col::Int),
        ],
    ),
    (
        "server_settings",
        &[("name", Col::Text), ("value", Col::Text)],
    ),
];

/// What a restoration takes of a table: the server restored keeps the owner who took it and the key that took it
/// (`owner_key`); from the archive, the operators and the accounts allowed to make teams, and the policy alone.
pub(crate) fn restored_where(table: &str) -> &'static str {
    match table {
        "server_roles" => " WHERE role <> 'owner'",
        "server_settings" => " WHERE name = 'policy'",
        _ => "",
    }
}

pub(crate) use sqlite::check_copy;

/// The columns of a table, as a list for SQL.
pub(crate) fn column_list(columns: &[(&str, Col)]) -> String {
    columns
        .iter()
        .map(|(c, _)| *c)
        .collect::<Vec<_>>()
        .join(", ")
}

/// The name of an error's kind from its `Debug` (its variant), never its values (SR2-10).
pub(crate) fn kind_of(debug: &str) -> &str {
    let end = debug
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .unwrap_or(debug.len());
    &debug[..end]
}

/// The bounds a write is checked against, in its transaction.
#[derive(Clone, Copy, Debug)]
pub struct Quotas {
    pub team_bytes: u64,
    /// The same with the reserve of the administrators' commits and voids ([`crate::config::commit_reserve`]): what
    /// [`Quotas::bytes_for`] gives them, and nothing else.
    pub commit_bytes: u64,
    pub devices: u32,
    pub projects: u32,
}

impl Quotas {
    /// The bound an entry of a stream is checked against.
    pub(crate) fn bytes_for(&self, entry: &NewEntry) -> u64 {
        match entry.kind {
            Kind::Commit | Kind::Void if entry.by_admin => self.commit_bytes,
            _ => self.team_bytes,
        }
    }
}

/// For what only gives bytes back.
pub(crate) const NO_QUOTA: Quotas = Quotas {
    team_bytes: u64::MAX,
    commit_bytes: u64::MAX,
    devices: u32::MAX,
    projects: u32::MAX,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenKind {
    /// From an administrator: adds a device to the team (the entry point of TS-3's invitations).
    Device,
    /// From the operator (`escouade-team-server recovery-token`): adds a device to a team as an administrator of the
    /// server, for the holder of the recovery key the day every administrator lost their devices (TS-3, §3.5).
    Recovery,
}

impl TokenKind {
    pub fn code(self) -> i64 {
        match self {
            TokenKind::Device => 1,
            TokenKind::Recovery => 2,
        }
    }

    pub fn from_code(c: i64) -> TokenKind {
        match c {
            2 => TokenKind::Recovery,
            _ => TokenKind::Device,
        }
    }
}

/// An entry appended, and the epoch it stands at (`Store::append`): its own for a commit or a void, its stream's
/// (`stands`, the number of the stream's commits) for a message.
pub(crate) fn with_epoch(entry: Entry, stands: u64) -> (Entry, u64) {
    let epoch = match entry.kind {
        Kind::Message => stands,
        _ => entry.epoch.unwrap_or(stands),
    };
    (entry, epoch)
}

/// A project's snapshot a device found unreadable (SR2-01): its messages are never pruned while it is flagged, and an
/// administrator is told (`unreadable_snapshots`), with the device that posted it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unreadable {
    pub project: Id,
    pub upto: u64,
    /// The device that posted it, and when.
    pub device: Id,
    pub at: i64,
    /// The first device that found it unreadable, and when.
    pub flagged_by: Id,
    pub flagged_at: i64,
}

/// A file the base holds (SR2-03): its size, the device that put it, and the project it is attached to (None: put by
/// the old route or before SR2-03, its author's and the administrators' alone).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredFile {
    pub size: u64,
    pub device: Id,
    pub project: Option<Id>,
}

/// An entry the server's operator removed from a stream (`escouade-team-server drop-entry`, SR2-02): the line of the
/// audit kept in the base (who, when, what, the digest of the entry removed, never its bytes), and what a device reads
/// to tell a hole the operator made from a server that rolls back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dropped {
    /// The project's stream it was removed from, None for the team's.
    pub project: Option<Id>,
    pub seq: u64,
    pub kind: Kind,
    pub epoch: Option<u64>,
    /// The device that wrote it, when, and its size in bytes.
    pub device: Id,
    pub written_at: i64,
    pub size: u64,
    /// The SHA-256 of the entry as the server served it (its CBOR), the same a device keeps of the last one it read.
    pub digest: [u8; 32],
    /// Who removed it (the name the operator gave, or their account), and when.
    pub operator: String,
    pub at: i64,
}

/// The SHA-256 of an entry as the server serves it (its CBOR): a device keeps the same of the last entry it read.
pub fn entry_digest(e: &Entry) -> [u8; 32] {
    use sha2::Digest;
    let mut out = Vec::new();
    ciborium::into_writer(e, &mut out).expect("CBOR encodes into memory");
    sha2::Sha256::digest(&out).into()
}

/// An enrolment token of a team that may still serve.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TokenRow {
    pub hash: [u8; 32],
    /// The administrator's device that made it; None on a token of a base made before it was kept.
    pub by: Option<Id>,
    pub created_at: i64,
    pub expires_at: Option<i64>,
}

/// Ends the enrolment tokens a device made in a team, as it stops being one of its administrators ({team}, {device}:
/// the parameters): in the transaction that ends its role. Those whose maker is not known (made before it was kept, seven
/// days of life at most) end with any administrator. One that served stays, for its second use to be told. The same
/// words on both bases.
pub(crate) const END_TOKENS: &str =
    "DELETE FROM tokens WHERE team_id = {team} AND kind = 1 AND used_at IS NULL
    AND (created_by = {device} OR created_by IS NULL)";

/// Ends the open invitations of a device whose place in a team ends, whatever its role ({team}, {device}, ESC-914).
pub(crate) const END_INVITATIONS: &str =
    "DELETE FROM tokens WHERE team_id = {team} AND kind = 1 AND used_at IS NULL AND asked_by = {device}";

/// Since when the account of {device} is out of {team} with all its devices: no row while one is in it, NULL when none
/// ever was.
pub(crate) const ACCOUNT_OUT: &str =
    "SELECT MAX(m.revoked_at) FROM members m JOIN devices d ON d.id = m.id
    WHERE m.team_id = {team} AND d.account_id = (SELECT account_id FROM devices WHERE id = {device})
    HAVING COUNT(CASE WHEN m.revoked_at IS NULL THEN 1 END) = 0";

/// Whether a token does not bring a device back: an enrolment token made before the device was taken out of the team
/// (`before`, its place), or its whole account (`account_out`, ESC-914: none of its other devices comes by it either).
pub(crate) fn kept_out(
    before: Option<&Device>,
    account_out: Option<i64>,
    kind: TokenKind,
    created_at: i64,
) -> bool {
    let device_out = before.and_then(|m| m.revoked_at);
    kind == TokenKind::Device
        && device_out
            .max(account_out)
            .is_some_and(|at| created_at < at)
}

/// Whether the device {device} is an administrator of {team} now: who may make a token.
pub(crate) const IS_ADMIN: &str = "SELECT 1 FROM members
    WHERE team_id = {team} AND id = {device} AND role = 'admin' AND revoked_at IS NULL";

/// The enrolment tokens of a team that may still serve ({team}, {now}).
pub(crate) const LIVE_TOKENS: &str = "SELECT hash, created_by, created_at, expires_at FROM tokens
    WHERE team_id = {team} AND kind = 1 AND used_at IS NULL AND (expires_at IS NULL OR expires_at > {now})
    ORDER BY created_at, hash";

/// A token used again after its first use (a leaked invitation link): what an administrator is told.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TokenAlert {
    pub hash: [u8; 32],
    /// When it was used first, and again last.
    pub used_at: i64,
    pub reused_at: i64,
}

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("this token is unknown, used or expired")]
    BadToken,
    /// The token served already: kept used until it expires, so its second user is told so (and its team's
    /// administrators too).
    /// Its team, when the token is one's (the audit says whose, AU-2).
    #[error("this token was already used")]
    TokenUsed(Option<Id>),
    #[error("a team keeps one administrator on the server at least")]
    LastAdmin,
    #[error("this key already has a device")]
    KeyTaken,
    #[error("a commit already holds epoch {asked}; the next is {expected}")]
    EpochTaken {
        asked: u64,
        expected: u64,
        /// The entries from the commit that won the epoch on, a page at most.
        preceding: Vec<Entry>,
    },
    /// The commit that won the epoch was declared null (SR2-02): the epoch is kept to the administrators until their
    /// next commit.
    #[error("this epoch is kept to the administrators")]
    Reserved,
    /// A void that names no commit the stream may still free: not the last one, or one declared null already.
    #[error("this void is refused: {0}")]
    Void(&'static str),
    #[error("the team's quota is reached")]
    Quota,
    /// A snapshot older than the one kept, or beyond the stream.
    #[error("this snapshot is refused: {0}")]
    Snapshot(&'static str),
    /// An entry the operator may not remove (`drop-entry`): no such team, or a commit some other commit follows.
    #[error("this entry is not removed: {0}")]
    Drop(&'static str),
    #[error("too many {0}")]
    TooMany(&'static str),
    #[error("it exists already")]
    Exists,
    /// The device has no access to the project (TS-6).
    #[error("no access to this project")]
    NoAccess,
    /// Only an administrator changes who has access to a project.
    #[error("an administrator's")]
    NotAdmin,
    /// A removal that names the device of the administrator who asks, or another of their account (ESC-914).
    #[error("one leaves a team, one does not remove oneself")]
    Themself,
    /// A token of a device that is no longer in the team (ESC-914).
    #[error("the device this token is of is not in the team")]
    AskerGone,
    /// A device that came into the team again since the list that says it has nothing to do there (ESC-917).
    #[error("this device came into the team again")]
    EnteredAgain,
    /// Another device holds the ticket.
    #[error("the ticket is taken")]
    Taken(Claim),
    /// The ticket moved on since the version the claim expected.
    #[error("the ticket changed meanwhile")]
    StaleVersion(Claim),
    /// The claim is no longer this device's (renewed or given back).
    #[error("the claim was lost")]
    ClaimLost(Claim),
    /// A holder's write under a token that is no longer the current one.
    #[error("the claim token is stale")]
    StaleToken(Claim),
    /// A hand to a device that is not one of the project's (TS-17): revoked, without access, or the holder itself.
    #[error("that device is not one of this project")]
    NotInProject(Claim),
    /// Another machine holds the lease of the team (OE-2).
    #[error("the lease is held by another machine")]
    LeaseTaken(Box<Lease>),
    /// The lease is no longer this machine's (taken over, or given back).
    #[error("the lease was lost")]
    LeaseLost(Box<Lease>),
    /// A write under a lease's token that is no longer the current one, or whose lease is over.
    #[error("the lease token is stale")]
    StaleLease(Box<Lease>),
    #[error("the base: {0}")]
    Backend(String),
    /// A base of protocol 1 (one team per device, `devices.team_id`): the server of protocol 2 does not start on it.
    #[error("{OLD_BASE}")]
    OldBase,
    /// The server has its owner already (MT-2): the claim's ways take it no more.
    #[error("this server has its owner already")]
    ServerTaken,
    /// No code in force has this lookup in this team (MT-6): replaced, taken away, expired, another team's or made up.
    #[error("no team has this code")]
    NoCode,
    /// The request is not there, or it waits no more (MT-6): answered, taken back, seven days over.
    #[error("this request waits no more")]
    NoRequest,
    /// The account is in the team already (MT-6).
    #[error("this account is in the team already")]
    InTeam,
    /// An administrator of the team blocked the account (MT-6).
    #[error("this account may not ask this team")]
    Blocked,
    /// The account has as many requests waiting as it may (MT-9): the seconds until the oldest is over.
    #[error("this account has too many requests waiting")]
    AccountWaits(u64),
    /// As many requests wait for the team as it may have (MT-9): the seconds until the oldest is over.
    #[error("too many requests wait for this team")]
    TeamWaits(u64),
    /// This account makes no team here (MT-4): `not_allowed`, `teams_per_account` or `max_teams`.
    #[error("no team made: {0}")]
    NoTeam(&'static str),
}

/// What the server says, and why it stops, on a base of before protocol 2 (`docs/TEAM-MULTI.md` §2, §11).
pub const OLD_BASE: &str =
    "base d'une version d'avant : exporte tes équipes, puis repars d'un volume vide";

pub type Result<T> = std::result::Result<T, StoreError>;

/// Counts for the metrics, with no id.
#[derive(Clone, Copy, Debug, Default)]
pub struct Counts {
    pub accounts: u64,
    pub teams: u64,
    pub devices: u64,
    pub revoked_devices: u64,
    /// A device in a team: one per team it is in (protocol 2).
    pub memberships: u64,
    /// Taken out of their team, kept for its history.
    pub revoked_memberships: u64,
}

#[async_trait]
pub trait Store: Send + Sync {
    /// Creates the tables if needed.
    async fn migrate(&self) -> Result<()>;
    async fn ping(&self) -> Result<()>;

    /// Keeps a token. `by`: the administrator's device that makes it, checked in the same transaction (`NotAdmin`), so
    /// that none is made once its role is over; None for the operator's. The device it is of is checked there too
    /// (`AskerGone`): the invitation of a person taken out is not registered after them.
    async fn add_token(
        &self,
        hash: [u8; 32],
        kind: TokenKind,
        team: Option<Id>,
        by: Option<Maker>,
        expires_at: Option<i64>,
        now: i64,
    ) -> Result<()>;
    /// The enrolment tokens of `team` that may still serve, the oldest first; never a recovery token.
    async fn tokens(&self, team: Id, now: i64) -> Result<Vec<TokenRow>>;
    /// Cancels an enrolment token of `team` that did not serve yet; false when there is none under this hash.
    async fn cancel_token(&self, team: Id, hash: [u8; 32]) -> Result<bool>;
    /// Uses a token once: a device token makes a member of its team, a recovery token an administrator of its team. A
    /// new device comes with its account; a device signed in joins with its own (a device that is a member already
    /// keeps its role, a revoked membership comes back, but not by an enrolment token made before it was revoked, or
    /// before its whole account was: `BadToken`, and the token is not spent). A used token stays, used, until its time is over (then a
    /// week): a second use is `TokenUsed`, and noted for the team's administrators (`token_alerts`). Answers the
    /// member and the sort of the token it used.
    async fn enroll(
        &self,
        hash: [u8; 32],
        who: Enrollee,
        now: i64,
        quotas: Quotas,
    ) -> Result<(Device, TokenKind)>;

    /// A new account and its first device (`KeyTaken` when the key has a device already). No route makes one yet
    /// but the enrolment by a token: MT-2 (the server taken) and MT-6 (a request with a team's code) will.
    async fn create_account(&self, public_key: [u8; 32], now: i64) -> Result<AccountDevice>;
    /// A new team, the device `admin` its first administrator on the server (`Exists` when the id is taken). No route
    /// makes one by it: `POST /v2/teams` goes by [`Store::make_team`], which holds the policy.
    async fn create_team(&self, team: Id, admin: Id, now: i64) -> Result<()>;
    async fn team_exists(&self, team: Id) -> Result<bool>;

    /// A device of an account, whatever its teams.
    async fn device(&self, id: Id) -> Result<Option<AccountDevice>>;
    /// The devices of an account, the oldest first.
    async fn account_devices(&self, account: Id) -> Result<Vec<AccountDevice>>;
    /// A device as a member of `team`, revoked or not; None when it never was one.
    async fn member(&self, team: Id, device: Id) -> Result<Option<Device>>;
    /// The teams a device is a member of now: its memberships not revoked, the device not revoked.
    async fn memberships(&self, device: Id) -> Result<Vec<Membership>>;
    /// The members of `team`, the revoked ones too.
    async fn devices(&self, team: Id) -> Result<Vec<Device>>;
    /// Ends the membership of a device in `team`, and the enrolment tokens it made ([`END_TOKENS`], as every way an
    /// administrator stops being one); false if it is not one. The last administrator not revoked stays
    /// (`LastAdmin`, SR2-13). The device stays, for its other teams.
    async fn revoke(&self, team: Id, device: Id, now: i64) -> Result<bool>;
    /// How each device in `team` came into it (ESC-917).
    async fn entries(&self, team: Id) -> Result<Vec<Entered>>;
    /// [`Store::revoke`] by the administrator's device `by` (`NotAdmin` when it is one no longer), of that very entry of
    /// the device: `EnteredAgain` when it came in again since, and nothing changes (ESC-917).
    async fn revoke_entry(
        &self,
        team: Id,
        by: Id,
        device: Id,
        entry: EntryOf,
        now: i64,
    ) -> Result<bool>;
    /// MT-8: a new device of `account` (`KeyTaken` when the key has a device already), and its memberships of `teams`,
    /// in one go: a team at its quota of devices refuses it all (`TooMany`). It waits for its admission
    /// ([`Store::admit_account_device`]), a member of each team meanwhile, whatever the role it will have. A team the
    /// device that adds it (`waiting.by`) is no longer in is passed over (ESC-914).
    async fn add_account_device(
        &self,
        account: Id,
        public_key: [u8; 32],
        teams: Vec<Id>,
        waiting: Waiting,
        now: i64,
        quotas: Quotas,
    ) -> Result<AccountDevice>;
    /// The device of `account` that entered with the token of this hash, revoked or not.
    async fn device_of_grant(&self, account: Id, grant: [u8; 32]) -> Result<Option<AccountDevice>>;
    /// The words of a device that waits were the same (ESC-909): it is a full device of `account`, and has in each of
    /// its teams the role `by` has there now. Answers its teams with their role; None when no such device waits (its
    /// time is over, it was revoked, or it was admitted already: [`Store::device_of_grant`] tells them apart).
    async fn admit_account_device(
        &self,
        account: Id,
        by: Id,
        grant: [u8; 32],
        now: i64,
    ) -> Result<Option<Vec<Membership>>>;
    /// The devices left waiting past their time, not revoked yet.
    async fn waiting_over(&self, now: i64) -> Result<Vec<AccountDevice>>;
    /// MT-8: a device taken out of its account: every membership ends, and the device is revoked (no session any
    /// more). Refused as a whole when it is the last administrator of a team (`LastAdmin`). Answers the teams it
    /// left; None when the device is not one of the account, or revoked already.
    async fn revoke_account_device(
        &self,
        account: Id,
        device: Id,
        now: i64,
    ) -> Result<Option<Vec<Id>>>;
    /// Sets the role of a member of `team` on the server; false if it is not one. The last administrator not revoked
    /// is never made a member (`LastAdmin`).
    async fn set_role(&self, team: Id, device: Id, role: Role) -> Result<bool>;
    /// Notes the day a device opened a session (TU-2): `day` is midnight UTC, kept only when later than the one kept.
    async fn seen(&self, device: Id, day: i64) -> Result<()>;
    /// The team's tokens used again after their first use.
    async fn token_alerts(&self, team: Id) -> Result<Vec<TokenAlert>>;
    /// Forgets the used tokens whose time is over.
    async fn sweep_tokens(&self, now: i64) -> Result<()>;

    /// Appends an entry and gives it its number. A commit must be for the next epoch (and, after a void, an
    /// administrator's). A void (SR2-02) must be for the epoch of the stream's last commit, not declared null yet: that
    /// commit is then declared null (it stays, served as before), and its epoch free again, kept to the administrators
    /// until their next commit.
    /// Answers the entry, and the epoch it stands at for the audit's anchor (AU-2): a commit's or a void's own, a
    /// message's the one its stream is in (the number of its commits).
    async fn append(
        &self,
        team: Id,
        stream: Stream,
        entry: NewEntry,
        quotas: Quotas,
        page: Page,
    ) -> Result<(Entry, u64)>;
    /// The entries after `since`, a page at most, and whether more follow.
    async fn read(
        &self,
        team: Id,
        stream: Stream,
        since: u64,
        page: Page,
    ) -> Result<(Vec<Entry>, bool)>;
    /// The last `count` entries of a stream, the oldest first, without those larger than `max` bytes: what it costs
    /// does not depend on the length of the stream.
    async fn last_entries(
        &self,
        team: Id,
        stream: Stream,
        count: u32,
        max: usize,
    ) -> Result<Vec<Entry>>;
    /// The bytes of the entries the base gave since it was opened, those of an answer and any loaded besides: a read
    /// weighs what it gives (`tests/reads.rs`).
    fn entry_bytes_read(&self) -> u64;

    /// Keeps a project's snapshot beside the ones before (SR2-01): nothing is forgotten when it comes. Its bytes count
    /// in the quota. Refused when it is not after the last one kept, or beyond the stream.
    async fn put_snapshot(
        &self,
        team: Id,
        project: Id,
        snapshot: Snapshot,
        quotas: Quotas,
    ) -> Result<()>;
    /// A project's last snapshot, or with `before` its last one before that number (a device that found the last one
    /// unreadable goes back to the one before).
    async fn snapshot(
        &self,
        team: Id,
        project: Id,
        before: Option<u64>,
    ) -> Result<Option<Snapshot>>;
    /// The number the last snapshot of a project holds up to, if any.
    async fn snapshot_upto(&self, team: Id, project: Id) -> Result<Option<u64>>;
    /// Notes that `device` found the snapshot of `project` at `upto` unreadable (the first device and time are kept).
    /// False when there is no such snapshot.
    async fn flag_snapshot(
        &self,
        team: Id,
        project: Id,
        upto: u64,
        device: Id,
        now: i64,
    ) -> Result<bool>;
    /// Removes the snapshot of `project` at `upto` (an administrator's): its bytes go back to the quota. False when
    /// there is no such snapshot; refused (`Snapshot`) for the one the stream was pruned to, its messages gone.
    async fn remove_snapshot(&self, team: Id, project: Id, upto: u64) -> Result<bool>;
    /// The team's snapshots a device found unreadable, for its administrators.
    async fn unreadable_snapshots(&self, team: Id) -> Result<Vec<Unreadable>>;
    /// The retention of SR2-01: for each project, its last snapshot older than `cut` (seconds since the epoch) that no
    /// device flagged takes the place of the messages it holds: they and the snapshots before it are forgotten, their
    /// bytes given back to the quota (the commits stay: a device follows the project's group by them). Gives how many
    /// messages were forgotten.
    async fn prune_snapshots(&self, cut: i64) -> Result<u64>;

    /// Removes the entry `seq` of a stream (the operator's `drop-entry`, SR2-02), in one transaction with the line of
    /// the audit that says so. The stream keeps its numbering (the next entry is not renumbered: the hole shows); the
    /// entry's bytes go back to the quota. A commit must be the stream's last one: its epoch is then free again, for a
    /// commit that devices can read. None when the stream has no such entry; refused (`Drop`) for a team the base does
    /// not hold, or a commit another commit follows.
    async fn drop_entry(
        &self,
        team: Id,
        stream: Stream,
        seq: u64,
        operator: String,
        now: i64,
    ) -> Result<Option<Dropped>>;
    /// The entries removed from the team's streams by the operator, the oldest first.
    async fn dropped(&self, team: Id) -> Result<Vec<Dropped>>;

    /// Reserves a file's place before its bytes are written, attached to `project` (SR2-03): a project of the team or
    /// one of its own streams (`api::TEAM_STREAMS`). None only for a file put by the old route, which stays its
    /// author's and the administrators' until one of them attaches it.
    #[allow(clippy::too_many_arguments)]
    async fn reserve_file(
        &self,
        team: Id,
        file: Id,
        project: Option<Id>,
        size: u64,
        device: Id,
        now: i64,
        quotas: Quotas,
    ) -> Result<()>;
    /// A file's size, author and project, if the base holds it.
    async fn file(&self, team: Id, file: Id) -> Result<Option<StoredFile>>;
    /// Attaches a file that is attached to nothing yet (SR2-03's migration) to `project`; false when it already was
    /// (to this project or another) or is gone.
    async fn attach_file(&self, team: Id, file: Id, project: Id) -> Result<bool>;
    /// Forgets a file and gives its place back; its size, if it was there.
    async fn delete_file(&self, team: Id, file: Id) -> Result<Option<u64>>;
    async fn used_bytes(&self, team: Id) -> Result<u64>;

    async fn counts(&self) -> Result<Counts>;

    /// Who has access to a project, if the server knows it (TS-6).
    async fn access(&self, team: Id, project: Id) -> Result<Option<Access>>;
    /// Sets who has access to a project: anyone of the team the first time, an administrator afterwards
    /// (`NotAdmin`). It makes the project known (counted in `max_projects`), its devices' bytes in the quota.
    async fn set_access(
        &self,
        team: Id,
        project: Id,
        access: Access,
        admin: bool,
        quotas: Quotas,
    ) -> Result<()>;
    /// Makes a project open to the whole team if the server never heard of it (its first write).
    async fn open_access(&self, team: Id, project: Id) -> Result<()>;
    /// Takes, renews or gives back a ticket's claim, in one transaction (§4.2). A new claim makes the project known
    /// and counts `ROW_BYTES` in the quota (SR2-04).
    /// Answers the claim, and the one before (none for a ticket never claimed): what the audit tells apart (AU-2).
    #[allow(clippy::too_many_arguments)]
    async fn claim(
        &self,
        team: Id,
        project: Id,
        ticket: Id,
        device: Id,
        ask: ClaimAsk,
        now: i64,
        lease: i64,
        quotas: Quotas,
    ) -> Result<(Claim, Option<Claim>)>;
    /// A project's claims.
    async fn claims(&self, team: Id, project: Id) -> Result<Vec<Claim>>;
    /// Takes, renews or gives back a lease of the team (OE-2), in one transaction; a holder revoked, or no longer a
    /// machine of the team, holds nothing. A new name counts `ROW_BYTES` in the quota, `MAX_LEASES` at most.
    /// Answers the lease, and the one before.
    #[allow(clippy::too_many_arguments)]
    async fn lease(
        &self,
        team: Id,
        name: &str,
        device: Id,
        ask: LeaseAsk,
        now: i64,
        length: i64,
        quotas: Quotas,
    ) -> Result<(Lease, Option<Lease>)>;
    /// A lease of the team as it is (free when never taken).
    async fn lease_of(&self, team: Id, name: &str) -> Result<Lease>;
    /// The next number of a project's tickets (§4.1): 1, 2, 3…, one at a time, never twice.
    /// It makes the project known (counted in `max_projects`, SR2-04).
    async fn next_key(&self, team: Id, project: Id, quotas: Quotas) -> Result<u64>;

    // ---------- the server's own (MT-2, `docs/TEAM-MULTI.md` §3.2) ----------

    /// The claim of the server (§5): a new account and its first device (`public_key`), made its owner, in one
    /// transaction. `owner_key` is the key of `ESCOUADE_OWNER` that took it (kept, to tell the owner's recovery at a
    /// start); none for the claim code. Refused ([`StoreError::ServerTaken`]) when it has an owner, unless `recover`
    /// (the recovery of the owner: `ESCOUADE_OWNER` changed, and a start): the owner before is then an owner no more.
    async fn claim_server(
        &self,
        public_key: [u8; 32],
        owner_key: Option<[u8; 32]>,
        recover: bool,
        now: i64,
    ) -> Result<AccountDevice>;
    /// The key of `ESCOUADE_OWNER` that took the server, and whether it has an owner.
    async fn server_claim(&self) -> Result<(bool, Option<[u8; 32]>)>;
    /// The roles of the accounts on the server: its owner, its operators, the accounts allowed to make teams.
    async fn server_roles(&self) -> Result<Vec<ServerRoleOf>>;
    /// Gives `role` to `account` (`on`) or takes it away: false when it changed nothing, or the account is unknown.
    async fn set_server_role(
        &self,
        account: Id,
        role: ServerRole,
        on: bool,
        now: i64,
    ) -> Result<bool>;
    /// The policy and the quotas kept (none until the owner sets them: the configuration's then).
    async fn policy(&self) -> Result<Option<Policy>>;
    async fn set_policy(&self, policy: &Policy) -> Result<()>;
    /// Every team, as the operator sees it (§3.2): ids, hours, counts and bytes; never a name nor a content.
    async fn server_teams(&self) -> Result<Vec<ServerTeam>>;
    /// A team suspended (`at`) or resumed (None): false when there is no such team.
    async fn set_team_suspended(&self, team: Id, at: Option<i64>) -> Result<bool>;
    /// A team's own quota (None: the policy's): false when there is no such team.
    async fn set_team_quota(&self, team: Id, quota: Option<u64>) -> Result<bool>;
    /// Erases a team and everything of it from the base: the ids of its files (to remove from the store), None when
    /// there is no such team.
    async fn delete_team(&self, team: Id) -> Result<Option<Vec<Id>>>;
    /// The bytes every team keeps, together (the server's ceiling, M8-C).
    async fn total_bytes(&self) -> Result<u64>;
    /// The teams an account made (the teams per account, M8-C).
    /// The teams an account made and the server still holds.
    async fn teams_made_by(&self, account: Id) -> Result<u64>;
    /// Makes `team` for `who` (MT-4), its first administrator, if the policy lets its account ([`may_make_team`], in
    /// the transaction: two creations at once never go past a ceiling). `who` new (a key the server does not know)
    /// gets its account with it, refused with the rest: no account without its team.
    async fn make_team(&self, team: Id, who: Enrollee, policy: Policy, now: i64) -> Result<Device>;
    /// The account leaves the team (MT-4): every device of it out of the team, at once. [`StoreError::LastAdmin`] when
    /// no administrator of another account would stay. The devices taken out.
    async fn leave_team(&self, team: Id, account: Id, now: i64) -> Result<Vec<Id>>;
    /// An administrator's device `by` takes out of the team the accounts of the devices `named` (ESC-914): every device
    /// of them, in one transaction, with their open invitations and their place in the projects kept to some members.
    /// Their other teams are as before. `NotAdmin` when `by` is no longer an administrator (of two who take each other
    /// out, one stays), `Themself` when one of the accounts is its own. Again, it answers the same and changes nothing.
    async fn remove_members(&self, team: Id, by: Id, named: Vec<Id>, now: i64) -> Result<Removal>;

    // The team code (MT-5, `docs/TEAM-MULTI.md` §7.1, §10.1): the server keeps its lookup and its sealed card, never
    // the code.

    /// Sets the team's code: its lookup, its card, the arrival role, its expiry (seconds). One code per team: a new one
    /// replaces the one before, whose lookup no longer finds anything. `Exists` when the lookup is another team's.
    /// Whether it replaced one. Its lookup and its card count in the team's quota (§9).
    async fn put_code(&self, team: Id, code: CodeRow, now: i64, quotas: Quotas) -> Result<bool>;
    /// Takes the team's code away; false when it had none.
    async fn remove_code(&self, team: Id) -> Result<bool>;
    /// The code found by its lookup, while it has not expired at `now`: None for a lookup nobody set, one replaced or
    /// taken away, one expired. The same None for each.
    async fn code_by_lookup(&self, lookup: [u8; 16], now: i64) -> Result<Option<(Id, CodeRow)>>;
    /// The team's code as kept, expired or not.
    async fn code_of(&self, team: Id) -> Result<Option<CodeRow>>;

    // ---------- what « Gérer le serveur » does in place of the console (MT-10, `docs/TEAM-MULTI.md` §13) ----------

    /// A recovery asked for `team`, by the hash of the token the asker drew: false for a team the base does not hold
    /// (nothing is kept, and the route says nothing of it), and for a hash that shows the same code to compare as
    /// another that waits (its first [`CHECK_BYTES`]): who learns a code would else draw a token with the same one, and
    /// the operator could not tell the two apart. Bounded (`TooMany`); the same hash twice is one request.
    async fn ask_recovery(&self, hash: [u8; 32], team: Id, now: i64) -> Result<bool>;
    /// A recovery by its hash, settled or not.
    async fn recovery(&self, hash: [u8; 32]) -> Result<Option<Recovery>>;
    /// The recoveries that wait, the oldest first.
    async fn recoveries(&self) -> Result<Vec<Recovery>>;
    /// Grants a recovery (its hash becomes a one-use recovery token until `expires_at`) or refuses it, in one
    /// transaction. None when none waits under that hash.
    async fn settle_recovery(
        &self,
        hash: [u8; 32],
        grant: bool,
        expires_at: i64,
        now: i64,
    ) -> Result<Option<Recovery>>;
    /// Asks the operator to remove an entry (kept once per entry; `TooMany` past the bound of a team).
    async fn report_entry(&self, report: Report) -> Result<()>;
    /// The entries to remove that wait: of `team`, or of every team.
    async fn reports(&self, team: Option<Id>) -> Result<Vec<Report>>;
    /// Forgets a request to remove an entry; false when there was none.
    async fn forget_report(&self, team: Id, project: Option<Id>, seq: u64) -> Result<bool>;
    /// Forgets the recoveries asked or settled before `cut`.
    async fn sweep_recoveries(&self, cut: i64) -> Result<()>;
    /// A setting of the server's own, by its name.
    async fn setting(&self, name: &str) -> Result<Option<String>>;
    async fn set_setting(&self, name: &str, value: &str) -> Result<()>;
    /// The whole base copied, as of one instant, in a new SQLite file (`VACUUM INTO`, or from PostgreSQL in one
    /// transaction): what a backup carries, whichever the base.
    async fn copy_to(&self, path: &std::path::Path) -> Result<()>;
    /// The accounts, the teams and everything of them taken from the SQLite file of a backup, in one transaction: only
    /// into a base that holds no team (`Exists` else). The owner stays the one who took this server. How many teams.
    async fn restore_from(&self, path: &std::path::Path) -> Result<u64>;

    // The requests to enter by the code (MT-6, `docs/TEAM-MULTI.md` §6.4 to §6.6, §7.3): opaque bytes, which the
    // administrators' devices check.

    /// Keeps a request of `device` (of `account`) to enter `team`, while the lookup it names is the one of the team's
    /// code in force ([`StoreError::NoCode`] otherwise, and the request goes to no team). One per account and team: it
    /// takes the place of the one before. The same request again is answered as the first time. Its bytes count in the
    /// team's quota until it is answered. Refused past `bounds` ([`StoreError::AccountWaits`],
    /// [`StoreError::TeamWaits`]), counted in its transaction. Gives when it was first kept.
    async fn put_request(
        &self,
        team: Id,
        account: Id,
        device: Id,
        request: NewRequest,
        now: i64,
        bounds: RequestBounds,
    ) -> Result<i64>;
    /// The requests of a team that wait at `now`, the oldest first.
    async fn requests(&self, team: Id, now: i64) -> Result<Vec<RequestRow>>;
    /// The requests of a device: those that wait, and those answered for less than [`REQUEST_SECS`].
    async fn requests_of(&self, device: Id, now: i64) -> Result<Vec<OwnRequest>>;
    /// Lets a request in: the commit, the Welcome and the membership, in one transaction. A commit whose epoch is
    /// taken, a request answered meanwhile ([`StoreError::NoRequest`]), a team full, an author who is an administrator no
    /// longer ([`StoreError::NotAdmin`]): nothing of the three is kept.
    /// The same entry sent again by its device, whose first answer was lost: [`Accepted::Already`], nothing written.
    async fn accept_request(
        &self,
        team: Id,
        request: Id,
        entry: Entrance,
        now: i64,
        quotas: Quotas,
        page: Page,
    ) -> Result<Accepted>;
    /// Refuses a request that waits; `block`: its account asks this team no more. Gives its account and its device, None
    /// when no such request waits.
    async fn refuse_request(
        &self,
        team: Id,
        request: Id,
        block: bool,
        now: i64,
    ) -> Result<Option<(Id, Id)>>;
    /// Takes back a request of `device` that waits: false when it has none of that id in the team.
    async fn cancel_request(&self, team: Id, request: Id, device: Id) -> Result<bool>;

    // The sweep (MT-9, `docs/TEAM-MULTI.md` §9).

    /// Forgets the requests whose seven days are over at `now`, the answers told for as long, and the requests of a
    /// device revoked since, which no administrator sees: their bytes go back to the quota of their team. How many.
    async fn sweep_requests(&self, now: i64) -> Result<u64>;
    /// Erases the accounts that have been empty for `empty` seconds at `now`: in no team, with no request. Never one
    /// that has a role on the server (its owner, an operator, a creator), nor one a team that still exists blocked.
    /// An account is noted empty at the first sweep that finds it so; a request or a team ends that. Its devices go with
    /// it, and their memberships over. How many.
    async fn sweep_accounts(&self, now: i64, empty: i64) -> Result<u64>;
}

/// What bounds a request to enter (MT-9, §9): the quota of its team, and how many may wait.
#[derive(Clone, Copy, Debug)]
pub struct RequestBounds {
    pub quotas: Quotas,
    pub per_account: u32,
    pub per_team: u32,
}

/// Whether `waiting` requests, the oldest kept at `oldest`, leave room for one more under `max`: else the seconds until
/// the oldest is over.
pub(crate) fn room(waiting: i64, oldest: Option<i64>, max: u32, now: i64) -> Option<u64> {
    (waiting >= max as i64).then(|| (oldest.unwrap_or(now) + REQUEST_SECS - now).max(1) as u64)
}

/// The requests of which nothing is left to wait: seven days over, waiting or answered, or their device gone. `{cut}`:
/// the parameter of the hour seven days ago. The same words on both bases.
pub(crate) const REQUESTS_OVER: &str = "((state = 0 AND at <= {cut}) OR ended_at <= {cut}
    OR (state = 0 AND NOT EXISTS (SELECT 1 FROM devices d WHERE d.id = join_requests.device_id AND d.revoked_at IS NULL)))";

/// Gives a device admitted into its account (`device`, a parameter) the role `by` has in each team it entered.
/// One where `by` is no longer, or where it is a machine, keeps it a member.
pub(crate) fn with_the_roles_of(device: &str, by: &str) -> String {
    format!(
    "UPDATE memberships SET role = (SELECT b.role FROM memberships b
        WHERE b.team_id = memberships.team_id AND b.device_id = {by})
    WHERE device_id = {device} AND revoked_at IS NULL AND EXISTS (SELECT 1 FROM memberships b
        WHERE b.team_id = memberships.team_id AND b.device_id = {by} AND b.revoked_at IS NULL AND b.role <> 'service')"
    )
}

/// An account (`a`) nothing holds on the server: in no team, no request, no role on the server, blocked by no team.
pub(crate) const ACCOUNT_EMPTY: &str =
    "NOT EXISTS (SELECT 1 FROM memberships m JOIN devices d ON d.id = m.device_id
        WHERE d.account_id = a.id AND m.revoked_at IS NULL)
    AND NOT EXISTS (SELECT 1 FROM join_requests r WHERE r.account_id = a.id)
    AND NOT EXISTS (SELECT 1 FROM server_roles s WHERE s.account_id = a.id)
    AND NOT EXISTS (SELECT 1 FROM join_blocks b WHERE b.account_id = a.id)";

/// Erases an account nothing holds (`{id}`), in order: the memberships over of its devices, their name on the tokens that
/// served, its devices, itself. A team
/// it made and left stays, made by no one.
pub(crate) const ERASE_ACCOUNT: &[&str] = &[
    "DELETE FROM memberships WHERE device_id IN (SELECT id FROM devices WHERE account_id = {id})",
    // Its tokens that did not serve ended with its roles ([`END_TOKENS`]): the others no longer say who made them.
    "UPDATE tokens SET created_by = NULL WHERE created_by IN (SELECT id FROM devices WHERE account_id = {id})",
    "UPDATE tokens SET asked_by = NULL WHERE asked_by IN (SELECT id FROM devices WHERE account_id = {id})",
    "UPDATE memberships SET invited_by = NULL WHERE invited_by IN (SELECT id FROM devices WHERE account_id = {id})",
    "DELETE FROM devices WHERE account_id = {id}",
    "UPDATE teams SET created_by = NULL WHERE created_by = {id}",
    "DELETE FROM accounts WHERE id = {id}",
];

/// The codes set before their bytes counted in the quota (MT-9): counted once. The same words on both bases.
pub(crate) const COUNT_CODES: &str = "
UPDATE teams SET stored = stored + (SELECT LENGTH(c.lookup) + LENGTH(c.card) FROM team_codes c WHERE c.team_id = teams.id)
    WHERE id IN (SELECT team_id FROM team_codes WHERE bytes = 0);
UPDATE team_codes SET bytes = LENGTH(lookup) + LENGTH(card) WHERE bytes = 0;
";

/// An account (`a`) entered a team and left it since it was noted empty: its time starts again.
pub(crate) const LEFT_SINCE: &str =
    "EXISTS (SELECT 1 FROM memberships m JOIN devices d ON d.id = m.device_id
    WHERE d.account_id = a.id AND m.revoked_at > a.idle_since)";

/// How long a request waits for an administrator, and how long its answer is told to the device that asked: seven days
/// (`docs/TEAM-MULTI.md` §6.4).
pub const REQUEST_SECS: i64 = 7 * 24 * 3600;

/// A request as a newcomer's device sends it (MT-6).
#[derive(Clone, Debug)]
pub struct NewRequest {
    pub id: Id,
    pub lookup: [u8; 16],
    pub generation: u32,
    pub key_package: Vec<u8>,
    pub intro: Vec<u8>,
    pub mac: Vec<u8>,
}

/// A request that waits, as the team's administrators read it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RequestRow {
    pub id: Id,
    pub device: Id,
    pub generation: u32,
    pub key_package: Vec<u8>,
    pub intro: Vec<u8>,
    pub mac: Vec<u8>,
    pub at: i64,
    /// Its account is in a team of this server already.
    pub known: bool,
}

/// Where a request stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RequestState {
    Waiting,
    Accepted,
    Refused,
}

impl RequestState {
    pub(crate) fn code(self) -> i64 {
        match self {
            RequestState::Waiting => 0,
            RequestState::Accepted => 1,
            RequestState::Refused => 2,
        }
    }

    pub(crate) fn from_code(c: i64) -> Self {
        match c {
            0 => RequestState::Waiting,
            1 => RequestState::Accepted,
            _ => RequestState::Refused,
        }
    }
}

/// A request of a device, as `GET /v2/me` tells it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnRequest {
    pub team: Id,
    pub id: Id,
    pub at: i64,
    pub state: RequestState,
}

/// What lets a request in: an administrator's commit of `epoch`, the Welcome that goes with it, the role of the
/// membership.
#[derive(Clone, Debug)]
pub struct Entrance {
    pub by: Id,
    pub epoch: u64,
    pub commit: Vec<u8>,
    pub welcome: Vec<u8>,
    pub role: Role,
}

/// What became of an [`Entrance`].
#[derive(Clone, Debug)]
pub enum Accepted {
    /// Let in now: the device, the entry of the commit, the entry of the Welcome.
    Now(Id, Entry, Entry),
    /// This very entry is in the stream already, by the same device (SR7-01): the numbers of its commit and of its
    /// Welcome.
    Already { commit: u64, welcome: u64 },
}

impl Entrance {
    /// The two entries of the team's stream, the commit first.
    pub(crate) fn entries(self, now: i64) -> (NewEntry, NewEntry, Role) {
        let entry = |kind, epoch, payload| NewEntry {
            kind,
            epoch,
            device: self.by,
            at: now,
            payload,
            fence: None,
            lease: None,
            by_admin: true,
        };
        (
            entry(Kind::Commit, Some(self.epoch), self.commit),
            entry(Kind::Message, None, self.welcome),
            self.role,
        )
    }
}

/// A team code as the server keeps it (MT-5): its lookup and its sealed card, never the code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CodeRow {
    pub lookup: [u8; 16],
    pub card: Vec<u8>,
    pub role: Role,
    pub expires_at: Option<i64>,
    pub set_at: i64,
}

impl CodeRow {
    /// What it counts in the team's quota: its lookup and its card.
    pub(crate) fn bytes(&self) -> i64 {
        (self.lookup.len() + self.card.len()) as i64
    }
}

/// The bytes of the entries the base gave since it was opened ([`Store::entry_bytes_read`]).
#[derive(Debug, Default)]
pub(crate) struct Loaded(std::sync::atomic::AtomicU64);

impl Loaded {
    pub(crate) fn add(&self, bytes: usize) {
        self.0
            .fetch_add(bytes as u64, std::sync::atomic::Ordering::Relaxed);
    }

    pub(crate) fn bytes(&self) -> u64 {
        self.0.load(std::sync::atomic::Ordering::Relaxed)
    }
}

/// The bound of a page of entries.
#[derive(Clone, Copy, Debug)]
pub struct Page {
    pub entries: u32,
    pub bytes: usize,
}

/// What a page takes of the entries that follow, by their size alone, before a byte of them is loaded: how many (always
/// one, then as many as fit in its bytes), and whether more follow. `sizes`: one more than the page has entries, so as
/// to know.
pub(crate) fn page_of(sizes: &[i64], page: Page) -> (usize, bool) {
    let mut total = 0u64;
    let fit = sizes
        .iter()
        .take(page.entries as usize)
        .enumerate()
        .take_while(|(i, size)| {
            total += **size as u64;
            *i == 0 || total <= page.bytes as u64
        })
        .count();
    (fit, fit < sizes.len())
}

pub async fn open(
    config: &crate::config::DatabaseConfig,
) -> std::result::Result<Box<dyn Store>, StoreError> {
    let store: Box<dyn Store> = match config {
        crate::config::DatabaseConfig::Sqlite(path) => Box::new(sqlite::Sqlite::open(path)?),
        crate::config::DatabaseConfig::Postgres { url, schema } => {
            Box::new(postgres::Postgres::connect(url, schema.as_deref()).await?)
        }
    };
    store.migrate().await?;
    Ok(store)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// MT-10: a table or a column added to the schema goes in the backup, or is named here as left out: in a server's base,
    /// and in the file the copy of a PostgreSQL one is written in (seen without PostgreSQL).
    #[tokio::test]
    async fn a_backup_carries_every_table_and_column_of_the_schema() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().join("team.db");
        let store = sqlite::Sqlite::open(&base).unwrap();
        store.migrate().await.unwrap();
        let copy = dir.path().join("copy.db");
        drop(sqlite::new_copy(&copy).unwrap());
        for path in [&base, &copy] {
            carries_the_schema(path);
        }
    }

    fn carries_the_schema(path: &std::path::Path) {
        let file = path.file_name().unwrap().to_string_lossy();
        let c = rusqlite::Connection::open(path).unwrap();
        let mut stmt = c
            .prepare(
                "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'",
            )
            .unwrap();
        let tables: Vec<String> = stmt
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(|r| r.unwrap())
            .collect();
        // What waits for the operator is asked again on the server restored.
        let left = ["server_recoveries", "server_reports"];
        assert_eq!(tables.len(), COPIED.len() + left.len(), "{file}");
        for table in tables.iter().filter(|t| !left.contains(&t.as_str())) {
            let copied = COPIED
                .iter()
                .find(|(t, _)| t == table)
                .unwrap_or_else(|| panic!("{table} is not in COPIED ({file})"));
            let mut stmt = c
                .prepare(&format!("SELECT name FROM pragma_table_info('{table}')"))
                .unwrap();
            let mut columns: Vec<String> = stmt
                .query_map([], |r| r.get(0))
                .unwrap()
                .map(|r| r.unwrap())
                .collect();
            let mut mine: Vec<String> = copied.1.iter().map(|(c, _)| c.to_string()).collect();
            columns.sort();
            mine.sort();
            assert_eq!(mine, columns, "{table} ({file})");
        }
    }

    const T: Id = [1; 16];
    const A: Id = [2; 16];
    const B: Id = [3; 16];

    #[test]
    fn a_claim_passes_once_and_its_token_grows() {
        let take = ClaimAsk::Take { expected: None };
        let a = decide(None, T, A, take, 100, 600, true).unwrap();
        assert_eq!((a.holder, a.token, a.until), (Some(A), 1, 700));
        assert!(matches!(
            decide(Some(a.clone()), T, B, take, 200, 600, true),
            Err(StoreError::Taken(_))
        ));
        // Its lease over: B takes it, under a new token; A's write under the old one is refused.
        let b = decide(Some(a.clone()), T, B, take, 701, 600, true).unwrap();
        assert_eq!((b.holder, b.token, b.last_holder), (Some(B), 2, Some(A)));
        let f = Fence {
            ticket: T,
            token: 1,
        };
        assert!(matches!(
            fenced(Some(b.clone()), &f, A),
            Err(StoreError::StaleToken(_))
        ));
        assert!(matches!(
            decide(
                Some(b.clone()),
                T,
                A,
                ClaimAsk::Renew { token: 1 },
                702,
                600,
                true
            ),
            Err(StoreError::ClaimLost(_))
        ));
        let f = Fence {
            ticket: T,
            token: 2,
        };
        assert_eq!(
            fenced(Some(b.clone()), &f, B).unwrap().version,
            b.version + 1
        );
        // A holder gone (revoked, out of the project) holds nothing.
        assert!(decide(Some(b.clone()), T, A, take, 702, 600, false).is_ok());
    }

    #[test]
    fn a_claim_expects_the_version_it_saw_and_is_given_back() {
        let a = decide(
            None,
            T,
            A,
            ClaimAsk::Take { expected: Some(0) },
            0,
            600,
            true,
        )
        .unwrap();
        let back = decide(
            Some(a.clone()),
            T,
            A,
            ClaimAsk::Release { token: 1 },
            10,
            600,
            true,
        )
        .unwrap();
        assert_eq!(
            (back.holder, back.until, back.last_holder),
            (None, 0, Some(A))
        );
        assert!(matches!(
            decide(
                Some(back.clone()),
                T,
                B,
                ClaimAsk::Take {
                    expected: Some(a.version)
                },
                11,
                600,
                true
            ),
            Err(StoreError::StaleVersion(_))
        ));
        let take = ClaimAsk::Take {
            expected: Some(back.version),
        };
        let b = decide(Some(back.clone()), T, B, take, 11, 600, true).unwrap();
        assert_eq!(b.token, 2);
        let renewed = decide(Some(b), T, B, ClaimAsk::Renew { token: 2 }, 400, 600, true).unwrap();
        assert_eq!((renewed.until, renewed.renewed_at), (1000, 400));
    }

    /// TS-17: a hand gives the ticket to another device under a new token; it takes it (a new token again), or the one
    /// that handed takes it back while it did not. Nobody else does, and a hand to a device out of the project fails.
    #[test]
    fn a_hand_moves_the_claim_and_its_token_grows() {
        const C: Id = [4; 16];
        let a = decide(None, T, A, ClaimAsk::Take { expected: None }, 0, 600, true).unwrap();
        let hand = |to| ClaimAsk::Hand { token: 1, to };
        let out = decide_with(Some(a.clone()), T, A, hand(B), 10, 9000, true, false);
        assert!(matches!(out, Err(StoreError::NotInProject(_))));
        let out = decide_with(Some(a.clone()), T, A, hand(A), 10, 9000, true, true);
        assert!(matches!(out, Err(StoreError::NotInProject(_))));
        let out = decide_with(Some(a.clone()), T, C, hand(B), 10, 9000, true, true);
        assert!(matches!(out, Err(StoreError::ClaimLost(_))));
        let h = decide_with(Some(a.clone()), T, A, hand(B), 10, 9000, true, true).unwrap();
        assert_eq!(
            (h.holder, h.token, h.until, h.handed_by, h.last_holder),
            (Some(B), 2, 9010, Some(A), Some(A))
        );
        // A's old token writes nothing more; a third device does not take it, nor take it back.
        let f = Fence {
            ticket: T,
            token: 1,
        };
        assert!(matches!(
            fenced(Some(h.clone()), &f, A),
            Err(StoreError::StaleToken(_))
        ));
        let take = ClaimAsk::Take { expected: None };
        assert!(matches!(
            decide(Some(h.clone()), T, C, take, 20, 600, true),
            Err(StoreError::Taken(_))
        ));
        let back = ClaimAsk::Withdraw { token: 2 };
        assert!(matches!(
            decide(Some(h.clone()), T, C, back, 20, 600, true),
            Err(StoreError::ClaimLost(_))
        ));
        // The abandon: A takes it back, under a new token.
        let w = decide(Some(h.clone()), T, A, back, 20, 600, true).unwrap();
        assert_eq!((w.holder, w.token, w.handed_by), (Some(A), 3, None));
        // The take: B takes it, under a new token; A no longer takes it back.
        let b = decide(Some(h.clone()), T, B, take, 20, 600, true).unwrap();
        assert_eq!((b.holder, b.token, b.handed_by), (Some(B), 3, None));
        assert!(matches!(
            decide(Some(b), T, A, back, 30, 600, true),
            Err(StoreError::ClaimLost(_))
        ));
    }

    #[test]
    fn a_page_takes_one_entry_at_least_and_says_when_more_follow() {
        let page = Page {
            entries: 2,
            bytes: 10,
        };
        assert_eq!(page_of(&[4, 4, 4], page), (2, true));
        assert_eq!(page_of(&[40, 4], page), (1, true));
        assert_eq!(page_of(&[4, 7], page), (1, true));
        assert_eq!(page_of(&[4, 6], page), (2, false));
        assert_eq!(page_of(&[4], page), (1, false));
        assert_eq!(page_of(&[], page), (0, false));
    }

    #[test]
    fn a_lease_has_one_holder_and_its_token_grows_at_each_take() {
        let a = decide_lease(None, "overseer", A, LeaseAsk::Take, 100, 600, true).unwrap();
        assert_eq!(
            (a.holder, a.token, a.until, a.claimed_at),
            (Some(A), 1, 700, 100)
        );
        assert!(matches!(
            decide_lease(
                Some(a.clone()),
                "overseer",
                B,
                LeaseAsk::Take,
                200,
                600,
                true
            ),
            Err(StoreError::LeaseTaken(_))
        ));
        // Renewed by its holder, under its token only.
        let r = decide_lease(
            Some(a.clone()),
            "overseer",
            A,
            LeaseAsk::Renew { token: 1 },
            300,
            600,
            true,
        )
        .unwrap();
        assert_eq!((r.until, r.claimed_at, r.renewed_at), (900, 100, 300));
        assert!(matches!(
            decide_lease(
                Some(r.clone()),
                "overseer",
                B,
                LeaseAsk::Renew { token: 1 },
                300,
                600,
                true
            ),
            Err(StoreError::LeaseLost(_))
        ));
        let fence = LeaseFence {
            name: "overseer".into(),
            token: 1,
        };
        assert!(lease_fenced(Some(r.clone()), &fence, A, 400).is_ok());
        // Its lease over, B takes it under a greater token; A's write and renewal are refused from then on.
        let b = decide_lease(
            Some(r.clone()),
            "overseer",
            B,
            LeaseAsk::Take,
            900,
            600,
            true,
        )
        .unwrap();
        assert_eq!((b.holder, b.token), (Some(B), 2));
        assert!(matches!(
            lease_fenced(Some(b.clone()), &fence, A, 901),
            Err(StoreError::StaleLease(_))
        ));
        assert!(matches!(
            decide_lease(
                Some(b.clone()),
                "overseer",
                A,
                LeaseAsk::Renew { token: 1 },
                901,
                600,
                true
            ),
            Err(StoreError::LeaseLost(_))
        ));
        // Over, a write under the current token is refused too, until it is renewed.
        let fb = LeaseFence {
            name: "overseer".into(),
            token: 2,
        };
        assert!(matches!(
            lease_fenced(Some(b.clone()), &fb, B, 1500),
            Err(StoreError::StaleLease(_))
        ));
        // A holder gone (revoked) holds nothing.
        let c = decide_lease(
            Some(b.clone()),
            "overseer",
            A,
            LeaseAsk::Take,
            1000,
            600,
            false,
        )
        .unwrap();
        assert_eq!((c.holder, c.token), (Some(A), 3));
        // Given back: free, and the next take a token further still.
        let g = decide_lease(
            Some(c),
            "overseer",
            A,
            LeaseAsk::Release { token: 3 },
            1100,
            600,
            true,
        )
        .unwrap();
        assert_eq!((g.holder, g.until), (None, 0));
        let t = decide_lease(Some(g), "overseer", B, LeaseAsk::Take, 1101, 600, true).unwrap();
        assert_eq!(t.token, 4);
    }

    #[test]
    fn a_lease_name_is_short_and_plain() {
        assert!(lease_name_ok("overseer"));
        assert!(lease_name_ok("overseer.0a1b-c_d"));
        for bad in ["", "-x", "Overseer", "a b", "é", &"a".repeat(65)] {
            assert!(!lease_name_ok(bad), "{bad}");
        }
    }
}
