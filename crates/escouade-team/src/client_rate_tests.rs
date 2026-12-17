//! The client's waits on the server's 429s (ESC-615): the server's `Retry-After` respected, a wait that grows with each
//! 429 in a row, no request while it lasts for a reading in the background, and a gesture that waits it out and sends
//! again. On tokio's paused clock: the waits pass at once, their lengths are read.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;

/// A server that answers what it is given, in order (200 once the list is through), and counts what it is asked.
struct Scripted {
    replies: std::sync::Mutex<VecDeque<(u16, Option<u64>)>>,
    calls: AtomicUsize,
    /// The code its 429s say (none: an empty body).
    code: std::sync::Mutex<Option<&'static str>>,
}

impl Scripted {
    fn new(replies: &[(u16, Option<u64>)]) -> Arc<Scripted> {
        Arc::new(Scripted {
            replies: std::sync::Mutex::new(replies.iter().copied().collect()),
            calls: AtomicUsize::new(0),
            code: Default::default(),
        })
    }

    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }

    fn then(&self, replies: &[(u16, Option<u64>)]) {
        self.replies.lock().unwrap().extend(replies.iter().copied());
    }
}

#[async_trait]
impl Transport for Scripted {
    async fn call(&self, _call: Call) -> Result<Reply, ClientError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let (status, retry_after) = self
            .replies
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or((200, None));
        Ok(Reply {
            status,
            body: match *self.code.lock().unwrap() {
                Some(code) if status == 429 => wire::encode(&std::collections::BTreeMap::from([
                    ("error", code),
                    ("message", "no"),
                ])),
                _ => Vec::new(),
            },
            retry_after,
            protocol: Some(crate::wire::PROTOCOL),
        })
    }

    async fn live(&self, _path: &str, _token: &str) -> Result<Box<dyn LiveSocket>, ClientError> {
        Err(ClientError::Net("no live connection here".into()))
    }
}

fn client(server: &Arc<Scripted>) -> ServerSession {
    ServerSession::new(server.clone(), [1; 16], SigningKey::from_bytes(&[7; 32]))
}

fn read() -> Call {
    Call {
        method: Method::Get,
        path: "/v2/teams/00000000000000000000000000000000/stream?since=0".into(),
        content_type: None,
        body: Vec::new(),
        token: Some("t".into()),
    }
}

fn write() -> Call {
    Call {
        method: Method::Post,
        path: "/v2/teams/00000000000000000000000000000000/stream".into(),
        content_type: Some("application/cbor"),
        body: vec![1, 2, 3],
        token: Some("t".into()),
    }
}

fn secs(d: Option<Duration>) -> u64 {
    d.map_or(0, |d| d.as_secs_f64().round() as u64)
}

#[tokio::test(start_paused = true)]
async fn a_reading_in_the_background_respects_retry_after_and_asks_nothing_while_it_lasts() {
    let server = Scripted::new(&[(429, Some(3))]);
    let c = client(&server);
    let first = c.send(read()).await.unwrap();
    assert_eq!(
        first.status, 429,
        "the 429 reaches its caller, which says it failed"
    );
    assert_eq!(secs(c.rate_wait()), 3, "the server's Retry-After");
    // While it lasts: refused here, without a request.
    let again = c.send(read()).await.unwrap_err();
    assert_eq!(again.status(), Some(429));
    assert_eq!(again.code(), Some("rate_limited"));
    assert_eq!(
        server.calls(),
        1,
        "no request while the server asks to wait"
    );
    // Once it is over, the next round reads.
    tokio::time::advance(Duration::from_secs(3)).await;
    assert_eq!(c.send(read()).await.unwrap().status, 200);
    assert_eq!(server.calls(), 2);
    assert_eq!(c.rate_wait(), None);
}

#[tokio::test(start_paused = true)]
async fn the_wait_grows_with_each_429_in_a_row_up_to_a_minute_and_starts_again_after_an_answer() {
    let server = Scripted::new(&[(429, None); 9]);
    let c = client(&server);
    let mut waits = Vec::new();
    for _ in 0..9 {
        assert_eq!(c.send(read()).await.unwrap().status, 429);
        let w = c.rate_wait();
        waits.push(secs(w));
        tokio::time::advance(w.unwrap()).await;
    }
    assert_eq!(waits, [1, 2, 4, 8, 16, 32, 60, 60, 60]);
    // An answer: the waits start again from the first; the server's Retry-After, longer, wins.
    assert_eq!(c.send(read()).await.unwrap().status, 200);
    server.then(&[(429, Some(45))]);
    assert_eq!(c.send(read()).await.unwrap().status, 429);
    assert_eq!(secs(c.rate_wait()), 45);
    tokio::time::advance(Duration::from_secs(45)).await;
    assert_eq!(c.send(read()).await.unwrap().status, 200);
    server.then(&[(429, None)]);
    assert_eq!(c.send(read()).await.unwrap().status, 429);
    assert_eq!(
        secs(c.rate_wait()),
        1,
        "after an answer, from the first wait again"
    );
}

#[tokio::test(start_paused = true)]
async fn a_gesture_waits_out_a_passing_429_and_sends_again() {
    let server = Scripted::new(&[(429, Some(2)), (429, Some(2))]);
    let c = client(&server);
    let started = tokio::time::Instant::now();
    // A reading made by a gesture (taking a ticket reads its project first).
    let reply = patiently(c.send(read())).await.unwrap();
    assert_eq!(reply.status, 200);
    assert_eq!(server.calls(), 3);
    assert!(
        started.elapsed() >= Duration::from_secs(4),
        "it waited the server's two waits"
    );
    assert_eq!(c.rate_wait(), None);
}

