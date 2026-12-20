//! The setup key (ESC-977, `docs/TEAM-MULTI.md` § 5.2): a new server, of either kind, taken by the UUID v4 the user
//! posed in `ESCOUADE_SETUP_KEY` at its deployment, with no console and no line to copy from Escouade.
//!
//! - **A UUID v4, nothing else** ([`SetupKey::parse`]): 8-4-4-4-12 hexadecimal digits, any case, its version digit 4
//!   and its variant RFC 4122's: 122 bits drawn at random. A value of another form is left aside at the start, said in
//!   the log without the value ([`read`]), and the server stays on the claim code of its log.
//! - **It never travels in clear.** Escouade proves it holds it by the HMAC-SHA-256, under the key's 16 bytes, of
//!   [`message`]: `escouade/setup/v1`, the address the app typed, the kind (`team`, `run`), the server's id, its
//!   challenge, the fingerprint of its own certificate (`-` without one) and the public key of the device that becomes
//!   the owner's. A proof is replayed neither on another server, nor on the other kind, nor through a relay; the server
//!   checks it in constant time ([`verify`]), its tries bounded by source as the claim code's ([`SetupGate`]).
//! - **The certificate bound**: when the server holds its own certificate, the challenge carries the HMAC-SHA-256 of
//!   its fingerprint under the key ([`fingerprint_mac`], [`crate::Proof::SetupMac`]): the client checks it against the
//!   certificate it sees before it signs, pins or sends anything.
//! - **Of one use**: once the server is taken, it forgets the key, and a server taken is never taken again by it.
//!
//! No new primitive (§ 17): HMAC-SHA-256, as the claim key's MAC (`proof::claim_mac`).

use std::time::Instant;

use hmac::{KeyInit, Mac};
use sha2::Sha256;

use crate::claim::{CodeRefusal, TryGate};
use crate::{Fingerprint, ServerId};

/// The variable of the setup key.
pub const VAR: &str = "ESCOUADE_SETUP_KEY";
/// The first line of what the setup key proves: its kind and its version.
pub const LABEL: &str = "escouade/setup/v1";
/// What the MAC of the certificate's fingerprint under the setup key starts with.
pub const FINGERPRINT_LABEL: &[u8] = b"escouade/setup-fingerprint/v1";
/// What `/.well-known/escouade` lists in `features` while a new server waits for its setup key.
pub const FEATURE: &str = "setup";

/// A setup key: the 16 bytes of a UUID v4. Never shown: its `Debug` says nothing of it, and it is wiped when dropped.
#[derive(Clone, PartialEq, Eq)]
pub struct SetupKey([u8; 16]);

impl std::fmt::Debug for SetupKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SetupKey(…)")
    }
}

impl Drop for SetupKey {
    fn drop(&mut self) {
        zeroize::Zeroize::zeroize(&mut self.0);
    }
}

/// Where the dashes of a UUID are.
const DASHES: [usize; 4] = [8, 13, 18, 23];

impl SetupKey {
    /// A UUID v4 read (spaces around, quotes, and `ESCOUADE_SETUP_KEY=` before it, passed over), any case: None for any
    /// other form, another version or another variant.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let text = text
            .strip_prefix(&format!("{VAR}="))
            .unwrap_or(text)
            .trim()
            .trim_matches('"')
            .trim_matches('\'');
        let b = text.as_bytes();
        if b.len() != 36 {
            return None;
        }
        for (i, c) in b.iter().enumerate() {
            let dash = DASHES.contains(&i);
            if dash != (*c == b'-') || (!dash && !c.is_ascii_hexdigit()) {
                return None;
            }
        }
        // The version (the 13th digit) and the variant (`10xx`, the 17th: 8, 9, a or b).
        if b[14] != b'4' || !matches!(b[19].to_ascii_lowercase(), b'8' | b'9' | b'a' | b'b') {
            return None;
        }
        let digits: String = text.chars().filter(|c| *c != '-').collect();
        let bytes: [u8; 16] = hex::decode(digits).ok()?.try_into().ok()?;
        Some(SetupKey(bytes))
    }

    /// The bytes the HMACs are keyed by.
    fn bytes(&self) -> &[u8; 16] {
        &self.0
    }
}

/// A UUID v4 drawn, lower case: the key « Ajouter un serveur » proposes to pose.
pub fn draw() -> String {
    let mut b = [0u8; 16];
    getrandom::fill(&mut b).expect("the system's randomness");
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h = hex::encode(b);
    format!(
        "{}-{}-{}-{}-{}",
        &h[..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..]
    )
}

