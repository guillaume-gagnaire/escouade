//! Keep the cache of agents warm (ESC-981, ESC-982, docs/AUTOWARM.md): the calendar of the warm-ups. Pure: what is due,
//! when, and why not, from what the core read (an agent, the settings, the quota, its harness's declaration) and an hour
//! given; the core runs it beside the thermometer's clock (`autowarm_run`) while the app is open, and nothing runs once
//! it is closed.
//!
//! Nothing here names a harness, a vendor, a file or a figure of theirs: what depends on the harness is what its plugin
//! declares (`caps.warm` of its manifest, read raw: `Decl::read`). Absent, `true` alone, or of any form but this one, it
//! is no declaration, and no warm-up runs.
//!
//! The rules (docs/AUTOWARM.md §4 and §6):
//! - the agents: those of a harness whose plugin declares it warms (`Decl`), switched on for their project, not « Ne pas
//!   garder chaud »; their cache warm (its life told, else the one declared; not broken, not expired); at rest (`Done`,
//!   `Idle`) or waiting for an answer (`Waiting`), never at work, in error or archived; a context of the declared
//!   `minContext` at least, and under the declared share of its window where its harness compacts (`compactAt`);
//! - the moment: the lead declared for the life of its cache (`leads`) after the request that last served it; the next
//!   counted from the start of the last warm-up (`CacheHeat::at` is moved there);
//! - for at most « Pendant au plus » (4 h by default) from the agent's last request of its own, and never past the
//!   declared `maxAge` (a cache with a ceiling of its own);
//! - nothing past « Jusqu'à ce que le quota atteigne » (80 %) of the week or of the 5-hour window of its account, nor
//!   while the autopilot waits for the quota;
//! - a warm-up that read less than 90 % stops those of its agent until its next turn (`CacheHeat::warm_stopped`), two in
//!   a row on one account stop those of the account for the day;
//! - after a restart, a cache still warm (its state is kept, `AgentMeta::heat`) has its calendar again; one expired
//!   is not caught up.

use crate::heat::CacheHeat;
use crate::model::AgentStatus;
use parking_lot::Mutex;
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};

/// The settings' keys, in the manifest of each plugin that declares `caps.warm` (its group `autowarm`).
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

/// What a harness's plugin declares of its warm-ups (`caps.warm` of its manifest, ESC-982), read raw: the protocol's
/// `CapsDecl` has not the field, and `true` alone (a plugin of ESC-981) is no declaration.
///
/// Its form (every figure and path is the plugin's own; docs/PLUGINS.md §2.2 has a real one):
///
/// ```json
/// "warm": {
///   "leads": [{ "ttl": <seconds>, "after": <seconds> }, …],
///   "minContext": <tokens>,
///   "compactAt": <share of the window>,
///   "clean": ["<folder>/{copy}", "<folder>/*/<prefix>-*-{copy}.<ext>"],
///   "ttl": <seconds>,
///   "maxAge": <seconds>
/// }
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct Decl {
    /// How long after the request that served it a cache of a life (s) is warmed up (ms): the lead of the longest life
    /// declared that is at most its own. Longest first.
    pub leads: Vec<(u64, i64)>,
    /// The life of its cache (s) when its stream does not tell it.
    pub ttl: Option<u64>,
    /// How long (s) after the agent's last request of its own warming up no longer serves (a cache with a ceiling).
    pub max_age: Option<u64>,
    /// The context a warm-up is worth for, in tokens.
    pub min_context: u64,
    /// The share of its window where its harness compacts: at or above it, the message added could start a compaction
    /// in the copy.
    pub compact_at: f64,
    /// What its copy leaves on disk under its account's folder, `{copy}` its session (`clean_path_ok`).
    pub clean: Vec<String>,
}

/// The keys of a declaration: any other makes it of a form this core does not know.
const DECL_KEYS: [&str; 6] = ["leads", "ttl", "maxAge", "minContext", "compactAt", "clean"];
/// The one token of a path to clean: the copy's session.
pub const COPY: &str = "{copy}";
/// Bounds that hold a declaration to what makes sense.
const MAX_LEADS: usize = 8;
const MAX_CLEAN: usize = 16;
const MAX_SEGMENTS: usize = 8;
const MAX_LIFE: u64 = 7 * 24 * 3600;
const MAX_CONTEXT: u64 = 10_000_000;

