//! The spec in the repository (ESC-256): its format read back as it was written, its paths kept inside the project (no
//! link, no way up), and the branch of the docs of before (ESC-848: read by the migration alone).

use crate::core_tests::{git, harness};
use crate::docs::*;
use crate::paths::{make_dir_link, make_file_link, test_dir};
use std::path::{Path, PathBuf};

fn space(name: &str) -> (Space, PathBuf) {
    let root = test_dir(name);
    (Space::new(&root), root)
}

/// One folder however it is spelt: git answers `C:/…/runneradmin/…`, the temporary folder
/// `C:…RUNNER~1…`.
pub(crate) fn same(a: &Path, b: &Path) -> bool {
    crate::paths::same_folder(&a.to_string_lossy(), &b.to_string_lossy())
}

/// Removes a link to a folder made by `make_dir_link`: a file for Unix, a folder for Windows.
fn remove_dir_link(link: &Path) {
    #[cfg(unix)]
    std::fs::remove_file(link).unwrap();
    #[cfg(windows)]
    std::fs::remove_dir(link).unwrap();
}

#[test]
fn a_page_reads_back_as_it_was_written() {
    let p = Page {
        path: "paiement/recu-fiscal".into(),
        title: "Reçu fiscal « à l’envoi »: \"oui\"".into(),
        subject: "paiement".into(),
        sources: vec![
            "documents/cahier.md".into(),
            "https://exemple.fr/a?b=1".into(),
        ],
        tickets: vec!["ESC-12".into()],
        decisions: vec![
            Ref::Number(3),
            Ref::Id("tarif-famille".into()),
            Ref::Number(7),
        ],
        compared: "2026-10-28T10:00:00+02:00".into(),
        body: "# Reçu\n\nLe reçu part par e-mail.\n\n---\n\n- un : deux\n- trois".into(),
        ..Default::default()
    };
    // Without gaps, draft nor order, the header has none of them (a page reads as it always did).
    assert!(!page_write(&p).contains("gaps:") && !page_write(&p).contains("draft:"));
    let text = page_write(&p);
    assert!(text.starts_with("---\ntitle: "), "{text}");
    assert_eq!(page_read("paiement/recu-fiscal", &text), p);
    // Written again, the same bytes.
    assert_eq!(page_write(&page_read(&p.path, &text)), text);
    // Never compared: null.
    let never = Page {
        compared: String::new(),
        ..p.clone()
    };
    assert!(page_write(&never).contains("compared: null"));
    assert_eq!(page_read(&p.path, &page_write(&never)), never);
}

#[test]
fn a_page_written_by_hand_without_a_header_is_still_a_page() {
    let p = page_read("guide/demarrer", "# Démarrer\n\nOn lance.\n");
    assert_eq!(p.title, "Démarrer");
    assert_eq!(p.subject, "guide");
    assert_eq!(p.body, "# Démarrer\n\nOn lance.");
    let lone = page_read("notes", "Juste du texte.");
    assert_eq!(
        (lone.title.as_str(), lone.subject.as_str()),
        ("notes", "general")
    );
}

#[test]
fn a_page_path_is_a_slug_per_segment_and_never_leaves_the_folder() {
    assert_eq!(
        page_path("Paiement/Reçu fiscal.md").as_deref(),
        Some("paiement/recu-fiscal")
    );
    assert_eq!(page_path("a/b/c/d").as_deref(), Some("a/b/c/d"));
    for bad in [
        "",
        "  ",
        "../x",
        "a/../b",
        "/abs",
        "a\\b",
        "C:/x",
        "a//b",
        "a/b/c/d/e",
        "con",
        "a/./b",
    ] {
        assert_eq!(page_path(bad), None, "{bad}");
    }
}

