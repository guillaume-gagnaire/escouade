//! The properties of the mock-up, each against a server that lies (`relay.rs`, its fields public).

use openmls::prelude::tls_codec::Serialize as _;
use openmls::prelude::{
    CredentialWithKey, KeyPackage, LeafNodeParameters, MlsGroup, MlsGroupJoinConfig,
    MlsMessageBodyIn, MlsMessageOut, ProtocolVersion, MIXED_CIPHERTEXT_WIRE_FORMAT_POLICY,
};
use openmls_basic_credential::SignatureKeyPair;
use openmls_rust_crypto::OpenMlsRustCrypto;
use openmls_traits::OpenMlsProvider;

use crate::device::{capabilities, decode, encode};
use crate::invite::{join_mac, InviteLink, JoinRequest, WelcomeDelivery, DEFAULT_LIFETIME};
use crate::keys::EpochRecord;
use crate::keys::{aead_open, expand, project_key};
use crate::recovery::{EscrowWrap, RecoveryWrap};
use crate::relay::Relay;
use crate::roster::{Role, TeamFingerprint};
use crate::*;

const NOW: u64 = 1_800_000_000;
const SERVER: &str = "team.example.org";

pub(crate) fn member(n: u8) -> MemberId {
    MemberId([n; 16])
}

fn project(n: u8) -> ProjectId {
    ProjectId([n; 16])
}

fn object(n: u8) -> ObjectId {
    ObjectId([n; 16])
}

pub(crate) fn publish(relay: &mut Relay, publication: Publication) {
    relay.publish(publication).expect("the server takes it");
}

/// The six words the invitee's screen shows (SR2-08): what the person who invites confirms.
fn said(invitee: &TeamDevice) -> String {
    invitee
        .join_code()
        .expect("a request was made")
        .words()
        .join(" ")
}

/// The six words of a request as any reader computes them.
fn code_of(request: &JoinRequest) -> String {
    AdmissionCode::of_request(request).words().join(" ")
}

/// The owner creates the team.
pub(crate) fn new_team(escrow: Option<EscrowTeamHalf>) -> (Relay, TeamDevice, RecoveryKey) {
    let mut relay = Relay::default();
    let mut owner = TeamDevice::new(member(1)).unwrap();
    let (recovery, publication) = owner.create_team(NOW, escrow).unwrap();
    publish(&mut relay, publication);
    (relay, owner, recovery)
}

/// The whole invitation, as the link travels (a URL, parsed again), the admin online.
pub(crate) fn join(
    relay: &mut Relay,
    admin: &mut TeamDevice,
    purpose: Purpose,
    who: MemberId,
) -> TeamDevice {
    let link = admin
        .invite(purpose, NOW, DEFAULT_LIFETIME, SERVER)
        .unwrap();
    let link = InviteLink::parse(&link.to_url()).unwrap();
    let mut device = TeamDevice::new(who).unwrap();
    let request = device.request_join(&link).unwrap();
    relay.join_requests.push(request.clone());
    publish(relay, admin.admit(&request, &said(&device), NOW).unwrap());
    let delivery = relay.welcomes[&link.id].clone();
    device.accept_welcome(&delivery).unwrap();
    device.read_history(|e| relay.history_link(e)).unwrap();
    device
}

pub(crate) fn sync(relay: &Relay, devices: &mut [&mut TeamDevice]) {
    for d in devices.iter_mut() {
        d.sync(&relay.commits).unwrap();
    }
}

/// A KeyPackage of a device that is not in the team (Mallory's).
pub(crate) fn outsider_key_package(who: MemberId) -> KeyPackage {
    let mut outsider = TeamDevice::new(who).unwrap();
    let link = InviteLink {
        server: SERVER.into(),
        id: [0; 16],
        secret: [0; 32],
        team: [0; 32],
        member: None,
    };
    let request = outsider.request_join(&link).unwrap();
    match decode(&request.key_package).unwrap().extract() {
        MlsMessageBodyIn::KeyPackage(kp) => kp
            .validate(
                OpenMlsRustCrypto::default().crypto(),
                ProtocolVersion::Mls10,
            )
            .unwrap(),
        _ => unreachable!(),
    }
}

#[test]
fn the_team_is_an_mls_group_of_the_chosen_suite() {
    let (relay, mut owner, recovery) = new_team(None);
    assert_eq!(owner.mls().2.ciphersuite(), CIPHERSUITE);
    assert_eq!(owner.epoch().unwrap(), 0);
    assert_eq!(owner.group_id().unwrap().len(), 32);
    let roster = owner.roster().unwrap();
    assert_eq!(roster.role(&member(1)), Some(Role::Admin));
    assert_eq!(roster.genesis.owner_key, owner.signature_key());
    assert_eq!(roster.recovery, recovery.public(owner.crypto()).unwrap());
    assert!(roster.escrow.is_none());
    assert_eq!(owner.fingerprint().unwrap().words().len(), 6);
    // The recovery key's wrap of epoch 0, no escrow wrap, no commit yet.
    assert!(relay.recovery.contains_key(&0));
    assert!(relay.escrow.is_empty());
    assert!(relay.commits.is_empty());
}

#[test]
fn an_admin_adds_and_removes_a_member() {
    let (mut relay, mut alice, _) = new_team(None);
    let mut bob = join(
        &mut relay,
        &mut alice,
        Purpose::NewMember(Role::Member),
        member(2),
    );
    assert_eq!(bob.epoch().unwrap(), 1);
    assert_eq!(bob.roster().unwrap().role(&member(2)), Some(Role::Member));
    assert_eq!(bob.fingerprint().unwrap(), alice.fingerprint().unwrap());

    let note = alice
        .seal(project(1), object(1), 1, b"ticket ESC-1")
        .unwrap();
    assert_eq!(bob.open(&note).unwrap(), b"ticket ESC-1");
    let reply = bob.seal(project(1), object(2), 1, b"spec page").unwrap();
    assert_eq!(alice.open(&reply).unwrap(), b"spec page");

    publish(&mut relay, alice.remove_member(member(2)).unwrap());
    assert_eq!(alice.epoch().unwrap(), 2);
    assert!(alice.roster().unwrap().role(&member(2)).is_none());
    assert_eq!(
        bob.process_commit(&relay.commits[1]).unwrap(),
        Processed::Removed
    );
    assert!(bob.is_removed());
}

#[test]
fn a_removed_member_reads_nothing_new() {
    let (mut relay, mut alice, _) = new_team(None);
    let mut bob = join(
        &mut relay,
        &mut alice,
        Purpose::NewMember(Role::Member),
        member(2),
    );
    let mut carol = join(
        &mut relay,
        &mut alice,
        Purpose::NewMember(Role::Member),
        member(3),
    );
    sync(&relay, &mut [&mut bob]);
    let before = alice.seal(project(1), object(1), 1, b"before").unwrap();
    assert_eq!(bob.open(&before).unwrap(), b"before");

    publish(&mut relay, alice.remove_member(member(2)).unwrap());
    sync(&relay, &mut [&mut bob, &mut carol]);
    assert!(bob.is_removed());
    publish(&mut relay, alice.rotate().unwrap());
    sync(&relay, &mut [&mut carol]);
    let after = alice.seal(project(1), object(1), 2, b"after").unwrap();
    assert_eq!(carol.open(&after).unwrap(), b"after");

    // Through the API: nothing.
    assert!(bob.open(&after).is_err());
    // With every key Bob ever held: neither the new object, nor the history links of the new epochs.
    let new_epochs: Vec<u64> = relay.history.keys().copied().filter(|e| *e > 2).collect();
    assert!(!new_epochs.is_empty());
    for epoch in bob.known_epochs() {
        let record = bob.record(epoch).unwrap();
        let key = keys::object_key(
            &project_key(&record.content_secret, &project(1)),
            &object(1),
        );
        assert!(aead_open(&key, &after.nonce, &after.header.aad(), &after.ciphertext).is_err());
        let group_id = alice.group_id().unwrap();
        for e in &new_epochs {
            let mut forged = record.clone();
            forged.epoch = *e;
            assert!(relay.history[e].open(&group_id, &forged).is_err());
        }
    }
    // And the commits after his removal are not his to process.
    assert!(bob.process_commit(&relay.commits[3]).is_err());
}

#[test]
fn a_rotation_changes_the_keys_without_encrypting_the_history_again() {
    let (mut relay, mut alice, _) = new_team(None);
    let mut bob = join(
        &mut relay,
        &mut alice,
        Purpose::NewMember(Role::Member),
        member(2),
    );
    let old = alice.seal(project(1), object(1), 1, b"v1").unwrap();
    let old_bytes = serde_json::to_vec(&old).unwrap();
    let old_epoch = alice.epoch().unwrap();

    publish(&mut relay, alice.rotate().unwrap());
    sync(&relay, &mut [&mut bob]);
    let new_epoch = alice.epoch().unwrap();
    assert_eq!(new_epoch, old_epoch + 1);
    let (r0, r1) = (
        alice.record(old_epoch).unwrap(),
        alice.record(new_epoch).unwrap(),
    );
    assert_ne!(r0.project_key(&project(1)), r1.project_key(&project(1)));
    assert_ne!(r0.head, r1.head);

    // The old object is untouched (C8-A) and still read by both.
    assert_eq!(serde_json::to_vec(&old).unwrap(), old_bytes);
    assert_eq!(bob.open(&old).unwrap(), b"v1");
    // The new one is under the new epoch: an old record does not open it.
    let new = alice.seal(project(1), object(1), 2, b"v2").unwrap();
    assert_eq!(new.header.epoch, new_epoch);
    assert_eq!(bob.open(&new).unwrap(), b"v2");
    let mut stolen = new.clone();
    stolen.header.epoch = old_epoch;
    stolen.header.head = r0.head;
    assert!(bob.open(&stolen).is_err());
}

#[test]
fn project_keys_differ_by_project_and_by_epoch() {
    let (mut relay, mut alice, _) = new_team(None);
    publish(&mut relay, alice.rotate().unwrap());
    let (r0, r1) = (
        alice.record(0).unwrap().clone(),
        alice.record(1).unwrap().clone(),
    );
    let keys = [
        r0.project_key(&project(1)),
        r0.project_key(&project(2)),
        r1.project_key(&project(1)),
        r1.project_key(&project(2)),
    ];
    for (i, a) in keys.iter().enumerate() {
        for b in &keys[i + 1..] {
            assert_ne!(a, b);
        }
    }
    // An object of a project does not open as an object of another.
    let mut moved = alice.seal(project(1), object(1), 1, b"secret").unwrap();
    moved.header.project = project(2);
    assert!(alice.open(&moved).is_err());
}

#[test]
fn a_new_device_reads_the_whole_history() {
    let (mut relay, mut alice, _) = new_team(None);
    let mut written = vec![(
        alice.seal(project(1), object(1), 1, b"epoch 0").unwrap(),
        b"epoch 0".to_vec(),
    )];
    let mut bob = join(
        &mut relay,
        &mut alice,
        Purpose::NewMember(Role::Member),
        member(2),
    );
    written.push((
        bob.seal(project(1), object(2), 1, b"epoch 1, by bob")
            .unwrap(),
        b"epoch 1, by bob".to_vec(),
    ));
    publish(&mut relay, alice.rotate().unwrap());
    sync(&relay, &mut [&mut bob]);
    written.push((
        alice.seal(project(2), object(3), 1, b"epoch 2").unwrap(),
        b"epoch 2".to_vec(),
    ));
    let mut carol = join(
        &mut relay,
        &mut alice,
        Purpose::NewMember(Role::Member),
        member(3),
    );
    sync(&relay, &mut [&mut bob]);
    written.push((
        carol.seal(project(2), object(4), 1, b"epoch 3").unwrap(),
        b"epoch 3".to_vec(),
    ));

    // Bob adds his own second device himself (a member may): it was in none of these epochs.
    let bob2 = join(
        &mut relay,
        &mut bob,
        Purpose::OwnDevice(member(2)),
        member(2),
    );
    sync(&relay, &mut [&mut alice, &mut carol]);
    assert_eq!(
        bob2.known_epochs(),
        (0..=bob2.epoch().unwrap()).collect::<Vec<_>>()
    );
    for (sealed, plain) in &written {
        assert_eq!(&bob2.open(sealed).unwrap(), plain);
    }
    // The authors are checked against the leaves of their epoch, kept in the history.
    let mut forged = written[0].0.clone();
    forged.header.author = carol.signature_key();
    assert!(matches!(bob2.open(&forged), Err(Error::BadSignature)));
}

