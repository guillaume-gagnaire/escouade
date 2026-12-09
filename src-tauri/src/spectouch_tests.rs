use super::*;
use std::process::Command;

const DIFF: &str = "\
diff --git a/.escouade/spec/a-distance/en-voiture.md b/.escouade/spec/a-distance/en-voiture.md
index 1111111..2222222 100644
--- a/.escouade/spec/a-distance/en-voiture.md
+++ b/.escouade/spec/a-distance/en-voiture.md
@@ -3,2 +3,3 @@ # En voiture
 Contexte.
-La liste : les agents qui t'attendent.
+La liste, comme des contacts qu'on appelle.
+Un agent qu'on vient d'appeler ne la quitte pas.
diff --git a/.escouade/spec/harness/comptes.md b/.escouade/spec/harness/comptes.md
new file mode 100644
index 0000000..3333333
--- /dev/null
+++ b/.escouade/spec/harness/comptes.md
@@ -0,0 +1,2 @@
+# Comptes
+++ une ligne qui commence par deux plus
diff --git a/.escouade/spec/images/plan.png b/.escouade/spec/images/plan.png
Binary files a/.escouade/spec/images/plan.png and b/.escouade/spec/images/plan.png differ
";

#[test]
fn pages_counts_and_excerpts_come_from_the_diff() {
    let pages = spec_pages(DIFF);
    assert_eq!(pages.len(), 2, "{pages:?}");
    assert_eq!(pages[0].path, ".escouade/spec/a-distance/en-voiture.md");
    assert_eq!((pages[0].added, pages[0].removed), (2, 1));
    assert_eq!(
        pages[0].excerpt,
        vec![
            "- La liste : les agents qui t'attendent.",
            "+ La liste, comme des contacts qu'on appelle.",
            "+ Un agent qu'on vient d'appeler ne la quitte pas.",
        ]
    );
    // A line of the page that starts with « ++ » is a line, not a header.
    assert_eq!(pages[1].path, ".escouade/spec/harness/comptes.md");
    assert_eq!((pages[1].added, pages[1].removed), (2, 0));
    assert_eq!(
        pages[1].excerpt[1],
        "+ ++ une ligne qui commence par deux plus"
    );
}

#[test]
fn an_excerpt_keeps_five_lines_and_the_counts_keep_them_all() {
    let mut diff = String::from(
        "diff --git a/.escouade/spec/x.md b/.escouade/spec/x.md\n--- a/.escouade/spec/x.md\n+++ b/.escouade/spec/x.md\n@@ -1 +1,9 @@\n",
    );
    for i in 0..9 {
        diff.push_str(&format!("+ligne {i}\n"));
    }
    let pages = spec_pages(&diff);
    assert_eq!(pages[0].added, 9);
    assert_eq!(pages[0].excerpt.len(), EXCERPT_MAX);
}

#[test]
fn a_renamed_page_goes_by_its_new_path_and_other_files_are_left_out() {
    let diff = "\
diff --git a/.escouade/spec/old.md b/.escouade/spec/new.md
similarity index 90%
rename from .escouade/spec/old.md
rename to .escouade/spec/new.md
--- a/.escouade/spec/old.md
+++ b/.escouade/spec/new.md
@@ -1 +1 @@
-a
+b
diff --git a/src/main.rs b/src/main.rs
--- a/src/main.rs
+++ b/src/main.rs
@@ -1 +1 @@
-x
+y
";
    let pages = spec_pages(diff);
    assert_eq!(pages.len(), 1);
    assert_eq!(pages[0].path, ".escouade/spec/new.md");
    assert!(spec_pages("").is_empty());
}

fn git(dir: &std::path::Path, args: &[&str]) {
    let ok = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .status()
        .unwrap()
        .success();
    assert!(ok, "git {args:?}");
}