#[test]
fn the_spec_is_written_by_subject_and_read_searched_and_listed() {
    let (s, root) = space("docs-spec");
    let (page, added, removed) = s
        .spec_write("paiement/recu-fiscal", |p| {
            p.title = "Reçu fiscal".into();
            p.body = "Le reçu part par e-mail.\nIl est en PDF.".into();
            p.tickets = vec!["ESC-1".into()];
        })
        .unwrap();
    assert_eq!((page.subject.as_str(), added, removed), ("paiement", 2, 0));
    assert!(root
        .join(".escouade/spec/paiement/recu-fiscal.md")
        .is_file());
    // Changed: the fields left alone stay, the lines are counted.
    let (page, added, removed) = s
        .spec_write("paiement/recu-fiscal", |p| {
            p.body = "Le reçu part par e-mail.\nIl est signé.\nIl est en PDF.".into();
        })
        .unwrap();
    assert_eq!((added, removed), (1, 0));
    assert_eq!(page.tickets, vec!["ESC-1".to_string()]);
    assert_eq!(s.spec_read("Paiement/Reçu fiscal").unwrap(), page);
    s.spec_write("paiement/echeances", |p| p.body = "Trois échéances.".into())
        .unwrap();
    s.spec_write("compte/profil", |p| p.body = "# Profil\nLe nom.".into())
        .unwrap();
    let tree = s.spec_tree();
    let shape: Vec<(String, Vec<String>)> = tree
        .iter()
        .map(|t| {
            (
                t.name.clone(),
                t.pages.iter().map(|p| p.path.clone()).collect(),
            )
        })
        .collect();
    assert_eq!(
        shape,
        vec![
            ("compte".to_string(), vec!["compte/profil".to_string()]),
            (
                "paiement".to_string(),
                vec![
                    "paiement/echeances".to_string(),
                    "paiement/recu-fiscal".to_string()
                ]
            ),
        ]
    );
    assert_eq!(tree[0].pages[0].title, "Profil");
    // A search: all the words, any case, title first.
    let hits = s.spec_search("REÇU signé", 10);
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].path, "paiement/recu-fiscal");
    assert!(hits[0].lines.iter().any(|l| l.contains("signé")));
    assert!(s.spec_search("inconnu", 10).is_empty());
    assert!(s.spec_read("paiement/rien").is_err());
    assert!(s.spec_read("../../etc/passwd").is_err());
    assert!(s.spec_write("a/../b", |_| {}).is_err());
}

#[test]
fn a_link_in_the_docs_is_never_followed_and_nothing_leaves_the_project() {
    let (s, root) = space("docs-links");
    let outside = test_dir("docs-links-outside");
    std::fs::write(
        outside.join("secret.md"),
        "---\ntitle: \"Secret\"\n---\n\nnon",
    )
    .unwrap();
    std::fs::create_dir_all(root.join(".escouade")).unwrap();

    // `.escouade/spec` itself a link to a folder outside.
    if make_dir_link(&outside, &root.join(".escouade/spec")) {
        assert!(s.spec_tree().is_empty());
        assert!(s.spec_read("secret").is_err());
        assert!(s.spec_write("a/b", |p| p.body = "x".into()).is_err());
        assert!(s.spec_search("non", 5).is_empty());
        assert!(
            !outside.join("a").exists(),
            "nothing written through the link"
        );
        remove_dir_link(&root.join(".escouade/spec"));
    }
    // A subject folder that is a link.
    std::fs::create_dir_all(root.join(".escouade/spec")).unwrap();
    if make_dir_link(&outside, &root.join(".escouade/spec/paiement")) {
        assert!(s.spec_tree().is_empty());
        assert!(s.spec_read("paiement/secret").is_err());
        assert!(s
            .spec_write("paiement/nouveau", |p| p.body = "x".into())
            .is_err());
        assert!(!outside.join("nouveau.md").exists());
        remove_dir_link(&root.join(".escouade/spec/paiement"));
    }
    // A page that is a link to a file outside.
    std::fs::create_dir_all(root.join(".escouade/spec/a")).unwrap();
    if make_file_link(
        &outside.join("secret.md"),
        &root.join(".escouade/spec/a/lien.md"),
    ) {
        assert!(s.spec_tree().is_empty());
        assert!(s.spec_read("a/lien").is_err());
        assert!(s.spec_write("a/lien", |p| p.body = "x".into()).is_err());
        assert!(std::fs::read_to_string(outside.join("secret.md"))
            .unwrap()
            .contains("non"));
    }
    // `.escouade` itself a link.
    let real = root.join("real-escouade");
    std::fs::rename(root.join(".escouade"), &real).unwrap();
    if make_dir_link(&outside, &root.join(".escouade")) {
        assert!(s.spec_write("a/b", |p| p.body = "x".into()).is_err());
        assert!(s.spec_tree().is_empty());
        assert!(!outside.join("spec").exists());
    }
}

