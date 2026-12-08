//! When `state.json` is written (ESC-829): only when what it would hold changed, and the changes of a burst grouped, one
//! write a second at most. A long use made it a few megabytes rewritten several times every ten seconds with the same
//! bytes, a load the window paid for on a slow disk (WSL). The last change is never lost: the saver writes what is still
//! to write at its next turn, and the stop writes it at once (`Core::save_at_exit`).

use std::time::{Duration, Instant};

/// The least time between two writes of the state by the saver.
pub(crate) const EVERY: Duration = Duration::from_secs(1);

/// How often the saver looks whether there is something to write: an isolated change is written that soon.
pub(crate) const LOOK: Duration = Duration::from_millis(200);

/// What was last written to the file, to tell a save that would change nothing.
#[derive(Default)]
pub(crate) struct Written {
    bytes: Option<Vec<u8>>,
}

impl Written {
    /// Whether `bytes` are those already in the file (written by this process).
    pub(crate) fn same(&self, bytes: &[u8]) -> bool {
        self.bytes.as_deref() == Some(bytes)
    }

    /// `bytes` are in the file now.
    pub(crate) fn wrote(&mut self, bytes: Vec<u8>) {
        self.bytes = Some(bytes);
    }
}

/// The pace of the saver: a write once `EVERY` passed since the one before.
#[derive(Default)]
pub(crate) struct Pace {
    last: Option<Instant>,
}

impl Pace {
    /// Whether a write may go at `now`.
    pub(crate) fn due(&self, now: Instant) -> bool {
        self.last.is_none_or(|l| now.duration_since(l) >= EVERY)
    }

    /// A write went at `now`.
    pub(crate) fn went(&mut self, now: Instant) {
        self.last = Some(now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_bytes_are_not_written_again() {
        let mut w = Written::default();
        assert!(!w.same(b"{}"), "nothing written yet: the first save writes");
        w.wrote(b"{\"a\":1}".to_vec());
        assert!(w.same(b"{\"a\":1}"));
        assert!(!w.same(b"{\"a\":2}"));
        assert!(!w.same(b""));
    }

    #[test]
    fn writes_go_once_a_second_at_most() {
        let mut p = Pace::default();
        let t0 = Instant::now();
        assert!(p.due(t0), "the first write goes at once");
        p.went(t0);
        assert!(!p.due(t0 + Duration::from_millis(200)));
        assert!(!p.due(t0 + Duration::from_millis(999)));
        assert!(p.due(t0 + EVERY));
    }

    /// A burst of changes, one every 50 ms for 10 s, looked at every `LOOK` as the saver does: about ten writes, never
    /// two within `EVERY`, and the last change written.
    #[test]
    fn a_burst_of_changes_is_written_a_few_times_and_the_last_one_is_kept() {
        let t0 = Instant::now();
        let mut pace = Pace::default();
        let mut dirty = false;
        let mut writes: Vec<Instant> = Vec::new();
        let mut changes = 0;
        let mut written_upto = 0;
        let end = Duration::from_secs(12);
        let mut at = Duration::ZERO;
        while at <= end {
            if at < Duration::from_secs(10) && at.as_millis().is_multiple_of(50) {
                changes += 1;
                dirty = true;
            }
            if at.as_millis().is_multiple_of(LOOK.as_millis()) && dirty && pace.due(t0 + at) {
                dirty = false;
                pace.went(t0 + at);
                writes.push(t0 + at);
                written_upto = changes;
            }
            at += Duration::from_millis(10);
        }
        assert_eq!(changes, 200);
        assert!(writes.len() <= 11, "{} writes", writes.len());
        assert!(writes.windows(2).all(|w| w[1] - w[0] >= EVERY));
        assert_eq!(written_upto, changes, "the last change is written");
    }
}
