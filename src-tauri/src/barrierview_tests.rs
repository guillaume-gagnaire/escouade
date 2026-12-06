//! Ce que la fenêtre dit de la barrière de « Projet privé » sous Windows (WB-6) : « Barrière » seulement quand le cœur
//! dit qu'elle tient, la pose à l'allumage avec son avancée (W8), les mots d'un refus de Windows (W4).

use super::*;
use crate::core_tests::harness;
use crate::engine::{Fenced, Program};
use crate::fence_tests::project_in;
use std::path::PathBuf;
use std::sync::atomic::Ordering;

#[test]
fn a_refusal_of_windows_is_read_in_a_tools_words_in_english_and_in_french() {
    for refused in [
        "Access is denied.",
        "Accès refusé.",
        "bash: /c/Users/me/.npmrc: Permission denied",
        "Error: EPERM: operation not permitted, open 'C:\\x'",
        "Error: EACCES: permission denied, mkdir 'C:\\y'",
        "Set-Content : Access to the path 'C:\\x' is denied.",
        "System.UnauthorizedAccessException: …",
        "error: could not write (os error 5)",
    ] {
        assert!(refused_by_windows(refused), "{refused}");
    }
    for other in [
        "Exit code 1",
        "No such file or directory",
        "The user doesn't want to proceed with this tool use.",
        "",
    ] {
        assert!(!refused_by_windows(other), "{other}");
    }
}

#[test]
fn a_tool_refused_under_the_barrier_says_it_is_the_barrier_and_where_the_agent_writes() {
    let text = refused_notice(&[
        r"C:\p\wt".into(),
        r"C:\d\agent-temp\a1".into(),
        r"C:\d\claude\travail".into(),
    ]);
    assert_eq!(
        text,
        r"Windows a refusé cet accès : c’est la barrière de « Projet privé ». Sous Windows, cet agent n’écrit que dans son dossier (C:\p\wt), son dossier temporaire (C:\d\agent-temp\a1) et le dossier de son compte (C:\d\claude\travail), et ne lit pas les dossiers des autres projets."
    );
}

/// Never inferred: « Barrière » only when the core says the barrier holds for the project, harness by harness;
/// a pose refused for its agents (W3) is said with its gesture until a launch under the barrier poses it.
#[tokio::test]
async fn the_barrier_is_said_only_when_the_core_says_it_holds_for_the_project() {
    let h = harness("wb6-status");
    let (vault, vault_dir) = project_in(&h, "vault", true).await;
    // Elsewhere than native Windows (a test that does not ask for it): nothing to say.
    let s = h.core.barrier_status(&vault.id).unwrap();
    assert_eq!(
        s,
        BarrierStatus {
            applies: false,
            holds: false,
            refusal: None,
            take_ownership: None,
            harnesses: Vec::new(),
        }
    );

    h.core.barrier_forced.store(true, Ordering::Relaxed);
    let s = h.core.barrier_status(&vault.id).unwrap();
    assert!(s.applies);
    assert_eq!(s.holds, s.refusal.is_none());
    if crate::fencerun::launcher().is_none() {
        assert_eq!(
            s.refusal.as_deref(),
            Some(crate::fencerun::no_launcher_in(crate::i18n::Lang::Fr).as_str())
        );
    }
    // Escouade's eight harnesses: behind it, Copilot CLI not started (no network under the token).
    let kinds: Vec<(EngineId, &str)> = s.harnesses.iter().map(|x| (x.id, x.kind)).collect();
    assert_eq!(kinds.len(), 8, "{kinds:?}");
    for (id, kind) in kinds {
        let want = if id == EngineId::COPILOT {
            "refused"
        } else {
            "barrier"
        };
        assert_eq!(kind, want, "{id:?}");
    }
    assert!(h.core.barrier_status("absent").is_err());

    // A pose refused for an agent of the project (W3): kept, said with its gesture.
    let a = h.core.create_agent(&vault.id, None).await.unwrap().meta.id;
    let refused = Refusal::new(&vault_dir, Reason::NoAcl { fs: "exFAT".into() });
    h.core
        .barrier_noted(&a, &Err(anyhow::Error::new(refused.clone())));
    assert_eq!(
        h.core.barrier_refusals.lock().get(&vault.id),
        Some(&refused)
    );
    let s = h.core.barrier_status(&vault.id).unwrap();
    assert!(!s.holds);
    let said = s.refusal.unwrap();
    assert!(
        said.contains("ne peut pas tenir") && said.contains("Déplace le projet sur un volume NTFS"),
        "{said}"
    );
    // The agent's own refusal (its account is the user's harness's) is not the project's.
    h.core.barrier_refusals.lock().clear();
    let own = Refusal::new(&vault_dir, Reason::UserHarness);
    h.core.barrier_noted(&a, &Err(anyhow::Error::new(own)));
    assert!(h.core.barrier_refusals.lock().is_empty());
    // A launch under the barrier poses it: the project's refusal is forgotten.
    h.core
        .barrier_refusals
        .lock()
        .insert(vault.id.clone(), refused.clone());
    let fenced = Program::Fenced(Box::new(Fenced {
        program: PathBuf::from("claude"),
        launcher: PathBuf::from("escouade-fence-run"),
        config: PathBuf::from("run.json"),
        env: Vec::new(),
        path_first: Vec::new(),
        git_config: Vec::new(),
    }));
    h.core
        .barrier_noted(&a, &Ok(Program::Native("claude".into())));
    assert!(
        !h.core.barrier_refusals.lock().is_empty(),
        "kept unless posed"
    );
    h.core.barrier_noted(&a, &Ok(fenced));
    assert!(h.core.barrier_refusals.lock().is_empty());
    h.core.stop_for_good();
}

