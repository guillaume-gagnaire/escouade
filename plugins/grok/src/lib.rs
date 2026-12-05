//! The plugin Grok Build (`dev.escouade.grok`, GB-3, docs/GROK-BUILD.md §3): SpaceXAI's `grok` CLI as a harness, over ACP.
//! The harness its manifest declares (`contributes.harnesses[0]`, its `acp` object) is served by the client of
//! `escouade_acp`, as the generic ACP plugin serves those other plugins describe: the core finds `grok`, checks the launch
//! this plugin describes (`grok agent stdio --no-auto-update`, the account's `GROK_HOME`, the compatibility with Claude
//! Code's and Cursor's MCP servers and hooks turned off) and starts it; the client signs it in (`authenticate`: the key of
//! an account by its key, the sign-in its `GROK_HOME` keeps else), opens its session with Escouade's MCP server, and turns
//! what it writes (`agent/frames`) into the items of the conversation and the lines to write to it.
//!
//! What the client does not serve is here: the texts it writes (`engine/oneShot`, `engine/oneShotRead`), by
//! `grok -p --output-format json` (`oneshot`).

pub mod oneshot;

use escouade_plugin_protocol::engine::{method, OneShotOutput, OneShotParams};
use escouade_plugin_protocol::{turn, Refusal};
use serde_json::{json, Value};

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
    move |m, params| match m {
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
        _ => acp(m, params),
    }
}

/// What its module runs, on its first turn.
pub fn run() -> i32 {
    turn::run("grok", json!({ "harnesses": ["grok"] }), handler())
}

escouade_plugin_protocol::module!(run);

#[cfg(test)]
mod tests;
