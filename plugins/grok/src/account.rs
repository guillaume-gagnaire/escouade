//! What an account of Grok Build tells by a process of its own (`account/read`, GB-4, docs/GROK-BUILD.md §3.3): its models,
//! as `grok models` lists them, for the menu of an account none of whose agents has opened a session yet. Once one has,
//! the menu is what ACP told (`configOptions` of `session/new`, the client's `Ready`). Its quota is no read: nothing a
//! machine reads tells it (§3.4), its usage is a link to grok.com (the core's).
//!
//! `grok models` prints one model a line [à vérifier, GB-7: its exact form]: each line's first word is taken when it
//! looks like a model's id, a title or a blank line left aside. `grok-build`, its default (§3.3), is the default when
//! listed; else the first.

use escouade_plugin_protocol::engine::{AccountLines, AccountRead, AccountStep, EnvVar, Launch};
use serde_json::{json, Value};

/// Its default model.
pub const DEFAULT_MODEL: &str = "grok-build";

/// The efforts its manifest declares, offered for each model listed.
fn efforts() -> Vec<String> {
    escouade_acp::plugin::harnesses_of(crate::MANIFEST)
        .into_iter()
        .next()
        .map(|h| h.efforts)
        .unwrap_or_default()
}

/// The first step of a read of its account: its models.
pub fn read(r: &AccountRead) -> AccountStep {
    match r.read.as_str() {
        "models" => AccountStep::start(
            Launch {
                args: vec!["models".into(), "--no-auto-update".into()],
                env: vec![EnvVar {
                    name: "GROK_DISABLE_AUTOUPDATER".into(),
                    value: "1".into(),
                }],
                ..Launch::default()
            },
            Vec::new(),
            json!({ "listed": "" }),
        ),
        other => AccountStep::failed(format!("Grok Build reads no {other}")),
    }
}

/// Whether `word` looks like a model's id: letters, digits, `-`, `.`, `_`, `/`, `:`, a letter first.
fn model_id(word: &str) -> bool {
    word.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
        && word
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_' | '/' | ':'))
        && !word.ends_with(':')
}

/// The models `text` lists, in its order, each once.
pub fn listed(text: &str) -> Vec<Value> {
    let mut ids: Vec<String> = Vec::new();
    for line in text.lines() {
        let Some(word) = line.split_whitespace().next() else {
            continue;
        };
        let word = word.trim_start_matches(['*', '-', '•']).trim();
        if model_id(word)
            && !ids.iter().any(|i| i == word)
            && word.chars().any(|c| c == '-' || c.is_ascii_digit())
        {
            ids.push(word.to_string());
        }
    }
    let default = match ids.iter().any(|i| i == DEFAULT_MODEL) {
        true => DEFAULT_MODEL.to_string(),
        false => ids.first().cloned().unwrap_or_default(),
    };
    let efforts = efforts();
    ids.into_iter()
        .map(|id| {
            json!({
                "id": id, "label": id, "efforts": efforts, "defaultEffort": null,
                "images": false, "default": id == default,
            })
        })
        .collect()
}

/// What `grok models` wrote, gathered until it ends: its models, none when it lists none (or fails).
pub fn lines(l: &AccountLines) -> AccountStep {
    let mut text = l.state["listed"].as_str().unwrap_or_default().to_string();
    for line in &l.lines {
        text.push_str(line);
        text.push('\n');
    }
    if !l.ended {
        return AccountStep::more(Vec::new(), json!({ "listed": text }));
    }
    let models = match l.code {
        Some(0) | None => listed(&text),
        Some(_) => Vec::new(),
    };
    AccountStep::done(match models.is_empty() {
        true => Value::Null,
        false => Value::Array(models),
    })
}
