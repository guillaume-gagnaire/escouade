//! « Envoyer sur un serveur… » (ESC-8): a project of a computer and its Kanban sent to a server. The computer is a core
//! of the tests (`harness`), the server a headless core serving the remote API (`served`): the clone (its `origin`, on
//! its branch, with the server's own keys, here an `insteadOf` toward a bare repository), the project found again, the
//! refusal of access then the retry, the bundle, the settings copied, the Kanban (its keys, criteria, dependencies,
//! joined files, the user's identity, launchable by the server's autopilot, nothing written in the repository),
//! « Déplacer » and « Copier », « Déjà sur », a phone refused.

use crate::core_tests::{git, harness, Harness};
use crate::headless::Headless;
use crate::model::*;
use crate::receiveproject::{self, Arrived, Incoming};
use crate::remoteapi::proto::ToClient;
use crate::remoteapi::{self, codes};
use crate::remoteapi_tests::{code_of, served, Client};
use crate::sendproject::{self, Part, SentTicket};
use crate::tickets::TicketDraft;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

const ORIGIN: &str = "https://git.example.invalid/acme/demo.git";

/// The value of a reply, or a panic with its error.
fn ok_of(reply: &ToClient) -> Value {
    match reply {
        ToClient::Reply { ok: Some(v), .. } => v.clone(),
        ToClient::Reply {
            ok: None,
            error: None,
            ..
        } => Value::Null,
        other => panic!("{other:?}"),
    }
}

/// A bare repository of `repo` (its `main` and a branch `feature` with a commit of its own), as `origin` would be.
fn bare_of(h: &Harness, repo: &Path) -> PathBuf {
    let bare = h.dir.join("origin.git");
    git(
        &h.dir,
        &[
            "init",
            "-q",
            "--bare",
            "-b",
            "main",
            &bare.to_string_lossy(),
        ],
    );
    git(repo, &["remote", "add", "origin", ORIGIN]);
    git(
        repo,
        &[
            "config",
            &format!(
                "url.{}.insteadOf",
                bare.to_string_lossy().replace('\\', "/")
            ),
            ORIGIN,
        ],
    );
    git(repo, &["push", "-q", "-u", "origin", "main"]);
    git(repo, &["switch", "-q", "-c", "feature"]);
    std::fs::write(repo.join("feature.txt"), "on feature\n").unwrap();
    git(repo, &["add", "-A"]);
    git(repo, &["commit", "-qm", "feature"]);
    git(repo, &["push", "-q", "-u", "origin", "feature"]);
    bare
}

/// The server's `-c` toward `bare` for the address `url`.
fn config(bare: &Path, url: &str) -> Vec<String> {
    vec![format!(
        "url.{}.insteadOf={url}",
        bare.to_string_lossy().replace('\\', "/")
    )]
}

/// What the window gives `receive_project`, the clone going into `parent/folder` (a folder of the test).
fn incoming(plan: &sendproject::Plan, parent: &Path, folder: &str) -> Incoming {
    Incoming {
        source: plan.project_id.clone(),
        origin: plan.origin.clone(),
        branch: plan.branch.clone(),
        bundle: None,
        parent: parent.to_string_lossy().to_string(),
        folder: folder.to_string(),
        name: plan.name.clone(),
        color: plan.color.clone(),
        settings: plan.settings.clone(),
    }
}

/// A folder name of its own.
fn unique(name: &str) -> String {
    format!("esc8-{name}-{}", new_id())
}

