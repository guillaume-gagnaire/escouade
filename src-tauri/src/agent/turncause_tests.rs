use super::*;
use serde_json::json;

#[test]
fn claude_codes_result_is_read_without_its_text() {
    let line = json!({"type":"result","subtype":"success","is_error":true,"stop_reason":"end_turn",
        "result":"Tout est fait, la PR est prête.","errors":[],
        "permission_denials":[{"tool_name":"Bash","tool_use_id":"t1","tool_input":{"command":"git push"},
            "auto_mode_unchecked":"no_verdict"},{"tool_name":"Write","tool_use_id":"t2",
            "tool_input":{"content":"auto_mode_unchecked"}}]})
    .to_string();
    let c = of_line(&line).expect("a result");
    assert_eq!(
        c,
        TurnCause {
            subtype: Some("success".into()),
            stop_reason: Some("end_turn".into()),
            is_error: true,
            errors: 0,
            denials: 2,
            unchecked: 1,
            why: Some(UncheckedWhy::AutoMode),
            tools: vec!["Bash".into()],
            code: None,
        }
    );
    assert!(!c.names_one());
    let said = c.describe();
    assert!(!said.contains("PR"), "{said}");
    assert!(!said.contains("git push"), "{said}");
    assert!(said.contains("auto_mode_unchecked=1"), "{said}");
}

#[test]
fn a_flag_with_nothing_beside_it_names_no_cause() {
    let c =
        of_frame(&json!({"type":"result","subtype":"success","is_error":true,"result":"Fini."}))
            .unwrap();
    assert!(!c.names_one());
    for (frame, why) in [
        (
            json!({"type":"result","subtype":"error_max_turns","is_error":true}),
            "error subtype",
        ),
        (
            json!({"type":"result","subtype":"success","is_error":true,"errors":["boom"]}),
            "errors",
        ),
        (
            json!({"type":"result","subtype":"success","is_error":true,"stop_reason":"max_tokens"}),
            "stop",
        ),
        (
            json!({"type":"result","subtype":"success","is_error":true,"api_error_status":529}),
            "API status",
        ),
    ] {
        assert!(of_frame(&frame).unwrap().names_one(), "{why}");
    }
}

/// ESC-898: why they were not checked is told only when the frame says it, the same for all of them.
#[test]
fn why_actions_were_not_checked_is_told_only_when_the_frame_says_it() {
    use UncheckedWhy::{AutoMode, Nobody};
    let denial = |mark: serde_json::Value| {
        let mut d =
            json!({"tool_name":"Bash","tool_use_id":"t","tool_input":{"command":"git push"}});
        for (k, v) in mark.as_object().unwrap() {
            d[k] = v.clone();
        }
        d
    };
    let mark = |v: &str| denial(json!({ "auto_mode_unchecked": v }));
    for (denials, unchecked, why) in [
        (vec![mark("no_verdict")], 1, Some(AutoMode)),
        (
            vec![mark("no_verdict"), mark("no_check_in_session")],
            2,
            Some(AutoMode),
        ),
        (
            vec![mark("nobody_to_ask"), mark("nobody_to_ask")],
            2,
            Some(Nobody),
        ),
        // Both, or a reason this version does not know: no reason is named.
        (vec![mark("no_verdict"), mark("nobody_to_ask")], 2, None),
        (vec![mark("nobody_to_ask"), mark("no_verdict")], 2, None),
        (vec![mark("something_new")], 1, None),
        (
            vec![denial(json!({ "auto_mode_unchecked": true }))],
            1,
            None,
        ),
        (
            vec![denial(json!({ "reason": "auto_mode_unchecked" }))],
            1,
            None,
        ),
        // Refused, not unchecked.
        (
            vec![
                denial(json!({})),
                denial(json!({ "auto_mode_unchecked": null })),
            ],
            0,
            None,
        ),
    ] {
        let c = of_frame(&json!({"type":"result","subtype":"success","is_error":true,
            "permission_denials": denials}))
        .unwrap();
        assert_eq!((c.unchecked, c.why), (unchecked, why), "{denials:?}");
        assert_eq!(c.tools.len(), usize::from(unchecked > 0), "{denials:?}");
    }
}

