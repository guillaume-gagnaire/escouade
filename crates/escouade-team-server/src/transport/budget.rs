//! The bytes the server holds in memory for its clients, in one budget with a share for each team: the bodies it
//! receives, the answers not read yet, the live broadcast. One team takes its share at most, so that the others still
//! have room; together they stay under the budget, so that the process stays under its memory limit
//! (`deploy/`, 512 MiB).
//!
//! Whoever is about to hold many bytes takes a [`Room`] for them first, and gives it back by dropping it. Without room,
//! a request waits a moment, then is answered 429 `rate_limited` with its `Retry-After`, which the client already waits
//! out; the live broadcast never waits (`live.rs`): it tells the device to read again.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::body::Bytes;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use super::Problem;

/// Who a share is for: a team's id.
pub type Key = [u8; 16];

/// What is counted: the KiB, rounded up.
const UNIT: usize = 1 << 10;

/// A body or an answer this small takes no room: the bounds of the connections hold it, and a team whose share is taken
/// still does its small requests.
pub const SMALL: usize = 64 << 10;

/// What the bytes are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lane {
    /// A body received. They take two thirds of the share at most: a few slow uploads leave the team its readings.
    Body,
    /// An answer, or the live broadcast.
    Answer,
}

/// The sizes of a budget, in bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sizes {
    pub all: usize,
    pub team: usize,
    pub bodies: usize,
}

impl Sizes {
    /// A quarter of the budget for the bodies of a team, or two of the largest file (a snapshot of that size is there
    /// twice while it is decoded); its share, half as much again, or what one page takes (`page`) when it is more, so
    /// that the bodies never keep a team from reading. A budget too small for one share is raised to it.
    pub fn of(all: usize, max_file: usize, page: usize) -> Sizes {
        let bodies = (all / 4).max(max_file.saturating_mul(2));
        let team = bodies.saturating_add(page.max(bodies / 2));
        Sizes {
            all: all.max(team),
            team,
            bodies,
        }
    }
}

struct Share {
    team: Arc<Semaphore>,
    bodies: Arc<Semaphore>,
}

pub struct Budget {
    sizes: Sizes,
    all: Arc<Semaphore>,
    teams: Mutex<HashMap<Key, Arc<Share>>>,
    wait: Duration,
}

/// Bytes counted in the budget, given back when it drops.
#[derive(Debug)]
pub struct Room {
    permits: Vec<OwnedSemaphorePermit>,
}

/// No room: the team's share, or the budget, is taken.
#[derive(Debug, PartialEq, Eq)]
pub struct Full;

impl From<Full> for Problem {
    fn from(_: Full) -> Problem {
        Problem {
            retry_after: Some(2),
            ..Problem::new(
                axum::http::StatusCode::TOO_MANY_REQUESTS,
                "rate_limited",
                "the server holds too many bytes for this team: slow down",
            )
        }
    }
}

fn units(bytes: usize) -> usize {
    bytes.div_ceil(UNIT)
}

impl Room {
    /// Keeps the room of `bytes` at most, and gives the rest back.
    pub fn shrink(&mut self, bytes: usize) {
        for p in &mut self.permits {
            let over = p.num_permits().saturating_sub(units(bytes));
            drop(p.split(over));
        }
    }

    /// `bytes`, which hold this room until the last of their copies is gone: written to the client, or dropped.
    pub fn hold(self: Arc<Self>, bytes: impl AsRef<[u8]> + Send + 'static) -> Bytes {
        struct Held<T>(T, #[allow(dead_code)] Arc<Room>);
        impl<T: AsRef<[u8]>> AsRef<[u8]> for Held<T> {
            fn as_ref(&self) -> &[u8] {
                self.0.as_ref()
            }
        }
        Bytes::from_owner(Held(bytes, self))
    }
}

impl Budget {
    /// A request waits for room for `wait` at most.
    pub fn new(sizes: Sizes, wait: Duration) -> Budget {
        Budget {
            sizes,
            all: Arc::new(Semaphore::new(units(sizes.all))),
            teams: Mutex::default(),
            wait,
        }
    }

