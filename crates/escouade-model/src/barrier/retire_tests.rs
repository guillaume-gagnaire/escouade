//! Le retrait de la barrière (WB-5, ESC-713), sous Windows, dans des dossiers temporaires que chaque test retire : ce
//! qu'Escouade a posé part d'après son registre, et rien d'autre ; un dossier disparu est passé ; un retrait
//! interrompu reprend ; l'héritage est reposé sur ce qu'on a déplacé dans un dossier refusé.

use super::win::*;
use super::*;
use std::path::{Path, PathBuf};
use windows_sys::Win32::Security::Authorization::DENY_ACCESS;
use windows_sys::Win32::Security::{ACL, DACL_SECURITY_INFORMATION};

/// Un dossier temporaire à un test, retiré à la fin (même quand il échoue).
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        Scratch(escouade_base::testing::test_dir(&format!("esc713-{name}")))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn tree(root: &Path, n: usize) {
    for i in 0..n {
        let d = root.join(format!("d{}", i % 5));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join(format!("f{i}.txt")), "secret").unwrap();
    }
}

fn agent(sid: &str) -> Token {
    agent_token(&Sid::parse(sid).unwrap()).unwrap()
}

/// Si `path` porte une règle de refus (à lui ou héritée) pour `sid`.
fn denies(path: &Path, sid: &str) -> bool {
    aces(path)
        .unwrap()
        .iter()
        .any(|a| a.kind == 1 && a.sid == sid)
}

fn owner_rights(path: &Path) -> bool {
    aces(path)
        .unwrap()
        .iter()
        .any(|a| a.kind == 0 && !a.inherited() && a.sid == OWNER_RIGHTS)
}

/// Une ACE qu'Escouade n'a pas posée : un refus pour `sid`, hérité, ajouté au dossier `path` à la main.
fn foreign_deny(path: &Path, sid: &str) {
    let d = super::win::Descriptor::read(path, DACL_SECURITY_INFORMATION).unwrap();
    let s = Sid::parse(sid).unwrap();
    let new = with_entries(
        d.dacl(),
        &[entry(
            &s,
            FILE_WRITE_DATA,
            DENY_ACCESS,
            OBJECT_INHERIT_ACE | CONTAINER_INHERIT_ACE,
        )],
    )
    .unwrap();
    tree_set(
        path,
        DACL_SECURITY_INFORMATION,
        new.0 as *const ACL,
        std::ptr::null(),
        1,
        &mut |_| {},
    )
    .unwrap();
}

/// Une barrière : `refused` refusé à l'ensemble `sid`, `low` étiqueté « bas ».
fn barrier(sid: &str, refused: &Path, low: &[PathBuf]) -> Barrier {
    Barrier {
        sid: sid.to_string(),
        deny: vec![Deny {
            path: refused.to_path_buf(),
            scope: Scope::Tree,
            make: false,
        }],
        readable: Vec::new(),
        low: low.to_vec(),
    }
}

fn user_keeps_all(p: &Path) {
    let g = granted(p, &user_token().unwrap()).unwrap();
    assert_eq!(
        g & (FILE_READ_DATA | FILE_WRITE_DATA | WRITE_DAC),
        FILE_READ_DATA | FILE_WRITE_DATA | WRITE_DAC,
        "{}: {g:#x}",
        p.display()
    );
}

