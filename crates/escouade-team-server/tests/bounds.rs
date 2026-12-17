//! What the server accepts, bound by bound (TS-18): each bound of `config::Limits` and of the routes has its test here
//! or where it is named below, so that none goes without one. Each on SQLite, then on PostgreSQL when
//! `ESCOUADE_TEST_POSTGRES_URL` is set. Elsewhere:
//! - `max_entry`, a length announced too large, a CBOR string or array announcing more than it holds, the bodies of the
//!   open routes: `server.rs`, `the_sizes_are_bounded`;
//! - `max_file`, `team_quota`: `server.rs`, `files_and_quotas`; `page_entries`: `the_streams_are_numbered…`;
//! - `session_ttl`, a challenge used twice or invented: `server.rs`, `the_signed_challenge_opens_a_short_session`;
//! - `max_live_per_device`: `server.rs`, `the_live_connection_closes_with_the_session`;
//! - the rates by address and by device: `server.rs`, `the_rates_are_limited`;
//! - `claim_lease`: `claims.rs`; `MAX_CLAIMS`: `db/sqlite.rs`; the challenges served and the sessions open:
//!   `auth.rs`; the reserve of the administrators' commits: `reserve.rs`; the pairing's slots (`MAX_PER_TEAM`, `MAX_SLOTS`): `pair.rs`;
//! - the keys a rate remembers (`MAX_KEYS`): `transport/rate.rs`, `a_flood_of_keys…`; the marks of the audit
//!   (`MAX_MARKS`): `audit.rs`.

#[macro_use]
mod common;

use std::time::Duration;

use common::*;
use ed25519_dalek::SigningKey;
use escouade_team_server::api::wire::*;
use escouade_team_server::api::MAX_CARD;
use escouade_team_server::config::Rates;
use escouade_team_server::db::{Creators, Role, REQUEST_SECS};
use escouade_team_server::pair::{MAX_ANSWER, MAX_MESSAGE};
use escouade_team_server::requests::MAX_REQUEST;
use escouade_team_server::server::wire::PolicyWire;
use escouade_team_server::transport::cbor;
use escouade_team_server::util::{now, random};
use reqwest::{Method, StatusCode};

both!(
    the_devices_and_the_projects_of_a_team_are_bounded,
    a_challenge_lasts_its_time_and_says_nothing_of_who_is_known,
    a_page_is_bounded_in_bytes_and_in_entries,
    an_enrolment_token_lasts_at_most_its_bound_and_is_short,
    the_live_connection_takes_small_frames_only,
    the_pairing_relay_bounds_what_it_carries,
    a_revoked_device_does_nothing_more,
    a_device_signs_in_whatever_is_asked_in_its_name,
    the_pairing_relay_is_bounded_by_address,
    every_row_counts_in_the_projects_or_the_quota,
    a_recovery_token_serves_once_and_expires,
    the_revoked_devices_leave_the_bound,
    the_last_administrator_is_not_revoked,
    a_card_is_read_ten_at_once_then_one_every_five_seconds,
    an_address_makes_five_accounts_an_hour,
    an_account_born_with_its_team_counts_by_its_address,
    a_client_does_not_choose_its_address,
    an_office_behind_one_address_enters_once_its_host_raised_the_bounds,
    an_address_makes_ten_requests_an_hour,
    an_account_has_three_requests_waiting,
    a_team_has_fifty_requests_waiting,
    an_account_makes_three_teams_a_day,
    the_card_and_the_requests_are_bounded_and_count_in_the_quota,
    a_code_of_before_is_counted_once,
    the_sweep_takes_the_requests_whose_days_are_over,
    the_sweep_takes_the_accounts_empty_for_thirty_days,
    an_account_that_came_back_between_two_sweeps_has_its_days_again,
    the_server_sweeps_by_itself,
    the_audit_says_each_event_and_no_secret,
);

/// Whatever is asked in a device's name, it signs in: no challenge takes the place of another, nor any place at all
/// until it is signed. A challenge serves once, and for the device it names alone.
async fn a_device_signs_in_whatever_is_asked_in_its_name(b: Backend) {
    let s = TestServer::start(&b).await;
    let alice = s.new_team().await;
    let mut bob = s.add_device(&alice).await;
    let mut carol = s.new_team().await;
    let first = alice.challenge().await.ok().challenge;
    let mut last = Vec::new();
    for _ in 0..3000 {
        last = alice.challenge().await.ok().challenge;
    }
    // Another device does not use it, and spends nothing.
    let (status, _) = bob.session(&first, bob.sign(&first)).await.refused();
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    for challenge in [&first, &last] {
        let signature = alice.sign(challenge);
        let _: TokenResponse = alice.session(challenge, signature.clone()).await.ok();
        // Once.
        let (status, _) = alice.session(challenge, signature).await.refused();
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }
    bob.sign_in().await.expect("its teammate signs in");
    carol.sign_in().await.expect("another team signs in");
    s.finish().await;
}