/// The barrier's events told the window (`UiEvent::Barrier`) for `project`.
fn barrier_events(h: &crate::core_tests::Harness, project: &str) -> Vec<serde_json::Value> {
    h.events
        .lock()
        .iter()
        .filter(|e| e["type"] == "barrier" && e["projectId"] == project)
        .cloned()
        .collect()
}

/// W8: « Projet privé » switched on, its pose starts at once and its end is told; never without the barrier.
#[tokio::test(flavor = "multi_thread")]
async fn switching_private_on_poses_the_barrier_at_once_and_tells_its_end() {
    let h = harness("wb6-pose");
    let (open, _) = project_in(&h, "open", false).await;
    let (other, _) = project_in(&h, "other", false).await;
    // Without the barrier: nothing posed, nothing told.
    let mut p = h.core.project(&open.id).unwrap();
    p.private = true;
    h.core.update_project(p.clone()).unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    assert!(barrier_events(&h, &open.id).is_empty());

    h.core.barrier_forced.store(true, Ordering::Relaxed);
    let mut q = h.core.project(&other.id).unwrap();
    q.private = true;
    h.core.update_project(q).unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    let end = loop {
        if let Some(e) = barrier_events(&h, &other.id)
            .into_iter()
            .find(|e| e["finished"] == true)
        {
            break e;
        }
        assert!(std::time::Instant::now() < deadline, "its end told");
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    };
    assert_eq!(end["refusal"], serde_json::Value::Null, "{end}");
    // Switched on again, saved again while private: posed once.
    let posed = barrier_events(&h, &other.id).len();
    let q = h.core.project(&other.id).unwrap();
    h.core.update_project(q).unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    assert_eq!(barrier_events(&h, &other.id).len(), posed);
    h.core.stop_for_good();
}

/// Under Windows, with an agent of a project on an account of its own: switched private, another project's folder is
/// refused to its set at once, the progress told path by path.
#[cfg(windows)]
#[tokio::test(flavor = "multi_thread")]
async fn under_windows_the_pose_at_the_switching_on_refuses_the_folder_and_tells_its_progress() {
    use crate::fence_tests::{agent_of, work_account};
    let h = harness("wb6-pose-win");
    h.core.barrier_forced.store(true, Ordering::Relaxed);
    let (open, _) = project_in(&h, "open", false).await;
    let (vault, vault_dir) = project_in(&h, "vault", false).await;
    std::fs::write(vault_dir.join("secret.txt"), "secret WB-6").unwrap();
    work_account(&h, EngineId::CLAUDE, crate::core_tests::fake_cli());
    agent_of(&h, &open.id, EngineId::CLAUDE).await;
    let mut p = h.core.project(&vault.id).unwrap();
    p.private = true;
    h.core.update_project(p).unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(120);
    let end = loop {
        if let Some(e) = barrier_events(&h, &vault.id)
            .into_iter()
            .find(|e| e["finished"] == true)
        {
            break e;
        }
        assert!(std::time::Instant::now() < deadline, "its end told");
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    };
    assert_eq!(end["refusal"], serde_json::Value::Null, "{end}");
    let progress: Vec<_> = barrier_events(&h, &vault.id)
        .into_iter()
        .filter(|e| e["finished"] == false)
        .collect();
    assert!(
        progress
            .iter()
            .any(|e| e["total"].as_u64().unwrap_or(0) > 0 && e["path"].is_string()),
        "{progress:?}"
    );
    // The public set is refused the private project's folder.
    let public =
        escouade_winfence::sid::Sid::parse(&escouade_model::barrier::set_sid(&open.id, false))
            .unwrap();
    let agent = escouade_model::barrier::win::agent_token(&public).unwrap();
    let granted =
        escouade_model::barrier::win::granted(&vault_dir.join("secret.txt"), &agent).unwrap();
    assert_eq!(
        granted & 1,
        0,
        "read refused to the public set: {granted:#x}"
    );
    assert!(
        h.core.barrier_status(&vault.id).unwrap().refusal.is_none()
            || crate::fencerun::launcher().is_none()
    );
    h.core.stop_for_good();
}

