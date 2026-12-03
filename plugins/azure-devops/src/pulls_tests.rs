//! What only the client itself shows: its pace, what it waits, what it reads of a policy, and the trial on a real organization
//! (ignored). The rest of its tests play its module through the app: `src-tauri/src/forge/azure_tests.rs`.

use super::*;
use crate::fake::FakeServer;
use serde_json::json;
use std::time::Duration;

fn connection_data() -> Value {
    serde_json::from_str(include_str!(
        "../../../tests/fixtures/forges/azure/connection-data.json"
    ))
    .unwrap()
}

fn requests_to(server: &FakeServer, path: &str) -> usize {
    server
        .requests()
        .iter()
        .filter(|r| r.path() == path)
        .count()
}
#[tokio::test]
async fn a_limit_is_waited_out_then_asked_once_more() {
    let server = FakeServer::start().await;
    server.on("GET", "/acme/_apis/connectionData", 200, connection_data());
    server.on_once(
        "GET",
        "/acme/_apis/connectionData",
        429,
        json!({"message": "Request was blocked due to exceeding usage of resource."}),
        &[("retry-after", "30")],
    );
    let azure = Azure::new(
        reqwest::Client::new(),
        "https://dev.azure.com/acme".into(),
        Some(server.url.clone()),
        "pat".into(),
    )
    .with_pace(Pace {
        slow_below: 0.1,
        max_wait: Duration::from_millis(300),
    });
    let before = std::time::Instant::now();
    assert_eq!(azure.me().await.unwrap().user, "ada@acme.dev");
    let elapsed = before.elapsed();
    assert!(elapsed >= Duration::from_millis(250), "waited: {elapsed:?}");
    assert!(azure.waited() >= Duration::from_millis(250));
    assert_eq!(requests_to(&server, "/acme/_apis/connectionData"), 2);

    // A limit that holds is said after that one more try.
    let server = FakeServer::start().await;
    server.on_with(
        "GET",
        "/acme/_apis/connectionData",
        503,
        json!({"message": "Service unavailable"}),
        &[("retry-after", "1")],
    );
    let azure = Azure::new(
        reqwest::Client::new(),
        "https://dev.azure.com/acme".into(),
        Some(server.url.clone()),
        "pat".into(),
    )
    .with_pace(Pace {
        slow_below: 0.1,
        max_wait: Duration::from_millis(50),
    });
    assert!(format!("{:#}", azure.me().await.unwrap_err()).contains("503"));
    assert_eq!(requests_to(&server, "/acme/_apis/connectionData"), 2);
}
#[test]
fn a_merge_policy_says_its_strategies_its_former_setting_too() {
    assert_eq!(
        allowed_by(&json!({"allowNoFastForward": true, "allowSquash": true})),
        [MergeStrategy::Merge, MergeStrategy::Squash]
    );
    assert_eq!(
        allowed_by(&json!({"useSquashMerge": true})),
        [MergeStrategy::Squash]
    );
    assert_eq!(
        allowed_by(&json!({"useSquashMerge": false})),
        [MergeStrategy::Merge]
    );
}
/// A pull request as the lists (and often the reads) of Azure tell it: its repository without
/// `webUrl`. Its link is made from the account's address, its project and its repository.
fn pull_without_web_url(number: u64, status: &str) -> Value {
    json!({
        "pullRequestId": number,
        "status": status,
        "title": "Connexion",
        "sourceRefName": "refs/heads/feat/login",
        "targetRefName": "refs/heads/main",
        "repository": {
            "id": "3411ebc1-d5aa-464f-9615-0b527bc66719",
            "name": "Mon dépôt",
            "url": "https://dev.azure.com/acme/7c3e4d55/_apis/git/repositories/3411ebc1",
            "project": { "id": "7c3e4d55", "name": "Projet Démo" }
        }
    })
}

