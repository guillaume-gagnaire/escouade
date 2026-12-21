//! Keep the cache of Claude Code's agents warm (ESC-981, docs/AUTOWARM.md): the calendar of the warm-ups. Pure: what is
//! due, when, and why not, from what the core read (an agent, the settings, the quota) and an hour given; the core
//! runs it beside the thermometer's clock (`autowarm_run`) while the app is open, and nothing runs once it is closed.
//!
//! The rules (docs/AUTOWARM.md §4):
//! - the agents: Claude Code's, its plugin declaring it warms (`caps.warm`), switched on for their project, not « Ne pas
//!   garder chaud »; their cache warm (its life told, not broken, not expired); at rest (`Done`: its turn over, the
//!   state of an agent that waits for the user; `Idle`) or waiting for an answer (`Waiting`: the trial b of ESC-981,
//!   a copy of a session whose last call has no result reads its cache and changes nothing), never at work, in error or
//!   archived; a context of 60,000 tokens at least and under 85 % of its window;
//! - the moment: 50 minutes after the request that last served a cache of an hour, 3 min 30 for one of 5 minutes; the
//!   next counted from the start of the last warm-up (`CacheHeat::at` is moved there);
//! - for at most « Pendant au plus » (4 h by default) from the agent's last request of its own;
//! - nothing past « Jusqu'à ce que le quota atteigne » (80 %) of the week or of the 5-hour window of its account, nor
//!   while the autopilot waits for the quota;
//! - a warm-up that read less than 90 % stops those of its agent until its next turn (`CacheHeat::warm_stopped`), two in
//!   a row on one account stop those of the account for the day;
//! - after a restart, a cache still warm (its state is kept, `AgentMeta::heat`) has its calendar again; one expired
//!   is not caught up.

use crate::heat::{CacheHeat, FIVE_MINUTES, ONE_HOUR};
use crate::model::AgentStatus;
use parking_lot::Mutex;
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};

/// The settings' keys, in the plugin claude's manifest.
pub mod key {
    pub const ON: &str = "autowarm.on";
    pub const HOURS: &str = "autowarm.hours";
    pub const QUOTA: &str = "autowarm.quota";
    pub const HERE_ON: &str = "autowarm.project.on";
}

/// The defaults, as its manifest says them.
pub const HOURS: u32 = 4;
pub const QUOTA: f64 = 80.0;
/// « Pendant au plus »: from 1 to 12 hours.
pub const MIN_HOURS: u32 = 1;
pub const MAX_HOURS: u32 = 12;

/// The context a warm-up is worth for: below, the agent's own share is small beside what every agent shares.
pub const MIN_CONTEXT: u64 = 60_000;
/// Above this share of its window, the message added could start a compaction in the copy.
pub const MAX_CONTEXT_SHARE: f64 = 0.85;
/// How long after the request that served it a cache is warmed up again (ms): before it expires, leaving room for a long
/// generation (its life runs from the start of a request) and the start of the copy.
pub const LEAD_HOUR_MS: i64 = 50 * 60_000;
pub const LEAD_FIVE_MINUTES_MS: i64 = 3 * 60_000 + 30_000;
/// How many warm-ups in a row that read too little stop those of an account for the day.
pub const MISSES_FOR_ACCOUNT: u32 = 2;

/// What the settings say, for every project.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rules {
    pub on: bool,
    pub hours: u32,
    /// The share of the quota (0 to 100) past which none runs.
    pub quota: f64,
}

impl Default for Rules {
    fn default() -> Self {
        Rules {
            on: false,
            hours: HOURS,
            quota: QUOTA,
        }
    }
}

impl Rules {
    /// From the plugin's settings (`settings/get`, as the runtime gives them): a value out of its range is its default.
    pub fn of(s: &Map<String, Value>) -> Rules {
        let number = |k: &str| -> Option<f64> {
            match s.get(k)? {
                Value::String(t) => t.trim().parse().ok(),
                Value::Number(n) => n.as_f64(),
                _ => None,
            }
        };
        let hours = number(key::HOURS)
            .filter(|h| h.fract() == 0.0 && (MIN_HOURS as f64..=MAX_HOURS as f64).contains(h))
            .map_or(HOURS, |h| h as u32);
        let quota = number(key::QUOTA)
            .filter(|q| *q > 0.0 && *q <= 100.0)
            .unwrap_or(QUOTA);
        Rules {
            on: s.get(key::ON).and_then(Value::as_bool).unwrap_or(false),
            hours,
            quota,
        }
    }

    /// Whether it is on for a project whose settings are `s` (its own switch, else every project's).
    pub fn on_in(&self, s: &Map<String, Value>) -> bool {
        match s.get(key::HERE_ON).and_then(Value::as_str) {
            Some("on") => true,
            Some("off") => false,
            _ => self.on,
        }
    }
}

/// How long after the request that served it the cache of life `ttl` (s) is warmed up (ms).
pub fn lead(ttl: u64) -> i64 {
    if ttl >= ONE_HOUR {
        LEAD_HOUR_MS
    } else if ttl >= FIVE_MINUTES {
        LEAD_FIVE_MINUTES_MS
    } else {
        // Shorter than any told today: 70 % of its life, as 3 min 30 of 5.
        ttl as i64 * 1000 * 7 / 10
    }
}