/// A project of before ESC-848 whose docs lived on a fixed branch: `docs_branch` is no setting any more, set as a state
/// of before would have it.
pub(crate) fn set_docs_branch(
    h: &crate::core_tests::Harness,
    id: &str,
    branch: &str,
) -> crate::model::Project {
    let mut projects = h.core.projects.write();
    let p = projects.iter_mut().find(|p| p.id == id).unwrap();
    p.docs_branch = branch.into();
    p.clone()
}

#[tokio::test]
async fn with_the_current_branch_the_docs_are_where_the_caller_works() {
    let h = harness("docs-current");
    let (p, repo) = h.project(false).await;
    assert!(p.docs_branch.is_empty());
    // The window: the project's folder.
    let s = h.core.docs_space(&p.id, None).await.unwrap();
    assert!(same(&s.root, &repo), "{:?} {:?}", s.root, repo);
    // An agent in a folder of its own: its folder, so a ticket's spec follows its branch.
    let wt = h.dir.join("wt");
    std::fs::create_dir_all(&wt).unwrap();
    let meta = crate::model::AgentMeta {
        id: "a-alice".into(),
        project_id: p.id.clone(),
        name: "Alice".into(),
        cwd: wt.to_string_lossy().to_string(),
        ..Default::default()
    };
    let rt = crate::agent::AgentRt::new(meta.clone(), &h.core.data.conversations());
    h.core.agents.write().insert(
        meta.id.clone(),
        std::sync::Arc::new(parking_lot::Mutex::new(rt)),
    );
    let s = h.core.docs_space(&p.id, Some(&meta.id)).await.unwrap();
    assert!(same(&s.root, &wt), "{:?} {:?}", s.root, wt);
    s.spec_write("a/b", |p| p.body = "x".into()).unwrap();
    assert!(wt.join(".escouade/spec/a/b.md").is_file());
    assert!(!repo.join(".escouade").exists());
    // An agent of another project does not take the folder of this one's agent.
    let other = h.core.docs_space(&p.id, Some("inconnu")).await.unwrap();
    assert!(same(&other.root, &repo), "{:?} {:?}", other.root, repo);
}

/// SR3-01: the only paths the files of the spec and the decisions are read, written and removed at are judged first
/// (`DocFile`): a way up, an absolute path, a drive, a share are no path of the folder.
#[test]
fn a_doc_file_is_judged_before_the_disk_and_never_leaves_the_folder() {
    for ok in ["a/b.md", "a/b/c.md", ".imports.json", "0004-un-titre.md"] {
        assert_eq!(DocFile::of(ok).unwrap().as_str(), ok);
    }
    for bad in [
        "",
        "../x.md",
        "a/../../x.md",
        "a/./b.md",
        "/abs.md",
        "//serveur/partage/x.md",
        "\\\\serveur\\partage\\x.md",
        "C:\\Users\\x\\SKILL.md",
        "C:/Users/x/SKILL.md",
        "C:x.md",
        "a\\..\\..\\x.md",
        "a//b.md",
        "a/b./c.md",
        "a/.../c.md",
        "a/b /c.md",
        "a/b\u{0}c.md",
    ] {
        assert!(DocFile::of(bad).is_err(), "{bad:?}");
    }
}

