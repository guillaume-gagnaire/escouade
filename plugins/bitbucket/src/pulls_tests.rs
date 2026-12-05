//! What only the client itself shows: its pace, the budget it keeps, what it waits. The rest of its tests play its module
//! through the app: `src-tauri/src/forge/bitbucket_tests.rs`.

use super::*;
use crate::fake::FakeServer;
use serde_json::json;
use std::time::Duration;

const PR: &str = "/repositories/acme/demo/pullrequests";

fn fixture(name: &str) -> Value {
    let text = match name {
        "user" => include_str!("../../../tests/fixtures/forges/bitbucket/user.json"),
        "pullrequest" => include_str!("../../../tests/fixtures/forges/bitbucket/pullrequest.json"),
        "open" => include_str!("../../../tests/fixtures/forges/bitbucket/pullrequests-open.json"),
        "comments" => include_str!("../../../tests/fixtures/forges/bitbucket/comments.json"),
        "statuses" => include_str!("../../../tests/fixtures/forges/bitbucket/statuses.json"),
        "steps" => include_str!("../../../tests/fixtures/forges/bitbucket/steps.json"),
        "environments" => {
            include_str!("../../../tests/fixtures/forges/bitbucket/environments.json")
        }
        "deployments" => include_str!("../../../tests/fixtures/forges/bitbucket/deployments.json"),
        "branch" => include_str!("../../../tests/fixtures/forges/bitbucket/branch.json"),
        "error" => include_str!("../../../tests/fixtures/forges/bitbucket/error.json"),
        _ => panic!("no fixture {name}"),
    };
    serde_json::from_str(text).unwrap()
}
fn repo() -> RepoRef {
    RepoRef {
        namespace: "acme".into(),
        name: "demo".into(),
    }
}
/// The client itself, for what its process hides.
fn direct(server: &FakeServer) -> Bitbucket {
    Bitbucket::new(
        reqwest::Client::new(),
        server.url.clone(),
        "ada@atlas.dev".into(),
        "ATATT_test".into(),
    )
}
#[tokio::test]
async fn a_merge_that_goes_on_in_the_background_is_waited_for() {
    let server = FakeServer::start().await;
    let task = format!("{}{PR}/9/merge/task-status/t1", server.url);
    server.on_with(
        "POST",
        &format!("{PR}/9/merge"),
        202,
        Value::Null,
        &[("location", &task)],
    );
    server.on(
        "GET",
        &format!("{PR}/9/merge/task-status/t1"),
        200,
        json!({"task_status": "SUCCESS"}),
    );
    server.on_once(
        "GET",
        &format!("{PR}/9/merge/task-status/t1"),
        200,
        json!({"task_status": "PENDING"}),
        &[],
    );
    direct(&server)
        .with_poll(Duration::from_millis(5))
        .merge(&repo(), 9, MergeStrategy::Merge)
        .await
        .unwrap();
    let looks = server
        .requests()
        .iter()
        .filter(|r| r.method == "GET")
        .count();
    assert_eq!(looks, 2, "pending, then done");

    // A merge that failed in the background is an error.
    server.on(
        "GET",
        &format!("{PR}/9/merge/task-status/t1"),
        200,
        json!({"task_status": "ERROR"}),
    );
    let e = direct(&server)
        .with_poll(Duration::from_millis(5))
        .merge(&repo(), 9, MergeStrategy::Merge)
        .await
        .unwrap_err();
    assert!(format!("{e:#}").contains("ERROR"), "{e:#}");
}
// ---- The hour's limit ----

