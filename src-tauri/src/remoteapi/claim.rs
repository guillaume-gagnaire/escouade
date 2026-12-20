//! The claim of a new escouade-server, without a console (EX-2, ESC-874, `docs/TEAM-MULTI.md` § 5): the first device
//! gets its token without `escouade-server pair`, in one of two ways.
//!
//! - **The owner's key, inscribed beforehand** (P4): `ESCOUADE_OWNER` (or `--owner`) holds the public key of a
//!   computer of Escouade, `escouade-owner:ed25519:<base64url>`; it is no secret. That key alone claims the server, by
//!   signing a challenge ([`message`]): `escouade/claim/v1`, the address the app typed, the kind (`run`), the server's
//!   id (drawn at its first start), the server's challenge and the fingerprint of its own certificate when it serves
//!   one. A signature is replayed neither on another server, nor on the other kind, nor through a relay that shows
//!   another certificate.
//! - **The claim code of the log** (P5), without `ESCOUADE_OWNER`: 10 letters drawn at each start while no device
//!   is paired, written in the log on one line with the short fingerprint of its own certificate
//!   (`Code de prise : H4NQ-7X2K-PM · AB3D-EF5G-HJ6K-MN7P`). One try a minute ([`CODE_EVERY`]), and after
//!   [`CODE_WRONG_MAX`] wrong ones a pause ([`CODE_PAUSE`]), **by source** (ESC-951: a stranger's wrong codes never
//!   make the owner's right one refused), under a wide ceiling of all sources ([`CODE_WRONG_ALL`] in a pause);
//!   32¹⁰ = 2⁵⁰ codes.
//! - **The fingerprint proved** (§ 4.5): when `ESCOUADE_CLAIM_KEY` is set (32 bytes Escouade drew and gave in its
//!   second line), the challenge carries the HMAC-SHA-256 of the fingerprint under it (`escouade_cert::proof::claim_mac`):
//!   the client checks it against the certificate it sees **before** it signs or pins anything.
//!
//! - **The setup key** (ESC-977), without `ESCOUADE_OWNER`: the UUID v4 the user posed in `ESCOUADE_SETUP_KEY`
//!   (`escouade_cert::setup`). The client never sends it: it answers the challenge with the HMAC-SHA-256 under it of
//!   `escouade/setup/v1`, the address, the kind (`run`), the server's id, the challenge, the fingerprint and the
//!   computer's key its device proves itself by; checked in constant time, its tries bounded by source as the claim
//!   code's. The challenge carries the MAC of the fingerprint under it (`setupMac`), which the client checks first.
//!   `/.well-known/escouade` says `setup` while it waits; forgotten once the server is taken.
//!
//! A server taken (a device paired) is never taken again by these ways, its last device revoked
//! (`devices::TAKEN_FILE`): the owner who lost their computer inscribes another `ESCOUADE_OWNER` and restarts it, the new
//! key alone takes it again, as on the team server. No new primitive: Ed25519, HMAC-SHA-256, SHA-256 (§ 17).

use base64::Engine as _;
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use escouade_cert::ServerId;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::time::{Duration, Instant};

/// The variable of the owner's key (`escouade-owner:ed25519:…`).
pub const OWNER_VAR: &str = "ESCOUADE_OWNER";
/// The variable of the claim key (32 bytes, hexadecimal or base64): the proof of the fingerprint at the claim.
pub const CLAIM_KEY_VAR: &str = "ESCOUADE_CLAIM_KEY";
/// What an owner's key starts with.
pub const OWNER_PREFIX: &str = "escouade-owner:ed25519:";
/// The first line of what the owner's key signs: its kind and its version.
pub const LABEL: &str = "escouade/claim/v1";
/// The kind this server says in the claim (`team` is the team server's, MT-2).
pub const KIND: &str = "run";
/// The file of the server's id when it holds no certificate of its own (on the loopback, behind a proxy).
pub const ID_FILE: &str = "server-id";
/// The letters of a claim code (as the pairing codes': no 0, O, 1 nor I).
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
    /// `escouade-owner:ed25519:<base64url>` read (spaces around, and `ESCOUADE_OWNER=` before it, passed over): None for
    /// anything else, or a point that is no key.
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

