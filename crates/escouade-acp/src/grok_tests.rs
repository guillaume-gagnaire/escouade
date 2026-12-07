//! GB-8 (ESC-92): what the client does of Grok Build's own requests, played on what the real grok 2.0.13 sent and read
//! (`tests/fixtures/grok/turn-question.jsonl`, `turn-plan.jsonl`, `turn-plan-revise.jsonl`, recorded by
//! `scripts/grok-record.mjs --fake-model`): its question is a question's card whose answer goes back as grok took it, its
//! plan the card « Plan à approuver », approved or sent back as grok took it.

use super::*;

const AGENT: &str = "grok-92";

fn decl() -> HarnessDecl {
    let v: Value =
        serde_json::from_str(include_str!("../../../plugins/grok/escouade-plugin.json")).unwrap();
    serde_json::from_value(v["contributes"]["harnesses"][0].clone()).unwrap()
}

fn recorded(text: &str) -> Vec<Value> {
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str::<Value>(l).unwrap())
        .collect()
}

/// The request `method` grok sent in a recorded stream, and the client's answer to it there.
fn exchange(flux: &[Value], method: &str) -> (Value, Value) {
    let asked = flux
        .iter()
        .find(|e| e["dir"] == "s2c" && e["msg"]["method"] == method)
        .unwrap()["msg"]
        .clone();
    let answer = flux
        .iter()
        .find(|e| {
            e["dir"] == "c2s" && e["msg"]["id"] == asked["id"] && e["msg"]["method"].is_null()
        })
        .unwrap()["msg"]
        .clone();
    (asked, answer)
}

fn lines(items: &[Item]) -> Vec<Value> {
    items
        .iter()
        .filter_map(|i| match i {
            Item::Write { line } => serde_json::from_str(line).ok(),
            _ => None,
        })
        .collect()
}

/// An agent of Grok in `mode`, its session open: what it told grok at `initialize`.
fn opened(mode: &str) -> (Agent, Value) {
    let attach = Attach {
        agent: AGENT.into(),
        cwd: "C:\\repo".into(),
        mode: mode.into(),
        lang: "fr".into(),
        ..Attach::default()
    };
    let mut a = Agent::new(&attach, &decl(), "2.3.0");
    let launch = a
        .launch(&LaunchParams {
            agent: AGENT.into(),
            cwd: "C:\\repo".into(),
            mode: mode.into(),
            lang: "fr".into(),
            ..LaunchParams::default()
        })
        .unwrap();
    let hello: Value = launch
        .writes
        .iter()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .find(|l| l["method"] == "initialize")
        .unwrap();
    // Each request of the client answered until its session is open (`authenticate`, `session/new`, its mode).
    let mut next = vec![json!({ "jsonrpc": "2.0", "id": hello["id"], "result": {
        "protocolVersion": 1, "authMethods": [{ "id": "cached_token", "name": "cached_token" }],
    } })];
    for _ in 0..6 {
        let mut more = Vec::new();
        for m in next.drain(..) {
            for l in lines(&a.frames(&[m.to_string()])) {
                let result = match l["method"].as_str() {
                    Some("session/new") => {
                        json!({ "sessionId": "s1", "modes": { "currentModeId": "default",
                        "availableModes": [{ "id": "default" }, { "id": "plan" }, { "id": "ask" }] } })
                    }
                    Some(_) if l["id"].is_number() => json!({}),
                    _ => continue,
                };
                more.push(json!({ "jsonrpc": "2.0", "id": l["id"], "result": result }));
            }
        }
        next = more;
    }
    (a, hello)
}

#[test]
fn the_client_says_it_takes_groks_questions() {
    let (_, hello) = opened("default");
    assert_eq!(
        hello["params"]["clientCapabilities"]["_meta"]["x.ai/ask_user_question"],
        true
    );
}

