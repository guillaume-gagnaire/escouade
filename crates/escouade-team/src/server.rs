//! « Gérer le serveur » as a client speaks it (MT-2, MT-10, `docs/TEAM-MULTI.md` §5.4, §13, §4.5): the routes of the
//! server itself, for its owner and its operators, on the device's session; and what goes with them outside of a
//! session: a recovery asked, and the new certificate of a server installed again.
//!
//! - **The recovery asked** ([`RecoveryToken`]): this device draws the token, and sends its SHA-256 alone; once the
//!   operator granted it, the same token enrols this device (`Team::look_back`, then `Team::recover`). Nobody else ever sees it. The
//!   [`RecoveryToken::check`] is what the two people compare, out of Escouade.
//! - **The new certificate** ([`publish_cert`], [`Team::server_cert_in`]): a server installed again or restored has
//!   another certificate (§4.5). An administrator who proved it signs its fingerprint in the team's stream
//!   [`CERT_STREAM`]; the devices the old pin keeps away read the last ones **without a session**, over a connection
//!   that trusts nothing yet and carries nothing secret, and follow the one an administrator of their team signed for
//!   the very certificate the server presents.

use escouade_team_crypto::ServerCert;
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use crate::client::{call_patient, cbor_call, ok_cbor, refusal, Call, Method, Transport};
use crate::team::Team;
use crate::wire::{self, *};
use crate::{ClientError, Error, ServerClient, ServerSession};

/// The stream of the fingerprints the administrators signed: a project id no client draws (16 bytes).
pub const CERT_STREAM: escouade_team_crypto::ProjectId =
    escouade_team_crypto::ProjectId(*b"escouade/srvcert");

/// A piece of a backup as it travels, at most (the server's `backup::PIECE`).
pub const PIECE: usize = 4 << 20;

fn plain(method: Method, path: impl Into<String>) -> Call {
    Call {
        method,
        path: path.into(),
        content_type: None,
        body: Vec::new(),
        token: None,
    }
}

fn no_content(reply: crate::client::Reply) -> Result<(), ClientError> {
    match reply.status {
        204 => Ok(()),
        _ => Err(refusal(&reply)),
    }
}

impl ServerSession {
    async fn get<T: serde::de::DeserializeOwned>(&self, path: &str) -> Result<T, ClientError> {
        ok_cbor(self.authed(plain(Method::Get, path)).await?)
    }