#[test]
fn a_member_adds_their_own_devices_only_and_never_changes_the_roster() {
    let (mut relay, mut alice, _) = new_team(None);
    let mut bob = join(
        &mut relay,
        &mut alice,
        Purpose::NewMember(Role::Member),
        member(2),
    );
    assert!(matches!(
        bob.invite(
            Purpose::NewMember(Role::Member),
            NOW,
            DEFAULT_LIFETIME,
            SERVER
        ),
        Err(Error::NotAdmin)
    ));
    assert!(matches!(
        bob.set_role(member(2), Role::Admin),
        Err(Error::NotAdmin)
    ));

    // Bob's device, playing outside the API: an Add of Mallory, committed by raw MLS.
    let mallory = outsider_key_package(member(9));
    let commit = {
        let (provider, signer, group) = bob.mls();
        let bundle = group
            .commit_builder()
            .propose_adds([mallory])
            .load_psks(provider.storage())
            .unwrap()
            .build(provider.rand(), provider.crypto(), signer, |_| true)
            .unwrap()
            .stage_commit(provider)
            .unwrap();
        encode(bundle.commit()).unwrap()
    };
    assert!(matches!(
        alice.process_commit(&commit),
        Err(Error::Policy(_))
    ));

    // Or making himself an administrator.
    let commit = {
        let mut roster = bob.roster().unwrap();
        roster.members.insert(member(2), Role::Admin);
        let (provider, signer, group) = bob.mls();
        group.clear_pending_commit(provider.storage()).unwrap();
        let bundle = group
            .commit_builder()
            .propose_group_context_extensions(roster.to_extensions().unwrap())
            .unwrap()
            .load_psks(provider.storage())
            .unwrap()
            .build(provider.rand(), provider.crypto(), signer, |_| true)
            .unwrap()
            .stage_commit(provider)
            .unwrap();
        encode(bundle.commit()).unwrap()
    };
    assert!(matches!(
        alice.process_commit(&commit),
        Err(Error::Policy(_))
    ));
    assert_eq!(alice.roster().unwrap().role(&member(2)), Some(Role::Member));
}

/// SR2-02: a commit says its scope in its authenticated data, signed with it. A member's commit that says it is an
/// administrator's is refused, even when what it does is a member's; an administrator's commit that says it is a
/// member's is checked as one; a member's own change that says so passes.
#[test]
fn a_commit_is_checked_by_the_scope_it_signs() {
    let (mut relay, mut alice, _) = new_team(None);
    let mut bob = join(
        &mut relay,
        &mut alice,
        Purpose::NewMember(Role::Member),
        member(2),
    );
    let raw = |device: &mut TeamDevice, aad: Vec<u8>, roster: Option<Roster>| {
        let (provider, signer, group) = device.mls();
        group.clear_pending_commit(provider.storage()).unwrap();
        group.set_aad(aad);
        let mut builder = group.commit_builder().force_self_update(true);
        if let Some(r) = roster {
            builder = builder
                .propose_group_context_extensions(r.to_extensions().unwrap())
                .unwrap();
        }
        let bundle = builder
            .load_psks(provider.storage())
            .unwrap()
            .build(provider.rand(), provider.crypto(), signer, |_| true)
            .unwrap()
            .stage_commit(provider)
            .unwrap();
        let bytes = encode(bundle.commit()).unwrap();
        group.clear_pending_commit(provider.storage()).unwrap();
        bytes
    };
    // Bob's rotation that says it is an administrator's.
    let commit = raw(&mut bob, CommitScope::Admin.team_aad(), None);
    assert!(matches!(
        alice.process_commit(&commit),
        Err(Error::Policy(_))
    ));
    // An unknown scope.
    let commit = raw(&mut bob, vec![7], None);
    assert!(matches!(
        alice.process_commit(&commit),
        Err(Error::Policy(_))
    ));
    // Alice's change of the roster that says it is a member's.
    let mut roster = alice.roster().unwrap();
    roster.members.insert(member(2), Role::Admin);
    let commit = raw(&mut alice, CommitScope::Own.team_aad(), Some(roster));
    assert!(matches!(bob.process_commit(&commit), Err(Error::Policy(_))));
    assert_eq!(bob.epoch().unwrap(), alice.epoch().unwrap());
    // Bob's own rotation, said so: taken.
    assert_eq!(bob.commit_scope().unwrap(), CommitScope::Own);
    assert_eq!(alice.commit_scope().unwrap(), CommitScope::Admin);
    let publication = bob.rotate().unwrap();
    let (_, commit) = publication.commit.clone().unwrap();
    assert!(alice.process_commit(&commit).is_ok());
    assert_eq!(bob.epoch().unwrap(), alice.epoch().unwrap());
}

/// SR2-02: a void is signed by a leaf of the epoch it names; the other devices find who signed it.
#[test]
fn a_void_names_its_signer_in_the_epoch_it_is_for() {
    let (mut relay, mut alice, _) = new_team(None);
    let bob = join(
        &mut relay,
        &mut alice,
        Purpose::NewMember(Role::Member),
        member(2),
    );
    let epoch = alice.epoch().unwrap();
    let void = alice.sign_void(None, epoch, 3, [1; 32]).unwrap();
    assert_eq!(
        bob.void_signer(None, &void).unwrap().map(|i| i.member),
        Some(member(1))
    );
    // For another group (a project's), it does not hold.
    assert!(matches!(
        bob.void_signer(Some(&project(1)), &void),
        Ok(None) | Err(Error::BadSignature)
    ));
    // Changed, it does not hold.
    let forged = Void {
        seq: 4,
        ..void.clone()
    };
    assert!(matches!(
        bob.void_signer(None, &forged),
        Err(Error::BadSignature)
    ));
    // An epoch this device does not hold: nobody known.
    let later = alice.sign_void(None, epoch + 5, 3, [1; 32]).unwrap();
    assert_eq!(bob.void_signer(None, &later).unwrap(), None);
}

#[test]
fn the_server_cannot_slip_a_key_in() {
    let (mut relay, mut alice, _) = new_team(None);
    let link = alice
        .invite(
            Purpose::NewMember(Role::Member),
            NOW,
            DEFAULT_LIFETIME,
            SERVER,
        )
        .unwrap();
    let mut bob = TeamDevice::new(member(2)).unwrap();
    let request = bob.request_join(&link).unwrap();

    // The server puts its own KeyPackage in place of Bob's: it cannot make the MAC without the link's secret.
    let server_kp = encode(&MlsMessageOut::from(outsider_key_package(member(9)))).unwrap();
    let swapped = JoinRequest {
        key_package: server_kp.clone(),
        ..request.clone()
    };
    assert!(matches!(
        alice.admit(&swapped, &said(&bob), NOW),
        Err(Error::Invitation(InvitationError::BadMac))
    ));
    let guessed = JoinRequest {
        mac: join_mac(&[7; 32], &request.invitation, &server_kp),
        key_package: server_kp,
        ..request.clone()
    };
    assert!(matches!(
        alice.admit(&guessed, &said(&bob), NOW),
        Err(Error::Invitation(InvitationError::BadMac))
    ));
    // Bob's own request still goes through.
    publish(&mut relay, alice.admit(&request, &said(&bob), NOW).unwrap());
    bob.accept_welcome(&relay.welcomes[&link.id]).unwrap();

    // Even a GroupInfo in the server's hands (it never has one in the clear) gives it no seat: its external commit
    // is refused by every member.
    let group_info = {
        let (provider, signer, group) = alice.mls();
        group
            .export_group_info(provider.crypto(), signer, true)
            .unwrap()
    };
    let group_info = match decode(&encode(&group_info).unwrap()).unwrap().extract() {
        MlsMessageBodyIn::GroupInfo(gi) => gi,
        _ => unreachable!(),
    };
    let provider = OpenMlsRustCrypto::default();
    let signer = SignatureKeyPair::new(CIPHERSUITE.signature_algorithm()).unwrap();
    let identity = Identity {
        member: member(9),
        device: DeviceId([9; 16]),
        kind: DeviceKind::Recovery,
    };
    let (_, bundle) = MlsGroup::external_commit_builder()
        .with_config(
            MlsGroupJoinConfig::builder()
                .wire_format_policy(MIXED_CIPHERTEXT_WIRE_FORMAT_POLICY)
                .build(),
        )
        .build_group(
            &provider,
            group_info,
            CredentialWithKey {
                credential: identity.credential(),
                signature_key: signer.public().into(),
            },
        )
        .unwrap()
        .leaf_node_parameters(
            LeafNodeParameters::builder()
                .with_capabilities(capabilities())
                .build(),
        )
        .load_psks(provider.storage())
        .unwrap()
        .build(provider.rand(), provider.crypto(), &signer, |_| true)
        .unwrap()
        .finalize(&provider)
        .unwrap();
    let commit = bundle.commit().tls_serialize_detached().unwrap();
    assert!(matches!(bob.process_commit(&commit), Err(Error::Policy(_))));
}

#[test]
fn the_server_cannot_show_another_team() {
    let (mut relay, mut alice, _) = new_team(None);
    let link = alice
        .invite(
            Purpose::NewMember(Role::Member),
            NOW,
            DEFAULT_LIFETIME,
            SERVER,
        )
        .unwrap();
    let mut bob = TeamDevice::new(member(2)).unwrap();
    let request = bob.request_join(&link).unwrap();

    // The server makes a team of its own and admits Bob into it.
    let (_, mut fake, _) = new_team(None);
    let fake_link = fake
        .invite(
            Purpose::NewMember(Role::Member),
            NOW,
            DEFAULT_LIFETIME,
            SERVER,
        )
        .unwrap();
    let fake_request = JoinRequest {
        invitation: fake_link.id,
        mac: join_mac(&fake_link.secret, &fake_link.id, &request.key_package),
        key_package: request.key_package.clone(),
    };
    let fake_welcome = fake
        .admit(&fake_request, &code_of(&fake_request), NOW)
        .unwrap()
        .welcome
        .unwrap()
        .1;
    assert!(matches!(
        bob.accept_welcome(&fake_welcome),
        Err(Error::Invitation(InvitationError::WrongTeam))
    ));

    // A fake Welcome burns the KeyPackage it was made for (MLS uses one once): Bob asks again, under the same
    // link, which no administrator has used yet.
    let again = bob.request_join(&link).unwrap();
    publish(&mut relay, alice.admit(&again, &said(&bob), NOW).unwrap());
    // The real Welcome, its confirmation changed: refused too.
    let mut tampered = relay.welcomes[&link.id].clone();
    tampered.confirmation[0] ^= 1;
    assert!(matches!(
        bob.accept_welcome(&tampered),
        Err(Error::Invitation(InvitationError::BadConfirmation))
    ));
}

