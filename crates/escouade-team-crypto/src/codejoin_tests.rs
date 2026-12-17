//! The request by the team code (MT-6), each property against a server that lies.

use openmls_rust_crypto::OpenMlsRustCrypto;
use openmls_traits::OpenMlsProvider;

use crate::codejoin::*;
use crate::device::{Change, Processed};
use crate::invite::WelcomeDelivery;
use crate::roster::Role;
use crate::*;

const NOW: u64 = 1_800_000_000;
const TEAM: [u8; 16] = [0x7e; 16];

/// A fictive code, for the tests only.
fn code() -> TeamCode {
    TeamCode::parse("K7Q4-M2XZ-8PRT-W9HB").unwrap()
}

struct Acme {
    admin: TeamDevice,
    commits: Vec<Vec<u8>>,
    requests: RequestsKey,
}

fn acme() -> Acme {
    let mut admin = TeamDevice::new(MemberId([1; 16])).unwrap();
    admin.create_team(NOW, None).unwrap();
    let p = OpenMlsRustCrypto::default();
    Acme {
        requests: RequestsKey::generate(p.crypto(), p.rand()).unwrap(),
        admin,
        commits: Vec::new(),
    }
}

impl Acme {
    fn card(&self) -> OpenedCard {
        OpenedCard {
            card: TeamCard {
                team: TEAM,
                name: "Acme".into(),
                group_id: self.admin.group_id().unwrap(),
                fingerprint: self.admin.fingerprint().unwrap().0,
                origin: self.admin.card_origin().unwrap(),
                admins: Vec::new(),
                requests_key: self.requests.public(),
                requests_epoch: 1,
                generation: 1,
                role: Arrival::Member,
                expires: None,
                verify_arrivals: false,
                server_cert: None,
                made_at: NOW,
            },
            author: self.admin.signature_key(),
        }
    }

    /// Stages the entry, « the server takes it », and gives the Welcome that went with the commit.
    fn let_in(&mut self, request: &CodeRequest, role: Role) -> Result<WelcomeDelivery, Error> {
        let change = Change::AdmitByCode(CodeAdmission {
            request: request.clone(),
            team: TEAM,
            role,
            secret: RequestSecret(*code().keys().request),
        });
        let staged = self.admin.stage(&change)?;
        let (_, commit) = staged.commit.expect("a commit");
        let (id, welcome) = staged.welcome.expect("the Welcome, with the commit");
        assert_eq!(id, request.request);
        let rest = self.admin.confirm_pending()?;
        assert!(rest.welcome.is_none(), "the Welcome went once");
        self.commits.push(commit);
        assert!(self.admin.is_done(&change).unwrap());
        Ok(welcome)
    }
}

fn malik() -> Intro {
    Intro {
        name: "Malik Benali".into(),
        message: "Je rejoins l’équipe mobile lundi.".into(),
    }
}

fn newcomer(n: u8) -> TeamDevice {
    TeamDevice::new(MemberId([n; 16])).unwrap()
}

#[test]
fn a_request_by_the_code_lets_in_with_its_welcome_in_the_same_gesture() {
    let mut acme = acme();
    let mut device = newcomer(2);
    let request = device
        .request_by_code(&code().keys(), &acme.card(), &malik())
        .unwrap();
    // What the administrator's device reads: the MAC holds, the joiner, the presentation.
    let seen = acme
        .admin
        .check_code_request(&request, &code().keys(), &TEAM)
        .unwrap();
    assert_eq!(seen.joiner, device.identity());
    assert_eq!(
        open_intro(&acme.requests, acme.admin.crypto(), &TEAM, 1, &request).unwrap(),
        malik()
    );
    // Both screens compute the same six words.
    assert_eq!(seen.code.words(), device.join_code().unwrap().words());

    let welcome = acme.let_in(&request, Role::Member).unwrap();
    device.accept_welcome(&welcome).unwrap();
    assert_eq!(device.epoch().unwrap(), acme.admin.epoch().unwrap());
    assert_eq!(
        device.roster().unwrap().role(&MemberId([2; 16])),
        Some(Role::Member)
    );
    assert!(device.join_code().is_none());
    assert!(device.arriving().is_none());
    // Asked again, the member is already there.
    assert!(acme
        .admin
        .check_code_request(&request, &code().keys(), &TEAM)
        .is_err());
}

