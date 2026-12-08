use super::*;

/// A client that launches `grok --no-auto-update agent stdio` with `initialize`, and answers a mode with its line.
fn client(
    calls: &mut Vec<(String, Value)>,
) -> impl FnMut(&str, Value) -> Result<Value, Refusal> + '_ {
    move |m, params| {
        calls.push((m.to_string(), params.clone()));
        match m {
            method::LAUNCH => Ok(json!({
                "args": ["--no-auto-update", "agent", "stdio"],
                "writes": ["{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\"}"],
            })),
            method::SET_MODE => {
                Ok(json!({ "writes": [format!("set_mode {}", params["value"].as_str().unwrap())] }))
            }
            _ => Ok(json!({ "writes": [] })),
        }
    }
}

fn params(mode: &str) -> LaunchParams {
    LaunchParams {
        agent: "a-1".into(),
        cwd: "/home/u/projet".into(),
        model: "grok-4.7".into(),
        mode: mode.into(),
        lang: "fr".into(),
        start: StartAt::Resume {
            session: "s-1".into(),
        },
        ..LaunchParams::default()
    }
}

const PROMPT: &str = r#"{"jsonrpc":"2.0","id":7,"method":"session/prompt","params":{"sessionId":"s-1","prompt":[{"type":"text","text":"suite"}]}}"#;

