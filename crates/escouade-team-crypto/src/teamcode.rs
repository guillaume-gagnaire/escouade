//! The team code (MT-5, `docs/TEAM-MULTI.md` §7.1 and §7.3): sixteen characters of Crockford's base 32 (80 bits, drawn
//! by an administrator's device) that find a team on its server, prove the team to the newcomer, and prove each request
//! to the administrators. The code lets nobody in: an administrator does.
//!
//! - **Three keys** come from the code by HKDF-SHA-256, each under its own label ([`CodeKeys`]): the **lookup** (16
//!   bytes), the only value the server ever sees; the **card key** (32 bytes), never sent; the **request key** (32
//!   bytes), never sent, under which each request is bound to the code by an HMAC-SHA-256 ([`request_mac`]).
//! - **The card** ([`TeamCard`]): the team's name, its group and the fingerprint of its genesis, its administrators,
//!   the public half of the requests key, the arrival role, the expiry, whether the team checks each arrival, the
//!   fingerprint of the server's own certificate. Signed by the leaf of the administrator who made it, then sealed by
//!   XChaCha20-Poly1305 under the card key, the team's id in the associated data ([`TeamCard::seal`]). Without the code
//!   the server cannot make a card that opens, nor change one: a card opened under another code, under another team's
//!   id, or changed by a byte, is refused ([`TeamCard::open`]). With it, one still has to be an administrator: the
//!   card carries the [`Origin`] of its author, signature by signature from the founder the genesis names
//!   (`adminchain.rs`, ESC-907), checked before it is given. It is dated: made again each day by the administrators'
//!   devices, refused past [`CARD_LIFE`] ([`TeamCard::check_date`]).
//! - **The requests key** ([`RequestsKey`]): an HPKE pair of the team (the [`EpochKey`] of the costs' model, TS-16),
//!   whose secret half is wrapped for the administrators' devices alone. The newcomer's presentation is sealed to it
//!   (MT-6), and the administrators keep the code itself sealed to it in the team's stream ([`RequestsKey::seal_book`]):
//!   a member's device reads neither.
//!
//! No new primitive: HKDF-SHA-256, XChaCha20-Poly1305, Ed25519, HMAC-SHA-256 and HPKE, as declared (§17).

use std::fmt;

use hkdf::Hkdf;
use hmac::{Hmac, KeyInit, Mac};
use openmls_traits::crypto::OpenMlsCrypto;
use openmls_traits::random::OpenMlsRand;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

use crate::adminchain::Origin;
use crate::content::verify_ed25519;
use crate::epochkey::{EpochKey, Use};
use crate::keys::{aead_open, aead_seal};
use crate::recovery::Sealed;
use crate::roster::TeamFingerprint;
use crate::Error;

/// The bytes of a code: 80 bits.
pub const CODE_BYTES: usize = 10;
/// Its characters, without the dashes.
pub const CODE_CHARS: usize = 16;

/// The labels of the three keys (HKDF-SHA-256's `info`), as `docs/TEAM-MULTI.md` §7.1 names them.
pub const LOOKUP_LABEL: &[u8] = b"escouade/team-code/lookup";
pub const CARD_LABEL: &[u8] = b"escouade/team-code/card";
pub const REQUEST_LABEL: &[u8] = b"escouade/team-code/request-mac";

/// What the card's signature and its associated data begin with.
const CARD_SIGNED: &[u8] = b"escouade/team-card/v1\0";
const CARD_AAD: &[u8] = b"escouade/team-card/v1\0";
/// What a request's MAC begins with.
const REQUEST_MAC: &[u8] = b"escouade/team-code/request/v1";

/// The largest sealed card a client opens or the server keeps (`docs/TEAM-MULTI.md` §9).
pub const MAX_CARD: usize = 8 << 10;

/// How old a card may be (seconds): the administrators' devices make it again each day they are open.
pub const CARD_LIFE: u64 = 14 * 24 * 3600;
/// How far ahead of this device's clock a card may be dated: two clocks never quite agree.
pub const CARD_AHEAD: u64 = 24 * 3600;

/// Crockford's base 32: no I, L, O, U.
const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// 80 bits as typed or pasted, in sixteen characters of Crockford's base 32.
fn parse80(text: &str) -> Result<[u8; CODE_BYTES], Error> {
    let mut values = Vec::with_capacity(CODE_CHARS);
    for c in text.chars() {
        if c == '-' || c.is_whitespace() {
            continue;
        }
        let c = match c.to_ascii_uppercase() {
            'O' => '0',
            'I' | 'L' => '1',
            c => c,
        };
        let Some(v) = ALPHABET.iter().position(|a| *a as char == c) else {
            return Err(Error::BadCode);
        };
        values.push(v as u8);
        if values.len() > CODE_CHARS {
            return Err(Error::BadCode);
        }
    }
    if values.len() != CODE_CHARS {
        return Err(Error::BadCode);
    }
    // 16 × 5 bits = 80 bits, big-endian.
    let mut acc: u128 = 0;
    for v in &values {
        acc = (acc << 5) | u128::from(*v);
    }
    values.zeroize();
    let bytes = acc.to_be_bytes();
    acc.zeroize();
    let mut out = [0u8; CODE_BYTES];
    out.copy_from_slice(&bytes[16 - CODE_BYTES..]);
    Ok(out)
}

