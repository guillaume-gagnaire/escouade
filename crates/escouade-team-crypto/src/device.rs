//! A device of the team: its MLS client, and what it keeps above MLS (the records of its epochs, its checkpoint).
//!
//! Every change of the group is **staged** first ([`TeamDevice::stage`]): its commit goes to the server, and the
//! device merges it only once the server took it ([`TeamDevice::confirm_pending`]). A server that already holds a
//! commit for that epoch refuses the second one; the device then gives its own up ([`TeamDevice::set_aside_pending`]),
//! processes the commit that won, and stages again if the change is still to do: it never holds two epochs that
//! diverge. The calls of the mock-up that commit and merge at once (`rotate`, `admit`…) stay, for the tests that play
//! the server in memory (`relay.rs`).
//!
//! The device is generic over its provider (`openmls_traits::OpenMlsProvider`): the mock-up's tests take the one in
//! memory, the client (`escouade-team`) its SQLite storage. What MLS does not keep (the records, the invitations,
//! the pending commit) is given out by [`TeamDevice::saved_state`] and [`TeamDevice::records`], and taken back by
//! [`TeamDevice::restore`].

use std::collections::{BTreeMap, BTreeSet};

use openmls::prelude::tls_codec::{Deserialize as _, Serialize as _};
use openmls::prelude::{
    Capabilities, CredentialType, CredentialWithKey, ExtensionType, GroupId, KeyPackage,
    LeafNodeIndex, LeafNodeParameters, MlsGroup, MlsGroupJoinConfig, MlsMessageBodyIn,
    MlsMessageIn, MlsMessageOut, ProcessedMessageContent, Sender, StagedWelcome,
    MIXED_CIPHERTEXT_WIRE_FORMAT_POLICY,
};
use openmls_basic_credential::SignatureKeyPair;
use openmls_rust_crypto::OpenMlsRustCrypto;
use openmls_traits::random::OpenMlsRand;
use openmls_traits::signatures::Signer;
use openmls_traits::OpenMlsProvider;
use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, ZeroizeOnDrop};

use crate::adminchain::{administrators, key32, rooted, AdminChain, Holder, LinkKind, Origin};
use crate::anchor::{Anchor, AnchorGrant};
use crate::beacon::Beacon;
use crate::codejoin::{Arriving, CodeAdmission, CodeArrival, CodeRequest, Intro, RequestSecret};
use crate::content::{ObjectHeader, SealedObject};
use crate::history::{walk_back, HistoryLink};
use crate::identity::{DeviceId, DeviceKind, Identity, MemberId, ObjectId, ProjectId};
use crate::invite::{
    join_mac, verify_join_mac, verify_welcome_confirmation, welcome_confirmation, AdmissionCode,
    Invitation, InvitationError, InviteLink, JoinRequest, Purpose, WelcomeDelivery,
};
use crate::keys::{head, EpochMember, EpochRecord, CONTENT_LABEL, HISTORY_LABEL};
use crate::policy::{check_commit, check_roles, CommitScope};
use crate::recovery::{
    admin_signed, EscrowTeamHalf, EscrowWrap, RecoveryKey, RecoveryWrap, WrapAuthor,
};
use crate::roster::{
    EscrowPublic, Genesis, RecoveryPublic, Role, Roster, TeamFingerprint, ROSTER_EXTENSION,
};
use crate::sent::SetAside;
use crate::teamcode::{CodeKeys, OpenedCard};
use crate::void::Void;
use crate::{mls, Error, CIPHERSUITE};

/// What goes to the server after an operation.
#[derive(Debug, Default)]
pub struct Publication {
    /// The commit, and the epoch it applies to (the server keeps the first one for each epoch).
    pub commit: Option<(u64, Vec<u8>)>,
    /// The Welcome of an admitted invitee, under the invitation's id.
    pub welcome: Option<([u8; 16], WelcomeDelivery)>,
    pub history: Option<HistoryLink>,
    pub recovery: Option<RecoveryWrap>,
    pub escrow: Option<EscrowWrap>,
}

impl Publication {
    /// The second half of a change (after the server took its commit) joined to the first.
    fn join(mut self, rest: Publication) -> Publication {
        self.welcome = rest.welcome;
        self.history = rest.history;
        self.recovery = rest.recovery;
        self.escrow = rest.escrow;
        self
    }
}

/// The highest epoch a device has seen, and its head: kept beside its keys (in the keychain), it refuses to go
/// back, like the `serial` of the store's revocation list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Checkpoint {
    pub epoch: u64,
    #[serde(with = "hex::serde")]
    pub head: [u8; 32],
}

/// What a device makes of a head someone cites.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeadCheck {
    /// The same as this device's for that epoch.
    Same,
    /// A later epoch: the device has commits to process first.
    Behind,
    /// An epoch before what this device knows (before it joined, its history not read).
    Unknown,
}

/// What processing a commit did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Processed {
    /// The group is now at this epoch.
    Epoch(u64),
    /// The commit removed this device.
    Removed,
}

/// A change of the group, as a device stages it (and stages it again after losing its epoch to another commit).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Change {
    /// Removes a member: all their devices, and their entry in the roster.
    RemoveMember(MemberId),
    /// Revokes a device (a stolen one): by its member, or by an administrator.
    RemoveDevice(DeviceId),
    /// "Change the team's keys": an empty commit with a path.
    Rotate,
    SetRole(MemberId, Role),
    SetEscrow(Option<EscrowPublic>),
    ReplaceRecovery(RecoveryPublic),
    /// Admits an invitee's request, at the hour `now`, with the six words of its [`AdmissionCode`] the person who
    /// invites confirmed were those of the invitee's screen (SR2-08): other words, and nothing is admitted.
    Admit(JoinRequest, String, u64),
    /// Admits a newcomer who asked with the team code (MT-6), on an administrator's gesture: the request's MAC is
    /// checked again here, so that no path admits one that does not prove the code.
    AdmitByCode(CodeAdmission),
}

/// A request this device may admit, checked (its invitation, its MAC, its KeyPackage and the signature of it, the
/// member it brings): what the inviting screen shows, to compare with the invitee's (SR2-08).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Admission {
    pub invitation: [u8; 16],
    pub purpose: Purpose,
    /// Who the KeyPackage says the device is (its member, its id on the server).
    pub joiner: Identity,
    pub code: AdmissionCode,
}

/// The commit a device staged and sent, until the server takes it or refuses it. Kept in the device's saved state:
/// a device that stops between the two finds it again, and the server's log says which way it went.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Zeroize, ZeroizeOnDrop)]
pub struct PendingCommit {
    /// The epoch the commit applies to.
    pub from_epoch: u64,
    /// The commit, as it goes to the server.
    pub commit: Vec<u8>,
    /// The Welcome of an admission, sent with its confirmation once the commit is merged.
    pub welcome: Option<Vec<u8>>,
    pub invitation_id: Option<[u8; 16]>,
    pub invitation_secret: Option<[u8; 32]>,
    /// The Welcome left with the commit (an entry by the code, MT-6: one transaction of the server): not sent again
    /// once the commit is merged.
    #[serde(default)]
    pub welcome_sent: bool,
    /// A member's commit, of their own devices only (SR2-02, [`CommitScope::Own`]): said again to the server with the
    /// same bytes. None in a commit staged before it was kept.
    #[serde(default)]
    pub own: Option<bool>,
}

/// What a device keeps beside the MLS group (which its provider's storage holds) and its records (kept one by one):
/// the group's id, the invitations it made, the link it joins by, whether it was removed, the commit it waits on.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SavedState {
    pub group_id: Option<Vec<u8>>,
    pub invitations: Vec<Invitation>,
    /// The invitation link being used to join (`InviteLink::to_url`).
    pub joining: Option<String>,
    /// The code of this device's join request (SR2-08), shown until it is in.
    #[serde(default)]
    pub join_code: Option<[u8; 32]>,
    /// The request by the team code this device waits on (MT-6).
    #[serde(default)]
    pub arriving: Option<Arriving>,
    pub removed: bool,
    pub pending: Option<PendingCommit>,
    /// The commits of the current epoch this device sent then gave up (SR7-01, `sent.rs`).
    #[serde(default)]
    pub aside: Vec<SetAside>,
    /// The MLS groups of the projects kept to some members, and their commits waiting (their records are kept
    /// apart, as the team's: [`TeamDevice::project_records`]).
    #[serde(default)]
    pub projects: Vec<crate::project::SavedProject>,
    /// The anchors this device holds (`anchor.rs`): an administrator's device signs the recovery and escrow wraps
    /// with them.
    #[serde(default)]
    pub anchors: Vec<SavedAnchor>,
}

/// An anchor's seed, in the device's encrypted state (never in a log).
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, Zeroize, ZeroizeOnDrop)]
pub struct SavedAnchor(#[serde(with = "hex::serde")] pub [u8; 32]);

impl std::fmt::Debug for SavedAnchor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SavedAnchor(..)")
    }
}

/// The most anchors a device keeps: the roster's two, and a few made for a change still waiting.
const MAX_ANCHORS: usize = 8;

/// The leaf capabilities every device of the team announces: the suite, the roster's extension, basic credentials.
pub fn capabilities() -> Capabilities {
    Capabilities::new(
        None,
        Some(&[CIPHERSUITE]),
        Some(&[ExtensionType::Unknown(ROSTER_EXTENSION)]),
        None,
        Some(&[CredentialType::Basic]),
    )
}