#[test]
fn a_leaked_link_gives_no_content() {
    let (mut relay, mut alice, _) = new_team(None);
    let bob = join(
        &mut relay,
        &mut alice,
        Purpose::NewMember(Role::Member),
        member(2),
    );
    relay.objects.push(
        alice
            .seal(project(1), object(1), 1, b"the product's secrets")
            .unwrap(),
    );
    relay
        .objects
        .push(bob.seal(project(1), object(2), 1, b"the memory").unwrap());

    let link = alice
        .invite(
            Purpose::NewMember(Role::Member),
            NOW,
            DEFAULT_LIFETIME,
            SERVER,
        )
        .unwrap();
    let url = link.to_url();
    // The link opens the app, never a web page of the server (whose script would read what follows the `#`).
    assert!(url.starts_with("escouade://team/join/team.example.org/"));
    assert!(!url.contains("https://") && !url.contains("http://"));
    // The link holds an id, the secret and the team's fingerprint: no key.
    let leaked = InviteLink::parse(&url).unwrap();
    assert_eq!(leaked, link);

    // Whoever has the link and every blob of the server reads nothing with it.
    let group_id = alice.group_id().unwrap();
    let candidates = [
        leaked.secret,
        expand(&leaked.secret, b"escouade/join/v1", &leaked.id),
        expand(&leaked.secret, b"escouade/project/v1", &project(1).0),
    ];
    for key in &candidates {
        for sealed in &relay.objects {
            assert!(
                aead_open(key, &sealed.nonce, &sealed.header.aad(), &sealed.ciphertext).is_err()
            );
        }
        for link in relay.history.values() {
            let guess = keys::EpochRecord {
                epoch: link.epoch,
                content_secret: *key,
                history_key: *key,
                head: [0; 32],
                members: Vec::new(),
            };
            assert!(link.open(&group_id, &guess).is_err());
        }
    }

    // The legitimate invitee uses it: a second use, by whoever found the link, is refused, and the administrator
    // knows of it.
    let mut carol = TeamDevice::new(member(3)).unwrap();
    let request = carol.request_join(&leaked).unwrap();
    publish(
        &mut relay,
        alice.admit(&request, &said(&carol), NOW).unwrap(),
    );
    let mut thief = TeamDevice::new(member(9)).unwrap();
    let stolen = thief.request_join(&leaked).unwrap();
    assert!(matches!(
        alice.admit(&stolen, &said(&thief), NOW),
        Err(Error::Invitation(InvitationError::AlreadyUsed))
    ));
    // And an expired link lets nobody in.
    let late = alice
        .invite(Purpose::NewMember(Role::Member), NOW, 60, SERVER)
        .unwrap();
    let mut dave = TeamDevice::new(member(4)).unwrap();
    let request = dave.request_join(&late).unwrap();
    assert!(matches!(
        alice.admit(&request, &said(&dave), NOW + 61),
        Err(Error::Invitation(InvitationError::Expired))
    ));
}

#[test]
fn a_fork_is_detected() {
    let (mut relay, mut alice, _) = new_team(None);
    let mut carol = join(
        &mut relay,
        &mut alice,
        Purpose::NewMember(Role::Admin),
        member(3),
    );
    let mut bob = join(
        &mut relay,
        &mut alice,
        Purpose::NewMember(Role::Member),
        member(2),
    );
    let mut dave = join(
        &mut relay,
        &mut alice,
        Purpose::NewMember(Role::Member),
        member(4),
    );
    sync(&relay, &mut [&mut carol, &mut bob]);
    let epoch = alice.epoch().unwrap();
    assert!([
        carol.epoch().unwrap(),
        bob.epoch().unwrap(),
        dave.epoch().unwrap()
    ]
    .iter()
    .all(|e| *e == epoch));

    // Two administrators commit at the same epoch; the server keeps both and shows each to half the team.
    let from_alice = alice.rotate().unwrap().commit.unwrap().1;
    let from_carol = carol.rotate().unwrap().commit.unwrap().1;
    bob.process_commit(&from_alice).unwrap();
    dave.process_commit(&from_carol).unwrap();
    assert_eq!(bob.epoch().unwrap(), dave.epoch().unwrap());

    // The first object that crosses shows it.
    let from_bob = bob.seal(project(1), object(1), 1, b"hello").unwrap();
    assert!(matches!(dave.open(&from_bob), Err(Error::Fork { .. })));
    let from_dave = dave.seal(project(1), object(2), 1, b"hello").unwrap();
    assert!(matches!(bob.open(&from_dave), Err(Error::Fork { .. })));
    // So does a head shown by the server, or by a member.
    let dave_head = dave.checkpoint().unwrap();
    assert!(matches!(
        bob.check_head(dave_head.epoch, &dave_head.head),
        Err(Error::Fork { .. })
    ));
    assert_eq!(
        alice
            .check_head(
                bob.checkpoint().unwrap().epoch,
                &bob.checkpoint().unwrap().head
            )
            .unwrap(),
        HeadCheck::Same
    );
}

#[test]
fn a_rollback_is_refused() {
    let (mut relay, mut alice, _) = new_team(None);
    let mut bob = join(
        &mut relay,
        &mut alice,
        Purpose::NewMember(Role::Member),
        member(2),
    );
    publish(&mut relay, alice.rotate().unwrap());
    publish(&mut relay, alice.rotate().unwrap());
    sync(&relay, &mut [&mut bob]);
    let seen = bob.checkpoint().unwrap();
    assert_eq!(seen.epoch, 3);

    // The server replays an old commit.
    let replay = relay.commits[1].clone();
    assert!(matches!(
        bob.process_commit(&replay),
        Err(Error::Stale {
            epoch: 1,
            current: 3
        })
    ));
    assert_eq!(bob.epoch().unwrap(), 3);
    // It says the team is at an older epoch, or hides the last entries.
    assert!(matches!(
        bob.check_server_state(2, None),
        Err(Error::Rollback { seen: 3, shown: 2 })
    ));
    assert_eq!(
        bob.check_server_state(3, Some(&seen.head)).unwrap(),
        HeadCheck::Same
    );
    assert_eq!(bob.check_server_state(5, None).unwrap(), HeadCheck::Same);
    // A device put back on an older state is refused by the checkpoint kept beside its keys.
    let ahead = Checkpoint {
        epoch: 4,
        head: [0; 32],
    };
    assert!(matches!(
        bob.check_restored(&ahead),
        Err(Error::Rollback { seen: 4, shown: 3 })
    ));
    assert!(matches!(
        bob.check_restored(&Checkpoint {
            epoch: 3,
            head: [1; 32]
        }),
        Err(Error::Fork { epoch: 3 })
    ));
    bob.check_restored(&seen).unwrap();
    // A history link put in place of another does not open.
    let group_id = alice.group_id().unwrap();
    let mut moved = relay.history[&3].clone();
    moved.epoch = 2;
    assert!(moved.open(&group_id, alice.record(2).unwrap()).is_err());
}

#[test]
fn the_recovery_key_recovers_the_team() {
    let (mut relay, mut alice, recovery) = new_team(None);
    let words = recovery.words();
    assert_eq!(words.len(), 24);
    assert!(recovery.confirms(&[(0, words[0]), (11, words[11]), (23, words[23])]));
    assert!(!recovery.confirms(&[(0, words[1]), (11, words[11]), (23, words[23])]));
    assert!(!recovery.confirms(&[(0, words[0])]));

    let mut bob = join(
        &mut relay,
        &mut alice,
        Purpose::NewMember(Role::Member),
        member(2),
    );
    let old = alice
        .seal(project(1), object(1), 1, b"before the loss")
        .unwrap();
    publish(&mut relay, alice.rotate().unwrap());
    sync(&relay, &mut [&mut bob]);
    let group_id = alice.group_id().unwrap();
    let team = alice.fingerprint().unwrap();
    let six = team.words().join(" ");
    let lost_device = alice.identity().device;
    // Alice, the only administrator, loses her only device.
    drop(alice);

    // A wrong word, or a checksum that fails: refused.
    let mut wrong = words.clone();
    wrong.swap(0, 1);
    assert!(matches!(
        TeamDevice::recover(
            &wrong.join(" "),
            &six,
            relay.latest_recovery().unwrap(),
            &group_id
        ),
        Err(Error::Words)
    ));
    // The 24 words, typed again (any case, any spaces).
    let typed = words.join("  ").to_uppercase();
    let (mut rescue, publication) = TeamDevice::recover(
        &typed,
        &six.to_uppercase(),
        relay.latest_recovery().unwrap(),
        &group_id,
    )
    .unwrap();
    publish(&mut relay, publication);
    assert!(rescue.is_admin().unwrap());
    sync(&relay, &mut [&mut bob]);
    assert_eq!(bob.epoch().unwrap(), rescue.epoch().unwrap());

    // The recovery leaf brings in Alice's new device; it reads all that came before.
    let mut alice2 = join(
        &mut relay,
        &mut rescue,
        Purpose::OwnDevice(member(1)),
        member(1),
    );
    sync(&relay, &mut [&mut bob]);
    assert!(alice2.is_admin().unwrap());
    assert_eq!(alice2.open(&old).unwrap(), b"before the loss");

    // Alice revokes the lost device and puts a new recovery key in place: the recovery leaf leaves.
    publish(&mut relay, alice2.remove_device(lost_device).unwrap());
    sync(&relay, &mut [&mut bob, &mut rescue]);
    let renewed = RecoveryKey::generate(OpenMlsRustCrypto::default().rand()).unwrap();
    publish(&mut relay, alice2.replace_recovery(&renewed).unwrap());
    sync(&relay, &mut [&mut bob, &mut rescue]);
    assert!(rescue.is_removed());
    let after = alice2.seal(project(1), object(2), 1, b"after").unwrap();
    assert_eq!(bob.open(&after).unwrap(), b"after");

    // The old words open no new wrap; with an old one, their external commit is refused.
    assert!(matches!(
        TeamDevice::recover(
            &words.join(" "),
            &six,
            relay.latest_recovery().unwrap(),
            &group_id
        ),
        Err(Error::Unanchored)
    ));
    let (_, stale) =
        TeamDevice::recover(&words.join(" "), &six, &relay.recovery[&2], &group_id).unwrap();
    assert!(bob.process_commit(&stale.commit.unwrap().1).is_err());
    // The new words would.
    let (_, fresh) = TeamDevice::recover(
        &renewed.words().join(" "),
        &six,
        relay.latest_recovery().unwrap(),
        &group_id,
    )
    .unwrap();
    assert!(bob.process_commit(&fresh.commit.unwrap().1).is_ok());
}

/// A recovery cut short right after its commit: the only wrap of the epoch is the one its leaf signed, and the same words
/// open the team again from it, their new leaf in place of the old one.
#[test]
fn the_words_open_the_team_again_from_the_wrap_of_a_recovery_cut_short() {
    let (mut relay, mut alice, recovery) = new_team(None);
    let words = recovery.words().join(" ");
    let mut bob = join(
        &mut relay,
        &mut alice,
        Purpose::NewMember(Role::Member),
        member(2),
    );
    let group_id = alice.group_id().unwrap();
    let six = alice.fingerprint().unwrap().words().join(" ");
    drop(alice);
    for _ in 0..2 {
        let (rescue, publication) =
            TeamDevice::recover(&words, &six, relay.latest_recovery().unwrap(), &group_id).unwrap();
        publish(&mut relay, publication);
        sync(&relay, &mut [&mut bob]);
        assert_eq!(bob.epoch().unwrap(), rescue.epoch().unwrap());
        let leaves = bob.leaves().unwrap();
        let rescues = leaves.iter().filter(|l| l.kind == DeviceKind::Recovery);
        assert_eq!(rescues.count(), 1, "one recovery leaf at a time");
    }
}

#[test]
fn the_escrow_key_reads_everything_and_every_member_sees_it() {
    let crypto_provider = OpenMlsRustCrypto::default();
    let escrow = EscrowKey::generate(
        crypto_provider.crypto(),
        crypto_provider.rand(),
        "the CISO of ACME",
    )
    .unwrap();
    let (mut relay, mut alice, _) = new_team(Some(escrow.team_half()));
    let mut bob = join(
        &mut relay,
        &mut alice,
        Purpose::NewMember(Role::Member),
        member(2),
    );
    assert_eq!(alice.escrow().unwrap(), Some(escrow.public()));
    assert_eq!(bob.escrow().unwrap().unwrap().holder, "the CISO of ACME");

    let first = alice.seal(project(1), object(1), 1, b"epoch 1").unwrap();
    publish(&mut relay, alice.rotate().unwrap());
    sync(&relay, &mut [&mut bob]);
    let second = bob.seal(project(1), object(2), 1, b"epoch 2").unwrap();

    // The organisation opens the last wrap, walks the history back, and reads both.
    let group_id = alice.group_id().unwrap();
    let team = alice.fingerprint().unwrap();
    let crypto = crypto_provider.crypto();
    let latest = escrow
        .open(crypto, &team, &group_id, relay.latest_escrow().unwrap())
        .unwrap();
    let mut records = vec![latest.clone()];
    records.extend(history::walk_back(&group_id, &latest, 0, |e| relay.history_link(e)).unwrap());
    let read = |sealed: &content::SealedObject| {
        let record = records
            .iter()
            .find(|r| r.epoch == sealed.header.epoch)
            .unwrap();
        sealed.open(record).unwrap()
    };
    assert_eq!(read(&first), b"epoch 1");
    assert_eq!(read(&second), b"epoch 2");

    // Removed by an administrator: shown as gone, and the next epochs are not sealed to it.
    let last_wrapped = *relay.escrow.keys().next_back().unwrap();
    publish(&mut relay, alice.set_escrow(None).unwrap());
    sync(&relay, &mut [&mut bob]);
    assert_eq!(bob.escrow().unwrap(), None);
    assert_eq!(*relay.escrow.keys().next_back().unwrap(), last_wrapped);
    // A wrap opened for one epoch is not one of another.
    let mut moved: EscrowWrap = relay.escrow[&last_wrapped].clone();
    moved.epoch = 0;
    assert!(escrow.open(crypto, &team, &group_id, &moved).is_err());

    // A team without one has none.
    let (relay, alice, _) = new_team(None);
    assert!(relay.escrow.is_empty());
    assert_eq!(alice.escrow().unwrap(), None);
}