/// The sixteen characters of 80 bits, without dashes.
fn write80(bytes: &[u8; CODE_BYTES]) -> String {
    let mut acc = [0u8; 16];
    acc[16 - CODE_BYTES..].copy_from_slice(bytes);
    let n = u128::from_be_bytes(acc);
    (0..CODE_CHARS)
        .rev()
        .map(|i| ALPHABET[((n >> (5 * i)) & 31) as usize] as char)
        .collect()
}

/// 80 bits of the SHA-256 of the founder's key, which the genesis of a team names for good (ESC-910): what the link of
/// a code carries, so that the newcomer's device knows which team it is by another way than the server. Not a secret.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FounderPrint([u8; CODE_BYTES]);

impl FounderPrint {
    pub fn of(owner_key: &[u8]) -> Self {
        let mut h = Sha256::new();
        h.update(b"escouade/team-founder/v1\0");
        h.update(owner_key);
        Self(
            h.finalize()[..CODE_BYTES]
                .try_into()
                .expect("a digest is longer"),
        )
    }

    /// Sixteen characters, read as a code is ([`TeamCode::parse`]).
    pub fn parse(text: &str) -> Result<Self, Error> {
        parse80(text).map(Self)
    }

    pub fn compact(&self) -> String {
        write80(&self.0)
    }
}

/// A team code: 80 bits, wiped from memory when dropped. Never `Display`ed by accident: [`TeamCode::grouped`] and
/// [`TeamCode::compact`] say it, its `Debug` does not.
#[derive(Clone, PartialEq, Eq, Zeroize, ZeroizeOnDrop)]
pub struct TeamCode([u8; CODE_BYTES]);

impl fmt::Debug for TeamCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("TeamCode(…)")
    }
}

impl TeamCode {
    /// A fresh code, from the provider's randomness (an administrator's device).
    pub fn generate(rand: &impl OpenMlsRand) -> Result<Self, Error> {
        Ok(Self(rand.random_array().map_err(|_| Error::Random)?))
    }

    pub fn from_bytes(bytes: [u8; CODE_BYTES]) -> Self {
        Self(bytes)
    }

    pub fn as_bytes(&self) -> &[u8; CODE_BYTES] {
        &self.0
    }

    /// A code as typed: O reads 0, I and L read 1; case, dashes and spaces do not count. Sixteen characters of
    /// Crockford's base 32, nothing else.
    pub fn parse(text: &str) -> Result<Self, Error> {
        parse80(text).map(Self)
    }

    /// The sixteen characters, without dashes: as the link carries it.
    pub fn compact(&self) -> String {
        write80(&self.0)
    }

    /// In four groups, as the screen shows it: `K7Q4-M2XZ-8PRT-W9HB`.
    pub fn grouped(&self) -> String {
        let c = self.compact();
        format!("{}-{}-{}-{}", &c[0..4], &c[4..8], &c[8..12], &c[12..16])
    }

    /// The three keys of the code.
    pub fn keys(&self) -> CodeKeys {
        let hk = Hkdf::<Sha256>::new(None, &self.0);
        let mut lookup = [0u8; 16];
        let mut card = Zeroizing::new([0u8; 32]);
        let mut request = Zeroizing::new([0u8; 32]);
        hk.expand(LOOKUP_LABEL, &mut lookup)
            .expect("16 bytes is a valid HKDF length");
        hk.expand(CARD_LABEL, card.as_mut())
            .expect("32 bytes is a valid HKDF length");
        hk.expand(REQUEST_LABEL, request.as_mut())
            .expect("32 bytes is a valid HKDF length");
        CodeKeys {
            lookup,
            card,
            request,
        }
    }
}

/// The three keys of a code. Only [`CodeKeys::lookup`] ever leaves the device.
pub struct CodeKeys {
    /// What the server finds the team's card by.
    pub lookup: [u8; 16],
    /// Seals the card: never sent.
    pub card: Zeroizing<[u8; 32]>,
    /// Binds each request to the code (HMAC-SHA-256): never sent.
    pub request: Zeroizing<[u8; 32]>,
}

impl fmt::Debug for CodeKeys {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CodeKeys")
            .field("lookup", &hex::encode(self.lookup))
            .finish_non_exhaustive()
    }
}

/// The role of a person who comes in by the code (M4-C): a member by default.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Arrival {
    #[default]
    Member,
    Admin,
}

/// An administrator, as the card names them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CardAdmin {
    /// The member (hex), as the team's roster names them.
    pub member: String,
    /// Their name, as the team knows it.
    pub name: String,
}