#[tokio::test]
async fn the_client_counts_the_hours_calls_and_says_how_many_are_left() {
    let server = FakeServer::start().await;
    server.on("GET", "/user", 200, fixture("user"));
    let bb = direct(&server);
    assert!(bb.rate_limit().is_none(), "nothing is known before a call");
    for _ in 0..3 {
        bb.me().await.unwrap();
    }
    let rl = bb.rate_limit().unwrap();
    assert_eq!((rl.limit, rl.remaining), (1000, 997));
    assert!(rl.reset > 0);
    assert_eq!(
        bb.waited(),
        Duration::ZERO,
        "far from the limit nothing waits"
    );
}
#[tokio::test]
async fn the_client_believes_the_limit_bitbucket_tells_and_slows_down_near_it() {
    let server = FakeServer::start().await;
    server.on_with(
        "GET",
        "/user",
        200,
        fixture("user"),
        &[
            ("x-ratelimit-limit", "50"),
            ("x-ratelimit-resource", "repository"),
        ],
    );
    let bb = direct(&server);
    bb.me().await.unwrap();
    assert_eq!(bb.rate_limit().map(|l| l.limit), Some(50));

    // « Near the limit »: a fifth is left at most, calls are spread over what remains of the hour: the wait is
    // the longest allowed.
    let server = FakeServer::start().await;
    server.on_with(
        "GET",
        "/user",
        200,
        fixture("user"),
        &[
            ("x-ratelimit-limit", "1000"),
            ("x-ratelimit-nearlimit", "true"),
        ],
    );
    let bb = direct(&server).with_pace(Pace {
        slow_below: 0.5,
        max_wait: Duration::from_millis(200),
    });
    bb.me().await.unwrap();
    assert!(bb.rate_limit().unwrap().remaining <= 200);
    let before = std::time::Instant::now();
    bb.me().await.unwrap();
    assert!(
        before.elapsed() >= Duration::from_millis(150),
        "{:?}",
        before.elapsed()
    );
    assert!(bb.waited() >= Duration::from_millis(150));
}
#[tokio::test]
async fn a_small_budget_slows_the_client_as_it_runs_out() {
    let server = FakeServer::start().await;
    server.on("GET", "/user", 200, fixture("user"));
    let bb = direct(&server).with_limit(10).with_pace(Pace {
        slow_below: 0.3,
        max_wait: Duration::from_millis(100),
    });
    for _ in 0..7 {
        bb.me().await.unwrap();
    }
    assert_eq!(
        bb.waited(),
        Duration::ZERO,
        "3 left of 10 is not below a third yet"
    );
    bb.me().await.unwrap();
    bb.me().await.unwrap();
    assert!(
        bb.waited() >= Duration::from_millis(100),
        "{:?}",
        bb.waited()
    );
    assert_eq!(bb.rate_limit().map(|l| l.remaining), Some(1));
}
#[tokio::test]
async fn a_refusal_for_the_limit_is_waited_out_then_asked_once_more() {
    let server = FakeServer::start().await;
    server.on("GET", "/user", 200, fixture("user"));
    server.on_once(
        "GET",
        "/user",
        429,
        json!({"type": "error", "error": {"message": "Rate limit exceeded"}}),
        &[("retry-after", "1")],
    );
    let bb = direct(&server).with_pace(Pace {
        slow_below: 0.1,
        max_wait: Duration::from_millis(80),
    });
    let id = bb.me().await.unwrap();
    assert_eq!(id.label, "@ada");
    assert_eq!(server.requests().len(), 2);
    assert!(
        bb.waited() >= Duration::from_millis(80),
        "{:?}",
        bb.waited()
    );
}
#[tokio::test]
async fn a_refusal_that_holds_is_said_and_the_hour_taken_as_spent() {
    let server = FakeServer::start().await;
    server.on(
        "GET",
        "/user",
        429,
        json!({"type": "error", "error": {"message": "Rate limit exceeded"}}),
    );
    let bb = direct(&server).with_pace(Pace {
        slow_below: 0.1,
        max_wait: Duration::from_millis(20),
    });
    let e = bb.me().await.unwrap_err();
    assert!(format!("{e:#}").contains("429"), "{e:#}");
    assert_eq!(server.requests().len(), 2, "one more try, no more");
    assert_eq!(bb.rate_limit().map(|l| l.remaining), Some(0));
}

#[test]
fn a_branch_that_says_nothing_has_every_strategy() {
    assert_eq!(merge_options_of(&json!({})).strategies.len(), 4);
}

// ---- A pull request read whole and written on (ESC-50), on a fake Bitbucket answering as its API 2.0 ----

