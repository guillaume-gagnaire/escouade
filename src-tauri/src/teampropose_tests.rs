//! « Proposer à l'équipe » (TU-3) against the real `escouade-team-server`: a member proposes a whole project and
//! nothing of it goes; an administrator reads it in « À toi » and accepts it, then the member's device shares it
//! alone; a refusal comes back with its reason; « Restreindre l'accès… » keeps the project to its members; a member
//! who answers (their own proposal, or by writing an answer by hand) is refused.

use super::*;
use crate::core_tests::Harness;
use crate::inboxviews::{ViewAct, ViewSource};
use crate::teamshare::tests::{bob_side, listed, remote, two, with_files, Two, ORIGIN};

/// What the hub said in toasts.
fn toasts(h: &Harness) -> Arc<parking_lot::Mutex<Vec<String>>> {
    let seen: Arc<parking_lot::Mutex<Vec<String>>> = Arc::default();
    let s = seen.clone();
    h.core.hub.subscribe(Box::new(move |e| {
        if let UiEvent::Toast { text } = e {
            s.lock().push(text);
        }
    }));
    seen
}

/// Alice's box « À toi », the proposals read from the server first.
async fn alice_box(w: &Two) -> Vec<crate::inboxviews::InboxItem> {
    w.alice.proposals(&w.team).await.unwrap();
    w.ha.core
        .inbox_view_items()
        .await
        .into_iter()
        .filter(|v| v.source == ViewSource::TeamProject)
        .collect()
}

/// Bob's device reads the team (as the app does before following: it joins the groups of the projects kept to him),
/// then the answers, and does what they say.
async fn bob_follows(w: &Two, hb: &Harness) {
    w.bob.sync(&w.team).await.unwrap();
    w.bob.proposals(&w.team).await.unwrap();
    hb.core.team_proposed_follow().await;
}

