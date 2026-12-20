//! The server's protocol, version 1, as the client speaks it (`crates/escouade-team-server/README.md`): the bodies of
//! `escouade_team_server::api::wire`, the entries of its streams and the frames of `/v1/live`, in CBOR. The client
//! does not depend on the server's crate: these are the same shapes, and the tests against the real server check
//! that they stay so.
//!
//! What the client writes in the team's stream, the server does not read: [`TeamMessage`], beside the MLS commits.

use escouade_team_crypto::anchor::AnchorGrant;
use escouade_team_crypto::content::SealedObject;
use escouade_team_crypto::history::HistoryLink;
use escouade_team_crypto::invite::{JoinRequest, WelcomeDelivery};
use escouade_team_crypto::recovery::{EscrowWrap, RecoveryWrap};
use escouade_team_crypto::Beacon;
use serde::{Deserialize, Serialize};

/// The protocol of the team server this client speaks (ESC-856, `docs/TEAM-SERVER.md` §14): a client and a server go
/// together as soon as their ranges meet, never by their versions of Escouade. The server says the same numbers
/// (`escouade_team_server::PROTOCOL`, `MIN_CLIENT_PROTOCOL`), when it rises and when it does not; `tests/protocol.rs`
/// checks they follow, and holds the shape of the protocol. Protocol 2 (ESC-859, MT-1; this client with MT-3) puts the
/// team in each route (`/v2/teams/{team}/…`) and the device in an account, one session and one live connection per
/// server.
pub const PROTOCOL: u32 = 2;

/// The oldest protocol of a team server this client still speaks: 2, a server of protocol 1 is refused
/// (`ClientError::ServerProtocol1`, `docs/TEAM-MULTI.md` §2).
pub const MIN_SERVER_PROTOCOL: u32 = 2;

/// The protocol a request is spoken in; of an answer, the server's.
pub const PROTOCOL_HEADER: &str = "escouade-protocol";
/// The oldest protocol of a server the client speaks; of an answer, the oldest of a client the server serves.
pub const MIN_PROTOCOL_HEADER: &str = "escouade-protocol-min";

/// The protocols a client speaks: its own, and the oldest of a server it speaks to. [`Protocols::OURS`] but in a test
/// that plays a newer or an older client.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Protocols {
    pub protocol: u32,
    pub min_server: u32,
}

impl Protocols {
    pub const OURS: Protocols = Protocols {
        protocol: PROTOCOL,
        min_server: MIN_SERVER_PROTOCOL,
    };

    /// The protocol to speak to a server that says `server` in its answers: the highest both speak, or `None` when the
    /// server is too old for this client (its administrator updates it). A server newer than the client speaks the
    /// client's, as long as it serves it (else it refuses the client, too old, in 426).
    pub fn common(self, server: u32) -> Option<u32> {
        (server >= self.min_server.min(self.protocol)).then_some(server.min(self.protocol))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Admin,
    Member,
    /// A machine of the team (OE-1).
    Service,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Commit,
    Message,
    /// The void of the commit that won an epoch (SR2-02): an administrator's device says it is null.
    Void,
}

/// One entry of a stream, as the server numbers it.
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

#[derive(Debug, Serialize, Deserialize)]
pub struct EnrollRequest {
    pub token: String,
    #[serde(with = "serde_bytes")]
    pub public_key: Vec<u8>,
}

/// `POST /v2/teams` (MT-4): the key of a device the server does not know yet; none with a session.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct CreateTeamRequest {
    #[serde(default, with = "serde_bytes", skip_serializing_if = "Option::is_none")]
    pub public_key: Option<Vec<u8>>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct EnrollResponse {
    #[serde(with = "serde_bytes")]
    pub team: Vec<u8>,
    #[serde(with = "serde_bytes")]
    pub device: Vec<u8>,
    pub role: Role,
    /// The device's account on the server (protocol 2).
    #[serde(with = "serde_bytes")]
    pub account: Vec<u8>,
}

/// `GET /v2/me`: the account of the device signed in, its devices, and the device's teams with its role in each.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Me {
    #[serde(with = "serde_bytes")]
    pub account: Vec<u8>,
    #[serde(with = "serde_bytes")]
    pub device: Vec<u8>,
    pub devices: Vec<AccountDeviceInfo>,
    pub teams: Vec<TeamInfo>,
    /// The device's requests to enter a team by its code (MT-6): those that wait, and those answered for less than
    /// seven days. Empty from a server of before.
    #[serde(default)]
    pub requests: Vec<OwnRequestInfo>,
}

/// A request of this device, and where it stands.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OwnRequestInfo {
    #[serde(with = "serde_bytes")]
    pub team: Vec<u8>,
    #[serde(with = "serde_bytes")]
    pub id: Vec<u8>,
    pub at: i64,
    pub state: RequestState,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RequestState {
    Waiting,
    Accepted,
    Refused,
}

