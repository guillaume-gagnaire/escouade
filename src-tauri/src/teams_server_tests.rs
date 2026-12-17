//! « Gérer le serveur » from the core (MT-10), against the real `escouade-team-server` over its own certificate: the
//! owner's page and gestures, refused to another account; a certificate renewed, then a server installed again and
//! restored, both followed by the members without a question; a recovery asked, granted, refused; the entry that
//! blocks a team removed by the operator its administrator asked.

use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;

use crate::integrations::secrets::{MemoryStore, SecretStore};
use crate::servertrust;
use crate::teams::Teams;
use crate::teams_tests::{let_in, teams};
use escouade_team_server::config::{Config, Rates};
use escouade_team_server::Server;

/// A team server over its own certificate on the loopback, inscribed to an owner's key.
struct Place {
    server: Arc<Server>,
    addr: SocketAddr,
    url: String,
    /// What its log says: the whole fingerprint of its certificate.
    fingerprint: String,
    data: tempfile::TempDir,
    stop: tokio::sync::oneshot::Sender<()>,
    task: tokio::task::JoinHandle<()>,
}

const OWNER_SEED: [u8; 32] = [21; 32];
const CLAIM_KEY: [u8; 32] = [22; 32];

/// The rates as served, but the address's: every computer of a test is on 127.0.0.1 and they share one bucket of the
/// address, where real ones have one each. A recovery's test (four computers and the operator) asks some 170 requests
/// in two seconds: on a fast machine (the CI's Mac) it emptied the default burst (run 50157075641). Each device keeps
/// its own bucket, and the pairing's its own (`teamboard::tests::server_with` does the same).
async fn place(at: Option<SocketAddr>) -> Place {
    let rates = Rates {
        per_address: escouade_team_server::config::Rate {
            per_second: 1000.0,
            burst: 4000.0,
        },
        ..Rates::default()
    };
    place_with(at, rates).await
}

/// A server whose rates let pass what a test asks at once.
async fn place_unpaced(at: Option<SocketAddr>) -> Place {
    place_with(at, Rates::unpaced()).await
}

async fn place_with(at: Option<SocketAddr>, rates: Rates) -> Place {
    let data = tempfile::tempdir().unwrap();
    let mut config = Config::in_folder(data.path());
    config.rates = rates;
    let owner = ed25519_dalek::SigningKey::from_bytes(&OWNER_SEED);
    config.claim.owner = Some(escouade_cert::claim::OwnerKey(
        owner.verifying_key().to_bytes(),
    ));
    config.claim.claim_key = Some(CLAIM_KEY);
    let names = vec!["localhost".to_string(), "127.0.0.1".to_string()];
    let s =
        escouade_team_server::tls::serving(None, None, false, false, data.path(), &names).unwrap();
    let fingerprint = s.own.as_ref().unwrap().fingerprint().display();
    let server = Arc::new(Server::open(config).await.unwrap());
    server.set_tls(s.mode, s.own.clone());
    let addr = at.unwrap_or_else(|| "127.0.0.1:0".parse().unwrap());
    let mut listener = None;
    for _ in 0..100 {
        match tokio::net::TcpListener::bind(addr).await {
            Ok(l) => {
                listener = Some(l);
                break;
            }
            Err(_) => tokio::time::sleep(std::time::Duration::from_millis(100)).await,
        }
    }
    let listener = listener.expect("the port is free again");
    let addr = listener.local_addr().unwrap();
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let served = server.clone();
    let tls = s.tls;
    let task = tokio::spawn(async move {
        let _ = served
            .serve(listener, tls, async {
                let _ = stopped.await;
            })
            .await;
    });
    Place {
        server,
        addr,
        url: format!("https://{addr}"),
        fingerprint,
        data,
        stop,
        task,
    }
}

impl Place {
    /// Stopped for good, its disk lost; its address is free again.
    async fn lost(self) -> SocketAddr {
        let _ = self.stop.send(());
        let _ = tokio::time::timeout(std::time::Duration::from_secs(5), self.task).await;
        drop(self.server);
        drop(self.data);
        self.addr
    }
}

/// A computer of its own: its data folder, its keychain.
fn computer(root: &Path, name: &str) -> Arc<Teams> {
    started(root, name, Arc::new(MemoryStore::default()))
}