/// What the setup key proves, one field per line: `escouade/setup/v1`, the address the app typed (lower case, no `/` at
/// its end), the kind (`team`, `run`), the server's id (hexadecimal), the challenge (hexadecimal or base64url, as the
/// server gave it), the fingerprint of its own certificate (hexadecimal, `-` without one) and the public key of the
/// device that becomes the owner's (32 bytes, hexadecimal).
pub fn message(
    kind: &str,
    address: &str,
    server: &str,
    challenge: &str,
    fingerprint: Option<&str>,
    device: &str,
) -> Vec<u8> {
    crate::claim::labelled(
        LABEL,
        kind,
        address,
        server,
        challenge,
        fingerprint,
        &[device],
    )
}

fn hmac(key: &SetupKey) -> hmac::Hmac<Sha256> {
    <hmac::Hmac<Sha256> as KeyInit>::new_from_slice(key.bytes()).expect("HMAC takes any key")
}

/// The proof that the setup key is held: HMAC-SHA-256 of `message` under it.
pub fn prove(key: &SetupKey, message: &[u8]) -> [u8; 32] {
    let mut mac = hmac(key);
    mac.update(message);
    mac.finalize().into_bytes().into()
}

/// The proof holds for `message`: compared in constant time.
pub fn verify(key: &SetupKey, message: &[u8], proof: &[u8]) -> bool {
    let mut mac = hmac(key);
    mac.update(message);
    mac.verify_slice(proof).is_ok()
}

/// The MAC of the server's own certificate under the setup key: HMAC-SHA-256 of
/// `escouade/setup-fingerprint/v1 || id || fingerprint`.
pub fn fingerprint_mac(key: &SetupKey, server: &ServerId, fingerprint: &Fingerprint) -> [u8; 32] {
    let mut mac = hmac(key);
    mac.update(FINGERPRINT_LABEL);
    mac.update(&server.0);
    mac.update(&fingerprint.0);
    mac.finalize().into_bytes().into()
}

/// [`fingerprint_mac`] checked, in constant time.
pub(crate) fn fingerprint_mac_holds(
    key: &SetupKey,
    server: &ServerId,
    fingerprint: &Fingerprint,
    mac: &[u8],
) -> bool {
    let mut check = hmac(key);
    check.update(FINGERPRINT_LABEL);
    check.update(&server.0);
    check.update(&fingerprint.0);
    check.verify_slice(mac).is_ok()
}

/// Why `ESCOUADE_SETUP_KEY` was left aside at the start: its line of the log never holds the value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ignored {
    /// Not a UUID v4.
    NotUuidV4,
    /// `ESCOUADE_OWNER` is set: its key alone takes the server.
    Owner,
}

impl Ignored {
    /// The line of the log, in French (as the claim code's line).
    pub fn line(self) -> &'static str {
        match self {
            Ignored::NotUuidV4 => "ESCOUADE_SETUP_KEY ignorée : ce n’est pas un UUID v4. Le serveur se prend par le code de prise de son journal.",
            Ignored::Owner => "ESCOUADE_SETUP_KEY ignorée : ESCOUADE_OWNER est posé, seule sa clé prend le serveur.",
        }
    }

    /// The line of the log, in English.
    pub fn line_en(self) -> &'static str {
        match self {
            Ignored::NotUuidV4 => "ESCOUADE_SETUP_KEY ignored: it is not a UUID v4. The server is taken by the claim code of its log.",
            Ignored::Owner => "ESCOUADE_SETUP_KEY ignored: ESCOUADE_OWNER is set, its key alone takes the server.",
        }
    }
}

/// `ESCOUADE_SETUP_KEY` as the server reads it at its start: None when it is not set (or empty), else the key or why
/// it is left aside. `owner`: `ESCOUADE_OWNER` is set.
pub fn read(value: Option<&str>, owner: bool) -> Option<Result<SetupKey, Ignored>> {
    let value = value.filter(|v| !v.trim().is_empty())?;
    Some(match SetupKey::parse(value) {
        None => Err(Ignored::NotUuidV4),
        Some(_) if owner => Err(Ignored::Owner),
        Some(key) => Ok(key),
    })
}