/// The team's card (§7.1): what a newcomer reads once the code opened it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TeamCard {
    /// The team's id on its server (the associated data say it too).
    #[serde(with = "hex::serde")]
    pub team: [u8; 16],
    /// The team's name.
    pub name: String,
    /// The team's MLS group, and the fingerprint of its genesis (its six words): the Welcome must carry them (MT-6).
    #[serde(with = "hex::serde")]
    pub group_id: Vec<u8>,
    #[serde(with = "hex::serde")]
    pub fingerprint: [u8; 32],
    /// What proves the card's author, from the founder on (ESC-907).
    #[serde(default)]
    pub origin: Origin,
    pub admins: Vec<CardAdmin>,
    /// The public half of the requests key, and the epoch of that pair (its HPKE associated data).
    #[serde(with = "hex::serde")]
    pub requests_key: Vec<u8>,
    pub requests_epoch: u64,
    /// The code's generation (« Nouveau code » raises it): the request's MAC names it.
    pub generation: u32,
    pub role: Arrival,
    /// When the code stops (seconds since 1970), None for never.
    pub expires: Option<u64>,
    /// « Vérifier chaque arrivée »: the newcomer shows the six words of the request (MT-6).
    pub verify_arrivals: bool,
    /// The SHA-256 of the public key (SPKI) of the server's own certificate, when it has one (§4.5): the newcomer
    /// pins it without a blind first trust.
    #[serde(default, with = "opt_hex32")]
    pub server_cert: Option<[u8; 32]>,
    /// When it was made (seconds since 1970).
    pub made_at: u64,
}

mod opt_hex32 {
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(v: &Option<[u8; 32]>, s: S) -> Result<S::Ok, S::Error> {
        match v {
            Some(b) => s.serialize_some(&hex::encode(b)),
            None => s.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<[u8; 32]>, D::Error> {
        let Some(text) = Option::<String>::deserialize(d)? else {
            return Ok(None);
        };
        let mut out = [0u8; 32];
        hex::decode_to_slice(&text, &mut out).map_err(serde::de::Error::custom)?;
        Ok(Some(out))
    }
}

/// The form of a sealed card: 2 since it carries its author's origin (ESC-907).
const CARD_FORM: u8 = 2;

/// The card and its signature, as sealed.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SignedCard {
    form: u8,
    /// The card, as text (its JSON): what is signed.
    card: String,
    #[serde(with = "hex::serde")]
    author: Vec<u8>,
    #[serde(with = "hex::serde")]
    signature: Vec<u8>,
}

/// A card of before ESC-907, told apart to be said so: nothing of it is trusted.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(dead_code)]
struct OldCard {
    card: String,
    author: String,
    signature: String,
}

/// What a sealed card holds, or that it is one of before ESC-907.
fn read_signed(plain: &[u8]) -> Result<SignedCard, Error> {
    let wrong = match serde_json::from_slice::<SignedCard>(plain) {
        Ok(signed) if signed.form == CARD_FORM => return Ok(signed),
        Ok(signed) => format!("card: form {}", signed.form),
        Err(e) => format!("card: {e}"),
    };
    Err(match serde_json::from_slice::<OldCard>(plain) {
        Ok(_) => Error::NoChain,
        Err(_) => Error::Encoding(wrong),
    })
}

/// A card opened: what it says, and the signature key of the leaf that signed it, which goes back to the founder. The
/// group the Welcome brings is checked against it ([`crate::codejoin`]): its author an administrator there still.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenedCard {
    pub card: TeamCard,
    pub author: Vec<u8>,
}

impl OpenedCard {
    /// What names the founder the card goes back to.
    pub fn founder_print(&self) -> FounderPrint {
        FounderPrint::of(&self.card.origin.genesis.owner_key)
    }

    /// Refuses the card of a team whose founder is not the one the link names.
    pub fn check_founder(&self, said: &FounderPrint) -> Result<(), Error> {
        match self.founder_print() == *said {
            true => Ok(()),
            false => Err(Error::OtherFounder),
        }
    }
}

fn card_signed(team: &[u8; 16], card: &[u8], author: &[u8]) -> Vec<u8> {
    let mut out = CARD_SIGNED.to_vec();
    out.extend_from_slice(team);
    out.extend_from_slice(&(card.len() as u32).to_be_bytes());
    out.extend_from_slice(card);
    out.extend_from_slice(&(author.len() as u16).to_be_bytes());
    out.extend_from_slice(author);
    out
}

fn card_aad(team: &[u8; 16]) -> Vec<u8> {
    let mut out = CARD_AAD.to_vec();
    out.extend_from_slice(team);
    out
}

