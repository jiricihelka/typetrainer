//! Unit tests for [`super::model`] — both layers against hand-built
//! logs with exact arithmetic: the decay-weighted median baseline,
//! failure compounding with κ damping, similarity smear, and the
//! slowness fit against the user's own reference speed. Event times are
//! placed so ages are exact integers — `decay()` is re-evaluated here
//! for the expected values, keeping assertions to float noise.

use super::*;
use crate::history::{KeyRecord, ModeTag};

const NOW: f64 = 1_000.0;

fn t() -> Tunables {
    Tunables::default()
}

/// Whole-text trial over `text` finishing at `NOW`, clock = last key.
fn trial(text: &str, keys: Vec<KeyRecord>) -> Attempt {
    let dur_s = keys.last().map_or(0.0, |k| k.at);
    Attempt {
        finished_at: NOW as i64,
        text_id: format!("t/e/{text}"),
        mode: ModeTag::Whole,
        start: 0,
        len: text.chars().count(),
        dur_s,
        wpm: 0.0,
        acc: 0.0,
        keys,
    }
}

fn model_of(trials: &[(&str, Vec<KeyRecord>)]) -> Model {
    let mut model = Model::new(KeyboardProfile::default_us(), t());
    for (text, keys) in trials {
        model.absorb(&trial(text, keys.clone()), text);
    }
    model
}

fn sit(prev: Option<char>, target: char) -> Situation {
    Situation { prev, target }
}

/// All-key log hitting every char of `text` once, one keystroke/second
/// from t=0 — steady 1.0 s latency for every key but the first.
fn clean_run(text: &str) -> Vec<KeyRecord> {
    (0..text.chars().count())
        .map(|i| KeyRecord::correct(i as f64, i))
        .collect()
}

/// The weakest stat for `s`, or an assertion failure naming it.
fn stat(stats: &[SituationStat], s: Situation) -> &SituationStat {
    stats
        .iter()
        .find(|x| x.situation == s)
        .unwrap_or_else(|| panic!("{} ranked: {:?}", s, names(stats)))
}

fn names(stats: &[SituationStat]) -> Vec<String> {
    stats
        .iter()
        .map(|s| format!("{}:{:.3}", s.situation, s.need))
        .collect()
}

#[test]
fn baseline_is_the_median_not_the_thinking_pause() {
    // Eight 0.2 s keystrokes and one 30.4 s pause: the mean is 3.6 s,
    // the median (the plan's choice) stays at the user's real speed.
    let mut keys: Vec<KeyRecord> = (0..9)
        .map(|i| KeyRecord::correct(1.0 + i as f64 * 0.2, i))
        .collect();
    keys.push(KeyRecord::correct(33.0, 9)); // the pause
    let text = "a".repeat(10);
    let model = model_of(&[(&text, keys)]);
    let base = model.baseline(NOW).expect("latency samples exist");
    assert!(
        (base - 0.2).abs() < 1e-9,
        "median ignores the outlier: {base}"
    );
}

#[test]
fn baseline_needs_correct_latency_samples() {
    let one_key = vec![KeyRecord::correct(5.0, 0)];
    let model = model_of(&[("a", one_key)]);
    assert_eq!(
        model.baseline(NOW),
        None,
        "the first key of a trial has no latency"
    );
    let empty = Model::new(KeyboardProfile::default_us(), t());
    assert_eq!(empty.baseline(NOW), None);
    assert_eq!(empty.weakest(NOW, 10), Vec::new());
}

#[test]
fn steady_runs_create_no_ranking_at_all() {
    // All correct, exactly the baseline speed: W damps to −κ (dropped),
    // V is zero by definition — nothing to practice.
    let model = model_of(&[("ab", clean_run("ab")), ("cd", clean_run("cd"))]);
    assert_eq!(model.baseline(NOW), Some(1.0));
    assert_eq!(model.weakest(NOW, 10), Vec::new());
}

