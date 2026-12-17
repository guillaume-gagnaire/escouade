//! « Partager avec l'équipe » en un geste (TU-1) against the real `escouade-team-server`: the preview (the address
//! read from the remotes, several remotes, each block), the gesture from end to end, each step played again without a
//! double, a stop after the second step (the server out of reach) taken up, a member refused. What the user does after
//! is given, never done.

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

use super::*;
use crate::core_tests::{git, harness, Harness};
use crate::integrations::secrets::MemoryStore;
use crate::model::{Column, Person};
use crate::sharing::{self, TicketDoc};
use crate::teamboard::tests::{draft, find, read, server, teams};

/// The relay refuses nothing; the next reading of a stream; the one that follows the next writing in a stream.
const NONE: u8 = 0;
const NEXT_READ: u8 = 1;
const READ_AFTER_WRITE: u8 = 2;

/// A TCP relay before the server: cut, the server cannot be reached; restored, it can again; asked to, it answers a
/// reading itself by a 429.
struct Relay {
    refuse: Arc<AtomicU8>,
    addr: std::net::SocketAddr,
    on: Arc<AtomicBool>,
    conns: Arc<parking_lot::Mutex<Vec<tokio::task::JoinHandle<()>>>>,
}

impl Relay {
    async fn to(target: &str) -> Relay {
        let target: std::net::SocketAddr = target.parse().unwrap();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let on = Arc::new(AtomicBool::new(true));
        let conns: Arc<parking_lot::Mutex<Vec<tokio::task::JoinHandle<()>>>> = Arc::default();
        let refuse = Arc::new(AtomicU8::new(NONE));
        let (o, c, r) = (on.clone(), conns.clone(), refuse.clone());
        tokio::spawn(async move {
            while let Ok((mut inbound, _)) = listener.accept().await {
                if !o.load(Ordering::Acquire) {
                    continue;
                }
                let r = r.clone();
                c.lock().push(tokio::spawn(async move {
                    if let Ok(mut out) = tokio::net::TcpStream::connect(target).await {
                        let _ = relayed(&mut inbound, &mut out, &r).await;
                    }
                }));
            }
        });
        Relay {
            refuse,
            addr,
            on,
            conns,
        }
    }

    fn host(&self) -> String {
        format!("127.0.0.1:{}", self.addr.port())
    }

    fn cut(&self) {
        self.on.store(false, Ordering::Release);
        for c in self.conns.lock().drain(..) {
            c.abort();
        }
    }

    fn restore(&self) {
        self.on.store(true, Ordering::Release);
    }
}

/// Both ways between a client and the server, but for a reading the relay refuses (`refuse`): a request without a body
/// comes in one piece, and its connection carries one at a time.
async fn relayed(
    client: &mut tokio::net::TcpStream,
    server: &mut tokio::net::TcpStream,
    refuse: &AtomicU8,
) -> std::io::Result<()> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let (mut asked, mut said) = (vec![0u8; 64 * 1024], vec![0u8; 64 * 1024]);
    loop {
        tokio::select! {
            n = client.read(&mut asked) => {
                let sent = &asked[..n?];
                if sent.is_empty() {
                    return Ok(());
                }
                let line = sent.split(|b| *b == b'\r').next().unwrap_or_default();
                let line = String::from_utf8_lossy(line).into_owned();
                let stream = line.contains("/v2/teams/") && line.contains("/projects/");
                if stream && line.starts_with("POST ") {
                    let _ = refuse.compare_exchange(
                        READ_AFTER_WRITE,
                        NEXT_READ,
                        Ordering::AcqRel,
                        Ordering::Acquire,
                    );
                }
                let refused = stream
                    && line.starts_with("GET ")
                    && refuse
                        .compare_exchange(NEXT_READ, NONE, Ordering::AcqRel, Ordering::Acquire)
                        .is_ok();
                if refused {
                    client
                        .write_all(b"HTTP/1.1 429 Too Many Requests\r\nretry-after: 1\r\ncontent-length: 0\r\n\r\n")
                        .await?;
                } else {
                    server.write_all(sent).await?;
                }
            }
            n = server.read(&mut said) => {
                let answer = &said[..n?];
                if answer.is_empty() {
                    return Ok(());
                }
                client.write_all(answer).await?;
            }
        }
    }
}