/// No past epoch's message secrets are kept (`max_past_epochs` 0): only commits travel as MLS messages, each of the
/// epoch it applies to, and the content has its own keys (`keys.rs`). The storage forgets them at each epoch.
pub(crate) fn join_config() -> MlsGroupJoinConfig {
    MlsGroupJoinConfig::builder()
        .wire_format_policy(MIXED_CIPHERTEXT_WIRE_FORMAT_POLICY)
        .use_ratchet_tree_extension(true)
        .max_past_epochs(0)
        .build()
}

pub(crate) fn random_nonce(rand: &impl OpenMlsRand) -> Result<[u8; 24], Error> {
    rand.random_array().map_err(|_| Error::Random)
}

pub(crate) fn encode(message: &MlsMessageOut) -> Result<Vec<u8>, Error> {
    message.tls_serialize_detached().map_err(mls)
}

/// The leaves of a group, each with its signature key.
fn leaves_of(group: &MlsGroup) -> Result<Vec<(Identity, Vec<u8>)>, Error> {
    group
        .members()
        .map(|m| Ok((Identity::from_credential(&m.credential)?, m.signature_key)))
        .collect()
}

pub(crate) fn decode(bytes: &[u8]) -> Result<MlsMessageIn, Error> {
    MlsMessageIn::tls_deserialize_exact(bytes).map_err(mls)
}

pub struct TeamDevice<P: OpenMlsProvider = OpenMlsRustCrypto> {
    pub(crate) provider: P,
    pub(crate) signer: SignatureKeyPair,
    pub(crate) identity: Identity,
    pub(crate) group: Option<MlsGroup>,
    pub(crate) records: BTreeMap<u64, EpochRecord>,
    pub(crate) checkpoint: Option<Checkpoint>,
    pub(crate) invitations: BTreeMap<[u8; 16], Invitation>,
    joining: Option<InviteLink>,
    /// The code of this device's join request, while it waits (SR2-08).
    join_code: Option<AdmissionCode>,
    /// The request by the team code it waits on (MT-6).
    arriving: Option<Arriving>,
    removed: bool,
    pub(crate) pending: Option<PendingCommit>,
    /// The commits of this epoch sent then given up (`sent.rs`).
    pub(crate) aside: Vec<SetAside>,
    /// The MLS groups of the projects kept to some members (`project.rs`).
    pub(crate) projects: BTreeMap<ProjectId, crate::project::ProjectGroup>,
    /// The anchors this device holds, by their public half (`anchor.rs`).
    anchors: BTreeMap<Vec<u8>, Anchor>,
}

impl TeamDevice<OpenMlsRustCrypto> {
    /// A new device of `member`, in memory, its signature key made here (in the client: kept in the keychain, never
    /// exported).
    pub fn new(member: MemberId) -> Result<Self, Error> {
        let provider = OpenMlsRustCrypto::default();
        let signer = SignatureKeyPair::new(CIPHERSUITE.signature_algorithm()).map_err(mls)?;
        let device = DeviceId::random(provider.rand())?;
        Ok(Self::with_identity(
            provider,
            signer,
            Identity {
                member,
                device,
                kind: DeviceKind::Device,
            },
        ))
    }

    /// [`TeamDevice::recover_with`], in memory.
    pub fn recover(
        words: &str,
        team_words: &str,
        wrap: &RecoveryWrap,
        group_id: &[u8],
    ) -> Result<(Self, Publication), Error> {
        Self::recover_with(
            OpenMlsRustCrypto::default(),
            words,
            team_words,
            wrap,
            group_id,
        )
    }
}

/// An invitation as a device started again keeps it. One made before the links became the app's (SR2-08) is expired
/// at once: its `https://` link may have opened the server's page, which reads the secret. It lets no one in, and
/// is listed so (`stage_admit` refuses it besides).
pub(crate) fn kept_invitation(mut invitation: Invitation) -> Invitation {
    if !invitation.app_link {
        invitation.expires_at = 0;
    }
    invitation
}

impl<P: OpenMlsProvider> TeamDevice<P> {
    /// A device on `provider`, its keys and identity given (the client reads them from the keychain).
    pub fn with_identity(provider: P, signer: SignatureKeyPair, identity: Identity) -> Self {
        Self {
            provider,
            signer,
            identity,
            group: None,
            records: BTreeMap::new(),
            checkpoint: None,
            invitations: BTreeMap::new(),
            joining: None,
            join_code: None,
            arriving: None,
            removed: false,
            pending: None,
            aside: Vec::new(),
            projects: BTreeMap::new(),
            anchors: BTreeMap::new(),
        }
    }

    /// A device started again: its group loaded from the provider's storage, its records and state given back. Its
    /// checkpoint is that of the group's epoch; the caller compares it to the one kept apart
    /// ([`Self::check_restored`]).
    pub fn restore(
        provider: P,
        signer: SignatureKeyPair,
        identity: Identity,
        state: SavedState,
        records: Vec<EpochRecord>,
    ) -> Result<Self, Error> {
        let mut device = Self::with_identity(provider, signer, identity);
        device.records = records.into_iter().map(|r| (r.epoch, r)).collect();
        device.invitations = state
            .invitations
            .iter()
            .map(|i| (i.id, kept_invitation(i.clone())))
            .collect();
        device.joining = match &state.joining {
            Some(url) => Some(InviteLink::parse_kept(url)?),
            None => None,
        };
        device.join_code = state.join_code.map(AdmissionCode);
        device.arriving = state.arriving.clone();
        device.removed = state.removed;
        device.pending = state.pending.clone();
        device.aside = state.aside.clone();
        if let Some(id) = &state.group_id {
            let group = MlsGroup::load(device.provider.storage(), &GroupId::from_slice(id))
                .map_err(mls)?
                .ok_or_else(|| Error::Mls("the saved group is not in the storage".into()))?;
            let epoch = group.epoch().as_u64();
            let record = device
                .records
                .get(&epoch)
                .ok_or(Error::UnknownEpoch(epoch))?;
            device.checkpoint = Some(Checkpoint {
                epoch,
                head: record.head,
            });
            device.group = Some(group);
        }
        device.load_projects(&state.projects)?;
        for saved in &state.anchors {
            device.keep_anchor(Anchor::from_seed(saved.0));
        }
        Ok(device)
    }

    /// What to keep beside the group and the records, to [`Self::restore`] the device.
    pub fn saved_state(&self) -> SavedState {
        SavedState {
            group_id: self
                .group
                .as_ref()
                .map(|g| g.group_id().as_slice().to_vec()),
            invitations: self.invitations.values().cloned().collect(),
            joining: self.joining.as_ref().map(InviteLink::to_url),
            join_code: self.join_code.map(|c| c.0),
            arriving: self.arriving.clone(),
            removed: self.removed,
            pending: self.pending.clone(),
            aside: self.aside.clone(),
            projects: self.saved_projects(),
            anchors: self
                .anchors
                .values()
                .map(|a| SavedAnchor(*a.seed()))
                .collect(),
        }
    }

    pub fn provider(&self) -> &P {
        &self.provider
    }

    pub fn identity(&self) -> Identity {
        self.identity
    }

    pub fn signature_key(&self) -> Vec<u8> {
        self.signer.to_public_vec()
    }

    pub fn crypto(&self) -> &impl openmls_traits::crypto::OpenMlsCrypto {
        self.provider.crypto()
    }

    pub(crate) fn credential_with_key(&self) -> CredentialWithKey {
        CredentialWithKey {
            credential: self.identity.credential(),
            signature_key: self.signer.public().into(),
        }
    }

    pub(crate) fn group(&self) -> Result<&MlsGroup, Error> {
        if self.removed {
            return Err(Error::NotInTeam);
        }
        self.group.as_ref().ok_or(Error::NotInTeam)
    }

    pub fn group_id(&self) -> Result<Vec<u8>, Error> {
        Ok(self.group()?.group_id().as_slice().to_vec())
    }

    pub fn epoch(&self) -> Result<u64, Error> {
        Ok(self.group()?.epoch().as_u64())
    }

    pub fn roster(&self) -> Result<Roster, Error> {
        Roster::from_extensions(self.group()?.extensions())
    }

    pub fn fingerprint(&self) -> Result<TeamFingerprint, Error> {
        Ok(TeamFingerprint::of(
            &self.group_id()?,
            &self.roster()?.genesis,
        ))
    }

    /// The leaves of the current epoch: who is in the team, device by device (the verified journal of the members).
    pub fn leaves(&self) -> Result<Vec<Identity>, Error> {
        self.group()?
            .members()
            .map(|m| Identity::from_credential(&m.credential))
            .collect()
    }

    /// The escrow key, when the team has one: the client shows it to every member, always
    /// ("This team has an escrow key: the organisation can read its content").
    pub fn escrow(&self) -> Result<Option<EscrowPublic>, Error> {
        Ok(self.roster()?.escrow)
    }

    pub fn is_admin(&self) -> Result<bool, Error> {
        let roster = self.roster()?;
        Ok(match self.identity.kind {
            DeviceKind::Recovery => {
                self.signer.public() == roster.recovery.signature_key.as_slice()
            }
            DeviceKind::Device => roster.role(&self.identity.member) == Some(Role::Admin),
        })
    }

    /// What this device's commits say they are (SR2-02): an administrator's change, or, from a member, a change of
    /// their own devices only. The client tells the server the same in clear (a member's commit is refused without it).
    pub fn commit_scope(&self) -> Result<CommitScope, Error> {
        Ok(if self.is_admin()? {
            CommitScope::Admin
        } else {
            CommitScope::Own
        })
    }