    async fn send_to<T: serde::de::DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        body: &impl serde::Serialize,
    ) -> Result<T, ClientError> {
        ok_cbor(self.authed(cbor_call(method, path.into(), body)).await?)
    }

    async fn tell(&self, path: &str, body: &impl serde::Serialize) -> Result<(), ClientError> {
        no_content(
            self.authed(cbor_call(Method::Post, path.into(), body))
                .await?,
        )
    }

    /// The roles of the server and the one of this device's account. None when it has none (`not_operator`).
    pub async fn server_roles(&self) -> Result<Option<Roles>, ClientError> {
        match self.get("/v2/server/roles").await {
            Err(e) if e.code() == Some("not_operator") => Ok(None),
            r => r.map(Some),
        }
    }

    pub async fn server_policy(&self) -> Result<PolicyWire, ClientError> {
        self.get("/v2/server/policy").await
    }

    pub async fn set_server_policy(&self, policy: &PolicyWire) -> Result<PolicyWire, ClientError> {
        self.send_to(Method::Put, "/v2/server/policy", policy).await
    }

    /// An account named an operator or no longer one (the owner's gesture), or allowed to make teams or no longer.
    pub async fn set_server_role(
        &self,
        account: &[u8; 16],
        role: ServerRole,
        on: bool,
    ) -> Result<(), ClientError> {
        let path = match role {
            ServerRole::Creator => "/v2/server/creators",
            _ => "/v2/server/operators",
        };
        let account = account.to_vec();
        self.tell(path, &RoleChange { account, on }).await
    }

    pub async fn server_teams(&self) -> Result<Vec<TeamWire>, ClientError> {
        Ok(self.get::<Teams>("/v2/server/teams").await?.teams)
    }

    /// A team suspended, or served again.
    pub async fn suspend_team(&self, team: &[u8; 16], on: bool) -> Result<(), ClientError> {
        let what = if on { "suspend" } else { "resume" };
        let path = format!("/v2/server/teams/{}/{what}", hex::encode(team));
        no_content(self.authed(plain(Method::Post, path)).await?)
    }

    /// A team's own quota, or the policy's again (None).
    pub async fn set_team_quota(
        &self,
        team: &[u8; 16],
        quota: Option<u64>,
    ) -> Result<(), ClientError> {
        let path = format!("/v2/server/teams/{}/quota", hex::encode(team));
        let call = cbor_call(Method::Put, path, &TeamQuota { quota });
        no_content(self.authed(call).await?)
    }

    /// A team erased for good, its id typed again (the server compares them).
    pub async fn erase_team(&self, team: &[u8; 16], confirm: &str) -> Result<(), ClientError> {
        let path = format!("/v2/server/teams/{}/erase", hex::encode(team));
        let confirm = confirm.trim().to_string();
        self.tell(&path, &Erase { confirm }).await
    }

    /// « Renouveler le certificat »: another key, signed by the one before; the clients follow by themselves.
    pub async fn rotate_certificate(&self) -> Result<CertificateRotated, ClientError> {
        let call = plain(Method::Post, "/v2/server/certificate/rotate");
        ok_cbor(self.authed(call).await?)
    }

    /// What waits for the owner and the operators.
    pub async fn server_asked(&self) -> Result<ServerAsked, ClientError> {
        self.get("/v2/server/asked").await
    }

    pub async fn settle_recovery(
        &self,
        token_hash: &[u8; 32],
        grant: bool,
    ) -> Result<(), ClientError> {
        let body = RecoverySettle {
            token_hash: token_hash.to_vec(),
            grant,
        };
        self.tell("/v2/server/recovery", &body).await
    }

    /// The entry a team asked to remove: removed (its digest as it was shown), or left.
    pub async fn settle_entry(&self, entry: &EntrySettle) -> Result<(), ClientError> {
        self.tell("/v2/server/drop-entry", entry).await
    }

    pub async fn server_audit_key(&self) -> Result<ServerAuditKey, ClientError> {
        self.get("/v2/server/audit-key").await
    }

    pub async fn server_config(&self) -> Result<ServerConfigInfo, ClientError> {
        self.get("/v2/server/config").await
    }

    pub async fn server_update(&self) -> Result<ServerUpdateInfo, ClientError> {
        self.get("/v2/server/update").await
    }

    pub async fn update_server(&self, to: Option<String>) -> Result<ServerUpdated, ClientError> {
        self.send_to(Method::Post, "/v2/server/update", &ServerUpdateAsk { to })
            .await
    }

    /// The server starts making its backup; [`Self::backup_state`] says when it is ready.
    pub async fn make_backup(&self) -> Result<ServerTransfer, ClientError> {
        ok_cbor(
            self.authed(plain(Method::Post, "/v2/server/backup"))
                .await?,
        )
    }

    pub async fn backup_state(&self) -> Result<ServerTransfer, ClientError> {
        self.get("/v2/server/backup").await
    }

    /// The piece of the backup at its byte `offset`.
    pub async fn backup_piece(&self, offset: u64) -> Result<Vec<u8>, ClientError> {
        let path = format!("/v2/server/backup/{offset}");
        let reply = self.authed(plain(Method::Get, path)).await?;
        match reply.status {
            200 => Ok(reply.body),
            _ => Err(refusal(&reply)),
        }
    }

    /// The backup was taken: the server removes it.
    pub async fn forget_backup(&self) -> Result<(), ClientError> {
        no_content(
            self.authed(plain(Method::Delete, "/v2/server/backup"))
                .await?,
        )
    }

    pub async fn begin_restore(&self, size: u64) -> Result<ServerTransfer, ClientError> {
        self.send_to(Method::Post, "/v2/server/restore", &RestoreBegin { size })
            .await
    }

    pub async fn restore_piece(
        &self,
        offset: u64,
        bytes: Vec<u8>,
    ) -> Result<ServerTransfer, ClientError> {
        let call = Call {
            content_type: Some("application/octet-stream"),
            body: bytes,
            ..plain(Method::Put, format!("/v2/server/restore/{offset}"))
        };
        ok_cbor(self.authed(call).await?)
    }

    pub async fn apply_restore(&self) -> Result<ServerTransfer, ClientError> {
        ok_cbor(
            self.authed(plain(Method::Post, "/v2/server/restore/apply"))
                .await?,
        )
    }

    pub async fn restore_state(&self) -> Result<ServerTransfer, ClientError> {
        self.get("/v2/server/restore").await
    }
}