#[test]
fn an_object_cannot_be_forged_or_moved() {
    let (mut relay, mut alice, _) = new_team(None);
    let bob = join(
        &mut relay,
        &mut alice,
        Purpose::NewMember(Role::Member),
        member(2),
    );
    let sealed = alice.seal(project(1), object(1), 3, b"criteria").unwrap();
    assert_eq!(bob.open(&sealed).unwrap(), b"criteria");

    let mut older = sealed.clone();
    older.header.version = 2;
    assert!(bob.open(&older).is_err());
    let mut other = sealed.clone();
    other.header.object = object(2);
    assert!(bob.open(&other).is_err());
    let mut flipped = sealed.clone();
    flipped.ciphertext[0] ^= 1;
    assert!(matches!(bob.open(&flipped), Err(Error::BadSignature)));
    // Bob signs a ciphertext as himself and claims Alice wrote it: the signature is not hers.
    let mut claimed = bob.seal(project(1), object(1), 4, b"forged").unwrap();
    claimed.header.author = alice.signature_key();
    assert!(matches!(bob.open(&claimed), Err(Error::BadSignature)));
    // An outsider's key is not an author of the epoch.
    let outsider = TeamDevice::new(member(9)).unwrap();
    let mut foreign = sealed;
    foreign.header.author = outsider.signature_key();
    assert!(matches!(bob.open(&foreign), Err(Error::BadSignature)));
}

#[test]
fn an_invitation_link_round_trips_and_rejects_garbage() {
    let link = InviteLink {
        server: SERVER.into(),
        id: [1; 16],
        secret: [2; 32],
        team: [3; 32],
        member: None,
    };
    let url = link.to_url();
    assert_eq!(
        url,
        "escouade://team/join/team.example.org/01010101010101010101010101010101#s=AgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgI&t=AwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwM"
    );
    assert_eq!(InviteLink::parse(&url).unwrap(), link);
    // The scheme in any case, a `/` after the id, a port: read the same.
    assert_eq!(
        InviteLink::parse(&url.replace("escouade://team/join/", "Escouade://Team/Join/")).unwrap(),
        link
    );
    assert_eq!(
        InviteLink::parse(&url.replace("01#s=", "01/#s=")).unwrap(),
        link
    );
    let mut port = link.clone();
    port.server = "localhost:4210".into();
    assert_eq!(InviteLink::parse(&port.to_url()).unwrap(), port);
    assert_eq!(link.team(), TeamFingerprint([3; 32]));
    // Another device of a member: the member rides along, after the `#` too.
    let mut own = link.clone();
    own.member = Some([4; 16]);
    assert!(own
        .to_url()
        .ends_with("&m=04040404040404040404040404040404"));
    assert_eq!(InviteLink::parse(&own.to_url()).unwrap(), own);
    // The server's token comes from the secret alone, the same each time, another for another secret, and never the
    // secret itself.
    assert_eq!(link.server_token(), own.server_token());
    assert_ne!(link.server_token(), crate::invite::server_token(&[9; 32]));
    use base64::Engine as _;
    let secret = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode([2u8; 32]);
    assert_ne!(link.server_token(), secret);
    // The form of before, which opened the server's page: refused, to ask for a new one; still read when a device
    // kept it while joining.
    let old = "https://team.example.org/join/01010101010101010101010101010101#s=AgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgI&t=AwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwM";
    assert!(matches!(
        InviteLink::parse(old),
        Err(Error::Invitation(InvitationError::OldForm))
    ));
    assert!(matches!(
        InviteLink::parse(&old.replace("https://", "http://")),
        Err(Error::Invitation(InvitationError::OldForm))
    ));
    assert_eq!(InviteLink::parse_kept(old).unwrap(), link);
    assert_eq!(InviteLink::parse_kept(&url).unwrap(), link);
    for bad in [
        "escouade://team/join/team.example.org/0101#s=AgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgI&t=AwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwM",
        "escouade://team/join/team.example.org/01010101010101010101010101010101",
        "escouade://team/join/01010101010101010101010101010101#s=AgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgI&t=AwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwM",
        "escouade://team/join/a/b/01010101010101010101010101010101#s=AgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgI&t=AwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwM",
        "escouade://team/join/evil@x/01010101010101010101010101010101#s=AgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgI&t=AwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwM",
        "escouade://team/join/team.example.org/01010101010101010101010101010101#t=AwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwM",
        "escouade://plugin/team.example.org/01010101010101010101010101010101#s=AgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgI&t=AwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwM",
        "http://team.example.org/join/01#s=AA&t=AA",
        "https://team.example.org/join/0101#s=AA&t=AA",
        "https://team.example.org/join/01010101010101010101010101010101",
        "https://team.example.org/join/01010101010101010101010101010101#t=AwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwM",
        "https://team.example.org/join/01010101010101010101010101010101#s=AA&t=AA&x=1",
        "https://team.example.org/join/01010101010101010101010101010101#s=AgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgI&t=AwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwM&m=zz",
        "https://evil@x/join/01010101010101010101010101010101#s=AgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgI&t=AwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwM",
        "https://team.example.org/join/01010101010101010101010101010101#s=AgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgI&s=AgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgI&t=AwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwM",
    ] {
        assert!(InviteLink::parse(bad).is_err(), "{bad}");
        assert!(InviteLink::parse_kept(bad).is_err(), "{bad}");
    }
    let _ = WelcomeDelivery {
        welcome: Vec::new(),
        confirmation: [0; 32],
    };
}

#[test]
fn an_invitation_made_before_the_app_links_lets_no_one_in() {
    let (_relay, mut alice, _) = new_team(None);
    let link = alice
        .invite(
            Purpose::NewMember(Role::Member),
            NOW,
            DEFAULT_LIFETIME,
            SERVER,
        )
        .unwrap();
    assert!(alice.saved_state().invitations[0].app_link);
    // One of now keeps its expiry when the device starts again.
    let now = crate::device::kept_invitation(alice.saved_state().invitations[0].clone());
    assert_eq!(now.expires_at, NOW + DEFAULT_LIFETIME);
    // Made before (its link was `https://…/join/…`, which may have opened the server's page): its request, MAC
    // and all, is refused.
    alice.invitation_mut(&link.id).unwrap().app_link = false;
    let mut bob = TeamDevice::new(member(2)).unwrap();
    let request = bob.request_join(&link).unwrap();
    assert!(matches!(
        alice.admit(&request, &said(&bob), NOW),
        Err(Error::Invitation(InvitationError::OldForm))
    ));
    // A state saved before has no such field: an invitation of before, expired once the device starts again.
    let mut saved = serde_json::to_value(alice.saved_state()).unwrap();
    saved["invitations"][0]
        .as_object_mut()
        .unwrap()
        .remove("app_link");
    let state: crate::device::SavedState = serde_json::from_value(saved).unwrap();
    let kept = crate::device::kept_invitation(state.invitations[0].clone());
    assert!(!kept.app_link);
    assert_eq!(kept.expires_at, 0);
}

#[test]
fn the_words_are_bip39() {
    // The official BIP-39 vectors for 256 bits (trezor/python-mnemonic, vectors.json).
    let zeros = RecoveryKey::from_entropy([0; 32]).words().join(" ");
    assert_eq!(zeros, format!("{}art", "abandon ".repeat(23)));
    let sevens = RecoveryKey::from_entropy([0x7f; 32]).words().join(" ");
    assert_eq!(
        sevens,
        "legal winner thank year wave sausage worth useful legal winner thank year wave sausage worth useful \
         legal winner thank year wave sausage worth title"
    );
    // The fingerprint's six words are the first six of its bytes as a mnemonic: 66 bits, 11 by word.
    let fingerprint = TeamFingerprint([0x49; 32]);
    let mnemonic = bip39::Mnemonic::from_entropy(&fingerprint.0).unwrap();
    assert_eq!(
        fingerprint.words().to_vec(),
        mnemonic.words().take(6).collect::<Vec<_>>()
    );
}

#[test]
fn a_staged_commit_is_merged_only_once_the_server_took_it() {
    let (mut relay, mut alice, _) = new_team(None);
    let mut dave = join(
        &mut relay,
        &mut alice,
        Purpose::NewMember(Role::Admin),
        member(4),
    );
    // Both stage a commit for epoch 1; the server takes Alice's.
    let from_alice = alice.stage(&Change::Rotate).unwrap();
    let from_dave = dave.stage(&Change::Rotate).unwrap();
    assert!(
        alice.stage(&Change::Rotate).is_err(),
        "one pending commit at a time"
    );
    assert_eq!(
        dave.epoch().unwrap(),
        1,
        "nothing merged before the server answers"
    );
    publish(&mut relay, from_alice);
    let rest = alice.confirm_pending().unwrap();
    assert!(rest.commit.is_none() && rest.history.is_some() && rest.recovery.is_some());
    publish(&mut relay, rest);
    assert!(matches!(relay.publish(from_dave), Err(Error::Conflict)));
    // Dave drops his, plays Alice's: one branch.
    assert!(
        dave.process_commit(&relay.commits[1]).is_err(),
        "his own waits"
    );
    dave.abandon_pending().unwrap();
    dave.process_commit(&relay.commits[1]).unwrap();
    assert_eq!(dave.checkpoint(), alice.checkpoint());
    // A change already done is not staged again.
    let mut carol = join(
        &mut relay,
        &mut alice,
        Purpose::NewMember(Role::Member),
        member(3),
    );
    dave.sync(&relay.commits).unwrap();
    publish(&mut relay, alice.remove_member(member(3)).unwrap());
    dave.sync(&relay.commits).unwrap();
    assert!(dave.is_done(&Change::RemoveMember(member(3))).unwrap());
    assert!(!dave.is_done(&Change::Rotate).unwrap());
    assert!(carol.sync(&relay.commits).is_ok());
}

#[test]
fn an_admission_lost_to_another_commit_gives_its_invitation_back() {
    let (mut relay, mut alice, _) = new_team(None);
    let link = alice
        .invite(
            Purpose::NewMember(Role::Member),
            NOW,
            DEFAULT_LIFETIME,
            SERVER,
        )
        .unwrap();
    let mut bob = TeamDevice::new(member(2)).unwrap();
    let request = bob.request_join(&link).unwrap();
    alice
        .stage(&Change::Admit(request.clone(), said(&bob), NOW))
        .unwrap();
    alice.abandon_pending().unwrap();
    // Admitted again, once.
    publish(&mut relay, alice.admit(&request, &said(&bob), NOW).unwrap());
    bob.accept_welcome(&relay.welcomes[&link.id]).unwrap();
    assert_eq!(bob.epoch().unwrap(), 1);
}

#[test]
fn the_state_saved_gives_the_same_device_back() {
    let (mut relay, mut alice, _) = new_team(None);
    let bob = join(
        &mut relay,
        &mut alice,
        Purpose::NewMember(Role::Member),
        member(2),
    );
    let state = alice.saved_state();
    assert_eq!(
        state.group_id.as_deref(),
        Some(alice.group_id().unwrap().as_slice())
    );
    assert_eq!(state.invitations.len(), 1);
    assert!(state.pending.is_none() && !state.removed);
    assert_eq!(alice.records().count(), 2);
    let _ = bob;
}

