//! The names on the loopback (RP-7, `docs/PRIVATE-NETWORK.md` § 4.3 point 3, § 4.10 « Java »), in the server's image
//! only: for what ignores the proxy's variables (Maven, Gradle, a program that opens its sockets itself), the gate also
//! listens on an address `127.77.x.y` of each host of a project's list, on its port (`127.77.12.34:443` for
//! `nexus.acme.internal:443`), and passes the bytes as they are to the host's connector: no TLS is ended here, the
//! certificate is checked end to end, by the name the client asked for. The Compose's `extra_hosts` makes each name its
//! address in the container's `/etc/hosts`; out of the image nothing writes `/etc/hosts` (it wants root).
//!
//! - **The plan of addresses** ([`plan`]): `127.77.0.0/16`, an address per name, from the SHA-256 of the name in shape
//!   (its first two bytes, `x` from 0 to 255, `y` from 1 to 254): the same from one start to the next and on every
//!   server, whatever the other names, so that an `extra_hosts` written once stays true. Two names on the same slot (one
//!   chance in 65 024 for a pair): the first in alphabetical order keeps it, the next takes the following slot (said in
//!   the log and by `escouade-server gate-hosts`).
//! - **The listeners** follow the lists: one per host and port, opened when the lists name it, closed when they no
//!   longer do. A port under 1024 wants `net.ipv4.ip_unprivileged_port_start=0` (a `sysctl` of the container's network,
//!   allowed without a capability); without it, that host is not listened on, said in the log.
//! - **No token** comes with such a connection: it goes as the first project (by its id) whose list holds the host, as
//!   `loopback`; the same controls, refusals and journal as the gate's (its ceiling, a connector cut, a host no longer
//!   listed). A consigne, not a wall, like the rest of the gate: what holds is the connector's ceiling.

use crate::lists::{Lists, Target};
use crate::pipe::pipe;
use crate::reason::Reason;
use crate::{Asked, Holder, Inner};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::{Arc, Weak};
use tokio::net::TcpStream;

/// The network of the names on the loopback: `127.77.0.0/16`.
pub const NET: [u8; 2] = [127, 77];

/// The slots of the plan: `x` from 0 to 255, `y` from 1 to 254 (neither `.0` nor `.255`).
const SLOTS: u32 = 256 * 254;

fn slot_of(name: &str) -> u32 {
    let d = Sha256::digest(name.as_bytes());
    u32::from(u16::from_be_bytes([d[0], d[1]])) % SLOTS
}

fn address_of(slot: u32) -> Ipv4Addr {
    Ipv4Addr::new(NET[0], NET[1], (slot / 254) as u8, (slot % 254 + 1) as u8)
}

/// The address a name takes when no other name is on its slot (a name in shape).
pub fn address(name: &str) -> Ipv4Addr {
    address_of(slot_of(name))
}

/// The address of each name of `names` (names in shape, addresses left out): its own slot, or, when an earlier name in
/// alphabetical order took it, the next free one.
pub fn plan<'a>(names: impl IntoIterator<Item = &'a str>) -> BTreeMap<String, Ipv4Addr> {
    let names: BTreeSet<&str> = names
        .into_iter()
        .filter(|n| n.parse::<std::net::IpAddr>().is_err())
        .collect();
    let mut taken = BTreeSet::new();
    let mut out = BTreeMap::new();
    for name in names {
        let mut slot = slot_of(name);
        while !taken.insert(slot) {
            slot = (slot + 1) % SLOTS;
        }
        if slot != slot_of(name) {
            log::warn!(
                "gate: {name} shares its loopback address with another name: it takes {}",
                address_of(slot)
            );
        }
        out.insert(name.to_string(), address_of(slot));
    }
    out
}

/// The hosts of every project's list, by name (an address in a list needs no name on the loopback).
pub fn targets(lists: &Lists) -> BTreeSet<Target> {
    lists
        .projects
        .values()
        .flat_map(|l| &l.hosts)
        .filter_map(|a| Target::new(&a.host, a.port))
        .filter(|t| !t.is_address())
        .collect()
}

