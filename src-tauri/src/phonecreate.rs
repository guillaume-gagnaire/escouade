//! « Nouvel agent » from the phone (MO-10, ESC-574, `docs/MOBILE.md` § 3.12): what the project does by habit for a new
//! agent (its harness, its model and effort, its worktree, its permission mode), folded under « Comment », and the agent
//! launched with its first message, typed or dictated, and a file joined.
//!
//! **Never Bypass from the phone**: its account's Bypass asks instead, a Bypass asked is refused, and a harness that
//! runs in Bypass alone makes no agent from it (Bypass is chosen at the computer). It is in its conversation, never a
//! terminal: its permissions reach the phone as the others' (`AgentOptions::from_phone`).

use crate::accounts;
use crate::bypass::BYPASS;
use crate::core::{new_agent_mode, phone_bypass, AgentOptions, Attachment, Core};
use crate::engine;
use crate::model::{AgentView, EngineId};
use anyhow::{bail, Result};
use serde::Serialize;
use std::sync::Arc;

/// The most characters of a first message (as the phone counts them).
pub const MAX_FIRST: usize = 8000;

/// What a project does by habit for a new agent made from the phone.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AgentHabits {
    pub engine: EngineId,
    /// Its harness's name (« Claude Code »).
    pub harness: String,
    pub model: String,
    pub effort: String,
    /// The mode it is asked to be in (never Bypass).
    pub mode: String,
    /// The modes the phone may choose: its harness's, those the policies allow, never Bypass.
    pub modes: Vec<String>,
    /// In a worktree of its own, as the project does by default.
    pub isolated: bool,
    /// Why no agent of this project is made from the phone (its harness runs in Bypass alone, or is absent).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refused: Option<String>,
}

impl Core {
    /// What the project `project_id` does by habit for a new agent made from the phone.
    pub fn agent_habits(&self, project_id: &str) -> Result<AgentHabits> {
        let project = self.project(project_id)?;
        let settings = self.settings.read().clone();
        let engine = project.engine();
        let harness = engine::by_id(engine);
        let lang = crate::i18n::ui();
        let locks = self.locks_for(project_id);
        let account = self.account_for_new(project_id, engine).ok();
        let defaults = accounts::defaults_with(
            account
                .as_deref()
                .and_then(|id| accounts::find(&settings, id)),
            engine,
            &locks.default_mode(&settings.agent_mode),
        );
        let offered = crate::modes::offered(harness);
        let mode = new_agent_mode(&locks, &defaults.mode, &offered, None, true)?;
        let runs = crate::modes::runs_in(&mode, &offered).unwrap_or_else(|| mode.clone());
        let modes = offered
            .iter()
            .filter(|m| **m != BYPASS && locks.check_mode(m).is_ok())
            .map(|m| m.to_string())
            .collect();
        let refused = if !engine::written(engine) {
            Some(engine::absent_line(engine, lang))
        } else if runs == BYPASS {
            Some(phone_bypass(lang, harness.name()))
        } else {
            None
        };
        Ok(AgentHabits {
            engine,
            harness: harness.name().to_string(),
            model: self.model_for(engine, defaults.model),
            effort: locks.effort_within(&defaults.effort),
            mode: runs,
            modes,
            isolated: project.worktree_per_agent,
            refused,
        })
    }

    /// « Lancer l'agent »: an agent of `project_id` made from the phone (never in Bypass, in its conversation), then its
    /// first message `text` sent, with `attachments`.
    pub async fn launch_from_phone(
        self: &Arc<Self>,
        project_id: &str,
        text: &str,
        attachments: Vec<Attachment>,
        isolated: Option<bool>,
        mode: Option<String>,
    ) -> Result<AgentView> {
        // No agent launched from the car (CAR-1, § 7.1).
        self.car_gate()?;
        let text = text.trim();
        if text.is_empty() {
            bail!(tr!(
                "Écris son premier message : c’est ce qu’il fera d’abord.",
                "Write its first message: it is what it does first."
            ));
        }
        if text.chars().count() > MAX_FIRST {
            bail!(tr!(
                "Son premier message dépasse {MAX_FIRST} caractères.",
                "Its first message is over {MAX_FIRST} characters."
            ));
        }
        let agent = self
            .create_agent_with(
                project_id,
                AgentOptions {
                    isolated,
                    mode: mode.filter(|m| !m.trim().is_empty()),
                    from_phone: true,
                    judge: true,
                    ..Default::default()
                },
            )
            .await?;
        let id = agent.meta.id.clone();
        if let Err(e) = self
            .send_message_files(&id, text.to_string(), attachments, Vec::new())
            .await
        {
            let name = &agent.meta.name;
            bail!(tr!(
                "{name} est créé, mais son premier message n’est pas parti : {e:#}",
                "{name} was made, but its first message did not go: {e:#}"
            ));
        }
        Ok(self.agent(&id).map(|h| h.lock().view()).unwrap_or(agent))
    }
}
