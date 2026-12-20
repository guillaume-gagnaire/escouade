//! The claim of a new team server from the app (MT-2, `docs/TEAM-MULTI.md` §5): its first device becomes its owner's,
//! without a console. **Nothing is signed, sent nor pinned before the server's certificate is proved:**
//!
//! - **By the owner's key** inscribed in the deployment (`ESCOUADE_OWNER`): the challenge of `POST /v2/claim/challenge`
//!   is signed by it (§5.2: the server's id, the kind `team`, the address, the fingerprint, the device's key). A
//!   server's own certificate is proved first by the MAC of its fingerprint under `ESCOUADE_CLAIM_KEY` (the secret of
//!   one use Escouade posed beside it), checked against **the certificate this very connection presents**, or by its
//!   fingerprint pasted from the log.
//! - **By the claim code of its log**: the line pasted whole carries the short fingerprint, compared with the
//!   certificate presented before the code leaves, on the pinned connection alone.
//! - **By the setup key** the user posed (`ESCOUADE_SETUP_KEY`, ESC-977, a UUID v4): never sent. The claim carries the
//!   HMAC-SHA-256 under it of `escouade_cert::setup::message` (the address, the kind `team`, the server's id, the
//!   challenge, the fingerprint, the device's key). A server's own certificate is proved first by the MAC of its
//!   fingerprint under the key, on the challenge, checked against **the certificate this very connection presents**.
//! - **The answer** names the fingerprint under the claim key again: checked before the caller keeps anything.
//!
//! The caller forgets the claim key once the claim is done (it is of one use); the server forgets it as it is taken.

use std::sync::{Arc, Mutex};

use ed25519_dalek::VerifyingKey;
use escouade_cert::claim as c;
use escouade_cert::client::{prove, reach, secure, Reached, Ready, Way};
use escouade_cert::{Accept, Fingerprint, Own, Proof, ProofError, Seen};

use crate::wire::{self, ClaimChallenge, Claimed, ServerClaimRequest};

/// How the server is claimed.
#[derive(Clone, Copy, Debug)]
pub enum By<'a> {
    /// The owner's key inscribed (`ESCOUADE_OWNER`), its seed; and the proof of a server's own certificate: the claim
    /// key Escouade posed (`ESCOUADE_CLAIM_KEY`), or its fingerprint pasted from the log.
    Owner {
        seed: &'a [u8; 32],
        claim_key: Option<&'a [u8; 32]>,
        pasted: Option<&'a str>,
    },
    /// The line of the log at its last start, pasted whole (« Code de prise : … · AB3D-… »).
    Code { line: &'a str },
    /// The setup key posed in the deployment (`ESCOUADE_SETUP_KEY`, ESC-977).
    Setup {
        key: &'a escouade_cert::setup::SetupKey,
    },
}

