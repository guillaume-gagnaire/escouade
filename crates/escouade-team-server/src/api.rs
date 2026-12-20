//! The routes of the API, protocol 2 (`docs/TEAM-MULTI.md` §10.1). Every one but `/healthz`, the enrolment by a token,
//! the two steps of the signed challenge and the new device's steps of the pairing relay asks for a session: the
//! device's alone (`auth::Signed`) outside a team, and its membership of the team besides (`auth::Authed`) under
//! `/v2/teams/{team}/`, where a device outside the team is answered 404.

use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::body::{Body, Bytes};
use axum::extract::{Path, Query, Request, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use futures_util::{StreamExt as _, TryStreamExt as _};
use serde::{Deserialize, Serialize};

use crate::auth::{self, Authed, Signed};
use crate::config::commit_reserve;
use crate::db::{
    lease_name_ok, Claim, ClaimAsk, Enrollee, Entry, EntryOf, Fence, Kind, Lease, LeaseAsk,
    LeaseFence, NewEntry, Page, Quotas, RequestState, Role, Snapshot, StoreError, StoredFile,
    Stream,
};
use crate::files::{BlobError, WINDOW};
use crate::live::Event;
use crate::metrics::Metrics;
use crate::transport::budget::{Lane, Room};
use crate::transport::listen::SEND_BUFFER;
use crate::transport::{body, cbor, Cbor, Problem};
use crate::util::{id_from, id_from_hex, new_token, now, token_hash, Id};
use crate::{ClientIp, Shared};
use escouade_audit::event::SessionRefusal;

/// The bodies, as they travel (CBOR). Public for the client to come (TS-2) and the tests.
pub mod wire {
    use super::*;

    #[derive(Debug, Serialize, Deserialize)]
    pub struct EnrollRequest {
        pub token: String,
        #[serde(with = "serde_bytes")]
        pub public_key: Vec<u8>,
    }

    /// The device enrolled: its team, its id, its role there, and its account (protocol 2).
    #[derive(Debug, Serialize, Deserialize)]
    pub struct EnrollResponse {
        #[serde(with = "serde_bytes")]
        pub team: Vec<u8>,
        #[serde(with = "serde_bytes")]
        pub device: Vec<u8>,
        pub role: Role,
        #[serde(with = "serde_bytes")]
        pub account: Vec<u8>,
    }

    /// `POST /v2/teams` (MT-4): the key of a device the server does not know yet, its account made with the team when the
    /// policy is open to every account; none with a session.
    #[derive(Debug, Default, Serialize, Deserialize)]
    pub struct CreateTeamRequest {
        #[serde(default, with = "opt_bytes", skip_serializing_if = "Option::is_none")]
        pub public_key: Option<Vec<u8>>,
    }

    /// `GET /v2/me`: the account of the device signed in, its devices, and its teams with its role in each (the
    /// device's own memberships), and its requests to enter a team (MT-6).
    #[derive(Debug, Serialize, Deserialize)]
    pub struct Me {
        #[serde(with = "serde_bytes")]
        pub account: Vec<u8>,
        #[serde(with = "serde_bytes")]
        pub device: Vec<u8>,
        pub devices: Vec<AccountDeviceInfo>,
        pub teams: Vec<TeamInfo>,
        /// The requests of the device (MT-6): those that wait, and those answered for less than seven days.
        #[serde(default)]
        pub requests: Vec<OwnRequestInfo>,
    }

    /// A request of the device signed in, and where it stands.
    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct OwnRequestInfo {
        #[serde(with = "serde_bytes")]
        pub team: Vec<u8>,
        #[serde(with = "serde_bytes")]
        pub id: Vec<u8>,
        /// When the server kept it (seconds since 1970).
        pub at: i64,
        pub state: RequestState,
    }

    /// `POST /v2/accounts` (MT-6, M2-A): a new device's key, and the lookup of a code in force, without which no
    /// account is made.
    #[derive(Debug, Serialize, Deserialize)]
    pub struct AccountAsk {
        #[serde(with = "serde_bytes")]
        pub public_key: Vec<u8>,
        #[serde(with = "serde_bytes")]
        pub lookup: Vec<u8>,
    }

    /// The account made, and its first device.
    #[derive(Debug, Serialize, Deserialize)]
    pub struct AccountMade {
        #[serde(with = "serde_bytes")]
        pub account: Vec<u8>,
        #[serde(with = "serde_bytes")]
        pub device: Vec<u8>,
    }

    /// `POST /v2/teams/{t}/requests` (MT-6): a request to enter by the code. The server reads its lookup, the rest is
    /// the administrators' devices' to check: the MAC binds the KeyPackage and the sealed presentation to the code.
    #[derive(Debug, Serialize, Deserialize)]
    pub struct RequestPost {
        #[serde(with = "serde_bytes")]
        pub id: Vec<u8>,
        #[serde(with = "serde_bytes")]
        pub lookup: Vec<u8>,
        /// The code's generation.
        pub gen: u32,
        #[serde(with = "serde_bytes")]
        pub key_package: Vec<u8>,
        /// The name and the message, sealed to the requests key of the team.
        #[serde(with = "serde_bytes")]
        pub intro: Vec<u8>,
        #[serde(with = "serde_bytes")]
        pub mac: Vec<u8>,
    }

    /// The request kept: since when, and until when it waits.
    #[derive(Debug, Serialize, Deserialize)]
    pub struct RequestKept {
        pub at: i64,
        pub expires: i64,
    }

    /// `GET /v2/teams/{t}/requests`: the requests that wait, for an administrator's device to check.
    #[derive(Debug, Serialize, Deserialize)]
    pub struct WaitingRequests {
        pub requests: Vec<WaitingRequest>,
    }

    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct WaitingRequest {
        #[serde(with = "serde_bytes")]
        pub id: Vec<u8>,
        /// The device that asks, on the server: the one its KeyPackage must name.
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
        /// Its account is in a team of this server already (never which).
        pub known: bool,
    }

    /// `POST /v2/teams/{t}/requests/{r}/accept`: the commit that adds the device, the Welcome that goes with it, the
    /// role of its membership: all of it or nothing.
    #[derive(Debug, Serialize, Deserialize)]
    pub struct RequestAccept {
        pub epoch: u64,
        #[serde(with = "serde_bytes")]
        pub commit: Vec<u8>,
        #[serde(with = "serde_bytes")]
        pub welcome: Vec<u8>,
        pub role: Role,
    }

    /// The numbers of the two entries in the team's stream.
    #[derive(Debug, Serialize, Deserialize)]
    pub struct RequestAccepted {
        pub commit: u64,
        pub welcome: u64,
    }

    /// `POST /v2/teams/{t}/requests/{r}/refuse`.
    #[derive(Debug, Default, Serialize, Deserialize)]
    pub struct RequestRefuse {
        /// Its account asks this team no more.
        #[serde(default)]
        pub block: bool,
        /// The administrator's device put it aside unseen: it does not prove the code.
        #[serde(default)]
        pub mac_failed: bool,
    }

    /// A device of the account.
    #[derive(Debug, Serialize, Deserialize)]
    pub struct AccountDeviceInfo {
        #[serde(with = "serde_bytes")]
        pub id: Vec<u8>,
        #[serde(with = "serde_bytes")]
        pub public_key: Vec<u8>,
        pub revoked: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub seen: Option<i64>,
        /// Added, its words not compared yet (ESC-909): it has no right.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        pub pending: bool,
    }

    /// A team of the device signed in, and its role there on the server.
    #[derive(Debug, Serialize, Deserialize)]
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
        #[serde(default)]
        pub expires_in: Option<u64>,
        /// The SHA-256 of a token the client made itself (TS-3: the invitation's, derived from the secret after the
        /// `#`, which the server never sees). The answer then carries no token.
        #[serde(default, with = "opt_bytes", skip_serializing_if = "Option::is_none")]
        pub token_hash: Option<Vec<u8>>,
        /// The device this invitation is of, when an administrator registers a member's (ESC-914): it ends with that
        /// device's place in the team, and 409 `asker_gone` when it has none any more.
        #[serde(default, with = "opt_bytes", skip_serializing_if = "Option::is_none")]
        pub device: Option<Vec<u8>>,
    }

    /// `POST /v2/teams/{t}/members/remove` (ESC-914): the devices of the person the team's group knows. The server
    /// takes out every device of their accounts.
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

    /// The token's SHA-256 the administrator gave, registered.
    #[derive(Debug, Serialize, Deserialize)]
    pub struct Registered {
        pub expires_in: u64,
    }

    #[derive(Debug, Serialize, Deserialize)]
    pub struct RoleRequest {
        pub role: Role,
    }

    /// `PUT /v2/teams/{t}/code` (MT-5): the team code's lookup (16 bytes, HKDF of the code: never the code), its card
    /// sealed under the code, the arrival role and the expiry (seconds since 1970, None for never).
    #[derive(Debug, Serialize, Deserialize)]
    pub struct CodePut {
        #[serde(with = "serde_bytes")]
        pub lookup: Vec<u8>,
        #[serde(with = "serde_bytes")]
        pub card: Vec<u8>,
        #[serde(default)]
        pub expires: Option<i64>,
        pub role: Role,
    }

    /// The code set: whether it replaced the one before (whose lookup no longer finds anything).
    #[derive(Debug, Serialize, Deserialize)]
    pub struct CodeKept {
        pub replaced: bool,
    }

    /// `GET /v2/codes/{lookup}`: the team the code is for, and its card, sealed (opened by the code alone).
    #[derive(Debug, Serialize, Deserialize)]
    pub struct CodeCard {
        #[serde(with = "serde_bytes")]
        pub team: Vec<u8>,
        #[serde(with = "serde_bytes")]
        pub card: Vec<u8>,
        #[serde(default)]
        pub expires: Option<i64>,
    }

    /// A token used again after its first use: the SHA-256 the administrator registered, and when.
    #[derive(Debug, Serialize, Deserialize)]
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

    /// An enrolment token that may still serve: its SHA-256 (what cancels it), the device that made it (none on a token
    /// made before the server kept it), and when.
    #[derive(Debug, Serialize, Deserialize)]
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
        /// A slot of an account (ESC-909): the device that enters by it waits, without any right, until it is admitted.
        /// A server of before says nothing: the client adds no device there.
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

    /// The token of a try (SR2-05): what takes the answer.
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
        /// The device that answers knows the new one waits until it says it admitted (ESC-909): an app of before would
        /// leave it without a right.
        #[serde(default)]
        pub admits: bool,
    }

    /// ESC-909: what a device added became once given up: its id when it had entered.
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
    #[derive(Debug, Serialize, Deserialize)]
    pub struct AccountDeviceAdded {
        #[serde(with = "serde_bytes")]
        pub account: Vec<u8>,
        #[serde(with = "serde_bytes")]
        pub device: Vec<u8>,
        pub teams: Vec<TeamInfo>,
    }

    pub mod opt_bytes {
        pub fn serialize<S: serde::Serializer>(
            v: &Option<Vec<u8>>,
            s: S,
        ) -> Result<S::Ok, S::Error> {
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

    #[derive(Debug, Serialize, Deserialize)]
    pub struct DeviceInfo {
        #[serde(with = "serde_bytes")]
        pub id: Vec<u8>,
        #[serde(with = "serde_bytes")]
        pub public_key: Vec<u8>,
        pub role: Role,
        pub revoked: bool,
        /// A live connection of it is open now (TS-15: « sur combien de postes en ligne »). Absent from a server of
        /// before: false.
        #[serde(default)]
        pub online: bool,
        /// The day it last opened a session (TU-2): seconds since the epoch at midnight UTC. Absent before its first
        /// session since the server kept it, and from a server of before.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub seen: Option<i64>,
        /// Its account on the server (MT-10): « Gérer le serveur » names a person of the team an operator by it. The
        /// team sees the device's id already, the same in each of the account's teams.
        #[serde(default, with = "opt_bytes", skip_serializing_if = "Option::is_none")]
        pub account: Option<Vec<u8>>,
        /// How it came into the team, to an administrator alone, for a device that is in it (ESC-917).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub entry: Option<DeviceEntry>,
    }

    /// How a device came into the team: what an administrator's device tells one that enters from one that has nothing
    /// to do there any more by (ESC-917).
    #[derive(Debug, Serialize, Deserialize)]
    pub struct DeviceEntry {
        /// The epoch of the team's stream then, and the hour (seconds): the two name this entry (`revoke`).
        pub epoch: u64,
        pub since: i64,
        /// Seconds since, by the server's clock.
        pub age: u64,
        /// The device whose invitation, or whose account's code, it came by.
        #[serde(default, with = "opt_bytes", skip_serializing_if = "Option::is_none")]
        pub by: Option<Vec<u8>>,
        /// By the operator's token, to recover the team.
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
        /// A write of a ticket's holder (TS-6): the claim's opaque id and the token it holds it under. Refused (409
        /// `stale_token`) when the token is no longer the current one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub fence: Option<FenceWire>,
        /// A write that says it is the holder's of a lease of the team (OE-2: an entry of the team's Overseer): the
        /// lease's name and token. Refused (409 `stale_token`, the lease as detail) when the token is no longer the
        /// current one, or its lease is over.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub lease: Option<LeaseFenceWire>,
        /// A commit says, in clear, that it changes its member's own devices only (SR2-02): a member's commit is
        /// refused without it (403). The devices check the same, signed inside the commit.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        pub own: bool,
    }

    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct FenceWire {
        #[serde(with = "serde_bytes")]
        pub ticket: Vec<u8>,
        pub token: u64,
    }

    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct LeaseFenceWire {
        pub name: String,
        pub token: u64,
    }

    /// A lease of the team (OE-2), with the server's time and the length of a lease (seconds).
    #[derive(Debug, Serialize, Deserialize)]
    pub struct LeaseAnswer {
        pub lease: Lease,
        pub now: i64,
        pub length: i64,
    }

    /// Who has access to a project (TS-6): every device of the team, or those listed.
    #[derive(Clone, Debug, Default, Serialize, Deserialize)]
    pub struct AccessWire {
        pub everyone: bool,
        #[serde(default)]
        pub devices: Vec<serde_bytes::ByteBuf>,
    }

    /// Takes a ticket as it was at `expected` (its claim's version), when given.
    #[derive(Debug, Default, Serialize, Deserialize)]
    pub struct ClaimRequest {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub expected: Option<u64>,
    }

    /// Renews or gives back a claim, under its token.
    #[derive(Debug, Serialize, Deserialize)]
    pub struct TokenRequest {
        pub token: u64,
    }

    /// Hands a claim to another device of the project (TS-17), under its token.
    #[derive(Debug, Serialize, Deserialize)]
    pub struct HandRequest {
        pub token: u64,
        #[serde(with = "serde_bytes")]
        pub to: Vec<u8>,
    }

    /// A project's claims, and the server's time (seconds), which the leases are counted in.
    #[derive(Debug, Serialize, Deserialize)]
    pub struct Claims {
        pub claims: Vec<Claim>,
        pub now: i64,
        /// The length of a lease (seconds).
        pub lease: i64,
    }

    /// A claim, with the server's time.
    #[derive(Debug, Serialize, Deserialize)]
    pub struct ClaimAnswer {
        pub claim: Claim,
        pub now: i64,
        pub lease: i64,
    }

    /// The next number of a project's tickets.
    #[derive(Debug, Serialize, Deserialize)]
    pub struct KeyNumber {
        pub n: u64,
    }

    #[derive(Debug, Serialize, Deserialize)]
    pub struct Appended {
        pub seq: u64,
    }

    /// The detail of a refused commit: the epoch the server waits for, and the entries from the commit that won.
    #[derive(Debug, Serialize, Deserialize)]
    pub struct EpochTaken {
        pub expected_epoch: u64,
        pub preceding: Vec<Entry>,
    }

    #[derive(Debug, Serialize, Deserialize)]
    pub struct Entries {
        pub entries: Vec<Entry>,
        pub more: bool,
        /// A project's stream: the number its last snapshot holds up to, when it is after `since` (its messages up
        /// to there are forgotten: start from the snapshot).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub snapshot: Option<u64>,
        /// A project's stream: the number its last snapshot holds up to, whatever `since` (SR2-01): a device past it
        /// checks it once all the same, and flags it when it does not open.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub latest: Option<u64>,
    }

    /// A project's snapshot, as a device sends it.
    #[derive(Debug, Serialize, Deserialize)]
    pub struct SnapshotPut {
        pub upto: u64,
        #[serde(with = "serde_bytes")]
        pub payload: Vec<u8>,
    }

    /// A project's snapshot, as the server serves it.
    #[derive(Debug, Serialize, Deserialize)]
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
        /// The messages of the stream forgotten at once: none since SR2-01 (they stay for the retention, then go
        /// when no device flagged the snapshot).
        pub pruned: u64,
    }

    /// The snapshot a device found unreadable (SR2-01).
    #[derive(Debug, Serialize, Deserialize)]
    pub struct SnapshotFlag {
        pub upto: u64,
    }

    /// A snapshot a device found unreadable, as the team's administrators are told (SR2-01).
    #[derive(Debug, Serialize, Deserialize)]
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

    /// An entry the server's operator removed from a stream (`drop-entry`, SR2-02), as the devices are told: what
    /// tells the hole from a rollback. Never its bytes, nor who removed it (that stays in the server's audit).
    #[derive(Debug, Clone, Serialize, Deserialize)]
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
        /// The SHA-256 of the entry as it was served (its CBOR).
        #[serde(with = "serde_bytes")]
        pub digest: Vec<u8>,
        /// When the operator removed it.
        pub at: i64,
    }

    #[derive(Debug, Serialize, Deserialize)]
    pub struct DroppedEntries {
        pub dropped: Vec<DroppedInfo>,
    }

    #[derive(Debug, Serialize, Deserialize)]
    pub struct Usage {
        pub used: u64,
        pub quota: u64,
        pub max_file: u64,
        pub max_entry: u64,
    }
}

