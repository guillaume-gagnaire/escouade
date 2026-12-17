//! What the live feed told of each team since its last reading (ESC-615). A reading in the background (the watch, a
//! frame of the live feed) reads the team's own stream always (one request: it says the server answers), and of the
//! other streams, its projects and the streams of the team (the breakers, the settings, the costs, the audit…), only
//! those a frame named. It reads them all at the live feed's (re)connection, after `lagged` (the server dropped frames
//! for this device), after a reading that failed, and at least every [`full_every`] (four watches: a minute): what a
//! lost frame hid is read by then. A reading asked by a gesture (`Teams::sync`) reads everything, as before.
//!
//! Measured in the e2e of the team's Overseer before it: about 23 requests a second for each device, 16 of them
//! readings of streams where nothing was new, past the server's 20 a second for a device.

use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use escouade_team::LiveEvent;

use super::Teams;

/// What a frame of the live feed says to read again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Told {
    /// Everything (connected again, or the server dropped frames for this device).
    All,
    /// This stream (a project, or a stream of the team).
    Stream([u8; 16]),
}

/// A frame of the live feed: what it says to read again, if anything (the team's stream is read at every reading).
pub(super) fn told(e: &LiveEvent) -> Option<Told> {
    match e {
        LiveEvent::Connected | LiveEvent::Lagged => Some(Told::All),
        LiveEvent::Project(p, _) => Some(Told::Stream(*p)),
        // A request to enter, for an administrator, or the answer to one's own (MT-6).
        LiveEvent::Request => Some(Told::Stream(escouade_team::teamcode::ARRIVAL_STREAM.0)),
        LiveEvent::Team(_) | LiveEvent::Claim(..) | LiveEvent::Revoked => None,
    }
}

/// What the feed told of one team since its last reading.
#[derive(Debug, Default)]
pub(super) struct Heard {
    all: bool,
    streams: BTreeSet<[u8; 16]>,
    /// The thread was named (or everything): the machine's Overseer reads it again (OE-4).
    thread: bool,
    full_at: Option<Instant>,
}

/// What a reading reads, besides the team's stream.
#[derive(Clone, Debug, Default)]
pub struct Plan {
    full: bool,
    streams: BTreeSet<[u8; 16]>,
}

impl Plan {
    /// Every stream: a reading asked for, or the first one.
    pub fn full() -> Plan {
        Plan {
            full: true,
            streams: BTreeSet::new(),
        }
    }

    #[cfg(test)]
    pub fn is_full(&self) -> bool {
        self.full
    }

    /// Whether the stream `id` is read.
    pub fn reads(&self, id: &[u8; 16]) -> bool {
        self.full || self.streams.contains(id)
    }

    /// Whether one of `ids` is read.
    pub fn reads_any(&self, ids: &[&[u8; 16]]) -> bool {
        ids.iter().any(|id| self.reads(id))
    }
}

/// Every stream at least this often in the background: four watches (a minute; 3.2 s at the e2e's cadence).
pub fn full_every() -> Duration {
    super::watch_every() * 4
}

/// The plan of a reading from what was heard: everything when told so, when the last reading failed (`stale`), with
/// no live feed running (`live`), or once [`full_every`] went by since the last full one; else the streams named.
pub(super) fn plan_of(heard: &mut Heard, live: bool, stale: bool, now: Instant) -> Plan {
    let due = heard
        .full_at
        .is_none_or(|at| now.saturating_duration_since(at) >= full_every());
    let full = heard.all || stale || !live || due;
    let plan = Plan {
        full,
        streams: std::mem::take(&mut heard.streams),
    };
    heard.all = false;
    if full {
        heard.full_at = Some(now);
    }
    plan
}

/// A reading that failed: the next one reads everything.
pub(super) fn failed(heard: &mut Heard, plan: Plan) {
    heard.all = true;
    heard.streams.extend(plan.streams);
}

/// What the frames said, put in the team's account.
pub(super) fn hear(heard: &mut Heard, told: Told) {
    match told {
        Told::All => {
            heard.all = true;
            heard.thread = true;
        }
        Told::Stream(p) => {
            if p == escouade_team::thread::THREAD_STREAM.0 {
                heard.thread = true;
            }
            heard.streams.insert(p);
        }
    }
}

