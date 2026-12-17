//! Escouade's team client (TS-2, `docs/TEAM-SERVER.md` §2.4, §2.6, §3 and §16).
//!
//! The team is an MLS group; its cryptography is `escouade-team-crypto` (the roster and its rules, the project keys
//! by epoch, the history, the invitations, the recovery, the forks and the rollbacks), pure and without I/O. This
//! crate puts around it what a device needs to live in a team:
//! - its **keys in the keychain** (`keychain.rs`), behind a trait the core gives with the app's `SecretStore`;
//! - its **state on the disk** (`storage.rs`): openmls's storage in SQLite, encrypted, the past epochs' keys erased;
//!   the **checkpoint** in the keychain, apart from what a backup brings back;
//! - the **client of the server** (`client.rs`): enrolment, signed challenge and session, streams, files, live;
//! - the **team** (`team.rs`): reading the stream, committing (and playing again after a 409), the verified journal
//!   of the members, the rotation, the revocation, the missing history links, the head beacons;
//! - the **projects** (`replica.rs`, `team/sync.rs`, TS-5): the journal of operations encrypted and signed, chained by
//!   device, the local copy in SQLite, the outbox offline, the snapshots, a project's own MLS group when the team keeps
//!   it to some members.
//!
//! The core wires it in (`src-tauri/src/teams.rs`). `README.md` says what is done and what is left.

pub mod account;
pub mod audit;
pub mod breaker;
pub mod catalog;
pub mod claim;
pub mod client;
pub mod costs;
pub mod escrow;
#[cfg(any(test, feature = "fuzzing"))]
pub mod fuzzing;
pub mod handoff;
pub mod keychain;
mod keyring;
pub mod lease;
pub mod machine;
pub mod merge;
pub mod overseer;
pub mod pairing;
pub mod plugins;
pub mod proposals;
pub mod replica;
pub mod server;
pub mod settings;
pub mod signing;
pub mod storage;
pub mod team;
pub mod teamcode;
pub mod thread;
pub mod wire;

pub use client::{
    ClientError, Enrolled, HttpTransport, LiveEvent, LiveFeed, LiveOptions, ServerClient,
    ServerSession, ServerSessions, Transport, SERVER_PROTOCOL_1,
};
pub use escouade_team_crypto as crypto;
pub use escouade_team_crypto::Error as CryptoError;
pub use keychain::{KeyPlace, Keychain, MemoryKeychain, Vault};
pub use lease::{LeaseError, LeaseKeeper, LeaseState};
pub use pairing::{PairCode, PairState};
pub use storage::{SqliteStorage, StorageError, TeamProvider};
pub use team::bycode;
pub use team::recovery;
pub use team::{
    Applied, DropAlert, Invited, NullAlert, Options, RefusalAlert, Served, Setup, SnapshotAlert,
    Synced, Team,
};

