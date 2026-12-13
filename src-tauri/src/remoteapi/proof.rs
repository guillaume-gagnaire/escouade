//! The proof of a browser's device (BC-2, ESC-711, `docs/REMOTE.md` « Le client navigateur, BC-2 »): the device is a key
//! of WebCrypto that never leaves its browser (ECDSA P-256, `extractable: false`, kept in IndexedDB), and it connects
//! by signing a challenge, never by a token.
//!
//! - **The challenge**: 32 bytes of the system's random generator, made for one handshake of one connection, which
//!   answers it within [`CHALLENGE_LIFE`] or never; it is never kept past it, nor anywhere but in that connection's
//!   handshake: a challenge of another connection, one answered already, or one answered late is refused.
//! - **What is signed** ([`message`]): what it is for (connect, forget), the challenge, the origin of the page the
//!   connection came with (its `Origin`, as the server read it), the device and the client's version. A signature made
//!   for another origin, device or purpose is no proof here.
//! - **Checked** by `ring` (ECDSA P-256 with SHA-256, the signature in its fixed form `r || s`, as WebCrypto gives it);
//!   the challenge answered compared in constant time with the one sent.
//! - Neither the challenge, the signature nor the key goes in the log.

use base64::Engine;
use std::time::Duration;

/// How long a challenge waits for its answer (and is worth anything at all).
pub const CHALLENGE_LIFE: Duration = Duration::from_secs(10);

/// The head of what is signed: the scheme and its version.
const SCHEME: &str = "escouade-browser-proof/v1";

/// The head of an ECDSA P-256 public key in SPKI (DER), before its point (uncompressed, 65 bytes): what WebCrypto's
/// `exportKey('spki', …)` gives, the curve named (`prime256v1`).
const SPKI_P256: [u8; 26] = [
    0x30, 0x59, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08, 0x2a,
    0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00,
];

/// What a proof is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    /// A connection: the handshake.
    Connect,
    /// « Oublier ce serveur »: the device revoked at its own demand (S15).
    Forget,
    /// The server's update asked (ESC-702), by a device of a key (EX-3).
    Update,
    /// The server's own certificate renewed (EX-0), by a device of a key (EX-3).
    Rotate,
}

impl Purpose {
    pub fn as_str(self) -> &'static str {
        match self {
            Purpose::Connect => "connect",
            Purpose::Forget => "forget",
            Purpose::Update => "update",
            Purpose::Rotate => "rotate",
        }
    }
}

/// A new challenge: 32 bytes at random, in base64url without padding. None when the system gives no random bytes.
pub fn challenge() -> Option<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).ok()?;
    Some(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes))
}

/// What the page signs: the scheme, the purpose, the challenge, the origin, the device and the version, one per line.
pub fn message(
    purpose: Purpose,
    challenge: &str,
    origin: &str,
    device: &str,
    version: &str,
) -> Vec<u8> {
    format!(
        "{SCHEME}\n{}\n{challenge}\n{origin}\n{device}\n{version}",
        purpose.as_str()
    )
    .into_bytes()
}

/// The point of the public key `spki` (base64 of an SPKI of ECDSA P-256): none when it is not one.
fn point(spki: &str) -> Option<Vec<u8>> {
    let der = base64::engine::general_purpose::STANDARD
        .decode(spki.trim())
        .ok()?;
    let point = der.strip_prefix(&SPKI_P256[..])?;
    (point.len() == 65 && point[0] == 0x04).then(|| point.to_vec())
}

/// Whether `spki` has the form of a public key of ECDSA P-256 (the SPKI of the curve, an uncompressed point): what a
/// pairing keeps. Whether the point is on the curve, `ring` checks at each verification: a key off it proves nothing.
pub fn valid_key(spki: &str) -> bool {
    spki.len() <= 256 && point(spki).is_some()
}