impl ServerClient {
    /// The entry `seq` of a stream of the team (`project` None: the team's own), with the digest the operator is shown.
    pub async fn entry_digest(
        &self,
        project: Option<&[u8; 16]>,
        seq: u64,
    ) -> Result<Option<[u8; 32]>, ClientError> {
        let since = seq.saturating_sub(1);
        let page = match project {
            None => self.read_team(since, Some(1)).await?,
            Some(p) => self.read_project(p, since, Some(1)).await?,
        };
        Ok(page
            .entries
            .iter()
            .find(|e| e.seq == seq)
            .map(|e| Sha256::digest(wire::encode(e)).into()))
    }

    /// « Demander à l'opérateur de la retirer »: the entry that blocks the team or a project, named to the server's
    /// operator by the digest this device reads of it (an administrator's). [`Error::Refused`] when it is not there.
    pub async fn ask_drop(&self, project: Option<&[u8; 16]>, seq: u64) -> Result<(), Error> {
        let digest = self
            .entry_digest(project, seq)
            .await?
            .ok_or_else(|| Error::Refused("this entry is no longer there".into()))?;
        let body = EntryReport {
            project: project.map(|p| p.to_vec()),
            seq,
            digest: digest.to_vec(),
        };
        let call = cbor_call(Method::Post, "/blocked".into(), &body);
        Ok(no_content(self.authed(call).await?)?)
    }

    /// What the team's administrators asked the operator to remove, that waits still.
    pub async fn blocked(&self) -> Result<Vec<EntryAsked>, ClientError> {
        let reply = self.authed(plain(Method::Get, "/blocked")).await?;
        Ok(ok_cbor::<EntriesAsked>(reply)?.entries)
    }

    /// The public half of the server's audit key, for an administrator to write in the team's register.
    pub async fn audit_key(&self) -> Result<ServerAuditKey, ClientError> {
        ok_cbor(self.authed(plain(Method::Get, "/audit-key")).await?)
    }
}

// === A recovery asked ===

/// The token of a recovery, drawn by the device that asks: 32 random bytes in base64url, as the server's own.
pub struct RecoveryToken(Zeroizing<String>);

impl RecoveryToken {
    pub fn draw() -> Result<Self, Error> {
        use base64::Engine as _;
        let mut bytes = Zeroizing::new([0u8; 32]);
        getrandom::fill(&mut *bytes).map_err(|e| Error::Encoding(e.to_string()))?;
        let text = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(*bytes);
        Ok(Self(Zeroizing::new(text)))
    }

    /// A token this device kept.
    pub fn kept(text: &str) -> Self {
        Self(Zeroizing::new(text.to_string()))
    }

    pub fn secret(&self) -> &str {
        &self.0
    }

    /// What the server knows of it.
    pub fn hash(&self) -> [u8; 32] {
        Sha256::digest(self.0.as_bytes()).into()
    }

    /// What the asker says to the operator, who compares it with the request: see [`check_of`].
    pub fn check(&self) -> String {
        check_of(&self.hash())
    }
}