    pub fn sizes(&self) -> Sizes {
        self.sizes
    }

    /// The bytes held now, in all.
    pub fn held(&self) -> usize {
        (units(self.sizes.all) - self.all.available_permits()) * UNIT
    }

    fn share(&self, team: &Key) -> Arc<Share> {
        self.teams
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .entry(*team)
            .or_insert_with(|| {
                Arc::new(Share {
                    team: Arc::new(Semaphore::new(units(self.sizes.team))),
                    bodies: Arc::new(Semaphore::new(units(self.sizes.bodies))),
                })
            })
            .clone()
    }

    /// What `bytes` are counted for: never more than what the lane holds, or they would wait for ever.
    fn counted(&self, lane: Lane, bytes: usize) -> u32 {
        let most = match lane {
            Lane::Body => self.sizes.bodies,
            Lane::Answer => self.sizes.team,
        };
        units(bytes.min(most)) as u32
    }

    /// Room for `bytes` of the team, waited for a moment.
    pub async fn take(&self, team: &Key, lane: Lane, bytes: usize) -> Result<Room, Full> {
        let n = self.counted(lane, bytes);
        let share = self.share(team);
        let taken = async {
            let mut permits = Vec::with_capacity(3);
            // The team's own first: what waits for its share keeps nothing of the others'.
            if lane == Lane::Body {
                permits.push(share.bodies.clone().acquire_many_owned(n).await?);
            }
            permits.push(share.team.clone().acquire_many_owned(n).await?);
            permits.push(self.all.clone().acquire_many_owned(n).await?);
            Ok::<_, tokio::sync::AcquireError>(Room { permits })
        };
        match tokio::time::timeout(self.wait, taken).await {
            Ok(Ok(room)) => Ok(room),
            _ => Err(Full),
        }
    }

    /// Room for `bytes` of an answer of the team, now or not at all.
    pub fn try_take(&self, team: &Key, bytes: usize) -> Result<Room, Full> {
        let n = self.counted(Lane::Answer, bytes);
        let share = self.share(team);
        let team = share.team.clone().try_acquire_many_owned(n);
        let all = self.all.clone().try_acquire_many_owned(n);
        match (team, all) {
            (Ok(team), Ok(all)) => Ok(Room {
                permits: vec![team, all],
            }),
            _ => Err(Full),
        }
    }

    /// Forgets the shares nobody holds nor waits for.
    pub fn sweep(&self) {
        self.teams
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|_, s| {
                Arc::strong_count(s) > 1
                    || Arc::strong_count(&s.team) > 1
                    || Arc::strong_count(&s.bodies) > 1
            });
    }
}

/// Where the body of a request takes its room (`body::read`), put in its extensions once its team is known. Its copy
/// in the handler keeps that room until the request is answered.
#[derive(Clone)]
pub struct Charge {
    budget: Arc<Budget>,
    team: Key,
    room: Arc<Mutex<Option<Room>>>,
}

impl std::fmt::Debug for Charge {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Charge").finish_non_exhaustive()
    }
}

impl Charge {
    pub fn new(budget: Arc<Budget>, team: Key) -> Charge {
        Charge {
            budget,
            team,
            room: Arc::default(),
        }
    }

