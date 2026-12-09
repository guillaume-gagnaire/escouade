//! The spec and the decisions in Ctrl+K (ESC-845).

use crate::paths::test_dir;
use crate::specsearch::{clear, number_of, search, SpecKind};
use std::path::Path;
use std::time::Instant;

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn decision(n: u32, title: &str, body: &str) -> String {
    format!(
        "---\nnumber: {n}\ntitle: {}\ndate: \"2026-10-30\"\nstate: \"accepted\"\n---\n\n## Contexte\n\nLe contexte de la décision.\n\n## Décision\n\n{body}\n\n## Conséquences\n\nRien.\n",
        serde_json::to_string(title).unwrap()
    )
}

/// A project with two pages and three decisions.
fn project(name: &str) -> std::path::PathBuf {
    let root = test_dir(name);
    write(
        &root,
        ".escouade/spec/a-distance/en-voiture.md",
        "---\ntitle: \"Escouade en voiture\"\nsubject: \"a-distance\"\n---\n\n> **Tranché.** Une page sur la voiture.\n\n## Ce que c'est\n\nOn appelle un agent à la voix, comme un **contact** du téléphone.\n\nLa liste des agents vient d'abord.\n",
    );
    write(
        &root,
        ".escouade/spec/kanban/tableau.md",
        "---\ntitle: \"Le Kanban\"\n---\n\nLes colonnes du tableau : À faire, En cours, À tester.\n\nUne carte par ticket.\n",
    );
    write(&root, ".escouade/spec/.imports.json", "{}");
    write(
        &root,
        ".escouade/decisions/0005-la-recherche-suit-tokensave.md",
        &decision(
            5,
            "La recherche et le contexte de l'index du code suivent tokensave (IDX-1)",
            "L'index plein texte est porté de tokensave.",
        ),
    );
    write(
        &root,
        ".escouade/decisions/0055-autre.md",
        &decision(
            55,
            "Le téléphone s'appaire par un QR",
            "Un code à scanner, une fois.",
        ),
    );
    write(
        &root,
        ".escouade/decisions/0120-voiture.md",
        &decision(
            120,
            "En voiture, tout se fait à la voix",
            "Aucun écran : on parle à l'agent pendant qu'il conduit.",
        ),
    );
    root
}

#[test]
fn a_decision_is_found_by_its_number_alone() {
    let root = project("specsearch-number");
    for q in ["5", "#5", " # 5 ", "n° 5", "décision 5", "Decision #5"] {
        let found = search(&root, q);
        assert_eq!(found.hits.len(), 1, "{q}: {:?}", found.hits);
        let hit = &found.hits[0];
        assert_eq!(hit.kind, SpecKind::Decision);
        assert_eq!(hit.number, Some(5));
        assert_eq!(
            hit.path,
            ".escouade/decisions/0005-la-recherche-suit-tokensave.md"
        );
        assert!(hit.title.starts_with("La recherche et le contexte"));
        // It opens at its « Décision », its first line shown.
        assert_eq!(hit.snippet, "L'index plein texte est porté de tokensave.");
        assert_eq!(hit.line, 14);
        assert_eq!(hit.mark, [0, 0]);
    }
    // 55 is not 5, and a number no decision has is searched as a word.
    assert_eq!(search(&root, "55").hits[0].number, Some(55));
    assert!(search(&root, "999").hits.is_empty());
    crate::specsearch::forget(&root);
}

#[test]
fn a_page_is_found_by_a_phrase_of_its_text_marked_at_its_line() {
    let root = project("specsearch-phrase");
    let found = search(&root, "comme un contact");
    assert_eq!(found.hits.len(), 1, "{:?}", found.hits);
    let hit = &found.hits[0];
    assert_eq!(hit.kind, SpecKind::Page);
    assert_eq!(hit.path, ".escouade/spec/a-distance/en-voiture.md");
    assert_eq!(hit.title, "Escouade en voiture");
    // The bold is gone from the snippet, the phrase marked in it, what comes long before it cut (as the
    // snippets of the conversations: the phrase stays in the line the palette shows).
    assert_eq!(
        hit.snippet,
        "…ppelle un agent à la voix, comme un contact du téléphone."
    );
    let units: Vec<u16> = hit.snippet.encode_utf16().collect();
    assert_eq!(
        String::from_utf16(&units[hit.mark[0]..hit.mark[1]]).unwrap(),
        "comme un contact"
    );
    assert_eq!(hit.line, 10);
    crate::specsearch::forget(&root);
}