/// The tip the user read, whole; Bitbucket gives its first twelve characters.
const TIP: &str = "a1b2c3d4e5f60718293a4b5c6d7e8f9012345678";
/// A commit before it.
const FIRST: &str = "0aa1bb2cc3dd4ee5ff60718293a4b5c6d7e8f901";

fn the_pull() -> Value {
    json!({
        "type": "pullrequest",
        "id": 22,
        "title": "Connexion par jeton",
        "description": "Le jeton **expire** après une heure.",
        "summary": { "type": "rendered", "raw": "Le jeton **expire** après une heure.", "markup": "markdown" },
        "state": "OPEN",
        "draft": false,
        "created_on": "2026-12-01T09:00:00.000000+00:00",
        "updated_on": "2026-12-01T09:30:00.000000+00:00",
        "comment_count": 5,
        "task_count": 0,
        "author": { "type": "user", "nickname": "bob", "display_name": "Bob Martin", "account_id": "557058:bob" },
        "source": {
            "branch": { "name": "feat/jeton" },
            "commit": { "type": "commit", "hash": "a1b2c3d4e5f6" },
            "repository": { "type": "repository", "full_name": "acme/demo", "name": "demo" }
        },
        "destination": {
            "branch": { "name": "main" },
            "commit": { "type": "commit", "hash": "0f9e8d7c6b5a" },
            "repository": { "type": "repository", "full_name": "acme/demo", "name": "demo" }
        },
        "participants": [],
        "links": { "html": { "href": "https://bitbucket.org/acme/demo/pull-requests/22" } }
    })
}

fn a_comment(id: u64, who: &str, raw: &str, on: &str) -> Value {
    json!({
        "type": "pullrequest_comment",
        "id": id,
        "content": { "type": "rendered", "raw": raw, "markup": "markdown", "html": format!("<p>{raw}</p>") },
        "user": { "type": "user", "nickname": who, "display_name": who },
        "created_on": on,
        "updated_on": on,
        "deleted": false,
        "pending": false,
        "links": { "html": { "href": format!("https://bitbucket.org/acme/demo/pull-requests/22/_/diff#comment-{id}") } }
    })
}

/// Its comments, as `GET comments` gives them: a thread on a line of the tip with a reply, one on a line removed and
/// resolved, one outdated, one of the conversation, one deleted and one still pending.
fn the_comments() -> Value {
    let mut on_tip = a_comment(
        301,
        "bob",
        "Pourquoi deux constantes ?",
        "2026-12-01T10:00:00.000000+00:00",
    );
    on_tip["inline"] = json!({ "path": "src/app.ts", "from": null, "to": 2 });
    let mut reply = a_comment(
        302,
        "ada",
        "Pour les tests.",
        "2026-12-01T10:05:00.000000+00:00",
    );
    reply["inline"] = json!({ "path": "src/app.ts", "from": null, "to": 2 });
    reply["parent"] = json!({ "id": 301 });
    reply["updated_on"] = json!("2026-12-01T11:00:00.000000+00:00");
    let mut answer_of_reply =
        a_comment(306, "bob", "D'accord.", "2026-12-01T10:06:00.000000+00:00");
    answer_of_reply["inline"] = json!({ "path": "src/app.ts", "from": null, "to": 2 });
    answer_of_reply["parent"] = json!({ "id": 302 });
    let mut removed = a_comment(
        303,
        "bob",
        "Pourquoi l'enlever ?",
        "2026-12-01T10:10:00.000000+00:00",
    );
    removed["inline"] = json!({ "path": "old.md", "from": 4, "to": null });
    removed["resolution"] = json!({
        "type": "comment_resolution",
        "user": { "nickname": "ada" },
        "created_on": "2026-12-01T12:00:00.000000+00:00"
    });
    let mut outdated = a_comment(304, "bob", "Le nom a.", "2026-12-01T09:40:00.000000+00:00");
    outdated["inline"] = json!({ "path": "src/app.ts", "from": null, "to": 1, "outdated": true });
    let conversation = a_comment(
        305,
        "bob",
        "Merci pour la PR !",
        "2026-12-01T09:50:00.000000+00:00",
    );
    let mut deleted = a_comment(307, "bob", "", "2026-12-01T13:00:00.000000+00:00");
    deleted["deleted"] = json!(true);
    deleted["inline"] = json!({ "path": "src/app.ts", "from": null, "to": 3 });
    let mut pending = a_comment(308, "ada", "Brouillon", "2026-12-01T13:10:00.000000+00:00");
    pending["pending"] = json!(true);
    json!({
        "pagelen": 100,
        "size": 8,
        "page": 1,
        "values": [on_tip, reply, removed, outdated, conversation, answer_of_reply, deleted, pending]
    })
}

