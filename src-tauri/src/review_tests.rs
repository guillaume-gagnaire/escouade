//! The turn of an agent to review (LR-1, ESC-53): its start kept or made again, its blocks kept and refused on the
//! disk, what a change of another, a large file and a lock file are.

use crate::paths::test_dir;
use crate::review::{diff, lines, unapply, Change, Mark, Origin, Reviews, TurnView};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

const AGENT: &str = "a-1";

/// A source with its files, and the reviews kept in a data folder beside it.
fn setup(name: &str) -> (PathBuf, String, Reviews) {
    let dir = test_dir(&format!("review-{name}"));
    let src = dir.join("src");
    std::fs::create_dir_all(&src).unwrap();
    let reviews = Reviews::new(dir.join("data").join("review"));
    (dir.clone(), src.to_string_lossy().into_owned(), reviews)
}

fn put(root: &str, rel: &str, text: &str) {
    let p = Path::new(root).join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

fn read(root: &str, rel: &str) -> String {
    std::fs::read_to_string(Path::new(root).join(rel)).unwrap()
}

/// What Claude Code's `Edit` reports: the file's path and its hunks, without `originalFile` (made again by undoing).
fn edit(root: &str, rel: &str, hunks: Value) -> Value {
    json!({ "filePath": Path::new(root).join(rel).to_string_lossy(), "structuredPatch": hunks })
}

/// Writes `after` as an agent's tool does and tells the review, the start made again from a whole-file patch.
fn agent_writes(r: &Reviews, root: &str, rel: &str, before: &str, after: &str) {
    put(root, rel, after);
    let (a, b) = (lines(before), lines(after));
    let mut out = Vec::new();
    for c in diff(&a, &b) {
        let mut l: Vec<String> = Vec::new();
        for x in &a[c.old..c.old + c.old_len] {
            l.push(format!("-{}", x.trim_end_matches(['\n', '\r'])));
        }
        for x in &b[c.new..c.new + c.new_len] {
            l.push(format!("+{}", x.trim_end_matches(['\n', '\r'])));
        }
        out.push(json!({ "oldStart": c.old + 1, "newStart": c.new + 1, "lines": l }));
    }
    assert!(r.wrote(AGENT, root, &edit(root, rel, json!(out))).0);
}

fn file<'a>(v: &'a TurnView, rel: &str) -> &'a crate::review::FileView {
    v.files.iter().find(|f| f.path == rel).unwrap()
}

const START: &str = "un\ndeux\ntrois\nquatre\ncinq\nsix\nsept\nhuit\nneuf\n";
const THREE: &str = "un\nDEUX\ntrois\nquatre\nCINQ\nsix\nsept\nHUIT\nneuf\n";

#[test]
fn the_diff_keeps_each_run_of_changed_lines_a_block_of_its_own() {
    let (a, b) = (lines(START), lines(THREE));
    assert_eq!(
        diff(&a, &b),
        vec![
            Change {
                old: 1,
                old_len: 1,
                new: 1,
                new_len: 1
            },
            Change {
                old: 4,
                old_len: 1,
                new: 4,
                new_len: 1
            },
            Change {
                old: 7,
                old_len: 1,
                new: 7,
                new_len: 1
            },
        ]
    );
    // Lines added, removed and changed; a line that gains its end changes.
    let (a, b) = (lines("a\nb\nc\nd\ne"), lines("a\nx\nb\nc\nD\ne\n"));
    assert_eq!(
        diff(&a, &b),
        vec![
            Change {
                old: 1,
                old_len: 0,
                new: 1,
                new_len: 1
            },
            Change {
                old: 3,
                old_len: 2,
                new: 4,
                new_len: 2
            },
        ]
    );
    let (a, b) = (lines("a\nb\nc\n"), lines("a\nc\n"));
    assert_eq!(
        diff(&a, &b),
        vec![Change {
            old: 1,
            old_len: 1,
            new: 1,
            new_len: 0
        }]
    );
    assert!(diff(&a, &a).is_empty());
}

