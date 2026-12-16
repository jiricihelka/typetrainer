//! Unit tests for [`super::score`] — the fit math, the history factor,
//! the final metric and the medoid gate, against hand-built logs with
//! exact digraph similarity values (same digraph 1, same target ⅔,
//! same prev ⅓, unrelated 0). Kernel snapshots are always taken AFTER
//! the candidate sequences are interned, so no fit silently skips a
//! situation missing from the φ-row snapshot.

use super::*;
use crate::history::{KeyRecord, ModeTag};
use crate::keyboard::KeyboardProfile;
use crate::sim::sim_features;
use crate::situation::Situation;

const NOW: f64 = 100_000.0;

fn t() -> Tunables {
    Tunables::default()
}

fn attempt(id: &str, text: &str, keys: Vec<KeyRecord>) -> Attempt {
    attempt_at(id, text, keys, NOW as i64)
}

fn attempt_at(id: &str, text: &str, keys: Vec<KeyRecord>, at: i64) -> Attempt {
    let dur_s = keys.last().map_or(0.0, |k| k.at);
    Attempt {
        finished_at: at,
        text_id: id.to_owned(),
        mode: ModeTag::Whole,
        start: 0,
        len: text.chars().count(),
        dur_s,
        wpm: 0.0,
        acc: 0.0,
        keys,
    }
}

/// Keystroke one char per `at`, hits unless `fails[i]` is a real char
/// (then that wrong key is logged first, immediately followed by the
/// hit — the engine's miss/retry shape at the same position).
fn run(times: &[f64], fails: &[char]) -> Vec<KeyRecord> {
    let mut keys = Vec::new();
    for (i, &at) in times.iter().enumerate() {
        if let Some(wrong) = fails.get(i).copied().filter(|&c| c != '\0') {
            keys.push(KeyRecord::wrong(at, i, wrong));
            keys.push(KeyRecord::correct(at + 0.5, i));
        } else {
            keys.push(KeyRecord::correct(at, i));
        }
    }
    keys
}

/// A model that failed twice on `u` after `q` in text `"qu"`.
fn qu_fail_model() -> Model {
    let mut model = Model::new(KeyboardProfile::default_us(), t());
    model.absorb(&attempt("log", "qu", run(&[0.0, 1.0], &['\0', 'x'])), "qu");
    model
}

fn kernel_of(model: &Model) -> Kernel {
    Kernel::with_mode(model, NOW, medoid::Mode::Off)
}

fn sit(prev: Option<char>, target: char) -> Situation {
    Situation { prev, target }
}

fn row(s: Situation) -> crate::sim::SimRow {
    sim_features(&s, &KeyboardProfile::default_us(), 0.0)
}

#[test]
fn band_chars_clamps_to_useful_limits() {
    assert_eq!(band_chars(60, Some(0.2)), 300);
    assert_eq!(band_chars(30, None), 150);
    assert_eq!(band_chars(1, Some(5.0)), BAND_MIN);
    assert_eq!(band_chars(600, Some(0.01)), BAND_MAX);
}

#[test]
fn text_situations_index_and_lookup() {
    let mut model = Model::new(KeyboardProfile::default_us(), t());
    let seqs = TextSituations::build([("a", "qu"), ("b", "ab")], &mut model);
    assert_eq!(seqs.len(), 2);
    assert!(!seqs.is_empty());
    assert_eq!(seqs.get("a").map(<[Option<u32>]>::len), Some(2));
    assert_eq!(seqs.get("nope"), None);
}

#[test]
fn slice_with_the_failed_situation_out_scores_clean_text() {
    let mut model = qu_fail_model();
    let weak = model.seq_of("qu");
    let clean = model.seq_of("az");
    let mut k = kernel_of(&model);
    let (f_weak, _) = k.fit(&weak, 0, 2);
    let (f_clean, _) = k.fit(&clean, 0, 2);
    assert!(f_weak > 0.0, "the failing digraph must score weakness");
    assert_eq!(f_clean, 0.0, "no digraph of az resembles (q,u)");
}

