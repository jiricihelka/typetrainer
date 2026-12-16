//! Unit tests for [`super::attribution`] — the fused context→situation
//! walk: whitespace and slice filtering, absolute times, and the
//! `SitId`-sequence helpers slice scoring builds on.

use super::*;
use crate::history::{Attempt, KeyRecord, ModeTag};
use crate::situation::Situational;

fn profile() -> KeyboardProfile {
    KeyboardProfile::default_us()
}

/// Whole-text attempt over `text` whose clock ran `dur_s` and finished
/// at `finished_at`, with the given `(at, pos, ok[, typed])` log.
fn attempt(text: &str, finished_at: i64, dur_s: f64, keys: Vec<KeyRecord>) -> Attempt {
    Attempt {
        finished_at,
        text_id: "t/e/x".to_owned(),
        mode: ModeTag::Whole,
        start: 0,
        len: text.chars().count(),
        dur_s,
        wpm: 0.0,
        acc: 0.0,
        keys,
    }
}

#[test]
fn events_skip_whitespace_and_stamp_absolute_time() {
    // "qu u": the space keystroke is logged but never modeled; the trial
    // started at finished_at - dur_s, so key times shift accordingly.
    let text = "qu u";
    let keys = vec![
        KeyRecord::correct(0.5, 0),
        KeyRecord::correct(1.0, 1),
        KeyRecord::correct(1.4, 2),
        KeyRecord::correct(1.9, 3),
    ];
    let a = attempt(text, 1_000, 2.0, keys);
    let mut store = Situational::new();
    let evs = events(&a, text, &profile(), &mut store);

    assert_eq!(evs.len(), 3, "the whitespace keystroke vanishes");
    assert!(evs.iter().all(|e| e.ok));
    assert_eq!(evs[0].t, 998.0 + 0.5, "absolute unix time");
    assert!((evs[1].t - (998.0 + 1.0)).abs() < 1e-9);
    assert_eq!(
        evs[0].sit,
        store.intern(crate::situation::Situation {
            prev: None,
            target: 'q'
        })
    );
    assert_eq!(store.len(), 3, "∅|q, q|u, u|u — the space is no situation");
}

#[test]
fn events_keep_only_the_practiced_slice() {
    let text = "abcd";
    let keys = (0..4).map(|i| KeyRecord::correct(i as f64, i)).collect();
    let mut a = attempt(text, 1_000, 4.0, keys);
    a.start = 1;
    a.len = 2; // practiced "bc"
    let mut store = Situational::new();
    let evs = events(&a, text, &profile(), &mut store);
    assert_eq!(evs.len(), 2, "only positions 1 and 2");
    assert_eq!(store.len(), 2, "a|b and b|c — contexts still whole-text");
    let ids: Vec<_> = evs.iter().map(|e| e.sit).collect();
    assert_ne!(ids[0], ids[1]);
}

#[test]
fn zero_len_slice_is_read_as_whole_text() {
    // Defensive path for hand-edited or pre-slicing lines (start/len = 0).
    let text = "ab";
    let keys = vec![KeyRecord::correct(0.1, 0), KeyRecord::correct(0.2, 1)];
    let mut a = attempt(text, 1_000, 1.0, keys);
    a.start = 0;
    a.len = 0;
    let mut store = Situational::new();
    assert_eq!(events(&a, text, &profile(), &mut store).len(), 2);
}

#[test]
fn imp_and_latency_carry_through() {
    // Two consecutive misses: the second is a stumble (imp 2.0); the
    // first keeps its within-trial latency chain.
    let text = "qu";
    let keys = vec![KeyRecord::wrong(1.0, 0, 'x'), KeyRecord::wrong(1.3, 1, 'y')];
    let a = attempt(text, 1_000, 1.3, keys);
    let mut store = Situational::new();
    let evs = events(&a, text, &profile(), &mut store);
    assert_eq!(evs[0].imp, 1.0, "first miss: no earlier failure");
    assert_eq!(evs[1].imp, 2.0, "miss right after a miss stumbles");
    assert_eq!(evs[0].latency, None);
    assert!((evs[1].latency.expect("delta") - 0.3).abs() < 1e-9);
    assert!(evs.iter().all(|e| !e.ok));
}

#[test]
fn sit_sequence_marks_whitespace_without_interning_it() {
    let text = "qu qu";
    let mut store = Situational::new();
    let seq = sit_sequence(text, &profile(), &mut store);
    assert_eq!(seq.len(), 5);
    assert_eq!(seq[2], None, "the space has no situation");
    assert_eq!(
        seq[0], seq[3],
        "both q are word-start ∅|q (space prev folds)"
    );
    assert_eq!(seq[1], seq[4], "both u are q|u");
    assert_eq!(store.len(), 2, "only the two digraphs were interned");
}

#[test]
fn sit_counts_tallies_a_range_in_first_seen_order() {
    let text = "qu qu";
    let mut store = Situational::new();
    let seq = sit_sequence(text, &profile(), &mut store);
    assert_eq!(
        sit_counts(&seq, 0, seq.len()),
        vec![(seq[0].expect("q"), 2), (seq[1].expect("u"), 2)]
    );
    // Slice-local counting: chars 1..5 ("u qu") — u twice (folds into
    // the first-seen entry), q once, the space uncounted.
    assert_eq!(
        sit_counts(&seq, 1, 4),
        vec![(seq[1].expect("u"), 2), (seq[3].expect("q"), 1)]
    );
}

#[test]
fn typed_len_counts_modeled_chars() {
    let text = "qu\n\nthe";
    let mut store = Situational::new();
    let seq = sit_sequence(text, &profile(), &mut store);
    assert_eq!(typed_len(&seq, 0, seq.len()), 5, "5 letters, 3 whitespace");
    assert_eq!(typed_len(&seq, 0, 3), 2, "slice 'qu\\n'");
    assert_eq!(typed_len(&seq, 0, 100), 5, "overlong len clips");
}
