//! M3 cost contracts (plan `practice-stats`): `identify` may be slow but
//! must be precomputable, `sim` must be a cheap vector dot, and one
//! selection pass must fit the UI budgets — **band <= 5 ms, full corpus
//! <= 50 ms** (the per-`n` pause must feel like nothing). Nightly
//! `#![feature(test)]` libtest benches: the toolchain is pinned nightly
//! anyway, so this adds zero dependencies (criterion rejected for the
//! `Cargo.lock`/`cargoHash` churn). Deterministic fixtures: a hand-rolled
//! xorshift drives the synthetic corpus and keystrokes.
#![feature(test)]
// Timing and index math in the fixtures; no user-visible values flow
// through these casts, and precision or sign loss cannot occur.
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)]

extern crate test;

use test::Bencher;
use typetrainer_core::corpus::Kind;
use typetrainer_core::trial::{TrialMode, slice_candidates};
use typetrainer_stats::history::{Attempt, KeyRecord, ModeTag};
use typetrainer_stats::keyboard::KeyboardProfile;
use typetrainer_stats::model::Model;
use typetrainer_stats::score::{self, Candidate, Prefs, TextHistory, TextSituations, band_chars};
use typetrainer_stats::sim::{sim, sim_features};
use typetrainer_stats::tunables::Tunables;

/// Fixed wall clock so decay weights (and therefore every measured path)
/// are identical across runs.
const NOW: f64 = 1_800_000_000.0;

/// xorshift64* — deterministic fixtures without a rand dependency.
struct Rng(u64);

impl Rng {
    fn new() -> Self {
        Self(0x9E37_79B9_7F4A_7C15)
    }

    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next_u64() % u64::try_from(n).unwrap_or(u64::MAX)) as usize
    }
}

/// Small English-ish word list; the corpus charset rule (plain ASCII
/// plus newlines) is what identify/sim see, prose quality is not.
const WORDS: [&str; 42] = [
    "the", "quick", "brown", "fox", "jumps", "over", "lazy", "dog", "and", "then", "there", "were",
    "words", "that", "come", "from", "every", "common", "english", "sentence", "with", "letters",
    "which", "fingers", "must", "reach", "across", "home", "row", "when", "typing", "practice",
    "text", "about", "people", "who", "live", "near", "great", "rivers", "flow", "slowly",
];

fn sentence(rng: &mut Rng) -> String {
    let mut s = String::new();
    for _ in 0..4 + rng.below(9) {
        if !s.is_empty() {
            s.push(' ');
        }
        s.push_str(WORDS[rng.below(WORDS.len())]);
    }
    let mut chars = s.chars();
    let head: String = chars.next().unwrap_or('a').to_uppercase().collect();
    format!("{head}{}.", chars.as_str())
}

/// One practice text: 2–4-sentence paragraphs separated by blank lines.
fn text(rng: &mut Rng, target_chars: usize) -> String {
    let mut out = String::new();
    while out.chars().count() < target_chars {
        if !out.is_empty() {
            out.push_str("\n\n");
        }
        for _ in 0..2 + rng.below(3) {
            out.push_str(&sentence(rng));
            out.push(' ');
        }
        out.pop();
    }
    out
}

/// A corpus of `n` synthetic texts, ids `bench/<i>`.
fn corpus(n: usize, chars: usize) -> Vec<(String, String)> {
    let mut rng = Rng::new();
    (0..n)
        .map(|i| (format!("bench/{i}"), text(&mut rng, chars)))
        .collect()
}

/// One scripted full-text run: every char is a keystroke, ~4% slips.
fn attempt(rng: &mut Rng, id: &str, txt: &str, finished_at: i64) -> Attempt {
    let mut keys = Vec::with_capacity(txt.len());
    for (pos, _) in txt.char_indices() {
        let at = pos as f64 * 0.06 + 0.01;
        keys.push(if rng.below(25) == 0 {
            KeyRecord::wrong(at, pos, 'x')
        } else {
            KeyRecord::correct(at, pos)
        });
    }
    let len = txt.chars().count();
    Attempt {
        finished_at,
        text_id: id.to_owned(),
        mode: ModeTag::TimeTrial { secs: 60 },
        start: 0,
        len,
        dur_s: len as f64 * 0.06,
        wpm: 45.0,
        acc: 0.96,
        keys,
    }
}

