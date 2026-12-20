//! The claim of a new team server, without a console (MT-2, `docs/TEAM-MULTI.md` § 5.2 and § 4.5): the first account
//! becomes the server's owner from Escouade, without `init` nor a terminal.
//!
//! - **The owner's key inscribed beforehand** (P4): `ESCOUADE_OWNER` (or `--owner`) holds the public key of a computer of
//!   Escouade (`escouade-owner:ed25519:…`); no secret. That key alone takes the server: `POST /v2/claim/challenge` gives a
//!   challenge, and `POST /v2/claim` carries its signature of [`escouade_cert::claim::message`]: `escouade/claim/v1`, the
//!   address the app typed (the request's `Host`), the kind (`team`), the server's id, the challenge, the fingerprint of
//!   its own certificate (`-` without one) and the public key of the device that becomes the owner's. A signature is
//!   replayed neither on another server, nor on the other kind, nor through a relay that shows another certificate.
//! - **The claim code of the log** (P5), without `ESCOUADE_OWNER`: 10 letters drawn at each start while the server has no
//!   owner, written in its log on one line with the short fingerprint of its own certificate
//!   (`Code de prise : H4NQ-7X2K-PM · AB3D-EF5G-HJ6K-MN7P`). One try a minute, a pause after five wrong ones, by
//!   source (ESC-971: a stranger's wrong codes never make the owner's right one refused), under a wide ceiling of all
//!   sources.
//! - **The certificate bound to the claim**: when `ESCOUADE_CLAIM_KEY` is set, the challenge's answer and the claim's
//!   carry the HMAC-SHA-256 of the fingerprint under it (`escouade_cert::proof::claim_mac`): the client checks it against
//!   the certificate it sees before it signs or pins anything. The server forgets the key once taken.
//! - **The setup key** (ESC-977), without `ESCOUADE_OWNER`: the UUID v4 the user posed in `ESCOUADE_SETUP_KEY`. The
//!   client proves it holds it, never sending it: the claim carries the HMAC-SHA-256 under it of
//!   [`escouade_cert::setup::message`] (`escouade/setup/v1`, the address, the kind, the server's id, the challenge, the
//!   fingerprint, the device's key), checked in constant time, its tries bounded by source as the claim code's. The
//!   challenge carries the MAC of the fingerprint under it (`setup_mac`), which the client checks before it sends
//!   anything. `/.well-known/escouade` says `setup` while it waits; the claim code of the log stays, as a fallback.
//! - **Taken**, the server is taken by these ways no more ([`StoreError::ServerTaken`]); its owner who lost every device
//!   changes `ESCOUADE_OWNER` and restarts it: the new key alone takes it again (the owner's recovery), the owner of
//!   before is an owner no more.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use escouade_cert::claim::{self as c, CodeGate, CodeRefusal, OwnerKey};
use escouade_cert::setup::{self, SetupGate};
use escouade_cert::{Fingerprint, ServerId};
use serde::{Deserialize, Serialize};

use crate::config::ClaimConfig;
use crate::db::StoreError;
use crate::transport::{Cbor, Problem};
use crate::util::now;
use crate::{ClientIp, Shared};

/// The kind this server says in what the owner's key signs.
pub const KIND: &str = "team";
/// How long a claim's challenge waits for its signature.
pub const CHALLENGE_TTL: Duration = Duration::from_secs(120);
/// The claim's challenges that wait at most at once, of all sources: a wide ceiling (ESC-971).
pub const MAX_CHALLENGES: usize = 256;
/// The claim's challenges of one source that wait at most at once (ESC-971): a stranger who asks for challenges never
/// takes the owner's place.
pub const CHALLENGES_PER_SOURCE: usize = 4;