#[test]
fn a_beacon_shows_a_fork_to_the_other_branch() {
    let (mut relay, mut alice, _) = new_team(None);
    let mut dave = join(
        &mut relay,
        &mut alice,
        Purpose::NewMember(Role::Admin),
        member(4),
    );
    let mut bob = join(
        &mut relay,
        &mut alice,
        Purpose::NewMember(Role::Member),
        member(2),
    );
    dave.sync(&relay.commits).unwrap();
    // The same branch: the same head.
    let beacon = alice.beacon(NOW).unwrap();
    assert_eq!(bob.check_beacon(&beacon).unwrap(), HeadCheck::Same);
    assert_eq!(bob.head_words().unwrap(), alice.head_words().unwrap());
    // A forged beacon (another key) or a changed one is set aside.
    let mut changed = beacon.clone();
    changed.head[0] ^= 1;
    assert!(matches!(
        bob.check_beacon(&changed),
        Err(Error::BadSignature)
    ));
    let outsider = TeamDevice::new(member(9)).unwrap();
    let mut forged = beacon.clone();
    forged.author = outsider.signature_key();
    assert!(matches!(
        bob.check_beacon(&forged),
        Err(Error::BadSignature)
    ));

    // The server shows Bob Dave's commit, Alice keeps hers: two branches.
    let from_alice = alice.rotate().unwrap();
    let from_dave = dave.rotate().unwrap();
    bob.process_commit(&from_dave.commit.unwrap().1).unwrap();
    let _ = from_alice;
    let beacon = alice.beacon(NOW).unwrap();
    assert!(matches!(
        bob.check_beacon(&beacon),
        Err(Error::Fork { epoch: 3 })
    ));
    // And a history link of Alice's branch does not open on Bob's.
    let link = alice.history_link(3).unwrap();
    assert!(bob.learn_history(&link).is_err());
}

#[test]
fn a_history_link_is_written_again_by_any_member_who_holds_the_epoch() {
    let (mut relay, mut alice, _) = new_team(None);
    let mut bob = join(
        &mut relay,
        &mut alice,
        Purpose::NewMember(Role::Member),
        member(2),
    );
    publish(&mut relay, alice.rotate().unwrap());
    bob.sync(&relay.commits).unwrap();
    // Bob, who holds epochs 1 and 2, writes the link of epoch 2 again (its committer's went missing).
    let from_bob = bob.history_link(2).unwrap();
    assert!(bob.history_link(0).is_err());
    relay.history.remove(&2);

    // Eve joins at epoch 3, without the history yet: the server has no link of epoch 2.
    let link = alice
        .invite(
            Purpose::NewMember(Role::Member),
            NOW,
            DEFAULT_LIFETIME,
            SERVER,
        )
        .unwrap();
    let mut eve = TeamDevice::new(member(5)).unwrap();
    let request = eve.request_join(&link).unwrap();
    publish(&mut relay, alice.admit(&request, &said(&eve), NOW).unwrap());
    eve.accept_welcome(&relay.welcomes[&link.id]).unwrap();
    assert!(matches!(
        eve.read_history(|e| relay.history_link(e)),
        Err(Error::MissingHistory(2))
    ));
    assert_eq!(
        eve.known_epochs(),
        vec![3],
        "the walk stops whole at a missing link"
    );
    assert!(eve.learn_history(&relay.history_link(3).unwrap()).unwrap());
    // Bob's link gives epoch 1, then the server's link of epoch 1 gives epoch 0.
    assert!(eve.learn_history(&from_bob).unwrap());
    assert!(
        !eve.learn_history(&from_bob).unwrap(),
        "known, the same head"
    );
    assert!(eve.learn_history(&relay.history_link(1).unwrap()).unwrap());
    assert_eq!(eve.known_epochs(), vec![0, 1, 2, 3]);
    // A link Eve cannot open (made for another epoch) is refused.
    let mut wrong = from_bob.clone();
    wrong.epoch = 3;
    assert!(eve.learn_history(&wrong).is_err());
}

#[test]
fn neither_a_removed_member_nor_the_server_raises_a_false_fork() {
    let (mut relay, mut alice, _) = new_team(None);
    let mut mallory = join(
        &mut relay,
        &mut alice,
        Purpose::NewMember(Role::Member),
        member(9),
    );
    let mut bob = join(
        &mut relay,
        &mut alice,
        Purpose::NewMember(Role::Member),
        member(2),
    );
    mallory.sync(&relay.commits).unwrap();
    let old = mallory.epoch().unwrap();
    publish(&mut relay, alice.remove_member(member(9)).unwrap());
    bob.sync(&relay.commits).unwrap();

    // Mallory, removed, signs a beacon of an epoch she was in, with a head of her own making.
    let mut lie = mallory.beacon(NOW).unwrap();
    assert_eq!(lie.epoch, old);
    lie.head = [7; 32];
    let group_id = bob.group_id().unwrap();
    lie.signature = {
        use openmls_traits::signatures::Signer;
        let bytes = Beacon::signed_bytes(&group_id, lie.epoch, &lie.head, lie.at, &lie.author);
        let (_, signer, _) = mallory.mls();
        signer.sign(&bytes).unwrap()
    };
    assert!(matches!(bob.check_beacon(&lie), Err(Error::BadSignature)));

    // The server forges an object that cites another head for an epoch Bob holds: no leaf signed it.
    let mut forged = alice.seal(project(1), object(1), 1, b"x").unwrap();
    forged.header.head = [7; 32];
    assert!(matches!(bob.open(&forged), Err(Error::BadSignature)));
}

// === TS-5: the operations, and a project's own group ===

fn op(device: &TeamDevice, project: ProjectId, dseq: u64, prev: [u8; 32]) -> ops::Operation {
    let record = device.record(device.epoch().unwrap()).unwrap();
    ops::Operation {
        project,
        author: device.author(),
        dseq,
        prev,
        team_epoch: record.epoch,
        team_head: record.head,
        hlc: hlc::Hlc {
            wall: NOW * 1000,
            count: 0,
            device: device.identity().device,
        },
        body: ops::OpBody::Set {
            object: object(1),
            field: "title".into(),
            value: serde_json::json!("Un titre"),
            base: None,
        },
    }
}

#[test]
fn an_operation_is_signed_sealed_and_bound_to_its_project_and_epoch() {
    let (mut relay, mut alice, _) = new_team(None);
    let bob = join(
        &mut relay,
        &mut alice,
        Purpose::NewMember(Role::Member),
        member(2),
    );
    let o = op(&alice, project(1), 1, [0; 32]);
    let sealed = alice
        .seal_for(
            ops::What::Operation,
            &project(1),
            ops::Scope::Team,
            o.to_bytes(),
        )
        .unwrap();
    let record = bob
        .record_for(&project(1), ops::Scope::Team, sealed.epoch)
        .unwrap();
    assert_eq!(sealed.open_operation(record, &project(1)).unwrap(), o);
    // Moved to another project, or passed for a snapshot: it does not open.
    assert!(sealed.open_operation(record, &project(2)).is_err());
    assert!(sealed.open_snapshot(record, &project(1)).is_err());
    // A byte changed: refused.
    let mut bad = sealed.clone();
    bad.ciphertext[3] ^= 1;
    assert!(bad.open_operation(record, &project(1)).is_err());
    // Bob cannot write in the name of Alice: his signature under her name is refused.
    let forged = bob
        .seal_for(
            ops::What::Operation,
            &project(1),
            ops::Scope::Team,
            o.to_bytes(),
        )
        .unwrap();
    assert!(matches!(
        forged.open_operation(record, &project(1)),
        Err(Error::BadSignature)
    ));
    // A chain that does not start at 1.
    let broken = alice
        .seal_for(
            ops::What::Operation,
            &project(1),
            ops::Scope::Team,
            op(&alice, project(1), 2, [0; 32]).to_bytes(),
        )
        .unwrap();
    assert!(broken.open_operation(record, &project(1)).is_err());
}

/// The project's stream as the server orders it: the first commit of an epoch wins.
fn project_publish(log: &mut Vec<Vec<u8>>, p: &project::ProjectPublication) -> bool {
    match &p.commit {
        Some((epoch, commit)) if *epoch as usize == log.len() => {
            log.push(commit.clone());
            true
        }
        Some(_) => false,
        None => true,
    }
}

fn key_packages(devices: &[&TeamDevice]) -> std::collections::BTreeMap<DeviceId, Vec<u8>> {
    devices
        .iter()
        .map(|d| (d.identity().device, d.key_package().unwrap()))
        .collect()
}

#[test]
fn a_project_kept_to_some_members_has_its_own_group() {
    let (mut relay, mut alice, _) = new_team(None);
    let mut bob = join(
        &mut relay,
        &mut alice,
        Purpose::NewMember(Role::Member),
        member(2),
    );
    let mut carol = join(
        &mut relay,
        &mut alice,
        Purpose::NewMember(Role::Member),
        member(3),
    );
    sync(&relay, &mut [&mut alice, &mut bob, &mut carol]);
    let kps = key_packages(&[&alice, &bob, &carol]);
    for (device, kp) in &kps {
        assert_eq!(alice.check_key_package(kp).unwrap(), *device);
    }
    // The KeyPackage of Mallory is not a leaf of the team.
    let mallory = TeamDevice::new(member(9)).unwrap();
    assert!(alice
        .check_key_package(&mallory.key_package().unwrap())
        .is_err());

    let p = project(7);
    let members = [member(1), member(2)].into_iter().collect();
    let mut log = Vec::new();
    // A member who is not an administrator does not make one.
    assert!(matches!(
        bob.create_project(p, [member(2)].into_iter().collect(), &kps),
        Err(Error::NotAdmin)
    ));
    let made = alice.create_project(p, members, &kps).unwrap();
    assert!(project_publish(&mut log, &made));
    let rest = alice.project_confirm(&p).unwrap();
    let welcome = rest.welcome.expect("a Welcome for Bob");
    assert!(bob.project_accept_welcome(&p, &welcome).unwrap());
    assert!(!carol.project_accept_welcome(&p, &welcome).unwrap());
    assert_eq!(alice.project_epoch(&p).unwrap(), 1);
    assert_eq!(bob.project_epoch(&p).unwrap(), 1);
    assert!(!carol.in_project(&p));

    // Sealed under the group of the project: Bob reads, Carol (in the team) does not.
    let o = op(&alice, p, 1, [0; 32]);
    let sealed = alice
        .seal_for(ops::What::Operation, &p, ops::Scope::Project, o.to_bytes())
        .unwrap();
    let opened = bob
        .record_for(&p, ops::Scope::Project, sealed.epoch)
        .and_then(|r| sealed.open_operation(r, &p))
        .unwrap();
    assert_eq!(opened, o);
    assert!(carol
        .record_for(&p, ops::Scope::Project, sealed.epoch)
        .is_err());
    let team_record = carol.record(carol.epoch().unwrap()).unwrap().clone();
    assert!(sealed.open_operation(&team_record, &p).is_err());

    // Bob leaves the team: Alice keeps the group of the project in step, a new epoch Bob never holds.
    publish(&mut relay, alice.remove_member(member(2)).unwrap());
    sync(&relay, &mut [&mut carol]);
    let step = alice
        .project_stage(&p, None, &kps)
        .unwrap()
        .expect("the device of Bob goes");
    assert!(project_publish(&mut log, &step));
    alice.project_confirm(&p).unwrap();
    assert_eq!(alice.project_epoch(&p).unwrap(), 2);
    assert_eq!(alice.project_leaves(&p).unwrap().len(), 1);
    let later = alice
        .seal_for(ops::What::Operation, &p, ops::Scope::Project, o.to_bytes())
        .unwrap();
    assert_eq!(later.epoch, 2);
    assert!(bob.record_for(&p, ops::Scope::Project, 2).is_err());

    // Carol given access by the administrator: added by her KeyPackage, she reads back by the history links.
    let with_carol = [member(1), member(3)].into_iter().collect();
    let step = alice
        .project_stage(&p, Some(with_carol), &kps)
        .unwrap()
        .unwrap();
    assert!(project_publish(&mut log, &step));
    let rest = alice.project_confirm(&p).unwrap();
    assert!(carol
        .project_accept_welcome(&p, &rest.welcome.unwrap())
        .unwrap());
    assert_eq!(carol.project_epoch(&p).unwrap(), 3);
    let link = alice.project_history_link(&p, 3).unwrap();
    assert!(carol.project_learn_history(&p, &link).unwrap());
    let r = carol.record_for(&p, ops::Scope::Project, 2).unwrap();
    assert!(later.open_operation(r, &p).is_ok());
}

