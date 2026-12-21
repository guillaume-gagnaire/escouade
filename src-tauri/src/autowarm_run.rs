//! The warm-ups of the cache of Claude Code's agents, run by the core (ESC-981, docs/AUTOWARM.md): the calendar of
//! `autowarm` read every `TICK` while the app is open, beside the thermometer's clock, and each warm-up due started as a
//! copy of its agent is (`start_process_in`): the same account, folder, MCP server, variables, fence and Job object, its
//! harness's plugin told it is a warm-up (`Spawn::warm`). Its harness's every request for a permission or an answer is
//! refused, its process killed at its first `result`, then only its own `file-history/<id>` and `session-env/<id>` are
//! removed. Nothing writes the agent's session: its copy is `--fork-session --no-session-persistence`.
//!
//! What it read is then judged: at least `heat::WARM_READ` of what it sent read from the cache, the agent's `CacheHeat` is
//! moved to its start (`warmed_up`), without a turn of the agent's; less, the warm-ups of the agent stop until its next
//! turn, and two in a row on an account those of the account for the day. Its cost goes to the agent's and the day's,
//! never to « Cache aujourd'hui » (`CacheHeat::saved_today`, untouched).

use crate::agent::{AgentHandle, Effects, TurnRow};
use crate::autowarm::{self, Candidate, Plan, Quota, Rules};
use crate::core::Core;
use crate::engine::{self, Escouade, PermissionAnswer, Process, Spawn, Start};
use crate::heat;
use crate::model::{EngineId, FIVE_HOURS, WEEK};
use crate::{accounts, i18n};
use anyhow::{anyhow, bail, Result};
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;

/// How often the calendar is read.
pub const TICK: Duration = Duration::from_secs(20);
/// The longest a warm-up runs: its first `result` ends it within seconds.
pub const WITHIN: Duration = Duration::from_secs(180);

/// What a warm-up came to.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Outcome {
    /// The session of its copy, as its harness told it.
    pub session: Option<String>,
    pub read: u64,
    pub written: u64,
    pub fresh: u64,
    pub cost: f64,
    pub tokens: u64,
    pub rows: Vec<(String, u64, u64, u64, f64)>,
    /// Its first `result` came (else: it ended, or ran out of time).
    pub ended: bool,
    /// What its harness asked and was refused.
    pub refused: u32,
    /// It read enough (`heat::read_enough`).
    pub ok: bool,
}

/// What its process tells the warm-up.
enum Heard {
    Ask { request: String, call: String },
    End,
    Gone,
}

/// The items of a frame (`{ "items": [...] }`), read into `out`; what the warm-up must act on, sent on `tx`.
fn heard(frame: &Value, out: &parking_lot::Mutex<Outcome>, tx: &mpsc::UnboundedSender<Heard>) {
    let Some(items) = frame["items"].as_array() else {
        return;
    };
    for item in items {
        let text = |k: &str| item[k].as_str().unwrap_or_default().to_string();
        match item["op"].as_str().unwrap_or_default() {
            "start" | "session" | "conversation" => {
                let s = text("session");
                if !s.is_empty() {
                    out.lock().session = Some(s);
                }
            }
            // A request of its own model (not a subagent's): what it read from the cache.
            "message" if item["main"] == true => {
                let served =
                    heat::claude_served(item["model"].as_str().unwrap_or(""), &item["usage"]);
                let mut o = out.lock();
                o.read += served.read.unwrap_or(0);
                o.written += served.written.unwrap_or(0);
                o.fresh += served.fresh;
            }
            "permission" | "permissionCard" | "question" | "questionCard" | "ask" => {
                let _ = tx.send(Heard::Ask {
                    request: text("request"),
                    call: text("call"),
                });
            }
            "result" => {
                {
                    let mut o = out.lock();
                    o.cost += item["cost"].as_f64().unwrap_or(0.0);
                    o.tokens += item["tokens"].as_u64().unwrap_or(0);
                    for m in item["models"].as_array().into_iter().flatten() {
                        let n = |k: &str| m[k].as_u64().unwrap_or(0);
                        o.rows.push((
                            m["model"].as_str().unwrap_or_default().to_string(),
                            n("input"),
                            n("cache"),
                            n("output"),
                            m["cost"].as_f64().unwrap_or(0.0),
                        ));
                    }
                    o.ended = true;
                }
                let _ = tx.send(Heard::End);
            }
            _ => {}
        }
    }
}