/// What a team of protocol 1 left on this device is said to be.
pub const TEAM_PROTOCOL_1: &str = "Cette équipe vient d’un serveur d’équipe d’une version d’avant (protocole 1) : cette version d’Escouade ne l’ouvre plus. Retire-la de cet appareil.";

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Crypto(#[from] CryptoError),
    #[error(transparent)]
    Client(#[from] ClientError),
    #[error("the team's state: {0}")]
    Storage(String),
    #[error("the keychain: {0}")]
    Keychain(String),
    #[error("encoding: {0}")]
    Encoding(String),
    #[error("this device has no keys for this team")]
    NoKeys,
    /// A team this device joined on a server of protocol 1 (MT-3): its state and keys are of a form this client no
    /// longer reads. Its projects were brought back home before the update (MT-0); it is removed from this device.
    #[error("{TEAM_PROTOCOL_1}")]
    TeamProtocol1,
    #[error("this device has no state for this team")]
    NoState,
    #[error(
        "the server no longer shows entry {seen} of the team's stream, which this device read: it went back, refused"
    )]
    ServerRollback { seen: u64 },
    #[error("the server shows entry {seq} of the team's stream changed since this device read it: refused")]
    Rewritten { seq: u64 },
    #[error("the server shows what cannot be: {0}")]
    Server(String),
    #[error("{0}")]
    Refused(String),
    #[error("other commits keep taking the epoch: try again later")]
    Busy,
    /// A commit of the stream this very device made, then gave up so long ago that it no longer has what to take it with
    /// (SR7-01): the others follow it, this device cannot. Removed from the team, it comes back by an invitation.
    #[error("the team moved past epoch {epoch} by a commit this device made and gave up: it cannot follow its own commit, and comes back by a new invitation")]
    OwnCommit { epoch: u64 },
    /// An administrator of the roster the server does not take for one yet (ESC-914): another administrator's device
    /// puts its role in step.
    #[error("this device is not an administrator on the server yet: try again in a moment")]
    RoleNotInStep,
    /// The person is out of the group, and the server, its list read again, still has devices of theirs in the team
    /// (ESC-917): asked again, the removal revokes them.
    #[error("the server still has {devices} devices of the person removed: try again in a moment")]
    StillOnServer { devices: usize },
    #[error("this invitation was already used: ask its administrator for a new one")]
    InvitationUsed,
    #[error("this invitation is unknown to the server, expired, or not registered yet by an administrator")]
    InvitationUnknown,
    #[error("the code does not match: ask for a new one (a code has one try)")]
    WrongCode,
    #[error("this code had its one try already: ask for a new one")]
    CodeTried,
    #[error("no such code: its time is over, or it served")]
    CodeGone,
    /// A device added to the account was not admitted in time, or was given up (ESC-909): the server let it go.
    #[error("the new device waited too long: start again with a new code")]
    DeviceTooLate,
    // === The entry by the team code (MT-6) ===
    /// The code was replaced, taken away or expired between the card read and the request.
    #[error("this code finds no team on this server")]
    CodeUnknown,
    /// An administrator refused this account's request and blocked it.
    #[error("this team takes no more requests from this account")]
    AskerBlocked,
    #[error("this device is in this team already")]
    AlreadyInTeam,
    /// Answered by another administrator, cancelled by its author, or expired.
    #[error("this request no longer waits")]
    RequestGone,
    /// « Vérifier chaque arrivée » is on: the newcomer's six words are to be found among the three suites.
    #[error("this team verifies each arrival: the newcomer's six words are needed")]
    WordsNeeded,
    #[error("the server holds no recovery wrap of this team")]
    NoRecoveryWrap,
    /// A recovery is confirmed on the state a person looked at: the server now shows another one.
    #[error("the server now shows another state of the team than the one looked at: nothing was written")]
    StateMoved,
    // === A project's journal (TS-5) ===
    #[error("the server plays again an operation of this project (entry {seq}): refused")]
    Replayed { seq: u64 },
    #[error("the server reorders or drops the operations of a device of this project (entry {seq}): refused")]
    Reordered { seq: u64 },
    #[error("the server dropped an operation this device sent (number {seq}): refused")]
    Withheld { seq: u64 },
    #[error(
        "two operations of one device take the same place in its chain (entry {seq}): refused"
    )]
    Equivocation { seq: u64 },
    #[error("an operation of this project that no member signed (entry {seq}): refused")]
    Forged { seq: u64 },
    #[error("this device has no access to this project")]
    NoAccess,
    #[error("this project is not on this device")]
    NoProject,
}

/// What an error says of the server, for the interface: a fork, a rollback, a rewritten entry are the server showing
/// what it should not, and the device stops reading the team (« Le serveur montre deux versions de l'équipe »).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Alarm {
    /// Two versions of the team.
    Fork { epoch: u64 },
    /// The server went back, or showed an older state than this device saw.
    Rollback,
    /// An entry read changed.
    Rewritten,
    /// A project's journal played again, reordered, cut, forged (TS-5).
    Journal,
}

impl Error {
    pub fn alarm(&self) -> Option<Alarm> {
        match self {
            Error::Crypto(CryptoError::Fork { epoch }) => Some(Alarm::Fork { epoch: *epoch }),
            Error::Crypto(CryptoError::Rollback { .. }) | Error::ServerRollback { .. } => {
                Some(Alarm::Rollback)
            }
            Error::Rewritten { .. } => Some(Alarm::Rewritten),
            Error::Replayed { .. }
            | Error::Reordered { .. }
            | Error::Withheld { .. }
            | Error::Equivocation { .. }
            | Error::Forged { .. } => Some(Alarm::Journal),
            _ => None,
        }
    }
}

impl From<StorageError> for Error {
    fn from(e: StorageError) -> Self {
        Error::Storage(e.to_string())
    }
}