impl TeamCard {
    /// Signed by `sign` (the leaf key whose public half is `author`), then sealed under `keys.card` with the team's id
    /// in the associated data, by the 192-bit `nonce` (random: [`TeamCard::seal_random`]). The bytes the server keeps:
    /// the nonce, then the ciphertext.
    pub fn seal(
        &self,
        keys: &CodeKeys,
        author: Vec<u8>,
        nonce: [u8; 24],
        sign: impl FnOnce(&[u8]) -> Result<Vec<u8>, Error>,
    ) -> Result<Vec<u8>, Error> {
        let card = serde_json::to_string(self).map_err(|e| Error::Encoding(e.to_string()))?;
        let signature = sign(&card_signed(&self.team, card.as_bytes(), &author))?;
        let plain = Zeroizing::new(
            serde_json::to_vec(&SignedCard {
                form: CARD_FORM,
                card,
                author,
                signature,
            })
            .map_err(|e| Error::Encoding(e.to_string()))?,
        );
        let mut out = nonce.to_vec();
        out.extend(aead_seal(&keys.card, &nonce, &card_aad(&self.team), &plain));
        if out.len() > MAX_CARD {
            return Err(Error::Encoding(format!(
                "a card is {MAX_CARD} bytes at most"
            )));
        }
        Ok(out)
    }

    /// [`TeamCard::seal`] with a nonce from the provider's randomness.
    pub fn seal_random(
        &self,
        rand: &impl OpenMlsRand,
        keys: &CodeKeys,
        author: Vec<u8>,
        sign: impl FnOnce(&[u8]) -> Result<Vec<u8>, Error>,
    ) -> Result<Vec<u8>, Error> {
        let nonce: [u8; 24] = rand.random_array().map_err(|_| Error::Random)?;
        self.seal(keys, author, nonce, sign)
    }

    /// The card of `team` the server gave for the code's lookup: opened under the code's card key, its signature
    /// checked, its team the one asked, its author named by a chain of signatures from the founder of the team its
    /// fingerprint says. Under another code, for another team, changed by a byte, or signed by anyone else: refused.
    /// Its date is the caller's to check ([`TeamCard::check_date`]).
    pub fn open(sealed: &[u8], keys: &CodeKeys, team: &[u8; 16]) -> Result<OpenedCard, Error> {
        if sealed.len() > MAX_CARD || sealed.len() < 24 {
            return Err(Error::Decrypt);
        }
        let (nonce, ciphertext) = sealed.split_at(24);
        let nonce: [u8; 24] = nonce.try_into().expect("24 bytes");
        let plain = Zeroizing::new(aead_open(&keys.card, &nonce, &card_aad(team), ciphertext)?);
        let signed = read_signed(&plain)?;
        verify_ed25519(
            &signed.author,
            &card_signed(team, signed.card.as_bytes(), &signed.author),
            &signed.signature,
        )?;
        let card: TeamCard = serde_json::from_str(&signed.card)
            .map_err(|e| Error::Encoding(format!("card: {e}")))?;
        if card.team != *team {
            return Err(Error::Decrypt);
        }
        let said = TeamFingerprint::of(&card.group_id, &card.origin.genesis);
        if said.0 != card.fingerprint || card.origin.author(&said)?[..] != signed.author[..] {
            return Err(Error::Unrooted);
        }
        Ok(OpenedCard {
            card,
            author: signed.author,
        })
    }

    /// Refuses a card made more than [`CARD_LIFE`] before `now` (seconds since 1970), or dated from the future: the
    /// server may keep an old one, whose author is no longer an administrator.
    pub fn check_date(&self, now: u64) -> Result<(), Error> {
        if self.made_at.saturating_add(CARD_LIFE) <= now
            || self.made_at > now.saturating_add(CARD_AHEAD)
        {
            return Err(Error::StaleCard);
        }
        Ok(())
    }

    /// Whether the code it stands for has expired at `now` (seconds since 1970).
    pub fn expired(&self, now: u64) -> bool {
        self.expires.is_some_and(|at| now >= at)
    }
}

fn hmac(key: &[u8; 32], parts: &[&[u8]]) -> Hmac<Sha256> {
    let mut mac =
        <Hmac<Sha256> as KeyInit>::new_from_slice(key).expect("HMAC takes any key length");
    for p in parts {
        mac.update(&(p.len() as u32).to_be_bytes());
        mac.update(p);
    }
    mac
}

/// The MAC that binds a request to the code (§7.3), under its request key: the team and the code's generation, the
/// request's id, the newcomer's KeyPackage and the digest of its sealed presentation.
pub fn request_mac(
    key: &[u8; 32],
    team: &[u8; 16],
    generation: u32,
    request: &[u8; 16],
    key_package: &[u8],
    intro_digest: &[u8; 32],
) -> [u8; 32] {
    hmac(
        key,
        &[
            REQUEST_MAC,
            team,
            &generation.to_be_bytes(),
            request,
            key_package,
            intro_digest,
        ],
    )
    .finalize()
    .into_bytes()
    .into()
}

