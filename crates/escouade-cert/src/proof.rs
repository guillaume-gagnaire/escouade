//! The proofs of the first connection to a server's own certificate (§4.5): no blind trust on first use. Each is
//! checked against the certificate presented **before** anything is pinned, and before any secret leaves.
//!
//! - the claim code of the log with its short fingerprint (`H4NQ-7X2K-PM · AB3D-EF5G-HJ6K-MN7P`, P5);
//! - the MAC of the fingerprint under `ESCOUADE_CLAIM_KEY`, the secret Escouade posed through an authenticated channel
//!   (P3: the API of Coolify), that the server's claim answer carries;
//! - the MAC of the fingerprint under `ESCOUADE_SETUP_KEY`, the UUID v4 the user posed (ESC-977), that the challenge
//!   of the claim carries;
//! - the fingerprint pasted from the server's log (or the short one, from a code or a QR);
//! - a fingerprint already known by an authenticated way (the team's card, an invitation, another device of the
//!   account): the tickets that bring them (MT-5, MT-8, EX-2) hand it here.

use hmac::{KeyInit, Mac};
use sha2::Sha256;

use crate::{Fingerprint, Own, Pasted, ServerId};

/// What the claim MAC starts with: its kind and its version.
pub const CLAIM_LABEL: &[u8] = b"escouade/claim-fingerprint/v1";

/// A proof of the fingerprint.
#[derive(Clone, Copy, Debug)]
pub enum Proof<'a> {
    /// The line of the log, pasted whole: the claim code, then its short fingerprint (`… · AB3D-EF5G-HJ6K-MN7P`).
    LogLine(&'a str),
    /// The MAC of the claim answer, and the key Escouade posed (`ESCOUADE_CLAIM_KEY`, 32 bytes).
    ClaimMac { key: &'a [u8], mac: &'a [u8] },
    /// The MAC of the fingerprint under the setup key the user posed (`ESCOUADE_SETUP_KEY`, ESC-977), that the
    /// challenge of a claim carries (`setup::fingerprint_mac`).
    SetupMac {
        key: &'a crate::setup::SetupKey,
        mac: &'a [u8],
    },
    /// The fingerprint pasted from the log (whole), or read from a code or a QR (short).
    Pasted(&'a str),
    /// A fingerprint already known by an authenticated way (the team's card, an invitation, the account's devices).
    Known(Fingerprint),
}

/// What a proof that holds gives: the claim code of the log line, to send on this connection alone.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Proved {
    pub code: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProofError {
    /// Neither a line of the log, nor a fingerprint, nor a key of 32 bytes.
    Unreadable,
    /// It does not name the certificate presented: nothing is pinned, nothing is sent.
    Mismatch,
}

/// The line of the log that carries a claim code and the short fingerprint (P5), as the server writes it.
pub fn claim_line(code: &str, fingerprint: &Fingerprint) -> String {
    format!("{code} · {}", fingerprint.short())
}

/// A line of the log read back: its claim code and its short fingerprint. The text before the last `:` of the code's
/// half is a label (« Code de prise : »), passed over.
pub fn read_claim_line(line: &str) -> Option<(String, Pasted)> {
    let (left, right) = line.split_once('·').or_else(|| line.split_once('|'))?;
    let code = left.rsplit(':').next().unwrap_or(left).trim();
    if code.is_empty() || code.len() > 64 {
        return None;
    }
    match Pasted::parse(right)? {
        short @ Pasted::Short(_) => Some((code.to_string(), short)),
        Pasted::Whole(_) => None,
    }
}

/// The MAC of the fingerprint under the claim key: HMAC-SHA-256 of `escouade/claim-fingerprint/v1 || id || fingerprint`.
pub fn claim_mac(key: &[u8], server: &ServerId, fingerprint: &Fingerprint) -> [u8; 32] {
    let mut mac = <hmac::Hmac<Sha256> as KeyInit>::new_from_slice(key).expect("HMAC takes any key");
    mac.update(CLAIM_LABEL);
    mac.update(&server.0);
    mac.update(&fingerprint.0);
    mac.finalize().into_bytes().into()
}

/// `ESCOUADE_CLAIM_KEY` read: 32 bytes, in hexadecimal (64 digits) or in base64 (url or standard, padded or not).
pub fn read_claim_key(text: &str) -> Option<[u8; 32]> {
    use base64::Engine as _;
    let text = text.trim();
    let bytes = if text.len() == 64 && text.bytes().all(|b| b.is_ascii_hexdigit()) {
        hex::decode(text).ok()?
    } else {
        let t = text.trim_end_matches('=');
        base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(t)
            .or_else(|_| base64::engine::general_purpose::STANDARD_NO_PAD.decode(t))
            .ok()?
    };
    bytes.try_into().ok()
}

impl Proof<'_> {
    /// The proof names the certificate presented (`own`): Ok, with the claim code of a log line; else nothing is
    /// pinned, and no secret leaves.
    pub fn check(&self, own: &Own) -> Result<Proved, ProofError> {
        match *self {
            Proof::LogLine(line) => {
                let (code, short) = read_claim_line(line).ok_or(ProofError::Unreadable)?;
                if short.matches(&own.fingerprint) {
                    Ok(Proved { code: Some(code) })
                } else {
                    Err(ProofError::Mismatch)
                }
            }
            Proof::ClaimMac { key, mac } => {
                if key.len() != 32 {
                    return Err(ProofError::Unreadable);
                }
                let mut check =
                    <hmac::Hmac<Sha256> as KeyInit>::new_from_slice(key).expect("any key");
                check.update(CLAIM_LABEL);
                check.update(&own.server.0);
                check.update(&own.fingerprint.0);
                check
                    .verify_slice(mac)
                    .map(|_| Proved::default())
                    .map_err(|_| ProofError::Mismatch)
            }
            Proof::SetupMac { key, mac } => {
                if crate::setup::fingerprint_mac_holds(key, &own.server, &own.fingerprint, mac) {
                    Ok(Proved::default())
                } else {
                    Err(ProofError::Mismatch)
                }
            }
            Proof::Pasted(text) => {
                let pasted = Pasted::parse(text).ok_or(ProofError::Unreadable)?;
                if pasted.matches(&own.fingerprint) {
                    Ok(Proved::default())
                } else {
                    Err(ProofError::Mismatch)
                }
            }
            Proof::Known(f) => {
                if f == own.fingerprint {
                    Ok(Proved::default())
                } else {
                    Err(ProofError::Mismatch)
                }
            }
        }
    }
}