/// Bob's device reads the team, as the app does again and again, until `done` holds (60 s at most). The follow that
/// does what the answer says may be the one the reading started in the background (`team_proposals_after_read`):
/// then the test's own finds it under way and leaves it, and returns before it ends (the CI's Linux, ESC-94); or both
/// found the team's lock taken and left the answer to the next reading.
async fn bob_follows_until(w: &Two, hb: &Harness, what: &str, done: impl Fn() -> bool) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    loop {
        bob_follows(w, hb).await;
        if done() {
            return;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "{what}: not done in 60 s"
        );
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_member_proposes_an_administrator_accepts_and_the_members_device_shares_alone() {
    let w = two("propose").await;
    let ha = &w.ha;
    ha.core.settings.write().mcp_enabled = true;
    let (hb, pb, pb_path) = bob_side(&w, "propose").await;
    remote(&pb_path, "origin", ORIGIN);
    with_files(&hb, &pb.id, &pb_path);
    let said = toasts(&hb);

    // Bob is a member: « Partager » stops, « Proposer » goes.
    let p = hb.core.team_share_preview(&pb.id, &w.team).await.unwrap();
    assert!(!p.admin && p.proposal.is_none());
    assert!(p.blocks.iter().any(|b| b.kind == BlockKind::Member));
    let mine = hb
        .core
        .team_share_propose(&pb.id, &w.team, None)
        .await
        .unwrap();
    assert_eq!(mine.state, ProposedState::Pending);
    assert!(mine.offer.files);
    assert_eq!(
        mine.offer.tickets, 2,
        "the two tickets of the files, counted"
    );
    // Proposed again: the same proposal, not a second one.
    let again = hb
        .core
        .team_share_propose(&pb.id, &w.team, None)
        .await
        .unwrap();
    assert_eq!(again.id, mine.id);
    let p = hb.core.team_share_preview(&pb.id, &w.team).await.unwrap();
    assert_eq!(
        p.proposal.as_ref().map(|m| m.state),
        Some(ProposedState::Pending)
    );

    // Nothing went before the answer: no entry in the list, the project still Bob's alone, no key `team`.
    assert!(listed(&w).await.is_empty(), "nothing in the list");
    let shown = hb.core.project(&pb.id).unwrap();
    assert!(shown.team.is_none() && shown.team_project.is_none());
    assert!(!std::fs::read_to_string(pb_path.join(".escouade.yml"))
        .unwrap_or_default()
        .contains(&w.team));
    assert!(hb.core.team_share_state(&pb.id).is_none());

    // Alice reads it in « À toi »: the address, the name, what is ticked; never the tickets themselves.
    let views = alice_box(&w).await;
    assert_eq!(views.len(), 1, "{views:?}");
    let v = &views[0];
    assert_eq!(v.project_name, "ACME");
    assert_eq!(v.title, pb.name);
    assert_eq!(v.by.as_deref(), Some("Bob Durand"));
    let ask = v.team_project.as_ref().unwrap();
    assert_eq!(ask.proposal.repos[0].url, ORIGIN);
    assert_eq!(ask.proposal.offer.tickets, 2);
    assert_eq!(ask.members.len(), 2, "Alice and Bob, for « Restreindre »");
    let json = serde_json::to_string(ask).unwrap();
    assert!(
        !json.contains("Le bail") && !json.contains("DEM-12"),
        "no ticket goes with the proposal: {json}"
    );
    // It counts in the team's badge.
    let team = w
        .alice
        .list()
        .await
        .into_iter()
        .find(|t| t.id == w.team)
        .unwrap();
    assert_eq!(team.project_proposals, 1);
    // Bob does not see it in his box: it is no administrator's.
    assert!(hb.core.team_project_asks().is_empty());

    // Bob answers nothing: not his own proposal, not by hand.
    let refused = hb
        .core
        .team_project_answer(
            &w.team,
            &mine.id,
            ProposalAnswer {
                accept: true,
                ..Default::default()
            },
        )
        .await;
    assert!(refused.is_err(), "a member accepts nothing");
    {
        let shared = w.bob.team(&w.team).unwrap();
        let mut t = shared.lock().await;
        escouade_team::proposals::answer_unchecked(&mut t, &mine.id, Some(&"ab".repeat(16)), 1)
            .await
            .unwrap();
    }
    let read = w.alice.proposals(&w.team).await.unwrap();
    assert!(
        read.project(&mine.id).unwrap().answer.is_none(),
        "an answer a member wrote by hand is not read"
    );
    assert!(read.refused >= 1);
    bob_follows(&w, &hb).await;
    assert!(
        hb.core.project(&pb.id).unwrap().team.is_none(),
        "nothing shared on a forged answer"
    );

    // « Accepter » in Alice's box: the project in the list, with a Kanban of the whole team.
    ha.core
        .inbox_view_act(&v.key, ViewAct::Accept)
        .await
        .unwrap();
    let items = listed(&w).await;
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].project.repos[0].url, ORIGIN);
    assert_eq!(items[0].project.access, Access::Team);
    assert!(!items[0].project.board.is_empty(), "its Kanban made");
    assert!(alice_box(&w).await.is_empty(), "answered: out of the box");
    // Answered once only.
    assert!(ha
        .core
        .team_project_answer(&w.team, &mine.id, ProposalAnswer::default())
        .await
        .is_err());

    // Bob's device shares it alone, and says so.
    bob_follows_until(&w, &hb, "shared and said", || {
        hb.core.project(&pb.id).unwrap().team.is_some()
            && hb.core.team_proposal_mine(&pb.id).is_none()
            && said
                .lock()
                .iter()
                .any(|t| t.contains("accepté") || t.contains("accepted"))
    })
    .await;
    let shown = hb.core.project(&pb.id).unwrap();
    assert_eq!(shown.team.as_deref(), Some(w.team.as_str()));
    assert_eq!(
        shown.team_project.as_deref(),
        Some(items[0].project.board.as_str())
    );
    assert!(hb.core.team_proposal_mine(&pb.id).is_none(), "done");
    assert!(hb.core.team_share_state(&pb.id).is_none(), "nothing left");
    let p = hb.core.team_share_preview(&pb.id, &w.team).await.unwrap();
    assert!(p.shared, "{:?}", p.blocks);
    assert!(
        said.lock()
            .iter()
            .any(|t| t.contains("accepté") || t.contains("accepted")),
        "{:?}",
        said.lock()
    );
    // The tickets of its files poured into the team's Kanban by Bob's device.
    crate::teamboard::tests::read(&hb, &pb.id).await;
    for title in ["Le bail", "La reprise"] {
        let t = crate::teamboard::tests::find(&hb, &pb.id, title).expect(title);
        assert!(t.team.is_some(), "{title} is the team's");
    }
    w.task.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_refusal_says_why_and_a_restricted_access_keeps_the_project_to_its_members() {
    let w = two("proposeno").await;
    let ha = &w.ha;
    ha.core.settings.write().mcp_enabled = true;

    // Refused, with its reason.
    let (hb, pb, pb_path) = bob_side(&w, "proposeno").await;
    remote(&pb_path, "origin", "https://github.com/acme/web.git");
    let said = toasts(&hb);
    let mine = hb
        .core
        .team_share_propose(&pb.id, &w.team, None)
        .await
        .unwrap();
    let views = alice_box(&w).await;
    assert_eq!(views.len(), 1);
    ha.core
        .inbox_view_act(
            &views[0].key,
            ViewAct::Decline {
                reason: Some("On le garde hors de l’équipe pour l’instant.".into()),
            },
        )
        .await
        .unwrap();
    assert!(listed(&w).await.is_empty(), "nothing in the list");
    bob_follows_until(&w, &hb, "refused and said", || {
        hb.core
            .team_proposal_mine(&pb.id)
            .is_some_and(|m| m.state == ProposedState::Refused)
            && said
                .lock()
                .iter()
                .any(|t| t.contains("On le garde hors de l’équipe"))
    })
    .await;
    let kept = hb.core.team_proposal_mine(&pb.id).unwrap();
    assert_eq!(kept.state, ProposedState::Refused);
    assert_eq!(kept.reason, "On le garde hors de l’équipe pour l’instant.");
    assert!(
        said.lock()
            .iter()
            .any(|t| t.contains("On le garde hors de l’équipe")),
        "{:?}",
        said.lock()
    );
    let p = hb.core.team_share_preview(&pb.id, &w.team).await.unwrap();
    assert_eq!(
        p.proposal.as_ref().map(|m| m.reason.as_str()),
        Some("On le garde hors de l’équipe pour l’instant.")
    );
    assert!(hb.core.project(&pb.id).unwrap().team.is_none());
    // Proposed again after a refusal: a new proposal.
    let next = hb
        .core
        .team_share_propose(&pb.id, &w.team, None)
        .await
        .unwrap();
    assert_ne!(next.id, mine.id);
    assert_eq!(next.state, ProposedState::Pending);

    // « Restreindre l'accès… »: nobody else chosen; Bob (who proposed) and Alice (who makes it) keep access.
    let views = alice_box(&w).await;
    assert_eq!(views.len(), 1);
    let alice_id = w.alice.catalog(&w.team).await.unwrap().me;
    let bob_id = views[0].team_project.as_ref().unwrap().proposal.by.clone();
    ha.core
        .inbox_view_act(&views[0].key, ViewAct::Restrict { members: vec![] })
        .await
        .unwrap();
    let items = listed(&w).await;
    assert_eq!(items.len(), 1);
    assert_eq!(
        items[0].project.access,
        Access::Members {
            members: {
                let mut m = vec![alice_id, bob_id];
                m.sort();
                m
            }
        }
    );
    bob_follows_until(&w, &hb, "shared", || {
        hb.core.project(&pb.id).unwrap().team_project.is_some()
            && hb.core.team_proposal_mine(&pb.id).is_none()
    })
    .await;
    let shown = hb.core.project(&pb.id).unwrap();
    assert_eq!(
        shown.team_project.as_deref(),
        Some(items[0].project.board.as_str()),
        "{:?}",
        said.lock()
    );
    w.task.abort();
}

