//! The plugin Claude Code (`dev.escouade.claude-code`, INT-10.5, docs/PLUGINS-DESIGN.md §4): Claude Code as a harness. The core
//! finds `claude`, checks the launch this plugin describes and starts it; what Claude Code writes comes here
//! (`agent/frames`) and goes back as the items of the conversation and the lines to write to it, by the client of
//! `client`.
//!
//! A WASM module on `wasm32-wasip1`: no process, no file and no runtime of its own. Its « Vue Claude Code » is read here too
//! (`view`): the core hands on the lines of the session's transcript (`view/translate`).

pub mod acting;
pub mod client;
pub mod experimental;
pub mod kept;
pub mod localcmd;
pub mod terminal;
pub mod translate;
pub mod view;
pub mod words;

use client::Agent;
use escouade_plugin_protocol::engine::{
    method, AccountLines, AccountRead, AgentRef, AnswerPermission, AnswerQuestion, Asked, Attach,
    Control, Frames, Interrupt, Items, LaunchParams, RemoteLink, SendMessage, SetValue, Task,
    TerminalParams, UsageAsked, ViewParams, Writes,
};
use escouade_plugin_protocol::{turn, Refusal};
use serde_json::{json, Value};
use std::collections::HashMap;

/// The manifest, as the app reads it.
pub const MANIFEST: &str = include_str!("../escouade-plugin.json");

#[derive(Default)]
struct Plugin {
    agents: HashMap<String, Agent>,
    views: HashMap<String, view::View>,
}

fn invalid(e: impl std::fmt::Display) -> Refusal {
    Refusal {
        code: -32602,
        message: format!("invalid params: {e}"),
    }
}

fn read<T: serde::de::DeserializeOwned>(params: Value) -> Result<T, Refusal> {
    serde_json::from_value(params).map_err(invalid)
}

/// Whether the agent is the squad lead of its project (`LaunchParams::chef`, `Attach::chef`, ESC-962): read from the
/// parameters themselves, so that the plugin builds on a protocol that has not the field yet.
fn chef(params: &Value) -> bool {
    params["chef"] == true
}

/// Whether the launch is a warm-up of the agent's cache (`LaunchParams::warm`, ESC-981): read from the parameters
/// themselves, so that the plugin builds on a protocol that has not the field yet (the published 0.1.8).
fn warm(params: &Value) -> bool {
    params["warm"] == true
}

fn give<T: serde::Serialize>(v: T) -> Result<Value, Refusal> {
    serde_json::to_value(v).map_err(invalid)
}

fn writes(lines: Vec<String>) -> Result<Value, Refusal> {
    give(Writes { writes: lines })
}

fn asked(a: Asked) -> Result<Value, Refusal> {
    give(a)
}

pub fn run() -> i32 {
    let mut plugin = Plugin::default();
    turn::run(
        "claude",
        json!({ "harnesses": ["claude"] }),
        move |m, params| plugin.handle(m, params),
    )
}

escouade_plugin_protocol::module!(run);

impl Plugin {
    fn agent(&mut self, key: &str) -> Result<&mut Agent, Refusal> {
        self.agents.get_mut(key).ok_or_else(|| Refusal {
            code: -32602,
            message: format!("no agent {key}: it was not attached"),
        })
    }

    fn handle(&mut self, m: &str, params: Value) -> Result<Value, Refusal> {
        match m {
            method::ATTACH => {
                let chef = chef(&params);
                let a: Attach = read(params)?;
                let agent = self
                    .agents
                    .entry(a.agent.clone())
                    .and_modify(|agent| agent.attach(&a))
                    .or_insert_with(|| Agent::new(&a));
                agent.set_chef(chef);
                Ok(json!({}))
            }
            method::DETACH => {
                let a: AgentRef = read(params)?;
                self.agents.remove(&a.agent);
                Ok(json!({}))
            }
            method::LAUNCH => {
                let chef = chef(&params);
                let warm = warm(&params);
                let p: LaunchParams = read(params)?;
                // A warm-up copies a whole session, or it is not made: never the agent's own, never a new one.
                if warm && !client::warm_start(&p) {
                    return Err(invalid("a warm-up starts from a copy of a whole session"));
                }
                let agent = self.agent(&p.agent)?;
                agent.set_chef(chef);
                give(agent.launch_as(&p, warm))
            }
            method::FRAMES => {
                let f: Frames = read(params)?;
                let items = self.agent(&f.agent)?.frames(&f.frames);
                give(Items { items })
            }
            method::SEND_MESSAGE => {
                let s: SendMessage = read(params)?;
                writes(
                    self.agent(&s.agent)?
                        .send(&s.uuid, &s.text, s.content.as_ref()),
                )
            }
            method::INTERRUPT => {
                let a: Interrupt = read(params)?;
                asked(self.agent(&a.agent)?.interrupt(a.cancel_queued))
            }
            method::SET_MODEL => {
                let v: SetValue = read(params)?;
                asked(self.agent(&v.agent)?.set_model(&v.value))
            }
            method::SET_EFFORT => {
                let v: SetValue = read(params)?;
                asked(self.agent(&v.agent)?.set_effort(&v.value))
            }
            method::SET_MODE => {
                let v: SetValue = read(params)?;
                asked(self.agent(&v.agent)?.set_mode(&v.value))
            }
            method::ANSWER_PERMISSION => {
                let a: AnswerPermission = read(params)?;
                writes(self.agent(&a.agent)?.answer_permission(&a))
            }
            method::ANSWER_QUESTION => {
                let a: AnswerQuestion = read(params)?;
                writes(
                    self.agent(&a.agent)?
                        .answer_question(&a.request, &a.call, &a.input),
                )
            }
            method::READ_USAGE => {
                let a: AgentRef = read(params)?;
                give(UsageAsked {
                    writes: self.agent(&a.agent)?.read_usage(),
                })
            }
            method::RENAME => {
                let v: SetValue = read(params)?;
                asked(self.agent(&v.agent)?.rename(&v.value))
            }
            method::STOP_TASK => {
                let t: Task = read(params)?;
                asked(self.agent(&t.agent)?.stop_task(&t.task))
            }
            method::TASK_OUTPUT => {
                let t: Task = read(params)?;
                asked(self.agent(&t.agent)?.task_output(&t.task))
            }
            method::REMOTE => {
                let r: RemoteLink = read(params)?;
                asked(self.agent(&r.agent)?.remote(&r))
            }
            method::CONTROL => {
                let c: Control = read(params)?;
                asked(self.agent(&c.agent)?.ask(c.request))
            }
            method::TERMINAL_LAUNCH => {
                // What the core tells beyond the published protocol, read from the same parameters (ESC-553).
                let more: experimental::Context =
                    serde_json::from_value(params.clone()).unwrap_or_default();
                let p: TerminalParams = read(params)?;
                give(terminal::launch_with(&p, &more))
            }
            method::ACCOUNT_READ => {
                let r: AccountRead = read(params)?;
                give(terminal::read(&r))
            }
            method::ACCOUNT_LINES => {
                let l: AccountLines = read(params)?;
                give(terminal::lines(&l))
            }
            method::VIEW_TRANSLATE => {
                let p: ViewParams = read(params)?;
                if let Some(gone) = &p.gone {
                    self.views.remove(gone);
                }
                let view = self.views.entry(p.agent.clone()).or_default();
                if p.fresh {
                    view.knows(&p);
                }
                let mut items = Vec::new();
                for line in &p.lines {
                    view.line(line, &p, &mut items);
                }
                give(Items { items })
            }
            other => Err(Refusal::not_found(other)),
        }
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod warm_tests;