#[test]
fn near_miss_slice_scores_exactly_two_thirds() {
    let mut model = qu_fail_model();
    let exact_seq = model.seq_of("qu");
    let near_seq = model.seq_of("xu"); // same target `u` → sim ⅔
    let none_seq = model.seq_of("az"); // unrelated → 0
    let mut k = kernel_of(&model);
    let (f_exact, _) = k.fit(&exact_seq, 0, 2);
    let (f_near, _) = k.fit(&near_seq, 0, 2);
    let (f_none, _) = k.fit(&none_seq, 0, 2);
    let ratio = f_near / f_exact;
    assert!(
        (ratio - 2.0 / 3.0).abs() < 1e-9,
        "similarity bleed must be exactly ⅔, got {ratio}"
    );
    assert_eq!(f_none, 0.0);
}

#[test]
fn occurrence_count_weighs_by_gamma() {
    // Equal typed length 4: (q,u) once (quaz) vs twice (ququ).
    let mut model = qu_fail_model();
    let once = model.seq_of("quaz");
    let twice = model.seq_of("ququ");
    let tun = *model.tunables();
    let mut k = kernel_of(&model);
    let (f_once, _) = k.fit(&once, 0, 4);
    let (f_twice, _) = k.fit(&twice, 0, 4);
    let ratio = f_twice / f_once;
    let expected = f64::powf(2.0, tun.gamma);
    assert!(
        (ratio - expected).abs() < 1e-9,
        "ω(2)/ω(1) = 2^γ: got {ratio}, want {expected}"
    );
}

#[test]
fn gamma_zero_gives_set_semantics() {
    let mut tun = t();
    tun.gamma = 0.0;
    let mut model = Model::new(KeyboardProfile::default_us(), tun);
    model.absorb(&attempt("log", "qu", run(&[0.0, 1.0], &['\0', 'x'])), "qu");
    let once = model.seq_of("quaz");
    let twice = model.seq_of("ququ");
    let mut k = kernel_of(&model);
    let (f_once, _) = k.fit(&once, 0, 4);
    let (f_twice, _) = k.fit(&twice, 0, 4);
    assert!(f_once > 0.0);
    assert!((f_once - f_twice).abs() < 1e-12, "γ=0 ignores counts");
}

#[test]
fn pure_speed_deficit_boosts_fit_v_only() {
    // All hits; the `u` after `q` costs 5 s while everything else is
    // 0.2 s — the decayed-median baseline stays at the fast speed.
    let mut model = Model::new(KeyboardProfile::default_us(), t());
    model.absorb(
        &attempt("slow", "quaz", run(&[0.0, 5.0, 5.2, 5.4], &[])),
        "quaz",
    );
    for n in 0..6 {
        model.absorb(
            &attempt("fast", "az", run(&[0.0, 0.2], &[])),
            &format!("az{n}"),
        );
    }
    let quaz = model.seq_of("quaz");
    let azaz = model.seq_of("azaz");
    let mut k = kernel_of(&model);
    let (fw, fv) = k.fit(&quaz, 0, 4);
    assert_eq!(fw, 0.0, "hits never add weakness");
    assert!(fv > 0.0, "the slow digraph must show as slowness");
    let (_, fv_other) = k.fit(&azaz, 0, 4);
    assert!(
        fv_other < fv * 1e-9,
        "slowness is similarity-localized: {fv_other:e} vs {fv:e}"
    );
}

