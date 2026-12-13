//! The servers this computer knows (ESC-537, `docs/SERVER-UX.md` § 2 and 3): a refusal of the versions and the side to
//! update, the policy of this computer, and the servers known from before EX-6 (ESC-876), reached then by a tunnel this
//! computer no longer opens: read without an error, kept, never reached, and saying to add them again by their https
//! address. The servers reached by their https address are `https_tests.rs`'s.

use crate::integrations::secrets::{MemoryStore, SecretStore};
use crate::servers::{Outcome, Problem, Servers, TunnelState};

use std::sync::Arc;

const VERSION: &str = env!("CARGO_PKG_VERSION");

/// A computer of the tests whose `servers.json` is `saved`; its keychain in memory, holding `tokens` (id, token).
fn computer(
    name: &str,
    saved: &serde_json::Value,
    tokens: &[(&str, &str)],
) -> (Arc<Servers>, Arc<dyn SecretStore>, std::path::PathBuf) {
    let root = crate::paths::test_dir(name);
    std::fs::write(root.join(crate::servers::FILE), saved.to_string()).unwrap();
    let store: Arc<dyn SecretStore> = Arc::new(MemoryStore::default());
    for (id, token) in tokens {
        store.set(&format!("server-token-{id}"), token).unwrap();
    }
    let servers = Servers::load(
        &root,
        store.clone(),
        VERSION.into(),
        Arc::new(|_: &str| Ok(())),
    );
    (servers, store, root)
}

fn problem_of<T: serde::Serialize + std::fmt::Debug>(o: Outcome<T>) -> Problem {
    match o {
        Outcome::Ok { value } => panic!("passed: {value:?}"),
        Outcome::Problem { problem } => problem,
    }
}

/// A `servers.json` as a version before EX-6 wrote it: a server reached by its tunnel (the name of its host,
/// its port, its socket, the last state of its tunnel, of a kind this version no longer has), the window on it; and a
/// server reached by its https address beside it.
fn before_ex6() -> serde_json::Value {
    serde_json::json!({
        "servers": [
            {
                "id": "old",
                "name": "Travail",
                "dest": { "target": "acme-escouade" },
                "host": "escouade.acme.internal",
                "remotePort": 46480,
                "socket": "/run/user/1000/escouade/api.sock",
                "device": "Poste",
                "addedAt": 1,
                "version": "2.3.0-beta.20",
                "lastSeen": 2,
                "problem": {
                    "kind": "hostKey",
                    "changed": true,
                    "output": "REMOTE HOST IDENTIFICATION HAS CHANGED",
                    "command": ""
                }
            },
            {
                "id": "new",
                "name": "Coolify",
                "https": { "url": "https://escouade.example.invalid" },
                "host": "escouade.example.invalid",
                "device": "Poste",
                "addedAt": 3,
                "problem": { "kind": "unreachable", "why": "timeout", "output": "", "command": "" }
            }
        ],
        "active": "old"
    })
}

