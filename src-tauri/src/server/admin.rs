//! The server administered from a computer, without a terminal (ESC-1, docs/REMOTE.md « Le serveur sans terminal »):
//! what Réglages de l'espace reads of the server (its state, the end of its log) and the journal of the gestures that
//! change it (a pairing code made, a device removed, a refusal). Each gesture is a computer's alone (the window, or a
//! device of the scope `computer`), never a phone's nor a browser's without that scope.
//!
//! The journal (`server-admin.jsonl`, in the data folder) holds who asked, what and when: never a code, a token nor a
//! secret. Each line also goes to the server's log.

use crate::paths::DataDir;
use crate::remoteapi::proto::Platform;
use serde::Serialize;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// The journal's file, in the data folder.
pub const JOURNAL: &str = "server-admin.jsonl";

/// The most lines of the log a client reads at once.
pub const MAX_LINES: usize = 1000;

/// The most bytes read from the end of a log file: a line longer than this is cut.
const MAX_BYTES: u64 = 512 * 1024;

pub fn journal_file(data: &Path) -> PathBuf {
    data.join(JOURNAL)
}

/// A line of the journal: `event` (`pair-code`, `revoke`, `refused`), who asked, what (names and ids, never a code).
pub fn journal(data: &Path, event: &str, who: &str, what: serde_json::Value) {
    let line = serde_json::json!({
        "at": chrono::Utc::now().timestamp_millis(),
        "event": event,
        "who": who,
        "what": what,
    });
    let file = journal_file(data);
    let written = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&file)
        .and_then(|mut f| writeln!(f, "{line}"));
    if let Err(e) = written {
        log::warn!(
            "server admin: the journal {} not written: {e}",
            file.display()
        );
    }
    log::info!("server admin: {event} by {who}: {what}");
}

/// Where the server runs, as far as it can tell, for the shortest gesture of a new image: `coolify` when Coolify runs
/// its container (its variables, or `ESCOUADE_SERVER_PLATFORM=coolify` of the Compose of deploy/coolify/).
pub fn platform_of(var: impl Fn(&str) -> Option<String>) -> Option<Platform> {
    let set = |name: &str| var(name).is_some_and(|v| !v.trim().is_empty());
    let named = var("ESCOUADE_SERVER_PLATFORM").map(|v| v.trim().to_ascii_lowercase());
    if named.as_deref() == Some("coolify")
        || [
            "COOLIFY_RESOURCE_UUID",
            "COOLIFY_CONTAINER_NAME",
            "COOLIFY_FQDN",
        ]
        .iter()
        .any(|n| set(n))
    {
        Some(Platform::Coolify)
    } else {
        None
    }
}

/// This process's platform.
pub fn platform() -> Option<Platform> {
    platform_of(|name| std::env::var(name).ok())
}

/// What Réglages de l'espace › Général shows of the server (`server_overview`).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    pub version: String,
    /// When it started (ms).
    pub started_at: i64,
    /// Where its API listens: an address, or its socket.
    pub api: String,
    /// `docker` or `systemd`, none when it cannot tell.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub supervisor: Option<super::status::Supervisor>,
    /// `coolify` when Coolify runs it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub platform: Option<Platform>,
    /// Agents in a turn.
    pub turns: usize,
    /// Why a restart now would cut someone's work, none at rest.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub busy: Option<String>,
    /// The paired devices.
    pub devices: usize,
    /// The data folder.
    pub data: String,
}

/// The server's overview from its status file, none when no server writes it in `data`.
pub fn overview(data: &DataDir, devices: usize) -> Option<Overview> {
    let s = super::status::read(data)?;
    Some(Overview {
        version: s.version,
        started_at: s.started_at,
        api: s.api,
        supervisor: s.supervisor,
        platform: platform(),
        turns: s.turns,
        busy: s.busy,
        devices,
        data: data.root().display().to_string(),
    })
}

/// The end of the server's log.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Logs {
    /// The last lines, the oldest first.
    pub lines: Vec<String>,
    /// Older lines exist that were not read.
    pub more: bool,
}

/// The last `want` lines (at most [`MAX_LINES`]) of the log in `dir`: `server.log`, then `server.1.log` before it when
/// it holds too few.
pub fn logs(dir: &Path, want: usize) -> Logs {
    let want = want.clamp(1, MAX_LINES);
    let file = dir.join(super::logs::FILE);
    let (mut lines, mut more) = tail(&file, want);
    if lines.len() < want {
        let older = file.with_extension("1.log");
        let need = want - lines.len();
        let (before, older_more) = tail(&older, need);
        more = older_more || (before.len() == need && file.with_extension("2.log").exists());
        let mut all = before;
        all.append(&mut lines);
        lines = all;
    }
    Logs { lines, more }
}

