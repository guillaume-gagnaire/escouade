//! The one migration of Docs B5 (ESC-848, `docs/DOCS-B5.md`): a project whose docs lived on a fixed branch (checked out
//! in a worktree, or in a commit alone) or on the team server finds them in its own `.escouade/`, once, offline; nothing
//! is erased, neither in the source nor in the project; what does not come stays where it is, said in the journal.

use std::path::Path;

use crate::core_tests::{git, harness, Harness};
use crate::docs_tests::set_docs_branch;
use crate::docsmigrate::{Journal, JOURNAL};

fn write(root: &Path, rel: &str, text: &str) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

fn read(root: &Path, rel: &str) -> String {
    std::fs::read_to_string(root.join(rel)).unwrap()
}

fn mark(h: &Harness, id: &str) -> Journal {
    let file = h.core.data.project_files(id).join(JOURNAL);
    serde_json::from_slice(&std::fs::read(file).expect("the journal is the mark")).unwrap()
}

/// The docs of before on the branch `docs` of `repo`, checked out in `wt`: a page, a decision, a document, and two pages
/// the project has too (one the same, one otherwise).
fn docs_branch_in(repo: &Path, wt: &Path) {
    git(
        repo,
        &["worktree", "add", "-b", "docs", &wt.to_string_lossy()],
    );
    write(
        wt,
        ".escouade/spec/paiement/echeances.md",
        "Trois échéances.\n",
    );
    write(wt, ".escouade/spec/general/pareil.md", "La même.\n");
    write(
        wt,
        ".escouade/spec/general/autre.md",
        "Celle de la branche.\n",
    );
    write(
        wt,
        ".escouade/decisions/0001-tarif-famille.md",
        "---\ntitle: \"Tarif famille\"\nstate: accepted\nnumber: 1\n---\n\nUn tarif.\n",
    );
    write(wt, ".escouade/documents/contrats/cahier.md", "Le cahier.\n");
    // Not of the docs: never brought.
    write(wt, ".escouade/memory/note.md", "Une note.\n");
    write(wt, "README.md", "La branche des docs.\n");
}

#[tokio::test]
async fn a_docs_branch_checked_out_elsewhere_is_brought_once_and_nothing_is_erased() {
    let h = harness("docs-migrate-worktree");
    let (p, repo) = h.project(false).await;
    let wt = h.dir.join("docs-wt");
    docs_branch_in(&repo, &wt);
    write(&repo, ".escouade/spec/general/pareil.md", "La même.\n");
    write(
        &repo,
        ".escouade/spec/general/autre.md",
        "Celle du projet.\n",
    );
    let head = git(&repo, &["rev-parse", "HEAD"]);
    let p = set_docs_branch(&h, &p.id, "docs");

    let j = h.core.docs_migrate(&p.id).await.unwrap().expect("migrated");
    assert_eq!(j.source, "branch");
    let mut copied = j.copied.clone();
    copied.sort();
    assert_eq!(
        copied,
        [
            "decisions/0001-tarif-famille.md",
            "documents/contrats/cahier.md",
            "spec/paiement/echeances.md",
        ]
    );
    assert_eq!(j.same, 1);
    // The page the project has otherwise: left on the branch, said, the project's untouched.
    let left: Vec<&str> = j.left.iter().map(|l| l.path.as_str()).collect();
    assert_eq!(left, ["spec/general/autre.md"], "{:?}", j.left);
    assert!(j.left[0].why.contains("already"), "{:?}", j.left);
    assert_eq!(
        read(&repo, ".escouade/spec/general/autre.md"),
        "Celle du projet.\n"
    );
    // Brought into the project's folder, as they were; neither the memory nor the rest of the branch.
    assert_eq!(
        read(&repo, ".escouade/spec/paiement/echeances.md"),
        "Trois échéances.\n"
    );
    assert!(repo
        .join(".escouade/decisions/0001-tarif-famille.md")
        .is_file());
    assert!(!repo.join(".escouade/memory/note.md").exists());
    assert!(!repo.join("README.md").exists());
    // Nothing erased in the source; nothing committed in the project.
    for rel in [
        ".escouade/spec/paiement/echeances.md",
        ".escouade/spec/general/autre.md",
        ".escouade/decisions/0001-tarif-famille.md",
        ".escouade/documents/contrats/cahier.md",
    ] {
        assert!(wt.join(rel).is_file(), "{rel}");
    }
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), head);
    // The journal is its mark: once.
    assert_eq!(mark(&h, &p.id), j);
    assert!(h.core.docs_migrate(&p.id).await.unwrap().is_none());
    // Even after the project's page changed: never brought again.
    std::fs::remove_file(repo.join(".escouade/spec/paiement/echeances.md")).unwrap();
    h.core.docs_migrate_all().await;
    assert!(!repo.join(".escouade/spec/paiement/echeances.md").exists());
}

