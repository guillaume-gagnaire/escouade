//! SR7-01: a commit sent without an answer is sent again as it was, or found in the stream, and never given up blind.
//! Whatever became of the request (late, lost, taken behind a proxy that answers 504), every device ends at the same
//! epoch and nobody declares the commit null; the same after the app starts again, for the team's group, for a
//! project's and for an entry by the code. On SQLite, and on PostgreSQL when `ESCOUADE_TEST_POSTGRES_URL` is set.

#[macro_use]
mod common;

use std::collections::{BTreeSet, VecDeque};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use common::*;
use escouade_team::bycode::{self, Answer, Entered};
use escouade_team::client::{Call, LiveSocket, Method, Reply};
use escouade_team::crypto::teamcode::CardAdmin;
use escouade_team::crypto::{Arrival, Change, Intro, MemberId, ProjectId, Purpose, Role, TeamCode};
use escouade_team::recovery::{Choice, Found};
use escouade_team::teamcode::{self, Context, Gesture};
use escouade_team::wire::{self, Kind};
use escouade_team::{Applied, ClientError, Error, Setup, Team, Transport};

both!(
    an_administrators_commit_that_arrives_late,
    a_members_commit_that_arrives_late,
    an_entry_by_the_code_answered_504_once_taken,
    an_entry_by_the_code_answered_504_and_never_taken,
    an_entry_by_the_code_is_taken_up_after_a_restart,
    a_projects_commit_that_arrives_late,
    a_commit_the_server_took_is_taken_up_after_a_restart,
    a_commit_the_server_never_had_is_taken_up_after_a_restart,
    a_projects_commit_is_taken_up_after_a_restart,
    a_commit_left_waiting_by_an_older_version_goes_too,
    a_commit_whose_epoch_another_took_is_made_again,
    a_commit_given_up_then_taken_is_followed_and_never_voided,
    a_projects_commit_given_up_then_taken_is_followed_and_never_voided,
    a_commit_of_this_device_whose_state_is_gone_is_never_voided,
    a_commit_refused_for_good_holds_nothing_up,
    a_projects_commit_the_team_moved_past_is_not_sent_again,
    a_removal_answered_504_is_done,
);

/// What becomes of a commit on its way.
#[derive(Clone, Copy, Debug)]
enum Fate {
    /// The device hears a cut; the request arrives later ([`Wire::arrive`], or just before the next commit).
    Late,
    /// The device hears a cut; the request never arrives.
    Lost,
    /// The server takes it; a proxy answers 504.
    TakenThen504,
    /// The server never has it; a proxy answers 504.
    Only504,
    /// The server refuses it, and never takes it.
    SaidNo,
    /// The device hears the server refuse it; the request arrives later all the same.
    SaidNoThenLate,
}

/// A transport that decides what becomes of the next commits, whichever way they go (the team's stream, a project's,
/// an entry by the code).
struct Wire {
    inner: Arc<dyn Transport>,
    next: Mutex<VecDeque<Fate>>,
    late: Mutex<Vec<Call>>,
    /// The bytes of every commit sent, in order.
    commits: Mutex<Vec<Vec<u8>>>,
    voids: AtomicUsize,
}

impl Wire {
    fn on(p: &Place) -> Arc<Wire> {
        Arc::new(Wire {
            inner: p.liar.clone(),
            next: Mutex::default(),
            late: Mutex::default(),
            commits: Mutex::default(),
            voids: AtomicUsize::new(0),
        })
    }

    fn then(&self, fates: &[Fate]) {
        self.next.lock().unwrap().extend(fates);
    }

    /// The requests still on their way reach the server.
    async fn arrive(&self) {
        let late = std::mem::take(&mut *self.late.lock().unwrap());
        for call in late {
            self.inner.call(call).await.unwrap();
        }
    }

    fn voids(&self) -> usize {
        self.voids.load(Ordering::SeqCst)
    }

    /// The commits sent since the last call.
    fn sent(&self) -> Vec<Vec<u8>> {
        std::mem::take(&mut *self.commits.lock().unwrap())
    }
}

