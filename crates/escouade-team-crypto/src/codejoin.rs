//! A request to enter by the team code (MT-6, `docs/TEAM-MULTI.md` §7.2 to §7.5): what the newcomer's device sends,
//! what an administrator's device checks before anything of it is shown, and how the newcomer checks the team it
//! enters.
//!
//! 1. The newcomer opened the card with the code ([`crate::TeamCard::open`]). Its device makes an MLS KeyPackage, seals
//!    its presentation (a name, a few words: [`Intro`]) by HPKE to the requests key of the card, and binds the whole to
//!    the code: `HMAC-SHA-256` under the code's request key, over the team, the code's generation, the request's id,
//!    the KeyPackage and the digest of the sealed presentation ([`CodeRequest`]). The sealed presentation itself names
//!    the request and the KeyPackage it goes with (ESC-907): the MAC is made again by whoever has the code, what is
//!    sealed to the administrators is not, so a presentation found with another key is refused ([`open_intro`]).
//! 2. An administrator's device checks that MAC with the code it keeps **first** ([`CodeRequest::proves`]): whoever
//!    does not have the code (the server, a passer-by) writes no request, nor puts its own KeyPackage or presentation in
//!    a newcomer's. Then the KeyPackage, its signature and who it says it is. What fails is never shown.
//! 3. It admits the request with a commit and, before the server takes it, the Welcome with its confirmation: both go in
//!    one transaction with the membership.
//! 4. The newcomer checks the group it enters ([`Arriving`]): the fingerprint of the team is the card's, the
//!    confirmation proves the code, its administrators go back to the founder by the team's chain (`adminchain.rs`),
//!    which goes on from the card's; the Welcome was signed by one of them, and the card's author still is one.
//!
//! **What the MAC does not say.** The code circulates: someone who has it makes a request whose MAC holds. An
//! administrator lets in someone they recognize, in one click; with « Vérifier chaque arrivée » (always, for a code that
//! makes administrators) they find the newcomer's six words ([`arrival_code`]) again among three suites, two of them
//! drawn on their device.

use openmls_traits::crypto::OpenMlsCrypto;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use zeroize::{Zeroize, ZeroizeOnDrop};

use crate::adminchain::{key32, rooted};
use crate::invite::{AdmissionCode, InvitationError};
use crate::recovery::Sealed;
use crate::roster::{Role, Roster, TeamFingerprint};
use crate::teamcode::{request_mac, verify_request_mac, CodeKeys, OpenedCard, RequestsKey};
use crate::{Error, Identity};

/// How long a request waits for an administrator (§7.3): seven days.
pub const REQUEST_LIFETIME: u64 = 7 * 24 * 3600;
/// The largest request the server takes, its parts together (§9).
pub const MAX_REQUEST: usize = 16 << 10;
/// The longest name and message of a presentation, in characters.
pub const MAX_INTRO_NAME: usize = 80;
pub const MAX_INTRO_MESSAGE: usize = 500;

/// The length of an encapsulated key of the suite (X25519), at the head of the sealed presentation.
const KEM_OUTPUT: usize = 32;

/// What a newcomer says of themselves: read by the team's administrators alone.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Intro {
    pub name: String,
    #[serde(default)]
    pub message: String,
}

/// What is sealed to the administrators: the presentation, and what it goes with.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SealedIntro {
    #[serde(with = "hex::serde")]
    request: [u8; 16],
    /// The SHA-256 of the KeyPackage.
    #[serde(with = "hex::serde")]
    key_package: [u8; 32],
    intro: Intro,
}

/// A text of a stranger, as it may be shown: no control character, nor one that turns the direction of what follows.
fn shown(text: &str, most: usize, lines: bool) -> String {
    let turns = |c: char| matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}');
    let text: String = text
        .replace("\r\n", "\n")
        .chars()
        .filter(|c| (!c.is_control() || (lines && *c == '\n')) && !turns(*c))
        .take(most)
        .collect();
    text.trim().to_string()
}

impl Intro {
    /// Trimmed, bounded, without what a screen must not obey. Applied on both sides: by the newcomer before sealing,
    /// by the administrator after opening.
    pub fn cleaned(&self) -> Intro {
        Intro {
            name: shown(&self.name, MAX_INTRO_NAME, false),
            message: shown(&self.message, MAX_INTRO_MESSAGE, true),
        }
    }
}

/// A request as it goes to the server, and from it to the administrators. The server reads its generation and its
/// sizes, nothing else.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodeRequest {
    /// Drawn by the newcomer's device.
    #[serde(with = "hex::serde")]
    pub request: [u8; 16],
    /// The generation of the code it was made with.
    pub generation: u32,
    /// The MLS KeyPackage, TLS-encoded (an `MlsMessageOut`).
    #[serde(with = "hex::serde")]
    pub key_package: Vec<u8>,
    /// The presentation, sealed to the requests key ([`seal_intro`]).
    #[serde(with = "hex::serde")]
    pub intro: Vec<u8>,
    #[serde(with = "hex::serde")]
    pub mac: [u8; 32],
}