#[tokio::test]
async fn a_pull_request_without_web_url_has_its_link_made_on_the_cloud_and_on_a_server() {
    for (account, org, web) in [
        (
            "https://dev.azure.com/acme",
            "acme",
            "https://dev.azure.com/acme/Projet%20D%C3%A9mo/_git/Mon%20d%C3%A9p%C3%B4t/pullrequest",
        ),
        (
            "https://tfs.exemple/collection",
            "collection",
            "https://tfs.exemple/collection/Projet%20D%C3%A9mo/_git/Mon%20d%C3%A9p%C3%B4t/pullrequest",
        ),
    ] {
        let server = FakeServer::start().await;
        let repo_api = format!("/{org}/Projet%20D%C3%A9mo/_apis/git/repositories/Mon%20d%C3%A9p%C3%B4t");
        server.on(
            "GET",
            &format!("{repo_api}/pullrequests"),
            200,
            json!({ "value": [pull_without_web_url(7, "completed")] }),
        );
        server.on(
            "GET",
            &format!("{repo_api}/pullRequests/8"),
            200,
            pull_without_web_url(8, "abandoned"),
        );
        let azure = Azure::new(
            reqwest::Client::new(),
            account.into(),
            Some(server.url.clone()),
            "pat".into(),
        );
        let repo = RepoRef {
            namespace: format!("{org}/Projet Démo"),
            name: "Mon dépôt".into(),
        };
        let listed = azure
            .pull_requests_of_branch(&repo, "feat/login")
            .await
            .unwrap();
        assert_eq!(listed[0].url, format!("{web}/7"), "{account}");
        let read = azure.pull_request(&repo, 8).await.unwrap();
        assert_eq!(read.url, format!("{web}/8"), "{account}");
    }
}

#[test]
fn a_pull_request_keeps_the_web_url_azure_gives() {
    let mut p = pull_without_web_url(9, "active");
    p["repository"]["webUrl"] =
        json!("https://acme.visualstudio.com/Projet%20D%C3%A9mo/_git/Mon%20d%C3%A9p%C3%B4t/");
    assert_eq!(
        pr_of(&p, "https://ignored").unwrap().url,
        "https://acme.visualstudio.com/Projet%20D%C3%A9mo/_git/Mon%20d%C3%A9p%C3%B4t/pullrequest/9"
    );
}
// ---- A real organization ----

