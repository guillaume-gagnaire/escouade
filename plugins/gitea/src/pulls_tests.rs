//! A fake Gitea for the pull request read whole and its writes (ESC-51): answers of the form of the API `/api/v1` (its
//! swagger documents, Gitea's and Forgejo's), a pull request's description, its commits on two pages, its files, its
//! reviews and their comments on lines (the tip's side, the base's, an answer, a thread resolved), a comment on a line on
//! the commit read, a line read on a former commit, a thread opened again and a review with its text, two remarks and its
//! verdict. The rest of its tests play its module through the app: `crates/escouade-forge/src/forge/gitea_tests.rs`.

use super::*;
use crate::fake::FakeServer;
use serde_json::json;

/// The tip of the pull request 7 of the fixtures.
const SHA: &str = "3f2a9c1d5e7b84a6f0c2d9e8b7a6543210fedcba";
const GITEA: &str = "1.26.0";
const FORGEJO: &str = "16.0.0-dev-798-568c49e1+gitea-1.22.0";
const PULL: &str = "/repos/ada/notes/pulls/7";

fn fixture(name: &str) -> Value {
    let text = match name {
        "pull" => include_str!("../../../tests/fixtures/forges/gitea/pull.json"),
        "issue-comments" => {
            include_str!("../../../tests/fixtures/forges/gitea/issue-comments.json")
        }
        _ => panic!("no fixture {name}"),
    };
    serde_json::from_str(text).unwrap()
}

fn repo() -> RepoRef {
    RepoRef {
        namespace: "ada".into(),
        name: "notes".into(),
    }
}

/// A user as Gitea tells one.
fn user(login: &str, id: u64) -> Value {
    json!({
        "id": id, "login": login, "login_name": "", "full_name": login,
        "email": format!("{login}@noreply.codeberg.org"),
        "avatar_url": format!("https://codeberg.org/avatars/{id}"),
        "html_url": format!("https://codeberg.org/{login}"),
        "is_admin": false, "created": "2024-01-02T10:00:00Z",
    })
}

/// An instance of `version` that holds the pull request 7 of the fixtures.
async fn instance(version: &str) -> FakeServer {
    let server = FakeServer::start().await;
    server.on("GET", "/version", 200, json!({ "version": version }));
    server.on("GET", PULL, 200, fixture("pull"));
    server
}

fn gitea(server: &FakeServer) -> Gitea {
    Gitea::new(reqwest::Client::new(), server.url.clone(), "tok".into())
}

fn requests_to(server: &FakeServer, path: &str) -> usize {
    server
        .requests()
        .iter()
        .filter(|r| r.path() == path)
        .count()
}

/// The message of `e`, which says `fr` or `en` (the interface's language).
fn says(e: &anyhow::Error, fr: &str, en: &str) -> bool {
    let m = format!("{e:#}");
    m.contains(fr) || m.contains(en)
}

fn status(e: &anyhow::Error) -> Option<u16> {
    e.downcast_ref::<HttpError>().map(|h| h.status)
}

/// A commit of `GET /pulls/<n>/commits` (Gitea's `Commit`): the `n`th of the branch, by `ada` (a login) or by a name git
/// keeps alone.
fn commit(n: u32, login: bool) -> Value {
    let sha = format!("{n:040x}");
    json!({
        "url": format!("https://codeberg.org/api/v1/repos/ada/notes/git/commits/{sha}"),
        "sha": sha,
        "created": format!("2026-10-{:02}T09:00:00Z", 1 + n % 28),
        "html_url": format!("https://codeberg.org/ada/notes/commit/{sha}"),
        "commit": {
            "url": format!("https://codeberg.org/api/v1/repos/ada/notes/git/commits/{sha}"),
            "author": { "name": "Ada Lovelace", "email": "ada@example.org", "date": format!("2026-10-{:02}T09:00:00Z", 1 + n % 28) },
            "committer": { "name": "Ada Lovelace", "email": "ada@example.org", "date": "2026-10-30T09:00:00Z" },
            "message": format!("Step {n}\n\nWhy it is so."),
            "tree": { "url": "https://codeberg.org/api/v1/repos/ada/notes/git/trees/0", "sha": "0" },
            "verification": null,
        },
        "author": if login { user("ada", 2) } else { Value::Null },
        "committer": user("ada", 2),
        "parents": [{ "url": "", "sha": format!("{:040x}", n.saturating_sub(1)) }],
        "files": null,
        "stats": null,
    })
}

