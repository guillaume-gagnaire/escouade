//! The administrators' chain (ESC-907, `docs/TEAM-MULTI.md` §7.6): a newcomer enters only a group whose card and
//! Welcome go back to the founder's key, each case of the table of §7.6; and no commit changes the administrators
//! without the signature that says so.

use openmls_rust_crypto::OpenMlsRustCrypto;
use openmls_traits::signatures::Signer as _;
use openmls_traits::OpenMlsProvider;

use crate::adminchain::{AdminChain, Holder, Link, LinkKind};
use crate::device::{Change, Publication};
use crate::invite::WelcomeDelivery;
use crate::policy::CommitScope;
use crate::relay::Relay;
use crate::teamcode::{CARD_AHEAD, CARD_LIFE};
use crate::tests::{join, member, new_team, outsider_key_package, publish, raw_commit, sync};
use crate::*;

const NOW: u64 = 1_800_000_000;
const TEAM: [u8; 16] = [0x7e; 16];

/// A fictive code, for the tests only.
fn keys() -> CodeKeys {
    TeamCode::parse("K7Q4-M2XZ-8PRT-W9HB").unwrap().keys()
}

fn card_at(author: &TeamDevice, origin: Origin, made_at: u64) -> TeamCard {
    let requests = RequestsKey::from_seed(OpenMlsRustCrypto::default().crypto(), [7; 32]).unwrap();
    TeamCard {
        team: TEAM,
        name: "Acme".into(),
        group_id: author.group_id().unwrap(),
        fingerprint: author.fingerprint().unwrap().0,
        origin,
        admins: Vec::new(),
        requests_key: requests.public(),
        requests_epoch: 1,
        generation: 1,
        role: Arrival::Member,
        expires: None,
        verify_arrivals: false,
        server_cert: None,
        made_at,
    }
}

/// The card `author`'s device makes, as the newcomer opens it.
fn card_by(author: &TeamDevice) -> OpenedCard {
    let card = card_at(author, author.card_origin().unwrap(), NOW);
    let sealed = author.seal_card(&card, &keys()).unwrap();
    TeamCard::open(&sealed, &keys(), &TEAM).expect("an administrator's card opens")
}

/// A newcomer who read `card` and asked.
fn asks(n: u8, card: &OpenedCard) -> (TeamDevice, CodeRequest) {
    let mut device = TeamDevice::new(member(n)).unwrap();
    let request = device
        .request_by_code(&keys(), card, &Intro::default())
        .unwrap();
    (device, request)
}

/// What an administrator's device gives the server when it lets a request in.
fn lets_in(
    admin: &mut TeamDevice,
    request: &CodeRequest,
    role: Role,
) -> (Publication, WelcomeDelivery) {
    let change = Change::AdmitByCode(CodeAdmission {
        request: request.clone(),
        team: TEAM,
        role,
        secret: RequestSecret(*keys().request),
    });
    let staged = admin.stage(&change).unwrap();
    let (_, welcome) = staged.welcome.unwrap();
    let confirmed = admin.confirm_pending().unwrap();
    let commit = Publication {
        commit: staged.commit,
        ..confirmed
    };
    (commit, welcome)
}

/// A newcomer reads `card`, and `admin` lets them in: whether they enter.
fn enters(
    relay: &mut Relay,
    admin: &mut TeamDevice,
    n: u8,
    card: &OpenedCard,
) -> Result<TeamDevice, Error> {
    let (mut device, request) = asks(n, card);
    let (commit, welcome) = lets_in(admin, &request, Role::Member);
    publish(relay, commit);
    let entered = device.accept_welcome(&welcome);
    if entered.is_err() {
        assert!(device.epoch().is_err(), "nothing of the group stays");
    }
    entered.map(|()| device)
}

fn refused<T>(entered: Result<T, Error>) -> Error {
    entered.err().expect("refused")
}

/// How many signatures lead from the founder to this device.
fn lineage(device: &TeamDevice) -> usize {
    device.card_origin().unwrap().lineage.len()
}

fn chain(device: &TeamDevice) -> AdminChain {
    device.roster().unwrap().chain.unwrap()
}

