//! What the server holds in memory for its clients, whatever they read: a file served piece by piece from the disk and
//! from S3, the live broadcast's ring, the bodies and the answers counted in one budget with a share for each team, and
//! an answer that no longer moves given up. Beside a client that reads nothing, a colleague who reads, even late, has
//! everything. On the loopback; each wait is for a condition.

#[macro_use]
mod common;

use std::collections::{BTreeSet, HashMap};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::body::{Body, Bytes};
use axum::extract::State;
use axum::response::IntoResponse;
use common::*;
use escouade_team_server::api::wire::{SnapshotInfo, SnapshotKept, SnapshotPut};
use escouade_team_server::config::{Config, FilesConfig, S3Config};
use escouade_team_server::files::{Blobs, PIECE, WINDOW};
use escouade_team_server::util::{random, Id};
use escouade_team_server::PROTOCOL;
use futures_util::TryStreamExt as _;
use reqwest::{Method, StatusCode};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpStream;

both!(
    a_live_connection_that_reads_nothing_holds_a_bounded_ring,
    a_connection_behind_is_told_to_read_again_and_misses_nothing,
    an_entry_too_large_for_a_frame_is_told_and_read_in_its_stream,
    a_device_taken_out_while_it_is_behind_is_told_so,
    a_page_and_a_snapshot_keep_their_room_until_they_are_read,
);

const MIB: usize = 1 << 20;

fn id(bytes: &[u8]) -> Id {
    bytes.try_into().unwrap()
}

