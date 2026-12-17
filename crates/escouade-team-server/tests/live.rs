//! The opening of a live connection (ESC-897): it is subscribed to its teams before the server answers 101, so that an
//! event published as soon as it is open is heard; a device taken out of a team meanwhile hears nothing of it; a
//! connection refused or whose handshake never ends leaves neither its place nor a subscription behind. What a live
//! connection says and to whom: `server.rs`, `stations.rs`, `isolation.rs`. On SQLite, then on PostgreSQL.

#[macro_use]
mod common;

use std::time::Duration;

use common::*;
use escouade_team_server::db::{Entry, Kind};
use escouade_team_server::live::Event;
use escouade_team_server::util::{random, Id};
use escouade_team_server::PROTOCOL;
use hyper_util::rt::TokioIo;
use reqwest::StatusCode;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tower::ServiceExt as _;

both!(
    an_event_published_as_soon_as_the_connection_opens_is_heard,
    a_device_taken_out_while_its_connection_opens_hears_the_team_no_more,
    a_handshake_that_never_ends_leaves_nothing_subscribed,
    the_teams_not_read_refuse_the_connection,
);

fn id(bytes: &[u8]) -> Id {
    bytes.try_into().unwrap()
}

fn entry(seq: u64) -> Event {
    Event::Team(Entry {
        seq,
        kind: Kind::Message,
        epoch: None,
        device: random::<16>().to_vec(),
        at: 0,
        payload: b"as soon as it opens".to_vec(),
    })
}

/// The race itself: the event goes out in the server the instant the client has its 101, without a request on the way,
/// which would leave the server the time to subscribe.
async fn an_event_published_as_soon_as_the_connection_opens_is_heard(b: Backend) {
    let s = TestServer::start(&b).await;
    // Two teams: the last one subscribed is heard as the first.
    let mut alice = s.new_team().await;
    let first = id(&alice.team);
    let second = id(&s.add_team(&mut alice).await);
    let hub = &s.server.app().hub;
    let mut missed = Vec::new();
    for n in 0..100u64 {
        let mut live = alice.live(&s).await;
        hub.publish(&second, entry(n));
        hub.publish(&first, entry(n));
        let mut heard = Vec::new();
        while heard.len() < 2 {
            match live.next(Duration::from_secs(5)).await {
                Some(LiveEvent::Frame(f)) => {
                    assert_eq!((f.stream.as_str(), f.entry.unwrap().seq), ("team", n));
                    heard.push(id(&f.team));
                }
                _ => break,
            }
        }
        if !(heard.contains(&first) && heard.contains(&second)) {
            missed.push(n);
            if missed.len() == 3 {
                break;
            }
        }
        drop(live);
        // Its place is given back before the next one (four at most per device).
        until("the place is given back", || !hub.is_live(&id(&alice.id))).await;
    }
    assert!(missed.is_empty(), "openings that missed it: {missed:?}");
    s.finish().await;
}