fn route_pull(server: &FakeServer) {
    server.on("GET", &format!("{PR}/22"), 200, the_pull());
    server.on("GET", &format!("{PR}/22/comments"), 200, the_comments());
}

#[tokio::test]
async fn the_description_is_its_markdown_its_tip_and_its_comments_last_change() {
    let server = FakeServer::start().await;
    route_pull(&server);
    let d = direct(&server).description(&repo(), 22).await.unwrap();
    assert_eq!(d.body, "Le jeton **expire** après une heure.");
    assert_eq!(
        (d.head_sha.as_str(), d.base_sha.as_str()),
        ("a1b2c3d4e5f6", "0f9e8d7c6b5a")
    );
    // The last change of its comments (an edited reply), after the pull request's own.
    assert_eq!(
        d.updated,
        instant(&json!("2026-12-01T13:10:00.000000+00:00")).unwrap()
    );
}

#[tokio::test]
async fn the_commits_are_read_page_after_page_the_oldest_first() {
    let server = FakeServer::start().await;
    let commit = |hash: &str, message: &str, date: &str| {
        json!({
            "type": "commit",
            "hash": hash,
            "message": message,
            "date": date,
            "author": { "type": "author", "raw": "Bob Martin <bob@acme.dev>", "user": { "type": "user", "nickname": "bob", "display_name": "Bob Martin" } },
            "links": { "html": { "href": format!("https://bitbucket.org/acme/demo/commits/{hash}") } }
        })
    };
    let next = format!("{}{PR}/22/commits?pagelen=100&page=2", server.url);
    server.on(
        "GET",
        &format!("{PR}/22/commits"),
        200,
        json!({ "pagelen": 1, "values": [commit(TIP, "feat: les outils\n\nAvec un test.", "2026-12-01T09:20:00+00:00")], "next": next }),
    );
    let mut old = commit(FIRST, "feat: le jeton", "2026-12-01T09:10:00+00:00");
    // An author Bitbucket does not know: the name git keeps.
    old["author"] = json!({ "type": "author", "raw": "Grace Hopper <grace@navy.mil>" });
    server.on(
        "GET",
        &format!("{PR}/22/commits?pagelen=100&page=2"),
        200,
        json!({ "pagelen": 1, "values": [old] }),
    );
    let c = direct(&server).commits(&repo(), 22).await.unwrap();
    assert_eq!(
        c.iter()
            .map(|c| (c.sha.as_str(), c.author.as_str()))
            .collect::<Vec<_>>(),
        [(FIRST, "Grace Hopper"), (TIP, "bob")]
    );
    assert_eq!(c[1].message, "feat: les outils\n\nAvec un test.");
    assert_eq!(
        c[1].url.as_deref(),
        Some(format!("https://bitbucket.org/acme/demo/commits/{TIP}").as_str())
    );
    assert!(c[0].created > 0 && c[0].created < c[1].created);
    assert_eq!(server.requests().len(), 2);
}