/// Waits for `done`, 20 s at most.
async fn until(what: &str, mut done: impl FnMut() -> bool) {
    let end = tokio::time::Instant::now() + Duration::from_secs(20);
    while !done() {
        assert!(tokio::time::Instant::now() < end, "{what}");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

/// Waits until a number stays the same: what is on its way has stopped.
async fn settled(mut number: impl FnMut() -> usize) -> usize {
    let (mut last, mut same) = (number(), 0);
    while same < 40 {
        tokio::time::sleep(Duration::from_millis(10)).await;
        let now = number();
        same = if now == last { same + 1 } else { 0 };
        last = now;
    }
    last
}

fn held(s: &TestServer) -> usize {
    s.server.app().budget.held()
}

/// A request of `d` written by hand, its answer left unread: the client takes little of it.
async fn asked(s: &TestServer, d: &Device, method: &str, path: &str, more: &str) -> TcpStream {
    let socket = tokio::net::TcpSocket::new_v4().unwrap();
    socket.set_recv_buffer_size(16 << 10).unwrap();
    let mut tcp = socket.connect(s.addr).await.unwrap();
    let head = format!(
        "{method} {} HTTP/1.1\r\nhost: x\r\nescouade-protocol: {PROTOCOL}\r\nauthorization: Bearer {}\r\n{more}\r\n",
        d.client.path(path),
        d.client.token.as_ref().unwrap()
    );
    tcp.write_all(head.as_bytes()).await.unwrap();
    tcp
}

fn file_path(file: &Id) -> String {
    format!("/v2/teams/:t/files/{}", hex::encode(file))
}

/// Bytes none of which tells where it is from its neighbours alone.
fn content(n: usize) -> Vec<u8> {
    (0..n).map(|i| (i * 31 + i / 251) as u8).collect()
}

/// An S3 store on the loopback: what was put, and how much of it was sent back.
#[derive(Default)]
struct FakeS3 {
    objects: Mutex<HashMap<String, Bytes>>,
    sent: AtomicUsize,
    broken: AtomicBool,
}

impl FakeS3 {
    async fn start() -> (Arc<FakeS3>, FilesConfig) {
        let store = Arc::new(FakeS3::default());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let config = FilesConfig::S3(S3Config {
            endpoint: format!("http://{}", listener.local_addr().unwrap()),
            bucket: "bucket".into(),
            region: "us-east-1".into(),
            access_key: "key".into(),
            secret_key: "secret".into(),
            prefix: "team-server/".into(),
        });
        let router = axum::Router::new()
            .fallback(Self::answer)
            .layer(axum::extract::DefaultBodyLimit::disable())
            .with_state(store.clone());
        tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        (store, config)
    }

    async fn answer(
        State(store): State<Arc<FakeS3>>,
        method: axum::http::Method,
        uri: axum::http::Uri,
        body: Bytes,
    ) -> axum::response::Response {
        if store.broken.load(Ordering::SeqCst) {
            return axum::http::StatusCode::SERVICE_UNAVAILABLE.into_response();
        }
        let key = uri.path().to_string();
        let mut objects = store.objects.lock().unwrap();
        match method.as_str() {
            "PUT" => {
                objects.insert(key, body);
                ().into_response()
            }
            "DELETE" => {
                objects.remove(&key);
                axum::http::StatusCode::NO_CONTENT.into_response()
            }
            _ => {
                let Some(object) = objects.get(&key).cloned() else {
                    return axum::http::StatusCode::NOT_FOUND.into_response();
                };
                let length = object.len();
                let store = store.clone();
                let pieces = (0..length).step_by(PIECE).map(move |i| {
                    let piece = object.slice(i..(i + PIECE).min(length));
                    store.sent.fetch_add(piece.len(), Ordering::SeqCst);
                    Ok::<_, std::io::Error>(piece)
                });
                (
                    [(axum::http::header::CONTENT_LENGTH, length)],
                    Body::from_stream(futures_util::stream::iter(pieces)),
                )
                    .into_response()
            }
        }
    }
}

/// A file of any size comes back byte for byte, its length announced; one that is not there, not the device's to read,
/// or that the store lost, is refused as before.
async fn the_same_bytes_and_the_same_refusals(s: &TestServer, lose: impl AsyncFn(&Id, &Id)) {
    let admin = s.new_team().await;
    let bob = s.add_device(&admin).await;
    let stranger = s.new_team().await;
    for n in [1, PIECE - 1, PIECE, PIECE + 1, 3 * MIB + 17, 25 * MIB] {
        let (file, bytes) = (random::<16>(), content(n));
        assert_eq!(
            bob.put_file(&file, bytes.clone()).await,
            StatusCode::CREATED
        );
        let r = bob
            .client
            .request(Method::GET, &file_path(&file))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), StatusCode::OK);
        assert_eq!(r.content_length(), Some(n as u64));
        assert_eq!(r.headers()["content-type"], "application/octet-stream");
        assert!(r.bytes().await.unwrap() == bytes, "{n} bytes");
    }
    assert_eq!(
        bob.get_file(&random()).await.0,
        StatusCode::NOT_FOUND,
        "a file never put"
    );
    let file = random::<16>();
    bob.put_file(&file, content(10)).await;
    assert_eq!(stranger.get_file(&file).await.0, StatusCode::NOT_FOUND);
    lose(&id(&bob.team), &file).await;
    assert_eq!(bob.get_file(&file).await.0, StatusCode::NOT_FOUND);
    until("the room is given back", || held(s) == 0).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_file_on_the_disk_comes_back_piece_by_piece() {
    let s = TestServer::start(&Backend::Sqlite).await;
    the_same_bytes_and_the_same_refusals(&s, async |team: &Id, file: &Id| {
        s.server.app().blobs.delete(team, file).await.unwrap()
    })
    .await;
    pieces_are_small(s.server.app().blobs.as_ref()).await;
    s.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_file_in_s3_comes_back_piece_by_piece() {
    let (store, files) = FakeS3::start().await;
    let s = TestServer::start_with(&Backend::Sqlite, |c| c.files = files).await;
    the_same_bytes_and_the_same_refusals(&s, async |team: &Id, file: &Id| {
        s.server.app().blobs.delete(team, file).await.unwrap()
    })
    .await;
    pieces_are_small(s.server.app().blobs.as_ref()).await;
    // A store that answers an error: 500, as before, not a file cut short.
    let alice = s.new_team().await;
    let file = random::<16>();
    alice.put_file(&file, content(MIB)).await;
    store.broken.store(true, Ordering::SeqCst);
    assert_eq!(
        alice.get_file(&file).await.0,
        StatusCode::INTERNAL_SERVER_ERROR
    );
    s.finish().await;
}

/// No piece is near the size of the file.
async fn pieces_are_small(blobs: &dyn Blobs) {
    let (team, file, bytes) = (random(), random(), content(5 * MIB));
    blobs.put(&team, &file, bytes.clone().into()).await.unwrap();
    let blob = blobs.open(&team, &file).await.unwrap().unwrap();
    assert_eq!(blob.length, Some(bytes.len() as u64));
    let pieces: Vec<Bytes> = blob.pieces.try_collect().await.unwrap();
    assert!(pieces.iter().all(|p| p.len() <= MIB / 2), "a large piece");
    assert!(pieces.concat() == bytes);
    assert!(blobs.get(&team, &file).await.unwrap().unwrap() == bytes);
}

/// The store itself is read no faster than the client reads.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_file_not_read_is_not_fetched_whole_from_s3() {
    let (store, files) = FakeS3::start().await;
    let s = TestServer::start_with(&Backend::Sqlite, |c| c.files = files).await;
    let alice = s.new_team().await;
    let file = random::<16>();
    alice.put_file(&file, content(25 * MIB)).await;
    let tcp = asked(&s, &alice, "GET", &file_path(&file), "").await;
    until("the store is asked", || {
        store.sent.load(Ordering::SeqCst) > 0
    })
    .await;
    let sent = settled(|| store.sent.load(Ordering::SeqCst)).await;
    assert!(sent < 20 * MIB, "{sent} bytes left the store");
    assert_eq!(held(&s), WINDOW);
    drop(tcp);
    until("the room is given back", || held(&s) == 0).await;
    s.finish().await;
}

/// A team whose answers are not read takes its share, and is told to wait; the other team reads meanwhile.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_team_that_reads_nothing_takes_its_share_alone() {
    let s = TestServer::start_with(&Backend::Sqlite, |c| {
        c.limits.memory_wait = Duration::from_millis(100);
        c.limits.max_file = 4 * MIB;
        c.limits.memory_budget = 64 * MIB;
    })
    .await;
    let sizes = s.server.app().budget.sizes();
    assert_eq!((sizes.all, sizes.team), (64 * MIB, 34 * MIB));
    let (alice, bob) = (s.new_team().await, s.new_team().await);
    let (file, bytes) = (random::<16>(), content(4 * MIB));
    alice.put_file(&file, bytes.clone()).await;
    bob.put_file(&file, bytes.clone()).await;
    let mut unread = Vec::new();
    for _ in 0..40 {
        unread.push(asked(&s, &alice, "GET", &file_path(&file), "").await);
    }
    until("the share is taken", || held(&s) == sizes.team).await;
    // Told in the code the client waits out, with its time.
    let r = alice
        .client
        .request(Method::GET, &file_path(&file))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::TOO_MANY_REQUESTS);
    assert!(r.headers().contains_key("retry-after"));
    let (_, problem) = Client::answer::<()>(r).await.refused();
    assert_eq!(problem.error, "rate_limited");
    // Its small requests pass, and the other team does not see it.
    alice.message(b"a word").await;
    for _ in 0..10 {
        assert!(bob.get_file(&file).await == (StatusCode::OK, bytes.clone()));
    }
    assert_eq!(bob.read_team(0).await.entries.len(), 0);
    drop(unread);
    until("the room is given back", || held(&s) == 0).await;
    assert!(alice.get_file(&file).await == (StatusCode::OK, bytes));
    s.finish().await;
}

