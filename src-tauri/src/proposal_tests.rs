//! A request to edit read before it writes (LR-3, ESC-55): the content proposed of each harness's request, its blocks,
//! Claude Code's input made again without the blocks left out (Write, Edit, MultiEdit), and what the others are told.

use crate::i18n::Lang;
use crate::proposal::{
    apply, blocks_of, changes, dropped_of, kept_note, recalculated, redo_message, takes_part,
    without, Asked, FileChange,
};
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap};

/// pain008.ts, 30 lines: its line n says `const l<n> = n;`.
fn pain() -> String {
    (1..=30).map(|i| format!("const l{i} = {i};\n")).collect()
}

fn ids(of: &[&str]) -> BTreeSet<String> {
    of.iter().map(|s| s.to_string()).collect()
}

/// The ids of the blocks of `current → proposed`, in order.
fn block_ids(current: &str, proposed: &str) -> Vec<String> {
    blocks_of(current, proposed)
        .into_iter()
        .map(|b| b.id)
        .collect()
}

/// A request's input applied as Claude Code applies it, on `current`.
fn claude_applies(tool: &str, input: &Value, current: &str) -> String {
    let read = |_: &str| Some(current.to_string());
    changes(tool, input, &Asked::default(), &read).unwrap()[0]
        .proposed
        .clone()
}

#[test]
fn blocks_are_the_runs_of_changed_lines() {
    let now = pain();
    let proposed = now
        .replace("const l3 = 3;\n", "const l3 = 300;\n")
        .replace(
            "const l10 = 10;\n",
            "const l10 = 10;\nconst added = true;\n",
        )
        .replace("const l20 = 20;\n", "");
    let b = blocks_of(&now, &proposed);
    assert_eq!(b.len(), 3);
    assert_eq!(
        (
            b[0].old_start,
            b[0].old_lines,
            b[0].new_start,
            b[0].new_lines
        ),
        (3, 1, 3, 1)
    );
    assert_eq!(b[0].lines, vec!["-const l3 = 3;", "+const l3 = 300;"]);
    assert_eq!((b[1].new_start, b[1].new_lines, b[1].old_lines), (11, 1, 0));
    assert_eq!((b[2].old_start, b[2].old_lines, b[2].new_lines), (20, 1, 0));
    // Leaving one out keeps the file's lines there, the others written.
    let kept = without(&now, &proposed, &ids(&[&b[1].id]));
    assert!(kept.contains("const l3 = 300;\n"));
    assert!(!kept.contains("added"));
    assert!(!kept.contains("const l20 = 20;\n"));
    assert_eq!(without(&now, &proposed, &BTreeSet::new()), proposed);
    let all: BTreeSet<String> = b.iter().map(|x| x.id.clone()).collect();
    assert_eq!(without(&now, &proposed, &all), now);
}

#[test]
fn write_is_made_again_without_the_blocks_left_out() {
    let now = pain();
    let content = now
        .replace("const l2 = 2;\n", "const l2 = 'deux';\n")
        .replace(
            "const l25 = 25;\n",
            "const l25 = 'vingt-cinq';\nconst more = 1;\n",
        );
    let input = json!({ "file_path": "C:/p/src/pain008.ts", "content": content });
    assert!(takes_part("Write", &input, &now));
    let b = block_ids(&now, &content);
    assert_eq!(b.len(), 2);
    let out = recalculated("Write", &input, &now, &content, &ids(&[&b[1]])).unwrap();
    assert_eq!(out["file_path"], "C:/p/src/pain008.ts");
    let written = out["content"].as_str().unwrap();
    assert!(written.contains("const l2 = 'deux';\n"));
    assert!(written.contains("const l25 = 25;\n"));
    assert!(!written.contains("more"));
    assert_eq!(
        written,
        now.replace("const l2 = 2;\n", "const l2 = 'deux';\n")
    );
    // Every block left out: nothing to write, the caller refuses.
    assert_eq!(
        recalculated("Write", &input, &now, &content, &ids(&[&b[0], &b[1]])),
        None
    );
}