use wire::*;

/// The ids a route names in its path, by name: a route of a team has `{team}` beside them, which `auth::Authed`
/// reads.
#[derive(Deserialize)]
pub struct InDevice {
    device: String,
}

#[derive(Deserialize)]
pub struct InEnrollment {
    enrollment: String,
}

#[derive(Deserialize)]
pub struct InSlot {
    slot: String,
}

#[derive(Deserialize)]
pub struct InProject {
    project: String,
}

#[derive(Deserialize)]
pub struct InTicket {
    project: String,
    ticket: String,
}

#[derive(Deserialize)]
pub struct InLease {
    name: String,
}

#[derive(Deserialize)]
pub struct InProjectFile {
    project: String,
    file: String,
}

#[derive(Deserialize)]
pub struct InFile {
    file: String,
}

/// A day in seconds: the last passage of a device is kept to the day (TU-2).
const DAY_SECS: i64 = 24 * 3600;

fn device_id(bytes: &[u8]) -> Result<Id, Problem> {
    id_from(bytes).ok_or_else(|| Problem::bad_request("bad_id", "an id is 16 bytes"))
}

pub(crate) fn path_id(text: &str) -> Result<Id, Problem> {
    id_from_hex(text)
        .ok_or_else(|| Problem::bad_request("bad_id", "an id is 32 hexadecimal digits"))
}

pub(crate) fn store_problem(e: StoreError) -> Problem {
    match e {
        StoreError::BadToken => Problem::new(
            StatusCode::UNAUTHORIZED,
            "bad_token",
            "this token is unknown, used or expired",
        ),
        StoreError::TokenUsed(_) => Problem::new(
            StatusCode::CONFLICT,
            "token_used",
            "this token was already used",
        ),
        StoreError::LastAdmin => Problem::new(
            StatusCode::CONFLICT,
            "last_admin",
            "a team keeps one administrator on the server at least",
        ),
        StoreError::KeyTaken => Problem::new(
            StatusCode::CONFLICT,
            "key_taken",
            "this key already has a device",
        ),
        StoreError::Snapshot(why) => Problem::new(StatusCode::CONFLICT, "snapshot_refused", why),
        StoreError::Quota => Problem::new(
            StatusCode::INSUFFICIENT_STORAGE,
            "quota",
            "the team's quota is reached",
        ),
        StoreError::Drop(why) => Problem::new(StatusCode::CONFLICT, "drop_refused", why),
        StoreError::Reserved => Problem::new(
            StatusCode::CONFLICT,
            "epoch_reserved",
            "the commit of this epoch was declared null: the epoch is kept to the administrators until their next commit",
        ),
        StoreError::Void(why) => Problem::new(StatusCode::CONFLICT, "void_refused", why),
        StoreError::TooMany(what) => Problem::new(
            StatusCode::FORBIDDEN,
            "too_many",
            format!("too many {what}"),
        ),
        StoreError::Exists => Problem::new(StatusCode::CONFLICT, "exists", "it exists already"),
        StoreError::EpochTaken {
            expected,
            preceding,
            ..
        } => Problem::new(
            StatusCode::CONFLICT,
            "epoch_taken",
            "a commit already holds this epoch: process it first",
        )
        .with_detail(&EpochTaken {
            expected_epoch: expected,
            preceding,
        }),
        StoreError::NoAccess => Problem::new(
            StatusCode::FORBIDDEN,
            "no_access",
            "this device has no access to this project",
        ),
        StoreError::Themself => Problem::bad_request(
            "self",
            "an administrator leaves the team, and does not remove themself",
        ),
        StoreError::AskerGone => Problem::new(
            StatusCode::CONFLICT,
            "asker_gone",
            "the device this invitation is of is no longer in the team",
        ),
        StoreError::NotAdmin => Problem::new(
            StatusCode::FORBIDDEN,
            "not_admin",
            "this device is not an administrator of the team",
        ),
        StoreError::EnteredAgain => Problem::new(
            StatusCode::CONFLICT,
            "entered_again",
            "this device came into the team again since",
        ),
        StoreError::Taken(c) => Problem::new(
            StatusCode::CONFLICT,
            "taken",
            "another device holds this ticket",
        )
        .with_detail(&c),
        StoreError::StaleVersion(c) => Problem::new(
            StatusCode::CONFLICT,
            "stale_version",
            "the ticket changed since the version expected",
        )
        .with_detail(&c),
        StoreError::ClaimLost(c) => Problem::new(
            StatusCode::CONFLICT,
            "claim_lost",
            "this claim is no longer this device's",
        )
        .with_detail(&c),
        StoreError::StaleToken(c) => Problem::new(
            StatusCode::CONFLICT,
            "stale_token",
            "a write under a claim token that is no longer the current one",
        )
        .with_detail(&c),
        StoreError::NotInProject(c) => Problem::new(
            StatusCode::CONFLICT,
            "not_in_project",
            "the device a ticket is handed to is not one of this project",
        )
        .with_detail(&c),
        StoreError::LeaseTaken(l) => Problem::new(
            StatusCode::CONFLICT,
            "taken",
            "another machine of the team holds this lease",
        )
        .with_detail(&*l),
        StoreError::LeaseLost(l) => Problem::new(
            StatusCode::CONFLICT,
            "lease_lost",
            "this lease is no longer this machine's",
        )
        .with_detail(&*l),
        StoreError::StaleLease(l) => Problem::new(
            StatusCode::CONFLICT,
            "stale_token",
            "a write under a lease token that is no longer the current one, or whose lease is over",
        )
        .with_detail(&*l),
        StoreError::Backend(e) => {
            tracing::error!("base: {e}");
            Problem::internal()
        }
        // Never on a route: the server does not start on such a base.
        StoreError::OldBase => Problem::internal(),
        StoreError::NoTeam("teams_per_account") => Problem::new(
            StatusCode::FORBIDDEN,
            "teams_per_account",
            "this account made as many teams as this server allows one",
        ),
        StoreError::NoTeam("max_teams") => Problem::new(
            StatusCode::FORBIDDEN,
            "max_teams",
            "this server holds as many teams as it allows",
        ),
        StoreError::NoTeam(_) => Problem::new(
            StatusCode::FORBIDDEN,
            "not_allowed",
            "this account is not allowed to make a team on this server",
        ),
        StoreError::ServerTaken => Problem::new(
            StatusCode::CONFLICT,
            "taken",
            "this server has its owner already",
        ),
        // A lookup of no team, of another, replaced, taken away or expired: the same 404 (§6.4).
        StoreError::NoCode => Problem::not_found(),
        StoreError::NoRequest => Problem::new(
            StatusCode::CONFLICT,
            "no_request",
            "this request waits no more: it was answered, taken back, or its seven days are over",
        ),
        StoreError::InTeam => Problem::new(
            StatusCode::CONFLICT,
            "in_team",
            "this account is in the team already",
        ),
        StoreError::AccountWaits(retry) => crate::transport::rate::bounded(
            "requests_waiting",
            "this account has as many requests waiting as this server allows one: take one back",
            retry,
        ),
        StoreError::TeamWaits(retry) => crate::transport::rate::bounded(
            "team_requests_full",
            "too many requests wait for this team",
            retry,
        ),
        StoreError::Blocked => Problem::new(
            StatusCode::FORBIDDEN,
            "blocked",
            "an administrator of the team barred this account from asking again",
        ),
    }
}

/// Whether the device may read and write the project (TS-6): one the server never heard of is open to the team.
async fn may(app: &Shared, authed: &Authed, project: &Id) -> Result<(), Problem> {
    let access = app
        .store
        .access(authed.device.team, *project)
        .await
        .map_err(store_problem)?;
    if access.is_some_and(|a| !a.admits(&authed.device.id)) {
        Metrics::inc(&app.metrics.refused_access);
        return Err(store_problem(StoreError::NoAccess));
    }
    Ok(())
}

/// A quota and its reserve for the administrators' commits.
fn with_reserve(quota: u64) -> u64 {
    quota.saturating_add(commit_reserve(quota))
}

impl crate::App {
    pub fn quotas(&self) -> Quotas {
        let team_bytes = self.limits.team_quota;
        Quotas {
            team_bytes,
            commit_bytes: with_reserve(team_bytes),
            devices: self.limits.max_devices,
            projects: self.limits.max_projects,
        }
    }

    /// The quotas of a write in `team` (M8-C): its own quota or the policy's, bounded by what the server's ceiling
    /// leaves (the bytes every team keeps, together). The administrators' commits have a reserve past both
    /// ([`commit_reserve`]), each counted from its own bound: what is written in it does not move its end.
    pub(crate) async fn quotas_for(&self, team: &Id) -> Result<Quotas, Problem> {
        let mut q = self.quotas();
        q.team_bytes = self.server.team_bytes(team);
        q.commit_bytes = with_reserve(q.team_bytes);
        let ceiling = self.server.policy().server_bytes;
        if ceiling > 0 {
            let total = self.store.total_bytes().await.map_err(store_problem)?;
            let used = self.store.used_bytes(*team).await.map_err(store_problem)?;
            let under = |ceiling: u64| used.saturating_add(ceiling.saturating_sub(total));
            q.team_bytes = q.team_bytes.min(under(ceiling));
            q.commit_bytes = q.commit_bytes.min(under(with_reserve(ceiling)));
        }
        Ok(q)
    }

    pub(crate) fn page(&self, limit: Option<u32>) -> Page {
        Page {
            entries: limit
                .unwrap_or(self.limits.page_entries)
                .clamp(1, self.limits.page_entries),
            bytes: self.limits.page_bytes,
        }
    }
}

/// What `/.well-known/escouade` lists beyond the protocol (MT-2): the claim, and the server's management.
pub const FEATURES: &[&str] = &["claim", "server"];

