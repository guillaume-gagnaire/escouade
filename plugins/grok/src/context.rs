//! What an agent of Grok Build holds in its context, and its turn's usage, as ACP tells them (GB-9, docs/GROK-BUILD.md
//! §3.4). The client of `escouade-acp` reads ACP's `usage_update` and the `usage` of an answer to `session/prompt`, neither
//! of which `grok` 2.0.13 writes; it says them its own way, which this module reads in the frames before the client:
//!
//! - **the window of its model**: `totalContextTokens` in the `_meta` of each model it lists (`models.availableModels[]` of
//!   `session/new` and `session/load`, `_x.ai/models/update`), that of its current model (`currentModelId`, the option
//!   `model` of `config_option_update`, `model_changed` of `_x.ai/session_notification`, or the model Escouade set);
//! - **what a turn spent**: the `_meta` of the answer to `session/prompt` (`totalTokens`, `inputTokens`, `outputTokens`,
//!   `cachedReadTokens`, `reasoningTokens`), else the `usage` of `_x.ai/session_notification` `turn_completed`;
//! - **what its context holds**: the last call of the model, when it says one (`turn_usage` of `_x.ai/session_notification`
//!   [à vérifier : seen in its program, never in a flow]), else the turn's tokens, those of its last call in a turn of one
//!   call; told when it changes, never guessed.
//!
//! The notifications of another session than its own (a subagent's) are left aside.

use escouade_plugin_protocol::engine::{Item, TurnUsage};
use serde_json::Value;
use std::collections::HashMap;

/// What one agent's frames told so far.
#[derive(Debug, Default)]
pub struct Told {
    /// Its session, once told.
    session: Option<String>,
    /// Its current model.
    model: Option<String>,
    /// The window of each model it listed.
    windows: HashMap<String, u64>,
    /// The tokens of a call of the model this turn (`turn_usage`), which say its context better than the turn's.
    call: Option<u64>,
    /// What was last told: the tokens of its context and its window.
    last: (Option<u64>, Option<u64>),
}

/// The tokens a usage of Grok counts: `totalTokens` when it says it, else its input, its cache and its output.
fn tokens_of(u: &Value) -> Option<u64> {
    if let Some(t) = u["totalTokens"].as_u64() {
        return Some(t);
    }
    let n = |k: &str| u[k].as_u64();
    let parts = [n("inputTokens"), n("outputTokens")];
    if parts.iter().all(Option::is_none) {
        return None;
    }
    Some(parts.iter().flatten().sum())
}

/// A turn's usage as Escouade counts it: the input apart from the cache read. Grok's `inputTokens` holds the cache when
/// its `totalTokens` is the input and the output alone; else it is apart (`-p`: `input_tokens + cache_read + output`).
pub fn turn_usage(u: &Value) -> Option<TurnUsage> {
    let n = |k: &str| u[k].as_u64().unwrap_or(0);
    if !["inputTokens", "outputTokens", "totalTokens"]
        .iter()
        .any(|k| u[*k].is_u64())
    {
        return None;
    }
    let (input, output, cache) = (n("inputTokens"), n("outputTokens"), n("cachedReadTokens"));
    let within = u["totalTokens"].as_u64() == Some(input + output) && cache <= input;
    Some(TurnUsage {
        input: if within { input - cache } else { input },
        output,
        cache,
        cost: 0.0,
    })
}

impl Told {
    /// The models a list tells (`{currentModelId, availableModels}`): their windows, its current one.
    fn models(&mut self, m: &Value) {
        for model in m["availableModels"].as_array().into_iter().flatten() {
            if let (Some(id), Some(w)) = (
                model["modelId"].as_str(),
                model["_meta"]["totalContextTokens"].as_u64(),
            ) {
                self.windows.insert(id.to_string(), w);
            }
        }
        if let Some(id) = m["currentModelId"].as_str() {
            self.model = Some(id.to_string());
        }
    }

    /// Its model, as Escouade set it.
    pub fn set_model(&mut self, model: &str) {
        if !model.is_empty() {
            self.model = Some(model.to_string());
        }
    }

