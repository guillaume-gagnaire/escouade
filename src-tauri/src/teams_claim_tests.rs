//! « Prendre le serveur » of a new team server from the core (MT-2, ESC-861, `commands::claim_team`), against a real
//! `escouade-team-server` over its own certificate: this computer's owner key and claim key (the lines
//! « Ajouter un serveur » gives, the same as for an execution server), the certificate proved by the MAC before anything
//! is signed or pinned, the device's key for the account kept, and no secret in what the screen is told.

use std::sync::Arc;

use crate::integrations::secrets::{MemoryStore, SecretStore};
use crate::servers::{Outcome, Problem, ServerClaimAsk, Servers};
use escouade_team_server::config::Config;
use escouade_team_server::Server;

/// A new team server over its own certificate on the loopback, waiting for `owner` with `claim_key`.
async fn own_team_server(
    owner: &str,
    claim_key: [u8; 32],
) -> (
    Arc<Server>,
    String,
    tempfile::TempDir,
    tokio::sync::oneshot::Sender<()>,
) {
    let data = tempfile::tempdir().unwrap();
    let mut config = Config::in_folder(data.path());
    config.claim.owner = escouade_cert::claim::OwnerKey::parse(owner);
    assert!(config.claim.owner.is_some());
    config.claim.claim_key = Some(claim_key);
    let names = vec!["localhost".to_string(), "127.0.0.1".to_string()];
    let s =
        escouade_team_server::tls::serving(None, None, false, false, data.path(), &names).unwrap();
    let server = Arc::new(Server::open(config).await.unwrap());
    server.set_tls(s.mode, s.own.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("https://{}", listener.local_addr().unwrap());
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let served = server.clone();
    let tls = s.tls;
    tokio::spawn(async move {
        let _ = served
            .serve(listener, tls, async {
                let _ = stopped.await;
            })
            .await;
    });
    (server, url, data, stop)
}

fn this_computer(name: &str) -> (Arc<Servers>, Arc<crate::teams::Teams>, std::path::PathBuf) {
    let root = crate::paths::test_dir(name);
    let store: Arc<dyn SecretStore> = Arc::new(MemoryStore::default());
    let servers = Servers::load(
        &root,
        store.clone(),
        "2.3.0".into(),
        Arc::new(|_: &str| Ok(())),
    );
    let teams = crate::teams_tests::teams(&root.join("teams"), store);
    (servers, teams, root)
}

fn ask(url: &str) -> ServerClaimAsk {
    ServerClaimAsk {
        url: url.to_string(),
        ..Default::default()
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_wrong_claim_key_is_refused_before_anything_is_signed_or_pinned() {
    let (servers, teams, root) = this_computer("team-claim-wrong-key");
    let lines = servers.claim_lines().unwrap();
    // The server inscribed with this computer's key, but another claim key than the one this computer keeps.
    let (server, url, _data, _stop) = own_team_server(&lines.owner, [9; 32]).await;
    let problem = match crate::commands::claim_team(&servers, &teams, ask(&url)).await {
        Outcome::Problem { problem } => problem,
        Outcome::Ok { value } => panic!("taken: {value:?}"),
    };
    let Problem::Refused { code, message } = problem else {
        panic!("{problem:?}")
    };
    assert_eq!(code, "claim-mac");
    assert!(message.contains("Rien n’a été signé") || message.contains("Nothing was signed"));
    assert!(
        !message.contains(&lines.claim_key),
        "no secret in the words"
    );
    assert!(crate::servertrust::pinned_fingerprint(&root, &url).is_none());
    assert!(server.app().claim.is_open(), "the server is not taken");
    // The claim key is kept for a claim that proves it.
    assert!(servers.claim_secrets(&url).unwrap().1.is_some());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn this_computer_takes_a_new_team_server_by_its_key_and_signs_in_as_its_owner() {
    let (servers, teams, root) = this_computer("team-claim-owner");
    let lines = servers.claim_lines().unwrap();
    let key = escouade_cert::proof::read_claim_key(&lines.claim_key).unwrap();
    let (server, url, _data, _stop) = own_team_server(&lines.owner, key).await;
    let claimed = match crate::commands::claim_team(&servers, &teams, ask(&url)).await {
        Outcome::Ok { value } => value,
        Outcome::Problem { problem } => panic!("{problem:?}"),
    };
    let host = url.trim_start_matches("https://");
    assert_eq!(claimed.server, host);
    let shown = serde_json::to_string(&claimed).unwrap();
    assert!(!shown.contains(&lines.claim_key) && !shown.contains("usedClaimKey"));
    // Pinned, taken, the claim key forgotten on both sides.
    assert_eq!(
        crate::servertrust::pinned_fingerprint(&root, &url),
        claimed.fingerprint
    );
    assert!(claimed.fingerprint.is_some());
    assert!(!server.app().claim.is_open());
    assert!(!server.app().claim.has_claim_key());
    assert!(servers.claim_secrets(&url).unwrap().1.is_none());
    // The device's key for the account kept: it signs in, the owner of the server, in no team yet.
    let account = teams.server_account(&url).await.unwrap();
    assert!(account.teams.is_empty());
    assert_eq!(account.devices.len(), 1);
    // Taken: a second claim says so.
    let again = match crate::commands::claim_team(&servers, &teams, ask(&url)).await {
        Outcome::Problem { problem } => problem,
        Outcome::Ok { value } => panic!("taken twice: {value:?}"),
    };
    assert!(
        matches!(&again, Problem::Refused { code, .. } if code == "claim-taken"),
        "{again:?}"
    );
}
