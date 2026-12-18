//! The turns of the handshakes under way at a port open to all (SR8G-03): the server's https socket
//! (`remoteapi::server`) and the connectors' entry ([`crate::entry`]).
//!
//! A connection that has said nothing yet still holds a place while its handshake (TLS, a WebSocket's upgrade) is under
//! way. The places are bounded, in all and by source, and **a new connection always gets one**: past its source's
//! share, the oldest of that source is let go; past the bound of all, the oldest of all. Connections that say nothing,
//! however many and however renewed, never close the door to a client that speaks: its handshake ends in a round trip,
//! long before the others it would wait for. One address never lets go another's: its share is its own.
//!
//! A source is an IPv4 address, or an IPv6 network of /64 (one machine's block, which it holds whole). `None`: a source
//! not told apart (a proxy declared in front, which carries many clients), bounded by the bound of all alone.

use parking_lot::Mutex;
use std::collections::VecDeque;
use std::future::Future;
use std::net::{IpAddr, Ipv6Addr};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use tokio::sync::Notify;

/// The places of the handshakes under way at a port.
#[derive(Clone)]
pub struct Turns {
    shared: Arc<Shared>,
}

struct Shared {
    all: usize,
    per_source: usize,
    next: AtomicU64,
    /// Oldest first.
    queue: Mutex<VecDeque<Waiting>>,
}

/// A handshake under way: its number, its source and what lets it go.
type Waiting = (u64, Option<IpAddr>, Arc<Notify>);

/// The place of a handshake under way: freed when dropped.
pub struct Turn {
    shared: Arc<Shared>,
    id: u64,
    let_go: Arc<Notify>,
}

impl Turns {
    /// `all` places at once, `per_source` of them for one source (at least one each).
    pub fn new(all: usize, per_source: usize) -> Self {
        Self {
            shared: Arc::new(Shared {
                all: all.max(1),
                per_source: per_source.max(1),
                next: AtomicU64::new(0),
                queue: Mutex::new(VecDeque::new()),
            }),
        }
    }

    /// A place for a handshake from `source`, always given; with the number of the oldest let go for it (0 or more).
    pub fn take(&self, source: Option<IpAddr>) -> (Turn, usize) {
        let source = source.map(source_of);
        let id = self.shared.next.fetch_add(1, Ordering::Relaxed);
        let let_go = Arc::new(Notify::new());
        let mut gone = 0;
        let mut queue = self.shared.queue.lock();
        if source.is_some() {
            let mine = queue.iter().filter(|(_, s, _)| *s == source).count();
            if mine >= self.shared.per_source {
                if let Some(i) = queue.iter().position(|(_, s, _)| *s == source) {
                    if let Some((_, _, oldest)) = queue.remove(i) {
                        oldest.notify_one();
                        gone += 1;
                    }
                }
            }
        }
        while queue.len() >= self.shared.all {
            let Some((_, _, oldest)) = queue.pop_front() else {
                break;
            };
            oldest.notify_one();
            gone += 1;
        }
        queue.push_back((id, source, let_go.clone()));
        drop(queue);
        (
            Turn {
                shared: self.shared.clone(),
                id,
                let_go,
            },
            gone,
        )
    }

    /// The handshakes under way.
    pub fn under_way(&self) -> usize {
        self.shared.queue.lock().len()
    }
}

impl Turn {
    /// `work` while this place is held: `None` when it is let go for a newer handshake first.
    pub async fn hold<F: Future>(&self, work: F) -> Option<F::Output> {
        tokio::select! {
            biased;
            _ = self.let_go.notified() => None,
            done = work => Some(done),
        }
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        let id = self.id;
        self.shared.queue.lock().retain(|(n, _, _)| *n != id);
    }
}

/// The source an address belongs to: an IPv4 address (one mapped in IPv6 as well), an IPv6 network of /64.
pub fn source_of(ip: IpAddr) -> IpAddr {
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