/// How the server may be taken, from its start to its claim.
pub struct Claim {
    owner: Option<OwnerKey>,
    claim_key: Mutex<Option<[u8; 32]>>,
    server: Mutex<ServerId>,
    open: AtomicBool,
    recover: AtomicBool,
    code: Mutex<Option<CodeGate>>,
    /// The setup key that waits (ESC-977), and its tries: forgotten once the server is taken.
    setup: Mutex<Option<SetupGate>>,
    /// Each challenge that waits: until when, and the source that asked for it.
    challenges: Mutex<HashMap<[u8; 32], (Instant, String)>>,
}

impl Claim {
    /// From the configuration and the base: `owned`, the server has an owner; `taken_by`, the key of `ESCOUADE_OWNER`
    /// that took it. Open while it has no owner, or when `ESCOUADE_OWNER` names another key than the one that took it
    /// (the owner's recovery); a claim code drawn when it is open without `ESCOUADE_OWNER`.
    pub fn new(
        config: &ClaimConfig,
        server: ServerId,
        owned: bool,
        taken_by: Option<[u8; 32]>,
    ) -> Claim {
        let recover = owned && config.owner.is_some_and(|k| Some(k.0) != taken_by);
        let open = !owned || recover;
        let code = (open && config.owner.is_none()).then(|| CodeGate::shown(&c::draw_code()));
        Claim {
            owner: config.owner,
            // Kept while the server may be taken: forgotten once it is.
            claim_key: Mutex::new(config.claim_key.filter(|_| open)),
            server: Mutex::new(server),
            open: AtomicBool::new(open),
            recover: AtomicBool::new(recover),
            code: Mutex::new(code),
            // A new server alone, without an owner's key: never one taken, nor in recovery.
            setup: Mutex::new(
                config
                    .setup
                    .clone()
                    .filter(|_| !owned && config.owner.is_none())
                    .map(SetupGate::new),
            ),
            challenges: Mutex::new(HashMap::new()),
        }
    }

    /// A claim that is closed: a server that is taken, and that no way takes again.
    pub fn closed(server: ServerId) -> Claim {
        Claim {
            owner: None,
            claim_key: Mutex::new(None),
            server: Mutex::new(server),
            open: AtomicBool::new(false),
            recover: AtomicBool::new(false),
            code: Mutex::new(None),
            setup: Mutex::new(None),
            challenges: Mutex::new(HashMap::new()),
        }
    }

    /// The server waits for its setup key (ESC-977): `/.well-known/escouade` says `setup`.
    pub fn has_setup(&self) -> bool {
        self.is_open()
            && self
                .setup
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .is_some()
    }

    /// The MAC of `fingerprint` under the setup key, when it waits.
    fn setup_mac(&self, fingerprint: Option<&Fingerprint>) -> Option<[u8; 32]> {
        let gate = self.setup.lock().unwrap_or_else(|e| e.into_inner());
        Some(gate.as_ref()?.fingerprint_mac(&self.server(), fingerprint?))
    }

    /// The server may be taken (`/.well-known/escouade` says it: `claimable`).
    pub fn is_open(&self) -> bool {
        self.open.load(Ordering::SeqCst)
    }

    /// It waits for the owner's recovery (`ESCOUADE_OWNER` changed).
    pub fn is_recovery(&self) -> bool {
        self.recover.load(Ordering::SeqCst)
    }

    /// The owner's key it waits for, while it may be taken: no secret.
    pub fn owner(&self) -> Option<OwnerKey> {
        self.owner.filter(|_| self.is_open())
    }