/// Corpus plus a plausible eight-attempt history (the model inputs).
fn fixture(n_texts: usize) -> (Vec<(String, String)>, Vec<Attempt>) {
    fixture_with(n_texts, 1_500)
}

/// Same, at a chosen text size (a long-text corpus slices into far more runs).
fn fixture_with(n_texts: usize, chars: usize) -> (Vec<(String, String)>, Vec<Attempt>) {
    let texts = corpus(n_texts, chars);
    let mut rng = Rng::new();
    let attempts = (0..8)
        .map(|i| {
            let (id, txt) = &texts[i % texts.len()];
            attempt(&mut rng, id, txt, NOW as i64 - i as i64 * 3_600)
        })
        .collect();
    (texts, attempts)
}

/// Every paragraph-run slice of every text at the 60 s band (what a
/// `TimeTrial` selection scores).
fn candidates(texts: &[(String, String)]) -> Vec<Candidate<'_>> {
    let band = band_chars(60, None);
    texts
        .iter()
        .flat_map(|(id, txt)| {
            slice_candidates(txt, TrialMode::TimeTrial { secs: 60 }, band, 60)
                .into_iter()
                .map(move |s| Candidate {
                    text_id: id,
                    kind: Kind::Prose,
                    length: 0.0,
                    difficulty: 0.0,
                    damp: 1.0,
                    start: s.start,
                    len: s.len,
                })
        })
        .collect()
}

/// `identify` over the whole corpus + interning (the startup rebuild).
/// Slow is allowed here — this is exactly what must never run per key.
#[bench]
fn identify_corpus(b: &mut Bencher) {
    let (texts, attempts) = fixture(24);
    let pairs: Vec<(&str, &str)> = texts
        .iter()
        .map(|(id, txt)| (id.as_str(), txt.as_str()))
        .collect();
    let texts_of = |id: &str| texts.iter().find(|(i, _)| i == id).map(|(_, t)| t.as_str());
    b.iter(|| {
        let mut model = Model::train(
            test::black_box(&attempts),
            texts_of,
            KeyboardProfile::default_us(),
            Tunables::default(),
        );
        let seqs = TextSituations::build(test::black_box(&pairs).iter().copied(), &mut model);
        test::black_box(seqs.len())
    });
}

/// The fast path: one `sim_features` row build and one dot product, the
/// per-slice cost `fit` pays for every distinct situation pair.
#[bench]
fn sim_call(b: &mut Bencher) {
    let (texts, attempts) = fixture(24);
    let profile = KeyboardProfile::default_us();
    let model = Model::train(
        &attempts,
        |id| texts.iter().find(|(i, _)| i == id).map(|(_, t)| t.as_str()),
        profile.clone(),
        Tunables::default(),
    );
    let rows: Vec<_> = model
        .store()
        .all()
        .iter()
        .map(|s| sim_features(s, &profile, Tunables::default().kbd_weight))
        .collect();
    let mut rng = Rng::new();
    let pairs: Vec<(usize, usize)> = (0..4_096)
        .map(|_| (rng.below(rows.len()), rng.below(rows.len())))
        .collect();
    b.iter(|| {
        let mut sum = 0.0;
        for &(a, c) in &pairs {
            sum += sim(test::black_box(&rows[a]), test::black_box(&rows[c]));
        }
        test::black_box(sum)
    });
}

/// The weights a default configuration drives the kernel with: `weakness` and
/// `speed` at preference, `novelty` off (a fit-free pick uses
/// [`Prefs::default`], bench-marked separately).
fn app_prefs() -> Prefs {
    Prefs {
        weak: 1.0,
        speed: 1.0,
        nov: 0.0,
    }
}

