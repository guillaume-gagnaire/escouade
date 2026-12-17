//! The team server's client in the core (TS-3): the addresses and links it reads, the QR code, and two data folders
//! of one machine that share its keychain (the app's `SecretStore`) against the real `escouade-team-server`: one
//! creates the team and invites, the other joins, the first one's watch lets it in.

use std::sync::Arc;
use std::time::Duration;

use crate::integrations::secrets::{MemoryStore, SecretStore};
use crate::teams::{
    address, is_loopback, parse_link, qr_svg, say, Teams, CREATE_REFUSED, FORK, OLD_FORM,
    OTHER_NAME, TOO_MANY_HERE, TOO_MANY_MINE,
};
use escouade_team::{ClientError, Error as TeamError};

/// What the window says when the team server and this Escouade do not speak the same protocol, or the server has not a
/// function yet (ESC-856): the side to update, never a raw error.
#[test]
fn the_window_says_which_side_to_update_and_a_function_not_served_yet() {
    let said = |c: ClientError| say(&TeamError::Client(c));
    assert!(said(ClientError::ClientTooOld).starts_with("Mets Escouade à jour"));
    assert!(said(ClientError::ServerTooOld).contains("son administrateur doit le mettre à jour"));
    assert_eq!(
        said(ClientError::NotServed),
        "Cette fonction demande un serveur d'équipe plus récent : son administrateur doit le mettre à jour"
    );
}

#[test]
fn an_address_is_https_but_on_this_machine() {
    assert_eq!(
        address(" team.acme.fr/ ").unwrap(),
        ("https://team.acme.fr".into(), "team.acme.fr".into())
    );
    assert_eq!(
        address("https://team.acme.fr:8443").unwrap(),
        (
            "https://team.acme.fr:8443".into(),
            "team.acme.fr:8443".into()
        )
    );
    assert_eq!(
        address("127.0.0.1:4121").unwrap(),
        ("http://127.0.0.1:4121".into(), "127.0.0.1:4121".into())
    );
    assert_eq!(
        address("http://localhost:4121").unwrap().0,
        "http://localhost:4121"
    );
    assert_eq!(
        address("https://127.0.0.1:4121").unwrap().0,
        "https://127.0.0.1:4121"
    );
    for bad in [
        "",
        "http://team.acme.fr",
        "team.acme.fr/join/x",
        "ftp://x",
        "https://u@team.acme.fr",
    ] {
        assert!(address(bad).is_err(), "{bad}");
    }
    assert!(is_loopback("[::1]:80") && is_loopback("::1") && is_loopback("LOCALHOST"));
    assert!(!is_loopback("team.acme.fr") && !is_loopback("10.0.0.1:80"));
}

#[test]
fn a_link_is_read_pasted_or_opened_and_shown_as_a_qr_code() {
    let url = "escouade://team/join/team.acme.fr/00112233445566778899aabbccddeeff#s=AgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgI&t=AwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwM";
    let link = parse_link(url).unwrap();
    assert_eq!(link.server, "team.acme.fr");
    assert_eq!(link.to_url(), url);
    // Pasted with a break in it.
    assert_eq!(
        parse_link(&format!(" {}\n{} ", &url[..40], &url[40..])).unwrap(),
        link
    );
    // Without its secret: not a link.
    assert!(parse_link(url.split('#').next().unwrap()).is_err());
    // A link of before, which opened the server's page (SR2-08): refused, with the word to ask for a new one.
    let old = "https://team.acme.fr/join/00112233445566778899aabbccddeeff#s=AgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgI&t=AwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwM";
    assert_eq!(parse_link(old).unwrap_err(), OLD_FORM);
    assert_eq!(
        parse_link(&old.replace("https://", "http://")).unwrap_err(),
        OLD_FORM
    );
    assert!(OLD_FORM.contains("demande un nouveau lien"));
    assert_ne!(
        parse_link("https://team.acme.fr/join/x").unwrap_err(),
        OLD_FORM
    );
    let svg = qr_svg(url);
    assert!(svg.contains("<svg") && svg.contains("#000000"));
}

type Served = (
    Arc<escouade_team_server::Server>,
    String,
    tokio::task::JoinHandle<()>,
    tempfile::TempDir,
);

pub(crate) async fn server() -> Served {
    server_at(Default::default()).await
}

/// A server whose rates let pass what several newcomers of one address ask in a few seconds.
pub(crate) async fn server_unpaced() -> Served {
    server_at(escouade_team_server::config::Rates::unpaced()).await
}

async fn server_at(rates: escouade_team_server::config::Rates) -> Served {
    let dir = tempfile::tempdir().unwrap();
    let mut config = escouade_team_server::config::Config::in_folder(dir.path().join("server"));
    config.rates = rates;
    let server = Arc::new(escouade_team_server::Server::open(config).await.unwrap());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let s = server.clone();
    let task = tokio::spawn(async move {
        let _ = s.serve(listener, None, std::future::pending()).await;
    });
    (server, format!("127.0.0.1:{}", addr.port()), task, dir)
}

/// The person who invites compares the six words of the request with the invitee's screen, and says they are the
/// same (SR2-08): the only way in. Then the invitee reads its Welcome. Patient with the server's 429s, as a gesture of
/// the window: a test that let several devices in one after the other emptied the inviter's bucket on the CI's Mac, and
/// a reading was refused (run 49278752179, `admit`: 429 `rate_limited`, three times out of three).
pub(crate) async fn let_in(inviter: &Teams, invitee: &Teams, id: &str) {
    escouade_team::client::patiently(let_in_now(inviter, invitee, id)).await
}

async fn let_in_now(inviter: &Teams, invitee: &Teams, id: &str) {
    let shown = inviter.sync(id).await.unwrap().admissions;
    assert_eq!(shown.len(), 1, "one request waits for its six words");
    let theirs = invitee.sync(id).await.unwrap();
    assert!(!theirs.joined, "not in before the words are confirmed");
    assert_eq!(
        shown[0].words, theirs.join_words,
        "the same six words on both screens"
    );
    let after = inviter
        .admit(id, &shown[0].invitation, &shown[0].words)
        .await
        .unwrap();
    assert!(after.admissions.is_empty());
    let joined = invitee.sync(id).await.unwrap();
    assert!(joined.joined);
    assert!(joined.join_words.is_empty());
}

