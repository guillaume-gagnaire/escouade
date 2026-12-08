//! A mode that changes Grok's options at its launch, on an agent that runs (ESC-96): « Édits auto » and Bypass are no
//! mode of its session but an option of its program (`by_mode`), so going to or from one of them starts Grok again with
//! the options of the new mode, on its session (`session/load`, as after a restart of the app), by the protocol's own
//! way: the answer to `engine/setMode` (or to the batch that ends its turn) is `Item::Relaunch`, then the client's
//! `initialize` (`Item::Write`). The client is given the launch again (`engine/launch` with `start: resume`), as for a
//! new program: what it waited for of the old one is forgotten, the messages it held go to the new one once its session
//! is open.
//!
//! When: a mode that allows less never waits; Grok is started again at once, its turn under way stopped (said ended,
//! interrupted). One that allows more waits for the end of its turn, if one runs: Grok asks, meanwhile, as its program
//! does. A mode whose options are those of its program (« Demander » and Plan) goes by `session/set_mode` alone.
//! A relaunch the plugin cannot make (it started again since the agent's launch, and has not what it was launched
//! with: Escouade's token; or the launch is refused) stops the agent, said (`Item::Stop`): it never goes on with the
//! rights of its former mode. One the core cannot start stops it too (`ProcessEngineProcess::run`).

use escouade_plugin_protocol::engine::{method, Attach, Launch, LaunchParams, StartAt};
use escouade_plugin_protocol::Refusal;
use serde_json::{json, Value};

/// What Grok's program was given at its launch for its mode: nothing, `--permission-mode acceptEdits`, or
/// `--always-approve`; in the order of what they let through.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Options {
    Asks,
    AcceptEdits,
    AlwaysApprove,
}

impl Options {
    /// Those of `mode`; a read-only agent gets none (`by_mode`).
    pub fn of(mode: &str, read_only: bool) -> Self {
        match mode {
            _ if read_only => Options::Asks,
            "acceptEdits" => Options::AcceptEdits,
            "bypassPermissions" => Options::AlwaysApprove,
            _ => Options::Asks,
        }
    }
}

/// An agent's program, as the plugin knows it.
#[derive(Debug)]
pub struct Run {
    agent: String,
    /// What it was launched with, its mode the one asked last; None for an agent given again to the plugin started again
    /// since (`engine/attach` does not tell Escouade's token).
    params: Option<LaunchParams>,
    /// What its program runs with.
    options: Options,
    read_only: bool,
    lang: String,
    /// Its session, as the client told it.
    session: Option<String>,
    /// A prompt runs.
    busy: bool,
    /// A mode that allows more, waiting for the end of its turn.
    pending: Option<String>,
}

impl Run {
    pub fn launched(p: LaunchParams) -> Self {
        let session = match &p.start {
            StartAt::Resume { session } => Some(session.clone()),
            _ => None,
        };
        Run {
            agent: p.agent.clone(),
            options: Options::of(&p.mode, p.read_only),
            read_only: p.read_only,
            lang: p.lang.clone(),
            session,
            busy: false,
            pending: None,
            params: Some(p),
        }
    }

    pub fn attached(a: &Attach) -> Self {
        Run {
            agent: a.agent.clone(),
            params: None,
            options: Options::of(&a.mode, a.read_only),
            read_only: a.read_only,
            lang: a.lang.clone(),
            session: a.session.clone(),
            busy: a.running,
            pending: None,
        }
    }

    fn lang(&self) -> String {
        if self.lang.is_empty() {
            super::lang()
        } else {
            self.lang.clone()
        }
    }

