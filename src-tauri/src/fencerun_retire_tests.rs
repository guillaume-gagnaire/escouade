//! « Projet privé » sous Windows natif, le retrait (WB-5, ESC-713) : ce que la barrière a posé part quand un projet
//! n'est plus privé, quand il est retiré, quand plus aucun projet privé ne reste, et au démarrage pour ce qui a changé
//! pendant qu'Escouade était fermée ; « Réparer la barrière » ; `escouade --remove-barrier` du désinstalleur. Sur les
//! dossiers temporaires des tests seulement (la barrière demandée par `barrier_forced`).

use super::*;
use crate::core_tests::{fake_cli, harness, Harness};
use crate::fence_tests::{agent_of, project_in, work_account};
use escouade_model::barrier::{win, Register, PUBLIC_SID};
use std::sync::atomic::Ordering;

/// Si `path` porte une règle de refus, à lui ou héritée, pour l'ensemble `sid`.
fn denies(path: &Path, sid: &str) -> bool {
    win::aces(path)
        .unwrap()
        .iter()
        .any(|a| a.kind == 1 && a.sid == sid)
}

fn posed(h: &Harness) -> usize {
    Register::load(&h.core.data.barrier_register())
        .unwrap()
        .posed
        .len()
}

/// Deux projets privés, `vault` et `safe`, et `open` ; un agent de `open` sur un compte à lui, sa barrière posée.
async fn posed_for_open(
    name: &str,
) -> (
    Harness,
    crate::model::Project,
    PathBuf,
    crate::model::Project,
    PathBuf,
    String,
) {
    launcher().expect("cargo build --bin escouade-fence-run first");
    let h = harness(name);
    h.core.barrier_forced.store(true, Ordering::Relaxed);
    let (open, _) = project_in(&h, "open", false).await;
    let (vault, vault_dir) = project_in(&h, "vault", true).await;
    let (safe, safe_dir) = project_in(&h, "safe", true).await;
    std::fs::write(vault_dir.join("secret.txt"), "secret").unwrap();
    work_account(&h, EngineId::CLAUDE, fake_cli());
    let a = agent_of(&h, &open.id, EngineId::CLAUDE).await;
    h.core
        .under_barrier(
            &a,
            Program::Native(PathBuf::from(r"C:\outils\harness.exe")),
            EngineId::CLAUDE,
            Extra::default(),
        )
        .await
        .unwrap();
    assert!(denies(&vault_dir, PUBLIC_SID) && denies(&safe_dir, PUBLIC_SID));
    assert!(win::is_low(&h.core.data.agent_temp(&a)).unwrap());
    (h, vault, vault_dir, safe, safe_dir, a)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_project_no_longer_private_then_none_left_take_the_barrier_away() {
    let (h, vault, vault_dir, safe, safe_dir, a) = posed_for_open("wb5-private").await;
    let n = posed(&h);
    // Tout est encore voulu : rien ne part.
    h.core.barrier_catch_up_now("test").unwrap();
    assert_eq!(posed(&h), n);
    // `vault` n'est plus privé : sa règle part, celle de `safe` reste.
    let mut v = h.core.project(&vault.id).unwrap();
    v.private = false;
    h.core.update_project(v).unwrap();
    h.core.barrier_catch_up_now("test").unwrap();
    assert!(!denies(&vault_dir, PUBLIC_SID) && !denies(&vault_dir.join("secret.txt"), PUBLIC_SID));
    assert!(denies(&safe_dir, PUBLIC_SID));
    assert!(win::is_low(&h.core.data.agent_temp(&a)).unwrap());
    // Plus aucun projet privé : tout ce que le registre tenait part.
    let mut s = h.core.project(&safe.id).unwrap();
    s.private = false;
    h.core.update_project(s).unwrap();
    h.core.barrier_catch_up_now("test").unwrap();
    assert_eq!(posed(&h), 0);
    assert!(!denies(&safe_dir, PUBLIC_SID));
    assert!(!win::is_low(&h.core.data.agent_temp(&a)).unwrap());
    assert_eq!(
        std::fs::read_to_string(vault_dir.join("secret.txt")).unwrap(),
        "secret"
    );
    h.core.stop_for_good();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_project_removed_loses_its_rules_and_the_start_catches_up() {
    let (h, _vault, vault_dir, safe, safe_dir, _a) = posed_for_open("wb5-removed").await;
    h.core.remove_project(&safe.id, true).await.unwrap();
    h.core.barrier_catch_up_now("test").unwrap();
    assert!(
        !denies(&safe_dir, PUBLIC_SID),
        "the rule of a removed project stays"
    );
    assert!(denies(&vault_dir, PUBLIC_SID));

    // Un registre en retard (un retrait d'avant interrompu, un projet changé Escouade fermée) : le démarrage le rattrape.
    let reg = h.core.data.barrier_register();
    let mut r = Register::load(&reg).unwrap();
    r.record(escouade_model::barrier::Posed::Deny {
        path: safe_dir.clone(),
        sid: PUBLIC_SID.into(),
        scope: escouade_model::barrier::Scope::Tree,
        owner_rights: false,
        at: 0,
    });
    r.save(&reg).unwrap();
    let before = posed(&h);
    h.core.barrier_catch_up_now("start").unwrap();
    assert_eq!(posed(&h), before - 1);
    h.core.stop_for_good();
}

#[tokio::test(flavor = "multi_thread")]
async fn repair_and_the_uninstaller_s_command() {
    let (h, _vault, vault_dir, _safe, safe_dir, _a) = posed_for_open("wb5-repair").await;
    // Un fichier déplacé profond dans un dossier refusé : « Réparer la barrière » lui rend la règle.
    std::fs::create_dir_all(vault_dir.join("src")).unwrap();
    let outside = h.dir.join("dehors.txt");
    std::fs::write(&outside, "x").unwrap();
    let moved = vault_dir.join("src").join("deplace.txt");
    std::fs::rename(&outside, &moved).unwrap();
    // `src` est né après la pose : il a la règle héritée ; le fichier déplacé, non.
    assert!(!denies(&moved, PUBLIC_SID));
    let r = h.core.barrier_repair().unwrap();
    assert!(r.failed.is_empty(), "{r:?}");
    assert!(r.paths >= 2 && r.objects > 0, "{r:?}");
    assert!(denies(&moved, PUBLIC_SID));

    // Le désinstalleur : tout ce que le registre tient part, rien d'autre.
    assert_eq!(remove_all_cli(h.core.data.root()), 0);
    assert_eq!(posed(&h), 0);
    assert!(
        !denies(&vault_dir, PUBLIC_SID)
            && !denies(&safe_dir, PUBLIC_SID)
            && !denies(&moved, PUBLIC_SID)
    );
    h.core.stop_for_good();
}
