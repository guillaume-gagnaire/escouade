//! The turns of the handshakes under way (SR8G-03): a new handshake always gets a place; past its source's share, the
//! oldest of that source is let go; past the bound of all, the oldest of all; never another source's for its share.

use escouade_gate::turns::{source_of, Turn, Turns};
use std::future::pending;
use std::net::IpAddr;
use std::time::Duration;

fn ip(s: &str) -> Option<IpAddr> {
    Some(s.parse().unwrap())
}

/// Whether `turn` was let go: its hold ends at once with nothing.
async fn let_go(turn: &Turn) -> bool {
    tokio::time::timeout(Duration::from_millis(50), turn.hold(pending::<()>()))
        .await
        .is_ok_and(|held| held.is_none())
}

#[tokio::test]
async fn past_its_share_a_source_lets_go_its_own_oldest_never_another_s() {
    let turns = Turns::new(64, 3);
    let (other, _) = turns.take(ip("192.0.2.9"));
    let mine: Vec<Turn> = (0..3).map(|_| turns.take(ip("192.0.2.1")).0).collect();
    let (newest, gone) = turns.take(ip("192.0.2.1"));
    assert_eq!(gone, 1);
    assert!(let_go(&mine[0]).await);
    assert!(!let_go(&mine[1]).await);
    assert!(!let_go(&mine[2]).await);
    assert!(!let_go(&newest).await);
    assert!(!let_go(&other).await);
    assert_eq!(turns.under_way(), 4);
}

#[tokio::test]
async fn past_the_bound_of_all_the_oldest_of_all_is_let_go_for_the_newest() {
    let turns = Turns::new(4, 2);
    let held: Vec<Turn> = (1..=4)
        .map(|i| turns.take(ip(&format!("198.51.100.{i}"))).0)
        .collect();
    let (newest, gone) = turns.take(ip("203.0.113.7"));
    assert_eq!(gone, 1);
    assert!(let_go(&held[0]).await);
    for t in &held[1..] {
        assert!(!let_go(t).await);
    }
    assert!(!let_go(&newest).await);
    assert_eq!(turns.under_way(), 4);
}

#[tokio::test]
async fn a_handshake_over_frees_its_place_and_lets_none_go() {
    let turns = Turns::new(2, 2);
    let (a, _) = turns.take(ip("192.0.2.1"));
    let (b, _) = turns.take(ip("192.0.2.2"));
    drop(a);
    let (_c, gone) = turns.take(ip("192.0.2.3"));
    assert_eq!(gone, 0);
    assert!(!let_go(&b).await);
}

#[tokio::test]
async fn a_source_not_told_apart_is_bounded_by_the_bound_of_all_alone() {
    let turns = Turns::new(5, 2);
    let held: Vec<Turn> = (0..5).map(|_| turns.take(None).0).collect();
    for t in &held {
        assert!(!let_go(t).await);
    }
    let (_newest, gone) = turns.take(None);
    assert_eq!(gone, 1);
    assert!(let_go(&held[0]).await);
}

#[tokio::test]
async fn a_held_work_ends_as_it_ends_when_its_place_is_not_let_go() {
    let turns = Turns::new(1, 1);
    let (t, _) = turns.take(ip("192.0.2.1"));
    assert_eq!(t.hold(async { 7 }).await, Some(7));
}

#[test]
fn an_ipv6_network_of_64_is_one_source_and_a_mapped_ipv4_its_address() {
    assert_eq!(
        source_of("2001:db8:1:2:aaaa::1".parse().unwrap()),
        source_of("2001:db8:1:2:bbbb::9".parse().unwrap())
    );
    assert_ne!(
        source_of("2001:db8:1:2::1".parse().unwrap()),
        source_of("2001:db8:1:3::1".parse().unwrap())
    );
    assert_eq!(
        source_of("::ffff:192.0.2.1".parse().unwrap()),
        "192.0.2.1".parse::<IpAddr>().unwrap()
    );
    assert_eq!(
        source_of("192.0.2.1".parse().unwrap()),
        "192.0.2.1".parse::<IpAddr>().unwrap()
    );
}

#[tokio::test]
async fn an_ipv6_network_holds_one_share_whatever_the_addresses_it_takes() {
    let turns = Turns::new(64, 2);
    let (a, _) = turns.take(ip("2001:db8::1"));
    let (_b, _) = turns.take(ip("2001:db8::2"));
    let (_c, gone) = turns.take(ip("2001:db8::3"));
    assert_eq!(gone, 1);
    assert!(let_go(&a).await);
}