/// Whether `id` names a session of Claude Code's own, and nothing else: a path made of it stays in its folder.
fn session_name(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Removes what a copy `session` left in the account's folder `config` though it kept no conversation
/// (`--no-session-persistence`, docs/AUTOWARM.md §2.2, trial 4): its `file-history/<id>` and `session-env/<id>`, and
/// nothing else. Never the agent's own (`agent`).
pub fn clean_copy(config: &Path, session: &str, agent: Option<&str>) -> Vec<std::path::PathBuf> {
    let mut gone = Vec::new();
    if !session_name(session) || agent == Some(session) {
        return gone;
    }
    for dir in ["file-history", "session-env"] {
        let p = config.join(dir).join(session);
        if p.is_dir() && std::fs::remove_dir_all(&p).is_ok() {
            gone.push(p);
        }
    }
    gone
}

impl Core {
    /// The calendar, read every `TICK` until the app quits (`start`).
    pub(crate) async fn autowarm_loop(self: Arc<Self>) {
        loop {
            tokio::time::sleep(TICK).await;
            if self.quitting.load(std::sync::atomic::Ordering::Acquire) {
                return;
            }
            self.autowarm_tick(crate::model::now_ms());
        }
    }

    /// « Ne pas garder chaud » (`AgentMeta::no_warm`): its cache never warmed up, or again as the settings say.
    pub(crate) fn set_agent_no_warm(self: &Arc<Self>, id: &str, no: bool) -> Result<()> {
        self.with_agent(id, |rt, fx| {
            if rt.meta.no_warm != no {
                rt.meta.no_warm = no;
                fx.agent_changed = true;
                fx.save = true;
            }
            Ok(())
        })
    }

    /// The settings of the plugin claude: for every project, then for `project`.
    fn autowarm_settings(&self, project: Option<&str>) -> Map<String, Value> {
        match self
            .plugin_runtime
            .settings_of(crate::plugins::builtin::CLAUDE, project)
        {
            Value::Object(m) => m,
            _ => Map::new(),
        }
    }

    /// What the calendar says of each agent at `now` (ms): its id and its plan. Read without starting anything.
    pub(crate) fn autowarm_plans(&self, now: i64) -> Vec<(String, Plan)> {
        let declared = crate::plugins::harness::warms(EngineId::CLAUDE);
        let rules = Rules::of(&self.autowarm_settings(None));
        let day = heat::day_of(now);
        let paused = self.autopilot_pause().is_some();
        let usage = self.usage.lock().clone();
        let agents: Vec<(String, AgentHandle)> = self
            .agents
            .read()
            .iter()
            .map(|(id, h)| (id.clone(), h.clone()))
            .collect();
        // Each project's switch, read once, no agent held.
        let mut on: HashMap<String, bool> = HashMap::new();
        let mut plans = Vec::new();
        for (id, h) in agents {
            let (project, engine) = {
                let rt = h.lock();
                (rt.meta.project_id.clone(), rt.meta.engine)
            };
            if engine != EngineId::CLAUDE {
                continue;
            }
            let here = *on
                .entry(project.clone())
                .or_insert_with(|| rules.on_in(&self.autowarm_settings(Some(&project))));
            let rt = h.lock();
            let m = &rt.meta;
            let read = usage.account(&m.account);
            let quota = Quota {
                five_hour: read.and_then(|u| u.window(FIVE_HOURS)).map(|w| w.pct),
                week: read.and_then(|u| u.window(WEEK)).map(|w| w.pct),
                paused,
            };
            let c = Candidate {
                account: &m.account,
                claude: true,
                declared,
                on: here,
                excluded: m.no_warm,
                status: m.status,
                archived: m.archived,
                elsewhere: m.terminal || m.code_mode,
                session: m.session_id.as_deref(),
                heat: m.heat.as_ref(),
                window: engine::of(m).context_window(&m.model),
            };
            let p = autowarm::plan(&c, &rules, &quota, &self.autowarm, now, &day);
            plans.push((id.clone(), p));
        }
        plans
    }

    /// Starts the warm-ups due at `now` (ms) that are not running yet: their agents' ids.
    pub(crate) fn autowarm_tick(self: &Arc<Self>, now: i64) -> Vec<String> {
        let mut started = Vec::new();
        for (id, plan) in self.autowarm_plans(now) {
            let Plan::At(due) = plan else { continue };
            if due > now || !self.autowarm.running.lock().insert(id.clone()) {
                continue;
            }
            let c = self.clone();
            let agent = id.clone();
            tauri::async_runtime::spawn(async move {
                if let Err(e) = c.warm_cache(&agent).await {
                    log::warn!("agent {agent}: no warm-up of its cache: {e:#}");
                }
                c.autowarm.running.lock().remove(&agent);
            });
            started.push(id);
        }
        started
    }

    /// The launch of a copy of the agent `h` (`id`) that warms its cache: as `start_process_in` makes the agent's own,
    /// from a copy of its whole session. With the token of Escouade's server to give back once it ended, when it was
    /// given one of its own (the agent had none running).
    async fn warm_cache_spawn(
        self: &Arc<Self>,
        h: &AgentHandle,
        id: &str,
    ) -> Result<(Spawn, Option<String>)> {
        if self.quitting.load(std::sync::atomic::Ordering::Acquire) {
            bail!("the app is quitting");
        }
        let (engine_id, project_id, session) = {
            let rt = h.lock();
            (
                rt.meta.engine,
                rt.meta.project_id.clone(),
                rt.meta.session_id.clone(),
            )
        };
        let session = session
            .filter(|s| !s.is_empty())
            .ok_or_else(|| anyhow!("no session to copy"))?;
        if engine_id != EngineId::CLAUDE || !engine::written(engine_id) {
            bail!("not an agent of Claude Code");
        }
        self.check_harness_in(engine_id, &project_id)?;
        // A harness, a mode, a model or an effort the policies refuse now: the agent itself would not start.
        if let Some(why) = self.run_refusal(id) {
            bail!(why);
        }
        let locks = self.locks_for(&project_id);
        {
            let rt = h.lock();
            locks.check_model(engine_id.as_str(), &rt.meta.model)?;
            locks.check_effort(&rt.meta.effort)?;
        }
        let settings = self.settings.read().clone();
        let engine = engine::of(&h.lock().meta);
        let account = self.agent_account(h)?;
        accounts::key_ready(&account)?;
        let program = accounts::program(&account, &settings)
            .ok_or_else(|| anyhow!(engine::missing_line(engine.id(), i18n::ui())))?;
        self.check_harness_consent(engine, &program)?;
        crate::proxysecret::refuse_without_password(&settings)?;
        engine::registry::check_account(engine, &program, &account, &settings).await?;
        let bypass = settings.bypass_allowed() && locks.check_mode(crate::bypass::BYPASS).is_ok();
        let mut spawn = {
            let rt = h.lock();
            let mut spawn = Spawn::of(
                &rt.meta,
                program,
                [settings.agent_env(), accounts::launch_env(&account)].concat(),
            );
            spawn.account = account.id.clone();
            spawn.agents_mcp = settings.agents_mcp;
            spawn.bypass = bypass;
            spawn.takes_effort = (engine.models_by_alias() && !rt.meta.effort.is_empty())
                .then(|| self.takes_effort(rt.meta.engine, &account.id, &rt.meta.model));
            spawn
        };
        spawn.start = Start::Fork {
            of: session,
            at: None,
        };
        spawn.warm = true;
        spawn.label = format!("{} (warm-up)", spawn.label);
        spawn.append_prompt = self.told_now(&spawn.project, spawn.append_prompt.take());
        self.gate_agent_env(id, &spawn.project, &spawn.cwd, &mut spawn.env);
        if let Some(var) = engine.agent_home_var() {
            let home = self.data.agent_home(id);
            spawn.env.retain(|(k, _)| k != var);
            spawn
                .env
                .push((var.to_string(), home.to_string_lossy().into_owned()));
        }
        if !Path::new(&spawn.cwd).is_dir() {
            bail!("its folder {} no longer exists", spawn.cwd);
        }
        spawn.repo_settings = self.repo_take(engine.id(), &spawn.project, &spawn.cwd)?
            == crate::reposettings::Take::All;
        spawn.chef = self
            .project(&spawn.project)
            .is_ok_and(|p| p.chef.as_deref() == Some(id));
        spawn.read_dirs.extend(self.agent_read_dir(id));
        spawn.read_dirs.extend(self.ticket_read_dir(id));
        // Escouade's server as the agent has it: the token of its process when one runs (one token an agent: a new one
        // would cut its process off), else one of its own, given back once the warm-up ended.
        let (escouade, given) = match self.agent_access_now(id, engine) {
            Some(running) => (running, None),
            None => {
                let access = self.agent_access(id, engine);
                let token = access.token().map(str::to_string);
                (self.with_refusal_file(id, engine, access), token)
            }
        };
        spawn.escouade = escouade;
        let privacy = self.agent_privacy(id);
        spawn.fence = self.agent_fence(id);
        spawn.private = !privacy.private.is_empty();
        if !spawn.fence.is_empty() {
            let refused = matches!(spawn.escouade, Escouade::Denied { .. });
            if let Some(v) =
                engine.fence_settings(refused, &spawn.fence, &spawn.program, Path::new(&spawn.cwd))
            {
                spawn.settings = Some(self.write_fence_settings(id, &v)?);
            }
        }
        let native = spawn.program.clone();
        spawn.program = match self
            .under_barrier(id, native, engine.id(), crate::fencerun::Extra::default())
            .await
        {
            Ok(p) => p,
            Err(e) => {
                if let Some(t) = &given {
                    self.mcp.release_agent(id, t);
                }
                return Err(e);
            }
        };
        Ok((spawn, given))
    }

    /// Escouade's server as the running process of the agent `id` has it: its token and its file. None when no process
    /// of its runs with one.
    fn agent_access_now(&self, id: &str, engine: &dyn engine::Engine) -> Option<Escouade> {
        let alive = self
            .agent(id)
            .ok()
            .and_then(|h| h.lock().proc.clone())
            .is_some_and(|p| p.is_alive());
        if !alive {
            return None;
        }
        let token = self.mcp.agent_token(id)?;
        let status = self.mcp.status();
        let url = format!("http://127.0.0.1:{}{}", status.port, crate::mcp::PATH);
        let file = engine
            .grant_file(&url, &token)
            .map(|_| self.data.mcp_agent_config(id))
            .filter(|f| f.is_file());
        Some(Escouade::Granted { url, token, file })
    }

    /// Warms the cache of the agent `id` once (`autowarm_tick` calls it when it is due): what it came to.
    pub(crate) async fn warm_cache(self: &Arc<Self>, id: &str) -> Result<Outcome> {
        let h = self.agent(id)?;
        // Read again: it may have started a turn, or been stopped, since the calendar was read.
        let (ttl, agent_session) = {
            let rt = h.lock();
            let m = &rt.meta;
            if !matches!(
                m.status,
                crate::model::AgentStatus::Done
                    | crate::model::AgentStatus::Idle
                    | crate::model::AgentStatus::Waiting
            ) || m.archived
                || m.no_warm
            {
                bail!("no longer at rest");
            }
            (
                m.heat
                    .as_ref()
                    .and_then(|h| h.ttl)
                    .unwrap_or(heat::ONE_HOUR),
                m.session_id.clone(),
            )
        };
        let (spawn, given) = self.warm_cache_spawn(&h, id).await?;
        let account = spawn.account.clone();
        let engine = engine::of(&h.lock().meta);
        let start = crate::model::now_ms();
        let out = Arc::new(parking_lot::Mutex::new(Outcome::default()));
        let (tx, mut rx) = mpsc::unbounded_channel();
        let (o1, t1, t2) = (out.clone(), tx.clone(), tx);
        let spawned = engine.spawn(
            spawn,
            Box::new(move |frame| heard(&frame, &o1, &t1)),
            Box::new(move |_, _| {
                let _ = t2.send(Heard::Gone);
            }),
        );
        let proc: Process = match spawned {
            Ok(p) => p,
            Err(e) => {
                if let Some(t) = &given {
                    self.mcp.release_agent(id, t);
                }
                return Err(e);
            }
        };
        let _ = tokio::time::timeout(WITHIN, async {
            while let Some(h) = rx.recv().await {
                match h {
                    // Nothing is allowed nor answered for the user: refused, and its process ends.
                    Heard::Ask { request, call } => {
                        out.lock().refused += 1;
                        let deny = PermissionAnswer::Deny {
                            call,
                            message: "A cache warm-up of Escouade runs no tool.".into(),
                        };
                        if proc.answer_permission(&request, deny).is_err() {
                            break;
                        }
                    }
                    Heard::End | Heard::Gone => break,
                }
            }
        })
        .await;
        // Killed at its first `result`, or when it ran out of time.
        proc.close_input();
        proc.kill();
        let _ = proc.wait_gone(Duration::from_secs(10)).await;
        if let Some(t) = &given {
            self.mcp.release_agent(id, t);
        }
        let mut outcome = out.lock().clone();
        if let Some(copy) = &outcome.session {
            let settings = self.settings.read().clone();
            if let Some(a) = accounts::find(&settings, &account) {
                let config = accounts::config_dir(a, &settings);
                clean_copy(&config, copy, agent_session.as_deref());
            }
        }
        outcome.ok =
            outcome.ended && heat::read_enough(outcome.read, outcome.written, outcome.fresh);
        self.cache_warmed(id, &account, start, ttl, &outcome);
        log::info!(
            "agent {id}: cache warm-up {}: read {}, written {}, fresh {}, {:.4} USD",
            if outcome.ok { "done" } else { "missed" },
            outcome.read,
            outcome.written,
            outcome.fresh,
            outcome.cost
        );
        Ok(outcome)
    }

    /// What a warm-up begun at `start` came to, applied to the agent `id`: its cache moved to `start` when it read
    /// enough, its warm-ups stopped when not; its cost added to the agent's and the day's, not to « Cache aujourd'hui ».
    pub(crate) fn cache_warmed(
        self: &Arc<Self>,
        id: &str,
        account: &str,
        start: i64,
        ttl: u64,
        o: &Outcome,
    ) {
        let day = heat::day_of(start);
        let ran = o.ended || o.read + o.written + o.fresh > 0;
        if ran {
            self.autowarm.went(account, &day, o.ok);
        }
        let hours = Rules::of(&self.autowarm_settings(None)).hours;
        let Ok(h) = self.agent(id) else { return };
        let mut fx = Effects::default();
        let (pid, name, view) = {
            let mut rt = h.lock();
            if let Some(heat) = rt.meta.heat.as_mut() {
                if o.ok {
                    heat.warmed_up(start, autowarm::max_warms(hours, ttl));
                } else if ran {
                    heat.warm_stopped = true;
                }
                fx.agent_changed = true;
                fx.save = true;
            }
            for (model, input, cache, output, cost) in &o.rows {
                fx.turns.push(TurnRow {
                    engine: rt.meta.engine,
                    model: model.clone(),
                    input: *input,
                    cache: *cache,
                    output: *output,
                    cost: *cost,
                });
            }
            rt.meta.cost += o.cost;
            rt.meta.tokens += o.tokens;
            if o.cost > 0.0 {
                fx.agent_changed = true;
                fx.save = true;
            }
            (rt.meta.project_id.clone(), rt.meta.name.clone(), rt.view())
        };
        self.apply(id, &pid, &name, fx, Some(view));
    }
}

#[cfg(test)]
#[path = "autowarm_run_tests.rs"]
mod tests;
