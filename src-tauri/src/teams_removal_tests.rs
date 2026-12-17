//! « Retirer » a person, in the app (ESC-914), against the real `escouade-team-server`: the gesture cut midway ends, the
//! team code with it, asked again or by the next reading; two administrators at once; what the person taken out sees.

use std::sync::Arc;
use std::time::Duration;

use escouade_team::crypto::{Arrival, MemberId};
use escouade_team::teamcode::Expiry;

use super::*;
use crate::integrations::secrets::MemoryStore;
use crate::teams_tests::{let_in, server_unpaced, teams};

const OUT: &str = "Tu ne fais plus partie de l’équipe « Acme ».";

/// Alice's team « Acme » with its code, and Bob in it.
struct Place {
    alice: Arc<Teams>,
    bob: Arc<Teams>,
    id: String,
    /// Their ids in the roster.
    alices: String,
    bobs: String,
    dir: tempfile::TempDir,
    store: Arc<MemoryStore>,
    server: Arc<escouade_team_server::Server>,
    host: String,
    task: tokio::task::JoinHandle<()>,
}

async fn place(role: &str) -> Place {
    let (server, host, task, dir) = server_unpaced().await;
    let store = Arc::new(MemoryStore::default());
    let device = |name: &str| teams(&dir.path().join(name).join("teams"), store.clone());
    let (alice, bob) = (device("alice"), device("bob"));
    let token = server.new_team_token().await.unwrap();
    let made = alice.create(&host, &token, "Acme", None).await.unwrap();
    let id = made.team.id;
    alice.sync(&id).await.unwrap();
    let code = CodeGesture::New {
        role: Arrival::Member,
        expiry: Expiry::Never,
    };
    alice.code_change(&id, code).await.unwrap();
    enters(&alice, &bob, &id, role).await;
    let list = bob.members(&id).await.unwrap();
    let of = |me: bool| list.iter().find(|m| m.me == me).unwrap().id.clone();
    Place {
        alices: of(false),
        bobs: of(true),
        alice,
        bob,
        id,
        dir,
        store,
        server,
        host,
        task,
    }
}

async fn enters(alice: &Teams, who: &Teams, id: &str, role: &str) {
    let invite = alice.invite(id, role, None).await.unwrap();
    who.join(&invite.url, "Acme").await.unwrap();
    let_in(alice, who, id).await;
    for t in [alice, who, alice] {
        t.sync(id).await.unwrap();
    }
}

fn who(hex: &str) -> MemberId {
    MemberId(hex_id(hex).unwrap())
}

impl Place {
    async fn code(&self) -> String {
        let code = self.alice.code_of(&self.id).await.unwrap().view.code;
        code.unwrap().code
    }

    async fn roster(&self) -> usize {
        let team = self.alice.team(&self.id).unwrap();
        let t = team.lock().await;
        t.roster().unwrap().members.len()
    }

    fn pending(&self) -> usize {
        self.alice.known(&self.id).unwrap().removing.len()
    }

    /// Alice's app is closed, then opened again.
    fn restart(&mut self) {
        let closed = teams(&self.dir.path().join("none"), self.store.clone());
        drop(std::mem::replace(&mut self.alice, closed));
        let root = self.dir.path().join("alice").join("teams");
        self.alice = teams(&root, self.store.clone());
    }

