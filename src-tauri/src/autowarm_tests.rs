//! The calendar of the warm-ups (docs/AUTOWARM.md §4), each rule on a clock of its own: hours are given, never read.

use super::*;
use crate::heat::{CacheHeat, Warmed, ONE_HOUR};
use serde_json::json;

const MIN: i64 = 60_000;
const HOUR: i64 = 3_600_000;
/// The agent's last request of its own.
const T0: i64 = 1_800_000_000_000;
const DAY: &str = "2027-01-15";

fn heat(ttl: u64) -> CacheHeat {
    CacheHeat {
        at: T0,
        ttl: Some(ttl),
        context: 120_000,
        ..CacheHeat::default()
    }
}

fn agent<'a>(h: &'a CacheHeat) -> Candidate<'a> {
    Candidate {
        account: "acc",
        claude: true,
        declared: true,
        on: true,
        excluded: false,
        status: AgentStatus::Done,
        archived: false,
        elsewhere: false,
        session: Some("s1"),
        heat: Some(h),
        window: 200_000,
    }
}

fn rules() -> Rules {
    Rules {
        on: true,
        ..Rules::default()
    }
}

fn at(c: &Candidate, now: i64) -> Plan {
    plan(c, &rules(), &Quota::default(), &State::default(), now, DAY)
}

#[test]
fn a_cache_of_an_hour_is_warmed_50_minutes_after_the_request_that_served_it() {
    let h = heat(ONE_HOUR);
    assert_eq!(at(&agent(&h), T0 + MIN), Plan::At(T0 + 50 * MIN));
    // Due once past: the core runs what is due at its tick.
    assert_eq!(at(&agent(&h), T0 + 51 * MIN), Plan::At(T0 + 50 * MIN));
}

#[test]
fn a_cache_of_5_minutes_is_warmed_after_3_min_30() {
    let h = heat(300);
    assert_eq!(at(&agent(&h), T0), Plan::At(T0 + 3 * MIN + 30_000));
}

#[test]
fn the_next_counts_from_the_start_of_the_last_warm_up() {
    let mut h = heat(ONE_HOUR);
    h.warmed_up(T0 + 50 * MIN, 4);
    assert_eq!(h.at, T0 + 50 * MIN);
    assert_eq!(
        h.warmed,
        Some(Warmed {
            since: T0,
            count: 1,
            max: 4
        })
    );
    assert_eq!(at(&agent(&h), T0 + 60 * MIN), Plan::At(T0 + 100 * MIN));
}

#[test]
fn for_at_most_four_hours_by_default_then_it_cools() {
    let mut h = heat(ONE_HOUR);
    let mut now = T0;
    let mut warms = 0;
    // The calendar played out, each warm-up run when it is due.
    while let Plan::At(due) = at(&agent(&h), now) {
        now = due;
        h.warmed_up(now, max_warms(4, ONE_HOUR));
        warms += 1;
        assert!(warms < 20);
    }
    assert_eq!(warms, 4);
    assert_eq!(max_warms(4, ONE_HOUR), 4);
    assert_eq!(h.warmed.as_ref().unwrap().count, 4);
    // The last began before 4 h, and keeps it warm past them.
    assert!(h.at < T0 + 4 * HOUR && h.at + HOUR > T0 + 4 * HOUR);
    assert_eq!(at(&agent(&h), now), Plan::No(Why::Over));
}

#[test]
fn pendant_au_plus_goes_from_1_to_12_hours() {
    let s = |v: Value| Rules::of(v.as_object().unwrap());
    assert_eq!(s(json!({})), Rules::default());
    assert!(!Rules::default().on);
    assert_eq!(s(json!({ "autowarm.hours": "1" })).hours, 1);
    assert_eq!(s(json!({ "autowarm.hours": "12" })).hours, 12);
    // Out of its range: its default.
    assert_eq!(s(json!({ "autowarm.hours": "13" })).hours, HOURS);
    assert_eq!(s(json!({ "autowarm.hours": "0" })).hours, HOURS);
    assert_eq!(s(json!({ "autowarm.quota": "70" })).quota, 70.0);
    assert_eq!(s(json!({ "autowarm.quota": "abc" })).quota, QUOTA);
    assert_eq!(max_warms(1, ONE_HOUR), 1);
    assert_eq!(max_warms(12, ONE_HOUR), 14);
    // One hour: a single warm-up, at 50 minutes.
    let one = Rules {
        on: true,
        hours: 1,
        quota: QUOTA,
    };
    let mut h = heat(ONE_HOUR);
    let p = |h: &CacheHeat| {
        plan(
            &agent(h),
            &one,
            &Quota::default(),
            &State::default(),
            T0,
            DAY,
        )
    };
    assert_eq!(p(&h), Plan::At(T0 + 50 * MIN));
    h.warmed_up(T0 + 50 * MIN, 1);
    assert_eq!(p(&h), Plan::No(Why::Over));
}