    /// Declares null the commit `digest` (the SHA-256 of its bytes) that the server numbered `seq` at `epoch` of the
    /// team's group (`project` None) or of a project's own group: signed by this device's leaf, for the other devices
    /// to check that an administrator of the epoch said so (`void.rs`).
    pub fn sign_void(
        &self,
        project: Option<&ProjectId>,
        epoch: u64,
        seq: u64,
        digest: [u8; 32],
    ) -> Result<Void, Error> {
        let group_id = match project {
            None => self.group_id()?,
            Some(p) => crate::project::project_group_id(&self.group_id()?, p),
        };
        Void::sign(
            &group_id,
            epoch,
            seq,
            digest,
            self.signer.to_public_vec(),
            |bytes| self.signer.sign(bytes).map_err(mls),
        )
    }

    /// The team's card (MT-5), signed by this device's leaf and sealed under the code's card key (`TeamCard::seal`).
    /// Only an administrator's device makes one: the newcomer checks that its leaf goes back to the founder
    /// ([`Self::card_origin`]), and is an administrator's of the group it enters.
    pub fn seal_card(
        &self,
        card: &crate::teamcode::TeamCard,
        keys: &crate::teamcode::CodeKeys,
    ) -> Result<Vec<u8>, Error> {
        if !self.is_admin()? {
            return Err(Error::NotAdmin);
        }
        card.seal_random(
            self.provider.rand(),
            keys,
            self.signer.to_public_vec(),
            |bytes| self.signer.sign(bytes).map_err(mls),
        )
    }

    /// What proves this device as the author of a card: its lineage from the founder, in the team's chain (ESC-907).
    pub fn card_origin(&self) -> Result<Origin, Error> {
        self.require_admin()?;
        let roster = self.roster()?;
        let chain = roster.chain.as_ref().ok_or(Error::NoChain)?;
        chain.origin(&self.group_id()?, &roster.genesis, self.signer.public())
    }

    /// This administrator's word on the certificate of the team's server (`servercert.rs`), signed by its leaf.
    pub fn sign_server_cert(
        &self,
        server: [u8; 16],
        fingerprint: [u8; 32],
        at: u64,
    ) -> Result<crate::ServerCert, Error> {
        if !self.is_admin()? {
            return Err(Error::NotAdmin);
        }
        crate::ServerCert::sign(
            &self.group_id()?,
            server,
            fingerprint,
            at,
            self.signer.to_public_vec(),
            |bytes| self.signer.sign(bytes).map_err(mls),
        )
    }

    /// Whether an administrator of the team, as this device knows it now, signed `cert` for this team.
    pub fn server_cert_holds(&self, cert: &crate::ServerCert) -> Result<bool, Error> {
        let roster = self.roster()?;
        let Some(record) = self.records.get(&self.epoch()?) else {
            return Ok(false);
        };
        let admin = record
            .members
            .iter()
            .filter(|m| m.signature_key == cert.author)
            .filter_map(|m| Identity::from_bytes(&m.identity).ok())
            .any(|who| roster.role(&who.member) == Some(crate::Role::Admin));
        Ok(admin && cert.verify(&self.group_id()?).is_ok())
    }

    /// Who signed a void: its signature good for the team's group (`project` None) or the project's, by a leaf of the
    /// epoch it names as this device holds it. None when this device does not hold that epoch (before it joined) or no
    /// leaf of it has the key; [`Error::BadSignature`] for a signature that does not hold. Whether that leaf was an
    /// administrator's is the caller's to say (the roster of that epoch).
    pub fn void_signer(
        &self,
        project: Option<&ProjectId>,
        void: &Void,
    ) -> Result<Option<Identity>, Error> {
        let (group_id, record) = match project {
            None => (self.group_id()?, self.records.get(&void.epoch)),
            Some(p) => (
                crate::project::project_group_id(&self.group_id()?, p),
                self.project_record(p, void.epoch),
            ),
        };
        let Some(record) = record else {
            return Ok(None);
        };
        let Some(member) = record
            .members
            .iter()
            .find(|m| m.signature_key == void.author)
        else {
            return Ok(None);
        };
        void.verify(&group_id)?;
        Ok(Identity::from_bytes(&member.identity).ok())
    }

    pub fn checkpoint(&self) -> Option<Checkpoint> {
        self.checkpoint
    }

    /// The epochs whose record this device holds.
    pub fn known_epochs(&self) -> Vec<u64> {
        self.records.keys().copied().collect()
    }

    /// The record of an epoch (for the tests, the vectors and the audit: in the client it never leaves the device).
    pub fn record(&self, epoch: u64) -> Option<&EpochRecord> {
        self.records.get(&epoch)
    }

    /// Every record this device holds, oldest first (the client keeps each in its encrypted storage).
    pub fn records(&self) -> impl Iterator<Item = &EpochRecord> {
        self.records.values()
    }

    /// The commit this device staged and waits on, if any.
    pub fn pending(&self) -> Option<&PendingCommit> {
        self.pending.as_ref()
    }

    // === The team's birth ===

    /// Creates the team: the group (epoch 0) with this device as its only leaf, the owner an administrator, the
    /// recovery key made and its words to show once, the escrow key when the organisation asks for it.
    pub fn create_team(
        &mut self,
        created_at: u64,
        escrow: Option<EscrowTeamHalf>,
    ) -> Result<(RecoveryKey, Publication), Error> {
        let recovery = RecoveryKey::generate(self.provider.rand())?;
        self.keep_anchor(recovery.anchor());
        let escrow = escrow.map(|half| {
            self.keep_anchor(half.anchor);
            half.public
        });
        let mut roster = Roster {
            genesis: Genesis {
                owner: self.identity.member,
                owner_key: self.signer.to_public_vec(),
                created_at,
            },
            members: [(self.identity.member, Role::Admin)].into_iter().collect(),
            recovery: recovery.public(self.provider.crypto())?,
            escrow,
            chain: Some(AdminChain::default()),
        };
        let group_id: [u8; 32] = self
            .provider
            .rand()
            .random_array()
            .map_err(|_| Error::Random)?;
        // The founder's first signature: the recovery key is an administrator.
        let own = [(self.identity, self.signer.to_public_vec())];
        self.sign_chain(&group_id, 0, &mut roster, &own)?;
        let record = self.begin_group(&group_id, &roster)?;
        let (recovery_wrap, escrow_wrap) = self.wraps(&record)?;
        Ok((
            recovery,
            Publication {
                recovery: recovery_wrap,
                escrow: escrow_wrap,
                ..Default::default()
            },
        ))
    }

    /// An MLS group at its epoch 0, this device its only leaf.
    pub(crate) fn begin_group(
        &mut self,
        group_id: &[u8],
        roster: &Roster,
    ) -> Result<EpochRecord, Error> {
        let group = MlsGroup::builder()
            .with_group_id(GroupId::from_slice(group_id))
            .ciphersuite(CIPHERSUITE)
            .with_wire_format_policy(MIXED_CIPHERTEXT_WIRE_FORMAT_POLICY)
            .use_ratchet_tree_extension(true)
            .max_past_epochs(0)
            .with_group_context_extensions(roster.to_extensions()?)
            .with_capabilities(capabilities())
            .build(&self.provider, &self.signer, self.credential_with_key())
            .map_err(mls)?;
        self.group = Some(group);
        self.enter_epoch()
    }

    /// Records the group's current epoch, and moves the checkpoint.
    fn enter_epoch(&mut self) -> Result<EpochRecord, Error> {
        let group = self.group()?;
        let crypto = self.provider.crypto();
        let epoch = group.epoch().as_u64();
        let group_id = group.group_id().as_slice().to_vec();
        let export = |label: &str| -> Result<[u8; 32], Error> {
            let bytes = group
                .export_secret(crypto, label, &group_id, 32)
                .map_err(mls)?;
            bytes
                .try_into()
                .map_err(|_| Error::Encoding("export length".into()))
        };
        let record = EpochRecord {
            epoch,
            content_secret: export(CONTENT_LABEL)?,
            history_key: export(HISTORY_LABEL)?,
            head: head(&group_id, epoch, group.epoch_authenticator().as_slice()),
            members: group
                .members()
                .map(|m| EpochMember {
                    identity: crate::identity::Identity::from_credential(&m.credential)
                        .map(|i| i.to_bytes())
                        .unwrap_or_default(),
                    signature_key: m.signature_key,
                })
                .collect(),
        };
        // The commits given up were of the epoch before: none can be taken any more.
        self.aside.clear();
        self.records.insert(epoch, record.clone());
        self.checkpoint = Some(Checkpoint {
            epoch,
            head: record.head,
        });
        Ok(record)
    }