/// [`request_mac`] checked in constant time: a request whose MAC does not hold is never shown (MT-6).
pub fn verify_request_mac(
    key: &[u8; 32],
    team: &[u8; 16],
    generation: u32,
    request: &[u8; 16],
    key_package: &[u8],
    intro_digest: &[u8; 32],
    tag: &[u8],
) -> Result<(), Error> {
    hmac(
        key,
        &[
            REQUEST_MAC,
            team,
            &generation.to_be_bytes(),
            request,
            key_package,
            intro_digest,
        ],
    )
    .verify_slice(tag)
    .map_err(|_| Error::BadSignature)
}

/// The use of the requests key: the newcomers' presentations, and the wraps of its seed for the administrators.
pub struct Requests;

impl Use for Requests {
    const NAME: &'static str = "requests";
    const TYPE: &'static str = "RequestsKey";
    const SEAL_INFO: &'static [u8] = b"escouade/join-intro/v1";
    const WRAP_INFO: &'static [u8] = b"escouade/requests-key-wrap/v1";
}

/// The `info` of the team code's book, sealed to the requests key by an administrator's device.
pub const BOOK_INFO: &[u8] = b"escouade/team-code-book/v1";

/// The team's pair of the requests (§7.3): the administrators' (its epoch), or a device's own (to receive the wraps).
pub type RequestsKey = EpochKey<Requests>;

impl EpochKey<Requests> {
    /// A newcomer's presentation (name, message), sealed to the requests key `public` of `epoch`, for `request`.
    pub fn seal_intro(
        crypto: &impl OpenMlsCrypto,
        public: &[u8],
        team: &[u8; 16],
        epoch: u64,
        request: &[u8; 16],
        plain: &[u8],
    ) -> Result<Sealed, Error> {
        Self::seal(crypto, public, team, epoch, request, plain)
    }

    pub fn open_intro(
        &self,
        crypto: &impl OpenMlsCrypto,
        team: &[u8; 16],
        epoch: u64,
        request: &[u8; 16],
        sealed: &Sealed,
    ) -> Result<Vec<u8>, Error> {
        self.open(crypto, team, epoch, request, sealed)
    }

    /// The team code's book (the code, its generation, the codes replaced still kept), sealed by `device` to the
    /// requests key `public` of `epoch`: only the administrators' devices open it.
    pub fn seal_book(
        crypto: &impl OpenMlsCrypto,
        public: &[u8],
        team: &[u8; 16],
        epoch: u64,
        device: &[u8; 16],
        plain: &[u8],
    ) -> Result<Sealed, Error> {
        Self::seal_as(crypto, public, BOOK_INFO, team, epoch, device, plain)
    }

