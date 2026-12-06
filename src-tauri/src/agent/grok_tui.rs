//! « Vue Grok Build » (GB-4): the agent's conversation as `grok`'s own interface (in a terminal, `engine/grok/terminal.rs`)
//! tells it by its HTTP hooks, their payload as `grok` posts it (camelCase, or as Claude Code's) and their event in the
//! query of their address (`escouade_hook_event`). Each hook goes to its plugin (`view/translate`,
//! `crates/escouade-acp/src/view.rs`); here is what the core keeps of them: the session it runs, and the turn it left
//! without a word.

use super::*;

impl AgentRt {
    /// One of the hooks its Grok Build interface posts.
    pub(crate) fn grok_hook(&mut self, h: &Value, fx: &mut Effects) -> HookOutcome {
        let mut out = HookOutcome::default();
        if let Some(run) = self.tui.as_mut() {
            run.spoke = true;
        }
        let sid = h["sessionId"]
            .as_str()
            .or(h["session_id"].as_str())
            .filter(|s| !s.is_empty());
        if let Some(sid) = sid {
            if self.meta.session_id.as_deref() != Some(sid) {
                // A session of its own (`/new`, `/resume`): the conversation goes on there.
                if self.meta.session_id.is_some() {
                    self.reset_plan(fx);
                    self.notice(
                        "info",
                        tr!(
                            "Nouvelle session Grok Build (contexte vidé)",
                            "New Grok Build session (context cleared)"
                        ),
                        fx,
                    );
                }
                self.meta.session_id = Some(sid.to_string());
                self.meta.last_entry = None;
                self.meta.fork_of = None;
                self.meta.fork_at = None;
                fx.save = true;
            }
            self.unwritten_session = None;
        }
        let event = h[crate::tui::EVENT_KEY]
            .as_str()
            .or(h["hookEventName"].as_str())
            .or(h["hook_event_name"].as_str())
            .unwrap_or_default();
        // A turn it ended without a word (Escape typed there): over, interrupted.
        if event == "UserPromptSubmit" {
            self.gemini_interrupted(fx);
        }
        self.view_note(json!({ "escouade": "hook", "hook": h }), fx);
        out.stopped = matches!(event, "Stop" | "StopFailure");
        fx.agent_changed = true;
        out
    }
}