#[test]
fn the_server_reads_neither_the_name_nor_the_message() {
    let acme = acme();
    let request = newcomer(2)
        .request_by_code(&code().keys(), &acme.card(), &malik())
        .unwrap();
    let sent = serde_json::to_vec(&request).unwrap();
    let raw = [&request.key_package[..], &request.intro[..]].concat();
    for plain in ["Malik", "Benali", "mobile", "lundi"] {
        for bytes in [&sent, &raw] {
            assert!(
                !bytes.windows(plain.len()).any(|w| w == plain.as_bytes()),
                "{plain} travels in the clear"
            );
        }
    }
    // Nor does the code, nor its two keys that stay.
    let keys = code().keys();
    for secret in [&code().as_bytes()[..], &keys.card[..], &keys.request[..]] {
        assert!(!raw.windows(secret.len()).any(|w| w == secret));
    }
    // Another key than the administrators' does not open it; nor does it open for another request.
    let p = OpenMlsRustCrypto::default();
    let other = RequestsKey::generate(p.crypto(), p.rand()).unwrap();
    assert!(open_intro(&other, p.crypto(), &TEAM, 1, &request).is_err());
    let mut moved = request.clone();
    moved.request = [9; 16];
    assert!(open_intro(&acme.requests, p.crypto(), &TEAM, 1, &moved).is_err());
}

#[test]
fn a_request_without_the_code_or_changed_on_the_way_is_refused_before_anything_is_read() {
    let mut acme = acme();
    let keys = code().keys();
    let request = newcomer(2)
        .request_by_code(&keys, &acme.card(), &malik())
        .unwrap();
    assert!(request.proves(&keys, &TEAM));

    // The server's own request: a whole, well-formed one, under another code than the team's.
    let without = newcomer(3)
        .request_by_code(
            &TeamCode::from_bytes([3; 10]).keys(),
            &acme.card(),
            &malik(),
        )
        .unwrap();
    // The server's KeyPackage put in the newcomer's place, then its presentation.
    let mut key_package = request.clone();
    key_package.key_package = without.key_package.clone();
    let mut intro = request.clone();
    intro.intro = without.intro.clone();
    let mut id = request.clone();
    id.request = [9; 16];
    let mut generation = request.clone();
    generation.generation = 2;
    let mut mac = request.clone();
    mac.mac[0] ^= 1;
    for (what, forged) in [
        ("without the code", &without),
        ("KeyPackage", &key_package),
        ("presentation", &intro),
        ("id", &id),
        ("generation", &generation),
        ("MAC", &mac),
    ] {
        assert!(!forged.proves(&keys, &TEAM), "{what}");
        assert!(
            matches!(
                acme.admin.check_code_request(forged, &keys, &TEAM),
                Err(Error::Invitation(InvitationError::BadMac))
            ),
            "{what}"
        );
        // And no gesture admits it, were it called all the same.
        assert!(
            matches!(
                acme.let_in(forged, Role::Member),
                Err(Error::Invitation(InvitationError::BadMac))
            ),
            "{what}"
        );
        assert!(acme.admin.pending().is_none());
    }
    // Nor does it prove itself to another team.
    assert!(!request.proves(&keys, &[1; 16]));
}

#[test]
fn the_six_words_differ_after_a_substitution_by_someone_who_has_the_code() {
    let acme = acme();
    let keys = code().keys();
    let mut device = newcomer(2);
    device
        .request_by_code(&keys, &acme.card(), &malik())
        .unwrap();
    let words = device.join_code().unwrap().words();
    // The code circulated: another person's request, the same name, its MAC holds.
    let other = newcomer(3)
        .request_by_code(&keys, &acme.card(), &malik())
        .unwrap();
    let seen = acme.admin.check_code_request(&other, &keys, &TEAM).unwrap();
    assert_ne!(seen.code.words(), words);
    // Each of its parts changes the words.
    let base = arrival_code(&[4; 16], b"kp", &[6; 32]);
    assert_ne!(base, arrival_code(&[5; 16], b"kp", &[6; 32]));
    assert_ne!(base, arrival_code(&[4; 16], b"kq", &[6; 32]));
    assert_ne!(base, arrival_code(&[4; 16], b"kp", &[7; 32]));
}

#[test]
fn a_welcome_of_another_team_than_the_cards_is_refused() {
    let mut acme = acme();
    let mut evil = self::acme();
    let keys = code().keys();
    let mut device = newcomer(2);
    let request = device
        .request_by_code(&keys, &acme.card(), &malik())
        .unwrap();
    // Another team (whose administrator has the code): its Welcome opens, but it is not the card's team.
    let welcome = evil.let_in(&request, Role::Member).unwrap();
    assert!(matches!(
        device.accept_welcome(&welcome),
        Err(Error::Invitation(InvitationError::WrongTeam))
    ));
    assert!(device.epoch().is_err(), "it entered nothing");
    // The right team, by someone who does not have the code: the confirmation does not hold.
    let mut device = newcomer(3);
    let request = device
        .request_by_code(&keys, &acme.card(), &malik())
        .unwrap();
    let mut welcome = acme.let_in(&request, Role::Member).unwrap();
    welcome.confirmation[0] ^= 1;
    assert!(matches!(
        device.accept_welcome(&welcome),
        Err(Error::Invitation(InvitationError::BadConfirmation))
    ));
    assert!(device.epoch().is_err());
}

