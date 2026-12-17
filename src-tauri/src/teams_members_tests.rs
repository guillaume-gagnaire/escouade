//! TU-2 against the real `escouade-team-server`: the members of the team (their names, their devices with their type
//! and their last passage, their role), and a role changed by an administrator, refused to a member, the last
//! administrator kept.

use std::sync::Arc;

use escouade_team::crypto::DeviceId;
use escouade_team::team::DeviceType;
use escouade_team::wire;

use crate::integrations::secrets::MemoryStore;
use crate::teams::{say, TeamMemberView, Teams};
use crate::teams_tests::{let_in, server, teams};

fn today() -> i64 {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    now.div_euclid(86_400) * 86_400
}

/// Writes this device's name and type in the project, and sends it.
async fn introduce(
    t: &Teams,
    id: &str,
    project: escouade_team::crypto::ProjectId,
    name: &str,
    kind: DeviceType,
) {
    let team = t.team(id).unwrap();
    let mut t = team.lock().await;
    t.follow(project).unwrap();
    t.sync_project(project).await.unwrap();
    assert!(t.set_name(project, name).unwrap());
    assert!(t.set_device_type(project, kind).unwrap());
    // Said once: written again only when it changes.
    assert!(!t.set_device_type(project, kind).unwrap());
    t.flush_project(project).await.unwrap();
}

fn me(list: &[TeamMemberView]) -> &TeamMemberView {
    list.iter().find(|m| m.me).unwrap()
}

/// A gesture of the user, as the window's: patient with the server's 429s (`equipe-geste-patient-429`). The Mac empties
/// the device's bucket (80 requests, 20 a second) before the test ends: its reads wait for the server, never fail on a 429.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_members_their_devices_types_last_passage_and_roles() {
    escouade_team::client::patiently(async {
        let (server, host, task, dir) = server().await;
        let store = Arc::new(MemoryStore::default());
        let alice = teams(&dir.path().join("a"), store.clone());
        let bob = teams(&dir.path().join("b"), store.clone());
        let phone = teams(&dir.path().join("b2"), store.clone());
        let token = server.new_team_token().await.unwrap();
        let id = alice
            .create(&host, &token, "ACME", None)
            .await
            .unwrap()
            .team
            .id;
        let invite = alice.invite(&id, "member", None).await.unwrap();
        bob.join(&invite.url, "").await.unwrap();
        let_in(&alice, &bob, &id).await;
        // Bob's second device, by his own link.
        let own = bob.own_device(&id).await.unwrap();
        // Its token is registered on the server by an administrator’s reading.
        alice.sync(&id).await.unwrap();
        phone.join(&own.url, "").await.unwrap();
        let_in(&bob, &phone, &id).await;
        alice.sync(&id).await.unwrap();

        // Two people, three devices, from the signed journal; no name nor type said yet.
        let list = alice.members(&id).await.unwrap();
        assert_eq!(list.len(), 2);
        let a = me(&list);
        let b = list.iter().find(|m| !m.me).unwrap();
        assert_eq!((a.role.as_str(), b.role.as_str()), ("admin", "member"));
        assert_eq!((a.devices.len(), b.devices.len()), (1, 2));
        assert!(a.devices[0].me && !b.devices.iter().any(|d| d.me));
        assert!(a.name.is_none() && b.name.is_none());
        assert!(list
            .iter()
            .flat_map(|m| &m.devices)
            .all(|d| d.kind == "unknown"));
        // The last passage: the day of each device's last session, the same for all three today.
        assert!(
            list.iter()
                .flat_map(|m| &m.devices)
                .all(|d| d.last_seen == Some(today())),
            "{list:?}"
        );

        // A project of the team where each device writes its name and type.
        let project = {
            let team = alice.team(&id).unwrap();
            let mut t = team.lock().await;
            let p = t.create_project(None).await.unwrap();
            t.sync_project(p).await.unwrap();
            p
        };
        introduce(&alice, &id, project, "Alice", DeviceType::Desktop).await;
        introduce(&bob, &id, project, "Bob", DeviceType::Desktop).await;
        introduce(&phone, &id, project, "Bob", DeviceType::Phone).await;
        {
            let team = alice.team(&id).unwrap();
            team.lock().await.sync_project(project).await.unwrap();
        }
        let list = alice.members(&id).await.unwrap();
        let a = me(&list);
        let b = list.iter().find(|m| !m.me).unwrap();
        assert_eq!(a.name.as_deref(), Some("Alice"));
        assert_eq!(b.name.as_deref(), Some("Bob"));
        assert_eq!(a.devices[0].kind, "desktop");
        let mut kinds: Vec<&str> = b.devices.iter().map(|d| d.kind.as_str()).collect();
        kinds.sort();
        assert_eq!(kinds, ["desktop", "phone"]);
        // A member reads the same list, seen from their side.
        let seen_by_bob = bob.members(&id).await.unwrap();
        assert_eq!(me(&seen_by_bob).name.as_deref(), Some("Bob"));
        assert_eq!(me(&seen_by_bob).devices.len(), 2);
        task.abort();
    })
    .await;
}