/// Waits for `done`, 10 s at most.
async fn until(what: &str, done: impl Fn() -> bool) {
    let end = tokio::time::Instant::now() + Duration::from_secs(10);
    while !done() {
        assert!(tokio::time::Instant::now() < end, "{what}");
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
}

/// The revocation falls anywhere in the opening: once both are done, the connection hears nothing more of the team.
async fn a_device_taken_out_while_its_connection_opens_hears_the_team_no_more(b: Backend) {
    let s = TestServer::start(&b).await;
    let alice = s.new_team().await;
    let team = id(&alice.team);
    for n in 0..30u64 {
        let bob = s.add_device(&alice).await;
        let (mut live, revoked) = tokio::join!(bob.live(&s), async {
            tokio::time::sleep(Duration::from_micros(n * 100)).await;
            alice.revoke(&bob).await
        });
        assert_eq!(revoked, StatusCode::NO_CONTENT);
        s.server.app().hub.publish(&team, entry(n));
        while let Some(event) = live.next(Duration::from_millis(100)).await {
            match event {
                LiveEvent::Frame(f) => assert_eq!(f.stream, "left", "opening {n}"),
                LiveEvent::Closed(code) => panic!("closed: {code:?}"),
            }
        }
    }
    s.finish().await;
}

/// The request of a live connection, as written on the wire.
fn handshake(device: &Device) -> String {
    format!(
        "GET /v2/live HTTP/1.1\r\nhost: localhost\r\nconnection: upgrade\r\nupgrade: websocket\r\n\
         sec-websocket-version: 13\r\nsec-websocket-key: dGhlIHNhbXBsZSBub25jZQ==\r\n\
         escouade-protocol: {PROTOCOL}\r\nauthorization: Bearer {}\r\n\r\n",
        device.client.token.as_ref().unwrap()
    )
}

/// A client that never reads its 101: the answer stays stuck in a pipe of 16 bytes. The connection is subscribed, holds
/// its place, and gives both back when the server drops it (`transport::listen`, silent for `idle_timeout`).
async fn a_handshake_that_never_ends_leaves_nothing_subscribed(b: Backend) {
    let s = TestServer::start(&b).await;
    let alice = s.new_team().await;
    let (me, team) = (id(&alice.id), id(&alice.team));
    let hub = &s.server.app().hub;
    let (mut client, server) = tokio::io::duplex(16);
    let router = s.server.router();
    let service = hyper::service::service_fn(move |req: hyper::Request<hyper::body::Incoming>| {
        router.clone().oneshot(req.map(axum::body::Body::new))
    });
    let connection = tokio::spawn(async move {
        hyper::server::conn::http1::Builder::new()
            .serve_connection(TokioIo::new(server), service)
            .with_upgrades()
            .await
    });
    client
        .write_all(handshake(&alice).as_bytes())
        .await
        .unwrap();
    // The first bytes of the answer: from there on, subscribed.
    let mut start = [0; 12];
    client.read_exact(&mut start).await.unwrap();
    assert_eq!(&start, b"HTTP/1.1 101");
    assert_eq!((hub.is_live(&me), hub.listeners(&team)), (true, 1));
    // More than the events it may keep waiting: the hub does not wait for it.
    for n in 0..2_000 {
        hub.publish(&team, entry(n));
    }
    connection.abort();
    until("nothing stays subscribed", || {
        !hub.is_live(&me) && hub.listeners(&team) == 0
    })
    .await;
    s.finish().await;
}

/// The base does not answer for the teams: an error in HTTP, not a connection that hears nothing; the place is given
/// back.
async fn the_teams_not_read_refuse_the_connection(b: Backend) {
    // The base is broken by hand, in its file.
    if !matches!(b, Backend::Sqlite) {
        return;
    }
    let mut file = None;
    let s = TestServer::start_with(&b, |c| {
        if let escouade_team_server::config::DatabaseConfig::Sqlite(path) = &c.database {
            file = Some(path.clone());
        }
    })
    .await;
    let alice = s.new_team().await;
    let base = rusqlite::Connection::open(file.unwrap()).unwrap();
    let members: String = base
        .query_row(
            "SELECT sql FROM sqlite_master WHERE type = 'view' AND name = 'members'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    base.execute_batch("DROP VIEW members").unwrap();
    for _ in 0..6 {
        let mut socket = tokio::net::TcpStream::connect(s.addr).await.unwrap();
        socket
            .write_all(handshake(&alice).as_bytes())
            .await
            .unwrap();
        let mut start = [0; 12];
        socket.read_exact(&mut start).await.unwrap();
        assert_eq!(&start, b"HTTP/1.1 500");
        assert!(!s.server.app().hub.is_live(&id(&alice.id)));
    }
    base.execute_batch(&members).unwrap();
    let mut live = alice.live(&s).await;
    alice.message(b"back").await;
    assert_eq!(live.frame().await.stream, "team");
    s.finish().await;
}