    /// The recovery wrap of an epoch, and the escrow wrap when the roster has an escrow key: made by an
    /// administrator's device that holds the roster's anchors (SR2-09), none otherwise (a member's commit leaves the
    /// wraps of its epoch to an administrator, [`Self::current_wraps`]).
    fn wraps(
        &self,
        record: &EpochRecord,
    ) -> Result<(Option<RecoveryWrap>, Option<EscrowWrap>), Error> {
        if !self.is_admin()? {
            return Ok((None, None));
        }
        let group = self.group()?;
        let roster = self.roster()?;
        let crypto = self.provider.crypto();
        let group_id = group.group_id().as_slice();
        let team = TeamFingerprint::of(group_id, &roster.genesis);
        let escrow_anchor = roster
            .escrow
            .as_ref()
            .and_then(|e| self.anchor_of(&e.anchor_key));
        let recovery = match self.anchor_of(&roster.recovery.anchor_key) {
            Some(anchor) => {
                let group_info = encode(
                    &group
                        .export_group_info(crypto, &self.signer, true)
                        .map_err(mls)?,
                )?;
                let by = WrapAuthor {
                    group_id,
                    team,
                    leaf: &self.signer,
                    anchor,
                };
                Some(RecoveryWrap::seal(
                    crypto,
                    &roster.recovery,
                    &by,
                    record,
                    group_info,
                    escrow_anchor,
                )?)
            }
            None => None,
        };
        let escrow = match (&roster.escrow, escrow_anchor) {
            (Some(escrow), Some(anchor)) => {
                let by = WrapAuthor {
                    group_id,
                    team,
                    leaf: &self.signer,
                    anchor,
                };
                Some(EscrowWrap::seal(crypto, escrow, &by, record, &roster)?)
            }
            _ => None,
        };
        Ok((recovery, escrow))
    }

    /// The wraps of the current epoch, for an administrator's device to write them when the commit that made the
    /// epoch did not (a member's).
    pub fn current_wraps(&self) -> Result<Publication, Error> {
        let record = self.current_record()?.clone();
        let (recovery, escrow) = self.wraps(&record)?;
        Ok(Publication {
            recovery,
            escrow,
            ..Default::default()
        })
    }

    fn anchor_of(&self, public: &[u8]) -> Option<&Anchor> {
        if public.is_empty() {
            return None;
        }
        self.anchors.get(public)
    }

    /// Keeps an anchor (made here, or given by a grant): only the ones the roster names sign anything.
    pub fn keep_anchor(&mut self, anchor: Anchor) {
        if self.anchors.len() >= MAX_ANCHORS {
            if let Ok(roster) = self.roster() {
                let current: BTreeSet<Vec<u8>> = std::iter::once(roster.recovery.anchor_key)
                    .chain(roster.escrow.map(|e| e.anchor_key))
                    .collect();
                self.anchors.retain(|k, _| current.contains(k));
            }
        }
        self.anchors.insert(anchor.public(), anchor);
    }

    /// Whether this device holds the anchor of this public half.
    pub fn holds_anchor(&self, public: &[u8]) -> bool {
        self.anchor_of(public).is_some()
    }

    /// Whether a recovery wrap read in the stream is signed by the anchor of the current roster, for this team.
    pub fn recovery_wrap_is_anchored(&self, wrap: &RecoveryWrap) -> Result<bool, Error> {
        let roster = self.roster()?;
        let group_id = self.group_id()?;
        let team = TeamFingerprint::of(&group_id, &roster.genesis);
        Ok(wrap.is_anchored(&group_id, &team, &roster.recovery.anchor_key))
    }

    /// Whether an escrow wrap read in the stream is signed by the escrow anchor of the current roster.
    pub fn escrow_wrap_is_anchored(&self, wrap: &EscrowWrap) -> Result<bool, Error> {
        let roster = self.roster()?;
        let Some(escrow) = &roster.escrow else {
            return Ok(false);
        };
        let group_id = self.group_id()?;
        let team = TeamFingerprint::of(&group_id, &roster.genesis);
        Ok(wrap.is_anchored(&group_id, &team, &escrow.anchor_key))
    }

    /// The anchors of the current roster this device holds, sealed for each administrator's device of the group
    /// that `given` (device, anchor's public half) does not name yet. A member's device gives none.
    pub fn anchor_grants(
        &self,
        given: &BTreeSet<([u8; 16], Vec<u8>)>,
    ) -> Result<Vec<AnchorGrant>, Error> {
        if !self.is_admin()? {
            return Ok(Vec::new());
        }
        let roster = self.roster()?;
        let group = self.group()?;
        let group_id = group.group_id().as_slice();
        let anchors: Vec<&Anchor> = std::iter::once(roster.recovery.anchor_key.as_slice())
            .chain(roster.escrow.as_ref().map(|e| e.anchor_key.as_slice()))
            .filter_map(|k| self.anchor_of(k))
            .collect();
        let mut grants = Vec::new();
        for m in group.members() {
            let Ok(identity) = Identity::from_credential(&m.credential) else {
                continue;
            };
            if identity == self.identity
                || identity.kind != DeviceKind::Device
                || roster.role(&identity.member) != Some(Role::Admin)
            {
                continue;
            }
            for anchor in &anchors {
                if given.contains(&(identity.device.0, anchor.public())) {
                    continue;
                }
                grants.push(AnchorGrant::seal(
                    self.provider.crypto(),
                    group_id,
                    identity.device,
                    &m.signature_key,
                    anchor,
                )?);
            }
        }
        Ok(grants)
    }

    /// Takes a grant for this device: `leaf_seed` is the seed of this device's leaf key (the client's keychain
    /// holds it). True when it gave an anchor this device did not hold.
    pub fn take_anchor(
        &mut self,
        grant: &AnchorGrant,
        leaf_seed: &[u8; 32],
    ) -> Result<bool, Error> {
        if grant.device != self.identity.device.0 || self.holds_anchor(&grant.anchor) {
            return Ok(false);
        }
        let own = ed25519_dalek::SigningKey::from_bytes(leaf_seed)
            .verifying_key()
            .to_bytes();
        if own.as_slice() != self.signer.public() {
            return Err(Error::BadSignature);
        }
        let anchor = grant.open(self.provider.crypto(), &self.group_id()?, leaf_seed)?;
        self.keep_anchor(anchor);
        Ok(true)
    }

    // === Commits ===

    /// Stages a change: builds its commit, checks it against the rules as every other device will, and keeps it
    /// pending. The publication holds the commit only; the rest comes with [`Self::confirm_pending`], once the
    /// server has taken the commit.
    pub fn stage(&mut self, change: &Change) -> Result<Publication, Error> {
        if self.pending.is_some() {
            return Err(Error::Mls(
                "a commit of this device is pending: confirm or abandon it first".into(),
            ));
        }
        match change {
            Change::RemoveMember(member) => {
                self.require_admin()?;
                let mut roster = self.roster()?;
                roster.members.remove(member);
                let leaves =
                    self.leaves_where(|i| i.member == *member && i.kind == DeviceKind::Device)?;
                self.stage_commit(Vec::new(), leaves, Some(roster), None)
            }
            Change::RemoveDevice(device) => {
                let leaves = self.leaves_where(|i| i.device == *device)?;
                if leaves.is_empty() {
                    return Err(Error::Policy("no such device in the team".into()));
                }
                self.stage_commit(Vec::new(), leaves, None, None)
            }
            Change::Rotate => self.stage_commit(Vec::new(), Vec::new(), None, None),
            Change::SetRole(member, role) => {
                self.require_admin()?;
                let old = self.roster()?;
                let mut roster = old.clone();
                if roster.members.insert(*member, *role).is_none() {
                    return Err(Error::Policy("no such member".into()));
                }
                // A machine of the team stays one, a person stays one (OE-1): refused here before every device does.
                check_roles(&old, &roster)?;
                // The team keeps an administrator (TU-2): the last one does not leave the role.
                if old.admins() > 0 && roster.admins() == 0 {
                    return Err(Error::LastAdmin);
                }
                self.stage_commit(Vec::new(), Vec::new(), Some(roster), None)
            }
            Change::SetEscrow(escrow) => {
                self.require_admin()?;
                let mut roster = self.roster()?;
                roster.escrow = escrow.clone();
                self.stage_commit(Vec::new(), Vec::new(), Some(roster), None)
            }
            Change::ReplaceRecovery(recovery) => {
                self.require_admin()?;
                let mut roster = self.roster()?;
                roster.recovery = recovery.clone();
                let own = self.identity;
                let leaves = self.leaves_where(|i| i.kind == DeviceKind::Recovery && *i != own)?;
                self.stage_commit(Vec::new(), leaves, Some(roster), None)
            }
            Change::Admit(request, words, now) => self.stage_admit(request, words, *now),
            Change::AdmitByCode(admission) => self.stage_admit_by_code(admission),
        }
    }

    /// Whether a change has nothing left to do in the current epoch (another commit did it): the device does not
    /// stage it again after losing its epoch.
    pub fn is_done(&self, change: &Change) -> Result<bool, Error> {
        let roster = self.roster()?;
        Ok(match change {
            Change::RemoveMember(member) => {
                !roster.members.contains_key(member)
                    && self
                        .leaves_where(|i| i.member == *member && i.kind == DeviceKind::Device)?
                        .is_empty()
            }
            Change::RemoveDevice(device) => self.leaves_where(|i| i.device == *device)?.is_empty(),
            Change::Rotate | Change::Admit(..) => false,
            // Another administrator let the same request in: its member is there.
            Change::AdmitByCode(admission) => {
                let joiner = self.read_key_package(&admission.request.key_package)?.1;
                roster.members.contains_key(&joiner.member)
            }
            Change::SetRole(member, role) => roster.role(member) == Some(*role),
            Change::SetEscrow(escrow) => roster.escrow == *escrow,
            Change::ReplaceRecovery(recovery) => roster.recovery == *recovery,
        })
    }