fn commit_of(call: &Call) -> Option<Vec<u8>> {
    let rest = in_team(&call.path)?;
    if call.method != Method::Post {
        return None;
    }
    if rest.ends_with("/stream") {
        let r = wire::decode::<wire::AppendRequest>(&call.body).ok()?;
        return (r.kind == Kind::Commit).then_some(r.payload);
    }
    if rest.ends_with("/accept") {
        return Some(wire::decode::<wire::RequestAccept>(&call.body).ok()?.commit);
    }
    None
}

fn answered(status: u16, body: Vec<u8>) -> Result<Reply, ClientError> {
    Ok(Reply {
        status,
        body,
        retry_after: None,
        protocol: None,
    })
}

fn said_no() -> Result<Reply, ClientError> {
    let no = serde_json::json!({ "error": "forbidden", "message": "no" });
    answered(403, wire::encode(&no))
}

#[async_trait]
impl Transport for Wire {
    async fn call(&self, call: Call) -> Result<Reply, ClientError> {
        let void = call.method == Method::Post
            && wire::decode::<wire::AppendRequest>(&call.body).is_ok_and(|r| r.kind == Kind::Void);
        if void {
            self.voids.fetch_add(1, Ordering::SeqCst);
        }
        let Some(commit) = commit_of(&call) else {
            return self.inner.call(call).await;
        };
        self.commits.lock().unwrap().push(commit);
        let fate = self.next.lock().unwrap().pop_front();
        let cut = Err(ClientError::Net("timed out".into()));
        let gateway = || answered(504, b"<html>Gateway Timeout</html>".to_vec());
        match fate {
            None => {
                self.arrive().await;
                self.inner.call(call).await
            }
            Some(Fate::Late) => {
                self.late.lock().unwrap().push(call);
                cut
            }
            Some(Fate::Lost) => cut,
            Some(Fate::TakenThen504) => {
                assert_eq!(self.inner.call(call).await?.status, 200);
                gateway()
            }
            Some(Fate::Only504) => gateway(),
            Some(Fate::SaidNo) => said_no(),
            Some(Fate::SaidNoThenLate) => {
                self.late.lock().unwrap().push(call);
                said_no()
            }
        }
    }

    async fn live(&self, p: &str, t: &str) -> Result<Box<dyn LiveSocket>, ClientError> {
        self.inner.live(p, t).await
    }

    fn protocol(&self) -> u32 {
        self.inner.protocol()
    }
}

fn setup(p: &Place, wire: &Arc<Wire>) -> Setup {
    Setup {
        transport: wire.clone(),
        servers: Default::default(),
        ..p.setup()
    }
}

/// Alice, an administrator, Bob, a member, Carol, an administrator.
struct Three {
    w: World,
    places: [Place; 3],
    alice: Team,
    bob: Team,
    carol: Team,
}

impl Three {
    async fn new(b: &Backend) -> Three {
        let w = World::on(b).await;
        let places = [w.place(), w.place(), w.place()];
        let mut alice = w.create(&places[0], member(1)).await;
        let bob = w
            .join(&mut alice, &places[1], member(2), Role::Member)
            .await;
        let carol = w.join(&mut alice, &places[2], member(3), Role::Admin).await;
        let mut t = Three {
            w,
            places,
            alice,
            bob,
            carol,
        };
        t.settle().await;
        t
    }

    async fn settle(&mut self) {
        for _ in 0..2 {
            for t in [&mut self.alice, &mut self.bob, &mut self.carol] {
                t.sync().await.unwrap();
                t.serve(NOW).await.unwrap();
            }
        }
    }

    /// Alice's app starts again, its commits going through a wire from now on.
    fn alice_again(&mut self, wire: &Arc<Wire>) {
        self.alice = Team::open(setup(&self.places[0], wire), self.alice.id()).unwrap();
    }