/// The last thing the chain says, on whom.
fn last(device: &TeamDevice) -> (LinkKind, MemberId) {
    let chain = chain(device);
    let link = chain.links().last().unwrap();
    (link.kind, link.member)
}

fn admin(relay: &mut Relay, by: &mut TeamDevice, n: u8) -> TeamDevice {
    join(relay, by, Purpose::NewMember(Role::Admin), member(n))
}

fn own(relay: &mut Relay, by: &mut TeamDevice, n: u8) -> TeamDevice {
    join(relay, by, Purpose::OwnDevice(member(n)), member(n))
}

// === The cases of §7.6 ===

#[test]
fn the_founder_lets_in_with_nothing_to_show_but_their_key() {
    let (mut relay, mut alice, _) = new_team(None);
    assert_eq!(lineage(&alice), 0);
    assert_eq!(
        last(&alice).0,
        LinkKind::Recovery,
        "the recovery key, at once"
    );
    let card = card_by(&alice);
    assert_eq!(card.author, alice.roster().unwrap().genesis.owner_key);
    let malik = enters(&mut relay, &mut alice, 2, &card).unwrap();
    assert_eq!(malik.roster().unwrap(), alice.roster().unwrap());
    // The print of the founder: the same from every administrator, another for another team.
    let bob = admin(&mut relay, &mut alice, 3);
    assert_eq!(card_by(&bob).founder_print(), card.founder_print());
    let (_, other, _) = new_team(None);
    assert_ne!(card_by(&other).founder_print(), card.founder_print());
}

#[test]
fn an_administrator_named_by_an_administrator_lets_in() {
    let (mut relay, mut alice, _) = new_team(None);
    let mut bob = admin(&mut relay, &mut alice, 2);
    let mut carol = admin(&mut relay, &mut bob, 3);
    assert_eq!((lineage(&bob), lineage(&carol)), (1, 2));
    let card = card_by(&carol);
    enters(&mut relay, &mut carol, 4, &card).unwrap();
    // The card of one, the Welcome of another: both in place.
    sync(&relay, &mut [&mut bob]);
    enters(&mut relay, &mut bob, 5, &card).unwrap();
}

#[test]
fn an_administrator_who_came_by_the_code_lets_in() {
    let (mut relay, mut alice, _) = new_team(None);
    let (mut bob, request) = asks(2, &card_by(&alice));
    let (commit, welcome) = lets_in(&mut alice, &request, Role::Admin);
    publish(&mut relay, commit);
    bob.accept_welcome(&welcome).unwrap();
    assert_eq!(lineage(&bob), 1);
    let card = card_by(&bob);
    enters(&mut relay, &mut bob, 3, &card).unwrap();
}

#[test]
fn the_founder_gone_the_team_goes_on_and_their_card_no_longer_counts() {
    let (mut relay, mut alice, _) = new_team(None);
    let mut bob = admin(&mut relay, &mut alice, 2);
    let theirs = card_by(&alice);
    publish(&mut relay, bob.remove_member(member(1)).unwrap());
    assert_eq!(last(&bob), (LinkKind::End, member(1)));
    let card = card_by(&bob);
    let mut carol = enters(&mut relay, &mut bob, 3, &card).unwrap();
    // Read before they left: their key is still the root, and an administrator's no more.
    let why = refused(enters(&mut relay, &mut bob, 4, &theirs));
    assert!(matches!(why, Error::CardAuthor), "{why}");
    // Who is named next goes back to the founder through the one who stayed.
    publish(&mut relay, bob.set_role(member(3), Role::Admin).unwrap());
    sync(&relay, &mut [&mut carol]);
    assert_eq!(lineage(&carol), 2);
    let card = card_by(&carol);
    enters(&mut relay, &mut carol, 5, &card).unwrap();
}

#[test]
fn the_founder_on_a_new_device_lets_in_and_the_old_one_no_more() {
    let (mut relay, mut laptop, _) = new_team(None);
    let mut desk = own(&mut relay, &mut laptop, 1);
    assert_eq!(lineage(&desk), 1);
    let old = card_by(&laptop);
    let gone = desk.remove_device(laptop.identity().device).unwrap();
    publish(&mut relay, gone);
    assert_eq!(last(&desk).0, LinkKind::End);
    let card = card_by(&desk);
    enters(&mut relay, &mut desk, 2, &card).unwrap();
    let why = refused(enters(&mut relay, &mut desk, 3, &old));
    assert!(matches!(why, Error::CardAuthor), "{why}");
}

