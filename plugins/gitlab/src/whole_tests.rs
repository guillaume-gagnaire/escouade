//! A merge request read whole, its lines commented, a discussion opened again and a review published (ESC-49), against a
//! fake GitLab whose answers have the shape of the REST API v4's (GitLab's documentation of `merge_requests`, `notes`,
//! `discussions` and `versions`).

use super::*;
use crate::fake::FakeServer;
use escouade_plugin_kit::errors::HttpError;
use serde_json::json;

const MR: &str = "/projects/acme%2Fweb/merge_requests/7";
/// The tips of the merge request's two versions: the user read the second, the last.
const FIRST: &str = "5c3a1f0e9b8d7c6a5f4e3d2c1b0a9f8e7d6c5b4a";
const TIP: &str = "b60280bc6e62e2f880f1b63c1e24987664d3bda3";
const BASE: &str = "1a0b6f3e2d9c8b7a6f5e4d3c2b1a0f9e8d7c6b5a";
const START: &str = "2b1c7a4f3e0d9c8b7a6f5e4d3c2b1a0f9e8d7c6b";

fn repo() -> RepoRef {
    RepoRef {
        namespace: "acme".into(),
        name: "web".into(),
    }
}

fn gitlab_of(server: &FakeServer) -> Gitlab {
    Gitlab::new(reqwest::Client::new(), server.url.clone(), "glpat-t".into())
}

fn the_mr() -> Value {
    json!({
        "id": 155016530, "iid": 7, "project_id": 278964, "title": "Draft: Connexion par jeton",
        "description": "Ajoute la **connexion** par jeton.\n\nCloses #12",
        "state": "opened", "created_at": "2026-11-30T09:12:44.512Z", "updated_at": "2026-12-02T16:40:03.118Z",
        "target_branch": "main", "source_branch": "feat/jeton", "labels": ["backend", "sécurité"],
        "draft": true, "sha": TIP, "changes_count": "4",
        "diff_refs": { "base_sha": BASE, "head_sha": TIP, "start_sha": START },
        "web_url": "https://gitlab.acme.dev/acme/web/-/merge_requests/7"
    })
}

#[tokio::test]
async fn the_description_is_its_markdown_its_commits_its_labels_and_its_last_change() {
    let server = FakeServer::start().await;
    server.on("GET", MR, 200, the_mr());
    let d = gitlab_of(&server).description(&repo(), 7).await.unwrap();
    assert_eq!(d.body, "Ajoute la **connexion** par jeton.\n\nCloses #12");
    assert_eq!((d.head_sha.as_str(), d.base_sha.as_str()), (TIP, BASE));
    assert_eq!(d.labels, ["backend", "sécurité"]);
    assert_eq!(d.changed_files, 4);
    assert_eq!(d.updated, 1_796_229_603);
    // « 1000+ »: GitLab stopped counting, nothing said.
    let mut many = the_mr();
    many["changes_count"] = "1000+".into();
    server.on("GET", MR, 200, many);
    assert_eq!(
        gitlab_of(&server)
            .description(&repo(), 7)
            .await
            .unwrap()
            .changed_files,
        0
    );
}

fn commit(sha: &str, title: &str, at: &str) -> Value {
    json!({
        "id": sha, "short_id": &sha[..8], "title": title, "message": format!("{title}\n\nDétails."),
        "author_name": "Ada Lovelace", "author_email": "ada@acme.dev", "authored_date": at,
        "committer_name": "Ada Lovelace", "committed_date": at, "created_at": at,
        "web_url": format!("https://gitlab.acme.dev/acme/web/-/commit/{sha}")
    })
}