#[test]
fn the_start_is_made_again_by_undoing_the_patch_of_the_tool() {
    // Claude Code's hunks, with their context, and a line that ends the file without its end.
    let after = "fn a() {\r\n    1\r\n}\r\nfn b() {\r\n    20\r\n    21\r\n}\r\nfin";
    let hunks = json!([
        { "oldStart": 1, "oldLines": 3, "newStart": 1, "newLines": 3, "lines": [" fn a() {", "-    0", "+    1", " }"] },
        { "oldStart": 4, "oldLines": 4, "newStart": 4, "newLines": 5, "lines": [" fn b() {", "-    2", "+    20", "+    21", " }", "-end", "\\ No newline at end of file", "+fin", "\\ No newline at end of file"] }
    ]);
    let before = unapply(after, hunks.as_array().unwrap()).unwrap();
    assert_eq!(
        before,
        "fn a() {\r\n    0\r\n}\r\nfn b() {\r\n    2\r\n}\r\nend"
    );
    // Lines removed with nothing left around them, then a hunk that is not in the file: nothing made again.
    let hunks = json!([{ "oldStart": 2, "newStart": 1, "lines": ["-gone"] }]);
    assert_eq!(
        unapply("a\nb\n", hunks.as_array().unwrap()).unwrap(),
        "a\ngone\nb\n"
    );
    let hunks = json!([{ "oldStart": 1, "newStart": 1, "lines": ["-x", "+not there"] }]);
    assert_eq!(unapply("a\nb\n", hunks.as_array().unwrap()), None);
}

#[test]
fn a_turn_s_start_made_again_lists_the_file_with_its_blocks_and_hash_out_of_the_source() {
    let (dir, root, r) = setup("reconstructed");
    put(&root, "src/a.txt", START);
    agent_writes(&r, &root, "src/a.txt", START, THREE);
    let v = r.view(AGENT).unwrap();
    assert!(v.open);
    let f = file(&v, "src/a.txt");
    assert_eq!(
        (f.add, f.del, f.state, f.origin),
        (3, 3, "toReview", Origin::Reconstructed)
    );
    assert_eq!(
        f.hash.as_deref(),
        Some(crate::fsedit::hash(THREE.as_bytes()).as_str())
    );
    assert_eq!(f.blocks.len(), 3);
    assert_eq!(f.blocks[1].lines, vec!["-cinq", "+CINQ"]);
    assert_eq!((f.blocks[1].new_start, f.blocks[1].new_lines), (5, 1));
    // The start is kept in the data folder, never in the source.
    let kept = dir.join("data").join("review").join(AGENT);
    assert_eq!(
        std::fs::read_to_string(kept.join("0.start")).unwrap(),
        START
    );
    assert!(walk(Path::new(&root))
        .iter()
        .all(|p| !p.ends_with(".start")));
}

fn walk(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        if e.path().is_dir() {
            out.extend(walk(&e.path()));
        } else {
            out.push(e.path().to_string_lossy().into_owned());
        }
    }
    out
}

#[test]
fn a_file_read_before_its_write_is_the_start_and_a_read_after_it_is_not() {
    let (_dir, root, r) = setup("before");
    put(&root, "a.txt", START);
    // Its permission asked: the write waits, what is read is the start.
    r.before(AGENT, &root, &format!("{root}/a.txt"), true);
    put(&root, "a.txt", THREE);
    let told = json!({ "filePath": format!("{root}/a.txt"), "structuredPatch": [] });
    r.wrote(AGENT, &root, &told);
    let f = file(&r.view(AGENT).unwrap(), "a.txt").clone();
    assert_eq!((f.origin, f.add, f.del), (Origin::Kept, 3, 3));
    // A call told after its write was made: what is read then is the file after, which the patch undoes instead.
    put(&root, "b.txt", START);
    put(&root, "b.txt", "un\ndeux\n");
    r.before(AGENT, &root, &format!("{root}/b.txt"), false);
    let hunks = json!([{ "oldStart": 3, "newStart": 3, "lines": ["-trois", "-quatre", "-cinq", "-six", "-sept", "-huit", "-neuf"] }]);
    r.wrote(AGENT, &root, &edit(&root, "b.txt", hunks));
    let f = file(&r.view(AGENT).unwrap(), "b.txt").clone();
    assert_eq!((f.origin, f.del), (Origin::Reconstructed, 7));
}

