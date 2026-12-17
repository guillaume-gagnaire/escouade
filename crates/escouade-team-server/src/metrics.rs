//! Prometheus metrics, in its text format: counts and sizes, by route template and status, never an id of a team, a
//! project or a device (`docs/TEAM-SERVER.md` §14). Served on their own address (`--metrics-listen`), not on the
//! exposed one.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::sync::Mutex;

use axum::http::Method;

use crate::db::Counts;

#[derive(Default)]
pub struct Metrics {
    /// (method, route template, status) → requests.
    requests: Mutex<BTreeMap<(&'static str, String, u16), u64>>,
    pub auth_failures: AtomicU64,
    pub rate_limited: AtomicU64,
    pub team_entries: AtomicU64,
    pub project_entries: AtomicU64,
    pub entry_bytes: AtomicU64,
    pub epoch_conflicts: AtomicU64,
    /// Snapshots a device found unreadable (SR2-01).
    pub unreadable_snapshots: AtomicU64,
    /// Tickets taken or given back (TS-6).
    pub claims: AtomicU64,
    /// Claims refused: another device held the ticket.
    pub claims_refused: AtomicU64,
    /// Calls refused: the device had no access to the project.
    pub refused_access: AtomicU64,
    pub files_written: AtomicU64,
    pub file_bytes: AtomicU64,
    pub live_connections: AtomicI64,
    pub live_frames: AtomicU64,
    /// Connections closed as soon as accepted: a bound of the connections was reached (SR2-07).
    pub connections_refused: AtomicU64,
    /// Devices told to read again by the live broadcast: they were behind, or an entry was too large for a frame.
    pub live_lagged: AtomicU64,
}

fn escape(label: &str) -> String {
    label
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
}

/// A request's method as the metrics and the log name it: HTTP's own, anything else under `other`. A client may send any
/// word as a method, and a series is kept for each name: taken as sent, a stranger would grow them without a bound
/// (ESC-870). The other labels are the server's own: the template of a route of its router (or `unmatched`), its status.
pub fn method(method: &Method) -> &'static str {
    const KNOWN: [&str; 9] = [
        "GET", "HEAD", "POST", "PUT", "DELETE", "OPTIONS", "PATCH", "TRACE", "CONNECT",
    ];
    KNOWN
        .into_iter()
        .find(|k| *k == method.as_str())
        .unwrap_or("other")
}

impl Metrics {
    /// `method`: as `method()` names it.
    pub fn request(&self, method: &'static str, route: &str, status: u16) {
        let mut map = self.requests.lock().unwrap_or_else(|e| e.into_inner());
        *map.entry((method, route.to_string(), status)).or_default() += 1;
    }

    pub fn inc(counter: &AtomicU64) {
        counter.fetch_add(1, Ordering::Relaxed);
    }

    pub fn render(&self, counts: Option<Counts>, held: usize) -> String {
        let mut out = String::new();
        out.push_str("# HELP escouade_team_http_requests_total Requests, by method, route template and status.\n");
        out.push_str("# TYPE escouade_team_http_requests_total counter\n");
        for ((method, route, status), n) in self
            .requests
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
        {
            let _ = writeln!(
                out,
                "escouade_team_http_requests_total{{method=\"{}\",route=\"{}\",status=\"{status}\"}} {n}",
                escape(method),
                escape(route)
            );
        }
        let counters: [(&str, &str, &AtomicU64); 15] = [
            (
                "escouade_team_auth_failures_total",
                "Refused sign-ins and sessions.",
                &self.auth_failures,
            ),
            (
                "escouade_team_rate_limited_total",
                "Requests refused by a rate limit.",
                &self.rate_limited,
            ),
            (
                "escouade_team_team_entries_total",
                "Entries appended to the teams' streams.",
                &self.team_entries,
            ),
            (
                "escouade_team_project_entries_total",
                "Entries appended to the projects' streams.",
                &self.project_entries,
            ),
            (
                "escouade_team_entry_bytes_total",
                "Bytes of the entries appended.",
                &self.entry_bytes,
            ),
            (
                "escouade_team_epoch_conflicts_total",
                "Commits refused: their epoch had one already.",
                &self.epoch_conflicts,
            ),
            (
                "escouade_team_unreadable_snapshots_total",
                "Snapshots a device found unreadable and flagged.",
                &self.unreadable_snapshots,
            ),
            (
                "escouade_team_claims_total",
                "Tickets taken or given back.",
                &self.claims,
            ),
            (
                "escouade_team_claims_refused_total",
                "Claims refused: another device held the ticket.",
                &self.claims_refused,
            ),
            (
                "escouade_team_access_refused_total",
                "Calls refused: no access to the project.",
                &self.refused_access,
            ),
            (
                "escouade_team_files_written_total",
                "Encrypted files written.",
                &self.files_written,
            ),
            (
                "escouade_team_file_bytes_total",
                "Bytes of the encrypted files written.",
                &self.file_bytes,
            ),
            (
                "escouade_team_live_frames_total",
                "Frames sent to live connections.",
                &self.live_frames,
            ),
            (
                "escouade_team_connections_refused_total",
                "Connections closed as soon as accepted: too many open, in all or from one address.",
                &self.connections_refused,
            ),
            (
                "escouade_team_live_lagged_total",
                "Devices told to read their streams again by the live broadcast.",
                &self.live_lagged,
            ),
        ];
        for (name, help, value) in counters {
            let _ = writeln!(
                out,
                "# HELP {name} {help}\n# TYPE {name} counter\n{name} {}",
                value.load(Ordering::Relaxed)
            );
        }
        let _ = writeln!(
            out,
            "# HELP escouade_team_live_connections Open live connections.\n# TYPE escouade_team_live_connections gauge\nescouade_team_live_connections {}",
            self.live_connections.load(Ordering::Relaxed)
        );
        let _ = writeln!(
            out,
            "# HELP escouade_team_held_bytes Bytes held in memory for the clients, of the budget.\n# TYPE escouade_team_held_bytes gauge\nescouade_team_held_bytes {held}"
        );
        if let Some(c) = counts {
            for (name, help, value) in [
                (
                    "escouade_team_accounts",
                    "Accounts on this server.",
                    c.accounts,
                ),
                ("escouade_team_teams", "Teams on this server.", c.teams),
                (
                    "escouade_team_devices",
                    "Devices of the accounts on this server, revoked ones included.",
                    c.devices,
                ),
                (
                    "escouade_team_revoked_devices",
                    "Devices revoked from their account.",
                    c.revoked_devices,
                ),
                (
                    "escouade_team_memberships",
                    "Devices in a team, one per team, taken out ones included.",
                    c.memberships,
                ),
                (
                    "escouade_team_revoked_memberships",
                    "Devices taken out of a team.",
                    c.revoked_memberships,
                ),
            ] {
                let _ = writeln!(
                    out,
                    "# HELP {name} {help}\n# TYPE {name} gauge\n{name} {value}"
                );
            }
        }
        out
    }
}