#[test]
fn a_new_file_written_keeps_its_blocks_kept() {
    let content = "un\ndeux\n\ntrois\n";
    let input = json!({ "file_path": "/p/new.txt", "content": content });
    let read = |_: &str| None;
    let c = changes("Write", &input, &Asked::default(), &read).unwrap();
    assert!(c[0].created);
    assert_eq!(c[0].current, "");
    // All of it is one block: left out, nothing is written.
    let b = block_ids("", content);
    assert_eq!(b.len(), 1);
    assert_eq!(
        recalculated("Write", &input, "", content, &ids(&[&b[0]])),
        None
    );
}

#[test]
fn edit_gets_its_new_string_made_again() {
    let now = pain();
    // One edit over lines 4 to 8: two blocks (line 4 changed, a line added after 7), line 5 and 6 untouched.
    let old = "const l4 = 4;\nconst l5 = 5;\nconst l6 = 6;\nconst l7 = 7;\n";
    let new = "const l4 = 'quatre';\nconst l5 = 5;\nconst l6 = 6;\nconst l7 = 7;\nconst mandat = 'RUM';\n";
    let input = json!({ "file_path": "/p/pain008.ts", "old_string": old, "new_string": new });
    let proposed = claude_applies("Edit", &input, &now);
    let b = block_ids(&now, &proposed);
    assert_eq!(b.len(), 2);
    let out = recalculated("Edit", &input, &now, &proposed, &ids(&[&b[1]])).unwrap();
    assert_eq!(out["old_string"], old, "old_string is kept as it was");
    assert_eq!(
        out["new_string"],
        "const l4 = 'quatre';\nconst l5 = 5;\nconst l6 = 6;\nconst l7 = 7;\n"
    );
    // What Claude Code writes with it: the first block, not the second.
    let written = claude_applies("Edit", &out, &now);
    assert_eq!(
        written,
        now.replace("const l4 = 4;\n", "const l4 = 'quatre';\n")
    );
    // The other one left out.
    let out = recalculated("Edit", &input, &now, &proposed, &ids(&[&b[0]])).unwrap();
    let written = claude_applies("Edit", &out, &now);
    assert!(written.contains("const l4 = 4;\n") && written.contains("const mandat = 'RUM';\n"));
}

#[test]
fn edit_inside_a_line_and_with_crlf() {
    // A part of a line replaced, the file in CRLF: the block is the whole line, new_string the part of it.
    let now = "alpha\r\nconst a = 1; const b = 2;\r\nomega\r\nconst c = 3;\r\n";
    let input = json!({ "file_path": "/p/x.ts", "old_string": "a = 1; const b = 2;\r\nomega\r\nconst c = 3", "new_string": "a = 10; const b = 2;\r\nomega\r\nconst c = 30" });
    let proposed = claude_applies("Edit", &input, now);
    let b = block_ids(now, &proposed);
    assert_eq!(b.len(), 2);
    let out = recalculated("Edit", &input, now, &proposed, &ids(&[&b[0]])).unwrap();
    assert_eq!(
        out["new_string"],
        "a = 1; const b = 2;\r\nomega\r\nconst c = 30"
    );
    assert_eq!(
        claude_applies("Edit", &out, now),
        "alpha\r\nconst a = 1; const b = 2;\r\nomega\r\nconst c = 30;\r\n"
    );
}

#[test]
fn edit_that_replaces_several_places_is_refused_part() {
    let now = "x = 1;\ny = 2;\nx = 1;\n";
    let input = json!({ "file_path": "/p/x", "old_string": "x = 1;", "new_string": "x = 9;", "replace_all": true });
    assert!(!takes_part("Edit", &input, now));
    let proposed = claude_applies("Edit", &input, now);
    let b = block_ids(now, &proposed);
    assert_eq!(b.len(), 2);
    assert_eq!(
        recalculated("Edit", &input, now, &proposed, &ids(&[&b[0]])),
        None
    );
    // Once in the file: it can.
    let once = "x = 1;\ny = 2;\n";
    assert!(takes_part("Edit", &input, once));
}

