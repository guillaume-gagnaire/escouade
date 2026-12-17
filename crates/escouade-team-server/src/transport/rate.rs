//! Rate limits by key (an address, a device, an account), in memory, for one server process: a token bucket
//! ([`Limiter`]: so many a second, so many at once) and a count over a window ([`Window`]: so many an hour or a day).
//!
//! - **Bounded**: each holds [`MAX_KEYS`] keys at most, whatever number of addresses come; past it, the keys seen
//!   longest ago are forgotten first.
//! - **At a restart**, they start again from nothing.

use std::collections::{HashMap, VecDeque};
use std::hash::Hash;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use axum::http::StatusCode;

use super::Problem;

/// The most keys a limiter holds.
pub const MAX_KEYS: usize = 100_000;

#[derive(Clone, Copy, Debug)]
pub struct Rate {
    pub per_second: f64,
    pub burst: f64,
}

/// So many in any window of that length.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PerWindow {
    pub count: u32,
    pub window: Duration,
}

/// The time since the limiter was made, which a test moves on.
struct Clock {
    start: Instant,
    ahead_ms: AtomicU64,
    /// Stopped there (`hold`): it goes on by `pass` alone.
    held: OnceLock<Duration>,
}

impl Clock {
    fn new() -> Self {
        Clock {
            start: Instant::now(),
            ahead_ms: AtomicU64::new(0),
            held: OnceLock::new(),
        }
    }

    fn now(&self) -> Duration {
        let run = self.held.get().copied();
        run.unwrap_or_else(|| self.start.elapsed())
            + Duration::from_millis(self.ahead_ms.load(Ordering::Relaxed))
    }

    fn pass(&self, time: Duration) {
        self.ahead_ms
            .fetch_add(time.as_millis() as u64, Ordering::Relaxed);
    }

    fn hold(&self) {
        let _ = self.held.set(self.start.elapsed());
    }
}

/// At most `max` keys, in two halves: full, the recent one takes the place of the older one, whose keys, not seen
/// since, are forgotten. No call walks the map.
struct Kept<K, V> {
    recent: HashMap<K, V>,
    older: HashMap<K, V>,
    max: usize,
}

impl<K: Eq + Hash + Clone, V> Kept<K, V> {
    fn new(max: usize) -> Self {
        Kept {
            recent: HashMap::new(),
            older: HashMap::new(),
            max,
        }
    }

    fn slot(&mut self, key: &K, new: impl FnOnce() -> V) -> &mut V {
        if !self.recent.contains_key(key) {
            let value = self.older.remove(key).unwrap_or_else(new);
            if self.recent.len() >= (self.max / 2).max(1) {
                self.older = std::mem::take(&mut self.recent);
            }
            self.recent.insert(key.clone(), value);
        }
        self.recent.get_mut(key).expect("just put there")
    }

    fn retain(&mut self, mut keep: impl FnMut(&mut V) -> bool) {
        self.recent.retain(|_, v| keep(v));
        self.older.retain(|_, v| keep(v));
    }

    fn len(&self) -> usize {
        self.recent.len() + self.older.len()
    }
}

struct Bucket {
    tokens: f64,
    at: Duration,
}

/// The buckets of one kind of key. A full bucket is forgotten at the next sweep: the map holds only keys seen lately.
pub struct Limiter<K> {
    rate: Rate,
    clock: Clock,
    buckets: Mutex<Kept<K, Bucket>>,
}

impl<K: Eq + Hash + Clone> Limiter<K> {
    pub fn new(rate: Rate) -> Self {
        Self::holding(rate, MAX_KEYS)
    }

    fn holding(rate: Rate, max: usize) -> Self {
        Limiter {
            rate,
            clock: Clock::new(),
            buckets: Mutex::new(Kept::new(max)),
        }
    }

    /// Takes one token for `key`; `Err(seconds)` until the next one when there is none.
    pub fn take(&self, key: &K) -> Result<(), u64> {
        self.take_at(key, self.clock.now())
    }