/// SR2-05: the steps of the pairing relay without a session (a slot's message, its try) have their own rate by address,
/// an IPv6 address counted by its /64; the answer goes only with the token of the try.
async fn the_pairing_relay_is_bounded_by_address(b: Backend) {
    let s = TestServer::start_with(&b, |c| {
        c.trust_proxy = true;
        c.rates.pairing.burst = 3.0;
        c.rates.pairing.per_second = 0.001;
    })
    .await;
    let alice = s.new_team().await;
    let opened: PairOpened = alice
        .client
        .post(
            "/v2/teams/:t/pair",
            &PairOpen {
                message: vec![1; 33],
            },
        )
        .await
        .ok();
    assert_eq!(opened.slot.len(), 5);
    let stranger = |from: &'static str, path: String| {
        let client = s.client();
        async move {
            client
                .request(Method::GET, &path)
                .header("x-forwarded-for", from)
                .send()
                .await
                .unwrap()
                .status()
        }
    };
    // Three looks from one /64, then it waits; changing address within it changes nothing.
    for n in 0..3 {
        let status = stranger("2001:db8:1:2::1", format!("/v2/pair/{:05}", n)).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }
    let status = stranger("2001:db8:1:2:ffff::9", format!("/v2/pair/{}", opened.slot)).await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    // Its try waits too.
    let tried = s
        .client()
        .request(Method::POST, &format!("/v2/pair/{}/try", opened.slot))
        .header("x-forwarded-for", "2001:db8:1:2::7")
        .header("content-type", "application/cbor")
        .body(escouade_team_server::transport::cbor::encode(&PairTry {
            message: vec![2; 33],
            confirm: vec![3; 32],
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(tried.status(), StatusCode::TOO_MANY_REQUESTS);
    // Another address finds the slot (it has the code), tries, and takes the answer with its token only.
    let status = stranger("203.0.113.7", format!("/v2/pair/{}", opened.slot)).await;
    assert_eq!(status, StatusCode::OK);
    let tried: PairTried = s
        .client()
        .post(
            &format!("/v2/pair/{}/try", opened.slot),
            &PairTry {
                message: vec![2; 33],
                confirm: vec![3; 32],
            },
        )
        .await
        .ok();
    assert_eq!(tried.token.len(), 32, "128 bits");
    let (status, _) = s
        .client()
        .post::<_, PairAnswer>(
            &format!("/v2/pair/{}/take", opened.slot),
            &PairTake {
                token: hex::encode(random::<16>()),
            },
        )
        .await
        .refused();
    assert_eq!(status, StatusCode::FORBIDDEN);
    s.finish().await;
}

async fn the_devices_and_the_projects_of_a_team_are_bounded(b: Backend) {
    let s = TestServer::start_with(&b, |c| {
        c.limits.max_devices = 3;
        c.limits.max_projects = 2;
    })
    .await;
    let alice = s.new_team().await;
    let _bob = s.add_device(&alice).await;
    let _carol = s.add_device(&alice).await;
    // A fourth device: its token is made, its enrolment refused.
    let token = alice.enrollment_token().await;
    let (status, p) = Device::enroll(&s, &token).await.err().expect("refused");
    assert_eq!(
        (status, p.error.as_str()),
        (StatusCode::FORBIDDEN, "too_many")
    );
    let devices: Devices = alice.client.get("/v2/teams/:t/devices").await.ok();
    assert_eq!(devices.devices.len(), 3);
    // Two projects, then a third refused.
    alice.append_project(&random::<16>(), b"op").await.ok();
    alice.append_project(&random::<16>(), b"op").await.ok();
    let (status, p) = alice.append_project(&random::<16>(), b"op").await.refused();
    assert_eq!(
        (status, p.error.as_str()),
        (StatusCode::FORBIDDEN, "too_many")
    );
    // An access listing more devices than a team may hold.
    let project = random::<16>();
    let access = AccessWire {
        everyone: false,
        devices: (0..4)
            .map(|_| serde_bytes::ByteBuf::from(random::<16>().to_vec()))
            .collect(),
    };
    let (status, p) = alice
        .client
        .put::<_, AccessWire>(
            &format!("/v2/teams/:t/projects/{}/access", hex::encode(project)),
            &access,
        )
        .await
        .refused();
    assert_eq!(
        (status, p.error.as_str()),
        (StatusCode::BAD_REQUEST, "too_many")
    );
    s.finish().await;
}

async fn a_challenge_lasts_its_time_and_says_nothing_of_who_is_known(b: Backend) {
    let s = TestServer::start_with(&b, |c| c.limits.challenge_ttl = Duration::from_secs(1)).await;
    let alice = s.new_team().await;
    let challenge = alice.challenge().await.ok();
    assert_eq!(challenge.expires_in, 1);
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let signature = alice.sign(&challenge.challenge);
    let (status, _) = alice
        .session(&challenge.challenge, signature)
        .await
        .refused();
    assert_eq!(
        status,
        StatusCode::UNAUTHORIZED,
        "a challenge past its time"
    );
    // A device unknown is refused; a device revoked from a team only is still its account's, and signs in (for its
    // other teams): the session says nothing of the teams (protocol 2).
    let bob = s.add_device(&alice).await;
    assert_eq!(alice.revoke(&bob).await, StatusCode::NO_CONTENT);
    let unknown: Answer<ChallengeResponse> = s
        .client()
        .post(
            "/v2/auth/challenge",
            &ChallengeRequest {
                device: random::<16>().to_vec(),
            },
        )
        .await;
    assert_eq!(unknown.refused().0, StatusCode::UNAUTHORIZED);
    bob.challenge().await.ok();
    // An id of another length.
    let short: Answer<ChallengeResponse> = s
        .client()
        .post(
            "/v2/auth/challenge",
            &ChallengeRequest { device: vec![1; 3] },
        )
        .await;
    assert!(short.refused().0.is_client_error());
    s.finish().await;
}

async fn a_page_is_bounded_in_bytes_and_in_entries(b: Backend) {
    let s = TestServer::start_with(&b, |c| {
        c.limits.page_bytes = 2500;
        c.limits.page_entries = 4;
    })
    .await;
    let alice = s.new_team().await;
    let project = random::<16>();
    for _ in 0..6 {
        alice.append_project(&project, &[7; 1000]).await.ok();
    }
    // 2500 bytes: two entries of 1000, and more to read.
    let page = alice.read_project(&project, 0).await;
    assert_eq!(page.entries.len(), 2);
    assert!(page.more);
    // One entry always goes out, even past the bytes.
    let big = random::<16>();
    let s2 = TestServer::start_with(&b, |c| c.limits.page_bytes = 10).await;
    let carol = s2.new_team().await;
    carol.append_project(&big, &[1; 500]).await.ok();
    carol.append_project(&big, &[1; 500]).await.ok();
    let page = carol.read_project(&big, 0).await;
    assert_eq!((page.entries.len(), page.more), (1, true));
    s2.finish().await;
    // A limit asked above the bound is the bound.
    let s3 = TestServer::start_with(&b, |c| c.limits.page_entries = 3).await;
    let dave = s3.new_team().await;
    for _ in 0..5 {
        dave.message(b"m").await;
    }
    let page: Entries = dave
        .client
        .get("/v2/teams/:t/stream?since=0&limit=1000")
        .await
        .ok();
    assert_eq!(page.entries.len(), 3);
    s3.finish().await;
    s.finish().await;
}

async fn an_enrolment_token_lasts_at_most_its_bound_and_is_short(b: Backend) {
    let s = TestServer::start_with(&b, |c| {
        c.limits.enrollment_ttl_max = Duration::from_secs(100)
    })
    .await;
    let alice = s.new_team().await;
    let r: TokenResponse = alice
        .client
        .post(
            "/v2/teams/:t/devices/enrollments",
            &EnrollmentRequest {
                expires_in: Some(1_000_000_000),
                token_hash: None,
                ..Default::default()
            },
        )
        .await
        .ok();
    assert_eq!(r.expires_in, 100);
    // A hash that is not a SHA-256.
    let (status, p) = alice
        .client
        .post::<_, Registered>(
            "/v2/teams/:t/devices/enrollments",
            &EnrollmentRequest {
                expires_in: None,
                token_hash: Some(vec![1; 31]),
                ..Default::default()
            },
        )
        .await
        .refused();
    assert_eq!(
        (status, p.error.as_str()),
        (StatusCode::BAD_REQUEST, "bad_hash")
    );
    // A token of more than 128 characters is not looked for.
    let long = "x".repeat(129);
    let (status, _) = Device::enroll(&s, &long).await.err().expect("refused");
    assert!(status.is_client_error());
    // Nor is a key that is not Ed25519.
    let (status, p) = s
        .client()
        .post::<_, EnrollResponse>(
            "/v2/enroll",
            &EnrollRequest {
                token: r.token.clone(),
                public_key: vec![1; 31],
            },
        )
        .await
        .refused();
    assert_eq!(
        (status, p.error.as_str()),
        (StatusCode::BAD_REQUEST, "bad_key")
    );
    // The token still serves, once.
    Device::enroll(&s, &r.token).await.expect("enrolled");
    s.finish().await;
}

async fn the_live_connection_takes_small_frames_only(b: Backend) {
    use futures_util::SinkExt as _;
    use tokio_tungstenite::tungstenite::Message;
    let s = TestServer::start(&b).await;
    let alice = s.new_team().await;
    let mut live = alice.live(&s).await;
    // A small message is ignored; one of 20 KiB closes the connection.
    live.socket
        .send(Message::Binary(vec![1; 100].into()))
        .await
        .unwrap();
    let _ = live
        .socket
        .send(Message::Binary(vec![1; 20 << 10].into()))
        .await;
    match live.next(Duration::from_secs(5)).await {
        Some(LiveEvent::Closed(_)) => {}
        Some(LiveEvent::Frame(_)) => panic!("a frame after a message too large"),
        None => panic!("the connection stays open after a message too large"),
    }
    // The server stands.
    assert_eq!(
        s.client().status(Method::GET, "/healthz", None).await.0,
        StatusCode::OK
    );
    s.finish().await;
}

async fn the_pairing_relay_bounds_what_it_carries(b: Backend) {
    let s = TestServer::start(&b).await;
    let alice = s.new_team().await;
    let (status, _) = alice
        .client
        .post::<_, PairOpened>(
            "/v2/teams/:t/pair",
            &PairOpen {
                message: vec![1; MAX_MESSAGE + 1],
            },
        )
        .await
        .refused();
    assert!(status.is_client_error());
    let opened: PairOpened = alice
        .client
        .post(
            "/v2/teams/:t/pair",
            &PairOpen {
                message: vec![1; MAX_MESSAGE],
            },
        )
        .await
        .ok();
    let slot = opened.slot;
    // The new device's try: no session, and bounded.
    let big = s
        .client()
        .request(Method::POST, &format!("/v2/pair/{slot}/try"))
        .header("content-type", "application/cbor")
        .body(escouade_team_server::transport::cbor::encode(&PairTry {
            message: vec![2; MAX_MESSAGE + 1],
            confirm: vec![3; 32],
        }))
        .send()
        .await
        .unwrap();
    assert!(big.status().is_client_error());
    let big = s
        .client()
        .request(Method::POST, &format!("/v2/pair/{slot}/try"))
        .header("content-type", "application/cbor")
        .body(escouade_team_server::transport::cbor::encode(&PairTry {
            message: vec![2; 32],
            confirm: vec![3; MAX_MESSAGE + 1],
        }))
        .send()
        .await
        .unwrap();
    assert!(big.status().is_client_error());
    // A refused try does not spend the slot's one try.
    let tried = s
        .client()
        .request(Method::POST, &format!("/v2/pair/{slot}/try"))
        .header("content-type", "application/cbor")
        .body(escouade_team_server::transport::cbor::encode(&PairTry {
            message: vec![2; 32],
            confirm: vec![3; 32],
        }))
        .send()
        .await
        .unwrap();
    assert!(tried.status().is_success(), "{}", tried.status());
    let (status, _) = alice
        .client
        .post::<_, ()>(
            &format!("/v2/teams/:t/pair/{slot}/answer"),
            &PairAnswer {
                sealed: vec![4; MAX_ANSWER + 1],
            },
        )
        .await
        .refused();
    assert!(status.is_client_error());
    s.finish().await;
}

async fn a_revoked_device_does_nothing_more(b: Backend) {
    let s = TestServer::start(&b).await;
    let alice = s.new_team().await;
    let bob = s.add_device(&alice).await;
    let project = random::<16>();
    alice.append_project(&project, b"op").await.ok();
    assert_eq!(alice.revoke(&bob).await, StatusCode::NO_CONTENT);
    // With the session it had: nothing, on any route.
    let routes: Vec<(Method, String)> = vec![
        (Method::GET, "/v2/teams/:t/devices".into()),
        (Method::GET, "/v2/teams/:t/stream?since=0".into()),
        (Method::POST, "/v2/teams/:t/stream".into()),
        (
            Method::GET,
            format!(
                "/v2/teams/:t/projects/{}/stream?since=0",
                hex::encode(project)
            ),
        ),
        (
            Method::POST,
            format!("/v2/teams/:t/projects/{}/stream", hex::encode(project)),
        ),
        (
            Method::POST,
            format!(
                "/v2/teams/:t/projects/{}/claims/{}",
                hex::encode(project),
                hex::encode(random::<16>())
            ),
        ),
        (
            Method::POST,
            format!("/v2/teams/:t/projects/{}/keys", hex::encode(project)),
        ),
        (Method::GET, "/v2/teams/:t/files/usage".into()),
        (Method::POST, "/v2/teams/:t/devices/enrollments".into()),
        (Method::POST, "/v2/teams/:t/pair".into()),
        (
            Method::POST,
            format!("/v2/teams/:t/devices/{}/revoke", alice.id_hex()),
        ),
    ];
    for (method, path) in &routes {
        let (status, _) = bob
            .client
            .status(method.clone(), path, Some(vec![0xa0]))
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method} {path}");
    }
    // A new session (its device stays its account's, for its other teams): the team's routes still answer 404, and
    // the team is no longer among its own.
    let mut again = Device {
        key: bob.key.clone(),
        id: bob.id.clone(),
        team: Vec::new(),
        account: bob.account.clone(),
        client: s.client(),
    };
    again.sign_in().await.unwrap();
    again.set_team(&bob.team);
    for (method, path) in &routes {
        let (status, _) = again
            .client
            .status(method.clone(), path, Some(vec![0xa0]))
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method} {path}");
    }
    let me: Me = again.client.get("/v2/me").await.ok();
    assert!(me.teams.is_empty(), "{me:?}");
    s.finish().await;
}

