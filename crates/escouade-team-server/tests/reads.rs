//! What a read takes from the base, counted in bytes (`Store::entry_bytes_read`), never timed: an answer is bounded in
//! bytes, and what is loaded to make it must be too, or one read would weigh on every team of the server. On SQLite,
//! then on PostgreSQL when `ESCOUADE_TEST_POSTGRES_URL` is set. The bounds of the answers themselves: `bounds.rs`.

#[macro_use]
mod common;

use common::*;
use escouade_team_server::api::wire::*;
use escouade_team_server::api::CERT_STREAM;
use escouade_team_server::db::{Entry, Kind, NewEntry, Page, Quotas, Stream};
use escouade_team_server::operate::wire::Passages;
use escouade_team_server::operate::{MAX_PASSAGE, PASSAGES};
use escouade_team_server::util::{now, random};
use reqwest::{Method, StatusCode};

both!(
    a_page_loads_what_it_gives_and_no_more,
    the_entries_of_an_epoch_s_conflict_load_a_page_at_most,
    one_entry_read_by_its_number_loads_itself_alone,
    the_words_on_the_certificate_cost_the_same_whatever_the_stream,
    a_word_on_the_certificate_is_short,
);

const ENTRY: usize = 16 << 10;
const PAGE: usize = 64 << 10;

async fn small_pages(b: &Backend) -> TestServer {
    TestServer::start_with(b, |c| c.limits.page_bytes = PAGE).await
}

fn loaded(s: &TestServer) -> usize {
    s.server.app().store.entry_bytes_read() as usize
}

fn bytes(entries: &[Entry]) -> usize {
    entries.iter().map(|e| e.payload.len()).sum()
}

async fn a_page_loads_what_it_gives_and_no_more(b: Backend) {
    let s = small_pages(&b).await;
    let alice = s.new_team().await;
    let project = random::<16>();
    for _ in 0..40 {
        alice.message(&[7; ENTRY]).await;
        alice.append_project(&project, &[7; ENTRY]).await.ok();
    }
    // One larger than a page: it goes out alone.
    let large = alice.message(&[7; 3 * PAGE]).await;
    alice.message(&[7; ENTRY]).await;

    let before = loaded(&s);
    let page = alice.read_project(&project, 0).await;
    assert_eq!((page.entries.len(), page.more), (PAGE / ENTRY, true));
    assert_eq!(loaded(&s) - before, PAGE, "a project's page");

    let before = loaded(&s);
    let page = alice.read_team(0).await;
    assert_eq!((page.entries.len(), page.more), (PAGE / ENTRY, true));
    assert_eq!(loaded(&s) - before, PAGE, "the team's page");

    let before = loaded(&s);
    let page = alice.read_team(large - 1).await;
    assert_eq!((page.entries.len(), page.more), (1, true));
    assert_eq!(loaded(&s) - before, 3 * PAGE, "the one that goes out alone");

    // Read to its end page after page, a stream is loaded once.
    let before = loaded(&s);
    let (mut since, mut read) = (0, 0);
    loop {
        let page = alice.read_project(&project, since).await;
        read += bytes(&page.entries);
        since = page.entries.last().unwrap().seq;
        if !page.more {
            break;
        }
    }
    assert_eq!((since, read), (40, 40 * ENTRY));
    assert_eq!(loaded(&s) - before, read);
    // Nothing follows: nothing loaded, whatever the number asked.
    let before = loaded(&s);
    for since in [40, u64::MAX] {
        let page = alice.read_project(&project, since).await;
        assert_eq!((page.entries.len(), page.more), (0, false));
    }
    assert_eq!(loaded(&s), before);
    s.finish().await;
}

async fn the_entries_of_an_epoch_s_conflict_load_a_page_at_most(b: Backend) {
    let s = small_pages(&b).await;
    let alice = s.new_team().await;
    let project = random::<16>();
    let commit = |stream: String| {
        let alice = alice.clone();
        async move {
            let ask = AppendRequest {
                own: false,
                lease: None,
                fence: None,
                kind: Kind::Commit,
                epoch: Some(0),
                payload: vec![1; ENTRY],
            };
            alice.client.post::<_, Appended>(&stream, &ask).await
        }
    };
    let team = "/v2/teams/:t/stream".to_string();
    let of_project = format!("/v2/teams/:t/projects/{}/stream", hex::encode(project));
    commit(team.clone()).await.ok();
    commit(of_project.clone()).await.ok();
    for _ in 0..40 {
        alice.message(&[7; ENTRY]).await;
        alice.append_project(&project, &[7; ENTRY]).await.ok();
    }
    for stream in [team, of_project] {
        let before = loaded(&s);
        let (status, problem) = commit(stream.clone()).await.refused();
        assert_eq!(
            (status, problem.error.as_str()),
            (StatusCode::CONFLICT, "epoch_taken")
        );
        let detail: EpochTaken = problem.detail.unwrap().deserialized().unwrap();
        assert_eq!(detail.preceding.len(), PAGE / ENTRY);
        assert_eq!(detail.preceding[0].kind, Kind::Commit);
        assert_eq!(loaded(&s) - before, PAGE, "{stream}");
    }
    s.finish().await;
}