#[test]
fn multiedit_removes_the_edits_left_out() {
    let now = pain();
    let edits = json!([
        { "old_string": "const l3 = 3;", "new_string": "const l3 = 'trois';" },
        { "old_string": "const l12 = 12;", "new_string": "const l12 = 'douze';" },
        { "old_string": "const l27 = 27;", "new_string": "const l27 = 27;\nconst fin = true;" },
    ]);
    let input = json!({ "file_path": "/p/pain008.ts", "edits": edits });
    let proposed = claude_applies("MultiEdit", &input, &now);
    let b = block_ids(&now, &proposed);
    assert_eq!(b.len(), 3);
    let out = recalculated("MultiEdit", &input, &now, &proposed, &ids(&[&b[1]])).unwrap();
    // The second edit gone, the others as they were.
    assert_eq!(out["edits"], json!([edits[0], edits[2]]));
    let written = claude_applies("MultiEdit", &out, &now);
    assert!(written.contains("'trois'") && written.contains("const fin = true;"));
    assert!(written.contains("const l12 = 12;\n"));
}

#[test]
fn multiedit_makes_its_edits_again_when_an_edit_is_left_in_part() {
    let now = pain();
    // One edit with two blocks (lines 5 and 8), a second one on line 20.
    let edits = json!([
        {
            "old_string": "const l5 = 5;\nconst l6 = 6;\nconst l7 = 7;\nconst l8 = 8;",
            "new_string": "const l5 = 'cinq';\nconst l6 = 6;\nconst l7 = 7;\nconst l8 = 'huit';"
        },
        { "old_string": "const l20 = 20;", "new_string": "const l20 = 'vingt';" },
    ]);
    let input = json!({ "file_path": "/p/pain008.ts", "edits": edits });
    let proposed = claude_applies("MultiEdit", &input, &now);
    let b = block_ids(&now, &proposed);
    assert_eq!(b.len(), 3);
    // Line 8 left out: the first edit is made again, not removed.
    let out = recalculated("MultiEdit", &input, &now, &proposed, &ids(&[&b[1]])).unwrap();
    let written = claude_applies("MultiEdit", &out, &now);
    assert_eq!(
        written,
        now.replace("const l5 = 5;", "const l5 = 'cinq';")
            .replace("const l20 = 20;", "const l20 = 'vingt';")
    );
    // Each edit it made is found once in the text it applies to.
    for e in out["edits"].as_array().unwrap() {
        assert!(!e["old_string"].as_str().unwrap().is_empty());
    }
}

#[test]
fn multiedit_of_repeated_lines_finds_each_edit_once() {
    // The same line three times: each edit takes lines around it to be found once.
    let now = "a\nsame\nb\nsame\nc\nsame\nd\n";
    let edits = json!([{ "old_string": "a\nsame\nb\nsame\nc\nsame", "new_string": "a\nSAME\nb\nSAME\nc\nSAME" }]);
    let input = json!({ "file_path": "/p/x", "edits": edits });
    let proposed = claude_applies("MultiEdit", &input, now);
    let b = block_ids(now, &proposed);
    assert_eq!(b.len(), 3);
    let out = recalculated("MultiEdit", &input, now, &proposed, &ids(&[&b[1]])).unwrap();
    assert_eq!(
        claude_applies("MultiEdit", &out, now),
        "a\nSAME\nb\nsame\nc\nSAME\nd\n"
    );
}