#[test]
fn the_retreat_takes_away_what_escouade_posed_and_nothing_else() {
    let s = Scratch::new("retrait");
    let sid = set_sid("projet-713", true);
    let refused = s.0.join("projet-prive");
    tree(&refused, 20);
    let file = s.0.join("data/mcp/ag.json");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "{}").unwrap();
    let worktree = s.0.join("worktree");
    tree(&worktree, 3);
    let already_low = s.0.join("deja-bas");
    std::fs::create_dir_all(&already_low).unwrap();
    let register = s.0.join("data/barrier/posed.json");

    // Ce qu'Escouade n'a pas posé : un refus pour un SID que personne ne porte, et un pour un SID d'ensemble
    // d'Escouade que le registre ne tient pas ; une étiquette « bas » d'avant.
    let stranger = "S-1-9-713-1";
    let other_set = set_sid("projet-713-autre", true);
    foreign_deny(&refused, stranger);
    foreign_deny(&refused, &other_set);
    label_low(&already_low, &mut |_| {}).unwrap();

    let mut b = barrier(&sid, &refused, &[worktree.clone(), already_low.clone()]);
    b.deny.push(Deny {
        path: file.parent().unwrap().to_path_buf(),
        scope: Scope::Tree,
        make: false,
    });
    b.readable.push(file.clone());
    pose(&b, &register, &mut |_| {}).unwrap();
    let a = agent(&sid);
    let inside = refused.join("d2/f2.txt");
    assert_eq!(granted(&inside, &a).unwrap(), 0);
    assert!(owner_rights(&refused) && is_low(&worktree).unwrap());
    let posed = Register::load(&register).unwrap().posed.len();
    assert!(posed >= 4, "{posed}");

    // Plus aucun projet privé : tout ce que le registre tient part.
    // L'avancée : un appel par chemin propagé (ESC-72), avec ce qu'il comptait d'objets.
    let mut seen = 0u64;
    let r = retire(&register, Wanted::nothing, &mut |p| seen += p.total).unwrap();
    assert!(r.failed.is_empty(), "{r:#?}");
    assert!(
        r.removed.contains(&refused) && r.removed.contains(&worktree),
        "{r:#?}"
    );
    assert!(seen >= 20, "{seen}");
    assert!(Register::load(&register).unwrap().posed.is_empty());
    // L'ensemble lit de nouveau, dessous compris ; l'ACE `OWNER RIGHTS` qu'Escouade avait ajoutée est partie.
    assert!(!denies(&refused, &sid) && !denies(&inside, &sid));
    assert!(!owner_rights(&refused));
    assert_ne!(granted(&inside, &a).unwrap() & FILE_READ_DATA, 0);
    // La lecture accordée au fichier est partie avec le refus de son dossier.
    assert!(!aces(&file).unwrap().iter().any(|x| x.sid == sid));
    // Les ACE étrangères restent, sur le dossier et héritées dessous.
    for p in [&refused, &inside] {
        assert!(denies(p, stranger), "{}", p.display());
        assert!(denies(p, &other_set), "{}", p.display());
    }
    // L'étiquette posée par Escouade est retirée, dessous compris ; celle d'avant reste.
    assert!(!is_low(&worktree).unwrap() && !is_low(&worktree.join("d0/f0.txt")).unwrap());
    assert!(is_low(&already_low).unwrap());
    // L'utilisateur a tout, avant comme après.
    user_keeps_all(&refused);
    user_keeps_all(&inside);
    // Rien de plus à retirer.
    assert_eq!(
        retire(&register, Wanted::nothing, &mut |_| {}).unwrap(),
        Retired::default()
    );
}

#[test]
fn the_label_found_before_is_put_back() {
    let s = Scratch::new("etiquette");
    let sid = set_sid("projet-713-et", true);
    let refused = s.0.join("refuse");
    std::fs::create_dir_all(&refused).unwrap();
    let low = s.0.join("bas");
    std::fs::create_dir_all(&low).unwrap();
    let register = s.0.join("data/barrier/posed.json");
    // Une étiquette « moyenne » à lui, d'avant la barrière.
    let medium = "S:(ML;OICI;NW;;;ME)";
    let mut reg = Register::load(&register).unwrap();
    reg.record(Posed::Low {
        path: low.clone(),
        was: Some(medium.into()),
        at: 0,
    });
    reg.save(&register).unwrap();
    label_low(&low, &mut |_| {}).unwrap();
    pose(&barrier(&sid, &refused, &[]), &register, &mut |_| {}).unwrap();
    retire(&register, Wanted::nothing, &mut |_| {}).unwrap();
    assert!(!is_low(&low).unwrap());
    assert!(
        label(&low).unwrap().is_some_and(|l| l.contains(";ME)")),
        "{:?}",
        label(&low)
    );
}