/// `POST /v2/accounts` (MT-6): a new device's key and the lookup of a code in force, which proves it has one.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AccountAsk {
    #[serde(with = "serde_bytes")]
    pub public_key: Vec<u8>,
    #[serde(with = "serde_bytes")]
    pub lookup: Vec<u8>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AccountMade {
    #[serde(with = "serde_bytes")]
    pub account: Vec<u8>,
    #[serde(with = "serde_bytes")]
    pub device: Vec<u8>,
}

/// `POST /v2/teams/{t}/requests`: a request to enter by the code (`escouade_team_crypto::CodeRequest`).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RequestPost {
    #[serde(with = "serde_bytes")]
    pub id: Vec<u8>,
    #[serde(with = "serde_bytes")]
    pub lookup: Vec<u8>,
    pub gen: u32,
    #[serde(with = "serde_bytes")]
    pub key_package: Vec<u8>,
    #[serde(with = "serde_bytes")]
    pub intro: Vec<u8>,
    #[serde(with = "serde_bytes")]
    pub mac: Vec<u8>,
}

/// Since when the server keeps it, and until when it waits (seconds).
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct RequestKept {
    pub at: i64,
    pub expires: i64,
}

/// `GET /v2/teams/{t}/requests`, an administrator's.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WaitingRequests {
    pub requests: Vec<WaitingRequest>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WaitingRequest {
    #[serde(with = "serde_bytes")]
    pub id: Vec<u8>,
    /// The device that asks: the one its KeyPackage must name.
    #[serde(with = "serde_bytes")]
    pub device: Vec<u8>,
    pub gen: u32,
    #[serde(with = "serde_bytes")]
    pub key_package: Vec<u8>,
    #[serde(with = "serde_bytes")]
    pub intro: Vec<u8>,
    #[serde(with = "serde_bytes")]
    pub mac: Vec<u8>,
    pub at: i64,
    /// Its account is in a team of this server already.
    pub known: bool,
}

/// `POST /v2/teams/{t}/requests/{r}/accept`: the commit, the Welcome and the membership, together or not at all.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RequestAccept {
    pub epoch: u64,
    #[serde(with = "serde_bytes")]
    pub commit: Vec<u8>,
    #[serde(with = "serde_bytes")]
    pub welcome: Vec<u8>,
    pub role: Role,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct RequestAccepted {
    pub commit: u64,
    pub welcome: u64,
}

/// `POST /v2/teams/{t}/requests/{r}/refuse`.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct RequestRefuse {
    /// Its account asks this team no more.
    #[serde(default)]
    pub block: bool,
    /// This device put it aside unseen: it does not prove the code.
    #[serde(default)]
    pub mac_failed: bool,
}

/// A device of the account.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AccountDeviceInfo {
    #[serde(with = "serde_bytes")]
    pub id: Vec<u8>,
    #[serde(with = "serde_bytes")]
    pub public_key: Vec<u8>,
    pub revoked: bool,
    #[serde(default)]
    pub seen: Option<i64>,
    /// Added, its words not compared yet (ESC-909): it has no right.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pending: bool,
}