/// How many warm-ups fit « pendant au plus » `hours`: each starts before that time is over.
pub fn max_warms(hours: u32, ttl: u64) -> u32 {
    let span = hours as i64 * 3_600_000;
    let step = lead(ttl).max(1);
    ((span - 1) / step) as u32
}

/// An agent, as the calendar reads it.
#[derive(Debug, Clone)]
pub struct Candidate<'a> {
    pub account: &'a str,
    /// Its harness is Claude Code, and its plugin declares it warms (`caps.warm`, read raw).
    pub claude: bool,
    pub declared: bool,
    /// Switched on for its project (`Rules::on_in`).
    pub on: bool,
    /// « Ne pas garder chaud ».
    pub excluded: bool,
    pub status: AgentStatus,
    pub archived: bool,
    /// Its session in a terminal (« Vue Claude Code », Code Mode): its interface holds it, with other arguments.
    pub elsewhere: bool,
    /// The session a warm-up copies; None before its first turn.
    pub session: Option<&'a str>,
    pub heat: Option<&'a CacheHeat>,
    /// Its context window, in tokens.
    pub window: u64,
}

/// What the quota of its account says, as last read.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Quota {
    pub five_hour: Option<f64>,
    pub week: Option<f64>,
    /// The autopilot waits for the quota (`autopilot_pause`).
    pub paused: bool,
}

/// Why an agent is not warmed up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    Off,
    Harness,
    NotDeclared,
    Excluded,
    Busy,
    Archived,
    Elsewhere,
    NoSession,
    Cold,
    Small,
    Full,
    Stopped,
    AccountStopped,
    Quota,
    Paused,
    Over,
}

/// What the calendar says of an agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Plan {
    No(Why),
    /// Due at this hour (ms): now, once it is past.
    At(i64),
}

/// The state of the calendar the core keeps, in memory: the warm-ups running, and each account's misses of the day.
#[derive(Default)]
pub struct State {
    pub running: Mutex<HashSet<String>>,
    accounts: Mutex<HashMap<String, Misses>>,
}

#[derive(Default, Clone)]
struct Misses {
    day: String,
    in_a_row: u32,
}

impl State {
    /// Whether the account's warm-ups are stopped on `day` (two misses in a row on it).
    pub fn account_stopped(&self, account: &str, day: &str) -> bool {
        self.accounts
            .lock()
            .get(account)
            .is_some_and(|m| m.day == day && m.in_a_row >= MISSES_FOR_ACCOUNT)
    }

    /// A warm-up on `account` read enough (`ok`) or not, on `day`.
    pub fn went(&self, account: &str, day: &str, ok: bool) {
        let mut all = self.accounts.lock();
        let m = all.entry(account.to_string()).or_default();
        if m.day != day {
            *m = Misses {
                day: day.to_string(),
                in_a_row: 0,
            };
        }
        m.in_a_row = if ok { 0 } else { m.in_a_row + 1 };
    }
}

/// When the agent `c` is warmed up next, by `rules`, its account's `quota`, at `now` (ms) of the local `day`; or why not.
pub fn plan(
    c: &Candidate,
    rules: &Rules,
    quota: &Quota,
    state: &State,
    now: i64,
    day: &str,
) -> Plan {
    let no = Plan::No;
    if !c.on {
        return no(Why::Off);
    }
    if !c.claude {
        return no(Why::Harness);
    }
    if !c.declared {
        return no(Why::NotDeclared);
    }
    if c.excluded {
        return no(Why::Excluded);
    }
    if c.archived {
        return no(Why::Archived);
    }
    if !matches!(
        c.status,
        AgentStatus::Done | AgentStatus::Idle | AgentStatus::Waiting
    ) {
        return no(Why::Busy);
    }
    if c.elsewhere {
        return no(Why::Elsewhere);
    }
    if c.session.is_none_or(str::is_empty) {
        return no(Why::NoSession);
    }
    let Some(h) = c.heat else {
        return no(Why::Cold);
    };
    let Some(ttl) = h.ttl.filter(|t| *t > 0) else {
        return no(Why::Cold);
    };
    // Broken, or expired: a warm-up would write it all again, as the next message will.
    if h.broken.is_some() || now >= h.at + ttl as i64 * 1000 {
        return no(Why::Cold);
    }
    if h.context < MIN_CONTEXT {
        return no(Why::Small);
    }
    if c.window > 0 && h.context as f64 >= MAX_CONTEXT_SHARE * c.window as f64 {
        return no(Why::Full);
    }
    if h.warm_stopped {
        return no(Why::Stopped);
    }
    if state.account_stopped(c.account, day) {
        return no(Why::AccountStopped);
    }
    if quota.paused {
        return no(Why::Paused);
    }
    if [quota.five_hour, quota.week]
        .into_iter()
        .flatten()
        .any(|pct| pct >= rules.quota)
    {
        return no(Why::Quota);
    }
    let since = h.warmed.as_ref().map_or(h.at, |w| w.since);
    let due = h.at + lead(ttl);
    if due >= since + rules.hours as i64 * 3_600_000 {
        return no(Why::Over);
    }
    Plan::At(due)
}

#[cfg(test)]
#[path = "autowarm_tests.rs"]
mod tests;
