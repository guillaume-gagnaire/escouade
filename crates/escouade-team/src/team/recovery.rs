//! The recovery of a team by its 24 words (`docs/TEAM-SERVER.md` §3.5, C7-B), the day every administrator lost their
//! devices, or the server came back on an older backup. In two steps:
//!
//! 1. **The state found** ([`Team::look_back`]): this device takes its seat on the server with the operator's token,
//!    reads the stream, opens the last recovery wrap with the words, and tells what the team was there: its date, its
//!    members and their devices. **Nothing is written** to the team: what reads goes through a transport that refuses
//!    every write ([`ReadOnly`]).
//! 2. **The team back** ([`Team::recover`], then [`Rescued::hand_over`]): a person looked at that state and chose who
//!    stays ([`Choice`]). The recovery leaf joins by an external commit, and the first commits after it take out
//!    whoever is not kept, before anything is written: who was removed since a backup reads nothing of what follows.
//!
//! **Why a person decides.** The anchor of the wrap proves that it is this team's (SR2-09), not that it is its last:
//! from here, a server restored in good faith and one that shows an old state look the same. What this device knows
//! helps: the [`LastKnown`] state it keeps of a team it read, even once the team is removed from it, is compared to the
//! one found, and those it had seen leave are told.
//!
//! **The token** is spent by the first reading: the seat it gave ([`Seat`]) is kept in the keychain, so that the same
//! token goes on after a cancellation, a typo or a cut. A choice is bound to the state it was made on
//! ([`Found::state`]): when the server shows another one meanwhile, nothing is written ([`Error::StateMoved`]).

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use ed25519_dalek::SigningKey;
use escouade_team_crypto::keys::EpochRecord;
use escouade_team_crypto::recovery::RecoveryWrap;
use escouade_team_crypto::{
    Beacon, Change, DeviceId, DeviceKind, HeadCheck, Identity, MemberId, ProjectId, Publication,
    Purpose, RecoveryKey, Role, TeamDevice, TeamFingerprint,
};
use openmls_rust_crypto::OpenMlsRustCrypto;
use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

use super::{
    digest, load, open_storage, random, sent::decides, DeviceType, Meta, Setup, Synced, Team,
    KEYS_PROTOCOL, OWN_DEVICE_LIFETIME,
};
use crate::catalog;
use crate::client::{
    Call, ClientError, LiveSocket, Method, Reply, ServerClient, ServerSession, ServerSessions,
    Transport,
};
use crate::keychain::{write_private, DeviceKeys, MemoryKeychain, Vault};
use crate::storage::{TeamProvider, STATE_FILE};
use crate::wire::{self, Entry, Kind, TeamMessage};
use crate::{CryptoError, Error};

/// The longest the names of the members are looked for in the projects' journals before the state is shown.
const NAMES_FOR: Duration = Duration::from_secs(20);

/// The projects whose journal is read for the names, at most.
const NAMES_PROJECTS: usize = 30;

// === What this device knows of a team's last state ===

/// The last state of a team this device knew, kept in the data folder once the team is removed from it: what a
/// recovery is compared to. The epoch and its head, as the keychain's checkpoint; the hour of the last entry read; the
/// id this device had in the team, and those of the members and devices it saw leave. Neither a key, nor a name, nor anything of the content; it goes with
/// the app's data.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LastKnown {
    pub epoch: u64,
    #[serde(with = "hex::serde")]
    pub head: [u8; 32],
    /// When the server took the last entry this device read (seconds).
    #[serde(default)]
    pub at: Option<u64>,
    /// This device, as it was in the team.
    #[serde(default)]
    pub own: Option<DeviceId>,
    #[serde(default)]
    pub members: BTreeSet<MemberId>,
    #[serde(default)]
    pub devices: BTreeSet<DeviceId>,
}

impl LastKnown {
    fn path(setup: &Setup, team: &[u8; 16]) -> PathBuf {
        setup
            .folder
            .join("last-known")
            .join(format!("{}.json", hex::encode(team)))
    }

    fn kept(setup: &Setup, team: &[u8; 16]) -> Option<LastKnown> {
        let bytes = std::fs::read(Self::path(setup, team)).ok()?;
        serde_json::from_slice(&bytes)
            .map_err(|e| log::warn!("team: the last state known is not read: {e}"))
            .ok()
    }

    /// What this device knows of a team: its state on the disk, the checkpoint of the keychain and what was kept when
    /// it was removed from here, put together. None when it never was in it.
    pub fn of(setup: &Setup, team: &[u8; 16]) -> Option<LastKnown> {
        let on_disk = setup.vault.keys(team).ok().flatten().and_then(|(keys, _)| {
            let (device, meta, ..) = load(&setup.folder.join(hex::encode(team)), &keys).ok()?;
            Self::read(&device, &meta)
        });
        let checkpoint = setup.vault.checkpoint(team).ok().flatten().map(|c| Self {
            epoch: c.epoch,
            head: c.head,
            at: None,
            own: None,
            members: BTreeSet::new(),
            devices: BTreeSet::new(),
        });
        Self::merged(Self::merged(on_disk, checkpoint), Self::kept(setup, team))
    }