/// A body takes its room before it comes, and keeps it until its request ends.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_bodies_count_in_the_budget() {
    let s = TestServer::start_with(&Backend::Sqlite, |c| {
        c.limits.memory_wait = Duration::from_millis(100);
        c.limits.max_file = 4 * MIB;
        c.limits.memory_budget = 32 * MIB;
    })
    .await;
    let alice = s.new_team().await;
    let length = format!("content-length: {}\r\n", 4 * MIB);
    let mut coming = Vec::new();
    for _ in 0..2 {
        coming.push(asked(&s, &alice, "PUT", &file_path(&random()), &length).await);
    }
    until("the bodies have their room", || held(&s) == 8 * MIB).await;
    assert_eq!(
        alice.put_file(&random(), content(MIB)).await,
        StatusCode::TOO_MANY_REQUESTS
    );
    // The uploads leave the team its readings.
    assert_eq!(alice.read_team(0).await.entries.len(), 0);
    drop(coming);
    until("the room is given back", || held(&s) == 0).await;
    assert_eq!(
        alice.put_file(&random(), content(MIB)).await,
        StatusCode::CREATED
    );
    s.finish().await;
}

fn impatient(c: &mut Config) {
    // The connection's idle time (60 s) plays no part here.
    c.limits.write_timeout = Duration::from_secs(1);
}

