//! What made a harness end a turn in error (ESC-853), read from its own frames: the kind of its end, never a word of the
//! conversation. The core reads it from the harness's lines before its plugin translates them (`plugins::harness`), so a
//! plugin need not tell it; app.log says it for each turn taken in error, and the core tells by it a real error from a
//! flag with no cause.
//!
//! What Claude Code 2.1.341 does, read in its binary (no API call): a `result` whose `subtype` is `success` has
//! `is_error: true` with the agent's final text for `result` when auto mode could not check some actions, which did not
//! run (`permission_denials` lists them, marked `auto_mode_unchecked`). In 2.1.351 the mark says why (ESC-898):
//! `no_verdict` (the check gave none, as in an outage), `no_check_in_session`, or `nobody_to_ask` (outside auto mode, the
//! call needed an approval nobody could give); « new values are additive », so any other is told without naming a reason.
//! An API error or a refused structured output
//! ends in a `success` with `is_error` too, the error's words for `result`, its assistant message carrying `error`.
//! The error subtypes (`error_during_execution`, `error_max_turns`, `error_max_budget_usd`,
//! `error_max_structured_output_retries`) carry `errors`. An ACP harness ends a turn in error only by an error answered
//! to its prompt (`stopReason` never makes one); Codex by a turn `failed`, Copilot by its `session.error`.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The kind of a turn's end, as its harness told it: no text of the conversation, nor of an error.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TurnCause {
    /// Claude Code's `subtype` of its `result`, Codex's `status` of its turn.
    pub subtype: Option<String>,
    /// `stop_reason` (Claude Code), `stopReason` (ACP).
    pub stop_reason: Option<String>,
    /// Its harness flagged the end an error (`is_error`, a turn `failed`, an error answered).
    pub is_error: bool,
    /// How many `errors` Claude Code listed.
    pub errors: usize,
    /// How many `permission_denials` it listed, and how many of them auto mode could not check.
    pub denials: usize,
    pub unchecked: usize,
    /// Why they were not checked, when the marks of all of them say the same, known, reason (ESC-898).
    pub why: Option<UncheckedWhy>,
    /// The tools they called, each once: their names alone, never their input.
    pub tools: Vec<String>,
    /// The kind of the error its harness named: a JSON-RPC code, `codexErrorInfo`, Copilot's `errorType`, the status of
    /// Claude Code's API error.
    pub code: Option<String>,
}

/// Why actions were refused without a check (ESC-898).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum UncheckedWhy {
    /// Auto mode's check gave no verdict on them, or does not run for the session.
    AutoMode,
    /// They needed an approval, and nobody could be asked.
    Nobody,
}

/// Actions of a turn that did not run for want of a check: how many, why, and their tools.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Unchecked {
    pub count: usize,
    /// None: the frame does not say, or they differ.
    pub why: Option<UncheckedWhy>,
    pub tools: Vec<String>,
}

impl Unchecked {
    /// Why a ticket they leave undone is blocked.
    pub fn reason(&self, lang: crate::i18n::Lang) -> String {
        let n = self.count;
        match self.why {
            Some(UncheckedWhy::AutoMode) => tr_in!(
                lang,
                "Le mode Auto n’a pas pu vérifier {n} action(s) de l’agent : elles n’ont pas tourné. Reprends-le, ou passe-le dans un autre mode.",
                "Auto mode could not check {n} action(s) of the agent: they did not run. Resume it, or switch it to another mode."
            ),
            Some(UncheckedWhy::Nobody) => tr_in!(
                lang,
                "{n} action(s) de l’agent demandaient un accord que personne ne pouvait donner : elles n’ont pas tourné. Reprends-le, ou passe-le dans un autre mode.",
                "{n} action(s) of the agent needed an approval nobody could give: they did not run. Resume it, or switch it to another mode."
            ),
            None => tr_in!(
                lang,
                "{n} action(s) de l’agent n’ont pas pu être vérifiées : elles n’ont pas tourné. Reprends-le, ou passe-le dans un autre mode.",
                "{n} action(s) of the agent could not be checked: they did not run. Resume it, or switch it to another mode."
            ),
        }
    }
}

/// Stop reasons of a reply that ended as replies do: none of them is the cause of an error.
const PLAIN_STOPS: [&str; 5] = [
    "end_turn",
    "tool_use",
    "stop_sequence",
    "pause_turn",
    "cancelled",
];

