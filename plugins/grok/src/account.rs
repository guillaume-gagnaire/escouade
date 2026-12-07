//! What an account of Grok Build tells by a process of its own (`account/read`, GB-4, docs/GROK-BUILD.md §3.3, §3.4): its
//! models, as `grok models` lists them, for the menu of an account none of whose agents has opened a session yet (once one
//! has, the menu is what ACP told: `configOptions` of `session/new`, the client's `Ready`); and its quota (GB-9), as
//! `grok usage --json` tells it since 2.0.13: `{status, plan, period, usedPercent, resetsAt, payAsYouGo, partialFailure}`,
//! the share of its plan's limit used and when it resets (a Free account: `usedPercent: 51.0`, `resetsAt` the next month).
//! One meter, of no window of hours (`minutes: null`, as Copilot's credits of the month).
//!
//! `grok models` (2.0.13) prints « You are logged in with cursor.com. », « Default model: grok-4.7 », then « Available
//! models: » and one a line, the current one marked `  * grok-4.7 (default)`: each line's first word, its mark aside, is taken when it
//! looks like a model's id, a title or a blank line left aside. The one marked `(default)` is the default, else `grok-4.7` when
//! listed; else the first.

use escouade_plugin_protocol::engine::{AccountLines, AccountRead, AccountStep, EnvVar, Launch};
use serde_json::{json, Value};

/// Its default model.
pub const DEFAULT_MODEL: &str = "grok-4.7";

/// The efforts its manifest declares, offered for each model listed.
fn efforts() -> Vec<String> {
    escouade_acp::plugin::harnesses_of(crate::MANIFEST)
        .into_iter()
        .next()
        .map(|h| h.efforts)
        .unwrap_or_default()
}

/// The first step of a read of its account: its models.
pub fn read(r: &AccountRead) -> AccountStep {
    match r.read.as_str() {
        "models" => AccountStep::start(
            Launch {
                // An option of `grok` itself, refused after `models` (2.0.13).
                args: vec!["--no-auto-update".into(), "models".into()],
                env: vec![EnvVar {
                    name: "GROK_DISABLE_AUTOUPDATER".into(),
                    value: "1".into(),
                }],
                ..Launch::default()
            },
            Vec::new(),
            json!({ "listed": "" }),
        ),
        // Its plan's usage limit, which its background service tells (2.0.13: « still waiting for Grok's background
        // service to start » while it starts). Not signed in, it says so on its errors and ends with 1.
        "quota" => AccountStep::start(
            Launch {
                args: vec!["--no-auto-update".into(), "usage".into(), "--json".into()],
                env: vec![EnvVar {
                    name: "GROK_DISABLE_AUTOUPDATER".into(),
                    value: "1".into(),
                }],
                ..Launch::default()
            },
            Vec::new(),
            json!({ "listed": "" }),
        ),
        other => AccountStep::failed(format!("Grok Build reads no {other}")),
    }
}