/// A presentation says which request and which KeyPackage it goes with: put with others, it is refused although whoever
/// has the code makes a MAC that holds.
#[test]
fn a_presentation_put_with_another_request_or_another_key_is_refused() {
    let acme = acme();
    let keys = code().keys();
    let crypto = acme.admin.crypto();
    let asks = |n: u8| {
        newcomer(n)
            .request_by_code(&keys, &acme.card(), &malik())
            .unwrap()
    };
    let (malik_s, other) = (asks(2), asks(3));
    let opens = |request: [u8; 16], key_package: &[u8], intro: &[u8]| {
        let made = CodeRequest::made(
            &keys,
            &TEAM,
            1,
            request,
            key_package.to_vec(),
            intro.to_vec(),
        );
        assert!(made.proves(&keys, &TEAM), "its MAC holds");
        open_intro(&acme.requests, crypto, &TEAM, 1, &made)
    };
    let intro = &malik_s.intro;
    assert_eq!(
        opens(malik_s.request, &malik_s.key_package, intro).unwrap(),
        malik()
    );
    // With another key, under the same id: it opens, and says it is not this key's.
    assert!(matches!(
        opens(malik_s.request, &other.key_package, intro),
        Err(Error::OtherRequest)
    ));
    // In another request: it does not even open.
    for key_package in [&malik_s.key_package, &other.key_package] {
        assert!(opens(other.request, key_package, intro).is_err());
    }
    // One of before, that says nothing of what it goes with: not read.
    let bare = serde_json::to_vec(&malik()).unwrap();
    let public = acme.requests.public();
    let sealed = RequestsKey::seal_intro(crypto, &public, &TEAM, 1, &other.request, &bare).unwrap();
    let sealed = [sealed.kem_output, sealed.ciphertext].concat();
    assert!(matches!(
        opens(other.request, &other.key_package, &sealed),
        Err(Error::Encoding(_))
    ));
}

#[test]
fn a_waiting_request_survives_a_restart_and_a_lost_epoch() {
    let mut acme = acme();
    let keys = code().keys();
    let mut device = newcomer(2);
    let request = device
        .request_by_code(&keys, &acme.card(), &malik())
        .unwrap();
    let saved = serde_json::to_string(&device.saved_state()).unwrap();
    let state: SavedState = serde_json::from_str(&saved).unwrap();
    assert_eq!(state.arriving.as_ref().unwrap().request, request.request);
    assert!(
        !format!("{:?}", state.arriving).contains(&hex::encode(*keys.request)),
        "the request key is in no log"
    );
    // A device of before this version has no such field.
    let old: SavedState = serde_json::from_str(
        r#"{"group_id":null,"invitations":[],"joining":null,"removed":false,"pending":null}"#,
    )
    .unwrap();
    assert!(old.arriving.is_none());

    // The entry loses its epoch: nothing is admitted, and the same gesture goes again.
    let change = Change::AdmitByCode(CodeAdmission {
        request: request.clone(),
        team: TEAM,
        role: Role::Member,
        secret: RequestSecret(*keys.request),
    });
    acme.admin.stage(&change).unwrap();
    acme.admin.abandon_pending().unwrap();
    assert!(!acme.admin.is_done(&change).unwrap());
    let welcome = acme.let_in(&request, Role::Admin).unwrap();
    device.accept_welcome(&welcome).unwrap();
    assert!(device.is_admin().unwrap());
    // A third device reads the same commits.
    assert_eq!(acme.commits.len(), 1);
    let _ = Processed::Removed;
}

#[test]
fn a_stranger_s_text_obeys_nothing() {
    let intro = Intro {
        name: "  Malik\u{202e}\n\u{7}Benali  ".into(),
        message: "un\r\ndeux\u{0}".into(),
    }
    .cleaned();
    assert_eq!(intro.name, "MalikBenali");
    assert_eq!(intro.message, "un\ndeux");
    let long = Intro {
        name: "é".repeat(200),
        message: "é".repeat(2000),
    }
    .cleaned();
    assert_eq!(long.name.chars().count(), MAX_INTRO_NAME);
    assert_eq!(long.message.chars().count(), MAX_INTRO_MESSAGE);
}

#[test]
fn only_an_administrator_lets_in_by_the_code() {
    let mut acme = acme();
    let keys = code().keys();
    let mut member = newcomer(2);
    let request = member
        .request_by_code(&keys, &acme.card(), &malik())
        .unwrap();
    let welcome = acme.let_in(&request, Role::Member).unwrap();
    member.accept_welcome(&welcome).unwrap();
    let request = newcomer(3)
        .request_by_code(&keys, &acme.card(), &malik())
        .unwrap();
    let change = Change::AdmitByCode(CodeAdmission {
        request,
        team: TEAM,
        role: Role::Member,
        secret: RequestSecret(*keys.request),
    });
    assert!(matches!(member.stage(&change), Err(Error::NotAdmin)));
}