/// The server taken.
pub struct Taken {
    pub account: [u8; 16],
    pub device: [u8; 16],
    /// The server's id (16 bytes).
    pub server: Vec<u8>,
    /// Its own certificate's fingerprint, pinned; None for a public certificate or http on the loopback.
    pub fingerprint: Option<Fingerprint>,
    /// The client that carries secrets to it from now on (pinned to its certificate).
    pub ready: Ready,
    /// The certificate was proved by the MAC of the claim key: the caller forgets the key.
    pub used_claim_key: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum ClaimError {
    /// The server not reached, or refused (http elsewhere than the loopback, a certificate refused…).
    #[error("{0}")]
    Reach(String),
    /// The proof of the certificate does not hold, or none was given: nothing signed, sent nor pinned.
    #[error("the server's certificate is not proved: {0:?}")]
    Proof(ProofError),
    /// A server's own certificate, and no proof to give.
    #[error("the server's own certificate needs a proof: its claim key or its fingerprint")]
    NeedsProof,
    /// The line pasted carries no claim code.
    #[error("not a claim code: paste the whole line of the server's log")]
    NotACode,
    /// The server refused: its status and its reason (`taken`, `signature`, `code`, `wait`…).
    #[error("refused: {status} {error}")]
    Refused { status: u16, error: String },
    /// The key of the account could not be kept on this device (the keychain out of reach): the claim passed, the
    /// server is taken by a key this device lost.
    #[error("the keychain: {0}")]
    Keychain(String),
    /// The server is refused before anything is said to it: its certificate, an address that sends elsewhere…
    #[error("{0}")]
    Refusal(escouade_cert::Refusal),
    #[error("{0}")]
    Net(String),
}

/// The key a MAC of the challenge is checked by: the claim key Escouade posed, or the setup key the user posed.
#[derive(Clone, Copy)]
enum MacKey<'a> {
    Claim(&'a [u8; 32]),
    Setup(&'a escouade_cert::setup::SetupKey),
}

/// The MAC to check on the challenge: its key, the certificate the probe saw, and what this very connection presents.
type MacCheck<'a> = (MacKey<'a>, Own, Arc<Mutex<Option<Seen>>>);

fn net(e: impl std::fmt::Display) -> ClaimError {
    ClaimError::Net(e.to_string())
}

/// Claims the team server at `url` for the device of public key `device`, by `by`.
pub async fn claim(
    way: &Way<'_>,
    url: &str,
    device: &VerifyingKey,
    by: By<'_>,
) -> Result<Taken, ClaimError> {
    let address = url.trim().trim_end_matches('/').to_string();
    let origin = escouade_cert::verify::origin_of(&address)
        .ok_or_else(|| ClaimError::Reach("an unreadable address".into()))?;
    let reached = reach(way, &address).await.map_err(reach_error)?;
    // The client of the claim, the fingerprint it signs, the code it sends, the MAC to check on the challenge.
    let mut used_claim_key = false;
    let mut mac_check: Option<MacCheck<'_>> = None;
    let (client, fingerprint, code) = match (reached, by) {
        (Reached::Ready(ready), _) => {
            let fingerprint = match &ready.seen {
                Some(Seen::Own(own)) => Some(own.fingerprint),
                _ => None,
            };
            let code = match by {
                By::Code { line } => Some(c::normalize_code(line).ok_or(ClaimError::NotACode)?),
                By::Owner { .. } | By::Setup { .. } => None,
            };
            (ready, fingerprint, code)
        }
        (Reached::NeedsProof { own, .. }, By::Code { line }) => {
            let (ready, proved) = prove(way, &address, &Proof::LogLine(line))
                .await
                .map_err(prove_error)?;
            let code = proved
                .code
                .as_deref()
                .and_then(c::normalize_code)
                .ok_or(ClaimError::NotACode)?;
            (ready, Some(own.fingerprint), Some(code))
        }
        (
            Reached::NeedsProof { own, .. },
            By::Owner {
                pasted: Some(p), ..
            },
        ) => {
            let (ready, _) = prove(way, &address, &Proof::Pasted(p))
                .await
                .map_err(prove_error)?;
            (ready, Some(own.fingerprint), None)
        }
        (Reached::NeedsProof { own, .. }, By::Setup { key }) => {
            let (ready, check) = probe(way, own.clone(), MacKey::Setup(key))?;
            mac_check = Some(check);
            (ready, Some(own.fingerprint), None)
        }
        (
            Reached::NeedsProof { own, .. },
            By::Owner {
                claim_key: Some(key),
                ..
            },
        ) => {
            let (ready, check) = probe(way, own.clone(), MacKey::Claim(key))?;
            used_claim_key = true;
            mac_check = Some(check);
            (ready, Some(own.fingerprint), None)
        }
        (Reached::NeedsProof { .. }, By::Owner { .. }) => return Err(ClaimError::NeedsProof),
    };

    let public_key = device.to_bytes();
    let mut request = ServerClaimRequest {
        address: address.clone(),
        public_key: public_key.to_vec(),
        ..Default::default()
    };
    let mut ready = client;
    match by {
        By::Code { .. } => request.code = code,
        By::Owner { .. } | By::Setup { .. } => {
            let ch: ClaimChallenge = post(
                &ready.client,
                &address,
                "/v2/claim/challenge",
                &ciborium::Value::Map(Vec::new()),
            )
            .await?;
            if let Some((key, own, seen)) = &mac_check {
                // The certificate of this very connection, then the MAC of its fingerprint under the claim key.
                let on_this = seen.lock().unwrap_or_else(|e| e.into_inner()).clone();
                let Some(Seen::Own(this)) = on_this else {
                    return Err(ClaimError::Proof(ProofError::Mismatch));
                };
                if this != *own
                    || ch.server != this.server.0
                    || ch.fingerprint.as_deref() != Some(&this.fingerprint.0[..])
                {
                    return Err(ClaimError::Proof(ProofError::Mismatch));
                }
                let proof = match key {
                    MacKey::Claim(key) => Proof::ClaimMac {
                        key: &key[..],
                        mac: ch.mac.as_deref().ok_or(ClaimError::NeedsProof)?,
                    },
                    MacKey::Setup(key) => Proof::SetupMac {
                        key,
                        mac: ch.setup_mac.as_deref().ok_or(ClaimError::NeedsProof)?,
                    },
                };
                way.pins
                    .prove(&origin, &this, &proof, escouade_cert::now_secs())
                    .map_err(ClaimError::Proof)?;
                // Pinned: the claim goes on the pinned connection.
                ready = secure(way, &address).map_err(reach_error)?;
            }
            request.challenge = Some(ch.challenge.clone());
            match by {
                By::Owner { seed, .. } => {
                    let message = c::message(
                        "team",
                        &address,
                        &hex::encode(&ch.server),
                        &hex::encode(&ch.challenge),
                        fingerprint.map(|f| f.hex()).as_deref(),
                        &[&hex::encode(public_key)],
                    );
                    request.signature = Some(c::sign(seed, &message).to_vec());
                }
                By::Setup { key } => {
                    let message = escouade_cert::setup::message(
                        "team",
                        &address,
                        &hex::encode(&ch.server),
                        &hex::encode(&ch.challenge),
                        fingerprint.map(|f| f.hex()).as_deref(),
                        &hex::encode(public_key),
                    );
                    request.setup = Some(escouade_cert::setup::prove(key, &message).to_vec());
                }
                By::Code { .. } => {}
            }
        }
    }
    let claimed: Claimed = post(&ready.client, &address, "/v2/claim", &request).await?;
    // The answer names the fingerprint again under the claim key: checked before anything is kept.
    if let (Some((MacKey::Claim(key), own, _)), By::Owner { .. }) = (&mac_check, by) {
        let mac = claimed.mac.as_deref().ok_or(ClaimError::NeedsProof)?;
        Proof::ClaimMac { key: &key[..], mac }
            .check(own)
            .map_err(ClaimError::Proof)?;
    }
    let id = |b: &[u8]| -> Result<[u8; 16], ClaimError> {
        b.try_into().map_err(|_| net("an id of 16 bytes"))
    };
    Ok(Taken {
        account: id(&claimed.account)?,
        device: id(&claimed.device)?,
        server: claimed.server,
        fingerprint,
        ready,
        used_claim_key,
    })
}

/// A connection that accepts the server's own certificate to see it, for the MAC of its challenge: it carries nothing
/// secret, and nothing is signed, proved nor pinned before the MAC holds for the very certificate it presents.
fn probe<'a>(
    way: &Way<'_>,
    own: Own,
    key: MacKey<'a>,
) -> Result<(Ready, MacCheck<'a>), ClaimError> {
    let seen = Arc::new(Mutex::new(None));
    let config =
        escouade_cert::verify::client_config(way.public.clone(), Accept::Probe, seen.clone());
    let client = way
        .client_builder()
        .use_preconfigured_tls(config)
        .build()
        .map_err(net)?;
    Ok((
        Ready {
            client,
            tls: None,
            well_known: None,
            seen: None,
        },
        (key, own, seen),
    ))
}