/// An answer the client takes nothing of is given up: its connection closes before its end, its room is given back.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_answer_that_no_longer_moves_is_given_up() {
    let s = TestServer::start_with(&Backend::Sqlite, impatient).await;
    let alice = s.new_team().await;
    let file = random::<16>();
    alice.put_file(&file, content(25 * MIB)).await;
    let mut tcp = asked(&s, &alice, "GET", &file_path(&file), "").await;
    until("the answer begins", || held(&s) == WINDOW).await;
    until("the answer is given up", || held(&s) == 0).await;
    let mut got = 0;
    let mut buf = vec![0; PIECE];
    while let Ok(n @ 1..) = tcp.read(&mut buf).await {
        got += n;
    }
    assert!(got < 25 * MIB, "the whole file came");
    s.finish().await;
}

/// A reader who is slow, but reads, has the whole file, whatever the time it takes.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_slow_reader_has_its_whole_file() {
    let s = TestServer::start_with(&Backend::Sqlite, impatient).await;
    let alice = s.new_team().await;
    let (file, bytes) = (random::<16>(), content(6 * MIB));
    alice.put_file(&file, bytes.clone()).await;
    let mut tcp = asked(
        &s,
        &alice,
        "GET",
        &file_path(&file),
        "connection: close\r\n",
    )
    .await;
    let started = std::time::Instant::now();
    let (mut got, mut buf) = (Vec::new(), vec![0; PIECE]);
    loop {
        let n = tcp.read(&mut buf).await.unwrap();
        if n == 0 {
            break;
        }
        got.extend_from_slice(&buf[..n]);
        // Longer in all than the time a write has.
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(started.elapsed() > Duration::from_secs(1));
    assert!(got.ends_with(&bytes));
    s.finish().await;
}

/// So is a live connection: closed, its place given back.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_live_connection_that_takes_nothing_is_closed() {
    let s = TestServer::start_with(&Backend::Sqlite, impatient).await;
    let alice = s.new_team().await;
    let _mute = mute_live(&s, &alice).await;
    let hub = &s.server.app().hub;
    let p = random::<16>();
    until("it is open", || hub.is_live(&id(&alice.id))).await;
    let mut written = 0;
    while hub.is_live(&id(&alice.id)) {
        alice.append_project(&p, &content(60 << 10)).await.ok();
        written += 1;
        assert!(written < 2_000, "still open after {written} entries");
    }
    until("its room is given back", || held(&s) == 0).await;
    assert_eq!(hub.listeners(&id(&alice.team)), 0);
    s.finish().await;
}

/// A live connection opened by hand, which reads its 101 and nothing more.
async fn mute_live(s: &TestServer, d: &Device) -> TcpStream {
    let mut tcp = asked(
        s,
        d,
        "GET",
        "/v2/live",
        "connection: upgrade\r\nupgrade: websocket\r\nsec-websocket-version: 13\r\n\
         sec-websocket-key: dGhlIHNhbXBsZSBub25jZQ==\r\n",
    )
    .await;
    let mut start = [0; 12];
    tcp.read_exact(&mut start).await.unwrap();
    assert_eq!(&start, b"HTTP/1.1 101");
    tcp
}

/// What a device that reads its live connection does: takes the entries, and reads the stream again when it is told to.
async fn follow(d: &Device, live: &mut Live, p: &[u8; 16], upto: u64) -> (BTreeSet<u64>, usize) {
    let (mut seen, mut again) = (BTreeSet::new(), 0);
    while seen.len() < upto as usize {
        let frame = live.frame().await;
        match frame.stream.as_str() {
            "project" => {
                seen.insert(frame.entry.unwrap().seq);
            }
            "lagged" => {
                again += 1;
                read_again(d, p, &mut seen).await;
            }
            other => panic!("{other}"),
        }
    }
    (seen, again)
}