#[tokio::test]
async fn the_commits_are_read_page_after_page_the_oldest_first() {
    let server = FakeServer::start().await;
    let next = format!(
        "<{}{MR}/commits?page=2&per_page=100>; rel=\"next\", <{}{MR}/commits?page=2&per_page=100>; rel=\"last\"",
        server.url, server.url
    );
    // The newest first, as GitLab lists them.
    server.on_with(
        "GET",
        &format!("{MR}/commits?per_page=100"),
        200,
        json!([
            commit(TIP, "Teste le jeton", "2026-12-02T16:30:00.000+01:00"),
            commit(
                "c3d2e1f0a9b8c7d6e5f4a3b2c1d0e9f8a7b6c5d4",
                "Lit le jeton",
                "2026-12-01T10:00:00.000+01:00"
            ),
        ]),
        &[("Link", &next), ("X-Next-Page", "2")],
    );
    server.on(
        "GET",
        &format!("{MR}/commits?page=2&per_page=100"),
        200,
        json!([commit(
            FIRST,
            "Ajoute la connexion",
            "2026-11-30T09:00:00.000+01:00"
        )]),
    );
    let commits = gitlab_of(&server).commits(&repo(), 7).await.unwrap();
    let titles: Vec<_> = commits
        .iter()
        .map(|c| c.message.lines().next().unwrap())
        .collect();
    assert_eq!(
        titles,
        ["Ajoute la connexion", "Lit le jeton", "Teste le jeton"]
    );
    assert_eq!(commits[0].sha, FIRST);
    assert_eq!(commits[0].author, "Ada Lovelace");
    assert_eq!(commits[0].message, "Ajoute la connexion\n\nDétails.");
    assert_eq!(
        commits[2].url.as_deref(),
        Some(format!("https://gitlab.acme.dev/acme/web/-/commit/{TIP}").as_str())
    );
    assert_eq!(server.requests().len(), 2, "two pages");
}

fn diff(old: &str, new: &str, flags: (bool, bool, bool), diff: &str) -> Value {
    json!({
        "old_path": old, "new_path": new, "a_mode": "100644", "b_mode": "100644", "diff": diff,
        "new_file": flags.0, "renamed_file": flags.1, "deleted_file": flags.2, "generated_file": false
    })
}

/// `src/login.ts`: lines 1–2 the same, 3 removed, 3–4 added, 4 (old) the same as 5 (new).
const LOGIN: &str = "@@ -1,4 +1,5 @@\n import { api } from './api';\n \n-const token = '';\n+const token = read();\n+check(token);\n export { token };\n";

fn diffs() -> Value {
    json!([
        diff("src/login.ts", "src/login.ts", (false, false, false), LOGIN),
        diff(
            "src/token.ts",
            "src/token.ts",
            (true, false, false),
            "@@ -0,0 +1,8 @@\n+a\n+b\n+c\n+d\n+e\n+f\n+g\n+h\n"
        ),
        diff(
            "src/old.ts",
            "src/old.ts",
            (false, false, true),
            "@@ -1,2 +0,0 @@\n-x\n-y\n"
        ),
        diff("src/auth.ts", "src/session.ts", (false, true, false), ""),
    ])
}

#[tokio::test]
async fn the_files_are_its_diffs_added_modified_removed_renamed() {
    let server = FakeServer::start().await;
    server.on("GET", &format!("{MR}/diffs?per_page=100"), 200, diffs());
    let files = gitlab_of(&server).files(&repo(), 7).await.unwrap();
    let seen: Vec<_> = files
        .iter()
        .map(|f| {
            (
                f.path.as_str(),
                f.status,
                f.previous_path.as_deref(),
                f.additions,
                f.deletions,
            )
        })
        .collect();
    assert_eq!(
        seen,
        [
            ("src/login.ts", FileStatus::Modified, None, 2, 1),
            ("src/token.ts", FileStatus::Added, None, 8, 0),
            ("src/old.ts", FileStatus::Removed, None, 0, 2),
            (
                "src/session.ts",
                FileStatus::Renamed,
                Some("src/auth.ts"),
                0,
                0
            ),
        ]
    );
    // An instance older than GitLab 15.7: its former `changes`.
    let server = FakeServer::start().await;
    server.on(
        "GET",
        &format!("{MR}/changes"),
        200,
        json!({ "iid": 7, "changes": diffs() }),
    );
    let files = gitlab_of(&server).files(&repo(), 7).await.unwrap();
    assert_eq!(files.len(), 4);
    assert_eq!(files[3].status, FileStatus::Renamed);
}