    async fn alices_wire(&mut self) -> Arc<Wire> {
        let wire = Wire::on(&self.places[0]);
        self.alice_again(&wire);
        wire
    }

    /// Everyone reads, changes the keys in turn, and is on the same branch at the same epoch.
    async fn all_agree(&mut self, wire: &Wire) {
        let mut all = [&mut self.alice, &mut self.bob, &mut self.carol];
        for i in 0..3 {
            all[i].sync().await.unwrap();
            all[i].rotate().await.unwrap();
            for t in all.iter_mut() {
                t.sync().await.unwrap();
            }
            let head = all[0].checkpoint();
            for t in &all {
                assert_eq!(t.checkpoint(), head);
                assert!(t.null_alerts().is_empty());
            }
        }
        assert_eq!(wire.voids(), 0);
    }
}

fn is_cut<T: std::fmt::Debug>(r: Result<T, Error>) {
    assert!(
        matches!(r, Err(Error::Client(ClientError::Net(_)))),
        "{r:?}"
    );
}

/// f01 of SR-7.
async fn an_administrators_commit_that_arrives_late(b: Backend) {
    let mut t = Three::new(&b).await;
    let wire = t.alices_wire().await;
    let epoch = t.alice.epoch().unwrap();
    wire.then(&[Fate::Late]);
    is_cut(t.alice.rotate().await);
    // The same bytes again: the server had them meanwhile, and says so. Then the change asked now.
    t.alice.rotate().await.unwrap();
    let sent = wire.sent();
    assert_eq!(sent.len(), 3);
    assert_eq!(sent[0], sent[1]);
    assert_ne!(sent[1], sent[2]);
    assert_eq!(t.alice.epoch().unwrap(), epoch + 2);
    t.all_agree(&wire).await;
    t.w.finish().await;
}

/// f02 of SR-7.
async fn a_members_commit_that_arrives_late(b: Backend) {
    let mut t = Three::new(&b).await;
    let wire = Wire::on(&t.places[1]);
    t.bob = Team::open(setup(&t.places[1], &wire), t.bob.id()).unwrap();
    wire.then(&[Fate::Late]);
    is_cut(t.bob.rotate().await);
    t.bob.rotate().await.unwrap();
    let sent = wire.sent();
    assert_eq!(sent[0], sent[1]);
    t.all_agree(&wire).await;
    t.w.finish().await;
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64
}

fn ctx() -> Context {
    Context {
        name: "Acme".into(),
        admins: vec![CardAdmin {
            member: hex::encode(member(1).0),
            name: "Léa".into(),
        }],
        server_cert: None,
        now: now(),
    }
}

/// A newcomer who asked with the code of Alice's team, and the id of their request, which she sees.
async fn newcomer(t: &mut Three, place: &Place) -> (Team, [u8; 16]) {
    t.alice.sync().await.unwrap();
    teamcode::read(&mut t.alice, &ctx()).await.unwrap();
    let new = Gesture::New {
        role: Arrival::Member,
        expires: None,
    };
    let view = teamcode::change(&mut t.alice, &ctx(), new).await.unwrap();
    let code = TeamCode::parse(&view.code.unwrap().code).unwrap();
    let card = teamcode::open_card(&*place.liar, &code, now())
        .await
        .unwrap()
        .unwrap();
    let intro = Intro {
        name: "Malik".into(),
        message: String::new(),
    };
    let malik = Team::ask_by_code(place.setup(), &code, &card, &intro)
        .await
        .unwrap();
    t.alice.sync().await.unwrap();
    let asked = bycode::read(&mut t.alice, &ctx()).await.unwrap();
    assert_eq!(asked.len(), 1);
    (malik, asked[0].id)
}

/// Malik hears he is in, follows the others, and nobody is in twice.
async fn malik_is_in(t: &mut Three, malik: &mut Team, wire: &Wire) {
    assert_eq!(malik.hear_answer(now()).await.unwrap(), Answer::In);
    t.all_agree(wire).await;
    malik.sync().await.unwrap();
    assert_eq!(malik.checkpoint(), t.alice.checkpoint());
    assert_eq!(t.carol.members().unwrap().len(), 4);
    assert!(bycode::read(&mut t.alice, &ctx()).await.unwrap().is_empty());
}