/// Reads a project's stream from its start, page by page.
async fn read_again(d: &Device, p: &[u8; 16], seen: &mut BTreeSet<u64>) {
    let mut since = 0;
    loop {
        let page = d.read_project(p, since).await;
        seen.extend(page.entries.iter().map(|e| e.seq));
        since = page.entries.last().map_or(since, |e| e.seq);
        if !page.more {
            return;
        }
    }
}

const RING: usize = MIB;
const ENTRY: usize = 60 << 10;

/// Far more is written than the ring holds, beside a connection that reads nothing: the server holds the ring and the
/// frame it is sending, no more, and a colleague who reads has every entry.
///
/// What the mute connection holds at rest depends on its system, not on the server: as long as its frame waits for
/// room, the ring keeps what it has not taken; should the system find a little room for that frame, even once and
/// after the writes (Windows takes a write whole as soon as its buffer has any), the connection, behind the ring, is
/// told `lagged` and gives its place back, and nothing is held for it. Its frames tell which it was: the entries its
/// system took, in order, then `lagged`, the ring having let go of what it did not take.
async fn a_live_connection_that_reads_nothing_holds_a_bounded_ring(b: Backend) {
    let s = TestServer::start_with(&b, |c| c.limits.live_ring = RING).await;
    let alice = s.new_team().await;
    let (bob, carol) = (s.add_device(&alice).await, s.add_device(&alice).await);
    let p = random::<16>();
    let mute = mute_live(&s, &bob).await;
    let mut live = carol.live(&s).await;
    let n = 100;
    let reading = tokio::spawn({
        let carol = carol.clone();
        async move { follow(&carol, &mut live, &p, n).await.0 }
    });
    let mut most = 0;
    for _ in 0..n {
        alice.append_project(&p, &content(ENTRY)).await.ok();
        most = most.max(held(&s));
    }
    assert_eq!(reading.await.unwrap(), (1..=n).collect());
    // Carol reads no page but when she is behind: what is held at rest is the mute connection's.
    let rest = settled(|| held(&s)).await;
    // Something held is the ring the connection has not taken (Windows may have let it go meanwhile: see above).
    assert!(
        rest == 0 || rest > RING / 2,
        "{rest} bytes: the ring is not used"
    );
    assert!(
        rest <= RING + 4 * ENTRY,
        "{rest} bytes held for one connection"
    );
    assert!(most < 32 * MIB, "{most} bytes at the most");
    // Now it reads: the few entries its system took, then that it is behind; never the hundred.
    let mut mute = read_from_now_on(mute).await;
    let mut took = 0;
    loop {
        let frame = mute.frame().await;
        match frame.stream.as_str() {
            "project" => {
                took += 1;
                assert_eq!(frame.entry.unwrap().seq, took);
                assert!(
                    took < n,
                    "its system took all {n} entries ({rest} bytes held at rest): the ring is not used"
                );
            }
            "lagged" => break,
            other => panic!("{other}"),
        }
    }
    assert!(
        (n - took) as usize * ENTRY > RING,
        "{took} entries taken: the ring held the {} others",
        n - took
    );
    // Told it is behind, it holds nothing more.
    assert_eq!(settled(|| held(&s)).await, 0);
    s.finish().await;
}

/// The mute connection, from its 101 on, read as a client does: what was sent to it and not read waits there.
async fn read_from_now_on(mut tcp: TcpStream) -> Live {
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        head.push(tcp.read_u8().await.unwrap());
    }
    Live {
        socket: tokio_tungstenite::WebSocketStream::from_raw_socket(
            tokio_tungstenite::MaybeTlsStream::Plain(tcp),
            tokio_tungstenite::tungstenite::protocol::Role::Client,
            None,
        )
        .await,
    }
}

/// A device that reads nothing for a while, then reads: told it is behind, it reads the stream and misses nothing.
async fn a_connection_behind_is_told_to_read_again_and_misses_nothing(b: Backend) {
    let s = TestServer::start_with(&b, |c| c.limits.live_ring = RING).await;
    let alice = s.new_team().await;
    let bob = s.add_device(&alice).await;
    let p = random::<16>();
    let mut live = bob.live(&s).await;
    let n = 150;
    for _ in 0..n {
        alice.append_project(&p, &content(ENTRY)).await.ok();
    }
    let (seen, again) = follow(&bob, &mut live, &p, n).await;
    assert_eq!(seen, (1..=n).collect());
    assert!(again > 0, "never behind: the test writes too little");
    // Caught up, it hears the next entry as it is written.
    while let Some(LiveEvent::Frame(_)) = live.next(Duration::from_millis(300)).await {}
    alice.append_project(&p, b"next").await.ok();
    assert_eq!(live.frame().await.entry.unwrap().payload, b"next");
    s.finish().await;
}

