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

/// A slice with the two shape terms the app would hand over for it.
fn shape(text_id: &'static str, length: f64, difficulty: f64) -> Candidate<'static> {
    Candidate {
        text_id,
        kind: Kind::Prose,
        length,
        difficulty,
        damp: 1.0,
        start: 0,
        len: 2,
    }
}

/// The same slice as a *code* candidate — its kind's profile and pool then
/// decide its terms, not the prose majority's.
fn shape_code(text_id: &'static str) -> Candidate<'static> {
    Candidate {
        kind: Kind::Code,
        ..shape(text_id, 0.0, 0.0)
    }
}

/// The same slice carrying a requirement damper (`shape` is undamped).
fn damped(mut c: Candidate<'static>, damp: f64) -> Candidate<'static> {
    c.damp = damp;
    c
}

#[test]
fn cold_pool_adds_the_shape_terms_onto_a_base_of_one() {
    let mut model = Model::new(KeyboardProfile::default_us(), t());
    let seqs = TextSituations::build([("a", "qu"), ("b", "az")], &mut model);
    let mut k = kernel_of(&model);
    k.set_prefs(Prefs {
        weak: 1.0,
        speed: 1.0,
        nov: 1.0,
    });
    let cands = [shape("a", 0.8, 0.2), shape("b", 0.0, 0.0)];
    let scored = selection_weights(&cands, &seqs, &TextHistory::default(), &mut k, NOW);
    assert_eq!(scored.len(), 2);
    for s in &scored {
        assert_eq!(s.need, 0.0, "no attempts ⇒ no fit ⇒ no need");
        assert_eq!(s.terms.weak, 0.0);
        assert_eq!(s.terms.speed, 0.0);
        assert!(
            (s.cool - (1.0 + t().novel_boost)).abs() < 1e-12,
            "never tried: the full novel boost"
        );
        assert!(
            (s.terms.nov - 1.0).abs() < 1e-12,
            "a pool nobody has visited normalizes to one constant, so no pull"
        );
    }
    assert_eq!(scored[0].metric, 6.0, "2 · (1 + 0.8 + 0.2 + 1)");
    assert_eq!(scored[1].metric, 4.0, "2 · (1 + 0 + 0 + 1)");
}

#[test]
fn a_requirement_miss_is_crushing_but_never_zero() {
    let mut model = Model::new(KeyboardProfile::default_us(), t());
    let seqs = TextSituations::build([("near", "qu"), ("far", "az")], &mut model);
    let mut k = kernel_of(&model);
    // A requirement at its target contributes its whole weight (2.5); a slice
    // out of reach contributes the 0 its falloff underflowed to — and pays
    // the requirement damper for it, which the app computed as 0.05.
    let cands = [
        shape("near", 2.5, 0.0),
        damped(shape("far", 0.0, 0.0), 0.05),
    ];
    let scored = selection_weights(&cands, &seqs, &TextHistory::default(), &mut k, NOW);
    let (hit, miss) = (scored[0].metric, scored[1].metric);
    assert!(hit > miss, "a criterion hit outranks a miss");
    assert!(
        miss > 0.0,
        "a slice missing every criterion is never excluded"
    );
    assert!(
        hit / miss > 40.0,
        "the additive term alone was 3.5×; with the damper the gap is wide: \
         {hit} vs {miss}"
    );
}

#[test]
fn one_hit_outranks_a_mass_of_damped_misses() {
    // The owner complaint (2026-12-17) at the metric level: twenty far
    // 200+-word slices out-massed one on-target slice, because the additive
    // requirement term is one voice against twenty summed weights. Damped,
    // the lone hit outweighs the whole miss mass.
    let mut model = Model::new(KeyboardProfile::default_us(), t());
    let seqs = TextSituations::build([("a", "qu"), ("b", "az")], &mut model);
    let mut k = kernel_of(&model);
    k.set_prefs(Prefs {
        weak: 0.0,
        speed: 0.0,
        nov: 1.0,
    });
    let miss = damped(shape("b", 0.0, 0.0), 0.05);
    let cands: Vec<Candidate<'static>> = std::iter::once(shape("a", 2.5, 0.0))
        .chain(std::iter::repeat_n(miss, 20))
        .collect();
    let scored = selection_weights(&cands, &seqs, &TextHistory::default(), &mut k, NOW);
    let hit = scored[0].metric;
    let pool: f64 = scored[1..].iter().map(|s| s.metric).sum();
    assert!(
        hit > pool,
        "one hit outweighs twenty misses: {hit} vs {pool}"
    );
}

#[test]
fn every_criterion_off_leaves_the_history_sampler() {
    let mut model = qu_fail_model();
    let seqs = TextSituations::build([("log", "qu"), ("clean", "az")], &mut model);
    let mut k = kernel_of(&model);
    k.set_prefs(Prefs::default());
    let cands = [shape("log", 0.0, 0.0), shape("clean", 0.0, 0.0)];
    let scored = selection_weights(&cands, &seqs, &TextHistory::default(), &mut k, NOW);
    for s in &scored {
        assert_eq!(s.terms.total(), 0.0, "no row on, nothing added");
        assert!(
            (s.metric - s.cool).abs() < 1e-12,
            "the dart is the history sampler it was before criteria existed"
        );
    }
}

#[test]
fn each_layer_normalizes_over_its_own_max() {
    let mut model = qu_fail_model();
    let seqs = TextSituations::build([("log", "qu"), ("clean", "az")], &mut model);
    let hist = TextHistory::default();
    let cands = [shape("log", 0.0, 0.0), shape("clean", 0.0, 0.0)];

    let mut kw = kernel_of(&model);
    kw.set_prefs(Prefs {
        weak: 2.5,
        speed: 1.0,
        nov: 0.0,
    });
    let scored = selection_weights(&cands, &seqs, &hist, &mut kw, NOW);
    let worst = scored
        .iter()
        .max_by(|a, b| a.fit_w.total_cmp(&b.fit_w))
        .expect("two candidates");
    assert!(worst.fit_w > 0.0, "the logged miss is the pool's worst");
    assert!(
        (worst.terms.weak - 2.5).abs() < 1e-9,
        "the worst slice gets the weakness row's full weight"
    );
    // Each term is its layer's fit over THAT layer's maximum, so the two
    // layers cannot crowd each other out however different their scales are.
    let max_w = scored.iter().map(|s| s.fit_w).fold(0.0_f64, f64::max);
    let max_v = scored.iter().map(|s| s.fit_v).fold(0.0_f64, f64::max);
    for s in &scored {
        let want_w = if max_w > 0.0 {
            2.5 * s.fit_w / max_w
        } else {
            0.0
        };
        let want_v = if max_v > 0.0 {
            1.0 * s.fit_v / max_v
        } else {
            0.0
        };
        assert!((s.terms.weak - want_w).abs() < 1e-12, "weakness over max W");
        assert!((s.terms.speed - want_v).abs() < 1e-12, "speed over max V");
    }
}

#[test]
fn model_rows_off_never_ask_the_kernel() {
    let mut model = qu_fail_model();
    let seqs = TextSituations::build([("log", "qu"), ("clean", "az")], &mut model);
    let hist = TextHistory::default();
    let cands = [shape("log", 0.0, 0.0), shape("clean", 0.0, 0.0)];

    let mut on = kernel_of(&model);
    on.set_prefs(Prefs {
        weak: 1.0,
        speed: 0.0,
        nov: 0.0,
    });
    let fitted = selection_weights(&cands, &seqs, &hist, &mut on, NOW);
    assert!(
        fitted.iter().any(|s| s.fit_w > 0.0),
        "the weakness row makes the fit happen"
    );

    let mut off = kernel_of(&model);
    off.set_prefs(Prefs {
        weak: 0.0,
        speed: 0.0,
        nov: 1.0,
    });
    let skipped = selection_weights(&cands, &seqs, &hist, &mut off, NOW);
    assert!(
        skipped.iter().all(|s| s.fit_w == 0.0 && s.fit_v == 0.0),
        "with both fit rows off the kernel is not asked at all"
    );
    assert!(
        skipped.iter().all(|s| s.need == 0.0),
        "and nothing is ranked by a need nobody sees"
    );
}

#[test]
fn dominant_factor_names_the_winning_row() {
    fn scored(terms: Terms, cool: f64) -> ScoredSlice<'static> {
        ScoredSlice {
            cand: shape("x", terms.length, terms.difficulty),
            fit_w: 0.0,
            fit_v: 0.0,
            need: 0.0,
            cool,
            terms,
            metric: cool * (1.0 + terms.total()),
        }
    }
    let none = Terms::default();
    assert_eq!(
        dominant_factor(&scored(
            Terms {
                length: 0.4,
                difficulty: 0.1,
                weak: 0.2,
                ..Terms::default()
            },
            1.0
        )),
        "length"
    );
    assert_eq!(
        dominant_factor(&scored(
            Terms {
                difficulty: 0.9,
                weak: 0.2,
                ..none
            },
            1.0
        )),
        "difficulty"
    );
    assert_eq!(
        dominant_factor(&scored(Terms { weak: 2.5, ..none }, 1.0)),
        "weakness"
    );
    assert_eq!(
        dominant_factor(&scored(
            Terms {
                speed: 1.0,
                nov: 0.5,
                ..none
            },
            1.0
        )),
        "speed"
    );
    assert_eq!(
        dominant_factor(&scored(Terms { nov: 1.0, ..none }, 0.5)),
        "novelty",
        "a row wins over the history factor it outranks"
    );
    // Nothing on: the text's own history is the only reason it was picked.
    assert_eq!(dominant_factor(&scored(none, 2.0)), "novelty");
    assert_eq!(dominant_factor(&scored(none, 0.5)), "settling");
    assert_eq!(dominant_factor(&scored(none, 1.0)), "even");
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

#[test]
fn a_kinds_rows_pull_only_that_kind() {
    // `log` (prose) and `src` (code) both carry the logged `qu` miss; the
    // prose weakness row is loud, the code one off. The code slice then gets
    // no weakness term at all — the profiles do not bleed into each other.
    // The code profile keeps a speed row on, so this test isolates the
    // *weighting* per kind from the fit gating (tested separately).
    let mut model = qu_fail_model();
    let seqs = TextSituations::build([("log", "qu"), ("src", "qu")], &mut model);
    let mut k = kernel_of(&model);
    k.set_prefs(Prefs {
        weak: 2.5,
        speed: 0.0,
        nov: 0.0,
    });
    k.set_kind_prefs(
        Kind::Code,
        Prefs {
            weak: 0.0,
            speed: 1.0,
            nov: 0.0,
        },
    );
    let cands = [shape("log", 0.0, 0.0), shape_code("src")];
    let scored = selection_weights(&cands, &seqs, &TextHistory::default(), &mut k, NOW);
    let (prose, code) = (&scored[0], &scored[1]);
    assert!(
        prose.fit_w > 0.0 && code.fit_w > 0.0,
        "the code kind asks the kernel (its speed row is on) and both miss alike"
    );
    assert!(
        (prose.terms.weak - 2.5).abs() < 1e-9,
        "the prose row speaks at full weight within its kind"
    );
    assert_eq!(
        code.terms.weak, 0.0,
        "the code weakness row is off, so the term is 0"
    );
    assert!(
        code.metric < prose.metric,
        "and the code slice is not pulled"
    );
}

#[test]
fn each_kind_normalizes_over_its_own_maximum() {
    // One shared pool maximum would divide the lone code slice by the prose
    // pool's worst; with per-kind maxima each kind's worst slice gets its
    // row's full weight — the weight means the same strength on both sides.
    let mut model = qu_fail_model();
    let seqs = TextSituations::build([("log", "qu"), ("mid", "qu"), ("src", "qu")], &mut model);
    let mut k = kernel_of(&model);
    k.set_prefs(Prefs {
        weak: 1.0,
        speed: 1.0,
        nov: 1.0,
    });
    let cands = [
        shape("log", 0.0, 0.0),
        shape("mid", 0.0, 0.0),
        shape_code("src"),
    ];
    let scored = selection_weights(&cands, &seqs, &TextHistory::default(), &mut k, NOW);
    let prose_worst = scored[..2]
        .iter()
        .map(|s| s.terms.weak)
        .fold(0.0_f64, f64::max);
    let code = &scored[2];
    assert!(prose_worst > 0.0);
    assert!(
        (prose_worst - 1.0).abs() < 1e-9,
        "the prose worst carries the full row"
    );
    assert!(
        (code.terms.weak - 1.0).abs() < 1e-9,
        "the only code slice is its kind's worst, so it too carries the full row"
    );
}

#[test]
fn a_kind_with_its_rows_off_never_asks_the_kernel() {
    // `set_prefs` lit both kinds; switching the code profile off must keep
    // the prose fits computed while the code candidates stay at zero.
    let mut model = qu_fail_model();
    let seqs = TextSituations::build([("log", "qu"), ("src", "qu")], &mut model);
    let mut k = kernel_of(&model);
    k.set_prefs(Prefs {
        weak: 1.0,
        speed: 1.0,
        nov: 0.0,
    });
    k.set_kind_prefs(Kind::Code, Prefs::default());
    let cands = [shape("log", 0.0, 0.0), shape_code("src")];
    let scored = selection_weights(&cands, &seqs, &TextHistory::default(), &mut k, NOW);
    assert!(scored[0].fit_w > 0.0, "prose asks the kernel");
    assert_eq!(
        (scored[1].fit_w, scored[1].fit_v),
        (0.0, 0.0),
        "a kind with no fit rows costs no fit"
    );
}