impl Teams {
    /// What a frame told of the team `id`.
    pub(super) fn hear(&self, id: &str, told: Told) {
        hear(self.heard.lock().entry(id.to_owned()).or_default(), told);
    }

    /// The plan of a reading in the background of the team `id` (what was heard is taken).
    pub(super) fn plan(&self, id: &str) -> Plan {
        let live = self.live.lock().get(id).is_some_and(|h| !h.is_finished());
        let stale = self.breakers_stale(id);
        plan_of(
            self.heard.lock().entry(id.to_owned()).or_default(),
            live,
            stale,
            Instant::now(),
        )
    }

    /// A reading in the background that failed: what it was to read is read at the next one, with everything else.
    pub(super) fn replan(&self, id: &str, plan: Plan) {
        failed(self.heard.lock().entry(id.to_owned()).or_default(), plan);
    }

    /// Whether the thread of the team `id` was named by a frame (or everything) since this was last asked: the
    /// machine's Overseer reads it again then (OE-4), not at each of its passes.
    pub fn thread_heard(&self, id: &str) -> bool {
        self.heard
            .lock()
            .get_mut(id)
            .is_some_and(|h| std::mem::take(&mut h.thread))
    }

    /// The thread not read after all (refused, offline): read again at the next pass.
    pub fn thread_again(&self, id: &str) {
        self.heard.lock().entry(id.to_owned()).or_default().thread = true;
    }

    /// Whether the live feed of the team `id` runs.
    pub fn live_runs(&self, id: &str) -> bool {
        self.live.lock().get(id).is_some_and(|h| !h.is_finished())
    }
}

/// What was heard, by team.
pub(super) type HeardMap = BTreeMap<String, Heard>;

#[cfg(test)]
mod tests {
    use super::*;

    const A: [u8; 16] = *b"escouade/breaker";
    const B: [u8; 16] = [9; 16];

    #[test]
    fn the_first_reading_reads_everything_then_only_what_a_frame_named() {
        let mut h = Heard::default();
        let t0 = Instant::now();
        assert!(plan_of(&mut h, true, false, t0).is_full());
        hear(&mut h, Told::Stream(A));
        let p = plan_of(&mut h, true, false, t0 + Duration::from_millis(10));
        assert!(!p.is_full());
        assert!(p.reads(&A));
        assert!(!p.reads(&B));
        // Nothing heard: nothing but the team's stream.
        let p = plan_of(&mut h, true, false, t0 + Duration::from_millis(20));
        assert!(!p.reads(&A) && !p.reads(&B));
    }

    #[test]
    fn everything_again_when_connected_lagged_stale_without_live_or_once_due() {
        let t0 = Instant::now();
        let mut h = Heard::default();
        plan_of(&mut h, true, false, t0);
        hear(&mut h, Told::All);
        assert!(
            plan_of(&mut h, true, false, t0).is_full(),
            "connected again, or lagged"
        );
        assert!(plan_of(&mut h, false, false, t0).is_full(), "no live feed");
        assert!(
            plan_of(&mut h, true, true, t0).is_full(),
            "the last reading failed"
        );
        assert!(!plan_of(&mut h, true, false, t0).is_full());
        assert!(
            plan_of(&mut h, true, false, t0 + full_every()).is_full(),
            "due"
        );
    }

    #[test]
    fn a_failed_reading_reads_everything_next() {
        let t0 = Instant::now();
        let mut h = Heard::default();
        plan_of(&mut h, true, false, t0);
        hear(&mut h, Told::Stream(B));
        let p = plan_of(&mut h, true, false, t0);
        failed(&mut h, p);
        let p = plan_of(&mut h, true, false, t0);
        assert!(p.is_full() && p.reads(&B));
    }

    #[test]
    fn the_thread_is_heard_once_until_named_again() {
        let mut h = Heard::default();
        hear(&mut h, Told::Stream(escouade_team::thread::THREAD_STREAM.0));
        assert!(std::mem::take(&mut h.thread));
        assert!(!std::mem::take(&mut h.thread));
        hear(&mut h, Told::All);
        assert!(h.thread);
    }
}
