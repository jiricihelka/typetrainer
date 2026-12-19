//! Unit tests for [`super::slice_metrics`].

use super::*;
use crate::history::{Attempt, KeyRecord, ModeTag};

fn attempt(keys: Vec<KeyRecord>) -> Attempt {
    Attempt {
        finished_at: 1_000,
        text_id: "books/en/x".to_owned(),
        mode: ModeTag::Whole,
        start: 0,
        len: 20,
        dur_s: 60.0,
        wpm: 24.0,
        acc: 0.5,
        keys,
    }
}

#[test]
fn overlap_is_half_open_and_symmetric() {
    assert!(overlaps((0, 10), (9, 5)));
    assert!(overlaps((9, 5), (0, 10)));
    assert!(
        !overlaps((0, 10), (10, 4)),
        "touching edges are not overlap"
    );
    assert_eq!(shared_chars((0, 10), (5, 20)), 5);
    assert_eq!(shared_chars((0, 10), (10, 4)), 0);
}

#[test]
fn metrics_cover_only_the_in_slice_part_of_the_run() {
    // Two hits before char 10, then nine keys inside: 8 hits, one miss.
    let mut keys = vec![KeyRecord::correct(0.0, 2), KeyRecord::correct(1.0, 4)];
    for i in 0..8 {
        keys.push(KeyRecord::correct(10.0 + f64::from(i as u32) * 4.0, 10 + i));
    }
    keys.push(KeyRecord::wrong(42.0, 12, 'x'));
    let p = partial(&attempt(keys), (10, 10)).expect("keys inside");
    assert_eq!((p.keys, p.correct), (9, 8));
    assert!((p.acc - 8.0 / 9.0).abs() < 1e-9);
    // In-slice time spans 10.0..=42.0 s: (8/5) words per (32/60) min.
    assert!(
        (p.wpm - 3.0).abs() < 1e-9,
        "outside keys never count, got {}",
        p.wpm
    );
    assert_eq!(p.in_chars, 10);
}

#[test]
fn a_run_that_never_touched_the_slice_is_not_measurable() {
    let keys = vec![KeyRecord::correct(0.0, 1), KeyRecord::correct(5.0, 2)];
    assert_eq!(partial(&attempt(keys), (12, 5)), None);
}

#[test]
fn a_keylog_free_run_falls_back_to_its_stored_values() {
    let p = partial(&attempt(vec![]), (10, 10)).expect("stored values stand");
    assert_eq!(p.wpm, 24.0);
    assert!((p.acc - 0.5).abs() < 1e-9);
    assert_eq!(p.keys, 0);
    assert_eq!(p.in_chars, 10);
}

#[test]
fn a_lone_in_slice_key_takes_the_runs_pace() {
    // 3 logged keys over 60 s → 20 s per key on average; the lone
    // inside key is a hit: (1/5) words per (20/60) min.
    let keys = vec![
        KeyRecord::correct(0.0, 1),
        KeyRecord::correct(20.0, 12),
        KeyRecord::wrong(40.0, 3, 'x'),
    ];
    let p = partial(&attempt(keys), (10, 10)).expect("one key inside");
    assert_eq!((p.keys, p.correct), (1, 1));
    assert!((p.wpm - 0.6).abs() < 1e-9, "got {}", p.wpm);
    assert!((p.acc - 1.0).abs() < 1e-9);
}

#[test]
fn retries_inside_the_slice_count_like_every_other_key() {
    // Backspace dance at one position: three logged keys, one hit.
    let keys = vec![
        KeyRecord::wrong(1.0, 11, 'q'),
        KeyRecord::wrong(2.0, 11, 'w'),
        KeyRecord::correct(3.0, 11),
    ];
    let p = partial(&attempt(keys), (10, 5)).expect("keys inside");
    assert_eq!((p.keys, p.correct), (3, 1));
    assert!((p.acc - 1.0 / 3.0).abs() < 1e-9);
    assert!((p.wpm - 6.0).abs() < 1e-9, "1 correct over 2 s = 6 wpm");
}