    /// `take`, at `now`: the clock of a test.
    fn take_at(&self, key: &K, now: Duration) -> Result<(), u64> {
        let mut buckets = self.buckets.lock().unwrap_or_else(|e| e.into_inner());
        let bucket = buckets.slot(key, || Bucket {
            tokens: self.rate.burst,
            at: now,
        });
        let elapsed = now.saturating_sub(bucket.at).as_secs_f64();
        bucket.tokens = (bucket.tokens + elapsed * self.rate.per_second).min(self.rate.burst);
        bucket.at = now;
        if bucket.tokens >= 1.0 {
            bucket.tokens -= 1.0;
            Ok(())
        } else {
            let wait = (1.0 - bucket.tokens) / self.rate.per_second.max(f64::MIN_POSITIVE);
            Err(wait.ceil().max(1.0) as u64)
        }
    }

    /// Forgets the buckets that have filled up again.
    pub fn sweep(&self) {
        self.sweep_at(self.clock.now())
    }

    /// `sweep`, at `now`.
    fn sweep_at(&self, now: Duration) {
        let rate = self.rate;
        self.buckets
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|b| {
                b.tokens + now.saturating_sub(b.at).as_secs_f64() * rate.per_second < rate.burst
            });
    }

    /// Moves this limiter's clock on: for the tests, which wait for no hour.
    pub fn pass(&self, time: Duration) {
        self.clock.pass(time);
    }

    /// Stops this limiter's clock, which `pass` alone moves from then on: for the tests that count to the second, on a
    /// machine as slow as it may be.
    pub fn hold(&self) {
        self.clock.hold();
    }

    pub fn len(&self) -> usize {
        self.buckets.lock().unwrap_or_else(|e| e.into_inner()).len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// What a key made in its window, counted one by one: never more than `count` in any window of that length, and the
/// time until the oldest leaves it is exact.
pub struct Window<K> {
    per: PerWindow,
    clock: Clock,
    made: Mutex<Kept<K, VecDeque<Duration>>>,
}

impl<K: Eq + Hash + Clone> Window<K> {
    pub fn new(per: PerWindow) -> Self {
        Self::holding(per, MAX_KEYS)
    }

    fn holding(per: PerWindow, max: usize) -> Self {
        Window {
            per,
            clock: Clock::new(),
            made: Mutex::new(Kept::new(max)),
        }
    }

    /// Counts one more for `key`; `Err(seconds)` until there is room again when its window is full.
    pub fn take(&self, key: &K) -> Result<(), u64> {
        let now = self.clock.now();
        let mut made = self.made.lock().unwrap_or_else(|e| e.into_inner());
        let times = made.slot(key, VecDeque::new);
        while times.front().is_some_and(|t| *t + self.per.window <= now) {
            times.pop_front();
        }
        if times.len() < self.per.count as usize {
            times.push_back(now);
            return Ok(());
        }
        // A count of 0 lets nothing through: its window, again and again.
        let free = times.front().copied().unwrap_or(now) + self.per.window;
        let wait = free.saturating_sub(now);
        Err((wait.as_secs_f64().ceil() as u64).max(1))
    }

    /// Gives back the last one counted for `key`: what it was for was not made.
    pub fn give_back(&self, key: &K) {
        let mut made = self.made.lock().unwrap_or_else(|e| e.into_inner());
        made.slot(key, VecDeque::new).pop_back();
    }

    /// Forgets the keys whose window is empty.
    pub fn sweep(&self) {
        let now = self.clock.now();
        let window = self.per.window;
        self.made
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|times| times.back().is_some_and(|t| *t + window > now));
    }

    /// Moves this limiter's clock on: for the tests, which wait for no hour.
    pub fn pass(&self, time: Duration) {
        self.clock.pass(time);
    }

    pub fn len(&self) -> usize {
        self.made.lock().unwrap_or_else(|e| e.into_inner()).len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// The key of an address for the rates and the connections (SR2-06, SR2-07): an IPv4 address as it is (an IPv4 address
/// mapped in IPv6 too), an IPv6 address by its /64 — what one subscriber holds whole, so that changing addresses within
/// it changes nothing.
pub fn address_key(ip: std::net::IpAddr) -> std::net::IpAddr {
    use std::net::{IpAddr, Ipv6Addr};
    match ip {
        IpAddr::V4(_) => ip,
        IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(v4) => IpAddr::V4(v4),
            None => {
                let s = v6.segments();
                IpAddr::V6(Ipv6Addr::new(s[0], s[1], s[2], s[3], 0, 0, 0, 0))
            }
        },
    }
}

pub fn refused(retry_after: u64) -> Problem {
    let mut p = Problem::new(
        StatusCode::TOO_MANY_REQUESTS,
        "rate_limited",
        "too many requests: wait a little",
    );
    p.retry_after = Some(retry_after);
    p
}

/// The refusal of a bound that is not the pace of the requests (so many an hour, so many waiting): 429 with its own
/// code, which a client says at once instead of waiting it out (§9).
pub fn bounded(error: &'static str, message: &'static str, retry_after: u64) -> Problem {
    let mut p = Problem::new(StatusCode::TOO_MANY_REQUESTS, error, message);
    p.retry_after = Some(retry_after);
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bucket_empties_then_fills_again() {
        let limiter = Limiter::new(Rate {
            per_second: 1000.0,
            burst: 3.0,
        });
        // The clock in the test's hand: at 1000 a second, a thread put aside for a millisecond on a loaded machine found
        // its bucket filled again between two takes (ESC-545).
        let at = Duration::from_millis;
        for _ in 0..3 {
            limiter.take_at(&1, at(0)).unwrap();
        }
        assert!(limiter.take_at(&1, at(0)).is_err());
        // Another key has its own bucket.
        limiter.take_at(&2, at(0)).unwrap();
        limiter.take_at(&1, at(10)).unwrap();
        limiter.sweep_at(at(20));
        assert!(limiter.is_empty());
    }

    #[test]
    fn a_window_holds_its_count_and_says_when_there_is_room() {
        let hour = Duration::from_secs(3600);
        let w = Window::new(PerWindow {
            count: 2,
            window: hour,
        });
        w.take(&1).unwrap();
        w.pass(Duration::from_secs(1200));
        w.take(&1).unwrap();
        // The first leaves in 40 minutes.
        let wait = w.take(&1).unwrap_err();
        assert!((2395..=2400).contains(&wait), "{wait}");
        // Another key has its own; one given back leaves room.
        w.take(&2).unwrap();
        w.take(&2).unwrap();
        w.give_back(&2);
        w.take(&2).unwrap();
        w.pass(Duration::from_secs(2400));
        w.take(&1).unwrap();
        assert!(w.take(&1).is_err(), "the second is in the window still");
        w.pass(hour);
        w.sweep();
        assert!(w.is_empty());
    }

    #[test]
    fn a_flood_of_keys_stays_within_the_bound_and_forgets_the_oldest() {
        let w = Window::holding(
            PerWindow {
                count: 1,
                window: Duration::from_secs(3600),
            },
            1000,
        );
        let l = Limiter::holding(
            Rate {
                per_second: 0.001,
                burst: 1.0,
            },
            1000,
        );
        for key in 0..50_000u32 {
            w.take(&key).unwrap();
            l.take(&key).unwrap();
            assert!(w.len() <= 1000 && l.len() <= 1000);
        }
        // The latest are held still, the first are forgotten.
        assert!(w.take(&49_999).is_err() && l.take(&49_999).is_err());
        assert!(w.take(&0).is_ok() && l.take(&0).is_ok());
    }

    #[test]
    fn an_ipv6_address_counts_by_its_64() {
        let key = |s: &str| address_key(s.parse().unwrap());
        assert_eq!(key("2001:db8:1:2::1"), key("2001:db8:1:2:ffff:1:2:3"));
        assert_ne!(key("2001:db8:1:2::1"), key("2001:db8:1:3::1"));
        assert_eq!(key("::ffff:203.0.113.7"), key("203.0.113.7"));
        assert_ne!(key("203.0.113.7"), key("203.0.113.8"));
    }
}
