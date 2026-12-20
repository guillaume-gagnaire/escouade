//! https for both kinds of Escouade's servers (EX-0, docs/TEAM-MULTI.md § 4.5).
//!
//! Escouade speaks https (wss) to its servers, http to `localhost` alone. A server on an internal network, a tailnet or
//! a VPN, with neither a domain nor an authority, holds **its own certificate**, drawn at its first start
//! ([`own`], feature `server`); the client pins it like a host key of SSH, but never blindly: a proof of its fingerprint
//! comes first ([`Proof`]), and no secret leaves before ([`client::reach`], feature `client`). A rotation is signed by
//! the old key ([`Rotation`]): the client follows it without asking; a certificate that changed without it is refused.
//!
//! The usages 5 to 8 of § 17 (the ANSSI's declaration): ECDSA P-256 drawn by the server ([`own`]), the pinning on the
//! SHA-256 of the SPKI and its short form of 80 bits ([`Fingerprint`]), the rotation signed by ECDSA P-256
//! ([`rotation`]), the HMAC-SHA-256 of the fingerprint under `ESCOUADE_CLAIM_KEY` ([`proof::claim_mac`]), and the setup key's
//! HMAC-SHA-256 (ESC-977, [`setup`]). No new primitive.

pub mod brand;
pub mod claim;
pub mod fingerprint;
pub mod proof;
pub mod refusal;
pub mod rotation;
pub mod setup;
pub mod verify;
pub mod wellknown;

#[cfg(feature = "client")]
pub mod client;
#[cfg(feature = "server")]
pub mod own;

pub use brand::{own_of, Kind, Own, ServerId};
pub use fingerprint::{Fingerprint, Pasted};
pub use proof::{Proof, ProofError, Proved};
pub use refusal::{check_url, Refusal};
pub use rotation::Rotation;
pub use verify::{decide, Accept, Decision, Pin, PinStore, Seen};
pub use wellknown::{TlsMode, WellKnown};

/// A certificate or a key that cannot be read or used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CertError {
    Unreadable,
    Key,
}

impl std::fmt::Display for CertError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            CertError::Unreadable => "a certificate or a key that cannot be read",
            CertError::Key => "a key that cannot sign",
        })
    }
}

impl std::error::Error for CertError {}

/// Seconds since 1970 (UTC).
pub fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}
