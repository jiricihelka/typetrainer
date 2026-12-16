//! M4 design lab — how far should `identify` reduce context to situation?
//!
//! The reduction is the model's fidelity ceiling: what it collapses, `sim`
//! can never separate. This module *decides* v1's reduction by measurement
//! instead of taste: a synthetic user with a **planted** set of weak
//! digraphs types a synthetic corpus, the event log is bucketed under each
//! candidate reduction, and a decay-weighted weakness score ranks the
//! buckets. Five criteria per plan `practice-stats`:
//!
//! - `precision` — is the top-`k` mostly real (planted) weakness mass?
//! - `coverage`  — how much planted weakness mass does top-`k` find?
//! - `n_sit`     — distinct situations over the corpus: the array and
//!   clustering budget the runtime pays for every selection.
//! - `coherence` — intra-bucket mean `sim` / global mean `sim`: do bucket
//!   members actually feel alike to the kernel (≥ 1 = buckets are real)?
//! - `fit_sims`  — pairwise `sim` calls an exact fit faces, `Σ d(d−1)/2`
//!   over the buckets' distinct member counts.
//!
//! Candidates are `identify`+`sim` **pairs** (the tuning surface is joint):
//! v1 ships the digraph reduction at `kbd_weight 0`; the lab also scores
//! the target-only, case-lowered, finger-pair and digraph-`kbd 0.5`
//! variants. Trigraph is deferred and documented as a decision: one
//! [`Situation`] holds a single predecessor, so a third order is a type
//! revision, not a knob. Determinism: a hand-rolled xorshift drives
//! everything (the plan's `rand` dev-dep was dropped — one less
//! `Cargo.lock`/`cargoHash` touch and one less unseedable input).
//!
//! The fast profile runs inside `cargo test`; the heavy sweep is
//! `#[ignore]`d; the reproducible table is
//! `cargo run -p typetrainer-stats --example reduction_lab`.

use std::collections::{HashMap, HashSet};

use crate::context::StaticContext;
use crate::keyboard::{Finger, KeyboardProfile};
use crate::situation::{Situation, identify};
use crate::tunables::Tunables;

/// One measured `identify`+`sim` pair: a reduction plus the `kbd_weight`
/// its `sim` runs at.
#[derive(Debug, Clone, Copy)]
pub struct LabCandidate {
    /// Table name.
    pub name: &'static str,
    /// The reduction to score events under.
    pub reduction: Reduction,
    /// `sim_features` keyboard share for this candidate.
    pub kbd_weight: f64,
}

/// v1's digraph reduction and the variants the lab compares it against.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reduction {
    /// Drop the predecessor entirely (case-sensitive targets kept).
    Target,
    /// v1: lowercased predecessor + case-sensitive target (identity).
    Digraph,
    /// Digraph with the target case folded away too.
    Lowered,
    /// `(predecessor finger, target finger)` — keyboard-physical only.
    /// Word start is invisible here (it lands in the unknown-finger
    /// bucket): a real fidelity loss the precision column punishes.
    Finger,
}

impl Reduction {
    /// Reduce an identified (v1 digraph) situation further.
    #[must_use]
    pub fn reduce(self, s: &Situation, profile: &KeyboardProfile) -> Situation {
        match self {
            Self::Target => Situation {
                prev: None,
                target: s.target,
            },
            Self::Digraph => *s,
            Self::Lowered => Situation {
                prev: s.prev,
                target: s.target.to_lowercase().next().unwrap_or(s.target),
            },
            Self::Finger => Situation {
                prev: Some(finger_char(
                    s.prev.map_or(Finger::Unknown, |p| profile.key(p).finger),
                )),
                target: finger_char(profile.key(s.target).finger),
            },
        }
    }

    /// The `identify`+`sim` pairs under evaluation, table order.
    pub const CANDIDATES: [LabCandidate; 5] = [
        LabCandidate {
            name: "target-only",
            reduction: Self::Target,
            kbd_weight: 0.0,
        },
        LabCandidate {
            name: "lowered-digraph",
            reduction: Self::Lowered,
            kbd_weight: 0.0,
        },
        LabCandidate {
            name: "finger-pair",
            reduction: Self::Finger,
            kbd_weight: 0.0,
        },
        LabCandidate {
            name: "digraph (v1)",
            reduction: Self::Digraph,
            kbd_weight: 0.0,
        },
        LabCandidate {
            name: "digraph+kbd0.5",
            reduction: Self::Digraph,
            kbd_weight: 0.5,
        },
    ];
}