/// Patient with the server’s 429s (`equipe-geste-patient-429`): on the Mac, the journal of a role changed was refused by a
/// 429 (CI 49157986237), passed on its second try.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_role_is_changed_by_an_administrator_and_the_last_one_stays() {
    escouade_team::client::patiently(async {
        let (server, host, task, dir) = server().await;
        let store = Arc::new(MemoryStore::default());
        let alice = teams(&dir.path().join("a"), store.clone());
        let bob = teams(&dir.path().join("b"), store.clone());
        let token = server.new_team_token().await.unwrap();
        let id = alice
            .create(&host, &token, "ACME", None)
            .await
            .unwrap()
            .team
            .id;
        let invite = alice.invite(&id, "member", None).await.unwrap();
        bob.join(&invite.url, "").await.unwrap();
        let_in(&alice, &bob, &id).await;
        alice.sync(&id).await.unwrap();
        let list = alice.members(&id).await.unwrap();
        let a = me(&list).id.clone();
        let b = list.iter().find(|m| !m.me).unwrap().id.clone();

        // A member changes no role.
        let refused = bob.set_role(&id, &a, "member").await.unwrap_err();
        assert!(refused.contains("Seul un administrateur"), "{refused}");
        // The last administrator does not leave the role, said in words.
        let refused = alice.set_role(&id, &a, "member").await.unwrap_err();
        assert!(refused.contains("dernier administrateur"), "{refused}");
        // No role but administrator and member (no « Lecteur » in this lot), nobody outside the team.
        assert!(alice
            .set_role(&id, &b, "reader")
            .await
            .unwrap_err()
            .contains("administrateur"));
        assert!(alice
            .set_role(&id, &"00".repeat(16), "admin")
            .await
            .unwrap_err()
            .contains("pas de l’équipe"));

        // Alice makes Bob an administrator: an entry of the signed journal, the server follows.
        let view = alice.set_role(&id, &b, "admin").await.unwrap();
        assert_eq!(view.last_error, None, "the server follows the journal");
        assert_eq!(view.admins, 2);
        assert_eq!(bob.sync(&id).await.unwrap().role, "admin");
        let bob_device = {
            let team = bob.team(&id).unwrap();
            let t = team.lock().await;
            t.identity().device
        };
        let on_server = |devices: &[wire::DeviceInfo], d: DeviceId| {
            devices.iter().find(|x| x.id == d.0).unwrap().role
        };
        let devices = {
            let team = alice.team(&id).unwrap();
            let t = team.lock().await;
            t.client().devices().await.unwrap()
        };
        assert_eq!(on_server(&devices, bob_device), wire::Role::Admin);

        // Bob then makes Alice a member; he is now the last one, and stays.
        let view = bob.set_role(&id, &a, "member").await.unwrap();
        assert_eq!(view.last_error, None, "the server follows the journal");
        assert_eq!(alice.sync(&id).await.unwrap().role, "member");
        let refused = bob.set_role(&id, &b, "member").await.unwrap_err();
        assert!(refused.contains("dernier administrateur"), "{refused}");
        let list = bob.members(&id).await.unwrap();
        assert_eq!(me(&list).role, "admin");
        assert_eq!(list.iter().find(|m| !m.me).unwrap().role, "member");

        // The server's own refusal (`409 last_admin`) comes in the same words.
        let team = bob.team(&id).unwrap();
        let t = team.lock().await;
        // The founder of a team made by the test server (`new_team_token`, an account whose key no one holds) stays an
        // administrator on the server beside the roster's, until teams are made from Escouade (MT-4): made a member first,
        // Bob is then the server's last one.
        let devices = t.client().devices().await.unwrap();
        let in_group: Vec<[u8; 16]> = t
            .members()
            .unwrap()
            .into_iter()
            .flat_map(|(_, _, devices)| devices.into_iter().map(|d| d.0))
            .collect();
        for d in devices
            .iter()
            .filter(|d| d.role == wire::Role::Admin && !d.revoked)
        {
            let id: [u8; 16] = d.id.as_slice().try_into().unwrap();
            if !in_group.contains(&id) {
                t.client().set_role(&id, wire::Role::Member).await.unwrap();
            }
        }
        let e = t
            .client()
            .set_role(&bob_device.0, wire::Role::Member)
            .await
            .unwrap_err();
        assert_eq!(e.code(), Some("last_admin"));
        assert!(say(&e.into()).contains("dernier administrateur"));
        drop(t);
        task.abort();
    })
    .await;
}