/// Whether `signature` (base64 of `r || s`, 64 bytes) is the signature of `message` by the key `spki`.
pub fn verify(spki: &str, message: &[u8], signature: &str) -> bool {
    let Some(point) = point(spki) else {
        return false;
    };
    let Ok(signature) = base64::engine::general_purpose::STANDARD.decode(signature.trim()) else {
        return false;
    };
    if signature.len() != 64 {
        return false;
    }
    ring::signature::UnparsedPublicKey::new(&ring::signature::ECDSA_P256_SHA256_FIXED, &point)
        .verify(message, &signature)
        .is_ok()
}

/// Whether the challenge `answered` is the one `sent`, compared in constant time.
pub fn same_challenge(sent: &str, answered: &str) -> bool {
    !answered.is_empty() && escouade_mcp::same_token(sent, answered)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use ring::rand::SystemRandom;
    use ring::signature::{EcdsaKeyPair, KeyPair, ECDSA_P256_SHA256_FIXED_SIGNING};

    /// A key of the tests, as a browser's: it signs as WebCrypto does (`r || s`), its public half in SPKI.
    pub struct TestKey {
        pair: EcdsaKeyPair,
        rng: SystemRandom,
    }

    impl Default for TestKey {
        fn default() -> Self {
            Self::new()
        }
    }

    impl TestKey {
        pub fn new() -> Self {
            let rng = SystemRandom::new();
            let pkcs8 =
                EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &rng).unwrap();
            let pair =
                EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, pkcs8.as_ref(), &rng)
                    .unwrap();
            Self { pair, rng }
        }

        /// Its public half, SPKI in base64.
        pub fn spki(&self) -> String {
            let mut der = SPKI_P256.to_vec();
            der.extend_from_slice(self.pair.public_key().as_ref());
            base64::engine::general_purpose::STANDARD.encode(der)
        }

        /// `message` signed, in base64.
        pub fn sign(&self, message: &[u8]) -> String {
            let sig = self.pair.sign(&self.rng, message).unwrap();
            base64::engine::general_purpose::STANDARD.encode(sig.as_ref())
        }
    }

    #[test]
    fn a_signature_of_the_message_passes_and_any_other_fails() {
        let key = TestKey::new();
        let c = challenge().unwrap();
        assert_eq!(
            base64::engine::general_purpose::URL_SAFE_NO_PAD
                .decode(&c)
                .unwrap()
                .len(),
            32
        );
        assert_ne!(c, challenge().unwrap(), "a challenge at random each time");
        let m = message(
            Purpose::Connect,
            &c,
            "http://127.0.0.1:8765",
            "dev",
            "2.3.0",
        );
        let sig = key.sign(&m);
        assert!(valid_key(&key.spki()));
        assert!(verify(&key.spki(), &m, &sig));
        // Another origin, device, purpose, version or challenge: no proof.
        for other in [
            message(
                Purpose::Connect,
                &c,
                "http://127.0.0.1:5173",
                "dev",
                "2.3.0",
            ),
            message(
                Purpose::Connect,
                &c,
                "http://127.0.0.1:8765",
                "other",
                "2.3.0",
            ),
            message(Purpose::Forget, &c, "http://127.0.0.1:8765", "dev", "2.3.0"),
            message(
                Purpose::Connect,
                &c,
                "http://127.0.0.1:8765",
                "dev",
                "2.3.1",
            ),
            message(
                Purpose::Connect,
                &challenge().unwrap(),
                "http://127.0.0.1:8765",
                "dev",
                "2.3.0",
            ),
        ] {
            assert!(!verify(&key.spki(), &other, &sig));
        }
        // Another key, a signature of another length, no base64.
        assert!(!verify(&TestKey::new().spki(), &m, &sig));
        assert!(!verify(&key.spki(), &m, "AAAA"));
        assert!(!verify(&key.spki(), &m, "not base64 !"));
        assert!(!verify("bm90IGEga2V5", &m, &sig));
        assert!(!valid_key("bm90IGEga2V5"));
        assert!(!valid_key(""));
        assert!(same_challenge(&c, &c));
        assert!(!same_challenge(&c, ""));
        assert!(!same_challenge(&c, &challenge().unwrap()));
    }
}