    /// The state of a device: its last epoch, and who was in one of its epochs and is no longer in that one.
    fn read(device: &TeamDevice<TeamProvider>, meta: &Meta) -> Option<LastKnown> {
        let of = |r: &EpochRecord| -> Vec<Identity> {
            r.members
                .iter()
                .filter_map(|m| Identity::from_bytes(&m.identity).ok())
                .filter(|i| i.kind == DeviceKind::Device)
                .collect()
        };
        let last = device.records().max_by_key(|r| r.epoch)?;
        let there = of(last);
        // A member whose devices all left may still be in the roster.
        let roster = device.roster().ok();
        let stays = |m: &MemberId| {
            there.iter().any(|i| i.member == *m)
                || roster.as_ref().is_some_and(|r| r.role(m).is_some())
        };
        let (mut members, mut devices) = (BTreeSet::new(), BTreeSet::new());
        for seen in device.records().flat_map(of) {
            if !stays(&seen.member) {
                members.insert(seen.member);
            }
            if !there.iter().any(|i| i.device == seen.device) {
                devices.insert(seen.device);
            }
        }
        Some(LastKnown {
            epoch: last.epoch,
            head: last.head,
            at: meta.read_at,
            own: Some(device.identity().device),
            members,
            devices,
        })
    }

    /// The later of two states, with whoever either saw leave.
    fn merged(a: Option<LastKnown>, b: Option<LastKnown>) -> Option<LastKnown> {
        let (Some(a), Some(b)) = (&a, &b) else {
            return a.or(b);
        };
        let last = if b.epoch > a.epoch { b } else { a };
        Some(LastKnown {
            epoch: last.epoch,
            head: last.head,
            at: a.at.max(b.at),
            own: last.own.or(a.own).or(b.own),
            members: a.members.union(&b.members).copied().collect(),
            devices: a.devices.union(&b.devices).copied().collect(),
        })
    }

    fn keep(&self, setup: &Setup, team: &[u8; 16]) -> Result<(), Error> {
        let path = Self::path(setup, team);
        let storage = |e: std::io::Error| Error::Storage(format!("{}: {e}", path.display()));
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(storage)?;
        }
        let bytes = serde_json::to_vec(self).map_err(|e| Error::Encoding(e.to_string()))?;
        write_private(&path, &bytes).map_err(storage)
    }

    /// The team is back: its own state is the one to compare to from now on.
    fn clear(setup: &Setup, team: &[u8; 16]) {
        let path = Self::path(setup, team);
        if let Err(e) = std::fs::remove_file(&path) {
            if e.kind() != std::io::ErrorKind::NotFound {
                log::warn!("team: {}: {e}", path.display());
            }
        }
    }
}

// === What a recovery found ===

/// How the state found stands beside the one this device knew.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Against {
    /// This device knew a later state: what was done since is not in the one found.
    Earlier,
    /// This device knew another version of the same state.
    Other,
}

/// A device of the state found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoundDevice {
    pub device: DeviceId,
    pub kind: Option<DeviceType>,
    /// The day it last opened a session, as the server says.
    pub last_seen: Option<i64>,
    /// This very device, as it was in the team.
    pub mine: bool,
    /// This device had seen it leave the team.
    pub known_gone: bool,
}

/// A member of the state found: a person, or a machine of the team.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoundMember {
    pub member: MemberId,
    pub role: Role,
    /// The name one of their devices wrote in a project of the team, when one is read.
    pub name: Option<String>,
    pub devices: Vec<FoundDevice>,
    /// This device had seen them leave the team.
    pub known_gone: bool,
}

/// The state of the team a recovery would start from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub team: [u8; 16],
    pub epoch: u64,
    /// The state itself (the digest of the wrap it opens by): what a [`Choice`] is made on.
    pub state: [u8; 32],
    /// Its date, in seconds. The last word of the team's own devices on it is signed ([`Beacon`]); the server's hour of
    /// its last entry is taken when it goes with it, and alone when no device wrote one (`signed` is then false).
    pub at: Option<u64>,
    pub signed: bool,
    /// How it stands beside the state this device knew, and the date of that one.
    pub against: Option<Against>,
    pub known_at: Option<u64>,
    /// People first, then the machines.
    pub members: Vec<FoundMember>,
}

/// Who leaves the team as it comes back, chosen on the state `state` ([`Found::state`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Choice {
    pub state: [u8; 32],
    pub members: BTreeSet<MemberId>,
    pub devices: BTreeSet<DeviceId>,
}

impl Choice {
    /// Everyone stays.
    pub fn everyone(found: &Found) -> Choice {
        Choice {
            state: found.state,
            ..Choice::default()
        }
    }
}

/// The members that stay, with their devices: whoever else is in the group goes, even one who came in meanwhile.
type Kept = BTreeMap<MemberId, BTreeSet<DeviceId>>;