impl CodeRequest {
    /// The digest of the sealed presentation, which the MAC and the six words carry.
    pub fn intro_digest(&self) -> [u8; 32] {
        Sha256::digest(&self.intro).into()
    }

    /// Whether the request was made with the code of `keys`, for `team`: false for the server's own, and for one whose
    /// KeyPackage, presentation, id or generation was changed on the way.
    pub fn proves(&self, keys: &CodeKeys, team: &[u8; 16]) -> bool {
        verify_request_mac(
            &keys.request,
            team,
            self.generation,
            &self.request,
            &self.key_package,
            &self.intro_digest(),
            &self.mac,
        )
        .is_ok()
    }

    /// Its six words (« Vérifier chaque arrivée »), as both screens compute them.
    pub fn code(&self) -> AdmissionCode {
        arrival_code(&self.request, &self.key_package, &self.intro_digest())
    }

    pub(crate) fn made(
        keys: &CodeKeys,
        team: &[u8; 16],
        generation: u32,
        request: [u8; 16],
        key_package: Vec<u8>,
        intro: Vec<u8>,
    ) -> Self {
        let digest: [u8; 32] = Sha256::digest(&intro).into();
        Self {
            request,
            generation,
            mac: request_mac(
                &keys.request,
                team,
                generation,
                &request,
                &key_package,
                &digest,
            ),
            key_package,
            intro,
        }
    }
}

/// The six words of a request: SHA-256 of a label, the request's id, the KeyPackage and the digest of the sealed
/// presentation. The newcomer's device computes them over what it made, the administrator's over what it received.
pub fn arrival_code(
    request: &[u8; 16],
    key_package: &[u8],
    intro_digest: &[u8; 32],
) -> AdmissionCode {
    let mut h = Sha256::new();
    h.update(b"escouade/arrival-code/v1\0");
    for part in [&request[..], key_package, intro_digest] {
        h.update((part.len() as u32).to_be_bytes());
        h.update(part);
    }
    AdmissionCode(h.finalize().into())
}

/// A newcomer's presentation, sealed for `request` and its `key_package` to the requests key `public` of `epoch`: the
/// encapsulated key, then the ciphertext.
pub fn seal_intro(
    crypto: &impl OpenMlsCrypto,
    public: &[u8],
    team: &[u8; 16],
    epoch: u64,
    request: &[u8; 16],
    key_package: &[u8],
    intro: &Intro,
) -> Result<Vec<u8>, Error> {
    let plain = serde_json::to_vec(&SealedIntro {
        request: *request,
        key_package: Sha256::digest(key_package).into(),
        intro: intro.cleaned(),
    })
    .map_err(|e| Error::Encoding(e.to_string()))?;
    let sealed = RequestsKey::seal_intro(crypto, public, team, epoch, request, &plain)?;
    if sealed.kem_output.len() != KEM_OUTPUT {
        return Err(Error::Encoding("an encapsulated key is 32 bytes".into()));
    }
    Ok([sealed.kem_output, sealed.ciphertext].concat())
}

/// The presentation of a request, opened by an administrator's device with the requests key of `epoch`.
/// [`Error::OtherRequest`] when it was sealed for another request or another KeyPackage: whoever sealed it is not who
/// this key would let in.
pub fn open_intro(
    key: &RequestsKey,
    crypto: &impl OpenMlsCrypto,
    team: &[u8; 16],
    epoch: u64,
    request: &CodeRequest,
) -> Result<Intro, Error> {
    if request.intro.len() <= KEM_OUTPUT {
        return Err(Error::Encoding("a sealed presentation".into()));
    }
    let (kem_output, ciphertext) = request.intro.split_at(KEM_OUTPUT);
    let sealed = Sealed {
        kem_output: kem_output.to_vec(),
        ciphertext: ciphertext.to_vec(),
    };
    let plain = key.open_intro(crypto, team, epoch, &request.request, &sealed)?;
    let opened: SealedIntro = serde_json::from_slice(&plain)
        .map_err(|e| Error::Encoding(format!("a presentation: {e}")))?;
    let key_package: [u8; 32] = Sha256::digest(&request.key_package).into();
    if opened.request != request.request || opened.key_package != key_package {
        return Err(Error::OtherRequest);
    }
    Ok(opened.intro.cleaned())
}

/// A request this administrator's device checked: its MAC, its KeyPackage and the signature of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CodeArrival {
    /// Who the KeyPackage says the device is (its member, its id on the server).
    pub joiner: Identity,
    pub code: AdmissionCode,
}