/// f03 of SR-7.
async fn an_entry_by_the_code_answered_504_once_taken(b: Backend) {
    let mut t = Three::new(&b).await;
    let wire = t.alices_wire().await;
    let place = t.w.place();
    let (mut malik, id) = newcomer(&mut t, &place).await;
    wire.then(&[Fate::TakenThen504]);
    // The stream read at once says it is done.
    let done = bycode::admit(&mut t.alice, &ctx(), id, None).await.unwrap();
    assert_eq!(done, Entered::In);
    assert_eq!(wire.sent().len(), 1);
    malik_is_in(&mut t, &mut malik, &wire).await;
    t.w.finish().await;
}

async fn an_entry_by_the_code_answered_504_and_never_taken(b: Backend) {
    let mut t = Three::new(&b).await;
    let wire = t.alices_wire().await;
    let place = t.w.place();
    let (mut malik, id) = newcomer(&mut t, &place).await;
    wire.then(&[Fate::Only504]);
    let cut = bycode::admit(&mut t.alice, &ctx(), id, None).await;
    assert!(
        matches!(&cut, Err(Error::Client(e)) if e.status() == Some(504)),
        "{cut:?}"
    );
    assert!(t.alice.device().pending().is_some());
    assert_eq!(malik.hear_answer(now()).await.unwrap(), Answer::Waiting);
    // The gesture again: the same commit, its Welcome and its membership.
    let done = bycode::admit(&mut t.alice, &ctx(), id, None).await.unwrap();
    assert_eq!(done, Entered::In);
    let sent = wire.sent();
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[0], sent[1]);
    malik_is_in(&mut t, &mut malik, &wire).await;
    t.w.finish().await;
}

/// Alice's app stops between the sending and the reading: started again, it ends the entry without a gesture. Three
/// times: the server never had it, had it, and has it only after the app started again.
async fn an_entry_by_the_code_is_taken_up_after_a_restart(b: Backend) {
    for fate in [Fate::Lost, Fate::TakenThen504, Fate::Late] {
        let mut t = Three::new(&b).await;
        let wire = t.alices_wire().await;
        let place = t.w.place();
        let (mut malik, id) = newcomer(&mut t, &place).await;
        // Nothing read after the sending: the network goes with the answer.
        t.places[0].liar.lies.lock().unwrap().lose_accept_answer =
            matches!(fate, Fate::TakenThen504);
        if !matches!(fate, Fate::TakenThen504) {
            wire.then(&[fate]);
        }
        is_cut(bycode::admit(&mut t.alice, &ctx(), id, None).await);
        assert!(t.alice.device().pending().is_some());
        t.alice_again(&wire);
        assert!(t.alice.device().pending().is_some());
        t.alice.sync().await.unwrap();
        t.alice.serve(NOW).await.unwrap();
        assert!(t.alice.device().pending().is_none(), "{fate:?}");
        assert_eq!(t.alice.members().unwrap().len(), 4);
        malik_is_in(&mut t, &mut malik, &wire).await;
        t.w.finish().await;
    }
}

/// A project kept to Alice and Bob, read by both.
async fn kept_project(t: &mut Three) -> ProjectId {
    let two: BTreeSet<MemberId> = [member(1), member(2)].into();
    let p = t.alice.create_project(Some(two)).await.unwrap();
    t.settle().await;
    assert!(t.bob.device().in_project(&p));
    t.alice.sync_project(p).await.unwrap();
    t.bob.sync_project(p).await.unwrap();
    p
}

fn everyone() -> BTreeSet<MemberId> {
    [member(1), member(2), member(3)].into()
}