/// One text's band slices, scored with `prefs` in effect — exactly what a
/// per-`n` pick pays. Setup (model, situations, candidates) is not part of
/// the measured budget: only the kernel snapshot and the pass are.
/// Budget: 5 ms.
fn band_pass(b: &mut Bencher, all: &[(String, String)], attempts: &[Attempt], prefs: Prefs) {
    let texts: Vec<(String, String)> = all.iter().take(1).cloned().collect();
    let profile = KeyboardProfile::default_us();
    let tun = Tunables::default();
    let mut model = Model::train(
        attempts,
        |id| all.iter().find(|(i, _)| i == id).map(|(_, t)| t.as_str()),
        profile,
        tun,
    );
    let pairs: Vec<(&str, &str)> = texts
        .iter()
        .map(|(id, txt)| (id.as_str(), txt.as_str()))
        .collect();
    let seqs = TextSituations::build(pairs.iter().copied(), &mut model);
    let history = TextHistory::from_attempts(attempts);
    let cands = candidates(&texts);
    assert!(!cands.is_empty(), "the text must band into slices");
    b.iter(|| {
        let mut kernel = score::Kernel::new(&model, NOW);
        kernel.set_prefs(test::black_box(prefs));
        let scored =
            score::selection_weights(test::black_box(&cands), &seqs, &history, &mut kernel, NOW);
        test::black_box(scored.len())
    });
}

#[bench]
fn score_slices_band(b: &mut Bencher) {
    let (all, attempts) = fixture(24);
    band_pass(b, &all, &attempts, app_prefs());
}

/// The preference-only path (`recommendation-config` M3): both fit rows off,
/// so `selection_weights` never asks the kernel — the same band pass with the
/// model's fit work taken out.
#[bench]
fn score_slices_band_shape_only(b: &mut Bencher) {
    let (all, attempts) = fixture(24);
    band_pass(b, &all, &attempts, Prefs::default());
}

/// One selection pass over the WHOLE corpus's candidates — the upper
/// bound for a big `--texts` dir — budget: 50 ms.
#[bench]
fn score_slices_full(b: &mut Bencher) {
    let (texts, attempts) = fixture(24);
    let profile = KeyboardProfile::default_us();
    let mut model = Model::train(
        &attempts,
        |id| texts.iter().find(|(i, _)| i == id).map(|(_, t)| t.as_str()),
        profile,
        Tunables::default(),
    );
    let pairs: Vec<(&str, &str)> = texts
        .iter()
        .map(|(id, txt)| (id.as_str(), txt.as_str()))
        .collect();
    let seqs = TextSituations::build(pairs.iter().copied(), &mut model);
    let history = TextHistory::from_attempts(&attempts);
    let cands = candidates(&texts);
    b.iter(|| {
        let mut kernel = score::Kernel::new(&model, NOW);
        kernel.set_prefs(app_prefs());
        let scored =
            score::selection_weights(test::black_box(&cands), &seqs, &history, &mut kernel, NOW);
        test::black_box(scored.len())
    });
}

/// The plan `recommendation-config` M2 path: **whole mode cuts every text
/// into runs too**, so a `Whole` pick scores a candidate list of the same
/// order as a large user corpus (103 built-in texts ≈ 950 runs at a 60-word
/// budget). Budget: the same 50 ms as a full-corpus time-trial pick.
#[bench]
fn score_slices_whole_corpus(b: &mut Bencher) {
    let (texts, attempts) = fixture_with(103, 6_000);
    let profile = KeyboardProfile::default_us();
    let mut model = Model::train(
        &attempts,
        |id| texts.iter().find(|(i, _)| i == id).map(|(_, t)| t.as_str()),
        profile,
        Tunables::default(),
    );
    let pairs: Vec<(&str, &str)> = texts
        .iter()
        .map(|(id, txt)| (id.as_str(), txt.as_str()))
        .collect();
    let seqs = TextSituations::build(pairs.iter().copied(), &mut model);
    let history = TextHistory::from_attempts(&attempts);
    let cands: Vec<Candidate<'_>> = texts
        .iter()
        .flat_map(|(id, txt)| {
            slice_candidates(txt, TrialMode::Whole, usize::MAX, 60)
                .into_iter()
                .map(move |s| Candidate {
                    text_id: id,
                    kind: Kind::Prose,
                    length: 0.0,
                    difficulty: 0.0,
                    damp: 1.0,
                    start: s.start,
                    len: s.len,
                })
        })
        .collect();
    eprintln!("whole-mode candidates: {}", cands.len());
    b.iter(|| {
        let mut kernel = score::Kernel::new(&model, NOW);
        kernel.set_prefs(app_prefs());
        let scored =
            score::selection_weights(test::black_box(&cands), &seqs, &history, &mut kernel, NOW);
        test::black_box(scored.len())
    });
}