// === The seat of a recovery on the server ===

/// The device a token enrolled for a recovery, kept in the recoveries' keychain until the team is back: the token
/// serves once on the server, this seat serves until then. It holds nothing drawn from the 24 words.
#[derive(Serialize, Deserialize, Zeroize, ZeroizeOnDrop)]
struct Seat {
    team: [u8; 16],
    device: [u8; 16],
    auth: [u8; 32],
}

impl Seat {
    fn name(token: &str) -> String {
        format!(
            "escouade-team.seat.{}",
            hex::encode(&digest(token.as_bytes())[..16])
        )
    }

    fn kept(rescue: &Setup, token: &str) -> Result<Option<Seat>, Error> {
        Ok(match rescue.vault.get(&Self::name(token))? {
            Some((text, _)) => {
                Some(serde_json::from_str(&text).map_err(|e| Error::Encoding(e.to_string()))?)
            }
            None => None,
        })
    }

    /// The seat of `token`: the one kept, if the server still knows it, else the token spent for a new one.
    async fn take(rescue: &Setup, token: &str) -> Result<Seat, Error> {
        if let Some(seat) = Self::kept(rescue, token)? {
            match seat.reading(rescue).read_team(0, Some(1)).await {
                Ok(_) => return Ok(seat),
                Err(ClientError::SignInRefused | ClientError::NotInTeam) => {
                    log::info!("team: the server no longer knows the seat of this recovery")
                }
                Err(e) => return Err(e.into()),
            }
        }
        let auth = SigningKey::from_bytes(&random::<32>());
        let enrolled = ServerSession::enroll(&*rescue.transport, token, &auth).await?;
        let seat = Seat {
            team: enrolled.team,
            device: enrolled.device,
            auth: auth.to_bytes(),
        };
        let text = Zeroizing::new(
            serde_json::to_string(&seat).map_err(|e| Error::Encoding(e.to_string()))?,
        );
        rescue.vault.put(&Self::name(token), &text)?;
        Ok(seat)
    }

    fn key(&self) -> SigningKey {
        SigningKey::from_bytes(&self.auth)
    }

    /// The team's streams, by a client that cannot write to them.
    fn reading(&self, rescue: &Setup) -> ServerClient {
        let transport = Arc::new(ReadOnly(rescue.transport.clone()));
        Arc::new(ServerSession::new(transport, self.device, self.key())).team(self.team)
    }

    fn writing(&self, rescue: &Setup) -> ServerClient {
        rescue
            .servers
            .session(
                &rescue.server,
                rescue.transport.clone(),
                self.device,
                self.key(),
            )
            .team(self.team)
    }
}

/// A transport that reads and signs in, and refuses to send anything else: looking at a team writes nothing to it by
/// construction, not by care.
struct ReadOnly(Arc<dyn Transport>);

#[async_trait]
impl Transport for ReadOnly {
    async fn call(&self, call: Call) -> Result<Reply, ClientError> {
        let signs_in = matches!(
            call.path.as_str(),
            "/v2/auth/challenge" | "/v2/auth/session"
        );
        if call.method == Method::Get || signs_in {
            return self.0.call(call).await;
        }
        Err(ClientError::Refused {
            status: 0,
            error: "read_only".into(),
            message: "nothing is written while a team is only looked at".into(),
            retry_after: None,
        })
    }

    async fn live(&self, _: &str, _: &str) -> Result<Box<dyn LiveSocket>, ClientError> {
        Err(ClientError::Net("no live connection here".into()))
    }

    fn protocol(&self) -> u32 {
        self.0.protocol()
    }
}

// === Reading the state ===

/// The team's stream, as a recovery reads it whole.
#[derive(Default)]
struct Stream {
    /// The recovery wraps the anchor of the words signed, the latest last, each with its group's id.
    wraps: Vec<(Vec<u8>, RecoveryWrap)>,
    /// The links between the epochs, to read the history back.
    links: Vec<Entry>,
    beacons: Vec<Beacon>,
    /// The server's hour of the last entry.
    at: Option<u64>,
}

impl Stream {
    async fn read(client: &ServerClient, key: &RecoveryKey) -> Result<Stream, Error> {
        let anchor = key.anchor().public();
        let mut out = Stream::default();
        let mut since = 0;
        loop {
            let page = client.read_team(since, None).await?;
            for e in page.entries {
                if e.seq <= since {
                    return Err(Error::Server("the stream is numbered backwards".into()));
                }
                since = e.seq;
                out.at = u64::try_from(e.at).ok();
                if e.kind != Kind::Message {
                    continue;
                }
                match wire::decode::<TeamMessage>(&e.payload) {
                    Ok(TeamMessage::Recovery { group, wrap }) => {
                        let team = TeamFingerprint(wrap.signed.team);
                        if wrap.is_anchored(&group, &team, &anchor) {
                            out.wraps.push((group, wrap));
                        }
                    }
                    Ok(TeamMessage::History(_)) => out.links.push(e),
                    Ok(TeamMessage::Beacon(b)) => out.beacons.push(b),
                    _ => {}
                }
            }
            if !page.more {
                return Ok(out);
            }
        }
    }