/// Readings in a row, until the server refuses the device one and its client waits.
async fn made_to_wait(of: &Teams, id: &str) {
    let shared = of.team(id).unwrap();
    let waits = || async { shared.lock().await.client().rate_wait().is_some() };
    for _ in 0..400 {
        if waits().await {
            return;
        }
        let _ = of.sync(id).await;
    }
    assert!(waits().await, "the server never asked the device to wait");
}

/// ESC-897: « Les mots sont les mêmes » while the server makes the device wait lets the person in all the same: the
/// gesture waits the 429 out. Impatient, one of its readings was refused at once (the CI's Mac).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_admission_confirmed_while_the_server_makes_the_device_wait_lets_the_person_in() {
    let (server, host, _task, dir) = crate::teamboard::tests::server_with(|c| {
        c.rates.per_device = escouade_team_server::config::Rate {
            per_second: 1.0,
            burst: 400.0,
        }
    })
    .await;
    let store = Arc::new(MemoryStore::default());
    let alice = teams(&dir.path().join("a"), store.clone());
    let bob = teams(&dir.path().join("b"), store.clone());
    let token = server.new_team_token().await.unwrap();
    let id = alice
        .create(&host, &token, "ACME", None)
        .await
        .unwrap()
        .team
        .id;
    let invite = alice.invite(&id, "member", None).await.unwrap();
    bob.join(&invite.url, "").await.unwrap();
    let shown = alice.sync(&id).await.unwrap().admissions;
    assert_eq!(shown.len(), 1);
    made_to_wait(&alice, &id).await;

    let after = alice
        .admit(&id, &shown[0].invitation, &shown[0].words)
        .await
        .unwrap();
    assert!(after.admissions.is_empty());
    assert!(bob.sync(&id).await.unwrap().joined);
}

/// ESC-72: opening « Membres » while the server makes the device wait (its bucket emptied by what it just did, as on
/// the CI's Mac) still shows each device's last passage: the reading waits the 429 out. Impatient, it was refused at
/// once and the window showed no passage at all, the last ones read being none the first time. Alice's device gets
/// one request a second once her bucket is empty.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_members_read_while_the_server_makes_the_device_wait_have_their_last_passage() {
    let (server, host, _task, dir) = crate::teamboard::tests::server_with(|c| {
        c.rates.per_device = escouade_team_server::config::Rate {
            per_second: 1.0,
            burst: 400.0,
        }
    })
    .await;
    let store = Arc::new(MemoryStore::default());
    let alice = teams(&dir.path().join("a"), store.clone());
    let bob = teams(&dir.path().join("b"), store.clone());
    let token = server.new_team_token().await.unwrap();
    let id = alice
        .create(&host, &token, "ACME", None)
        .await
        .unwrap()
        .team
        .id;
    let invite = alice.invite(&id, "member", None).await.unwrap();
    bob.join(&invite.url, "").await.unwrap();
    let_in(&alice, &bob, &id).await;
    made_to_wait(&alice, &id).await;

    let list = alice.members(&id).await.unwrap();
    assert_eq!(list.len(), 2);
    assert!(
        list.iter()
            .flat_map(|m| &m.devices)
            .all(|d| d.last_seen == Some(today())),
        "{list:?}"
    );
}