/// What the owner's key signs, one field per line: the label, the address the app typed (`https://host[:port]`), the
/// kind, the server's id (hexadecimal), the challenge, and the fingerprint of the server's own certificate
/// (hexadecimal; `-` when it is served in http on the loopback or behind a proxy).
pub fn message(address: &str, server: &str, challenge: &str, fingerprint: Option<&str>) -> Vec<u8> {
    format!(
        "{LABEL}\n{}\n{KIND}\n{server}\n{challenge}\n{}",
        address.trim().trim_end_matches('/').to_ascii_lowercase(),
        fingerprint.unwrap_or("-")
    )
    .into_bytes()
}

/// The first line of what a computer's device of a key signs to connect over https (EX-3, ESC-875).
pub const DESK_LABEL: &str = "escouade/desk-proof/v1";

/// What a computer's device of a key signs, in place of a token (EX-3, ESC-875; the motive of the browser's proof,
/// BC-2): the label, what it is for (`connect`, `forget`, `update`, `rotate`), the challenge of this connection, the
/// address the computer reached (`https://host[:port]`, its host the request's `Host`), the fingerprint of the server's
/// own certificate (hexadecimal; `-` when it is served in http on the loopback or behind a proxy), the device and the
/// client's version, one per line. A signature is replayed neither on another server (its address, its certificate),
/// nor for another purpose, device or connection.
pub fn desk_message(
    purpose: &str,
    challenge: &str,
    address: &str,
    fingerprint: Option<&str>,
    device: &str,
    version: &str,
) -> Vec<u8> {
    format!(
        "{DESK_LABEL}\n{purpose}\n{challenge}\n{}\n{}\n{device}\n{version}",
        address.trim().trim_end_matches('/').to_ascii_lowercase(),
        fingerprint.unwrap_or("-")
    )
    .into_bytes()
}

/// The message signed by the key of `seed`: base64url, without padding.
pub fn sign(seed: &[u8; 32], message: &[u8]) -> String {
    let signature = SigningKey::from_bytes(seed).sign(message);
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(signature.to_bytes())
}

/// The signature of `message` is `owner`'s.
pub fn verify(owner: &OwnerKey, message: &[u8], signature: &str) -> bool {
    let Ok(key) = VerifyingKey::from_bytes(&owner.0) else {
        return false;
    };
    let Ok(bytes) = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(signature.trim().trim_end_matches('='))
    else {
        return false;
    };
    let Ok(bytes) = <[u8; 64]>::try_from(bytes.as_slice()) else {
        return false;
    };
    key.verify_strict(message, &Signature::from_bytes(&bytes))
        .is_ok()
}

/// The `host[:port]` of an address (`https://Escouade.acme.fr:8443/x` → `escouade.acme.fr:8443`), lower case, the
/// default port of its scheme left out: what the `Host` of its request says.
pub fn host_of(address: &str) -> Option<String> {
    let url = reqwest::Url::parse(address.trim()).ok()?;
    let host = url.host_str()?.to_ascii_lowercase();
    let host = if host.contains(':') && !host.starts_with('[') {
        format!("[{host}]")
    } else {
        host
    };
    Some(match url.port() {
        Some(port) => format!("{host}:{port}"),
        None => host,
    })
}