/// Finger → bucket char (a [`Situation`] must hold chars; digits keep the
/// table readable).
fn finger_char(f: Finger) -> char {
    match f {
        Finger::LeftPinky => '1',
        Finger::LeftRing => '2',
        Finger::LeftMiddle => '3',
        Finger::LeftIndex => '4',
        Finger::Thumb => '5',
        Finger::RightIndex => '6',
        Finger::RightMiddle => '7',
        Finger::RightRing => '8',
        Finger::RightPinky => '9',
        Finger::Unknown => '0',
    }
}

/// Lab dimensions. The fast profile is tuned for `cargo test` (seconds);
/// [`LabConfig::lab`] is what the example prints.
#[derive(Debug, Clone, Copy)]
pub struct LabConfig {
    /// xorshift seed — the whole lab is deterministic per seed.
    pub seed: u64,
    /// Synthetic corpus texts.
    pub texts: usize,
    /// Target chars per text.
    pub chars: usize,
    /// Simulated keystrokes.
    pub events: usize,
    /// Planted weak digraphs.
    pub weak: usize,
    /// Top-`k` for precision and coverage.
    pub k: usize,
}

impl LabConfig {
    /// Tiny profile: unit-test speed, signal still clean.
    #[must_use]
    pub const fn fast() -> Self {
        Self {
            seed: 7,
            texts: 3,
            chars: 400,
            events: 6_000,
            weak: 4,
            k: 3,
        }
    }

    /// The reproducible table profile (`examples/reduction_lab.rs`).
    #[must_use]
    pub const fn lab() -> Self {
        Self {
            seed: 0x5EED,
            texts: 12,
            chars: 1_500,
            events: 40_000,
            weak: 8,
            k: 5,
        }
    }
}

/// One synthetic keystroke: digraph situation, age seconds, outcome.
#[derive(Debug, Clone, Copy)]
struct Event {
    sit: Situation,
    /// Seconds before `now` (the decay input).
    age: f64,
    /// `importance` v1 outcome weight (1.0, or 2.0 for stumbling misses).
    imp: f64,
    failed: bool,
    /// A correct keystroke with an inflated latency (speed-layer fuel).
    slow: bool,
}

/// One candidate's row in the decision table; the five columns are the
/// plan's criteria.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LabRow {
    /// Candidate name.
    pub name: &'static str,
    /// Distinct reduced situations over the corpus (memory budget).
    pub n_sit: usize,
    /// Planted-weakness score mass in top-`k` / all mass in top-`k`.
    pub precision: f64,
    /// Planted mass in top-`k` / all planted mass.
    pub coverage: f64,
    /// Intra-bucket mean `sim` / global mean `sim`.
    pub coherence: f64,
    /// Pairwise `sim` calls an exact fit faces: `Σ d(d−1)/2` over the
    /// buckets' observed distinct members.
    pub fit_sims: u64,
}

/// xorshift64\* — the lab's only randomness (no `rand` dev-dep; the
/// benches share the trick).
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed | 1)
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
        usize::try_from(self.next_u64() % u64::try_from(n).unwrap_or(u64::MAX)).unwrap_or(0)
    }

    /// True with probability `p` thousandths.
    fn permille(&mut self, p: u64) -> bool {
        self.next_u64() % 1000 < p
    }
}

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

/// Synthetic practice text: blank-line-separated paragraphs — the shapes
/// attribution and identify actually see.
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

/// `identify` every non-whitespace char of a text (the digraph stream —
/// the usage model is real text frequency, never uniform).
fn digraphs(txt: &str, profile: &KeyboardProfile) -> Vec<Situation> {
    let chars: Vec<char> = txt.chars().collect();
    let mut out = Vec::with_capacity(chars.len());
    for i in 0..chars.len() {
        if chars[i].is_whitespace() {
            continue;
        }
        let ctx = StaticContext {
            target: chars[i],
            before: [
                i.checked_sub(2).map(|j| chars[j]),
                i.checked_sub(1).map(|j| chars[j]),
            ],
            after: chars.get(i + 1).copied(),
            word: "",
            index_in_word: None,
            index: i,
        };
        out.push(identify(&ctx, profile));
    }
    out
}