/// Reads and writes on a real Azure DevOps project with a PAT of the user's (Code read and
/// write, Build read and execute), on a test repository whose branch `ESCOUADE_TEST_AZURE_BRANCH`
/// is pushed and has no pull request yet:
///
/// ```text
/// ESCOUADE_TEST_AZURE_URL=https://dev.azure.com/<org> ESCOUADE_TEST_AZURE_REPO=<org>/<projet>/<dépôt>
/// ESCOUADE_TEST_AZURE_PAT=<jeton> ESCOUADE_TEST_AZURE_BRANCH=<branche> [ESCOUADE_TEST_AZURE_BASE=main]
/// cargo test --lib real_azure_devops -- --ignored --nocapture
/// ```
///
/// It opens a draft pull request, reads it back (with its checks and threads), reads a failed build's log when
/// there is one, comments, publishes a review without a vote, answers, resolves and opens again, reads it whole
/// (ESC-39) and comments a line of its first file, then abandons the pull request. Nothing else is touched; without
/// its variables it does nothing.
#[tokio::test]
#[ignore = "talks to a real Azure DevOps organization"]
async fn real_azure_devops() {
    let (Ok(url), Ok(full), Ok(token), Ok(branch)) = (
        std::env::var("ESCOUADE_TEST_AZURE_URL"),
        std::env::var("ESCOUADE_TEST_AZURE_REPO"),
        std::env::var("ESCOUADE_TEST_AZURE_PAT"),
        std::env::var("ESCOUADE_TEST_AZURE_BRANCH"),
    ) else {
        return;
    };
    let base = std::env::var("ESCOUADE_TEST_AZURE_BASE").unwrap_or_else(|_| "main".into());
    let segments: Vec<&str> = full.split('/').collect();
    let [org, project, name] = segments[..] else {
        panic!("ESCOUADE_TEST_AZURE_REPO: <org>/<projet>/<dépôt>");
    };
    let repo = RepoRef {
        namespace: format!("{org}/{project}"),
        name: name.into(),
    };
    let url = url.trim_end_matches('/').to_string();
    let forge = Azure::new(reqwest::Client::new(), url, None, token);
    let me = forge.me().await.unwrap();
    println!("me: {me:?}");
    let pr = forge
        .create_pr(
            &repo,
            &PullRequestDraft {
                title: "Essai d'Escouade (ESC-241)".into(),
                body: "Ouverte et abandonnée par `real_azure_devops`.".into(),
                head: branch.clone(),
                base,
                draft: true,
                ..Default::default()
            },
        )
        .await
        .unwrap();
    println!("opened: {pr:?}");
    assert!(pr.draft);
    let read = forge.pull_request(&repo, pr.number).await.unwrap();
    println!("read: {read:#?}");
    let of_branch = forge.pull_requests_of_branch(&repo, &branch).await.unwrap();
    assert_eq!(of_branch[0].number, pr.number);
    let checks = forge.checks(&repo, pr.number).await.unwrap();
    println!("checks: {checks:#?}");
    if let Some(job) = checks
        .iter()
        .find(|c| c.state == CheckState::Failure)
        .and_then(|c| c.job.clone())
    {
        let log = forge.job_log(&repo, &job).await.unwrap();
        println!("log: {}", &log[..log.len().min(400)]);
    }
    forge
        .comment(&repo, pr.number, "Commentaire d'essai.")
        .await
        .unwrap();
    forge
        .review(
            &repo,
            pr.number,
            &ReviewDraft {
                state: ReviewState::Commented,
                body: "Relecture d'essai.".into(),
                lines: vec![],
                commit: String::new(),
            },
        )
        .await
        .unwrap();
    let comments = forge.comments(&repo, pr.number).await.unwrap();
    println!("comments: {comments:#?}");
    if let Some(c) = comments.first() {
        forge
            .reply(&repo, pr.number, &c.id, "Réponse d'essai.")
            .await
            .unwrap();
        forge.resolve(&repo, pr.number, &c.id).await.unwrap();
        forge.unresolve(&repo, pr.number, &c.id).await.unwrap();
    }
    // Read whole (ESC-39): its description, its commits, its files and its threads.
    println!(
        "description: {:?}",
        forge.description(&repo, pr.number).await.unwrap()
    );
    println!(
        "commits: {:?}",
        forge.commits(&repo, pr.number).await.unwrap()
    );
    let files = forge.files(&repo, pr.number).await.unwrap();
    println!("files: {files:?}");
    if let Some(f) = files.iter().find(|f| f.status != FileStatus::Removed) {
        forge
            .line_comment(
                &repo,
                pr.number,
                &LineComment {
                    path: f.path.clone(),
                    line: 1,
                    body: "Ligne d'essai.".into(),
                    ..Default::default()
                },
            )
            .await
            .unwrap();
    }
    println!(
        "threads: {:#?}",
        forge.threads(&repo, pr.number).await.unwrap()
    );
    println!(
        "reviews: {:?}",
        forge.reviews(&repo, pr.number).await.unwrap()
    );
    println!("rate limit: {:?}", forge.rate_limit());
    // Abandoned: the test leaves nothing open.
    forge.abandon(&repo, pr.number).await.unwrap();
    let after = forge.pull_request(&repo, pr.number).await.unwrap();
    assert_eq!(after.state, PrState::Closed);
}
// ---- A pull request read whole, and written on (ESC-39, PR-9) ----
//
// A fake Azure DevOps whose answers have the shape of the REST API 7.1 (Pull Requests, Pull Request Commits, Pull
// Request Iterations, Pull Request Iteration Changes, Pull Request Threads, Pull Request Reviewers).

const PR: &str = "/acme/Demo%20Project/_apis/git/repositories/demo/pullRequests/22";
/// The tips of the two pushes of the pull request: its iterations 1 and 2.
const FIRST: &str = "1111111111111111111111111111111111111111";
const TIP: &str = "b60280bc6e62e2f880f1b63c1e24987664d3bda3";

fn demo() -> RepoRef {
    RepoRef {
        namespace: "acme/Demo Project".into(),
        name: "demo".into(),
    }
}

fn azure_of(server: &FakeServer) -> Azure {
    Azure::new(
        reqwest::Client::new(),
        "https://dev.azure.com/acme".into(),
        Some(server.url.clone()),
        "pat".into(),
    )
}