/// The three are in the project, at one epoch, and what one writes the others read; nobody voided anything.
async fn the_project_goes_on(t: &mut Three, p: ProjectId, wire: &Wire) {
    t.settle().await;
    t.alice.sync_access(p).await.unwrap();
    let title = serde_json::json!("Après");
    let fields = [("title".to_string(), title)].into_iter().collect();
    t.carol.sync_project(p).await.unwrap();
    t.bob.create_ticket(p, fields).unwrap();
    for u in [&mut t.bob, &mut t.alice, &mut t.carol] {
        u.sync_project(p).await.unwrap();
        assert!(u.null_alerts().is_empty());
        assert_eq!(u.project_members(&p).unwrap(), everyone());
    }
    let epoch = t.alice.device().project_epoch(&p).unwrap();
    let state = t.alice.replica(&p).unwrap().state().unwrap();
    for u in [&mut t.bob, &mut t.carol] {
        assert_eq!(u.device().project_epoch(&p).unwrap(), epoch);
        assert_eq!(u.replica(&p).unwrap().state().unwrap(), state);
    }
    assert_eq!(wire.voids(), 0);
}

/// f04 of SR-7.
async fn a_projects_commit_that_arrives_late(b: Backend) {
    let mut t = Three::new(&b).await;
    let wire = t.alices_wire().await;
    let p = kept_project(&mut t).await;
    wire.sent();
    wire.then(&[Fate::Late]);
    is_cut(t.alice.set_project_members(p, everyone()).await);
    assert!(t.alice.set_project_members(p, everyone()).await.unwrap());
    let sent = wire.sent();
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[0], sent[1]);
    the_project_goes_on(&mut t, p, &wire).await;
    t.w.finish().await;
}

async fn a_commit_the_server_took_is_taken_up_after_a_restart(b: Backend) {
    let mut t = Three::new(&b).await;
    let wire = t.alices_wire().await;
    let epoch = t.alice.epoch().unwrap();
    // Before the app starts again, then only after.
    for (n, late) in [(1, false), (2, true)] {
        if late {
            wire.then(&[Fate::Late]);
        } else {
            t.places[0].liar.lies.lock().unwrap().lose_commit_answer = true;
        }
        is_cut(t.alice.rotate().await);
        t.alice_again(&wire);
        assert!(t.alice.device().pending().is_some());
        wire.arrive().await;
        assert_eq!(t.alice.sync().await.unwrap().commits, 1);
        assert!(t.alice.device().pending().is_none());
        assert_eq!(t.alice.epoch().unwrap(), epoch + n);
    }
    t.all_agree(&wire).await;
    t.w.finish().await;
}

async fn a_commit_the_server_never_had_is_taken_up_after_a_restart(b: Backend) {
    let mut t = Three::new(&b).await;
    let wire = t.alices_wire().await;
    let epoch = t.alice.epoch().unwrap();
    wire.then(&[Fate::Lost]);
    is_cut(t.alice.set_role(member(2), Role::Admin).await);
    t.alice_again(&wire);
    // The app's round, without a gesture: the same bytes, taken this time.
    t.alice.sync().await.unwrap();
    assert_eq!(t.alice.epoch().unwrap(), epoch);
    t.alice.serve(NOW).await.unwrap();
    let sent = wire.sent();
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[0], sent[1]);
    assert_eq!(t.alice.epoch().unwrap(), epoch + 1);
    t.bob.sync().await.unwrap();
    assert_eq!(t.bob.roster().unwrap().role(&member(2)), Some(Role::Admin));
    t.all_agree(&wire).await;
    t.w.finish().await;
}

async fn a_projects_commit_is_taken_up_after_a_restart(b: Backend) {
    for fate in [Fate::Lost, Fate::Late] {
        let mut t = Three::new(&b).await;
        let wire = t.alices_wire().await;
        let p = kept_project(&mut t).await;
        wire.sent();
        wire.then(&[fate]);
        is_cut(t.alice.set_project_members(p, everyone()).await);
        t.alice_again(&wire);
        assert!(t.alice.device().project_pending(&p).is_some());
        wire.arrive().await;
        t.alice.sync().await.unwrap();
        t.alice.serve(NOW).await.unwrap();
        assert!(t.alice.device().project_pending(&p).is_none());
        let sent = wire.sent();
        assert!(sent.iter().all(|c| *c == sent[0]), "one commit, as it was");
        the_project_goes_on(&mut t, p, &wire).await;
        t.w.finish().await;
    }
}