    /// The wrap to follow (SR2-09): of those the anchor signed, the newest that passes every check of
    /// [`TeamDevice::recover_with`] (tried in memory, nothing sent), with the team as it opens it. A wrap anyone else
    /// wrote was passed over; one that the anchor signed but that fails a check (a former administrator's) does not
    /// hide an older good one.
    fn newest(&self, words: &str, team_words: &str) -> Result<Opened, Error> {
        // The newest epoch first, and in an epoch the last written first (the sort keeps that order).
        let mut wraps: Vec<_> = self.wraps.iter().rev().collect();
        wraps.sort_by_key(|(_, w)| std::cmp::Reverse(w.epoch));
        let mut first_error = None;
        for (group, wrap) in wraps {
            match TeamDevice::recover(words, team_words, wrap, group) {
                Ok((device, _)) => {
                    let message = TeamMessage::Recovery {
                        group: group.clone(),
                        wrap: wrap.clone(),
                    };
                    return Ok(Opened {
                        state: digest(&wire::encode(&message)),
                        group: group.clone(),
                        wrap: wrap.clone(),
                        device,
                    });
                }
                Err(e) => {
                    first_error.get_or_insert(e);
                }
            }
        }
        Err(first_error.map_or(Error::NoRecoveryWrap, Error::Crypto))
    }
}

/// A recovery wrap opened in memory.
struct Opened {
    group: Vec<u8>,
    wrap: RecoveryWrap,
    state: [u8; 32],
    device: TeamDevice<OpenMlsRustCrypto>,
}

impl Opened {
    /// The members of the state and their devices: the recovery leaf is none of them.
    fn members(&self) -> Result<Kept, Error> {
        let leaves = self.device.leaves()?;
        Ok(self
            .device
            .roster()?
            .members
            .keys()
            .map(|m| {
                let devices = leaves
                    .iter()
                    .filter(|i| i.member == *m && i.kind == DeviceKind::Device)
                    .map(|i| i.device)
                    .collect();
                (*m, devices)
            })
            .collect())
    }
}

/// The date of a state: the server's hour of its last entry when the devices' last word goes with it, else that word
/// alone. Each device online signs a beacon every `every` seconds, so the two are never far apart on a server that
/// tells the truth; one that gives a recent date to an old state is not followed.
fn date_of(signed: Option<u64>, server: Option<u64>, every: u64) -> (Option<u64>, bool) {
    match (signed, server) {
        (Some(s), Some(at)) if at >= s && at - s <= every.saturating_mul(2) => (Some(at), true),
        (Some(s), _) => (Some(s), true),
        (None, at) => (at, false),
    }
}

/// The checks that need nothing of the server: a typo does not spend the token.
fn key_of(words: &str, team_words: &str) -> Result<RecoveryKey, Error> {
    let key = RecoveryKey::from_words(words)?;
    if team_words.split_whitespace().count() != 6 {
        return Err(CryptoError::OtherTeam.into());
    }
    Ok(key)
}

/// The keys of the recovery leaf on its seat.
fn leaf_keys(seat: &Seat, key: &RecoveryKey) -> DeviceKeys {
    let identity = key.identity();
    DeviceKeys {
        team: seat.team,
        member: identity.member.0,
        device: seat.device,
        auth: seat.auth,
        mls: *key.signing_seed(),
        state_key: random::<32>(),
        recovery_leaf: Some(identity.device.0),
        protocol: KEYS_PROTOCOL,
    }
}

/// A recovery cut short after its commit left its leaf on this device: it sends what it owes the team (the wrap of its
/// epoch, without which no other recovery opens the team), then goes. One whose commit the stream does not have is given
/// back, kept on the disk: the commit may still arrive, and is to be sent again as it is, not made anew (SR7-01).
async fn settle_leaf(rescue: &Setup, seat: &Seat) -> Result<Option<Team>, Error> {
    let dir = rescue.folder.join(hex::encode(seat.team));
    if !dir.join(STATE_FILE).exists() {
        return Ok(None);
    }
    let mut leaf = match Team::open(rescue.clone(), seat.team) {
        Ok(leaf) => leaf,
        Err(e) => {
            log::warn!("team: a recovery cut short does not open again: {e}");
            std::fs::remove_dir_all(&dir).map_err(|e| Error::Storage(e.to_string()))?;
            rescue.vault.forget_team(&seat.team)?;
            return Ok(None);
        }
    };
    if leaf.entered_is_there().await? {
        match leaf.sync().await {
            Ok(_) => {}
            Err(Error::Client(e @ ClientError::Net(_))) => return Err(e.into()),
            Err(e) => log::warn!("team: a recovery cut short is not finished: {e}"),
        }
    } else if leaf.meta.entered_commit.is_some() {
        return Ok(Some(leaf));
    }
    leaf.discard()?;
    Ok(None)
}