fn the_pull() -> Value {
    json!({
        "pullRequestId": 22,
        "status": "active",
        "title": "Connexion par jeton",
        "description": "## Quoi\n\n- la connexion par **jeton**",
        "creationDate": "2026-10-20T09:12:44.0832Z",
        "sourceRefName": "refs/heads/feat/login",
        "targetRefName": "refs/heads/main",
        "lastMergeSourceCommit": { "commitId": TIP },
        "lastMergeTargetCommit": { "commitId": "f47a4e5f0c4d0b6e6f2a0e1b8d1b5f5c1a2b3c4d" },
        "labels": [
            { "id": "a1", "name": "escouade", "active": true },
            { "id": "a2", "name": "ancienne", "active": false }
        ],
        "repository": { "name": "demo", "project": { "name": "Demo Project" } }
    })
}

fn iterations() -> Value {
    json!({
        "value": [
            { "id": 2, "sourceRefCommit": { "commitId": TIP }, "commonRefCommit": { "commitId": "c0" },
              "createdDate": "2026-10-20T11:00:00Z" },
            { "id": 1, "sourceRefCommit": { "commitId": FIRST }, "commonRefCommit": { "commitId": "c0" },
              "createdDate": "2026-10-20T09:12:44Z" }
        ],
        "count": 2
    })
}

/// What the last iteration changes, in two pages (`nextSkip`).
fn route_changes(server: &FakeServer) {
    let at = format!("{PR}/iterations/2/changes");
    server.on(
        "GET",
        &format!("{at}?$top=2000&$skip=0&api-version=7.1"),
        200,
        json!({
            "changeEntries": [
                { "changeTrackingId": 1, "changeId": 1, "item": { "path": "/src", "isFolder": true }, "changeType": "edit" },
                { "changeTrackingId": 2, "changeId": 2, "item": { "objectId": "o2", "originalObjectId": "p2", "path": "/src/login.ts" }, "changeType": "edit" },
                { "changeTrackingId": 3, "changeId": 3, "item": { "objectId": "o3", "path": "/src/token.ts" }, "changeType": "add" }
            ],
            "nextSkip": 3,
            "nextTop": 2000
        }),
    );
    server.on(
        "GET",
        &format!("{at}?$top=2000&$skip=3&api-version=7.1"),
        200,
        json!({
            "changeEntries": [
                { "changeTrackingId": 4, "changeId": 4, "item": { "originalObjectId": "p4", "path": "/old.md" }, "changeType": "delete" },
                { "changeTrackingId": 5, "changeId": 5, "item": { "objectId": "o5", "path": "/docs/guide.md" },
                  "sourceServerItem": "/docs/guide-old.md", "changeType": "edit, rename" }
            ],
            "nextSkip": 0,
            "nextTop": 0
        }),
    );
}