pub(crate) struct Two {
    pub(crate) ha: Harness,
    pub(crate) pa: Project,
    pub(crate) pa_path: std::path::PathBuf,
    pub(crate) alice: Arc<crate::teams::Teams>,
    pub(crate) bob: Arc<crate::teams::Teams>,
    pub(crate) team: String,
    relay: Arc<Relay>,
    pub(crate) task: tokio::task::JoinHandle<()>,
    _server: Arc<escouade_team_server::Server>,
    _dir: tempfile::TempDir,
}

impl Two {
    /// The server out of reach of both devices.
    pub(crate) fn relay_cut(&self) {
        self.relay.cut();
    }

    pub(crate) fn relay_restore(&self) {
        self.relay.restore();
    }

    /// The server asks to wait (a 429) at the next reading of a stream.
    pub(crate) fn busy_at_the_next_read(&self) {
        self.relay.refuse.store(NEXT_READ, Ordering::Release);
    }

    /// The same, at the reading that follows the next writing in a stream.
    pub(crate) fn busy_after_the_next_write(&self) {
        self.relay.refuse.store(READ_AFTER_WRITE, Ordering::Release);
    }

    /// Whether the relay refused the reading it was asked to.
    pub(crate) fn was_busy(&self) -> bool {
        self.relay.refuse.load(Ordering::Acquire) == NONE
    }
}

/// Bob's own machine, with a project of a new repository (a harness costs seconds: only the test of a member has it).
pub(crate) async fn bob_side(w: &Two, name: &str) -> (Harness, Project, std::path::PathBuf) {
    let hb = harness(&format!("{name}-bob"));
    hb.core.settings.write().user_name = "Bob Durand".into();
    let (pb, pb_path) = hb.project(false).await;
    hb.core.set_teams(w.bob.clone());
    (hb, pb, pb_path)
}

/// Alice (the team's owner, an administrator) with a project of a new repository, and Bob (a member), through a relay
/// to the server.
pub(crate) async fn two(name: &str) -> Two {
    let (server, host, task, dir) = server().await;
    let relay = Arc::new(Relay::to(&host).await);
    let store = Arc::new(MemoryStore::default());
    let alice = teams(&dir.path().join("a"), store.clone());
    let bob = teams(&dir.path().join("b"), store.clone());
    let token = server.new_team_token().await.unwrap();
    let team = alice
        .create(&relay.host(), &token, "ACME", None)
        .await
        .unwrap()
        .team
        .id;
    let invite = alice.invite(&team, "member", None).await.unwrap();
    bob.join(&invite.url, "").await.unwrap();
    crate::teams_tests::let_in(&alice, &bob, &team).await;
    // The server learns Alice's role (the core does it at each reading).
    alice.sync(&team).await.unwrap();
    let ha = harness(&format!("{name}-alice"));
    ha.core.settings.write().user_name = "Alice Martin".into();
    let (pa, pa_path) = ha.project(false).await;
    ha.core.set_teams(alice.clone());
    Two {
        ha,
        pa,
        pa_path,
        alice,
        bob,
        team,
        relay,
        task,
        _server: server,
        _dir: dir,
    }
}

pub(crate) const ORIGIN: &str = "https://github.com/acme/api.git";

pub(crate) fn remote(path: &std::path::Path, name: &str, url: &str) {
    git(path, &["remote", "add", name, url]);
}

/// Two tickets of ESC-190's files, committed in the repository.
pub(crate) fn with_files(h: &Harness, project: &str, path: &std::path::Path) {
    let dir = path.join(sharing::DIR);
    std::fs::create_dir_all(&dir).unwrap();
    for (id, key, title) in [
        ("k7m2pq9x", "DEM-12", "Le bail"),
        ("r4tz8wn3", "DEM-13", "La reprise"),
    ] {
        let text = sharing::write(&TicketDoc {
            version: 1,
            id: id.into(),
            key: key.into(),
            title: title.into(),
            status: Column::Todo,
            author: Person {
                name: "Alice Martin".into(),
                id: "a11ce000".into(),
            },
            ..Default::default()
        });
        std::fs::write(dir.join(format!("{id}.yml")), text).unwrap();
    }
    git(path, &["add", "-A"]);
    git(path, &["commit", "-qm", "tickets"]);
    h.core.sync_shared(project);
}