async fn one_entry_read_by_its_number_loads_itself_alone(b: Backend) {
    let s = small_pages(&b).await;
    let alice = s.new_team().await;
    for _ in 0..3 {
        alice.message(&[7; ENTRY]).await;
    }
    let team = alice.client.team.clone().unwrap();
    let team: [u8; 16] = hex::decode(team).unwrap().try_into().unwrap();
    let one = Page {
        entries: 1,
        bytes: usize::MAX,
    };
    let before = loaded(&s);
    let (entries, more) = s
        .server
        .app()
        .store
        .read(team, Stream::Team, 1, one)
        .await
        .unwrap();
    assert_eq!((entries[0].seq, entries.len(), more), (2, 1, true));
    assert_eq!(loaded(&s) - before, ENTRY);
    let before = loaded(&s);
    let dropped = s
        .server
        .app()
        .store
        .drop_entry(team, Stream::Team, 2, "the operator".into(), now())
        .await
        .unwrap();
    assert_eq!(dropped.unwrap().size as usize, ENTRY);
    assert_eq!(loaded(&s) - before, ENTRY);
    s.finish().await;
}

async fn said(s: &TestServer, team: &str) -> Vec<Vec<u8>> {
    let (status, body) = s
        .client()
        .status(Method::GET, &format!("/v2/passages/{team}"), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    let given: Passages = ciborium::from_reader(&body[..]).unwrap();
    given.signed.into_iter().map(|b| b.into_vec()).collect()
}

/// The newest words, the newest last, and the bytes of these alone loaded: after ten words, and after entries of
/// before the bound, larger than any word and more of them than a reading from the start would ever pass.
async fn the_words_on_the_certificate_cost_the_same_whatever_the_stream(b: Backend) {
    let s = TestServer::start(&b).await;
    let alice = s.new_team().await;
    let team = alice.team_hex();
    let word = |n: u8| vec![n; 300];
    let of = |r: std::ops::Range<u8>| r.map(word).collect::<Vec<_>>();
    assert!(said(&s, &team).await.is_empty());
    for n in 0..10 {
        alice.append_project(&CERT_STREAM, &word(n)).await.ok();
    }
    let before = loaded(&s);
    assert_eq!(said(&s, &team).await, of(2..10));
    assert_eq!(loaded(&s) - before, PASSAGES * 300);

    // As a server of before kept them: written in the base itself.
    let quotas = Quotas {
        team_bytes: 1 << 30,
        commit_bytes: u64::MAX,
        devices: 10,
        projects: 100,
    };
    let page = Page {
        entries: 1,
        bytes: 1,
    };
    let id: [u8; 16] = hex::decode(&team).unwrap().try_into().unwrap();
    for _ in 0..70 {
        let entry = NewEntry {
            kind: Kind::Message,
            epoch: None,
            device: [1; 16],
            at: now(),
            payload: vec![7; 600 << 10],
            fence: None,
            lease: None,
            by_admin: true,
        };
        s.server
            .app()
            .store
            .append(id, Stream::Project(CERT_STREAM), entry, quotas, page)
            .await
            .unwrap();
    }
    for n in 10..13 {
        alice.append_project(&CERT_STREAM, &word(n)).await.ok();
    }
    // Those too large to be a word are not given, nor loaded.
    let before = loaded(&s);
    assert_eq!(said(&s, &team).await, of(10..13));
    assert_eq!(loaded(&s) - before, 3 * 300);
    for n in 13..20 {
        alice.append_project(&CERT_STREAM, &word(n)).await.ok();
    }
    let before = loaded(&s);
    assert_eq!(said(&s, &team).await, of(12..20));
    assert_eq!(loaded(&s) - before, PASSAGES * 300);
    s.finish().await;
}

/// What an administrator's device writes there is about 350 bytes (`escouade-team`, `tests/server.rs`, measures it).
async fn a_word_on_the_certificate_is_short(b: Backend) {
    let s = TestServer::start(&b).await;
    let alice = s.new_team().await;
    alice
        .append_project(&CERT_STREAM, &[1; MAX_PASSAGE])
        .await
        .ok();
    let (status, problem) = alice
        .append_project(&CERT_STREAM, &[1; MAX_PASSAGE + 1])
        .await
        .refused();
    assert_eq!(
        (status, problem.error.as_str()),
        (StatusCode::PAYLOAD_TOO_LARGE, "too_large")
    );
    assert_eq!(said(&s, &alice.team_hex()).await, [[1; MAX_PASSAGE]]);
    // The other streams keep their own bound.
    alice
        .append_project(&random(), &[1; MAX_PASSAGE + 1])
        .await
        .ok();
    s.finish().await;
}
