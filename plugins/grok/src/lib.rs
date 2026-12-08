//! The plugin Grok Build (`dev.escouade.grok`, GB-3, docs/GROK-BUILD.md §3): SpaceXAI's `grok` CLI as a harness, over ACP.
//! The harness its manifest declares (`contributes.harnesses[0]`, its `acp` object) is served by the client of
//! `escouade_acp`, as the generic ACP plugin serves those other plugins describe: the core finds `grok`, checks the launch
//! this plugin describes (`grok --no-auto-update agent stdio`, the account's `GROK_HOME`, the compatibility with Claude
//! Code's and Cursor's MCP servers and hooks turned off) and starts it; the client signs it in (`authenticate`: the key of
//! an account by its key, the sign-in its `GROK_HOME` keeps else), opens its session with Escouade's MCP server, and turns
//! what it writes (`agent/frames`) into the items of the conversation and the lines to write to it.
//!
//! What the client does not serve is here: the texts it writes (`engine/oneShot`, `engine/oneShotRead`), by
//! `grok -p --output-format json` (`oneshot`); its interface in a terminal (`terminal/launch`, `terminal`, GB-4); the models
//! of an account by `grok models` and its quota by `grok usage --json` (`account/read`, `account`); what its context holds
//! and what a turn spent, as Grok tells them beside ACP, read in its frames before the client (`context`, GB-9); and the fence of a private project (`sandbox`), which
//! Grok's own sandbox holds under macOS and Linux, and for which the agent is refused under Windows. Its view's hooks are
//! translated by the client (`view/translate`).

pub mod account;
pub mod context;
pub mod oneshot;
pub mod relaunch;
pub mod sandbox;
pub mod terminal;

use escouade_plugin_protocol::engine::{
    method, AccountLines, AccountRead, AgentRef, Attach, Frames, Items, LaunchParams,
    OneShotOutput, OneShotParams, SetValue, TerminalParams,
};
use escouade_plugin_protocol::{turn, Refusal};
use serde_json::{json, Value};
use std::collections::HashMap;

/// The manifest, as the app reads it.
pub const MANIFEST: &str = include_str!("../escouade-plugin.json");

fn invalid(e: impl std::fmt::Display) -> Refusal {
    Refusal {
        code: -32602,
        message: format!("invalid params: {e}"),
    }
}

fn refused(message: String) -> Refusal {
    Refusal {
        code: -32000,
        message,
    }
}

/// The language Escouade speaks to it, French by default.
fn lang() -> String {
    escouade_plugin_protocol::greeting()
        .and_then(|g| g.lang.clone())
        .unwrap_or_default()
}

/// The answer of the plugin to a request: the texts written here, the rest by the ACP client.
pub fn handler() -> impl FnMut(&str, Value) -> Result<Value, Refusal> {
    let own = escouade_acp::plugin::harnesses_of(MANIFEST)
        .into_iter()
        .next();
    let mut acp = escouade_acp::plugin::handler(own);
    // What each agent's frames told of its context (GB-9).
    let mut told: HashMap<String, context::Told> = HashMap::new();
    // What each agent's program was launched with, and where its turn is (ESC-96).
    let mut runs: HashMap<String, relaunch::Run> = HashMap::new();
    move |m, params| match m {
        // Its frames to the client, then what Grok told of its context and its turn's usage beside ACP.
        method::FRAMES => {
            let f: Frames = serde_json::from_value(params.clone()).map_err(invalid)?;
            let v = acp(m, params)?;
            let Ok(mut items) = serde_json::from_value::<Items>(v.clone()) else {
                return Ok(v);
            };
            told.entry(f.agent.clone())
                .or_default()
                .frames(&f.frames, &mut items.items);
            let v = serde_json::to_value(items).map_err(invalid)?;
            match runs.get_mut(&f.agent) {
                Some(run) => run.after(v, &mut acp),
                None => Ok(v),
            }
        }
        method::SET_MODEL => {
            if let Ok(v) = serde_json::from_value::<SetValue>(params.clone()) {
                told.entry(v.agent).or_default().set_model(&v.value);
            }
            acp(m, params)
        }
        method::DETACH => {
            if let Ok(a) = serde_json::from_value::<AgentRef>(params.clone()) {
                told.remove(&a.agent);
                runs.remove(&a.agent);
            }
            acp(m, params)
        }
        method::ONE_SHOT => {
            let p: OneShotParams = serde_json::from_value(params).map_err(invalid)?;
            let launch = oneshot::launch(&p, &lang()).map_err(refused)?;
            serde_json::to_value(launch).map_err(invalid)
        }
        method::ONE_SHOT_READ => {
            let o: OneShotOutput = serde_json::from_value(params).map_err(invalid)?;
            let text = oneshot::read(&o, &lang()).map_err(refused)?;
            serde_json::to_value(text).map_err(invalid)
        }
        // Its interface in a terminal (GB-4): `grok --resume`, its hooks to Escouade in its GROK_HOME; in a private project,
        // fenced by the same sandbox as its process (refused under Windows, as its process is).
        method::TERMINAL_LAUNCH => {
            let p: TerminalParams = serde_json::from_value(params).map_err(invalid)?;
            let mut told = terminal::launch(&p);
            if !p.fence.is_empty() {
                let lang = if p.lang.is_empty() {
                    lang()
                } else {
                    p.lang.clone()
                };
                if sandbox::windows_path(&p.cwd) || p.fence.iter().any(|f| sandbox::windows_path(f))
                {
                    return Err(refused(sandbox::refused_on_windows(&lang)));
                }
                let Some(home) = p.home.clone().filter(|h| !h.is_empty()) else {
                    return Err(refused(sandbox::refused_without_home(&lang)));
                };
                told.launch = sandbox::fence_launch(told.launch, &p.fence, &p.cwd, &home);
            }
            serde_json::to_value(told).map_err(invalid)
        }
        // Its models by `grok models`, for an account none of whose agents told them by ACP yet; its quota by `grok usage
        // --json`.
        method::ACCOUNT_READ => {
            let r: AccountRead = serde_json::from_value(params).map_err(invalid)?;
            serde_json::to_value(account::read(&r)).map_err(invalid)
        }
        method::ACCOUNT_LINES => {
            let l: AccountLines = serde_json::from_value(params).map_err(invalid)?;
            serde_json::to_value(account::lines(&l)).map_err(invalid)
        }
        // The fence of a private project: held by Grok's sandbox, not by the client (which refuses it, Grok reading and
        // writing its files by itself). What the plugin does not read of the params goes to the client as it came.
        method::LAUNCH => {
            let p: LaunchParams = serde_json::from_value(params.clone()).map_err(invalid)?;
            let v = launch(&mut acp, params, &p)?;
            runs.insert(p.agent.clone(), relaunch::Run::launched(p));
            Ok(v)
        }
        // An agent given again to a plugin started again: its fence is its sandbox's, as at its launch (the client would
        // say each file Grok reads by itself is out of the fence). A fence of Windows never launched.
        method::ATTACH => {
            let mut params = params;
            let unix = params["fence"].as_array().is_some_and(|f| {
                !f.iter()
                    .any(|p| p.as_str().is_some_and(sandbox::windows_path))
            });
            if unix {
                params["fence"] = json!([]);
            }
            if let Ok(a) = serde_json::from_value::<Attach>(params.clone()) {
                runs.entry(a.agent.clone())
                    .or_insert_with(|| relaunch::Run::attached(&a));
            }
            acp(m, params)
        }
        // A mode whose options at its launch are not those of its program: Grok started again with them (ESC-96).
        method::SET_MODE => {
            let v: SetValue = serde_json::from_value(params.clone()).map_err(invalid)?;
            match runs.get_mut(&v.agent) {
                Some(run) => run.set_mode(&v.value, &mut acp),
                None => acp(m, params),
            }
        }
        // What begins and ends its turns: a relaunch put off to the end of a turn goes then.
        method::SEND_MESSAGE | method::INTERRUPT => {
            let agent = params["agent"].as_str().unwrap_or_default().to_string();
            let v = acp(m, params)?;
            match runs.get_mut(&agent) {
                Some(run) => run.after(v, &mut acp),
                None => Ok(v),
            }
        }
        _ => acp(m, params),
    }
}