    /// The mode `mode` asked: by its session alone, or by a relaunch, now or at the end of its turn.
    pub fn set_mode(
        &mut self,
        mode: &str,
        acp: &mut dyn FnMut(&str, Value) -> Result<Value, Refusal>,
    ) -> Result<Value, Refusal> {
        if let Some(p) = &mut self.params {
            p.mode = mode.to_string();
        }
        let set = json!({ "agent": self.agent, "value": mode });
        let want = Options::of(mode, self.read_only);
        if want == self.options {
            self.pending = None;
            return acp(method::SET_MODE, set);
        }
        if want > self.options && self.busy {
            self.pending = Some(mode.to_string());
            let mut items = items_of(acp(method::SET_MODE, set)?);
            items.push(notice("info", later(&self.lang(), mode)));
            return Ok(json!({ "items": items }));
        }
        self.pending = None;
        let mut items = Vec::new();
        let stopped = std::mem::take(&mut self.busy);
        if stopped {
            items.push(json!({ "op": "turn", "interrupted": true }));
        }
        Ok(self.relaunch(items, Vec::new(), mode, stopped, acp))
    }

    /// What the client answered `v`, read: its session, its turns; at the end of one, the relaunch put off.
    pub fn after(
        &mut self,
        v: Value,
        acp: &mut dyn FnMut(&str, Value) -> Result<Value, Refusal>,
    ) -> Result<Value, Refusal> {
        let ended = self.observe(&v);
        if self.pending.is_none() || (self.busy && !ended) {
            return Ok(v);
        }
        let Some(mode) = self.pending.take() else {
            return Ok(v);
        };
        // A message the client sent behind the end of the turn goes to the new program.
        let mut items = items_of(v);
        let prompts = take_prompts(&mut items);
        self.busy = false;
        Ok(self.relaunch(items, prompts, &mode, false, acp))
    }

    /// Its session and its turns as `v` tells them; whether a turn ended there.
    fn observe(&mut self, v: &Value) -> bool {
        let mut ended = false;
        for w in v["writes"].as_array().into_iter().flatten() {
            if w.as_str().is_some_and(is_prompt) {
                self.busy = true;
            }
        }
        for i in v["items"].as_array().into_iter().flatten() {
            match i["op"].as_str().unwrap_or_default() {
                "write" if i["line"].as_str().is_some_and(is_prompt) => self.busy = true,
                "turn" | "result" => {
                    self.busy = false;
                    ended = true;
                }
                "start" | "session" | "conversation" => {
                    if let Some(s) = i["session"].as_str().filter(|s| !s.is_empty()) {
                        self.session = Some(s.to_string());
                    }
                }
                _ => {}
            }
        }
        ended
    }

    /// `items`, then Grok started again in `mode` on its session, the messages `prompts` held for its new program; or,
    /// when it cannot be, the agent stopped.
    fn relaunch(
        &mut self,
        mut items: Vec<Value>,
        prompts: Vec<Value>,
        mode: &str,
        stopped: bool,
        acp: &mut dyn FnMut(&str, Value) -> Result<Value, Refusal>,
    ) -> Value {
        let lang = self.lang();
        let Some(mut p) = self.params.clone() else {
            items.push(
                json!({ "op": "stop", "reason": cannot(&lang, mode, &plugin_restarted(&lang)) }),
            );
            return json!({ "items": items });
        };
        p.mode = mode.to_string();
        if let Some(s) = &self.session {
            p.start = StartAt::Resume { session: s.clone() };
        }
        p.recap = None;
        p.relay = None;
        let launched = serde_json::to_value(&p)
            .map_err(|e| e.to_string())
            .and_then(|params| super::launch(acp, params, &p).map_err(|r| r.message))
            .and_then(|v| serde_json::from_value::<Launch>(v).map_err(|e| e.to_string()));
        let mut launch = match launched {
            Ok(l) => l,
            Err(why) => {
                items.push(json!({ "op": "stop", "reason": cannot(&lang, mode, &why) }));
                return json!({ "items": items });
            }
        };
        // Held by the client until the session of the new program is open.
        for blocks in prompts {
            let send = json!({ "agent": self.agent, "uuid": "", "text": "", "content": blocks });
            if let Err(e) = acp(method::SEND_MESSAGE, send) {
                items.push(notice("error", e.message));
            }
        }
        let writes = std::mem::take(&mut launch.writes);
        items.push(notice("info", relaunched(&lang, mode, stopped)));
        items.push(json!({ "op": "relaunch", "launch": launch }));
        items.extend(
            writes
                .into_iter()
                .map(|line| json!({ "op": "write", "line": line })),
        );
        self.options = Options::of(mode, self.read_only);
        self.params = Some(p);
        json!({ "items": items })
    }
}