impl TurnCause {
    /// It names the cause of an error: an error subtype, `errors`, an error's kind, a stop that is not a reply's end.
    /// Actions left unchecked are none (`TurnVerdict::Unchecked`).
    pub fn names_one(&self) -> bool {
        self.subtype
            .as_deref()
            .is_some_and(|s| s.starts_with("error"))
            || self.subtype.as_deref() == Some("failed")
            || self.errors > 0
            || self.code.is_some()
            || self
                .stop_reason
                .as_deref()
                .is_some_and(|s| !PLAIN_STOPS.contains(&s))
    }

    /// The line of app.log, without a word of the conversation.
    pub fn describe(&self) -> String {
        let or_none = |v: &Option<String>| v.clone().unwrap_or_else(|| "none".into());
        format!(
            "subtype={} stop_reason={} is_error={} errors={} permission_denials={} auto_mode_unchecked={} code={}",
            or_none(&self.subtype),
            or_none(&self.stop_reason),
            self.is_error,
            self.errors,
            self.denials,
            self.unchecked,
            or_none(&self.code),
        )
    }
}

/// What the core makes of a turn its harness flagged an error, after a usage limit, a lost sign-in and a refusal were
/// set apart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TurnVerdict {
    /// The flag has no cause and its text is the agent's final reply: a turn that ended as turns do.
    Finished,
    /// The same, but some of its actions did not run for want of a check (ESC-898): finished in a conversation, where it
    /// is said with « Reprendre »; what blocks a ticket, whose loop must not go on on work left undone.
    Unchecked(Unchecked),
    /// A real error, its reason to be shown (the harness's own, else the cause named in words).
    Error(String),
}

/// The verdict on a turn Claude Code flagged an error: `cause` as its `result` told it, `error_told` an error told in the
/// turn (an API error's message), `failure` the reason its plugin gives, `reply` the agent's own final text.
pub fn judge(
    lang: crate::i18n::Lang,
    cause: Option<&TurnCause>,
    error_told: bool,
    failure: &str,
    reply: &str,
) -> TurnVerdict {
    let reply = reply.trim();
    // The reason given is the agent's reply: no word of an error.
    let is_reply = !reply.is_empty() && failure.trim() == reply;
    let Some(c) = cause else {
        return TurnVerdict::Error(if is_reply {
            tr_in!(
                lang,
                "Claude Code a marqué ce tour en erreur sans en donner la cause",
                "Claude Code flagged this turn an error without giving its cause"
            )
        } else {
            failure.to_string()
        });
    };
    // Its flag is theirs, unless a real error ended the turn too.
    if c.unchecked > 0 && !c.names_one() && !error_told {
        return TurnVerdict::Unchecked(Unchecked {
            count: c.unchecked,
            why: c.why,
            tools: c.tools.clone(),
        });
    }
    if !is_reply {
        return TurnVerdict::Error(failure.to_string());
    }
    if !c.names_one() && !error_told {
        return TurnVerdict::Finished;
    }
    TurnVerdict::Error(words(lang, c, error_told))
}

/// The cause named in words, when the harness gave none but the agent's reply.
fn words(lang: crate::i18n::Lang, c: &TurnCause, error_told: bool) -> String {
    let subtype = c.subtype.clone().unwrap_or_default();
    match subtype.as_str() {
        "error_max_turns" => {
            return tr_in!(
                lang,
                "Claude Code a atteint sa limite de tours (error_max_turns)",
                "Claude Code reached its turn limit (error_max_turns)"
            )
        }
        "error_max_budget_usd" => {
            return tr_in!(
                lang,
                "Claude Code a atteint son budget (error_max_budget_usd)",
                "Claude Code reached its budget (error_max_budget_usd)"
            )
        }
        s if s.starts_with("error") => {
            return tr_in!(
                lang,
                "Claude Code a arrêté le tour en erreur ({s})",
                "Claude Code ended the turn in error ({s})"
            )
        }
        _ => {}
    }
    if c.errors > 0 {
        let n = c.errors;
        return tr_in!(
            lang,
            "Claude Code a signalé {n} erreur(s) en fin de tour",
            "Claude Code reported {n} error(s) at the end of the turn"
        );
    }
    if let Some(s) = c
        .stop_reason
        .as_deref()
        .filter(|s| !PLAIN_STOPS.contains(s))
    {
        return tr_in!(
            lang,
            "Claude Code a arrêté le tour en erreur (stop_reason : {s})",
            "Claude Code ended the turn in error (stop_reason: {s})"
        );
    }
    if error_told {
        return tr_in!(
            lang,
            "Claude Code a signalé une erreur pendant le tour (voir la conversation)",
            "Claude Code reported an error during the turn (see the conversation)"
        );
    }
    tr_in!(
        lang,
        "Claude Code a marqué ce tour en erreur sans en donner la cause",
        "Claude Code flagged this turn an error without giving its cause"
    )
}