/// The line of the log at the start of a server that waits for its setup key: no value in it.
pub const WAITS_LINE: &str = "Ce serveur est en attente d’installation : une clé d’installation est posée (ESCOUADE_SETUP_KEY). Prends-le depuis Escouade, Réglages › Serveurs › Ajouter un serveur.";
/// [`WAITS_LINE`], in English.
pub const WAITS_LINE_EN: &str = "This server waits for its setup: a setup key is set (ESCOUADE_SETUP_KEY). Take it from Escouade, Settings › Servers › Add a server.";

/// The setup key that waits, and its tries: by source, one a minute and a pause after five wrong ones; of all sources,
/// a ceiling (as the claim code's, ESC-951 and ESC-971: a stranger's wrong tries never make the owner's right one
/// refused).
#[derive(Debug)]
pub struct SetupGate {
    key: SetupKey,
    gate: TryGate,
}

impl SetupGate {
    pub fn new(key: SetupKey) -> Self {
        SetupGate {
            key,
            gate: TryGate::default(),
        }
    }

    /// The MAC of the server's own certificate under the key (sent with the challenge).
    pub fn fingerprint_mac(&self, server: &ServerId, fingerprint: &Fingerprint) -> [u8; 32] {
        fingerprint_mac(&self.key, server, fingerprint)
    }