    /// The server's id, as the claim signs it.
    pub fn server(&self) -> ServerId {
        *self.server.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Its own certificate's id, once known (`Server::set_tls`).
    pub fn set_server(&self, id: ServerId) {
        *self.server.lock().unwrap_or_else(|e| e.into_inner()) = id;
    }

    /// The claim key is set (and not forgotten yet).
    pub fn has_claim_key(&self) -> bool {
        self.claim_key
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_some()
    }

    /// The line of the log at the start, while the server waits for its owner: its claim code with the short
    /// fingerprint of its own certificate, or the key it waits for. None once it is taken.
    pub fn log_line(&self, fingerprint: Option<&Fingerprint>) -> Option<String> {
        if !self.is_open() {
            return None;
        }
        if let Some(gate) = &*self.code.lock().unwrap_or_else(|e| e.into_inner()) {
            return Some(c::log_line(gate.code(), fingerprint));
        }
        Some(if self.is_recovery() {
            "Ce serveur attend la reprise par son propriétaire (ESCOUADE_OWNER a changé) : prends-le depuis Escouade, Réglages › Serveurs › Ajouter un serveur.".into()
        } else {
            "Ce serveur attend son propriétaire (ESCOUADE_OWNER) : prends-le depuis Escouade, Réglages › Serveurs › Ajouter un serveur.".into()
        })
    }

    /// The MAC of `fingerprint` under the claim key, when it is set.
    fn mac(&self, fingerprint: Option<&Fingerprint>) -> Option<[u8; 32]> {
        let key = (*self.claim_key.lock().unwrap_or_else(|e| e.into_inner()))?;
        Some(escouade_cert::proof::claim_mac(
            &key,
            &self.server(),
            fingerprint?,
        ))
    }

    /// A challenge for `source`: refused past its own few that wait, or past the ceiling of all sources.
    fn new_challenge(&self, source: &str) -> Result<[u8; 32], Problem> {
        let mut waiting = self.challenges.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        waiting.retain(|_, (until, _)| *until > now);
        if waiting.values().filter(|(_, s)| s == source).count() >= CHALLENGES_PER_SOURCE {
            return Err(Problem::new(
                StatusCode::TOO_MANY_REQUESTS,
                "busy",
                "too many claims at once from this address: try again in two minutes",
            ));
        }
        if waiting.len() >= MAX_CHALLENGES {
            return Err(Problem::new(
                StatusCode::SERVICE_UNAVAILABLE,
                "busy",
                "too many claims at once: try again in a minute",
            ));
        }
        let challenge: [u8; 32] = crate::util::random();
        waiting.insert(challenge, (now + CHALLENGE_TTL, source.to_string()));
        Ok(challenge)
    }

    fn take_challenge(&self, challenge: &[u8; 32]) -> bool {
        let mut waiting = self.challenges.lock().unwrap_or_else(|e| e.into_inner());
        waiting
            .remove(challenge)
            .is_some_and(|(until, _)| until > Instant::now())
    }

    /// Taken: closed, its code, its claim key and its setup key forgotten.
    fn taken(&self) {
        self.open.store(false, Ordering::SeqCst);
        self.recover.store(false, Ordering::SeqCst);
        *self.code.lock().unwrap_or_else(|e| e.into_inner()) = None;
        *self.setup.lock().unwrap_or_else(|e| e.into_inner()) = None;
        *self.claim_key.lock().unwrap_or_else(|e| e.into_inner()) = None;
        self.challenges
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
    }

    /// Forgets the challenges whose time is over.
    pub fn sweep(&self) {
        let now = Instant::now();
        self.challenges
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|_, (until, _)| *until > now);
    }
}

pub mod wire {
    use super::*;

