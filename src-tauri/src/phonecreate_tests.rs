//! What the phone creates (MO-10, ESC-574): a clone followed on the core's machine (its progress pushed, kept, its end
//! and the project made of it, its failures said), and an agent made from the phone, never in Bypass, in its
//! conversation, with its first message.

use crate::bypass::BYPASS;
use crate::clones::{CloneJob, CloneState, ProjectOfClone};
use crate::core::Attachment;
use crate::core_tests::harness;
use crate::model::Settings;
use parking_lot::Mutex;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .expect("git runs");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn dir(path: &Path) -> PathBuf {
    std::fs::create_dir_all(path).unwrap();
    path.to_path_buf()
}

/// `path` as a `file://` address: git's pack protocol, which says its progress (a plain path is copied without it).
fn file_url(path: &Path) -> String {
    let p = path.to_string_lossy().replace('\\', "/");
    if p.starts_with('/') {
        format!("file://{p}")
    } else {
        format!("file:///{p}")
    }
}

/// A bare repository of a few files, and the `insteadOf` that clones an https address of no network from it.
fn repository(root: &Path, url: &str) -> String {
    let work = dir(&root.join("work"));
    git(&work, &["init", "-q", "-b", "main"]);
    git(&work, &["config", "user.email", "t@example.com"]);
    git(&work, &["config", "user.name", "T"]);
    for i in 0..20 {
        std::fs::write(work.join(format!("f{i}.txt")), format!("{i}\n").repeat(200)).unwrap();
    }
    git(&work, &["add", "."]);
    git(&work, &["commit", "-q", "-m", "init"]);
    let bare = root.join("api.git");
    git(
        root,
        &[
            "clone",
            "-q",
            "--bare",
            &work.to_string_lossy(),
            &bare.to_string_lossy(),
        ],
    );
    format!("url.{}.insteadOf={url}", file_url(&bare))
}