    /// Signs, in the chain of `roster`, what changes of its administrators once the group has `leaves` (ESC-907): each
    /// device that becomes an administrator's and each key that stops being one. A team made before has no chain, and
    /// gets none.
    fn sign_chain(
        &self,
        group_id: &[u8],
        epoch: u64,
        roster: &mut Roster,
        leaves: &[(Identity, Vec<u8>)],
    ) -> Result<(), Error> {
        let Some(mut chain) = roster.chain.take() else {
            return Ok(());
        };
        let team = TeamFingerprint::of(group_id, &roster.genesis);
        let now = chain.in_place(&team, &roster.genesis, chain.links().len())?;
        let wanted = administrators(roster, leaves.iter().map(|(who, key)| (*who, &key[..])))?;
        let by = key32(self.signer.public())?;
        let whose = |holder: &Holder| match holder {
            Holder::Device(member) => (LinkKind::Device, *member),
            Holder::Recovery => (LinkKind::Recovery, MemberId([0; 16])),
        };
        let named = wanted
            .iter()
            .filter(|(key, _)| !now.contains_key(*key))
            .map(|(key, holder)| {
                let (kind, member) = whose(holder);
                (kind, member, *key)
            });
        let mut ended: Vec<_> = now
            .iter()
            .filter(|(key, _)| !wanted.contains_key(*key))
            .map(|(key, holder)| (LinkKind::End, whose(holder).1, *key))
            .collect();
        // An administrator who leaves the role signs their own end last.
        ended.sort_by_key(|(_, _, key)| *key == by);
        for link in named.chain(ended) {
            chain.push(&team, link, epoch, by, |bytes| {
                self.signer.sign(bytes).map_err(mls)
            })?;
        }
        roster.chain = Some(chain);
        Ok(())
    }

    /// The roster a commit leaves: `roster`, or the current one, its chain signed for the leaves after the commit. None
    /// when nothing of it changes.
    fn roster_after(
        &self,
        adds: &[KeyPackage],
        removals: &[LeafNodeIndex],
        roster: Option<Roster>,
    ) -> Result<Option<Roster>, Error> {
        if !self.is_admin()? {
            return Ok(roster);
        }
        let group = self.group()?;
        let mut leaves = Vec::new();
        for m in group.members() {
            if !removals.contains(&m.index) {
                leaves.push((Identity::from_credential(&m.credential)?, m.signature_key));
            }
        }
        for kp in adds {
            let node = kp.leaf_node();
            leaves.push((
                Identity::from_credential(node.credential())?,
                node.signature_key().as_slice().to_vec(),
            ));
        }
        let old = self.roster()?;
        let mut new = roster.clone().unwrap_or_else(|| old.clone());
        let epoch = group.epoch().as_u64();
        self.sign_chain(group.group_id().as_slice(), epoch, &mut new, &leaves)?;
        Ok(match roster {
            None if new == old => None,
            _ => Some(new),
        })
    }

    fn stage_commit(
        &mut self,
        adds: Vec<KeyPackage>,
        removals: Vec<LeafNodeIndex>,
        roster: Option<Roster>,
        invitation: Option<([u8; 16], [u8; 32])>,
    ) -> Result<Publication, Error> {
        self.current_record()?;
        let scope = self.commit_scope()?;
        let roster = self.roster_after(&adds, &removals, roster)?;
        let provider = &self.provider;
        let group = self.group.as_mut().ok_or(Error::NotInTeam)?;
        let from_epoch = group.epoch().as_u64();
        group.set_aad(scope.team_aad());
        let mut builder = group
            .commit_builder()
            .force_self_update(true)
            .propose_adds(adds)
            .propose_removals(removals);
        if let Some(roster) = roster {
            builder = builder
                .propose_group_context_extensions(roster.to_extensions()?)
                .map_err(mls)?;
        }
        let bundle = builder
            .load_psks(provider.storage())
            .map_err(mls)?
            .build(provider.rand(), provider.crypto(), &self.signer, |_| true)
            .map_err(mls)?
            .stage_commit(provider)
            .map_err(mls)?;
        let checked = {
            let staged = group
                .pending_commit()
                .ok_or_else(|| Error::Mls("no pending commit".into()))?;
            check_commit(
                group,
                &Sender::Member(group.own_leaf_index()),
                staged,
                scope,
            )
        };
        if let Err(e) = checked {
            group
                .clear_pending_commit(provider.storage())
                .map_err(mls)?;
            return Err(e);
        }
        let commit = encode(bundle.commit())?;
        let welcome = match bundle.to_welcome_msg() {
            Some(w) => Some(encode(&w)?),
            None => None,
        };
        self.pending = Some(PendingCommit {
            from_epoch,
            commit: commit.clone(),
            welcome,
            invitation_id: invitation.map(|(id, _)| id),
            invitation_secret: invitation.map(|(_, s)| s),
            welcome_sent: false,
            own: Some(scope == CommitScope::Own),
        });
        Ok(Publication {
            commit: Some((from_epoch, commit)),
            ..Default::default()
        })
    }

    /// The server took the pending commit: merges it, records the new epoch, and says the rest to publish (the
    /// history link, the recovery and escrow wraps, the Welcome of an admission).
    pub fn confirm_pending(&mut self) -> Result<Publication, Error> {
        let pending = self
            .pending
            .clone()
            .ok_or_else(|| Error::Mls("no pending commit".into()))?;
        let previous = self
            .records
            .get(&pending.from_epoch)
            .cloned()
            .ok_or(Error::UnknownEpoch(pending.from_epoch))?;
        let group = self.group.as_mut().ok_or(Error::NotInTeam)?;
        if group.epoch().as_u64() != pending.from_epoch || group.pending_commit().is_none() {
            return Err(Error::Mls(
                "the pending commit is no longer in the group".into(),
            ));
        }
        group.merge_pending_commit(&self.provider).map_err(mls)?;
        self.pending = None;

        let record = self.enter_epoch()?;
        let history = HistoryLink::make(
            &self.group_id()?,
            &record,
            &previous,
            random_nonce(self.provider.rand())?,
        )?;
        let (recovery, escrow) = self.wraps(&record)?;
        let welcome = match (
            pending.welcome.as_ref(),
            pending.invitation_id,
            pending.invitation_secret.as_ref(),
        ) {
            (Some(welcome), Some(id), Some(secret)) if !pending.welcome_sent => {
                let group = self.group()?;
                let confirmation = welcome_confirmation(
                    secret,
                    group.group_id().as_slice(),
                    group.epoch().as_u64(),
                    group.epoch_authenticator().as_slice(),
                );
                Some((
                    id,
                    WelcomeDelivery {
                        welcome: welcome.clone(),
                        confirmation,
                    },
                ))
            }
            _ => None,
        };
        Ok(Publication {
            commit: None,
            welcome,
            history: Some(history),
            recovery,
            escrow,
        })
    }

    /// Drops the pending commit, one that never went to the server, and gives the invitation it used back. One that was
    /// sent is given up by [`Self::set_aside_pending`], which keeps what it takes to follow it.
    pub fn abandon_pending(&mut self) -> Result<(), Error> {
        let Some(pending) = self.pending.take() else {
            return Ok(());
        };
        if let Some(id) = pending.invitation_id {
            if let Some(inv) = self.invitations.get_mut(&id) {
                inv.used = false;
            }
        }
        if let Some(group) = self.group.as_mut() {
            group
                .clear_pending_commit(self.provider.storage())
                .map_err(mls)?;
        }
        Ok(())
    }

    /// Stages, then merges at once: for a server in memory that takes every commit in turn (`relay.rs`).
    fn commit_now(&mut self, change: Change) -> Result<Publication, Error> {
        let staged = self.stage(&change)?;
        let rest = self.confirm_pending()?;
        Ok(staged.join(rest))
    }

    pub(crate) fn current_record(&self) -> Result<&EpochRecord, Error> {
        let epoch = self.epoch()?;
        self.records.get(&epoch).ok_or(Error::UnknownEpoch(epoch))
    }

    pub(crate) fn require_admin(&self) -> Result<(), Error> {
        if self.is_admin()? {
            Ok(())
        } else {
            Err(Error::NotAdmin)
        }
    }

    fn leaves_where(&self, keep: impl Fn(&Identity) -> bool) -> Result<Vec<LeafNodeIndex>, Error> {
        Ok(self
            .group()?
            .members()
            .filter(|m| Identity::from_credential(&m.credential).is_ok_and(|i| keep(&i)))
            .map(|m| m.index)
            .collect())
    }

    /// Removes a member: all their devices, and their entry in the roster, in one commit. A new epoch starts that
    /// the member does not have (C8-A: the history is not encrypted again).
    pub fn remove_member(&mut self, member: MemberId) -> Result<Publication, Error> {
        self.commit_now(Change::RemoveMember(member))
    }

    /// Revokes a device (a stolen one): by its member, or by an administrator.
    pub fn remove_device(&mut self, device: DeviceId) -> Result<Publication, Error> {
        self.commit_now(Change::RemoveDevice(device))
    }

    /// "Change the team's keys": an empty commit with a path, after an incident.
    pub fn rotate(&mut self) -> Result<Publication, Error> {
        self.commit_now(Change::Rotate)
    }

    pub fn set_role(&mut self, member: MemberId, role: Role) -> Result<Publication, Error> {
        self.commit_now(Change::SetRole(member, role))
    }

    /// Sets or clears the organisation's escrow key. Every member sees it.
    pub fn set_escrow(&mut self, escrow: Option<EscrowTeamHalf>) -> Result<Publication, Error> {
        let escrow = escrow.map(|half| {
            self.keep_anchor(half.anchor);
            half.public
        });
        self.commit_now(Change::SetEscrow(escrow))
    }