#[tokio::test]
async fn the_description_is_read_with_its_commits_labels_and_counts() {
    let server = instance(GITEA).await;
    let d = gitea(&server).description(&repo(), 7).await.unwrap();
    assert_eq!(d.body, "Adds the search page.\n\nCloses #3");
    assert_eq!(d.head_sha, SHA);
    assert_eq!(d.base_sha, "0a1b2c3d4e5f60718293a4b5c6d7e8f901234567");
    assert_eq!(d.labels, ["agent"]);
    assert_eq!((d.additions, d.deletions, d.changed_files), (120, 4, 3));
    assert!(d.updated > 0);
}

#[tokio::test]
async fn the_commits_are_read_on_two_pages_the_oldest_first() {
    let server = instance(GITEA).await;
    let at = format!("{PULL}/commits?verification=false&files=false");
    // Gitea lists them as `git log`, the newest first: 52 to 3 on the first page, then 2 and 1.
    let first: Vec<Value> = (3..=52).rev().map(|n| commit(n, true)).collect();
    server.on_with(
        "GET",
        &format!("{at}&page=1&limit=50"),
        200,
        json!(first),
        &[("X-HasMore", "true"), ("X-Total-Count", "52")],
    );
    server.on_with(
        "GET",
        &format!("{at}&page=2&limit=50"),
        200,
        json!([commit(2, false), commit(1, true)]),
        &[("X-HasMore", "false"), ("X-Total-Count", "52")],
    );
    let commits = gitea(&server).commits(&repo(), 7).await.unwrap();
    assert_eq!(commits.len(), 52);
    assert_eq!(commits[0].sha, format!("{:040x}", 1));
    assert_eq!(commits[51].sha, format!("{:040x}", 52));
    assert_eq!(commits[0].message, "Step 1\n\nWhy it is so.");
    assert_eq!(commits[0].author, "ada");
    // No account on the instance: the name git keeps.
    assert_eq!(commits[1].author, "Ada Lovelace");
    assert_eq!(
        commits[0].url.as_deref(),
        Some(format!("https://codeberg.org/ada/notes/commit/{:040x}", 1).as_str())
    );
    assert!(commits[0].created > 0);
    assert_eq!(requests_to(&server, &format!("{PULL}/commits")), 2);
}

#[tokio::test]
async fn a_page_says_whether_another_follows_by_its_headers_else_by_its_size() {
    let headers = |pairs: &[(&'static str, &'static str)]| {
        let mut h = reqwest::header::HeaderMap::new();
        for (k, v) in pairs {
            h.insert(*k, v.parse().unwrap());
        }
        h
    };
    // An instance whose pages are smaller than asked (`MAX_RESPONSE_ITEMS` 30) still says it has more.
    assert!(has_more(&headers(&[("x-hasmore", "true")]), 30));
    assert!(!has_more(&headers(&[("x-hasmore", "false")]), 50));
    assert!(has_more(
        &headers(&[("link", "<https://x/api/v1/a?page=2>; rel=\"next\"")]),
        30
    ));
    assert!(!has_more(
        &headers(&[("link", "<https://x/api/v1/a?page=1>; rel=\"first\"")]),
        50
    ));
    assert!(has_more(&headers(&[]), 50) && !has_more(&headers(&[]), 49));
}