/// The eight characters that tell one request from another, on both screens (`7F3A-91C2`): the start of the token's
/// hash. It is no secret; anyone who knows a team's id may ask, and the operator grants the one its holder names.
pub fn check_of(token_hash: &[u8]) -> String {
    let h = hex::encode_upper(&token_hash[..token_hash.len().min(4)]);
    let (a, b) = h.split_at(h.len() / 2);
    format!("{a}-{b}")
}

/// Asks the server's operators to let `team` be recovered by the holder of `token`.
pub async fn ask_recovery(
    transport: &dyn Transport,
    team: &[u8; 16],
    token: &RecoveryToken,
) -> Result<(), ClientError> {
    let body = RecoveryAsk {
        team: team.to_vec(),
        token_hash: token.hash().to_vec(),
    };
    let call = cbor_call(Method::Post, "/v2/recovery".into(), &body);
    no_content(call_patient(transport, call).await?)
}

/// What became of it. « waiting » also when the server knows no such team: it does not say so.
pub async fn recovery_state(
    transport: &dyn Transport,
    token: &RecoveryToken,
) -> Result<RecoveryAnswer, ClientError> {
    let body = RecoveryLook {
        token_hash: token.hash().to_vec(),
    };
    let call = cbor_call(Method::Post, "/v2/recovery/state".into(), &body);
    Ok(ok_cbor::<RecoveryState>(transport.call(call).await?)?.state)
}

// === The new certificate of a server installed again ===

/// The certificate a server presents, or that this device pins.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Presented {
    pub server: [u8; 16],
    pub fingerprint: [u8; 32],
}

fn read_cert(payload: &[u8]) -> Option<ServerCert> {
    wire::decode::<ServerCert>(payload).ok()
}

/// What the administrators of `team` signed of their server's certificate, as the server gives it to whoever asks,
/// the newest last: nothing of it is checked yet ([`Team::server_cert_in`]). `transport` may trust nothing: nothing
/// secret is sent.
pub async fn passages(
    transport: &dyn Transport,
    team: &[u8; 16],
) -> Result<Vec<ServerCert>, ClientError> {
    let path = format!("/v2/passages/{}", hex::encode(team));
    let reply = transport.call(plain(Method::Get, path)).await?;
    let given: Passages = ok_cbor(reply)?;
    Ok(given.signed.iter().filter_map(|b| read_cert(b)).collect())
}

impl Team {
    /// Whether one of `given` is the word of an administrator of this team, as this device knows it, on the very
    /// certificate `seen` (its server and its key, whatever the address it is reached by); never one signed before
    /// `since` (when this device last pinned that server, in seconds): an old word played again does not bring an old
    /// certificate back.
    pub fn server_cert_in(
        &self,
        given: &[ServerCert],
        seen: &Presented,
        since: u64,
    ) -> Result<bool, Error> {
        for c in given {
            let named =
                c.server == seen.server && c.fingerprint == seen.fingerprint && c.at >= since;
            if named && self.device().server_cert_holds(c)? {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

/// Says to the team the certificate of its server, as this administrator's device pins it and speaks to it now: one
/// entry, signed by its leaf, unless the last one an administrator signed names it already. Whether it wrote one.
pub async fn publish_cert(team: &Team, now: &Presented, at: u64) -> Result<bool, Error> {
    if !team.is_admin()? {
        return Ok(false);
    }
    // Read without its own session's help: what a device kept away reads is what counts.
    let given = passages(team.client().server().transport(), &team.id()).await?;
    let mut last = None;
    for c in &given {
        if team.device().server_cert_holds(c)? {
            last = Some(c);
        }
    }
    if last.is_some_and(|c| c.server == now.server && c.fingerprint == now.fingerprint) {
        return Ok(false);
    }
    let cert = team
        .device()
        .sign_server_cert(now.server, now.fingerprint, at)?;
    team.client()
        .append_project(&CERT_STREAM.0, &wire::encode(&cert))
        .await?;
    Ok(true)
}