/// The HTTP head: 64 KiB at most, read within 15 s (`transport/listen.rs`). Once, the transport does not depend on the
/// base.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_head_of_a_request_is_bounded_in_size_and_in_time() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let s = TestServer::start(&Backend::Sqlite).await;
    // 70 KiB of headers: refused, or the connection closed.
    let mut tcp = tokio::net::TcpStream::connect(s.addr).await.unwrap();
    let mut head = String::from("GET /healthz HTTP/1.1\r\nHost: x\r\n");
    for i in 0..700 {
        head.push_str(&format!("x-filler-{i}: {}\r\n", "a".repeat(90)));
    }
    head.push_str("\r\n");
    let _ = tcp.write_all(head.as_bytes()).await;
    let mut buf = vec![0u8; 512];
    let n = tokio::time::timeout(Duration::from_secs(10), tcp.read(&mut buf))
        .await
        .expect("an answer or a close")
        .unwrap_or(0);
    let line = String::from_utf8_lossy(&buf[..n])
        .lines()
        .next()
        .unwrap_or_default()
        .to_string();
    assert!(
        n == 0 || line.contains("431") || line.contains("400"),
        "{line}"
    );
    // A head that never ends: the connection is closed after 15 s.
    let mut tcp = tokio::net::TcpStream::connect(s.addr).await.unwrap();
    tcp.write_all(b"GET /healthz HTTP/1.1\r\nHost: x\r\n")
        .await
        .unwrap();
    let started = std::time::Instant::now();
    let n = tokio::time::timeout(Duration::from_secs(25), tcp.read(&mut buf))
        .await
        .expect("closed within 25 s")
        .unwrap_or(0);
    let line = String::from_utf8_lossy(&buf[..n])
        .lines()
        .next()
        .unwrap_or_default()
        .to_string();
    assert!(n == 0 || line.contains("408"), "{line}");
    assert!(
        started.elapsed() >= Duration::from_secs(14),
        "closed after {:?}",
        started.elapsed()
    );
    s.finish().await;
}

/// Reads until the server answers or closes: the status line of its answer, or None when it closed without one. Waits
/// `within` at most.
async fn answer_or_close(tcp: &mut tokio::net::TcpStream, within: Duration) -> Option<String> {
    use tokio::io::AsyncReadExt;
    let mut buf = vec![0u8; 512];
    let n = tokio::time::timeout(within, tcp.read(&mut buf))
        .await
        .expect("an answer or a close in time")
        .unwrap_or(0);
    (n > 0).then(|| {
        String::from_utf8_lossy(&buf[..n])
            .lines()
            .next()
            .unwrap_or_default()
            .to_string()
    })
}

/// SR2-07: a body that trickles in is cut at its time (`body_timeout`, plus its length at `body_min_rate`), on a route
/// without a session; the connection closes.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_trickled_body_is_cut_at_its_time() {
    use tokio::io::AsyncWriteExt;
    let s = TestServer::start_with(&Backend::Sqlite, |c| {
        c.limits.body_timeout = Duration::from_secs(2);
        c.limits.body_min_rate = 1 << 30;
    })
    .await;
    let mut tcp = tokio::net::TcpStream::connect(s.addr).await.unwrap();
    tcp.write_all(
        b"POST /v2/enroll HTTP/1.1\r\nHost: x\r\nEscouade-Protocol: 2\r\nContent-Type: application/cbor\r\nContent-Length: 60000\r\n\r\n",
    )
    .await
    .unwrap();
    let started = std::time::Instant::now();
    let trickle = tokio::spawn(async move {
        for _ in 0..40 {
            if tcp.write_all(b"\0").await.is_err() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
        tcp
    });
    let mut tcp = trickle.await.unwrap();
    let line = answer_or_close(&mut tcp, Duration::from_secs(5)).await;
    let elapsed = started.elapsed();
    assert!(
        line.as_deref().is_none_or(|l| l.contains("408")),
        "{line:?}"
    );
    assert!(elapsed < Duration::from_secs(12), "cut after {elapsed:?}");
    // Not refused before its body was read (a 426 for a header the handshake does not know): where the refusal's reset
    // hides its answer (Windows), only the time tells.
    assert!(
        elapsed >= Duration::from_millis(1500),
        "cut after {elapsed:?}, before its time"
    );
    s.finish().await;
}

/// SR2-07: a connection where nothing passes is closed at its idle time, after an answer as before a first request.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_silent_connection_is_closed_at_its_idle_time() {
    use tokio::io::AsyncWriteExt;
    let s = TestServer::start_with(&Backend::Sqlite, |c| {
        c.limits.idle_timeout = Duration::from_secs(2)
    })
    .await;
    let mut tcp = tokio::net::TcpStream::connect(s.addr).await.unwrap();
    tcp.write_all(b"GET /healthz HTTP/1.1\r\nHost: x\r\n\r\n")
        .await
        .unwrap();
    let line = answer_or_close(&mut tcp, Duration::from_secs(5)).await;
    assert!(
        line.as_deref().is_some_and(|l| l.contains("200")),
        "{line:?}"
    );
    // Kept alive, then silent: closed within its idle time, well before the 15 s of a head.
    let started = std::time::Instant::now();
    assert_eq!(
        answer_or_close(&mut tcp, Duration::from_secs(10)).await,
        None
    );
    let elapsed = started.elapsed();
    assert!(
        elapsed >= Duration::from_millis(1500) && elapsed < Duration::from_secs(6),
        "closed after {elapsed:?}"
    );
    s.finish().await;
}