fn started(root: &Path, name: &str, store: Arc<dyn SecretStore>) -> Arc<Teams> {
    teams(&root.join(name).join("teams"), store)
}

async fn claim(teams: &Teams, url: &str) {
    let by = escouade_team::claim::By::Owner {
        seed: &OWNER_SEED,
        claim_key: Some(&CLAIM_KEY),
        pasted: None,
    };
    if let Err(e) = teams.claim_server(url, by).await {
        panic!("the claim: {e:?}");
    }
}

/// Alice owns the server and her team « ACME » there; Bob is in it, its certificate pinned on both.
struct Acme {
    alice: Arc<Teams>,
    bob: Arc<Teams>,
    /// Bob's keychain.
    store: Arc<dyn SecretStore>,
    id: String,
    words: Vec<String>,
    six: Vec<String>,
}

async fn acme(root: &Path, p: &Place) -> Acme {
    let store: Arc<dyn SecretStore> = Arc::new(MemoryStore::default());
    let (alice, bob) = (computer(root, "alice"), started(root, "bob", store.clone()));
    claim(&alice, &p.url).await;
    let made = alice
        .create(
            &p.url,
            &p.server.new_team_token().await.unwrap(),
            "ACME",
            None,
        )
        .await
        .unwrap();
    let id = made.team.id.clone();
    bob.reprove(&p.url, &p.fingerprint).await.unwrap();
    let invite = alice.invite(&id, "member", None).await.unwrap();
    bob.join(&invite.url, "ACME").await.unwrap();
    let_in(&alice, &bob, &id).await;
    Acme {
        alice,
        bob,
        store,
        id,
        words: made.words,
        six: made.team.fingerprint,
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_page_and_its_gestures_are_the_owner_s_and_refused_to_a_member() {
    // As the commands run them: the page reads many routes, and a 429 is waited out.
    escouade_team::client::patiently(the_page_and_its_gestures()).await;
}

async fn the_page_and_its_gestures() {
    let dir = tempfile::tempdir().unwrap();
    let p = place(None).await;
    let host = p.addr.to_string();
    let Acme { alice, bob, id, .. } = acme(dir.path(), &p).await;

    let page = alice.server_manage(&host).await.unwrap();
    assert_eq!(page.role, "owner");
    assert_eq!(page.policy.creators, "allowed");
    assert_eq!(page.teams.len(), 1);
    assert_eq!(page.teams[0].name.as_deref(), Some("ACME"));
    // Theirs, and the founder `new_team_token` made.
    assert_eq!((page.teams[0].accounts, page.teams[0].devices), (3, 3));
    assert_eq!(
        page.setup.certificate.as_deref(),
        Some(p.fingerprint.as_str())
    );
    assert!(page
        .audit_key
        .as_ref()
        .is_some_and(|k| !k.public_key.is_empty()));
    assert!(page.roles.iter().any(|r| r.me && r.role == "owner"));
    // Read many times in a row, past the server's burst: slower, never refused.
    for _ in 0..15 {
        alice.server_manage(&host).await.unwrap();
    }

    // The policy, written whole and read back.
    let ask = crate::teams::ServerPolicyAsk {
        creators: "anyone".into(),
        team_bytes: 3 << 30,
        server_bytes: 50 << 30,
        max_teams: 40,
        teams_per_account: 4,
        max_file: Some(10 << 20),
    };
    let page = alice.server_policy_set(&host, &ask).await.unwrap();
    assert_eq!(page.policy.creators, "anyone");
    assert_eq!(page.policy.team_bytes, 3 << 30);
    assert_eq!(page.policy.max_file, Some(10 << 20));

    // Bob, a member, is refused every one of them, and manages no server.
    alice.read_managed(true).await;
    bob.read_managed(true).await;
    assert_eq!(alice.managed().len(), 1);
    assert!(bob.managed().is_empty());
    let to = dir.path().join("bob.backup");
    let refusals = [
        bob.server_manage(&host).await.unwrap_err(),
        bob.server_policy_set(&host, &ask).await.unwrap_err(),
        bob.server_team_act(&host, &id, "suspend", None, None)
            .await
            .unwrap_err(),
        bob.server_settle(&host, "00", true).await.unwrap_err(),
        bob.server_rotate(&host).await.unwrap_err(),
        bob.server_update(&host).await.unwrap_err(),
    ];
    for r in refusals {
        assert!(r.contains("à qui gère le serveur"), "{r}");
    }
    assert!(bob
        .server_backup(&host, to.to_str().unwrap())
        .await
        .is_err());
    assert!(!to.exists());

    // Named an operator, by his name's account, Bob manages it; the backup stays the owner's.
    let account = bob.server_account(&host).await.unwrap().account;
    let page = alice
        .server_role_set(&host, &account, "operator", true)
        .await
        .unwrap();
    assert!(page
        .roles
        .iter()
        .any(|r| r.account == account && r.role == "operator"));
    assert_eq!(bob.server_manage(&host).await.unwrap().role, "operator");
    let refused = bob
        .server_backup(&host, to.to_str().unwrap())
        .await
        .unwrap_err();
    assert!(
        refused.contains("propriétaire du serveur seul"),
        "{refused}"
    );
    let refused = bob
        .server_role_set(&host, &account, "operator", false)
        .await
        .unwrap_err();
    assert!(!refused.is_empty());

    // A team suspended, served again, bounded; erased only with its id typed again.
    let page = alice
        .server_team_act(&host, &id, "suspend", None, None)
        .await
        .unwrap();
    assert!(page.teams[0].suspended_at.is_some());
    alice
        .server_team_act(&host, &id, "resume", None, None)
        .await
        .unwrap();
    let page = alice
        .server_team_act(&host, &id, "quota", Some(1 << 30), None)
        .await
        .unwrap();
    assert_eq!(page.teams[0].quota, Some(1 << 30));
    let refused = alice
        .server_team_act(&host, &id, "erase", None, Some("ACME"))
        .await
        .unwrap_err();
    assert!(refused.contains("rien n’est effacé"), "{refused}");

    // The server's audit key, inscribed by the team's administrator alone, read from the server.
    assert!(bob.audit_inscribe_server(&id).await.is_err());
    alice.audit_inscribe_server(&id).await.unwrap();
    let inscribed = alice.audit_screen(&id).await.unwrap().server_keys;
    assert_eq!(inscribed.len(), 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_certificate_renewed_is_followed_by_the_members_without_a_question() {
    let dir = tempfile::tempdir().unwrap();
    let p = place(None).await;
    let host = p.addr.to_string();
    let Acme {
        alice,
        bob,
        store,
        id,
        ..
    } = acme(dir.path(), &p).await;
    let bobs = dir.path().join("bob");
    assert_eq!(
        servertrust::pinned_fingerprint(&bobs, &p.url).as_deref(),
        Some(p.fingerprint.as_str())
    );

    let new = alice.server_rotate(&host).await.unwrap();
    assert_ne!(new, p.fingerprint);
    // Bob's Escouade started again meets the new certificate: followed, nothing asked nor said.
    drop(bob);
    let bob = started(dir.path(), "bob", store);
    let read = bob.sync(&id).await.unwrap();
    assert!(read.last_error.is_none(), "{:?}", read.last_error);
    assert!(!read.certificate_changed);
    assert_eq!(
        servertrust::pinned_fingerprint(&bobs, &p.url),
        Some(new.clone())
    );
    assert!(alice.sync(&id).await.unwrap().last_error.is_none());
    // The team code's card carries it from now on.
    assert_eq!(
        servertrust::pinned_fingerprint(&dir.path().join("alice"), &p.url),
        Some(new)
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_server_installed_again_and_restored_is_followed_on_an_administrator_s_word() {
    let dir = tempfile::tempdir().unwrap();
    let first = place(None).await;
    let (url, host) = (first.url.clone(), first.addr.to_string());
    let Acme { alice, bob, id, .. } = acme(dir.path(), &first).await;

    let file = dir.path().join("acme.escouade-team");
    let done = alice
        .server_backup(&host, file.to_str().unwrap())
        .await
        .unwrap();
    assert_eq!(done.step, "done");
    assert_eq!(done.size, std::fs::metadata(&file).unwrap().len());
    // The private key of the certificate is nowhere in it: no file of the server's `tls` folder is.
    let archive = std::fs::read(&file).unwrap();
    let mut keys = 0;
    for f in walk(first.data.path()) {
        let bytes = std::fs::read(&f).unwrap();
        let text = String::from_utf8_lossy(&bytes).into_owned();
        if text.contains("PRIVATE KEY") {
            keys += 1;
            let line = text.lines().nth(1).unwrap().to_string();
            assert!(!contains(&archive, line.as_bytes()), "{}", f.display());
        }
    }
    assert!(keys > 0, "the server has a certificate of its own");
    assert!(!contains(&archive, b"PRIVATE KEY"));

    let old = page_pin(dir.path(), "bob", &url);
    // The disk is lost; a new server at the same address, another certificate.
    let addr = first.lost().await;
    let new = place(Some(addr)).await;
    assert_ne!(new.fingerprint, old);
    // Bob is kept away: told, nothing sent, his pin as it was.
    let kept = bob.sync(&id).await.unwrap();
    assert!(kept.certificate_changed, "{:?}", kept.last_error);
    assert!(kept
        .last_error
        .unwrap()
        .contains("a changé sans être signé"));
    assert_eq!(page_pin(dir.path(), "bob", &url), old);

    // « Ajouter un serveur » on her computer: a new server that waits for its owner, its proof asked, the old pin kept.
    let alices = dir.path().join("alice");
    let seen = crate::servers::recognize::recognize(
        &crate::model::Settings::default(),
        &alices,
        &|_| Ok(()),
        &url,
    )
    .await;
    let crate::servers::recognize::Recognition::Recognized(seen) = seen else {
        panic!("{seen:?}");
    };
    assert_eq!(seen.claimable, Some(true));
    assert_eq!(seen.certificate, "own");
    assert!(seen.needs_proof.is_some());
    assert_eq!(page_pin(dir.path(), "alice", &url), old);

    // Alice claims it as its owner, then restores: her team is there, read at once, the certificate said to it.
    claim(&alice, &url).await;
    let done = alice
        .server_restore(&host, file.to_str().unwrap())
        .await
        .unwrap();
    assert_eq!((done.step.as_str(), done.teams), ("done", 1));
    let read = alice.sync(&id).await.unwrap();
    assert!(read.last_error.is_none(), "{:?}", read.last_error);

    // Taken now: to Bob it is a certificate changed, refused as before.
    let bobs = crate::servers::recognize::recognize(
        &crate::model::Settings::default(),
        &dir.path().join("bob"),
        &|_| Ok(()),
        &url,
    )
    .await;
    assert!(
        format!("{bobs:?}").contains("CertificateChanged"),
        "{bobs:?}"
    );

    // Bob follows it on her word, without a question.
    let read = bob.sync(&id).await.unwrap();
    assert!(read.last_error.is_none(), "{:?}", read.last_error);
    assert!(!read.certificate_changed);
    assert_eq!(page_pin(dir.path(), "bob", &url), new.fingerprint);
    // A server that holds teams is not restored over.
    let refused = alice
        .server_restore(&host, file.to_str().unwrap())
        .await
        .unwrap_err();
    assert!(refused.contains("serveur neuf"), "{refused}");
}

/// A backup right after others wrote: what Alice's device still has to answer (the beacon of the new epoch) and the word
/// of a certificate just renewed are in it, so that her device, which then reads them, takes the server restored.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_this_device_has_to_write_goes_before_the_backup() {
    let dir = tempfile::tempdir().unwrap();
    let first = place_unpaced(None).await;
    let (url, host) = (first.url.clone(), first.addr.to_string());
    let Acme { alice, bob, id, .. } = acme(dir.path(), &first).await;
    for _ in 0..3 {
        alice.sync(&id).await.unwrap();
        bob.sync(&id).await.unwrap();
    }
    let renewed = alice.server_rotate(&host).await.unwrap();
    // Bob changes the team's keys, and his device has nothing left to write: Alice's read nothing of it yet.
    let team = bob.team(&id).unwrap();
    let rotate = escouade_team::crypto::Change::Rotate;
    team.lock().await.apply(rotate).await.unwrap();
    let mut read = 0;
    loop {
        bob.sync(&id).await.unwrap();
        let now = team.lock().await.read_up_to();
        if now == read {
            break;
        }
        read = now;
    }

    let file = dir.path().join("acme.escouade-team");
    alice
        .server_backup(&host, file.to_str().unwrap())
        .await
        .unwrap();
    // Her watch goes on until the server is lost: it reads back all she wrote.
    for _ in 0..4 {
        let read = alice.sync(&id).await.unwrap();
        assert!(read.last_error.is_none(), "{:?}", read.last_error);
    }
    let hers = alice.team(&id).unwrap().lock().await.read_up_to();
    assert!(hers > read, "her device answered: {hers}, after {read}");
    assert_eq!(page_pin(dir.path(), "alice", &url), renewed);

    let new = place_unpaced(Some(first.lost().await)).await;
    claim(&alice, &url).await;
    alice
        .server_restore(&host, file.to_str().unwrap())
        .await
        .unwrap();
    let read = alice.sync(&id).await.unwrap();
    assert!(read.alarm.is_none(), "{:?}", read.alarm);
    assert!(read.last_error.is_none(), "{:?}", read.last_error);
    // Bob read nothing written since: he follows the new certificate on her word.
    let read = bob.sync(&id).await.unwrap();
    assert!(read.last_error.is_none(), "{:?}", read.last_error);
    assert_eq!(page_pin(dir.path(), "bob", &url), new.fingerprint);
}

/// The way out of a backup older than what the devices read: each stops on the alarm; the administrator sees the state
/// found, with Carol, removed since, ticked to go; the 24 words bring the team back on their device without her, in
/// the place of the team that was stopped there, and the members come back by an invitation.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn after_a_backup_too_old_the_words_bring_the_team_back_then_its_members() {
    let dir = tempfile::tempdir().unwrap();
    let first = place_unpaced(None).await;
    let (url, host) = (first.url.clone(), first.addr.to_string());
    let Acme {
        alice,
        bob,
        id,
        words,
        six,
        ..
    } = acme(dir.path(), &first).await;
    let carol = computer(dir.path(), "carol");
    carol.reprove(&url, &first.fingerprint).await.unwrap();
    let invite = alice.invite(&id, "member", None).await.unwrap();
    carol.join(&invite.url, "ACME").await.unwrap();
    let_in(&alice, &carol, &id).await;
    let member = carol.team(&id).unwrap().lock().await.identity().member;
    let file = dir.path().join("acme.escouade-team");
    alice
        .server_backup(&host, file.to_str().unwrap())
        .await
        .unwrap();
    // Since the backup, and read by both: Carol is removed.
    let team = alice.team(&id).unwrap();
    team.lock().await.remove_member(member).await.unwrap();
    drop(team);
    for _ in 0..2 {
        alice.sync(&id).await.unwrap();
        bob.sync(&id).await.unwrap();
    }

    let new = place_unpaced(Some(first.lost().await)).await;
    claim(&alice, &url).await;
    alice
        .server_restore(&host, file.to_str().unwrap())
        .await
        .unwrap();
    bob.reprove(&url, &new.fingerprint).await.unwrap();
    for who in [&alice, &bob] {
        let _ = who.sync(&id).await;
        let alarm = who.list().await.remove(0).alarm;
        assert_eq!(alarm.expect("the alarm").kind, "rollback");
    }

    // She owns the server: she grants her own recovery, the team stopped still on her device.
    let (words, six) = (words.join(" "), six.join(" "));
    let asked = alice.recovery_ask(&url, &id, None).await.unwrap();
    alice.server_settle(&host, &asked.id, true).await.unwrap();
    assert_eq!(alice.recoveries().await[0].state, "granted");
    // A state nobody was shown is not recovered.
    let unseen = crate::teams::RecoverChoice {
        state: "00".repeat(32),
        ..Default::default()
    };
    for choice in [Default::default(), unseen] {
        let refused = alice.recover_asked(&asked.id, &words, &six, "", &choice);
        let refused = refused.await.unwrap_err();
        assert!(refused.contains("Relis d’abord l’état"), "{refused}");
    }
    let found = alice
        .recover_look_asked(&asked.id, &words, &six)
        .await
        .unwrap();
    assert_eq!((found.team.as_str(), found.members.len()), (id.as_str(), 3));
    assert_eq!(found.against.as_deref(), Some("earlier"));
    assert!(found.at.is_some() && found.known_at >= found.at);
    let gone: Vec<_> = found.members.iter().filter(|m| m.known_gone).collect();
    assert_eq!(gone.len(), 1);
    assert_eq!(gone[0].id, hex::encode(member.0));
    assert_eq!(found.members.iter().filter(|m| m.me).count(), 1);
    // Looked at and left: the team stopped here and the request are as they were.
    assert!(alice.list().await[0].alarm.is_some());
    assert_eq!(alice.recoveries().await[0].state, "granted");
    let choice = crate::teams::RecoverChoice {
        state: found.state.clone(),
        members: vec![gone[0].id.clone()],
        devices: vec![],
    };
    let back = alice
        .recover_asked(&asked.id, &words, &six, "", &choice)
        .await
        .unwrap();
    assert_eq!(back.team.name, "ACME", "the name it had here");
    let team = alice.team(&id).unwrap();
    assert_eq!(team.lock().await.roster().unwrap().role(&member), None);
    drop(team);
    let hers = carol.sync(&id).await;
    assert!(hers.is_err() || hers.is_ok_and(|t| t.alarm.is_some() || t.last_error.is_some()));
    assert_eq!(
        (back.team.id.as_str(), back.team.role.as_str()),
        (id.as_str(), "admin")
    );

    bob.forget(&id).await.unwrap();
    let invite = alice.invite(&id, "member", None).await.unwrap();
    bob.join(&invite.url, "ACME").await.unwrap();
    let_in(&alice, &bob, &id).await;
    for who in [&alice, &bob] {
        let read = who.sync(&id).await.unwrap();
        assert!(read.alarm.is_none() && read.last_error.is_none());
    }
    // A team that works here is not recovered over.
    let asked = alice.recovery_ask(&url, &id, None).await.unwrap();
    alice.server_settle(&host, &asked.id, true).await.unwrap();
    alice.recoveries().await;
    let (words, six) = (back.words.join(" "), six.as_str());
    let refused = alice.recover_look_asked(&asked.id, &words, six).await;
    assert!(refused.unwrap_err().contains("rien à récupérer"));
    alice.recovery_forget(&asked.id).await.unwrap();
}

/// A team that does not answer (held here by another reading) never keeps the backup of its server waiting.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_team_that_does_not_answer_never_holds_the_backup() {
    let dir = tempfile::tempdir().unwrap();
    let p = place(None).await;
    let host = p.addr.to_string();
    let Acme { alice, id, .. } = acme(dir.path(), &p).await;
    let team = alice.team(&id).unwrap();
    let held = team.lock().await;
    let file = dir.path().join("acme.escouade-team");
    let backup = alice.server_backup(&host, file.to_str().unwrap());
    let done = tokio::time::timeout(std::time::Duration::from_secs(60), backup)
        .await
        .expect("the backup goes on")
        .unwrap();
    assert_eq!(done.step, "done");
    assert!(file.exists());
    drop(held);
}

/// The fingerprint `who` pins for the server.
fn page_pin(root: &Path, who: &str, url: &str) -> String {
    servertrust::pinned_fingerprint(&root.join(who), url).unwrap()
}

fn contains(bytes: &[u8], what: &[u8]) -> bool {
    bytes.windows(what.len()).any(|w| w == what)
}

fn walk(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        if e.path().is_dir() {
            out.extend(walk(&e.path()));
        } else {
            out.push(e.path());
        }
    }
    out
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_recovery_is_asked_granted_by_the_operator_and_refused() {
    let dir = tempfile::tempdir().unwrap();
    let p = place(None).await;
    let host = p.addr.to_string();
    let Acme {
        alice,
        bob: _bob,
        id,
        words,
        six,
        ..
    } = acme(dir.path(), &p).await;

    // A new computer, with the rescue sheet alone: the server's certificate is to prove first, nothing is sent.
    let store = Arc::new(MemoryStore::default());
    let carol = teams(&dir.path().join("carol").join("teams"), store.clone());
    let first = carol.recovery_ask(&p.url, &id, None).await.unwrap();
    assert_eq!(first.state, "needsProof");
    assert!(carol.recoveries().await.is_empty());
    let asked = carol
        .recovery_ask(&p.url, &id, Some(&p.fingerprint))
        .await
        .unwrap();
    assert_eq!(asked.state, "waiting");
    assert_eq!(carol.recoveries().await[0].state, "waiting");
    // Too early: nothing to recover with.
    assert!(carol
        .recover_look_asked(&asked.id, &words.join(" "), &six.join(" "))
        .await
        .is_err());

    // It waits on Alice's side, with the same eight characters; the token is in no view.
    alice.read_managed(true).await;
    let waits = alice.managed()[0].recoveries.clone();
    assert_eq!(waits.len(), 1);
    assert_eq!(waits[0].check, asked.check);
    assert_eq!(waits[0].team_name.as_deref(), Some("ACME"));
    let token = store
        .all()
        .into_iter()
        .find(|(n, _)| n.contains("escouade-team.recovery."))
        .expect("the token is in the keychain")
        .1;
    let shown = serde_json::to_string(&(&waits, &asked)).unwrap();
    assert!(!shown.contains(&token));
    alice
        .server_settle(&host, &waits[0].id, true)
        .await
        .unwrap();
    assert!(alice.managed()[0].recoveries.is_empty());

    assert_eq!(carol.recoveries().await[0].state, "granted");
    let found = carol
        .recover_look_asked(&asked.id, &words.join(" "), &six.join(" "))
        .await
        .unwrap();
    assert_eq!((found.against.as_ref(), found.known_at), (None, None));
    let choice = crate::teams::RecoverChoice {
        state: found.state,
        ..Default::default()
    };
    let (words, six) = (words.join(" "), six.join(" "));
    let back = carol
        .recover_asked(&asked.id, &words, &six, "ACME", &choice)
        .await
        .unwrap();
    assert_eq!(back.team.id, id);
    assert_eq!(back.team.role, "admin");
    assert!(carol.recoveries().await.is_empty());
    assert!(!store
        .all()
        .into_keys()
        .any(|n| n.contains("escouade-team.recovery.")));

    // Refused: the asker is told, and may ask again.
    let dave = computer(dir.path(), "dave");
    let asked = dave
        .recovery_ask(&p.url, &id, Some(&p.fingerprint))
        .await
        .unwrap();
    alice.server_settle(&host, &asked.id, false).await.unwrap();
    assert_eq!(dave.recoveries().await[0].state, "refused");
    let again = dave.recovery_ask(&p.url, &id, None).await.unwrap();
    assert_ne!(again.id, asked.id);
    dave.recovery_forget(&again.id).await.unwrap();
    assert!(dave.recoveries().await.is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_entry_that_blocks_the_team_is_named_to_the_operator_and_removed() {
    let dir = tempfile::tempdir().unwrap();
    let p = place(None).await;
    let host = p.addr.to_string();
    let Acme { alice, bob, id, .. } = acme(dir.path(), &p).await;

    // A project of the team; then bytes no member signed, in its stream.
    let project = {
        let team = alice.team(&id).unwrap();
        let mut t = team.lock().await;
        let project = t.create_project(None).await.unwrap();
        t.sync_project(project).await.unwrap();
        project
    };
    let seq = {
        let team = bob.team(&id).unwrap();
        let t = team.lock().await;
        t.client()
            .append_project(&project.0, b"not an operation")
            .await
            .unwrap()
    };
    let stopped = alice.sync(&id).await.unwrap();
    assert_eq!(stopped.alarm.as_ref().unwrap().kind, "journal");
    let blocking = stopped.blocking.expect("the entry is named");
    assert_eq!(blocking.seq, seq);
    assert_eq!(
        blocking.project.as_deref(),
        Some(hex::encode(project.0).as_str())
    );
    assert!(!blocking.asked);

    // Only an administrator asks; asked, it is said.
    let refused = bob
        .ask_drop(&id, blocking.project.as_deref(), seq)
        .await
        .unwrap_err();
    assert!(refused.contains("administrateur"), "{refused}");
    let asked = alice
        .ask_drop(&id, blocking.project.as_deref(), seq)
        .await
        .unwrap();
    assert!(asked.blocking.unwrap().asked);

    alice.read_managed(true).await;
    let entry = alice.managed()[0].entries[0].clone();
    assert_eq!(entry.seq, seq);
    assert_eq!(entry.kind, "message");
    alice.server_settle(&host, &entry.id, true).await.unwrap();

    // The next reading passes: the alarm is lifted, the entry shown removed.
    let read = alice.sync(&id).await.unwrap();
    assert!(read.alarm.is_none(), "{:?}", read.alarm);
    assert!(read.blocking.is_none());
    assert!(read.last_error.is_none(), "{:?}", read.last_error);
}