#[test]
fn repeated_failures_compound_and_hits_damp() {
    // "qu": miss, miss (a stumble, imp 2), hit. Ages 2, 1, 0 s.
    let keys = vec![
        KeyRecord::wrong(11.0, 1, 'y'),
        KeyRecord::wrong(12.0, 1, 'y'),
        KeyRecord::correct(13.0, 1),
    ];
    let model = model_of(&[("qu", keys)]);
    let stats = model.weakest(NOW, 10);
    assert_eq!(stats.len(), 1, "only q|u was ever typed");
    let u = stat(&stats, sit(Some('q'), 'u'));
    let expected =
        1.0 * decay(2.0, t().tau) + 2.0 * decay(1.0, t().tau) - t().kappa * decay(0.0, t().tau);
    assert!(
        (u.w - expected).abs() < 1e-5,
        "1 + 2 (stumble) − 0.7 damp: expected {expected}, got {}",
        u.w
    );
    assert!(u.w > 2.2, "the double-weighted stumble compounds: {}", u.w);
    assert_eq!((u.fail, u.ok), (2, 1));
    assert_eq!(u.v, 0.0, "the hit is exactly at baseline speed");
    assert!((u.need - u.w).abs() < 1e-12);
}

#[test]
fn weakness_smears_over_similar_situations_by_exactly_one_third() {
    // q|u miss + q|z miss: sharing the prev, each picks up ⅔ of the
    // other's impulse; the word-start ∅|q hits share nothing with them
    // (different target) and drop out damped.
    let qu = vec![KeyRecord::correct(10.0, 0), KeyRecord::wrong(11.0, 1, 'y')];
    let qz = vec![KeyRecord::correct(20.0, 0), KeyRecord::wrong(21.0, 1, 'x')];
    let model = model_of(&[("qu", qu), ("qz", qz)]);
    let stats = model.weakest(NOW, 20);
    for s in [sit(Some('q'), 'u'), sit(Some('q'), 'z')] {
        let x = stat(&stats, s);
        let expected = 1.0 + 1.0 / 3.0; // self miss + ⅓ of the sibling
        assert!(
            (x.w - expected).abs() < 1e-5,
            "smeared W of {s}: expected {expected}, got {}",
            x.w
        );
    }
    assert!(
        stats
            .iter()
            .find(|x| x.situation == sit(None, 'q'))
            .is_none_or(|s| s.need <= 1e-9),
        "the damped ∅|q cannot outrank the misses"
    );
}

#[test]
fn slow_but_correct_keystrokes_drive_only_v() {
    // Warm run sets R = 1 s; then one 6.0 s hit on the b of "ab":
    // d = 5 lands entirely in V — W stays negative, need is pure V.
    let warm = clean_run("abababab");
    let slow = vec![KeyRecord::correct(10.0, 0), KeyRecord::correct(16.0, 1)];
    let model = model_of(&[("abababab", warm), ("ab", slow)]);
    assert_eq!(model.baseline(NOW), Some(1.0));
    let stats = model.weakest(NOW, 20);
    let b = stat(&stats, sit(Some('a'), 'b'));
    assert!(
        (b.v - 5.0).abs() < 1e-5,
        "d = 6/1 − 1 = 5 (age-0 decay): got {}",
        b.v
    );
    assert!(b.w < 0.0, "a correct keystroke cannot create W: {}", b.w);
    assert!((b.need - b.v).abs() < 1e-5, "need is pure V here");
    assert!(b.lat_ratio.expect("measured") > 1.9, "lat/R ≫ 1");
    // Siblings of the warm run never enter the ranking, and nothing
    // else picked up V (the kernel shares nothing between a|b and b|a).
    assert!(
        stats
            .iter()
            .all(|s| s.situation == sit(Some('a'), 'b') || s.v == 0.0)
    );
}