/// The mark of an action refused without a check, if this denial bears it: why, when it says so. Its `tool_input` is the
/// conversation's, never looked into.
fn unchecked_mark(denial: &Value) -> Option<Option<UncheckedWhy>> {
    const MARK: &str = "auto_mode_unchecked";
    let denial = denial.as_object()?;
    match denial.get(MARK) {
        None | Some(Value::Null | Value::Bool(false)) => denial
            .iter()
            .any(|(k, v)| k != "tool_input" && v == MARK)
            .then_some(None),
        Some(why) => Some(match why.as_str() {
            Some("no_verdict" | "no_check_in_session") => Some(UncheckedWhy::AutoMode),
            Some("nobody_to_ask") => Some(UncheckedWhy::Nobody),
            _ => None,
        }),
    }
}

/// A tool's name (`Bash`, `mcp__server__tool`): what does not look like one is left out.
fn tool_name(v: &Value) -> Option<String> {
    v.as_str()
        .filter(|s| {
            !s.is_empty()
                && s.len() <= 128
                && s.chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
        })
        .map(str::to_string)
}

/// A short name of a kind (`rate_limit`, `-32603`), never a sentence: what is not one is left out.
fn kind(v: &Value) -> Option<String> {
    let s = match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        _ => return None,
    };
    let fits = !s.is_empty()
        && s.len() <= 48
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'));
    fits.then_some(s)
}

/// The end of a turn in a frame of its harness, if it is one.
pub fn of_frame(f: &Value) -> Option<TurnCause> {
    // Claude Code's `result`.
    if f["type"] == "result" {
        let denials = f["permission_denials"].as_array();
        let marked: Vec<(&Value, Option<UncheckedWhy>)> = denials
            .into_iter()
            .flatten()
            .filter_map(|d| unchecked_mark(d).map(|why| (d, why)))
            .collect();
        let why = marked.first().and_then(|(_, why)| *why);
        let mut tools: Vec<String> = Vec::new();
        for name in marked
            .iter()
            .filter_map(|(d, _)| tool_name(&d["tool_name"]))
        {
            if !tools.contains(&name) {
                tools.push(name);
            }
        }
        return Some(TurnCause {
            subtype: kind(&f["subtype"]),
            stop_reason: kind(&f["stop_reason"]),
            is_error: f["is_error"] == true,
            errors: f["errors"].as_array().map_or(0, Vec::len),
            denials: denials.map_or(0, Vec::len),
            unchecked: marked.len(),
            why: why.filter(|_| marked.iter().all(|(_, w)| *w == why)),
            tools,
            code: kind(&f["api_error_status"]),
        });
    }
    // An ACP answer to its prompt (`stopReason`), or an error answered.
    if f["jsonrpc"] == "2.0" && f.get("id").is_some() && f.get("method").is_none() {
        if let Some(stop) = f["result"].get("stopReason") {
            return Some(TurnCause {
                stop_reason: kind(stop),
                ..Default::default()
            });
        }
        if f["error"].is_object() {
            return Some(TurnCause {
                is_error: true,
                code: kind(&f["error"]["code"]),
                ..Default::default()
            });
        }
        return None;
    }
    // Codex's turn that ended.
    if f["method"] == "turn/completed" {
        let turn = &f["params"]["turn"];
        let status = kind(&turn["status"]);
        return Some(TurnCause {
            is_error: status.as_deref() == Some("failed"),
            subtype: status,
            code: kind(&turn["error"]["codexErrorInfo"]),
            ..Default::default()
        });
    }
    // Copilot's error of its session.
    let event = if f["type"] == "session.error" {
        Some(f)
    } else {
        f["params"]["event"]
            .as_object()
            .filter(|e| e.get("type").and_then(Value::as_str) == Some("session.error"))
            .map(|_| &f["params"]["event"])
    };
    event.map(|e| TurnCause {
        is_error: true,
        code: kind(&e["data"]["errorType"]),
        ..Default::default()
    })
}

/// The end of a turn in a line its harness wrote, read only when it may hold one: most lines are not parsed.
pub fn of_line(line: &str) -> Option<TurnCause> {
    let may = line.contains("\"type\":\"result\"")
        || line.contains("\"stopReason\"")
        || (line.contains("\"jsonrpc\"") && line.contains("\"error\""))
        || line.contains("\"turn/completed\"")
        || line.contains("\"session.error\"");
    if !may {
        return None;
    }
    of_frame(&serde_json::from_str(line).ok()?)
}

#[cfg(test)]
#[path = "turncause_tests.rs"]
mod tests;