fn reach_error(e: escouade_cert::client::ReachError) -> ClaimError {
    match e {
        escouade_cert::client::ReachError::Refused(r) => ClaimError::Refusal(r),
        escouade_cert::client::ReachError::Net(e) => ClaimError::Reach(e),
    }
}

fn prove_error(e: escouade_cert::client::ProveError) -> ClaimError {
    match e {
        escouade_cert::client::ProveError::Proof(p) => ClaimError::Proof(p),
        escouade_cert::client::ProveError::Reach(r) => reach_error(r),
        escouade_cert::client::ProveError::NotOwn => ClaimError::Proof(ProofError::Mismatch),
    }
}

async fn post<B: serde::Serialize, R: serde::de::DeserializeOwned>(
    client: &reqwest::Client,
    address: &str,
    path: &str,
    body: &B,
) -> Result<R, ClaimError> {
    let mut bytes = Vec::new();
    ciborium::into_writer(body, &mut bytes).map_err(net)?;
    let r = client
        .post(format!("{address}{path}"))
        .header(wire::PROTOCOL_HEADER, wire::PROTOCOL.to_string())
        .header("content-type", "application/cbor")
        .body(bytes)
        .send()
        .await
        .map_err(net)?;
    if let Some(to) = escouade_cert::client::redirected(&r) {
        let host = escouade_cert::refusal::host_of(address).unwrap_or_default();
        return Err(ClaimError::Refusal(escouade_cert::Refusal::Redirects {
            host,
            to,
        }));
    }
    let status = r.status();
    let (bytes, more) = escouade_cert::client::read_at_most(r, escouade_cert::client::MAX_ANSWER)
        .await
        .map_err(net)?;
    if more {
        return Err(net("the server's answer is too large"));
    }
    if status.is_success() {
        wire::decode(&bytes).map_err(net)
    } else {
        #[derive(serde::Deserialize)]
        struct Problem {
            error: String,
        }
        let error = wire::decode::<Problem>(&bytes)
            .map(|p| p.error)
            .unwrap_or_default();
        Err(ClaimError::Refused {
            status: status.as_u16(),
            error,
        })
    }
}

/// [`claim`] for this device: its key for the account there drawn here, then kept in `vault` under `server` (the
/// server's host, as [`crate::Setup::server`] names it), as an enrolment keeps it. The owner's device then signs in by
/// it, for the routes of the server and the teams it will make (MT-4). Nothing is kept when the claim fails.
pub async fn claim_for_device(
    way: &Way<'_>,
    url: &str,
    server: &str,
    vault: &crate::Vault,
    by: By<'_>,
) -> Result<Taken, ClaimError> {
    let mut seed = [0u8; 32];
    getrandom::fill(&mut seed).map_err(net)?;
    let auth = ed25519_dalek::SigningKey::from_bytes(&seed);
    let taken = claim(way, url, &auth.verifying_key(), by).await?;
    vault
        .put_server_keys(
            server,
            &crate::keychain::ServerKeys {
                account: taken.account,
                device: taken.device,
                auth: auth.to_bytes(),
            },
        )
        .map_err(|e| ClaimError::Keychain(e.to_string()))?;
    Ok(taken)
}