/// A reading of the team at the server's pace: a test reads back to back where the product reads every few seconds,
/// and on a fast machine (the CI's Linux) a reading refused by a 429 was logged and let go (run 50157075641).
async fn reads(teams: &crate::teams::Teams, team: &str) {
    escouade_team::client::patiently(teams.sync(team))
        .await
        .unwrap();
}

/// Holds a team as a reading that waits for a server far away does.
async fn held(
    teams: &crate::teams::Teams,
    team: &str,
) -> tokio::sync::OwnedMutexGuard<escouade_team::Team> {
    teams.team(team).unwrap().lock_owned().await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn while_a_reading_holds_the_team_the_proposal_stays_and_accept_waits_for_it() {
    let w = two("proposeheld").await;
    w.ha.core.settings.write().mcp_enabled = true;
    let (hb, pb, pb_path) = bob_side(&w, "proposeheld").await;
    remote(&pb_path, "origin", ORIGIN);
    hb.core
        .team_share_propose(&pb.id, &w.team, None)
        .await
        .unwrap();
    // Read by the team's reading alone, as the app does.
    w.alice.sync(&w.team).await.unwrap();

    let reading = held(&w.alice, &w.team).await;
    let asks = w.ha.core.team_project_asks();
    assert_eq!(asks.len(), 1, "the proposal stays while the team is read");
    assert_eq!(asks[0].members.len(), 2);
    assert!(w.alice.catalog_view(&w.team).is_some());
    assert!(w.alice.plugins_view(&w.team).is_some());

    // Longer than anything the box waits for by itself: « Accepter » waits for the team.
    let key = format!("teamproject:{}:{}", w.team, asks[0].proposal.id);
    let core = w.ha.core.clone();
    let act = tokio::spawn(async move { core.inbox_view_act(&key, ViewAct::Accept).await });
    tokio::time::sleep(std::time::Duration::from_millis(3500)).await;
    assert!(!act.is_finished(), "it waits for the team");
    drop(reading);
    act.await.unwrap().unwrap();
    assert_eq!(listed(&w).await.len(), 1, "accepted");

    // Answered: gone from the next view, a reading under way or not.
    let _reading = held(&w.alice, &w.team).await;
    assert!(w.ha.core.team_project_asks().is_empty());
    assert_eq!(
        w.alice.catalog_view(&w.team).unwrap().projects.len(),
        1,
        "the list as the gesture left it"
    );
    w.task.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_views_kept_follow_an_answer_given_elsewhere_and_go_with_the_team() {
    let w = two("proposekept").await;
    // Another administrator, there before the proposal: who comes later does not read it.
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(crate::integrations::secrets::MemoryStore::default());
    let carol = crate::teamboard::tests::teams(&dir.path().join("c"), store);
    let invite = w.alice.invite(&w.team, "admin", None).await.unwrap();
    carol.join(&invite.url, "ACME").await.unwrap();
    crate::teams_tests::let_in(&w.alice, &carol, &w.team).await;
    let (hb, pb, pb_path) = bob_side(&w, "proposekept").await;
    remote(&pb_path, "origin", ORIGIN);
    let mine = hb
        .core
        .team_share_propose(&pb.id, &w.team, None)
        .await
        .unwrap();
    reads(&w.alice, &w.team).await;
    {
        let _reading = held(&w.alice, &w.team).await;
        assert_eq!(w.ha.core.team_project_asks().len(), 1);
    }

    // Carol answers from her computer: Alice's next reading takes the line away.
    reads(&carol, &w.team).await;
    carol
        .answer_project(&w.team, &mine.id, None, "Pas maintenant")
        .await
        .unwrap();
    reads(&w.alice, &w.team).await;
    {
        let _reading = held(&w.alice, &w.team).await;
        assert!(
            w.ha.core.team_project_asks().is_empty(),
            "answered elsewhere"
        );
        let kept = w.alice.proposals_view(&w.team).unwrap();
        assert!(kept.project(&mine.id).unwrap().answer.is_some());
    }

    // Left (« Quitter »), then taken off the computer.
    let nothing = |teams: &crate::teams::Teams| {
        assert!(teams.proposals_view(&w.team).is_none());
        assert!(teams.members_view(&w.team).is_none());
        assert!(teams.catalog_view(&w.team).is_none());
        assert!(teams.plugins_view(&w.team).is_none());
        assert!(!teams.views_kept(&w.team));
    };
    assert!(w.bob.views_kept(&w.team));
    w.bob.leave(&w.team).await.unwrap();
    nothing(&w.bob);
    assert!(carol.views_kept(&w.team));
    carol.forget(&w.team).await.unwrap();
    nothing(&carol);
    // Over: the team erased.
    assert!(w.alice.views_kept(&w.team));
    w.alice.delete(&w.team, "ACME").await.unwrap();
    nothing(&w.alice);
    assert!(w.ha.core.team_project_asks().is_empty());
    w.task.abort();
}

/// What the log was told in this process (nextest runs each test in its own).
static LOGGED: parking_lot::Mutex<Vec<String>> = parking_lot::Mutex::new(Vec::new());

struct Capture;

impl log::Log for Capture {
    fn enabled(&self, _: &log::Metadata) -> bool {
        true
    }
    fn log(&self, r: &log::Record) {
        LOGGED.lock().push(format!("{} {}", r.level(), r.args()));
    }
    fn flush(&self) {}
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_server_that_asks_to_wait_is_waited_for_and_a_share_stopped_says_why_in_the_log() {
    let logged = log::set_logger(&Capture).is_ok();
    log::set_max_level(log::LevelFilter::Warn);
    let w = two("proposebusy").await;
    w.ha.core.settings.write().mcp_enabled = true;
    let (hb, pb, pb_path) = bob_side(&w, "proposebusy").await;
    remote(&pb_path, "origin", ORIGIN);

    // Proposed: the 429 comes once the proposal is written. Said failed, it would go twice.
    w.busy_after_the_next_write();
    let mine = hb
        .core
        .team_share_propose(&pb.id, &w.team, None)
        .await
        .unwrap();
    assert!(w.was_busy());
    assert_eq!(hb.core.team_proposal_mine(&pb.id).unwrap().id, mine.id);

    // Refused, by a server that asks to wait first.
    let views = alice_box(&w).await;
    assert_eq!(views.len(), 1);
    w.busy_at_the_next_read();
    w.ha.core
        .inbox_view_act(&views[0].key, ViewAct::Decline { reason: None })
        .await
        .unwrap();
    assert!(w.was_busy());
    assert!(alice_box(&w).await.is_empty(), "answered");

    // Proposed again, and accepted.
    bob_follows_until(&w, &hb, "refused", || {
        hb.core
            .team_proposal_mine(&pb.id)
            .is_some_and(|m| m.state == ProposedState::Refused)
    })
    .await;
    hb.core
        .team_share_propose(&pb.id, &w.team, None)
        .await
        .unwrap();
    let views = alice_box(&w).await;
    assert_eq!(views.len(), 1);
    w.ha.core
        .inbox_view_act(&views[0].key, ViewAct::Accept)
        .await
        .unwrap();
    assert_eq!(listed(&w).await.len(), 1);

    // Accepted, the share stops at its Kanban (by this follow or the one its reading started): the log says why.
    crate::teamshare::BEFORE_STEP.lock().push((
        pb.id.clone(),
        Box::new(|_, step| match step {
            crate::teamshare::ShareStep::Board => Err(anyhow!("the server is out of reach")),
            _ => Ok(()),
        }),
    ));
    let start = format!(
        "WARN team proposal of {}: accepted, the share stopped: ",
        pb.id
    );
    bob_follows_until(&w, &hb, "stopped and logged", || {
        !logged
            || LOGGED
                .lock()
                .iter()
                .any(|l| l.starts_with(&start) && l.contains("the server is out of reach"))
    })
    .await;
    w.task.abort();
}

/// Alice's box « À toi »: the requests to enter her team (TU-6).
async fn admissions_in_box(w: &Two) -> Vec<crate::inboxviews::InboxItem> {
    w.alice.sync(&w.team).await.unwrap();
    w.ha.core
        .inbox_view_items()
        .await
        .into_iter()
        .filter(|v| v.source == ViewSource::TeamAdmission)
        .collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_request_to_enter_waits_in_the_box_let_in_from_there_or_refused() {
    let w = two("admission").await;
    w.ha.core.settings.write().mcp_enabled = true;
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(crate::integrations::secrets::MemoryStore::default());
    let carol = crate::teamboard::tests::teams(&dir.path().join("c"), store.clone());
    let dave = crate::teamboard::tests::teams(&dir.path().join("d"), store);

    // Carol asks with an invitation of Alice's: the request is in Alice's box, with the six words of Carol's screen.
    let invite = w.alice.invite(&w.team, "admin", None).await.unwrap();
    let asked = carol.join(&invite.url, "ACME").await.unwrap();
    let views = admissions_in_box(&w).await;
    assert_eq!(views.len(), 1, "{views:?}");
    let v = &views[0];
    assert_eq!(v.project_name, "ACME");
    let ask = v.team_admission.as_ref().unwrap();
    assert_eq!(ask.team, w.team);
    assert_eq!(ask.admission.words, asked.join_words);
    assert_eq!(ask.admission.role.as_deref(), Some("admin"));
    assert!(!ask.admission.member.is_empty());
    // Not an agent's to settle: neither taken in hand nor ticked.
    assert!(crate::inboxviews::not_markable(ViewSource::TeamAdmission, true).is_some());

    // At a distance, « Faire entrer » is refused: six words are compared on the computer.
    let far = crate::remoteapi::scoped(
        crate::remoteapi::Client::Remote(7),
        w.ha.core.inbox_view_act(&v.key, ViewAct::Accept),
    )
    .await;
    let far = far.unwrap_err().to_string();
    assert!(
        far.contains("depuis l’ordinateur"),
        "no admission at a distance: {far}"
    );
    assert_eq!(admissions_in_box(&w).await.len(), 1);

    // « Faire entrer » from the box: Carol is in, the line goes.
    w.ha.core
        .inbox_view_act(&v.key, ViewAct::Accept)
        .await
        .unwrap();
    assert!(carol.sync(&w.team).await.unwrap().joined);
    assert!(admissions_in_box(&w).await.is_empty());
    let team = w
        .alice
        .list()
        .await
        .into_iter()
        .find(|t| t.id == w.team)
        .unwrap();
    assert_eq!(team.members, 3);

    // Dave asks; « Refuser » from the box: not in, the invitation cancelled.
    let invite = w.alice.invite(&w.team, "member", None).await.unwrap();
    dave.join(&invite.url, "ACME").await.unwrap();
    let views = admissions_in_box(&w).await;
    assert_eq!(views.len(), 1);
    w.ha.core
        .inbox_view_act(&views[0].key, ViewAct::Decline { reason: None })
        .await
        .unwrap();
    assert!(admissions_in_box(&w).await.is_empty());
    let team = w
        .alice
        .list()
        .await
        .into_iter()
        .find(|t| t.id == w.team)
        .unwrap();
    assert_eq!(team.members, 3);
    assert!(team.invitations.iter().any(|i| i.refused));
    let _ = (carol.forget(&w.team).await, dave.forget(&w.team).await);
}