    /// The window of its current model: its own, else that of the model it is a variant of (`grok-4.7-medium`).
    fn window(&self) -> Option<u64> {
        let model = self.model.as_deref()?;
        self.windows.get(model).copied().or_else(|| {
            self.windows
                .iter()
                .filter(|(id, _)| model.starts_with(&format!("{id}-")))
                .max_by_key(|(id, _)| id.len())
                .map(|(_, w)| *w)
        })
    }

    /// Whether a notification of `session` is of its own session.
    fn own(&self, session: &Value) -> bool {
        match (session.as_str(), &self.session) {
            (Some(s), Some(own)) => s == own,
            _ => true,
        }
    }

    /// Reads one frame: the tokens its context holds when this frame tells them, and the usage of the turn it ends.
    fn frame(&mut self, msg: &Value) -> (Option<u64>, Option<TurnUsage>) {
        let result = &msg["result"];
        if result.is_object() {
            if let Some(s) = result["sessionId"].as_str() {
                self.session = Some(s.to_string());
            }
            if result["models"].is_object() {
                self.models(&result["models"]);
            }
            if result["_meta"]["modelState"].is_object() {
                self.models(&result["_meta"]["modelState"]);
            }
            // The end of its turn: what it spent, its context by its last call, else by the turn.
            if result["stopReason"].is_string() {
                let meta = &result["_meta"];
                let call = self.call.take();
                return (call.or_else(|| tokens_of(meta)), turn_usage(meta));
            }
            return (None, None);
        }
        let params = &msg["params"];
        match msg["method"].as_str() {
            Some("_x.ai/models/update") => self.models(params),
            Some("session/update") if self.own(&params["sessionId"]) => {
                let u = &params["update"];
                if u["sessionUpdate"] == "config_option_update" {
                    let model = u["configOptions"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .find(|o| o["id"] == "model")
                        .and_then(|o| o["currentValue"].as_str());
                    if let Some(m) = model {
                        self.set_model(m);
                    }
                }
            }
            Some("_x.ai/session_notification") if self.own(&params["sessionId"]) => {
                let u = &params["update"];
                match u["sessionUpdate"].as_str() {
                    // Its model, as 2.0.13 says it once its session is open.
                    Some("model_changed") => {
                        if let Some(m) = u["model_id"].as_str() {
                            self.set_model(m);
                        }
                    }
                    Some("turn_usage") => {
                        if let Some(t) = tokens_of(&u["usage"]) {
                            self.call = Some(t);
                            return (Some(t), None);
                        }
                    }
                    // Its turn's usage, before the answer, which may not say it.
                    Some("turn_completed") => {
                        let t = self.call.or_else(|| tokens_of(&u["usage"]));
                        return (t, None);
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        (None, None)
    }

    /// What a batch of frames tells, read before the client: the items the client made, with the usage of a turn it
    /// ended with none, and what the context holds when it changed, before the end of the turn when there is one.
    pub fn frames(&mut self, frames: &[String], items: &mut Vec<Item>) {
        let mut tokens = None;
        let mut spent = None;
        for f in frames {
            let Ok(msg) = serde_json::from_str::<Value>(f.trim()) else {
                continue;
            };
            let (t, u) = self.frame(&msg);
            tokens = t.or(tokens);
            spent = u.or(spent);
        }
        if let Some(spent) = spent {
            for item in items.iter_mut() {
                if let Item::Turn { usage, .. } = item {
                    if *usage == TurnUsage::default() {
                        *usage = spent;
                    }
                }
            }
        }
        let now = (tokens.or(self.last.0), self.window().or(self.last.1));
        if now != self.last && now != (None, None) {
            self.last = now;
            // Before the end of a turn, which goes alone to the agent and which the core acts on at once (its cache's
            // temperature, the agent saved and shown): its context then is already the turn's (ESC-100).
            let at = items
                .iter()
                .position(|i| matches!(i, Item::Turn { .. } | Item::Result { .. }))
                .unwrap_or(items.len());
            items.insert(
                at,
                Item::Context {
                    tokens: now.0,
                    window: now.1,
                },
            );
        }
    }
}