/// Each launch that the barrier refuses says why (two warm-ups, then the user's message): the same refusal right after
/// itself is said once, and said again after anything else (WB-7, ESC-718).
#[tokio::test]
async fn the_same_refusal_right_after_itself_is_said_once() {
    let h = harness("wb7-said-once");
    let (vault, _) = project_in(&h, "vault", true).await;
    let a = h.core.create_agent(&vault.id, None).await.unwrap().meta.id;
    let barrier_notes = |h: &crate::core_tests::Harness| {
        h.items(&a)
            .into_iter()
            .filter(|i| i["kind"] == "notice" && i["level"] == "barrier")
            .count()
    };
    for _ in 0..2 {
        h.core
            .with_agent(&a, |rt, fx| {
                rt.barrier_notice("La barrière ne peut pas tenir.", fx);
                Ok(())
            })
            .unwrap();
    }
    assert_eq!(barrier_notes(&h), 1);
    h.core
        .with_agent(&a, |rt, fx| {
            rt.notice("info", "autre chose", fx);
            rt.barrier_notice("La barrière ne peut pas tenir.", fx);
            rt.barrier_notice("Une autre raison.", fx);
            Ok(())
        })
        .unwrap();
    assert_eq!(barrier_notes(&h), 3);
    h.core.stop_for_good();
}

/// ESC-82: a pose refused because the Administrators group owns a folder offers « Prendre la propriété » for that
/// folder alone; the gesture gives it back to the user and forgets the refusal, any other path is refused.
#[cfg(windows)]
#[tokio::test]
async fn a_folder_of_the_administrators_group_offers_to_take_its_ownership_and_nothing_else() {
    crate::fencerun::launcher().expect(
        "escouade-fence-run.exe beside the tests: cargo build --bin escouade-fence-run (or --bins) first",
    );
    let h = harness("esc82-take-ownership");
    h.core.barrier_forced.store(true, Ordering::Relaxed);
    let (vault, vault_dir) = project_in(&h, "vault", true).await;
    let (_, other_dir) = project_in(&h, "other", false).await;
    let a = h.core.create_agent(&vault.id, None).await.unwrap().meta.id;
    // Nothing to take while no folder of the group is refused.
    assert_eq!(
        h.core.barrier_status(&vault.id).unwrap().take_ownership,
        None
    );
    let path = other_dir.to_string_lossy().into_owned();
    assert!(h.core.barrier_take_ownership(&vault.id, &path).is_err());

    let refused = Refusal::new(&other_dir, Reason::AdminsOwner { active: false });
    h.core
        .barrier_noted(&a, &Err(anyhow::Error::new(refused.clone())));
    let s = h.core.barrier_status(&vault.id).unwrap();
    assert!(!s.holds);
    assert_eq!(s.take_ownership.as_deref(), Some(path.as_str()));
    let said = s.refusal.unwrap();
    assert!(
        said.contains("groupe Administrateurs") && said.contains("« Prendre la propriété »"),
        "{said}"
    );
    // Only the folder shown: the project's own folder, or any other, is refused, and the refusal stays.
    let own = vault_dir.to_string_lossy().into_owned();
    assert!(h.core.barrier_take_ownership(&vault.id, &own).is_err());
    assert!(h
        .core
        .barrier_take_ownership(&vault.id, r"C:\Windows")
        .is_err());
    assert!(h.core.barrier_refusals.lock().contains_key(&vault.id));
    // The folder shown (here already the user's: Windows has nothing to change) is taken, the refusal forgotten.
    h.core.barrier_take_ownership(&vault.id, &path).unwrap();
    assert!(h.core.barrier_refusals.lock().is_empty());
    let s = h.core.barrier_status(&vault.id).unwrap();
    assert_eq!(s.take_ownership, None);
    assert!(s.holds, "{:?}", s.refusal);
    h.core.stop_for_good();
}