#[test]
fn case_and_accents_are_ignored_and_titles_come_first() {
    let root = project("specsearch-rank");
    let found = search(&root, "VOITURE");
    let paths: Vec<&str> = found.hits.iter().map(|h| h.path.as_str()).collect();
    // Both titles hold the word: the page and the decision about the car, nothing else.
    assert_eq!(paths.len(), 2, "{paths:?}");
    assert!(paths.contains(&".escouade/spec/a-distance/en-voiture.md"));
    assert!(paths.contains(&".escouade/decisions/0120-voiture.md"));
    // Without its accents, « téléphone » finds the decision by its title before the page by its text.
    let found = search(&root, "telephone");
    assert_eq!(found.hits[0].number, Some(55));
    assert_eq!(
        found.hits[1].path,
        ".escouade/spec/a-distance/en-voiture.md"
    );
    // Every word must be there, in any order.
    assert_eq!(search(&root, "ticket carte").hits.len(), 1);
    assert!(search(&root, "ticket voiture").hits.is_empty());
    crate::specsearch::forget(&root);
}

#[test]
fn a_decision_is_found_by_its_title_and_its_text() {
    let root = project("specsearch-decision-text");
    let found = search(&root, "pendant qu'il conduit");
    assert_eq!(found.hits.len(), 1);
    assert_eq!(found.hits[0].number, Some(120));
    let found = search(&root, "index du code");
    assert_eq!(found.hits[0].number, Some(5));
    // Only the title matched: the hit opens at the decision itself, nothing marked.
    let found = search(&root, "appaire");
    assert_eq!(found.hits[0].number, Some(55));
    assert_eq!(found.hits[0].snippet, "Un code à scanner, une fois.");
    assert_eq!(found.hits[0].mark, [0, 0]);
    crate::specsearch::forget(&root);
}

#[test]
fn a_changed_file_is_read_again_and_a_removed_one_forgotten() {
    let root = project("specsearch-fresh");
    assert!(search(&root, "girafe").hits.is_empty());
    write(
        &root,
        ".escouade/spec/kanban/tableau.md",
        "---\ntitle: \"Le Kanban\"\n---\n\nUne girafe dans le tableau, bien plus longue.\n",
    );
    assert_eq!(search(&root, "girafe").hits.len(), 1);
    std::fs::remove_file(root.join(".escouade/spec/kanban/tableau.md")).unwrap();
    assert!(search(&root, "girafe").hits.is_empty());
    write(
        &root,
        ".escouade/spec/nouvelle.md",
        "# Une page sans en-tête\n\nLa girafe revient.\n",
    );
    let found = search(&root, "girafe");
    assert_eq!(found.hits[0].title, "Une page sans en-tête");
    crate::specsearch::forget(&root);
}

#[test]
fn a_project_without_spec_finds_nothing() {
    let root = test_dir("specsearch-empty");
    assert!(search(&root, "voiture").hits.is_empty());
    assert!(search(&root, "5").hits.is_empty());
    assert!(search(&root, "   ").hits.is_empty());
    assert!(search(&root.join("absent"), "voiture").hits.is_empty());
}

#[test]
fn the_markdown_marks_are_cleared_and_numbers_read() {
    assert_eq!(clear("## Ce que c'est"), "Ce que c'est");
    assert_eq!(clear("> **Tranché.** Oui"), "Tranché. Oui");
    assert_eq!(clear("- `a` et b"), "a et b");
    assert_eq!(clear("12. Le douzième"), "Le douzième");
    assert_eq!(clear("|---|:--:|"), "");
    assert_eq!(number_of("#12"), Some(12));
    assert_eq!(number_of("N° 7"), Some(7));
    assert_eq!(number_of("voiture"), None);
    assert_eq!(number_of("5 voitures"), None);
}

/// The repository's own spec and decisions (138 pages, 474 decisions when written): found, and
/// quickly once read.
#[test]
fn the_real_repository_is_searched_quickly() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    if !root.join(".escouade/decisions").is_dir() {
        return;
    }
    let started = Instant::now();
    let found = search(root, "#5");
    let cold = started.elapsed();
    assert_eq!(found.hits[0].number, Some(5));
    let started = Instant::now();
    let found = search(root, "un WhatsApp des agents");
    let warm = started.elapsed();
    assert!(!found.hits.is_empty());
    let started = Instant::now();
    let found = search(root, "voiture");
    let wide = started.elapsed();
    assert!(
        found.hits.iter().any(|h| h.kind == SpecKind::Decision),
        "the car's decisions are found"
    );
    eprintln!("specsearch: cold {cold:?}, phrase {warm:?}, word {wide:?}");
    // Loose bounds: a debug build on a slow runner.
    assert!(warm.as_millis() < 1500, "{warm:?}");
}