pub(crate) fn teams(root: &std::path::Path, store: Arc<dyn SecretStore>) -> Arc<Teams> {
    Arc::new(Teams::open(
        root.to_path_buf(),
        store,
        Arc::new(crate::model::Settings::default),
        Arc::new(|| {}),
    ))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_data_folders_of_one_machine_a_team_an_invitation_and_its_admission() {
    let (server, host, task, dir) = server().await;
    // One keychain for both, as on a machine: each data folder's names apart.
    let store = Arc::new(MemoryStore::default());
    let alice = teams(&dir.path().join("a"), store.clone());
    let bob = teams(&dir.path().join("b"), store.clone());

    let token = server.new_team_token().await.unwrap();
    let created = alice.create(&host, &token, "ACME", None).await.unwrap();
    assert_eq!(created.words.len(), 24);
    assert_eq!(created.team.fingerprint.len(), 6);
    assert_eq!(created.team.role, "admin");
    assert_eq!(created.team.admins, 1);
    assert!(!created.team.recovery_confirmed && created.team.words_pending);
    assert!(
        !created.team.recovery_outdated,
        "a new team's recovery key is anchored"
    );
    let id = created.team.id.clone();
    // Three words typed back: a wrong one is refused, the right ones confirm and the words are let go.
    let w = &created.words;
    assert!(!alice
        .confirm_words(
            &id,
            &[(0, w[0].clone()), (5, "x".into()), (9, w[9].clone())]
        )
        .unwrap());
    assert!(alice
        .confirm_words(
            &id,
            &[(0, w[0].clone()), (5, w[5].clone()), (9, w[9].clone())]
        )
        .unwrap());
    let listed = alice.list().await;
    assert!(listed[0].recovery_confirmed && !listed[0].words_pending);
    // The keys are in the keychain, under the folder's prefix.
    let names: Vec<String> = store.all().into_keys().collect();
    assert!(
        names
            .iter()
            .any(|n| n.ends_with(&format!("escouade-team.{id}.keys"))),
        "{names:?}"
    );

    // The invitation, 72 h, ready at once; Bob's folder joins by its link, Alice's watch lets him in.
    let invite = alice.invite(&id, "member", None).await.unwrap();
    assert!(invite.ready && invite.qr.contains("<svg"));
    assert!(invite
        .url
        .starts_with(&format!("escouade://team/join/{host}/")));
    assert!(!invite.url.contains("http"));
    let preview = bob.join_preview(&invite.url).unwrap();
    assert_eq!(preview.fingerprint, created.team.fingerprint);
    assert!(!preview.own_device);
    let waiting = bob.join(&invite.url, "").await.unwrap();
    assert!(!waiting.joined);
    assert_eq!(waiting.name, host, "named after its server when not named");
    assert_eq!(
        waiting.join_words.len(),
        6,
        "Bob's screen shows the six words of his request"
    );
    // Alice's watch reads the request, and lets no one in by itself (SR2-08).
    let watch = tokio::spawn(alice.clone().watch(Duration::from_millis(200)));
    let mut shown = Vec::new();
    for _ in 0..100 {
        shown = alice.list().await[0].admissions.clone();
        if !shown.is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(shown.len(), 1, "the request is shown with its six words");
    assert_eq!(shown[0].words, waiting.join_words);
    assert_eq!(shown[0].kind, "member");
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert!(
        !bob.sync(&id).await.unwrap().joined,
        "the watch admits no one"
    );
    // Other words: nothing admitted.
    let mut other = shown[0].words.clone();
    other.swap(0, 1);
    let refused = alice
        .admit(&id, &shown[0].invitation, &other)
        .await
        .unwrap_err();
    assert!(refused.contains("six mots"), "{refused}");
    assert!(!bob.sync(&id).await.unwrap().joined);
    // « Les mots sont les mêmes »: Bob comes in.
    alice
        .admit(&id, &shown[0].invitation, &shown[0].words)
        .await
        .unwrap();
    let mut joined = None;
    for _ in 0..100 {
        let v = bob.sync(&id).await.unwrap();
        if v.joined {
            joined = Some(v);
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let joined = joined.expect("Bob is let in once the words are confirmed");
    assert!(joined.join_words.is_empty());
    assert_eq!(joined.role, "member");
    assert_eq!(joined.fingerprint, created.team.fingerprint);
    // Two devices of one keychain, each its own keys.
    let keys = store
        .all()
        .into_keys()
        .filter(|n| n.ends_with(&format!("escouade-team.{id}.keys")))
        .count();
    assert_eq!(keys, 2);
    // Used: a third folder is told.
    let carol = teams(&dir.path().join("c"), store.clone());
    let refused = carol.join(&invite.url, "ACME").await.unwrap_err();
    assert!(refused.contains("déjà servi"), "{refused}");
    // Bob, a member, cannot invite a new member.
    assert!(bob
        .invite(&id, "member", None)
        .await
        .unwrap_err()
        .contains("administrateur"));

    // The folder opened again finds the team; forgotten, its keys leave the keychain.
    watch.abort();
    let again = teams(&dir.path().join("b"), store.clone());
    assert!(again.list().await[0].joined);
    drop(bob);
    again.forget(&id).await.unwrap();
    assert!(again.list().await.is_empty());
    assert_eq!(
        store
            .all()
            .into_keys()
            .filter(|n| n.ends_with(&format!("escouade-team.{id}.keys")))
            .count(),
        1
    );
    assert!(FORK.contains("deux versions"));
    task.abort();
}

/// MT-3: one device enters two teams of one server with one account; its account lists both, each team keeps its own
/// tile; « Retirer le serveur » takes them and the server's key from this device, the account no more readable here.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_teams_of_one_server_under_one_account_and_the_server_removed() {
    let (server, host, task, dir) = server().await;
    let store = Arc::new(MemoryStore::default());
    let alice = teams(&dir.path().join("a"), store.clone());

    let acme = alice
        .create(&host, &server.new_team_token().await.unwrap(), "ACME", None)
        .await
        .unwrap()
        .team;
    let blue = alice
        .create(&host, &server.new_team_token().await.unwrap(), "Blue", None)
        .await
        .unwrap()
        .team;
    assert_ne!(acme.id, blue.id);
    let listed = alice.list().await;
    assert_eq!(listed.len(), 2, "two tiles, one per team");
    assert!(listed.iter().all(|t| !t.legacy && t.last_error.is_none()));

    let account = alice.server_account(&host).await.unwrap();
    assert_eq!(account.devices.len(), 1, "one device, one account");
    let mut ids: Vec<&str> = account.teams.iter().map(|t| t.id.as_str()).collect();
    ids.sort();
    let mut want = vec![acme.id.as_str(), blue.id.as_str()];
    want.sort();
    assert_eq!(ids, want);
    assert!(account
        .teams
        .iter()
        .all(|t| t.on_this_device && t.role == "admin"));

    alice.forget_server(&host).await.unwrap();
    assert!(alice.list().await.is_empty());
    let after = alice.server_account(&host).await.unwrap_err();
    assert!(after.contains("pas de compte"), "{after}");
    task.abort();
}

/// MT-7: « Créer une équipe » asks no token; a server that does not let this account create a team says so, as what to
/// do, never as a token to type; nothing is kept on this device.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_team_created_without_a_right_is_refused_as_what_to_do() {
    let (_server, host, task, dir) = server().await;
    let alice = teams(&dir.path().join("a"), Arc::new(MemoryStore::default()));
    let refused = alice.create(&host, "", "Acme", None).await.unwrap_err();
    assert_eq!(refused, CREATE_REFUSED);
    assert!(!refused.contains("jeton"), "{refused}");
    assert!(alice.list().await.is_empty());
    task.abort();
}

/// The server's policy, as its owner sets it in Réglages.
async fn policy(
    server: &escouade_team_server::Server,
    change: impl FnOnce(&mut escouade_team_server::db::Policy),
) {
    let app = server.app();
    let mut p = app.server.policy();
    change(&mut p);
    app.store.set_policy(&p).await.unwrap();
    app.server.reload(app).await;
}

/// MT-4: a team made without a token where the policy lets the account, its first administrator; the ceilings said in
/// words; the last administrator does not leave; a member leaves and keeps their copies until « Retirer de cet
/// appareil »; the team erased by its name typed back, and nothing of it read any more.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_team_made_without_a_token_left_by_a_member_then_erased() {
    use escouade_team_server::db::Creators;
    let (server, host, task, dir) = server().await;
    let store = Arc::new(MemoryStore::default());
    let alice = teams(&dir.path().join("a"), store.clone());
    let bob = teams(&dir.path().join("b"), store.clone());
    policy(&server, |p| {
        p.creators = Creators::Anyone;
        p.teams_per_account = 1;
    })
    .await;
    let made = alice.create(&host, "", "Atlas", None).await.unwrap();
    assert_eq!((made.team.role.as_str(), made.team.admins), ("admin", 1));
    assert_eq!(made.words.len(), 24);
    let id = made.team.id.clone();
    let refused = alice.create(&host, "", "Blue", None).await.unwrap_err();
    assert_eq!(refused, TOO_MANY_MINE);
    policy(&server, |p| p.max_teams = 1).await;
    let refused = bob.create(&host, "", "Blue", None).await.unwrap_err();
    assert_eq!(refused, TOO_MANY_HERE);
    assert!(bob.list().await.is_empty());

    let invite = alice.invite(&id, "member", None).await.unwrap();
    bob.join(&invite.url, "Atlas").await.unwrap();
    let_in(&alice, &bob, &id).await;

    // The last administrator stays, and the refusal does not mark the team as unreadable.
    let refused = alice.leave(&id).await.unwrap_err();
    assert!(refused.contains("dernier administrateur"), "{refused}");
    let listed = alice.list().await;
    assert!(listed[0].ended.is_none() && listed[0].last_error.is_none());

    // Bob, a member, erases nothing; then he leaves: his copies stay, nothing of the team is read nor sent.
    let refused = bob.delete(&id, "Atlas").await.unwrap_err();
    assert!(refused.contains("administrateur"), "{refused}");
    let left = bob.leave(&id).await.unwrap();
    assert_eq!(left.ended.as_deref(), Some("left"));
    assert!(dir.path().join("b").join(&id).exists());
    let again = bob.sync(&id).await.unwrap();
    assert!(again.ended.is_some() && again.last_error.is_none());
    let refused = bob.invite(&id, "member", None).await.unwrap_err();
    assert_eq!(refused, "Tu as quitté l’équipe « Atlas ».");
    // Alice's device takes him out of the group.
    assert_eq!(alice.sync(&id).await.unwrap().members, 1);
    // Said still after a restart, until it is taken off this device.
    drop(bob);
    let bob = teams(&dir.path().join("b"), store.clone());
    assert_eq!(bob.list().await[0].ended.as_deref(), Some("left"));
    bob.forget(&id).await.unwrap();
    assert!(bob.list().await.is_empty());

    // Erased by its name alone, typed as it is.
    assert_eq!(alice.delete(&id, "atlas").await.unwrap_err(), OTHER_NAME);
    assert_eq!(server.app().store.counts().await.unwrap().teams, 1);
    let erased = alice.delete(&id, " Atlas ").await.unwrap();
    assert_eq!(erased.ended.as_deref(), Some("erased"));
    assert_eq!(server.app().store.counts().await.unwrap().teams, 0);
    assert!(dir.path().join("a").join(&id).exists());
    alice.forget(&id).await.unwrap();
    assert!(alice.list().await.is_empty());
    // The room is free again: the account makes another one.
    alice.create(&host, "", "Blue", None).await.unwrap();
    task.abort();
}

/// MT-3: a team of protocol 1 left in this data folder (its entry without a protocol) is not opened; its tile says to
/// remove it from this device, never a raw error, and removing it takes it away.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_team_of_protocol_1_left_here_says_to_remove_it() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("a");
    std::fs::create_dir_all(&root).unwrap();
    let id = "0123456789abcdef0123456789abcdef";
    std::fs::write(
        root.join("teams.json"),
        format!(r#"[{{"id":"{id}","name":"Ancienne","base":"https://old.example","host":"old.example"}}]"#),
    )
    .unwrap();
    let store = Arc::new(MemoryStore::default());
    let alice = teams(&root, store);
    let listed = alice.list().await;
    assert_eq!(listed.len(), 1);
    assert!(listed[0].legacy);
    assert_eq!(
        listed[0].last_error.as_deref(),
        Some(escouade_team::TEAM_PROTOCOL_1)
    );
    alice.forget(id).await.unwrap();
    assert!(alice.list().await.is_empty());
    // The words of a server of protocol 1, and of a team of before, as the window says them.
    assert_eq!(
        say(&TeamError::Client(ClientError::ServerProtocol1)),
        escouade_team::SERVER_PROTOCOL_1
    );
    assert_eq!(
        say(&TeamError::TeamProtocol1),
        escouade_team::TEAM_PROTOCOL_1
    );
}

#[test]
fn the_status_says_offline_and_the_changes_waiting() {
    use crate::teams::SyncStatusView;
    assert_eq!(
        SyncStatusView::of(Some(false), 3, 1).label,
        "Hors ligne · 3 changements en attente"
    );
    assert_eq!(
        SyncStatusView::of(Some(false), 1, 1).label,
        "Hors ligne · 1 changement en attente"
    );
    assert_eq!(SyncStatusView::of(Some(false), 0, 1).label, "Hors ligne");
    assert_eq!(
        SyncStatusView::of(Some(true), 2, 1).label,
        "2 changements en attente"
    );
    assert_eq!(SyncStatusView::of(Some(true), 0, 1).label, "");
    assert_eq!(SyncStatusView::of(None, 0, 0).label, "");
}

/// TS-5: a project's operation reaches the other data folder by the live feed, not by the watch (60 s here).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_projects_operation_comes_by_the_live_feed() {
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

    // A project of the whole team, followed by Bob's folder.
    let project = {
        let team = alice.team(&id).unwrap();
        let mut t = team.lock().await;
        let p = t.create_project(None).await.unwrap();
        t.sync_project(p).await.unwrap();
        p
    };
    {
        let team = bob.team(&id).unwrap();
        let mut t = team.lock().await;
        t.follow(project).unwrap();
        t.sync_project(project).await.unwrap();
    }
    let watch_a = tokio::spawn(alice.clone().watch(Duration::from_secs(60)));
    let watch_b = tokio::spawn(bob.clone().watch(Duration::from_secs(60)));
    // Both watches past their first round: the live feeds are up.
    tokio::time::sleep(Duration::from_millis(1500)).await;

    let ticket = {
        let team = alice.team(&id).unwrap();
        let mut t = team.lock().await;
        let ticket = t
            .create_ticket(
                project,
                [("title".to_string(), serde_json::json!("En direct"))]
                    .into_iter()
                    .collect(),
            )
            .unwrap();
        t.flush_project(project).await.unwrap();
        ticket
    };
    let status = alice.status(&id).await.unwrap();
    assert_eq!(
        (status.online, status.pending, status.label.as_str()),
        (Some(true), 0, "")
    );
    let mut seen = false;
    for _ in 0..50 {
        {
            let team = bob.team(&id).unwrap();
            let mut t = team.lock().await;
            if t.replica(&project)
                .unwrap()
                .object(&ticket)
                .unwrap()
                .is_some()
            {
                seen = true;
            }
        }
        if seen {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(seen, "the operation came by the live feed within 5 s");
    watch_a.abort();
    watch_b.abort();
    bob.forget(&id).await.unwrap();
    task.abort();
}

/// OE-1: `escouade-server team pair`. An administrator shows a code for a machine of the team; the command leaves it for
/// the server of the machine's folder, which plays it on the team server's relay and answers its six words; once they
/// are confirmed, the machine is in under the role of service, ranked apart (« Machines de l'équipe »); the
/// administrator takes it out as a device.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_machine_enters_by_team_pair_under_the_role_of_service() {
    use crate::server::teampair;
    let (server, host, task, dir) = server().await;
    let store = Arc::new(MemoryStore::default());
    let alice = teams(&dir.path().join("a"), store.clone());
    let data = dir.path().join("machine");
    let machine = teams(&data.join("teams"), store.clone());
    let token = server.new_team_token().await.unwrap();
    let id = alice
        .create(&host, &token, "ACME", None)
        .await
        .unwrap()
        .team
        .id;

    let shown = alice.pair_start(&id, true).await.unwrap();
    let request = teampair::Request {
        server: host.clone(),
        code: shown.code.clone(),
        name: "ACME".into(),
        id: "r1".into(),
    };
    teampair::ask(&data, &request).unwrap();
    let served = {
        let (machine, data) = (machine.clone(), data.clone());
        tokio::spawn(async move { teampair::serve_once(&machine, &data).await })
    };
    for _ in 0..200 {
        if alice.pair_step(&id).await.unwrap().state == "sent" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(served.await.unwrap(), "the request was taken");
    assert!(
        !data.join("teams").join(teampair::REQUEST).exists(),
        "removed before it is played"
    );
    let answer = teampair::wait(&data, "r1", Duration::from_secs(2)).unwrap();
    assert_eq!(answer.error, None);
    assert_eq!(answer.team.as_deref(), Some("ACME"));
    assert_eq!(answer.words.len(), 6);
    // An answer is for its own request only.
    assert!(teampair::wait(&data, "r1", Duration::from_millis(300)).is_err());

    let_in(&alice, &machine, &id).await;
    let seen = machine.sync(&id).await.unwrap();
    assert_eq!(seen.role, "service");
    assert_eq!(seen.machines.len(), 1);
    assert!(seen.machines[0].me);
    let view = alice.sync(&id).await.unwrap();
    assert_eq!(view.members, 1, "the people of the team, the machine apart");
    assert_eq!(view.admins, 1);
    assert_eq!(view.machines.len(), 1);
    assert_eq!(view.machines[0].devices.len(), 1);
    assert!(!view.machines[0].me);
    // Neither a member's id nor a person: refused; the machine itself, taken out.
    assert!(alice.remove_machine(&id, &"00".repeat(16)).await.is_err());
    let after = alice
        .remove_machine(&id, &view.machines[0].id)
        .await
        .unwrap();
    assert!(after.machines.is_empty());
    task.abort();
}

/// OE-1: no tool of the MCP server gives or takes the role of service, enrolls a machine or removes one: gestures of the
/// window alone.
#[test]
fn no_tool_of_the_mcp_server_gives_or_takes_the_role_of_service() {
    let names: Vec<String> = crate::mcp::tools::Tools::tool_router()
        .list_all()
        .into_iter()
        .map(|t| t.name.to_string())
        .collect();
    assert!(names.len() > 20, "the tools are listed");
    for n in &names {
        for word in ["role", "machine", "pair", "member", "admit", "invite"] {
            assert!(!n.contains(word), "{n} touches {word}");
        }
    }
}

/// MT-8, end to end in the core: the laptop's account is in two teams of one server; « Ajouter un appareil à mon
/// compte » shows a code, the phone types it, and one comparison of six words lets it into both teams, named as on the
/// laptop. « Retirer » then takes it out of both, and the server refuses it.
/// Patient with the server’s 429s, as a gesture of the window (`equipe-geste-patient-429`): its loops empty the device’s
/// bucket on the Mac, and a reading then waits instead of failing.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_device_added_to_the_account_enters_both_teams_and_is_taken_out_of_both() {
    escouade_team::client::patiently(async {
        let (server, host, task, dir) = server().await;
        let store = Arc::new(MemoryStore::default());
        let laptop = teams(&dir.path().join("a"), store.clone());
        let phone = teams(&dir.path().join("b"), store.clone());
        let acme = laptop
            .create(&host, &server.new_team_token().await.unwrap(), "ACME", None)
            .await
            .unwrap()
            .team;
        let blue = laptop
            .create(&host, &server.new_team_token().await.unwrap(), "Blue", None)
            .await
            .unwrap()
            .team;

        let shown = laptop.account_pair_start(&host).await.unwrap();
        assert_eq!((shown.state.as_str(), shown.code.len()), ("waiting", 11));
        let joining = {
            let (p, host, code) = (phone.clone(), host.clone(), shown.code.clone());
            tokio::spawn(async move { p.account_join(&host, &code).await })
        };
        let mut view = shown;
        for _ in 0..200 {
            view = laptop.account_pair_step(&host).await.unwrap();
            if view.state != "waiting" {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        assert_eq!(view.state, "sent");
        assert_eq!(view.teams, 2);
        let joined = joining.await.unwrap().unwrap();
        let mut names: Vec<&str> = joined.teams.iter().map(|t| t.name.as_str()).collect();
        names.sort();
        assert_eq!(
            names,
            ["ACME", "Blue"],
            "both teams, as the laptop names them"
        );
        assert_eq!(joined.words.len(), 6);
        for _ in 0..100 {
            view = laptop.account_pair_step(&host).await.unwrap();
            if view.state == "words" {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        assert_eq!(
            view.words, joined.words,
            "one comparison: the same six words"
        );
        let admitted = laptop.account_pair_admit(&host, &view.words).await.unwrap();
        assert_eq!(admitted.state, "admitted");
        for id in [&acme.id, &blue.id] {
            let mut v = phone.sync(id).await.unwrap();
            for _ in 0..50 {
                if v.joined {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
                v = phone.sync(id).await.unwrap();
            }
            assert!(v.joined, "in {id}");
            assert_eq!(v.role, "admin", "the laptop's role in the team");
        }
        let account = laptop.server_account(&host).await.unwrap();
        assert_eq!(account.devices.len(), 2);
        let phone_id = phone.server_account(&host).await.unwrap().me;
        assert_eq!(
            phone.server_account(&host).await.unwrap().account,
            account.account
        );

        // « Retirer »: out of both teams, refused by the server.
        let after = laptop
            .account_remove_device(&host, &phone_id)
            .await
            .unwrap();
        assert_eq!(after.devices, vec![account.me.clone()]);
        for id in [&acme.id, &blue.id] {
            let v = laptop.sync(id).await.unwrap();
            assert!(v.last_error.is_none());
            assert!(phone
                .sync(id)
                .await
                .map(|v| v.last_error.is_some())
                .unwrap_or(true));
        }
        assert!(phone.server_account(&host).await.is_err());
        task.abort();
    })
    .await;
}

/// A wire to the server that may go mute: what it carries stops, and a new connection is refused.
struct Wire {
    host: String,
    up: Arc<std::sync::atomic::AtomicBool>,
    cut: tokio::sync::watch::Sender<u32>,
}

impl Wire {
    async fn to(server: &str) -> Wire {
        use std::sync::atomic::Ordering;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let host = format!("127.0.0.1:{}", listener.local_addr().unwrap().port());
        let up = Arc::new(std::sync::atomic::AtomicBool::new(true));
        let (cut, seen) = tokio::sync::watch::channel(0u32);
        let (server, on) = (server.to_string(), up.clone());
        tokio::spawn(async move {
            while let Ok((mut from, _)) = listener.accept().await {
                if !on.load(Ordering::SeqCst) {
                    continue;
                }
                let (server, mut seen) = (server.clone(), seen.clone());
                seen.mark_unchanged();
                tokio::spawn(async move {
                    let Ok(mut to) = tokio::net::TcpStream::connect(server).await else {
                        return;
                    };
                    tokio::select! {
                        _ = tokio::io::copy_bidirectional(&mut from, &mut to) => {}
                        _ = seen.changed() => {}
                    }
                });
            }
        });
        Wire { host, up, cut }
    }

    fn set(&self, up: bool) {
        self.up.store(up, std::sync::atomic::Ordering::SeqCst);
        self.cut.send_modify(|n| *n += 1);
    }
}

/// A new device brought to the six words: the laptop's view, and how many devices its account has there.
async fn at_the_words(
    laptop: &Teams,
    phone: &Arc<Teams>,
    host: &str,
) -> crate::teams::AccountPairView {
    let shown = laptop.account_pair_start(host).await.unwrap();
    let joining = {
        let (p, host, code) = (phone.clone(), host.to_string(), shown.code.clone());
        tokio::spawn(async move { p.account_join(&host, &code).await })
    };
    let mut view = shown;
    for _ in 0..300 {
        view = laptop.account_pair_step(host).await.unwrap();
        if view.state == "words" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(view.state, "words");
    assert_eq!(joining.await.unwrap().unwrap().words, view.words);
    view
}

/// A device not admitted is out of the account (ESC-909), whichever way the pairing ends: the words refused, the window
/// closed. The server has it no more, and no round of the watch has anything left to do.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_device_refused_or_given_up_is_out_of_the_account() {
    let (server, host, task, dir) = server_unpaced().await;
    let store = Arc::new(MemoryStore::default());
    let laptop = teams(&dir.path().join("a"), store.clone());
    laptop
        .create(&host, &server.new_team_token().await.unwrap(), "ACME", None)
        .await
        .unwrap();
    for (n, way) in ["refused", "closed"].iter().enumerate() {
        let phone = teams(&dir.path().join(format!("phone-{n}")), store.clone());
        at_the_words(&laptop, &phone, &host).await;
        let account = laptop.server_account(&host).await.unwrap();
        assert_eq!(account.devices.len(), 2);
        assert_eq!(account.pending.len(), 1, "it waits, with no right");
        // It reads nothing of the account meanwhile but itself.
        let seen = phone.server_account(&host).await.unwrap();
        assert_eq!(seen.devices, vec![seen.me.clone()]);
        if *way == "refused" {
            let view = laptop.account_pair_refuse(&host).await.unwrap();
            assert_eq!((view.state.as_str(), view.owed), ("refused", false));
        } else {
            laptop.account_pair_cancel(&host).await;
        }
        let after = laptop.server_account(&host).await.unwrap();
        assert_eq!(after.devices, vec![after.me.clone()], "{way}");
        assert!(phone.server_account(&host).await.is_err(), "{way}");
        assert!(!dir.path().join("a/account-pairings.json").exists());
        assert!(laptop
            .list()
            .await
            .iter()
            .all(|t| !t.account_owed && t.invitations.iter().all(|i| i.refused)));
    }
    task.abort();
}

/// The server mute when the device is refused: the window says what is still to do, the watch does it once the server
/// answers, after a restart of Escouade too (ESC-909).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_device_refused_while_the_server_is_mute_is_taken_out_after_a_restart() {
    let (server, host, task, dir) = server_unpaced().await;
    let wire = Wire::to(&host).await;
    let store = Arc::new(MemoryStore::default());
    let laptop = teams(&dir.path().join("a"), store.clone());
    let phone = teams(&dir.path().join("b"), store.clone());
    laptop
        .create(
            &wire.host,
            &server.new_team_token().await.unwrap(),
            "ACME",
            None,
        )
        .await
        .unwrap();
    at_the_words(&laptop, &phone, &wire.host).await;
    wire.set(false);
    let view = laptop.account_pair_refuse(&wire.host).await.unwrap();
    assert_eq!((view.state.as_str(), view.owed), ("refused", true));
    assert!(laptop.list().await.iter().all(|t| t.account_owed), "said");
    laptop.settle_account_pairings().await;
    assert!(laptop.list().await.iter().all(|t| t.account_owed), "kept");
    laptop.account_pair_cancel(&wire.host).await;
    drop(laptop);

    // Escouade started again, the server back.
    let laptop = teams(&dir.path().join("a"), store.clone());
    assert!(laptop.list().await.iter().all(|t| t.account_owed));
    wire.set(true);
    assert_eq!(
        laptop
            .server_account(&wire.host)
            .await
            .unwrap()
            .devices
            .len(),
        2
    );
    laptop.settle_account_pairings().await;
    let after = laptop.server_account(&wire.host).await.unwrap();
    assert_eq!(after.devices, vec![after.me.clone()]);
    assert!(laptop.list().await.iter().all(|t| !t.account_owed));
    assert!(phone.server_account(&wire.host).await.is_err());
    task.abort();
}

/// Escouade stopped while the six words were on screen: nobody will compare them, the device is taken out at the next
/// launch. Out of time, the same (ESC-909).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_pairing_out_of_time_or_cut_by_a_stop_takes_the_device_out() {
    let (server, host, task, dir) = server_unpaced().await;
    let store = Arc::new(MemoryStore::default());
    let laptop = teams(&dir.path().join("a"), store.clone());
    laptop
        .create(&host, &server.new_team_token().await.unwrap(), "ACME", None)
        .await
        .unwrap();
    let phone = teams(&dir.path().join("b"), store.clone());
    let words = at_the_words(&laptop, &phone, &host).await.words;
    // Under way: the watch leaves it alone.
    laptop.settle_account_pairings().await;
    assert_eq!(laptop.server_account(&host).await.unwrap().devices.len(), 2);
    laptop.account_pairing_out_of_time(&host).await;
    let late = laptop.account_pair_admit(&host, &words).await.unwrap();
    assert_eq!((late.state.as_str(), late.owed), ("expired", false));
    assert_eq!(laptop.server_account(&host).await.unwrap().devices.len(), 1);

    let phone = teams(&dir.path().join("c"), store.clone());
    at_the_words(&laptop, &phone, &host).await;
    drop(laptop);
    let laptop = teams(&dir.path().join("a"), store.clone());
    laptop.settle_account_pairings().await;
    assert_eq!(laptop.server_account(&host).await.unwrap().devices.len(), 1);
    assert!(phone.server_account(&host).await.is_err());
    task.abort();
}

/// MT-8 over the team server's own certificate (§ 4.5): the phone pins nothing before the code. Its pin comes in the
/// answer the code seals, checked against the certificate the phone sees before the token leaves: never on first
/// sight. Typed under another address, which the laptop has no pin for, the phone stops and pins nothing. The pins of
/// the laptop's other servers come too, without replacing one the phone holds.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_new_device_gets_the_servers_pins_by_the_code_never_on_first_sight() {
    use escouade_cert::own::OwnCert;
    use escouade_cert::{Fingerprint, Kind, Pin, Proof, ServerId, TlsMode};

    let dir = tempfile::tempdir().unwrap();
    let config = escouade_team_server::config::Config::in_folder(dir.path().join("server"));
    let server = Arc::new(escouade_team_server::Server::open(config).await.unwrap());
    let (own, _) = OwnCert::load_or_create(
        &dir.path().join("server-tls"),
        Kind::Team,
        &["127.0.0.1".into(), "localhost".into()],
    )
    .unwrap();
    let own = Arc::new(own);
    server.set_tls(Some(TlsMode::Own), Some(own.clone()));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let (s, tls) = (server.clone(), own.server_config());
    let task = tokio::spawn(async move {
        let _ = s.serve(listener, Some(tls), std::future::pending()).await;
    });
    let url = format!("https://127.0.0.1:{port}");
    let other_name = format!("https://localhost:{port}");
    let (laptop_data, phone_data) = (dir.path().join("laptop"), dir.path().join("phone"));
    let store = Arc::new(MemoryStore::default());
    let laptop = teams(&laptop_data.join("teams"), store.clone());
    let phone = teams(&phone_data.join("teams"), store.clone());
    let settings = crate::model::Settings::default();
    let fingerprint = own.fingerprint();

    // The laptop: the server pinned by a proof, two teams; another server of its pinned too.
    crate::servertrust::prove(
        &settings,
        &laptop_data,
        &url,
        &Proof::Pasted(&fingerprint.display()),
    )
    .await
    .unwrap();
    let elsewhere = "https://run.example.test";
    let pin = |b: u8| Pin {
        fingerprint: Fingerprint([b; 32]),
        server: ServerId([b; 16]),
        kind: Kind::Run,
        since: 1,
    };
    crate::servertrust::pins(&laptop_data)
        .set(elsewhere, Some(pin(7)))
        .unwrap();
    let third = "https://third.example.test";
    crate::servertrust::pins(&laptop_data)
        .set(third, Some(pin(8)))
        .unwrap();
    crate::servertrust::pins(&phone_data)
        .set(third, Some(pin(9)))
        .unwrap();
    let acme = laptop
        .create(&url, &server.new_team_token().await.unwrap(), "ACME", None)
        .await
        .unwrap()
        .team;
    let blue = laptop
        .create(&url, &server.new_team_token().await.unwrap(), "Blue", None)
        .await
        .unwrap()
        .team;
    assert!(crate::servertrust::pinned_fingerprint(&phone_data, &url).is_none());

    // Under an address the laptop has no pin for: the phone stops before the token, and pins nothing.
    let shown = laptop.account_pair_start(&url).await.unwrap();
    let joining = {
        let (p, other, code) = (phone.clone(), other_name.clone(), shown.code.clone());
        tokio::spawn(async move { p.account_join(&other, &code).await })
    };
    for _ in 0..200 {
        if laptop.account_pair_step(&url).await.unwrap().state != "waiting" || joining.is_finished()
        {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let e = joining.await.unwrap().unwrap_err();
    assert!(e.contains("rien n’a été envoyé"), "{e}");
    assert!(crate::servertrust::pinned_fingerprint(&phone_data, &other_name).is_none());
    assert!(crate::servertrust::pinned_fingerprint(&phone_data, &url).is_none());
    assert!(crate::servertrust::pins(&phone_data)
        .get(elsewhere)
        .is_none());
    assert!(
        phone.server_account(&url).await.is_err(),
        "not in the account"
    );
    laptop.account_pair_cancel(&url).await;

    // Under the server's own address: the pin comes by the code, and is the certificate the phone sees.
    let shown = laptop.account_pair_start(&url).await.unwrap();
    let joining = {
        let (p, url, code) = (phone.clone(), url.clone(), shown.code.clone());
        tokio::spawn(async move { p.account_join(&url, &code).await })
    };
    let mut view = shown;
    for _ in 0..200 {
        view = laptop.account_pair_step(&url).await.unwrap();
        if view.state != "waiting" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(view.state, "sent");
    let joined = joining.await.unwrap().unwrap();
    assert_eq!(
        joined.pins, 1,
        "the other server's pin; the third one held already"
    );
    assert_eq!(
        crate::servertrust::pinned_fingerprint(&phone_data, &url),
        Some(fingerprint.display())
    );
    let phone_pins = crate::servertrust::pins(&phone_data);
    assert_eq!(
        phone_pins.get(elsewhere).map(|p| p.fingerprint),
        Some(Fingerprint([7; 32]))
    );
    assert_eq!(
        phone_pins.get(third).map(|p| p.fingerprint),
        Some(Fingerprint([9; 32]))
    );
    for _ in 0..100 {
        view = laptop.account_pair_step(&url).await.unwrap();
        if view.state == "words" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(view.words, joined.words);
    laptop.account_pair_admit(&url, &view.words).await.unwrap();
    for id in [&acme.id, &blue.id] {
        let mut v = phone.sync(id).await.unwrap();
        for _ in 0..50 {
            if v.joined {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
            v = phone.sync(id).await.unwrap();
        }
        assert!(v.joined, "in {id}, over the pinned certificate");
    }
    task.abort();
}

/// The file of the fingerprints cannot be read any more (ESC-909): nothing goes to the servers it named, the screens say
/// it, and the fingerprint of the server's log proves it again. Another one proves nothing.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_unreadable_file_of_fingerprints_refuses_until_the_server_is_proved_again() {
    use crate::servers::recognize::{recognize, AddProblem, Recognition};
    use escouade_cert::own::OwnCert;
    use escouade_cert::{Kind, Proof, TlsMode};
    let dir = tempfile::tempdir().unwrap();
    let config = escouade_team_server::config::Config::in_folder(dir.path().join("server"));
    let server = Arc::new(escouade_team_server::Server::open(config).await.unwrap());
    let (own, _) = OwnCert::load_or_create(
        &dir.path().join("server-tls"),
        Kind::Team,
        &["127.0.0.1".into()],
    )
    .unwrap();
    let own = Arc::new(own);
    server.set_tls(Some(TlsMode::Own), Some(own.clone()));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("https://{}", listener.local_addr().unwrap());
    let (s, tls) = (server.clone(), own.server_config());
    let task = tokio::spawn(async move {
        let _ = s.serve(listener, Some(tls), std::future::pending()).await;
    });
    let settings = crate::model::Settings::default();
    let fingerprint = own.fingerprint().display();
    let store = Arc::new(MemoryStore::default());
    let before = dir.path().join("before");
    let acme = {
        let pc = teams(&before.join("teams"), store.clone());
        crate::servertrust::prove(&settings, &before, &url, &Proof::Pasted(&fingerprint))
            .await
            .unwrap();
        pc.create(&url, &server.new_team_token().await.unwrap(), "ACME", None)
            .await
            .unwrap()
            .team
    };

    // The same computer started again, its file damaged.
    let data = dir.path().join("after");
    copy_folder(&before, &data);
    std::fs::write(data.join("server-pins.json"), b"{ \"https://1").unwrap();
    let pc = teams(&data.join("teams"), store);
    let view = pc.list().await.remove(0);
    assert!(view.pins_lost);
    let said = match pc.sync(&acme.id).await {
        Ok(v) => v.last_error.unwrap_or_default(),
        Err(e) => e,
    };
    assert!(said.contains("illisible"), "{said}");
    let allow = |_: &str| Ok(());
    let Recognition::Problem { problem, .. } = recognize(&settings, &data, &allow, &url).await
    else {
        panic!("taken")
    };
    assert!(
        matches!(problem, AddProblem::PinsLost { own: true, .. }),
        "{problem:?}"
    );
    assert!(
        pc.reprove(&url, "").await.is_err(),
        "its own certificate needs a proof"
    );
    let other = escouade_cert::Fingerprint([3; 32]).display();
    assert!(pc.reprove(&url, &other).await.is_err());
    assert!(pc.list().await[0].pins_lost);

    pc.reprove(&url, &fingerprint).await.unwrap();
    assert!(!pc.list().await[0].pins_lost);
    let v = pc.sync(&acme.id).await.unwrap();
    assert!(v.last_error.is_none(), "{:?}", v.last_error);
    assert!(matches!(
        recognize(&settings, &data, &allow, &url).await,
        Recognition::Recognized(_)
    ));
    task.abort();
}

fn copy_folder(from: &std::path::Path, to: &std::path::Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().flatten() {
        let dest = to.join(e.file_name());
        if e.path().is_dir() {
            copy_folder(&e.path(), &dest);
        } else {
            std::fs::copy(e.path(), dest).unwrap();
        }
    }
}

/// The bounds of a server open to the Internet (MT-9): each its words, in both languages, with when to try again.
#[test]
fn each_bound_of_the_server_says_what_it_stops_and_when_to_try_again() {
    use crate::i18n::Lang;
    use crate::teams::bound_refusal;
    let said = |code: &str, secs, lang| bound_refusal(code, Some(secs), lang).unwrap();
    for (code, fr, en) in [
        ("accounts_rate", "nouveaux comptes", "new accounts"),
        ("requests_rate", "demandes d’entrée", "requests to join"),
        ("teams_rate", "trop d’équipes", "too many teams"),
    ] {
        let (f, e) = (said(code, 700, Lang::Fr), said(code, 700, Lang::En));
        assert!(
            f.contains(fr) && f.ends_with("réessaie dans 12 min."),
            "{f}"
        );
        assert!(e.contains(en) && e.ends_with("try again in 12 min."), "{e}");
    }
    for (secs, fr, en) in [
        (5, "dans moins d’une minute.", "in less than a minute."),
        (60, "dans 1 min.", "in 1 min."),
        (3600, "dans 1 h.", "in 1 h."),
        (86_400, "dans 24 h.", "in 24 h."),
        (604_800, "dans 7 j.", "in 7 d."),
    ] {
        assert!(said("teams_rate", secs, Lang::Fr).ends_with(fr));
        assert!(said("teams_rate", secs, Lang::En).ends_with(en));
    }
    let full = said("team_requests_full", 604_800, Lang::Fr);
    assert!(full.starts_with("Trop de demandes en attente pour cette équipe"));
    assert!(said("requests_waiting", 604_800, Lang::En).contains("cancel one"));
    // A server that says no hour; a code that is no bound.
    let later = bound_refusal("accounts_rate", None, Lang::Fr).unwrap();
    assert!(later.ends_with("réessaie plus tard."));
    assert!(bound_refusal("rate_limited", Some(3), Lang::Fr).is_none());
}

/// A fourth team the same day, against the published bounds: the window says it at once, not after the 30 s a gesture
/// waits out a pace.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_bound_reached_is_said_at_once_with_when_to_try_again() {
    use escouade_team_server::db::Creators;
    let (server, host, task, dir) = server().await;
    let alice = teams(&dir.path().join("a"), Arc::new(MemoryStore::default()));
    policy(&server, |p| {
        p.creators = Creators::Anyone;
        p.teams_per_account = 10;
    })
    .await;
    for name in ["One", "Two", "Three"] {
        alice.create(&host, "", name, None).await.unwrap();
    }
    let started = std::time::Instant::now();
    let refused = escouade_team::client::patiently(alice.create(&host, "", "Four", None))
        .await
        .unwrap_err();
    assert!(started.elapsed() < Duration::from_secs(10));
    assert!(
        refused.contains("24 h"),
        "what stops it and when to try again: {refused}"
    );
    assert_eq!(alice.list().await.len(), 3);
    task.abort();
}