    /// Room for a body of `bytes`; a small one takes none.
    pub async fn body(&self, bytes: usize) -> Result<(), Full> {
        if bytes <= SMALL {
            return Ok(());
        }
        let room = self.budget.take(&self.team, Lane::Body, bytes).await?;
        *self.room.lock().unwrap_or_else(|e| e.into_inner()) = Some(room);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIB: usize = 1 << 20;

    fn budget() -> Budget {
        waiting(Duration::from_millis(50))
    }

    fn waiting(wait: Duration) -> Budget {
        let sizes = Sizes {
            all: 10 * MIB,
            team: 6 * MIB,
            bodies: 4 * MIB,
        };
        Budget::new(sizes, wait)
    }

    /// The figures of the README.
    #[test]
    fn the_sizes_follow_the_budget_and_the_largest_file() {
        let sizes = |all, team, bodies| Sizes {
            all: all * MIB,
            team: team * MIB,
            bodies: bodies * MIB,
        };
        assert_eq!(Sizes::of(256 * MIB, 25 * MIB, 18 * MIB), sizes(256, 96, 64));
        assert_eq!(
            Sizes::of(1024 * MIB, 25 * MIB, 18 * MIB),
            sizes(1024, 384, 256)
        );
        // A larger file, or a budget too small: one share holds what the routes take.
        assert_eq!(
            Sizes::of(256 * MIB, 100 * MIB, 18 * MIB),
            sizes(300, 300, 200)
        );
        assert_eq!(Sizes::of(16 * MIB, 25 * MIB, 18 * MIB), sizes(75, 75, 50));
        assert_eq!(Sizes::of(32 * MIB, 4 * MIB, 18 * MIB), sizes(32, 26, 8));
    }

    #[tokio::test]
    async fn a_team_takes_its_share_and_leaves_the_others_theirs() {
        let b = budget();
        let (one, two) = ([1; 16], [2; 16]);
        let held = b.take(&one, Lane::Answer, 6 * MIB).await.unwrap();
        assert_eq!(b.take(&one, Lane::Answer, 1).await.unwrap_err(), Full);
        assert_eq!(b.try_take(&one, 1).unwrap_err(), Full);
        // The other team has what is left of the budget, not more.
        let other = b.take(&two, Lane::Answer, 4 * MIB).await.unwrap();
        assert_eq!(b.held(), 10 * MIB);
        assert_eq!(b.try_take(&two, 1).unwrap_err(), Full);
        drop(held);
        assert_eq!(b.held(), 4 * MIB);
        let _ = b.try_take(&one, 6 * MIB).unwrap();
        drop(other);
        b.sweep();
        assert!(b.teams.lock().unwrap().is_empty());
        assert_eq!(b.held(), 0);
    }

    #[tokio::test]
    async fn the_bodies_leave_the_team_its_answers() {
        let b = budget();
        let team = [1; 16];
        let _bodies = b.take(&team, Lane::Body, 4 * MIB).await.unwrap();
        assert_eq!(b.take(&team, Lane::Body, 1).await.unwrap_err(), Full);
        let _answer = b.take(&team, Lane::Answer, 2 * MIB).await.unwrap();
    }

    #[tokio::test]
    async fn what_is_larger_than_the_share_takes_all_of_it() {
        let b = budget();
        let mut room = b.take(&[1; 16], Lane::Answer, 100 * MIB).await.unwrap();
        assert_eq!(b.held(), 6 * MIB);
        // Once its true size is known, the rest is given back; it never grows.
        room.shrink(MIB);
        assert_eq!(b.held(), MIB);
        room.shrink(2 * MIB);
        assert_eq!(b.held(), MIB);
    }

    #[tokio::test]
    async fn room_waited_for_comes_when_it_is_given_back() {
        let b = Arc::new(waiting(Duration::from_secs(60)));
        let held = b.take(&[1; 16], Lane::Answer, 6 * MIB).await.unwrap();
        let waiting = tokio::spawn({
            let b = b.clone();
            async move { b.take(&[1; 16], Lane::Answer, MIB).await.map(drop) }
        });
        tokio::task::yield_now().await;
        drop(held);
        assert_eq!(waiting.await.unwrap(), Ok(()));
    }

    #[tokio::test]
    async fn held_bytes_keep_their_room_until_the_last_copy() {
        let b = budget();
        let room = Arc::new(b.take(&[1; 16], Lane::Answer, MIB).await.unwrap());
        let bytes = room.hold(vec![7u8; 100]);
        let copy = bytes.slice(50..);
        drop(bytes);
        assert_eq!((b.held(), &copy[..]), (MIB, &[7u8; 50][..]));
        drop(copy);
        assert_eq!(b.held(), 0);
    }
}