#[tokio::test(start_paused = true)]
async fn a_write_waits_out_a_429_even_in_the_background() {
    let server = Scripted::new(&[(429, Some(1))]);
    let c = client(&server);
    assert_eq!(c.send(write()).await.unwrap().status, 200);
    assert_eq!(server.calls(), 2);
}

#[tokio::test(start_paused = true)]
async fn a_gesture_says_it_failed_once_the_429s_last_past_its_patience() {
    let server = Scripted::new(&[(429, Some(20)); 5]);
    let c = client(&server);
    let started = tokio::time::Instant::now();
    let reply = patiently(c.send(write())).await.unwrap();
    assert_eq!(reply.status, 429, "the failure is said");
    assert_eq!(
        server.calls(),
        2,
        "one wait of 20 s, the next would go past 30 s"
    );
    assert!(started.elapsed() <= RATE_PATIENCE);

    // A wait longer than its patience: said at once, and the next gesture fails without a request.
    let server = Scripted::new(&[(429, Some(40))]);
    let c = client(&server);
    assert_eq!(patiently(c.send(write())).await.unwrap().status, 429);
    let refused = patiently(c.send(write())).await.unwrap_err();
    assert_eq!(refused.code(), Some("rate_limited"));
    assert_eq!(server.calls(), 1);
}

#[tokio::test(start_paused = true)]
async fn a_call_without_a_session_waits_out_a_429_in_a_gesture_alone() {
    let server = Scripted::new(&[(429, Some(3)), (429, None)]);
    let start = tokio::time::Instant::now();
    let r = patiently(call_patient(&*server, write())).await.unwrap();
    assert_eq!((r.status, server.calls()), (200, 3));
    assert_eq!(secs(Some(start.elapsed())), 5, "3 s asked, then 2 s");
    // Outside of a gesture, the 429 as it is.
    server.then(&[(429, None)]);
    let r = call_patient(&*server, write()).await.unwrap();
    assert_eq!((r.status, server.calls()), (429, 4));
    // Past its patience, the gesture says it failed.
    server.then(&[(429, Some(40))]);
    let r = patiently(call_patient(&*server, write())).await.unwrap();
    assert_eq!((r.status, server.calls()), (429, 5));
    // A bound of the server (MT-9) is said at once, whatever it asks to wait.
    server.then(&[(429, Some(2))]);
    *server.code.lock().unwrap() = Some("requests_rate");
    let start = tokio::time::Instant::now();
    let r = patiently(call_patient(&*server, write())).await.unwrap();
    assert_eq!((r.status, server.calls()), (429, 6));
    assert_eq!(start.elapsed(), Duration::ZERO);
}

/// ESC-910: « Rejoindre avec un code » and « Demander à entrer » go before any session, at the pace the server gives an
/// address (a whole office behind one): a gesture waits it out, the reading in the background does not.
#[tokio::test(start_paused = true)]
async fn the_card_of_a_code_and_the_account_of_its_holder_wait_out_a_429_in_a_gesture() {
    let key = SigningKey::from_bytes(&[7; 32]);
    let server = Scripted::new(&[(429, Some(5))]);
    let start = tokio::time::Instant::now();
    // Its answer is empty here: what counts is that it was asked again.
    let _ = patiently(code_card(&*server, &[1; 16])).await;
    assert_eq!((server.calls(), secs(Some(start.elapsed()))), (2, 5));
    server.then(&[(429, Some(5))]);
    let _ = patiently(open_account(&*server, &[1; 16], &key)).await;
    assert_eq!((server.calls(), secs(Some(start.elapsed()))), (4, 10));
    server.then(&[(429, Some(5))]);
    let refused = code_card(&*server, &[1; 16]).await.unwrap_err();
    assert_eq!((refused.status(), server.calls()), (Some(429), 5));
}

/// A bound of the server (MT-9: so many requests an hour, so many waiting) is not waited out: the gesture says it at
/// once with its hour, and the other calls of the device, its other teams' too, go on.
#[tokio::test(start_paused = true)]
async fn a_bound_of_the_server_is_said_at_once_and_holds_no_other_call_back() {
    let server = Scripted::new(&[(429, Some(2)), (429, Some(720))]);
    *server.code.lock().unwrap() = Some("requests_rate");
    let c = client(&server);
    let started = tokio::time::Instant::now();
    for wait in [2, 720] {
        let reply = patiently(c.send(write())).await.unwrap();
        let refused = refusal(&reply);
        assert_eq!(refused.code(), Some("requests_rate"));
        assert_eq!(refused.retry_after(), Some(wait));
        assert_eq!(c.rate_wait(), None);
    }
    assert_eq!(server.calls(), 2);
    assert_eq!(c.send(read()).await.unwrap().status, 200);
    assert_eq!(started.elapsed(), Duration::ZERO);
    // The pace, said by its code, is waited out as before.
    server.then(&[(429, Some(2))]);
    *server.code.lock().unwrap() = Some("rate_limited");
    assert_eq!(patiently(c.send(write())).await.unwrap().status, 200);
    assert_eq!(server.calls(), 5);
}