fn note(id: u64, who: &str, body: &str, extra: Value) -> Value {
    let mut n = json!({
        "id": id, "type": null, "body": body, "attachment": null,
        "author": { "id": 1, "username": who, "name": who },
        "created_at": "2026-12-01T10:00:00.000Z", "updated_at": "2026-12-01T10:00:00.000Z",
        "system": false, "noteable_id": 155016530, "noteable_type": "MergeRequest", "noteable_iid": 7,
        "resolvable": false, "confidential": false, "internal": false
    });
    for (k, v) in extra.as_object().unwrap() {
        n[k] = v.clone();
    }
    n
}

fn position(old_line: Value, new_line: Value, range: Value) -> Value {
    json!({
        "base_sha": BASE, "start_sha": START, "head_sha": TIP,
        "old_path": "src/login.ts", "new_path": "src/login.ts", "position_type": "text",
        "old_line": old_line, "new_line": new_line, "line_range": range
    })
}

fn on_line(pos: Value, resolved: bool) -> Value {
    json!({ "type": "DiffNote", "resolvable": true, "resolved": resolved, "position": pos })
}

fn discussions() -> Value {
    json!([
        // On the tip's line 4, answered, resolved.
        { "id": "6a9c1750b37d513a43987b574953fceb50b03ce7", "individual_note": false, "notes": [
            note(1201, "ada", "Pourquoi relire ici ?", on_line(position(Value::Null, 4.into(), Value::Null), true)),
            note(1202, "bob", "Le jeton change.", on_line(position(Value::Null, 4.into(), Value::Null), true)),
            // GitLab's own note in a discussion: left out.
            note(1203, "bob", "resolved all threads", json!({ "system": true })),
        ]},
        // On the base's line 3, removed: open.
        { "id": "87805b7c09016a7058e91bdbe7b29d1f284a39e6", "individual_note": false, "notes": [
            note(1210, "ada", "Ce défaut vide était voulu.", on_line(position(3.into(), Value::Null, Value::Null), false)),
        ]},
        // On lines 1 to 2, unchanged: a range.
        { "id": "3f2e9d4c1b0a5f6e7d8c9b0a1f2e3d4c5b6a7f8e", "individual_note": false, "notes": [
            note(1220, "carol", "Regroupe ces imports.", on_line(position(2.into(), 2.into(), json!({
                "start": { "line_code": "x_1_1", "type": null, "old_line": 1, "new_line": 1 },
                "end": { "line_code": "x_2_2", "type": null, "old_line": 2, "new_line": 2 }
            })), false)),
        ]},
        // Of the conversation.
        { "id": "d1e2f3a4b5c6d7e8f9a0b1c2d3e4f5a6b7c8d9e0", "individual_note": true, "notes": [
            note(1230, "dan", "Merci pour la MR !", json!({})),
        ]},
        // GitLab's own alone (a push): left out.
        { "id": "e0d9c8b7a6f5e4d3c2b1a0f9e8d7c6b5a4f3e2d1", "individual_note": true, "notes": [
            note(1240, "ada", "added 1 commit", json!({ "system": true })),
        ]},
    ])
}