#[test]
fn history_factor_settles_boosts_and_cools() {
    let tun = t();
    let none = TextHistory::default();
    assert_eq!(none.factor("x", NOW, &tun), 1.0 + tun.novel_boost);
    assert_eq!(none.visits("x"), 0);

    let long_ago = (NOW - 10_000_000.0) as i64; // ≫ τ_recency
    let settled = TextHistory::from_attempts(std::slice::from_ref(&attempt_at(
        "t",
        "q",
        vec![],
        long_ago,
    )));
    // One visit, long ago: pure settle, no cool-off.
    assert!((settled.factor("t", NOW, &tun) - std::f64::consts::FRAC_1_SQRT_2).abs() < 1e-9);
    assert_eq!(settled.visits("t"), 1);

    let hot = TextHistory::from_attempts(&[
        attempt_at("t", "q", vec![], long_ago),
        attempt_at("t", "q", vec![], NOW as i64),
    ]);
    // Two visits, last one NOW: 3^-0.5 · (1 − RECENCY_BLEND).
    let want = 3.0_f64.powf(-0.5) * (1.0 - RECENCY_BLEND);
    assert!(
        (hot.factor("t", NOW, &tun) - want).abs() < 1e-9,
        "cool-off must apply on top of settling"
    );
    assert_eq!(hot.visits("t"), 2);
}

#[test]
fn cold_start_metric_is_exactly_slider_times_history() {
    let mut model = Model::new(KeyboardProfile::default_us(), t());
    let seqs = TextSituations::build([("a", "qu"), ("b", "az")], &mut model);
    let mut k = kernel_of(&model);
    let cands = [
        Candidate {
            text_id: "a",
            slider: 0.8,
            start: 0,
            len: 2,
        },
        Candidate {
            text_id: "b",
            slider: 1.0,
            start: 0,
            len: 2,
        },
    ];
    let hist = TextHistory::default();
    let scored = selection_weights(&cands, &seqs, &hist, &mut k, NOW);
    assert_eq!(scored.len(), 2);
    for s in &scored {
        assert_eq!(s.need, 0.0, "no events ⇒ no need");
        assert_eq!(s.need_boost, 1.0, "need_max 0 ⇒ boost skipped");
        let want = s.cand.slider * (1.0 + t().novel_boost);
        assert!((s.metric - want).abs() < 1e-12);
    }
}

#[test]
fn gain_boost_reaches_one_plus_gain_at_max_need() {
    let mut model = qu_fail_model();
    let seqs = TextSituations::build([("log", "qu"), ("clean", "az")], &mut model);
    let gain = t().gain;
    let cands = [
        Candidate {
            text_id: "log",
            slider: 1.0,
            start: 0,
            len: 2,
        },
        Candidate {
            text_id: "clean",
            slider: 1.0,
            start: 0,
            len: 2,
        },
    ];
    let hist = TextHistory::default();
    let mut k = kernel_of(&model);
    let scored = selection_weights(&cands, &seqs, &hist, &mut k, NOW);
    let weak = scored
        .iter()
        .find(|s| s.cand.text_id == "log")
        .expect("log scored");
    let clean = scored
        .iter()
        .find(|s| s.cand.text_id == "clean")
        .expect("clean scored");
    assert!(
        (weak.need_boost - (1.0 + gain)).abs() < 1e-9,
        "max need → 1+gain"
    );
    assert_eq!(clean.need_boost, 1.0, "zero need gets no boost");
    assert!(weak.metric > clean.metric);

    let mut k0 = kernel_of(&model);
    k0.set_gain(0.0);
    let zero = selection_weights(&cands, &seqs, &hist, &mut k0, NOW);
    assert!(
        zero.iter().all(|s| (s.need_boost - 1.0).abs() < 1e-12),
        "gain 0 disables the boost entirely"
    );
}

#[test]
fn dominant_factor_names_the_moving_piece() {
    fn c(slider: f64) -> Candidate<'static> {
        Candidate {
            text_id: "x",
            slider,
            start: 0,
            len: 1,
        }
    }
    fn s(cand: Candidate<'static>, need_boost: f64, history: f64) -> ScoredSlice<'static> {
        ScoredSlice {
            cand,
            fit_w: 0.0,
            fit_v: 0.0,
            need: need_boost - 1.0,
            history,
            need_boost,
            metric: cand.slider * history * need_boost,
        }
    }
    assert_eq!(dominant_factor(&s(c(1.0), 1.5, 1.0)), "weaknesses");
    assert_eq!(dominant_factor(&s(c(1.0), 1.0, 2.0)), "novelty");
    assert_eq!(dominant_factor(&s(c(1.0), 1.0, 0.5)), "settling");
    assert_eq!(dominant_factor(&s(c(0.2), 1.0, 1.0)), "sliders");
    assert_eq!(dominant_factor(&s(c(1.0), 1.0, 1.0)), "even");
}