/// Where each host of the lists is listened on: its name's address and its port.
pub fn listened(lists: &Lists) -> BTreeMap<Target, SocketAddr> {
    let targets = targets(lists);
    let plan = plan(targets.iter().map(|t| t.host.as_str()));
    targets
        .into_iter()
        .map(|t| {
            let at = SocketAddr::from((plan[&t.host], t.port));
            (t, at)
        })
        .collect()
}

/// The lines of the Compose's `extra_hosts` for `lists` (`nexus.acme.internal:127.77.12.34`), one per name.
pub fn extra_hosts(lists: &Lists) -> Vec<String> {
    let targets = targets(lists);
    plan(targets.iter().map(|t| t.host.as_str()))
        .into_iter()
        .map(|(name, at)| format!("{name}:{at}"))
        .collect()
}

/// A task aborted when it is dropped.
struct Aborting(tokio::task::JoinHandle<()>);

impl Drop for Aborting {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// The listeners of the gate on the loopback, when it has them.
#[derive(Default)]
pub(crate) struct Listeners {
    on: bool,
    open: HashMap<Target, (SocketAddr, Aborting)>,
}

impl Listeners {
    pub fn is_on(&self) -> bool {
        self.on
    }

    /// Where it listens now.
    pub fn at(&self) -> BTreeMap<Target, SocketAddr> {
        self.open
            .iter()
            .map(|(t, (a, _))| (t.clone(), *a))
            .collect()
    }

    /// Every listener closed, and none opened again.
    pub fn off(&mut self) {
        self.on = false;
        self.open.clear();
    }