async fn ended(core: &crate::core::Core, id: &str) -> CloneJob {
    for _ in 0..600 {
        if let Some(j) = core.clone_jobs().into_iter().find(|j| j.id == id) {
            if j.state != CloneState::Running {
                return j;
            }
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("the clone {id} never ended: {:?}", core.clone_jobs());
}

#[tokio::test]
async fn a_clone_is_followed_its_steps_pushed_and_kept_then_its_project_made() {
    let h = harness("mo10-clone");
    let url = "https://git.example.test/acme/api.git";
    let config = repository(&h.dir, url);
    let parent = dir(&h.dir.join("projets"));
    let pushed: Arc<Mutex<Vec<CloneJob>>> = Arc::default();
    let sink = pushed.clone();
    let job = h
        .core
        .start_clone(
            url,
            &parent.to_string_lossy(),
            "",
            Some(ProjectOfClone {
                name: "api".into(),
                color: "oklch(0.72 0.12 250)".into(),
            }),
            vec![config.clone()],
            move |j| sink.lock().push(j.clone()),
        )
        .unwrap();
    assert_eq!(job.state, CloneState::Running);
    assert_eq!(job.name, "api");
    assert_eq!(PathBuf::from(&job.path), parent.join("api"));
    // Kept at once: a client that comes back reads it.
    assert!(h.core.clone_jobs().iter().any(|j| j.id == job.id));
    let end = ended(&h.core, &job.id).await;
    assert_eq!(end.state, CloneState::Ready, "{end:?}");
    assert_eq!(end.percent, 100);
    assert!(end.ended_at.is_some());
    // The project made of it, by its folder and name.
    let made = end.project_id.clone().expect("a project");
    let p = h.core.project(&made).unwrap();
    assert_eq!(p.name, "api");
    assert!(parent.join("api").join("f0.txt").is_file());
    // Pushed to the client: its end last, the share never going back.
    let pushed = pushed.lock().clone();
    assert_eq!(pushed.last().map(|j| j.state), Some(CloneState::Ready));
    assert!(pushed.windows(2).all(|w| w[0].percent <= w[1].percent));
    // git's progress heard and read, pushed as it came. The bytes received only when git says them: git 2.56 (the
    // runners of GitHub) says a quick local clone's « Receiving objects: 100% (22/22), done. » without them (ESC-72);
    // their reading is tested in `clones::tests`.
    assert!(
        pushed
            .iter()
            .any(|j| crate::clones::parse(&j.line).is_some()),
        "{pushed:?}"
    );
    assert!(end.received.is_none_or(|b| b > 0), "{end:?}");
    assert!(pushed.len() > 1, "{pushed:?}");

    // The same folder again: refused before git, nothing kept.
    let again = h
        .core
        .start_clone(
            url,
            &parent.to_string_lossy(),
            "api",
            None,
            vec![config],
            |_| {},
        )
        .unwrap_err()
        .to_string();
    assert!(again.contains("existe déjà"), "{again}");
    // An address that is no https or ssh one: refused at once.
    let bad = h
        .core
        .start_clone(
            "/srv/git/api.git",
            &parent.to_string_lossy(),
            "x",
            None,
            vec![],
            |_| {},
        )
        .unwrap_err()
        .to_string();
    assert!(bad.contains("ne se clone pas"), "{bad}");
    assert_eq!(h.core.clone_jobs().len(), 1);
}

#[tokio::test]
async fn a_clone_that_fails_says_why_and_leaves_no_folder() {
    let h = harness("mo10-clone-fails");
    let parent = dir(&h.dir.join("projets"));
    let missing = h
        .dir
        .join("nowhere.git")
        .to_string_lossy()
        .replace('\\', "/");
    let url = "https://git.example.test/acme/gone.git";
    let pushed: Arc<Mutex<Vec<CloneJob>>> = Arc::default();
    let sink = pushed.clone();
    let job = h
        .core
        .start_clone(
            url,
            &parent.to_string_lossy(),
            "",
            Some(ProjectOfClone {
                name: "gone".into(),
                color: "c".into(),
            }),
            vec![format!("url.{missing}.insteadOf={url}")],
            move |j| sink.lock().push(j.clone()),
        )
        .unwrap();
    let end = ended(&h.core, &job.id).await;
    assert_eq!(end.state, CloneState::Failed);
    let why = end.error.clone().unwrap();
    assert!(why.contains("échoué") || why.contains("pas accès"), "{why}");
    assert!(end.project_id.is_none());
    assert!(!parent.join("gone").exists());
    assert_eq!(
        pushed.lock().last().map(|j| j.state),
        Some(CloneState::Failed)
    );
    assert!(h.core.projects.read().iter().all(|p| p.name != "gone"));
}

#[test]
fn the_reasons_of_a_failed_clone_name_the_access_and_a_full_disk() {
    assert!(
        crate::serverfolders::clone_failure(true, "Permission denied (publickey)")
            .contains("n’a pas accès")
    );
    assert!(crate::serverfolders::clone_failure(
        false,
        "fatal: write error: No space left on device"
    )
    .contains("disque du serveur est plein"));
    assert!(crate::serverfolders::clone_failure(false, "fatal: bad").contains("a échoué"));
}

#[tokio::test]
async fn an_agent_made_from_the_phone_is_never_in_bypass_and_reads_its_conversation() {
    let h = harness("mo10-agent");
    let (p, _) = h.project(false).await;
    // The account's own mode is Bypass, allowed, and new agents open in a terminal: none of it from the phone.
    let mut s: Settings = h.core.settings.read().clone();
    s.allow_bypass = Some(true);

    s.terminal_view = true;
    for a in &mut s.accounts {
        a.default_mode = BYPASS.into();
    }
    h.core.save_settings(s).unwrap();

    let habits = h.core.agent_habits(&p.id).unwrap();
    assert_eq!(habits.mode, "default", "{habits:?}");
    assert!(!habits.modes.iter().any(|m| m == BYPASS), "{habits:?}");
    assert!(habits.refused.is_none());
    assert!(!habits.harness.is_empty());

    // A Bypass asked: refused, nothing made.
    let before = h.core.agent_views().len();
    let refused = h
        .core
        .launch_from_phone(&p.id, "Bonjour", Vec::new(), None, Some(BYPASS.into()))
        .await
        .unwrap_err()
        .to_string();
    assert!(refused.contains("au poste"), "{refused}");
    // An empty first message: refused, nothing made.
    let empty = h
        .core
        .launch_from_phone(&p.id, "   ", Vec::new(), None, None)
        .await
        .unwrap_err()
        .to_string();
    assert!(empty.contains("premier message"), "{empty}");
    assert_eq!(h.core.agent_views().len(), before);

    // Its account's Bypass asks instead; its conversation, not a terminal; its first message sent, with a text joined.
    let note = Attachment {
        name: "notes.txt".into(),
        media_type: "text/plain".into(),
        data: "à relire".into(),
    };
    let agent = h
        .core
        .launch_from_phone(&p.id, "  Ajoute l’export  ", vec![note], Some(false), None)
        .await
        .unwrap();
    let id = agent.meta.id.clone();
    assert_eq!(agent.meta.mode, "default");
    assert!(!agent.meta.terminal && !agent.meta.attached);
    h.wait("its first message answered", |h| {
        h.items(&id).iter().any(|i| i["kind"] == "turn") && !h.agent(&id).status.is_active()
    })
    .await;
    let user = h
        .items(&id)
        .into_iter()
        .find(|i| i["kind"] == "user")
        .unwrap();
    assert_eq!(user["text"], "Ajoute l’export");
    // A mode chosen among those offered goes as it is.
    let b = h
        .core
        .launch_from_phone(&p.id, "Relis", Vec::new(), None, Some("plan".into()))
        .await
        .unwrap();
    assert_eq!(b.meta.mode, "plan");
}