fn ops(v: &Value) -> Vec<String> {
    v["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["op"].as_str().unwrap().to_string())
        .collect()
}

fn relaunch_of(v: &Value) -> Value {
    v["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["op"] == "relaunch")
        .unwrap()["launch"]
        .clone()
}

#[test]
fn bypass_or_accept_edits_to_ask_starts_grok_again_without_their_option_on_its_session() {
    for from in ["bypassPermissions", "acceptEdits"] {
        let mut calls = Vec::new();
        let mut run = Run::launched(params(from));
        let v = run.set_mode("default", &mut client(&mut calls)).unwrap();
        assert_eq!(ops(&v), ["notice", "relaunch", "write"], "{from}: {v}");
        let launch = relaunch_of(&v);
        assert_eq!(
            launch["args"],
            json!(["--no-auto-update", "agent", "stdio"])
        );
        // `initialize` goes to the new program behind its launch, not in it.
        assert!(
            launch["writes"].as_array().is_none_or(|w| w.is_empty()),
            "{launch}"
        );
        assert!(v["items"][2]["line"]
            .as_str()
            .unwrap()
            .contains("initialize"));
        let (m, p) = &calls[0];
        assert_eq!(m, method::LAUNCH);
        assert_eq!(p["mode"], "default");
        assert_eq!(
            p["start"],
            json!({ "kind": "resume", "session": "s-1" }),
            "{p}"
        );
        assert!(v["items"][0]["text"]
            .as_str()
            .unwrap()
            .contains("« Demander »"));
        assert_eq!(run.options, Options::Asks);
    }
}

#[test]
fn ask_to_bypass_or_accept_edits_starts_grok_with_their_option() {
    let mut calls = Vec::new();
    let mut run = Run::launched(params("default"));
    let v = run
        .set_mode("bypassPermissions", &mut client(&mut calls))
        .unwrap();
    assert_eq!(
        relaunch_of(&v)["args"],
        json!(["--no-auto-update", "agent", "--always-approve", "stdio"])
    );
    let v = run
        .set_mode("acceptEdits", &mut client(&mut calls))
        .unwrap();
    assert_eq!(
        relaunch_of(&v)["args"],
        json!([
            "--no-auto-update",
            "--permission-mode",
            "acceptEdits",
            "agent",
            "stdio"
        ])
    );
}

#[test]
fn ask_to_plan_and_back_goes_by_its_session_alone() {
    let mut calls = Vec::new();
    let mut run = Run::launched(params("default"));
    let v = run.set_mode("plan", &mut client(&mut calls)).unwrap();
    assert_eq!(v, json!({ "writes": ["set_mode plan"] }));
    let v = run.set_mode("default", &mut client(&mut calls)).unwrap();
    assert_eq!(v, json!({ "writes": ["set_mode default"] }));
    assert!(calls.iter().all(|(m, _)| m == method::SET_MODE));
    // A read-only agent has no option in any mode: nothing to start again.
    let mut p = params("default");
    p.read_only = true;
    let mut run = Run::launched(p);
    let v = run
        .set_mode("bypassPermissions", &mut client(&mut calls))
        .unwrap();
    assert_eq!(v, json!({ "writes": ["set_mode bypassPermissions"] }));
}

#[test]
fn less_never_waits_for_the_turn_under_way_which_ends_interrupted() {
    let mut calls = Vec::new();
    let mut run = Run::launched(params("bypassPermissions"));
    run.after(json!({ "writes": [PROMPT] }), &mut client(&mut calls))
        .unwrap();
    assert!(run.busy);
    let v = run.set_mode("default", &mut client(&mut calls)).unwrap();
    assert_eq!(ops(&v), ["turn", "notice", "relaunch", "write"], "{v}");
    assert_eq!(v["items"][0]["interrupted"], true);
    assert!(v["items"][1]["text"]
        .as_str()
        .unwrap()
        .contains("tour en cours est arrêté"));
    assert!(!run.busy);
}

#[test]
fn more_waits_for_the_end_of_the_turn_and_the_message_sent_behind_it_goes_to_the_new_program() {
    let mut calls = Vec::new();
    let mut run = Run::launched(params("default"));
    run.after(json!({ "writes": [PROMPT] }), &mut client(&mut calls))
        .unwrap();
    let v = run
        .set_mode("bypassPermissions", &mut client(&mut calls))
        .unwrap();
    assert_eq!(ops(&v), ["write", "notice"], "{v}");
    assert!(v["items"][1]["text"]
        .as_str()
        .unwrap()
        .contains("à la fin de son tour"));
    // A batch within the turn: nothing.
    let mid = json!({ "items": [{ "op": "text", "text": "…" }] });
    assert_eq!(
        run.after(mid.clone(), &mut client(&mut calls)).unwrap(),
        mid
    );
    // Its end, and a message the client held, sent behind it.
    calls.clear();
    let end = json!({ "items": [{ "op": "turn" }, { "op": "write", "line": PROMPT }] });
    let v = run.after(end, &mut client(&mut calls)).unwrap();
    assert_eq!(ops(&v), ["turn", "notice", "relaunch", "write"], "{v}");
    assert_eq!(
        relaunch_of(&v)["args"],
        json!(["--no-auto-update", "agent", "--always-approve", "stdio"])
    );
    let sent: Vec<&Value> = calls
        .iter()
        .filter(|(m, _)| m == method::SEND_MESSAGE)
        .map(|(_, p)| p)
        .collect();
    assert_eq!(sent.len(), 1);
    assert_eq!(
        sent[0]["content"],
        json!([{ "type": "text", "text": "suite" }])
    );
    // Back on « Demander » before the end of the turn: nothing put off.
    let mut run = Run::launched(params("default"));
    run.after(json!({ "writes": [PROMPT] }), &mut client(&mut calls))
        .unwrap();
    run.set_mode("bypassPermissions", &mut client(&mut calls))
        .unwrap();
    run.set_mode("default", &mut client(&mut calls)).unwrap();
    let end = json!({ "items": [{ "op": "turn" }] });
    assert_eq!(
        run.after(end.clone(), &mut client(&mut calls)).unwrap(),
        end
    );
}

#[test]
fn a_relaunch_that_cannot_be_made_stops_the_agent_and_says_why() {
    // Given again to the plugin started again: it has not Escouade's token.
    let attach = Attach {
        agent: "a-1".into(),
        cwd: "/home/u/projet".into(),
        mode: "bypassPermissions".into(),
        session: Some("s-1".into()),
        lang: "en".into(),
        ..Attach::default()
    };
    let mut calls = Vec::new();
    let mut run = Run::attached(&attach);
    let v = run.set_mode("default", &mut client(&mut calls)).unwrap();
    assert_eq!(ops(&v), ["stop"], "{v}");
    let reason = v["items"][0]["reason"].as_str().unwrap();
    assert!(
        reason.contains("“Ask”") && reason.contains("could not start again"),
        "{reason}"
    );
    // A launch the client refuses.
    let mut refusing = |m: &str, _: Value| -> Result<Value, Refusal> {
        match m {
            method::LAUNCH => Err(Refusal {
                code: -32000,
                message: "non".into(),
            }),
            _ => Ok(json!({})),
        }
    };
    let mut run = Run::launched(params("bypassPermissions"));
    let v = run.set_mode("default", &mut refusing).unwrap();
    assert_eq!(ops(&v), ["stop"], "{v}");
    assert!(v["items"][0]["reason"].as_str().unwrap().contains("(non)"));
}