fn azure_threads() -> Value {
    json!({
        "value": [
            // On a line of the tip, with an answer and a comment deleted since.
            {
                "id": 148,
                "publishedDate": "2026-10-20T10:01:12.37Z",
                "lastUpdatedDate": "2026-10-21T08:00:00Z",
                "status": "active",
                "threadContext": {
                    "filePath": "/src/login.ts",
                    "rightFileStart": { "line": 10, "offset": 1 },
                    "rightFileEnd": { "line": 12, "offset": 20 }
                },
                "pullRequestThreadContext": {
                    "changeTrackingId": 2,
                    "iterationContext": { "firstComparingIteration": 1, "secondComparingIteration": 1 },
                    "trackingCriteria": { "origRightFileStart": { "line": 8, "offset": 1 }, "origRightFileEnd": { "line": 9, "offset": 1 } }
                },
                "comments": [
                    { "id": 3, "parentCommentId": 1, "author": { "displayName": "Bob Martin" }, "content": "Supprimé.",
                      "commentType": "text", "isDeleted": true },
                    { "id": 2, "parentCommentId": 1, "author": { "displayName": "Ada Lovelace", "uniqueName": "ada@acme.dev" },
                      "content": "Je le renomme.", "publishedDate": "2026-10-20T10:04:55.03Z",
                      "lastContentUpdatedDate": "2026-10-20T10:06:00Z", "commentType": "text" },
                    { "id": 1, "parentCommentId": 0, "author": { "displayName": "Bob Martin", "uniqueName": "bob@acme.dev" },
                      "content": "Ce nom est peu clair.", "publishedDate": "2026-10-20T10:01:12.37Z",
                      "lastContentUpdatedDate": "2026-10-20T10:01:12.37Z", "commentType": "text" }
                ],
                "isDeleted": false
            },
            // On a line removed (the base's side), resolved.
            {
                "id": 150,
                "status": "fixed",
                "threadContext": {
                    "filePath": "/old.md",
                    "leftFileStart": { "line": 4, "offset": 1 },
                    "leftFileEnd": { "line": 4, "offset": 9 },
                    "rightFileStart": null,
                    "rightFileEnd": null
                },
                "comments": [
                    { "id": 1, "parentCommentId": 0, "author": { "displayName": "Grace Hopper" }, "content": "Garde ce paragraphe.",
                      "publishedDate": "2026-10-20T10:10:00Z", "commentType": "text" }
                ],
                "isDeleted": false
            },
            // Azure's own: a vote.
            {
                "id": 149,
                "status": "unknown",
                "threadContext": null,
                "properties": { "CodeReviewThreadType": { "$type": "System.String", "$value": "VoteUpdate" } },
                "comments": [
                    { "id": 1, "parentCommentId": 0, "author": { "displayName": "Microsoft.VisualStudio.Services.TFS" },
                      "content": "Bob Martin voted -5", "commentType": "system" }
                ],
                "isDeleted": false
            },
            // A push, said by a system comment alone, without its property.
            {
                "id": 153,
                "status": "unknown",
                "comments": [
                    { "id": 1, "parentCommentId": 0, "content": "Ada a mis à jour la PR", "commentType": "system" }
                ],
                "isDeleted": false
            },
            // Of the conversation, won't fix.
            {
                "id": 151,
                "status": "wontFix",
                "threadContext": null,
                "comments": [
                    { "id": 1, "parentCommentId": 0, "author": { "displayName": "Grace Hopper" }, "content": "Pense au changelog.",
                      "publishedDate": "2026-10-20T10:20:00Z", "commentType": "text" }
                ],
                "isDeleted": false
            },
            // Deleted.
            {
                "id": 152,
                "status": "active",
                "threadContext": { "filePath": "/README.md", "rightFileStart": { "line": 1, "offset": 1 } },
                "comments": [{ "id": 1, "parentCommentId": 0, "content": "Effacé", "commentType": "text" }],
                "isDeleted": true
            }
        ],
        "count": 6
    })
}

#[tokio::test]
async fn the_description_is_its_markdown_its_tip_and_its_threads_last_change() {
    let server = FakeServer::start().await;
    server.on("GET", PR, 200, the_pull());
    server.on("GET", &format!("{PR}/threads"), 200, azure_threads());
    let d = azure_of(&server).description(&demo(), 22).await.unwrap();
    assert_eq!(d.body, "## Quoi\n\n- la connexion par **jeton**");
    assert_eq!(d.head_sha, TIP);
    assert_eq!(d.base_sha, "f47a4e5f0c4d0b6e6f2a0e1b8d1b5f5c1a2b3c4d");
    assert_eq!(d.labels, ["escouade"]);
    // 2026-10-21T08:00:00Z, the last change of a thread.
    assert_eq!(d.updated, 1_792_569_600);
}