/// The `Host` a request gave is the address's: lower case, a default port written or not.
pub fn same_host(address: &str, host: &str) -> bool {
    let Some(want) = host_of(address) else {
        return false;
    };
    let host = host.trim().to_ascii_lowercase();
    let scheme_port = if address.trim().to_ascii_lowercase().starts_with("https") {
        ":443"
    } else {
        ":80"
    };
    host == want || host.strip_suffix(scheme_port) == Some(want.as_str())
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

fn hash(code: &str) -> String {
    hex::encode(Sha256::digest(code.as_bytes()))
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
    pub fn reason(self) -> &'static str {
        match self {
            CodeRefusal::Wait => "wait",
            // The clients of before know `paused`: the same wait for them.
            CodeRefusal::Paused | CodeRefusal::Crowded => "paused",
            CodeRefusal::Wrong => "code",
        }
    }

    pub fn text(self) -> String {
        match self {
            CodeRefusal::Wait => tr!(
                "Un code de prise par minute : réessaie dans une minute.",
                "One claim code a minute: try again in a minute."
            ),
            CodeRefusal::Paused => tr!(
                "Cinq codes de prise faux : le serveur n’en lit plus pendant 15 minutes.",
                "Five wrong claim codes: the server reads none for 15 minutes."
            ),
            CodeRefusal::Crowded => tr!(
                "Trop de codes de prise faux de toutes parts : le serveur n’en lit plus pendant quelques minutes. La prise par la clé de ton poste (ESCOUADE_OWNER) n’est pas touchée.",
                "Too many wrong claim codes from everywhere: the server reads none for a few minutes. The claim by your computer's key (ESCOUADE_OWNER) is not affected."
            ),
            CodeRefusal::Wrong => tr!(
                "Ce n’est pas le code de prise de ce serveur : recopie la ligne de son journal au dernier démarrage.",
                "This is not this server's claim code: copy the line of its log at its last start again."
            ),
        }
    }
}

/// The claim code that waits, and its tries: by source, one a minute and a pause after five wrong ones; of all sources,
/// a ceiling. Its hash alone is kept.
#[derive(Debug)]
pub struct CodeGate {
    /// The code as the log shows it (the log is where it is read: P5).
    shown: String,
    hash: String,
    /// The tries of each source (its address, the client a declared proxy forwards).
    sources: HashMap<String, Tries>,
    /// When the wrong codes of the last [`CODE_PAUSE`] came, all sources together.
    wrong_all: VecDeque<Instant>,
}

/// The tries of one source.
#[derive(Debug, Default)]
struct Tries {
    last_try: Option<Instant>,
    wrong: u32,
    paused_until: Option<Instant>,
}

impl CodeGate {
    pub fn shown(code: &str) -> Self {
        CodeGate {
            shown: code.to_string(),
            hash: hash(&normalize_code(code).unwrap_or_default()),
            sources: HashMap::new(),
            wrong_all: VecDeque::new(),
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
        let right = normalize_code(presented)
            .is_some_and(|code| escouade_mcp::same_token(&hash(&code), &self.hash));
        if right {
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
    std::fs::write(&path, id.hex())?;
    Ok(id)
}

/// `ESCOUADE_CLAIM_KEY` read: 32 bytes; a value that is none is said in the log and left aside.
pub fn claim_key_of(text: &str) -> Option<[u8; 32]> {
    escouade_cert::proof::read_claim_key(text)
}

/// How a new server may be claimed (`RemoteApi::set_claim`).
pub struct ClaimConfig {
    pub server: ServerId,
    /// `ESCOUADE_OWNER`: its key alone claims the server; no claim code then.
    pub owner: Option<OwnerKey>,
    /// `ESCOUADE_CLAIM_KEY`: the challenge carries the MAC of the fingerprint under it.
    pub claim_key: Option<[u8; 32]>,
    /// The claim code of this start, without `ESCOUADE_OWNER`.
    pub code: Option<parking_lot::Mutex<CodeGate>>,
    /// `ESCOUADE_SETUP_KEY` (ESC-977), without `ESCOUADE_OWNER`, and its tries: forgotten once the server is taken.
    pub setup: parking_lot::Mutex<Option<escouade_cert::setup::SetupGate>>,
}

impl std::fmt::Debug for ClaimConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ClaimConfig")
            .field("server", &self.server)
            .field("owner", &self.owner)
            .field("claim_key", &self.claim_key.is_some())
            .field("code", &self.code.is_some())
            .field("setup", &self.setup.lock().is_some())
            .finish()
    }
}

/// The line of the log of a server that waits for its owner, on its own (it is pasted whole): its claim code with the
/// short fingerprint of its own certificate (`Code de prise : H4NQ-7X2K-PM · AB3D-EF5G-HJ6K-MN7P`), or the owner's
/// key it waits for.
pub fn log_line(code: Option<&str>, fingerprint: Option<&escouade_cert::Fingerprint>) -> String {
    match (code, fingerprint) {
        (Some(code), Some(f)) => tr!(
            "Code de prise : {}",
            "Claim code: {}",
            escouade_cert::proof::claim_line(code, f)
        ),
        (Some(code), None) => tr!("Code de prise : {code}", "Claim code: {code}"),
        (None, _) => tr!(
            "Ce serveur attend son propriétaire (ESCOUADE_OWNER) : prends-le depuis Escouade, Réglages › Serveurs › Ajouter un serveur.",
            "This server waits for its owner (ESCOUADE_OWNER): claim it from Escouade, Settings › Servers › Add a server."
        ),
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
            OwnerKey::parse(&format!("  ESCOUADE_OWNER={line} ")),
            Some(key)
        );
        assert_eq!(OwnerKey::parse("escouade-owner:ed25519:AAAA"), None);
        assert_eq!(OwnerKey::parse("ssh-ed25519 AAAA"), None);
        assert_eq!(OwnerKey::parse(""), None);
    }