    /// The proof `proof` of `message`, tried at `now` by `source`: Ok when it holds.
    pub fn try_at(
        &mut self,
        source: &str,
        message: &[u8],
        proof: &[u8],
        now: Instant,
    ) -> Result<(), CodeRefusal> {
        let key = &self.key;
        self.gate
            .try_with(source, now, || verify(key, message, proof))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn key() -> (String, SetupKey) {
        let text = draw();
        let key = SetupKey::parse(&text).unwrap();
        (text, key)
    }

    #[test]
    fn a_uuid_v4_alone_is_a_setup_key() {
        for _ in 0..64 {
            let text = draw();
            assert_eq!(text.len(), 36);
            assert!(SetupKey::parse(&text).is_some(), "drawn");
            assert!(SetupKey::parse(&text.to_uppercase()).is_some(), "any case");
            assert!(
                SetupKey::parse(&format!(" {VAR}=\"{text}\" ")).is_some(),
                "its line"
            );
        }
        let (text, _) = key();
        let mut v1 = text.clone().into_bytes();
        v1[14] = b'1';
        let mut variant = text.clone().into_bytes();
        variant[19] = b'c';
        let mut not_hex = text.clone().into_bytes();
        not_hex[0] = b'g';
        let mut moved = text.clone().into_bytes();
        moved.swap(8, 9);
        for bad in [
            String::from_utf8(v1).unwrap(),
            String::from_utf8(variant).unwrap(),
            String::from_utf8(not_hex).unwrap(),
            String::from_utf8(moved).unwrap(),
            text.replace('-', ""),
            format!("{{{text}}}"),
            format!("{text}0"),
            "00000000-0000-0000-0000-000000000000".into(),
            "un secret".into(),
            String::new(),
        ] {
            assert!(SetupKey::parse(&bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn its_debug_says_nothing_of_it() {
        let (text, key) = key();
        let shown = format!("{key:?}");
        assert!(!shown.contains(&text[..8]), "{shown}");
        assert_eq!(shown, "SetupKey(…)");
    }

    #[test]
    fn a_value_that_is_no_uuid_v4_is_left_aside_and_its_line_holds_no_value() {
        assert!(read(None, false).is_none());
        assert!(read(Some("  "), false).is_none());
        let (text, _) = key();
        assert!(matches!(read(Some(&text), false), Some(Ok(_))));
        assert_eq!(
            read(Some(&text), true).map(|r| r.err()),
            Some(Some(Ignored::Owner))
        );
        let bad = "mon-mot-de-passe-de-prise";
        let ignored = read(Some(bad), false).unwrap().unwrap_err();
        assert_eq!(ignored, Ignored::NotUuidV4);
        for line in [ignored.line(), ignored.line_en(), Ignored::Owner.line()] {
            assert!(line.starts_with("ESCOUADE_SETUP_KEY ignor"), "{line}");
            assert!(!line.contains(bad), "{line}");
            assert!(!line.contains(&text), "{line}");
        }
        assert!(!WAITS_LINE.contains(&text) && !WAITS_LINE_EN.contains(&text));
    }

    #[test]
    fn a_proof_holds_for_its_message_alone() {
        let (_, key) = key();
        let m = message(
            "team",
            "https://Team.acme.fr/",
            "00ff",
            "abc",
            Some("12"),
            "dd",
        );
        assert_eq!(
            m,
            message(
                "team",
                "https://team.acme.fr",
                "00ff",
                "abc",
                Some("12"),
                "dd"
            )
        );
        assert!(String::from_utf8(m.clone())
            .unwrap()
            .starts_with("escouade/setup/v1\n"));
        let proof = prove(&key, &m);
        assert!(verify(&key, &m, &proof));
        // Another address, kind, server, challenge, certificate or device: refused.
        for other in [
            message(
                "team",
                "https://other.acme.fr",
                "00ff",
                "abc",
                Some("12"),
                "dd",
            ),
            message(
                "run",
                "https://team.acme.fr",
                "00ff",
                "abc",
                Some("12"),
                "dd",
            ),
            message(
                "team",
                "https://team.acme.fr",
                "00fe",
                "abc",
                Some("12"),
                "dd",
            ),
            message(
                "team",
                "https://team.acme.fr",
                "00ff",
                "abd",
                Some("12"),
                "dd",
            ),
            message(
                "team",
                "https://team.acme.fr",
                "00ff",
                "abc",
                Some("13"),
                "dd",
            ),
            message("team", "https://team.acme.fr", "00ff", "abc", None, "dd"),
            message(
                "team",
                "https://team.acme.fr",
                "00ff",
                "abc",
                Some("12"),
                "de",
            ),
            crate::claim::message(
                "team",
                "https://team.acme.fr",
                "00ff",
                "abc",
                Some("12"),
                &["dd"],
            ),
        ] {
            assert!(!verify(&key, &other, &proof));
        }
        let (_, another) = self::key();
        assert!(!verify(&another, &m, &proof));
        assert!(!verify(&key, &m, &proof[..31]));
    }

    #[test]
    fn the_fingerprint_s_mac_is_of_its_key_server_and_fingerprint() {
        let (_, key) = key();
        let server = ServerId([3; 16]);
        let f = Fingerprint::of_spki(b"a key");
        let mac = fingerprint_mac(&key, &server, &f);
        assert!(fingerprint_mac_holds(&key, &server, &f, &mac));
        assert!(!fingerprint_mac_holds(&key, &ServerId([4; 16]), &f, &mac));
        assert!(!fingerprint_mac_holds(
            &key,
            &server,
            &Fingerprint::of_spki(b"another"),
            &mac
        ));
        let (_, another) = self::key();
        assert!(!fingerprint_mac_holds(&another, &server, &f, &mac));
        // Never the claim key's MAC, nor the proof of a message.
        assert_ne!(mac, crate::proof::claim_mac(key.bytes(), &server, &f));
        // As a proof of the certificate presented: it, and no other.
        let own = crate::Own {
            fingerprint: f,
            kind: crate::Kind::Team,
            server,
        };
        assert!(crate::Proof::SetupMac {
            key: &key,
            mac: &mac
        }
        .check(&own)
        .is_ok());
        let relay = crate::Own {
            fingerprint: Fingerprint::of_spki(b"a relay's key"),
            ..own
        };
        assert_eq!(
            crate::Proof::SetupMac {
                key: &key,
                mac: &mac
            }
            .check(&relay)
            .unwrap_err(),
            crate::ProofError::Mismatch
        );
    }

    #[test]
    fn its_tries_are_bounded_by_source() {
        let (_, key) = key();
        let m = message("run", "https://a.example", "00", "ch", None, "dd");
        let right = prove(&key, &m);
        let wrong = [0u8; 32];
        let (stranger, owner) = ("203.0.113.9", "198.51.100.7");
        let mut gate = SetupGate::new(key);
        let t0 = Instant::now();
        assert_eq!(
            gate.try_at(stranger, &m, &wrong, t0),
            Err(CodeRefusal::Wrong)
        );
        // The stranger, within the minute: not read.
        assert_eq!(
            gate.try_at(stranger, &m, &right, t0 + Duration::from_secs(5)),
            Err(CodeRefusal::Wait)
        );
        let mut t = t0;
        for _ in 1..crate::claim::CODE_WRONG_MAX {
            t += crate::claim::CODE_EVERY;
            assert_eq!(
                gate.try_at(stranger, &m, &wrong, t),
                Err(CodeRefusal::Wrong)
            );
        }
        t += crate::claim::CODE_EVERY;
        assert_eq!(
            gate.try_at(stranger, &m, &right, t),
            Err(CodeRefusal::Paused)
        );
        // The owner, another source: read, and right.
        assert_eq!(gate.try_at(owner, &m, &right, t), Ok(()));
    }
}