/// `/.well-known/escouade` (EX-0, MT-2, `docs/TEAM-MULTI.md` § 4.2, § 4.5 and § 10.1), without a session: its kind, its
/// protocols, whether it may be taken (`claimable`) and the owner's key it waits for (no secret), what it serves
/// (`features`, `setup` while a setup key waits: ESC-977), how it is served (`tls`) and the chain of its signed rotations. Neither its teams nor its version;
/// never a key of its own.
pub async fn well_known(State(app): State<Shared>) -> Response {
    let (mode, data) = {
        let tls = app.tls.read().unwrap_or_else(|e| e.into_inner());
        (tls.mode, tls.data.clone())
    };
    let answer = escouade_cert::WellKnown {
        escouade: "team".into(),
        // The protocols of the handshake (ESC-856): Protocols::OURS, but in a test of another server's.
        protocol: Some(app.protocols.protocol),
        min_protocol: Some(app.protocols.min_client),
        claimable: Some(app.claim.is_open()),
        owner: app.claim.owner().map(|k| k.line()),
        features: FEATURES
            .iter()
            .copied()
            // The setup key waits (ESC-977): said, never shown.
            .chain(
                app.claim
                    .has_setup()
                    .then_some(escouade_cert::setup::FEATURE),
            )
            .map(String::from)
            .collect(),
        tls: mode,
        rotations: escouade_cert::own::chain(&data),
    };
    let body = serde_json::to_vec(&answer).unwrap_or_default();
    (
        StatusCode::OK,
        [
            (
                header::CONTENT_TYPE,
                HeaderValue::from_static("application/json"),
            ),
            (header::CACHE_CONTROL, HeaderValue::from_static("no-store")),
        ],
        body,
    )
        .into_response()
}

pub async fn healthz(State(app): State<Shared>) -> Response {
    match app.store.ping().await {
        Ok(()) => (StatusCode::OK, "ok\n").into_response(),
        Err(_) => (StatusCode::SERVICE_UNAVAILABLE, "base unavailable\n").into_response(),
    }
}

/// A device's public key, as it travels.
fn device_key(bytes: &[u8]) -> Result<[u8; 32], Problem> {
    bytes
        .try_into()
        .ok()
        .filter(|k| ed25519_dalek::VerifyingKey::from_bytes(k).is_ok())
        .ok_or_else(|| Problem::bad_request("bad_key", "the public key is not an Ed25519 key"))
}

/// Enrols by a one-use token (an invitation, a recovery): a new device comes with its account; a device signed in
/// (`Authorization` given) joins the token's team with its own account, its key the one it gives.
pub async fn enroll(
    State(app): State<Shared>,
    ClientIp(ip): ClientIp,
    signed: Option<Signed>,
    Cbor(req): Cbor<EnrollRequest>,
) -> Result<Cbor<EnrollResponse>, Problem> {
    let public_key = device_key(&req.public_key)?;
    if req.token.len() > 128 {
        return Err(store_problem(StoreError::BadToken));
    }
    let who = match &signed {
        None => Enrollee::New(public_key),
        Some(s) if s.device.public_key == public_key => Enrollee::Signed(s.device.id),
        Some(_) => {
            return Err(Problem::bad_request(
                "bad_key",
                "a device signed in enrols with its own key",
            ))
        }
    };
    let hash = token_hash(&req.token);
    let (device, kind) = app
        .store
        .enroll(hash, who, now(), app.quotas())
        .await
        .map_err(|e| {
            match &e {
                StoreError::BadToken => Metrics::inc(&app.metrics.auth_failures),
                StoreError::TokenUsed(team) => app.audit.token_reused(*team, &hash, ip),
                _ => {}
            }
            store_problem(e)
        })?;
    app.audit.enrolled(&device, kind, ip);
    let account = app
        .store
        .device(device.id)
        .await
        .map_err(store_problem)?
        .ok_or_else(Problem::internal)?
        .account;
    // Its live connection, open already, listens to its new team at once.
    app.hub.joined(&device.id, device.team);
    Ok(Cbor(EnrollResponse {
        team: device.team.to_vec(),
        device: device.id.to_vec(),
        role: device.role,
        account: account.to_vec(),
    }))
}

/// `POST /v2/teams` (MT-4): a team made from Escouade, without a token, its maker its first administrator, if the policy
/// lets its account (M1-C) and under the ceilings (M8-C): else 403 `not_allowed`, `teams_per_account` or `max_teams`.
/// Three a day by account (§9, 429 `teams_rate`).
/// With a session, the account is the device's. Without one, `public_key` is a new device's: its account is born with
/// the team (M2-A), which only a policy open to every account allows.
pub async fn create_team(
    State(app): State<Shared>,
    ClientIp(ip): ClientIp,
    signed: Option<Signed>,
    Cbor(req): Cbor<CreateTeamRequest>,
) -> Result<Cbor<EnrollResponse>, Problem> {
    let who = match (&signed, &req.public_key) {
        (Some(s), _) => {
            no_machine(&app, s).await?;
            Enrollee::Signed(s.device.id)
        }
        (None, Some(key)) => Enrollee::New(device_key(key)?),
        (None, None) => return Err(Problem::unauthorized()),
    };
    // What §9 bounds: the teams of an account in a day, and the accounts an address makes in an hour.
    let (team, born) = match &signed {
        Some(s) => (Some(app.one_team(s.device.account)?), None),
        None => (None, Some(app.one_account(ip)?)),
    };
    let device = match app
        .store
        .make_team(crate::util::random(), who, app.server.policy(), now())
        .await
    {
        Ok(device) => device,
        Err(e) => {
            if let Some(t) = team {
                t.unused();
            }
            if let Some(b) = born {
                b.unused();
            }
            return Err(store_problem(e));
        }
    };
    let account = match signed {
        Some(s) => s.device.account,
        None => {
            let account = app
                .store
                .device(device.id)
                .await
                .map_err(store_problem)?
                .ok_or_else(Problem::internal)?
                .account;
            // The first of its day.
            let _ = app.one_team(account);
            account
        }
    };
    // Its live connection, open already, listens to its new team at once.
    app.hub.joined(&device.id, device.team);
    app.audit.team_created(&device, &account, ip);
    Ok(Cbor(EnrollResponse {
        team: device.team.to_vec(),
        device: device.id.to_vec(),
        role: device.role,
        account: account.to_vec(),
    }))
}