/// A repository on `main` with two pages of the spec, then `ticket/x` that changes one and adds code, then `main` that
/// changes the other: what the branch changed of the spec, and nothing of what `main` did since.
fn repo(name: &str) -> std::path::PathBuf {
    let dir = crate::paths::test_dir(name);
    let spec = dir.join(".escouade/spec");
    std::fs::create_dir_all(&spec).unwrap();
    std::fs::write(spec.join("voiture.md"), "# Voiture\nLa liste.\n").unwrap();
    std::fs::write(spec.join("comptes.md"), "# Comptes\n").unwrap();
    for args in [
        &["init", "-q", "-b", "main"][..],
        &["config", "user.email", "t@t"],
        &["config", "user.name", "t"],
        &["config", "core.autocrlf", "false"],
        &["add", "."],
        &["commit", "-qm", "base"],
        &["checkout", "-qb", "ticket/x"],
    ] {
        git(&dir, args);
    }
    std::fs::write(
        spec.join("voiture.md"),
        "# Voiture\nLa liste, comme des contacts.\n",
    )
    .unwrap();
    std::fs::write(dir.join("code.rs"), "fn main() {}\n").unwrap();
    git(&dir, &["add", "."]);
    git(&dir, &["commit", "-qm", "ticket"]);
    git(&dir, &["checkout", "-q", "main"]);
    std::fs::write(spec.join("comptes.md"), "# Comptes\nchangé sur main\n").unwrap();
    git(&dir, &["commit", "-qam", "main"]);
    dir
}

#[tokio::test]
async fn a_branch_brings_the_pages_it_changed_since_it_left_its_target() {
    let dir = repo("spectouch-branch");
    let root = dir.to_string_lossy().to_string();
    let (from, to) = fork_point(&root, "ticket/x", "main")
        .await
        .expect("a fork point");
    let diff = spec_diff(&root, &from, Some(&to)).await.unwrap();
    let pages = spec_pages(&diff);
    assert_eq!(pages.len(), 1, "{pages:?}");
    assert_eq!(pages[0].path, ".escouade/spec/voiture.md");
    assert_eq!((pages[0].added, pages[0].removed), (1, 1));
    assert!(!diff.contains("code.rs"), "{diff}");
    assert!(!diff.contains("changé sur main"), "{diff}");

    // A name that is no commit, or an option: nothing.
    assert!(fork_point(&root, "ticket/x", "nope").await.is_none());
    assert!(fork_point(&root, "--output=x", "main").await.is_none());
}

/// The agent's checkout as it is: a page changed and not committed, a page written and not added yet.
#[tokio::test]
async fn a_checkout_brings_its_pages_not_committed_and_its_new_ones() {
    let dir = repo("spectouch-checkout");
    git(&dir, &["checkout", "-q", "ticket/x"]);
    let spec = dir.join(".escouade/spec");
    std::fs::write(
        spec.join("voiture.md"),
        "# Voiture\nLa liste, comme des contacts.\nEt l'appel.\n",
    )
    .unwrap();
    std::fs::create_dir_all(spec.join("a-distance")).unwrap();
    std::fs::write(
        spec.join("a-distance/nouvelle.md"),
        "# Nouvelle\nUne page.\n",
    )
    .unwrap();
    std::fs::write(dir.join("notes.txt"), "hors de la spec\n").unwrap();

    let root = dir.to_string_lossy().to_string();
    let (from, _) = fork_point(&root, "HEAD", "main").await.unwrap();
    let diff = spec_diff(&root, &from, None).await.unwrap();
    let pages = spec_pages(&diff);
    let paths: Vec<&str> = pages.iter().map(|p| p.path.as_str()).collect();
    assert_eq!(
        paths,
        [
            ".escouade/spec/voiture.md",
            ".escouade/spec/a-distance/nouvelle.md"
        ],
        "{diff}"
    );
    assert_eq!((pages[0].added, pages[0].removed), (2, 1));
    assert_eq!((pages[1].added, pages[1].removed), (2, 0));
    assert_eq!(pages[1].excerpt, ["+ # Nouvelle", "+ Une page."]);
    assert!(!diff.contains("notes.txt"), "{diff}");
}
