//! The claim of a new server without a console (`docs/TEAM-MULTI.md` § 5.2), as the team server and its client do it
//! (MT-2): the owner's key inscribed beforehand (P4), or the claim code of the log (P5). The execution server has its
//! own copy in the app (EX-2, `src-tauri/src/remoteapi/claim.rs`), of the same forms.
//!
//! - **The owner's key** (`ESCOUADE_OWNER`, `escouade-owner:ed25519:<base64url>`): the public half of a key of a computer
//!   of Escouade; no secret. That key alone claims the server, by signing [`message`]: `escouade/claim/v1`, the address
//!   the app typed, the kind, the server's id, the server's challenge, the fingerprint of its own certificate (`-`
//!   without one) and, for the team server, the public key of the device that becomes the owner's. A signature is
//!   replayed neither on another server, nor on the other kind, nor through a relay that shows another certificate.
//! - **The claim code of the log**: 10 letters (50 bits), one try a minute ([`CODE_EVERY`]), and after
//!   [`CODE_WRONG_MAX`] wrong ones a pause ([`CODE_PAUSE`]), **by source** (ESC-971, as the execution server since
//!   ESC-951: a stranger's wrong codes never make the owner's right one refused), under a wide ceiling of all sources
//!   ([`CODE_WRONG_ALL`] in a pause); its hash alone is kept.
//!
//! No new primitive (§ 17): Ed25519, SHA-256.

use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::time::{Duration, Instant};

use base64::Engine as _;
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use sha2::{Digest, Sha256};

use crate::ServerId;

/// The variable of the owner's key (`escouade-owner:ed25519:…`).
pub const OWNER_VAR: &str = "ESCOUADE_OWNER";
/// The variable of the claim key (32 bytes, hexadecimal or base64): the proof of the fingerprint at the claim.
pub const CLAIM_KEY_VAR: &str = "ESCOUADE_CLAIM_KEY";
/// What an owner's key starts with.
pub const OWNER_PREFIX: &str = "escouade-owner:ed25519:";
/// The first line of what the owner's key signs: its kind and its version.
pub const LABEL: &str = "escouade/claim/v1";
/// The file of the server's id when it holds no certificate of its own (on the loopback, behind a proxy).
pub const ID_FILE: &str = "server-id";
/// The letters of a claim code (no 0, O, 1 nor I).
const ALPHABET: &[u8; 32] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
/// The letters of a claim code: 50 bits.
pub const CODE_LETTERS: usize = 10;
/// One try of the claim code a minute, by source.
pub const CODE_EVERY: Duration = Duration::from_secs(60);
/// The wrong codes of a source before its pause.
pub const CODE_WRONG_MAX: u32 = 5;
/// The pause of a source after [`CODE_WRONG_MAX`] wrong codes; the window of [`CODE_WRONG_ALL`].
pub const CODE_PAUSE: Duration = Duration::from_secs(15 * 60);
/// The wrong codes of all sources in a [`CODE_PAUSE`], past which none is read until the oldest of them is that old: a
/// wide ceiling, against many sources at once (2⁵⁰ codes, 400 tries an hour at most).
pub const CODE_WRONG_ALL: usize = 100;
/// The sources whose tries are kept: past them, the one that tried longest ago is forgotten (the ceiling still holds).
pub const CODE_SOURCES: usize = 512;

/// An owner's key: Ed25519's public half.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct OwnerKey(pub [u8; 32]);

impl std::fmt::Debug for OwnerKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "OwnerKey({})", self.line())
    }
}

