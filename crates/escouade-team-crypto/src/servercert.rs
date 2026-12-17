//! The word of an administrator on the certificate of the team's server (MT-10, `docs/TEAM-MULTI.md` §4.5): after a
//! server installed again or restored, its own certificate is another, and nothing signed by the old key says so. An
//! administrator's device, which proved the new one (its log's fingerprint), signs it with its leaf; the other devices
//! check the leaf is an administrator's of the team as they know it, then follow.
//!
//! No new primitive: the Ed25519 signature of an MLS leaf, under a label of its own, as a void (`void.rs`). It carries
//! nothing secret (a fingerprint the server shows to whoever connects), so it is not sealed: a device the old
//! certificate kept away, and that missed epochs of the group, still reads it.

use serde::{Deserialize, Serialize};

use crate::content::verify_ed25519;
use crate::Error;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerCert {
    /// The server's id, which its certificate names.
    #[serde(with = "hex::serde")]
    pub server: [u8; 16],
    /// The SHA-256 of its public key.
    #[serde(with = "hex::serde")]
    pub fingerprint: [u8; 32],
    /// When it was signed, in seconds since 1970: a device never goes back to one older than what it pins.
    pub at: u64,
    /// The signature key of the administrator's leaf.
    #[serde(with = "hex::serde")]
    pub author: Vec<u8>,
    #[serde(with = "hex::serde")]
    pub signature: Vec<u8>,
}

impl ServerCert {
    /// What the leaf signs: a label, the group, then each field, the ones of a variable size after their length.
    fn signed_bytes(
        group_id: &[u8],
        server: &[u8; 16],
        fingerprint: &[u8; 32],
        at: u64,
        author: &[u8],
    ) -> Vec<u8> {
        let mut out = b"escouade/server-cert/v1\0".to_vec();
        for part in [group_id, author] {
            out.extend_from_slice(&(part.len() as u32).to_be_bytes());
            out.extend_from_slice(part);
        }
        out.extend_from_slice(server);
        out.extend_from_slice(fingerprint);
        out.extend_from_slice(&at.to_be_bytes());
        out
    }

    /// Signs with `sign`, the author's leaf key (`author` its public half).
    pub fn sign(
        group_id: &[u8],
        server: [u8; 16],
        fingerprint: [u8; 32],
        at: u64,
        author: Vec<u8>,
        sign: impl FnOnce(&[u8]) -> Result<Vec<u8>, Error>,
    ) -> Result<Self, Error> {
        let bytes = Self::signed_bytes(group_id, &server, &fingerprint, at, &author);
        Ok(Self {
            signature: sign(&bytes)?,
            server,
            fingerprint,
            at,
            author,
        })
    }

    pub fn verify(&self, group_id: &[u8]) -> Result<(), Error> {
        verify_ed25519(
            &self.author,
            &Self::signed_bytes(
                group_id,
                &self.server,
                &self.fingerprint,
                self.at,
                &self.author,
            ),
            &self.signature,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer as _, SigningKey};

    #[test]
    fn a_word_holds_for_its_group_its_server_and_its_fingerprint_alone() {
        let key = SigningKey::from_bytes(&[7; 32]);
        let cert = ServerCert::sign(
            b"group",
            [1; 16],
            [2; 32],
            100,
            key.verifying_key().to_bytes().to_vec(),
            |b| Ok(key.sign(b).to_bytes().to_vec()),
        )
        .unwrap();
        cert.verify(b"group").unwrap();
        let bad = |c: ServerCert| assert!(matches!(c.verify(b"group"), Err(Error::BadSignature)));
        assert!(cert.verify(b"other").is_err());
        bad(ServerCert {
            server: [3; 16],
            ..cert.clone()
        });
        bad(ServerCert {
            fingerprint: [3; 32],
            ..cert.clone()
        });
        bad(ServerCert { at: 101, ..cert });
    }
}