async fn an_entry_too_large_for_a_frame_is_told_and_read_in_its_stream(b: Backend) {
    let s = TestServer::start(&b).await;
    let alice = s.new_team().await;
    let bob = s.add_device(&alice).await;
    let carol = s.add_device(&alice).await;
    let p = random::<16>();
    let (mut live, mut outside) = (bob.live(&s).await, carol.live(&s).await);
    // Kept to two devices: the third is not told of its large entries either.
    assert_eq!(
        alice
            .client
            .sent(
                Method::PUT,
                &format!("/v2/teams/:t/projects/{}/access", hex::encode(p)),
                &escouade_team_server::api::wire::AccessWire {
                    everyone: false,
                    devices: [&alice, &bob]
                        .map(|d| serde_bytes::ByteBuf::from(d.id.clone()))
                        .to_vec(),
                },
            )
            .await
            .0,
        StatusCode::NO_CONTENT
    );
    let large = content(MIB);
    alice.append_project(&p, &large).await.ok();
    alice.append_project(&p, b"small").await.ok();
    assert_eq!(live.frame().await.stream, "lagged");
    assert_eq!(live.frame().await.entry.unwrap().payload, b"small");
    assert!(bob.read_project(&p, 0).await.entries[0].payload == large);
    alice.message(b"to all").await;
    assert_eq!(outside.frame().await.stream, "team");
    s.finish().await;
}

/// The word that takes a device out is lost with the rest of what it missed: it is told all the same, and hears no more.
async fn a_device_taken_out_while_it_is_behind_is_told_so(b: Backend) {
    let s = TestServer::start_with(&b, |c| c.limits.live_ring = RING).await;
    let alice = s.new_team().await;
    let bob = s.add_device(&alice).await;
    let p = random::<16>();
    let mut live = bob.live(&s).await;
    for _ in 0..60 {
        alice.append_project(&p, &content(ENTRY)).await.ok();
    }
    assert_eq!(alice.revoke(&bob).await, StatusCode::NO_CONTENT);
    for _ in 0..60 {
        alice.append_project(&p, &content(ENTRY)).await.ok();
    }
    loop {
        match live.frame().await.stream.as_str() {
            "left" => break,
            "project" | "lagged" => {}
            other => panic!("{other}"),
        }
    }
    until("it listens no more", || {
        s.server.app().hub.listeners(&id(&alice.team)) == 0
    })
    .await;
    s.finish().await;
}

async fn a_page_and_a_snapshot_keep_their_room_until_they_are_read(b: Backend) {
    let s = TestServer::start(&b).await;
    let alice = s.new_team().await;
    let p = random::<16>();
    let payload = content(3 * MIB);
    for _ in 0..4 {
        alice.append_project(&p, &content(MIB - 100)).await.ok();
    }
    let project = format!("/v2/teams/:t/projects/{}", hex::encode(p));
    let snapshot = format!("{project}/snapshot");
    let put = SnapshotPut {
        upto: 4,
        payload: payload.clone(),
    };
    let _: SnapshotKept = alice.client.put(&snapshot, &put).await.ok();
    let kept: SnapshotInfo = alice.client.get(&snapshot).await.ok();
    assert!(kept.payload == payload);
    assert_eq!(alice.read_project(&p, 0).await.entries.len(), 4);
    until("read, they hold nothing", || held(&s) == 0).await;
    for path in [format!("{project}/stream?since=0"), snapshot] {
        let tcp = asked(&s, &alice, "GET", &path, "").await;
        // Its bytes, not the most it could have been.
        until("it keeps its room", || {
            (3 * MIB..6 * MIB).contains(&held(&s))
        })
        .await;
        drop(tcp);
        until("the room is given back", || held(&s) == 0).await;
    }
    s.finish().await;
}