#[test]
fn off_by_default_and_a_project_sets_its_own() {
    let s = json!({ "autowarm.on": false, "autowarm.project.on": "on" });
    let r = Rules::of(s.as_object().unwrap());
    assert!(!r.on);
    assert!(r.on_in(s.as_object().unwrap()));
    let off = json!({ "autowarm.on": true, "autowarm.project.on": "off" });
    let r = Rules::of(off.as_object().unwrap());
    assert!(r.on && !r.on_in(off.as_object().unwrap()));
    let inherit = json!({ "autowarm.on": true, "autowarm.project.on": "inherit" });
    assert!(Rules::of(inherit.as_object().unwrap()).on_in(inherit.as_object().unwrap()));
    let h = heat(ONE_HOUR);
    let c = Candidate {
        on: false,
        ..agent(&h)
    };
    assert_eq!(at(&c, T0), Plan::No(Why::Off));
}

#[test]
fn only_the_agents_it_aims_at() {
    let h = heat(ONE_HOUR);
    let base = agent(&h);
    let cases: Vec<(Candidate, Why)> = vec![
        (
            Candidate {
                claude: false,
                ..base.clone()
            },
            Why::Harness,
        ),
        (
            Candidate {
                declared: false,
                ..base.clone()
            },
            Why::NotDeclared,
        ),
        (
            Candidate {
                excluded: true,
                ..base.clone()
            },
            Why::Excluded,
        ),
        (
            Candidate {
                archived: true,
                ..base.clone()
            },
            Why::Archived,
        ),
        (
            Candidate {
                elsewhere: true,
                ..base.clone()
            },
            Why::Elsewhere,
        ),
        (
            Candidate {
                session: None,
                ..base.clone()
            },
            Why::NoSession,
        ),
        (
            Candidate {
                heat: None,
                ..base.clone()
            },
            Why::Cold,
        ),
    ];
    for (c, why) in cases {
        assert_eq!(at(&c, T0), Plan::No(why));
    }
    for status in [AgentStatus::Running, AgentStatus::Error] {
        let c = Candidate {
            status,
            ..base.clone()
        };
        assert_eq!(at(&c, T0), Plan::No(Why::Busy), "{status:?}");
    }
    // At rest, its turn over or never run, and waiting for an answer (trial b of ESC-981): warmed.
    for status in [AgentStatus::Done, AgentStatus::Idle, AgentStatus::Waiting] {
        let c = Candidate {
            status,
            ..base.clone()
        };
        assert_eq!(at(&c, T0), Plan::At(T0 + 50 * MIN), "{status:?}");
    }
}

#[test]
fn a_cache_broken_expired_or_untold_is_not_warmed() {
    let mut h = heat(ONE_HOUR);
    h.broken = Some("model".into());
    assert_eq!(at(&agent(&h), T0), Plan::No(Why::Cold));
    let h = heat(ONE_HOUR);
    assert_eq!(at(&agent(&h), T0 + HOUR), Plan::No(Why::Cold));
    let mut h = heat(ONE_HOUR);
    h.ttl = None;
    assert_eq!(at(&agent(&h), T0), Plan::No(Why::Cold));
}

#[test]
fn a_context_too_small_or_near_its_window_is_not_warmed() {
    let mut h = heat(ONE_HOUR);
    h.context = MIN_CONTEXT - 1;
    assert_eq!(at(&agent(&h), T0), Plan::No(Why::Small));
    h.context = MIN_CONTEXT;
    assert_eq!(at(&agent(&h), T0), Plan::At(T0 + 50 * MIN));
    h.context = 170_000;
    assert_eq!(at(&agent(&h), T0), Plan::No(Why::Full));
    h.context = 169_999;
    assert_eq!(at(&agent(&h), T0), Plan::At(T0 + 50 * MIN));
}