#[test]
fn refusing_a_block_between_two_others_undoes_it_alone_on_the_disk_and_keeps_its_neighbours() {
    let (_dir, root, r) = setup("between");
    put(&root, "a.txt", START);
    agent_writes(&r, &root, "a.txt", START, THREE);
    let v = r.view(AGENT).unwrap();
    let f = file(&v, "a.txt");
    let (first, middle, last) = (
        f.blocks[0].id.clone(),
        f.blocks[1].id.clone(),
        f.blocks[2].id.clone(),
    );
    r.keep(AGENT, "a.txt", &first).unwrap();
    let refusal = r
        .refuse(AGENT, "a.txt", &middle, f.hash.as_deref().unwrap(), 1_000)
        .unwrap();
    assert_eq!(
        read(&root, "a.txt"),
        "un\nDEUX\ntrois\nquatre\ncinq\nsix\nsept\nHUIT\nneuf\n"
    );
    let f = file(&refusal.turn, "a.txt");
    let states: Vec<(&str, &str)> = f.blocks.iter().map(|b| (b.id.as_str(), b.state)).collect();
    assert_eq!(
        states,
        vec![
            (first.as_str(), "kept"),
            (middle.as_str(), "refused"),
            (last.as_str(), "toReview")
        ]
    );
    assert_eq!((f.add, f.del, f.state), (2, 2, "toReview"));
    // Its neighbour kept as well: the file is reviewed, refused in part.
    let v = r.keep(AGENT, "a.txt", &last).unwrap();
    assert_eq!(file(&v, "a.txt").state, "partlyRefused");
    assert_eq!((v.reviewed, v.total), (1, 1));
}

#[test]
fn a_hash_that_changed_refuses_nothing_and_the_block_is_to_review_again() {
    let (_dir, root, r) = setup("hash");
    put(&root, "a.txt", START);
    agent_writes(&r, &root, "a.txt", START, THREE);
    let f = file(&r.view(AGENT).unwrap(), "a.txt").clone();
    let id = f.blocks[0].id.clone();
    r.keep(AGENT, "a.txt", &id).unwrap();
    // The agent writes again in the file after the client read it.
    let again = format!("{THREE}dix\n");
    agent_writes(&r, &root, "a.txt", THREE, &again);
    let e = r
        .refuse(AGENT, "a.txt", &id, f.hash.as_deref().unwrap(), 1_000)
        .unwrap_err();
    assert_eq!(e.to_string(), "Le bloc a changé depuis : relis-le.");
    assert_eq!(read(&root, "a.txt"), again);
    let f = file(&r.view(AGENT).unwrap(), "a.txt").clone();
    assert_eq!(
        f.blocks.iter().find(|b| b.id == id).unwrap().state,
        "toReview"
    );
    assert_eq!(f.blocks.len(), 4);
}

#[test]
fn a_new_file_refused_is_deleted_then_put_back_by_undo() {
    let (_dir, root, r) = setup("new");
    put(&root, "neuf.ts", "export const x = 1;\n");
    let told = json!({ "type": "create", "filePath": format!("{root}/neuf.ts"), "content": "export const x = 1;\n", "structuredPatch": [] });
    r.wrote(AGENT, &root, &told);
    let f = file(&r.view(AGENT).unwrap(), "neuf.ts").clone();
    assert!(f.created);
    assert_eq!((f.add, f.del), (1, 0));
    let refusal = r
        .refuse(AGENT, "neuf.ts", "file", f.hash.as_deref().unwrap(), 1_000)
        .unwrap();
    assert!(!Path::new(&root).join("neuf.ts").exists());
    let f = file(&refusal.turn, "neuf.ts");
    assert_eq!((f.state, f.deleted), ("refused", true));
    // Kept during the session, past the 10 s of another refusal.
    r.undo(AGENT, Some(&refusal.undo), 60_000).unwrap();
    assert_eq!(read(&root, "neuf.ts"), "export const x = 1;\n");
    assert_eq!(file(&r.view(AGENT).unwrap(), "neuf.ts").state, "toReview");
}

#[test]
fn refusing_a_file_brings_its_start_back_and_undo_puts_it_back_for_10_s() {
    let (_dir, root, r) = setup("file");
    put(&root, "a.txt", START);
    agent_writes(&r, &root, "a.txt", START, THREE);
    let hash = file(&r.view(AGENT).unwrap(), "a.txt").hash.clone().unwrap();
    let refusal = r.refuse(AGENT, "a.txt", "file", &hash, 1_000).unwrap();
    assert_eq!(read(&root, "a.txt"), START);
    assert_eq!(refusal.until, 11_000);
    // Past 10 s: nothing left to undo.
    assert!(r.undo(AGENT, Some(&refusal.undo), 11_001).is_err());
    assert_eq!(read(&root, "a.txt"), START);
    // Within them: put back.
    let hash = crate::fsedit::hash(START.as_bytes());
    let refusal = {
        agent_writes(&r, &root, "a.txt", START, THREE);
        let h = file(&r.view(AGENT).unwrap(), "a.txt").hash.clone().unwrap();
        assert_ne!(h, hash);
        r.refuse(AGENT, "a.txt", "file", &h, 20_000).unwrap()
    };
    r.undo(AGENT, None, 29_000).unwrap();
    assert_eq!(read(&root, "a.txt"), THREE);
    assert!(r.undo(AGENT, Some(&refusal.undo), 29_500).is_err());
}