#[test]
fn the_card_of_an_administrator_made_a_member_or_removed_is_refused() {
    for what in ["made a member", "removed"] {
        let (mut relay, mut alice, _) = new_team(None);
        let mut bob = admin(&mut relay, &mut alice, 2);
        let mut carol = admin(&mut relay, &mut bob, 3);
        sync(&relay, &mut [&mut alice]);
        let card = card_by(&bob);
        let ends = if what == "removed" {
            alice.remove_member(member(2))
        } else {
            alice.set_role(member(2), Role::Member)
        };
        publish(&mut relay, ends.unwrap());
        assert_eq!(last(&alice), (LinkKind::End, member(2)), "{what}");

        // Their card, read before: the group says they are no longer an administrator.
        let why = refused(enters(&mut relay, &mut alice, 4, &card));
        assert!(matches!(why, Error::CardAuthor), "{what}: {why}");
        // Read again during the wait, made by an administrator in place: in.
        let (mut dan, request) = asks(5, &card);
        assert!(dan.hear_card(&card_by(&alice)), "{what}");
        let (commit, welcome) = lets_in(&mut alice, &request, Role::Member);
        publish(&mut relay, commit);
        dan.accept_welcome(&welcome).unwrap();
        // Whom they had named stays an administrator, and lets in.
        sync(&relay, &mut [&mut carol]);
        assert_eq!(lineage(&carol), 2, "{what}");
        let card = card_by(&carol);
        enters(&mut relay, &mut carol, 6, &card).unwrap();
    }
}

/// What a key signs after its end names nobody.
#[test]
fn a_link_signed_by_a_key_no_longer_in_place_is_refused() {
    let (mut relay, mut alice, _) = new_team(None);
    let mut bob = admin(&mut relay, &mut alice, 2);
    publish(&mut relay, alice.set_role(member(2), Role::Member).unwrap());
    sync(&relay, &mut [&mut bob]);
    assert!(matches!(bob.card_origin(), Err(Error::NotAdmin)));
    let team = alice.fingerprint().unwrap();
    let genesis = alice.roster().unwrap().genesis;
    let named_by = |signer: &TeamDevice, epoch: u64| {
        let mut chain = chain(&alice);
        let by = signer.signature_key().try_into().unwrap();
        let link = (LinkKind::Device, member(9), [9; 32]);
        chain
            .push(&team, link, epoch, by, |b| {
                Ok(signer.signer.sign(b).unwrap())
            })
            .unwrap();
        chain.in_place(&team, &genesis, 0)
    };
    assert_eq!(
        named_by(&alice, 2).unwrap().get(&[9; 32]),
        Some(&Holder::Device(member(9)))
    );
    assert!(matches!(named_by(&bob, 2), Err(Error::Unrooted)));
    // Nor does a link go back in time.
    assert!(matches!(named_by(&alice, 0), Err(Error::Unrooted)));
}

#[test]
fn an_administrator_named_again_lets_in_again() {
    let (mut relay, mut alice, _) = new_team(None);
    let mut bob = admin(&mut relay, &mut alice, 2);
    publish(&mut relay, alice.set_role(member(2), Role::Member).unwrap());
    publish(&mut relay, alice.set_role(member(2), Role::Admin).unwrap());
    sync(&relay, &mut [&mut bob]);
    assert_eq!(lineage(&bob), 1);
    let card = card_by(&bob);
    enters(&mut relay, &mut bob, 3, &card).unwrap();
    // One who leaves the role by their own gesture signs their own end.
    publish(&mut relay, bob.set_role(member(2), Role::Member).unwrap());
    assert_eq!(last(&bob), (LinkKind::End, member(2)));
    sync(&relay, &mut [&mut alice]);
    let card = card_by(&alice);
    enters(&mut relay, &mut alice, 4, &card).unwrap();
}