/// A line written to Grok that begins a turn.
fn is_prompt(line: &str) -> bool {
    serde_json::from_str::<Value>(line)
        .is_ok_and(|m| m["method"] == "session/prompt" && m.get("id").is_some())
}

/// The items of an answer, its writes first.
fn items_of(v: Value) -> Vec<Value> {
    let mut items: Vec<Value> = v["writes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(|line| json!({ "op": "write", "line": line }))
        .collect();
    if let Value::Array(more) = v["items"].clone() {
        items.extend(more);
    }
    items
}

/// The prompts written in `items`, taken out: their blocks.
fn take_prompts(items: &mut Vec<Value>) -> Vec<Value> {
    let mut prompts = Vec::new();
    items.retain(|i| {
        let line = i["line"].as_str().filter(|_| i["op"] == "write");
        match line.and_then(|l| serde_json::from_str::<Value>(l).ok()) {
            Some(m) if m["method"] == "session/prompt" && m.get("id").is_some() => {
                prompts.push(m["params"]["prompt"].clone());
                false
            }
            _ => true,
        }
    });
    prompts
}

fn notice(level: &str, text: String) -> Value {
    json!({ "op": "notice", "level": level, "text": text })
}

fn en(lang: &str) -> bool {
    lang.starts_with("en")
}

/// The name of `mode` in the app.
fn label(lang: &str, mode: &str) -> String {
    match (mode, en(lang)) {
        ("default", false) => "Demander",
        ("default", true) => "Ask",
        ("acceptEdits", false) => "Édits auto",
        ("acceptEdits", true) => "Accept edits",
        ("bypassPermissions", _) => "Bypass",
        ("plan", _) => "Plan",
        (other, _) => other,
    }
    .to_string()
}

fn relaunched(lang: &str, mode: &str, stopped: bool) -> String {
    let m = label(lang, mode);
    match (en(lang), stopped) {
        (false, false) => format!("Grok relancé en mode « {m} », qui change ses options de lancement : sa session reprend où elle en était."),
        (false, true) => format!("Grok relancé en mode « {m} », qui change ses options de lancement : son tour en cours est arrêté, sa session reprend où elle en était."),
        (true, false) => format!("Grok started again in “{m}” mode, which changes its launch options: its session goes on where it was."),
        (true, true) => format!("Grok started again in “{m}” mode, which changes its launch options: its turn under way is stopped, its session goes on where it was."),
    }
}

fn later(lang: &str, mode: &str) -> String {
    let m = label(lang, mode);
    if en(lang) {
        format!("Grok goes into “{m}” mode at the end of its turn: this mode changes its launch options, and it starts again with them then.")
    } else {
        format!("Grok passe en mode « {m} » à la fin de son tour : ce mode change ses options de lancement, il est alors relancé avec elles.")
    }
}

fn cannot(lang: &str, mode: &str, why: &str) -> String {
    let m = label(lang, mode);
    if en(lang) {
        format!("Grok stops: “{m}” mode changes its launch options, and it could not start again with them ({why}). It does not go on with those of its former mode: your next message starts it again in “{m}” mode.")
    } else {
        format!("Grok s’arrête : le mode « {m} » change ses options de lancement, et il n’a pas pu être relancé avec elles ({why}). Il ne continue pas avec celles de son ancien mode : ton prochain message le relance en mode « {m} ».")
    }
}

fn plugin_restarted(lang: &str) -> String {
    if en(lang) {
        "its plugin started again since its launch".into()
    } else {
        "son plugin a redémarré depuis son lancement".into()
    }
}

#[cfg(test)]
#[path = "relaunch_tests.rs"]
mod tests;