#[test]
fn actions_left_unchecked_are_not_an_error_unless_one_ended_the_turn_too() {
    use crate::i18n::Lang;
    let cause = |more: serde_json::Value| {
        let mut f = json!({"type":"result","subtype":"success","is_error":true,"stop_reason":"end_turn",
            "permission_denials":[{"tool_name":"Bash","auto_mode_unchecked":"nobody_to_ask"}]});
        for (k, v) in more.as_object().unwrap() {
            f[k] = v.clone();
        }
        of_frame(&f).unwrap()
    };
    let judged =
        |c: &TurnCause, told: bool, failure: &str| judge(Lang::Fr, Some(c), told, failure, "Fini.");
    let plain = cause(json!({}));
    let unchecked = TurnVerdict::Unchecked(Unchecked {
        count: 1,
        why: Some(UncheckedWhy::Nobody),
        tools: vec!["Bash".into()],
    });
    assert_eq!(judged(&plain, false, "Fini."), unchecked);
    // A turn that ended on a tool has no final reply: the flag is theirs all the same.
    assert_eq!(
        judged(&plain, false, "Claude Code a signalé une erreur"),
        unchecked
    );
    for (c, told, failure) in [
        (plain, true, "API Error: 500"),
        (
            cause(json!({"api_error_status": 529})),
            false,
            "API Error: 529",
        ),
        (
            cause(json!({"subtype": "error_max_turns"})),
            false,
            "error_max_turns",
        ),
    ] {
        assert_eq!(
            judged(&c, told, failure),
            TurnVerdict::Error(failure.into()),
            "{failure}"
        );
    }
}

#[test]
fn the_reason_of_a_ticket_names_auto_mode_only_when_it_is_its_check() {
    use crate::i18n::Lang;
    let said = |why| {
        Unchecked {
            count: 2,
            why,
            tools: vec!["Bash".into()],
        }
        .reason(Lang::Fr)
    };
    assert!(said(Some(UncheckedWhy::AutoMode))
        .starts_with("Le mode Auto n’a pas pu vérifier 2 action(s)"));
    for (why, start) in [
        (
            Some(UncheckedWhy::Nobody),
            "2 action(s) de l’agent demandaient un accord que personne ne pouvait donner",
        ),
        (None, "2 action(s) de l’agent n’ont pas pu être vérifiées"),
    ] {
        let said = said(why);
        assert!(said.starts_with(start), "{said}");
        assert!(!said.contains("mode Auto"), "{said}");
    }
}

#[test]
fn the_other_harnesses_ends_are_read_too() {
    let acp = of_line(r#"{"jsonrpc":"2.0","id":4,"result":{"stopReason":"end_turn"}}"#).unwrap();
    assert_eq!(acp.stop_reason.as_deref(), Some("end_turn"));
    assert!(!acp.names_one());
    let err = of_line(r#"{"jsonrpc":"2.0","id":4,"error":{"code":-32603,"message":"Internal error: secret words"}}"#)
        .unwrap();
    assert_eq!(err.code.as_deref(), Some("-32603"));
    assert!(err.is_error && err.names_one());
    assert!(!err.describe().contains("secret"));
    let codex = of_line(
        r#"{"method":"turn/completed","params":{"turn":{"status":"failed","error":{"message":"m","codexErrorInfo":"usageLimitExceeded"}}}}"#,
    )
    .unwrap();
    assert_eq!(codex.code.as_deref(), Some("usageLimitExceeded"));
    assert!(codex.is_error);
    // A sentence is never taken for a kind.
    let copilot =
        of_line(r#"{"type":"session.error","data":{"errorType":"the model said no"}}"#).unwrap();
    assert_eq!(copilot.code, None);
    // Most lines are not read at all.
    assert_eq!(
        of_line(r#"{"type":"assistant","message":{"content":"\"type\":\"result\""}}"#),
        None
    );
    assert_eq!(
        of_line(r#"{"jsonrpc":"2.0","method":"session/update","params":{}}"#),
        None
    );
}