impl OwnerKey {
    /// `escouade-owner:ed25519:<base64url>` read (spaces around, quotes, and `ESCOUADE_OWNER=` before it, passed over):
    /// None for anything else, or a point that is no key.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let text = text
            .strip_prefix(&format!("{OWNER_VAR}="))
            .unwrap_or(text)
            .trim()
            .trim_matches('"');
        let b64 = text.strip_prefix(OWNER_PREFIX)?;
        let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(b64.trim_end_matches('='))
            .ok()?;
        let key: [u8; 32] = bytes.try_into().ok()?;
        VerifyingKey::from_bytes(&key).ok()?;
        Some(OwnerKey(key))
    }

    /// As `ESCOUADE_OWNER` holds it.
    pub fn line(&self) -> String {
        format!(
            "{OWNER_PREFIX}{}",
            base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(self.0)
        )
    }

    /// The public half of a key's seed.
    pub fn of_seed(seed: &[u8; 32]) -> Self {
        OwnerKey(SigningKey::from_bytes(seed).verifying_key().to_bytes())
    }
}

/// What the owner's key signs, one field per line: the label, the address the app typed (`https://host[:port]`, lower
/// case, no `/` at its end), the kind (`team`, `run`), the server's id (hexadecimal), the challenge (hexadecimal), the
/// fingerprint of the server's own certificate (hexadecimal; `-` when it is served in http on the loopback or behind a
/// proxy), then the extra lines of the kind (the team server: the public key of the device, in hexadecimal).
pub fn message(
    kind: &str,
    address: &str,
    server: &str,
    challenge: &str,
    fingerprint: Option<&str>,
    extra: &[&str],
) -> Vec<u8> {
    labelled(LABEL, kind, address, server, challenge, fingerprint, extra)
}

/// [`message`] under another label (the setup key's, ESC-977: `escouade/setup/v1`).
pub(crate) fn labelled(
    label: &str,
    kind: &str,
    address: &str,
    server: &str,
    challenge: &str,
    fingerprint: Option<&str>,
    extra: &[&str],
) -> Vec<u8> {
    let mut m = format!(
        "{label}\n{}\n{kind}\n{server}\n{challenge}\n{}",
        address.trim().trim_end_matches('/').to_ascii_lowercase(),
        fingerprint.unwrap_or("-")
    );
    for line in extra {
        m.push('\n');
        m.push_str(line);
    }
    m.into_bytes()
}

/// The message signed by the key of `seed`: its 64 bytes.
pub fn sign(seed: &[u8; 32], message: &[u8]) -> [u8; 64] {
    SigningKey::from_bytes(seed).sign(message).to_bytes()
}

/// The signature of `message` is `owner`'s.
pub fn verify(owner: &OwnerKey, message: &[u8], signature: &[u8]) -> bool {
    let Ok(key) = VerifyingKey::from_bytes(&owner.0) else {
        return false;
    };
    let Ok(bytes) = <[u8; 64]>::try_from(signature) else {
        return false;
    };
    key.verify_strict(message, &Signature::from_bytes(&bytes))
        .is_ok()
}

/// The `host[:port]` of an address (`https://Team.acme.fr:8443/x` → `team.acme.fr:8443`), lower case, its port left
/// out when it is its scheme's: what the `Host` of its request says.
pub fn host_of(address: &str) -> Option<String> {
    let (scheme, rest) = address.trim().split_once("://")?;
    let authority = rest.split(['/', '?', '#']).next()?.to_ascii_lowercase();
    if authority.is_empty() || authority.contains('@') {
        return None;
    }
    let default = match scheme.to_ascii_lowercase().as_str() {
        "https" | "wss" => ":443",
        "http" | "ws" => ":80",
        _ => return None,
    };
    Some(
        authority
            .strip_suffix(default)
            .unwrap_or(&authority)
            .to_string(),
    )
}

/// The `Host` a request gave is the address's: lower case, a default port written or not.
pub fn same_host(address: &str, host: &str) -> bool {
    let (Some(want), Some(got)) = (
        host_of(address),
        host_of(&format!(
            "{}://{}",
            address.trim().split_once("://").map_or("https", |(s, _)| s),
            host.trim()
        )),
    ) else {
        return false;
    };
    want == got
}