/// ESC-643: the guard of the files holds alone, before any disk access, whatever its callers
/// checked; a parent that does not exist yet skips nothing.
#[test]
fn the_guard_of_the_files_refuses_every_way_out_on_its_own() {
    let (s, root) = space("docs-file-guard");
    let docs = root.join(".escouade").join(SPEC);
    for bad in [
        "",
        "a//b",
        "a/",
        ".",
        "./a",
        "..",
        "../x",
        "a/../../b",
        "a/./b",
        r"C:\x",
        "C:x",
        "c:/x",
        r"\\?\C:\x",
        r"\\.\pipe\x",
        r"\\serveur\partage\x",
        "/etc/x",
        r"a\..\..\b",
        r"\x",
        "a:flux",
        "page.md:secret",
        "con.md",
        "a/NUL",
        "com1.txt",
        "lpt9",
        "conin$",
        "a/b.",
        "a/b ",
        "a/\u{0}b",
    ] {
        let err = s.file(SPEC, bad).expect_err(bad).to_string();
        assert!(
            err.contains(&crate::paths::outside(bad).to_string()),
            "{bad}: {err}"
        );
        assert!(
            err.len() > crate::paths::outside(bad).to_string().len(),
            "{bad}: no reason"
        );
        assert!(
            !docs.join("x").exists() && !root.join("x").exists(),
            "{bad}"
        );
    }
    // A parent that does not exist yet: refused all the same, by the guard of the files as by `DocFile` (ESC-644), and
    // nothing written anywhere.
    for (sub, bad) in [
        (SPEC, "nouveau/../../../x"),
        (SPEC, "absent/dossier/../../../../x.md"),
    ] {
        assert!(s.file(sub, bad).is_err(), "{bad}");
        assert!(DocFile::of(bad).is_err(), "{bad}");
    }
    assert!(!root.join("x").exists() && !root.join(".escouade").join("x").exists());
    assert!(!root.join(".escouade").join("x.md").exists());
}

#[test]
fn the_guard_of_the_files_lets_the_lawful_paths_through() {
    let (s, root) = space("docs-file-lawful");
    let esc = root.join(".escouade");
    for (sub, rel) in [
        (SPEC, "paiement.md"),
        (SPEC, "paiement/recu-fiscal/envoi/relance.md"),
        (SPEC, ".imports.json"),
        (SPEC, "console.md"),
    ] {
        let at = s.file(sub, rel).unwrap_or_else(|e| panic!("{rel}: {e}"));
        assert_eq!(
            at,
            esc.join(sub).join(rel.split('/').collect::<PathBuf>()),
            "{rel}"
        );
        let file = DocFile::of(rel).unwrap_or_else(|e| panic!("{rel}: {e}"));
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(&at, "ok").unwrap();
        assert_eq!(s.raw_read(sub, &file).unwrap(), "ok", "{rel}");
    }
}

#[test]
fn a_page_keeps_its_gaps_its_draft_and_its_place() {
    let (s, _) = space("page-gaps");
    s.spec_write("paiement/en-plusieurs-fois", |p| {
        p.body = "Trois fois au plus.".into();
        p.gaps = vec![Gap {
            text: "La spec dit 3 fois au plus ; le code accepte 4 échéances.".into(),
            code: vec!["src/payment.ts".into()],
        }];
        p.draft = true;
        p.order = 2;
    })
    .unwrap();
    let p = s.spec_read("paiement/en-plusieurs-fois").unwrap();
    assert_eq!(p.gaps.len(), 1);
    assert_eq!(p.gaps[0].code, vec!["src/payment.ts".to_string()]);
    assert!(p.draft);
    assert_eq!(p.order, 2);
    // Written again by an edit of its text, they stay.
    s.spec_write("paiement/en-plusieurs-fois", |p| {
        p.body = "Quatre fois.".into()
    })
    .unwrap();
    let info = &s.spec_tree()[0].pages[0];
    assert_eq!((info.gaps, info.draft), (1, true));
    // A gap with no text is none.
    let text = "---\ntitle: \"A\"\ngaps: [{\"text\":\"  \"}]\n---\n\nx\n";
    assert!(page_read("a/b", text).gaps.is_empty());
}

/// ESC-848: a fixed docs branch of before moves the spec nowhere: the window reads the project's folder, and the field
/// is no setting (an edit of the project keeps it as it was, for the migration alone).
#[tokio::test]
async fn a_docs_branch_of_before_is_kept_and_moves_the_spec_nowhere() {
    let h = harness("docs-branch-before");
    let (p, repo) = h.project(false).await;
    git(&repo, &["branch", "wiki"]);
    let p = set_docs_branch(&h, &p.id, "wiki");
    let s = h.core.docs_space(&p.id, None).await.unwrap();
    assert!(same(&s.root, &repo), "{:?} {:?}", s.root, repo);
    let mut q = h.core.project(&p.id).unwrap();
    q.docs_branch = "autre".into();
    h.core.update_project(q).unwrap();
    assert_eq!(h.core.project(&p.id).unwrap().docs_branch, "wiki");
    assert!(!h.core.docs_worktrees(&p.id).exists(), "no worktree made");
}