impl Team {
    /// What this device knows of the team's last state, to compare a recovery to. None before it is in.
    fn last_known(&self) -> Option<LastKnown> {
        let mine = LastKnown::read(&self.device, &self.meta)?;
        LastKnown::merged(Some(mine), LastKnown::kept(&self.setup, &self.id))
    }

    /// Forgets the team on this device: its folder and its secrets (the keychain's). Nothing is said to the server
    /// nor to the group: an administrator removes the device (TS-4). What this device knew of the team's state stays in
    /// the data folder, without a key nor content ([`LastKnown`]): a recovery is compared to it.
    pub fn forget(self) -> Result<(), Error> {
        if let Some(known) = self.last_known() {
            known.keep(&self.setup, &self.id)?;
        }
        self.discard()
    }

    /// Forgets a team that is not open on this device (its keys gone, a protocol of before), as [`Team::forget`].
    pub fn forget_closed(setup: &Setup, team: &[u8; 16]) -> Result<(), Error> {
        if let Some(known) = LastKnown::of(setup, team) {
            known.keep(setup, team)?;
        }
        let dir = setup.folder.join(hex::encode(team));
        if dir.exists() {
            std::fs::remove_dir_all(&dir).map_err(|e| Error::Storage(e.to_string()))?;
        }
        setup.vault.forget_team(team)
    }

    /// The first step: the state of the team that `words` open on the server, read without writing anything to it.
    /// `team_words` are the six words of the team, from the rescue sheet too (SR2-09). `token` enrols this device the
    /// first time, and its seat is kept in `rescue` (a folder and a keychain of the recoveries' own) for the next ones.
    /// `setup` is this machine's: what it knew of the team is compared to what is found ([`LastKnown`]).
    pub async fn look_back(
        rescue: &Setup,
        setup: &Setup,
        token: &str,
        words: &str,
        team_words: &str,
        now: u64,
    ) -> Result<Found, Error> {
        let key = key_of(words, team_words)?;
        let seat = Seat::take(rescue, token).await?;
        // A commit still on its way stays as it is: looking sends nothing.
        drop(settle_leaf(rescue, &seat).await?);
        let stream = Stream::read(&seat.reading(rescue), &key).await?;
        let opened = stream.newest(words, team_words)?;
        let known = LastKnown::of(setup, &seat.team);

        // The team as the words open it, in a folder of its own that goes at the end: its history, to check the devices'
        // word on the date, and its projects, for the names. Its commit is never sent.
        let folder = rescue.folder.join("look");
        let _ = std::fs::remove_dir_all(&folder);
        let dir = folder.join(hex::encode(seat.team));
        std::fs::create_dir_all(&dir).map_err(|e| Error::Storage(e.to_string()))?;
        let keys = leaf_keys(&seat, &key);
        let look = Setup {
            folder: folder.clone(),
            vault: Vault::new(Arc::new(MemoryKeychain::default()), folder.join("secrets")),
            transport: Arc::new(ReadOnly(rescue.transport.clone())),
            server: rescue.server.clone(),
            options: rescue.options,
            servers: ServerSessions::default(),
        };
        let found = async {
            let provider = TeamProvider::new(open_storage(&dir, &keys)?);
            let (device, _) =
                TeamDevice::recover_with(provider, words, team_words, &opened.wrap, &opened.group)?;
            let place = look.vault.put_keys(&keys)?;
            let mut team = Self::assemble(look, keys, place, device, Meta::default(), None);
            team.found(&opened, stream, known, now).await
        }
        .await;
        let _ = std::fs::remove_dir_all(&folder);
        found
    }

    async fn found(
        &mut self,
        opened: &Opened,
        stream: Stream,
        known: Option<LastKnown>,
        now: u64,
    ) -> Result<Found, Error> {
        self.step(|t| {
            for link in stream.links {
                t.take(link, &mut Synced::default())?;
            }
            t.read_back()
        })?;
        let epoch = opened.wrap.epoch;
        let mut signed = None;
        // A word on an epoch past the wrap's is of a state this one is not: nothing here checks it.
        for b in stream.beacons.iter().filter(|b| b.epoch <= epoch) {
            match self.device.check_beacon(b) {
                // A clock ahead of this one says nothing of the date.
                Ok(HeadCheck::Same) if b.at <= now.saturating_add(3600) => {
                    signed = signed.max(Some(b.at))
                }
                Ok(_) => {}
                Err(e @ CryptoError::Fork { .. }) => return Err(e.into()),
                Err(e) => log::debug!("team: a beacon set aside: {e}"),
            }
        }
        let (at, signed) = date_of(signed, stream.at, self.setup.options.beacon_every);
        let against = known.as_ref().and_then(|k| {
            if k.epoch > epoch {
                return Some(Against::Earlier);
            }
            let record = self.device.record(k.epoch)?;
            (record.head != k.head).then_some(Against::Other)
        });
        if tokio::time::timeout(NAMES_FOR, self.read_names())
            .await
            .is_err()
        {
            log::info!("team: the names of the team found were not all read in time");
        }
        let seen = self.last_seen().await.unwrap_or_else(|e| {
            log::info!("team: the last passages of the team found not read: {e}");
            BTreeMap::new()
        });
        let members = self
            .people()?
            .into_iter()
            .map(|p| FoundMember {
                known_gone: known
                    .as_ref()
                    .is_some_and(|k| k.members.contains(&p.member)),
                member: p.member,
                role: p.role,
                name: p.name,
                devices: p
                    .devices
                    .into_iter()
                    .map(|d| FoundDevice {
                        device: d.device,
                        kind: d.kind,
                        last_seen: seen.get(&d.device).copied(),
                        mine: known.as_ref().is_some_and(|k| k.own == Some(d.device)),
                        known_gone: known
                            .as_ref()
                            .is_some_and(|k| k.devices.contains(&d.device)),
                    })
                    .collect(),
            })
            .collect();
        Ok(Found {
            team: self.id,
            epoch,
            state: opened.state,
            at,
            signed,
            against,
            known_at: known.and_then(|k| k.at),
            members,
        })
    }