/// A claim code drawn: `H4NQ-7X2K-PM`.
pub fn draw_code() -> String {
    let mut bytes = [0u8; CODE_LETTERS];
    getrandom::fill(&mut bytes).expect("the system's randomness");
    let letters: String = bytes
        .iter()
        .map(|b| ALPHABET[(*b as usize) % ALPHABET.len()] as char)
        .collect();
    format!("{}-{}-{}", &letters[..4], &letters[4..8], &letters[8..])
}

/// A claim code as given: its letters alone, upper case. The label before a `:` and the fingerprint after a `·` (the
/// whole line of the log) are passed over. None when it is not 10 letters of the alphabet.
pub fn normalize_code(text: &str) -> Option<String> {
    let left = text.split(['·', '|', '—']).next().unwrap_or(text);
    let code = left.rsplit(':').next().unwrap_or(left);
    let letters: String = code
        .chars()
        .filter(|c| !matches!(c, '-' | ' ' | '\t' | '\n' | '\r'))
        .map(|c| c.to_ascii_uppercase())
        .collect();
    (letters.len() == CODE_LETTERS && letters.bytes().all(|b| ALPHABET.contains(&b)))
        .then_some(letters)
}

fn hash(code: &str) -> [u8; 32] {
    Sha256::digest(code.as_bytes()).into()
}

/// Why a claim code was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodeRefusal {
    /// A try came less than [`CODE_EVERY`] ago: not read.
    Wait,
    /// [`CODE_WRONG_MAX`] wrong codes of this source: none of it is read until its pause ends.
    Paused,
    /// [`CODE_WRONG_ALL`] wrong codes of all sources: none is read for a while.
    Crowded,
    Wrong,
}

impl CodeRefusal {
    /// Its code in an answer.
    pub fn reason(self) -> &'static str {
        match self {
            CodeRefusal::Wait => "wait",
            // The clients of before know `paused`: the same wait for them.
            CodeRefusal::Paused | CodeRefusal::Crowded => "paused",
            CodeRefusal::Wrong => "code",
        }
    }
}

/// The tries of a secret that waits (the claim code, the setup key, ESC-977): by source, one a minute and a pause after
/// five wrong ones; of all sources, a ceiling.
#[derive(Default)]
pub struct TryGate {
    /// The tries of each source (its address, the client a declared proxy forwards).
    sources: HashMap<String, Tries>,
    /// When the wrong tries of the last [`CODE_PAUSE`] came, all sources together.
    wrong_all: VecDeque<Instant>,
}

/// The tries of one source.
#[derive(Debug, Default)]
struct Tries {
    last_try: Option<Instant>,
    wrong: u32,
    paused_until: Option<Instant>,
}

impl std::fmt::Debug for TryGate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TryGate")
            .field("sources", &self.sources.len())
            .field("wrong_all", &self.wrong_all.len())
            .finish()
    }
}

impl TryGate {
    /// A try of `source` at `now`, `right` asked only when it is read: Ok when it holds. Another source's tries never
    /// refuse it, under the ceiling of all sources.
    pub fn try_with(
        &mut self,
        source: &str,
        now: Instant,
        right: impl FnOnce() -> bool,
    ) -> Result<(), CodeRefusal> {
        while self
            .wrong_all
            .front()
            .is_some_and(|at| now.saturating_duration_since(*at) >= CODE_PAUSE)
        {
            self.wrong_all.pop_front();
        }
        if self.wrong_all.len() >= CODE_WRONG_ALL {
            return Err(CodeRefusal::Crowded);
        }
        if !self.sources.contains_key(source) && self.sources.len() >= CODE_SOURCES {
            let oldest = self
                .sources
                .iter()
                .min_by_key(|(_, t)| t.last_try)
                .map(|(k, _)| k.clone());
            if let Some(oldest) = oldest {
                self.sources.remove(&oldest);
            }
        }
        let tries = self.sources.entry(source.to_string()).or_default();
        if tries.paused_until.is_some_and(|until| now < until) {
            return Err(CodeRefusal::Paused);
        }
        if tries
            .last_try
            .is_some_and(|last| now.saturating_duration_since(last) < CODE_EVERY)
        {
            return Err(CodeRefusal::Wait);
        }
        tries.last_try = Some(now);
        if right() {
            return Ok(());
        }
        tries.wrong += 1;
        if tries.wrong >= CODE_WRONG_MAX {
            tries.wrong = 0;
            tries.paused_until = Some(now + CODE_PAUSE);
        }
        self.wrong_all.push_back(now);
        Err(CodeRefusal::Wrong)
    }
}