/// Epoch milliseconds of an RFC 3339 date as `grok usage --json` writes `resetsAt` (`2027-01-02T08:58:16Z`, a fraction
/// of a second or an offset allowed); None for another form.
pub fn rfc3339_ms(s: &str) -> Option<i64> {
    let s = s.trim();
    let num = |a: usize, b: usize| -> Option<i64> {
        let part = s.get(a..b)?;
        part.bytes()
            .all(|c| c.is_ascii_digit())
            .then(|| part.parse().ok())?
    };
    if s.len() < 19
        || s.as_bytes()[4] != b'-'
        || s.as_bytes()[7] != b'-'
        || !matches!(s.as_bytes()[10], b'T' | b't' | b' ')
    {
        return None;
    }
    let (y, mo, d, h, mi, se) = (
        num(0, 4)?,
        num(5, 7)?,
        num(8, 10)?,
        num(11, 13)?,
        num(14, 16)?,
        num(17, 19)?,
    );
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h > 23 || mi > 59 || se > 60 {
        return None;
    }
    let mut rest = &s[19..];
    let mut ms = 0i64;
    if let Some(frac) = rest.strip_prefix('.') {
        let digits = frac.bytes().take_while(u8::is_ascii_digit).count();
        if digits == 0 {
            return None;
        }
        let mut f = frac[..digits.min(3)].to_string();
        while f.len() < 3 {
            f.push('0');
        }
        ms = f.parse().ok()?;
        rest = &frac[digits..];
    }
    let offset_min = match rest {
        "Z" | "z" => 0,
        o if o.len() == 6 && matches!(o.as_bytes()[0], b'+' | b'-') && o.as_bytes()[3] == b':' => {
            let sign = if o.starts_with('-') { -1 } else { 1 };
            let oh: i64 = o.get(1..3)?.parse().ok()?;
            let om: i64 = o.get(4..6)?.parse().ok()?;
            sign * (oh * 60 + om)
        }
        _ => return None,
    };
    // Days from the civil date (Howard Hinnant's `days_from_civil`).
    let y = if mo <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (mo + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    let secs = days * 86_400 + h * 3_600 + mi * 60 + se - offset_min * 60;
    Some(secs * 1_000 + ms)
}

/// The meters of what `grok usage --json` wrote: its plan's limit, `usedPercent` of it used, reset at `resetsAt`.
/// None when it tells no share (`status` other than `ok`, or no `usedPercent`).
pub fn quota_of(text: &str) -> Option<Value> {
    let v: Value = serde_json::from_str(text.trim()).ok()?;
    if v["status"].as_str().is_some_and(|s| s != "ok") {
        return None;
    }
    let pct = v["usedPercent"].as_f64()?;
    let resets = v["resetsAt"].as_str().and_then(rfc3339_ms);
    Some(json!({ "meters": [{ "minutes": null, "pct": pct, "resetsAt": resets }] }))
}

/// Whether `word` looks like a model's id: letters, digits, `-`, `.`, `_`, `/`, `:`, a letter first.
fn model_id(word: &str) -> bool {
    word.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
        && word
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_' | '/' | ':'))
        && !word.ends_with(':')
}

/// The models `text` lists, in its order, each once.
pub fn listed(text: &str) -> Vec<Value> {
    let mut ids: Vec<String> = Vec::new();
    let mut marked: Option<String> = None;
    for line in text.lines() {
        // 2.0.13 marks the current one: `  * grok-4.7 (default)`.
        let line = line.trim_start().trim_start_matches(['*', '-', '•']);
        let Some(word) = line.split_whitespace().next() else {
            continue;
        };
        if model_id(word)
            && !ids.iter().any(|i| i == word)
            && word.chars().any(|c| c == '-' || c.is_ascii_digit())
        {
            if line.contains("(default)") {
                marked.get_or_insert_with(|| word.to_string());
            }
            ids.push(word.to_string());
        }
    }
    let default = match (marked, ids.iter().any(|i| i == DEFAULT_MODEL)) {
        (Some(m), _) => m,
        (None, true) => DEFAULT_MODEL.to_string(),
        (None, false) => ids.first().cloned().unwrap_or_default(),
    };
    let efforts = efforts();
    ids.into_iter()
        .map(|id| {
            json!({
                "id": id, "label": id, "efforts": efforts, "defaultEffort": null,
                "images": false, "default": id == default,
            })
        })
        .collect()
}

/// What `grok models` or `grok usage --json` wrote, gathered until it ends: its models, none when it lists none (or
/// fails); its quota, or why it has none.
pub fn lines(l: &AccountLines) -> AccountStep {
    let mut text = l.state["listed"].as_str().unwrap_or_default().to_string();
    for line in &l.lines {
        text.push_str(line);
        text.push('\n');
    }
    if !l.ended {
        return AccountStep::more(Vec::new(), json!({ "listed": text }));
    }
    if l.read == "quota" {
        return match (l.code, quota_of(&text)) {
            (Some(0) | None, Some(q)) => AccountStep::done(q),
            (code, _) => AccountStep::failed(format!(
                "grok usage --json ({}): {}",
                code.map_or("?".into(), |c| c.to_string()),
                text.trim()
            )),
        };
    }
    let models = match l.code {
        Some(0) | None => listed(&text),
        Some(_) => Vec::new(),
    };
    AccountStep::done(match models.is_empty() {
        true => Value::Null,
        false => Value::Array(models),
    })
}