    /// The projects of the list read until each person has a name. One that does not read is passed over: a member
    /// without a name is shown by their id.
    async fn read_names(&mut self) {
        let projects = match catalog::sync(self).await {
            Ok(c) => c.projects,
            Err(e) => {
                log::info!("team: the list of the projects found not read: {e}");
                return;
            }
        };
        let boards: Vec<ProjectId> = projects
            .iter()
            .filter_map(|i| {
                let mut id = [0u8; 16];
                hex::decode_to_slice(&i.project.board, &mut id).ok()?;
                Some(ProjectId(id))
            })
            .take(NAMES_PROJECTS)
            .collect();
        for project in boards {
            if let Err(e) = self.read_project(project).await {
                log::info!("team: a project found not read: {e}");
            }
            let named = self
                .people()
                .is_ok_and(|ps| ps.iter().all(|p| p.name.is_some() || !p.role.is_person()));
            if named {
                return;
            }
        }
    }

    /// The second step: the recovery leaf comes back into the team, an administrator, by an external commit on the state
    /// `choice` was made on ([`Error::StateMoved`] if the server now shows another: nothing is written), and takes out
    /// whoever `choice` does not keep. Nothing of the team's content is written before they are out.
    ///
    /// The roster keeps an administrator at all times: the last one, when they are to go too, goes in
    /// [`Rescued::hand_over`], as soon as the new device is in their place and still before any content.
    pub async fn recover(
        rescue: &Setup,
        token: &str,
        words: &str,
        team_words: &str,
        choice: &Choice,
    ) -> Result<Rescued, Error> {
        let key = key_of(words, team_words)?;
        let seat = Seat::take(rescue, token).await?;
        let waiting = settle_leaf(rescue, &seat).await?;
        let opened = Stream::read(&seat.reading(rescue), &key)
            .await?
            .newest(words, team_words)?;
        if opened.state != choice.state {
            return Err(Error::StateMoved);
        }
        let mut kept = opened.members()?;
        kept.retain(|m, _| !choice.members.contains(m));
        for devices in kept.values_mut() {
            devices.retain(|d| !choice.devices.contains(d));
        }

        // The commit of a recovery cut short, on this very state: sent again, the same bytes (SR7-01). One for another
        // epoch lost it to the commit that brought the state there.
        let waiting = match waiting {
            Some(leaf)
                if leaf
                    .meta
                    .entered
                    .is_some_and(|(e, _)| e == opened.wrap.epoch) =>
            {
                Some(leaf)
            }
            Some(leaf) => {
                leaf.discard()?;
                None
            }
            None => None,
        };
        let mut leaf = match waiting {
            Some(leaf) => leaf,
            None => Self::new_leaf(rescue, &seat, &key, words, team_words, &opened)?,
        };
        let (Some((from_epoch, _)), Some(commit)) =
            (leaf.meta.entered, leaf.meta.entered_commit.clone())
        else {
            return Err(CryptoError::Mls("a recovery without its commit".into()).into());
        };
        let sent = seat
            .writing(rescue)
            .append_commit(from_epoch, &commit, false)
            .await;
        match sent {
            Ok(_) => {}
            // Taken or not, nobody knows: the next try sends it again.
            Err(e @ ClientError::Net(_)) => return Err(e.into()),
            Err(_) if leaf.entered_is_there().await? => {}
            Err(e) => {
                let e = Error::from(e);
                if !decides(&e) {
                    return Err(e);
                }
                leaf.discard()?;
                return Err(match e {
                    Error::Client(ClientError::EpochTaken(_)) => Error::Refused(
                        "the team moved on since its last recovery wrap: try again".into(),
                    ),
                    e => e,
                });
            }
        }
        leaf.flush().await?;
        leaf.keep_only(&kept, None).await?;
        Ok(Rescued {
            leaf,
            kept,
            seat: Seat::name(token),
        })
    }