#[test]
fn each_device_of_an_administrator_has_its_own_signature() {
    let (mut relay, mut alice, _) = new_team(None);
    let mut bob = join(
        &mut relay,
        &mut alice,
        Purpose::NewMember(Role::Member),
        member(2),
    );
    let mut bob2 = own(&mut relay, &mut bob, 2);
    sync(&relay, &mut [&mut alice]);
    let before = chain(&alice).links().len();
    // A member of two devices made an administrator: two signatures, in the same commit.
    publish(&mut relay, alice.set_role(member(2), Role::Admin).unwrap());
    sync(&relay, &mut [&mut bob, &mut bob2]);
    assert_eq!(chain(&bob2).links().len(), before + 2);
    // An administrator adds a third one: signed by the one that adds it.
    let mut bob3 = own(&mut relay, &mut bob2, 2);
    sync(&relay, &mut [&mut bob]);
    assert_eq!((lineage(&bob), lineage(&bob3)), (1, 2));
    // One of them revoked: its card is refused, the others' hold.
    let lost = card_by(&bob);
    let gone = bob3.remove_device(bob.identity().device).unwrap();
    publish(&mut relay, gone);
    let card = card_by(&bob3);
    enters(&mut relay, &mut bob3, 4, &card).unwrap();
    let why = refused(enters(&mut relay, &mut bob3, 5, &lost));
    assert!(matches!(why, Error::CardAuthor), "{why}");
}

#[test]
fn a_leaf_turned_keeps_its_signature() {
    let (mut relay, mut alice, _) = new_team(None);
    let mut bob = admin(&mut relay, &mut alice, 2);
    let (before, card) = (chain(&bob), card_by(&bob));
    for _ in 0..3 {
        publish(&mut relay, bob.rotate().unwrap());
    }
    assert_eq!(chain(&bob), before);
    enters(&mut relay, &mut bob, 3, &card).unwrap();
}

#[test]
fn the_team_recovered_by_the_24_words_lets_in() {
    let (mut relay, mut alice, recovery) = new_team(None);
    let mut bob = join(
        &mut relay,
        &mut alice,
        Purpose::NewMember(Role::Member),
        member(2),
    );
    let lost = card_by(&alice);
    let group_id = alice.group_id().unwrap();
    let six = alice.fingerprint().unwrap().words().join(" ");
    let (mut rescue, publication) = TeamDevice::recover(
        &recovery.words().join(" "),
        &six,
        relay.latest_recovery().unwrap(),
        &group_id,
    )
    .unwrap();
    publish(&mut relay, publication);
    // The recovery leaf itself lets in: the founder named its key when the team was made.
    assert_eq!(lineage(&rescue), 1);
    let card = card_by(&rescue);
    enters(&mut relay, &mut rescue, 3, &card).unwrap();
    // Then the new device, named by it, puts a new recovery key in the old one's place.
    let mut again = admin(&mut relay, &mut rescue, 8);
    let renewed = RecoveryKey::generate(OpenMlsRustCrypto::default().rand()).unwrap();
    publish(&mut relay, again.replace_recovery(&renewed).unwrap());
    publish(&mut relay, again.remove_member(member(1)).unwrap());
    sync(&relay, &mut [&mut bob]);
    assert_eq!(bob.roster().unwrap(), again.roster().unwrap());
    assert_eq!(lineage(&again), 2);
    let card = card_by(&again);
    enters(&mut relay, &mut again, 4, &card).unwrap();
    // The device that was lost is an administrator's no more, nor is the old recovery key.
    let why = refused(enters(&mut relay, &mut again, 5, &lost));
    assert!(matches!(why, Error::CardAuthor), "{why}");
    let genesis = again.roster().unwrap().genesis;
    let keys = chain(&again)
        .in_place(&again.fingerprint().unwrap(), &genesis, 0)
        .unwrap();
    let held: Vec<_> = keys.values().copied().collect();
    assert_eq!(held.len(), 2);
    assert!(held.contains(&Holder::Recovery) && held.contains(&Holder::Device(member(8))));
}

#[test]
fn an_old_card_is_refused() {
    let (_, alice, _) = new_team(None);
    let card = card_by(&alice).card;
    for now in [NOW, NOW + CARD_LIFE - 1, NOW - CARD_AHEAD] {
        card.check_date(now).unwrap();
    }
    for now in [NOW + CARD_LIFE, NOW - CARD_AHEAD - 1] {
        assert!(matches!(card.check_date(now), Err(Error::StaleCard)));
    }
}

