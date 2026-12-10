use super::*;
use serde_json::json;

#[test]
fn claude_codes_result_is_read_without_its_text() {
    let line = json!({"type":"result","subtype":"success","is_error":true,"stop_reason":"end_turn",
        "result":"Tout est fait, la PR est prête.","errors":[],
        "permission_denials":[{"tool_name":"Bash","tool_use_id":"t1","tool_input":{"command":"git push"},
            "reason":"auto_mode_unchecked"},{"tool_name":"Write","tool_use_id":"t2","tool_input":{}}]})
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
            code: None,
        }
    );
    assert!(c.names_one());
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
    ] {
        assert!(of_frame(&frame).unwrap().names_one(), "{why}");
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