    #[test]
    fn a_signature_holds_for_its_message_alone() {
        let key = OwnerKey::of_seed(&SEED);
        let m = message("https://escouade.acme.fr", "00ff", "abc", Some("12"));
        let s = sign(&SEED, &m);
        assert!(verify(&key, &m, &s));
        // Another address, kind, server, challenge or fingerprint: refused.
        for other in [
            message("https://other.acme.fr", "00ff", "abc", Some("12")),
            message("https://escouade.acme.fr", "00fe", "abc", Some("12")),
            message("https://escouade.acme.fr", "00ff", "abd", Some("12")),
            message("https://escouade.acme.fr", "00ff", "abc", Some("13")),
            message("https://escouade.acme.fr", "00ff", "abc", None),
            String::from_utf8(m.clone())
                .unwrap()
                .replace("\nrun\n", "\nteam\n")
                .into_bytes(),
        ] {
            assert!(!verify(&key, &other, &s));
        }
        assert!(!verify(&OwnerKey::of_seed(&[8; 32]), &m, &s));
        assert!(!verify(&key, &m, "not a signature"));
    }

    #[test]
    fn the_host_of_the_address_is_the_request_s() {
        assert!(same_host("https://Escouade.acme.fr", "escouade.acme.fr"));
        assert!(same_host(
            "https://escouade.acme.fr",
            "escouade.acme.fr:443"
        ));
        assert!(same_host("http://127.0.0.1:4120", "127.0.0.1:4120"));
        assert!(!same_host("http://127.0.0.1:4120", "127.0.0.1:4121"));
        assert!(!same_host("https://escouade.acme.fr", "evil.example"));
        assert!(!same_host("not an address", "escouade.acme.fr"));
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
        // Five wrong: its right one waits for the pause's end.
        t += CODE_EVERY;
        assert_eq!(gate.try_at(me, code, t), Err(CodeRefusal::Paused));
        t += CODE_PAUSE;
        assert_eq!(gate.try_at(me, code, t), Ok(()));
    }

    /// ESC-951: a stranger's wrong codes, one a minute or paused, never make another source's right code refused.
    #[test]
    fn a_stranger_s_wrong_codes_never_refuse_the_owner_s_right_one() {
        let code = "H4NQ-7X2K-PM";
        let (stranger, owner) = ("203.0.113.9", "198.51.100.7 (forwarded)");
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

    /// ESC-951: of all sources, a ceiling: past it, no code is read until the oldest wrong one is a pause old.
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
        assert_eq!(gate.sources.len(), CODE_SOURCES);
        assert!(!gate.sources.contains_key("source 0"));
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