#[tokio::test]
async fn the_commits_are_read_page_after_page_the_oldest_first() {
    let server = FakeServer::start().await;
    let at = format!("{PR}/commits");
    let commit = |sha: &str, message: &str, date: &str| {
        json!({
            "commitId": sha,
            "author": { "name": "Ada Lovelace", "email": "ada@acme.dev", "date": date },
            "committer": { "name": "Ada Lovelace", "email": "ada@acme.dev", "date": date },
            "comment": message,
            "url": format!("https://dev.azure.com/acme/_apis/git/repositories/demo/commits/{sha}")
        })
    };
    server.on(
        "GET",
        &format!("{at}?$top=100&continuationToken=page%3D2&api-version=7.1"),
        200,
        json!({ "value": [commit("aaa1", "feat: le début", "2026-10-20T08:00:00Z")], "count": 1 }),
    );
    server.on_with(
        "GET",
        &format!("{at}?$top=100&api-version=7.1"),
        200,
        json!({
            "value": [
                commit(TIP, "fix: la fin\n\nAvec un corps.", "2026-10-20T11:00:00Z"),
                commit("aaa2", "feat: le milieu", "2026-10-20T09:00:00Z")
            ],
            "count": 2
        }),
        &[("x-ms-continuationtoken", "page=2")],
    );
    let commits = azure_of(&server).commits(&demo(), 22).await.unwrap();
    let shas: Vec<&str> = commits.iter().map(|c| c.sha.as_str()).collect();
    assert_eq!(shas, ["aaa1", "aaa2", TIP]);
    let last = &commits[2];
    assert_eq!(last.message, "fix: la fin\n\nAvec un corps.");
    assert_eq!(last.author, "Ada Lovelace");
    assert_eq!(
        last.url.as_deref(),
        Some(format!("https://dev.azure.com/acme/Demo%20Project/_git/demo/commit/{TIP}").as_str())
    );
    assert_eq!(server.requests().len(), 2);
}

#[tokio::test]
async fn the_files_are_the_last_iterations_changes() {
    let server = FakeServer::start().await;
    server.on("GET", &format!("{PR}/iterations"), 200, iterations());
    route_changes(&server);
    let files = azure_of(&server).files(&demo(), 22).await.unwrap();
    let got: Vec<(&str, FileStatus, Option<&str>)> = files
        .iter()
        .map(|f| (f.path.as_str(), f.status, f.previous_path.as_deref()))
        .collect();
    assert_eq!(
        got,
        [
            ("src/login.ts", FileStatus::Modified, None),
            ("src/token.ts", FileStatus::Added, None),
            ("old.md", FileStatus::Removed, None),
            (
                "docs/guide.md",
                FileStatus::Renamed,
                Some("docs/guide-old.md")
            ),
        ]
    );
}

#[tokio::test]
async fn the_threads_have_their_lines_sides_answers_and_state_without_azures_own() {
    let server = FakeServer::start().await;
    server.on("GET", &format!("{PR}/iterations"), 200, iterations());
    server.on("GET", &format!("{PR}/threads"), 200, azure_threads());
    let threads = azure_of(&server).threads(&demo(), 22).await.unwrap();
    // Their lines tracked to the last iteration.
    let asked = server
        .requests()
        .into_iter()
        .find(|r| r.path() == format!("{PR}/threads"))
        .unwrap();
    assert_eq!(asked.query("$iteration").as_deref(), Some("2"));
    assert_eq!(asked.query("$baseIteration").as_deref(), Some("0"));

    let ids: Vec<&str> = threads.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(
        ids,
        ["148", "150", "151"],
        "the vote, the push and the deleted one are left out"
    );

    let right = &threads[0];
    assert_eq!(right.path.as_deref(), Some("src/login.ts"));
    assert_eq!((right.start_line, right.line), (Some(10), Some(12)));
    assert_eq!(right.original_line, Some(9));
    assert_eq!(right.side, DiffSide::Right);
    assert_eq!(right.state, ThreadState::Open);
    let said: Vec<(&str, &str, &str)> = right
        .comments
        .iter()
        .map(|c| (c.id.as_str(), c.author.as_str(), c.body.as_str()))
        .collect();
    assert_eq!(
        said,
        [
            ("148:1", "Bob Martin", "Ce nom est peu clair."),
            ("148:2", "Ada Lovelace", "Je le renomme."),
        ],
        "the first, then its answer; the deleted one left out"
    );
    assert_eq!(right.comments[0].updated, 0);
    assert!(right.comments[1].updated > right.comments[1].created);

    let left = &threads[1];
    assert_eq!(left.path.as_deref(), Some("old.md"));
    assert_eq!((left.start_line, left.line), (None, Some(4)));
    assert_eq!(left.side, DiffSide::Left);
    assert_eq!(left.state, ThreadState::Resolved);

    let conversation = &threads[2];
    assert_eq!(
        (conversation.path.as_deref(), conversation.line),
        (None, None)
    );
    assert_eq!(
        conversation.state,
        ThreadState::Resolved,
        "won't fix is resolved"
    );
    assert_eq!(conversation.comments[0].body, "Pense au changelog.");
}

