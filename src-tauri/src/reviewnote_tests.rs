use crate::i18n::check::french_in;
use crate::i18n::Lang::{En, Fr};
use crate::reviewnote::{excerpt, note, NoteKind, NotePart, ReviewMeta};

fn block(from: usize, to: usize, old: &str, new: &str, reason: &str) -> NotePart {
    NotePart {
        kind: NoteKind::Block,
        from,
        to,
        old: old.into(),
        new: new.into(),
        reason: reason.into(),
        created: false,
    }
}

#[test]
fn one_block_names_the_file_the_lines_the_excerpt_and_the_reason() {
    let text = note(
        Fr,
        "src/sepa/pain008.ts",
        &[block(
            22,
            25,
            "const mandate = isoDate(signed);",
            "if (!iban(account)) {",
            "La date est en ISO dans pain.008.",
        )],
    );
    assert_eq!(
        text,
        "Relecture de l'utilisateur : j'ai défait ton changement de `src/sepa/pain008.ts`, l. 22-25 \
         (`const mandate = isoDate(signed);` → `if (!iban(account)) {`). Raison : « La date est en ISO dans pain.008. » \
         Le fichier sur le disque n'a plus ce bloc ; relis-le avant d'y revenir, et n'y remets pas ce bloc sans me le demander."
    );
}

#[test]
fn without_a_reason_it_says_only_what_was_undone() {
    let text = note(Fr, "a.ts", &[block(5, 5, "x = 1;", "x = 2;", "  ")]);
    assert!(!text.contains("Raison"), "{text}");
    assert!(text.contains("l. 5 (`x = 1;` → `x = 2;`)."), "{text}");
}

#[test]
fn the_refusals_of_a_file_go_in_one_note() {
    let text = note(
        Fr,
        "a.ts",
        &[
            block(5, 5, "x = 1;", "x = 2;", "garde 1"),
            block(40, 41, "", "y();", ""),
        ],
    );
    assert!(
        text.starts_with(
            "Relecture de l'utilisateur : j'ai défait 2 de tes changements de `a.ts` :\n"
        ),
        "{text}"
    );
    assert!(
        text.contains("\n- l. 5 (`x = 1;` → `x = 2;`). Raison : « garde 1 »\n"),
        "{text}"
    );
    assert!(text.contains("\n- l. 40-41 (ajout de `y();`)\n"), "{text}");
    assert!(
        text.ends_with("n'y remets pas ces blocs sans me le demander."),
        "{text}"
    );
}

#[test]
fn a_file_refused_whole_and_a_new_file_deleted() {
    let back = note(
        Fr,
        "a.ts",
        &[NotePart {
            kind: NoteKind::File,
            reason: "pas ce fichier".into(),
            ..Default::default()
        }],
    );
    assert!(
        back.contains("j'ai remis `a.ts` tel qu'il était au début de ton tour"),
        "{back}"
    );
    assert!(back.contains("Raison : « pas ce fichier »"), "{back}");
    let gone = note(
        En,
        "t.test.ts",
        &[NotePart {
            kind: NoteKind::File,
            created: true,
            ..Default::default()
        }],
    );
    assert!(
        gone.contains("I deleted `t.test.ts`, which you created during this turn"),
        "{gone}"
    );
    assert_eq!(french_in(&gone), None, "{gone}");
}

#[test]
fn what_undo_put_back_after_the_note_went() {
    let text = note(
        Fr,
        "a.ts",
        &[NotePart {
            kind: NoteKind::PutBack,
            from: 22,
            to: 25,
            ..Default::default()
        }],
    );
    assert_eq!(
        text,
        "Relecture de l'utilisateur : j'ai annulé mon refus, ton changement de `a.ts`, l. 22-25, est de nouveau sur le disque. Oublie ma note précédente sur ce bloc."
    );
}

#[test]
fn in_english_nothing_is_french() {
    for parts in [
        vec![block(22, 25, "a", "b", "Keep isoDate")],
        vec![block(1, 1, "a", "", "x"), block(3, 3, "", "b", "")],
        vec![NotePart {
            kind: NoteKind::File,
            ..Default::default()
        }],
        vec![NotePart {
            kind: NoteKind::PutBack,
            from: 2,
            to: 2,
            ..Default::default()
        }],
    ] {
        let text = note(En, "src/a.ts", &parts);
        assert_eq!(french_in(&text), None, "{text}");
        assert!(text.starts_with("The user's review: I "), "{text}");
    }
}

#[test]
fn an_excerpt_is_the_first_line_cut_short() {
    assert_eq!(excerpt("  const a = 1;\nconst b = 2;"), "const a = 1; …");
    assert_eq!(excerpt(&"x".repeat(80)), format!("{}…", "x".repeat(48)));
    assert_eq!(excerpt("a `b` c"), "a 'b' c");
    assert_eq!(excerpt("\n\n"), "");
}

#[test]
fn the_meta_of_the_conversation_reads_its_parts() {
    let m = ReviewMeta::of(
        "a.ts",
        &[block(5, 5, "a", "b", "r1"), block(9, 9, "c", "d", "")],
    );
    assert_eq!(m.kind, "blocks");
    assert_eq!(m.count, 2);
    assert_eq!(m.reasons, vec!["r1".to_string()]);
    let f = ReviewMeta::of(
        "a.ts",
        &[NotePart {
            kind: NoteKind::File,
            created: true,
            ..Default::default()
        }],
    );
    assert_eq!((f.kind.as_str(), f.created), ("file", true));
}