#[test]
fn a_change_of_another_in_a_file_of_the_turn_is_said_modified_out_of_its_turn() {
    let (_dir, root, r) = setup("outside");
    put(&root, "a.txt", START);
    agent_writes(&r, &root, "a.txt", START, THREE);
    let hash = file(&r.view(AGENT).unwrap(), "a.txt").hash.clone().unwrap();
    // The user (or a formatter) writes in it: not the agent's call.
    put(&root, "a.txt", &format!("{THREE}dix\n"));
    let v = r.view(AGENT).unwrap();
    let f = file(&v, "a.txt");
    assert_eq!(f.state, "outside");
    assert!(f.blocks.is_empty());
    let e = r
        .refuse(AGENT, "a.txt", "file", f.hash.as_deref().unwrap(), 1_000)
        .unwrap_err();
    assert!(e.to_string().contains("modifié hors du tour"), "{e}");
    assert_ne!(f.hash.as_deref(), Some(hash.as_str()));
    // The agent writes it again: its own once more.
    agent_writes(
        &r,
        &root,
        "a.txt",
        &format!("{THREE}dix\n"),
        &format!("{THREE}DIX\n"),
    );
    assert_eq!(file(&r.view(AGENT).unwrap(), "a.txt").state, "toReview");
}

#[test]
fn a_large_file_and_a_lock_file_are_marked_and_refused_whole_only() {
    let (_dir, root, r) = setup("marks");
    let big: String = (0..25_000).map(|i| format!("ligne {i}\n")).collect();
    let bigger = big.replace("ligne 12\n", "LIGNE 12\n");
    put(&root, "gros.txt", &big);
    r.before(AGENT, &root, &format!("{root}/gros.txt"), true);
    put(&root, "gros.txt", &bigger);
    r.wrote(
        AGENT,
        &root,
        &json!({ "filePath": format!("{root}/gros.txt"), "structuredPatch": [] }),
    );
    let lock = "{\n  \"v\": 1\n}\n";
    put(&root, "package-lock.json", lock);
    agent_writes(&r, &root, "package-lock.json", lock, "{\n  \"v\": 2\n}\n");
    let v = r.view(AGENT).unwrap();
    let g = file(&v, "gros.txt");
    assert_eq!(
        (g.mark, g.add, g.del, g.state),
        (Some(Mark::TooLarge), 1, 1, "toReview")
    );
    assert!(g.blocks.is_empty());
    let l = file(&v, "package-lock.json");
    assert_eq!((l.mark, l.state), (Some(Mark::Generated), "generated"));
    // Not by block.
    let e = r
        .refuse(AGENT, "gros.txt", "x", g.hash.as_deref().unwrap(), 1_000)
        .unwrap_err();
    assert!(e.to_string().contains("en entier"), "{e}");
    assert!(r.keep(AGENT, "gros.txt", "x").is_err());
    // Whole: kept, then the lock file refused whole.
    let v = r.keep(AGENT, "gros.txt", "all").unwrap();
    assert_eq!(file(&v, "gros.txt").state, "reviewed");
    let h = l.hash.clone().unwrap();
    r.refuse(AGENT, "package-lock.json", "file", &h, 1_000)
        .unwrap();
    assert_eq!(read(&root, "package-lock.json"), lock);
}

