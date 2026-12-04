//! ESC-615 against the real `escouade-team-server`: a device past the server's rate for it is refused with a 429; the
//! client then waits as the server asks (its `Retry-After`), a reading in the background asks nothing while it lasts,
//! and a gesture of the user waits it out and goes through.

mod common;

use std::time::{Duration, Instant};

use common::*;
use escouade_team::client::{patiently, RATE_WAIT_MAX};
use escouade_team::Error;
use escouade_team_server::config::Rate;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_device_past_its_rate_waits_as_the_server_asks_and_a_gesture_goes_through() {
    let world = World::with(|c| {
        c.rates.per_device = Rate {
            per_second: 2.0,
            burst: 60.0,
        }
    })
    .await;
    let place = world.place();
    let mut team = world.create(&place, member(1)).await;

    // Readings in the background, one after the other, until the server refuses one.
    let mut refused = None;
    for _ in 0..300 {
        if let Err(e) = team.sync().await {
            refused = Some(e);
            break;
        }
    }
    let e = refused.expect("the server refuses a device past its rate");
    assert!(
        matches!(&e, Error::Client(c) if c.status() == Some(429)),
        "a 429: {e}"
    );
    let wait = team
        .client()
        .rate_wait()
        .expect("the client waits as the server asks");
    assert!(wait > Duration::ZERO && wait <= RATE_WAIT_MAX, "{wait:?}");

    // While it lasts, a reading in the background asks nothing of the server: it is refused here.
    let again = team.sync().await.unwrap_err();
    assert!(again.to_string().contains("this device waits"), "{again}");

    // A gesture waits it out and goes through.
    let started = Instant::now();
    patiently(team.sync())
        .await
        .expect("the gesture goes through once the wait is over");
    assert!(
        started.elapsed() + Duration::from_millis(100) >= wait,
        "it waited: {:?} of {wait:?}",
        started.elapsed()
    );
    assert_eq!(team.client().rate_wait(), None);
    world.finish().await;
}