/// Run the whole lab: synthesize a corpus, plant weaknesses, simulate a
/// 30-day keystroke log, and score every candidate reduction.
///
/// # Panics
///
/// If the synthetic corpus contains no typeable character — a
/// degenerate [`LabConfig`] with zero texts (the generator itself
/// always emits words).
#[must_use]
pub fn run(profile: &KeyboardProfile, cfg: &LabConfig) -> Vec<LabRow> {
    let tun = Tunables::default();

    // 1. Synthetic corpus + its digraph stream.
    let mut rng = Rng::new(cfg.seed);
    let texts: Vec<String> = (0..cfg.texts).map(|_| text(&mut rng, cfg.chars)).collect();
    let stream: Vec<Situation> = texts.iter().flat_map(|t| digraphs(t, profile)).collect();
    assert!(!stream.is_empty(), "the corpus must have typeable chars");

    // 2. Plant weak digraphs: spread every n-th over the sorted distinct
    // set — across the keyboard, not one neighborhood.
    let mut distinct: Vec<Situation> = stream
        .iter()
        .copied()
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    distinct.sort();
    let step = (distinct.len() / cfg.weak.max(1)).max(1);
    let weak: HashSet<Situation> = (0..cfg.weak.min(distinct.len()))
        .map(|i| distinct[(i * step + step / 2).min(distinct.len() - 1)])
        .collect();

    // 3. Simulate the keystroke log: weak digraphs fail 45% and run slow
    // 35% of the time, clean ones 3%/5% — a strong planted signal. Ages
    // span 30 days so the τ=14d decay actually discriminates recency.
    let horizon: u64 = 30 * 86_400;
    let mut events: Vec<Event> = Vec::with_capacity(cfg.events);
    let mut since_error = u8::MAX;
    for _ in 0..cfg.events {
        let sit = stream[rng.below(stream.len())];
        let is_weak = weak.contains(&sit);
        let failed = rng.permille(if is_weak { 450 } else { 30 });
        let slow = !failed && rng.permille(if is_weak { 350 } else { 50 });
        // importance v1: a miss within a few keys of the previous miss.
        let imp = if failed && since_error <= 3 { 2.0 } else { 1.0 };
        since_error = if failed {
            0
        } else {
            since_error.saturating_add(1)
        };
        events.push(Event {
            sit,
            age: (rng.next_u64() % horizon) as f64,
            imp,
            failed,
            slow,
        });
    }

    // 4. Score each candidate.
    Reduction::CANDIDATES
        .iter()
        .map(|cand| score_candidate(cand, profile, &tun, cfg, &events, &weak, &stream))
        .collect()
}

/// One bucket's running sums and the full digraphs it collected.
#[derive(Debug, Default)]
struct Bucket {
    score: f64,
    weak_score: f64,
    members: HashSet<Situation>,
}