/// The state of a version that kept no digest of what it sent: the commit that waits goes all the same.
async fn a_commit_left_waiting_by_an_older_version_goes_too(b: Backend) {
    let mut t = Three::new(&b).await;
    let wire = t.alices_wire().await;
    let epoch = t.alice.epoch().unwrap();
    t.alice.device_mut().stage(&Change::Rotate).unwrap();
    t.alice.sync_at(NOW + 30 * 24 * 3600).await.unwrap();
    t.alice_again(&wire);
    assert!(t.alice.device().pending().is_some());
    t.alice.sync().await.unwrap();
    t.alice.serve(NOW).await.unwrap();
    assert!(t.alice.device().pending().is_none());
    assert_eq!(t.alice.epoch().unwrap(), epoch + 1);
    t.all_agree(&wire).await;
    t.w.finish().await;
}

async fn a_commit_whose_epoch_another_took_is_made_again(b: Backend) {
    let mut t = Three::new(&b).await;
    let wire = t.alices_wire().await;
    let epoch = t.alice.epoch().unwrap();
    wire.then(&[Fate::Lost]);
    is_cut(t.alice.set_role(member(2), Role::Admin).await);
    t.carol.rotate().await.unwrap();
    assert_eq!(
        t.alice.set_role(member(2), Role::Admin).await.unwrap(),
        Applied::Done { epoch: epoch + 2 }
    );
    let sent = wire.sent();
    assert_eq!(sent.len(), 2);
    assert_ne!(sent[0], sent[1]);
    // Bob's new role on the server.
    t.alice.serve(NOW).await.unwrap();
    t.all_agree(&wire).await;
    t.w.finish().await;
}

/// The server said no to the commit and takes it all the same, once the device gave it up: it is the device's own, and
/// the device follows it as every other does, before and after its app starts again.
async fn a_commit_given_up_then_taken_is_followed_and_never_voided(b: Backend) {
    for restart in [false, true] {
        let mut t = Three::new(&b).await;
        let wire = t.alices_wire().await;
        let epoch = t.alice.epoch().unwrap();
        wire.then(&[Fate::SaidNoThenLate, Fate::SaidNoThenLate]);
        for _ in 0..2 {
            let no = t.alice.set_role(member(2), Role::Admin).await;
            assert!(
                matches!(&no, Err(Error::Client(e)) if e.status() == Some(403)),
                "{no:?}"
            );
            assert!(t.alice.device().pending().is_none(), "given up");
        }
        if restart {
            t.alice_again(&wire);
        }
        // Both arrive: the first is taken, the second finds its epoch taken.
        wire.arrive().await;
        for u in [&mut t.bob, &mut t.carol, &mut t.alice] {
            assert_eq!(u.sync().await.unwrap().nulls, 0);
            u.serve(NOW).await.unwrap();
        }
        assert_eq!(t.alice.epoch().unwrap(), epoch + 1);
        assert_eq!(t.alice.roster().unwrap(), t.bob.roster().unwrap());
        t.all_agree(&wire).await;
        t.w.finish().await;
    }
}

async fn a_projects_commit_given_up_then_taken_is_followed_and_never_voided(b: Backend) {
    let mut t = Three::new(&b).await;
    let wire = t.alices_wire().await;
    let p = kept_project(&mut t).await;
    wire.then(&[Fate::SaidNoThenLate]);
    t.alice
        .set_project_members(p, everyone())
        .await
        .unwrap_err();
    assert!(t.alice.device().project_pending(&p).is_none(), "given up");
    t.alice_again(&wire);
    wire.arrive().await;
    assert_eq!(t.bob.sync_project(p).await.unwrap().nulls, 0);
    assert_eq!(t.alice.sync_project(p).await.unwrap().nulls, 0);
    assert_eq!(t.alice.project_members(&p).unwrap(), everyone());
    the_project_goes_on(&mut t, p, &wire).await;
    t.w.finish().await;
}