#[test]
fn pending_and_active_are_open_the_others_resolved() {
    for (status, state) in [
        ("active", ThreadState::Open),
        ("pending", ThreadState::Open),
        ("fixed", ThreadState::Resolved),
        ("closed", ThreadState::Resolved),
        ("wontFix", ThreadState::Resolved),
        ("byDesign", ThreadState::Resolved),
    ] {
        let t = json!({ "id": 1, "status": status, "comments": [
            { "id": 1, "content": "x", "commentType": "text" }
        ]});
        assert_eq!(threads_of(&[t])[0].state, state, "{status}");
    }
}

#[tokio::test]
async fn a_comment_on_lines_goes_on_its_iteration_and_its_change() {
    let server = FakeServer::start().await;
    server.on("GET", &format!("{PR}/iterations"), 200, iterations());
    route_changes(&server);
    server.on("POST", &format!("{PR}/threads"), 200, json!({ "id": 160 }));
    let azure = azure_of(&server);
    azure
        .line_comment(
            &demo(),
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
    // On a line removed: the base's side.
    azure
        .line_comment(
            &demo(),
            22,
            &LineComment {
                path: "old.md".into(),
                line: 4,
                side: DiffSide::Left,
                commit: String::new(),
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
            "comments": [{ "parentCommentId": 0, "content": "Et si le jeton expire ?", "commentType": 1 }],
            "status": "active",
            "threadContext": {
                "filePath": "/src/token.ts",
                "rightFileStart": { "line": 12, "offset": 1 },
                "rightFileEnd": { "line": 14, "offset": 1 }
            },
            "pullRequestThreadContext": {
                "changeTrackingId": 3,
                "iterationContext": { "firstComparingIteration": 1, "secondComparingIteration": 2 }
            }
        })
    );
    let left = w[1].json();
    assert_eq!(left["threadContext"]["leftFileStart"]["line"], 4);
    assert_eq!(left["threadContext"]["leftFileEnd"]["line"], 4);
    assert!(left["threadContext"]["rightFileStart"].is_null());
    assert_eq!(left["pullRequestThreadContext"]["changeTrackingId"], 4);
}

#[tokio::test]
async fn a_line_read_on_a_former_iteration_is_said_and_not_posted_elsewhere() {
    let server = FakeServer::start().await;
    server.on("GET", &format!("{PR}/iterations"), 200, iterations());
    route_changes(&server);
    server.on("POST", &format!("{PR}/threads"), 200, json!({ "id": 160 }));
    let azure = azure_of(&server);
    let on = |commit: &str, path: &str| LineComment {
        path: path.into(),
        line: 3,
        commit: commit.into(),
        body: "Ici.".into(),
        ..Default::default()
    };
    for (comment, words) in [
        (on(FIRST, "src/login.ts"), "itération 2, tu as lu la 1"),
        (on("9999999", "src/login.ts"), "tu as lu la ?"),
        (
            on(TIP, "src/ailleurs.ts"),
            "src/ailleurs.ts n'est pas dans les changements",
        ),
    ] {
        let e = azure.line_comment(&demo(), 22, &comment).await.unwrap_err();
        let h = e.downcast_ref::<HttpError>().expect("an HTTP error");
        assert_eq!(h.status, 422, "{}", h.message);
        assert!(
            h.message.contains("la ligne ne se place pas"),
            "{}",
            h.message
        );
        assert!(h.message.contains(words), "{}", h.message);
    }
    assert!(server.writes().is_empty(), "nothing posted anywhere");
}