fn score_candidate(
    cand: &LabCandidate,
    profile: &KeyboardProfile,
    tun: &Tunables,
    cfg: &LabConfig,
    events: &[Event],
    weak: &HashSet<Situation>,
    stream: &[Situation],
) -> LabRow {
    let decay = |age: f64| (-age / tun.tau).exp();
    let mut buckets: HashMap<Situation, Bucket> = HashMap::new();
    let mut weak_mass = 0.0;
    for e in events {
        // The speed layer's contribution is simplified to half the
        // failure weight — the lab ranks reductions, it does not
        // re-derive `fit_v` (the model owns that math).
        let contrib = if e.failed {
            decay(e.age) * e.imp
        } else if e.slow {
            decay(e.age) * e.imp * tun.speed_gain * 0.5
        } else {
            0.0
        };
        if contrib <= 0.0 {
            continue;
        }
        let key = cand.reduction.reduce(&e.sit, profile);
        let b = buckets.entry(key).or_default();
        b.score += contrib;
        b.members.insert(e.sit);
        if weak.contains(&e.sit) {
            b.weak_score += contrib;
            weak_mass += contrib;
        }
    }

    // Deterministic ranking: score descending, situation ascending on ties.
    let mut ranked: Vec<(&Situation, &Bucket)> = buckets.iter().collect();
    ranked.sort_by(|(sa, a), (sb, b)| b.score.total_cmp(&a.score).then(sa.cmp(sb)));
    let (top_mass, top_weak): (f64, f64) = ranked[..cfg.k.min(ranked.len())]
        .iter()
        .map(|(_, b)| (b.score, b.weak_score))
        .reduce(|(a, c), (x, y)| (a + x, c + y))
        .unwrap_or((0.0, 0.0));

    // Coherence: mean intra-bucket sim over member pairs / the global mean
    // over a deterministic strided sample of distinct digraphs.
    let intra = mean_pair_sim(&ranked, cand, profile, true);
    let global = mean_pair_sim(&ranked, cand, profile, false);
    let n_sit = distinct_situations(cand, profile, stream);

    LabRow {
        name: cand.name,
        n_sit,
        precision: if top_mass > 0.0 {
            top_weak / top_mass
        } else {
            0.0
        },
        coverage: if weak_mass > 0.0 {
            top_weak / weak_mass
        } else {
            0.0
        },
        coherence: if global > 0.0 { intra / global } else { 0.0 },
        fit_sims: ranked
            .iter()
            .map(|(_, b)| {
                let d = u64::try_from(b.members.len()).unwrap_or(0);
                d.saturating_mul(d.saturating_sub(1)) / 2
            })
            .sum(),
    }
}

/// Mean pairwise `sim` between the distinct full digraphs — inside
/// buckets (`inner`) or across a deterministic global sample. Inside,
/// a bucket with fewer than two members is *trivially coherent* (it
/// merged nothing to get wrong) and contributes `1.0`: the exact
/// reduction scores 1.0 here, and every coarser reduction is dragged
/// toward 0 by the dissimilar digraphs it lumped together.
fn mean_pair_sim(
    ranked: &[(&Situation, &Bucket)],
    cand: &LabCandidate,
    profile: &KeyboardProfile,
    inner: bool,
) -> f64 {
    use crate::sim::sim_situations;
    let mut sum = 0.0;
    let mut n = 0_u64;
    if inner {
        for (_, b) in ranked {
            let mut members: Vec<Situation> = b.members.iter().copied().collect();
            members.sort();
            if members.len() < 2 {
                sum += 1.0;
                n += 1;
                continue;
            }
            for i in 0..members.len() {
                for j in i + 1..members.len() {
                    sum += sim_situations(&members[i], &members[j], profile, cand.kbd_weight);
                    n += 1;
                }
            }
        }
    } else {
        let mut all: Vec<Situation> = ranked
            .iter()
            .flat_map(|(_, b)| b.members.iter().copied())
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();
        all.sort();
        if all.len() < 2 {
            return 0.0;
        }
        for i in 0..all.len() {
            for j in i + 1..all.len() {
                if (i + j) % 13 == 0 {
                    sum += sim_situations(&all[i], &all[j], profile, cand.kbd_weight);
                    n += 1;
                }
            }
        }
    }
    if n == 0 { 0.0 } else { sum / n as f64 }
}

/// Distinct reduced situations the corpus presents (the array budget).
fn distinct_situations(
    cand: &LabCandidate,
    profile: &KeyboardProfile,
    stream: &[Situation],
) -> usize {
    stream
        .iter()
        .map(|s| cand.reduction.reduce(s, profile))
        .collect::<HashSet<_>>()
        .len()
}

/// The decision table as text (example and heavy sweep).
#[must_use]
pub fn format_table(rows: &[LabRow]) -> String {
    use std::fmt::Write as _;
    let mut out =
        String::from("reduction          n_sit  precision  coverage  coherence  fit_sims\n");
    for r in rows {
        // Writing into a `String` never fails.
        let _ = writeln!(
            out,
            "{:<17} {:>5}  {:>9.3}  {:>8.3}  {:>9.3}  {:>8}",
            r.name, r.n_sit, r.precision, r.coverage, r.coherence, r.fit_sims
        );
    }
    out
}

