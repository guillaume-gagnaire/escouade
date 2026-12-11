//! The signed rotation (§4.5): the server signs with its **old** key the statement
//! `escouade/cert-rotation/v1 || server's id || old fingerprint || new fingerprint || date`, then erases the old key.
//! `/.well-known/escouade` carries the chain of these statements. A client that knows one fingerprint checks the chain
//! from it, and follows it without asking when its last fingerprint is the certificate presented.

use base64::Engine as _;
use ring::signature::{
    EcdsaKeyPair, UnparsedPublicKey, ECDSA_P256_SHA256_ASN1, ECDSA_P256_SHA256_ASN1_SIGNING,
};

use crate::brand::p256_point;
use crate::{CertError, Fingerprint, ServerId};

/// What the statement starts with: its kind and its version.
pub const LABEL: &[u8] = b"escouade/cert-rotation/v1";

/// The most statements a chain carries (`/.well-known/escouade`) and a client reads: one a year for 20 years, and more.
pub const MAX_CHAIN: usize = 64;

/// One rotation, signed by the old key.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rotation {
    pub server: ServerId,
    pub old: Fingerprint,
    pub new: Fingerprint,
    /// Seconds since 1970 (UTC).
    pub at: u64,
    /// The old public key (SPKI, DER, base64): the client checks that it is the fingerprint it knows.
    #[serde(with = "b64")]
    pub old_key: Vec<u8>,
    /// ECDSA P-256 with SHA-256 (ASN.1 DER, base64) of [`statement`].
    #[serde(with = "b64")]
    pub signature: Vec<u8>,
}

mod b64 {
    use base64::Engine as _;
    pub fn serialize<S: serde::Serializer>(v: &[u8], s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&base64::engine::general_purpose::STANDARD.encode(v))
    }
    pub fn deserialize<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<u8>, D::Error> {
        let text = <String as serde::Deserialize>::deserialize(d)?;
        base64::engine::general_purpose::STANDARD
            .decode(text)
            .map_err(serde::de::Error::custom)
    }
}

/// The bytes the old key signs.
pub fn statement(server: &ServerId, old: &Fingerprint, new: &Fingerprint, at: u64) -> Vec<u8> {
    let mut out = Vec::with_capacity(LABEL.len() + 16 + 32 + 32 + 8);
    out.extend_from_slice(LABEL);
    out.extend_from_slice(&server.0);
    out.extend_from_slice(&old.0);
    out.extend_from_slice(&new.0);
    out.extend_from_slice(&at.to_be_bytes());
    out
}

impl Rotation {
    /// The statement signed by the old key (`old_pkcs8`, its PKCS#8; `old_spki`, its public half).
    pub fn sign(
        server: ServerId,
        old_pkcs8: &[u8],
        old_spki: &[u8],
        new: Fingerprint,
        at: u64,
    ) -> Result<Self, CertError> {
        let rng = ring::rand::SystemRandom::new();
        let key = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, old_pkcs8, &rng)
            .map_err(|_| CertError::Key)?;
        let old = Fingerprint::of_spki(old_spki);
        let signature = key
            .sign(&rng, &statement(&server, &old, &new, at))
            .map_err(|_| CertError::Key)?;
        Ok(Rotation {
            server,
            old,
            new,
            at,
            old_key: old_spki.to_vec(),
            signature: signature.as_ref().to_vec(),
        })
    }

    /// Its old key is its old fingerprint, and that key signed it.
    pub fn verify(&self) -> bool {
        if Fingerprint::of_spki(&self.old_key) != self.old {
            return false;
        }
        let Ok(point) = p256_point(&self.old_key) else {
            return false;
        };
        UnparsedPublicKey::new(&ECDSA_P256_SHA256_ASN1, point)
            .verify(
                &statement(&self.server, &self.old, &self.new, self.at),
                &self.signature,
            )
            .is_ok()
    }

    /// For a log line.
    pub fn signature_b64(&self) -> String {
        base64::engine::general_purpose::STANDARD.encode(&self.signature)
    }
}

/// The fingerprint `known` (of the server `server`) leads, through the signed statements of `chain`, to `presented`:
/// Ok then. Each statement is checked (its key, its signature, its server); one that does not hold, or a chain that
/// does not reach `presented`, refuses. The statements before `known` are passed over.
pub fn follow(
    server: &ServerId,
    known: &Fingerprint,
    chain: &[Rotation],
    presented: &Fingerprint,
) -> bool {
    if known == presented {
        return true;
    }
    let mut at = *known;
    let mut since = 0u64;
    for r in chain.iter().take(MAX_CHAIN) {
        if r.old != at {
            continue;
        }
        if &r.server != server || !r.verify() || r.at < since {
            return false;
        }
        at = r.new;
        since = r.at;
        if &at == presented {
            return true;
        }
    }
    false
}