#[test]
fn groks_question_is_a_card_and_its_answer_goes_back_as_grok_took_it() {
    let flux = recorded(include_str!(
        "../../../tests/fixtures/grok/turn-question.jsonl"
    ));
    let (asked, answer) = exchange(&flux, "_x.ai/ask_user_question");
    // What grok made of that answer: the question answered.
    assert!(flux
        .iter()
        .any(|e| e["msg"]["params"]["update"]["status"] == "completed"
            && e["msg"]["params"]["update"]["toolCallId"] == asked["params"]["toolCallId"]));
    let (mut a, _) = opened("default");
    let items = a.frames(&[asked.to_string()]);
    let (request, questions) = items
        .iter()
        .find_map(|i| match i {
            Item::Question {
                request, questions, ..
            } => Some((request.clone(), questions.clone())),
            _ => None,
        })
        .expect("a question's card");
    assert_eq!(questions[0]["question"], "Rust ou TypeScript ?");
    assert_eq!(questions[0]["options"][0]["label"], "Rust");
    assert_eq!(questions[0]["multiSelect"], false);
    let out = a
        .answer_question(&request, &json!({ "Rust ou TypeScript ?": "Rust" }))
        .unwrap();
    let sent: Value = serde_json::from_str(&out[0]).unwrap();
    assert_eq!(sent["id"], answer["id"]);
    assert_eq!(sent["result"], answer["result"]);
}

#[test]
fn groks_plan_is_the_card_to_approve_and_its_approval_goes_back_as_grok_took_it() {
    let flux = recorded(include_str!("../../../tests/fixtures/grok/turn-plan.jsonl"));
    let (asked, answer) = exchange(&flux, "_x.ai/exit_plan_mode");
    // What grok made of it: out of its mode plan, by itself.
    assert!(flux
        .iter()
        .any(
            |e| e["msg"]["params"]["update"]["sessionUpdate"] == "current_mode_update"
                && e["msg"]["params"]["update"]["currentModeId"] == "default"
        ));
    let (mut a, _) = opened("plan");
    let items = a.frames(&[asked.to_string()]);
    let (request, plan) = items
        .iter()
        .find_map(|i| match i {
            Item::Permission {
                request,
                tool: Some(tool),
                input: Some(input),
                ..
            } if tool == "ExitPlanMode" => Some((request.clone(), input["plan"].clone())),
            _ => None,
        })
        .expect("the card « Plan à approuver »");
    assert!(plan
        .as_str()
        .unwrap()
        .starts_with("# Ajouter CONTRIBUTING.md"));
    assert!(items.iter().any(
        |i| matches!(i, Item::Todos { todos } if todos.as_array().is_some_and(|t| t.len() == 2))
    ));
    let out = a
        .answer_permission(&request, true, false, None, Some("default"))
        .unwrap();
    let sent: Value = serde_json::from_str(&out[0]).unwrap();
    assert_eq!(sent["id"], answer["id"]);
    assert_eq!(sent["result"], answer["result"]);
    // Grok's own `current_mode_update` to `default` leaves the mode the work goes on in.
    let mode = flux
        .iter()
        .rfind(|e| e["msg"]["params"]["update"]["sessionUpdate"] == "current_mode_update")
        .unwrap()["msg"]
        .clone();
    let (mut b, _) = opened("plan");
    let items = b.frames(&[asked.to_string()]);
    let request = items
        .iter()
        .find_map(|i| match i {
            Item::Permission { request, .. } => Some(request.clone()),
            _ => None,
        })
        .unwrap();
    b.answer_permission(&request, true, true, None, None)
        .unwrap();
    let after = b.frames(&[mode.to_string()]);
    assert!(
        after
            .iter()
            .all(|i| !matches!(i, Item::Mode { mode } if mode != "acceptEdits")),
        "« Accepter les modifications » kept: {after:?}"
    );
}

#[test]
fn groks_plan_sent_back_goes_with_what_the_user_said_as_grok_took_it() {
    let flux = recorded(include_str!(
        "../../../tests/fixtures/grok/turn-plan-revise.jsonl"
    ));
    let (asked, answer) = exchange(&flux, "_x.ai/exit_plan_mode");
    let (mut a, _) = opened("plan");
    let items = a.frames(&[asked.to_string()]);
    let request = items
        .iter()
        .find_map(|i| match i {
            Item::Permission { request, .. } => Some(request.clone()),
            _ => None,
        })
        .unwrap();
    let out = a
        .answer_permission(
            &request,
            false,
            false,
            Some("Ajoute une étape de relecture."),
            None,
        )
        .unwrap();
    let sent: Value = serde_json::from_str(&out[0]).unwrap();
    assert_eq!(sent["id"], answer["id"]);
    assert_eq!(sent["result"], answer["result"]);
    assert_eq!(out.len(), 1, "no mode set: Grok plans again");
}

#[test]
fn groks_questions_served_are_not_asked_in_text_kept_for_older_clients() {
    let d = decl();
    assert!(
        d.acp.as_ref().unwrap().questions_in_text,
        "kept for a client that does not know `grok`"
    );
    let (a, _) = opened("default");
    assert!(a.grok && !a.questions_in_text());
}