#[test]
fn generated_files_are_lock_files_output_folders_and_what_gitattributes_says() {
    use crate::review::generated;
    assert!(generated("Cargo.lock", ""));
    assert!(generated("web/pnpm-lock.yaml", ""));
    assert!(generated("dist/app.js", ""));
    assert!(generated("src-tauri/target/debug/x.rs", ""));
    assert!(!generated("src/build.rs", ""));
    let attributes = "# generated\n*.pb.go linguist-generated\n/docs/api/** -diff\nschemas/*.json linguist-generated=true\nschemas/own.json -linguist-generated\n";
    assert!(generated("api/x.pb.go", attributes));
    assert!(generated("docs/api/v1/index.md", attributes));
    assert!(!generated("src/docs/api/x.md", attributes));
    assert!(generated("schemas/a.json", attributes));
    assert!(!generated("schemas/own.json", attributes));
    assert!(!generated("src/main.go", attributes));
}

#[test]
fn a_binary_file_is_marked_and_refused_whole() {
    let (_dir, root, r) = setup("binary");
    std::fs::write(
        Path::new(&root).join("logo.png"),
        [0x89, b'P', b'N', b'G', 0, 1, 2],
    )
    .unwrap();
    r.before(AGENT, &root, &format!("{root}/logo.png"), true);
    std::fs::write(
        Path::new(&root).join("logo.png"),
        [0x89, b'P', b'N', b'G', 0, 9, 9],
    )
    .unwrap();
    r.wrote(
        AGENT,
        &root,
        &json!({ "filePath": format!("{root}/logo.png"), "structuredPatch": [] }),
    );
    let f = file(&r.view(AGENT).unwrap(), "logo.png").clone();
    assert_eq!(
        (f.mark, f.add, f.del, f.blocks.len()),
        (Some(Mark::Binary), 0, 0, 0)
    );
    r.refuse(AGENT, "logo.png", "file", f.hash.as_deref().unwrap(), 1)
        .unwrap();
    assert_eq!(
        std::fs::read(Path::new(&root).join("logo.png")).unwrap(),
        [0x89, b'P', b'N', b'G', 0, 1, 2]
    );
}

#[test]
fn the_review_is_erased_once_all_reviewed_at_the_end_of_the_turn_and_a_reviewed_file_starts_again_at_a_new_turn(
) {
    let (dir, root, r) = setup("erased");
    put(&root, "a.txt", START);
    put(&root, "b.txt", START);
    agent_writes(&r, &root, "a.txt", START, THREE);
    agent_writes(&r, &root, "b.txt", START, THREE);
    r.keep(AGENT, "a.txt", "all").unwrap();
    assert!(r.turn_ended(AGENT));
    // b.txt is not reviewed: the turn's review stays, a.txt with it.
    let v = r.view(AGENT).unwrap();
    assert_eq!((v.open, v.reviewed, v.total), (false, 1, 2));
    // A new turn: a.txt, reviewed, is forgotten; its next write starts from what it is now.
    let next = THREE.replace("un\n", "UN\n");
    agent_writes(&r, &root, "a.txt", THREE, &next);
    let v = r.view(AGENT).unwrap();
    let a = file(&v, "a.txt");
    assert_eq!((a.add, a.del, a.state), (1, 1, "toReview"));
    assert_eq!(file(&v, "b.txt").add, 3);
    // All reviewed, the turn over: nothing kept of it.
    r.keep(AGENT, "a.txt", "all").unwrap();
    r.keep(AGENT, "b.txt", "all").unwrap();
    r.turn_ended(AGENT);
    assert_eq!(r.view(AGENT).unwrap().total, 0);
    assert!(!dir.join("data").join("review").join(AGENT).exists());
}

#[test]
fn the_review_is_read_again_after_a_restart() {
    let (dir, root, r) = setup("restart");
    put(&root, "a.txt", START);
    agent_writes(&r, &root, "a.txt", START, THREE);
    drop(r);
    let again = Reviews::new(dir.join("data").join("review"));
    let v = again.view(AGENT).unwrap();
    assert_eq!(file(&v, "a.txt").blocks.len(), 3);
    again.forget(AGENT);
    assert!(!dir.join("data").join("review").join(AGENT).exists());
    assert!(again.view("../x").is_err());
}

#[test]
fn a_file_out_of_the_source_is_not_followed() {
    let (dir, root, r) = setup("out");
    let other = dir.join("ailleurs.txt");
    std::fs::write(&other, "x\n").unwrap();
    let told = json!({ "filePath": other.to_string_lossy(), "structuredPatch": [{ "oldStart": 1, "newStart": 1, "lines": ["-y", "+x"] }] });
    assert!(!r.wrote(AGENT, &root, &told).0);
    let told = json!({ "filePath": format!("{root}/../ailleurs.txt"), "structuredPatch": [] });
    assert!(!r.wrote(AGENT, &root, &told).0);
    assert_eq!(r.view(AGENT).unwrap().total, 0);
}