#[test]
fn a_state_of_before_ex6_is_read_without_an_error_and_its_server_says_to_add_it_again() {
    let (servers, _store, root) = computer(
        "servers-before-ex6",
        &before_ex6(),
        &[("old", "fictitious-token")],
    );
    let view = servers.view();
    assert_eq!(view.servers.len(), 2, "no server lost");
    let old = view.servers.iter().find(|s| s.known.id == "old").unwrap();
    assert_eq!(old.known.name, "Travail");
    assert_eq!(old.address, "acme-escouade", "the name it was reached by");
    assert_eq!(old.known.problem, Some(Problem::AddAgain));
    assert!(old.active);
    // The server reached by its address keeps its address; a state of the tunnel it held is read as none.
    let new = view.servers.iter().find(|s| s.known.id == "new").unwrap();
    assert_eq!(new.address, "https://escouade.example.invalid");
    assert_eq!(new.known.problem, None);
    // As the window reads it.
    let json = serde_json::to_value(&view).unwrap();
    assert_eq!(
        json["servers"][0]["problem"],
        serde_json::json!({ "kind": "addAgain" })
    );
    assert_eq!(json["servers"][0]["address"], "acme-escouade");
    assert!(json["servers"][0].get("ssh").is_none());
    // Written again (a rename): the line of before stays, with what it held.
    servers.rename("old", "Travail (avant)");
    let file: serde_json::Value =
        serde_json::from_slice(&std::fs::read(root.join(crate::servers::FILE)).unwrap()).unwrap();
    assert_eq!(file["servers"].as_array().unwrap().len(), 2);
    assert_eq!(file["servers"][0]["dest"]["target"], "acme-escouade");
    assert_eq!(file["servers"][0]["name"], "Travail (avant)");
    // Read once more: the same.
    let again = Servers::load(
        &root,
        Arc::new(MemoryStore::default()),
        VERSION.into(),
        Arc::new(|_: &str| Ok(())),
    );
    assert_eq!(again.count(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_server_of_before_ex6_is_never_reached_and_is_forgotten_by_the_user_s_gesture() {
    let saved =
        serde_json::json!({ "servers": [before_ex6()["servers"][0].clone()], "active": "old" });
    let (servers, store, _root) = computer(
        "servers-before-ex6-reach",
        &saved,
        &[("old", "fictitious-token")],
    );
    // Nothing started for it, at the start or when asked.
    servers.resume();
    servers.retry_of("old");
    assert_eq!(servers.doors(), 0);
    // The window on it, or its pile: the message to add it again, nothing reached.
    match servers.link_of("old").map(|l| l.tunnel) {
        Some(TunnelState::Failed {
            problem: Problem::AddAgain,
        }) => {}
        t => panic!("{t:?}"),
    }
    assert_eq!(problem_of(servers.open("old").await), Problem::AddAgain);
    let refused = servers.update_server("old", VERSION).await.unwrap_err();
    assert!(refused.contains("https"), "{refused}");
    assert!(servers.relay(5173, false).await.is_err());
    // « Retirer » forgets it here, its token with it; nothing asked of the server.
    assert!(!servers.forget("old").await);
    assert_eq!(servers.count(), 0);
    assert_eq!(servers.active(), None);
    assert_eq!(store.get("server-token-old").unwrap(), None);
}

#[test]
fn a_server_without_a_token_is_not_reached_at_the_start() {
    // Reached by its address with a token (claimed with EX-2), that token gone from the keychain: no door, said revoked.
    let saved = serde_json::json!({ "servers": [before_ex6()["servers"][1].clone()] });
    let (servers, _store, _root) = computer("servers-no-token", &saved, &[]);
    servers.resume();
    assert_eq!(servers.doors(), 0);
    match servers.link_of("new").map(|l| l.tunnel) {
        Some(TunnelState::Failed {
            problem: Problem::Revoked { .. },
        }) => {}
        t => panic!("{t:?}"),
    }
}

#[test]
fn the_policy_of_this_computer_reads_hosts_and_domains() {
    use crate::locks::server_host_of;
    assert_eq!(
        server_host_of("https://Vps.Example.net:8443/"),
        "vps.example.net"
    );
    // An entry of a list written before EX-6: read for its host.
    assert_eq!(
        server_host_of("escouade@Vps.Example.net:2222"),
        "vps.example.net"
    );
    assert_eq!(
        server_host_of("escouade.acme.internal"),
        "escouade.acme.internal"
    );
    assert_eq!(server_host_of("[::1]:22"), "::1");
}

/// A server older than this client says how to put it at the client's version (ESC-515): the client keeps it in its
/// problem, for « Mettre à jour le serveur ».
#[test]
fn a_refusal_of_the_versions_keeps_how_to_update_the_server() {
    let how = crate::remoteapi::proto::server_update("2.3.1", false);
    let refused = crate::servers::client::Refusal::Refused {
        code: "version".into(),
        error: "Le serveur est en 2.3.0, ce client en 2.3.1 : mettre à jour le serveur.".into(),
        server_version: Some("2.3.0".into()),
        protocols: Some(crate::remoteapi::proto::Protocols::OURS),
        update: Some("server".into()),
        reason: None,
        revoked: None,
        server_update: Some(how.clone()),
    };
    match Problem::of_refusal(refused, "2.3.1") {
        Problem::Version {
            server,
            client,
            update,
            server_update,
            before_protocols,
        } => {
            assert_eq!(
                (server.as_str(), client.as_str(), update.as_str()),
                ("2.3.0", "2.3.1", "server")
            );
            assert_eq!(server_update, Some(how));
            assert!(!before_protocols);
        }
        p => panic!("{p:?}"),
    }
    // As the window reads it.
    let json = serde_json::to_value(Problem::Version {
        server: "2.3.0".into(),
        client: "2.3.1".into(),
        update: "server".into(),
        server_update: Some(crate::remoteapi::proto::server_update("2.3.1", true)),
        before_protocols: false,
    })
    .unwrap();
    assert_eq!(json["serverUpdate"]["how"], "image");
    assert!(json.get("beforeProtocols").is_none());
}

/// A server of before the protocols (ESC-855: before 2.3.0-beta.14) takes a client at its exact version alone, and says
/// no protocol in its refusal. This computer says the server is the one to update, once, for that reason: never this
/// computer, whatever the server said (`client` from a server whose version reads newer).
#[test]
fn a_server_of_before_the_protocols_is_the_one_to_update_never_this_computer() {
    for (protocols, said) in [
        (None, Some("client")),
        (None, Some("server")),
        (None, None),
        // A build of development's e2e at `ESCOUADE_SERVER_TEST_PROTOCOL=0`.
        (
            Some(crate::remoteapi::proto::Protocols {
                protocol: 0,
                min_client: 0,
            }),
            Some("client"),
        ),
    ] {
        let refused = crate::servers::client::Refusal::Refused {
            code: "version".into(),
            error: "Le serveur est en 2.3.0-beta.13, ce client en 2.3.0-beta.18 : mettre à jour le client.".into(),
            server_version: Some("2.3.0-beta.13".into()),
            protocols,
            update: said.map(str::to_string),
            reason: None,
            revoked: None,
            server_update: None,
        };
        let p = Problem::of_refusal(refused, "2.3.0-beta.18");
        match &p {
            Problem::Version {
                update,
                before_protocols,
                ..
            } => {
                assert_eq!(update, "server", "{protocols:?} {said:?}");
                assert!(*before_protocols, "{protocols:?} {said:?}");
            }
            p => panic!("{p:?}"),
        }
        let json = serde_json::to_value(&p).unwrap();
        assert_eq!(json["beforeProtocols"], true);
        assert_eq!(json["update"], "server");
    }
    // A server of a protocol that refuses this computer as too old says so: the client to update, as it said.
    let refused = crate::servers::client::Refusal::Refused {
        code: "version".into(),
        error: String::new(),
        server_version: Some("9.0.0".into()),
        protocols: Some(crate::remoteapi::proto::Protocols {
            protocol: 9,
            min_client: 9,
        }),
        update: Some("client".into()),
        reason: None,
        revoked: None,
        server_update: None,
    };
    match Problem::of_refusal(refused, "2.3.0") {
        Problem::Version {
            update,
            before_protocols,
            ..
        } => assert_eq!((update.as_str(), before_protocols), ("client", false)),
        p => panic!("{p:?}"),
    }
}

// ---------- what to do next says the gesture of the app (ESC-876) ----------

/// The pairing code that does not wait, or that expired, as the server answers it: the gesture of the app that makes a
/// new one, in French and in English; never a command to run on the server.
#[test]
fn a_code_that_does_not_wait_or_expired_says_the_gesture_of_the_app() {
    use crate::i18n::Lang;
    use crate::remoteapi::pairing::Refusal;
    for refusal in [Refusal::NoCode, Refusal::Expired] {
        let fr = refusal.text_in(Lang::Fr);
        assert!(
            fr.contains("Crée un code dans un espace déjà appairé à ce serveur : Réglages › Appareils › « Créer un code »."),
            "{fr}"
        );
        let en = refusal.text_in(Lang::En);
        assert!(
            en.contains("Create a code in a space already paired with this server: Settings › Devices › “Create a code”."),
            "{en}"
        );
        for text in [&fr, &en] {
            assert!(!text.contains("escouade-server"), "{text}");
        }
    }
    assert!(Refusal::NoCode
        .text_in(Lang::Fr)
        .starts_with("Aucun code d’appairage n’attend (déjà utilisé, ou jamais demandé)."));
    assert!(Refusal::Expired
        .text_in(Lang::En)
        .starts_with("This pairing code has expired."));
}

/// A phone refused a pairing code: where a computer makes one, in French and in English; never a command of the server.
#[test]
fn a_phone_refused_a_code_is_told_the_gesture_of_the_app() {
    use crate::i18n::Lang;
    let fr = crate::commands::phone_makes_no_device(Lang::Fr);
    assert!(
        fr.contains("Réglages › Appareils › « Créer un code »"),
        "{fr}"
    );
    let en = crate::commands::phone_makes_no_device(Lang::En);
    assert!(en.contains("Settings › Devices › “Create a code”"), "{en}");
    for text in [&fr, &en] {
        assert!(!text.contains("escouade-server"), "{text}");
    }
}