    /// The challenge the owner's key signs (or the setup key proves, ESC-977), and the proof of the certificate: its
    /// fingerprint (SHA-256 of its SPKI) and its MAC under `ESCOUADE_CLAIM_KEY`, when the server holds its own
    /// certificate (and the key is set); its MAC under `ESCOUADE_SETUP_KEY` (`setup_mac`), when that key waits.
    #[derive(Debug, Serialize, Deserialize)]
    pub struct ClaimChallenge {
        pub kind: String,
        #[serde(with = "serde_bytes")]
        pub server: Vec<u8>,
        #[serde(with = "serde_bytes")]
        pub challenge: Vec<u8>,
        pub expires_in: u64,
        #[serde(
            default,
            with = "crate::api::wire::opt_bytes",
            skip_serializing_if = "Option::is_none"
        )]
        pub fingerprint: Option<Vec<u8>>,
        #[serde(
            default,
            with = "crate::api::wire::opt_bytes",
            skip_serializing_if = "Option::is_none"
        )]
        pub mac: Option<Vec<u8>>,
        #[serde(
            default,
            with = "crate::api::wire::opt_bytes",
            skip_serializing_if = "Option::is_none"
        )]
        pub setup_mac: Option<Vec<u8>>,
    }

    /// A claim: the address the app typed, the public key of the device that becomes the owner's, and the challenge
    /// with its signature by the owner's key, or with the proof of the setup key (`setup`, ESC-977: the HMAC-SHA-256
    /// under it of `escouade_cert::setup::message`), or the claim code of the log.
    #[derive(Debug, Default, Serialize, Deserialize)]
    pub struct ServerClaimRequest {
        pub address: String,
        #[serde(with = "serde_bytes")]
        pub public_key: Vec<u8>,
        #[serde(
            default,
            with = "crate::api::wire::opt_bytes",
            skip_serializing_if = "Option::is_none"
        )]
        pub challenge: Option<Vec<u8>>,
        #[serde(
            default,
            with = "crate::api::wire::opt_bytes",
            skip_serializing_if = "Option::is_none"
        )]
        pub signature: Option<Vec<u8>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub code: Option<String>,
        #[serde(
            default,
            with = "crate::api::wire::opt_bytes",
            skip_serializing_if = "Option::is_none"
        )]
        pub setup: Option<Vec<u8>>,
    }

    /// The server taken: the owner's account and device, the server's id, and the proof of its certificate (its
    /// fingerprint, its MAC under `ESCOUADE_CLAIM_KEY`), which the client checks before it pins.
    #[derive(Debug, Serialize, Deserialize)]
    pub struct Claimed {
        #[serde(with = "serde_bytes")]
        pub account: Vec<u8>,
        #[serde(with = "serde_bytes")]
        pub device: Vec<u8>,
        #[serde(with = "serde_bytes")]
        pub server: Vec<u8>,
        #[serde(
            default,
            with = "crate::api::wire::opt_bytes",
            skip_serializing_if = "Option::is_none"
        )]
        pub fingerprint: Option<Vec<u8>>,
        #[serde(
            default,
            with = "crate::api::wire::opt_bytes",
            skip_serializing_if = "Option::is_none"
        )]
        pub mac: Option<Vec<u8>>,
    }
}

use wire::*;

fn taken() -> Problem {
    Problem::new(
        StatusCode::CONFLICT,
        "taken",
        "this server has its owner already: it is taken by these ways no more",
    )
}

/// The source of a claim's tries (ESC-971): its address (an IPv6 one by its /64), the client a declared proxy forwards.
fn source_of(ip: Option<std::net::IpAddr>) -> String {
    ip.map(|ip| crate::transport::rate::address_key(ip).to_string())
        .unwrap_or_default()
}

/// The fingerprint of the server's own certificate, if it holds one.
fn fingerprint(app: &Shared) -> Option<Fingerprint> {
    app.tls
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .own
        .as_ref()
        .map(|o| o.fingerprint())
}

/// `POST /v2/claim/challenge`, without a session: a challenge for the owner's key, and the proof of the certificate.
/// Refused once the server is taken, and when it waits for no key (its claim code, then): neither an owner's key nor a
/// setup key.
pub async fn challenge(
    State(app): State<Shared>,
    ClientIp(ip): ClientIp,
) -> Result<Cbor<ClaimChallenge>, Problem> {
    let claim = &app.claim;
    if !claim.is_open() {
        return Err(taken());
    }
    if claim.owner().is_none() && !claim.has_setup() {
        return Err(Problem::new(
            StatusCode::CONFLICT,
            "no_owner_key",
            "this server waits for no owner's key: it is taken by the claim code of its log",
        ));
    }
    let challenge = claim.new_challenge(&source_of(ip))?;
    let f = fingerprint(&app);
    Ok(Cbor(ClaimChallenge {
        kind: KIND.into(),
        server: claim.server().0.to_vec(),
        challenge: challenge.to_vec(),
        expires_in: CHALLENGE_TTL.as_secs(),
        fingerprint: f.map(|f| f.0.to_vec()),
        mac: claim.mac(f.as_ref()).map(|m| m.to_vec()),
        setup_mac: claim.setup_mac(f.as_ref()).map(|m| m.to_vec()),
    }))
}