#[test]
fn the_start_of_a_file_is_served_as_text_and_a_new_file_has_none() {
    // LR-2 (ESC-54): the left side of the editor's diff of the turn.
    let (_dir, root, r) = setup("start-text");
    put(&root, "src/a.txt", START);
    agent_writes(&r, &root, "src/a.txt", START, THREE);
    assert_eq!(
        r.start_text(AGENT, "src/a.txt").unwrap().as_deref(),
        Some(START)
    );
    put(&root, "neuf.ts", "export const x = 1;\n");
    let told = json!({ "type": "create", "filePath": format!("{root}/neuf.ts"), "content": "export const x = 1;\n", "structuredPatch": [] });
    r.wrote(AGENT, &root, &told);
    assert_eq!(r.start_text(AGENT, "neuf.ts").unwrap(), None);
    // A file out of the turn, an agent unknown: refused.
    assert!(r.start_text(AGENT, "ailleurs.ts").is_err());
    assert!(r.start_text("../x", "src/a.txt").is_err());
}

// LR-6 (ESC-58, § 5): an agent that writes the file being reviewed.

#[test]
fn a_write_during_the_review_keeps_the_decisions_of_the_blocks_it_left_and_moves_a_refusal_with_its_text(
) {
    let (_dir, root, r) = setup("concurrent");
    put(&root, "a.txt", START);
    agent_writes(&r, &root, "a.txt", START, THREE);
    let f = file(&r.view(AGENT).unwrap(), "a.txt").clone();
    let (first, middle, last) = (
        f.blocks[0].id.clone(),
        f.blocks[1].id.clone(),
        f.blocks[2].id.clone(),
    );
    r.keep(AGENT, "a.txt", &last).unwrap();
    let refusal = r
        .refuse(AGENT, "a.txt", &middle, f.hash.as_deref().unwrap(), 1_000)
        .unwrap();
    let now = read(&root, "a.txt");
    assert_eq!(
        now,
        "un\nDEUX\ntrois\nquatre\ncinq\nsix\nsept\nHUIT\nneuf\n"
    );
    let at = file(&refusal.turn, "a.txt")
        .blocks
        .iter()
        .find(|b| b.id == middle)
        .unwrap()
        .new_start;
    assert_eq!(at, 5);
    // The agent writes two lines at the top while the user reviews, and rewrites its first block.
    let again = "zéro\nmoins un\nun\nDEUX bis\ntrois\nquatre\ncinq\nsix\nsept\nHUIT\nneuf\n";
    agent_writes(&r, &root, "a.txt", &now, again);
    let v = r.view(AGENT).unwrap();
    let f = file(&v, "a.txt");
    let states: Vec<(&str, &str, usize)> = f
        .blocks
        .iter()
        .map(|b| (b.id.as_str(), b.state, b.new_start))
        .collect();
    // The block it left is still kept; the refusal is still there, two lines lower; the block changed is to review.
    assert!(states.contains(&(last.as_str(), "kept", 10)), "{states:?}");
    assert!(
        states.contains(&(middle.as_str(), "refused", 7)),
        "{states:?}"
    );
    assert!(!states.iter().any(|s| s.0 == first), "{states:?}");
    assert!(
        states.iter().any(|s| s.1 == "toReview" && s.2 == 1),
        "{states:?}"
    );
    assert_eq!(f.state, "toReview");
}

#[test]
fn a_refusal_the_agent_writes_over_again_is_dropped_and_its_lines_are_to_review() {
    let (_dir, root, r) = setup("concurrent-over");
    put(&root, "a.txt", START);
    agent_writes(&r, &root, "a.txt", START, THREE);
    let f = file(&r.view(AGENT).unwrap(), "a.txt").clone();
    let middle = f.blocks[1].id.clone();
    r.refuse(AGENT, "a.txt", &middle, f.hash.as_deref().unwrap(), 1_000)
        .unwrap();
    let now = read(&root, "a.txt");
    // The agent writes its line again, otherwise.
    let again = now.replace("cinq\n", "CINQ encore\n");
    agent_writes(&r, &root, "a.txt", &now, &again);
    let f = file(&r.view(AGENT).unwrap(), "a.txt").clone();
    assert!(
        !f.blocks.iter().any(|b| b.state == "refused"),
        "{:?}",
        f.blocks
    );
    assert!(f
        .blocks
        .iter()
        .any(|b| b.state == "toReview" && b.lines.contains(&"+CINQ encore".to_string())));
}