    /// The recovery leaf on the state `opened`, its commit made, on the disk before it is sent: a cut leaves the commit
    /// and what the leaf owes the team (`settle_leaf`).
    fn new_leaf(
        rescue: &Setup,
        seat: &Seat,
        key: &RecoveryKey,
        words: &str,
        team_words: &str,
        opened: &Opened,
    ) -> Result<Team, Error> {
        let keys = leaf_keys(seat, key);
        let dir = rescue.folder.join(hex::encode(seat.team));
        std::fs::create_dir_all(&dir).map_err(|e| Error::Storage(e.to_string()))?;
        let provider = TeamProvider::new(open_storage(&dir, &keys)?);
        let (device, publication) =
            TeamDevice::recover_with(provider, words, team_words, &opened.wrap, &opened.group)?;
        let (from_epoch, commit) = publication.commit.clone().ok_or_else(|| {
            Error::Crypto(CryptoError::Mls("a recovery without its commit".into()))
        })?;
        let place = rescue.vault.put_keys(&keys)?;
        let mut leaf = Self::assemble(rescue.clone(), keys, place, device, Meta::default(), None);
        leaf.step(|t| {
            let own = digest(&commit);
            t.meta.commits.insert(from_epoch, own);
            t.meta.entered = Some((from_epoch, own));
            t.meta.entered_commit = Some(commit);
            t.queue(Publication {
                commit: None,
                ..publication
            });
            Ok(())
        })?;
        Ok(leaf)
    }

    /// The whole second step, on this machine ([`Team::recover`], [`Rescued::hand_over`]): the team on the device of
    /// `setup`, and its new recovery key, whose 24 words are to show once.
    pub async fn recover_onto(
        rescue: Setup,
        setup: Setup,
        token: &str,
        words: &str,
        team_words: &str,
        choice: &Choice,
        now: u64,
    ) -> Result<(Team, RecoveryKey), Error> {
        Self::recover(&rescue, token, words, team_words, choice)
            .await?
            .hand_over(setup, now)
            .await
    }

    /// The person gives the recovery up: the device the token enrolled leaves the team's server, and its key this
    /// device. Nothing was written to the team.
    pub async fn give_up_recovery(rescue: &Setup, token: &str) -> Result<(), Error> {
        if let Some(seat) = Seat::kept(rescue, token)? {
            if let Some(leaf) = settle_leaf(rescue, &seat).await? {
                leaf.discard()?;
            }
            // A commit still on its way is refused with the device that sent it.
            seat.writing(rescue).revoke(&seat.device).await?;
        }
        rescue.vault.delete(&Seat::name(token))
    }

    /// Forgets the seat of a recovery nobody came back to, its token dead: the server is not asked.
    pub fn drop_seat(rescue: &Vault, token: &str) -> Result<(), Error> {
        rescue.delete(&Seat::name(token))
    }

    /// Whether the server took the commit this recovery leaf came in by.
    async fn entered_is_there(&self) -> Result<bool, Error> {
        let Some((epoch, own)) = self.meta.entered else {
            return Ok(false);
        };
        let mut since = 0;
        loop {
            let page = self.client.read_team(since, None).await?;
            for e in &page.entries {
                since = since.max(e.seq);
                if e.kind == Kind::Commit && e.epoch == Some(epoch) && digest(&e.payload) == own {
                    return Ok(true);
                }
            }
            if !page.more || page.entries.is_empty() {
                return Ok(false);
            }
        }
    }

    /// Takes out every member and every device `kept` does not name, one commit each, until the group holds no one else.
    /// The last administrator of the roster is left for later (true): the roster never goes without one. `spare`: a
    /// device whose place on the server is needed (this machine's, in the team again under another member).
    async fn keep_only(&mut self, kept: &Kept, spare: Option<DeviceId>) -> Result<bool, Error> {
        self.sync().await?;
        // Each turn takes someone out: past twice as many as there are, others keep coming in.
        let mut turns =
            16 + 2 * (self.device.leaves()?.len() + self.device.roster()?.members.len());
        loop {
            let members = self.members()?;
            let admins = members.iter().filter(|(_, r, _)| *r == Role::Admin).count();
            let mut waits = false;
            let mut next = None;
            for (member, role, devices) in &members {
                let Some(stays) = kept.get(member) else {
                    if *role == Role::Admin && admins == 1 {
                        waits = true;
                        continue;
                    }
                    next = Some((Change::RemoveMember(*member), devices.clone()));
                    break;
                };
                if let Some(d) = devices.iter().find(|d| !stays.contains(d)) {
                    next = Some((Change::RemoveDevice(*d), vec![*d]));
                    break;
                }
            }
            let Some((change, devices)) = next else {
                return Ok(waits);
            };
            turns = turns.checked_sub(1).ok_or(Error::Busy)?;
            for d in devices.iter().filter(|d| spare != Some(**d)) {
                self.cut(d).await?;
            }
            self.apply(change).await?;
        }
    }
}