/// `DELETE /v2/teams/{team}/members/me` (MT-4): the account leaves the team, every device of it at once: the team's
/// routes answer them 404, their live connections hear `left`. The account keeps its other teams. 409 `last_admin` when
/// no administrator of another account would stay: name one first, or erase the team. Its devices leave the MLS group
/// by the commit of an administrator's device, told by the message the leaving device wrote before
/// (`docs/TEAM-MULTI.md` §8.1). A machine is taken out by an administrator.
pub async fn leave_team(State(app): State<Shared>, authed: Authed) -> Result<StatusCode, Problem> {
    if authed.is_service() {
        return Err(Problem::forbidden(
            "a machine of the team is taken out by an administrator",
        ));
    }
    let team = authed.device.team;
    let devices = app
        .store
        .leave_team(team, authed.account, now())
        .await
        .map_err(store_problem)?;
    for device in devices {
        app.hub.publish(&team, Event::Revoked(device));
        app.audit.revoked(authed.by(), &device);
    }
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /v2/teams/{team}/members/remove` (ESC-914): an administrator takes a person out of the team: every device of
/// the accounts of the devices named, at once, as a departure does ([`leave_team`]), with their open invitations and
/// their place in the projects kept to some members. Their other teams are as before. 400 `self` when one of the
/// accounts is the administrator's own. Again, the same answer: a removal cut midway is asked again.
pub async fn remove_members(
    State(app): State<Shared>,
    authed: Authed,
    Cbor(req): Cbor<MemberRemove>,
) -> Result<Cbor<MemberRemoved>, Problem> {
    if !authed.is_admin() {
        return Err(Problem::forbidden("only an administrator removes a person"));
    }
    if req.devices.is_empty() || req.devices.len() > app.limits.max_devices as usize {
        return Err(Problem::bad_request(
            "bad_devices",
            "no device, or too many",
        ));
    }
    let named = req
        .devices
        .iter()
        .map(|d| device_id(d))
        .collect::<Result<Vec<Id>, Problem>>()?;
    let team = authed.device.team;
    let removal = app
        .store
        .remove_members(team, authed.device.id, named, now())
        .await
        .map_err(store_problem)?;
    for device in &removal.removed {
        app.hub.publish(&team, Event::Revoked(*device));
        app.audit.revoked(authed.by(), device);
    }
    let listed = |ids: Vec<Id>| {
        ids.into_iter()
            .map(|d| serde_bytes::ByteBuf::from(d.to_vec()))
            .collect()
    };
    Ok(Cbor(MemberRemoved {
        removed: listed(removal.removed),
        invited: listed(removal.invited),
    }))
}

/// `GET /v2/me`: the account of the device signed in, its devices, and the device's teams with its role in each. Never
/// a team of another device of the account: each device has its own memberships.
pub async fn me(State(app): State<Shared>, signed: Signed) -> Result<Cbor<Me>, Problem> {
    let devices = app
        .store
        .account_devices(signed.device.account)
        .await
        .map_err(store_problem)?;
    let teams = app
        .store
        .memberships(signed.device.id)
        .await
        .map_err(store_problem)?;
    let requests = app
        .store
        .requests_of(signed.device.id, now())
        .await
        .map_err(store_problem)?;
    Ok(Cbor(Me {
        requests: requests
            .into_iter()
            .map(|r| OwnRequestInfo {
                team: r.team.to_vec(),
                id: r.id.to_vec(),
                at: r.at,
                state: r.state,
            })
            .collect(),
        account: signed.device.account.to_vec(),
        device: signed.device.id.to_vec(),
        devices: devices
            .into_iter()
            // One that waits for its admission learns nothing of the others.
            .filter(|d| signed.device.pending_until.is_none() || d.id == signed.device.id)
            .map(|d| AccountDeviceInfo {
                id: d.id.to_vec(),
                public_key: d.public_key.to_vec(),
                revoked: d.revoked_at.is_some(),
                seen: d.seen_at,
                pending: d.revoked_at.is_none() && d.pending_until.is_some(),
            })
            .collect(),
        teams: teams
            .into_iter()
            .map(|m| TeamInfo {
                team: m.team.to_vec(),
                role: m.role,
            })
            .collect(),
    }))
}

pub async fn challenge(
    State(app): State<Shared>,
    ClientIp(ip): ClientIp,
    Cbor(req): Cbor<ChallengeRequest>,
) -> Result<Cbor<ChallengeResponse>, Problem> {
    let id = device_id(&req.device)?;
    let known = app.store.device(id).await.map_err(store_problem)?;
    if known.as_ref().is_none_or(|d| !d.may_sign_in(now())) {
        Metrics::inc(&app.metrics.auth_failures);
        let cause = match known {
            Some(_) => SessionRefusal::Revoked,
            None => SessionRefusal::Unknown,
        };
        // A session is the device's for the whole server: its refusal is the server's event, not a team's.
        app.audit.session_refused(None, &id, cause, ip);
        return Err(Problem::unauthorized());
    }
    let ttl = app.limits.challenge_ttl;
    let challenge = app.sessions.challenge(&id, Instant::now() + ttl);
    Ok(Cbor(ChallengeResponse {
        challenge: challenge.to_vec(),
        expires_in: ttl.as_secs(),
    }))
}

pub async fn session(
    State(app): State<Shared>,
    ClientIp(ip): ClientIp,
    Cbor(req): Cbor<SessionRequest>,
) -> Result<Cbor<TokenResponse>, Problem> {
    let id = device_id(&req.device)?;
    let known = app.store.device(id).await.map_err(store_problem)?;
    let refuse = |cause: SessionRefusal| {
        Metrics::inc(&app.metrics.auth_failures);
        let cause = match &known {
            None => SessionRefusal::Unknown,
            Some(d) if d.revoked_at.is_some() => SessionRefusal::Revoked,
            Some(_) => cause,
        };
        app.audit.session_refused(None, &id, cause, ip);
        Problem::unauthorized()
    };
    let challenge: [u8; 32] = req
        .challenge
        .as_slice()
        .try_into()
        .map_err(|_| refuse(SessionRefusal::BadSignature))?;
    if !app.sessions.is_challenge_of(&id, &challenge) {
        return Err(refuse(SessionRefusal::BadSignature));
    }
    let device = app
        .store
        .device(id)
        .await
        .map_err(store_problem)?
        .filter(|d| d.may_sign_in(now()))
        .ok_or_else(|| refuse(SessionRefusal::Revoked))?;
    if !auth::verify(&device.public_key, &id, &challenge, &req.signature) {
        return Err(refuse(SessionRefusal::BadSignature));
    }
    // Signed: spent now, and by the device alone.
    if !app.sessions.serve(&id, &challenge)? {
        return Err(refuse(SessionRefusal::BadSignature));
    }
    let ttl = app.limits.session_ttl;
    let token = app.sessions.open(id, Instant::now() + ttl)?;
    // The day alone (TU-2): the members see « vu aujourd’hui », the server keeps no hour of it.
    let day = now().div_euclid(DAY_SECS) * DAY_SECS;
    if let Err(e) = app.store.seen(id, day).await {
        tracing::warn!(
            "last passage of a device not kept: {}",
            crate::db::kind_of(&format!("{e:?}"))
        );
    }
    app.audit.session_opened(&device.id, ip);
    Ok(Cbor(TokenResponse {
        token,
        expires_in: ttl.as_secs(),
    }))
}

/// An administrator asks for a one-use token that adds a device to the team: the entry point that TS-3's
/// invitations and its « add a device » build on.
pub async fn create_enrollment(
    State(app): State<Shared>,
    authed: Authed,
    Cbor(req): Cbor<EnrollmentRequest>,
) -> Result<Response, Problem> {
    if !authed.is_admin() {
        return Err(Problem::forbidden("only an administrator adds a device"));
    }
    let max = app.limits.enrollment_ttl_max;
    let ttl = req
        .expires_in
        .map_or(Duration::from_secs(24 * 3600), Duration::from_secs)
        .min(max)
        .max(Duration::from_secs(1));
    let given: Option<[u8; 32]> = match &req.token_hash {
        Some(h) => Some(h.as_slice().try_into().map_err(|_| {
            Problem::bad_request("bad_hash", "a token's hash is 32 bytes (SHA-256)")
        })?),
        None => None,
    };
    let token = given.is_none().then(new_token);
    let hash = given.unwrap_or_else(|| token_hash(token.as_deref().unwrap_or_default()));
    app.store
        .add_token(
            hash,
            crate::db::TokenKind::Device,
            Some(authed.device.team),
            Some(crate::db::Maker {
                by: authed.device.id,
                asked: req.device.as_deref().map(device_id).transpose()?,
            }),
            Some(now() + ttl.as_secs() as i64),
            now(),
        )
        .await
        .map_err(|e| match e {
            // The hash given is already a token's: never told whose.
            StoreError::Backend(_) if given.is_some() => Problem::new(
                StatusCode::CONFLICT,
                "exists",
                "this token is known already",
            ),
            e => store_problem(e),
        })?;
    Ok(match token {
        Some(token) => Cbor(TokenResponse {
            token,
            expires_in: ttl.as_secs(),
        })
        .into_response(),
        None => Cbor(Registered {
            expires_in: ttl.as_secs(),
        })
        .into_response(),
    })
}

/// The team's enrolment tokens that may still serve: for its administrators. Never an operator's recovery token.
pub async fn enrollments(
    State(app): State<Shared>,
    authed: Authed,
) -> Result<Cbor<Enrollments>, Problem> {
    if !authed.is_admin() {
        return Err(Problem::forbidden(
            "only an administrator lists the enrolment tokens",
        ));
    }
    let tokens = app
        .store
        .tokens(authed.device.team, now())
        .await
        .map_err(store_problem)?;
    Ok(Cbor(Enrollments {
        enrollments: tokens
            .into_iter()
            .map(|t| EnrollmentInfo {
                token_hash: t.hash.to_vec(),
                by: t.by.map(|d| d.to_vec()),
                created_at: t.created_at,
                expires_at: t.expires_at,
            })
            .collect(),
    }))
}

/// Cancels an enrolment token of the team by its SHA-256, whoever made it: an administrator's. 404 when none of the team
/// may still serve under this hash.
pub async fn cancel_enrollment(
    State(app): State<Shared>,
    authed: Authed,
    Path(InEnrollment { enrollment }): Path<InEnrollment>,
) -> Result<StatusCode, Problem> {
    if !authed.is_admin() {
        return Err(Problem::forbidden(
            "only an administrator cancels an enrolment token",
        ));
    }
    let mut hash = [0u8; 32];
    hex::decode_to_slice(&enrollment, &mut hash).map_err(|_| Problem::not_found())?;
    if app
        .store
        .cancel_token(authed.device.team, hash)
        .await
        .map_err(store_problem)?
    {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(Problem::not_found())
    }
}

/// The team's tokens used a second time (a leaked invitation link): for its administrators, who registered them.
pub async fn token_alerts(
    State(app): State<Shared>,
    authed: Authed,
) -> Result<Cbor<TokenAlerts>, Problem> {
    if !authed.is_admin() {
        return Err(Problem::forbidden("only an administrator reads the alerts"));
    }
    let alerts = app
        .store
        .token_alerts(authed.device.team)
        .await
        .map_err(store_problem)?;
    Ok(Cbor(TokenAlerts {
        alerts: alerts
            .into_iter()
            .map(|a| TokenAlertInfo {
                token_hash: a.hash.to_vec(),
                used_at: a.used_at,
                reused_at: a.reused_at,
            })
            .collect(),
    }))
}

/// An administrator sets the role of a device on the server: the server's roles kept in step with the roster
/// (TS-3). The server does not read the roster: the administrator's device does, and asks.
pub async fn set_role(
    State(app): State<Shared>,
    authed: Authed,
    Path(InDevice { device }): Path<InDevice>,
    Cbor(req): Cbor<RoleRequest>,
) -> Result<StatusCode, Problem> {
    let device = path_id(&device)?;
    if !authed.is_admin() {
        return Err(Problem::forbidden("only an administrator changes a role"));
    }
    // A machine of the team stays one (OE-1, as the roster's rules): it leaves, another is enrolled.
    let current = app
        .store
        .member(authed.device.team, device)
        .await
        .map_err(store_problem)?;
    if current
        .as_ref()
        .is_some_and(|d| d.team == authed.device.team && d.role == Role::Service)
        && req.role != Role::Service
    {
        return Err(Problem::new(
            StatusCode::CONFLICT,
            "service_stays",
            "a machine of the team stays one: remove it, and enroll another",
        ));
    }
    if app
        .store
        .set_role(authed.device.team, device, req.role)
        .await
        .map_err(store_problem)?
    {
        if let Some(before) = current {
            app.audit
                .role_changed(authed.by(), &device, before.role, req.role);
        }
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(Problem::not_found())
    }
}

// === The team code (MT-5, `docs/TEAM-MULTI.md` §7.1, §10.1) ===

/// The largest card the server keeps (`escouade_team_crypto::teamcode::MAX_CARD`, §9).
pub const MAX_CARD: usize = 8 << 10;

/// `PUT /v2/teams/{t}/code`, an administrator's: sets or replaces the team's code. The server keeps the lookup and
/// the sealed card; the code never comes. A new code replaces the one before: the old lookup finds nothing from then.
pub async fn put_code(
    State(app): State<Shared>,
    authed: Authed,
    Cbor(req): Cbor<CodePut>,
) -> Result<Cbor<CodeKept>, Problem> {
    if !authed.is_admin() {
        return Err(Problem::forbidden(
            "only an administrator sets the team's code",
        ));
    }
    let lookup: [u8; 16] = req
        .lookup
        .as_slice()
        .try_into()
        .map_err(|_| Problem::bad_request("bad_lookup", "a code's lookup is 16 bytes"))?;
    if req.card.len() > MAX_CARD {
        return Err(Problem::too_large(MAX_CARD));
    }
    if req.card.is_empty() {
        return Err(Problem::bad_request("empty", "a code comes with its card"));
    }
    if req.role == Role::Service {
        return Err(Problem::bad_request(
            "bad_role",
            "a team code lets a person in: an administrator or a member",
        ));
    }
    let now = now();
    if req.expires.is_some_and(|at| at <= now) {
        return Err(Problem::bad_request(
            "expired",
            "this code would expire before it is set",
        ));
    }
    let replaced = app
        .store
        .put_code(
            authed.device.team,
            crate::db::CodeRow {
                lookup,
                card: req.card,
                role: req.role,
                expires_at: req.expires,
                set_at: now,
            },
            now,
            app.quotas_for(&authed.device.team).await?,
        )
        .await
        .map_err(store_problem)?;
    app.audit
        .code_set(authed.by(), replaced, req.role, req.expires);
    Ok(Cbor(CodeKept { replaced }))
}

/// `DELETE /v2/teams/{t}/code`, an administrator's: « Désactiver ». The lookup finds nothing from then, as for a code
/// nobody set.
pub async fn remove_code(State(app): State<Shared>, authed: Authed) -> Result<StatusCode, Problem> {
    if !authed.is_admin() {
        return Err(Problem::forbidden(
            "only an administrator takes the team's code away",
        ));
    }
    if app
        .store
        .remove_code(authed.device.team)
        .await
        .map_err(store_problem)?
    {
        app.audit.code_removed(authed.by());
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(Problem::not_found())
    }
}

#[derive(Deserialize)]
pub struct InLookup {
    lookup: String,
}

/// `GET /v2/codes/{lookup}`: the card of the code whose lookup this is, with its team. A lookup nobody set, one
/// replaced or taken away, one expired, one that is not 32 hexadecimal digits: the same 404, which says nothing of
/// which (§6.4). Without a session too (MT-6): the newcomer reads the card before anything of them is on the server
/// (M2-A: their account is born when they ask to enter). The lookup, 80 bits drawn by a device, is the proof.
pub async fn code_card(
    State(app): State<Shared>,
    _signed: Option<Signed>,
    Path(InLookup { lookup }): Path<InLookup>,
) -> Result<Cbor<CodeCard>, Problem> {
    let Some(lookup) = id_from_hex(&lookup) else {
        return Err(Problem::not_found());
    };
    match app
        .store
        .code_by_lookup(lookup, now())
        .await
        .map_err(store_problem)?
    {
        Some((team, code)) => Ok(Cbor(CodeCard {
            team: team.to_vec(),
            card: code.card,
            expires: code.expires_at,
        })),
        None => Err(Problem::not_found()),
    }
}

pub async fn devices(State(app): State<Shared>, authed: Authed) -> Result<Cbor<Devices>, Problem> {
    let devices = app
        .store
        .devices(authed.device.team)
        .await
        .map_err(store_problem)?;
    let mut entries = std::collections::HashMap::new();
    if authed.is_admin() {
        let now = now();
        let read = app.store.entries(authed.device.team).await;
        for e in read.map_err(store_problem)? {
            let entry = DeviceEntry {
                epoch: e.entry.epoch,
                since: e.entry.since,
                age: now.saturating_sub(e.entry.since).max(0) as u64,
                by: e.by.map(|b| b.to_vec()),
                recovery: e.recovery,
                waits: e.waits,
            };
            entries.insert(e.device, entry);
        }
    }
    Ok(Cbor(Devices {
        devices: devices
            .into_iter()
            .map(|d| DeviceInfo {
                entry: entries.remove(&d.id),
                id: d.id.to_vec(),
                public_key: d.public_key.to_vec(),
                role: d.role,
                revoked: d.revoked_at.is_some(),
                online: app.hub.is_live(&d.id),
                seen: d.seen_at,
                account: Some(d.account.to_vec()),
            })
            .collect(),
    }))
}

/// The entry of a device a revocation is of.
#[derive(Deserialize)]
pub struct OfEntry {
    epoch: Option<u64>,
    since: Option<i64>,
}

/// An administrator takes a device out of the team, or a device itself. Its membership ends: the team's routes answer
/// it 404 at once, and its live connection no longer hears the team. The device stays, with its session, for the other
/// teams of its account (`docs/TEAM-MULTI.md` §8.2, « révocation »). With `?epoch=…&since=…`, an administrator's: of that
/// very entry of the device (ESC-917), 409 `entered_again` when it came in again since.
pub async fn revoke(
    State(app): State<Shared>,
    authed: Authed,
    Path(InDevice { device }): Path<InDevice>,
    Query(of): Query<OfEntry>,
) -> Result<StatusCode, Problem> {
    let device = path_id(&device)?;
    if device != authed.device.id && !authed.is_admin() {
        return Err(Problem::forbidden(
            "only an administrator revokes another device",
        ));
    }
    let team = authed.device.team;
    let revoked = match (of.epoch, of.since) {
        (Some(epoch), Some(since)) => {
            let entry = EntryOf { epoch, since };
            let by = authed.device.id;
            app.store.revoke_entry(team, by, device, entry, now()).await
        }
        _ => app.store.revoke(team, device, now()).await,
    };
    if !revoked.map_err(store_problem)? {
        return Err(Problem::not_found());
    }
    app.hub.publish(&team, Event::Revoked(device));
    app.audit.revoked(authed.by(), &device);
    Ok(StatusCode::NO_CONTENT)
}

// === The pairing relay (`pair.rs`) ===

fn pair_problem(e: crate::pair::PairError) -> Problem {
    use crate::pair::PairError;
    match e {
        PairError::Gone => Problem::new(
            StatusCode::NOT_FOUND,
            "pair_gone",
            "no such code: its time is over, or it served",
        ),
        PairError::Tried => Problem::new(
            StatusCode::CONFLICT,
            "pair_tried",
            "this code had its one try: ask for a new one",
        ),
        PairError::NotYours => Problem::forbidden("this code is another device's"),
        PairError::Full => Problem::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "busy",
            "too many codes open: try again",
        ),
    }
}

fn bounded(bytes: &[u8], max: usize) -> Result<(), Problem> {
    if bytes.is_empty() || bytes.len() > max {
        return Err(Problem::bad_request(
            "bad_size",
            "a message of the wrong size",
        ));
    }
    Ok(())
}

pub async fn pair_open(
    State(app): State<Shared>,
    authed: Authed,
    Cbor(req): Cbor<PairOpen>,
) -> Result<Cbor<PairOpened>, Problem> {
    bounded(&req.message, crate::pair::MAX_MESSAGE)?;
    let slot = app
        .pairs
        .open(authed.device.team, authed.device.id, req.message)
        .map_err(pair_problem)?;
    Ok(Cbor(PairOpened {
        slot,
        expires_in: crate::pair::TTL.as_secs(),
        pending: false,
    }))
}

pub async fn pair_message(
    State(app): State<Shared>,
    Path(InSlot { slot }): Path<InSlot>,
) -> Result<Cbor<PairMessage>, Problem> {
    let message = app.pairs.message(&slot).map_err(pair_problem)?;
    Ok(Cbor(PairMessage { message }))
}

pub async fn pair_try(
    State(app): State<Shared>,
    Path(InSlot { slot }): Path<InSlot>,
    Cbor(req): Cbor<PairTry>,
) -> Result<Cbor<PairTried>, Problem> {
    bounded(&req.message, crate::pair::MAX_MESSAGE)?;
    bounded(&req.confirm, crate::pair::MAX_MESSAGE)?;
    let token = app
        .pairs
        .try_once(&slot, req.message, req.confirm)
        .map_err(pair_problem)?;
    Ok(Cbor(PairTried { token }))
}

pub async fn pair_tried(
    State(app): State<Shared>,
    authed: Authed,
    Path(InSlot { slot }): Path<InSlot>,
) -> Result<Response, Problem> {
    match app
        .pairs
        .tried(&slot, &authed.device.id)
        .map_err(pair_problem)?
    {
        Some((message, confirm)) => Ok(Cbor(PairTry { message, confirm }).into_response()),
        None => Ok(StatusCode::NO_CONTENT.into_response()),
    }
}

pub async fn pair_answer(
    State(app): State<Shared>,
    authed: Authed,
    Path(InSlot { slot }): Path<InSlot>,
    Cbor(req): Cbor<PairAnswer>,
) -> Result<StatusCode, Problem> {
    bounded(&req.sealed, crate::pair::MAX_ANSWER)?;
    app.pairs
        .answer(&slot, &authed.device.id, req.sealed)
        .map_err(pair_problem)?;
    Ok(StatusCode::NO_CONTENT)
}

/// The new device takes the answer with the token of its try (SR2-05).
pub async fn pair_take(
    State(app): State<Shared>,
    Path(InSlot { slot }): Path<InSlot>,
    Cbor(req): Cbor<PairTake>,
) -> Result<Response, Problem> {
    if req.token.len() > 2 * crate::pair::TOKEN_BYTES {
        return Err(pair_problem(crate::pair::PairError::NotYours));
    }
    match app
        .pairs
        .take_answer(&slot, &req.token)
        .map_err(pair_problem)?
    {
        Some(sealed) => Ok(Cbor(PairAnswer { sealed }).into_response()),
        None => Ok(StatusCode::NO_CONTENT.into_response()),
    }
}

pub async fn pair_close(
    State(app): State<Shared>,
    authed: Authed,
    Path(InSlot { slot }): Path<InSlot>,
) -> Result<StatusCode, Problem> {
    app.pairs
        .close(&slot, &authed.device.id)
        .map_err(pair_problem)?;
    Ok(StatusCode::NO_CONTENT)
}

// === The devices of an account (MT-8, `docs/TEAM-MULTI.md` §3.3) ===

/// `POST /v2/accounts/devices/pair`: a device opens a slot of the relay for its account. A machine of a team (the role
/// of service somewhere) adds no device to an account: refused.
pub async fn account_pair_open(
    State(app): State<Shared>,
    signed: Signed,
    Cbor(req): Cbor<PairOpen>,
) -> Result<Cbor<PairOpened>, Problem> {
    bounded(&req.message, crate::pair::MAX_MESSAGE)?;
    no_machine(&app, &signed).await?;
    let slot = app
        .pairs
        .open(signed.device.account, signed.device.id, req.message)
        .map_err(account_pair_problem)?;
    Ok(Cbor(PairOpened {
        slot,
        expires_in: crate::pair::TTL.as_secs(),
        pending: true,
    }))
}

/// A slot of another device, or another account's: 404, as a team not one's own (`tests/isolation.rs`).
fn account_pair_problem(e: crate::pair::PairError) -> Problem {
    match e {
        crate::pair::PairError::NotYours => Problem::not_found(),
        e => pair_problem(e),
    }
}

async fn no_machine(app: &Shared, signed: &Signed) -> Result<(), Problem> {
    let memberships = app
        .store
        .memberships(signed.device.id)
        .await
        .map_err(store_problem)?;
    if memberships.iter().any(|m| m.role == Role::Service) {
        return Err(Problem::forbidden(
            "a machine of a team is no person's device: it adds none to its account, and makes no team",
        ));
    }
    Ok(())
}

pub async fn account_pair_tried(
    State(app): State<Shared>,
    signed: Signed,
    Path(InSlot { slot }): Path<InSlot>,
) -> Result<Response, Problem> {
    match app
        .pairs
        .tried(&slot, &signed.device.id)
        .map_err(account_pair_problem)?
    {
        Some((message, confirm)) => Ok(Cbor(PairTry { message, confirm }).into_response()),
        None => Ok(StatusCode::NO_CONTENT.into_response()),
    }
}

/// `POST /v2/accounts/devices/pair/{slot}/answer`: the sealed answer, and the grant: the teams named must each be one
/// of the device's, not revoked (404 otherwise, as for a team not its own).
pub async fn account_pair_answer(
    State(app): State<Shared>,
    signed: Signed,
    Path(InSlot { slot }): Path<InSlot>,
    Cbor(req): Cbor<AccountPairAnswer>,
) -> Result<StatusCode, Problem> {
    bounded(&req.sealed, crate::pair::MAX_ANSWER)?;
    let token_hash: [u8; 32] = req
        .token_hash
        .as_slice()
        .try_into()
        .map_err(|_| Problem::bad_request("bad_size", "a token's hash is 32 bytes"))?;
    if !req.admits {
        return Err(Problem::new(
            StatusCode::CONFLICT,
            "app_too_old",
            "this app does not admit a device it adds: update it",
        ));
    }
    if req.teams.len() > crate::pair::MAX_GRANT_TEAMS {
        return Err(Problem::bad_request("bad_size", "too many teams"));
    }
    no_machine(&app, &signed).await?;
    let mine = app
        .store
        .memberships(signed.device.id)
        .await
        .map_err(store_problem)?;
    let mut teams = Vec::new();
    for t in &req.teams {
        let team = device_id(t)?;
        if !mine.iter().any(|m| m.team == team) {
            Metrics::inc(&app.metrics.refused_access);
            return Err(Problem::not_found());
        }
        if !teams.contains(&team) {
            teams.push(team);
        }
    }
    app.pairs
        .answer_account(
            &slot,
            &signed.device.id,
            signed.device.account,
            crate::pair::AccountAnswer {
                sealed: req.sealed,
                token_hash,
                teams,
            },
        )
        .map_err(account_pair_problem)?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn account_pair_close(
    State(app): State<Shared>,
    signed: Signed,
    Path(InSlot { slot }): Path<InSlot>,
) -> Result<StatusCode, Problem> {
    app.pairs
        .close(&slot, &signed.device.id)
        .map_err(account_pair_problem)?;
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /v2/accounts/devices`: the new device enters the account with the token of the answer it opened (once), and
/// the teams of the grant the device that opened the slot still is in. **It has no right there until it is admitted**
/// ([`account_entry_admit`], ESC-909): the words of both screens are compared first, and a device nobody admitted in
/// [`WAITING_SECS`] is taken out.
pub async fn account_device_add(
    State(app): State<Shared>,
    ClientIp(ip): ClientIp,
    Cbor(req): Cbor<AccountDeviceRequest>,
) -> Result<Cbor<AccountDeviceAdded>, Problem> {
    let public_key: [u8; 32] = req
        .public_key
        .as_slice()
        .try_into()
        .ok()
        .filter(|k| ed25519_dalek::VerifyingKey::from_bytes(k).is_ok())
        .ok_or_else(|| Problem::bad_request("bad_key", "the public key is not an Ed25519 key"))?;
    let refused = || {
        Metrics::inc(&app.metrics.auth_failures);
        store_problem(StoreError::BadToken)
    };
    if req.token.len() > 2 * 32 {
        return Err(refused());
    }
    let grant = app.pairs.take_grant(&req.token).ok_or_else(refused)?;
    // The device that opened the slot, still of the account, and its teams still its own.
    let by = app
        .store
        .device(grant.by)
        .await
        .map_err(store_problem)?
        .filter(|d| d.revoked_at.is_none() && d.account == grant.account)
        .ok_or_else(refused)?;
    let theirs = app.store.memberships(by.id).await.map_err(store_problem)?;
    let teams: Vec<Id> = theirs
        .into_iter()
        .filter(|m| grant.teams.contains(&m.team) && m.role != Role::Service)
        .map(|m| m.team)
        .collect();
    let hash = token_hash(&req.token);
    let now = now();
    let device = app
        .store
        .add_account_device(
            grant.account,
            public_key,
            teams,
            crate::db::Waiting {
                until: now + WAITING_SECS,
                grant: hash,
                by: by.id,
            },
            now,
            app.quotas(),
        )
        .await
        .map_err(store_problem)?;
    // Given up while it was being made: out at once.
    if app.pairs.is_given_up(&hash, &grant.account) {
        app.store
            .revoke_account_device(grant.account, device.id, now)
            .await
            .map_err(store_problem)?;
        return Err(refused());
    }
    // Those it is in: a team its account was taken out of meanwhile is none (ESC-914).
    let teams: Vec<Id> = app
        .store
        .memberships(device.id)
        .await
        .map_err(store_problem)?
        .into_iter()
        .map(|m| m.team)
        .collect();
    for team in &teams {
        app.audit.enrolled(
            &crate::db::Device {
                id: device.id,
                team: *team,
                public_key,
                role: Role::Member,
                created_at: now,
                revoked_at: None,
                seen_at: None,
                account: grant.account,
            },
            crate::db::TokenKind::Device,
            ip,
        );
    }
    Ok(Cbor(AccountDeviceAdded {
        account: device.account.to_vec(),
        device: device.id.to_vec(),
        teams: teams
            .into_iter()
            .map(|team| TeamInfo {
                team: team.to_vec(),
                role: Role::Member,
            })
            .collect(),
    }))
}

/// How long a device added to an account waits for its admission at most: the code's ten minutes, the person's
/// comparison, and some. The device that adds it gives up before (`escouade-team`, `account::ADMISSION_SECS`).
pub const WAITING_SECS: i64 = 30 * 60;

#[derive(Deserialize)]
pub struct InEntry {
    grant: String,
}

impl InEntry {
    /// The SHA-256 of the entry's token, in hexadecimal.
    fn hash(&self) -> Result<[u8; 32], Problem> {
        let mut hash = [0u8; 32];
        hex::decode_to_slice(&self.grant, &mut hash).map_err(|_| Problem::not_found())?;
        Ok(hash)
    }
}

/// `POST /v2/accounts/devices/entries/{grant}/admit` (ESC-909): the words of a device added were the same. It is a full
/// device of the account from here, with the role the device that calls has in each of its teams. Once admitted, the
/// same answer again. None waiting (its time over, or given up): 404.
pub async fn account_entry_admit(
    State(app): State<Shared>,
    signed: Signed,
    Path(entry): Path<InEntry>,
) -> Result<StatusCode, Problem> {
    let grant = entry.hash()?;
    no_machine(&app, &signed).await?;
    let account = signed.device.account;
    let outside = || {
        Metrics::inc(&app.metrics.refused_access);
        Problem::not_found()
    };
    let device = app
        .store
        .device_of_grant(account, grant)
        .await
        .map_err(store_problem)?
        .filter(|d| d.id != signed.device.id)
        .ok_or_else(outside)?;
    let admitted = app
        .store
        .admit_account_device(account, signed.device.id, grant, now())
        .await
        .map_err(store_problem)?;
    let Some(teams) = admitted else {
        let already = device.revoked_at.is_none() && device.pending_until.is_none();
        return if already {
            Ok(StatusCode::NO_CONTENT)
        } else {
            Err(outside())
        };
    };
    for m in teams {
        app.audit.role_changed(
            crate::audit::By {
                team: m.team,
                device: signed.device.id,
                ip: signed.ip,
            },
            &device.id,
            Role::Member,
            m.role,
        );
    }
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /v2/accounts/devices/entries/{grant}/revoke` (ESC-909): the words differed, or the person gave up. The token
/// enters nothing any more, and the device that entered with it, if one did, is taken out of the account and of each
/// team. Again and again without harm; answers the device's id, for the commits that may have to take it out.
pub async fn account_entry_revoke(
    State(app): State<Shared>,
    signed: Signed,
    Path(entry): Path<InEntry>,
) -> Result<Cbor<AccountEntryEnded>, Problem> {
    let grant = entry.hash()?;
    let account = signed.device.account;
    app.pairs.give_up(grant, &account);
    let Some(device) = app
        .store
        .device_of_grant(account, grant)
        .await
        .map_err(store_problem)?
    else {
        return Ok(Cbor(AccountEntryEnded { device: None }));
    };
    if device.id == signed.device.id {
        return Err(not_oneself());
    }
    take_out(&app, &signed, device.id).await?;
    Ok(Cbor(AccountEntryEnded {
        device: Some(device.id.to_vec()),
    }))
}

/// The devices nobody admitted in time, taken out of their account and of its teams.
pub async fn sweep_waiting(app: &Shared) -> Result<(), StoreError> {
    for device in app.store.waiting_over(now()).await? {
        let gone = app
            .store
            .revoke_account_device(device.account, device.id, now())
            .await;
        let teams = match gone {
            Ok(teams) => teams,
            // It is refused already (`AccountDevice::may_sign_in`): the others' turn.
            Err(e) => {
                tracing::warn!("a device left waiting: {e}");
                continue;
            }
        };
        app.sessions.close_device(&device.id);
        for team in teams.unwrap_or_default() {
            app.hub.publish(&team, Event::Revoked(device.id));
            app.audit.wait_over(&team, &device.id);
        }
    }
    Ok(())
}

fn not_oneself() -> Problem {
    Problem::bad_request("self", "a device does not revoke itself from its account")
}

/// `POST /v2/accounts/devices/{device}/revoke`: another device of the account is taken out of the account: out of each
/// of its teams (each hears it), revoked, its sessions closed. A device of another account, or none: 404. A device
/// does not revoke itself here.
pub async fn account_device_revoke(
    State(app): State<Shared>,
    signed: Signed,
    Path(InDevice { device }): Path<InDevice>,
) -> Result<StatusCode, Problem> {
    let device = path_id(&device)?;
    if device == signed.device.id {
        return Err(not_oneself());
    }
    if !take_out(&app, &signed, device).await? {
        Metrics::inc(&app.metrics.refused_access);
        return Err(Problem::not_found());
    }
    Ok(StatusCode::NO_CONTENT)
}

/// Takes a device out of the account of `signed`, and of each of its teams; false when it is none of it any more.
async fn take_out(app: &Shared, signed: &Signed, device: Id) -> Result<bool, Problem> {
    let Some(teams) = app
        .store
        .revoke_account_device(signed.device.account, device, now())
        .await
        .map_err(store_problem)?
    else {
        return Ok(false);
    };
    app.sessions.close_device(&device);
    for team in teams {
        app.hub.publish(&team, Event::Revoked(device));
        app.audit.revoked(
            crate::audit::By {
                team,
                device: signed.device.id,
                ip: signed.ip,
            },
            &device,
        );
    }
    Ok(true)
}

// === The page of an invitation link ===

/// `/join/<id>`: an invitation link of before (`https://<server>/join/<id>#…`) opened in a browser. A page of this
/// server never touches an invitation's secret (SR2-08): a script of its own could read what follows the `#`
/// (`location.hash`), and a server taken over would then enter in the invitee's place. The links are now the app's
/// (`escouade://team/join/<server>/<id>#…`); this page is a fixed text that says to ask for a new one: no script
/// (the policy forbids any), no resource from elsewhere, nothing read of the link.
pub async fn join_page(Path(id): Path<String>) -> Result<Response, Problem> {
    path_id(&id)?;
    Ok((
        [
            (
                header::CONTENT_TYPE,
                HeaderValue::from_static("text/html; charset=utf-8"),
            ),
            (
                header::CONTENT_SECURITY_POLICY,
                HeaderValue::from_static(JOIN_POLICY),
            ),
            (
                header::REFERRER_POLICY,
                HeaderValue::from_static("no-referrer"),
            ),
            (header::CACHE_CONTROL, HeaderValue::from_static("no-store")),
        ],
        JOIN_PAGE,
    )
        .into_response())
}

const JOIN_PAGE: &str = include_str!("join.html");

/// No script at all, no resource from elsewhere.
const JOIN_POLICY: &str = "default-src 'none'; style-src 'unsafe-inline'; script-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

/// The stream of the team's list of projects (`escouade_team::catalog::CATALOG_STREAM`): its content is encrypted,
/// only its writers are known here.
pub const CATALOG_STREAM: Id = *b"escouade/project";

/// The stream of the team's circuit breakers (`escouade_team::breaker::BREAKER_STREAM`, TS-15): its administrators'
/// too. The clients judge each entry's signature and its author's role; the server, which knows the roles, does not
/// keep a member's (defense in depth).
pub const BREAKER_STREAM: Id = *b"escouade/breaker";

/// The streams only an administrator writes.
pub const ADMIN_STREAMS: [Id; 2] = [CATALOG_STREAM, BREAKER_STREAM];

/// The stream of the administrators' key of the costs (`escouade_team::costs::KEY_STREAM`, TS-16): its public half and
/// its wraps for the administrators' devices, written by an administrator alone.
pub const COST_KEY_STREAM: Id = *b"escouade/costkey";

/// The stream of the totals of the costs (`escouade_team::costs::TOTALS_STREAM`, TS-16): every member writes there
/// what its device spent, sealed to the administrators' key.
pub const COST_TOTALS_STREAM: Id = *b"escouade/costsum";

/// The stream of the team's private store of plugins (`escouade_team::plugins::PLUGINS_STREAM`, TS-14): every member
/// proposes there, the devices refuse what an administrator alone writes from anyone else.
pub const PLUGINS_STREAM: Id = *b"escouade/plugins";

/// The stream of the key of the audit of the stations (`escouade_team::audit::KEY_STREAM`, AU-3): its public half and
/// its wraps for the devices that emit the audit, written by an administrator or a machine of the team alone (the
/// devices judge more finely, at the reading: an emitter of the entry's epoch).
pub const AUDIT_KEY_STREAM: Id = *b"escouade/audit/k";

/// The stream of the facts of the stations (`escouade_team::audit::FACTS_STREAM`, AU-3, `escouade/audit` in
/// `docs/TEAM-AUDIT.md`): every device drops there what its station says, sealed to the key of the audit; only the
/// administrators and the machines of the team read it (the emitters are among them), never a member.
pub const AUDIT_FACTS_STREAM: Id = *b"escouade/audit/f";

/// The stream of the arrivals (`escouade_team::teamcode::ARRIVAL_STREAM`, MT-5): the requests key and its wraps for
/// the administrators' devices, the team code's book sealed to it, and « Vérifier chaque arrivée ». Written by an
/// administrator alone (the devices judge each entry's signer at the reading too).
pub const ARRIVAL_STREAM: Id = *b"escouade/arrival";

/// The stream of the server's certificate (`escouade_team::server::CERT_STREAM`, MT-10): the fingerprints an
/// administrator of the team signed after the server was installed again or restored. Written by an administrator
/// alone; its last entries are given without a session too (`GET /v2/passages/{team}`).
pub const CERT_STREAM: Id = *b"escouade/srvcert";

/// The streams of the audit of the stations, whose content no file of the team joins.
pub const AUDIT_STREAMS: [Id; 2] = [AUDIT_KEY_STREAM, AUDIT_FACTS_STREAM];

/// The stream of the team's thread (`escouade_team::thread::THREAD_STREAM`, OE-4): every device of the team writes
/// there (the clients judge who wrote what at the reading); the team's Overseer under the token of the lease.
pub const THREAD_STREAM: Id = *b"escouade/threads";

/// The streams of the team itself (its list of projects, its settings, the proposals of its members, TS-7, the costs,
/// TS-16, its private store, TS-14, the circuit breakers, TS-15, the audit of the stations, AU-3, the thread, OE-4): open to every device
/// of the team, always (but the facts of the audit, which a member does not read). Nobody restricts them, or a member
/// could shut the administrators out of them.
pub const TEAM_STREAMS: [Id; 12] = [
    CATALOG_STREAM,
    *b"escouade/setting",
    *b"escouade/propose",
    COST_KEY_STREAM,
    COST_TOTALS_STREAM,
    PLUGINS_STREAM,
    BREAKER_STREAM,
    AUDIT_KEY_STREAM,
    AUDIT_FACTS_STREAM,
    THREAD_STREAM,
    ARRIVAL_STREAM,
    CERT_STREAM,
];

/// Whether `authed` may read `project`'s entries (or its frames in the live, or its files) beyond its access: the facts
/// of the audit of the stations are the emitters' alone, so the server, which knows the roles, refuses them to a member
/// (AU-3). The member cannot open them anyway: they are sealed to a key it does not hold.
pub fn reads(authed: &Authed, project: &Id) -> bool {
    reads_as(authed.device.role, project)
}

/// [`reads`], by the device's role in the team.
pub fn reads_as(role: Role, project: &Id) -> bool {
    *project != AUDIT_FACTS_STREAM || role == Role::Admin || role == Role::Service
}

fn may_read(app: &Shared, authed: &Authed, project: &Id) -> Result<(), Problem> {
    if reads(authed, project) {
        return Ok(());
    }
    Metrics::inc(&app.metrics.refused_access);
    Err(Problem::forbidden(
        "only the devices that emit the audit read the facts of the stations",
    ))
}

/// The team's streams a machine of the team never writes (OE-1): all of them but the totals of the costs, where it
/// says what it spent as every device does.
pub const SERVICE_DENIED_STREAMS: [Id; 8] = [
    CATALOG_STREAM,
    *b"escouade/setting",
    *b"escouade/propose",
    COST_KEY_STREAM,
    PLUGINS_STREAM,
    BREAKER_STREAM,
    ARRIVAL_STREAM,
    CERT_STREAM,
];

async fn append(
    app: &Shared,
    authed: &Authed,
    stream: Stream,
    req: AppendRequest,
) -> Result<Cbor<Appended>, Problem> {
    if req.payload.len() > app.limits.max_entry {
        return Err(Problem::too_large(app.limits.max_entry));
    }
    if req.payload.is_empty() {
        return Err(Problem::bad_request("empty", "an entry carries bytes"));
    }
    match (stream, req.kind, req.epoch) {
        (_, Kind::Commit | Kind::Void, Some(_)) | (_, Kind::Message, None) => {}
        (_, Kind::Commit | Kind::Void, None) => {
            return Err(Problem::bad_request(
                "no_epoch",
                "a commit, or its void, says its epoch",
            ))
        }
        (_, Kind::Message, Some(_)) => {
            return Err(Problem::bad_request(
                "epoch_on_message",
                "only a commit has an epoch",
            ))
        }
    }
    // SR2-02, in defense in depth: the commits are the administrators', but for a member's change of their own devices,
    // which says so; and only an administrator declares a commit null. The devices check the same, signed.
    match req.kind {
        Kind::Commit if !req.own && !authed.is_admin() => {
            return Err(Problem::forbidden(
                "a member's commit changes their own devices only, and says so",
            ))
        }
        Kind::Void if !authed.is_admin() => {
            return Err(Problem::forbidden(
                "only an administrator declares a commit null",
            ))
        }
        _ => {}
    }
    let team = authed.device.team;
    let size = req.payload.len() as u64;
    let fence = match (&stream, req.fence) {
        (_, None) => None,
        (Stream::Team, Some(_)) => {
            return Err(Problem::bad_request(
                "fence_on_team",
                "only a project's write carries a claim",
            ))
        }
        (Stream::Project(_), Some(f)) => Some(Fence {
            ticket: device_id(&f.ticket)?,
            token: f.token,
        }),
    };
    let lease = match req.lease {
        None => None,
        Some(l) if !lease_name_ok(&l.name) => return Err(bad_lease_name()),
        Some(l) => Some(LeaseFence {
            name: l.name,
            token: l.token,
        }),
    };
    let entry = NewEntry {
        kind: req.kind,
        epoch: req.epoch,
        device: authed.device.id,
        at: now(),
        payload: req.payload,
        fence,
        lease,
        by_admin: authed.is_admin(),
    };
    let (entry, epoch) = app
        .store
        .append(
            team,
            stream,
            entry,
            app.quotas_for(&authed.device.team).await?,
            app.page(None),
        )
        .await
        .map_err(|e| {
            match (&e, stream, fence) {
                (StoreError::EpochTaken { .. }, _, _) => Metrics::inc(&app.metrics.epoch_conflicts),
                (StoreError::StaleToken(c), Stream::Project(p), Some(f)) => {
                    app.audit
                        .fenced(authed.by(), &p, &f.ticket, f.token, c.token)
                }
                _ => {}
            }
            store_problem(e)
        })?;
    app.audit.written(authed.by(), stream, &entry, epoch);
    let seq = entry.seq;
    match stream {
        Stream::Team => {
            Metrics::inc(&app.metrics.team_entries);
            app.hub.publish(&team, Event::Team(entry));
        }
        Stream::Project(p) => {
            Metrics::inc(&app.metrics.project_entries);
            app.hub.publish(&team, Event::Project(p, entry));
        }
    }
    app.metrics
        .entry_bytes
        .fetch_add(size, std::sync::atomic::Ordering::Relaxed);
    Ok(Cbor(Appended { seq }))
}

pub async fn append_team(
    State(app): State<Shared>,
    authed: Authed,
    Cbor(req): Cbor<AppendRequest>,
) -> Result<Cbor<Appended>, Problem> {
    if authed.waiting && (req.kind != Kind::Message || req.lease.is_some()) {
        return Err(Problem::forbidden(
            "a device that waits for its admission writes its request to enter, and nothing else",
        ));
    }
    append(&app, &authed, Stream::Team, req).await
}

pub async fn append_project(
    State(app): State<Shared>,
    authed: Authed,
    Path(InProject { project }): Path<InProject>,
    Cbor(req): Cbor<AppendRequest>,
) -> Result<Cbor<Appended>, Problem> {
    let project = path_id(&project)?;
    may(&app, &authed, &project).await?;
    // The team's list of projects (TS-8) and its circuit breakers (TS-15) are its administrators': the clients refuse
    // a member's entry at the reading, and the server, which knows the roles, does not even keep one (defense in
    // depth).
    if ADMIN_STREAMS.contains(&project) && !authed.is_admin() {
        return Err(Problem::forbidden(if project == CATALOG_STREAM {
            "only an administrator writes the team's list of projects"
        } else {
            "only an administrator sets or lifts a circuit breaker"
        }));
    }
    // The administrators' key of the costs (TS-16) likewise: a member who wrote one would have the totals sealed to a
    // key of its own (the clients refuse it at the reading too).
    if project == COST_KEY_STREAM && !authed.is_admin() {
        return Err(Problem::forbidden(
            "only an administrator writes the key of the costs",
        ));
    }
    // The arrivals (MT-5): the requests key, the team code's book, « Vérifier chaque arrivée ». A member who wrote a key
    // there would have the newcomers' presentations sealed to it; the clients refuse it at the reading too.
    if project == ARRIVAL_STREAM && !authed.is_admin() {
        return Err(Problem::forbidden(
            "only an administrator writes the team's arrivals",
        ));
    }
    // The word on the server's certificate (MT-10): an administrator's, as each device checks at the reading.
    if project == CERT_STREAM && !authed.is_admin() {
        return Err(Problem::forbidden(
            "only an administrator says the server's certificate to the team",
        ));
    }
    // Given to whoever asks (`GET /v2/passages/{team}`): as long as such a word is, not as an entry may be.
    if project == CERT_STREAM && req.payload.len() > crate::operate::MAX_PASSAGE {
        return Err(Problem::too_large(crate::operate::MAX_PASSAGE));
    }
    // The key of the audit of the stations (AU-3): its emitters' (a machine of the team, or an administrator when the
    // team has none). A member who wrote one would have the facts sealed to a key of its own.
    if project == AUDIT_KEY_STREAM && !authed.is_admin() && !authed.is_service() {
        return Err(Problem::forbidden(
            "only the devices that emit the audit write its key",
        ));
    }
    // A machine of the team (OE-1) writes the content of the projects opened to it, never in the team's own streams:
    // no setting, no list of projects, no proposal, no key, no private plugin, no circuit breaker (the devices refuse
    // it at the reading too, `policy::may_sign`).
    if authed.is_service() && SERVICE_DENIED_STREAMS.contains(&project) {
        return Err(Problem::forbidden(
            "a machine of the team signs nothing of the team's own streams",
        ));
    }
    let appended = append(&app, &authed, Stream::Project(project), req).await?;
    // Its first write makes a project the server never heard of open to the whole team: from then on, only an
    // administrator restricts it.
    app.store
        .open_access(authed.device.team, project)
        .await
        .map_err(store_problem)?;
    Ok(appended)
}

/// Who has access to a project (TS-6).
pub async fn get_access(
    State(app): State<Shared>,
    authed: Authed,
    Path(InProject { project }): Path<InProject>,
) -> Result<Cbor<AccessWire>, Problem> {
    let project = path_id(&project)?;
    may(&app, &authed, &project).await?;
    let access = app
        .store
        .access(authed.device.team, project)
        .await
        .map_err(store_problem)?
        .unwrap_or(crate::db::Access {
            everyone: true,
            devices: Vec::new(),
        });
    Ok(Cbor(AccessWire {
        everyone: access.everyone,
        devices: access
            .devices
            .iter()
            .map(|d| serde_bytes::ByteBuf::from(d.to_vec()))
            .collect(),
    }))
}

/// Sets who has access to a project: any device of the team for a project the server does not know yet (its
/// creation), an administrator afterwards. Every device listed is one of the team's.
pub async fn put_access(
    State(app): State<Shared>,
    authed: Authed,
    Path(InProject { project }): Path<InProject>,
    Cbor(req): Cbor<AccessWire>,
) -> Result<StatusCode, Problem> {
    let project = path_id(&project)?;
    if TEAM_STREAMS.contains(&project) {
        return Err(Problem::forbidden(
            "the team's own streams are the whole team's",
        ));
    }
    if req.devices.len() > app.limits.max_devices as usize {
        return Err(Problem::bad_request("too_many", "too many devices"));
    }
    let team_devices: Vec<Id> = app
        .store
        .devices(authed.device.team)
        .await
        .map_err(store_problem)?
        .into_iter()
        .map(|d| d.id)
        .collect();
    let mut devices = Vec::new();
    for d in &req.devices {
        let id = device_id(d)?;
        if !team_devices.contains(&id) {
            return Err(Problem::bad_request(
                "unknown_device",
                "a device listed is not of this team",
            ));
        }
        // Each device once (SR2-04): the list is the team's, not a place to fill.
        if devices.contains(&id) {
            return Err(Problem::bad_request(
                "duplicate_device",
                "a device is listed twice",
            ));
        }
        devices.push(id);
    }
    app.store
        .set_access(
            authed.device.team,
            project,
            crate::db::Access {
                everyone: req.everyone,
                devices: devices.clone(),
            },
            authed.is_admin(),
            app.quotas_for(&authed.device.team).await?,
        )
        .await
        .map_err(store_problem)?;
    app.audit
        .access_changed(authed.by(), &project, req.everyone, &devices);
    Ok(StatusCode::NO_CONTENT)
}

fn claim_lease(app: &Shared) -> i64 {
    app.limits.claim_lease.as_secs().max(1) as i64
}

async fn claim_ask(
    app: &Shared,
    authed: &Authed,
    project: &str,
    ticket: &str,
    ask: ClaimAsk,
) -> Result<Cbor<ClaimAnswer>, Problem> {
    let project = path_id(project)?;
    let ticket = path_id(ticket)?;
    may(app, authed, &project).await?;
    let lease = match ask {
        ClaimAsk::Hand { .. } => app.limits.hand_lease.as_secs().max(1) as i64,
        _ => claim_lease(app),
    };
    let at = now();
    let (claim, before) = app
        .store
        .claim(
            authed.device.team,
            project,
            ticket,
            authed.device.id,
            ask,
            at,
            lease,
            app.quotas_for(&authed.device.team).await?,
        )
        .await
        .map_err(|e| {
            if matches!(e, StoreError::Taken(_)) {
                Metrics::inc(&app.metrics.claims_refused);
            }
            store_problem(e)
        })?;
    if !matches!(ask, ClaimAsk::Renew { .. }) {
        Metrics::inc(&app.metrics.claims);
    }
    app.audit
        .claimed(authed.by(), &project, ask, &claim, before.as_ref());
    app.hub
        .publish(&authed.device.team, Event::Claim(project, claim.clone()));
    Ok(Cbor(ClaimAnswer {
        claim,
        now: at,
        lease,
    }))
}

/// Takes a ticket (§4.2): one demand passes, the others are told who holds it (409 `taken`, the claim as detail).
pub async fn take_claim(
    State(app): State<Shared>,
    authed: Authed,
    Path(InTicket { project, ticket }): Path<InTicket>,
    Cbor(req): Cbor<ClaimRequest>,
) -> Result<Cbor<ClaimAnswer>, Problem> {
    claim_ask(
        &app,
        &authed,
        &project,
        &ticket,
        ClaimAsk::Take {
            expected: req.expected,
        },
    )
    .await
}

/// Renews a lease (every 3 minutes while the agent runs).
pub async fn renew_claim(
    State(app): State<Shared>,
    authed: Authed,
    Path(InTicket { project, ticket }): Path<InTicket>,
    Cbor(req): Cbor<TokenRequest>,
) -> Result<Cbor<ClaimAnswer>, Problem> {
    claim_ask(
        &app,
        &authed,
        &project,
        &ticket,
        ClaimAsk::Renew { token: req.token },
    )
    .await
}

/// Gives a ticket back (its agent stopped, or it went « À tester »).
pub async fn release_claim(
    State(app): State<Shared>,
    authed: Authed,
    Path(InTicket { project, ticket }): Path<InTicket>,
    Cbor(req): Cbor<TokenRequest>,
) -> Result<Cbor<ClaimAnswer>, Problem> {
    claim_ask(
        &app,
        &authed,
        &project,
        &ticket,
        ClaimAsk::Release { token: req.token },
    )
    .await
}

/// Hands a ticket to another device of the project (TS-17, §11): it holds it at once, under a new token, until it
/// takes it or gives it back; 409 `not_in_project` for a device revoked, without access, or the holder itself.
pub async fn hand_claim(
    State(app): State<Shared>,
    authed: Authed,
    Path(InTicket { project, ticket }): Path<InTicket>,
    Cbor(req): Cbor<HandRequest>,
) -> Result<Cbor<ClaimAnswer>, Problem> {
    let to: Id = req
        .to
        .as_slice()
        .try_into()
        .map_err(|_| Problem::bad_request("bad_device", "a device id is 16 bytes"))?;
    claim_ask(
        &app,
        &authed,
        &project,
        &ticket,
        ClaimAsk::Hand {
            token: req.token,
            to,
        },
    )
    .await
}

/// Takes back a ticket this device handed, while its new holder has not taken it (the passage abandoned).
pub async fn withdraw_claim(
    State(app): State<Shared>,
    authed: Authed,
    Path(InTicket { project, ticket }): Path<InTicket>,
    Cbor(req): Cbor<TokenRequest>,
) -> Result<Cbor<ClaimAnswer>, Problem> {
    claim_ask(
        &app,
        &authed,
        &project,
        &ticket,
        ClaimAsk::Withdraw { token: req.token },
    )
    .await
}

/// A project's claims, with the server's time.
pub async fn list_claims(
    State(app): State<Shared>,
    authed: Authed,
    Path(InProject { project }): Path<InProject>,
) -> Result<Cbor<Claims>, Problem> {
    let project = path_id(&project)?;
    may(&app, &authed, &project).await?;
    let claims = app
        .store
        .claims(authed.device.team, project)
        .await
        .map_err(store_problem)?;
    Ok(Cbor(Claims {
        claims,
        now: now(),
        lease: claim_lease(&app),
    }))
}

fn bad_lease_name() -> Problem {
    Problem::bad_request(
        "bad_name",
        "a lease's name is 1 to 64 characters among a-z, 0-9, '.', '_', '-'",
    )
}

fn team_lease(app: &Shared) -> i64 {
    app.limits.team_lease.as_secs().max(1) as i64
}

/// The leases of the team are its machines' (OE-1): a member's device, an administrator's too, is refused (403).
fn lease_name(authed: &Authed, name: &str) -> Result<(), Problem> {
    if !authed.is_service() {
        return Err(Problem::forbidden(
            "the leases of the team are its machines' (role of service)",
        ));
    }
    if !lease_name_ok(name) {
        return Err(bad_lease_name());
    }
    Ok(())
}

async fn lease_ask(
    app: &Shared,
    authed: &Authed,
    name: &str,
    ask: LeaseAsk,
) -> Result<Cbor<LeaseAnswer>, Problem> {
    lease_name(authed, name)?;
    let length = team_lease(app);
    let at = now();
    let (lease, _before) = app
        .store
        .lease(
            authed.device.team,
            name,
            authed.device.id,
            ask,
            at,
            length,
            app.quotas_for(&authed.device.team).await?,
        )
        .await
        .map_err(store_problem)?;
    Ok(Cbor(LeaseAnswer {
        lease,
        now: at,
        length,
    }))
}

/// Takes a lease of the team (OE-2, `docs/TEAM-OVERSEER.md` §7.1): one machine holds it, under a token that grows at
/// each take; the others are told which holds it, since when and until when (409 `taken`, the lease as detail).
pub async fn take_lease(
    State(app): State<Shared>,
    authed: Authed,
    Path(InLease { name }): Path<InLease>,
) -> Result<Cbor<LeaseAnswer>, Problem> {
    lease_ask(&app, &authed, &name, LeaseAsk::Take).await
}

/// Renews a lease of the team (every 3 minutes), under its token: 409 `lease_lost` once another machine took it.
pub async fn renew_lease(
    State(app): State<Shared>,
    authed: Authed,
    Path(InLease { name }): Path<InLease>,
    Cbor(req): Cbor<TokenRequest>,
) -> Result<Cbor<LeaseAnswer>, Problem> {
    lease_ask(&app, &authed, &name, LeaseAsk::Renew { token: req.token }).await
}

/// Gives a lease of the team back (the machine stops).
pub async fn release_lease(
    State(app): State<Shared>,
    authed: Authed,
    Path(InLease { name }): Path<InLease>,
    Cbor(req): Cbor<TokenRequest>,
) -> Result<Cbor<LeaseAnswer>, Problem> {
    lease_ask(&app, &authed, &name, LeaseAsk::Release { token: req.token }).await
}

/// A lease of the team as it is: who holds it, since when, until when (free when never taken).
pub async fn read_lease(
    State(app): State<Shared>,
    authed: Authed,
    Path(InLease { name }): Path<InLease>,
) -> Result<Cbor<LeaseAnswer>, Problem> {
    lease_name(&authed, &name)?;
    let lease = app
        .store
        .lease_of(authed.device.team, &name)
        .await
        .map_err(store_problem)?;
    Ok(Cbor(LeaseAnswer {
        lease,
        now: now(),
        length: team_lease(&app),
    }))
}

/// The next number of a project's tickets (§4.1): the server sees the counter alone, the prefix is encrypted and the
/// device forms the key.
pub async fn next_key(
    State(app): State<Shared>,
    authed: Authed,
    Path(InProject { project }): Path<InProject>,
) -> Result<Cbor<KeyNumber>, Problem> {
    let project = path_id(&project)?;
    may(&app, &authed, &project).await?;
    let n = app
        .store
        .next_key(
            authed.device.team,
            project,
            app.quotas_for(&authed.device.team).await?,
        )
        .await
        .map_err(store_problem)?;
    Ok(Cbor(KeyNumber { n }))
}

#[derive(Debug, Deserialize)]
pub struct Since {
    #[serde(default)]
    pub since: u64,
    #[serde(default)]
    pub limit: Option<u32>,
}

/// Room for a large answer, before it is read of the base.
async fn room_for(app: &Shared, authed: &Authed, bytes: usize) -> Result<Room, Problem> {
    let team = &authed.device.team;
    Ok(app.budget.take(team, Lane::Answer, bytes).await?)
}

/// A large answer in CBOR, which keeps its room until the client has read it.
pub struct Held<T> {
    room: Room,
    answer: T,
    /// About what it takes, encoded.
    expected: usize,
}

impl<T: Serialize> IntoResponse for Held<T> {
    fn into_response(mut self) -> Response {
        let bytes = cbor::encode_sized(&self.answer, self.expected);
        drop(self.answer);
        // Its bytes, and the system's copy of them.
        self.room
            .shrink(bytes.len() + bytes.len().min(2 * SEND_BUFFER));
        (
            [(
                header::CONTENT_TYPE,
                HeaderValue::from_static(cbor::CONTENT_TYPE),
            )],
            Arc::new(self.room).hold(bytes),
        )
            .into_response()
    }
}

impl Entries {
    /// About what they take, encoded: their payloads, and what surrounds each.
    fn expected(&self) -> usize {
        self.entries.iter().map(|e| e.payload.len() + 128).sum()
    }
}

pub async fn read_team(
    State(app): State<Shared>,
    authed: Authed,
    Query(q): Query<Since>,
) -> Result<Held<Entries>, Problem> {
    let room = room_for(&app, &authed, app.limits.page_room()).await?;
    let (entries, more) = app
        .store
        .read(authed.device.team, Stream::Team, q.since, app.page(q.limit))
        .await
        .map_err(store_problem)?;
    let page = Entries {
        entries,
        more,
        snapshot: None,
        latest: None,
    };
    Ok(Held {
        room,
        expected: page.expected(),
        answer: page,
    })
}

pub async fn read_project(
    State(app): State<Shared>,
    authed: Authed,
    Path(InProject { project }): Path<InProject>,
    Query(q): Query<Since>,
) -> Result<Held<Entries>, Problem> {
    let project = path_id(&project)?;
    may(&app, &authed, &project).await?;
    may_read(&app, &authed, &project)?;
    let room = room_for(&app, &authed, app.limits.page_room()).await?;
    let (entries, more) = app
        .store
        .read(
            authed.device.team,
            Stream::Project(project),
            q.since,
            app.page(q.limit),
        )
        .await
        .map_err(store_problem)?;
    let latest = app
        .store
        .snapshot_upto(authed.device.team, project)
        .await
        .map_err(store_problem)?;
    let page = Entries {
        entries,
        more,
        snapshot: latest.filter(|upto| *upto > q.since),
        latest,
    };
    Ok(Held {
        room,
        expected: page.expected(),
        answer: page,
    })
}

/// Keeps a project's snapshot (TS-5) beside the ones before. Its messages up to `upto` stay for the retention
/// (SR2-01, `Limits::snapshot_retention`): the sweep forgets them after it, unless a device flagged the snapshot
/// unreadable. A snapshot not after the last one kept, or beyond the stream, is refused (409 `snapshot_refused`); one of
/// the team's own streams too (403): their entries are signed by their writers, no device reads a snapshot of them.
pub async fn put_snapshot(
    State(app): State<Shared>,
    authed: Authed,
    Path(InProject { project }): Path<InProject>,
    Cbor(req): Cbor<SnapshotPut>,
) -> Result<Cbor<SnapshotKept>, Problem> {
    let project = path_id(&project)?;
    if TEAM_STREAMS.contains(&project) {
        return Err(Problem::forbidden(
            "the team's own streams take no snapshot: their entries stay",
        ));
    }
    may(&app, &authed, &project).await?;
    if req.payload.is_empty() {
        return Err(Problem::bad_request("empty", "a snapshot carries bytes"));
    }
    if req.payload.len() > app.limits.max_file {
        return Err(Problem::too_large(app.limits.max_file));
    }
    app.store
        .put_snapshot(
            authed.device.team,
            project,
            Snapshot {
                upto: req.upto,
                device: authed.device.id,
                at: now(),
                payload: req.payload,
            },
            app.quotas_for(&authed.device.team).await?,
        )
        .await
        .map_err(store_problem)?;
    Ok(Cbor(SnapshotKept { pruned: 0 }))
}

#[derive(Debug, Deserialize)]
pub struct Before {
    #[serde(default)]
    pub before: Option<u64>,
}

#[derive(Debug, Deserialize)]
pub struct Upto {
    pub upto: u64,
}

/// A project's last snapshot, or with `?before=n` its last one before `n` (a device that found the last one
/// unreadable goes back to the one before, SR2-01).
pub async fn get_snapshot(
    State(app): State<Shared>,
    authed: Authed,
    Path(InProject { project }): Path<InProject>,
    Query(q): Query<Before>,
) -> Result<Held<SnapshotInfo>, Problem> {
    let project = path_id(&project)?;
    may(&app, &authed, &project).await?;
    // There twice, as read then as encoded.
    let room = room_for(&app, &authed, 2 * app.limits.max_file).await?;
    let s = app
        .store
        .snapshot(authed.device.team, project, q.before)
        .await
        .map_err(store_problem)?
        .ok_or_else(Problem::not_found)?;
    let expected = s.payload.len() + 128;
    let snapshot = SnapshotInfo {
        upto: s.upto,
        device: s.device.to_vec(),
        at: s.at,
        payload: s.payload,
    };
    Ok(Held {
        room,
        answer: snapshot,
        expected,
    })
}

/// A device of the project found its snapshot at `upto` unreadable (SR2-01): the snapshot is flagged, its messages are
/// never pruned while it is, and the team's administrators are told (`unreadable_snapshots`). 404 without such a
/// snapshot.
pub async fn flag_snapshot(
    State(app): State<Shared>,
    authed: Authed,
    Path(InProject { project }): Path<InProject>,
    Cbor(req): Cbor<SnapshotFlag>,
) -> Result<StatusCode, Problem> {
    let project = path_id(&project)?;
    may(&app, &authed, &project).await?;
    let found = app
        .store
        .flag_snapshot(
            authed.device.team,
            project,
            req.upto,
            authed.device.id,
            now(),
        )
        .await
        .map_err(store_problem)?;
    if !found {
        return Err(Problem::not_found());
    }
    Metrics::inc(&app.metrics.unreadable_snapshots);
    Ok(StatusCode::NO_CONTENT)
}

/// An administrator removes a project's snapshot at `?upto=n` (SR2-01): the one before, and the messages after it,
/// take its place. 404 without such a snapshot; 409 `snapshot_refused` for the one the stream was pruned to (its
/// messages are gone: nothing would take its place).
pub async fn remove_snapshot(
    State(app): State<Shared>,
    authed: Authed,
    Path(InProject { project }): Path<InProject>,
    Query(q): Query<Upto>,
) -> Result<StatusCode, Problem> {
    let project = path_id(&project)?;
    if !authed.is_admin() {
        return Err(Problem::forbidden(
            "only an administrator removes a snapshot",
        ));
    }
    let found = app
        .store
        .remove_snapshot(authed.device.team, project, q.upto)
        .await
        .map_err(store_problem)?;
    if !found {
        return Err(Problem::not_found());
    }
    Ok(StatusCode::NO_CONTENT)
}

/// The entries the server's operator removed from the team's streams (`drop-entry`, SR2-02): every device of the team
/// reads them, to take the hole for what it is rather than a rollback, and its administrators are told. A project's
/// entries are listed to the devices that have access to it.
pub async fn dropped(
    State(app): State<Shared>,
    authed: Authed,
) -> Result<Cbor<DroppedEntries>, Problem> {
    let team = authed.device.team;
    let all = app.store.dropped(team).await.map_err(store_problem)?;
    let mut dropped = Vec::with_capacity(all.len());
    for d in all {
        if let Some(project) = d.project {
            let access = app
                .store
                .access(team, project)
                .await
                .map_err(store_problem)?;
            if access.is_some_and(|a| !a.admits(&authed.device.id)) {
                continue;
            }
        }
        dropped.push(DroppedInfo {
            project: d.project.map(|p| p.to_vec()),
            seq: d.seq,
            kind: d.kind,
            epoch: d.epoch,
            device: d.device.to_vec(),
            written_at: d.written_at,
            digest: d.digest.to_vec(),
            at: d.at,
        });
    }
    Ok(Cbor(DroppedEntries { dropped }))
}

/// The team's snapshots a device found unreadable, each with the device that posted it (SR2-01): for its
/// administrators.
pub async fn unreadable_snapshots(
    State(app): State<Shared>,
    authed: Authed,
) -> Result<Cbor<UnreadableSnapshots>, Problem> {
    if !authed.is_admin() {
        return Err(Problem::forbidden(
            "only an administrator reads the unreadable snapshots",
        ));
    }
    let list = app
        .store
        .unreadable_snapshots(authed.device.team)
        .await
        .map_err(store_problem)?;
    Ok(Cbor(UnreadableSnapshots {
        snapshots: list
            .into_iter()
            .map(|u| UnreadableInfo {
                project: u.project.to_vec(),
                upto: u.upto,
                device: u.device.to_vec(),
                at: u.at,
                flagged_by: u.flagged_by.to_vec(),
                flagged_at: u.flagged_at,
            })
            .collect(),
    }))
}

// The files (SR2-03). Each is attached to a project at its putting (or to the team, under one of `TEAM_STREAMS`): it
// is read by the devices that have access to that project, as its stream, and deleted by the device that put it or an
// administrator. A file attached to nothing (put by the old route, or before SR2-03) is its author's and the
// administrators' alone, until one of them reads it under a project, which attaches it there.

/// Whether `file` may be read under `project` (None: the old route), attaching it to `project` when it is attached to
/// nothing and the device may: its author or an administrator. A file of another project is not found under this one.
async fn readable(
    app: &Shared,
    authed: &Authed,
    project: Option<Id>,
    file: Id,
) -> Result<StoredFile, Problem> {
    let team = authed.device.team;
    if let Some(p) = &project {
        may(app, authed, p).await?;
        may_read(app, authed, p)?;
    }
    let stored = app
        .store
        .file(team, file)
        .await
        .map_err(store_problem)?
        .ok_or_else(Problem::not_found)?;
    match (stored.project, project) {
        (Some(attached), Some(asked)) if attached == asked => {}
        (Some(_), Some(_)) => return Err(Problem::not_found()),
        (Some(attached), None) => may(app, authed, &attached).await?,
        (None, asked) => {
            if stored.device != authed.device.id && !authed.is_admin() {
                // Not found rather than refused: the old files stay out of sight of the others until attached.
                return Err(Problem::not_found());
            }
            if let Some(asked) = asked {
                app.store
                    .attach_file(team, file, asked)
                    .await
                    .map_err(store_problem)?;
            }
        }
    }
    Ok(stored)
}

async fn put_file_in(
    app: Shared,
    authed: Authed,
    project: Option<Id>,
    file: Id,
    req: Request,
) -> Result<StatusCode, Problem> {
    if let Some(p) = &project {
        may(&app, &authed, p).await?;
        // The audit of the stations (AU-3) carries its facts in its entries: no file joins them.
        if AUDIT_STREAMS.contains(p) {
            return Err(Problem::forbidden("the streams of the audit take no file"));
        }
    }
    let max = app.max_file() as usize;
    let bytes: Bytes = body::read(req, max).await?;
    if bytes.is_empty() {
        return Err(Problem::bad_request("empty", "a file carries bytes"));
    }
    let team = authed.device.team;
    app.store
        .reserve_file(
            team,
            file,
            project,
            bytes.len() as u64,
            authed.device.id,
            now(),
            app.quotas_for(&authed.device.team).await?,
        )
        .await
        .map_err(store_problem)?;
    let size = bytes.len() as u64;
    if let Err(e) = app.blobs.put(&team, &file, bytes).await {
        tracing::error!("{e}");
        let _ = app.store.delete_file(team, file).await;
        return Err(Problem::internal());
    }
    Metrics::inc(&app.metrics.files_written);
    app.metrics
        .file_bytes
        .fetch_add(size, std::sync::atomic::Ordering::Relaxed);
    Ok(StatusCode::CREATED)
}

async fn get_file_in(
    app: Shared,
    authed: Authed,
    project: Option<Id>,
    file: Id,
) -> Result<Response, Problem> {
    let stored = readable(&app, &authed, project, file).await?;
    let team = authed.device.team;
    let failed = |e: BlobError| {
        tracing::error!("{e}");
        Problem::internal()
    };
    // Twice a small file: its piece, and the system's copy of it.
    let held = (stored.size as usize).saturating_mul(2).min(WINDOW);
    let room = Arc::new(app.budget.take(&team, Lane::Answer, held).await?);
    let mut blob = app
        .blobs
        .open(&team, &file)
        .await
        .map_err(failed)?
        .ok_or_else(Problem::not_found)?;
    let length = blob.length.unwrap_or(stored.size);
    // The first piece before the answer: a store that fails at once still answers 500.
    let first = blob.pieces.try_next().await.map_err(failed)?;
    let until = Instant::now() + app.limits.pace().for_length(length);
    let pieces = futures_util::stream::iter(first.map(Ok))
        .chain(blob.pieces)
        .map(move |piece| {
            let piece = piece.inspect_err(|e| tracing::error!("{e}"))?;
            if Instant::now() > until {
                return Err(BlobError("a file read too slowly".into()));
            }
            Ok(room.clone().hold(piece))
        });
    Ok((
        [
            (
                header::CONTENT_TYPE,
                HeaderValue::from_static("application/octet-stream"),
            ),
            (header::CONTENT_LENGTH, HeaderValue::from(length)),
        ],
        Body::from_stream(pieces),
    )
        .into_response())
}

async fn delete_file_in(
    app: Shared,
    authed: Authed,
    project: Option<Id>,
    file: Id,
) -> Result<StatusCode, Problem> {
    let team = authed.device.team;
    let stored = app
        .store
        .file(team, file)
        .await
        .map_err(store_problem)?
        .ok_or_else(Problem::not_found)?;
    if let (Some(attached), Some(asked)) = (stored.project, project) {
        if attached != asked {
            return Err(Problem::not_found());
        }
    }
    if stored.device != authed.device.id && !authed.is_admin() {
        // Seen by the device or not, a file is deleted by its author or an administrator alone: the deletion is final.
        if let Some(attached) = stored.project {
            may(&app, &authed, &attached).await?;
        } else {
            return Err(Problem::not_found());
        }
        Metrics::inc(&app.metrics.refused_access);
        return Err(Problem::forbidden(
            "a file is deleted by the device that put it or an administrator",
        ));
    }
    if app
        .store
        .delete_file(team, file)
        .await
        .map_err(store_problem)?
        .is_none()
    {
        return Err(Problem::not_found());
    }
    if let Err(e) = app.blobs.delete(&team, &file).await {
        // The place is given back; the bytes left behind are encrypted, and a sweep can take them later.
        tracing::warn!("{e}");
    }
    Ok(StatusCode::NO_CONTENT)
}

/// `PUT /v1/projects/{project}/files/{file}`: a file attached to the project.
pub async fn put_project_file(
    State(app): State<Shared>,
    authed: Authed,
    Path(InProjectFile { project, file }): Path<InProjectFile>,
    req: Request,
) -> Result<StatusCode, Problem> {
    let (project, file) = (path_id(&project)?, path_id(&file)?);
    put_file_in(app, authed, Some(project), file, req).await
}

pub async fn get_project_file(
    State(app): State<Shared>,
    authed: Authed,
    Path(InProjectFile { project, file }): Path<InProjectFile>,
) -> Result<Response, Problem> {
    let (project, file) = (path_id(&project)?, path_id(&file)?);
    get_file_in(app, authed, Some(project), file).await
}

pub async fn delete_project_file(
    State(app): State<Shared>,
    authed: Authed,
    Path(InProjectFile { project, file }): Path<InProjectFile>,
) -> Result<StatusCode, Problem> {
    let (project, file) = (path_id(&project)?, path_id(&file)?);
    delete_file_in(app, authed, Some(project), file).await
}

/// The old route (before SR2-03), kept for one version: a file put here is attached to nothing.
pub async fn put_file(
    State(app): State<Shared>,
    authed: Authed,
    Path(InFile { file }): Path<InFile>,
    req: Request,
) -> Result<StatusCode, Problem> {
    let file = path_id(&file)?;
    put_file_in(app, authed, None, file, req).await
}

pub async fn get_file(
    State(app): State<Shared>,
    authed: Authed,
    Path(InFile { file }): Path<InFile>,
) -> Result<Response, Problem> {
    let file = path_id(&file)?;
    get_file_in(app, authed, None, file).await
}

pub async fn delete_file(
    State(app): State<Shared>,
    authed: Authed,
    Path(InFile { file }): Path<InFile>,
) -> Result<StatusCode, Problem> {
    let file = path_id(&file)?;
    delete_file_in(app, authed, None, file).await
}

pub async fn usage(State(app): State<Shared>, authed: Authed) -> Result<Cbor<Usage>, Problem> {
    let used = app
        .store
        .used_bytes(authed.device.team)
        .await
        .map_err(store_problem)?;
    Ok(Cbor(Usage {
        used,
        quota: app.server.team_bytes(&authed.device.team),
        max_file: app.max_file(),
        max_entry: app.limits.max_entry as u64,
    }))
}