/// A team of the device, and its role there on the server.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TeamInfo {
    #[serde(with = "serde_bytes")]
    pub team: Vec<u8>,
    pub role: Role,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ChallengeRequest {
    #[serde(with = "serde_bytes")]
    pub device: Vec<u8>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ChallengeResponse {
    #[serde(with = "serde_bytes")]
    pub challenge: Vec<u8>,
    pub expires_in: u64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SessionRequest {
    #[serde(with = "serde_bytes")]
    pub device: Vec<u8>,
    #[serde(with = "serde_bytes")]
    pub challenge: Vec<u8>,
    #[serde(with = "serde_bytes")]
    pub signature: Vec<u8>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct TokenResponse {
    pub token: String,
    pub expires_in: u64,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct EnrollmentRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_in: Option<u64>,
    /// The SHA-256 of a token this device made (an invitation's, `invite::server_token`): the server registers it.
    #[serde(default, with = "opt_bytes", skip_serializing_if = "Option::is_none")]
    pub token_hash: Option<Vec<u8>>,
    /// The device whose invitation it is, when an administrator registers a member's (ESC-914): the invitation ends
    /// with that device's place in the team. 409 `asker_gone` when it has none any more.
    #[serde(default, with = "opt_bytes", skip_serializing_if = "Option::is_none")]
    pub device: Option<Vec<u8>>,
}

/// `POST /v2/teams/{t}/members/remove` (ESC-914): the devices of the person taken out, as the team's group knows them.
/// The server takes out every device of their accounts.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct MemberRemove {
    pub devices: Vec<serde_bytes::ByteBuf>,
}

/// The devices that were still in the team, and those still in it that came by an invitation of the person.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct MemberRemoved {
    pub removed: Vec<serde_bytes::ByteBuf>,
    pub invited: Vec<serde_bytes::ByteBuf>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Registered {
    pub expires_in: u64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct RoleRequest {
    pub role: Role,
}

/// `PUT /v2/teams/{t}/code` (MT-5): the team code's lookup (never the code), its sealed card, the expiry (seconds),
/// the arrival role.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CodePut {
    #[serde(with = "serde_bytes")]
    pub lookup: Vec<u8>,
    #[serde(with = "serde_bytes")]
    pub card: Vec<u8>,
    #[serde(default)]
    pub expires: Option<i64>,
    pub role: Role,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CodeKept {
    pub replaced: bool,
}

/// `GET /v2/codes/{lookup}`: the team the code is for, and its card, sealed.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CodeCard {
    #[serde(with = "serde_bytes")]
    pub team: Vec<u8>,
    #[serde(with = "serde_bytes")]
    pub card: Vec<u8>,
    #[serde(default)]
    pub expires: Option<i64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TokenAlertInfo {
    #[serde(with = "serde_bytes")]
    pub token_hash: Vec<u8>,
    pub used_at: i64,
    pub reused_at: i64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct TokenAlerts {
    pub alerts: Vec<TokenAlertInfo>,
}

/// An enrolment token of the team that may still serve: its SHA-256 (what cancels it), the device that made it (none on
/// a token made before the server kept it), and when.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EnrollmentInfo {
    #[serde(with = "serde_bytes")]
    pub token_hash: Vec<u8>,
    #[serde(default, with = "opt_bytes", skip_serializing_if = "Option::is_none")]
    pub by: Option<Vec<u8>>,
    pub created_at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<i64>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Enrollments {
    pub enrollments: Vec<EnrollmentInfo>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct PairOpen {
    #[serde(with = "serde_bytes")]
    pub message: Vec<u8>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct PairOpened {
    pub slot: String,
    pub expires_in: u64,
    /// A slot of an account (ESC-909): the device that enters by it has no right until it is admitted. A server of
    /// before says nothing: no device is added there.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pending: bool,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct PairMessage {
    #[serde(with = "serde_bytes")]
    pub message: Vec<u8>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct PairTry {
    #[serde(with = "serde_bytes")]
    pub message: Vec<u8>,
    #[serde(with = "serde_bytes")]
    pub confirm: Vec<u8>,
}

/// The token of the new device's try (SR2-05): what takes the answer.
#[derive(Debug, Serialize, Deserialize)]
pub struct PairTried {
    pub token: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct PairTake {
    pub token: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct PairAnswer {
    #[serde(with = "serde_bytes")]
    pub sealed: Vec<u8>,
}

/// MT-8: the answer of an account's slot, and its grant: the SHA-256 of the token the sealed answer holds, and the
/// teams of the device that the new one enters.
#[derive(Debug, Serialize, Deserialize)]
pub struct AccountPairAnswer {
    #[serde(with = "serde_bytes")]
    pub sealed: Vec<u8>,
    #[serde(with = "serde_bytes")]
    pub token_hash: Vec<u8>,
    pub teams: Vec<serde_bytes::ByteBuf>,
    /// This client admits the device it adds (ESC-909).
    #[serde(default)]
    pub admits: bool,
}

/// ESC-909: a device added, given up: its id when it had entered.
#[derive(Debug, Serialize, Deserialize)]
pub struct AccountEntryEnded {
    #[serde(default, with = "opt_bytes", skip_serializing_if = "Option::is_none")]
    pub device: Option<Vec<u8>>,
}

/// MT-8: the new device enters the account, with the token of the sealed answer and its key for the server.
#[derive(Debug, Serialize, Deserialize)]
pub struct AccountDeviceRequest {
    pub token: String,
    #[serde(with = "serde_bytes")]
    pub public_key: Vec<u8>,
}

/// MT-8: the new device, in its account and in its teams there, each with its role.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AccountDeviceAdded {
    #[serde(with = "serde_bytes")]
    pub account: Vec<u8>,
    #[serde(with = "serde_bytes")]
    pub device: Vec<u8>,
    pub teams: Vec<TeamInfo>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DeviceInfo {
    #[serde(with = "serde_bytes")]
    pub id: Vec<u8>,
    #[serde(with = "serde_bytes")]
    pub public_key: Vec<u8>,
    pub role: Role,
    pub revoked: bool,
    /// A live connection of it is open now (TS-15). Absent from a server of before: false.
    #[serde(default)]
    pub online: bool,
    /// The day it last opened a session (TU-2): seconds since the epoch at midnight UTC. Absent before its first
    /// session since the server kept it, and from a server of before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seen: Option<i64>,
    /// Its account on the server (MT-10), to name a person an operator. Absent from a server of before.
    #[serde(with = "serde_bytes", default, skip_serializing_if = "Option::is_none")]
    pub account: Option<Vec<u8>>,
    /// How it came into the team (ESC-917): given to an administrator, for a device that is in it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry: Option<DeviceEntry>,
}

/// How a device came into the team, as the server says it (ESC-917).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceEntry {
    /// The epoch of the team's stream then, and the hour (seconds, the server's): the two name this entry.
    pub epoch: u64,
    pub since: i64,
    /// Seconds since, by the server's clock.
    pub age: u64,
    /// The device whose invitation, or whose account's code, it came by.
    #[serde(with = "serde_bytes", default, skip_serializing_if = "Option::is_none")]
    pub by: Option<Vec<u8>>,
    /// By the operator's token, to recover the team: its leaf has another id than the server's.
    #[serde(default)]
    pub recovery: bool,
    /// Added to its account, its words not compared yet (ESC-909).
    #[serde(default)]
    pub waits: bool,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Devices {
    pub devices: Vec<DeviceInfo>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct AppendRequest {
    pub kind: Kind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub epoch: Option<u64>,
    #[serde(with = "serde_bytes")]
    pub payload: Vec<u8>,
    /// A write of a ticket's holder (TS-6): the claim's opaque id and its token.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fence: Option<FenceWire>,
    /// A write in the name of a lease's holder (OE-2: an entry of the team's Overseer): the lease's name and token.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lease: Option<LeaseFenceWire>,
    /// A commit of a member, of their own devices only (SR2-02): the server refuses a member's commit without it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub own: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FenceWire {
    #[serde(with = "serde_bytes")]
    pub ticket: Vec<u8>,
    pub token: u64,
}

/// A write in the name of a lease's holder (OE-2): refused `stale_token` once another machine took the lease over, or
/// its lease is over.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeaseFenceWire {
    pub name: String,
    pub token: u64,
}

/// A lease of the team, as the server keeps it (OE-2, `docs/TEAM-OVERSEER.md` §7.1): a name, the device that holds it,
/// hours (seconds of the server's clock) and the token. Nothing else.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lease {
    pub name: String,
    #[serde(default, with = "opt_bytes", skip_serializing_if = "Option::is_none")]
    pub holder: Option<Vec<u8>>,
    pub until: i64,
    pub token: u64,
    pub claimed_at: i64,
    pub renewed_at: i64,
}

/// A lease, with the server's time and the length of a lease (seconds).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LeaseAnswer {
    pub lease: Lease,
    pub now: i64,
    pub length: i64,
}

/// Who has access to a project on the server (TS-6).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccessWire {
    pub everyone: bool,
    #[serde(default)]
    pub devices: Vec<serde_bytes::ByteBuf>,
}

/// The claim of a ticket, as the server keeps it (TS-6): its opaque id, the device that holds it, until when, under
/// which token. Seconds of the server's clock.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Claim {
    #[serde(with = "serde_bytes")]
    pub ticket: Vec<u8>,
    #[serde(default, with = "opt_bytes", skip_serializing_if = "Option::is_none")]
    pub holder: Option<Vec<u8>>,
    pub until: i64,
    pub token: u64,
    pub version: u64,
    pub claimed_at: i64,
    pub renewed_at: i64,
    #[serde(default, with = "opt_bytes", skip_serializing_if = "Option::is_none")]
    pub last_holder: Option<Vec<u8>>,
    /// The device that handed it to its holder (TS-17), while the holder has not taken it yet.
    #[serde(default, with = "opt_bytes", skip_serializing_if = "Option::is_none")]
    pub handed_by: Option<Vec<u8>>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct ClaimRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected: Option<u64>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ClaimToken {
    pub token: u64,
}

/// Hands a claim to another device of the project (TS-17), under its token.
#[derive(Debug, Serialize, Deserialize)]
pub struct HandRequest {
    pub token: u64,
    #[serde(with = "serde_bytes")]
    pub to: Vec<u8>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Claims {
    pub claims: Vec<Claim>,
    pub now: i64,
    pub lease: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ClaimAnswer {
    pub claim: Claim,
    pub now: i64,
    pub lease: i64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct KeyNumber {
    pub n: u64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Appended {
    pub seq: u64,
}

/// The detail of a refused commit: the epoch the server waits for, and the entries from the commit that won.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EpochTaken {
    pub expected_epoch: u64,
    pub preceding: Vec<Entry>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Entries {
    pub entries: Vec<Entry>,
    pub more: bool,
    /// A project's stream: the number its last snapshot holds up to, when it is after `since` (start from the
    /// snapshot: its messages may be gone, after the retention).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snapshot: Option<u64>,
    /// A project's stream: the number its last snapshot holds up to, whatever `since` (SR2-01): a device past it
    /// checks it once all the same, and flags it when it does not open.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latest: Option<u64>,
}

/// A project's snapshot, as a device sends it (TS-5).
#[derive(Debug, Serialize, Deserialize)]
pub struct SnapshotPut {
    pub upto: u64,
    #[serde(with = "serde_bytes")]
    pub payload: Vec<u8>,
}

/// A project's snapshot, as the server serves it.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SnapshotInfo {
    pub upto: u64,
    #[serde(with = "serde_bytes")]
    pub device: Vec<u8>,
    pub at: i64,
    #[serde(with = "serde_bytes")]
    pub payload: Vec<u8>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SnapshotKept {
    pub pruned: u64,
}

/// The snapshot a device found unreadable (SR2-01).
#[derive(Debug, Serialize, Deserialize)]
pub struct SnapshotFlag {
    pub upto: u64,
}

/// A snapshot a device found unreadable, as the team's administrators are told (SR2-01).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UnreadableInfo {
    #[serde(with = "serde_bytes")]
    pub project: Vec<u8>,
    pub upto: u64,
    /// The device that posted it, and when.
    #[serde(with = "serde_bytes")]
    pub device: Vec<u8>,
    pub at: i64,
    /// The first device that found it unreadable, and when.
    #[serde(with = "serde_bytes")]
    pub flagged_by: Vec<u8>,
    pub flagged_at: i64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct UnreadableSnapshots {
    pub snapshots: Vec<UnreadableInfo>,
}

/// An entry the server's operator removed from a stream (`escouade-team-server drop-entry`, SR2-02): what tells the
/// hole from a rollback.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DroppedInfo {
    /// The project's stream, None for the team's.
    #[serde(with = "serde_bytes", default, skip_serializing_if = "Option::is_none")]
    pub project: Option<Vec<u8>>,
    pub seq: u64,
    pub kind: Kind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub epoch: Option<u64>,
    /// The device that wrote it, and when.
    #[serde(with = "serde_bytes")]
    pub device: Vec<u8>,
    pub written_at: i64,
    /// The SHA-256 of the entry as it was served (its CBOR): the digest a device keeps of the last entry it read.
    #[serde(with = "serde_bytes")]
    pub digest: Vec<u8>,
    /// When the operator removed it.
    pub at: i64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct DroppedEntries {
    pub dropped: Vec<DroppedInfo>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Usage {
    pub used: u64,
    pub quota: u64,
    pub max_file: u64,
    pub max_entry: u64,
}

// === The server itself, for its owner and its operators (MT-2, MT-10, `docs/TEAM-MULTI.md` §5.4, §13) ===

/// A role of an account on the server.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServerRole {
    Owner,
    Operator,
    /// Allowed to make teams, nothing of the server's management.
    Creator,
}

/// Who may make a team (M1-C).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Creators {
    /// The owner, the operators and the accounts named.
    Allowed,
    Anyone,
}

/// How an account comes to exist (M2-A).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Signup {
    Gesture,
}

/// The policy and the quotas, and what the server keeps.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PolicyWire {
    pub creators: Creators,
    pub signup: Signup,
    pub team_bytes: u64,
    pub server_bytes: u64,
    pub max_teams: u32,
    pub teams_per_account: u32,
    /// The largest file; None from a server of before MT-10, or left as it is on a write.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_file: Option<u64>,
    #[serde(default)]
    pub used_bytes: u64,
    #[serde(default)]
    pub teams: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RoleWire {
    #[serde(with = "serde_bytes")]
    pub account: Vec<u8>,
    pub role: ServerRole,
    pub since: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Roles {
    pub you: ServerRole,
    pub roles: Vec<RoleWire>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct RoleChange {
    #[serde(with = "serde_bytes")]
    pub account: Vec<u8>,
    pub on: bool,
}

/// A team as the owner and the operators see it: never a name nor a content.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TeamWire {
    #[serde(with = "serde_bytes")]
    pub id: Vec<u8>,
    pub created_at: i64,
    #[serde(with = "serde_bytes", default, skip_serializing_if = "Option::is_none")]
    pub created_by: Option<Vec<u8>>,
    pub accounts: u64,
    pub devices: u64,
    pub bytes: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suspended_at: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quota: Option<u64>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Teams {
    pub teams: Vec<TeamWire>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct TeamQuota {
    #[serde(default)]
    pub quota: Option<u64>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Erase {
    pub confirm: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CertificateRotated {
    #[serde(with = "serde_bytes")]
    pub old: Vec<u8>,
    #[serde(with = "serde_bytes")]
    pub new: Vec<u8>,
    pub at: u64,
}

/// A recovery asked: the team, and the SHA-256 of the token this device drew (the token itself never leaves before it
/// enrols).
#[derive(Debug, Serialize, Deserialize)]
pub struct RecoveryAsk {
    #[serde(with = "serde_bytes")]
    pub team: Vec<u8>,
    #[serde(with = "serde_bytes")]
    pub token_hash: Vec<u8>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct RecoveryLook {
    #[serde(with = "serde_bytes")]
    pub token_hash: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecoveryAnswer {
    Waiting,
    Granted,
    Refused,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct RecoveryState {
    pub state: RecoveryAnswer,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RecoveryAsked {
    #[serde(with = "serde_bytes")]
    pub token_hash: Vec<u8>,
    #[serde(with = "serde_bytes")]
    pub team: Vec<u8>,
    pub at: i64,
}

/// An entry an administrator asks the operator to remove.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EntryAsked {
    #[serde(with = "serde_bytes")]
    pub team: Vec<u8>,
    #[serde(with = "serde_bytes", default, skip_serializing_if = "Option::is_none")]
    pub project: Option<Vec<u8>>,
    pub seq: u64,
    pub kind: Kind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub epoch: Option<u64>,
    #[serde(with = "serde_bytes")]
    pub device: Vec<u8>,
    pub written_at: i64,
    pub size: u64,
    #[serde(with = "serde_bytes")]
    pub digest: Vec<u8>,
    #[serde(with = "serde_bytes")]
    pub asked_by: Vec<u8>,
    pub asked_at: i64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ServerAsked {
    pub recoveries: Vec<RecoveryAsked>,
    pub entries: Vec<EntryAsked>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct RecoverySettle {
    #[serde(with = "serde_bytes")]
    pub token_hash: Vec<u8>,
    pub grant: bool,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct EntryReport {
    #[serde(with = "serde_bytes", default, skip_serializing_if = "Option::is_none")]
    pub project: Option<Vec<u8>>,
    pub seq: u64,
    #[serde(with = "serde_bytes")]
    pub digest: Vec<u8>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct EntrySettle {
    #[serde(with = "serde_bytes")]
    pub team: Vec<u8>,
    #[serde(with = "serde_bytes", default, skip_serializing_if = "Option::is_none")]
    pub project: Option<Vec<u8>>,
    pub seq: u64,
    #[serde(with = "serde_bytes")]
    pub digest: Vec<u8>,
    pub remove: bool,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct EntriesAsked {
    pub entries: Vec<EntryAsked>,
}

/// What the administrators of a team signed of the server's certificate (`escouade_team_crypto::ServerCert`, in CBOR).
#[derive(Debug, Serialize, Deserialize)]
pub struct Passages {
    pub signed: Vec<serde_bytes::ByteBuf>,
}

/// The public half of the server's audit key.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ServerAuditKey {
    pub emitter: String,
    pub public_key: String,
    pub keys: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ServerCertificateInfo {
    #[serde(with = "serde_bytes")]
    pub fingerprint: Vec<u8>,
    pub names: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotated_at: Option<u64>,
}

/// What is in force of the deployment's configuration.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ServerConfigInfo {
    pub version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub listen: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tls: Option<String>,
    pub behind_proxy: bool,
    pub database: String,
    pub files: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub s3: Option<String>,
    pub audit: Vec<String>,
    pub audit_ip: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub certificate: Option<ServerCertificateInfo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backup_at: Option<i64>,
}

/// How a server is updated.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpdateWay {
    Program,
    Staged,
    Image,
    Coolify,
    None,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ServerUpdateInfo {
    pub current: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latest: Option<String>,
    pub newer: bool,
    pub way: UpdateWay,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct ServerUpdateAsk {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ServerUpdated {
    pub from: String,
    pub to: String,
    pub restarts: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransferStep {
    #[default]
    None,
    Receiving,
    Working,
    Done,
    Failed,
}

/// Where a backup or a restoration of the server is.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ServerTransfer {
    pub step: TransferStep,
    pub size: u64,
    pub received: u64,
    pub teams: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct RestoreBegin {
    pub size: u64,
}

/// A refusal: a stable `error`, a message, and a detail for some.
#[derive(Debug, Deserialize)]
pub struct Problem {
    pub error: String,
    #[serde(default)]
    pub message: String,
    #[serde(default)]
    pub detail: Option<ciborium::Value>,
}

/// A frame of `/v2/live`.
#[derive(Debug, Deserialize)]
pub struct Frame {
    /// `team`, `project`, `claim`, `request` (the requests to enter the team changed, or this device's was answered),
    /// `lagged` or `left` (the device taken out of the team).
    pub stream: String,
    /// The team it is of (protocol 2): the live connection is the device's, for all its teams on the server.
    #[serde(default, with = "opt_bytes")]
    pub team: Option<Vec<u8>>,
    #[serde(default, with = "opt_bytes")]
    pub project: Option<Vec<u8>>,
    #[serde(default)]
    pub entry: Option<Entry>,
    /// A `claim` frame (TS-6): a ticket taken, renewed or given back.
    #[serde(default)]
    pub claim: Option<Claim>,
}

mod opt_bytes {
    pub fn serialize<S: serde::Serializer>(v: &Option<Vec<u8>>, s: S) -> Result<S::Ok, S::Error> {
        match v {
            Some(b) => s.serialize_bytes(b),
            None => s.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: serde::Deserializer<'de>>(
        d: D,
    ) -> Result<Option<Vec<u8>>, D::Error> {
        let v: Option<serde_bytes::ByteBuf> = serde::Deserialize::deserialize(d)?;
        Ok(v.map(|b| b.into_vec()))
    }
}

/// What a device writes in the team's stream beside the commits, in CBOR. The server keeps and numbers it, and reads
/// none of it: the links and the wraps are encrypted, a beacon carries an epoch and a hash, a request and a Welcome
/// prove themselves to the device that reads them (`invite.rs`).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "t", content = "v", rename_all = "snake_case")]
pub enum TeamMessage {
    History(HistoryLink),
    /// The recovery wrap of an epoch, with the group's id it is sealed for (the holder of the words reads it back
    /// from the stream, with nothing but the words: TS-3).
    Recovery {
        #[serde(with = "serde_bytes")]
        group: Vec<u8>,
        wrap: RecoveryWrap,
    },
    Escrow(EscrowWrap),
    Beacon(Beacon),
    JoinRequest(JoinRequest),
    Welcome {
        #[serde(with = "hex::serde")]
        invitation: [u8; 16],
        delivery: WelcomeDelivery,
    },
    /// A member who is not an administrator on the server asks one to register the token of an invitation for their
    /// own other device (TS-3): sealed as an object of the team, signed by the member's leaf, so that an
    /// administrator knows whose it is. It carries the token's SHA-256 alone, never the invitation's secret.
    TokenRequest(SealedObject),
    /// An administrator registered the token of this SHA-256 with the server.
    TokenGranted {
        #[serde(with = "hex::serde")]
        hash: [u8; 32],
    },
    /// A device's last-resort KeyPackage (TS-5), for the groups of the projects kept to some members: signed by its
    /// leaf, checked against the team's leaves.
    KeyPackage(#[serde(with = "serde_bytes")] Vec<u8>),
    /// The Welcome of the devices added to a project's own group.
    ProjectWelcome {
        #[serde(with = "hex::serde")]
        project: [u8; 16],
        #[serde(with = "serde_bytes")]
        welcome: Vec<u8>,
    },
    /// A history link of a project's own group.
    ProjectHistory {
        #[serde(with = "hex::serde")]
        project: [u8; 16],
        link: HistoryLink,
    },
    /// The anchor of the recovery or of the escrow wraps (SR2-09), sealed by an administrator's device for another
    /// administrator's device, to the X25519 form of its leaf key (`escouade_team_crypto::anchor`).
    Anchor(AnchorGrant),
    /// An invitation cancelled because the six words of its request differed from the invitee's (SR2-08): sealed as
    /// an object of the team by the device that refused it, signed by its leaf, for the administrators to be told.
    Refused(SealedObject),
    /// A member leaves the team (MT-4): sealed as an object of the team, signed by the leaf of one of their devices,
    /// before the server takes their devices out. A device does not take its own leaf out of an MLS group: an
    /// administrator's device makes the commit ([`crate::Team::serve`]), once the server shows every device of the
    /// member out.
    Leave(SealedObject),
}

/// What a [`TeamMessage::Leave`] holds, once opened: the member who leaves, its author's own.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeaveBody {
    pub leaving: escouade_team_crypto::MemberId,
    /// When, seconds since the epoch.
    pub at: u64,
}

/// What a [`TeamMessage::Refused`] holds, once opened.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RefusedBody {
    #[serde(with = "hex::serde")]
    pub invitation: [u8; 16],
    pub purpose: escouade_team_crypto::Purpose,
    /// When, seconds since the epoch.
    pub at: u64,
    /// For a request made with the team code (MT-6): the name its author gave.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asker: Option<String>,
}

/// What a [`TeamMessage::TokenRequest`] holds, once opened.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenRequestBody {
    #[serde(with = "hex::serde")]
    pub invitation: [u8; 16],
    #[serde(with = "hex::serde")]
    pub hash: [u8; 32],
    pub expires_in: u64,
    /// What the invitation lets in: the administrator checks that its author may make it.
    pub purpose: escouade_team_crypto::Purpose,
}

pub fn encode<T: Serialize>(value: &T) -> Vec<u8> {
    let mut out = Vec::new();
    ciborium::into_writer(value, &mut out).expect("CBOR encodes into memory");
    out
}

/// Decodes CBOR. Its text strings are read whole: ciborium's scratch buffer (4 KiB by default) would refuse a longer
/// one, and the hexadecimal of a GroupInfo (a recovery wrap) or a Welcome is longer as soon as the team grows. The
/// buffer is the size of what is read, which the server already bounds (an entry, a page).
pub fn decode<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> Result<T, String> {
    let mut scratch = vec![0u8; bytes.len().max(64)];
    ciborium::de::from_reader_with_buffer(bytes, &mut scratch).map_err(|e| e.to_string())
}

// ---------- the claim of a new server (MT-2, `docs/TEAM-MULTI.md` §5) ----------

/// `POST /v2/claim/challenge`: what the owner's key signs, and the proof of the certificate (its fingerprint and its
/// MAC under `ESCOUADE_CLAIM_KEY`) when the server holds its own.
#[derive(Debug, Serialize, Deserialize)]
pub struct ClaimChallenge {
    pub kind: String,
    #[serde(with = "serde_bytes")]
    pub server: Vec<u8>,
    #[serde(with = "serde_bytes")]
    pub challenge: Vec<u8>,
    pub expires_in: u64,
    #[serde(default, with = "serde_bytes", skip_serializing_if = "Option::is_none")]
    pub fingerprint: Option<Vec<u8>>,
    #[serde(default, with = "serde_bytes", skip_serializing_if = "Option::is_none")]
    pub mac: Option<Vec<u8>>,
    /// The MAC of the fingerprint under `ESCOUADE_SETUP_KEY` (ESC-977), when that key waits.
    #[serde(default, with = "serde_bytes", skip_serializing_if = "Option::is_none")]
    pub setup_mac: Option<Vec<u8>>,
}

/// `POST /v2/claim`: the address typed, the public key of the device that becomes the owner's, and the challenge
/// signed by the owner's key, or proved by the setup key (`setup`, ESC-977), or the claim code of the log.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct ServerClaimRequest {
    pub address: String,
    #[serde(with = "serde_bytes")]
    pub public_key: Vec<u8>,
    #[serde(default, with = "serde_bytes", skip_serializing_if = "Option::is_none")]
    pub challenge: Option<Vec<u8>>,
    #[serde(default, with = "serde_bytes", skip_serializing_if = "Option::is_none")]
    pub signature: Option<Vec<u8>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    #[serde(default, with = "serde_bytes", skip_serializing_if = "Option::is_none")]
    pub setup: Option<Vec<u8>>,
}

/// The server taken: the owner's account and device, the server's id, and the proof of its certificate.
#[derive(Debug, Serialize, Deserialize)]
pub struct Claimed {
    #[serde(with = "serde_bytes")]
    pub account: Vec<u8>,
    #[serde(with = "serde_bytes")]
    pub device: Vec<u8>,
    #[serde(with = "serde_bytes")]
    pub server: Vec<u8>,
    #[serde(default, with = "serde_bytes", skip_serializing_if = "Option::is_none")]
    pub fingerprint: Option<Vec<u8>>,
    #[serde(default, with = "serde_bytes", skip_serializing_if = "Option::is_none")]
    pub mac: Option<Vec<u8>>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use escouade_team_crypto::recovery::{RecoveryWrap, Sealed, WrapSignatures};

    fn signed() -> WrapSignatures {
        WrapSignatures {
            team: [3; 32],
            signer: vec![4; 32],
            signature: vec![5; 64],
            anchor: vec![6; 64],
        }
    }

    #[test]
    fn the_team_messages_round_trip() {
        let m = TeamMessage::Recovery {
            group: vec![1, 2, 3],
            wrap: RecoveryWrap {
                epoch: 4,
                sealed: Sealed {
                    kem_output: vec![5; 32],
                    ciphertext: vec![6; 40],
                },
                signed: signed(),
            },
        };
        let back: TeamMessage = decode(&encode(&m)).unwrap();
        assert!(
            matches!(back, TeamMessage::Recovery { group, wrap } if group == vec![1, 2, 3] && wrap.epoch == 4)
        );
        // A long one: the hexadecimal of a GroupInfo is past ciborium's 4 KiB.
        let long = TeamMessage::Escrow(escouade_team_crypto::recovery::EscrowWrap {
            epoch: 1,
            sealed: Sealed {
                kem_output: vec![1; 32],
                ciphertext: vec![2; 20_000],
            },
            signed: signed(),
        });
        assert!(
            matches!(decode::<TeamMessage>(&encode(&long)).unwrap(), TeamMessage::Escrow(w) if w.sealed.ciphertext.len() == 20_000)
        );
        let grant = TeamMessage::Anchor(AnchorGrant {
            device: [8; 16],
            anchor: vec![9; 32],
            sealed: Sealed {
                kem_output: vec![1; 32],
                ciphertext: vec![2; 48],
            },
        });
        assert!(
            matches!(decode::<TeamMessage>(&encode(&grant)).unwrap(), TeamMessage::Anchor(g) if g.device == [8; 16] && g.anchor == vec![9; 32])
        );
        let g = TeamMessage::TokenGranted { hash: [7; 32] };
        assert!(
            matches!(decode::<TeamMessage>(&encode(&g)).unwrap(), TeamMessage::TokenGranted { hash } if hash == [7; 32])
        );
    }
}
