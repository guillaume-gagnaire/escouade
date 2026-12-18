//! A minisign key made by the tests themselves, at each run, and what it signs as the Tauri signer does (`tauri signer
//! sign`): the prehashed signature (`ED`, Ed25519 over the BLAKE2b-512 of the file), then the trusted comment
//! (`timestamp:…\tfile:<name>[\tversion:<v>]`) signed with it. Its private half lives in memory only: no real key is
//! read, none is written.

use base64::Engine as _;
use blake2::{Blake2b512, Digest};
use ed25519_dalek::{Signer, SigningKey};

pub struct TestKey {
    signing: SigningKey,
    id: [u8; 8],
}

fn b64(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

impl TestKey {
    /// A new key, from the system's random generator.
    pub fn new() -> Self {
        let mut secret = [0u8; 32];
        let mut id = [0u8; 8];
        getrandom::fill(&mut secret).unwrap();
        getrandom::fill(&mut id).unwrap();
        Self {
            signing: SigningKey::from_bytes(&secret),
            id,
        }
    }

    /// The public key as `plugins.updater.pubkey` holds one: the minisign public key file, in base64.
    pub fn public(&self) -> String {
        let mut raw = b"Ed".to_vec();
        raw.extend_from_slice(&self.id);
        raw.extend_from_slice(self.signing.verifying_key().as_bytes());
        let file = format!(
            "untrusted comment: minisign public key: test\n{}\n",
            b64(&raw)
        );
        b64(file.as_bytes())
    }

    /// `data` signed under the name `file`, for `version` (none: as the servers and the connector are signed), as
    /// latest.json carries it: the `.sig` file, in base64.
    pub fn sign(&self, data: &[u8], file: &str, version: Option<&str>) -> String {
        let hash = Blake2b512::digest(data);
        let signature = self.signing.sign(&hash).to_bytes();
        let mut raw = b"ED".to_vec();
        raw.extend_from_slice(&self.id);
        raw.extend_from_slice(&signature);
        let mut comment = format!("timestamp:1797000000\tfile:{file}");
        if let Some(version) = version {
            comment.push_str(&format!("\tversion:{version}"));
        }
        let mut global = signature.to_vec();
        global.extend_from_slice(comment.as_bytes());
        let global = self.signing.sign(&global).to_bytes();
        let sig = format!(
            "untrusted comment: signature from tauri secret key\n{}\ntrusted comment: {comment}\n{}\n",
            b64(&raw),
            b64(&global)
        );
        b64(sig.as_bytes())
    }
}