#[test]
fn nothing_past_the_quota_nor_while_the_autopilot_waits_for_it() {
    let h = heat(ONE_HOUR);
    let q = |quota: Quota| plan(&agent(&h), &rules(), &quota, &State::default(), T0, DAY);
    assert_eq!(
        q(Quota {
            week: Some(79.0),
            five_hour: Some(10.0),
            paused: false
        }),
        Plan::At(T0 + 50 * MIN)
    );
    assert_eq!(
        q(Quota {
            week: Some(80.0),
            ..Quota::default()
        }),
        Plan::No(Why::Quota)
    );
    assert_eq!(
        q(Quota {
            five_hour: Some(95.0),
            ..Quota::default()
        }),
        Plan::No(Why::Quota)
    );
    assert_eq!(
        q(Quota {
            paused: true,
            ..Quota::default()
        }),
        Plan::No(Why::Paused)
    );
    // « Jusqu'à ce que le quota atteigne » 90 %: 85 % passes.
    let ninety = Rules {
        quota: 90.0,
        ..rules()
    };
    let p = plan(
        &agent(&h),
        &ninety,
        &Quota {
            week: Some(85.0),
            ..Quota::default()
        },
        &State::default(),
        T0,
        DAY,
    );
    assert_eq!(p, Plan::At(T0 + 50 * MIN));
}

#[test]
fn a_warm_up_that_read_too_little_stops_its_agent_until_its_next_turn() {
    assert!(crate::heat::read_enough(90, 9, 1));
    assert!(!crate::heat::read_enough(89, 10, 1));
    assert!(!crate::heat::read_enough(0, 0, 0));
    let mut h = heat(ONE_HOUR);
    h.warm_stopped = true;
    assert_eq!(at(&agent(&h), T0), Plan::No(Why::Stopped));
    // Its next turn warms it anew: `CacheHeat::warmed` makes a new state, without the stop.
    let meta = crate::model::AgentMeta::default();
    let fresh = CacheHeat::warmed(&meta, &crate::heat::Warming::default(), 0, T0);
    assert!(!fresh.warm_stopped && fresh.warmed.is_none());
}

#[test]
fn two_misses_in_a_row_stop_the_account_for_the_day() {
    let s = State::default();
    let h = heat(ONE_HOUR);
    let p = |now: i64, day: &str| plan(&agent(&h), &rules(), &Quota::default(), &s, now, day);
    s.went("acc", DAY, false);
    assert_eq!(p(T0, DAY), Plan::At(T0 + 50 * MIN));
    // A good one between: counted again from nothing.
    s.went("acc", DAY, true);
    s.went("acc", DAY, false);
    assert_eq!(p(T0, DAY), Plan::At(T0 + 50 * MIN));
    s.went("acc", DAY, false);
    assert_eq!(p(T0, DAY), Plan::No(Why::AccountStopped));
    // Another account goes on, and the next day this one too.
    assert!(!s.account_stopped("other", DAY));
    assert_eq!(p(T0, "2027-01-16"), Plan::At(T0 + 50 * MIN));
}

#[test]
fn after_a_restart_a_warm_cache_has_its_calendar_and_an_expired_one_is_not_caught_up() {
    // The state as saved (`AgentMeta::heat`), read again by a new calendar.
    let mut h = heat(ONE_HOUR);
    h.warmed_up(T0 + 50 * MIN, 4);
    let saved = serde_json::to_string(&h).unwrap();
    let back: CacheHeat = serde_json::from_str(&saved).unwrap();
    assert_eq!(back, h);
    assert_eq!(at(&agent(&back), T0 + 70 * MIN), Plan::At(T0 + 100 * MIN));
    // The app closed past its expiry: nothing.
    assert_eq!(at(&agent(&back), T0 + 111 * MIN), Plan::No(Why::Cold));
    // A cache of before ESC-981 reads, without warm-ups.
    let old: CacheHeat =
        serde_json::from_value(json!({ "at": T0, "ttl": 3600, "context": 120000 })).unwrap();
    assert_eq!(at(&agent(&old), T0), Plan::At(T0 + 50 * MIN));
}