#[tokio::test]
async fn a_thread_is_resolved_and_opened_again_by_its_status() {
    let server = FakeServer::start().await;
    server.on(
        "PATCH",
        &format!("{PR}/threads/148"),
        200,
        json!({ "id": 148 }),
    );
    let azure = azure_of(&server);
    azure.resolve(&demo(), 22, "148").await.unwrap();
    azure.unresolve(&demo(), 22, "148").await.unwrap();
    // By a comment of it, as the conversation's list gives it.
    azure.unresolve(&demo(), 22, "148:2").await.unwrap();
    let w = server.writes();
    let statuses: Vec<(String, Value)> =
        w.iter().map(|r| (r.path().to_string(), r.json())).collect();
    let at = format!("{PR}/threads/148");
    assert_eq!(
        statuses,
        [
            (at.clone(), json!({ "status": "fixed" })),
            (at.clone(), json!({ "status": "active" })),
            (at, json!({ "status": "active" })),
        ]
    );
    assert!(azure.unresolve(&demo(), 22, "../1").await.is_err());
    assert_eq!(server.writes().len(), 3);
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
                body: "Un test ici.".into(),
                ..Default::default()
            },
        ],
        commit: TIP.into(),
    }
}

#[tokio::test]
async fn a_review_posts_its_text_its_remarks_on_their_lines_then_its_vote() {
    let server = FakeServer::start().await;
    server.on("GET", &format!("{PR}/iterations"), 200, iterations());
    route_changes(&server);
    server.on("POST", &format!("{PR}/threads"), 200, json!({ "id": 160 }));
    server.on("GET", "/acme/_apis/connectionData", 200, connection_data());
    let me = format!("{PR}/reviewers/6f7e6b4f-1c2d-4a3b-9e8f-0a1b2c3d4e5f");
    server.on("PUT", &me, 200, json!({ "vote": -5 }));
    azure_of(&server)
        .review(&demo(), 22, &the_review())
        .await
        .unwrap();
    let w = server.writes();
    assert_eq!(w.len(), 4);
    let text = w[0].json();
    assert_eq!(
        text["comments"][0]["content"],
        "Deux points avant de fusionner."
    );
    assert!(text["threadContext"].is_null());
    let first = w[1].json();
    assert_eq!(first["comments"][0]["content"], "Renomme.");
    assert_eq!(first["threadContext"]["filePath"], "/src/login.ts");
    assert_eq!(first["threadContext"]["rightFileEnd"]["line"], 12);
    assert_eq!(first["pullRequestThreadContext"]["changeTrackingId"], 2);
    let second = w[2].json();
    assert_eq!(second["threadContext"]["rightFileStart"]["line"], 5);
    assert_eq!(second["threadContext"]["rightFileEnd"]["line"], 7);
    assert_eq!(second["pullRequestThreadContext"]["changeTrackingId"], 3);
    assert_eq!(
        (w[3].path(), w[3].json()),
        (me.as_str(), json!({ "vote": -5 }))
    );
}

#[tokio::test]
async fn a_review_that_fails_on_its_way_says_what_went() {
    let server = FakeServer::start().await;
    server.on("GET", &format!("{PR}/iterations"), 200, iterations());
    route_changes(&server);
    server.on(
        "POST",
        &format!("{PR}/threads"),
        403,
        json!({ "message": "TF401027: You need the Git 'PullRequestContribute' permission." }),
    );
    server.on_once(
        "POST",
        &format!("{PR}/threads"),
        200,
        json!({ "id": 161 }),
        &[],
    );
    server.on_once(
        "POST",
        &format!("{PR}/threads"),
        200,
        json!({ "id": 160 }),
        &[],
    );
    let e = azure_of(&server)
        .review(&demo(), 22, &the_review())
        .await
        .unwrap_err();
    let h = e.downcast_ref::<HttpError>().expect("Azure's error kept");
    assert_eq!(h.status, 403);
    assert!(h.message.contains("PullRequestContribute"), "{}", h.message);
    assert!(
        h.message
            .contains("Déjà parti sur la PR : le texte, `src/login.ts:12`."),
        "{}",
        h.message
    );
    assert_eq!(server.writes().len(), 3, "no vote after the failure");

    // Its lines out of place: nothing goes.
    let server = FakeServer::start().await;
    server.on("GET", &format!("{PR}/iterations"), 200, iterations());
    route_changes(&server);
    let mut stale = the_review();
    stale.commit = FIRST.into();
    let e = azure_of(&server)
        .review(&demo(), 22, &stale)
        .await
        .unwrap_err();
    assert_eq!(e.downcast_ref::<HttpError>().map(|h| h.status), Some(422));
    assert!(server.writes().is_empty());
}