#[test]
fn a_project_welcome_by_no_administrator_of_the_team_is_refused() {
    let (mut relay, mut alice, _) = new_team(None);
    let mut bob = join(
        &mut relay,
        &mut alice,
        Purpose::NewMember(Role::Admin),
        member(2),
    );
    let mut carol = join(
        &mut relay,
        &mut alice,
        Purpose::NewMember(Role::Member),
        member(3),
    );
    sync(&relay, &mut [&mut alice, &mut bob, &mut carol]);
    let kps = key_packages(&[&alice, &bob, &carol]);
    let p = project(9);
    let mut log = Vec::new();
    let made = bob
        .create_project(p, [member(2), member(3)].into_iter().collect(), &kps)
        .unwrap();
    assert!(project_publish(&mut log, &made));
    let welcome = bob.project_confirm(&p).unwrap().welcome.unwrap();
    // Bob is no administrator any more when Carol reads his Welcome: he brings nobody in.
    publish(&mut relay, alice.set_role(member(2), Role::Member).unwrap());
    sync(&relay, &mut [&mut carol]);
    assert!(matches!(
        carol.project_accept_welcome(&p, &welcome),
        Err(Error::Policy(_))
    ));
    assert!(!carol.in_project(&p));
}

#[test]
fn a_project_commit_out_of_the_rules_is_refused() {
    let (mut relay, mut alice, _) = new_team(None);
    let mut bob = join(
        &mut relay,
        &mut alice,
        Purpose::NewMember(Role::Member),
        member(2),
    );
    let mut carol = join(
        &mut relay,
        &mut alice,
        Purpose::NewMember(Role::Member),
        member(3),
    );
    sync(&relay, &mut [&mut alice, &mut bob, &mut carol]);
    let kps = key_packages(&[&alice, &bob, &carol]);
    let p = project(8);
    let mut log = Vec::new();
    let made = alice
        .create_project(p, [member(1), member(2)].into_iter().collect(), &kps)
        .unwrap();
    assert!(project_publish(&mut log, &made));
    let rest = alice.project_confirm(&p).unwrap();
    assert!(bob
        .project_accept_welcome(&p, &rest.welcome.unwrap())
        .unwrap());
    // Bob, a member, cannot give Carol access.
    let all = [member(1), member(2), member(3)].into_iter().collect();
    assert!(matches!(
        bob.project_stage(&p, Some(all), &kps),
        Err(Error::NotAdmin)
    ));
    // He tries by MLS directly: Alice refuses the commit.
    let carol_kp = match decode(&kps[&carol.identity().device]).unwrap().extract() {
        MlsMessageBodyIn::KeyPackage(kp) => kp
            .validate(
                OpenMlsRustCrypto::default().crypto(),
                ProtocolVersion::Mls10,
            )
            .unwrap(),
        _ => unreachable!(),
    };
    let provider = &bob.provider;
    let group = bob.projects.get_mut(&p).unwrap().group.as_mut().unwrap();
    group.set_aad(0u64.to_be_bytes().to_vec());
    let bundle = group
        .commit_builder()
        .propose_adds(vec![carol_kp])
        .load_psks(provider.storage())
        .unwrap()
        .build(provider.rand(), provider.crypto(), &bob.signer, |_| true)
        .unwrap()
        .stage_commit(provider)
        .unwrap();
    let commit = encode(bundle.commit()).unwrap();
    assert!(matches!(
        alice.project_process_commit(&p, &commit),
        Err(Error::Policy(_))
    ));
}

// === SR2-09: the recovery and the escrow anchored on the team ===

/// A device whose leaf key is made of `seed` (the client keeps it in the keychain), to take an anchor's grant.
fn device_of(who: MemberId, seed: u8) -> (TeamDevice, [u8; 32]) {
    let seed = [seed; 32];
    let public = ed25519_dalek::SigningKey::from_bytes(&seed)
        .verifying_key()
        .to_bytes()
        .to_vec();
    let signer =
        SignatureKeyPair::from_raw(CIPHERSUITE.signature_algorithm(), seed.to_vec(), public);
    let provider = OpenMlsRustCrypto::default();
    let device = DeviceId::random(provider.rand()).unwrap();
    let identity = Identity {
        member: who,
        device,
        kind: DeviceKind::Device,
    };
    (TeamDevice::with_identity(provider, signer, identity), seed)
}

/// [`join`], for a device made by the test.
fn join_as(
    relay: &mut Relay,
    admin: &mut TeamDevice,
    purpose: Purpose,
    mut device: TeamDevice,
) -> TeamDevice {
    let link = admin
        .invite(purpose, NOW, DEFAULT_LIFETIME, SERVER)
        .unwrap();
    let link = InviteLink::parse(&link.to_url()).unwrap();
    let request = device.request_join(&link).unwrap();
    publish(relay, admin.admit(&request, &said(&device), NOW).unwrap());
    device
        .accept_welcome(&relay.welcomes[&link.id].clone())
        .unwrap();
    device
}

/// The GroupInfo of a device's current epoch, as a wrap holds it.
fn group_info_of(device: &mut TeamDevice) -> Vec<u8> {
    let (provider, signer, group) = device.mls();
    encode(
        &group
            .export_group_info(provider.crypto(), signer, true)
            .unwrap(),
    )
    .unwrap()
}

#[test]
fn a_recovery_follows_only_a_wrap_an_administrator_anchored_for_the_team() {
    let (mut relay, mut alice, recovery) = new_team(None);
    let mut bob = join(
        &mut relay,
        &mut alice,
        Purpose::NewMember(Role::Member),
        member(2),
    );
    let words = recovery.words().join(" ");
    let group_id = alice.group_id().unwrap();
    let team = alice.fingerprint().unwrap();
    let six = team.words().join(" ");
    let roster = alice.roster().unwrap();
    let provider = OpenMlsRustCrypto::default();
    let crypto = provider.crypto();
    let record = alice.record(alice.epoch().unwrap()).unwrap().clone();

    // Only an administrator's device holds the anchor.
    assert!(!bob.holds_anchor(&roster.recovery.anchor_key));
    assert!(alice.holds_anchor(&roster.recovery.anchor_key));
    let legit = relay.latest_recovery().unwrap().clone();
    assert!(bob.recovery_wrap_is_anchored(&legit).unwrap());

    // A group of a member's own, with the team's id and genesis (so the same fingerprint), the team's recovery key,
    // and the member as its administrator: its wrap is signed by an anchor that is not the words'.
    let mut fake = TeamDevice::new(member(2)).unwrap();
    let mut forged = roster.clone();
    forged.members.insert(member(2), Role::Admin);
    let made_up = Anchor::from_seed([0x66; 32]);
    forged.recovery.anchor_key = made_up.public();
    let group = MlsGroup::builder()
        .with_group_id(openmls::prelude::GroupId::from_slice(&group_id))
        .ciphersuite(CIPHERSUITE)
        .with_wire_format_policy(MIXED_CIPHERTEXT_WIRE_FORMAT_POLICY)
        .use_ratchet_tree_extension(true)
        .with_group_context_extensions(forged.to_extensions().unwrap())
        .with_capabilities(capabilities())
        .build(&fake.provider, &fake.signer, fake.credential_with_key())
        .unwrap();
    fake.group = Some(group);
    assert_eq!(fake.fingerprint().unwrap(), team);
    let fake_epoch: EpochRecord = alice.record(0).unwrap().clone();
    let fake_info = group_info_of(&mut fake);
    let by = recovery::WrapAuthor {
        group_id: &group_id,
        team,
        leaf: &fake.signer,
        anchor: &made_up,
    };
    let steered =
        RecoveryWrap::seal(crypto, &forged.recovery, &by, &fake_epoch, fake_info, None).unwrap();
    assert!(matches!(
        TeamDevice::recover(&words, &six, &steered, &group_id),
        Err(Error::Unanchored)
    ));
    assert!(!bob.recovery_wrap_is_anchored(&steered).unwrap());

    // The team's own group, its anchor (as if it had leaked), but signed by a member's leaf: refused too.
    let info = group_info_of(&mut bob);
    let anchor = recovery.anchor();
    let by_member = recovery::WrapAuthor {
        group_id: &group_id,
        team,
        leaf: &bob.signer,
        anchor: &anchor,
    };
    let record_now = bob.record(bob.epoch().unwrap()).unwrap().clone();
    let by_bob = RecoveryWrap::seal(
        crypto,
        &roster.recovery,
        &by_member,
        &record_now,
        info,
        None,
    )
    .unwrap();
    assert_eq!(record_now.epoch, record.epoch);
    assert!(matches!(
        TeamDevice::recover(&words, &six, &by_bob, &group_id),
        Err(Error::Unanchored)
    ));

    // Without its signatures, or with another leaf named: refused.
    let mut unsigned = legit.clone();
    unsigned.signed.anchor = vec![0; 64];
    unsigned.signed.signature = vec![0; 64];
    assert!(matches!(
        TeamDevice::recover(&words, &six, &unsigned, &group_id),
        Err(Error::Unanchored)
    ));
    let mut renamed = legit.clone();
    renamed.signed.signer = bob.signature_key();
    assert!(matches!(
        TeamDevice::recover(&words, &six, &renamed, &group_id),
        Err(Error::Unanchored)
    ));

    // Another team's wrap, or another team's six words: refused.
    let (other_relay, other, other_recovery) = new_team(None);
    let other_wrap = other_relay.latest_recovery().unwrap();
    let other_six = other.fingerprint().unwrap().words().join(" ");
    let other_id = other.group_id().unwrap();
    assert!(matches!(
        TeamDevice::recover(&words, &six, other_wrap, &other_id),
        Err(Error::OtherTeam)
    ));
    assert!(matches!(
        TeamDevice::recover(&words, &other_six, other_wrap, &other_id),
        Err(Error::Unanchored)
    ));
    assert!(matches!(
        TeamDevice::recover(
            &other_recovery.words().join(" "),
            &six,
            other_wrap,
            &other_id
        ),
        Err(Error::OtherTeam)
    ));
    // The six words of the sheet are typed back in any case; a wrong one is refused.
    let mut wrong = team.words();
    wrong[5] = if wrong[5] == "zoo" { "abandon" } else { "zoo" };
    assert!(matches!(
        TeamDevice::recover(&words, &wrong.join(" "), &legit, &group_id),
        Err(Error::OtherTeam)
    ));

    // The legitimate wrap, with the words and the six words: the team comes back, its members follow.
    let (rescue, publication) =
        TeamDevice::recover(&words, &six.to_uppercase(), &legit, &group_id).unwrap();
    assert_eq!(rescue.fingerprint().unwrap(), team);
    assert!(publication.recovery.is_some());
    publish(&mut relay, publication);
    sync(&relay, &mut [&mut bob, &mut alice]);
    assert_eq!(bob.epoch().unwrap(), rescue.epoch().unwrap());
}

#[test]
fn the_anchor_goes_to_the_administrators_devices_alone() {
    let (mut relay, mut alice, recovery) = new_team(None);
    let anchor_key = recovery.anchor().public();
    let (carol, carol_seed) = device_of(member(3), 3);
    let mut carol = join_as(
        &mut relay,
        &mut alice,
        Purpose::NewMember(Role::Admin),
        carol,
    );
    let (bob, bob_seed) = device_of(member(2), 2);
    let mut bob = join_as(
        &mut relay,
        &mut alice,
        Purpose::NewMember(Role::Member),
        bob,
    );
    sync(&relay, &mut [&mut carol]);

    // Alice seals the anchor for Carol, an administrator, and not for Bob, a member; Bob's device gives none.
    let grants = alice.anchor_grants(&Default::default()).unwrap();
    assert_eq!(grants.len(), 1);
    assert_eq!(grants[0].device, carol.identity().device.0);
    assert_eq!(grants[0].anchor, anchor_key);
    assert!(bob.anchor_grants(&Default::default()).unwrap().is_empty());
    let given = [(carol.identity().device.0, anchor_key.clone())]
        .into_iter()
        .collect();
    assert!(alice.anchor_grants(&given).unwrap().is_empty());

    // Bob cannot take Carol's grant; Carol can, and her commits then make anchored wraps.
    assert!(!bob.take_anchor(&grants[0], &bob_seed).unwrap());
    assert!(matches!(
        carol.take_anchor(&grants[0], &bob_seed),
        Err(Error::BadSignature)
    ));
    assert!(carol.take_anchor(&grants[0], &carol_seed).unwrap());
    assert!(!carol.take_anchor(&grants[0], &carol_seed).unwrap());
    let rotated = carol.rotate().unwrap();
    publish(&mut relay, rotated);
    sync(&relay, &mut [&mut alice, &mut bob]);
    let wrap = relay.latest_recovery().unwrap();
    assert_eq!(wrap.epoch, carol.epoch().unwrap());
    assert!(bob.recovery_wrap_is_anchored(wrap).unwrap());

    // The anchor stays in the device's saved state.
    let state = carol.saved_state();
    assert_eq!(state.anchors.len(), 1);
    assert!(!format!("{state:?}").contains(&hex::encode(recovery.anchor().seed())));

    // A member's commit leaves the wraps of its epoch to an administrator's device.
    let published = bob.rotate().unwrap();
    assert!(published.recovery.is_none());
    publish(&mut relay, published);
    sync(&relay, &mut [&mut alice, &mut carol]);
    assert!(relay.latest_recovery().unwrap().epoch < bob.epoch().unwrap());
    assert!(bob.current_wraps().unwrap().recovery.is_none());
    let current = alice.current_wraps().unwrap();
    assert_eq!(
        current.recovery.as_ref().unwrap().epoch,
        bob.epoch().unwrap()
    );
    publish(&mut relay, current);
    let (_, back) = TeamDevice::recover(
        &recovery.words().join(" "),
        &alice.fingerprint().unwrap().words().join(" "),
        relay.latest_recovery().unwrap(),
        &alice.group_id().unwrap(),
    )
    .unwrap();
    assert!(bob.process_commit(&back.commit.unwrap().1).is_ok());
}