    /// Puts a new recovery key in place of the old one (after a recovery, or when the words may have leaked), and
    /// removes the old recovery leaf if it is in the group.
    pub fn replace_recovery(&mut self, recovery: &RecoveryKey) -> Result<Publication, Error> {
        self.keep_anchor(recovery.anchor());
        self.commit_now(Change::ReplaceRecovery(
            recovery.public(self.provider.crypto())?,
        ))
    }

    /// Processes a commit of the server's log: MLS checks it, then the team's rules (`policy.rs`), then it is merged.
    pub fn process_commit(&mut self, bytes: &[u8]) -> Result<Processed, Error> {
        if self.pending.is_some() {
            return Err(Error::Mls(
                "a commit of this device is pending: confirm or abandon it first".into(),
            ));
        }
        let message = decode(bytes)?.try_into_protocol_message().map_err(mls)?;
        let current = self.epoch()?;
        let epoch = message.epoch().as_u64();
        if epoch < current {
            return Err(Error::Stale { epoch, current });
        }
        let provider = &self.provider;
        let group = self.group.as_mut().ok_or(Error::NotInTeam)?;
        let processed = group.process_message(provider, message).map_err(mls)?;
        let sender = processed.sender().clone();
        let scope = CommitScope::of_team_aad(processed.aad())?;
        let staged = match processed.into_content() {
            ProcessedMessageContent::StagedCommitMessage(staged) => *staged,
            _ => {
                return Err(Error::Policy(
                    "only commits travel in the team's log".into(),
                ))
            }
        };
        check_commit(group, &sender, &staged, scope)?;
        let removed = staged.self_removed();
        group.merge_staged_commit(provider, staged).map_err(mls)?;
        if removed {
            self.removed = true;
            self.aside.clear();
            return Ok(Processed::Removed);
        }
        Ok(Processed::Epoch(self.enter_epoch()?.epoch))
    }

    /// Processes the server's commits from this device's epoch on.
    pub fn sync(&mut self, commits: &[Vec<u8>]) -> Result<(), Error> {
        let from = self.epoch()? as usize;
        for commit in commits.iter().skip(from) {
            if self.process_commit(commit)? == Processed::Removed {
                break;
            }
        }
        Ok(())
    }

    pub fn is_removed(&self) -> bool {
        self.removed
    }

    // === Invitations ===

    /// Makes an invitation and its link. A new member needs an administrator; another device of one's own, oneself.
    pub fn invite(
        &mut self,
        purpose: Purpose,
        now: u64,
        lifetime: u64,
        server: &str,
    ) -> Result<InviteLink, Error> {
        match &purpose {
            Purpose::NewMember(_) => self.require_admin()?,
            Purpose::OwnDevice(member) if *member == self.identity.member => {}
            Purpose::OwnDevice(_) => self.require_admin()?,
        }
        let rand = self.provider.rand();
        let id: [u8; 16] = rand.random_array().map_err(|_| Error::Random)?;
        let secret: [u8; 32] = rand.random_array().map_err(|_| Error::Random)?;
        let team = self.fingerprint()?.0;
        let member = match &purpose {
            Purpose::OwnDevice(m) => Some(m.0),
            Purpose::NewMember(_) => None,
        };
        self.invitations.insert(
            id,
            Invitation {
                id,
                secret,
                purpose,
                expires_at: now.saturating_add(lifetime),
                used: false,
                app_link: true,
                refused: false,
            },
        );
        Ok(InviteLink {
            server: server.to_string(),
            id,
            secret,
            team,
            member,
        })
    }

    /// An invitation of this device, to change in a test (one made before the links became the app's).
    #[cfg(test)]
    pub(crate) fn invitation_mut(&mut self, id: &[u8; 16]) -> Option<&mut Invitation> {
        self.invitations.get_mut(id)
    }

    /// A KeyPackage of this device, TLS-encoded: its private half stays in the provider's storage.
    pub(crate) fn new_key_package(&self) -> Result<Vec<u8>, Error> {
        let bundle = KeyPackage::builder()
            .leaf_node_capabilities(capabilities())
            .build(
                CIPHERSUITE,
                &self.provider,
                &self.signer,
                self.credential_with_key(),
            )
            .map_err(mls)?;
        encode(&MlsMessageOut::from(bundle.key_package().clone()))
    }

    /// The invitee: makes its KeyPackage and proves the link's secret.
    pub fn request_join(&mut self, link: &InviteLink) -> Result<JoinRequest, Error> {
        let key_package = self.new_key_package()?;
        self.joining = Some(link.clone());
        self.join_code = Some(AdmissionCode::of(&link.id, &key_package));
        Ok(JoinRequest {
            invitation: link.id,
            mac: join_mac(&link.secret, &link.id, &key_package),
            key_package,
        })
    }

    /// The invitee: the six words of its join request, to show while it waits for its Welcome (SR2-08). None once in,
    /// or before a request.
    pub fn join_code(&self) -> Option<AdmissionCode> {
        self.join_code
    }

    /// An administrator (or the member, for their own device) admits a request: checks the invitation, the MAC and
    /// the six words confirmed (`words`, those the invitee's screen showed), adds the device (and the member to the
    /// roster), and makes the Welcome and its confirmation.
    pub fn admit(
        &mut self,
        request: &JoinRequest,
        words: &str,
        now: u64,
    ) -> Result<Publication, Error> {
        self.commit_now(Change::Admit(request.clone(), words.to_string(), now))
    }

    /// A request this device may admit, checked without staging anything: its invitation (this device's, open), the
    /// MAC, the KeyPackage and its signature, the member it brings. Its six words are for the person who invites to
    /// compare with the invitee's screen (SR2-08).
    pub fn check_request(&self, request: &JoinRequest, now: u64) -> Result<Admission, Error> {
        self.vet(request, now).map(|(admission, ..)| admission)
    }

    /// Cancels an invitation whose request's six words differed from the invitee's (SR2-08): no one comes in with it
    /// any more.
    pub fn refuse_invitation(&mut self, id: &[u8; 16]) -> Result<(), Error> {
        let invitation = self
            .invitations
            .get_mut(id)
            .ok_or(InvitationError::Unknown)?;
        invitation.used = true;
        invitation.refused = true;
        Ok(())
    }

    /// The checks of a request, before any word is compared.
    #[allow(clippy::type_complexity)]
    fn vet(
        &self,
        request: &JoinRequest,
        now: u64,
    ) -> Result<(Admission, KeyPackage, Option<Roster>, Invitation), Error> {
        let invitation = self
            .invitations
            .get(&request.invitation)
            .ok_or(InvitationError::Unknown)?
            .clone();
        if !invitation.app_link {
            return Err(InvitationError::OldForm.into());
        }
        if invitation.refused {
            return Err(InvitationError::Refused.into());
        }
        if invitation.used {
            return Err(InvitationError::AlreadyUsed.into());
        }
        if now > invitation.expires_at {
            return Err(InvitationError::Expired.into());
        }
        verify_join_mac(
            &invitation.secret,
            &invitation.id,
            &request.key_package,
            &request.mac,
        )?;
        let (key_package, joiner) = self.read_key_package(&request.key_package)?;
        let mut roster = self.roster()?;
        let new_roster = match &invitation.purpose {
            Purpose::NewMember(role) => {
                if roster.members.contains_key(&joiner.member) {
                    return Err(Error::Policy("a new member brings a new member id".into()));
                }
                roster.members.insert(joiner.member, *role);
                Some(roster)
            }
            Purpose::OwnDevice(member) => {
                if joiner.member != *member {
                    return Err(Error::Policy(
                        "the device is not of the member it was invited for".into(),
                    ));
                }
                None
            }
        };
        let admission = Admission {
            invitation: invitation.id,
            purpose: invitation.purpose.clone(),
            joiner,
            code: AdmissionCode::of_request(request),
        };
        Ok((admission, key_package, new_roster, invitation))
    }

    /// A KeyPackage received, its signature checked, and who it says it is.
    fn read_key_package(&self, bytes: &[u8]) -> Result<(KeyPackage, Identity), Error> {
        let key_package = self.validate_key_package(bytes)?;
        let joiner = Identity::from_credential(key_package.leaf_node().credential())?;
        Ok((key_package, joiner))
    }

    /// The newcomer by the team code (MT-6): makes its KeyPackage, seals its presentation to the administrators, and
    /// binds both to the code. What its Welcome is checked against is kept until it is in.
    pub fn request_by_code(
        &mut self,
        keys: &CodeKeys,
        card: &OpenedCard,
        intro: &Intro,
    ) -> Result<CodeRequest, Error> {
        let request: [u8; 16] = self
            .provider
            .rand()
            .random_array()
            .map_err(|_| Error::Random)?;
        let key_package = self.new_key_package()?;
        let team = card.card.team;
        let intro = crate::codejoin::seal_intro(
            self.provider.crypto(),
            &card.card.requests_key,
            &team,
            card.card.requests_epoch,
            &request,
            &key_package,
            intro,
        )?;
        let made = CodeRequest::made(
            keys,
            &team,
            card.card.generation,
            request,
            key_package,
            intro,
        );
        self.join_code = Some(made.code());
        let mut arriving = Arriving {
            request,
            team,
            fingerprint: card.card.fingerprint,
            secret: RequestSecret(*keys.request),
            cards: Vec::new(),
        };
        arriving.heard(card);
        self.arriving = Some(arriving);
        Ok(made)
    }

    /// The request by the code this device waits on.
    pub fn arriving(&self) -> Option<&Arriving> {
        self.arriving.as_ref()
    }