#[test]
fn a_card_read_again_never_goes_back() {
    let (mut relay, mut alice, _) = new_team(None);
    let bob = admin(&mut relay, &mut alice, 2);
    let of = |by: &TeamDevice, made_at: u64, generation: u32| {
        let mut card = card_at(by, by.card_origin().unwrap(), made_at);
        card.generation = generation;
        let sealed = by.seal_card(&card, &keys()).unwrap();
        TeamCard::open(&sealed, &keys(), &TEAM).unwrap()
    };
    let (mut malik, request) = asks(3, &of(&alice, NOW, 2));
    // Older, of a generation before, of another team: they say nothing.
    assert!(!malik.hear_card(&of(&bob, NOW - 1, 2)));
    assert!(!malik.hear_card(&of(&bob, NOW + 1, 1)));
    let (_, other, _) = new_team(None);
    assert!(!malik.hear_card(&of(&other, NOW + 1, 2)));
    assert!(malik.hear_card(&of(&bob, NOW + 1, 2)));
    // A longer chain is a later card, whatever the clock of who made it.
    let stale = of(&bob, NOW + 5, 2);
    publish(&mut relay, alice.set_role(member(2), Role::Member).unwrap());
    assert!(malik.hear_card(&of(&alice, NOW - 3600, 2)));
    assert!(!malik.hear_card(&stale));
    let (commit, welcome) = lets_in(&mut alice, &request, Role::Member);
    publish(&mut relay, commit);
    malik.accept_welcome(&welcome).unwrap();
}

// === What does not go back to the founder ===

/// A card signed by a key no administrator named does not open: nothing is asked.
#[test]
fn a_card_that_does_not_go_back_to_the_founder_does_not_open() {
    let (mut relay, mut alice, _) = new_team(None);
    let bob = admin(&mut relay, &mut alice, 2);
    let stranger = TeamDevice::new(member(6)).unwrap();
    let opens = |card: &TeamCard, author: &TeamDevice| {
        let sealed = card
            .seal_random(
                OpenMlsRustCrypto::default().rand(),
                &keys(),
                author.signature_key(),
                |b| Ok(author.signer.sign(b).unwrap()),
            )
            .unwrap();
        TeamCard::open(&sealed, &keys(), &TEAM)
    };
    let good = bob.card_origin().unwrap();
    opens(&card_at(&bob, good.clone(), NOW), &bob).unwrap();
    // Signed by anyone else, whatever lineage it shows.
    for origin in [good.clone(), alice.card_origin().unwrap()] {
        let card = card_at(&bob, origin, NOW);
        assert!(matches!(opens(&card, &stranger), Err(Error::Unrooted)));
    }
    // By an administrator, with a lineage cut short, changed, or taken from another place of the chain; with another
    // founder; with none.
    let mut cut = good.clone();
    cut.lineage.clear();
    let mut changed = good.clone();
    changed.lineage[0].link.member = member(6);
    let mut moved = good.clone();
    moved.lineage[0].before = [0; 32];
    let mut founder = good.clone();
    founder.genesis.owner_key = stranger.signature_key();
    for origin in [cut, changed, moved, founder, Origin::default()] {
        let card = card_at(&bob, origin, NOW);
        assert!(matches!(opens(&card, &bob), Err(Error::Unrooted)));
    }
    // Of another group.
    let mut card = card_at(&bob, good, NOW);
    card.group_id[0] ^= 1;
    assert!(matches!(opens(&card, &bob), Err(Error::Unrooted)));
}

/// A Welcome to the group of `device`, whatever its rules say.
fn welcome_by(device: &mut TeamDevice, request: &CodeRequest) -> WelcomeDelivery {
    use crate::device::{decode, encode};
    use openmls::prelude::{MlsMessageBodyIn, ProtocolVersion};
    let package = match decode(&request.key_package).unwrap().extract() {
        MlsMessageBodyIn::KeyPackage(kp) => kp
            .validate(device.crypto(), ProtocolVersion::Mls10)
            .unwrap(),
        _ => unreachable!(),
    };
    let (provider, signer, group) = device.mls();
    let (_, welcome, _) = group.add_members(provider, signer, &[package]).unwrap();
    group.merge_pending_commit(provider).unwrap();
    WelcomeDelivery {
        welcome: encode(&welcome).unwrap(),
        confirmation: crate::invite::welcome_confirmation(
            &keys().request,
            group.group_id().as_slice(),
            group.epoch().as_u64(),
            group.epoch_authenticator().as_slice(),
        ),
    }
}