#[test]
fn the_escrow_reads_only_what_an_administrator_anchored_for_the_team() {
    let crypto_provider = OpenMlsRustCrypto::default();
    let crypto = crypto_provider.crypto();
    let escrow = EscrowKey::generate(crypto, crypto_provider.rand(), "the CISO of ACME").unwrap();
    let (mut relay, mut alice, recovery) = new_team(Some(escrow.team_half()));
    let mut bob = join(
        &mut relay,
        &mut alice,
        Purpose::NewMember(Role::Member),
        member(2),
    );
    let group_id = alice.group_id().unwrap();
    let team = alice.fingerprint().unwrap();
    let roster = alice.roster().unwrap();

    // A member makes no escrow wrap; an administrator's device writes the one of the epoch.
    let published = bob.rotate().unwrap();
    assert!(published.escrow.is_none());
    publish(&mut relay, published);
    sync(&relay, &mut [&mut alice]);
    publish(&mut relay, alice.current_wraps().unwrap());
    let legit = relay.latest_escrow().unwrap().clone();
    assert_eq!(legit.epoch, bob.epoch().unwrap());
    assert!(escrow.open(crypto, &team, &group_id, &legit).is_ok());
    assert!(bob.escrow_wrap_is_anchored(&legit).unwrap());

    // Sealed to the escrow key by a member, with an anchor that is not the escrow's: refused.
    let record = bob.record(bob.epoch().unwrap()).unwrap().clone();
    let made_up = Anchor::from_seed([0x67; 32]);
    let mut public = roster.escrow.clone().unwrap();
    public.anchor_key = made_up.public();
    let by = recovery::WrapAuthor {
        group_id: &group_id,
        team,
        leaf: &bob.signer,
        anchor: &made_up,
    };
    let forged = EscrowWrap::seal(crypto, &public, &by, &record, &roster).unwrap();
    assert!(matches!(
        escrow.open(crypto, &team, &group_id, &forged),
        Err(Error::Unanchored)
    ));
    assert!(!bob.escrow_wrap_is_anchored(&forged).unwrap());

    // With the escrow's anchor (as if it had leaked) but a member's leaf: refused.
    let anchor = escrow.anchor();
    let by_member = recovery::WrapAuthor {
        group_id: &group_id,
        team,
        leaf: &bob.signer,
        anchor: &anchor,
    };
    let by_bob = EscrowWrap::seal(
        crypto,
        roster.escrow.as_ref().unwrap(),
        &by_member,
        &record,
        &roster,
    )
    .unwrap();
    assert!(matches!(
        escrow.open(crypto, &team, &group_id, &by_bob),
        Err(Error::Unanchored)
    ));

    // Another team's fingerprint: refused.
    let (_, other, _) = new_team(None);
    assert!(matches!(
        escrow.open(crypto, &other.fingerprint().unwrap(), &group_id, &legit),
        Err(Error::OtherTeam)
    ));

    // A recovery keeps the escrow anchor: the recovered team goes on sealing to the organisation.
    let (rescue, publication) = TeamDevice::recover(
        &recovery.words().join(" "),
        &team.words().join(" "),
        relay.latest_recovery().unwrap(),
        &group_id,
    )
    .unwrap();
    let sealed = publication.escrow.unwrap();
    assert_eq!(sealed.epoch, rescue.epoch().unwrap());
    assert!(escrow.open(crypto, &team, &group_id, &sealed).is_ok());
}

/// SR2-08: the six words of an admission are the same on the invitee's screen (from the KeyPackage it made) and on
/// the inviting one (from the request it checked), and they are kept while the invitee waits.
#[test]
fn the_admission_code_is_the_same_on_both_screens() {
    let (mut relay, mut alice, _) = new_team(None);
    let link = alice
        .invite(
            Purpose::NewMember(Role::Member),
            NOW,
            DEFAULT_LIFETIME,
            SERVER,
        )
        .unwrap();
    let link = InviteLink::parse(&link.to_url()).unwrap();
    let mut bob = TeamDevice::new(member(2)).unwrap();
    assert!(bob.join_code().is_none());
    let request = bob.request_join(&link).unwrap();
    let shown = alice.check_request(&request, NOW).unwrap();
    assert_eq!(Some(shown.code), bob.join_code());
    assert_eq!(shown.code.words().len(), 6);
    assert_eq!(shown.invitation, link.id);
    assert_eq!(shown.joiner.member, member(2));
    assert_eq!(shown.purpose, Purpose::NewMember(Role::Member));
    // Kept with the device's state, for its screen after a restart.
    assert_eq!(bob.saved_state().join_code, Some(shown.code.0));
    // The words of another invitation, for the same KeyPackage, are others.
    assert_ne!(
        AdmissionCode::of(&[0; 16], &request.key_package),
        shown.code
    );
    // Confirmed: Bob is in, and his screen no longer shows a code.
    let words = shown.code.words().join(" ").to_uppercase();
    publish(&mut relay, alice.admit(&request, &words, NOW).unwrap());
    bob.accept_welcome(&relay.welcomes[&link.id]).unwrap();
    assert!(bob.join_code().is_none());
    assert_eq!(bob.saved_state().join_code, None);
}

/// SR2-08: whoever has the link (it leaked, or the server read it) makes a request whose MAC passes, but its
/// KeyPackage is its own: its six words are not those of the invitee's screen, and the device does not admit it with
/// the invitee's words. The person who invites says they differ: the invitation is cancelled, no one comes in by it.
#[test]
fn a_key_package_put_in_the_invitees_place_has_other_words_and_is_refused() {
    let (_, mut alice, _) = new_team(None);
    let link = alice
        .invite(
            Purpose::NewMember(Role::Member),
            NOW,
            DEFAULT_LIFETIME,
            SERVER,
        )
        .unwrap();
    let mut bob = TeamDevice::new(member(2)).unwrap();
    let request = bob.request_join(&link).unwrap();
    let mut intruder = TeamDevice::new(member(9)).unwrap();
    let stolen = intruder
        .request_join(&InviteLink::parse(&link.to_url()).unwrap())
        .unwrap();
    // Its MAC passes: the link is all it takes for that.
    let shown = alice.check_request(&stolen, NOW).unwrap();
    assert_ne!(shown.code.words().join(" "), said(&bob));
    // A KeyPackage changed by a byte: its signature no longer holds.
    let mut tampered = request.clone();
    let last = tampered.key_package.len() - 1;
    tampered.key_package[last] ^= 1;
    tampered.mac = join_mac(&link.secret, &link.id, &tampered.key_package);
    assert!(alice.check_request(&tampered, NOW).is_err());
    // Bob's words, for the intruder's request: not admitted, and nothing staged.
    assert!(matches!(
        alice.admit(&stolen, &said(&bob), NOW),
        Err(Error::Invitation(InvitationError::CodeMismatch))
    ));
    // Nor with no words, or five.
    assert!(matches!(
        alice.admit(&stolen, "", NOW),
        Err(Error::Invitation(InvitationError::CodeMismatch))
    ));
    let five = shown.code.words()[..5].join(" ");
    assert!(matches!(
        alice.admit(&stolen, &five, NOW),
        Err(Error::Invitation(InvitationError::CodeMismatch))
    ));
    assert!(!alice.saved_state().invitations[0].used);
    // The words differ: refused, the invitation cancelled. Neither request comes in any more, whatever the words.
    alice.refuse_invitation(&link.id).unwrap();
    let kept = &alice.saved_state().invitations[0];
    assert!(kept.used && kept.refused);
    for (r, words) in [(&request, said(&bob)), (&stolen, code_of(&stolen))] {
        assert!(matches!(
            alice.check_request(r, NOW),
            Err(Error::Invitation(InvitationError::Refused))
        ));
        assert!(matches!(
            alice.admit(r, &words, NOW),
            Err(Error::Invitation(InvitationError::Refused))
        ));
    }
    assert!(matches!(
        alice.refuse_invitation(&[3; 16]),
        Err(Error::Invitation(InvitationError::Unknown))
    ));
}

/// A commit of `device` made by raw MLS, past the API's checks (what a pirate's client would send): its adds, its
/// roster, the scope its authenticated data says.
pub(crate) fn raw_commit(
    device: &mut TeamDevice,
    adds: Vec<KeyPackage>,
    roster: Option<Roster>,
    scope: CommitScope,
) -> Vec<u8> {
    let (provider, signer, group) = device.mls();
    group.clear_pending_commit(provider.storage()).unwrap();
    group.set_aad(scope.team_aad());
    let mut builder = group.commit_builder().force_self_update(true);
    if !adds.is_empty() {
        builder = builder.propose_adds(adds);
    }
    if let Some(r) = roster {
        builder = builder
            .propose_group_context_extensions(r.to_extensions().unwrap())
            .unwrap();
    }
    let bundle = builder
        .load_psks(provider.storage())
        .unwrap()
        .build(provider.rand(), provider.crypto(), signer, |_| true)
        .unwrap()
        .stage_commit(provider)
        .unwrap();
    let bytes = encode(bundle.commit()).unwrap();
    group.clear_pending_commit(provider.storage()).unwrap();
    bytes
}

/// OE-1: what each role signs. A machine of the team signs its own devices and the content, nothing else.
#[test]
fn the_table_of_what_each_role_signs() {
    use crate::policy::{may_sign, Act};
    let all = [
        Act::Member,
        Act::Role,
        Act::Setting,
        Act::Breaker,
        Act::PrivatePlugin,
        Act::Invitation,
        Act::OwnDevices,
        Act::Content,
    ];
    assert!(all.iter().all(|a| may_sign(Role::Admin, *a)));
    let service: Vec<Act> = all
        .iter()
        .copied()
        .filter(|a| may_sign(Role::Service, *a))
        .collect();
    assert_eq!(service, vec![Act::OwnDevices, Act::Content]);
    let member: Vec<Act> = all
        .iter()
        .copied()
        .filter(|a| may_sign(Role::Member, *a))
        .collect();
    assert_eq!(
        member,
        vec![Act::PrivatePlugin, Act::OwnDevices, Act::Content]
    );
    assert!(!Role::Service.is_person());
    assert!(Role::Member.is_person() && Role::Admin.is_person());
}