/// Past what a device keeps of the commits it gave up, it still knows the commit for its own: it says it cannot follow
/// it, and declares nothing null. The others go on.
async fn a_commit_of_this_device_whose_state_is_gone_is_never_voided(b: Backend) {
    let mut t = Three::new(&b).await;
    let wire = t.alices_wire().await;
    let epoch = t.alice.epoch().unwrap();
    const MANY: usize = 12;
    wire.then(&[Fate::SaidNoThenLate; MANY]);
    for _ in 0..MANY {
        t.alice.rotate().await.unwrap_err();
    }
    wire.arrive().await;
    for _ in 0..2 {
        let e = t.alice.sync().await.unwrap_err();
        assert!(e.to_string().contains("its own"), "{e}");
        assert_eq!(e.alarm(), None, "the server did nothing wrong");
    }
    assert_eq!((wire.voids(), t.alice.null_alerts().len()), (0, 0));
    for u in [&mut t.bob, &mut t.carol] {
        assert_eq!(u.sync().await.unwrap().nulls, 0);
        assert_eq!(u.epoch().unwrap(), epoch + 1);
    }
    t.bob.rotate().await.unwrap();
    t.carol.sync().await.unwrap();
    assert_eq!(t.carol.checkpoint(), t.bob.checkpoint());
    t.w.finish().await;
}

/// A commit left waiting that the server then refuses for good does not hold the next changes up.
async fn a_commit_refused_for_good_holds_nothing_up(b: Backend) {
    let mut t = Three::new(&b).await;
    let wire = t.alices_wire().await;
    let epoch = t.alice.epoch().unwrap();
    wire.then(&[Fate::Lost, Fate::SaidNo]);
    is_cut(t.alice.set_role(member(2), Role::Admin).await);
    let done = t.alice.rotate().await.unwrap();
    assert_eq!(done, Applied::Done { epoch: epoch + 1 });
    assert_eq!(
        t.alice.roster().unwrap().role(&member(2)),
        Some(Role::Member)
    );
    t.w.finish().await;
}

/// The commit adds Carol to the project, and she leaves the team before it is sent again: the others would refuse it. It
/// is made again as the team now is.
async fn a_projects_commit_the_team_moved_past_is_not_sent_again(b: Backend) {
    let mut t = Three::new(&b).await;
    let wire = t.alices_wire().await;
    let p = kept_project(&mut t).await;
    wire.then(&[Fate::Lost]);
    is_cut(t.alice.set_project_members(p, everyone()).await);
    t.alice.remove_member(member(3)).await.unwrap();
    t.alice.serve(NOW).await.unwrap();
    t.alice.rotate().await.unwrap();
    for u in [&mut t.bob, &mut t.alice] {
        u.sync().await.unwrap();
        assert_eq!(u.sync_project(p).await.unwrap().nulls, 0);
        assert!(u.null_alerts().is_empty());
    }
    assert!(t.alice.device().project_pending(&p).is_none());
    assert_eq!(
        t.alice.device().project_epoch(&p).unwrap(),
        t.bob.device().project_epoch(&p).unwrap()
    );
    assert_eq!(wire.voids(), 0);
    t.w.finish().await;
}

async fn a_removal_answered_504_is_done(b: Backend) {
    let mut t = Three::new(&b).await;
    let wire = t.alices_wire().await;
    let epoch = t.alice.epoch().unwrap();
    wire.then(&[Fate::TakenThen504]);
    assert_eq!(
        t.alice.remove_member(member(2)).await.unwrap(),
        Applied::Done { epoch: epoch + 1 }
    );
    t.carol.sync().await.unwrap();
    assert_eq!(t.carol.checkpoint(), t.alice.checkpoint());
    assert_eq!((wire.sent().len(), wire.voids()), (1, 0));
    t.w.finish().await;
}