/// The events of the gesture, in order: (step, status).
fn record(h: &Harness) -> Arc<parking_lot::Mutex<Vec<(ShareStep, StepStatus)>>> {
    let seen: Arc<parking_lot::Mutex<Vec<(ShareStep, StepStatus)>>> = Arc::default();
    let s = seen.clone();
    h.core.hub.subscribe(Box::new(move |e| {
        if let UiEvent::TeamShare { step, status, .. } = e {
            s.lock().push((step, status));
        }
    }));
    seen
}

fn kinds(p: &SharePreview) -> Vec<BlockKind> {
    p.blocks.iter().map(|b| b.kind).collect()
}

/// The team's list, read from the server.
pub(crate) async fn listed(w: &Two) -> Vec<escouade_team::catalog::Item> {
    w.alice.catalog(&w.team).await.unwrap().catalog.projects
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_preview_reads_the_remotes_and_says_what_stops_it() {
    let w = two("sharepreview").await;
    let ha = &w.ha;
    remote(&w.pa_path, "upstream", "git@gitlab.com:acme/api.git");
    remote(&w.pa_path, "backup", "/srv/git/api");
    remote(&w.pa_path, "origin", ORIGIN);
    let mine = ha
        .core
        .ticket_create(&w.pa.id, draft("Brouillon d’Alice", false))
        .await
        .unwrap();

    let p = ha.core.team_share_preview(&w.pa.id, &w.team).await.unwrap();
    assert_eq!(p.team_name, "ACME");
    assert!(p.admin);
    assert_eq!(p.members, 2, "Alice and Bob");
    assert!(p.blocks.is_empty(), "{:?}", p.blocks);
    assert!(!p.shared && p.listed.is_none() && p.resume.is_none());
    // Every remote, the origin's address chosen.
    assert_eq!(p.address.as_deref(), Some(ORIGIN));
    assert_eq!(p.repos.len(), 1);
    let mut remotes: Vec<(String, bool, String)> = p.repos[0]
        .remotes
        .iter()
        .map(|r| (r.name.clone(), r.usable, r.repo.scheme.clone()))
        .collect();
    remotes.sort();
    assert_eq!(
        remotes,
        vec![
            ("backup".to_string(), false, String::new()),
            ("origin".to_string(), true, "https".to_string()),
            ("upstream".to_string(), true, "ssh".to_string()),
        ]
    );
    // What « Verser » would pour: the ticket of this machine.
    assert_eq!(p.pour.locals.len(), 1);
    assert_eq!(p.pour.locals[0].id, mine.id);
    assert_eq!(p.pour.docs.state, "none");

    // No usable origin: the first usable remote.
    git(&w.pa_path, &["remote", "remove", "origin"]);
    let p = ha.core.team_share_preview(&w.pa.id, &w.team).await.unwrap();
    assert_eq!(p.address.as_deref(), Some("git@gitlab.com:acme/api.git"));
    // None at all: it stops, and says why.
    git(&w.pa_path, &["remote", "remove", "upstream"]);
    let p = ha.core.team_share_preview(&w.pa.id, &w.team).await.unwrap();
    assert_eq!(p.address, None);
    assert_eq!(kinds(&p), vec![BlockKind::NoRemote]);
    assert!(p.blocks[0].stops && p.blocks[0].reason.contains("https"));
    let refused = ha.core.team_share(&w.pa.id, &w.team, None).await;
    assert!(refused.is_err());
    assert!(
        ha.core.team_share_state(&w.pa.id).is_none(),
        "nothing begun"
    );
    remote(&w.pa_path, "origin", ORIGIN);

    // A private project.
    {
        let mut projects = ha.core.projects.write();
        projects
            .iter_mut()
            .find(|p| p.id == w.pa.id)
            .unwrap()
            .private = true;
    }
    let p = ha.core.team_share_preview(&w.pa.id, &w.team).await.unwrap();
    assert_eq!(kinds(&p), vec![BlockKind::Private]);
    assert!(p.blocks[0].stops);
    {
        let mut projects = ha.core.projects.write();
        projects
            .iter_mut()
            .find(|p| p.id == w.pa.id)
            .unwrap()
            .private = false;
    }
    // Another team's project.
    {
        let mut projects = ha.core.projects.write();
        projects.iter_mut().find(|p| p.id == w.pa.id).unwrap().team = Some("cd".repeat(16));
    }
    let p = ha.core.team_share_preview(&w.pa.id, &w.team).await.unwrap();
    assert_eq!(kinds(&p), vec![BlockKind::OtherTeam]);
    {
        let mut projects = ha.core.projects.write();
        projects.iter_mut().find(|p| p.id == w.pa.id).unwrap().team = None;
    }
    // A team this device is not in.
    let p = ha
        .core
        .team_share_preview(&w.pa.id, &"ab".repeat(16))
        .await
        .unwrap();
    assert_eq!(kinds(&p), vec![BlockKind::NotInTeam]);
    w.task.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_member_does_not_share_and_docs_kept_in_the_repository_stay_there() {
    let w = two("sharemember").await;
    let ha = &w.ha;
    let (hb, pb, pb_path) = bob_side(&w, "sharemember").await;
    remote(&w.pa_path, "origin", ORIGIN);

    // A member: the preview says it, the gesture is refused and nothing goes.
    remote(&pb_path, "origin", "https://github.com/acme/web.git");
    let p = hb.core.team_share_preview(&pb.id, &w.team).await.unwrap();
    assert!(!p.admin);
    assert_eq!(p.members, 2);
    assert_eq!(kinds(&p), vec![BlockKind::Member]);
    assert!(
        p.blocks[0].reason.contains("administrateur")
            || p.blocks[0].reason.contains("administrator")
    );
    let refused = hb.core.team_share(&pb.id, &w.team, None).await;
    assert!(refused.is_err());
    assert!(listed(&w).await.is_empty(), "nothing in the list");
    let shown = hb.core.project(&pb.id).unwrap();
    assert!(shown.team.is_none() && shown.team_project.is_none());
    assert!(
        !pb_path.join(".escouade.yml").exists()
            || !std::fs::read_to_string(pb_path.join(".escouade.yml"))
                .unwrap()
                .contains(&w.team)
    );
    assert!(hb.core.team_share_state(&pb.id).is_none());

    // The team keeps its shared memory in the repository: it does not go, the rest does.
    let done = ha.core.team_share(&w.pa.id, &w.team, None).await.unwrap();
    assert_eq!(done.steps.len(), 4);
    ha.core
        .team_docs_choose(&w.pa.id, false, None)
        .await
        .unwrap();
    let p = ha.core.team_share_preview(&w.pa.id, &w.team).await.unwrap();
    assert_eq!(kinds(&p), vec![BlockKind::DocsInRepo]);
    assert!(!p.blocks[0].stops);
    assert!(p.shared, "shared already");
    w.task.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn one_gesture_shares_the_project_and_once_more_writes_nothing_twice() {
    let w = two("shareall").await;
    let ha = &w.ha;
    remote(&w.pa_path, "origin", ORIGIN);
    with_files(ha, &w.pa.id, &w.pa_path);
    let mine = ha
        .core
        .ticket_create(&w.pa.id, draft("Brouillon d’Alice", false))
        .await
        .unwrap();
    // The steps, and the toasts of the gestures it chains (rattacher, the Kanban, « Verser à l'équipe »), which stay
    // quiet: the bubble of « Partager » says each step (TU-4). The hub keeps one sink for the window: one for both.
    let seen: Arc<parking_lot::Mutex<Vec<(ShareStep, StepStatus)>>> = Arc::default();
    let toasts: Arc<parking_lot::Mutex<Vec<String>>> = Arc::default();
    let (s, t) = (seen.clone(), toasts.clone());
    ha.core.hub.subscribe(Box::new(move |e| match e {
        UiEvent::TeamShare { step, status, .. } => s.lock().push((step, status)),
        UiEvent::Toast { text } => t.lock().push(text),
        _ => {}
    }));

    let done = ha
        .core
        .team_share(
            &w.pa.id,
            &w.team,
            Some(ShareChoice {
                tickets: vec![mine.id.clone()],
                ..Default::default()
            }),
        )
        .await
        .unwrap();
    assert_eq!(*toasts.lock(), Vec::<String>::new());
    assert!(!crate::teamshare::sharing(&w.pa.id));
    assert_eq!(
        done.steps,
        STEPS
            .iter()
            .map(|s| StepReport {
                step: *s,
                status: StepStatus::Done
            })
            .collect::<Vec<_>>()
    );
    // The progress, step by step.
    let want: Vec<(ShareStep, StepStatus)> = STEPS
        .iter()
        .flat_map(|s| [(*s, StepStatus::Running), (*s, StepStatus::Done)])
        .collect();
    assert_eq!(*seen.lock(), want);
    // In the list once, at the origin's address, its Kanban named.
    let items = listed(&w).await;
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].id, done.item);
    assert_eq!(items[0].project.repos[0].url, ORIGIN);
    assert_eq!(items[0].project.name, w.pa.name);
    let p = ha.core.project(&w.pa.id).unwrap();
    assert_eq!(p.team.as_deref(), Some(w.team.as_str()));
    let journal = p.team_project.clone().unwrap();
    assert_eq!(items[0].project.board, journal);
    // The key `team` names the entry.
    let yml = std::fs::read_to_string(w.pa_path.join(".escouade.yml")).unwrap();
    assert!(yml.contains(&format!("project: {}", done.item)), "{yml}");
    // Poured: the two files' tickets and the one of this machine.
    assert_eq!((done.poured.imported, done.poured.locals), (2, 1));
    // What the user does after: given, not done.
    let commit = done
        .follow_ups
        .commit
        .clone()
        .expect("commit .escouade.yml");
    assert_eq!(commit.path, ".escouade.yml");
    assert!(commit.diff.contains(&w.team), "{}", commit.diff);
    assert!(commit.diff.contains("+"), "{}", commit.diff);
    let remove = done.follow_ups.remove.clone().expect("remove the files");
    assert_eq!(remove.folder, ".escouade/tickets");
    assert_eq!(remove.tracked.len(), 2);
    assert_eq!(remove.command, "git rm -r -- .escouade/tickets");
    assert!(
        !git(
            &w.pa_path,
            &["status", "--porcelain", "--", ".escouade.yml"]
        )
        .is_empty(),
        "not committed"
    );
    assert_eq!(
        git(&w.pa_path, &["ls-files", "--", ".escouade/tickets"])
            .lines()
            .count(),
        2,
        "not removed"
    );
    assert_eq!(
        std::fs::read_dir(w.pa_path.join(sharing::DIR))
            .unwrap()
            .count(),
        2
    );
    assert!(
        ha.core.team_share_state(&w.pa.id).is_none(),
        "nothing left to resume"
    );
    {
        w.alice.sync(&w.team).await.unwrap();
        read(ha, &w.pa.id).await;
    }
    let count = |h: &Harness| {
        h.core
            .tickets
            .read()
            .iter()
            .filter(|t| t.project_id == w.pa.id)
            .count()
    };
    let before = count(ha);
    assert_eq!(before, 3);
    assert!(find(ha, &w.pa.id, "Le bail").unwrap().team.is_some());

    // Once more: every step was done, nothing is written twice.
    seen.lock().clear();
    let again = ha.core.team_share(&w.pa.id, &w.team, None).await.unwrap();
    assert!(
        again.steps.iter().all(|s| s.status == StepStatus::Already),
        "{:?}",
        again.steps
    );
    assert_eq!(again.item, done.item);
    assert_eq!(seen.lock().len(), 8);
    let items = listed(&w).await;
    assert_eq!(items.len(), 1, "one entry");
    assert_eq!(items[0].project.board, journal, "one journal");
    assert_eq!(
        ha.core.project(&w.pa.id).unwrap().team_project.as_deref(),
        Some(journal.as_str())
    );
    {
        w.alice.sync(&w.team).await.unwrap();
        read(ha, &w.pa.id).await;
    }
    assert_eq!(count(ha), before, "no ticket twice");
    let p = ha.core.team_share_preview(&w.pa.id, &w.team).await.unwrap();
    assert!(p.shared);
    assert_eq!(p.listed.as_deref(), Some(done.item.as_str()));
    // An address that is not a remote of the repository is never written.
    let other = ha
        .core
        .team_share(
            &w.pa.id,
            &w.team,
            Some(ShareChoice {
                address: Some("https://github.com/someone/else.git".into()),
                ..Default::default()
            }),
        )
        .await;
    assert!(other.is_err());
    assert_eq!(listed(&w).await.len(), 1);
    w.task.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_gesture_stopped_after_the_second_step_is_taken_up_without_a_double() {
    let w = two("shareresume").await;
    let ha = &w.ha;
    remote(&w.pa_path, "origin", ORIGIN);
    with_files(ha, &w.pa.id, &w.pa_path);
    let seen = record(ha);
    // The server is out of reach once the project is attached.
    let relay = w.relay.clone();
    BEFORE_STEP.lock().push((
        w.pa.id.clone(),
        Box::new(move |_, step| {
            if step == ShareStep::Board {
                relay.cut();
            }
            Ok(())
        }),
    ));
    let stopped = ha.core.team_share(&w.pa.id, &w.team, None).await;
    BEFORE_STEP.lock().retain(|(p, _)| *p != w.pa.id);
    let why = stopped.expect_err("stopped offline");
    assert!(why.to_string().contains("Kanban"), "{why}");
    assert_eq!(
        *seen.lock(),
        vec![
            (ShareStep::List, StepStatus::Running),
            (ShareStep::List, StepStatus::Done),
            (ShareStep::Attach, StepStatus::Running),
            (ShareStep::Attach, StepStatus::Done),
            (ShareStep::Board, StepStatus::Running),
            (ShareStep::Board, StepStatus::Failed),
        ]
    );
    // The state is kept: what is done, where it stopped.
    let state = ha.core.team_share_state(&w.pa.id).expect("kept");
    assert_eq!(state.team, w.team);
    assert_eq!(state.done, vec![ShareStep::List, ShareStep::Attach]);
    assert_eq!(
        state.stopped.as_ref().map(|s| s.step),
        Some(ShareStep::Board)
    );
    let item = state.item.clone().unwrap();
    let p = ha.core.team_share_preview(&w.pa.id, &w.team).await.unwrap();
    assert_eq!(p.resume.as_ref().map(|s| s.done.len()), Some(2));
    assert!(!p.shared);
    let journal = ha.core.project(&w.pa.id).unwrap().team_project.clone();

    // Back online: « Reprendre le partage ».
    w.relay.restore();
    seen.lock().clear();
    let done = ha.core.team_share_resume(&w.pa.id).await.unwrap();
    let statuses: Vec<StepStatus> = done.steps.iter().map(|s| s.status).collect();
    assert_eq!(
        statuses,
        vec![
            StepStatus::Already,
            StepStatus::Already,
            StepStatus::Done,
            StepStatus::Done
        ]
    );
    assert_eq!(done.item, item);
    assert_eq!(done.poured.imported, 2);
    let items = listed(&w).await;
    assert_eq!(items.len(), 1, "one entry");
    let p = ha.core.project(&w.pa.id).unwrap();
    let mine = p.team_project.clone().unwrap();
    if let Some(j) = journal {
        assert_eq!(
            j, mine,
            "the journal made before the stop is kept, not a second one"
        );
    }
    assert_eq!(items[0].project.board, mine);
    assert!(ha.core.team_share_state(&w.pa.id).is_none());
    assert!(
        ha.core.team_share_resume(&w.pa.id).await.is_err(),
        "nothing left"
    );
    w.task.abort();
}