#[test]
fn the_bytes_of_an_image_are_served_at_the_start_and_now() {
    let (_dir, root, r) = setup("image-bytes");
    let png_a: &[u8] = &[0x89, b'P', b'N', b'G', 0, 1, 2, 3];
    let png_b: &[u8] = &[0x89, b'P', b'N', b'G', 0, 9, 9, 9, 9];
    std::fs::write(Path::new(&root).join("logo.png"), png_a).unwrap();
    r.before(
        AGENT,
        &root,
        &Path::new(&root).join("logo.png").to_string_lossy(),
        true,
    );
    std::fs::write(Path::new(&root).join("logo.png"), png_b).unwrap();
    assert!(
        r.wrote(
            AGENT,
            &root,
            &json!({"filePath": Path::new(&root).join("logo.png").to_string_lossy()})
        )
        .0
    );
    let v = r.view(AGENT).unwrap();
    assert_eq!(file(&v, "logo.png").mark, Some(Mark::Binary));
    assert_eq!(
        r.bytes(AGENT, "logo.png", false).unwrap().as_deref(),
        Some(png_a)
    );
    assert_eq!(
        r.bytes(AGENT, "logo.png", true).unwrap().as_deref(),
        Some(png_b)
    );
    // A file out of the turn is not served.
    assert!(r.bytes(AGENT, "other.png", true).is_err());
}

#[test]
fn a_two_megabyte_file_is_too_large_and_a_package_lock_is_generated_reviewed_and_refused_whole() {
    let (_dir, root, r) = setup("limits");
    let big_start = "x\n".repeat(10);
    let big = "y".repeat(2 * 1024 * 1024);
    put(&root, "big.txt", &big_start);
    agent_writes(&r, &root, "big.txt", &big_start, &big);
    let lock_start = "{\n  \"v\": 1\n}\n";
    let lock = "{\n  \"v\": 2\n}\n";
    put(&root, "package-lock.json", lock_start);
    agent_writes(&r, &root, "package-lock.json", lock_start, lock);
    let v = r.view(AGENT).unwrap();
    let b = file(&v, "big.txt");
    assert_eq!(
        (b.mark, b.state, b.blocks.len()),
        (Some(Mark::TooLarge), "toReview", 0)
    );
    let l = file(&v, "package-lock.json").clone();
    assert_eq!((l.mark, l.state), (Some(Mark::Generated), "generated"));
    assert_eq!(v.reviewed, 1, "the lock file is reviewed by itself");
    assert!(r
        .refuse(
            AGENT,
            "package-lock.json",
            "x",
            l.hash.as_deref().unwrap(),
            1_000
        )
        .is_err());
    let refusal = r
        .refuse(
            AGENT,
            "package-lock.json",
            "file",
            l.hash.as_deref().unwrap(),
            1_000,
        )
        .unwrap();
    assert_eq!(read(&root, "package-lock.json"), lock_start);
    assert_eq!(file(&refusal.turn, "package-lock.json").state, "refused");
}

#[tokio::test]
async fn the_start_of_an_image_the_turn_could_not_keep_is_its_bytes_in_head() {
    let (_dir, root, _r) = setup("image-base");
    let git = |args: &[&str]| {
        let out = std::process::Command::new("git")
            .args(["-c", "user.email=e2e@test", "-c", "user.name=e2e"])
            .args(args)
            .current_dir(&root)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
    };
    let png: &[u8] = &[0x89, b'P', b'N', b'G', 0, 0xff, 1, 2];
    git(&["init", "-q"]);
    std::fs::create_dir_all(Path::new(&root).join("public")).unwrap();
    std::fs::write(Path::new(&root).join("public/logo.png"), png).unwrap();
    git(&["add", "-A"]);
    git(&["commit", "-qm", "logo"]);
    std::fs::write(Path::new(&root).join("public/logo.png"), b"\x89PNG\0new").unwrap();
    assert_eq!(
        crate::fsedit::base_bytes(&root, "public/logo.png")
            .await
            .as_deref(),
        Some(png)
    );
    assert_eq!(
        crate::fsedit::base_bytes(&root, "public/absent.png").await,
        None
    );
}