#[tokio::test]
async fn the_files_are_its_diffstat_added_modified_removed_and_renamed() {
    let server = FakeServer::start().await;
    let file = |status: &str, old: Option<&str>, new: Option<&str>, added: u64, removed: u64| {
        json!({
            "type": "diffstat",
            "status": status,
            "lines_added": added,
            "lines_removed": removed,
            "old": old.map(|p| json!({ "path": p, "type": "commit_file", "escaped_path": p })),
            "new": new.map(|p| json!({ "path": p, "type": "commit_file", "escaped_path": p }))
        })
    };
    let next = format!("{}{PR}/22/diffstat?pagelen=100&page=2", server.url);
    server.on(
        "GET",
        &format!("{PR}/22/diffstat"),
        200,
        json!({ "pagelen": 2, "values": [
            file("added", None, Some("src/util.ts"), 1, 0),
            file("modified", Some("src/app.ts"), Some("src/app.ts"), 3, 1),
        ], "next": next }),
    );
    server.on(
        "GET",
        &format!("{PR}/22/diffstat?pagelen=100&page=2"),
        200,
        json!({ "pagelen": 2, "values": [
            file("removed", Some("old.md"), None, 0, 4),
            file("renamed", Some("src/login.ts"), Some("src/signin.ts"), 0, 0),
        ] }),
    );
    let f = direct(&server).files(&repo(), 22).await.unwrap();
    assert_eq!(
        f.iter()
            .map(|f| (f.path.as_str(), f.status, f.additions, f.deletions))
            .collect::<Vec<_>>(),
        [
            ("src/util.ts", FileStatus::Added, 1, 0),
            ("src/app.ts", FileStatus::Modified, 3, 1),
            ("old.md", FileStatus::Removed, 0, 4),
            ("src/signin.ts", FileStatus::Renamed, 0, 0),
        ]
    );
    assert_eq!(f[3].previous_path.as_deref(), Some("src/login.ts"));
    assert!(f[..3].iter().all(|f| f.previous_path.is_none()));
}

#[tokio::test]
async fn the_threads_have_their_lines_sides_answers_and_state_without_the_deleted() {
    let server = FakeServer::start().await;
    route_pull(&server);
    let t = direct(&server).threads(&repo(), 22).await.unwrap();
    assert_eq!(
        t.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(),
        ["301", "303", "304", "305"],
        "on lines first; the deleted one and the pending draft gone"
    );
    // On the tip's line 2, its reply and the reply's answer under it, in order.
    assert_eq!(
        (t[0].path.as_deref(), t[0].line, t[0].side),
        (Some("src/app.ts"), Some(2), DiffSide::Right)
    );
    assert_eq!(t[0].state, ThreadState::Open);
    assert_eq!(
        t[0].comments
            .iter()
            .map(|c| (c.id.as_str(), c.author.as_str(), c.body.as_str()))
            .collect::<Vec<_>>(),
        [
            ("301", "bob", "Pourquoi deux constantes ?"),
            ("302", "ada", "Pour les tests."),
            ("306", "bob", "D'accord.")
        ]
    );
    assert_eq!(t[0].comments[0].updated, 0, "not edited");
    assert!(
        t[0].comments[1].updated > t[0].comments[1].created,
        "edited"
    );
    // On the base's line 4 (removed), resolved.
    assert_eq!(
        (t[1].path.as_deref(), t[1].line, t[1].side),
        (Some("old.md"), Some(4), DiffSide::Left)
    );
    assert_eq!(t[1].state, ThreadState::Resolved);
    // Outdated: its line is the one it was written on.
    assert_eq!(
        (t[2].line, t[2].original_line, t[2].state),
        (None, Some(1), ThreadState::Outdated)
    );
    // The conversation's: no file, no line.
    assert_eq!(
        (t[3].path.clone(), t[3].line, t[3].state),
        (None, None, ThreadState::Open)
    );
    assert_eq!(t[3].comments[0].body, "Merci pour la PR !");
}