    /// What « Retirer » noted before it was cut, the server told of it or not.
    async fn cut(&self, new_code: bool, server: bool) {
        let team = self.alice.team(&self.id).unwrap();
        let t = team.lock().await;
        self.alice
            .note_removal(&self.id, &t, who(&self.bobs), new_code);
        if server {
            let theirs: Vec<[u8; 16]> = t
                .members()
                .unwrap()
                .into_iter()
                .filter(|(m, _, _)| *m == who(&self.bobs))
                .flat_map(|(_, _, d)| d.into_iter().map(|d| d.0))
                .collect();
            t.client().remove_members(&theirs).await.unwrap();
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_removal_cut_after_the_server_ends_asked_again_its_code_too() {
    let mut p = place("member").await;
    let code = p.code().await;
    p.cut(true, true).await;
    p.restart();
    assert_eq!((p.pending(), p.roster().await), (1, 2));
    let done = p.alice.remove_member(&p.id, &p.bobs, true).await.unwrap();
    assert_eq!((done.team.members, done.code_error), (1, None));
    let renewed = p.code().await;
    assert_ne!(renewed, code);
    assert_eq!(p.pending(), 0);
    // Out already, and someone who never was there: nothing to say against it.
    for who in [p.bobs.clone(), "00".repeat(16)] {
        let again = p.alice.remove_member(&p.id, &who, false).await.unwrap();
        assert_eq!((again.team.members, again.code_error), (1, None));
    }
    assert_eq!(p.code().await, renewed);
    p.task.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_removal_cut_before_the_code_replaces_it_once_when_asked_again() {
    let p = place("member").await;
    let code = p.code().await;
    p.cut(true, false).await;
    let team = p.alice.team(&p.id).unwrap();
    team.lock().await.remove_member(who(&p.bobs)).await.unwrap();
    drop(team);
    // The box comes back as it is offered, or not at all: what was asked stands.
    let done = p.alice.remove_member(&p.id, &p.bobs, false).await.unwrap();
    assert_eq!(done.code_error, None);
    assert_ne!(p.code().await, code);
    assert_eq!(p.pending(), 0);
    p.task.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_removal_cut_midway_ends_by_itself_at_the_next_reading() {
    // Cut after the server, then after the commit, then with its code already replaced.
    for at in ["server", "commit", "code"] {
        let mut p = place("member").await;
        let code = p.code().await;
        p.cut(true, at == "server").await;
        if at != "server" {
            let team = p.alice.team(&p.id).unwrap();
            team.lock().await.remove_member(who(&p.bobs)).await.unwrap();
        }
        if at == "code" {
            p.alice
                .code_change(&p.id, CodeGesture::Renew)
                .await
                .unwrap();
        }
        let before = p.code().await;
        p.restart();
        let v = p.alice.sync(&p.id).await.unwrap();
        assert_eq!((v.members, v.last_error), (1, None), "{at}");
        assert_eq!((p.pending(), p.roster().await), (0, 1), "{at}");
        let now = p.code().await;
        assert_ne!(now, code, "{at}");
        assert_eq!(now == before, at == "code", "replaced once ({at})");
        p.task.abort();
    }
}

/// ESC-917: Bob is out of the group, and the server cannot say that it let go of his devices: not announced as done, and
/// ended by itself once it answers, after a restart too, the device still there cut and the code replaced once.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_removal_is_done_once_the_server_says_so_after_a_restart_too() {
    use escouade_team_server::{db::Enrollee, util};

    let mut p = place("member").await;
    let code = p.code().await;
    p.cut(true, true).await;
    let team = p.alice.team(&p.id).unwrap();
    let link = {
        let mut t = team.lock().await;
        t.remove_member(who(&p.bobs)).await.unwrap();
        let purpose = escouade_team::crypto::Purpose::NewMember(Role::Member);
        t.invite_for(purpose, now(), 3600).await.unwrap().link
    };
    drop(team);
    // A device that has nothing to do in the team any more: nobody let it in for days.
    let server = p.server.clone();
    let app = server.app();
    let token = util::token_hash(&link.server_token());
    let at = util::now() - 5 * 86_400;
    let stray = app
        .store
        .enroll(token, Enrollee::New([7; 32]), at, app.quotas())
        .await
        .unwrap()
        .0;
    let open = || async {
        let list = app.store.devices(stray.team).await.unwrap();
        list.iter()
            .any(|d| d.id == stray.id && d.revoked_at.is_none())
    };
    p.task.abort();
    let _ = (&mut p.task).await;
    p.restart();
    let said = p.alice.remove_member(&p.id, &p.bobs, true).await.unwrap();
    assert!(said.server_error.is_some() && said.code_error.is_some());
    assert_eq!((p.pending(), said.team.members), (1, 1));

    p.restart();
    let listener = tokio::net::TcpListener::bind(&p.host).await.unwrap();
    let again = p.server.clone();
    let served = tokio::spawn(async move {
        let _ = again.serve(listener, None, std::future::pending()).await;
    });
    // Not at each reading: tried a moment ago, it waits.
    let key = (p.id.clone(), p.bobs.clone());
    let tried = std::time::Instant::now();
    p.alice.removals.lock().await.insert(key.clone(), tried);
    p.alice.sync(&p.id).await.unwrap();
    assert_eq!(p.pending(), 1);
    p.alice.removals.lock().await.remove(&key);
    p.alice.sync(&p.id).await.unwrap();
    assert_eq!(p.pending(), 0);
    assert!(!open().await);
    let renewed = p.code().await;
    assert_ne!(renewed, code);
    p.alice.sync(&p.id).await.unwrap();
    assert_eq!(p.code().await, renewed);
    served.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_removal_the_server_never_heard_of_is_not_done_behind_ones_back() {
    let mut p = place("member").await;
    let code = p.code().await;
    p.cut(true, false).await;
    p.restart();
    assert_eq!(p.alice.sync(&p.id).await.unwrap().members, 2);
    assert_eq!(p.pending(), 0);
    assert_eq!(p.code().await, code);
    assert!(p.bob.sync(&p.id).await.unwrap().joined);
    p.task.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_person_taken_out_is_told_so_and_keeps_their_copies() {
    let p = place("member").await;
    let done = p.alice.remove_member(&p.id, &p.bobs, true).await.unwrap();
    assert!(!done.team.recovery_stale, "a member held no recovery key");

    let v = p.bob.sync(&p.id).await.unwrap();
    assert_eq!(v.ended.as_deref(), Some("removed"));
    assert!(!v.joined && v.last_error.is_none() && v.alarm.is_none());
    let no = p.bob.invite(&p.id, "member", None).await.unwrap_err();
    assert_eq!(no, OUT);
    // Read no more, said still after a restart, the copies there until « Retirer de cet appareil ».
    let root = p.dir.path().join("bob").join("teams");
    assert!(root.join(&p.id).exists());
    let (store, mut bob) = (p.store.clone(), p.bob);
    for _ in 0..2 {
        assert_eq!(bob.sync(&p.id).await.unwrap().ended, v.ended);
        drop(bob);
        bob = teams(&root, store.clone());
        assert_eq!(bob.list().await[0].ended, v.ended);
    }
    // A link or the code of the team say what to do first: the copies are not replaced in silence.
    let link = p.alice.invite(&p.id, "member", None).await.unwrap().url;
    let code = p.alice.code_of(&p.id).await.unwrap().link.unwrap();
    for no in [
        bob.join(&link, "Acme").await,
        bob.ask_by_code("", &code, "Bob", "", None).await,
    ] {
        let no = no.unwrap_err();
        assert!(no.contains("Retirer de cet appareil"), "{no}");
    }
    assert!(root.join(&p.id).exists());
    bob.forget(&p.id).await.unwrap();
    assert!(!root.join(&p.id).exists() && bob.list().await.is_empty());

    // They may ask again by a code; an administrator decides.
    bob.ask_by_code("", &code, "Bob", "", None).await.unwrap();
    assert!(!bob.sync(&p.id).await.unwrap().joined);
    let asked = p.alice.sync(&p.id).await.unwrap().requests.remove(0);
    p.alice.request_admit(&p.id, &asked.id, None).await.unwrap();
    assert!(bob.sync(&p.id).await.unwrap().joined);
    p.task.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_reading_that_ends_after_leaving_or_erasing_does_not_say_removed() {
    let p = place("member").await;
    let left = p.bob.leave(&p.id).await.unwrap();
    assert_eq!(left.ended.as_deref(), Some("left"));
    let erased = p.alice.delete(&p.id, "Acme").await.unwrap();
    assert_eq!(erased.ended.as_deref(), Some("erased"));
    // What a reading begun before the gesture (the live feed's) says once the server refused it.
    for (who, ended) in [(&p.bob, "left"), (&p.alice, "erased")] {
        let after = who.over(&p.id, Ok(()), "removed", say).await.unwrap();
        assert_eq!(after.ended.as_deref(), Some(ended));
        assert_eq!(who.list().await[0].ended.as_deref(), Some(ended));
    }
    p.task.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_live_feed_tells_the_person_taken_out() {
    let p = place("member").await;
    // A watch that reads only once: what follows comes by the live feed.
    let watch = tokio::spawn(p.bob.clone().watch(Duration::from_secs(3600)));
    tokio::time::sleep(Duration::from_secs(1)).await;
    p.alice.remove_member(&p.id, &p.bobs, false).await.unwrap();
    let mut ended = None;
    for _ in 0..100 {
        ended = p.bob.list().await.remove(0).ended;
        if ended.is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(ended.as_deref(), Some("removed"));
    watch.abort();
    p.task.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn of_two_administrators_one_stays_and_the_other_reads_why() {
    let p = place("admin").await;
    let (a, b) = tokio::join!(
        p.alice.remove_member(&p.id, &p.bobs, false),
        p.bob.remove_member(&p.id, &p.alices, false)
    );
    let (stays, out, done, no) = match (a, b) {
        (Ok(a), Err(b)) => (&p.alice, &p.bob, a, b),
        (Err(a), Ok(b)) => (&p.bob, &p.alice, b, a),
        both => panic!("one alone stays: {both:?}"),
    };
    assert_eq!(
        no,
        format!("Un autre administrateur t’a retiré avant. {OUT}")
    );
    assert!(
        done.team.recovery_stale,
        "they may have kept the recovery key"
    );
    let v = stays.sync(&p.id).await.unwrap();
    assert_eq!((v.members, v.admins, v.role.as_str()), (1, 1, "admin"));
    let v = out.list().await.remove(0);
    assert_eq!(v.ended.as_deref(), Some("removed"));
    assert!(v.alarm.is_none() && v.last_error.is_none());
    p.task.abort();
}
