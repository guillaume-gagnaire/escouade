//! The recovery in two steps against the real `escouade-team-server` (`docs/TEAM-SERVER.md` §3.5): the state found is
//! shown with its date and its people before anything is written, and giving up writes nothing; who is taken out at that
//! moment reads nothing of what follows; what this device knew of the team outlives the team's removal from it, and is
//! compared to the state found; a recovery cut short goes on with the same token.

mod common;

use std::collections::BTreeSet;
use std::path::Path;

use common::*;
use escouade_team::catalog::{self, Access, Listed, Repo};
use escouade_team::crypto::{MemberId, ObjectId, ProjectId, Purpose, RecoveryKey, Role};
use escouade_team::recovery::{Against, Choice, Found, FoundMember, LastKnown};
use escouade_team::{Alarm, ClientError, Error, Setup, Team};

const PROJECT: ProjectId = ProjectId([9; 16]);
const DAY: u64 = 86_400;

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let to = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_dir(&e.path(), &to);
        } else {
            std::fs::copy(e.path(), to).unwrap();
        }
    }
}

/// Alice, the only administrator, Bob and Eve, members; the words of Alice's rescue sheet.
struct Scene {
    w: World,
    alice_place: Place,
    /// The folder and the keychain the recoveries of Alice's machine have of their own.
    rescue: Place,
    /// None once she removed the team from her device.
    alice: Option<Team>,
    bob: Team,
    eve: Team,
    words: String,
    six: String,
    _places: [Place; 2],
}

impl Scene {
    async fn new() -> Scene {
        let w = World::new().await;
        let (alice_place, pb, pe, rescue) = (w.place(), w.place(), w.place(), w.place());
        let token = w.server.server.new_team_token().await.unwrap();
        let (mut alice, recovery): (Team, RecoveryKey) =
            Team::create(alice_place.setup(), Some(&token), member(1), None, NOW)
                .await
                .unwrap();
        let mut bob = w.join(&mut alice, &pb, member(2), Role::Member).await;
        let mut eve = w.join(&mut alice, &pe, member(6), Role::Member).await;
        for t in [&mut alice, &mut bob, &mut eve] {
            t.sync_at(NOW).await.unwrap();
        }
        alice.serve(NOW).await.unwrap();
        alice.sync_at(NOW).await.unwrap();
        let words = recovery.words().join(" ");
        let six = alice.fingerprint().unwrap().words().join(" ");
        Scene {
            w,
            alice_place,
            rescue,
            alice: Some(alice),
            bob,
            eve,
            words,
            six,
            _places: [pb, pe],
        }
    }

    fn alice(&mut self) -> &mut Team {
        self.alice.as_mut().expect("Alice's device is in the team")
    }

    /// Alice names herself and Bob in a project of the team's list.
    async fn named(&mut self) {
        let project = self.alice().create_project(None).await.unwrap();
        for (t, name) in [
            (self.alice.as_mut().unwrap(), "Alice"),
            (&mut self.bob, "Bob"),
        ] {
            t.follow(project).unwrap();
            t.sync_project(project).await.unwrap();
            t.set_name(project, name).unwrap();
            t.sync_project(project).await.unwrap();
        }
        let listed = Listed {
            name: "Acme API".into(),
            repos: vec![Repo {
                url: "https://github.com/acme/api.git".into(),
                folder: String::new(),
            }],
            branch: "main".into(),
            access: Access::Team,
            board: hex::encode(project.0),
            ..Listed::default()
        };
        catalog::put(self.alice(), None, listed, NOW).await.unwrap();
    }

    fn backup(&self) -> std::path::PathBuf {
        let saved = self.w.dir.path().join("backup");
        copy_dir(&self.w.server.folder, &saved);
        saved
    }

    /// The server comes back on an older state.
    async fn restore(&mut self, saved: std::path::PathBuf) {
        self.w.server = TestServer::start(saved, |_| {}).await;
        self.w.relay.point_to(self.w.server.addr);
    }

    async fn token(&self) -> String {
        let team = self.bob.id();
        self.w.server.server.new_recovery_token(team).await.unwrap()
    }