/// Outcome of [`encode_feed`]: what the export wrote and what it could
/// not resolve.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FeedSummary {
    /// Corpus texts embedded (each id once, first-log-reference order).
    pub texts: usize,
    /// Attempt records embedded.
    pub attempts: usize,
    /// Text ids the log references but the corpus no longer has — their
    /// attempts are still exported, their digraphs simply cannot be.
    pub missing: Vec<String>,
}

/// Encode the post-merge tuning feed for `--stats-lab` (plan
/// `practice-stats`, M4): header, one line per corpus text the log
/// references (content inline — the lab rerun must not depend on the
/// corpus being unchanged), then the attempt log. Line shapes, keyed
/// by `kind`:
///
/// - `{"kind":"meta","feed":1,"exported_at":<unix>}`
/// - `{"kind":"text","id":"…","text":"…"}`
/// - `{"kind":"attempt","data":{…}}` — `data` is the history JSONL
///   object passed through a `RawValue`; `float_roundtrip` keeps its
///   floats bit-exact (key order may normalize — JSON objects are
///   unordered).
///
/// `text_of` resolves a text id to its content (`None` = text gone;
/// its attempts are exported, the id is reported in
/// [`FeedSummary::missing`]).
///
/// # Panics
///
/// If `history::encode_line` ever emitted JSON its own serializer
/// rejects (unreachable: envelope and record share one serializer).
#[must_use]
pub fn encode_feed(
    attempts: &[crate::history::Attempt],
    exported_at: i64,
    text_of: impl Fn(&str) -> Option<String>,
) -> (String, FeedSummary) {
    use serde_json::json;

    use crate::history;
    let mut out = format!(
        "{}\n",
        json!({ "kind": "meta", "feed": 1, "exported_at": exported_at })
    );
    let mut summary = FeedSummary {
        attempts: attempts.len(),
        ..FeedSummary::default()
    };
    let mut seen: HashSet<&str> = HashSet::new();
    let mut missing: HashSet<&str> = HashSet::new();
    for attempt in attempts {
        let id = attempt.text_id.as_str();
        if !seen.insert(id) {
            continue;
        }
        match text_of(id) {
            Some(text) => {
                out.push_str(&json!({ "kind": "text", "id": id, "text": text }).to_string());
                out.push('\n');
                summary.texts += 1;
            }
            None => {
                missing.insert(id);
            }
        }
    }
    summary.missing = missing.into_iter().map(str::to_owned).collect();
    summary.missing.sort();
    for attempt in attempts {
        if let Ok(line) = history::encode_line(attempt) {
            let data = serde_json::value::RawValue::from_string(line)
                .expect("encode_line produces valid JSON");
            out.push_str(&json!({ "kind": "attempt", "data": &*data }).to_string());
            out.push('\n');
        }
    }
    (out, summary)
}

/// A parsed tuning feed ([`parse_feed`] inverts [`encode_feed`]).
#[derive(Debug, Default, PartialEq)]
pub struct Feed {
    /// `exported_at` from the header (`0` = no header).
    pub exported_at: i64,
    /// Embedded corpus texts, file order.
    pub texts: Vec<(String, String)>,
    /// Embedded attempt records, file order.
    pub attempts: Vec<crate::history::Attempt>,
}

/// Parse a tuning feed. Unknown `kind`s and malformed lines are skipped
/// — the same forward-compat rule as the history codec, so a newer
/// export still feeds an older lab.
#[must_use]
pub fn parse_feed(src: &str) -> Feed {
    use serde_json::Value;

    use crate::history;
    let mut feed = Feed::default();
    for line in src.lines() {
        let Ok(value) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        match value.get("kind").and_then(Value::as_str) {
            Some("meta") => {
                feed.exported_at = value
                    .get("exported_at")
                    .and_then(Value::as_i64)
                    .unwrap_or(0);
            }
            Some("text") => {
                if let (Some(id), Some(text)) = (
                    value.get("id").and_then(Value::as_str),
                    value.get("text").and_then(Value::as_str),
                ) {
                    feed.texts.push((id.to_owned(), text.to_owned()));
                }
            }
            Some("attempt") => {
                if let Some(data) = value.get("data")
                    && let Ok(attempt) = history::decode_line(&data.to_string())
                {
                    feed.attempts.push(attempt);
                }
            }
            _ => {}
        }
    }
    feed
}

#[cfg(test)]
mod tests;