    /// The card read again while the request waits: the administrator who signed it may have changed. A card of
    /// another team, or older than the one read before, says nothing: false.
    pub fn hear_card(&mut self, card: &OpenedCard) -> bool {
        self.arriving.as_mut().is_some_and(|a| {
            a.team == card.card.team && a.fingerprint == card.card.fingerprint && a.heard(card)
        })
    }

    /// A request by the code, checked by an administrator's device without staging anything: its MAC first (before
    /// anything else is read of it), then its KeyPackage and the signature of it, and the member it brings, a new one.
    pub fn check_code_request(
        &self,
        request: &CodeRequest,
        keys: &CodeKeys,
        team: &[u8; 16],
    ) -> Result<CodeArrival, Error> {
        self.vet_code_request(request, &RequestSecret(*keys.request), team)
            .map(|(_, joiner)| CodeArrival {
                joiner,
                code: request.code(),
            })
    }

    fn vet_code_request(
        &self,
        request: &CodeRequest,
        secret: &RequestSecret,
        team: &[u8; 16],
    ) -> Result<(KeyPackage, Identity), Error> {
        crate::codejoin::proven(request, secret, team)?;
        let (key_package, joiner) = self.read_key_package(&request.key_package)?;
        if joiner.kind != DeviceKind::Device {
            return Err(Error::Policy("only a device asks to enter".into()));
        }
        if self.roster()?.members.contains_key(&joiner.member)
            || self.leaves()?.iter().any(|i| i.device == joiner.device)
        {
            return Err(Error::Policy("a newcomer brings a new member id".into()));
        }
        Ok((key_package, joiner))
    }

    /// Stages the entry of a request by the code: the publication holds the commit **and** the Welcome with its
    /// confirmation (the new epoch's authenticator is known before the merge), for the server to take both, and the
    /// membership, in one transaction.
    fn stage_admit_by_code(&mut self, admission: &CodeAdmission) -> Result<Publication, Error> {
        self.require_admin()?;
        let (key_package, joiner) =
            self.vet_code_request(&admission.request, &admission.secret, &admission.team)?;
        let mut roster = self.roster()?;
        if admission.role == Role::Service {
            return Err(Error::Policy("a person enters by the code".into()));
        }
        roster.members.insert(joiner.member, admission.role);
        let id = admission.request.request;
        let mut publication = self.stage_commit(
            vec![key_package],
            Vec::new(),
            Some(roster),
            Some((id, admission.secret.0)),
        )?;
        let group = self.group()?;
        let group_id = group.group_id().as_slice().to_vec();
        let confirmation = group.pending_commit().and_then(|staged| {
            Some(welcome_confirmation(
                &admission.secret.0,
                &group_id,
                staged.group_context().epoch().as_u64(),
                staged.epoch_authenticator()?.as_slice(),
            ))
        });
        let welcome = self.pending.as_ref().and_then(|p| p.welcome.clone());
        let (Some(confirmation), Some(welcome)) = (confirmation, welcome) else {
            self.abandon_pending()?;
            return Err(Error::Mls("an Add without a Welcome".into()));
        };
        if let Some(p) = self.pending.as_mut() {
            p.welcome_sent = true;
        }
        publication.welcome = Some((
            id,
            WelcomeDelivery {
                welcome,
                confirmation,
            },
        ));
        Ok(publication)
    }

    fn stage_admit(
        &mut self,
        request: &JoinRequest,
        words: &str,
        now: u64,
    ) -> Result<Publication, Error> {
        let (admission, key_package, new_roster, invitation) = self.vet(request, now)?;
        // The person who invites confirmed these six words were the invitee's: a request whose KeyPackage is not the
        // invitee's (another device's, the server's) has other words, and is not admitted.
        if !admission.code.matches_words(words) {
            return Err(InvitationError::CodeMismatch.into());
        }
        // Said before the invitation is spent: every device would refuse the commit (`policy.rs`, ESC-917).
        if self
            .leaves()?
            .iter()
            .any(|i| i.device == admission.joiner.device)
        {
            return Err(InvitationError::DeviceInTeam.into());
        }
        // Used from now on, even if what follows fails: an invitation never serves twice. A commit the server
        // refuses gives it back (`abandon_pending`).
        if let Some(inv) = self.invitations.get_mut(&request.invitation) {
            inv.used = true;
        }
        let publication = self.stage_commit(
            vec![key_package],
            Vec::new(),
            new_roster,
            Some((invitation.id, invitation.secret)),
        )?;
        if self.pending.as_ref().is_none_or(|p| p.welcome.is_none()) {
            return Err(Error::Mls("an Add without a Welcome".into()));
        }
        Ok(publication)
    }

    /// The invitee joins by the Welcome: the group must be the team of its link (of the card of its code, MT-6), and
    /// the confirmation must prove the link's secret (the code). Its administrators must go back to the founder of the
    /// team, and for a code, which many have, the Welcome must be one of theirs ([`Arriving`], ESC-907). Its history is
    /// then read by [`Self::read_history`].
    pub fn accept_welcome(&mut self, delivery: &WelcomeDelivery) -> Result<(), Error> {
        let arriving = self.arriving.clone();
        let (team, secret) = match (&self.joining, &arriving) {
            (Some(link), _) => (link.team(), RequestSecret(link.secret)),
            (None, Some(a)) => (TeamFingerprint(a.fingerprint), a.secret.clone()),
            (None, None) => return Err(InvitationError::Unknown.into()),
        };
        let welcome = match decode(&delivery.welcome)?.extract() {
            MlsMessageBodyIn::Welcome(welcome) => welcome,
            _ => return Err(Error::Encoding("not a Welcome".into())),
        };
        let staged = StagedWelcome::new_from_welcome(&self.provider, &join_config(), welcome, None)
            .map_err(mls)?;
        let roster = Roster::from_context(staged.group_context())?;
        let group_id = staged.group_context().group_id().as_slice().to_vec();
        if TeamFingerprint::of(&group_id, &roster.genesis) != team {
            return Err(InvitationError::WrongTeam.into());
        }
        let welcomed_by = staged
            .welcome_sender()
            .map_err(mls)?
            .signature_key()
            .as_slice()
            .to_vec();
        let mut group = staged.into_group(&self.provider).map_err(mls)?;
        let checked = verify_welcome_confirmation(
            &secret.0,
            &group_id,
            group.epoch().as_u64(),
            group.epoch_authenticator().as_slice(),
            &delivery.confirmation,
        )
        .map_err(Error::from)
        .and_then(|()| {
            let leaves = leaves_of(&group)?;
            let leaves = leaves.iter().map(|(who, key)| (*who, key.as_slice()));
            match (&self.joining, &arriving, &roster.chain) {
                (None, Some(a), _) => a.check_group(&roster, leaves, &welcomed_by),
                (_, _, Some(chain)) => rooted(chain, &team, &roster, leaves, 0).map(|_| ()),
                // A team made before its administrators were signed, by a link of its own.
                _ => Ok(()),
            }
        });
        if let Err(e) = checked {
            // Nothing of the group refused stays on the device.
            let _ = group.delete(self.provider.storage());
            return Err(e);
        }
        self.group = Some(group);
        self.joining = None;
        self.arriving = None;
        self.join_code = None;
        self.enter_epoch()?;
        Ok(())
    }

    /// Reads the history back to epoch 0, through the server's links: the records of the epochs before this
    /// device's first one. Returns how many it learnt.
    pub fn read_history(
        &mut self,
        fetch: impl FnMut(u64) -> Option<HistoryLink>,
    ) -> Result<usize, Error> {
        let group_id = self.group_id()?;
        let oldest = self
            .records
            .values()
            .next()
            .cloned()
            .ok_or(Error::NotInTeam)?;
        let found = walk_back(&group_id, &oldest, 0, fetch)?;
        let n = found.len();
        for record in found {
            self.records.insert(record.epoch, record);
        }
        Ok(n)
    }

    /// Learns the record of the epoch before `link.epoch` from one history link, when this device holds
    /// `link.epoch`. True when it is new; false when it was known, with the same head; [`Error::Fork`] when it was
    /// known with another head (two members of one epoch saw two pasts). A link this device cannot open (the
    /// server's, or of a branch it is not on) is an error, and the caller tries another.
    pub fn learn_history(&mut self, link: &HistoryLink) -> Result<bool, Error> {
        let group_id = self.group_id()?;
        let current = self
            .records
            .get(&link.epoch)
            .ok_or(Error::UnknownEpoch(link.epoch))?;
        let previous = link.open(&group_id, current)?;
        match self.records.get(&previous.epoch) {
            Some(known) if known.head == previous.head => Ok(false),
            Some(_) => Err(Error::Fork {
                epoch: previous.epoch,
            }),
            None => {
                self.records.insert(previous.epoch, previous);
                Ok(true)
            }
        }
    }

    /// The history link of `epoch`, made by any member who holds that epoch and the one before: the one its
    /// committer did not write (a device that stopped before sending it) is written by another.
    pub fn history_link(&self, epoch: u64) -> Result<HistoryLink, Error> {
        if epoch == 0 {
            return Err(Error::UnknownEpoch(0));
        }
        let current = self.records.get(&epoch).ok_or(Error::UnknownEpoch(epoch))?;
        let previous = self
            .records
            .get(&(epoch - 1))
            .ok_or(Error::MissingHistory(epoch))?;
        HistoryLink::make(
            &self.group_id()?,
            current,
            previous,
            random_nonce(self.provider.rand())?,
        )
    }

    // === Content ===