/// SR2-07: so many connections open from one address, and in all; past it, a new one is closed at once, and counted.
/// One that ends gives its place back. Behind a trusted proxy, only the bound in all holds.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_connections_are_bounded_by_address_and_in_all() {
    use std::sync::atomic::Ordering;
    use tokio::io::AsyncWriteExt;
    let open = |addr| async move { tokio::net::TcpStream::connect(addr).await.unwrap() };
    let healthy = |mut tcp: tokio::net::TcpStream| async move {
        tcp.write_all(b"GET /healthz HTTP/1.1\r\nHost: x\r\n\r\n")
            .await
            .unwrap();
        answer_or_close(&mut tcp, Duration::from_secs(5)).await
    };
    // By address.
    let s = TestServer::start_with(&Backend::Sqlite, |c| {
        c.limits.max_connections_per_address = 3
    })
    .await;
    let mut held = Vec::new();
    for _ in 0..3 {
        held.push(open(s.addr).await);
    }
    let mut fourth = open(s.addr).await;
    assert_eq!(
        answer_or_close(&mut fourth, Duration::from_secs(5)).await,
        None
    );
    assert_eq!(
        s.server
            .app()
            .metrics
            .connections_refused
            .load(Ordering::Relaxed),
        1
    );
    // One ends: its place serves again.
    drop(held.pop());
    tokio::time::sleep(Duration::from_millis(300)).await;
    let line = healthy(open(s.addr).await).await;
    assert!(
        line.as_deref().is_some_and(|l| l.contains("200")),
        "{line:?}"
    );
    s.finish().await;

    // In all, behind a proxy: the bound by address does not hold, the one in all does.
    let s = TestServer::start_with(&Backend::Sqlite, |c| {
        c.trust_proxy = true;
        c.limits.max_connections_per_address = 1;
        c.limits.max_connections = 3;
    })
    .await;
    let mut held = Vec::new();
    for _ in 0..2 {
        held.push(open(s.addr).await);
    }
    let line = healthy(open(s.addr).await).await;
    assert!(
        line.as_deref().is_some_and(|l| l.contains("200")),
        "{line:?}"
    );
    tokio::time::sleep(Duration::from_millis(300)).await;
    held.push(open(s.addr).await);
    let mut over = open(s.addr).await;
    assert_eq!(
        answer_or_close(&mut over, Duration::from_secs(5)).await,
        None
    );
    s.finish().await;
}

fn project_path(p: &[u8; 16], rest: &str) -> String {
    format!("/v2/teams/:t/projects/{}{rest}", hex::encode(p))
}

async fn take_claim(d: &Device, p: &[u8; 16]) -> Answer<ClaimAnswer> {
    d.client
        .post(
            &project_path(p, &format!("/claims/{}", hex::encode(random::<16>()))),
            &ClaimRequest { expected: None },
        )
        .await
}

async fn next_key(d: &Device, p: &[u8; 16]) -> Answer<KeyNumber> {
    d.client.post(&project_path(p, "/keys"), &()).await
}

/// Puts a project's access: the status, and the refusal's code.
async fn put_access(d: &Device, p: &[u8; 16], access: &AccessWire) -> (StatusCode, String) {
    let r = d
        .client
        .request(Method::PUT, &project_path(p, "/access"))
        .header("content-type", "application/cbor")
        .body(escouade_team_server::transport::cbor::encode(access))
        .send()
        .await
        .unwrap();
    let status = r.status();
    let body = r.bytes().await.unwrap();
    let code = ciborium::from_reader::<Problem, _>(body.as_ref())
        .map(|p| p.error)
        .unwrap_or_default();
    (status, code)
}

async fn used(d: &Device) -> u64 {
    let usage: Usage = d.client.get("/v2/teams/:t/files/usage").await.ok();
    usage.used
}

/// SR2-04: every write that makes a row makes its project known, counted in the team's projects (an unknown project
/// is refused beyond them, whatever the write), and the rows with no payload count in the team's quota; an access list
/// names each device once.
async fn every_row_counts_in_the_projects_or_the_quota(b: Backend) {
    let s = TestServer::start_with(&b, |c| c.limits.max_projects = 3).await;
    let alice = s.new_team().await;
    let bob = s.add_device(&alice).await;
    // A device listed twice.
    let twice = AccessWire {
        everyone: false,
        devices: vec![
            serde_bytes::ByteBuf::from(bob.id.clone()),
            serde_bytes::ByteBuf::from(bob.id.clone()),
        ],
    };
    assert_eq!(
        put_access(&alice, &random::<16>(), &twice).await,
        (StatusCode::BAD_REQUEST, "duplicate_device".into())
    );
    // A number, a claim, an access: three projects the server did not know, each counted.
    let before = used(&alice).await;
    next_key(&alice, &random::<16>()).await.ok();
    take_claim(&alice, &random::<16>()).await.ok();
    let once = AccessWire {
        everyone: false,
        devices: vec![serde_bytes::ByteBuf::from(bob.id.clone())],
    };
    assert_eq!(
        put_access(&alice, &random::<16>(), &once).await.0,
        StatusCode::NO_CONTENT
    );
    // The claim's row and the access list's bytes are in the team's usage.
    assert!(used(&alice).await >= before + 128 + 16);
    // A fourth project is refused, whatever its first write.
    let fourth = random::<16>();
    let too_many = |(status, p): (StatusCode, Problem)| {
        assert_eq!(
            (status, p.error.as_str()),
            (StatusCode::FORBIDDEN, "too_many")
        )
    };
    too_many(next_key(&alice, &fourth).await.refused());
    too_many(take_claim(&alice, &fourth).await.refused());
    too_many(alice.append_project(&fourth, b"op").await.refused());
    assert_eq!(
        put_access(&alice, &fourth, &once).await,
        (StatusCode::FORBIDDEN, "too_many".into())
    );
    s.finish().await;

    // The claims fill the quota like any byte: beyond it, refused.
    let s = TestServer::start_with(&b, |c| c.limits.team_quota = 300).await;
    let alice = s.new_team().await;
    let project = random::<16>();
    take_claim(&alice, &project).await.ok();
    take_claim(&alice, &project).await.ok();
    let (status, p) = take_claim(&alice, &project).await.refused();
    assert_eq!(
        (status, p.error.as_str()),
        (StatusCode::INSUFFICIENT_STORAGE, "quota")
    );
    s.finish().await;
}

/// SR2-11, the token of `init` gone (ESC-859): the token of `recovery-token` serves once, and lasts its bound: past it,
/// it enrols no one.
async fn a_recovery_token_serves_once_and_expires(b: Backend) {
    use escouade_team_server::db::{Enrollee, Quotas, StoreError};
    use escouade_team_server::util::{now, token_hash};
    let s = TestServer::start(&b).await;
    let alice = s.new_team().await;
    let team: [u8; 16] = alice.team.clone().try_into().unwrap();
    let ttl = s.server.app().limits.enrollment_ttl_max.as_secs() as i64;
    // Once.
    let token = s.server.new_recovery_token(team).await.unwrap();
    Device::enroll(&s, &token).await.expect("it serves");
    let (status, p) = Device::enroll(&s, &token).await.err().expect("refused");
    assert_eq!(
        (status, p.error.as_str()),
        (StatusCode::CONFLICT, "token_used")
    );
    // Unused, past its bound: refused, as unknown.
    let token = s.server.new_recovery_token(team).await.unwrap();
    let quotas = Quotas {
        team_bytes: 1 << 20,
        commit_bytes: 1 << 20,
        devices: 10,
        projects: 10,
    };
    let late = s
        .server
        .app()
        .store
        .enroll(
            token_hash(&token),
            Enrollee::New(random()),
            now() + ttl + 1,
            quotas,
        )
        .await;
    assert!(matches!(late, Err(StoreError::BadToken)), "{late:?}");
    let (status, p) = Device::enroll(&s, &token).await.err().expect("refused");
    assert_eq!(
        (status, p.error.as_str()),
        (StatusCode::UNAUTHORIZED, "bad_token")
    );
    // A team the base does not hold has no recovery token.
    assert!(s.server.new_recovery_token(random()).await.is_err());
    s.finish().await;
}