/// The card is the team's own, the Welcome is not one of its administrators': the newcomer enters nothing.
#[test]
fn a_welcome_that_no_administrator_of_the_chain_signed_is_refused() {
    let (mut relay, mut alice, _) = new_team(None);
    let mut bob = admin(&mut relay, &mut alice, 2);
    let card = card_by(&bob);
    let group_id = alice.group_id().unwrap();
    let theirs = alice.roster().unwrap();
    let mut without = theirs.clone();
    without.chain = None;
    let mut empty = theirs.clone();
    empty.chain = Some(AdminChain::default());
    for (what, roster) in [
        ("no chain", without),
        ("an empty chain", empty),
        ("the team's own chain", theirs),
    ] {
        for role in [Role::Admin, Role::Member] {
            let mut roster = roster.clone();
            roster.members.insert(member(6), role);
            let mut other = TeamDevice::new(member(6)).unwrap();
            other.begin_group(&group_id, &roster).unwrap();
            let (mut malik, request) = asks(3, &card);
            let welcome = welcome_by(&mut other, &request);
            let why = refused(malik.accept_welcome(&welcome));
            assert!(matches!(why, Error::Unrooted), "{what}: {why}");
            assert!(malik.epoch().is_err(), "{what}");
        }
    }
    // In the team's own group, a member who is no administrator: the same.
    let mut carol = join(
        &mut relay,
        &mut bob,
        Purpose::NewMember(Role::Member),
        member(5),
    );
    let (mut malik, request) = asks(3, &card);
    let welcome = welcome_by(&mut carol, &request);
    assert!(matches!(
        malik.accept_welcome(&welcome),
        Err(Error::Unrooted)
    ));
    // Let in by an administrator of the team: in.
    enters(&mut relay, &mut bob, 4, &card).unwrap();
}

/// The chain of the group entered goes on from the card's: one that parted from it is refused, good as it is in itself.
#[test]
fn a_group_whose_chain_parted_from_the_card_s_is_refused() {
    let (mut relay, mut alice, _) = new_team(None);
    let mut bob = admin(&mut relay, &mut alice, 2);
    // Two administrators name someone for the same epoch: the card read is of one, the group of the other.
    let mut elsewhere = relay.clone();
    admin(&mut elsewhere, &mut bob, 7);
    let card = card_by(&bob);
    admin(&mut relay, &mut alice, 8);
    let why = refused(enters(&mut relay, &mut alice, 3, &card));
    assert!(matches!(why, Error::Unrooted), "{why}");
}

#[test]
fn the_links_of_a_chain_neither_move_nor_change_teams() {
    let (mut relay, mut alice, _) = new_team(None);
    admin(&mut relay, &mut alice, 2);
    admin(&mut relay, &mut alice, 3);
    let team = alice.fingerprint().unwrap();
    let genesis = alice.roster().unwrap().genesis;
    let links: Vec<Link> = chain(&alice).links().to_vec();
    let replay = |links: &[Link], team: &TeamFingerprint| {
        let text = serde_json::to_string(links).unwrap();
        let chain: AdminChain = serde_json::from_str(&text).unwrap();
        chain.in_place(team, &genesis, 0)
    };
    assert_eq!(replay(&links, &team).unwrap().len(), 4);
    let mut swapped = links.clone();
    swapped.swap(1, 2);
    let mut without = links.clone();
    without.remove(1);
    let mut twice = links.clone();
    twice.push(links[2].clone());
    let mut signature = links.clone();
    signature[1].signature[0] ^= 1;
    let mut key = links.clone();
    key[1].key[0] ^= 1;
    for (what, changed) in [
        ("swapped", swapped),
        ("one taken out", without),
        ("one twice", twice),
        ("a signature changed", signature),
        ("a key changed", key),
    ] {
        let replayed = replay(&changed, &team);
        assert!(matches!(replayed, Err(Error::Unrooted)), "{what}");
    }
    let elsewhere = replay(&links, &TeamFingerprint([1; 32]));
    assert!(matches!(elsewhere, Err(Error::Unrooted)));
}