    /// Encrypts and signs an object of a project, under the current epoch.
    pub fn seal(
        &self,
        project: ProjectId,
        object: ObjectId,
        version: u64,
        plaintext: &[u8],
    ) -> Result<SealedObject, Error> {
        let record = self.current_record()?;
        let header = ObjectHeader {
            project,
            object,
            version,
            epoch: record.epoch,
            head: record.head,
            author: self.signer.to_public_vec(),
        };
        SealedObject::seal(
            record,
            header,
            random_nonce(self.provider.rand())?,
            plaintext,
            |bytes| self.signer.sign(bytes).map_err(mls),
        )
    }

    /// Checks the object's author and signature, then the head it cites (a fork shows here), then decrypts. The
    /// author first: an object the server forged (no leaf's signature) is refused as such, never taken for a fork.
    pub fn open(&self, sealed: &SealedObject) -> Result<Vec<u8>, Error> {
        if let Some(record) = self.records.get(&sealed.header.epoch) {
            if !record.has_author(&sealed.header.author) {
                return Err(Error::BadSignature);
            }
            crate::content::verify_ed25519(
                &sealed.header.author,
                &SealedObject::signed_bytes(&sealed.header, &sealed.nonce, &sealed.ciphertext),
                &sealed.signature,
            )?;
        }
        match self.check_head(sealed.header.epoch, &sealed.header.head)? {
            HeadCheck::Same => {}
            HeadCheck::Behind => return Err(Error::Behind(sealed.header.epoch)),
            HeadCheck::Unknown => return Err(Error::UnknownEpoch(sealed.header.epoch)),
        }
        sealed.open(&self.records[&sealed.header.epoch])
    }

    // === Forks and rollbacks ===

    /// What this device makes of a head cited for an epoch: by an object, a member's beacon, the server.
    pub fn check_head(&self, epoch: u64, cited: &[u8; 32]) -> Result<HeadCheck, Error> {
        if let Some(record) = self.records.get(&epoch) {
            return if record.head == *cited {
                Ok(HeadCheck::Same)
            } else {
                Err(Error::Fork { epoch })
            };
        }
        if self.checkpoint.is_some_and(|c| epoch > c.epoch) {
            Ok(HeadCheck::Behind)
        } else {
            Ok(HeadCheck::Unknown)
        }
    }

    /// The state the server says the team is at: older than what this device has seen is a rollback, refused.
    pub fn check_server_state(
        &self,
        epoch: u64,
        cited: Option<&[u8; 32]>,
    ) -> Result<HeadCheck, Error> {
        if let Some(seen) = self.checkpoint {
            if epoch < seen.epoch {
                return Err(Error::Rollback {
                    seen: seen.epoch,
                    shown: epoch,
                });
            }
        }
        match cited {
            Some(h) => self.check_head(epoch, h),
            None => Ok(HeadCheck::Same),
        }
    }

    /// When a device starts again from its saved state: a state older than the checkpoint kept in the keychain (an
    /// old backup put back, a disk image) is refused.
    pub fn check_restored(&self, saved: &Checkpoint) -> Result<(), Error> {
        let epoch = self.epoch()?;
        if epoch < saved.epoch {
            return Err(Error::Rollback {
                seen: saved.epoch,
                shown: epoch,
            });
        }
        if epoch == saved.epoch && self.checkpoint.is_some_and(|c| c.head != saved.head) {
            return Err(Error::Fork { epoch });
        }
        Ok(())
    }

    /// A head beacon of the current epoch, signed by this device's leaf (`beacon.rs`).
    pub fn beacon(&self, at: u64) -> Result<Beacon, Error> {
        let record = self.current_record()?;
        Beacon::sign(
            &self.group_id()?,
            record.epoch,
            record.head,
            at,
            self.signer.to_public_vec(),
            |bytes| self.signer.sign(bytes).map_err(mls),
        )
    }

    /// What this device makes of a member's beacon: its signature by a leaf of this device's current epoch (a
    /// member still in the team: one removed, who keeps the keys of old epochs, cannot raise a false alarm), also a
    /// leaf of the beacon's epoch when this device holds it (a leaf keeps its key), then its head, as
    /// [`Self::check_head`]. A beacon signed by nobody known is [`Error::BadSignature`], and changes nothing.
    pub fn check_beacon(&self, beacon: &Beacon) -> Result<HeadCheck, Error> {
        let now = self.current_record()?;
        if !now.has_author(&beacon.author)
            || self
                .records
                .get(&beacon.epoch)
                .is_some_and(|r| !r.has_author(&beacon.author))
        {
            return Err(Error::BadSignature);
        }
        beacon.verify(&self.group_id()?)?;
        self.check_head(beacon.epoch, &beacon.head)
    }

    /// The six words of the current epoch's head, to compare out of band ("we see the same team"): the server
    /// that partitions the team for good shows two sets of words.
    pub fn head_words(&self) -> Result<[&'static str; 6], Error> {
        Ok(TeamFingerprint(self.current_record()?.head).words())
    }

    // === Recovery ===

    /// The recovery key comes back: its words open the last recovery wrap, and it joins the group by an external
    /// commit, as the recovery leaf, an administrator. It then invites the new devices.
    ///
    /// Before anything joins (SR2-09): the wrap must be signed by the anchor the words give, for the team whose six
    /// words `team_words` are (typed from the rescue sheet, never read from the server); its GroupInfo must be of the
    /// same group and epoch, its roster must give that fingerprint and hold this recovery key and its anchor, and the
    /// leaf that signed the wrap must be an administrator's in it, or the recovery leaf of these words (a recovery cut
    /// short goes on from its own wrap).
    pub fn recover_with(
        provider: P,
        words: &str,
        team_words: &str,
        wrap: &RecoveryWrap,
        group_id: &[u8],
    ) -> Result<(Self, Publication), Error> {
        let key = RecoveryKey::from_words(words)?;
        let team = TeamFingerprint(wrap.signed.team);
        if !team.matches_words(team_words) {
            return Err(Error::OtherTeam);
        }
        let opened = wrap.open(provider.crypto(), &key, group_id)?;
        let group_info = match decode(&opened.group_info)?.extract() {
            MlsMessageBodyIn::GroupInfo(gi) => gi,
            _ => return Err(Error::Encoding("a recovery wrap holds a GroupInfo".into())),
        };
        if group_info.group_id().as_slice() != group_id
            || group_info.epoch().as_u64() != wrap.epoch
            || opened.record.epoch != wrap.epoch
        {
            return Err(Error::Unanchored);
        }
        let mut device = Self::with_identity(provider, key.signature_keys(), key.identity());
        let (group, bundle) = MlsGroup::external_commit_builder()
            .with_config(join_config())
            .build_group(&device.provider, group_info, device.credential_with_key())
            .map_err(mls)?
            .leaf_node_parameters(
                LeafNodeParameters::builder()
                    .with_capabilities(capabilities())
                    .build(),
            )
            .load_psks(device.provider.storage())
            .map_err(mls)?
            .build(
                device.provider.rand(),
                device.provider.crypto(),
                &device.signer,
                |_| true,
            )
            .map_err(mls)?
            .finalize(&device.provider)
            .map_err(mls)?;
        // The GroupInfo's own roster and leaves (an external commit changes neither the roster nor the other
        // leaves; this device's own leaf is left out below). Nothing has gone to the server yet.
        let roster = Roster::from_extensions(group.extensions())?;
        if TeamFingerprint::of(group_id, &roster.genesis) != team {
            return Err(Error::OtherTeam);
        }
        if roster.recovery.signature_key != key.signature_keys().to_public_vec()
            || roster.recovery.anchor_key != key.anchor().public()
        {
            return Err(Error::Unanchored);
        }
        let leaves: Vec<(Identity, Vec<u8>)> = group
            .members()
            .filter_map(|m| {
                Identity::from_credential(&m.credential)
                    .ok()
                    .map(|i| (i, m.signature_key))
            })
            .filter(|(i, _)| *i != device.identity)
            .collect();
        // A recovery cut short after its commit: the wrap of its epoch is signed by the leaf these very words hold,
        // which this commit replaces.
        if wrap.signed.signer != roster.recovery.signature_key {
            admin_signed(&roster, &leaves, &wrap.signed.signer)?;
        }
        let commit = encode(bundle.commit())?;
        device.group = Some(group);
        device
            .group
            .as_mut()
            .expect("set above")
            .merge_pending_commit(&device.provider)
            .map_err(mls)?;
        device.keep_anchor(key.anchor());
        if let Some(anchor) = opened.escrow_anchor {
            device.keep_anchor(anchor);
        }
        let previous = opened.record.clone();
        let from_epoch = previous.epoch;
        device.records.insert(previous.epoch, previous.clone());
        let record = device.enter_epoch()?;
        let history = HistoryLink::make(
            group_id,
            &record,
            &previous,
            random_nonce(device.provider.rand())?,
        )?;
        let (recovery, escrow) = device.wraps(&record)?;
        Ok((
            device,
            Publication {
                commit: Some((from_epoch, commit)),
                welcome: None,
                history: Some(history),
                recovery,
                escrow,
            },
        ))
    }
}

/// A test door: the raw MLS group, to play a device that breaks the rules (`tests.rs`, and the client's tests with
/// the feature `test-door`).
#[cfg(any(test, feature = "test-door"))]
impl<P: OpenMlsProvider> TeamDevice<P> {
    pub fn mls(&mut self) -> (&P, &SignatureKeyPair, &mut MlsGroup) {
        (
            &self.provider,
            &self.signer,
            self.group.as_mut().expect("in a team"),
        )
    }
}