/// The claim code that waits, and its tries ([`TryGate`]). Its hash alone is kept, beside the code as the log shows it
/// (the log is where it is read: P5).
pub struct CodeGate {
    shown: String,
    hash: [u8; 32],
    gate: TryGate,
}

impl std::fmt::Debug for CodeGate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CodeGate")
            .field("gate", &self.gate)
            .finish_non_exhaustive()
    }
}

impl CodeGate {
    pub fn shown(code: &str) -> Self {
        CodeGate {
            shown: code.to_string(),
            hash: hash(&normalize_code(code).unwrap_or_default()),
            gate: TryGate::default(),
        }
    }

    /// The code, as the log shows it.
    pub fn code(&self) -> &str {
        &self.shown
    }

    /// `presented` tried at `now` by `source`: Ok when it is the code. Another source's tries never refuse it, under
    /// the ceiling of all sources.
    pub fn try_at(
        &mut self,
        source: &str,
        presented: &str,
        now: Instant,
    ) -> Result<(), CodeRefusal> {
        let want = self.hash;
        self.gate.try_with(source, now, || {
            normalize_code(presented).is_some_and(|code| {
                // Compared without a shortcut: the time says nothing of how much of the code is right.
                hash(&code)
                    .iter()
                    .zip(want.iter())
                    .fold(0u8, |acc, (a, b)| acc | (a ^ b))
                    == 0
            })
        })
    }
}