/// The team back under its recovery leaf, whoever was not kept out of it.
pub struct Rescued {
    leaf: Team,
    kept: Kept,
    seat: String,
}

impl Rescued {
    /// The recovery leaf: an administrator of the team.
    pub fn leaf(&self) -> &Team {
        &self.leaf
    }

    /// Lets the device of `setup` (this machine's) in as an administrator, on the server too; it then replaces the
    /// recovery key (the leaf of the old one leaves the group in the same commit), and the leaf's seat on the server is
    /// given back. Gives the new device and the new recovery key, whose 24 words are to show once. The team must not be
    /// on the device any more ([`Team::forget`]).
    pub async fn hand_over(mut self, setup: Setup, now: u64) -> Result<(Team, RecoveryKey), Error> {
        let id = self.leaf.id;
        let mut joined = None;
        let recovery = match self.let_in(&setup, &mut joined, now).await {
            Ok(recovery) => recovery,
            // The leaf stays, to go on from at the next try; a device half in goes.
            Err(e) => {
                if let Some(Err(left)) = joined.map(Team::discard) {
                    log::warn!("team: a recovery cut short left on this device: {left}");
                }
                return Err(e);
            }
        };
        let mut device = joined.ok_or_else(|| Error::Server("no device came in".into()))?;
        // The team is back, its new words are to show: nothing below takes it away.
        LastKnown::clear(&setup, &id);
        let rescue = self.leaf.setup.vault.clone();
        if let Err(e) = self.leaf.client.revoke(&self.leaf.keys.device).await {
            log::info!("team: the seat of the recovery stays on the server: {e}");
        }
        for done in [self.leaf.discard(), rescue.delete(&self.seat)] {
            if let Err(e) = done {
                log::warn!("team: what the recovery kept is not all forgotten: {e}");
            }
        }
        if let Err(e) = device.sync_at(now).await {
            log::info!("team: the team recovered is read later: {e}");
        }
        Ok((device, recovery))
    }

    async fn let_in(
        &mut self,
        setup: &Setup,
        joined: &mut Option<Team>,
        now: u64,
    ) -> Result<RecoveryKey, Error> {
        let leaf = &mut self.leaf;
        leaf.sync_at(now).await?;
        let invited = leaf
            .invite_for(Purpose::NewMember(Role::Admin), now, OWN_DEVICE_LIFETIME)
            .await?;
        let device = joined.insert(Team::join_link(setup.clone(), &invited.link).await?);
        leaf.sync_at(now).await?;
        // Both screens are this one: the six words are the new device's own, read here, not compared by a person.
        let words = device
            .join_words()
            .ok_or_else(|| Error::Server("the new device made no request".into()))?
            .join(" ");
        leaf.admit_invitation(invited.link.id, &words, now).await?;
        // The last administrator who was to go, now that the new one is there: before the leaf serves anything (the
        // anchors go to each administrator's device) and before any content.
        let me = device.identity();
        self.kept.insert(me.member, BTreeSet::from([me.device]));
        if leaf.keep_only(&self.kept, Some(me.device)).await? {
            return Err(Error::Server("someone who was to go is still there".into()));
        }
        let synced = device.sync_at(now).await?;
        if !synced.joined {
            return Err(Error::Server(
                "the new device did not get its Welcome".into(),
            ));
        }
        // The new device administrator on the server too, before the leaf goes.
        leaf.sync_at(now).await?;
        leaf.serve(now).await?;
        device.replace_recovery().await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known(epoch: u64, at: Option<u64>, members: &[u8]) -> LastKnown {
        LastKnown {
            epoch,
            head: [epoch as u8; 32],
            at,
            own: None,
            members: members.iter().map(|n| MemberId([*n; 16])).collect(),
            devices: BTreeSet::new(),
        }
    }

    #[test]
    fn the_date_is_the_servers_only_when_it_goes_with_the_devices_word() {
        let every = 6 * 3600;
        assert_eq!(date_of(Some(100), Some(200), every), (Some(200), true));
        // An old state under a date of today: the devices' word holds.
        let today = 100 + 30 * 86_400;
        assert_eq!(date_of(Some(100), Some(today), every), (Some(100), true));
        assert_eq!(date_of(Some(100), Some(50), every), (Some(100), true));
        assert_eq!(date_of(Some(100), None, every), (Some(100), true));
        assert_eq!(date_of(None, Some(200), every), (Some(200), false));
        assert_eq!(date_of(None, None, every), (None, false));
    }

    #[test]
    fn two_states_known_keep_the_later_one_and_whoever_either_saw_leave() {
        let both = LastKnown::merged(
            Some(known(7, Some(70), &[1])),
            Some(known(9, Some(60), &[2])),
        )
        .unwrap();
        assert_eq!((both.epoch, both.head, both.at), (9, [9; 32], Some(70)));
        assert_eq!(both.members.len(), 2);
        assert_eq!(LastKnown::merged(None, None), None);
        let one = known(3, None, &[]);
        assert_eq!(LastKnown::merged(None, Some(one.clone())), Some(one));
    }
}