impl Decl {
    /// The declaration `caps.warm`, read raw; None when absent, `true`, or not exactly of this form.
    pub fn read(v: &Value) -> Option<Decl> {
        let o = v.as_object()?;
        if o.keys().any(|k| !DECL_KEYS.contains(&k.as_str())) {
            return None;
        }
        let secs = |v: &Value| v.as_u64().filter(|n| (1..=MAX_LIFE).contains(n));
        let list = o.get("leads")?.as_array()?;
        if list.is_empty() || list.len() > MAX_LEADS {
            return None;
        }
        let mut leads: Vec<(u64, i64)> = Vec::new();
        for l in list {
            let l = l.as_object()?;
            if l.len() != 2 {
                return None;
            }
            let ttl = secs(l.get("ttl")?)?;
            let after = secs(l.get("after")?)?;
            if after >= ttl || leads.iter().any(|(t, _)| *t == ttl) {
                return None;
            }
            leads.push((ttl, after as i64 * 1000));
        }
        leads.sort_by_key(|a| std::cmp::Reverse(a.0));
        let optional = |k: &str| -> Option<Option<u64>> {
            match o.get(k) {
                None => Some(None),
                Some(v) => secs(v).map(Some),
            }
        };
        let ttl = optional("ttl")?;
        let max_age = optional("maxAge")?;
        let min_context = o
            .get("minContext")?
            .as_u64()
            .filter(|n| *n <= MAX_CONTEXT)?;
        let compact_at = o
            .get("compactAt")?
            .as_f64()
            .filter(|x| *x > 0.0 && *x <= 1.0)?;
        let mut clean = Vec::new();
        if let Some(v) = o.get("clean") {
            let list = v.as_array()?;
            if list.len() > MAX_CLEAN {
                return None;
            }
            for p in list {
                let p = p.as_str().filter(|p| clean_path_ok(p))?;
                clean.push(p.to_string());
            }
        }
        Some(Decl {
            leads,
            ttl,
            max_age,
            min_context,
            compact_at,
            clean,
        })
    }

    /// How long after the request that served it a cache of life `ttl` (s) is warmed up (ms): the lead of the longest
    /// life declared that is at most `ttl`; None when none is.
    pub fn lead(&self, ttl: u64) -> Option<i64> {
        self.leads.iter().find(|(t, _)| *t <= ttl).map(|(_, a)| *a)
    }

    /// How many warm-ups fit « pendant au plus » `hours` (and the declared `maxAge`): each starts before that time is
    /// over.
    pub fn max_warms(&self, hours: u32, ttl: u64) -> u32 {
        let Some(step) = self.lead(ttl) else {
            return 0;
        };
        let mut span = hours as i64 * 3_600_000;
        if let Some(age) = self.max_age {
            span = span.min(age as i64 * 1000);
        }
        ((span - 1).max(0) / step.max(1)) as u32
    }
}

/// Whether `p` may name what a copy leaves under its account's folder: relative, at most 8 segments of `[A-Za-z0-9._-]`
/// that never begin with a dot, `*` within a segment (any run of characters in one name, never `**`: the depth is the
/// one written), `{copy}` the one token, once, and in the last segment alone; no `.` nor `..`, no separator but `/`. What it names is checked again on disk
/// (`autowarm_run::clean_copy`): no link, nothing out of the folder, nothing that bears the agent's session.
pub fn clean_path_ok(p: &str) -> bool {
    let segments: Vec<&str> = p.split('/').collect();
    if p.is_empty() || segments.len() > MAX_SEGMENTS {
        return false;
    }
    let last = segments.len() - 1;
    segments.iter().enumerate().all(|(i, s)| {
        let bare = s.replacen(COPY, "", 1);
        !s.is_empty()
            && !s.contains("**")
            && s.matches(COPY).count() == usize::from(i == last)
            && !s.starts_with('.')
            && bare
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b'*'))
    })
}

/// Whether the name `name` matches the segment `pattern` (`*`: any run of characters, none included).
pub fn segment_matches(pattern: &str, name: &str) -> bool {
    let parts: Vec<&str> = pattern.split('*').collect();
    if parts.len() == 1 {
        return pattern == name;
    }
    let (first, last) = (parts[0], parts[parts.len() - 1]);
    if name.len() < first.len() + last.len() || !name.starts_with(first) || !name.ends_with(last) {
        return false;
    }
    let mut rest = &name[first.len()..name.len() - last.len()];
    for mid in &parts[1..parts.len() - 1] {
        match rest.find(mid) {
            Some(i) => rest = &rest[i + mid.len()..],
            None => return false,
        }
    }
    true
}

/// An agent, as the calendar reads it.
#[derive(Debug, Clone)]
pub struct Candidate<'a> {
    pub account: &'a str,
    /// What its harness's plugin declares (`caps.warm`, read raw): None, it is never warmed up.
    pub decl: Option<&'a Decl>,
    /// Switched on for its project (`Rules::on_in`).
    pub on: bool,
    /// « Ne pas garder chaud ».
    pub excluded: bool,
    pub status: AgentStatus,
    pub archived: bool,
    /// Its session in a terminal (its harness's own view, Code Mode): its interface holds it, with other arguments.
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
    let Some(decl) = c.decl else {
        return no(Why::NotDeclared);
    };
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
    let Some(ttl) = h.ttl.or(decl.ttl).filter(|t| *t > 0) else {
        return no(Why::Cold);
    };
    // Broken, or expired: a warm-up would write it all again, as the next message will.
    if h.broken.is_some() || now >= h.at + ttl as i64 * 1000 {
        return no(Why::Cold);
    }
    // A life its plugin declares no lead for: it does not say when to warm it.
    let Some(lead) = decl.lead(ttl) else {
        return no(Why::Cold);
    };
    if h.context < decl.min_context {
        return no(Why::Small);
    }
    if c.window > 0 && h.context as f64 >= decl.compact_at * c.window as f64 {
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
    let due = h.at + lead;
    let mut until = since + rules.hours as i64 * 3_600_000;
    if let Some(age) = decl.max_age {
        until = until.min(since + age as i64 * 1000);
    }
    if due >= until {
        return no(Why::Over);
    }
    Plan::At(due)
}

#[cfg(test)]
#[path = "autowarm_tests.rs"]
pub(crate) mod tests;