/// Every member refuses a commit that changes the administrators without signing it, or signs what it does not do.
#[test]
fn a_commit_that_does_not_sign_its_administrators_is_refused() {
    let (mut relay, mut alice, _) = new_team(None);
    let mut bob = admin(&mut relay, &mut alice, 2);
    let mut carol = join(
        &mut relay,
        &mut alice,
        Purpose::NewMember(Role::Member),
        member(3),
    );
    sync(&relay, &mut [&mut bob]);
    let roster = alice.roster().unwrap();
    let team = alice.fingerprint().unwrap();
    let epoch = alice.epoch().unwrap();
    // `roster` with a link more, signed by `by`.
    let signed = |roster: &Roster, by: &TeamDevice, link, epoch| {
        let mut roster = roster.clone();
        let key = by.signature_key().try_into().unwrap();
        let chain = roster.chain.as_mut().unwrap();
        chain
            .push(&team, link, epoch, key, |b| Ok(by.signer.sign(b).unwrap()))
            .unwrap();
        roster
    };
    let mut named = roster.clone();
    named.members.insert(member(3), Role::Admin);
    let mut ended = roster.clone();
    ended.members.insert(member(2), Role::Member);
    let mut none = roster.clone();
    none.chain = None;
    let mut shorter = roster.clone();
    shorter.chain = Some(AdminChain::default());
    let carols: [u8; 32] = carol.signature_key().try_into().unwrap();
    let carols = (LinkKind::Device, member(3), carols);
    let nobodys = (LinkKind::Device, member(9), [9; 32]);
    for (what, roster) in [
        ("ended without a signature", ended),
        ("the chain taken away", none),
        ("the chain begun again", shorter),
        ("a key of nobody's", signed(&roster, &alice, nobodys, epoch)),
        (
            "named, signed by another than who commits",
            signed(&named, &bob, carols, epoch),
        ),
        (
            "named, signed for another epoch",
            signed(&named, &alice, carols, epoch + 1),
        ),
        ("named without a signature", named),
    ] {
        let commit = raw_commit(&mut alice, Vec::new(), Some(roster), CommitScope::Admin);
        for device in [&mut bob, &mut carol] {
            let why = refused(device.process_commit(&commit));
            assert!(matches!(why, Error::Policy(_)), "{what}: {why}");
        }
    }
    // An administrator's new device, added without its signature.
    let added = vec![outsider_key_package(member(1))];
    let commit = raw_commit(&mut alice, added, None, CommitScope::Admin);
    let why = refused(carol.process_commit(&commit));
    assert!(matches!(why, Error::Policy(_)), "{why}");
    // The change the device makes itself is signed, and taken.
    publish(&mut relay, alice.set_role(member(3), Role::Admin).unwrap());
    sync(&relay, &mut [&mut bob, &mut carol]);
    assert!(carol.is_admin().unwrap());
}

// === A team made before ===

#[test]
fn a_team_made_before_its_administrators_were_signed_goes_on_without_the_code() {
    let (mut relay, mut alice, _) = new_team(None);
    let mut roster = alice.roster().unwrap();
    roster.chain = None;
    alice.begin_group(&[4; 32], &roster).unwrap();
    // Its roster is written as it was: no word of a chain.
    let text = serde_json::to_string(&roster).unwrap();
    assert!(!text.contains("chain"));
    assert_eq!(serde_json::from_str::<Roster>(&text).unwrap(), roster);
    // Its members come by their links, change roles and go as before.
    let mut bob = admin(&mut relay, &mut alice, 2);
    publish(&mut relay, bob.set_role(member(1), Role::Member).unwrap());
    sync(&relay, &mut [&mut alice]);
    publish(&mut relay, bob.remove_member(member(1)).unwrap());
    assert!(bob.roster().unwrap().chain.is_none());
    // No card: the code is for a team made since.
    assert!(matches!(bob.card_origin(), Err(Error::NoChain)));
}