/// The entry an administrator decided (`Change::AdmitByCode`): the request checked once more when it is staged, so that
/// no path admits one whose MAC does not hold.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodeAdmission {
    pub request: CodeRequest,
    #[serde(with = "hex::serde")]
    pub team: [u8; 16],
    pub role: Role,
    pub secret: RequestSecret,
}

impl std::fmt::Debug for CodeAdmission {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CodeAdmission")
            .field("request", &hex::encode(self.request.request))
            .field("role", &self.role)
            .finish_non_exhaustive()
    }
}

/// The request key of a code ([`CodeKeys::request`]), as a device keeps it while an entry is under way: never in a log.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, Zeroize, ZeroizeOnDrop)]
pub struct RequestSecret(#[serde(with = "hex::serde")] pub [u8; 32]);

impl std::fmt::Debug for RequestSecret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("RequestSecret(..)")
    }
}

/// What the newcomer's device keeps while its request waits: what it checks its Welcome against.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Arriving {
    #[serde(with = "hex::serde")]
    pub request: [u8; 16],
    #[serde(with = "hex::serde")]
    pub team: [u8; 16],
    /// The team's fingerprint, as the card says it.
    #[serde(with = "hex::serde")]
    pub fingerprint: [u8; 32],
    pub secret: RequestSecret,
    /// The cards read: the first, then those after it while the request waits (a card is made again when the
    /// administrators change, and each day). Empty for a request of before ESC-907, which no Welcome answers.
    #[serde(default)]
    pub cards: Vec<HeardCard>,
}

/// What a card said of the administrators, when this device read it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeardCard {
    /// The signature key of its author.
    #[serde(with = "hex::serde")]
    pub author: Vec<u8>,
    /// The length of the administrators' chain, and its head.
    pub links: u32,
    #[serde(with = "hex::serde")]
    pub head: [u8; 32],
    pub made_at: u64,
    pub generation: u32,
}

/// The cards kept while a request waits.
const MAX_CARDS: usize = 8;

impl Arriving {
    /// Keeps a card read: false for one that goes back (a generation before, a shorter chain, or the same chain at an
    /// earlier date), which says nothing. A longer chain is a later card, whatever the clock of its author says.
    pub(crate) fn heard(&mut self, opened: &OpenedCard) -> bool {
        let card = HeardCard {
            author: opened.author.clone(),
            links: opened.card.origin.links,
            head: opened.card.origin.head,
            made_at: opened.card.made_at,
            generation: opened.card.generation,
        };
        if let Some(last) = self.cards.last() {
            if card.generation < last.generation
                || (card.links, card.made_at) < (last.links, last.made_at)
            {
                return false;
            }
            let same =
                (&card.author, card.links, card.head) == (&last.author, last.links, last.head);
            if same {
                self.cards.pop();
            }
        }
        self.cards.push(card);
        if self.cards.len() > MAX_CARDS {
            // The first stays: what the request was made on.
            self.cards.remove(1);
        }
        true
    }

    /// Whether the group a Welcome brings is the one the cards lead to (§7.6): its administrators go back to the
    /// founder, the Welcome is signed by one of them (`welcomed_by`), their chain goes through the head of each card
    /// read, and the author of the last one is an administrator still.
    pub(crate) fn check_group<'a>(
        &self,
        roster: &Roster,
        leaves: impl Iterator<Item = (Identity, &'a [u8])>,
        welcomed_by: &[u8],
    ) -> Result<(), Error> {
        let team = TeamFingerprint(self.fingerprint);
        let chain = roster.chain.as_ref().ok_or(Error::Unrooted)?;
        let keys = rooted(chain, &team, roster, leaves, 0)?;
        if !keys.contains_key(&key32(welcomed_by)?) {
            return Err(Error::Unrooted);
        }
        let goes_on = |c: &HeardCard| chain.head_at(&team, c.links as usize) == Some(c.head);
        if !self.cards.iter().all(goes_on) {
            return Err(Error::Unrooted);
        }
        let last = self.cards.last().ok_or(Error::CardAuthor)?;
        if !keys.contains_key(&key32(&last.author)?) {
            return Err(Error::CardAuthor);
        }
        Ok(())
    }
}

/// What a false request is refused with, before anything else of it is read.
pub(crate) fn proven(
    request: &CodeRequest,
    secret: &RequestSecret,
    team: &[u8; 16],
) -> Result<(), Error> {
    verify_request_mac(
        &secret.0,
        team,
        request.generation,
        &request.request,
        &request.key_package,
        &request.intro_digest(),
        &request.mac,
    )
    .map_err(|_| InvitationError::BadMac.into())
}