#[test]
fn medoid_engages_matrix() {
    assert!(!medoid::engages(medoid::Mode::Off, usize::MAX, 1));
    assert!(medoid::engages(medoid::Mode::Auto, 2, 1));
    assert!(!medoid::engages(medoid::Mode::Auto, 1, 1));
    assert!(medoid::engages(medoid::Mode::Force, 0, usize::MAX));
    assert_eq!(medoid::call_estimate(3, (4, 5)), 27);
}

#[test]
fn pam_singletons_eps_gate_and_input_guard() {
    // Unrelated digraphs: dissimilarity exactly 1.
    let rows = vec![row(sit(Some('q'), 'u')), row(sit(Some('z'), 'x'))];
    let points = [0, 1];
    let weights = [1.0, 1.0];
    assert!(medoid::pam(&points, &weights[..1], 2, &rows, 1.0).is_none());
    let exact = medoid::pam(&points, &weights, 2, &rows, 0.0).expect("k = n fits");
    assert_eq!(exact.len(), 2);
    assert!(
        exact
            .iter()
            .all(|c| c.radius == 0.0 && c.members.len() == 1)
    );
    assert!(medoid::pam(&points, &weights, 1, &rows, 0.5).is_none());
    let loose = medoid::pam(&points, &weights, 1, &rows, 1.0).expect("eps ≥ radius");
    assert_eq!(loose.len(), 1);
    assert!((loose[0].weight - 2.0).abs() < 1e-12, "cluster weights sum");
    assert_eq!(
        medoid::pam(&[], &[], 1, &rows, 0.5).expect("empty").len(),
        0
    );
}

#[test]
fn pam_partitions_with_consistent_weights_and_radii() {
    // (q,u) and (x,u) are ⅔ similar; (z,x) unrelated to both.
    let rows = vec![
        row(sit(Some('q'), 'u')),
        row(sit(Some('x'), 'u')),
        row(sit(Some('z'), 'x')),
    ];
    let points = [0, 1, 2];
    let weights = [1.0, -0.5, 2.0];
    let clusters = medoid::pam(&points, &weights, 2, &rows, 1.0).expect("eps 1 fits");
    assert_eq!(clusters.len(), 2);
    let members: usize = clusters.iter().map(|c| c.members.len()).sum();
    assert_eq!(members, 3, "every point assigned exactly once");
    let weight: f64 = clusters.iter().map(|c| c.weight).sum();
    assert!((weight - 2.5).abs() < 1e-12, "signed sums preserved");
    assert!(clusters.iter().all(|c| c.radius <= 1.0 + 1e-12));
    // The ⅔ pair is cheap to join: some clustering puts them together.
    let joined = clusters
        .iter()
        .any(|c| c.members.contains(&0) && c.members.contains(&1));
    assert!(joined, "similar points should share a cluster at k = 2");
}

#[test]
fn clustered_fit_equals_exact_on_singleton_sides() {
    // One support point per layer and a 2-situation slice the ε gate
    // resolves to singleton medoids: the clustered path must reproduce
    // the exact fit bit-for-bit.
    let mut model = qu_fail_model();
    let seq = model.seq_of("qu");
    let exact = {
        let mut k = kernel_of(&model);
        k.fit(&seq, 0, 2)
    };
    let forced = {
        let mut k = Kernel::with_mode(&model, NOW, medoid::Mode::Force);
        assert!(k.clustering(), "tiny space clusters at ε = 0.1");
        k.fit(&seq, 0, 2)
    };
    assert!(exact.0 > 0.0);
    assert!(
        (exact.0 - forced.0).abs() < 1e-12 && (exact.1 - forced.1).abs() < 1e-12,
        "singleton clustering must be exact: {exact:?} vs {forced:?}"
    );
}
