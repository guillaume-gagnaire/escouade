//! One account, several teams of one server (protocol 2, MT-3, `docs/TEAM-MULTI.md` §3 and §6.7): the device enters
//! each team with the same key of its account, signs in once, holds one live connection, whose frames go to their own
//! team alone; each team keeps its own MLS keys, its own state and its own projects, and nothing of one team passes to
//! another on the client, even from a server that lies.

mod common;

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use common::*;
use escouade_team::client::patiently;
use escouade_team::crypto::Role;
use escouade_team::wire::Entry;
use escouade_team::{LiveEvent, LiveFeed, Team, Vault};

/// The keys a device keeps for a team, as the keychain holds them (hexadecimal).
fn keys_of(place: &Place, team: &Team) -> serde_json::Value {
    let text = place
        .keychain
        .entry(&Vault::name(&team.id(), "keys"))
        .expect("the team's keys are in the keychain");
    serde_json::from_str(&text).unwrap()
}

/// The events of a feed for `wait`, once it is quiet.
async fn drain(feed: &mut LiveFeed, wait: Duration) -> Vec<LiveEvent> {
    let mut out = Vec::new();
    while let Ok(Some(e)) = tokio::time::timeout(wait, feed.next()).await {
        out.push(e);
    }
    out
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn one_device_enters_two_teams_with_one_account_and_one_session() {
    let w = World::new().await;
    let pa = w.place();
    let a = w.create(&pa, member(1)).await;
    let b = w.create(&pa, member(11)).await;
    assert_ne!(a.id(), b.id());

    // One device of one account: the same id in both teams, one session of the server.
    assert_eq!(a.identity().device, b.identity().device);
    assert!(Arc::ptr_eq(a.client().server(), b.client().server()));
    assert_eq!(pa.servers.len(), 1, "one session per server");
    let servers: Vec<String> = pa
        .keychain
        .names()
        .into_iter()
        .filter(|n| n.starts_with("escouade-team.server."))
        .collect();
    assert_eq!(servers, vec![Vault::server_name("team.example.org")]);

    // Each team its own keys: the server's key is the account's, the MLS leaf and the state's key are the team's.
    let (ka, kb) = (keys_of(&pa, &a), keys_of(&pa, &b));
    assert_eq!(ka["auth"], kb["auth"], "the account's key, for the server");
    assert_ne!(ka["mls"], kb["mls"], "an MLS leaf per team");
    assert_ne!(ka["state_key"], kb["state_key"], "a state per team");
    assert_eq!(
        (ka["protocol"].as_u64(), kb["protocol"].as_u64()),
        (Some(2), Some(2))
    );
    assert_ne!(a.folder(), b.folder());

    // `GET /v2/me`: the account, its one device, its two teams.
    let me = Team::account(&pa.setup())
        .await
        .unwrap()
        .expect("an account");
    assert_eq!(me.device, a.identity().device.0.to_vec());
    assert_eq!(me.devices.len(), 1);
    let teams: BTreeSet<Vec<u8>> = me.teams.iter().map(|t| t.team.clone()).collect();
    assert_eq!(teams, BTreeSet::from([a.id().to_vec(), b.id().to_vec()]));

    // Another device, of no account here yet: none.
    assert!(Team::account(&w.place().setup()).await.unwrap().is_none());

    // Opened again from the disk, the teams share the session again.
    drop((a, b));
    let ids = me
        .teams
        .iter()
        .map(|t| t.team.as_slice().try_into().unwrap());
    let opened: Vec<Team> = ids.map(|id| Team::open(pa.setup(), id).unwrap()).collect();
    assert!(Arc::ptr_eq(
        opened[0].client().server(),
        opened[1].client().server()
    ));
    w.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn nothing_of_one_team_passes_to_the_other() {
    patiently(async {
        let w = World::new().await;
        let (pa, pb, pc) = (w.place(), w.place(), w.place());
        // Alice in Acme and in Blue, on one device; Bob in Acme alone, Carol in Blue alone.
        let mut acme = w.create(&pa, member(1)).await;
        let mut blue = w.create(&pa, member(11)).await;
        let mut bob = w.join(&mut acme, &pb, member(2), Role::Member).await;
        let mut carol = w.join(&mut blue, &pc, member(12), Role::Member).await;

        // One connection for Alice's two teams, each its own feed.
        let mut feed_acme = acme.live();
        let mut feed_blue = blue.live();
        assert_eq!(
            drain(&mut feed_acme, Duration::from_secs(2)).await.first(),
            Some(&LiveEvent::Connected)
        );
        assert_eq!(
            drain(&mut feed_blue, Duration::from_secs(2)).await.first(),
            Some(&LiveEvent::Connected)
        );

        // A project of each team, its names written.
        let pa_ = acme.create_project(None).await.unwrap();
        for (t, name) in [(&mut acme, "secret d'Acme"), (&mut bob, "Bob")] {
            t.follow(pa_).unwrap();
            t.sync_project(pa_).await.unwrap();
            t.set_name(pa_, name).unwrap();
            t.sync_project(pa_).await.unwrap();
        }
        let pb_ = blue.create_project(None).await.unwrap();
        for (t, name) in [(&mut blue, "Alice de Blue"), (&mut carol, "Carol")] {
            t.follow(pb_).unwrap();
            t.sync_project(pb_).await.unwrap();
            t.set_name(pb_, name).unwrap();
            t.sync_project(pb_).await.unwrap();
        }

        // The frames went to their team's feed alone.
        let to_acme = drain(&mut feed_acme, Duration::from_secs(2)).await;
        let to_blue = drain(&mut feed_blue, Duration::from_secs(2)).await;
        let names = |events: &[LiveEvent]| -> BTreeSet<[u8; 16]> {
            events
                .iter()
                .filter_map(|e| match e {
                    LiveEvent::Project(p, _) => Some(*p),
                    _ => None,
                })
                .collect()
        };
        assert_eq!(names(&to_acme), BTreeSet::from([pa_.0]), "{to_acme:?}");
        assert_eq!(names(&to_blue), BTreeSet::from([pb_.0]), "{to_blue:?}");
        // Each entry of a team's stream heard live is one of that team's stream, never of the other's.
        for (events, team) in [(&to_acme, &acme), (&to_blue, &blue)] {
            let stream = team.client().read_team(0, None).await.unwrap().entries;
            for e in events {
                if let LiveEvent::Team(x) = e {
                    assert!(
                        stream
                            .iter()
                            .any(|s| s.seq == x.seq && s.payload == x.payload),
                        "an entry of another team in {:?}'s feed",
                        hex::encode(team.id())
                    );
                }
            }
        }

        // Each team's copy holds its own names, never the other's.
        let acme_names: Vec<String> = acme.names(pa_).unwrap().into_values().collect();
        let blue_names: Vec<String> = blue.names(pb_).unwrap().into_values().collect();
        assert!(acme_names.contains(&"secret d'Acme".to_string()));
        assert!(
            !blue_names.iter().any(|n| n.contains("Acme")),
            "{blue_names:?}"
        );
        assert!(
            blue.projects().iter().all(|p| *p != pa_),
            "Blue does not list Acme's project"
        );
        assert!(
            acme.projects().iter().all(|p| *p != pb_),
            "Acme does not list Blue's project"
        );

        // A server that lies: it serves Acme's operations in Blue's project, to Carol. Sealed under Acme's keys, they
        // open to no member of Blue: refused, and nothing of them comes into Blue's copy.
        let acme_ops: Vec<Entry> = acme
            .client()
            .read_project(&pa_.0, 0, None)
            .await
            .unwrap()
            .entries;
        assert!(!acme_ops.is_empty());
        let last = carol
            .client()
            .read_project(&pb_.0, 0, None)
            .await
            .unwrap()
            .entries
            .last()
            .map_or(0, |e| e.seq);
        {
            let mut lies = pc.liar.lies.lock().unwrap();
            lies.project = Some(hex::encode(pb_.0));
            lies.project_inject = acme_ops
                .iter()
                .enumerate()
                .map(|(i, e)| (last + 1 + i as u64, e.payload.clone()))
                .collect();
        }
        let read = carol.sync_project(pb_).await;
        let carol_names: Vec<String> = carol.names(pb_).unwrap_or_default().into_values().collect();
        assert!(
            !carol_names.iter().any(|n| n.contains("Acme")),
            "nothing of Acme in Blue: {carol_names:?} ({read:?})"
        );
        assert!(
            read.is_err(),
            "the operations of another team are refused: {read:?}"
        );

        // The same device asks Acme's project under Blue's routes: the server keeps it to Acme, nothing comes.
        let crossed = blue.client().read_project(&pa_.0, 0, None).await;
        assert!(
            crossed
                .as_ref()
                .map_or(true, |page| page.entries.is_empty()),
            "{crossed:?}"
        );
        w.finish().await;
    })
    .await;
}

/// A server of before ESC-856 (protocol 1, no header of the protocol): every route of protocol 2 is unknown to it, its
/// fallback answers 404 `not_found`. The client says it is a server of protocol 1, to install again.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_server_of_before_the_handshake_is_refused_as_protocol_1() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let mut body = Vec::new();
    ciborium::into_writer(
        &std::collections::BTreeMap::from([("error", "not_found"), ("message", "not found")]),
        &mut body,
    )
    .unwrap();
    tokio::spawn(async move {
        while let Ok((mut tcp, _)) = listener.accept().await {
            let body = body.clone();
            tokio::spawn(async move {
                let mut buf = vec![0u8; 8192];
                let _ = tcp.read(&mut buf).await;
                let head = format!(
                    "HTTP/1.1 404 Not Found\r\ncontent-type: application/cbor\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                    body.len()
                );
                let _ = tcp.write_all(head.as_bytes()).await;
                let _ = tcp.write_all(&body).await;
            });
        }
    });
    let place = Place::new(&format!("http://{addr}"));
    let e = Team::create(
        place.setup(),
        Some("a-token-of-the-test"),
        member(1),
        None,
        NOW,
    )
    .await
    .err()
    .expect("refused");
    assert!(
        matches!(
            e,
            escouade_team::Error::Client(escouade_team::ClientError::ServerProtocol1)
        ),
        "{e:?}"
    );
    assert_eq!(e.to_string(), escouade_team::SERVER_PROTOCOL_1);
    assert!(Team::account(&place.setup()).await.unwrap().is_none());
}

/// A team of protocol 1 left on this device (its keys of before MT-3, without their protocol): not opened, with the
/// words that say to remove it from this device, never a raw error; removing it takes its secrets away.
#[tokio::test]
async fn a_team_of_protocol_1_on_this_device_says_to_remove_it() {
    let place = Place::new("http://127.0.0.1:9");
    let team = [7u8; 16];
    let old = serde_json::json!({
        "team": hex::encode(team),
        "member": hex::encode([1u8; 16]),
        "device": hex::encode([2u8; 16]),
        "auth": hex::encode([3u8; 32]),
        "mls": hex::encode([4u8; 32]),
        "state_key": hex::encode([5u8; 32]),
    });
    let name = Vault::name(&team, "keys");
    place.keychain.force(&name, &old.to_string());
    let e = Team::open(place.setup(), team).err().expect("not opened");
    assert!(matches!(e, escouade_team::Error::TeamProtocol1), "{e:?}");
    assert_eq!(
        e.to_string(),
        "Cette équipe vient d’un serveur d’équipe d’une version d’avant (protocole 1) : cette version d’Escouade ne l’ouvre plus. Retire-la de cet appareil."
    );
    place.setup().vault.forget_team(&team).unwrap();
    assert!(place.keychain.entry(&name).is_none());
}

/// An entry too large for a frame of the live connection comes by its stream, as what a device behind has missed: the
/// server says `Lagged`, the device reads again and has it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_the_live_connection_does_not_carry_is_read_in_its_stream() {
    patiently(async {
        let w = World::new().await;
        let (pa, pb) = (w.place(), w.place());
        let mut alice = w.create(&pa, member(1)).await;
        let bob = w.join(&mut alice, &pb, member(2), Role::Member).await;
        let mut feed = bob.live();
        assert_eq!(feed.next().await, Some(LiveEvent::Connected));
        let (p, large) = ([7; 16], vec![7; 1 << 20]);
        for payload in [&large[..], b"small"] {
            alice.client().append_project(&p, payload).await.unwrap();
        }
        // Told of the first, then given the second.
        let mut told = false;
        loop {
            match tokio::time::timeout(Duration::from_secs(20), feed.next()).await {
                Ok(Some(LiveEvent::Lagged)) => told = true,
                Ok(Some(LiveEvent::Project(q, e))) if q == p => {
                    assert_eq!(e.payload, b"small");
                    break;
                }
                Ok(Some(_)) => {}
                other => panic!("{other:?}"),
            }
        }
        assert!(told, "the large entry went unsaid");
        let read = bob.client().read_project(&p, 0, None).await.unwrap();
        assert!(read.entries[0].payload == large);
        w.finish().await;
    })
    .await;
}