fn remove_clone(server: &Headless, id: &str) {
    if let Ok(p) = server.core.project(id) {
        let _ = std::fs::remove_dir_all(&p.path);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_server_clones_the_origin_on_its_branch_with_the_settings_of_the_computer_and_finds_it_again(
) {
    let h = harness("send-clone");
    let (p, repo) = h.project(false).await;
    let bare = bare_of(&h, &repo);
    // The computer's settings: some go (name, colour, harness, board's model, private, parts), its account does not.
    {
        let mut projects = h.core.projects.write();
        let q = projects.iter_mut().find(|x| x.id == p.id).unwrap();
        q.color = "oklch(0.7 0.1 200)".into();
        q.private = true;
        q.board.model = "opus".into();
        q.board.prefix = "DEM".into();
        q.board.next_number = 42;
        q.account = "an-account-of-this-computer".into();
        q.engine = Some(EngineId::CODEX);
    }
    let plan = h.core.send_plan(&p.id).await.unwrap();
    assert_eq!(plan.origin.as_deref(), Some(ORIGIN));
    assert_eq!(plan.branch, "feature");
    assert_eq!((plan.ahead, plan.unpublished, plan.dirty), (0, false, 0));
    assert!(plan.settings.get("account").is_none(), "{}", plan.settings);
    assert_eq!(plan.settings["private"], json!(true));

    let (_d, server, api, _token) = served("send-clone-server").await;
    let probe = server
        .core
        .receive_probe(plan.origin.as_deref(), &p.id, &plan.name)
        .await
        .unwrap();
    assert!(probe.existing.is_none());
    let folder = unique("clone");
    let arrived = server
        .core
        .receive_project(incoming(&plan, &h.dir, &folder), &config(&bare, ORIGIN))
        .await
        .unwrap();
    let Arrived::Ok { project } = arrived else {
        panic!("{arrived:?}")
    };
    let made = server.core.project(&project.id).unwrap();
    assert_eq!(crate::git::current_branch(&made.path).await, "feature");
    assert!(Path::new(&made.path).join("feature.txt").is_file());
    assert_eq!(made.name, p.name);
    assert_eq!(made.color, "oklch(0.7 0.1 200)");
    assert!(made.private);
    assert_eq!(made.board.model, "opus");
    assert_eq!(made.board.prefix, "DEM");
    assert_eq!(made.board.next_number, 42);
    assert_eq!(made.engine, Some(EngineId::CODEX));
    assert_eq!(made.account, "", "the accounts don't follow");

    // « Déjà sur {serveur} »: found again by its origin, whatever its form (ssh here), by another computer too.
    let again = server
        .core
        .receive_probe(
            Some("git@git.example.invalid:acme/demo.git"),
            "another",
            "demo",
        )
        .await
        .unwrap();
    assert_eq!(again.existing.map(|e| e.id), Some(made.id.clone()));
    // Journaled.
    let journal =
        std::fs::read_to_string(receiveproject::journal_file(server.core.data.root())).unwrap();
    assert!(journal.contains("\"event\":\"project\""), "{journal}");
    remove_clone(&server, &made.id);
    drop(api);
    server.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refused_access_names_the_host_whose_keys_to_set_then_the_retry_clones() {
    let h = harness("send-access");
    let (p, repo) = h.project(false).await;
    let bare = bare_of(&h, &repo);
    let ssh = "git@git.example.invalid:acme/demo.git";
    git(&repo, &["remote", "set-url", "origin", ssh]);
    let plan = h.core.send_plan(&p.id).await.unwrap();
    let (_d, server, _api, _token) = served("send-access-server").await;
    let folder = unique("access");
    // No way there: refused as an access, the host and port said, nothing left in the folder.
    let nowhere = h.dir.join("nowhere.git");
    let refused = server
        .core
        .receive_project(incoming(&plan, &h.dir, &folder), &config(&nowhere, ssh))
        .await
        .unwrap();
    match &refused {
        Arrived::NoAccess {
            host, port, ssh, ..
        } => {
            assert_eq!(
                (host.as_str(), *port, *ssh),
                ("git.example.invalid", 22, true)
            );
        }
        other => panic!("{other:?}"),
    }
    assert!(server.core.projects.read().is_empty());
    // « Réessayer » once the keys are set: cloned.
    let arrived = server
        .core
        .receive_project(incoming(&plan, &h.dir, &folder), &config(&bare, ssh))
        .await
        .unwrap();
    let Arrived::Ok { project } = arrived else {
        panic!("{arrived:?}")
    };
    remove_clone(&server, &project.id);
    server.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_repository_without_origin_goes_as_a_bundle_by_the_api() {
    let h = harness("send-bundle");
    let (p, repo) = h.project(false).await;
    git(&repo, &["switch", "-q", "-c", "dev"]);
    std::fs::write(repo.join("dev.txt"), "dev\n").unwrap();
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-qm", "dev"]);
    let plan = h.core.send_plan(&p.id).await.unwrap();
    assert_eq!(plan.origin, None);
    let bytes = h.core.send_bundle(&p.id).await.unwrap();
    assert!(bytes.starts_with(b"# v"));

    let (_d, server, api, token) = served("send-bundle-server").await;
    let mut laptop = Client::connect(&api, &token).await;
    // Something else than a bundle: refused.
    let refused = laptop
        .call_body("receive_bundle", json!({}), &[], b"not a bundle")
        .await;
    assert!(format!("{refused:?}").contains("bundle"), "{refused:?}");
    let handle = ok_of(
        &laptop
            .call_body("receive_bundle", json!({}), &[("x-name", "bundle")], &bytes)
            .await,
    );
    let mut inc = incoming(&plan, &h.dir, "bundled");
    inc.bundle = handle.as_str().map(str::to_string);
    let arrived = ok_of(
        &laptop
            .call(
                "receive_project",
                json!({ "incoming": serde_json::to_value(RawIncoming(&inc)).unwrap() }),
            )
            .await,
    );
    assert_eq!(arrived["outcome"], "ok", "{arrived}");
    let id = arrived["project"]["id"].as_str().unwrap().to_string();
    let made = server.core.project(&id).unwrap();
    assert_eq!(crate::git::current_branch(&made.path).await, "dev");
    assert!(Path::new(&made.path).join("dev.txt").is_file());
    assert!(
        crate::git::remotes(&made.path).await.is_empty(),
        "the bundle's remote is gone"
    );
    // Found again by where it came from (it has no origin).
    let again = server
        .core
        .receive_probe(None, &p.id, &plan.name)
        .await
        .unwrap();
    // The window of the server is not the computer's device: found by the device that sent it alone.
    assert!(again.existing.is_none());
    let probe = ok_of(
        &laptop
            .call(
                "receive_probe",
                json!({ "origin": null, "source": p.id, "name": plan.name }),
            )
            .await,
    );
    assert_eq!(probe["existing"]["id"], json!(id));
    remove_clone(&server, &id);
    server.stop();
}

/// `Incoming` as JSON (it is only read).
struct RawIncoming<'a>(&'a Incoming);

impl serde::Serialize for RawIncoming<'_> {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let i = self.0;
        json!({
            "source": i.source, "origin": i.origin, "branch": i.branch, "bundle": i.bundle,
            "parent": i.parent, "folder": i.folder, "name": i.name, "color": i.color, "settings": i.settings,
        })
        .serialize(s)
    }
}

/// The autopilot of a project switched off (it is on by default): the tickets stay where the test puts them.
fn no_autopilot(core: &crate::core::Core, id: &str) {
    if let Some(p) = core.projects.write().iter_mut().find(|x| x.id == id) {
        p.board.autopilot = false;
    }
}

/// A ticket of the computer, with an image and a joined file.
async fn tickets_of(h: &Harness, p: &Project) -> (Ticket, Ticket, Ticket, Ticket) {
    no_autopilot(&h.core, &p.id);
    let first = h
        .core
        .ticket_create(
            &p.id,
            crate::tickets_tests::draft("Premier", &["compile", "teste"], 5),
        )
        .await
        .unwrap();
    let second = h
        .core
        .ticket_create(
            &p.id,
            TicketDraft {
                after: vec![first.id.clone()],
                description: "après le premier".into(),
                ..crate::tickets_tests::draft("Second", &["marche"], 3)
            },
        )
        .await
        .unwrap();
    let doing = h
        .core
        .ticket_create(&p.id, crate::tickets_tests::draft("En cours", &[], 5))
        .await
        .unwrap();
    let done = h
        .core
        .ticket_create(&p.id, crate::tickets_tests::draft("Fini", &[], 5))
        .await
        .unwrap();
    // Its image and its file, as the form leaves them.
    let dir = h.core.data.ticket_dir(&first.id);
    std::fs::create_dir_all(dir.join("files").join("u1")).unwrap();
    std::fs::write(dir.join("a1b2c3.png"), b"\x89PNG\r\n\x1a\nimage").unwrap();
    std::fs::write(dir.join("files").join("u1").join("notes.txt"), b"des notes").unwrap();
    h.core
        .edit_ticket(&first.id, |t| {
            t.images = vec![TicketImage {
                name: "capture.png".into(),
                media_type: "image/png".into(),
                file: "a1b2c3.png".into(),
            }];
            t.files = vec![TicketFile {
                name: "notes.txt".into(),
                file: "u1/notes.txt".into(),
                size: 9,
            }];
            Ok(())
        })
        .unwrap();
    h.core
        .edit_ticket(&doing.id, |t| {
            t.column = Column::Doing;
            t.started_at = Some(now_ms());
            Ok(())
        })
        .unwrap();
    h.core
        .edit_ticket(&done.id, |t| {
            t.column = Column::Done;
            Ok(())
        })
        .unwrap();
    (
        h.ticket(&first.id),
        h.ticket(&second.id),
        h.ticket(&doing.id),
        h.ticket(&done.id),
    )
}

#[tokio::test(flavor = "multi_thread")]
async fn the_kanban_goes_by_the_api_as_the_user_s_own_with_its_keys_criteria_dependencies_and_files(
) {
    let h = harness("send-board");
    let (p, repo) = h.project(false).await;
    let (first, second, doing, done) = tickets_of(&h, &p).await;
    let plan = h.core.send_plan(&p.id).await.unwrap();
    assert_eq!(
        (plan.counts.todo, plan.counts.doing, plan.counts.done),
        (2, 1, 1)
    );
    assert_eq!(plan.attachments, 2);
    assert!(!plan.identity.id.is_empty());

    let (_d, server, api, token) = served("send-board-server").await;
    // The server's own project of the same repository (a clone made by hand, as the user's was).
    let clone = h.dir.join(unique("srv"));
    git(
        &h.dir,
        &[
            "clone",
            "-q",
            &repo.to_string_lossy(),
            &clone.to_string_lossy(),
        ],
    );
    let (target, _) = server
        .core
        .add_project(
            &clone.to_string_lossy(),
            "demo",
            "x",
            false,
            None,
            false,
            None,
        )
        .await
        .unwrap();
    no_autopilot(&server.core, &target.id);
    // The server's identity drawn at random (no git e-mail there), as a fresh server's is.
    server.core.settings.write().user_id = "0badc0de".into();
    let mut laptop = Client::connect(&api, &token).await;
    let export = h
        .core
        .send_export(&p.id, &[Part::Todo, Part::Doing, Part::Review])
        .unwrap();
    assert_eq!(export.tickets.len(), 3, "« Fait » not asked");
    assert!(export.tickets.iter().all(|s| s.ticket.id != done.id));
    let arrived = ok_of(
        &laptop
            .call(
                "receive_board",
                json!({ "projectId": target.id, "tickets": export.tickets, "identity": plan.identity }),
            )
            .await,
    );
    assert_eq!(arrived["made"].as_array().unwrap().len(), 3, "{arrived}");
    assert_eq!(arrived["identity"], json!(true), "{arrived}");
    // The user's identity: the server's user is the computer's.
    assert_eq!(server.core.settings.read().user_id, plan.identity.id);

    let on_server: Vec<Ticket> = server
        .core
        .tickets
        .read()
        .iter()
        .filter(|t| t.project_id == target.id)
        .cloned()
        .collect();
    let by_key = |k: &str| on_server.iter().find(|t| t.key == k).cloned().unwrap();
    let a = by_key(&first.key);
    let b = by_key(&second.key);
    let c = by_key(&doing.key);
    assert_eq!(a.title, "Premier");
    assert_eq!(
        a.criteria
            .iter()
            .map(|c| c.text.as_str())
            .collect::<Vec<_>>(),
        ["compile", "teste"]
    );
    assert_eq!(b.after, vec![a.id.clone()], "its dependency made ours");
    assert_eq!(b.description, "après le premier");
    assert_eq!(b.max_loops, 3);
    assert_eq!(c.column, Column::Doing);
    assert!(
        c.blocked.is_some() && c.agent_id.is_none(),
        "it arrives stopped"
    );
    assert!(on_server
        .iter()
        .all(|t| t.shared.is_none() && t.team.is_none() && t.sent_to.is_none()));
    // The keys go on after the highest one.
    let next = server.core.project(&target.id).unwrap().board.next_number;
    assert!(
        next > first
            .key
            .rsplit('-')
            .next()
            .unwrap()
            .parse::<u32>()
            .unwrap()
    );

    // The joined files, raw, each by the ticket made there.
    let files = arrived["files"].as_array().unwrap();
    assert_eq!(files.len(), 2, "{arrived}");
    for f in files {
        let bytes = h
            .core
            .send_file(
                &p.id,
                f["source"].as_str().unwrap(),
                f["file"].as_str().unwrap(),
            )
            .unwrap();
        let r = laptop
            .call_body(
                "receive_file",
                json!({}),
                &[
                    ("x-ticket", f["ticket"].as_str().unwrap()),
                    ("x-file", f["file"].as_str().unwrap()),
                ],
                &bytes,
            )
            .await;
        ok_of(&r);
    }
    let dir = server.core.data.ticket_dir(&a.id);
    assert_eq!(
        std::fs::read(dir.join("a1b2c3.png")).unwrap(),
        b"\x89PNG\r\n\x1a\nimage"
    );
    assert_eq!(
        std::fs::read(dir.join("files").join("u1").join("notes.txt")).unwrap(),
        b"des notes"
    );
    // A file it does not list, or one there already: refused.
    let refused = laptop
        .call_body(
            "receive_file",
            json!({}),
            &[("x-ticket", &a.id), ("x-file", "../../escape.png")],
            b"x",
        )
        .await;
    assert!(
        matches!(refused, ToClient::Reply { error: Some(_), .. }),
        "{refused:?}"
    );
    let twice = laptop
        .call_body(
            "receive_file",
            json!({}),
            &[("x-ticket", &a.id), ("x-file", "a1b2c3.png")],
            b"x",
        )
        .await;
    assert!(
        matches!(twice, ToClient::Reply { error: Some(_), .. }),
        "{twice:?}"
    );

    // Nothing of the Kanban in the repository: no file of tickets.
    assert!(!clone.join(".escouade").join("tickets").exists());
    assert!(!repo.join(".escouade").join("tickets").exists());

    // Launchable by the server's autopilot: « À faire » first, the second after it.
    let mut board = server.core.project(&target.id).unwrap().board;
    board.autopilot = true;
    let tickets = server.core.tickets.read().clone();
    let starts = crate::board::to_start(&tickets, &target.id, &board, |_| false);
    assert!(starts.contains(&a.id), "{starts:?}");
    assert!(!starts.contains(&b.id), "it waits for the first");

    // « Envoyer seulement le Kanban » again: the keys there already are left as they are.
    let again = ok_of(
        &laptop
            .call(
                "receive_board",
                json!({ "projectId": target.id, "tickets": export.tickets, "identity": plan.identity }),
            )
            .await,
    );
    assert_eq!(again["made"].as_array().unwrap().len(), 0, "{again}");
    assert_eq!(again["already"].as_array().unwrap().len(), 3, "{again}");
    let _ = std::fs::remove_dir_all(&clone);
    server.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn move_marks_the_tickets_here_and_they_no_longer_start_while_copy_leaves_them() {
    let h = harness("send-move");
    let (p, _repo) = h.project(false).await;
    let (first, second, _doing, _done) = tickets_of(&h, &p).await;
    // « Copier »: nothing marked (the window calls nothing more).
    let export = h.core.send_export(&p.id, &[Part::Todo]).unwrap();
    assert_eq!(export.tickets.len(), 2);
    assert!(h.ticket(&first.id).sent_to.is_none());
    // « Déplacer ».
    let ids: Vec<String> = export.tickets.iter().map(|s| s.ticket.id.clone()).collect();
    assert_eq!(
        h.core.send_mark(&p.id, &ids, "srv-1", "Travail").unwrap(),
        2
    );
    let t = h.ticket(&first.id);
    assert_eq!(t.sent_to.as_ref().map(|s| s.name.as_str()), Some("Travail"));
    let refused = h.core.ticket_start(&first.id).unwrap_err().to_string();
    assert!(refused.contains("Travail"), "{refused}");
    let mut board = h.core.project(&p.id).unwrap().board;
    board.autopilot = true;
    let tickets = h.core.tickets.read().clone();
    assert!(crate::board::to_start(&tickets, &p.id, &board, |_| false).is_empty());
    // Sent once, not again; the plan says so.
    let plan = h.core.send_plan(&p.id).await.unwrap();
    assert_eq!(plan.sent, 2);
    assert!(h
        .core
        .send_export(&p.id, &[Part::Todo])
        .unwrap()
        .tickets
        .is_empty());
    // « Reprendre ici ».
    assert!(h
        .core
        .ticket_take_back(&first.id)
        .unwrap()
        .sent_to
        .is_none());
    assert!(h.ticket(&second.id).sent_to.is_some());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_tickets_shared_through_the_repository_and_the_too_large_files_stay() {
    let h = harness("send-stays");
    let (p, _repo) = h.project(false).await;
    let (first, second, _, _) = tickets_of(&h, &p).await;
    h.core
        .edit_ticket(&second.id, |t| {
            t.shared = Some(Shared::default());
            Ok(())
        })
        .unwrap();
    // A file above the bound stays, and its name says it.
    let big = h
        .core
        .data
        .ticket_dir(&first.id)
        .join("files")
        .join("u1")
        .join("notes.txt");
    let f = std::fs::File::create(&big).unwrap();
    f.set_len(sendproject::MAX_FILE + 1).unwrap();
    let plan = h.core.send_plan(&p.id).await.unwrap();
    assert_eq!((plan.shared, plan.kept), (1, 1));
    let export = h.core.send_export(&p.id, &[Part::Todo]).unwrap();
    let sent: &SentTicket = &export.tickets[0];
    assert_eq!(export.tickets.len(), 1);
    assert_eq!(sent.kept, vec!["notes.txt".to_string()]);
    assert!(sent.ticket.files.is_empty());
    assert_eq!(sent.ticket.images.len(), 1);
    assert!(h.core.send_file(&p.id, &first.id, "u1/notes.txt").is_err());
    assert!(h
        .core
        .send_file(&p.id, &first.id, "../settings.json")
        .is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_phone_is_refused_every_gesture_of_the_send_and_a_computer_s_are_journaled() {
    let (_dir, h, api, token) = served("send-phone").await;
    let (_, phone_token) = api
        .devices()
        .add_as("Pixel", None, remoteapi::Scope::Phone, None)
        .unwrap();
    let mut phone = Client::connect(&api, &phone_token).await;
    for (cmd, args) in [
        (
            "receive_probe",
            json!({ "origin": ORIGIN, "source": "p", "name": "demo" }),
        ),
        (
            "receive_project",
            json!({ "incoming": { "origin": ORIGIN, "name": "demo" } }),
        ),
        (
            "receive_board",
            json!({ "projectId": "p", "tickets": [], "identity": { "id": "x", "name": "" } }),
        ),
        ("send_plan", json!({ "projectId": "p" })),
        (
            "send_export",
            json!({ "projectId": "p", "parts": ["todo"] }),
        ),
        (
            "send_mark",
            json!({ "projectId": "p", "ids": [], "server": "s", "name": "n" }),
        ),
    ] {
        let refused = phone.call(cmd, args).await;
        assert_eq!(code_of(&refused), Some(codes::SCOPE), "{cmd}: {refused:?}");
    }
    for cmd in ["receive_bundle", "receive_file"] {
        let refused = phone
            .call_body(cmd, json!({}), &[], b"# v2 git bundle\n")
            .await;
        assert_eq!(code_of(&refused), Some(codes::SCOPE), "{cmd}: {refused:?}");
    }
    assert!(!receiveproject::journal_file(h.core.data.root()).exists());
    // Refused again by the commands themselves, journaled, should the list let a phone through.
    let phone_id = api
        .devices()
        .list()
        .into_iter()
        .find(|d| d.name == "Pixel")
        .unwrap()
        .id;
    let refused = remoteapi::scoped_caller(remoteapi::Client::Remote(9), phone_id, async {
        h.core.receive_probe(None, "p", "demo").await
    })
    .await;
    assert!(refused.is_err());
    let journal =
        std::fs::read_to_string(receiveproject::journal_file(h.core.data.root())).unwrap();
    assert!(journal.contains("\"event\":\"refused\""), "{journal}");
    // A computer is served, and journaled.
    let mut laptop = Client::connect(&api, &token).await;
    let probe = laptop
        .call(
            "receive_probe",
            json!({ "origin": ORIGIN, "source": "p", "name": "demo" }),
        )
        .await;
    assert_eq!(code_of(&probe), None, "{probe:?}");
    let journal =
        std::fs::read_to_string(receiveproject::journal_file(h.core.data.root())).unwrap();
    assert!(journal.contains("\"event\":\"probe\""), "{journal}");
    h.stop();
}

#[test]
fn no_tool_of_the_mcp_server_sends_a_project_nor_a_kanban() {
    let src = [include_str!("mcp/tools.rs"), include_str!("mcp/act.rs")].concat();
    for name in [
        "send_plan",
        "send_export",
        "send_mark",
        "receive_board",
        "receive_project",
        "send_bundle",
        "receive_probe",
    ] {
        assert!(!src.contains(name), "{name} in the MCP server");
    }
}

#[test]
fn the_host_of_an_address_and_a_free_folder() {
    assert_eq!(
        receiveproject::host_of("git@github.com:acme/api.git"),
        ("github.com".into(), 22, true)
    );
    assert_eq!(
        receiveproject::host_of("ssh://git@Gitlab.example:2222/acme/api"),
        ("gitlab.example".into(), 2222, true)
    );
    assert_eq!(
        receiveproject::host_of("https://user@github.com/acme/api.git"),
        ("github.com".into(), 443, false)
    );
    let root = crate::paths::test_dir("send-free-folder");
    std::fs::create_dir_all(root.join("demo").join("src")).unwrap();
    std::fs::create_dir_all(root.join("empty")).unwrap();
    assert_eq!(receiveproject::free_folder(&root, "demo"), "demo-2");
    assert_eq!(receiveproject::free_folder(&root, "empty"), "empty");
    assert_eq!(
        receiveproject::free_folder(&root, "Mon projet!"),
        "Mon-projet"
    );
}

#[test]
fn the_settings_copied_are_the_list_s_alone() {
    let p = Project {
        id: "p1".into(),
        name: "demo".into(),
        path: "/here".into(),
        account: "acc".into(),
        remote_control: true,
        private: true,
        ..serde_json::from_value(json!({ "id": "x", "name": "x", "path": "x", "color": "c" }))
            .unwrap()
    };
    let copy = sendproject::settings_copy(&p);
    assert!(
        copy.get("account").is_none()
            && copy.get("remoteControl").is_none()
            && copy.get("path").is_none()
    );
    let there: Project = serde_json::from_value(
        json!({ "id": "s1", "name": "other", "path": "/srv/demo", "color": "z" }),
    )
    .unwrap();
    let mut evil = copy.clone();
    evil["path"] = json!("/etc");
    evil["id"] = json!("hijack");
    let made = sendproject::with_settings(&there, &evil).unwrap();
    assert_eq!((made.id.as_str(), made.path.as_str()), ("s1", "/srv/demo"));
    assert_eq!(made.name, "demo");
    assert!(made.private);
    assert!(!made.remote_control);
}