#[tokio::test]
async fn the_threads_have_their_lines_sides_ranges_answers_and_state_without_gitlabs_own() {
    let server = FakeServer::start().await;
    server.on(
        "GET",
        &format!("{MR}/discussions?per_page=100"),
        200,
        discussions(),
    );
    let threads = gitlab_of(&server).threads(&repo(), 7).await.unwrap();
    assert_eq!(threads.len(), 4, "GitLab's own left out");
    let right = &threads[0];
    assert_eq!(right.id, "6a9c1750b37d513a43987b574953fceb50b03ce7");
    assert_eq!(
        (
            right.path.as_deref(),
            right.line,
            right.start_line,
            right.side
        ),
        (Some("src/login.ts"), Some(4), None, DiffSide::Right)
    );
    assert_eq!(right.state, ThreadState::Resolved);
    let said: Vec<_> = right
        .comments
        .iter()
        .map(|c| (c.id.as_str(), c.author.as_str(), c.body.as_str()))
        .collect();
    assert_eq!(
        said,
        [
            (
                "6a9c1750b37d513a43987b574953fceb50b03ce7:1201",
                "ada",
                "Pourquoi relire ici ?"
            ),
            (
                "6a9c1750b37d513a43987b574953fceb50b03ce7:1202",
                "bob",
                "Le jeton change."
            ),
        ]
    );
    let left = &threads[1];
    assert_eq!((left.line, left.side), (Some(3), DiffSide::Left));
    assert_eq!(left.state, ThreadState::Open);
    let range = &threads[2];
    assert_eq!(
        (range.start_line, range.line, range.side),
        (Some(1), Some(2), DiffSide::Right)
    );
    let talk = &threads[3];
    assert_eq!((talk.path.as_deref(), talk.line), (None, None));
    assert_eq!(talk.comments[0].body, "Merci pour la MR !");
    assert_eq!(talk.state, ThreadState::Open);
}

fn version(id: u64, head: &str) -> Value {
    json!({
        "id": id, "head_commit_sha": head, "base_commit_sha": BASE, "start_commit_sha": START,
        "created_at": "2026-12-02T16:30:00.000Z", "merge_request_id": 155016530, "state": "collected",
        "real_size": "4", "patch_id_sha": "d504412d5b6e6739647e752aff8e468dde093f2f"
    })
}

/// Its two versions (the newest first), the last one whole with its diffs.
fn route_versions(server: &FakeServer) {
    server.on(
        "GET",
        &format!("{MR}/versions?per_page=100"),
        200,
        json!([version(412, TIP), version(398, FIRST)]),
    );
    let mut last = version(412, TIP);
    last["commits"] = json!([commit(TIP, "Teste le jeton", "2026-12-02T16:30:00Z")]);
    last["diffs"] = diffs();
    server.on("GET", &format!("{MR}/versions/412"), 200, last);
}

#[tokio::test]
async fn a_comment_on_lines_goes_on_the_last_version_with_its_three_commits() {
    let server = FakeServer::start().await;
    route_versions(&server);
    server.on(
        "POST",
        &format!("{MR}/discussions"),
        201,
        json!({ "id": "f00d", "individual_note": false, "notes": [] }),
    );
    let gitlab = gitlab_of(&server);
    let on = |line: u32, start_line: Option<u32>, side: DiffSide| LineComment {
        path: "src/login.ts".into(),
        line,
        start_line,
        side,
        commit: TIP.into(),
        body: "Ici.".into(),
    };
    // A line added, the base's line removed, a range of lines kept.
    gitlab
        .line_comment(&repo(), 7, &on(3, None, DiffSide::Right))
        .await
        .unwrap();
    gitlab
        .line_comment(&repo(), 7, &on(3, None, DiffSide::Left))
        .await
        .unwrap();
    gitlab
        .line_comment(&repo(), 7, &on(5, Some(1), DiffSide::Right))
        .await
        .unwrap();
    let w = server.writes();
    assert_eq!(w.len(), 3);
    assert!(w.iter().all(|r| r.path() == format!("{MR}/discussions")));
    assert_eq!(
        w[0].json(),
        json!({
            "body": "Ici.",
            "position": {
                "position_type": "text",
                "base_sha": BASE, "start_sha": START, "head_sha": TIP,
                "old_path": "src/login.ts", "new_path": "src/login.ts",
                "new_line": 3,
            }
        })
    );
    let left = &w[1].json()["position"];
    assert_eq!(
        (left["old_line"].clone(), left["new_line"].clone()),
        (json!(3), Value::Null)
    );
    let range = &w[2].json()["position"];
    // Its last line, kept: both its lines, as GitLab asks for an unchanged one.
    assert_eq!(
        (range["old_line"].clone(), range["new_line"].clone()),
        (json!(4), json!(5))
    );
    let code = whole::sha1_hex(b"src/login.ts");
    assert_eq!(
        range["line_range"],
        json!({
            "start": { "line_code": format!("{code}_1_1"), "type": "old", "old_line": 1, "new_line": 1 },
            "end": { "line_code": format!("{code}_4_5"), "type": "old", "old_line": 4, "new_line": 5 }
        })
    );
}