    pub fn open_book(
        &self,
        crypto: &impl OpenMlsCrypto,
        team: &[u8; 16],
        epoch: u64,
        device: &[u8; 16],
        sealed: &Sealed,
    ) -> Result<Vec<u8>, Error> {
        self.open_as(crypto, BOOK_INFO, team, epoch, device, sealed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adminchain::AdminChain;
    use crate::identity::MemberId;
    use crate::roster::Genesis;
    use ed25519_dalek::{Signer as _, SigningKey};
    use openmls_rust_crypto::OpenMlsRustCrypto;
    use openmls_traits::OpenMlsProvider;

    const VECTORS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/vectors/team-code-v1.json");
    const TEAM: [u8; 16] = [0x7e; 16];

    /// A fictive code, for the tests only.
    fn code() -> TeamCode {
        TeamCode::parse("K7Q4-M2XZ-8PRT-W9HB").unwrap()
    }

    fn card() -> TeamCard {
        let group_id = vec![0xa0; 32];
        // The founder's own card: their leaf is the genesis's.
        let genesis = Genesis {
            owner: MemberId([1; 16]),
            owner_key: leaf().verifying_key().to_bytes().to_vec(),
            created_at: 1_799_000_000,
        };
        let team = TeamFingerprint::of(&group_id, &genesis);
        let author = genesis.owner_key.clone();
        TeamCard {
            team: TEAM,
            name: "Acme".into(),
            origin: AdminChain::default()
                .origin(&group_id, &genesis, &author)
                .unwrap(),
            group_id,
            fingerprint: team.0,
            admins: vec![CardAdmin {
                member: hex::encode([1u8; 16]),
                name: "Léa Moreau".into(),
            }],
            requests_key: vec![0x2d; 32],
            requests_epoch: 1,
            generation: 1,
            role: Arrival::Member,
            expires: None,
            verify_arrivals: false,
            server_cert: Some([0xce; 32]),
            made_at: 1_800_000_000,
        }
    }

    fn leaf() -> SigningKey {
        SigningKey::from_bytes(&[9; 32])
    }

    fn sealed(card: &TeamCard, keys: &CodeKeys) -> Vec<u8> {
        let key = leaf();
        card.seal(
            keys,
            key.verifying_key().to_bytes().to_vec(),
            [0x24; 24],
            |b| Ok(key.sign(b).to_bytes().to_vec()),
        )
        .unwrap()
    }

    #[test]
    fn a_link_names_the_founder_and_another_team_s_card_is_refused() {
        let keys = code().keys();
        let opened = TeamCard::open(&sealed(&card(), &keys), &keys, &TEAM).unwrap();
        let said = opened.founder_print();
        assert_eq!(said, FounderPrint::of(&leaf().verifying_key().to_bytes()));
        assert_eq!(said.compact().len(), CODE_CHARS);
        assert_eq!(FounderPrint::parse(&said.compact()).unwrap(), said);
        assert!(matches!(
            FounderPrint::parse(&said.compact()[1..]),
            Err(Error::BadCode)
        ));
        opened.check_founder(&said).unwrap();
        let other = FounderPrint::of(&[7; 32]);
        assert!(matches!(
            opened.check_founder(&other),
            Err(Error::OtherFounder)
        ));
    }

    #[test]
    fn a_code_reads_as_typed_and_writes_in_four_groups() {
        let c = code();
        assert_eq!(c.grouped(), "K7Q4-M2XZ-8PRT-W9HB");
        assert_eq!(c.compact(), "K7Q4M2XZ8PRTW9HB");
        // Case, dashes and spaces do not count.
        assert_eq!(TeamCode::parse("k7q4 m2xz 8prt w9hb").unwrap(), c);
        assert_eq!(TeamCode::parse("K7Q4M2XZ8PRTW9HB").unwrap(), c);
        // O reads 0, I and L read 1.
        let ones = TeamCode::parse("0000-1111-0000-1111").unwrap();
        assert_eq!(TeamCode::parse("OOOO-IlLi-oOoO-1i1L").unwrap(), ones);
        // Not a code: U, a character out of the alphabet, too short, too long.
        for bad in [
            "K7Q4-M2XZ-8PRT-W9HU",
            "K7Q4-M2XZ-8PRT-W9H!",
            "K7Q4-M2XZ-8PRT-W9H",
            "K7Q4-M2XZ-8PRT-W9HBB",
            "",
        ] {
            assert!(matches!(TeamCode::parse(bad), Err(Error::BadCode)), "{bad}");
        }
        // Every value of 80 bits goes and comes back.
        for bytes in [[0u8; 10], [0xff; 10], [0x5a; 10], *b"0123456789"] {
            let c = TeamCode::from_bytes(bytes);
            assert_eq!(TeamCode::parse(&c.grouped()).unwrap(), c);
        }
        assert_eq!(format!("{c:?}"), "TeamCode(…)");
    }

    #[test]
    fn a_drawn_code_is_new_each_time() {
        let p = OpenMlsRustCrypto::default();
        let a = TeamCode::generate(p.rand()).unwrap();
        let b = TeamCode::generate(p.rand()).unwrap();
        assert_ne!(a, b);
    }

    #[test]
    fn the_three_keys_are_distinct_and_follow_their_labels() {
        let keys = code().keys();
        assert_ne!(keys.lookup[..], keys.card[..16]);
        assert_ne!(keys.lookup[..], keys.request[..16]);
        assert_ne!(*keys.card, *keys.request);
        // HKDF-SHA-256 of the code's 80 bits, without salt, each under its label.
        let hk = Hkdf::<Sha256>::new(None, code().as_bytes());
        let mut card = [0u8; 32];
        hk.expand(b"escouade/team-code/card", &mut card).unwrap();
        assert_eq!(*keys.card, card);
        // Another code, other keys.
        let other = TeamCode::from_bytes([1; 10]).keys();
        assert_ne!(other.lookup, keys.lookup);
        assert_ne!(*other.card, *keys.card);
    }

    #[test]
    fn a_card_opens_under_its_code_and_its_team_alone() {
        let keys = code().keys();
        let bytes = sealed(&card(), &keys);
        let opened = TeamCard::open(&bytes, &keys, &TEAM).unwrap();
        assert_eq!(opened.card, card());
        assert_eq!(opened.author, leaf().verifying_key().to_bytes().to_vec());
        // Under another code: nothing opens.
        let other = TeamCode::from_bytes([3; 10]).keys();
        assert!(matches!(
            TeamCard::open(&bytes, &other, &TEAM),
            Err(Error::Decrypt)
        ));
        // Asked for another team (the associated data): refused.
        assert!(matches!(
            TeamCard::open(&bytes, &keys, &[0x11; 16]),
            Err(Error::Decrypt)
        ));
        // Changed by a byte, anywhere: refused.
        for i in [0, 23, 24, bytes.len() / 2, bytes.len() - 1] {
            let mut changed = bytes.clone();
            changed[i] ^= 1;
            assert!(TeamCard::open(&changed, &keys, &TEAM).is_err(), "byte {i}");
        }
        // Too large, too short.
        assert!(TeamCard::open(&vec![0; MAX_CARD + 1], &keys, &TEAM).is_err());
        assert!(TeamCard::open(&[0; 10], &keys, &TEAM).is_err());
    }

    /// The signature: a card re-sealed by someone who has the code but changes what it says (another administrator's
    /// signature kept, or no signature of a leaf) is refused; so is a card that names another team than the one asked.
    #[test]
    fn a_card_whose_signature_does_not_hold_is_refused() {
        let keys = code().keys();
        let key = leaf();
        let author = key.verifying_key().to_bytes().to_vec();
        // Signed for one card, sealed with another.
        let good = card();
        let mut changed = card();
        changed.verify_arrivals = true;
        let signature = key
            .sign(&card_signed(
                &TEAM,
                &serde_json::to_vec(&good).unwrap(),
                &author,
            ))
            .to_bytes()
            .to_vec();
        let forged = changed
            .seal(&keys, author.clone(), [1; 24], |_| Ok(signature.clone()))
            .unwrap();
        assert!(matches!(
            TeamCard::open(&forged, &keys, &TEAM),
            Err(Error::BadSignature)
        ));
        // Signed by a key, said to be another's.
        let other = SigningKey::from_bytes(&[8; 32]);
        let forged = good
            .seal(&keys, author.clone(), [2; 24], |b| {
                Ok(other.sign(b).to_bytes().to_vec())
            })
            .unwrap();
        assert!(matches!(
            TeamCard::open(&forged, &keys, &TEAM),
            Err(Error::BadSignature)
        ));
        // A card of team B, sealed under A's id: refused although it opens and its signature holds.
        let mut of_b = card();
        of_b.team = [0x11; 16];
        let mut plain_team = of_b.clone();
        plain_team.team = TEAM;
        let text = serde_json::to_string(&of_b).unwrap();
        let sig = key
            .sign(&card_signed(&TEAM, text.as_bytes(), &author))
            .to_bytes()
            .to_vec();
        let mut plain = serde_json::json!({
            "form": CARD_FORM,
            "card": text,
            "author": hex::encode(&author),
            "signature": hex::encode(sig),
        });
        let sealed_as = |plain: &serde_json::Value| {
            let mut bytes = [5u8; 24].to_vec();
            let plain = serde_json::to_vec(plain).unwrap();
            bytes.extend(aead_seal(&keys.card, &[5; 24], &card_aad(&TEAM), &plain));
            TeamCard::open(&bytes, &keys, &TEAM)
        };
        assert!(matches!(sealed_as(&plain), Err(Error::Decrypt)));
        // A form to come: not read. One of before its author's origin: said as such.
        plain["form"] = 3.into();
        assert!(matches!(sealed_as(&plain), Err(Error::Encoding(_))));
        plain.as_object_mut().unwrap().remove("form");
        assert!(matches!(sealed_as(&plain), Err(Error::NoChain)));
    }

    #[test]
    fn a_card_says_when_its_code_expired() {
        let mut c = card();
        assert!(!c.expired(u64::MAX));
        c.expires = Some(100);
        assert!(!c.expired(99));
        assert!(c.expired(100));
    }

    #[test]
    fn the_request_mac_binds_each_of_its_parts() {
        let keys = code().keys();
        let kp = b"a KeyPackage".as_slice();
        let mac = request_mac(&keys.request, &TEAM, 1, &[4; 16], kp, &[6; 32]);
        verify_request_mac(&keys.request, &TEAM, 1, &[4; 16], kp, &[6; 32], &mac).unwrap();
        let other = TeamCode::from_bytes([3; 10]).keys();
        assert!(
            verify_request_mac(&other.request, &TEAM, 1, &[4; 16], kp, &[6; 32], &mac).is_err()
        );
        assert!(
            verify_request_mac(&keys.request, &[1; 16], 1, &[4; 16], kp, &[6; 32], &mac).is_err()
        );
        assert!(verify_request_mac(&keys.request, &TEAM, 2, &[4; 16], kp, &[6; 32], &mac).is_err());
        assert!(verify_request_mac(&keys.request, &TEAM, 1, &[5; 16], kp, &[6; 32], &mac).is_err());
        assert!(verify_request_mac(
            &keys.request,
            &TEAM,
            1,
            &[4; 16],
            b"another",
            &[6; 32],
            &mac
        )
        .is_err());
        assert!(verify_request_mac(&keys.request, &TEAM, 1, &[4; 16], kp, &[7; 32], &mac).is_err());
        // The card key does not make it.
        assert!(verify_request_mac(&keys.card, &TEAM, 1, &[4; 16], kp, &[6; 32], &mac).is_err());
    }

    #[test]
    fn the_book_and_the_presentations_open_with_the_administrators_key_alone_and_never_as_each_other(
    ) {
        let p = OpenMlsRustCrypto::default();
        let admins = RequestsKey::generate(p.crypto(), p.rand()).unwrap();
        let other = RequestsKey::generate(p.crypto(), p.rand()).unwrap();
        let device = [2u8; 16];
        let book = RequestsKey::seal_book(p.crypto(), &admins.public(), &TEAM, 1, &device, b"book")
            .unwrap();
        assert_eq!(
            admins
                .open_book(p.crypto(), &TEAM, 1, &device, &book)
                .unwrap(),
            b"book"
        );
        assert!(other
            .open_book(p.crypto(), &TEAM, 1, &device, &book)
            .is_err());
        assert!(admins
            .open_book(p.crypto(), &TEAM, 2, &device, &book)
            .is_err());
        assert!(admins
            .open_book(p.crypto(), &TEAM, 1, &[3; 16], &book)
            .is_err());
        // A book never opens as a presentation, nor a presentation as a book.
        assert!(admins
            .open_intro(p.crypto(), &TEAM, 1, &device, &book)
            .is_err());
        let intro =
            RequestsKey::seal_intro(p.crypto(), &admins.public(), &TEAM, 1, &device, b"Malik")
                .unwrap();
        assert_eq!(
            admins
                .open_intro(p.crypto(), &TEAM, 1, &device, &intro)
                .unwrap(),
            b"Malik"
        );
        assert!(admins
            .open_book(p.crypto(), &TEAM, 1, &device, &intro)
            .is_err());
        // Its seed, wrapped for an administrator's device alone.
        let alice = RequestsKey::generate(p.crypto(), p.rand()).unwrap();
        let wrap = admins
            .wrap_seed(p.crypto(), &alice.public(), &TEAM, 1, &device)
            .unwrap();
        assert_eq!(
            alice
                .unwrap_seed(p.crypto(), &TEAM, 1, &device, &wrap)
                .unwrap()
                .public(),
            admins.public()
        );
        assert!(other
            .unwrap_seed(p.crypto(), &TEAM, 1, &device, &wrap)
            .is_err());
        // The costs' wrap of the same seed does not give it (another use).
        let costs = crate::CostKey::from_seed(p.crypto(), *admins.seed()).unwrap();
        let cwrap = costs
            .wrap_seed(p.crypto(), &alice.public(), &TEAM, 1, &device)
            .unwrap();
        assert!(alice
            .unwrap_seed(p.crypto(), &TEAM, 1, &device, &cwrap)
            .is_err());
    }

    // ---------- the vectors ----------

    #[derive(Serialize, Deserialize, Debug, PartialEq)]
    struct Vectors {
        about: String,
        code: String,
        code_bytes: String,
        typed: String,
        lookup: String,
        card_key: String,
        request_key: String,
        card: TeamCard,
        signing_seed: String,
        nonce: String,
        sealed_card: String,
        request: RequestVector,
    }

    #[derive(Serialize, Deserialize, Debug, PartialEq)]
    struct RequestVector {
        team: String,
        generation: u32,
        request: String,
        key_package: String,
        intro_digest: String,
        mac: String,
    }

    fn make() -> Vectors {
        let c = code();
        let keys = c.keys();
        let card = card();
        let bytes = sealed(&card, &keys);
        let kp = [0x6b; 40];
        Vectors {
            about: "Escouade team server, the team code (MT-5, docs/TEAM-MULTI.md §7.1, §7.3): a fictive code, its three \
                    keys by HKDF-SHA-256, a card sealed and signed, a request's MAC"
                .into(),
            code: c.grouped(),
            code_bytes: hex::encode(c.as_bytes()),
            typed: "k7q4 m2xz 8prt w9hb".into(),
            lookup: hex::encode(keys.lookup),
            card_key: hex::encode(*keys.card),
            request_key: hex::encode(*keys.request),
            card,
            signing_seed: hex::encode([9u8; 32]),
            nonce: hex::encode([0x24u8; 24]),
            sealed_card: hex::encode(bytes),
            request: RequestVector {
                team: hex::encode(TEAM),
                generation: 1,
                request: hex::encode([4u8; 16]),
                key_package: hex::encode(kp),
                intro_digest: hex::encode([6u8; 32]),
                mac: hex::encode(request_mac(&keys.request, &TEAM, 1, &[4; 16], &kp, &[6; 32])),
            },
        }
    }

    /// `ESCOUADE_WRITE_VECTORS=1` writes them again; otherwise every output is made again and compared, frozen.
    #[test]
    fn the_team_code_vectors_hold() {
        if std::env::var_os("ESCOUADE_WRITE_VECTORS").is_some() {
            let text = serde_json::to_string_pretty(&make()).unwrap() + "\n";
            std::fs::write(VECTORS, text).unwrap();
        }
        let text = std::fs::read_to_string(VECTORS).expect("vectors/team-code-v1.json");
        let stored: Vectors = serde_json::from_str(&text).unwrap();
        assert_eq!(make(), stored);
        // What another implementation does from the file alone: the typed code, its keys, the card opened.
        let c = TeamCode::parse(&stored.typed).unwrap();
        assert_eq!(hex::encode(c.as_bytes()), stored.code_bytes);
        let keys = c.keys();
        assert_eq!(hex::encode(keys.lookup), stored.lookup);
        let bytes = hex::decode(&stored.sealed_card).unwrap();
        let opened = TeamCard::open(&bytes, &keys, &stored.card.team).unwrap();
        assert_eq!(opened.card, stored.card);
    }
}