#[test]
fn ranking_adds_speed_gain_weight() {
    // Equal-ish failures, but one sits on a slow keystroke: with
    // speed_gain = 2, `need = max(0,W) + 2·max(0,V)` sends it first.
    let tun = Tunables {
        speed_gain: 2.0,
        ..t()
    };
    let mut model = Model::new(KeyboardProfile::default_us(), tun);
    for (text, keys) in [
        ("abab", clean_run("abab")), // sets R = 1 s
        (
            "qu",
            vec![KeyRecord::correct(10.0, 0), KeyRecord::wrong(11.0, 1, 'y')],
        ),
        (
            "az",
            vec![
                KeyRecord::correct(10.0, 0),
                KeyRecord::correct(14.0, 1),    // slow hit on z first…
                KeyRecord::wrong(14.5, 1, 'x'), // …then the miss
            ],
        ),
    ] {
        model.absorb(&trial(text, keys), text);
    }
    let stats = model.weakest(NOW, 20);
    let u = stat(&stats, sit(Some('q'), 'u'));
    let z = stat(&stats, sit(Some('a'), 'z'));
    assert!(z.v > 0.0 && u.v == 0.0, "only the 4 s keystroke is slow");
    assert_eq!(
        stats.first().map(|s| s.situation),
        Some(sit(Some('a'), 'z')),
        "slow stumble leads: {:?}",
        names(&stats)
    );
    for s in &stats {
        assert!(
            (s.need - (s.w.max(0.0) + tun.speed_gain * s.v.max(0.0))).abs() < 1e-12,
            "need formula on {}",
            s.situation
        );
    }
}

#[test]
fn old_events_decay_out_of_the_ranking() {
    // One failure, evaluated long after: past the cutoff window the
    // situation drops out entirely (bounds the working set on load).
    let mut model = Model::new(KeyboardProfile::default_us(), t());
    model.absorb(&trial("qu", vec![KeyRecord::wrong(10.0, 1, 'y')]), "qu");
    // The trial finished at NOW… shift the *evaluation* clock instead.
    assert_eq!(model.weakest(NOW, 10).len(), 1, "recent: the miss shows");
    let stale = model.weakest(NOW + 8.0 * t().tau, 10);
    assert!(
        stale.is_empty(),
        "8 τ of decay is past the cutoff: {stale:?}"
    );
}

#[test]
fn weakest_respects_the_limit_and_orders_by_need() {
    let keys = vec![
        KeyRecord::wrong(1.0, 0, 'x'),
        KeyRecord::wrong(2.0, 1, 'y'),
        KeyRecord::wrong(3.0, 2, 'z'),
    ];
    let model = model_of(&[("quz", keys)]);
    let all = model.weakest(NOW, 99);
    let top2 = model.weakest(NOW, 2);
    assert_eq!(top2.len(), 2);
    assert_eq!(top2[0].situation, all[0].situation);
    assert_eq!(top2[1].situation, all[1].situation);
    assert!(all.windows(2).all(|w| w[0].need >= w[1].need));
}

#[test]
fn weighted_median_edges() {
    assert_eq!(weighted_median(&mut []), None);
    assert_eq!(weighted_median(&mut [(1.0, 0.0)]), None, "zero weight");
    assert_eq!(weighted_median(&mut [(7.0, 2.0)]), Some(7.0));
    let mut both = [(1.0, 1.0), (9.0, 1.0)];
    assert_eq!(weighted_median(&mut both), Some(1.0), "lower middle");
    let mut tilted = [(1.0, 1.0), (9.0, 3.0)];
    assert_eq!(weighted_median(&mut tilted), Some(9.0));
}

#[test]
fn decay_floor_and_negative_age() {
    assert_eq!(decay(-5.0, 10.0), 1.0, "clock skew weighs full");
    assert_eq!(decay(0.0, 10.0), 1.0);
    assert_eq!(decay(8.0 * t().tau, t().tau), 0.0, "below cutoff");
    assert!(decay(0.5 * t().tau, t().tau) > 0.0);
}

#[test]
fn train_skips_attempts_whose_text_is_gone() {
    let attempts = vec![
        trial("qu", vec![KeyRecord::wrong(5.0, 1, 'y')]),
        trial("gone", vec![KeyRecord::wrong(5.0, 0, 'y')]),
    ];
    let model = Model::train(
        &attempts,
        |id| (id != "t/e/gone").then_some("qu"),
        KeyboardProfile::default_us(),
        t(),
    );
    assert_eq!(model.events().len(), 1, "the orphaned trial is skipped");
    assert_eq!(model.store().len(), 1);
}