#[test]
fn codex_patch_on_three_files_is_read_whole() {
    let files: HashMap<&str, String> = HashMap::from([
        ("/w/src/a.ts", "const a = 1;\nconst b = 2;\n".to_string()),
        ("/w/src/gone.ts", "bye\n".to_string()),
    ]);
    let input = json!({
        "file_path": "/w/src/a.ts",
        "changes": [
            { "path": "/w/src/a.ts", "kind": { "type": "update", "move_path": null }, "diff": "@@ -1,2 +1,2 @@\n-const a = 1;\n+const a = 2;\n const b = 2;\n" },
            { "path": "/w/src/new.ts", "kind": { "type": "add" }, "diff": "export const n = 1;\n" },
            { "path": "/w/src/gone.ts", "kind": { "type": "delete" }, "diff": "bye\n" },
        ]
    });
    let read = |p: &str| files.get(p).cloned();
    let c = changes("Edit", &input, &Asked::default(), &read).unwrap();
    assert_eq!(c.len(), 3);
    assert_eq!(c[0].proposed, "const a = 2;\nconst b = 2;\n");
    assert!(!c[0].created);
    assert!(c[1].created);
    assert_eq!(c[1].proposed, "export const n = 1;\n");
    assert!(c[2].deleted);
    assert_eq!(c[2].proposed, "");
}

#[test]
fn hunks_of_a_card_and_an_acp_diff_give_the_content_proposed() {
    let now = "one\ntwo\nthree\n";
    let hunks = json!([{ "oldStart": 2, "newStart": 2, "lines": ["-two", "+deux", " three"] }]);
    assert_eq!(
        apply(now, hunks.as_array().unwrap()).unwrap(),
        "one\ndeux\nthree\n"
    );
    let read = |_: &str| Some(now.to_string());
    let asked = Asked {
        hunks: Some(hunks),
        diff: None,
    };
    let c = changes("Edit", &json!({ "fileName": "/p/f.txt" }), &asked, &read).unwrap();
    assert_eq!(c[0].path, "/p/f.txt");
    assert_eq!(c[0].proposed, "one\ndeux\nthree\n");
    // ACP: its whole new text.
    let asked = Asked {
        hunks: None,
        diff: Some((
            "/p/f.txt".into(),
            Some(now.into()),
            "un\ntwo\nthree\n".into(),
        )),
    };
    let c = changes("edit", &json!({}), &asked, &read).unwrap();
    assert_eq!(c[0].proposed, "un\ntwo\nthree\n");
    // A command is not a write.
    assert_eq!(
        changes(
            "Bash",
            &json!({ "command": "ls" }),
            &Asked::default(),
            &read
        ),
        None
    );
}

#[test]
fn the_agent_is_told_which_blocks_and_why() {
    let now = pain();
    let proposed = now
        .replace(
            "const l22 = 22;\n",
            "const mandate = iban();\nconst l22b = 1;\n",
        )
        .replace("const l3 = 3;\n", "const l3 = 33;\n");
    let file = FileChange {
        path: "C:/w/src/sepa/pain008.ts".into(),
        current: now.clone(),
        proposed: proposed.clone(),
        created: false,
        deleted: false,
    };
    let b = blocks_of(&now, &proposed);
    let want = HashMap::from([(file.path.clone(), ids(&[&b[1].id]))]);
    let dropped = dropped_of(std::slice::from_ref(&file), &want).unwrap();
    let rel = |p: &str| p.trim_start_matches("C:/w/").to_string();
    let m = redo_message(Lang::Fr, &dropped, Some("garde isoDate"), &rel);
    assert_eq!(
        m,
        "Relecture : refais cette modification sans le bloc l. 22-23 (`const mandate = iban();`) de `src/sepa/pain008.ts`, et garde tout le reste tel que tu l'as proposé. Raison : « garde isoDate »."
    );
    let note = kept_note(Lang::En, &dropped, None, &rel);
    assert!(note.starts_with("Review: I accepted your change without the block l. 22-23"));
    assert!(note.contains("`src/sepa/pain008.ts`"));
    // A block that is no longer there: the proposal changed since it was read.
    let gone = HashMap::from([(file.path.clone(), ids(&["nope"]))]);
    assert!(dropped_of(&[file], &gone).is_err());
}