/// A challenge of a claim taken: refused when it is none, unknown or expired.
fn taken_challenge(claim: &Claim, challenge: &Option<Vec<u8>>) -> Result<[u8; 32], Problem> {
    let challenge: [u8; 32] = challenge
        .as_deref()
        .and_then(|c| c.try_into().ok())
        .ok_or_else(|| Problem::new(StatusCode::FORBIDDEN, "challenge", "an unknown challenge"))?;
    if !claim.take_challenge(&challenge) {
        return Err(Problem::new(
            StatusCode::FORBIDDEN,
            "challenge",
            "an unknown or expired challenge: ask for another",
        ));
    }
    Ok(challenge)
}

/// `POST /v2/claim`, without a session: the server taken by the owner's key (its challenge signed), by the setup key
/// (its challenge proved, ESC-977) or by the claim code of its log. The owner's account and its first device are made; the claim key is forgotten.
pub async fn claim(
    State(app): State<Shared>,
    ClientIp(ip): ClientIp,
    headers: HeaderMap,
    Cbor(req): Cbor<ServerClaimRequest>,
) -> Result<Cbor<Claimed>, Problem> {
    let claim = &app.claim;
    if !claim.is_open() {
        return Err(taken());
    }
    let public_key: [u8; 32] = req
        .public_key
        .as_slice()
        .try_into()
        .ok()
        .filter(|k| ed25519_dalek::VerifyingKey::from_bytes(k).is_ok())
        .ok_or_else(|| Problem::bad_request("bad_key", "the public key is not an Ed25519 key"))?;
    // The address the app typed is the one it reached: a signature for another server's address is not this one's.
    let host = headers
        .get(axum::http::header::HOST)
        .and_then(|h| h.to_str().ok())
        .unwrap_or_default();
    if req.address.len() > 512 || !c::same_host(&req.address, host) {
        return Err(Problem::bad_request(
            "address",
            "the address of the claim is not the one this request reached",
        ));
    }
    let f = fingerprint(&app);
    let way = match (claim.owner(), &req.setup) {
        (None, Some(proof)) => {
            // The setup key (ESC-977): a challenge of this server, and the HMAC under it of what binds the claim.
            if !claim.has_setup() {
                return Err(Problem::new(
                    StatusCode::CONFLICT,
                    "way",
                    "this server waits for no setup key: it is taken by the claim code of its log",
                ));
            }
            let challenge = taken_challenge(claim, &req.challenge)?;
            let message = setup::message(
                KIND,
                &req.address,
                &claim.server().hex(),
                &hex::encode(challenge),
                f.map(|f| f.hex()).as_deref(),
                &hex::encode(public_key),
            );
            // By source, as the claim code: another source's wrong proofs never refuse this one.
            let source = source_of(ip);
            let tried = {
                let mut gate = claim.setup.lock().unwrap_or_else(|e| e.into_inner());
                match gate.as_mut() {
                    Some(gate) => gate.try_at(&source, &message, proof, Instant::now()),
                    None => return Err(taken()),
                }
            };
            if let Err(refused) = tried {
                crate::metrics::Metrics::inc(&app.metrics.auth_failures);
                return Err(match refused {
                    CodeRefusal::Wrong => Problem::new(
                        StatusCode::FORBIDDEN,
                        "setup",
                        "this is not this server's setup key",
                    ),
                    CodeRefusal::Wait | CodeRefusal::Paused => Problem::new(
                        StatusCode::TOO_MANY_REQUESTS,
                        refused.reason(),
                        "one try of the setup key a minute, and none for 15 minutes after five wrong ones",
                    ),
                    CodeRefusal::Crowded => Problem::new(
                        StatusCode::TOO_MANY_REQUESTS,
                        refused.reason(),
                        "too many wrong setup keys from everywhere: none is read for a few minutes",
                    ),
                });
            }
            escouade_audit::event::ClaimWay::SetupKey
        }
        (Some(_), Some(_)) => {
            return Err(Problem::bad_request(
                "way",
                "this server is taken by the owner's key: a challenge and its signature",
            ))
        }
        (Some(owner), None) => {
            let (Some(challenge), Some(signature)) = (&req.challenge, &req.signature) else {
                return Err(Problem::bad_request(
                    "way",
                    "this server is taken by the owner's key: a challenge and its signature",
                ));
            };
            let challenge = taken_challenge(claim, &Some(challenge.clone()))?;
            let message = c::message(
                KIND,
                &req.address,
                &claim.server().hex(),
                &hex::encode(challenge),
                f.map(|f| f.hex()).as_deref(),
                &[&hex::encode(public_key)],
            );
            if !c::verify(&owner, &message, signature) {
                crate::metrics::Metrics::inc(&app.metrics.auth_failures);
                return Err(Problem::new(
                    StatusCode::FORBIDDEN,
                    "signature",
                    "this is not the signature of the owner's key this server waits for",
                ));
            }
            escouade_audit::event::ClaimWay::OwnerKey
        }
        (None, None) => {
            let code = req.code.as_deref().unwrap_or_default();
            // By source (ESC-971): another source's wrong codes never refuse this one.
            let source = source_of(ip);
            let tried = {
                let mut gate = claim.code.lock().unwrap_or_else(|e| e.into_inner());
                match gate.as_mut() {
                    Some(gate) => gate.try_at(&source, code, Instant::now()),
                    None => return Err(taken()),
                }
            };
            if let Err(refused) = tried {
                crate::metrics::Metrics::inc(&app.metrics.auth_failures);
                return Err(match refused {
                    CodeRefusal::Wrong => Problem::new(
                        StatusCode::FORBIDDEN,
                        refused.reason(),
                        "this is not this server's claim code: copy the line of its log at its last start again",
                    ),
                    CodeRefusal::Wait | CodeRefusal::Paused => Problem::new(
                        StatusCode::TOO_MANY_REQUESTS,
                        refused.reason(),
                        "one claim code a minute, and none for 15 minutes after five wrong ones",
                    ),
                    CodeRefusal::Crowded => Problem::new(
                        StatusCode::TOO_MANY_REQUESTS,
                        refused.reason(),
                        "too many wrong claim codes from everywhere: none is read for a few minutes; the claim by the owner's key is not affected",
                    ),
                });
            }
            escouade_audit::event::ClaimWay::ClaimCode
        }
    };
    let mac = claim.mac(f.as_ref());
    let device = app
        .store
        .claim_server(
            public_key,
            claim.owner().map(|k| k.0),
            claim.is_recovery(),
            now(),
        )
        .await
        .map_err(|e| match e {
            StoreError::ServerTaken => taken(),
            StoreError::KeyTaken => Problem::new(
                StatusCode::CONFLICT,
                "key_taken",
                "this key already has a device",
            ),
            other => {
                tracing::error!("the claim: {other}");
                Problem::internal()
            }
        })?;
    claim.taken();
    app.server.reload(&app).await;
    tracing::info!(
        "the server is taken by its owner: the claim's ways are closed, its claim key forgotten"
    );
    app.audit.server_claimed(&device.id, way, ip);
    Ok(Cbor(Claimed {
        account: device.account.to_vec(),
        device: device.id.to_vec(),
        server: claim.server().0.to_vec(),
        fingerprint: f.map(|f| f.0.to_vec()),
        mac: mac.map(|m| m.to_vec()),
    }))
}
