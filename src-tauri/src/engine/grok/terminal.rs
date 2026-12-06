//! « Vue Grok Build » (GB-4, docs/GROK-BUILD.md §3.6): `grok`'s own interface in a terminal (`TerminalView`), as its
//! documentation tells it (no account: never tried on a real turn, GB-7).
//!
//! - Its interface and `grok agent stdio` keep their sessions in the same `GROK_HOME` (« Sessions work the same in the
//!   TUI, headless mode, and over ACP »): the agent's, its account's folder, where its sign-in is too. `--resume <id>`
//!   opens the agent's session; a new agent starts one under the id Escouade gives it (`--session-id`). Its plugin
//!   describes the launch (`terminal/launch`, `plugins/grok/src/terminal.rs`).
//! - Its log is not read: its HTTP hooks tell all Escouade follows (`<GROK_HOME>/hooks/escouade.json`, personal hooks
//!   that wait for no trust of the folder), translated by its plugin (`view/translate`): `UserPromptSubmit` the user's
//!   message, `PreToolUse` and `PostToolUse` each call, `Notification` a permission waiting for the user, `Stop` the
//!   end of a turn. The file is taken away when its interface is over (`ended`): the agents of the same account over
//!   ACP, and the user's own `grok`, do not post to Escouade.

use super::super::terminal::{bracketed, TerminalView};
use crate::agent::{AgentRt, Effects, HookOutcome};
use crate::tui::Registered;
use anyhow::Result;
use serde_json::Value;
use std::path::{Path, PathBuf};

/// Its interface's name.
const INTERFACE: &str = "grok";

/// The file of Escouade's hooks in a `GROK_HOME` (the plugin's `terminal::HOOKS_FILE`).
pub(crate) fn hooks_file(grok_home: &Path) -> PathBuf {
    grok_home.join("hooks").join("escouade.json")
}

/// Grok Build's interface.
pub struct GrokTerminal;

pub static GROK_TERMINAL: GrokTerminal = GrokTerminal;

impl TerminalView for GrokTerminal {
    fn shell(&self) -> &'static str {
        INTERFACE
    }

    /// Its `GROK_HOME` is its account's folder, where its sessions and its sign-in are: its hooks are written there.
    fn home_is_account(&self) -> bool {
        true
    }

    /// Escouade's hooks taken away from its account's folder, its interface over.
    fn ended(&self, config_dir: &Path) {
        let _ = std::fs::remove_file(hooks_file(config_dir));
    }

    /// Escouade names it (`--session-id`): its hooks tell it all the same.
    fn names_its_session(&self) -> bool {
        true
    }

    /// Its sessions are not looked for (their store is its own): its plugin resumes the agent's (`--resume`).
    fn resumes_any(&self) -> bool {
        true
    }

    fn on_hook(&self, rt: &mut AgentRt, hook: &Value, fx: &mut Effects) -> HookOutcome {
        rt.grok_hook(hook, fx)
    }

    fn running_dir(&self, _config_dir: &Path) -> Option<PathBuf> {
        None
    }

    fn find_running(&self, _: &Path, _: &str, _: Option<&Path>) -> Option<Registered> {
        None
    }

    /// Its log is not read: its hooks tell the conversation.
    fn find_log(&self, _config_dir: &Path, _session: &str) -> Option<PathBuf> {
        None
    }

    fn on_log_entry(&self, _rt: &mut AgentRt, _entry: &Value, _fx: &mut Effects) {}

    /// What it says of a session it does not find [à vérifier, GB-7].
    fn says_session_lost(&self, output: &[u8]) -> bool {
        let said = String::from_utf8_lossy(output).to_lowercase();
        said.contains("session") && said.contains("not found")
    }

    /// Its sessions are in its account's folder: nothing is copied (the agent changes account by the handover).
    fn copy_session(&self, _from: &Path, _to: &Path, _session: &str) -> Result<()> {
        Ok(())
    }

    fn paste(&self, text: &str) -> Vec<u8> {
        bracketed(text)
    }

    fn submit(&self) -> &'static [u8] {
        b"\r"
    }

    fn image_types(&self) -> &'static [&'static str] {
        &[]
    }

    /// Escape stops its turn [à vérifier, GB-7].
    fn interrupt_key(&self) -> &'static [u8] {
        b"\x1b"
    }

    /// Ctrl+C twice.
    fn quit_key(&self) -> &'static [u8] {
        b"\x03"
    }

    /// No hook tells the end of a turn stopped by Escape: it ends here, interrupted.
    fn interrupted(&self, rt: &mut AgentRt, fx: &mut Effects) {
        rt.gemini_interrupted(fx);
    }
}