/// The last `want` lines of `file` (none when it cannot be read), and whether older ones exist.
fn tail(file: &Path, want: usize) -> (Vec<String>, bool) {
    let Ok(mut f) = std::fs::File::open(file) else {
        return (Vec::new(), false);
    };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    let from = len.saturating_sub(MAX_BYTES);
    if f.seek(SeekFrom::Start(from)).is_err() {
        return (Vec::new(), false);
    }
    let mut bytes = Vec::new();
    if f.take(MAX_BYTES).read_to_end(&mut bytes).is_err() {
        return (Vec::new(), false);
    }
    let text = String::from_utf8_lossy(&bytes);
    let mut all: Vec<&str> = text.lines().collect();
    // Read from the middle of the file: its first line is cut.
    if from > 0 && !all.is_empty() {
        all.remove(0);
    }
    let more = from > 0 || all.len() > want;
    let start = all.len().saturating_sub(want);
    (all[start..].iter().map(|l| l.to_string()).collect(), more)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coolify_is_read_from_its_variables_or_named() {
        let none = |_: &str| None::<String>;
        assert_eq!(platform_of(none), None);
        assert_eq!(
            platform_of(|n| (n == "COOLIFY_RESOURCE_UUID").then(|| "abc".into())),
            Some(Platform::Coolify)
        );
        assert_eq!(
            platform_of(|n| (n == "ESCOUADE_SERVER_PLATFORM").then(|| " Coolify ".into())),
            Some(Platform::Coolify)
        );
        assert_eq!(
            platform_of(|n| (n == "COOLIFY_FQDN").then(|| " ".into())),
            None
        );
    }

    #[test]
    fn the_log_s_end_is_read_from_the_last_file_then_the_one_before() {
        let dir = tempfile::tempdir().unwrap();
        let older: String = (1..=5).map(|n| format!("old {n}\n")).collect();
        let newer: String = (1..=3).map(|n| format!("new {n}\n")).collect();
        std::fs::write(dir.path().join("server.1.log"), older).unwrap();
        std::fs::write(dir.path().join("server.log"), newer).unwrap();
        let l = logs(dir.path(), 2);
        assert_eq!(l.lines, vec!["new 2", "new 3"]);
        assert!(l.more);
        let l = logs(dir.path(), 5);
        assert_eq!(l.lines, vec!["old 4", "old 5", "new 1", "new 2", "new 3"]);
        assert!(l.more);
        let l = logs(dir.path(), 100);
        assert_eq!(l.lines.len(), 8);
        assert!(!l.more);
        assert_eq!(logs(&dir.path().join("none"), 10), Logs::default());
    }

    #[test]
    fn a_long_log_is_read_from_its_end_its_cut_line_dropped() {
        let dir = tempfile::tempdir().unwrap();
        let line = format!("{}\n", "x".repeat(99));
        let n = (MAX_BYTES as usize / line.len()) + 50;
        let mut text = String::new();
        for i in 0..n {
            text.push_str(&format!("{i:06} {}", &line[7..]));
        }
        std::fs::write(dir.path().join("server.log"), &text).unwrap();
        let l = logs(dir.path(), MAX_LINES * 10);
        assert_eq!(l.lines.len(), MAX_LINES);
        assert!(l.more);
        assert!(l
            .lines
            .last()
            .unwrap()
            .starts_with(&format!("{:06}", n - 1)));
        assert!(l.lines.iter().all(|x| x.len() == 99));
    }

    #[test]
    fn the_journal_says_who_and_what_on_a_line_each() {
        let dir = tempfile::tempdir().unwrap();
        journal(
            dir.path(),
            "pair-code",
            "Portable",
            serde_json::json!({ "expiresAt": 1 }),
        );
        journal(
            dir.path(),
            "refused",
            "Pixel",
            serde_json::json!({ "command": "server_logs" }),
        );
        let text = std::fs::read_to_string(journal_file(dir.path())).unwrap();
        let lines: Vec<serde_json::Value> = text
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0]["event"], "pair-code");
        assert_eq!(lines[0]["who"], "Portable");
        assert_eq!(lines[1]["what"]["command"], "server_logs");
    }
}