/// SR2-12: the revoked devices are kept (the history of the team) and leave the bound of its devices: a team that
/// renews its devices enrols new ones.
async fn the_revoked_devices_leave_the_bound(b: Backend) {
    let s = TestServer::start_with(&b, |c| c.limits.max_devices = 2).await;
    let alice = s.new_team().await;
    let bob = s.add_device(&alice).await;
    let token = alice.enrollment_token().await;
    assert_eq!(
        Device::enroll(&s, &token).await.err().expect("refused").0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(alice.revoke(&bob).await, StatusCode::NO_CONTENT);
    let carol = s.add_device(&alice).await;
    let devices: Devices = alice.client.get("/v2/teams/:t/devices").await.ok();
    assert_eq!(devices.devices.len(), 3);
    assert!(devices.devices.iter().any(|d| d.id == bob.id && d.revoked));
    assert!(devices
        .devices
        .iter()
        .any(|d| d.id == carol.id && !d.revoked));
    s.finish().await;
}

async fn set_role(
    admin: &Device,
    device: &Device,
    role: escouade_team_server::db::Role,
) -> StatusCode {
    admin
        .client
        .request(
            Method::POST,
            &format!("/v2/teams/:t/devices/{}/role", device.id_hex()),
        )
        .header("content-type", "application/cbor")
        .body(escouade_team_server::transport::cbor::encode(
            &RoleRequest { role },
        ))
        .send()
        .await
        .unwrap()
        .status()
}

/// SR2-13: the team's last administrator on the server is not revoked, by itself or another administrator, and is
/// told why; once another is named, it is.
async fn the_last_administrator_is_not_revoked(b: Backend) {
    use escouade_team_server::db::Role;
    let s = TestServer::start(&b).await;
    let alice = s.new_team().await;
    let bob = s.add_device(&alice).await;
    let (status, body) = alice
        .client
        .status(
            Method::POST,
            &format!("/v2/teams/:t/devices/{}/revoke", alice.id_hex()),
            None,
        )
        .await;
    let p: Problem = ciborium::from_reader(body.as_slice()).unwrap();
    assert_eq!(
        (status, p.error.as_str()),
        (StatusCode::CONFLICT, "last_admin")
    );
    assert!(p.message.contains("one administrator"), "{}", p.message);
    // Bob named administrator: Alice goes, then Bob is the last and stays.
    assert_eq!(
        set_role(&alice, &bob, Role::Admin).await,
        StatusCode::NO_CONTENT
    );
    assert_eq!(bob.revoke(&alice).await, StatusCode::NO_CONTENT);
    assert_eq!(bob.revoke(&bob).await, StatusCode::CONFLICT);
    let devices: Devices = bob.client.get("/v2/teams/:t/devices").await.ok();
    assert!(devices
        .devices
        .iter()
        .any(|d| d.id == bob.id && !d.revoked && d.role == Role::Admin));
    s.finish().await;
}

// === The server open to the Internet (MT-9, `docs/TEAM-MULTI.md` §9) ===
//
// Each bound holds at its published value (`Rates::default()`, `Limits::default()`), says when to try again
// (`Retry-After`), then lets through once its window is over: the window's clock is moved on, no test waits an hour.

/// An address each test calls from, as a declared proxy says it.
const HERE: &str = "203.0.113.7";
const ELSEWHERE: &str = "203.0.113.8";

/// The published counts of §9 behind a declared proxy, the pace of the requests aside (a new account counts in the
/// pace of the cards too).
fn published(c: &mut escouade_team_server::config::Config) {
    let published = Rates::default();
    c.trust_proxy = true;
    c.rates.accounts = published.accounts;
    c.rates.requests = published.requests;
    c.rates.teams = published.teams;
}

/// What a bound answers: its status, its code, its `Retry-After`.
#[derive(Debug)]
struct Said {
    status: StatusCode,
    error: String,
    retry: Option<u64>,
}

impl Said {
    /// Refused by the bound `error`, to try again within `(least, most)` seconds.
    #[track_caller]
    fn bound(&self, error: &str, (least, most): (u64, u64)) {
        assert_eq!(
            (self.status, self.error.as_str()),
            (StatusCode::TOO_MANY_REQUESTS, error),
            "{self:?}"
        );
        let retry = self.retry.expect("a Retry-After");
        assert!((least..=most).contains(&retry), "{self:?}");
    }

    #[track_caller]
    fn passed(&self) {
        assert!(self.status.is_success(), "{self:?}");
    }
}

/// One call from `address` (the word of the proxy).
async fn from<B: serde::Serialize>(
    client: &Client,
    address: &str,
    method: Method,
    path: &str,
    body: Option<&B>,
) -> (Said, Vec<u8>) {
    let mut r = client
        .request(method, path)
        .header("x-forwarded-for", address);
    if let Some(b) = body {
        r = r
            .header("content-type", "application/cbor")
            .body(cbor::encode(b));
    }
    let r = r.send().await.unwrap();
    let status = r.status();
    let retry = r
        .headers()
        .get("retry-after")
        .map(|v| v.to_str().unwrap().parse().unwrap());
    let bytes = r.bytes().await.unwrap().to_vec();
    let error = ciborium::from_reader::<Problem, _>(&bytes[..])
        .map(|p| p.error)
        .unwrap_or_default();
    let said = Said {
        status,
        error,
        retry,
    };
    (said, bytes)
}

async fn set_code(admin: &Device, lookup: [u8; 16], card: &[u8]) -> Answer<CodeKept> {
    let body = CodePut {
        lookup: lookup.to_vec(),
        card: card.to_vec(),
        expires: None,
        role: Role::Member,
    };
    admin.client.put("/v2/teams/:t/code", &body).await
}

/// A team with a code in force: its administrator, the code's lookup.
async fn team_with_code(s: &TestServer) -> (Device, [u8; 16]) {
    let admin = s.new_team().await;
    let lookup = random();
    set_code(&admin, lookup, b"a sealed card").await.ok();
    (admin, lookup)
}

async fn account_from(s: &TestServer, address: &str, lookup: [u8; 16]) -> Said {
    let key = SigningKey::from_bytes(&random::<32>());
    let ask = AccountAsk {
        public_key: key.verifying_key().to_bytes().to_vec(),
        lookup: lookup.to_vec(),
    };
    let path = "/v2/accounts";
    from(&s.client(), address, Method::POST, path, Some(&ask))
        .await
        .0
}

fn request(lookup: [u8; 16]) -> RequestPost {
    RequestPost {
        id: random::<16>().to_vec(),
        lookup: lookup.to_vec(),
        gen: 1,
        key_package: b"a KeyPackage".to_vec(),
        intro: b"a sealed presentation".to_vec(),
        mac: vec![7; 32],
    }
}

async fn ask_from(d: &Device, address: &str, team: &Device, r: &RequestPost) -> Said {
    let path = format!("/v2/teams/{}/requests", team.team_hex());
    from(&d.client, address, Method::POST, &path, Some(r))
        .await
        .0
}

async fn ask(d: &Device, team: &Device, r: &RequestPost) -> Said {
    ask_from(d, HERE, team, r).await
}

async fn cancel(d: &Device, team: &Device, r: &RequestPost) {
    let (team, id) = (team.team_hex(), hex::encode(&r.id));
    let path = format!("/v2/teams/{team}/requests/{id}");
    let (status, _) = d.client.status(Method::DELETE, &path, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
}

async fn refuse(admin: &Device, r: &RequestPost, how: RequestRefuse) {
    let path = format!("/v2/teams/:t/requests/{}/refuse", hex::encode(&r.id));
    let (said, _) = from(&admin.client, HERE, Method::POST, &path, Some(&how)).await;
    assert_eq!(said.status, StatusCode::NO_CONTENT);
}

async fn waiting(admin: &Device) -> usize {
    let seen: WaitingRequests = admin.client.get("/v2/teams/:t/requests").await.ok();
    seen.requests.len()
}

fn id(bytes: &[u8]) -> [u8; 16] {
    bytes.try_into().unwrap()
}

const HOUR: Duration = Duration::from_secs(3600);
const DAY_SECS: i64 = 24 * 3600;
/// What is left to wait of a request just made, a slow test allowed for.
const A_WEEK: (u64, u64) = (REQUEST_SECS as u64 - 120, REQUEST_SECS as u64);
const AN_HOUR: (u64, u64) = (3480, 3600);

/// Reading a card: ten at once, then one every five seconds, by address.
async fn a_card_is_read_ten_at_once_then_one_every_five_seconds(b: Backend) {
    let s = TestServer::start_with(&b, |c| {
        published(c);
        c.rates.pairing = Rates::default().pairing;
    })
    .await;
    // One more every five seconds: a slow machine must not earn one while the ten are read.
    s.server.app().pair_rate.hold();
    let (_, lookup) = team_with_code(&s).await;
    let read = |address: &'static str, lookup: [u8; 16]| {
        let client = s.client();
        async move {
            let path = format!("/v2/codes/{}", hex::encode(lookup));
            from::<()>(&client, address, Method::GET, &path, None)
                .await
                .0
        }
    };
    // A guess counts as a reading does.
    for _ in 0..9 {
        let guess = read(HERE, random()).await;
        assert_eq!(guess.status, StatusCode::NOT_FOUND);
    }
    read(HERE, lookup).await.passed();
    read(HERE, lookup).await.bound("rate_limited", (1, 5));
    read(ELSEWHERE, lookup).await.passed();
    // Five seconds: one more, and one only.
    s.server.app().pair_rate.pass(Duration::from_secs(5));
    read(HERE, lookup).await.passed();
    read(HERE, lookup).await.bound("rate_limited", (1, 5));
    s.finish().await;
}

/// The accounts made without an invitation: five an hour by address, an IPv6 address by its /64.
async fn an_address_makes_five_accounts_an_hour(b: Backend) {
    let s = TestServer::start_with(&b, published).await;
    let (_, lookup) = team_with_code(&s).await;
    let before = s.server.app().store.counts().await.unwrap().accounts;
    // A creation refused (a code of no team) made no account: it does not count.
    for _ in 0..8 {
        let no = account_from(&s, HERE, random()).await;
        assert_eq!(no.status, StatusCode::NOT_FOUND);
    }
    for _ in 0..5 {
        account_from(&s, HERE, lookup).await.passed();
    }
    let sixth = account_from(&s, HERE, lookup).await;
    sixth.bound("accounts_rate", AN_HOUR);
    let accounts = s.server.app().store.counts().await.unwrap().accounts;
    assert_eq!(accounts, before + 5, "the sixth made nothing");
    account_from(&s, ELSEWHERE, lookup).await.passed();
    // One /64 is one subscriber, whatever address it takes within.
    for n in 0..5 {
        let address = format!("2001:db8:1:2:{n}::1");
        account_from(&s, &address, lookup).await.passed();
    }
    let sixth = account_from(&s, "2001:db8:1:2:ffff::9", lookup).await;
    sixth.bound("accounts_rate", AN_HOUR);
    account_from(&s, "2001:db8:1:3::1", lookup).await.passed();
    // Most of the hour: refused still, and the wait is what is left of it; then free.
    let rate = &s.server.app().account_rate;
    rate.pass(HOUR - Duration::from_secs(600));
    let early = account_from(&s, HERE, lookup).await;
    early.bound("accounts_rate", (480, 600));
    rate.pass(Duration::from_secs(600));
    account_from(&s, HERE, lookup).await.passed();
    s.finish().await;
}

/// On a server open to every account, an account born with its team (`POST /v2/teams` without a session) is one of the
/// five of its address, and that team the first of its own day.
async fn an_account_born_with_its_team_counts_by_its_address(b: Backend) {
    let s = TestServer::start_with(&b, published).await;
    let owner = s.claim_owner().await;
    let mut policy: PolicyWire = owner.client.get("/v2/server/policy").await.ok();
    policy.creators = Creators::Anyone;
    policy.teams_per_account = 10;
    let _: PolicyWire = owner.client.put("/v2/server/policy", &policy).await.ok();
    let born = || {
        let key = SigningKey::from_bytes(&random::<32>());
        let client = s.client();
        async move {
            let body = CreateTeamRequest {
                public_key: Some(key.verifying_key().to_bytes().to_vec()),
            };
            let path = "/v2/teams";
            let (said, made) = from(&client, HERE, Method::POST, path, Some(&body)).await;
            (said, made, key)
        }
    };
    let (said, made, key) = born().await;
    said.passed();
    let made: EnrollResponse = ciborium::from_reader(&made[..]).unwrap();
    let mut first = Device {
        key,
        id: made.device,
        team: made.team,
        account: made.account,
        client: s.client(),
    };
    for _ in 0..4 {
        born().await.0.passed();
    }
    born().await.0.bound("accounts_rate", AN_HOUR);
    first.sign_in().await.unwrap();
    let body = CreateTeamRequest::default();
    let again = || from(&first.client, HERE, Method::POST, "/v2/teams", Some(&body));
    again().await.0.passed();
    again().await.0.passed();
    again().await.0.bound("teams_rate", (86_280, 86_400));
    s.server.app().account_rate.pass(HOUR);
    born().await.0.passed();
    s.finish().await;
}

/// Without a declared proxy, the address a client writes itself changes nothing: the connection's counts. Behind one,
/// the last address, which the proxy wrote, whatever the client wrote before it.
async fn a_client_does_not_choose_its_address(b: Backend) {
    for declared in [false, true] {
        let s = TestServer::start_with(&b, |c| {
            published(c);
            c.trust_proxy = declared;
        })
        .await;
        let (_, lookup) = team_with_code(&s).await;
        let written = |n: usize| match declared {
            true => format!("198.51.100.{n}, {HERE}"),
            false => format!("198.51.100.{n}"),
        };
        for n in 0..5 {
            account_from(&s, &written(n), lookup).await.passed();
        }
        let sixth = account_from(&s, &written(99), lookup).await;
        sixth.bound("accounts_rate", AN_HOUR);
        s.finish().await;
    }
}

/// An office behind one address: its host raises the two bounds of an address (`--accounts-per-hour`,
/// `--requests-per-hour`), and more people than the published bounds enter the same morning.
async fn an_office_behind_one_address_enters_once_its_host_raised_the_bounds(b: Backend) {
    let s = TestServer::start_with(&b, |c| {
        published(c);
        c.rates.accounts.count = 30;
        c.rates.requests.count = 30;
    })
    .await;
    let (admin, lookup) = team_with_code(&s).await;
    for _ in 0..12 {
        account_from(&s, HERE, lookup).await.passed();
        let d = s.new_account().await;
        ask(&d, &admin, &request(lookup)).await.passed();
    }
    assert_eq!(waiting(&admin).await, 12);
    s.finish().await;
}

/// The requests to enter: ten an hour by address, whatever account asks.
async fn an_address_makes_ten_requests_an_hour(b: Backend) {
    let s = TestServer::start_with(&b, published).await;
    let (admin, lookup) = team_with_code(&s).await;
    let one = s.new_account().await;
    // A request refused (a code of no team) is not counted.
    for _ in 0..12 {
        let no = ask(&one, &admin, &request(random())).await;
        assert_eq!(no.status, StatusCode::NOT_FOUND);
    }
    for _ in 0..10 {
        ask(&one, &admin, &request(lookup)).await.passed();
    }
    let more = ask(&one, &admin, &request(lookup)).await;
    more.bound("requests_rate", AN_HOUR);
    let two = s.new_account().await;
    let r = request(lookup);
    let more = ask(&two, &admin, &r).await;
    more.bound("requests_rate", AN_HOUR);
    // The one before stands; another address goes on.
    assert_eq!(waiting(&admin).await, 1);
    ask_from(&two, ELSEWHERE, &admin, &r).await.passed();
    s.server.app().request_rate.pass(HOUR);
    ask(&one, &admin, &request(lookup)).await.passed();
    s.finish().await;
}

/// Three requests of one account wait at once, on all the teams of the server.
async fn an_account_has_three_requests_waiting(b: Backend) {
    let s = TestServer::start(&b).await;
    let one = s.new_account().await;
    let mut teams = Vec::new();
    for _ in 0..4 {
        teams.push(team_with_code(&s).await);
    }
    let mut asked = Vec::new();
    for (admin, lookup) in &teams[..3] {
        let r = request(*lookup);
        ask(&one, admin, &r).await.passed();
        asked.push(r);
    }
    let of = |n: usize| (&teams[n].0, request(teams[n].1));
    let (fourth, r) = of(3);
    let no = ask(&one, fourth, &r).await;
    no.bound("requests_waiting", A_WEEK);
    assert_eq!(waiting(fourth).await, 0);
    // One that takes the place of its own is no more than three.
    let (first, again) = of(0);
    ask(&one, first, &again).await.passed();
    // One taken back, one refused: room for another each time.
    cancel(&one, first, &again).await;
    ask(&one, fourth, &r).await.passed();
    let (_, back) = of(0);
    let no = ask(&one, first, &back).await;
    no.bound("requests_waiting", A_WEEK);
    let (second, r) = of(1);
    refuse(second, &asked[1], RequestRefuse::default()).await;
    ask(&one, first, &back).await.passed();
    // Their seven days over, the sweep takes them: room again.
    let no = ask(&one, second, &r).await;
    no.bound("requests_waiting", A_WEEK);
    let store = &s.server.app().store;
    assert_eq!(store.sweep_requests(now() + REQUEST_SECS).await.unwrap(), 4);
    ask(&one, second, &r).await.passed();
    s.finish().await;
}

/// Fifty requests wait for one team; the fifty-first is told so.
async fn a_team_has_fifty_requests_waiting(b: Backend) {
    let s = TestServer::start(&b).await;
    let (admin, lookup) = team_with_code(&s).await;
    let mut asked = Vec::new();
    for _ in 0..50 {
        let d = s.new_account().await;
        let r = request(lookup);
        ask(&d, &admin, &r).await.passed();
        asked.push((d, r));
    }
    assert_eq!(waiting(&admin).await, 50);
    let late = s.new_account().await;
    let r = request(lookup);
    let no = ask(&late, &admin, &r).await;
    no.bound("team_requests_full", A_WEEK);
    // One of the fifty replaces its own; another team takes the newcomer.
    let own = ask(&asked[7].0, &admin, &request(lookup)).await;
    own.passed();
    let (other, theirs) = team_with_code(&s).await;
    ask(&late, &other, &request(theirs)).await.passed();
    // One answered: the next enters the list.
    refuse(&admin, &asked[0].1, RequestRefuse::default()).await;
    ask(&late, &admin, &r).await.passed();
    let next = s.new_account().await;
    let r = request(lookup);
    let no = ask(&next, &admin, &r).await;
    no.bound("team_requests_full", A_WEEK);
    // Seven days later, nobody answered: the list is free.
    let store = &s.server.app().store;
    store.sweep_requests(now() + REQUEST_SECS).await.unwrap();
    assert_eq!(waiting(&admin).await, 0);
    ask(&next, &admin, &r).await.passed();
    s.finish().await;
}

/// Three teams a day by account, those erased since too, the owner of the server like anyone.
async fn an_account_makes_three_teams_a_day(b: Backend) {
    let s = TestServer::start_with(&b, published).await;
    let owner = s.claim_owner().await;
    let make = |d: &Device| {
        let client = d.client.clone();
        async move {
            let body = CreateTeamRequest::default();
            from(&client, HERE, Method::POST, "/v2/teams", Some(&body)).await
        }
    };
    for n in 0..3 {
        let (said, body) = make(&owner).await;
        said.passed();
        if n == 0 {
            let made: EnrollResponse = ciborium::from_reader(&body[..]).unwrap();
            let on = owner.on(&made.team);
            let (status, _) = on.client.status(Method::DELETE, "/v2/teams/:t", None).await;
            assert_eq!(status, StatusCode::NO_CONTENT);
        }
    }
    let fourth = make(&owner).await.0;
    fourth.bound("teams_rate", (86_280, 86_400));
    assert_eq!(s.server.app().store.counts().await.unwrap().teams, 2);
    // A creation refused for another reason does not count; another account has its own day.
    let other = s.new_account().await;
    for _ in 0..4 {
        assert_eq!(make(&other).await.0.error, "not_allowed");
    }
    s.name_operator(&owner, &other.account).await;
    make(&other).await.0.passed();
    s.server.app().team_rate.pass(24 * HOUR);
    make(&owner).await.0.passed();
    s.finish().await;
}

/// A card is 8 KiB at most, a request 16 KiB, and both count in the quota of their team until they leave.
async fn the_card_and_the_requests_are_bounded_and_count_in_the_quota(b: Backend) {
    let s = TestServer::start_with(&b, |c| c.limits.team_quota = 64 << 10).await;
    let admin = s.new_team().await;
    let (one, two): ([u8; 16], [u8; 16]) = (random(), random());
    let start = used(&admin).await;
    let (status, _) = set_code(&admin, one, &[1; MAX_CARD + 1]).await.refused();
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(used(&admin).await, start);
    // The card and its lookup; replaced, the new one's only.
    set_code(&admin, one, &[1; MAX_CARD]).await.ok();
    assert_eq!(used(&admin).await, start + MAX_CARD as u64 + 16);
    set_code(&admin, two, &[1; 100]).await.ok();
    let with_code = start + 116;
    assert_eq!(used(&admin).await, with_code);

    // A request past its bound, then at it.
    let sized = |size: usize| {
        let mut r = request(two);
        r.intro = vec![5; size - r.key_package.len() - r.mac.len()];
        r
    };
    let newcomer = s.new_account().await;
    let past = ask(&newcomer, &admin, &sized(MAX_REQUEST + 1)).await;
    assert_eq!(past.status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(used(&admin).await, with_code);
    for n in 1..=3 {
        let d = s.new_account().await;
        ask(&d, &admin, &sized(MAX_REQUEST)).await.passed();
        assert_eq!(used(&admin).await, with_code + n * MAX_REQUEST as u64);
    }

    // Full: no request more; the last bytes taken, no larger card either, and the code before stays in force.
    let no = ask(&newcomer, &admin, &sized(MAX_REQUEST)).await;
    assert_eq!(no.error, "quota");
    let free = (64 << 10) - used(&admin).await;
    ask(&newcomer, &admin, &sized(free as usize)).await.passed();
    let (_, p) = set_code(&admin, random(), &[1; 101]).await.refused();
    assert_eq!(p.error, "quota");
    let path = format!("/v2/codes/{}", hex::encode(two));
    let card: CodeCard = s.client().get(&path).await.ok();
    assert_eq!(card.card, [1; 100]);

    // Their bytes come back: the requests swept, the code taken away.
    let store = &s.server.app().store;
    store.sweep_requests(now() + REQUEST_SECS).await.unwrap();
    assert_eq!(used(&admin).await, with_code);
    let path = "/v2/teams/:t/code";
    let (status, _) = admin.client.status(Method::DELETE, path, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(used(&admin).await, start);
    s.finish().await;
}

/// A code set before its bytes counted (a base of before MT-9) is counted once, when the server opens.
async fn a_code_of_before_is_counted_once(b: Backend) {
    let mut s = TestServer::start(&b).await;
    let mut admin = s.new_team().await;
    let start = used(&admin).await;
    set_code(&admin, random(), &[1; 100]).await.ok();
    // The base as it was: no column, nothing counted.
    let before = "UPDATE teams SET stored = stored - 116;
        ALTER TABLE team_codes DROP COLUMN bytes;
        ALTER TABLE accounts DROP COLUMN idle_since;";
    match &b {
        Backend::Sqlite => {
            let base = rusqlite::Connection::open(s.dir.path().join("team.db")).unwrap();
            base.execute_batch(before).unwrap();
        }
        Backend::Postgres(url) => {
            let tls = tokio_postgres::NoTls;
            let (client, connection) = tokio_postgres::connect(url, tls).await.unwrap();
            tokio::spawn(connection);
            let schema = s.schema().unwrap();
            let sql = format!("SET search_path TO {schema}; {before}");
            client.batch_execute(&sql).await.unwrap();
        }
    }
    for _ in 0..2 {
        s = s.restart(|_| {}).await;
        admin.reconnect(s.client());
        admin.sign_in().await.unwrap();
        assert_eq!(used(&admin).await, start + 116);
    }
    s.finish().await;
}

/// The sweep of the requests: those whose seven days are over, waiting or answered, and nothing else.
async fn the_sweep_takes_the_requests_whose_days_are_over(b: Backend) {
    let s = TestServer::start(&b).await;
    let (admin, lookup) = team_with_code(&s).await;
    let start = used(&admin).await;
    let store = &s.server.app().store;
    let (one, two) = (s.new_account().await, s.new_account().await);
    let (first, second) = (request(lookup), request(lookup));
    ask(&one, &admin, &first).await.passed();
    ask(&two, &admin, &second).await.passed();
    refuse(&admin, &second, RequestRefuse::default()).await;
    // Their days not over: both stay (an answer is told for seven days too).
    let over = now() + REQUEST_SECS;
    assert_eq!(store.sweep_requests(over - 120).await.unwrap(), 0);
    assert_eq!(waiting(&admin).await, 1);
    assert_eq!(store.sweep_requests(over).await.unwrap(), 2);
    assert_eq!(waiting(&admin).await, 0);
    assert_eq!(used(&admin).await, start);
    for d in [&one, &two] {
        let me: Me = d.client.get("/v2/me").await.ok();
        assert!(me.requests.is_empty());
    }
    s.finish().await;
}

/// The sweep of the accounts: those empty for thirty days; never the server's owner, an operator, an account allowed to
/// make teams, one that waits, nor one blocked by a team that still exists.
async fn the_sweep_takes_the_accounts_empty_for_thirty_days(b: Backend) {
    let s = TestServer::start(&b).await;
    let empty = s.server.app().limits.empty_account.as_secs() as i64;
    assert_eq!(empty, 30 * DAY_SECS);
    let owner = s.claim_owner().await;
    let operator = s.new_account().await;
    s.name_operator(&owner, &operator.account).await;
    let creator = s.new_account().await;
    let allowed = escouade_team_server::server::wire::RoleChange {
        account: creator.account.clone(),
        on: true,
    };
    let path = "/v2/server/creators";
    let said = from(&owner.client, HERE, Method::POST, path, Some(&allowed)).await;
    said.0.passed();
    let (admin, lookup) = team_with_code(&s).await;
    let member = s.add_device(&admin).await;
    let left = s.add_device(&admin).await;
    let blocked = s.new_account().await;
    let r = request(lookup);
    ask(&blocked, &admin, &r).await.passed();
    let block = RequestRefuse {
        block: true,
        mac_failed: false,
    };
    refuse(&admin, &r, block).await;
    let (waits, gone) = (s.new_account().await, s.new_account().await);

    let store = &s.server.app().store;
    let there = |d: &Device| {
        let device = id(&d.id);
        async move { store.device(device).await.unwrap().is_some() }
    };
    // The first sweep notes the empty ones, `gone` and `waits`, and takes nothing.
    let start = now();
    assert_eq!(store.sweep_accounts(start, empty).await.unwrap(), 0);
    ask(&waits, &admin, &request(lookup)).await.passed();
    assert_eq!(admin.revoke(&left).await, StatusCode::NO_CONTENT);
    // A day before its time, nothing; `left`, out of its team since, is noted from this one.
    let late = start + empty;
    let early = late - DAY_SECS;
    assert_eq!(store.sweep_accounts(early, empty).await.unwrap(), 0);
    assert!(there(&gone).await);
    assert_eq!(store.sweep_accounts(late, empty).await.unwrap(), 1);
    assert!(!there(&gone).await, "thirty days empty");
    assert!(gone.challenge().await.refused().0.is_client_error());
    for (d, who) in [
        (&owner, "the owner"),
        (&operator, "the operator"),
        (&creator, "the account allowed"),
        (&admin, "the administrator"),
        (&member, "the member"),
        (&blocked, "the blocked"),
        (&waits, "the one who waits"),
        (&left, "the one who left the day before"),
    ] {
        assert!(there(d).await, "{who} stays");
    }
    // The one who left has thirty days too, then goes; years later, the others are here.
    let next = early + empty;
    assert_eq!(store.sweep_accounts(next, empty).await.unwrap(), 1);
    assert!(!there(&left).await);
    let years = late + 1000 * DAY_SECS;
    assert_eq!(store.sweep_accounts(years, empty).await.unwrap(), 0);
    // The block goes with its team: the account is empty from then.
    let path = "/v2/teams/:t";
    let (status, _) = admin.client.status(Method::DELETE, path, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(store.sweep_accounts(years, empty).await.unwrap(), 0);
    let end = years + empty;
    // The blocked, the member, the administrator, the one who waited.
    assert_eq!(store.sweep_accounts(end, empty).await.unwrap(), 4);
    assert!(!there(&blocked).await);
    for d in [&owner, &operator, &creator] {
        assert!(there(d).await);
    }
    s.finish().await;
}

/// An account out of a team and in another between two sweeps, then out again: its thirty days start from its last
/// leaving, which the sweep did not see coming.
async fn an_account_that_came_back_between_two_sweeps_has_its_days_again(b: Backend) {
    let s = TestServer::start(&b).await;
    let empty = s.server.app().limits.empty_account.as_secs() as i64;
    let store = &s.server.app().store;
    let admin = s.new_team().await;
    let someone = s.add_device(&admin).await;
    assert_eq!(admin.revoke(&someone).await, StatusCode::NO_CONTENT);
    // Noted empty long ago, then in the team and out of it today.
    let noted = now() - 40 * DAY_SECS;
    assert_eq!(store.sweep_accounts(noted, empty).await.unwrap(), 0);
    assert_eq!(store.sweep_accounts(now(), empty).await.unwrap(), 0);
    let device = store.device(id(&someone.id)).await.unwrap();
    assert!(device.is_some(), "it left the team today");
    let over = now() + empty;
    assert_eq!(store.sweep_accounts(over, empty).await.unwrap(), 1);
    s.finish().await;
}

/// A server that starts sweeps by itself: the requests over, the accounts empty since long enough.
async fn the_server_sweeps_by_itself(b: Backend) {
    let s = TestServer::start(&b).await;
    let gone = s.new_account().await;
    let stays = s.new_team().await;
    let store = &s.server.app().store;
    let empty = 30 * DAY_SECS;
    let noted = now() - 31 * DAY_SECS;
    assert_eq!(store.sweep_accounts(noted, empty).await.unwrap(), 0);
    let s = s.restart(|_| {}).await;
    s.server.spawn_sweeper();
    let store = &s.server.app().store;
    let mut found = true;
    for _ in 0..100 {
        found = store.device(id(&gone.id)).await.unwrap().is_some();
        if !found {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(!found, "the account empty for 31 days is here still");
    assert!(store.device(id(&stays.id)).await.unwrap().is_some());
    s.finish().await;
}

/// Every event of §9 is in the audit, and no code, lookup, card, presentation, key package, MAC, Welcome nor claim code,
/// in any form a file could hold them.
async fn the_audit_says_each_event_and_no_secret(b: Backend) {
    let s = TestServer::start_with(&b, |c| {
        c.audit.file = Some(c.data.join("out").join("audit.jsonl"));
    })
    .await;
    let claim_code = s.claim_code().unwrap();
    let owner = s.claim_owner().await;
    let body = CreateTeamRequest::default();
    let made: EnrollResponse = owner.client.post("/v2/teams", &body).await.ok();
    let admin = owner.on(&made.team);
    let mut policy: PolicyWire = owner.client.get("/v2/server/policy").await.ok();
    policy.max_teams += 1;
    let _: PolicyWire = owner.client.put("/v2/server/policy", &policy).await.ok();
    let lookup: [u8; 16] = random();
    let card = random::<40>();
    set_code(&admin, lookup, &card).await.ok();
    let key = SigningKey::from_bytes(&random::<32>());
    let born = AccountAsk {
        public_key: key.verifying_key().to_bytes().to_vec(),
        lookup: lookup.to_vec(),
    };
    let born: AccountMade = s.client().post("/v2/accounts", &born).await.ok();
    let mut newcomer = Device {
        key,
        id: born.device,
        team: Vec::new(),
        account: born.account,
        client: s.client(),
    };
    newcomer.sign_in().await.unwrap();
    let (package, intro, welcome) = (random::<40>(), random::<40>(), random::<40>());
    let mac = random::<32>();
    let asked = || RequestPost {
        id: random::<16>().to_vec(),
        lookup: lookup.to_vec(),
        gen: 1,
        key_package: package.to_vec(),
        intro: intro.to_vec(),
        mac: mac.to_vec(),
    };
    let answer = |block: bool, mac_failed: bool| RequestRefuse { block, mac_failed };
    let (forged, entered, blocked) = (asked(), asked(), asked());
    ask(&newcomer, &admin, &forged).await.passed();
    refuse(&admin, &forged, answer(false, true)).await;
    ask(&newcomer, &admin, &entered).await.passed();
    let accept = RequestAccept {
        epoch: 0,
        commit: b"add".to_vec(),
        welcome: welcome.to_vec(),
        role: Role::Member,
    };
    let path = format!("/v2/teams/:t/requests/{}/accept", hex::encode(&entered.id));
    let _: RequestAccepted = admin.client.post(&path, &accept).await.ok();
    let other = s.new_account().await;
    ask(&other, &admin, &blocked).await.passed();
    refuse(&admin, &blocked, answer(true, false)).await;
    for path in ["/v2/teams/:t/code", "/v2/teams/:t"] {
        let (status, _) = admin.client.status(Method::DELETE, path, None).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
    }

    s.server.app().audit.flush();
    let text = std::fs::read_to_string(s.dir.path().join("out").join("audit.jsonl")).unwrap();
    let mut events = std::collections::BTreeSet::new();
    for line in text.lines() {
        escouade_audit::Record::from_line(line).unwrap_or_else(|e| panic!("{e}: {line}"));
        let v: serde_json::Value = serde_json::from_str(line).unwrap();
        events.insert(v["event"].as_str().unwrap().to_string());
    }
    for event in [
        "account.created",
        "team.created",
        "team.deleted",
        "code.set",
        "code.removed",
        "join.requested",
        "join.accepted",
        "join.refused",
        "join.mac_failed",
        "account.blocked",
        "server.claimed",
        "server.policy",
    ] {
        assert!(events.contains(event), "{event} is not in {events:?}");
    }
    let secrets: [(&str, &[u8]); 7] = [
        ("the lookup", &lookup),
        ("the card", &card),
        ("the key package", &package),
        ("the presentation", &intro),
        ("the MAC", &mac),
        ("the Welcome", &welcome),
        ("the claim code", claim_code.as_bytes()),
    ];
    use base64::engine::general_purpose as b64;
    use base64::Engine;
    for (what, secret) in secrets {
        let numbers: Vec<String> = secret[..8].iter().map(|b| b.to_string()).collect();
        let forms = [
            hex::encode(secret),
            hex::encode_upper(secret),
            b64::STANDARD_NO_PAD.encode(secret),
            b64::URL_SAFE_NO_PAD.encode(secret),
            String::from_utf8_lossy(secret).into_owned(),
            numbers.join(","),
        ];
        for form in forms {
            assert!(!text.contains(&form), "{what} is in the audit: {form}");
        }
    }
    s.finish().await;
}
