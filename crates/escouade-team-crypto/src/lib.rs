//! Escouade's team server: a mock-up of its cryptography (TS-0a, `docs/TEAM-SERVER.md` §3 and §16).
//!
//! The team is an MLS group (RFC 9420, by `openmls`); what MLS does not do is ours, above it: the roster and its
//! rules, the project keys by epoch, the history for a new device, the invitation by an authentication secret, the
//! recovery key of 24 words and the optional escrow key, the detection of a fork or a rollback. `README.md` says
//! what each part does, its choices, and the points for the external audit (TS-20).
//!
//! The cryptographic layer of the client, `escouade-team` (TS-2), which adds the keychain, the storage and the
//! server around it; pure and synchronous, without any I/O.

pub mod adminchain;
pub mod anchor;
pub mod auditkey;
pub mod beacon;
pub mod codejoin;
pub mod content;
pub mod costkey;
pub mod device;
pub mod epochkey;
pub mod history;
pub mod hlc;
pub mod identity;
pub mod invite;
pub mod keys;
pub mod ops;
pub mod policy;
pub mod project;
pub mod recovery;
pub mod relay;
pub mod roster;
pub mod sent;
pub mod servercert;
pub mod teamcode;
pub mod void;

#[cfg(test)]
mod adminchain_tests;
#[cfg(test)]
mod codejoin_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod vectors;

use openmls::prelude::Ciphersuite;

pub use adminchain::{AdminChain, Origin};
pub use anchor::{Anchor, AnchorGrant};
pub use auditkey::AuditKey;
pub use beacon::Beacon;
pub use codejoin::{Arriving, CodeAdmission, CodeArrival, CodeRequest, Intro, RequestSecret};
pub use costkey::CostKey;
pub use device::{
    Admission, Change, Checkpoint, HeadCheck, PendingCommit, Processed, Publication, SavedState,
    TeamDevice,
};
pub use epochkey::EpochKey;
pub use identity::{DeviceId, DeviceKind, Identity, MemberId, ObjectId, ProjectId};
pub use invite::{AdmissionCode, InvitationError, InviteLink, Purpose};
pub use policy::{may_sign, Act, CommitScope};
pub use recovery::{EscrowKey, EscrowTeamHalf, RecoveryKey};
pub use roster::{Role, Roster, TeamFingerprint};
pub use sent::{PendingEntry, SetAside};
pub use servercert::ServerCert;
pub use teamcode::{Arrival, CodeKeys, FounderPrint, OpenedCard, RequestsKey, TeamCard, TeamCode};
pub use void::Void;

/// The suite: `MLS_128_DHKEMX25519_CHACHA20POLY1305_SHA256_Ed25519` (0x0003, RFC 9420 §17.1). X25519 and Ed25519
/// as the first design chose (§3.2), ChaCha20-Poly1305 as the content's XChaCha20-Poly1305: constant time without
/// AES instructions, on every target (mobile included), and all of it in RustCrypto (`openmls_rust_crypto`).
pub const CIPHERSUITE: Ciphersuite =
    Ciphersuite::MLS_128_DHKEMX25519_CHACHA20POLY1305_SHA256_Ed25519;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("MLS: {0}")]
    Mls(String),
    #[error("refused by the team's rules: {0}")]
    Policy(String),
    #[error("the server shows two versions of the team (epoch {epoch}): contact an administrator")]
    Fork { epoch: u64 },
    #[error(
        "the server shows epoch {shown}, older than epoch {seen} this device has seen: refused"
    )]
    Rollback { seen: u64, shown: u64 },
    #[error("a commit of epoch {epoch}, older than this device's {current}: a replay, refused")]
    Stale { epoch: u64, current: u64 },
    #[error("epoch {0} is unknown to this device")]
    UnknownEpoch(u64),
    #[error("epoch {0} is ahead of this device: process the commits first")]
    Behind(u64),
    #[error("the history link of epoch {0} is missing")]
    MissingHistory(u64),
    #[error("decryption failed")]
    Decrypt,
    #[error("bad signature, or an author who was not a member of the epoch")]
    BadSignature,
    #[error(transparent)]
    Invitation(#[from] InvitationError),
    /// Not sixteen characters of Crockford's base 32 (MT-5).
    #[error("this is not a team code: sixteen characters, such as K7Q4-M2XZ-8PRT-W9HB")]
    BadCode,
    #[error("these words are not a recovery key")]
    Words,
    #[error("only an administrator can do this")]
    NotAdmin,
    /// The change would leave the team with no administrator (TU-2): another is named first.
    #[error("the team keeps one administrator: name another before this one leaves the role")]
    LastAdmin,
    #[error("this device is not in the team")]
    NotInTeam,
    #[error("this device is not in the project's group")]
    NotInProject,
    #[error("the server already holds a commit for this epoch")]
    Conflict,
    /// The card of the code is signed by no administrator of the team it leads to (MT-6): one who never was, or no
    /// longer is.
    #[error("the card of this code is not signed by an administrator of the team")]
    CardAuthor,
    /// A card, or the group a Welcome brings, whose administrators do not go back to the team's founder (ESC-907).
    #[error("the administrators shown do not go back to the founder of the team")]
    Unrooted,
    /// The card of a team whose founder is not the one the link of the code names (ESC-910).
    #[error("the card is not of the team this link names")]
    OtherFounder,
    /// The team was made before its administrators were signed (ESC-907): its code enters it no more.
    #[error("this team was made by an older Escouade, whose administrators are not signed: nobody enters it by a code")]
    NoChain,
    /// The card was made too long ago, or is dated from the future.
    #[error("the card of this code is out of date")]
    StaleCard,
    /// A presentation sealed for another request, or for another KeyPackage (ESC-907).
    #[error("this presentation goes with another request")]
    OtherRequest,
    #[error("encoding: {0}")]
    Encoding(String),
    #[error("no randomness")]
    Random,
    /// The six words of the team typed back (from the rescue sheet) are not those of the wrap's team (SR2-09).
    #[error("these six words are not the team's: check them on the rescue sheet")]
    OtherTeam,
    /// A recovery or escrow wrap that no administrator of the team signed, with the team's anchor (SR2-09).
    #[error("this wrap is not signed by an administrator of the team")]
    Unanchored,
}

pub(crate) fn mls(e: impl std::fmt::Debug) -> Error {
    Error::Mls(format!("{e:?}"))
}