    /// The listeners made to follow `lists`: those of a host no longer listed (or moved to another address) closed,
    /// those of a new one opened on `rt`.
    pub fn follow(&mut self, lists: &Lists, inner: &Weak<Inner>, rt: &tokio::runtime::Handle) {
        self.on = true;
        let want = listened(lists);
        self.open
            .retain(|t, (at, _)| want.get(t).is_some_and(|w| w == at));
        for (t, at) in want {
            if self.open.contains_key(&t) {
                continue;
            }
            match bind(at, rt) {
                Ok(listener) => {
                    log::info!("gate: {t} on the loopback, at {at}");
                    let task = rt.spawn(serve(listener, t.clone(), inner.clone()));
                    self.open.insert(t, (at, Aborting(task)));
                }
                Err(e) => {
                    let hint = if at.port() < 1024 {
                        " (a port under 1024 wants the sysctl net.ipv4.ip_unprivileged_port_start=0)"
                    } else {
                        ""
                    };
                    log::warn!("gate: {t} not listened on at {at}: {e}{hint}");
                }
            }
        }
    }
}

fn bind(at: SocketAddr, rt: &tokio::runtime::Handle) -> std::io::Result<tokio::net::TcpListener> {
    let std = std::net::TcpListener::bind(at)?;
    std.set_nonblocking(true)?;
    let _in = rt.enter();
    tokio::net::TcpListener::from_std(std)
}

async fn serve(listener: tokio::net::TcpListener, t: Target, inner: Weak<Inner>) {
    loop {
        let (s, from) = match listener.accept().await {
            Ok(c) => c,
            Err(e) => {
                log::warn!("gate: accept on the loopback for {t}: {e}");
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                continue;
            }
        };
        let Some(inner) = inner.upgrade() else { return };
        if !from.ip().is_loopback() {
            continue;
        }
        let t = t.clone();
        tokio::spawn(async move {
            let Ok(_turn) = inner.at_once.acquire().await else {
                return;
            };
            handle(&inner, s, t).await;
        });
    }
}

/// The first project (by its id) whose list holds `t`.
fn project_of(lists: &Lists, t: &Target) -> Option<String> {
    lists
        .projects
        .iter()
        .find(|(_, l)| l.hosts.iter().any(|a| a.host == t.host && a.port == t.port))
        .map(|(id, _)| id.clone())
}

/// A connection on the loopback for `t`: decided by the lists of now, then its bytes as they are both ways.
async fn handle(inner: &Arc<Inner>, s: TcpStream, t: Target) {
    let _ = s.set_nodelay(true);
    let mut asked = Asked::new("loopback");
    asked.target = Some(t.clone());
    let project = project_of(&inner.lists.read(), &t);
    let Some(project) = project else {
        inner.refused(
            &asked,
            &Reason::NotListed {
                target: t.to_string(),
            },
        );
        return;
    };
    let holder = Holder {
        who: "loopback".into(),
        project: project.clone(),
        project_name: project,
    };
    asked.holder = Some(holder.clone());
    match inner.reach(&holder, &t, false).await {
        Err(why) => inner.refused(&asked, &why),
        Ok(reached) => {
            let bytes = pipe(s, reached.flow).await;
            inner.ended(&asked, (reached.route, reached.connector), bytes);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lists::{Allowed, ProjectList};

    fn lists(hosts: &[(&str, &str, u16)]) -> Lists {
        let mut l = Lists::default();
        for (p, h, port) in hosts {
            l.projects
                .entry(p.to_string())
                .or_insert_with(ProjectList::default)
                .hosts
                .push(Allowed {
                    host: h.to_string(),
                    port: *port,
                    connector: "acme".into(),
                });
        }
        l.shaped()
    }

    #[test]
    fn an_address_is_the_names_own_and_stays_so() {
        let a = address("nexus.acme.internal");
        assert_eq!(a.octets()[..2], NET);
        assert!((1..=254).contains(&a.octets()[3]));
        // The same at each call, and whatever the other names.
        assert_eq!(a, address("nexus.acme.internal"));
        let alone = plan(["nexus.acme.internal"]);
        let among = plan([
            "gitlab.acme.internal",
            "nexus.acme.internal",
            "z.acme.internal",
        ]);
        assert_eq!(alone["nexus.acme.internal"], among["nexus.acme.internal"]);
        assert_eq!(alone["nexus.acme.internal"], a);
        // Pinned: a change of the plan would make every extra_hosts written false.
        assert_eq!(
            address("nexus.acme.internal"),
            Ipv4Addr::new(127, 77, 58, 106)
        );
        assert_eq!(
            address("gitlab.acme.internal"),
            Ipv4Addr::new(127, 77, 237, 168)
        );
    }

    #[test]
    fn two_names_on_one_slot_take_two_addresses_the_first_keeps_its_own() {
        // Two names on the same slot, found by trying.
        let mut seen: HashMap<u32, String> = HashMap::new();
        let (a, b) = (0..)
            .find_map(|i| {
                let n = format!("h{i}.acme.internal");
                let s = slot_of(&n);
                seen.insert(s, n.clone()).map(|o| (o, n))
            })
            .unwrap();
        let (first, second) = if a < b { (a, b) } else { (b, a) };
        let p = plan([second.as_str(), first.as_str()]);
        assert_eq!(p[&first], address(&first));
        assert_ne!(p[&second], p[&first]);
        assert_eq!(p[&second], address_of((slot_of(&first) + 1) % SLOTS));
    }

    #[test]
    fn the_lists_give_the_extra_hosts_one_line_per_name_addresses_left_out() {
        let l = lists(&[
            ("p1", "Nexus.Acme.Internal", 443),
            ("p1", "nexus.acme.internal", 8443),
            ("p2", "gitlab.acme.internal", 22),
            ("p2", "10.20.0.5", 443),
        ]);
        let lines = extra_hosts(&l);
        assert_eq!(
            lines,
            vec![
                format!("gitlab.acme.internal:{}", address("gitlab.acme.internal")),
                format!("nexus.acme.internal:{}", address("nexus.acme.internal")),
            ]
        );
        let at = listened(&l);
        assert_eq!(at.len(), 3);
        let n = Target::new("nexus.acme.internal", 8443).unwrap();
        assert_eq!(
            at[&n],
            SocketAddr::from((address("nexus.acme.internal"), 8443))
        );
        assert_eq!(
            project_of(&l, &Target::new("gitlab.acme.internal", 22).unwrap()).as_deref(),
            Some("p2")
        );
    }
}