#[test]
fn a_project_no_longer_private_loses_its_set_s_rules_and_keeps_the_others() {
    let s = Scratch::new("garde");
    let gone = set_sid("projet-713-plus-prive", true);
    let kept = set_sid("projet-713-encore", true);
    let refused = s.0.join("commun");
    tree(&refused, 6);
    let register = s.0.join("data/barrier/posed.json");
    let b_gone = barrier(&gone, &refused, &[]);
    let b_kept = barrier(&kept, &refused, &[]);
    pose(&b_gone, &register, &mut |_| {}).unwrap();
    pose(&b_kept, &register, &mut |_| {}).unwrap();
    assert!(denies(&refused, &gone) && denies(&refused, &kept));

    // L'ensemble `gone` n'a plus d'agent : sa règle part, celle de `kept` reste avec `OWNER RIGHTS`.
    let r = retire(
        &register,
        || {
            let mut w = Wanted::nothing();
            w.add(&b_kept);
            w
        },
        &mut |_| {},
    )
    .unwrap();
    assert_eq!(r.removed, vec![refused.clone()]);
    assert!(!denies(&refused, &gone) && denies(&refused, &kept));
    assert!(
        owner_rights(&refused),
        "OWNER RIGHTS must stay with the rule left"
    );
    assert_eq!(
        granted(&refused.join("d1/f1.txt"), &agent(&kept)).unwrap(),
        0
    );
    let reg = Register::load(&register).unwrap();
    assert!(matches!(
        reg.posed.as_slice(),
        [Posed::Deny { owner_rights: true, sid, .. }] if *sid == kept
    ));
    // Puis plus rien : `OWNER RIGHTS` part avec la dernière.
    retire(&register, Wanted::nothing, &mut |_| {}).unwrap();
    assert!(!denies(&refused, &kept) && !owner_rights(&refused));
}

#[test]
fn a_folder_gone_or_moved_is_passed_and_the_register_cleaned() {
    let s = Scratch::new("parti");
    let sid = set_sid("projet-713-parti", true);
    let gone = s.0.join("retire");
    let moved = s.0.join("deplace");
    tree(&gone, 2);
    tree(&moved, 2);
    let register = s.0.join("data/barrier/posed.json");
    let mut b = barrier(&sid, &gone, &[]);
    b.deny.push(Deny {
        path: moved.clone(),
        scope: Scope::Tree,
        make: false,
    });
    pose(&b, &register, &mut |_| {}).unwrap();
    std::fs::remove_dir_all(&gone).unwrap();
    std::fs::rename(&moved, s.0.join("ailleurs")).unwrap();
    let r = retire(&register, Wanted::nothing, &mut |_| {}).unwrap();
    assert!(r.failed.is_empty(), "{r:#?}");
    assert_eq!(r.gone.len(), 2, "{r:#?}");
    assert!(Register::load(&register).unwrap().posed.is_empty());
}

