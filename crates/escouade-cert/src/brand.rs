//! What marks a server's own certificate (§4.5): auto-signed, by ECDSA P-256, its name `escouade-team-server <id>` or
//! `escouade-server <id>`. The mark proves nothing: it chooses the way (pinning, and its message); the fingerprint is
//! the proof.

use std::fmt;

use ring::signature::{UnparsedPublicKey, ECDSA_P256_SHA256_ASN1};

use crate::{CertError, Fingerprint};

/// The two kinds of servers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// escouade-team-server.
    Team,
    /// escouade-server (the execution server).
    Run,
}

impl Kind {
    /// The name its certificate carries before its id.
    pub fn brand(self) -> &'static str {
        match self {
            Kind::Team => "escouade-team-server",
            Kind::Run => "escouade-server",
        }
    }
}

/// A server's id, drawn with its first certificate and kept through its rotations: 16 bytes.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct ServerId(pub [u8; 16]);

impl ServerId {
    pub fn draw() -> Self {
        let mut id = [0; 16];
        getrandom::fill(&mut id).expect("the system's randomness");
        ServerId(id)
    }

    pub fn hex(&self) -> String {
        hex::encode(self.0)
    }

    pub fn from_hex(text: &str) -> Option<Self> {
        let bytes = hex::decode(text.trim()).ok()?;
        Some(ServerId(bytes.try_into().ok()?))
    }
}

impl fmt::Debug for ServerId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ServerId({})", self.hex())
    }
}

impl serde::Serialize for ServerId {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.hex())
    }
}

impl<'de> serde::Deserialize<'de> for ServerId {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let text = String::deserialize(d)?;
        ServerId::from_hex(&text).ok_or_else(|| serde::de::Error::custom("a server's id"))
    }
}

/// The common name of a server's own certificate.
pub fn common_name(kind: Kind, id: &ServerId) -> String {
    format!("{} {}", kind.brand(), id.hex())
}

/// A server's own certificate, as the client sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Own {
    pub fingerprint: Fingerprint,
    pub kind: Kind,
    pub server: ServerId,
}

/// The certificate (DER) is a server's own: auto-signed by its own key (ECDSA P-256 with SHA-256), its issuer its
/// subject, its common name the mark of Escouade and an id. None for anything else.
pub fn own_of(cert: &[u8]) -> Option<Own> {
    let (_, parsed) = x509_parser::parse_x509_certificate(cert).ok()?;
    if parsed.issuer().as_raw() != parsed.subject().as_raw() {
        return None;
    }
    let cn = parsed
        .subject()
        .iter_common_name()
        .next()
        .and_then(|cn| cn.as_str().ok())?;
    let (kind, id) = [Kind::Team, Kind::Run].into_iter().find_map(|kind| {
        cn.strip_prefix(kind.brand())
            .and_then(|rest| rest.strip_prefix(' '))
            .map(|id| (kind, id))
    })?;
    let server = ServerId::from_hex(id)?;
    let key = &parsed.public_key().subject_public_key.data;
    let tbs: &[u8] = parsed.tbs_certificate.as_ref();
    UnparsedPublicKey::new(&ECDSA_P256_SHA256_ASN1, key.as_ref())
        .verify(tbs, &parsed.signature_value.data)
        .ok()?;
    Some(Own {
        fingerprint: Fingerprint::of_spki(parsed.public_key().raw),
        kind,
        server,
    })
}

/// The point of a P-256 public key (SPKI, DER), as ring verifies with it.
pub(crate) fn p256_point(spki: &[u8]) -> Result<Vec<u8>, CertError> {
    use x509_parser::prelude::FromDer;
    let (_, info) = x509_parser::x509::SubjectPublicKeyInfo::from_der(spki)
        .map_err(|_| CertError::Unreadable)?;
    Ok(info.subject_public_key.data.to_vec())
}
