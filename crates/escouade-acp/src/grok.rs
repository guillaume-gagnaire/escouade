//! What is Grok Build's own beside ACP (`grok agent stdio`, 2.0.13, GB-8: docs/GROK-BUILD.md § 3.1), for a harness whose
//! manifest names the extension `grok`: its questions (`_x.ai/ask_user_question`, sent to a client that says it takes them
//! by `clientCapabilities._meta["x.ai/ask_user_question"]`, else as Cursor's `cursor/ask_question`) are a question's
//! card, and the end of its mode plan (`_x.ai/exit_plan_mode`) the card « Plan à approuver ». The forms are those the real
//! grok sends and reads (`tests/fixtures/grok/turn-question.jsonl`, `turn-plan.jsonl`, `turn-plan-revise.jsonl`).

use serde_json::{json, Map, Value};

/// Grok's question, a request to the client.
pub const QUESTION: &str = "_x.ai/ask_user_question";

/// The end of Grok's mode plan, its plan to approve.
pub const PLAN: &str = "_x.ai/exit_plan_mode";

/// What the client says it takes, in `clientCapabilities._meta`: without it, Grok sends its questions as Cursor's.
pub const QUESTION_CAPABILITY: &str = "x.ai/ask_user_question";

/// The questions of `_x.ai/ask_user_question` (`questions`: `question`, `options` with `label` and `description`,
/// `multiSelect`), as the card shows them.
pub fn questions(p: &Value) -> Value {
    Value::Array(
        p["questions"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|q| {
                let options: Vec<Value> = q["options"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|o| {
                        json!({
                            "label": o["label"],
                            "description": o["description"].as_str().unwrap_or_default(),
                        })
                    })
                    .collect();
                json!({
                    "question": q["question"],
                    "header": q["header"].as_str().unwrap_or_default(),
                    "multiSelect": q["multiSelect"] == true,
                    "options": options,
                })
            })
            .collect(),
    )
}

/// The answer to `_x.ai/ask_user_question` from a card's `answers` (by question, its choices' labels joined by « , »,
/// or what the user wrote): by question as the card gives it, which Grok gives its model as the options' ids it names, or
/// as the text written. None answered: the questions declined (`cancelled`), the model going on by its own judgment.
pub fn question_outcome(params: &Value, answers: &Value) -> Value {
    let mut given = Map::new();
    for q in params["questions"].as_array().into_iter().flatten() {
        let Some(text) = q["question"].as_str() else {
            continue;
        };
        let answer = answers[text].as_str().unwrap_or_default().trim();
        if !answer.is_empty() {
            given.insert(text.to_string(), json!(answer));
        }
    }
    if given.is_empty() {
        json!({ "outcome": "cancelled" })
    } else {
        json!({ "outcome": "accepted", "answers": given })
    }
}

/// The plan of `_x.ai/exit_plan_mode` (`planContent`: the file Grok wrote, its front matter of name, overview and tasks
/// before it), as the card shows it: the plan alone.
pub fn plan_text(p: &Value) -> String {
    let content = p["planContent"].as_str().unwrap_or_default();
    let body = content
        .strip_prefix("---\n")
        .or_else(|| content.strip_prefix("---\r\n"))
        .and_then(|rest| {
            rest.find("\n---")
                .map(|end| rest[end + 4..].trim_start_matches(['\r', '\n']))
        })
        .unwrap_or(content);
    body.trim().to_string()
}

/// The tasks of the plan's front matter (`todos:` with `id`, `content`, `status`), as Cursor's `todos` give them.
pub fn plan_todos(p: &Value) -> Value {
    let content = p["planContent"].as_str().unwrap_or_default();
    let Some(front) = content
        .strip_prefix("---\n")
        .and_then(|rest| rest.find("\n---").map(|end| &rest[..end]))
    else {
        return json!([]);
    };
    let mut todos: Vec<Value> = Vec::new();
    let mut inside = false;
    for line in front.lines() {
        if line.starts_with("todos:") {
            inside = true;
            continue;
        }
        if !inside {
            continue;
        }
        if !line.starts_with(' ') {
            break;
        }
        let t = line.trim();
        let (start, field) = match t.strip_prefix("- ") {
            Some(f) => (true, f),
            None => (false, t),
        };
        if start {
            todos.push(json!({}));
        }
        if let (Some(last), Some((k, v))) = (todos.last_mut(), field.split_once(": ")) {
            let v = v.trim().trim_matches('"');
            if matches!(k, "id" | "content" | "status") {
                last[k] = json!(v);
            }
        }
    }
    Value::Array(todos)
}

