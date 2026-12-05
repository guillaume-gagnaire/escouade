//! The texts Grok Build writes (`engine/oneShot`, « textes rédigés »): one question to `grok -p --output-format json`, with
//! no session of the agent's, no MCP server, and no tool but reading for a question that reads its folder.
//!
//! - The question goes on its input (`-p` with no text reads it there): a text drafted from a long diff fits no command
//!   line, and nothing of it is in the arguments. The instructions go before it, in a block of their own.
//! - Its permissions: `--permission-mode dontAsk` refuses every tool no rule allows; a question that reads its folder
//!   (`reading`) is allowed `Read` alone. Nothing asks, nothing writes.
//! - Its variables: those its agents have (`acp.env` of the manifest: no update of its own, nor the MCP servers and hooks
//!   of Claude Code and Cursor); the account's `GROK_HOME` and `XAI_API_KEY` are the core's.
//! - Its answer (`-p --output-format json`): one object, `text`, `sessionId` and `stopReason` [à vérifier, GB-7].

use escouade_plugin_protocol::engine::{
    EnvVar, OneShotLaunch, OneShotOutput, OneShotParams, OneShotText,
};
use serde_json::Value;

/// The variables of its agents' launches, as its manifest gives them.
fn env() -> Vec<EnvVar> {
    escouade_acp::plugin::harnesses_of(crate::MANIFEST)
        .into_iter()
        .next()
        .and_then(|h| h.acp)
        .map(|acp| {
            acp.env
                .into_iter()
                .map(|(name, value)| EnvVar { name, value })
                .collect()
        })
        .unwrap_or_default()
}

/// Whether `model` can go after `-m` as it is: a name, never another option.
fn plain(model: &str) -> bool {
    !model.is_empty()
        && !model.starts_with('-')
        && model.chars().all(|c| {
            c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/' | ':' | '[' | ']' | '=')
        })
}

/// How the core runs the question `p`.
pub fn launch(p: &OneShotParams, lang: &str) -> Result<OneShotLaunch, String> {
    if p.weight == "given" {
        return Err(match lang {
            "en" => "Grok Build does not answer without its tools".to_string(),
            _ => "Grok Build ne répond pas sans ses outils".to_string(),
        });
    }
    let mut args: Vec<String> = [
        "--no-auto-update",
        "--output-format",
        "json",
        "--permission-mode",
        "dontAsk",
    ]
    .iter()
    .map(|a| a.to_string())
    .collect();
    if p.weight == "reading" {
        args.extend(["--allow".to_string(), "Read".to_string()]);
    }
    if plain(&p.model) {
        args.extend(["-m".to_string(), p.model.clone()]);
    }
    args.push("-p".to_string());
    let question = match p.system.trim() {
        "" => p.prompt.clone(),
        system => format!("<instructions>\n{system}\n</instructions>\n\n{}", p.prompt),
    };
    Ok(OneShotLaunch {
        args,
        env: env(),
        input: Some(question),
        ..OneShotLaunch::default()
    })
}

/// The object it answered: the last line of its output that is one, or its whole output.
fn answer(stdout: &str) -> Option<Value> {
    let object = |s: &str| {
        serde_json::from_str::<Value>(s.trim())
            .ok()
            .filter(Value::is_object)
    };
    stdout
        .lines()
        .rev()
        .find_map(object)
        .or_else(|| object(stdout))
}

/// Its answer, from what `grok -p --output-format json` wrote, or why there is none.
pub fn read(o: &OneShotOutput, lang: &str) -> Result<OneShotText, String> {
    let said = || {
        o.stderr
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .map(str::to_string)
    };
    let Some(v) = answer(&o.stdout) else {
        return Err(said().unwrap_or_else(|| match lang {
            "en" => "Grok Build gave no answer".to_string(),
            _ => "Grok Build n’a rien répondu".to_string(),
        }));
    };
    if let Some(e) = v.get("error").filter(|e| !e.is_null()) {
        let e = e["message"].as_str().or(e.as_str()).unwrap_or("error");
        return Err(e.to_string());
    }
    let text = v["text"].as_str().unwrap_or_default().trim().to_string();
    if text.is_empty() {
        let why = v["stopReason"].as_str().unwrap_or("?");
        return Err(match lang {
            "en" => format!("Grok Build gave an empty answer ({why})"),
            _ => format!("Grok Build a rendu une réponse vide ({why})"),
        });
    }
    Ok(OneShotText { text })
}