/// How Grok is launched for `p` (`params` as they came): by the client, with the options of its mode (`by_mode`); the fence
/// of a private project held by Grok's sandbox, not by the client (which refuses it, Grok reading and writing its files by
/// itself). What the plugin does not read of the params goes to the client as it came.
pub(crate) fn launch(
    acp: &mut dyn FnMut(&str, Value) -> Result<Value, Refusal>,
    params: Value,
    p: &LaunchParams,
) -> Result<Value, Refusal> {
    if p.fence.is_empty() {
        return Ok(by_mode(acp(method::LAUNCH, params)?, p));
    }
    let lang = if p.lang.is_empty() {
        lang()
    } else {
        p.lang.clone()
    };
    if sandbox::on_windows(p) {
        return Err(refused(sandbox::refused_on_windows(&lang)));
    }
    let Some(home) = p.home.clone().filter(|h| !h.is_empty()) else {
        return Err(refused(sandbox::refused_without_home(&lang)));
    };
    let mut open = params;
    open["fence"] = json!([]);
    let v = acp(method::LAUNCH, open)?;
    let launch = serde_json::from_value(by_mode(v, p)).map_err(invalid)?;
    serde_json::to_value(sandbox::fenced(launch, p, &home)).map_err(invalid)
}

/// The launch `v` of the client with what Grok's session has no mode for (2.0.13: `default`, `plan`, `ask`), only an
/// option at its start (ESC-95, as ESC-92 found it on the real 2.0.13):
/// - « Édits auto »: `grok --permission-mode acceptEdits agent stdio`, an option of `grok` itself (refused after `agent
///   stdio`, like `--no-auto-update`): its writes in the repository go without asking, its writes beside it and its
///   commands are asked;
/// - Bypass: `grok agent --always-approve stdio`, an option of `agent` (and its command `/always-approve`); the core takes
///   it out unless « Autoriser le mode Bypass » (`bypass::hold`).
///
/// « Demander » is « Agent » (`default`) as it is: with `GROK_AUTO_PERMISSION_MODE=0` (its `acp.env`), each write and each
/// command that does more than read is asked. A read-only agent gets neither: its session is on `ask`.
fn by_mode(mut v: Value, p: &LaunchParams) -> Value {
    if p.read_only {
        return v;
    }
    let Some(args) = v["args"].as_array_mut() else {
        return v;
    };
    let agent = args
        .windows(2)
        .position(|w| w[0] == "agent" && w[1] == "stdio");
    match p.mode.as_str() {
        "bypassPermissions" => {
            let at = agent.map_or(args.len(), |i| i + 1);
            args.insert(at, json!("--always-approve"));
        }
        "acceptEdits" => {
            let at = agent.unwrap_or(args.len());
            args.splice(at..at, [json!("--permission-mode"), json!("acceptEdits")]);
        }
        _ => {}
    }
    v
}

/// What its module runs, on its first turn.
pub fn run() -> i32 {
    turn::run("grok", json!({ "harnesses": ["grok"] }), handler())
}

escouade_plugin_protocol::module!(run);

#[cfg(test)]
mod tests;