/// The answer to a plan, and the mode its work starts in: approved, in « Demander » (« Pour cet agent »: « Accepter
/// les modifications »), Grok leaving its mode plan by itself; sent back, with what the user said, the planning goes on
/// (said nothing, Grok's model asks what to change).
pub fn plan_answer(
    allow: bool,
    always: bool,
    message: Option<&str>,
) -> (Value, Option<&'static str>) {
    match (allow, always) {
        (true, true) => (json!({ "outcome": "approved" }), Some("acceptEdits")),
        (true, false) => (json!({ "outcome": "approved" }), Some("default")),
        _ => match message.map(str::trim).filter(|m| !m.is_empty()) {
            Some(m) => (json!({ "outcome": "revise", "feedback": m }), None),
            None => (json!({ "outcome": "revise" }), None),
        },
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    /// `_x.ai/exit_plan_mode` as grok 2.0.13 sends it (`tests/fixtures/grok/turn-plan.jsonl`).
    fn plan() -> serde_json::Value {
        json!({
            "sessionId": "s", "toolCallId": "call_1",
            "planContent": "---\nname: Ajouter CONTRIBUTING\noverview: Ajouter un guide de contribution.\ntodos:\n  - id: ecrire\n    content: Écrire CONTRIBUTING.md\n    status: pending\n  - id: lier\n    content: Lier depuis le README\n    status: pending\nisProject: false\n---\n\n# Ajouter CONTRIBUTING.md\n\n1. Écrire le fichier.\n2. Le lier depuis le README.",
        })
    }

    #[test]
    fn the_plan_is_shown_without_its_front_matter_and_its_tasks_are_read_from_it() {
        assert_eq!(
            super::plan_text(&plan()),
            "# Ajouter CONTRIBUTING.md\n\n1. Écrire le fichier.\n2. Le lier depuis le README."
        );
        assert_eq!(
            super::plan_todos(&plan()),
            json!([
                { "id": "ecrire", "content": "Écrire CONTRIBUTING.md", "status": "pending" },
                { "id": "lier", "content": "Lier depuis le README", "status": "pending" },
            ])
        );
        let bare = json!({ "planContent": "# Un plan\n\nSans en-tête." });
        assert_eq!(super::plan_text(&bare), "# Un plan\n\nSans en-tête.");
        assert_eq!(super::plan_todos(&bare), json!([]));
    }

    #[test]
    fn a_plan_approved_or_sent_back_is_answered_as_grok_reads_it() {
        assert_eq!(
            super::plan_answer(true, false, None),
            (json!({ "outcome": "approved" }), Some("default"))
        );
        assert_eq!(super::plan_answer(true, true, None).1, Some("acceptEdits"));
        assert_eq!(
            super::plan_answer(false, false, Some(" Ajoute une relecture. ")),
            (
                json!({ "outcome": "revise", "feedback": "Ajoute une relecture." }),
                None
            )
        );
        assert_eq!(
            super::plan_answer(false, false, Some("")).0,
            json!({ "outcome": "revise" })
        );
    }

    #[test]
    fn a_question_is_a_card_and_its_answers_go_back_by_question() {
        let asked = json!({ "sessionId": "s", "toolCallId": "call_1", "mode": "default", "questions": [
            { "id": "langage", "question": "Rust ou TypeScript ?", "multiSelect": false, "options": [
                { "id": "rust", "label": "Rust", "description": "" },
                { "id": "ts", "label": "TypeScript", "description": "" },
            ] },
        ] });
        assert_eq!(
            super::questions(&asked),
            json!([{ "question": "Rust ou TypeScript ?", "header": "", "multiSelect": false, "options": [
                { "label": "Rust", "description": "" }, { "label": "TypeScript", "description": "" },
            ] }])
        );
        assert_eq!(
            super::question_outcome(&asked, &json!({ "Rust ou TypeScript ?": "Rust" })),
            json!({ "outcome": "accepted", "answers": { "Rust ou TypeScript ?": "Rust" } })
        );
        assert_eq!(
            super::question_outcome(&asked, &json!({ "Rust ou TypeScript ?": "  " })),
            json!({ "outcome": "cancelled" })
        );
    }
}