/// OE-1: a machine of the team enters by an administrator's invitation under the role of service; it reads and writes
/// the content, adds its own devices, and every other commit of it is refused by the other devices, even made by raw
/// MLS (a member added, a role changed, itself made an administrator).
#[test]
fn a_machine_of_the_team_signs_its_own_devices_and_the_content_only() {
    let (mut relay, mut alice, _) = new_team(None);
    let mut bob = join(
        &mut relay,
        &mut alice,
        Purpose::NewMember(Role::Member),
        member(2),
    );
    let mut machine = join(
        &mut relay,
        &mut alice,
        Purpose::NewMember(Role::Service),
        member(7),
    );
    sync(&relay, &mut [&mut bob]);
    let roster = alice.roster().unwrap();
    assert_eq!(roster.role(&member(7)), Some(Role::Service));
    assert_eq!(roster.services().collect::<Vec<_>>(), vec![&member(7)]);
    assert_eq!(roster.admins(), 1, "a machine is no administrator");
    assert!(!machine.is_admin().unwrap());
    assert_eq!(machine.commit_scope().unwrap(), CommitScope::Own);

    // The content, both ways.
    let note = alice.seal(project(1), object(1), 1, b"DEM-4").unwrap();
    assert_eq!(machine.open(&note).unwrap(), b"DEM-4");
    let reply = machine
        .seal(project(1), object(2), 1, b"taken by the machine")
        .unwrap();
    assert_eq!(bob.open(&reply).unwrap(), b"taken by the machine");

    // The API refuses it what it never signs.
    assert!(matches!(
        machine.invite(
            Purpose::NewMember(Role::Member),
            NOW,
            DEFAULT_LIFETIME,
            SERVER
        ),
        Err(Error::NotAdmin)
    ));
    assert!(matches!(
        machine.invite(Purpose::OwnDevice(member(2)), NOW, DEFAULT_LIFETIME, SERVER),
        Err(Error::NotAdmin)
    ));
    assert!(matches!(
        machine.set_role(member(7), Role::Admin),
        Err(Error::NotAdmin)
    ));
    assert!(matches!(
        machine.remove_member(member(2)),
        Err(Error::NotAdmin)
    ));

    // By raw MLS: Mallory added (an invitation answered), the machine made an administrator, a member taken out of
    // the roster. The other devices refuse each, whatever the scope says.
    let mallory = outsider_key_package(member(9));
    for scope in [CommitScope::Own, CommitScope::Admin] {
        let commit = raw_commit(&mut machine, vec![mallory.clone()], None, scope);
        assert!(matches!(
            alice.process_commit(&commit),
            Err(Error::Policy(_))
        ));
        assert!(matches!(bob.process_commit(&commit), Err(Error::Policy(_))));
    }
    let mut admin = machine.roster().unwrap();
    admin.members.insert(member(7), Role::Admin);
    let mut fewer = machine.roster().unwrap();
    fewer.members.remove(&member(2));
    for roster in [admin, fewer] {
        for scope in [CommitScope::Own, CommitScope::Admin] {
            let commit = raw_commit(&mut machine, Vec::new(), Some(roster.clone()), scope);
            assert!(matches!(
                alice.process_commit(&commit),
                Err(Error::Policy(_))
            ));
            assert!(matches!(bob.process_commit(&commit), Err(Error::Policy(_))));
        }
    }
    assert_eq!(
        alice.roster().unwrap().role(&member(7)),
        Some(Role::Service)
    );

    // Its own other device: taken, by a commit that says it is its own.
    let mut machine2 = join(
        &mut relay,
        &mut machine,
        Purpose::OwnDevice(member(7)),
        member(7),
    );
    sync(&relay, &mut [&mut alice, &mut bob]);
    assert_eq!(machine2.identity().member, member(7));
    assert_eq!(alice.epoch().unwrap(), machine2.epoch().unwrap());
    let sealed = machine2.seal(project(1), object(3), 1, b"second").unwrap();
    assert_eq!(alice.open(&sealed).unwrap(), b"second");

    // Removed as a member is: its devices go with it, and it reads nothing of the next epoch.
    publish(&mut relay, alice.remove_member(member(7)).unwrap());
    let last = relay.commits.last().unwrap().clone();
    assert_eq!(machine.process_commit(&last).unwrap(), Processed::Removed);
    assert_eq!(machine2.process_commit(&last).unwrap(), Processed::Removed);
    sync(&relay, &mut [&mut bob]);
    let after = alice.seal(project(1), object(4), 1, b"after").unwrap();
    assert!(machine.open(&after).is_err());
    assert_eq!(bob.open(&after).unwrap(), b"after");
}

/// OE-1: the role of service is given at the entry only. An administrator neither makes a person a machine nor a
/// machine a person: refused by the API, and by every device when the commit is made by raw MLS.
#[test]
fn the_role_of_service_never_changes() {
    let (mut relay, mut alice, _) = new_team(None);
    let mut bob = join(
        &mut relay,
        &mut alice,
        Purpose::NewMember(Role::Member),
        member(2),
    );
    let mut machine = join(
        &mut relay,
        &mut alice,
        Purpose::NewMember(Role::Service),
        member(7),
    );
    sync(&relay, &mut [&mut bob]);
    for (who, role) in [
        (member(7), Role::Admin),
        (member(7), Role::Member),
        (member(2), Role::Service),
    ] {
        assert!(matches!(alice.set_role(who, role), Err(Error::Policy(_))));
    }
    for (who, role) in [
        (member(7), Role::Admin),
        (member(2), Role::Service),
        (member(1), Role::Service),
    ] {
        let mut roster = alice.roster().unwrap();
        roster.members.insert(who, role);
        if who == member(1) {
            roster.members.insert(member(2), Role::Admin);
        }
        let commit = raw_commit(&mut alice, Vec::new(), Some(roster), CommitScope::Admin);
        assert!(matches!(bob.process_commit(&commit), Err(Error::Policy(_))));
        assert!(matches!(
            machine.process_commit(&commit),
            Err(Error::Policy(_))
        ));
    }
    // An administrator still changes a person's role.
    publish(&mut relay, alice.set_role(member(2), Role::Admin).unwrap());
    sync(&relay, &mut [&mut bob, &mut machine]);
    assert_eq!(
        machine.roster().unwrap().role(&member(2)),
        Some(Role::Admin)
    );
    assert_eq!(
        machine.roster().unwrap().role(&member(7)),
        Some(Role::Service)
    );
}

/// TU-2: the last administrator does not leave the role; with another named first, they do.
#[test]
fn the_last_administrator_keeps_the_role() {
    let (mut relay, mut alice, _) = new_team(None);
    let mut bob = join(
        &mut relay,
        &mut alice,
        Purpose::NewMember(Role::Member),
        member(2),
    );
    assert!(matches!(
        alice.set_role(member(1), Role::Member),
        Err(Error::LastAdmin)
    ));
    publish(&mut relay, alice.set_role(member(2), Role::Admin).unwrap());
    sync(&relay, &mut [&mut bob]);
    publish(&mut relay, bob.set_role(member(1), Role::Member).unwrap());
    sync(&relay, &mut [&mut alice]);
    assert_eq!(alice.roster().unwrap().role(&member(1)), Some(Role::Member));
    assert!(matches!(
        bob.set_role(member(2), Role::Member),
        Err(Error::LastAdmin)
    ));
}

// === ESC-917: a device is in the group once ===

/// A device of `who` whose leaf says the id of another device.
fn under_the_id_of(who: MemberId, device: DeviceId) -> TeamDevice {
    TeamDevice::with_identity(
        OpenMlsRustCrypto::default(),
        SignatureKeyPair::new(CIPHERSUITE.signature_algorithm()).unwrap(),
        Identity {
            member: who,
            device,
            kind: DeviceKind::Device,
        },
    )
}

fn key_package_of(device: &mut TeamDevice, admin: &TeamDevice) -> KeyPackage {
    let bytes = device.new_key_package().unwrap();
    admin.validate_key_package(&bytes).unwrap()
}

/// Nobody adds a leaf under the id of a device of the group, their own devices included: every device refuses the
/// commit. The id of a device that left may come back.
#[test]
fn a_device_is_never_added_under_the_id_of_another() {
    let (mut relay, mut alice, _) = new_team(None);
    let newcomer = |n: u8| (Purpose::NewMember(Role::Member), member(n));
    let (to, who) = newcomer(2);
    let mut bob = join(&mut relay, &mut alice, to, who);
    let (to, who) = newcomer(3);
    let mut carol = join(&mut relay, &mut alice, to, who);
    sync(&relay, &mut [&mut alice, &mut bob, &mut carol]);
    let epoch = alice.epoch().unwrap();

    // Past the API's checks, by a member then by an administrator.
    for taken in [carol.identity().device, bob.identity().device] {
        let mut false_leaf = under_the_id_of(member(2), taken);
        let kp = key_package_of(&mut false_leaf, &alice);
        for (by, scope) in [
            (&mut bob, CommitScope::Own),
            (&mut alice, CommitScope::Admin),
        ] {
            let commit = raw_commit(by, vec![kp.clone()], None, scope);
            assert!(matches!(
                carol.process_commit(&commit),
                Err(Error::Policy(_))
            ));
        }
    }
    // Two of one commit.
    let free = DeviceId([0x77; 16]);
    let two = [(); 2].map(|_| key_package_of(&mut under_the_id_of(member(2), free), &alice));
    let commit = raw_commit(&mut bob, two.to_vec(), None, CommitScope::Own);
    assert!(matches!(
        carol.process_commit(&commit),
        Err(Error::Policy(_))
    ));
    assert_eq!(carol.epoch().unwrap(), epoch);

    // By an invitation: said before it is spent.
    let link = bob
        .invite(Purpose::OwnDevice(member(2)), NOW, DEFAULT_LIFETIME, SERVER)
        .unwrap();
    let mut false_leaf = under_the_id_of(member(2), carol.identity().device);
    let request = false_leaf.request_join(&link).unwrap();
    let admitted = bob.admit(&request, &said(&false_leaf), NOW);
    assert!(matches!(
        admitted,
        Err(Error::Invitation(InvitationError::DeviceInTeam))
    ));
    assert!(bob.check_request(&request, NOW).is_ok());

    // Carol's device gone, its id comes back with another leaf.
    publish(&mut relay, alice.remove_member(member(3)).unwrap());
    sync(&relay, &mut [&mut alice, &mut bob]);
    let again = under_the_id_of(member(4), carol.identity().device);
    let to = Purpose::NewMember(Role::Member);
    let again = join_as(&mut relay, &mut alice, to, again);
    assert_eq!(again.identity().device, carol.identity().device);
}

/// The same in the group of a project: a leaf of the team is not added beside the one of before that bears its id.
#[test]
fn a_device_is_never_added_twice_to_a_project() {
    let (mut relay, mut alice, _) = new_team(None);
    let to = || Purpose::NewMember(Role::Member);
    let mut bob = join(&mut relay, &mut alice, to(), member(2));
    let mut dave = join(&mut relay, &mut alice, to(), member(4));
    sync(&relay, &mut [&mut alice, &mut bob, &mut dave]);
    let p = project(8);
    let kps = key_packages(&[&alice, &bob, &dave]);
    let mut log = Vec::new();
    let all: std::collections::BTreeSet<_> =
        [member(1), member(2), member(4)].into_iter().collect();
    let made = alice.create_project(p, all, &kps).unwrap();
    assert!(project_publish(&mut log, &made));
    let welcome = alice.project_confirm(&p).unwrap().welcome.unwrap();
    assert!(dave.project_accept_welcome(&p, &welcome).unwrap());

    // Bob's device leaves the team and comes back with another leaf: the project still has the one of before.
    let device = bob.identity().device;
    publish(&mut relay, alice.remove_device(device).unwrap());
    let again = under_the_id_of(member(2), device);
    let again = join_as(&mut relay, &mut alice, Purpose::OwnDevice(member(2)), again);
    sync(&relay, &mut [&mut alice, &mut dave]);
    let kps = key_packages(&[&again]);
    let kp = alice.validate_key_package(&kps[&device]).unwrap();
    let provider = &alice.provider;
    let group = alice.projects.get_mut(&p).unwrap().group.as_mut().unwrap();
    group.set_aad(crate::project::project_aad(
        dave.epoch().unwrap(),
        CommitScope::Admin,
    ));
    let bundle = group
        .commit_builder()
        .propose_adds(vec![kp])
        .load_psks(provider.storage())
        .unwrap()
        .build(provider.rand(), provider.crypto(), &alice.signer, |_| true)
        .unwrap()
        .stage_commit(provider)
        .unwrap();
    let commit = encode(bundle.commit()).unwrap();
    let Err(Error::Policy(why)) = dave.project_process_commit(&p, &commit) else {
        panic!("the commit is refused by the rules");
    };
    assert!(why.contains("under the id of another"), "{why}");
}