    async fn look(&self, onto: &Setup, token: &str, now: u64) -> Result<Found, Error> {
        let rescue = self.rescue.setup();
        Team::look_back(&rescue, onto, token, &self.words, &self.six, now).await
    }

    async fn recover(
        &self,
        onto: &Setup,
        token: &str,
        choice: &Choice,
    ) -> Result<(Team, RecoveryKey), Error> {
        let (words, six) = (&self.words, &self.six);
        Team::recover_onto(
            self.rescue.setup(),
            onto.clone(),
            token,
            words,
            six,
            choice,
            NOW,
        )
        .await
    }

    /// The numbers of the team's entries on the server.
    async fn stream(&self) -> Vec<u64> {
        let page = self.bob.client().read_team(0, None).await.unwrap();
        page.entries.iter().map(|e| e.seq).collect()
    }
}

fn of(found: &Found, who: MemberId) -> &FoundMember {
    found.members.iter().find(|m| m.member == who).unwrap()
}

/// What `team` reads of PROJECT in clear, whatever else fails.
async fn reads(team: &mut Team) -> Vec<Vec<u8>> {
    let _ = team.sync_at(NOW).await;
    let read = team.read_objects(PROJECT, 0).await.unwrap_or_default();
    read.into_iter().filter_map(|(_, r)| r.ok()).collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn who_left_since_the_backup_is_told_and_reads_nothing_after_the_recovery() {
    let mut s = Scene::new().await;
    s.named().await;
    let epoch = s.alice().epoch().unwrap();
    let saved = s.backup();

    // Since the backup: Eve is removed, and the days go by.
    s.alice().remove_member(member(6)).await.unwrap();
    s.alice().sync_at(NOW + 3 * DAY).await.unwrap();
    let team = s.alice().id();
    s.restore(saved).await;
    // The first call may still go by the connection the relay cut.
    let e = loop {
        match s.alice().sync_at(NOW + 3 * DAY).await.unwrap_err() {
            Error::Client(ClientError::Net(_)) => continue,
            e => break e,
        }
    };
    assert_eq!(e.alarm(), Some(Alarm::Rollback), "{e:?}");

    // The team removed from the device: what it knew of its state stays, without a key, a name nor an address.
    let onto = s.alice_place.setup();
    let (eve_device, alice_device) = (s.eve.identity().device, s.alice().identity().device);
    let known_epoch = s.alice().epoch().unwrap();
    s.alice.take().unwrap().forget().unwrap();
    let kept = LastKnown::of(&onto, &team).expect("the last state known");
    assert_eq!(kept.epoch, known_epoch);
    assert_eq!(kept.members, BTreeSet::from([member(6)]));
    assert_eq!(kept.devices, BTreeSet::from([eve_device]));
    let file = onto
        .folder
        .join("last-known")
        .join(format!("{}.json", hex::encode(team)));
    let json: serde_json::Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    let keys: Vec<_> = json.as_object().unwrap().keys().cloned().collect();
    assert_eq!(keys, ["at", "devices", "epoch", "head", "members", "own"]);

    // The state found: its date and its people are the backup's, and Eve is the one known gone. Nothing is written.
    let before = s.stream().await;
    let token = s.token().await;
    *s.rescue.liar.seen.lock().unwrap() = Some(Vec::new());
    let found = s.look(&onto, &token, NOW + 3 * DAY).await.unwrap();
    assert_eq!((found.team, found.epoch), (team, epoch));
    assert_eq!((found.at, found.signed), (Some(NOW), true));
    assert_eq!(found.against, Some(Against::Earlier));
    let who: BTreeSet<_> = found.members.iter().map(|m| m.member).collect();
    assert_eq!(who, BTreeSet::from([member(1), member(2), member(6)]));
    assert_eq!(of(&found, member(1)).role, Role::Admin);
    assert_eq!(of(&found, member(1)).name.as_deref(), Some("Alice"));
    assert_eq!(of(&found, member(2)).name.as_deref(), Some("Bob"));
    assert_eq!(of(&found, member(1)).devices[0].device, alice_device);
    assert!(of(&found, member(1)).devices[0].mine);
    let gone: Vec<_> = found.members.iter().filter(|m| m.known_gone).collect();
    assert_eq!(gone.len(), 1);
    assert_eq!(gone[0].member, member(6));
    assert!(gone[0].devices.iter().all(|d| d.known_gone && !d.mine));

    // Given up there: nothing reached the team, and the same token shows the same state again.
    assert_eq!(s.stream().await, before);
    let sent = s.rescue.liar.seen.lock().unwrap().take().unwrap();
    let written: Vec<_> = sent
        .iter()
        .map(|(call, _)| call.as_str())
        .filter(|c| !c.starts_with("Get ") && !c.contains("/v2/auth/"))
        .collect();
    assert_eq!(
        written,
        ["Post /v2/enroll"],
        "this device's seat, and no more"
    );
    let again = s.look(&onto, &token, NOW + 3 * DAY).await.unwrap();
    assert_eq!(again, found);

    // Recovered without Eve: she is out before the first content.
    let choice = Choice {
        members: BTreeSet::from([member(6)]),
        ..Choice::everyone(&found)
    };
    let (mut back, _) = s.recover(&onto, &token, &choice).await.unwrap();
    assert_eq!(back.roster().unwrap().role(&member(6)), None);
    assert_eq!(back.roster().unwrap().role(&member(2)), Some(Role::Member));
    back.write_object(PROJECT, ObjectId([5; 16]), 1, b"after the recovery")
        .await
        .unwrap();
    assert_eq!(reads(&mut s.bob).await, [b"after the recovery".to_vec()]);
    assert!(
        s.eve.client().read_team(0, None).await.is_err(),
        "the server no longer serves Eve"
    );
    // Even served again by the server, her device has no key of what follows.
    let seat = s.token().await;
    s.eve.client().server().enroll_signed(&seat).await.unwrap();
    s.eve
        .client()
        .read_team(0, None)
        .await
        .expect("served again");
    assert_eq!(reads(&mut s.eve).await, Vec::<Vec<u8>>::new());

    // The team is back: its own state is the one to compare to, and the recovery keeps nothing.
    assert!(!file.exists());
    assert!(s.rescue.keychain.names().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_last_administrator_and_one_device_of_a_member_are_taken_out() {
    let mut s = Scene::new().await;
    // Bob's second device is the one that stays.
    let second = s.w.place();
    let invited = s
        .bob
        .invite_for(Purpose::OwnDevice(member(2)), NOW, 3600)
        .await
        .unwrap();
    s.alice().sync_at(NOW).await.unwrap();
    s.alice().serve(NOW).await.unwrap();
    s.bob.sync_at(NOW).await.unwrap();
    let mut bob2 = Team::join_link(second.setup(), &invited.link)
        .await
        .unwrap();
    s.bob.sync_at(NOW).await.unwrap();
    let words = bob2.join_words().unwrap().join(" ");
    s.bob
        .admit_invitation(invited.link.id, &words, NOW)
        .await
        .unwrap();
    assert!(bob2.sync_at(NOW).await.unwrap().joined);
    s.alice().sync_at(NOW).await.unwrap();
    s.alice().serve(NOW).await.unwrap();

    // A machine that never was in the team recovers it: nothing to compare to.
    let new = s.w.place();
    let token = s.token().await;
    let found = s.look(&new.setup(), &token, NOW).await.unwrap();
    assert_eq!((found.against, found.known_at), (None, None));
    assert!(found.members.iter().all(|m| !m.known_gone));
    assert_eq!(of(&found, member(2)).devices.len(), 2);
    let choice = Choice {
        state: found.state,
        members: BTreeSet::from([member(1)]),
        devices: BTreeSet::from([s.bob.identity().device]),
    };
    let (mut back, _) = s.recover(&new.setup(), &token, &choice).await.unwrap();
    let roster = back.roster().unwrap();
    assert_eq!(roster.role(&member(1)), None);
    assert!(back.is_admin().unwrap());
    let bobs = back.members().unwrap();
    let bobs = bobs.iter().find(|(m, _, _)| *m == member(2)).unwrap();
    assert_eq!(bobs.2, [bob2.identity().device]);
    back.write_object(PROJECT, ObjectId([5; 16]), 1, b"after")
        .await
        .unwrap();
    assert_eq!(reads(&mut bob2).await, [b"after".to_vec()]);
    assert!(reads(&mut s.bob).await.is_empty());
    assert!(reads(s.alice()).await.is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_choice_made_on_another_state_writes_nothing() {
    let mut s = Scene::new().await;
    let new = s.w.place().setup();
    let token = s.token().await;
    let found = s.look(&new, &token, NOW).await.unwrap();
    // Eve leaves meanwhile: the state shown on the screen is no longer the server's.
    s.alice().remove_member(member(6)).await.unwrap();
    s.alice().serve(NOW).await.unwrap();
    let before = s.stream().await;
    let refused = s.recover(&new, &token, &Choice::everyone(&found)).await;
    assert!(matches!(refused, Err(Error::StateMoved)));
    assert_eq!(s.stream().await, before);
    // Read again, the choice goes through. On Alice's own machine, her former place goes: the device comes back under a
    // new one, its session on the server kept.
    let onto = s.alice_place.setup();
    s.alice.take().unwrap().forget().unwrap();
    let found = s.look(&onto, &token, NOW).await.unwrap();
    assert_eq!(found.members.len(), 2);
    assert!(of(&found, member(1)).devices[0].mine);
    let choice = Choice {
        members: BTreeSet::from([member(1)]),
        ..Choice::everyone(&found)
    };
    let (mut back, _) = s.recover(&onto, &token, &choice).await.unwrap();
    assert_eq!(back.members().unwrap().len(), 2);
    back.write_object(PROJECT, ObjectId([5; 16]), 1, b"after")
        .await
        .unwrap();
    assert_eq!(reads(&mut s.bob).await, [b"after".to_vec()]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_recovery_cut_after_its_commit_goes_on_with_the_same_token() {
    let mut s = Scene::new().await;
    let place = s.w.place();
    let new = place.setup();
    let token = s.token().await;
    let found = s.look(&new, &token, NOW).await.unwrap();
    s.rescue.liar.lies.lock().unwrap().lose_commit_answer = true;
    let cut = s.recover(&new, &token, &Choice::everyone(&found)).await;
    assert!(matches!(cut, Err(Error::Client(ClientError::Net(_)))));

    let found = s.look(&new, &token, NOW).await.unwrap();
    assert_eq!(found.members.len(), 3, "the recovery leaf is not a person");
    let choice = Choice {
        members: BTreeSet::from([member(6)]),
        ..Choice::everyone(&found)
    };
    let (back, _) = s.recover(&new, &token, &choice).await.unwrap();
    let devices = back.device().leaves().unwrap();
    assert!(devices
        .iter()
        .all(|l| l.kind == escouade_team::crypto::DeviceKind::Device));
    assert_eq!(back.roster().unwrap().role(&member(6)), None);
    s.bob.sync_at(NOW).await.unwrap();
    assert_eq!(s.bob.roster().unwrap(), back.roster().unwrap());
    assert!(s.rescue.keychain.names().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_recovery_given_up_leaves_nothing_on_the_server_nor_here() {
    let mut s = Scene::new().await;
    let new = s.w.place().setup();
    let token = s.token().await;
    let devices = s.alice().client().devices().await.unwrap().len();
    let before = s.stream().await;
    s.look(&new, &token, NOW).await.unwrap();
    Team::give_up_recovery(&s.rescue.setup(), &token)
        .await
        .unwrap();
    let there = s.alice().client().devices().await.unwrap();
    assert_eq!(there.iter().filter(|d| !d.revoked).count(), devices);
    assert_eq!(s.stream().await, before);
    assert!(s.rescue.keychain.names().is_empty());
    // The token was spent by the first reading.
    assert!(s.look(&new, &token, NOW).await.is_err());
}