#[tokio::test]
async fn a_docs_branch_checked_out_nowhere_is_read_from_its_last_commit_offline() {
    let h = harness("docs-migrate-commit");
    let (p, repo) = h.project(false).await;
    let wt = h.dir.join("docs-wt");
    docs_branch_in(&repo, &wt);
    git(&wt, &["add", "-A"]);
    git(&wt, &["commit", "-q", "-m", "docs"]);
    // Its worktree gone: the branch is in the repository alone. A remote that does not answer: never asked.
    git(
        &repo,
        &["worktree", "remove", "--force", &wt.to_string_lossy()],
    );
    git(
        &repo,
        &[
            "remote",
            "add",
            "origin",
            "https://invalid.example/nobody.git",
        ],
    );
    // A ticket's draft for the docs, never poured: named, left there.
    let draft = h
        .core
        .data
        .project_files(&p.id)
        .join("ticket-docs/DEM-4/work/.escouade/spec");
    std::fs::create_dir_all(&draft).unwrap();
    std::fs::write(draft.join("x.md"), "Brouillon.").unwrap();
    let p = set_docs_branch(&h, &p.id, "docs");

    let j = h.core.docs_migrate(&p.id).await.unwrap().unwrap();
    assert_eq!(
        (j.source.as_str(), j.from.as_str()),
        ("commit", "refs/heads/docs")
    );
    assert_eq!(j.copied.len(), 5, "{:?}", j.copied);
    assert_eq!(
        read(&repo, ".escouade/documents/contrats/cahier.md"),
        "Le cahier.\n"
    );
    assert!(
        j.left
            .iter()
            .any(|l| l.path.contains("DEM-4") && l.why.contains("DEM-4")),
        "{:?}",
        j.left
    );
    assert!(draft.join("x.md").is_file());
    // The branch is as it was.
    assert!(git(&repo, &["ls-tree", "-r", "--name-only", "docs"]).contains(".escouade/spec/"));
}

#[tokio::test]
async fn a_project_with_its_docs_in_its_folder_gets_its_mark_and_nothing_moves() {
    let h = harness("docs-migrate-none");
    let (p, repo) = h.project(false).await;
    write(&repo, ".escouade/spec/a/b.md", "Ici.\n");
    let j = h.core.docs_migrate(&p.id).await.unwrap().unwrap();
    assert_eq!(j.source, "none");
    assert!(j.copied.is_empty() && j.left.is_empty(), "{j:?}");
    assert_eq!(read(&repo, ".escouade/spec/a/b.md"), "Ici.\n");
    assert!(h.core.docs_migrate(&p.id).await.unwrap().is_none());
    // A branch that is nowhere: said, nothing else.
    let h = harness("docs-migrate-lost");
    let (p, _) = h.project(false).await;
    let p = set_docs_branch(&h, &p.id, "partie");
    let j = h.core.docs_migrate(&p.id).await.unwrap().unwrap();
    assert_eq!(j.source, "none");
    assert!(j.from.contains("partie"), "{}", j.from);
}

#[tokio::test]
async fn the_copy_of_the_team_server_is_brought_and_a_link_in_it_never_followed() {
    let h = harness("docs-migrate-team");
    let (p, repo) = h.project(false).await;
    {
        let mut projects = h.core.projects.write();
        let x = projects.iter_mut().find(|x| x.id == p.id).unwrap();
        x.team = Some("acme".into());
    }
    // The team chose the server, as last read; its copy on this machine.
    let files = h.core.data.project_files(&p.id);
    std::fs::create_dir_all(&files).unwrap();
    std::fs::write(
        files.join("team-docs.json"),
        r#"{"place":"server","repo_files":[],"imported":true}"#,
    )
    .unwrap();
    let copy = h.core.team_docs_root(&p.id);
    write(
        &copy,
        ".escouade/spec/equipe/accueil.md",
        "Bonjour l'équipe.\n",
    );
    write(&copy, ".escouade/decisions/0002-choix.md", "Un choix.\n");
    let outside = h.dir.join("outside");
    write(&outside, "secret.md", "non");
    let linked = crate::paths::make_dir_link(&outside, &copy.join(".escouade/spec/lien"));

    let j = h.core.docs_migrate(&p.id).await.unwrap().unwrap();
    assert_eq!(j.source, "team");
    let mut copied = j.copied.clone();
    copied.sort();
    assert_eq!(
        copied,
        ["decisions/0002-choix.md", "spec/equipe/accueil.md"]
    );
    assert_eq!(
        read(&repo, ".escouade/spec/equipe/accueil.md"),
        "Bonjour l'équipe.\n"
    );
    if linked {
        assert!(
            j.left
                .iter()
                .any(|l| l.path == "spec/lien" && l.why.contains("link")),
            "{:?}",
            j.left
        );
        assert!(!repo.join(".escouade/spec/lien").exists());
    }
    // The copy stays as it was, and so does the manifest's field it does not know.
    assert!(copy.join(".escouade/spec/equipe/accueil.md").is_file());
    assert!(std::fs::read_to_string(files.join("team-docs.json"))
        .unwrap()
        .contains("imported"));
}

#[test]
fn a_path_of_a_source_that_leaves_the_docs_is_never_written() {
    let into = crate::paths::test_dir("docs-migrate-paths");
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    // A folder whose files are refused one by one: none leaves `.escouade/<spec|decisions|documents>`.
    let src = crate::paths::test_dir("docs-migrate-paths-src");
    write(&src, ".escouade/spec/con.md", "réservé");
    write(&src, ".escouade/spec/ok/page.md", "ok");
    let mut j = Journal::default();
    rt.block_on(crate::docsmigrate::bring(
        &crate::docsmigrate::Source::Folder {
            kind: "branch",
            dir: src.clone(),
        },
        &into,
        &mut j,
    ));
    assert_eq!(j.copied, ["spec/ok/page.md"]);
    assert!(
        j.left.iter().any(|l| l.path == "spec/con.md"),
        "{:?}",
        j.left
    );
    assert!(!into.join(".escouade/spec/con.md").exists());
}