#[test]
fn an_interrupted_retreat_picks_up_at_the_next_one() {
    let s = Scratch::new("reprise");
    let sid = set_sid("projet-713-reprise", true);
    let refused = s.0.join("gros");
    tree(&refused, 60);
    let register = s.0.join("data/barrier/posed.json");
    pose(&barrier(&sid, &refused, &[]), &register, &mut |_| {}).unwrap();
    // Arrêté entre le retrait de la règle et le registre récrit (Escouade fermée pendant le retrait) : la propagation
    // passe par un seul `SetNamedSecurityInfoW` (ESC-72), l'avancée vient après, et l'arrêt la coupe là.
    let stopped = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        retire(&register, Wanted::nothing, &mut |_| panic!("arrêt"))
    }));
    assert!(stopped.is_err());
    assert_eq!(Register::load(&register).unwrap().posed.len(), 1);
    // Le rattrapage suivant finit : plus rien de refusé, même dessous.
    let r = retire(&register, Wanted::nothing, &mut |_| {}).unwrap();
    assert!(r.failed.is_empty(), "{r:#?}");
    assert!(Register::load(&register).unwrap().posed.is_empty());
    let a = agent(&sid);
    for i in 0..60 {
        let f = refused.join(format!("d{}/f{i}.txt", i % 5));
        assert!(!denies(&f, &sid), "{}", f.display());
        assert_ne!(granted(&f, &a).unwrap() & FILE_READ_DATA, 0);
    }
}

#[test]
fn what_is_moved_into_a_refused_folder_takes_its_rule_again() {
    let s = Scratch::new("heritage");
    let sid = set_sid("projet-713-heritage", true);
    let refused = s.0.join("prive");
    tree(&refused, 4);
    let outside = s.0.join("dehors");
    std::fs::create_dir_all(outside.join("dossier")).unwrap();
    std::fs::write(outside.join("fichier.txt"), "secret").unwrap();
    std::fs::write(outside.join("dossier/dedans.txt"), "secret").unwrap();
    std::fs::write(outside.join("profond.txt"), "secret").unwrap();
    let register = s.0.join("data/barrier/posed.json");
    let b = barrier(&sid, &refused, &[]);
    pose(&b, &register, &mut |_| {}).unwrap();
    let a = agent(&sid);

    // Déplacés depuis le même volume : ils gardent leur ACL, sans la règle.
    std::fs::rename(outside.join("fichier.txt"), refused.join("fichier.txt")).unwrap();
    std::fs::rename(outside.join("dossier"), refused.join("dossier")).unwrap();
    std::fs::rename(outside.join("profond.txt"), refused.join("d1/profond.txt")).unwrap();
    for p in ["fichier.txt", "dossier/dedans.txt", "d1/profond.txt"] {
        assert_ne!(
            granted(&refused.join(p), &a).unwrap() & FILE_READ_DATA,
            0,
            "{p}"
        );
    }

    // Au démarrage d'un agent : le haut de chaque chemin refusé.
    let fixed = reinherit(&b).unwrap();
    assert_eq!(fixed.len(), 2, "{fixed:?}");
    assert_eq!(granted(&refused.join("fichier.txt"), &a).unwrap(), 0);
    assert_eq!(granted(&refused.join("dossier/dedans.txt"), &a).unwrap(), 0);
    // Plus bas, c'est « Réparer la barrière » : tout le dossier, avec l'avancée.
    assert_ne!(
        granted(&refused.join("d1/profond.txt"), &a).unwrap() & FILE_READ_DATA,
        0
    );
    let mut seen = Vec::new();
    let r = repair(&register, &mut |p| seen.push((p.done, p.total))).unwrap();
    assert!(r.failed.is_empty(), "{r:#?}");
    assert_eq!(r.paths, vec![refused.clone()]);
    // L'avancée dit le chemin fait, avec ce qu'il comptait d'objets (le dossier, ses fichiers et ce qui est arrivé).
    assert!(
        matches!(seen.last(), Some(&(done, total)) if done == total && total >= 8),
        "{seen:?}"
    );
    assert!(r.objects >= 8, "{r:#?}");
    assert_eq!(granted(&refused.join("d1/profond.txt"), &a).unwrap(), 0);
    // L'utilisateur garde tout, et rien de plus à reprendre.
    for p in ["fichier.txt", "dossier/dedans.txt", "d1/profond.txt"] {
        user_keeps_all(&refused.join(p));
    }
    assert!(reinherit(&b).unwrap().is_empty());
}