#[tokio::test]
async fn a_comment_on_a_line_goes_on_its_side_and_a_range_on_its_last_line() {
    let server = FakeServer::start().await;
    route_pull(&server);
    server.on(
        "POST",
        &format!("{PR}/22/comments"),
        201,
        json!({ "id": 400 }),
    );
    let bb = direct(&server);
    bb.line_comment(
        &repo(),
        22,
        &LineComment {
            path: "src/token.ts".into(),
            line: 14,
            start_line: Some(12),
            side: DiffSide::Right,
            commit: TIP.into(),
            body: "Et si le jeton expire ?".into(),
        },
    )
    .await
    .unwrap();
    // On a line removed: the base's side; and on the tip now (no commit said).
    bb.line_comment(
        &repo(),
        22,
        &LineComment {
            path: "old.md".into(),
            line: 4,
            side: DiffSide::Left,
            body: "Pourquoi l'enlever ?".into(),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let w = server.writes();
    assert_eq!(w.len(), 2);
    assert_eq!(
        w[0].json(),
        json!({
            "content": { "raw": "(lignes 12 à 14) Et si le jeton expire ?" },
            "inline": { "path": "src/token.ts", "to": 14 }
        })
    );
    assert_eq!(
        w[1].json(),
        json!({ "content": { "raw": "Pourquoi l'enlever ?" }, "inline": { "path": "old.md", "from": 4 } })
    );
}

#[tokio::test]
async fn a_line_read_on_a_former_tip_is_said_and_not_posted_elsewhere() {
    let server = FakeServer::start().await;
    route_pull(&server);
    server.on(
        "POST",
        &format!("{PR}/22/comments"),
        201,
        json!({ "id": 400 }),
    );
    let e = direct(&server)
        .line_comment(
            &repo(),
            22,
            &LineComment {
                path: "src/app.ts".into(),
                line: 3,
                commit: FIRST.into(),
                body: "Ici.".into(),
                ..Default::default()
            },
        )
        .await
        .unwrap_err();
    let h = e.downcast_ref::<HttpError>().expect("an HTTP error");
    assert_eq!(h.status, 422, "{}", h.message);
    assert!(
        h.message.contains("la ligne ne se place pas"),
        "{}",
        h.message
    );
    assert!(
        h.message
            .contains("sa tête est a1b2c3d4e5f6, tu as lu 0aa1bb2cc3dd"),
        "{}",
        h.message
    );
    assert!(server.writes().is_empty(), "nothing posted anywhere");
}

#[tokio::test]
async fn a_thread_is_resolved_and_opened_again_by_its_first_comment() {
    let server = FakeServer::start().await;
    let at = format!("{PR}/22/comments/303/resolve");
    server.on(
        "POST",
        &at,
        200,
        json!({ "type": "comment_resolution", "user": { "nickname": "ada" }, "created_on": "2026-12-01T12:00:00+00:00" }),
    );
    server.on("DELETE", &at, 204, Value::Null);
    let bb = direct(&server);
    bb.resolve(&repo(), 22, "303").await.unwrap();
    bb.unresolve(&repo(), 22, "303").await.unwrap();
    let w: Vec<(String, String)> = server
        .writes()
        .iter()
        .map(|r| (r.method.clone(), r.path().to_string()))
        .collect();
    assert_eq!(
        w,
        [("POST".to_string(), at.clone()), ("DELETE".to_string(), at)]
    );
    // Nothing but a comment's number goes in its route.
    assert!(bb.unresolve(&repo(), 22, "../1").await.is_err());
    assert_eq!(server.writes().len(), 2);
}

fn the_review() -> ReviewDraft {
    ReviewDraft {
        state: ReviewState::ChangesRequested,
        body: "Deux points avant de fusionner.".into(),
        lines: vec![
            ReviewLine {
                path: "src/login.ts".into(),
                line: 12,
                body: "Renomme.".into(),
                ..Default::default()
            },
            ReviewLine {
                path: "src/token.ts".into(),
                line: 7,
                start_line: Some(5),
                side: DiffSide::Left,
                body: "Un test ici.".into(),
            },
        ],
        commit: TIP.into(),
    }
}

#[tokio::test]
async fn a_review_posts_its_text_its_remarks_on_their_lines_then_its_verdict() {
    let server = FakeServer::start().await;
    route_pull(&server);
    server.on(
        "POST",
        &format!("{PR}/22/comments"),
        201,
        json!({ "id": 400 }),
    );
    for verdict in ["approve", "request-changes"] {
        server.on(
            "POST",
            &format!("{PR}/22/{verdict}"),
            200,
            json!({ "approved": false }),
        );
    }
    let bb = direct(&server);
    bb.review(&repo(), 22, &the_review()).await.unwrap();
    let w = server.writes();
    assert_eq!(
        w.iter().map(|r| r.path().to_string()).collect::<Vec<_>>(),
        [
            format!("{PR}/22/comments"),
            format!("{PR}/22/comments"),
            format!("{PR}/22/comments"),
            format!("{PR}/22/request-changes"),
        ]
    );
    assert_eq!(
        w[0].json(),
        json!({ "content": { "raw": "Deux points avant de fusionner." } })
    );
    assert_eq!(
        w[1].json(),
        json!({ "content": { "raw": "Renomme." }, "inline": { "path": "src/login.ts", "to": 12 } })
    );
    assert_eq!(
        w[2].json(),
        json!({ "content": { "raw": "(lignes 5 à 7) Un test ici." }, "inline": { "path": "src/token.ts", "from": 7 } })
    );

    // Approved: the same, then `approve`; a comment alone gives no verdict.
    let mut approved = the_review();
    approved.state = ReviewState::Approved;
    bb.review(&repo(), 22, &approved).await.unwrap();
    assert_eq!(
        server.writes().last().unwrap().path(),
        format!("{PR}/22/approve")
    );
    let before = server.writes().len();
    let mut commented = the_review();
    commented.state = ReviewState::Commented;
    bb.review(&repo(), 22, &commented).await.unwrap();
    assert_eq!(server.writes().len() - before, 3);
    assert!(server.writes()[before..]
        .iter()
        .all(|r| r.path().ends_with("/comments")));
}

#[tokio::test]
async fn a_review_that_fails_on_its_way_says_what_went() {
    let server = FakeServer::start().await;
    route_pull(&server);
    server.on(
        "POST",
        &format!("{PR}/22/comments"),
        403,
        json!({ "type": "error", "error": { "message": "You do not have permission to comment." } }),
    );
    for id in [401, 400] {
        server.on_once(
            "POST",
            &format!("{PR}/22/comments"),
            201,
            json!({ "id": id }),
            &[],
        );
    }
    let e = direct(&server)
        .review(&repo(), 22, &the_review())
        .await
        .unwrap_err();
    let h = e
        .downcast_ref::<HttpError>()
        .expect("Bitbucket's error kept");
    assert_eq!(h.status, 403);
    assert!(h.message.contains("permission to comment"), "{}", h.message);
    assert!(
        h.message
            .contains("Déjà parti sur la PR : le texte, `src/login.ts:12`."),
        "{}",
        h.message
    );
    assert_eq!(server.writes().len(), 3, "no verdict after the failure");

    // Its verdict refused after its comments: they are said gone.
    let server = FakeServer::start().await;
    route_pull(&server);
    server.on(
        "POST",
        &format!("{PR}/22/comments"),
        201,
        json!({ "id": 400 }),
    );
    server.on(
        "POST",
        &format!("{PR}/22/request-changes"),
        400,
        json!({ "type": "error", "error": { "message": "You can't request changes on your own pull request." } }),
    );
    let e = direct(&server)
        .review(&repo(), 22, &the_review())
        .await
        .unwrap_err();
    let h = e
        .downcast_ref::<HttpError>()
        .expect("Bitbucket's error kept");
    assert_eq!(h.status, 400);
    assert!(
        h.message
            .contains("Déjà parti sur la PR : le texte, `src/login.ts:12`, `src/token.ts:5-7`."),
        "{}",
        h.message
    );

    // Its lines read on a former tip: nothing goes.
    let server = FakeServer::start().await;
    route_pull(&server);
    server.on(
        "POST",
        &format!("{PR}/22/comments"),
        201,
        json!({ "id": 400 }),
    );
    let mut stale = the_review();
    stale.commit = FIRST.into();
    let e = direct(&server)
        .review(&repo(), 22, &stale)
        .await
        .unwrap_err();
    assert_eq!(e.downcast_ref::<HttpError>().map(|h| h.status), Some(422));
    assert!(server.writes().is_empty());
}
