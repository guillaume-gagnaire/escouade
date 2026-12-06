//! « Tout garder » (LR-5, ESC-57): every file the window listed kept at the hash it showed; one written since, or
//! modified out of the turn, left to review.

use crate::paths::test_dir;
use crate::review::{diff, lines, Reviews, TurnView};
use serde_json::json;
use std::collections::HashMap;
use std::path::Path;

const AGENT: &str = "a-1";

fn setup(name: &str) -> (String, Reviews) {
    let dir = test_dir(&format!("review-all-{name}"));
    let src = dir.join("src");
    std::fs::create_dir_all(&src).unwrap();
    (
        src.to_string_lossy().into_owned(),
        Reviews::new(dir.join("data").join("review")),
    )
}

fn put(root: &str, rel: &str, text: &str) {
    let p = Path::new(root).join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

/// Writes `after` as an agent's tool does (its patch from `before`) and tells the review.
fn agent_writes(r: &Reviews, root: &str, rel: &str, before: &str, after: &str) {
    put(root, rel, after);
    let (a, b) = (lines(before), lines(after));
    let hunks: Vec<_> = diff(&a, &b)
        .into_iter()
        .map(|c| {
            let mut l: Vec<String> = Vec::new();
            for x in &a[c.old..c.old + c.old_len] {
                l.push(format!("-{}", x.trim_end_matches(['\n', '\r'])));
            }
            for x in &b[c.new..c.new + c.new_len] {
                l.push(format!("+{}", x.trim_end_matches(['\n', '\r'])));
            }
            json!({ "oldStart": c.old + 1, "newStart": c.new + 1, "lines": l })
        })
        .collect();
    let result = json!({ "filePath": Path::new(root).join(rel).to_string_lossy(), "structuredPatch": hunks });
    assert!(r.wrote(AGENT, root, &result).0);
}

/// The hashes the window shows: what « Tout garder » sends.
fn shown(v: &TurnView) -> HashMap<String, String> {
    v.files
        .iter()
        .map(|f| (f.path.clone(), f.hash.clone().unwrap_or_default()))
        .collect()
}

fn state<'a>(v: &'a TurnView, rel: &str) -> &'a str {
    v.files.iter().find(|f| f.path == rel).unwrap().state
}

const START: &str = "un\ndeux\ntrois\nquatre\ncinq\n";
const AFTER: &str = "un\nDEUX\ntrois\nquatre\nCINQ\n";

#[test]
fn keep_all_keeps_every_file_shown_and_leaves_one_written_since() {
    let (root, r) = setup("since");
    put(&root, "a.txt", START);
    put(&root, "b.txt", START);
    agent_writes(&r, &root, "a.txt", START, AFTER);
    agent_writes(&r, &root, "b.txt", START, AFTER);
    agent_writes(&r, &root, "new.txt", "", "neuf\n");
    let seen = shown(&r.view(AGENT).unwrap());
    // The agent writes b.txt again after the window read it: its new block was never seen.
    agent_writes(&r, &root, "b.txt", AFTER, &AFTER.replace("un\n", "UN\n"));
    let done = r.keep_all(AGENT, &seen).unwrap();
    assert_eq!(done.kept, 2);
    assert_eq!(done.left, vec!["b.txt".to_string()]);
    assert_eq!(state(&done.turn, "a.txt"), "reviewed");
    assert_eq!(state(&done.turn, "new.txt"), "reviewed");
    assert_eq!(state(&done.turn, "b.txt"), "toReview");
    assert_eq!((done.turn.reviewed, done.turn.total), (2, 3));
    // Nothing changed on the disk.
    assert_eq!(
        std::fs::read_to_string(Path::new(&root).join("a.txt")).unwrap(),
        AFTER
    );
}

#[test]
fn reviewed_holds_while_the_hash_holds_and_comes_back_to_review_once_written_again() {
    let (root, r) = setup("hash");
    put(&root, "a.txt", START);
    agent_writes(&r, &root, "a.txt", START, AFTER);
    let done = r.keep_all(AGENT, &shown(&r.view(AGENT).unwrap())).unwrap();
    assert_eq!(state(&done.turn, "a.txt"), "reviewed");
    // Read again, unchanged: still reviewed.
    assert_eq!(state(&r.view(AGENT).unwrap(), "a.txt"), "reviewed");
    // Written again in the same turn: its new block is to review, the kept ones stay kept.
    agent_writes(
        &r,
        &root,
        "a.txt",
        AFTER,
        &AFTER.replace("trois\n", "TROIS\n"),
    );
    let v = r.view(AGENT).unwrap();
    assert_eq!(state(&v, "a.txt"), "toReview");
    let blocks: Vec<&str> = v.files[0].blocks.iter().map(|b| b.state).collect();
    // The block of « deux » grew to « trois »: what it changes is new; the one of « cinq » stays kept.
    assert_eq!(blocks, vec!["toReview", "kept"]);
}

#[test]
fn keep_all_leaves_a_file_modified_out_of_the_turn_and_erases_a_turn_over_and_all_kept() {
    let (root, r) = setup("outside");
    put(&root, "a.txt", START);
    put(&root, "b.txt", START);
    agent_writes(&r, &root, "a.txt", START, AFTER);
    agent_writes(&r, &root, "b.txt", START, AFTER);
    // Someone else writes b.txt.
    put(&root, "b.txt", "autre\n");
    let done = r.keep_all(AGENT, &shown(&r.view(AGENT).unwrap())).unwrap();
    assert_eq!(done.left, vec!["b.txt".to_string()]);
    assert_eq!(state(&done.turn, "b.txt"), "outside");
    // The agent writes it again: its own again, kept, and the turn over with all reviewed is erased.
    agent_writes(&r, &root, "b.txt", "autre\n", "autre\nchose\n");
    assert!(r.turn_ended(AGENT));
    let done = r.keep_all(AGENT, &shown(&r.view(AGENT).unwrap())).unwrap();
    assert_eq!(done.kept, 1);
    assert_eq!(done.turn.total, 0);
    assert!(r.keep_all("../x", &HashMap::new()).is_err());
}
