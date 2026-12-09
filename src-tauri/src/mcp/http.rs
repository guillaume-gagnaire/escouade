//! The MCP server on HTTP: the transport and its guards are `escouade-mcp`'s (`http`); the app's
//! core is the server they stand before (`Host`): it knows the tokens, logs a refusal, and gives
//! the tools what they work with (`ToolCtx`).

use super::activity::{self, Outcome};
use super::tools::ToolCtx;
use super::Caller;
use crate::core::Core;
use std::sync::Arc;

pub use escouade_mcp::http::*;

impl Host for Core {
    type Ctx = ToolCtx;

    fn caller(&self, token: &str) -> Option<Caller> {
        let caller = self.mcp.caller(token)?;
        // Claude outside Escouade, refused by this device's policy (`mcp.externalClients`, TS-12): not let in.
        if matches!(caller, Caller::External) && self.locks.read().mcp_external() == "denied" {
            return None;
        }
        Some(caller)
    }

    fn refused(&self, caller: Option<&Caller>, asked: &str, message: String) {
        activity::record(self, caller, "", asked, Outcome::Refused(message));
    }

    fn ctx(self: Arc<Self>, caller: Caller) -> ToolCtx {
        ToolCtx::new(self, caller)
    }

    /// A tool Escouade retired (ESC-848, `mcp::retired`) reaches the router, which says why.
    fn answers(tool: &str) -> bool {
        super::retired::RETIRED.iter().any(|r| r.name == tool)
    }
}