#[tokio::test]
async fn the_files_are_read_added_modified_removed_renamed_and_copied() {
    let server = instance(GITEA).await;
    let file = |name: &str, status: &str, before: &str, add: u64, del: u64| {
        json!({
            "filename": name, "previous_filename": before, "status": status,
            "additions": add, "deletions": del, "changes": add + del,
            "html_url": format!("https://codeberg.org/ada/notes/src/commit/{SHA}/{name}"),
            "contents_url": "", "raw_url": "",
        })
    };
    server.on_with(
        "GET",
        &format!("{PULL}/files?page=1&limit=50"),
        200,
        json!([
            file("src/search.rs", "added", "", 80, 0),
            file("src/main.rs", "changed", "", 30, 4),
            file("src/old.rs", "deleted", "", 0, 12),
            file("docs/find.md", "renamed", "docs/search.md", 2, 1),
            file("src/copy.rs", "copied", "", 0, 0),
        ]),
        &[("X-HasMore", "false")],
    );
    let files = gitea(&server).files(&repo(), 7).await.unwrap();
    assert_eq!(
        files
            .iter()
            .map(|f| (f.path.as_str(), f.status, f.previous_path.as_deref()))
            .collect::<Vec<_>>(),
        [
            ("src/search.rs", FileStatus::Added, None),
            ("src/main.rs", FileStatus::Modified, None),
            ("src/old.rs", FileStatus::Removed, None),
            ("docs/find.md", FileStatus::Renamed, Some("docs/search.md")),
            ("src/copy.rs", FileStatus::Copied, None),
        ]
    );
    assert_eq!((files[1].additions, files[1].deletions), (30, 4));
}

#[tokio::test]
async fn an_instance_too_old_for_the_lists_says_it_cannot_without_a_call() {
    let server = instance("1.16.9").await;
    let g = gitea(&server);
    for e in [
        g.commits(&repo(), 7).await.unwrap_err(),
        g.files(&repo(), 7).await.unwrap_err(),
    ] {
        assert!(e.downcast_ref::<Unsupported>().is_some(), "{e:#}");
    }
    assert_eq!(server.requests().len(), 1, "the version alone");
}

/// A review as `GET /pulls/<n>/reviews` gives it.
fn review(id: u64, login: &str, state: &str, comments: u64) -> Value {
    json!({
        "id": id, "user": user(login, id), "team": null, "state": state, "body": "",
        "commit_id": SHA, "stale": false, "official": true, "dismissed": false,
        "comments_count": comments, "submitted_at": "2026-10-31T10:00:00Z",
        "updated_at": "2026-10-31T10:00:00Z",
        "html_url": format!("https://codeberg.org/ada/notes/pulls/7#issuecomment-{id}"),
        "pull_request_url": "https://codeberg.org/ada/notes/pulls/7",
    })
}

/// A comment of `GET /reviews/<id>/comments` (Gitea's `PullReviewComment`): `position` its new line, `original_position`
/// its old one, `resolver` who resolved its conversation.
fn line_comment(
    id: u64,
    review: u64,
    at: &str,
    position: u64,
    original: u64,
    resolver: bool,
) -> Value {
    json!({
        "id": id, "body": format!("comment {id}"), "user": user("linus", 4),
        "resolver": if resolver { user("ada", 2) } else { Value::Null },
        "pull_request_review_id": review, "path": "src/search.rs",
        "commit_id": SHA, "original_commit_id": SHA,
        "diff_hunk": "@@ -7,6 +7,8 @@ fn search()",
        "position": position, "original_position": original,
        "html_url": format!("https://codeberg.org/ada/notes/pulls/7#issuecomment-{id}"),
        "pull_request_url": "https://codeberg.org/ada/notes/pulls/7",
        "created_at": at, "updated_at": at,
    })
}