#[tokio::test]
async fn a_line_read_on_a_former_version_is_said_and_not_posted_elsewhere() {
    let server = FakeServer::start().await;
    route_versions(&server);
    server.on("POST", &format!("{MR}/discussions"), 201, json!({}));
    let gitlab = gitlab_of(&server);
    let on = |commit: &str, path: &str| LineComment {
        path: path.into(),
        line: 3,
        commit: commit.into(),
        body: "Ici.".into(),
        ..Default::default()
    };
    for (comment, words) in [
        (on(FIRST, "src/login.ts"), "version 2, tu as lu la 1"),
        (on("9999999", "src/login.ts"), "tu as lu la ?"),
        (
            on(TIP, "src/ailleurs.ts"),
            "src/ailleurs.ts n'est pas dans les changements de la version 2",
        ),
    ] {
        let e = gitlab.line_comment(&repo(), 7, &comment).await.unwrap_err();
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
    // The abridged tip read is the last version's.
    gitlab
        .line_comment(&repo(), 7, &on(&TIP[..8], "src/login.ts"))
        .await
        .unwrap();
    assert_eq!(server.writes().len(), 1);
}

#[tokio::test]
async fn a_discussion_is_resolved_and_opened_again() {
    let server = FakeServer::start().await;
    let at = format!("{MR}/discussions/87805b7c09016a7058e91bdbe7b29d1f284a39e6");
    server.on("PUT", &at, 200, json!({ "id": "87805b7c" }));
    let gitlab = gitlab_of(&server);
    gitlab
        .resolve(&repo(), 7, "87805b7c09016a7058e91bdbe7b29d1f284a39e6")
        .await
        .unwrap();
    gitlab
        .unresolve(&repo(), 7, "87805b7c09016a7058e91bdbe7b29d1f284a39e6")
        .await
        .unwrap();
    // By a note of it, as the conversation's list gives it.
    gitlab
        .unresolve(&repo(), 7, "87805b7c09016a7058e91bdbe7b29d1f284a39e6:1210")
        .await
        .unwrap();
    let w: Vec<(String, Value)> = server
        .writes()
        .iter()
        .map(|r| (r.path().to_string(), r.json()))
        .collect();
    assert_eq!(
        w,
        [
            (at.clone(), json!({ "resolved": true })),
            (at.clone(), json!({ "resolved": false })),
            (at, json!({ "resolved": false })),
        ]
    );
}

fn the_review() -> ReviewDraft {
    ReviewDraft {
        state: ReviewState::Approved,
        body: "Deux remarques, rien de bloquant.".into(),
        lines: vec![
            ReviewLine {
                path: "src/login.ts".into(),
                line: 3,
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
async fn a_review_posts_its_text_its_remarks_on_their_lines_then_its_approval() {
    let server = FakeServer::start().await;
    route_versions(&server);
    server.on("POST", &format!("{MR}/notes"), 201, json!({ "id": 1300 }));
    server.on("POST", &format!("{MR}/discussions"), 201, json!({}));
    server.on(
        "POST",
        &format!("{MR}/approve"),
        201,
        json!({ "approved": true }),
    );
    gitlab_of(&server)
        .review(&repo(), 7, &the_review())
        .await
        .unwrap();
    let w = server.writes();
    let paths: Vec<_> = w.iter().map(|r| r.path().to_string()).collect();
    assert_eq!(
        paths,
        [
            format!("{MR}/notes"),
            format!("{MR}/discussions"),
            format!("{MR}/discussions"),
            format!("{MR}/approve"),
        ]
    );
    assert_eq!(
        w[0].json(),
        json!({ "body": "Deux remarques, rien de bloquant." })
    );
    let first = w[1].json();
    assert_eq!(first["body"], "Renomme.");
    assert_eq!(first["position"]["new_line"], 3);
    assert_eq!(first["position"]["head_sha"], TIP);
    assert_eq!(first["position"]["base_sha"], BASE);
    assert_eq!(first["position"]["start_sha"], START);
    let second = w[2].json();
    assert_eq!(second["body"], "Un test ici.");
    assert_eq!(second["position"]["new_path"], "src/token.ts");
    assert_eq!(second["position"]["new_line"], 7);
    assert_eq!(second["position"]["line_range"]["start"]["new_line"], 5);
    assert_eq!(second["position"]["line_range"]["start"]["type"], "new");

    // Changes asked: GitLab has no such verdict, its text and its remarks go, no approval.
    let server = FakeServer::start().await;
    route_versions(&server);
    server.on("POST", &format!("{MR}/notes"), 201, json!({ "id": 1300 }));
    server.on("POST", &format!("{MR}/discussions"), 201, json!({}));
    let mut asked = the_review();
    asked.state = ReviewState::ChangesRequested;
    gitlab_of(&server).review(&repo(), 7, &asked).await.unwrap();
    assert_eq!(server.writes().len(), 3);
}

#[tokio::test]
async fn a_review_that_fails_on_its_way_says_what_went() {
    let server = FakeServer::start().await;
    route_versions(&server);
    server.on("POST", &format!("{MR}/notes"), 201, json!({ "id": 1300 }));
    server.on(
        "POST",
        &format!("{MR}/discussions"),
        403,
        json!({ "message": "403 Forbidden" }),
    );
    server.on_once("POST", &format!("{MR}/discussions"), 201, json!({}), &[]);
    server.on("POST", &format!("{MR}/approve"), 201, json!({}));
    let e = gitlab_of(&server)
        .review(&repo(), 7, &the_review())
        .await
        .unwrap_err();
    let h = e.downcast_ref::<HttpError>().expect("GitLab's error kept");
    assert_eq!(h.status, 403);
    assert!(
        h.message
            .contains("Déjà parti sur la MR : le texte, `src/login.ts:3`."),
        "{}",
        h.message
    );
    assert_eq!(server.writes().len(), 3, "no approval after the failure");

    // The text refused: nothing went.
    let server = FakeServer::start().await;
    route_versions(&server);
    server.on(
        "POST",
        &format!("{MR}/notes"),
        403,
        json!({ "message": "403 Forbidden" }),
    );
    let e = gitlab_of(&server)
        .review(&repo(), 7, &the_review())
        .await
        .unwrap_err();
    assert!(format!("{e:#}").contains("Rien n'est parti."), "{e:#}");

    // Its lines out of place: nothing goes.
    let server = FakeServer::start().await;
    route_versions(&server);
    let mut stale = the_review();
    stale.commit = FIRST.into();
    let e = gitlab_of(&server)
        .review(&repo(), 7, &stale)
        .await
        .unwrap_err();
    assert_eq!(e.downcast_ref::<HttpError>().map(|h| h.status), Some(422));
    assert!(server.writes().is_empty());
}
