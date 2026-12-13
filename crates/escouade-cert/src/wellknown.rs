//! `/.well-known/escouade` (§4.2), as both servers answer it without a session, and as the client reads it on its
//! probe. EX-0 brings `tls` and `rotations`; the recognition (EX-1) and the claim (MT-2, EX-2) bring the rest.
//! What it says is only a hint: the client decides on what it validates ([`crate::verify`]).

use crate::Rotation;

/// Its path.
pub const PATH: &str = "/.well-known/escouade";

/// How the server believes it is served.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TlsMode {
    /// Behind a proxy with a public certificate, or with a certificate given.
    Public,
    /// Its own certificate.
    Own,
}

/// The answer.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WellKnown {
    /// `team` or `run`.
    #[serde(default)]
    pub escouade: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub protocol: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_protocol: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claimable: Option<bool>,
    /// The owner's key a new server waits for (EX-2, `ESCOUADE_OWNER`, `escouade-owner:ed25519:…`): no secret. Said
    /// while it is not taken: the client tells « Ce serveur t'attend » from « il attend la clé d'un autre poste ».
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    /// What it serves beyond its protocol (MT-2, `docs/TEAM-MULTI.md` § 10.1): `claim`, `server`… The client hides
    /// what is not there, rather than meet a 404.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub features: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tls: Option<TlsMode>,
    /// The chain of its signed rotations, oldest first.
    #[serde(default)]
    pub rotations: Vec<Rotation>,
}

impl WellKnown {
    /// Read leniently: what is not this answer gives None (a server of before, another service).
    pub fn read(bytes: &[u8]) -> Option<Self> {
        let mut w: WellKnown = serde_json::from_slice(bytes).ok()?;
        w.rotations.truncate(crate::rotation::MAX_CHAIN);
        Some(w)
    }
}