#[tokio::test]
async fn the_threads_are_the_conversations_on_lines_their_sides_answers_and_states_then_the_talk() {
    let server = instance(GITEA).await;
    server.on(
        "GET",
        &format!("{PULL}/reviews"),
        200,
        json!([
            review(11, "grace", "APPROVED", 0),
            review(12, "linus", "REQUEST_CHANGES", 3),
            review(14, "mallory", "PENDING", 1),
            review(15, "ada", "COMMENT", 1),
        ]),
    );
    server.on(
        "GET",
        &format!("{PULL}/reviews/12/comments"),
        200,
        json!([
            line_comment(201, 12, "2026-10-31T10:00:00Z", 14, 0, false),
            line_comment(202, 12, "2026-10-31T10:01:00Z", 20, 0, true),
            // A line removed: on the base's side.
            line_comment(203, 12, "2026-10-31T10:02:00Z", 0, 9, false),
        ]),
    );
    // An answer: a review of its own, on the same line.
    let mut answer = line_comment(204, 15, "2026-10-31T11:00:00Z", 14, 0, false);
    answer["user"] = user("ada", 2);
    answer["body"] = json!("Fixed in 3f2a9c1.");
    server.on(
        "GET",
        &format!("{PULL}/reviews/15/comments"),
        200,
        json!([answer]),
    );
    server.on(
        "GET",
        "/repos/ada/notes/issues/7/comments",
        200,
        fixture("issue-comments"),
    );
    let threads = gitea(&server).threads(&repo(), 7).await.unwrap();
    assert_eq!(threads.len(), 4);

    let first = &threads[0];
    assert_eq!(first.id, "201");
    assert_eq!(first.path.as_deref(), Some("src/search.rs"));
    assert_eq!((first.line, first.side), (Some(14), DiffSide::Right));
    assert_eq!(first.state, ThreadState::Open);
    assert_eq!(
        first
            .comments
            .iter()
            .map(|c| (c.id.as_str(), c.author.as_str()))
            .collect::<Vec<_>>(),
        [("201", "linus"), ("204", "ada")]
    );
    assert_eq!(first.comments[1].body, "Fixed in 3f2a9c1.");
    assert_eq!(
        first.excerpt.as_deref(),
        Some("@@ -7,6 +7,8 @@ fn search()")
    );

    assert_eq!((threads[1].id.as_str(), threads[1].line), ("202", Some(20)));
    assert_eq!(threads[1].state, ThreadState::Resolved);

    assert_eq!(threads[2].id, "203");
    assert_eq!(
        (threads[2].line, threads[2].side),
        (Some(9), DiffSide::Left)
    );

    // The conversation under the description: no file, no line.
    let talk = &threads[3];
    assert_eq!((talk.path.clone(), talk.line), (None, None));
    assert_eq!(talk.comments[0].body, "Rebased on main.");

    // A review without comments, or pending (its author's alone), is not asked.
    assert_eq!(
        requests_to(&server, &format!("{PULL}/reviews/11/comments")),
        0
    );
    assert_eq!(
        requests_to(&server, &format!("{PULL}/reviews/14/comments")),
        0
    );
}

#[tokio::test]
async fn a_line_is_commented_by_a_review_on_the_commit_read_on_its_side() {
    let server = instance(GITEA).await;
    server.on(
        "POST",
        &format!("{PULL}/reviews"),
        200,
        review(16, "ada", "COMMENT", 1),
    );
    let g = gitea(&server);
    let comment = LineComment {
        path: "src/search.rs".into(),
        line: 14,
        start_line: Some(12),
        side: DiffSide::Right,
        commit: SHA.into(),
        body: "Why a loop?".into(),
    };
    g.line_comment(&repo(), 7, &comment).await.unwrap();
    // A line removed, and a comment whose commit is not said: the tip's.
    let removed = LineComment {
        side: DiffSide::Left,
        line: 9,
        start_line: None,
        commit: String::new(),
        ..comment
    };
    g.line_comment(&repo(), 7, &removed).await.unwrap();
    let w = server.writes();
    assert_eq!(w.len(), 2);
    assert_eq!(w[0].path(), format!("{PULL}/reviews"));
    // Gitea comments one line: a range goes on its last.
    assert_eq!(
        w[0].json(),
        json!({
            "event": "COMMENT", "body": "", "commit_id": SHA,
            "comments": [{ "path": "src/search.rs", "body": "Why a loop?", "new_position": 14 }],
        })
    );
    assert_eq!(
        w[1].json()["comments"][0],
        json!({ "path": "src/search.rs", "body": "Why a loop?", "old_position": 9 })
    );
    assert_eq!(w[1].json()["commit_id"], SHA);
}

