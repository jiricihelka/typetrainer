//! Unit tests for [`super::aggregate`] — synthetic logs with exact
//! bucket boundaries (the render-fixture lesson applies here too: cover
//! empty buckets and out-of-window lines, not just the happy path).

use super::*;
use crate::history::{Attempt, ModeTag};

fn attempt(id: &str, finished_at: f64, wpm: f64, acc: f64) -> Attempt {
    Attempt {
        finished_at: finished_at as i64,
        text_id: id.to_owned(),
        mode: ModeTag::Whole,
        start: 0,
        len: 0,
        dur_s: 60.0,
        wpm,
        acc,
        keys: Vec::new(),
    }
}

#[test]
fn by_text_rolls_up_and_orders_by_recency() {
    let log = [
        attempt("songs/en/annie", 100.0, 30.0, 0.9),
        attempt("books/en/dune", 200.0, 40.0, 0.8),
        attempt("songs/en/annie", 300.0, 50.0, 1.0),
    ];
    let stats = by_text(&log);
    assert_eq!(stats.len(), 2);
    assert_eq!(stats[0].text_id, "songs/en/annie", "last seen 300");
    assert_eq!(stats[0].attempts, 2);
    assert!((stats[0].best_wpm - 50.0).abs() < 1e-9);
    assert!((stats[0].avg_wpm - 40.0).abs() < 1e-9);
    assert!((stats[0].avg_acc - 0.95).abs() < 1e-9);
    assert_eq!(stats[0].last_seen, 300);
    assert_eq!(stats[1].text_id, "books/en/dune");
}

#[test]
fn by_text_on_an_empty_log_is_empty() {
    assert_eq!(by_text(&[]), Vec::new());
}

#[test]
fn by_category_splits_the_id_on_the_first_segment() {
    let log = [
        attempt("songs/en/annie", 100.0, 30.0, 0.9),
        attempt("songs/de/haiku", 110.0, 20.0, 0.7),
        attempt("books/en/dune", 200.0, 40.0, 0.8),
        attempt("weird-id", 210.0, 10.0, 0.5),
    ];
    let stats = by_category(&log);
    assert_eq!(stats.len(), 3);
    assert_eq!(stats[0].category, "songs", "most attempts first");
    assert_eq!(stats[0].attempts, 2);
    assert!((stats[0].best_wpm - 30.0).abs() < 1e-9);
    assert!((stats[0].avg_wpm - 25.0).abs() < 1e-9);
    // A malformed id is its own category, never a panic and never lost.
    assert_eq!(stats[2].category, "weird-id");
}

#[test]
fn weekly_buckets_by_finish_time_newest_first() {
    let now = 100.0 * WEEK;
    let log = [
        attempt("a/x/this_week", now - 10.0, 30.0, 0.9),
        attempt("a/x/also_this_week", now - WEEK - 1.0, 50.0, 1.0),
        attempt("a/x/last_week", now - WEEK - 5.0, 10.0, 0.5),
        attempt("a/x/two_weeks", now - 2.0 * WEEK - 5.0, 20.0, 0.7),
        attempt("a/x/ancient", now - 40.0 * WEEK, 99.0, 1.0),
        attempt("a/x/future_skew", now + 50.0, 12.0, 0.4),
    ];
    let trend = weekly(&log, now, 3);
    assert_eq!(trend.len(), 3, "empty weeks are kept for the x-axis");

    assert_eq!(trend[0].age_weeks, 0);
    assert_eq!(trend[0].attempts, 2, "this week + the clock-skew line");
    assert!((trend[0].best_wpm - 30.0).abs() < 1e-9);
    assert!((trend[0].avg_wpm - 21.0).abs() < 1e-9);

    assert_eq!(trend[1].age_weeks, 1);
    assert_eq!(trend[1].attempts, 2);
    assert!((trend[1].best_wpm - 50.0).abs() < 1e-9);

    assert_eq!(trend[2].age_weeks, 2);
    assert_eq!(trend[2].attempts, 1);

    assert_eq!(weekly(&[], now, 2).len(), 2);
    let empty = &weekly(&[], now, 2)[0];
    assert_eq!(empty.attempts, 0);
    assert_eq!(empty.avg_wpm, 0.0, "empty buckets read as zero, not NaN");
}

#[test]
fn exact_week_boundary_belongs_to_the_older_week() {
    let now = 10.0 * WEEK;
    let trend = weekly(&[attempt("a/x/bound", now - WEEK, 10.0, 1.0)], now, 2);
    assert_eq!(trend[1].attempts, 1, "age == WEEK rounds into week 1");
    assert_eq!(trend[0].attempts, 0);
}