/// The server's id: its own certificate's, else the one drawn once in the data folder ([`ID_FILE`]).
pub fn server_id(data: &Path, own: Option<ServerId>) -> std::io::Result<ServerId> {
    if let Some(id) = own {
        return Ok(id);
    }
    let path = data.join(ID_FILE);
    match std::fs::read_to_string(&path) {
        Ok(t) => {
            if let Some(id) = ServerId::from_hex(&t) {
                return Ok(id);
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        // There and not read (held by another program): never another id drawn over it (ESC-915).
        Err(e) => return Err(e),
    }
    let id = ServerId::draw();
    std::fs::create_dir_all(data)?;
    std::fs::write(&path, id.hex())?;
    Ok(id)
}

/// The line of the log of a server that waits for its owner, on its own (it is pasted whole): its claim code with the
/// short fingerprint of its own certificate (`Code de prise : H4NQ-7X2K-PM · AB3D-EF5G-HJ6K-MN7P`).
pub fn log_line(code: &str, fingerprint: Option<&crate::Fingerprint>) -> String {
    match fingerprint {
        Some(f) => format!("Code de prise : {}", crate::proof::claim_line(code, f)),
        None => format!("Code de prise : {code}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEED: [u8; 32] = [7; 32];

    #[test]
    fn an_owner_s_key_reads_back_and_a_key_of_another_form_is_none() {
        let key = OwnerKey::of_seed(&SEED);
        let line = key.line();
        assert!(line.starts_with("escouade-owner:ed25519:"));
        assert_eq!(OwnerKey::parse(&line), Some(key));
        assert_eq!(
            OwnerKey::parse(&format!("  ESCOUADE_OWNER=\"{line}\" ")),
            Some(key)
        );
        assert_eq!(OwnerKey::parse("escouade-owner:ed25519:AAAA"), None);
        assert_eq!(OwnerKey::parse("ssh-ed25519 AAAA"), None);
        assert_eq!(OwnerKey::parse(""), None);
    }

    #[test]
    fn a_signature_holds_for_its_message_alone() {
        let key = OwnerKey::of_seed(&SEED);
        let m = message(
            "team",
            "https://Team.acme.fr/",
            "00ff",
            "abc",
            Some("12"),
            &["k"],
        );
        assert_eq!(
            m,
            message(
                "team",
                "https://team.acme.fr",
                "00ff",
                "abc",
                Some("12"),
                &["k"]
            )
        );
        let s = sign(&SEED, &m);
        assert!(verify(&key, &m, &s));
        for other in [
            message(
                "team",
                "https://other.acme.fr",
                "00ff",
                "abc",
                Some("12"),
                &["k"],
            ),
            message(
                "run",
                "https://team.acme.fr",
                "00ff",
                "abc",
                Some("12"),
                &["k"],
            ),
            message(
                "team",
                "https://team.acme.fr",
                "00fe",
                "abc",
                Some("12"),
                &["k"],
            ),
            message(
                "team",
                "https://team.acme.fr",
                "00ff",
                "abd",
                Some("12"),
                &["k"],
            ),
            message(
                "team",
                "https://team.acme.fr",
                "00ff",
                "abc",
                Some("13"),
                &["k"],
            ),
            message("team", "https://team.acme.fr", "00ff", "abc", None, &["k"]),
            message(
                "team",
                "https://team.acme.fr",
                "00ff",
                "abc",
                Some("12"),
                &["j"],
            ),
        ] {
            assert!(!verify(&key, &other, &s));
        }
        assert!(!verify(&OwnerKey::of_seed(&[8; 32]), &m, &s));
        assert!(!verify(&key, &m, b"not a signature"));
    }

    #[test]
    fn the_host_of_the_address_is_the_request_s() {
        assert!(same_host("https://Team.acme.fr", "team.acme.fr"));
        assert!(same_host("https://team.acme.fr", "team.acme.fr:443"));
        assert!(same_host("http://127.0.0.1:4120", "127.0.0.1:4120"));
        assert!(!same_host("http://127.0.0.1:4120", "127.0.0.1:4121"));
        assert!(!same_host("https://team.acme.fr", "evil.example"));
        assert!(!same_host("not an address", "team.acme.fr"));
    }

    #[test]
    fn a_claim_code_is_ten_letters_read_from_the_whole_line() {
        let code = draw_code();
        assert_eq!(code.len(), 12);
        let letters = normalize_code(&code).unwrap();
        assert_eq!(letters.len(), CODE_LETTERS);
        let line = format!(
            "Code de prise : {} · AB3D-EF5G-HJ6K-MN7P",
            code.to_lowercase()
        );
        assert_eq!(normalize_code(&line).as_deref(), Some(letters.as_str()));
        assert_eq!(normalize_code("ABCD-EFGH"), None);
        assert_eq!(normalize_code("ABCD-EFGH-I0"), None);
        let f = crate::Fingerprint::of_spki(b"a key");
        let line = log_line(&code, Some(&f));
        assert!(line.ends_with(&f.short()), "{line}");
        let (read, short) = crate::proof::read_claim_line(&line).unwrap();
        assert_eq!(normalize_code(&read), Some(letters));
        assert!(short.matches(&f));
    }

    #[test]
    fn one_try_a_minute_and_a_pause_after_five_wrong_codes_of_a_source() {
        let code = "H4NQ-7X2K-PM";
        let me = "198.51.100.7";
        let mut gate = CodeGate::shown(code);
        let t0 = Instant::now();
        assert_eq!(gate.try_at(me, "H4NQ-7X2K-PN", t0), Err(CodeRefusal::Wrong));
        // The right code within the minute, of the same source: not even read.
        assert_eq!(
            gate.try_at(me, code, t0 + Duration::from_secs(30)),
            Err(CodeRefusal::Wait)
        );
        let mut t = t0;
        for _ in 1..CODE_WRONG_MAX {
            t += CODE_EVERY;
            assert_eq!(gate.try_at(me, "AAAA-AAAA-AA", t), Err(CodeRefusal::Wrong));
        }
        t += CODE_EVERY;
        assert_eq!(gate.try_at(me, code, t), Err(CodeRefusal::Paused));
        t += CODE_PAUSE;
        assert_eq!(gate.try_at(me, code, t), Ok(()));
    }

    /// ESC-971: a stranger's wrong codes, one a minute or paused, never make another source's right code refused.
    #[test]
    fn a_stranger_s_wrong_codes_never_refuse_the_owner_s_right_one() {
        let code = "H4NQ-7X2K-PM";
        let (stranger, owner) = ("203.0.113.9", "198.51.100.7");
        let mut gate = CodeGate::shown(code);
        let t0 = Instant::now();
        assert_eq!(
            gate.try_at(stranger, "AAAA-AAAA-AA", t0),
            Err(CodeRefusal::Wrong)
        );
        assert_eq!(
            gate.try_at(owner, code, t0 + Duration::from_secs(2)),
            Ok(())
        );
        // Paused, the stranger: the owner still reads.
        let mut gate = CodeGate::shown(code);
        let mut t = t0;
        for _ in 0..CODE_WRONG_MAX {
            assert_eq!(
                gate.try_at(stranger, "AAAA-AAAA-AA", t),
                Err(CodeRefusal::Wrong)
            );
            t += CODE_EVERY;
        }
        assert_eq!(gate.try_at(stranger, code, t), Err(CodeRefusal::Paused));
        assert_eq!(
            gate.try_at(owner, "BBBB-BBBB-BB", t),
            Err(CodeRefusal::Wrong)
        );
        assert_eq!(gate.try_at(owner, code, t + CODE_EVERY), Ok(()));
    }

    /// ESC-971: of all sources, a ceiling: past it, no code is read until the oldest wrong one is a pause old.
    #[test]
    fn many_sources_at_once_meet_a_wide_ceiling() {
        let code = "H4NQ-7X2K-PM";
        let mut gate = CodeGate::shown(code);
        let t0 = Instant::now();
        for i in 0..CODE_WRONG_ALL {
            assert_eq!(
                gate.try_at(&format!("203.0.113.{i}"), "AAAA-AAAA-AA", t0),
                Err(CodeRefusal::Wrong)
            );
        }
        assert_eq!(
            gate.try_at("198.51.100.7", code, t0 + Duration::from_secs(1)),
            Err(CodeRefusal::Crowded)
        );
        assert_eq!(CodeRefusal::Crowded.reason(), "paused");
        assert_eq!(gate.try_at("198.51.100.7", code, t0 + CODE_PAUSE), Ok(()));
    }

    /// The sources kept are bounded: past them, the one that tried longest ago is forgotten.
    #[test]
    fn the_sources_kept_are_bounded() {
        let mut gate = CodeGate::shown("H4NQ-7X2K-PM");
        let t0 = Instant::now();
        for i in 0..CODE_SOURCES + 10 {
            let _ = gate.try_at(
                &format!("source {i}"),
                "H4NQ-7X2K-PM",
                t0 + Duration::from_millis(i as u64),
            );
        }
        assert_eq!(gate.gate.sources.len(), CODE_SOURCES);
        assert!(!gate.gate.sources.contains_key("source 0"));
    }

    #[test]
    fn the_server_s_id_is_its_certificate_s_or_drawn_once() {
        let dir = tempfile::tempdir().unwrap();
        let own = ServerId([3; 16]);
        assert_eq!(server_id(dir.path(), Some(own)).unwrap(), own);
        let drawn = server_id(dir.path(), None).unwrap();
        assert_eq!(server_id(dir.path(), None).unwrap(), drawn);
    }
}