#[tokio::test]
async fn a_line_read_on_a_former_commit_is_said_and_nothing_is_posted() {
    let server = instance(GITEA).await;
    let g = gitea(&server);
    let e = g
        .line_comment(
            &repo(),
            7,
            &LineComment {
                path: "src/search.rs".into(),
                line: 14,
                commit: "b60280bc6e62e2f880f1b63c1e24987664d3bda3".into(),
                body: "Why?".into(),
                ..Default::default()
            },
        )
        .await
        .unwrap_err();
    assert_eq!(status(&e), Some(422));
    assert!(says(&e, "ne se place pas", "can’t be placed"), "{e:#}");
    assert!(
        says(&e, "3f2a9c1", "3f2a9c1") && says(&e, "b60280b", "b60280b"),
        "{e:#}"
    );
    assert!(server.writes().is_empty(), "nothing posted elsewhere");

    // An abridged id of the tip is the tip.
    server.on("POST", &format!("{PULL}/reviews"), 200, json!({ "id": 17 }));
    g.line_comment(
        &repo(),
        7,
        &LineComment {
            path: "src/search.rs".into(),
            line: 14,
            commit: "3f2a9c1d".into(),
            body: "Why?".into(),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(server.writes()[0].json()["commit_id"], SHA);
}

#[tokio::test]
async fn a_thread_is_opened_again_on_gitea_1_26_and_refused_with_the_versions_elsewhere() {
    let server = instance(GITEA).await;
    server.on(
        "POST",
        "/repos/ada/notes/pulls/comments/201/unresolve",
        204,
        Value::Null,
    );
    gitea(&server).unresolve(&repo(), 7, "201").await.unwrap();
    let w = server.writes();
    assert_eq!(w.len(), 1);
    assert_eq!(w[0].path(), "/repos/ada/notes/pulls/comments/201/unresolve");

    for (version, it) in [(FORGEJO, "Forgejo 16.0"), ("1.25.2", "Gitea 1.25")] {
        let server = instance(version).await;
        let g = gitea(&server);
        let e = g.unresolve(&repo(), 7, "201").await.unwrap_err();
        assert!(e.downcast_ref::<Refused>().is_some(), "{version}: {e:#}");
        assert!(
            says(&e, it, it) && says(&e, "Gitea 1.26", "Gitea 1.26"),
            "{e:#}"
        );
        let e = g.resolve(&repo(), 7, "201").await.unwrap_err();
        assert!(says(&e, "Gitea 1.26", "Gitea 1.26"), "{e:#}");
        assert!(server.writes().is_empty());
    }
    // To answer came with Gitea 1.27.
    let server = instance(GITEA).await;
    let e = gitea(&server)
        .reply(&repo(), 7, "201", "Fixed")
        .await
        .unwrap_err();
    assert!(says(&e, "Gitea 1.27", "Gitea 1.27"), "{e:#}");
    assert!(server.writes().is_empty());
}

fn draft() -> ReviewDraft {
    ReviewDraft {
        state: ReviewState::ChangesRequested,
        body: "Two things before it goes in.".into(),
        lines: vec![
            ReviewLine {
                path: "src/search.rs".into(),
                line: 16,
                start_line: Some(14),
                body: "Off by one.".into(),
                ..Default::default()
            },
            ReviewLine {
                path: "src/old.rs".into(),
                line: 9,
                side: DiffSide::Left,
                body: "Why remove it?".into(),
                ..Default::default()
            },
        ],
        commit: SHA.into(),
    }
}

#[tokio::test]
async fn a_review_goes_in_one_call_with_its_text_its_remarks_on_their_lines_and_its_verdict() {
    let server = instance(GITEA).await;
    server.on(
        "POST",
        &format!("{PULL}/reviews"),
        200,
        review(18, "ada", "REQUEST_CHANGES", 2),
    );
    gitea(&server).review(&repo(), 7, &draft()).await.unwrap();
    let w = server.writes();
    assert_eq!(w.len(), 1, "one review of Gitea");
    assert_eq!(
        w[0].json(),
        json!({
            "event": "REQUEST_CHANGES",
            "body": "Two things before it goes in.",
            "commit_id": SHA,
            "comments": [
                { "path": "src/search.rs", "body": "Off by one.", "new_position": 16 },
                { "path": "src/old.rs", "body": "Why remove it?", "old_position": 9 },
            ],
        })
    );
    // Approving with a text alone asks nothing of the tip.
    let server = instance(GITEA).await;
    server.on(
        "POST",
        &format!("{PULL}/reviews"),
        200,
        review(19, "ada", "APPROVED", 0),
    );
    gitea(&server)
        .review(
            &repo(),
            7,
            &ReviewDraft {
                state: ReviewState::Approved,
                body: "LGTM".into(),
                lines: Vec::new(),
                commit: String::new(),
            },
        )
        .await
        .unwrap();
    assert_eq!(
        server.writes()[0].json(),
        json!({ "event": "APPROVED", "body": "LGTM", "comments": [] })
    );
    assert_eq!(requests_to(&server, PULL), 0);
}

#[tokio::test]
async fn a_review_refused_says_what_is_on_the_pull_request_after_it() {
    // Refused before anything is made (a token without the right): nothing went.
    let server = instance(GITEA).await;
    server.on(
        "POST",
        &format!("{PULL}/reviews"),
        403,
        json!({ "message": "token does not have required scope" }),
    );
    server.on(
        "GET",
        &format!("{PULL}/reviews"),
        200,
        json!([review(11, "grace", "APPROVED", 0)]),
    );
    server.on("GET", "/user", 200, user("ada", 2));
    let e = gitea(&server)
        .review(&repo(), 7, &draft())
        .await
        .unwrap_err();
    assert_eq!(status(&e), Some(403));
    assert!(says(&e, "Rien n'est parti", "Nothing went"), "{e:#}");

    // Refused once its comments were made (the pull request closed in between): Gitea keeps them in a pending review.
    let server = instance(GITEA).await;
    server.on(
        "POST",
        &format!("{PULL}/reviews"),
        422,
        json!({ "message": "cannot submit a review for a closed PR" }),
    );
    server.on(
        "GET",
        &format!("{PULL}/reviews"),
        200,
        json!([
            review(14, "mallory", "PENDING", 1),
            review(20, "ada", "PENDING", 2)
        ]),
    );
    server.on("GET", "/user", 200, user("ada", 2));
    let e = gitea(&server)
        .review(&repo(), 7, &draft())
        .await
        .unwrap_err();
    assert_eq!(status(&e), Some(422));
    assert!(
        says(&e, "a gardé 2 remarque(s)", "kept 2 remark(s)"),
        "{e:#}"
    );
    assert!(
        says(&e, "closed PR", "closed PR"),
        "Gitea's words kept: {e:#}"
    );

    // Read on a former commit: nothing is posted, and that is said.
    let server = instance(GITEA).await;
    let e = gitea(&server)
        .review(
            &repo(),
            7,
            &ReviewDraft {
                commit: "b60280bc6e62e2f880f1b63c1e24987664d3bda3".into(),
                ..draft()
            },
        )
        .await
        .unwrap_err();
    assert_eq!(status(&e), Some(422));
    assert!(says(&e, "ne se place pas", "can’t be placed"), "{e:#}");
    assert!(says(&e, "Rien n'est parti", "Nothing went"), "{e:#}");
    assert!(server.writes().is_empty());
}

/// The trial on a real instance, by hand: `GITEA_URL`, `GITEA_TOKEN`, `GITEA_REPO` (`owner/name`) and `GITEA_PR`.
/// Ignored: it reads a pull request of the user's.
#[tokio::test]
#[ignore]
async fn real_gitea() {
    let var = |k: &str| std::env::var(k).unwrap_or_else(|_| panic!("{k}"));
    let g = Gitea::new(
        reqwest::Client::new(),
        crate::api_base(&var("GITEA_URL")),
        var("GITEA_TOKEN"),
    );
    let (ns, name) = var("GITEA_REPO")
        .split_once('/')
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .unwrap();
    let repo = RepoRef {
        namespace: ns,
        name,
    };
    let n: u64 = var("GITEA_PR").parse().unwrap();
    println!("{:#?}", g.instance().await.unwrap());
    println!("{:#?}", g.description(&repo, n).await.unwrap());
    println!("{} commits", g.commits(&repo, n).await.unwrap().len());
    println!("{:#?}", g.files(&repo, n).await.unwrap());
    println!("{:#?}", g.threads(&repo, n).await.unwrap());
}