/// The device that makes another's invitation good keeps it so when its commit waits: the invitee comes in once.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_admission_by_link_is_taken_up_after_a_restart() {
    let mut t = Three::new(&Backend::Sqlite).await;
    let wire = t.alices_wire().await;
    let place = t.w.place();
    let (link, token) = t
        .alice
        .invite(Purpose::NewMember(Role::Member), NOW)
        .await
        .unwrap();
    let mut dave = Team::join(place.setup(), &token.unwrap(), &link, member(4))
        .await
        .unwrap();
    t.alice.sync().await.unwrap();
    let words = dave.join_words().unwrap().join(" ");
    wire.then(&[Fate::SaidNoThenLate]);
    t.alice
        .admit_invitation(link.id, &words, NOW)
        .await
        .unwrap_err();
    t.alice_again(&wire);
    wire.arrive().await;
    t.alice.sync().await.unwrap();
    t.alice.serve(NOW).await.unwrap();
    assert!(dave.sync().await.unwrap().joined);
    assert!(t.alice.invitations().iter().all(|i| i.used));
    t.all_agree(&wire).await;
    t.w.finish().await;
}

async fn look_back(
    rescue: Setup,
    onto: &Setup,
    token: &str,
    words: &str,
    six: &str,
) -> Result<Found, Error> {
    Team::look_back(&rescue, onto, token, words, six, NOW).await
}

/// The recovery's commit (§3.5), sent without hearing back: looked at again, the team shows it or not and nothing is
/// sent; taken up, the same bytes go, and the recovery goes on.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_recoverys_commit_goes_again_as_it_was() {
    for fate in [Fate::Late, Fate::Lost, Fate::Only504, Fate::TakenThen504] {
        let w = World::new().await;
        let (pa, pb, rescue, new) = (w.place(), w.place(), w.place(), w.place());
        let token = w.server.server.new_team_token().await.unwrap();
        let (mut alice, key) = Team::create(pa.setup(), Some(&token), member(1), None, NOW)
            .await
            .unwrap();
        let mut bob = w.join(&mut alice, &pb, member(2), Role::Member).await;
        for t in [&mut alice, &mut bob] {
            t.sync_at(NOW).await.unwrap();
        }
        alice.serve(NOW).await.unwrap();
        let words = key.words().join(" ");
        let six = alice.fingerprint().unwrap().words().join(" ");
        let token = w
            .server
            .server
            .new_recovery_token(alice.id())
            .await
            .unwrap();
        let wire = Wire::on(&rescue);
        let onto = new.setup();
        let look = || look_back(setup(&rescue, &wire), &onto, &token, &words, &six);
        let found = look().await.unwrap();
        let choice = Choice::everyone(&found);
        let recover = || {
            let from = setup(&rescue, &wire);
            Team::recover_onto(from, onto.clone(), &token, &words, &six, &choice, NOW)
        };
        wire.then(&[fate]);
        let back = match recover().await {
            Ok((back, _)) => {
                assert!(matches!(fate, Fate::TakenThen504), "{fate:?}");
                back
            }
            Err(e) => {
                assert!(!matches!(fate, Fate::TakenThen504), "{fate:?}: {e}");
                let sent = || wire.commits.lock().unwrap().len();
                assert_eq!(look().await.unwrap().state, found.state);
                assert_eq!(sent(), 1, "looking sends nothing");
                let (back, _) = recover().await.unwrap();
                let sent = wire.sent();
                assert_eq!(sent[0], sent[1], "{fate:?}");
                back
            }
        };
        assert_eq!(back.members().unwrap().len(), 3);
        bob.sync_at(NOW).await.unwrap();
        assert_eq!(bob.checkpoint(), back.checkpoint());
        assert_eq!(bob.roster().unwrap(), back.roster().unwrap());
        assert!(rescue.keychain.names().is_empty());
        w.finish().await;
    }
}
