//! Candidate-slice scoring: the fit math, the history factor and the
//! final selection metric (plan `practice-stats`, “Selection integration”).
//!
//! ```text
//! need(σ)    = fit_w(σ) + speed_gain·fit_v(σ)   (the stats overlay's ranking)
//! terms(σ)   = length(σ) + difficulty(σ)
//!              + w_weak·fit_w(σ)/max fit_w + w_speed·fit_v(σ)/max fit_v
//!              + w_nov·nov(t)/max nov,             nov(t) = 1/(1 + visits)
//! metric(σ)  = cool(t) · (1 + Σ terms(σ))
//! ```
//!
//! Each layer normalizes over its own pool maximum, so a weight means the
//! same thing whatever the corpus: `w_speed = 1` buys one full base weight of
//! speed signal, on a corpus of code or of limericks. The terms arrive as
//! plain numbers — `length`/`difficulty` from core's `RecoConfig::shape_terms`,
//! the three weights in [`Prefs`] — so stats still never sees a core type.
//! Nothing excludes: the `1` base and `cool` keep every slice in the running.
//!
//! `fit_w`/`fit_v` smear the sparse net impulses ([`Model::impulses`])
//! over situations similar to the slice's own, weight each by its
//! occurrence count `ω(n) = n^γ` (diminishing returns) and divide by
//! `√typed_len` so slices of different lengths stay comparable. History
//! is text-level: visited texts settle, never-tried texts get a mild
//! boost, just-practiced texts cool off briefly.

use std::collections::HashMap;

use typetrainer_core::corpus::Kind;

use crate::attribution;
use crate::history::Attempt;
use crate::model::{Impulses, Model, smeared};
use crate::sim::SimRow;
use crate::situation::SitId;
use crate::tunables::Tunables;

/// Blend strength of the just-practiced penalty (blended “around 1”:
/// a text finished NOW weighs `1 − RECENCY_BLEND`, an older one → 1).
pub const RECENCY_BLEND: f64 = 0.5;
/// Reference s/key when no baseline exists yet (~60 wpm including
/// spaces) — only scales the time-trial slice band.
pub const DEFAULT_REF_SKEY: f64 = 0.2;
/// Smallest time-trial slice band (chars) — tiny windows feel choppy.
pub const BAND_MIN: usize = 80;
/// Largest time-trial slice band (chars) — longer runs stop being a
/// clock exercise anyway.
pub const BAND_MAX: usize = 2400;

/// Char budget for time-trial slices: roughly what the user types in
/// `secs` at their reference speed, clamped into a useful range.
///
/// ```
/// # use typetrainer_stats::score::band_chars;
/// assert_eq!(band_chars(60, Some(0.2)), 300); // 60 s at 5 keys/s
/// assert_eq!(band_chars(30, None), 150); // fallback reference 0.2 s/key
/// assert_eq!(band_chars(600, Some(0.01)), 2400); // clamped at BAND_MAX
/// ```
#[must_use]
#[allow(
    clippy::cast_sign_loss,
    reason = "secs ≥ 0 and r > 0 ⇒ the quotient is non-negative"
)]
pub fn band_chars(secs: u16, baseline: Option<f64>) -> usize {
    let r = baseline.unwrap_or(DEFAULT_REF_SKEY).clamp(0.01, 5.0);
    ((f64::from(secs) / r).round() as usize).clamp(BAND_MIN, BAND_MAX)
}

/// The cached `SitId` sequence per text — the precompute that makes
/// per-slice scoring an O(len) count pass (the slice occurrence maps
/// themselves are deliberately NOT cached: overlapping slices share no
/// counting, plan round 5).
#[derive(Debug, Default)]
pub struct TextSituations {
    seqs: HashMap<String, Vec<Option<SitId>>>,
}

impl TextSituations {
    /// Reduce every `(text id, text)` through `identify` (interning into
    /// `model`'s situation store). Call once per (corpus, cache key).
    pub fn build<'a>(
        texts: impl IntoIterator<Item = (&'a str, &'a str)>,
        model: &mut Model,
    ) -> Self {
        let mut seqs = HashMap::new();
        for (id, text) in texts {
            seqs.insert(id.to_owned(), model.seq_of(text));
        }
        Self { seqs }
    }

    /// The `SitId` sequence of a text (`None` = never indexed).
    #[must_use]
    pub fn get(&self, text_id: &str) -> Option<&[Option<SitId>]> {
        self.seqs.get(text_id).map(Vec::as_slice)
    }

    /// Indexed texts.
    #[must_use]
    pub fn len(&self) -> usize {
        self.seqs.len()
    }

    /// Whether nothing is indexed yet.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.seqs.is_empty()
    }
}

/// Per-text visit statistics behind the history factor.
#[derive(Debug, Default)]
pub struct TextHistory {
    visits: HashMap<String, u32>,
    last: HashMap<String, f64>,
}

impl TextHistory {
    /// Fold the attempt log into visit counts and last-finish times.
    #[must_use]
    pub fn from_attempts(attempts: &[Attempt]) -> Self {
        let mut hist = Self::default();
        for a in attempts {
            *hist.visits.entry(a.text_id.clone()).or_insert(0) += 1;
            let last = hist.last.entry(a.text_id.clone()).or_insert(f64::MIN);
            *last = last.max(a.finished_at as f64);
        }
        hist
    }

    /// Attempts recorded on a text.
    #[must_use]
    pub fn visits(&self, text_id: &str) -> u32 {
        self.visits.get(text_id).copied().unwrap_or(0)
    }

    /// `history(text) = (1+visits)^-0.5 · (1 + novel_boost·[never tried])
    /// · (1 − RECENCY_BLEND·e^(-Δt/τ_rec))` — settled visits, a mild
    /// novelty boost, a short cool-off after a finish.
    ///
    /// ```
    /// # use typetrainer_stats::score::TextHistory;
    /// # use typetrainer_stats::tunables::Tunables;
    /// let tun = Tunables::default();
    /// let h = TextHistory::default();
    /// assert_eq!(h.factor("x", 0.0, &tun), 2.0); // never tried: 1 + novel_boost
    /// ```
    #[must_use]
    pub fn factor(&self, text_id: &str, now: f64, tun: &Tunables) -> f64 {
        let Some(&count) = self.visits.get(text_id) else {
            return 1.0 + tun.novel_boost;
        };
        let last = self.last.get(text_id).copied().unwrap_or(f64::MIN);
        let dt = (now - last).max(0.0);
        let recency = 1.0 - RECENCY_BLEND * (-dt / tun.tau_recency).exp();
        f64::from(count + 1).powf(-0.5) * recency
    }
}

/// Sparse kernel evaluation over a model's impulses at one `now`: φ rows
/// precomputed per interned situation, smeared `W`/`V` memoized lazily
/// per situation id, so overlapping candidate slices reuse the dot work
/// while keeping their own occurrence counts.
#[derive(Debug)]
pub struct Kernel {
    rows: Vec<SimRow>,
    imp: Impulses,
    w_memo: Vec<f64>,
    v_memo: Vec<f64>,
    seen: Vec<bool>,
    tun: Tunables,
    kind_prefs: [Prefs; 2],
    medoid: medoid::Mode,
    /// Memory-side clusterings (computed eagerly when the gate is on;
    /// `None` = exact fallback: gate off, or ε unreachable).
    mem: Option<MemClusters>,
}

/// Clustered impulse supports (the `m` medoids per layer, plan round 6).
#[derive(Debug)]
struct MemClusters {
    w: Vec<medoid::Cluster>,
    w_pts: Vec<usize>,
    v: Vec<medoid::Cluster>,
    v_pts: Vec<usize>,
}

impl Kernel {
    /// Evaluate `model`'s event log at `now` with the medoid gate on
    /// [`medoid::Mode::Auto`] (exact while the call estimate fits the
    /// budget — which it does for v1's digraph space).
    #[must_use]
    pub fn new(model: &Model, now: f64) -> Self {
        Self::with_mode(model, now, medoid::Mode::Auto)
    }

    /// Evaluate with an explicit medoid gate (`Off` = always exact,
    /// `Force` = always cluster — benches and error studies).
    #[must_use]
    pub fn with_mode(model: &Model, now: f64, medoid: medoid::Mode) -> Self {
        let tun = *model.tunables();
        let imp = model.impulses(now);
        let rows = model.rows();
        let n = rows.len();
        let mem = (medoid != medoid::Mode::Off)
            .then(|| cluster_mem(&imp, &rows, &tun))
            .flatten();
        Self {
            rows,
            imp,
            w_memo: vec![0.0; n],
            v_memo: vec![0.0; n],
            seen: vec![false; n],
            tun,
            kind_prefs: [Prefs::default(); 2],
            medoid,
            mem,
        }
    }

    /// How much the model-measured criteria count for one scoring run (the
    /// configuration screen's `weakness` / `speed` / `novelty` rows) — the
    /// same for both kinds, for callers that do not tell them apart.
    pub fn set_prefs(&mut self, prefs: Prefs) {
        self.kind_prefs = [prefs; 2];
    }

    /// The weights of one kind's model rows: the per-kind profiles of the
    /// configuration screen, digested to numbers.
    pub fn set_kind_prefs(&mut self, kind: Kind, prefs: Prefs) {
        self.kind_prefs[Self::kind_index(kind)] = prefs;
    }

    /// The criterion weights in effect for one kind.
    #[must_use]
    pub fn kind_prefs(&self, kind: Kind) -> Prefs {
        self.kind_prefs[Self::kind_index(kind)]
    }

    /// The prose weights — what a kernel that was never given a code
    /// profile runs on.
    #[must_use]
    pub fn prefs(&self) -> Prefs {
        self.kind_prefs[Self::kind_index(Kind::Prose)]
    }

    fn kind_index(kind: Kind) -> usize {
        match kind {
            Kind::Prose => 0,
            Kind::Code => 1,
        }
    }

    /// Whether the medoid clustering is active for this kernel (`Force`
    /// requested and ε reachable).
    #[must_use]
    pub fn clustering(&self) -> bool {
        self.mem.is_some()
    }

    /// The knobs in effect.
    #[must_use]
    pub fn tunables(&self) -> Tunables {
        self.tun
    }

    /// Kernel support sizes `(weakness, speed)` — with the candidate
    /// situation count this is the call estimate gating the medoid path
    /// ([`medoid::engages`]).
    #[must_use]
    pub fn support(&self) -> (usize, usize) {
        (self.imp.sup_w.len(), self.imp.sup_v.len())
    }

    /// The baseline `R(T)` the speed layer used.
    #[must_use]
    pub fn baseline(&self) -> Option<f64> {
        self.imp.baseline
    }

    fn ensure(&mut self, i: usize) {
        if self.seen[i] {
            return;
        }
        self.seen[i] = true;
        self.w_memo[i] = smeared(&self.rows, i, &self.imp.sup_w, &self.imp.iw);
        self.v_memo[i] = smeared(&self.rows, i, &self.imp.sup_v, &self.imp.iv);
    }

    /// Smeared weakness `W(s)`; 0 for situations the store doesn't know.
    pub fn w_at(&mut self, id: SitId) -> f64 {
        match usize::try_from(id) {
            Ok(i) if i < self.rows.len() => {
                self.ensure(i);
                self.w_memo[i]
            }
            _ => 0.0,
        }
    }

    /// Smeared relative slowness `V(s)`.
    pub fn v_at(&mut self, id: SitId) -> f64 {
        match usize::try_from(id) {
            Ok(i) if i < self.rows.len() => {
                self.ensure(i);
                self.v_memo[i]
            }
            _ => 0.0,
        }
    }

    /// `fit_w(σ)` and `fit_v(σ)` of the char range `start..start+len`:
    /// `Σ_s ω(n_s)·max(0, W(s)) / √typed_len` over the slice's own
    /// situation multiset (per-slice clamp: a slice never scores
    /// negative, and one containing nothing similar to an event
    /// scores 0).
    ///
    /// Exact by default; with the medoid gate active
    /// ([`Self::with_mode`] and [`medoid::engages`]) the clustered kernel
    /// runs, falling back to exact whenever a clustering misses `ε`
    /// (never silently lossy).
    #[must_use]
    pub fn fit(&mut self, seq: &[Option<SitId>], start: usize, len: usize) -> (f64, f64) {
        let typed = attribution::typed_len(seq, start, len);
        if typed == 0 {
            return (0.0, 0.0);
        }
        let counts = attribution::sit_counts(seq, start, len);
        let est = medoid::call_estimate(counts.len(), self.support());
        if self.mem.is_some()
            && medoid::engages(self.medoid, est, self.tun.medoid_budget)
            && let Some(fits) = self.fit_clustered(&counts, typed)
        {
            return fits;
        }
        self.fit_exact(&counts, typed)
    }

    /// Exact path: per distinct situation the memoized smeared `W`/`V`.
    fn fit_exact(&mut self, counts: &[(SitId, u32)], typed: usize) -> (f64, f64) {
        let inv = 1.0 / (typed as f64).sqrt();
        let mut fw = 0.0;
        let mut fv = 0.0;
        for &(id, n) in counts {
            let i = match usize::try_from(id) {
                Ok(i) if i < self.rows.len() => i,
                _ => continue,
            };
            self.ensure(i);
            let w = (f64::from(n)).powf(self.tun.gamma) * inv;
            fw += w * self.w_memo[i].max(0.0);
            fv += w * self.v_memo[i].max(0.0);
        }
        (fw, fv)
    }

    /// Clustered path: the slice multiset collapses to `k ≤ k_slices`
    /// medoids (smallest whose radius fits `ε`) and the fit runs over
    /// the `k × m` medoid-pair table; `None` asks for the exact fallback.
    fn fit_clustered(&mut self, counts: &[(SitId, u32)], typed: usize) -> Option<(f64, f64)> {
        let mem = self.mem.as_ref()?;
        let cw: Vec<(usize, f64)> = counts
            .iter()
            .filter_map(|&(id, n)| {
                usize::try_from(id)
                    .ok()
                    .filter(|&i| i < self.rows.len())
                    .map(|i| (i, (f64::from(n)).powf(self.tun.gamma)))
            })
            .collect();
        let points: Vec<usize> = cw.iter().map(|c| c.0).collect();
        let weights: Vec<f64> = cw.iter().map(|c| c.1).collect();
        let k_cap = self.tun.k_slices.min(points.len()).max(1);
        let slice = (1..=k_cap)
            .find_map(|k| medoid::pam(&points, &weights, k, &self.rows, self.tun.medoid_eps))?;
        let inv = 1.0 / (typed as f64).sqrt();
        let fw = medoid::fit_w_approx(&slice, &points, &mem.w, &mem.w_pts, &self.rows, inv);
        let fv = medoid::fit_w_approx(&slice, &points, &mem.v, &mem.v_pts, &self.rows, inv);
        Some((fw, fv))
    }
}

/// Cluster both impulse supports to the smallest medoid count (≤ `m_max`)
/// whose radius fits `ε`; `None` when either side misses it, keeping the
/// exact kernel (plan round 6 quality control).
fn cluster_mem(imp: &Impulses, rows: &[SimRow], tun: &Tunables) -> Option<MemClusters> {
    let (w, w_pts) = cluster_side(&imp.sup_w, &imp.iw, rows, tun.m_max, tun.medoid_eps)?;
    let (v, v_pts) = cluster_side(&imp.sup_v, &imp.iv, rows, tun.m_max, tun.medoid_eps)?;
    Some(MemClusters { w, w_pts, v, v_pts })
}

/// One impulse-support clustering: medoids chosen by |weight| (a signed
/// net impulse must not invert the PAM cost), cluster weights then
/// restored to the members' signed sums.
fn cluster_side(
    support: &[usize],
    imp: &[f64],
    rows: &[SimRow],
    m_max: usize,
    eps: f64,
) -> Option<(Vec<medoid::Cluster>, Vec<usize>)> {
    let weights: Vec<f64> = support.iter().map(|&j| imp[j].abs()).collect();
    let cap = m_max.min(support.len()).max(1);
    // One ε-isolation scan for the whole `k` search ([`medoid::pam`]
    // would repeat it per retry): more than `cap` points without an ε
    // partner ⇒ no `k ≤ cap` can fit, skip the search entirely. v1's
    // digraph space hits this — the escape hatch's cost there is one
    // early-exit scan, not `cap` full PAM runs.
    if support.len() > cap {
        let mut lonely = 0;
        for (ai, &a) in support.iter().enumerate() {
            if support
                .iter()
                .enumerate()
                .all(|(bi, &b)| bi == ai || medoid::dist(rows, a, b) > eps)
            {
                lonely += 1;
                if lonely > cap {
                    return None;
                }
            }
        }
    }
    let mut clusters = (1..=cap).find_map(|k| medoid::pam(support, &weights, k, rows, eps))?;
    for c in &mut clusters {
        c.weight = c.members.iter().map(|&i| imp[support[i]]).sum();
    }
    Some((clusters, support.to_vec()))
}

/// One candidate for selection: a slice of a text plus the two shape
/// terms its own properties earned (the app's weighted criteria, digested).
#[derive(Debug, Clone, Copy)]
pub struct Candidate<'a> {
    /// Corpus text the slice came from.
    pub text_id: &'a str,
    /// Whether this slice is prose or code: it decides *which* profile the
    /// model rows are weighted with and which pool the per-term maximums
    /// are taken over, so 62 English songs cannot out-normalize 5 code
    /// files (`plans/source-selection.md`).
    pub kind: Kind,
    /// `length` criterion's contribution: `weight · falloff(words)` (0 when
    /// that row is off). Measured on the slice, because the slice is what
    /// gets practised.
    pub length: f64,
    /// `difficulty` criterion's contribution, same shape as [`Self::length`].
    pub difficulty: f64,
    /// The configuration's requirement damper for this slice
    /// (`RecoConfig::shape_damp`): `1.0` unless a row is set to
    /// `requirement` and the slice misses it, in which case well below `1`.
    /// Multiplies the metric — the soft filter that keeps a far miss in the
    /// pool but far behind any hit.
    pub damp: f64,
    /// Char range of the slice inside the text.
    pub start: usize,
    /// Slice length in chars.
    pub len: usize,
}

/// What each criterion contributed to one slice's score — the breakdown the
/// “why this passage” line reads, and the reason the metric is a sum: a
/// term that is off is exactly `0`, not a multiplier of 1.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Terms {
    /// Weighted length falloff of the slice.
    pub length: f64,
    /// Weighted difficulty falloff of the slice.
    pub difficulty: f64,
    /// `w_weak · fit_w / max fit_w`.
    pub weak: f64,
    /// `w_speed · fit_v / max fit_v`.
    pub speed: f64,
    /// `w_nov · nov / max nov` for the slice's text.
    pub nov: f64,
}

impl Terms {
    /// Sum of the five terms: what multiplies `cool` (after the `1` base).
    #[must_use]
    pub fn total(&self) -> f64 {
        self.length + self.difficulty + self.weak + self.speed + self.nov
    }
}

/// How much the three model-measured criteria count, in the same units as
/// [`Terms`] — the recommendation configuration's `weakness`, `speed` and
/// `novelty` weights, as plain numbers.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Prefs {
    /// Weight of the weakness term.
    pub weak: f64,
    /// Weight of the speed term.
    pub speed: f64,
    /// Weight of the novelty term.
    pub nov: f64,
}

impl Prefs {
    /// Whether either fit-driven row is on. With both off there is nothing
    /// for the kernel to answer, and [`selection_weights`] skips the fit.
    #[must_use]
    pub fn wants_fit(&self) -> bool {
        self.weak > 0.0 || self.speed > 0.0
    }
}

/// A candidate after the model, the criteria and the text's history are
/// folded in.
#[derive(Debug, Clone, Copy)]
pub struct ScoredSlice<'a> {
    /// The candidate itself.
    pub cand: Candidate<'a>,
    /// Weakness-layer density fit.
    pub fit_w: f64,
    /// Speed-layer density fit.
    pub fit_v: f64,
    /// `fit_w + speed_gain·fit_v` — the raw need the stats overlay ranks by.
    pub need: f64,
    /// Text-level history factor `cool(t)`: settling, novel boost, recency.
    pub cool: f64,
    /// Per-criterion contributions (see [`Terms`]).
    pub terms: Terms,
    /// The sampling weight: `cool · (1 + terms.total())`.
    pub metric: f64,
}

/// Score every candidate: the model's fits, the text's history and the
/// additive per-criterion [`Terms`].
///
/// Each model layer normalizes over its own maximum **within its kind**
/// (prose · code, [`Candidate::kind`]) and is weighted by that kind's
/// [`Prefs`] — a small code pool and a big song pool then each have their
/// own champion, and the two profiles pull independently. The maxima hang
/// the terms on a base of `1`: a slice no criterion wants still weighs
/// `cool`, nothing is ever starved. The candidate's `damp` then multiplies
/// the metric — the configuration's requirement damper, which is what stops
/// a large mass of `requirement` misses from out-sampling the few slices
/// that actually hit (an additive term alone loses that arithmetic). With
/// neither fit-driven row on for a kind, its candidates ask the kernel
/// nothing — a preference-only pick costs no fit. A cold pool (no attempts)
/// gets zero weakness and zero speed, and a uniform novelty term, so its
/// metric is `cool · (1 + shape) · damp` exactly as a shape-only sampler
/// would write it.
#[must_use]
pub fn selection_weights<'a>(
    cands: &[Candidate<'a>],
    seqs: &TextSituations,
    history: &TextHistory,
    kernel: &mut Kernel,
    now: f64,
) -> Vec<ScoredSlice<'a>> {
    let tun = kernel.tunables();
    let prefs = [
        kernel.kind_prefs(Kind::Prose),
        kernel.kind_prefs(Kind::Code),
    ];
    let mut scored: Vec<ScoredSlice> = Vec::with_capacity(cands.len());
    for c in cands {
        let (fit_w, fit_v) = if prefs[Kernel::kind_index(c.kind)].wants_fit() {
            seqs.get(c.text_id)
                .map_or((0.0, 0.0), |seq| kernel.fit(seq, c.start, c.len))
        } else {
            (0.0, 0.0)
        };
        let cool = history.factor(c.text_id, now, &tun);
        scored.push(ScoredSlice {
            cand: *c,
            fit_w,
            fit_v,
            need: fit_w + tun.speed_gain * fit_v,
            cool,
            terms: Terms {
                length: c.length,
                difficulty: c.difficulty,
                ..Terms::default()
            },
            metric: 0.0,
        });
    }
    // `nov(t) = 1/(1 + visits)`: unseen texts top the scale. A corpus nobody
    // has tried normalizes to one constant, i.e. no pull at all.
    let nov_of = |id: &str| 1.0 / (1.0 + f64::from(history.visits(id)));
    // The per-term maximums are per kind: the champion of a 5-file code
    // pool must not be measured against the 62nd English song.
    let max_of = |pick: &dyn Fn(&ScoredSlice) -> f64, kind: Kind| {
        scored
            .iter()
            .filter(|s| s.cand.kind == kind)
            .map(pick)
            .fold(0.0_f64, f64::max)
    };
    let max = |kind: Kind| {
        [
            max_of(&|s| s.fit_w, kind),
            max_of(&|s| s.fit_v, kind),
            max_of(&|s| nov_of(s.cand.text_id), kind),
        ]
    };
    let maxima = [
        (Kind::Prose, max(Kind::Prose)),
        (Kind::Code, max(Kind::Code)),
    ];
    for s in &mut scored {
        let kind = s.cand.kind;
        let p = prefs[Kernel::kind_index(kind)];
        let [max_w, max_v, max_nov] = maxima[Kernel::kind_index(kind)].1;
        if max_w > 0.0 {
            s.terms.weak = p.weak * s.fit_w / max_w;
        }
        if max_v > 0.0 {
            s.terms.speed = p.speed * s.fit_v / max_v;
        }
        if max_nov > 0.0 {
            s.terms.nov = p.nov * nov_of(s.cand.text_id) / max_nov;
        }
        s.metric = s.cool * (1.0 + s.terms.total()) * s.cand.damp;
    }
    scored
}

/// The criterion that did most to make `s` the pick: the row the “why this
/// passage” line names, out of `length · difficulty · weakness · speed ·
/// novelty`. Those five compete on their own values; when no criterion is on,
/// the text's history answers instead (`novelty` for an untried text,
/// `settling` for one that has been practiced), and a pool nobody and nothing
/// has preferences about is simply `even`.
#[must_use]
pub fn dominant_factor(s: &ScoredSlice) -> &'static str {
    let rows = [
        ("length", s.terms.length),
        ("difficulty", s.terms.difficulty),
        ("weakness", s.terms.weak),
        ("speed", s.terms.speed),
        ("novelty", s.terms.nov),
    ];
    if let Some((name, best)) = rows
        .into_iter()
        .reduce(|a, b| if b.1 > a.1 { b } else { a })
        && best > 0.0
    {
        return name;
    }
    if (s.cool - 1.0).abs() > 1e-6 {
        if s.cool > 1.0 { "novelty" } else { "settling" }
    } else {
        "even"
    }
}

/// Optional k-medoids compression (plan round 6) — the pre-built escape
/// hatch for near-bijective `identify` versions, off the exact path.
///
/// Both sides of the kernel cluster around medoids with `dist = 1 − sim`
/// (unit φ rows make it a metric). `engages` gates on the per-selection
/// pair-call estimate; when the best clustering radius misses `ε` the
/// caller keeps the exact fit — the approximation is optional, never
/// silently lossy.
pub mod medoid {
    use crate::sim::{self, SimRow};

    /// Clustering gate.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Mode {
        /// Always the exact sparse path (v1 default regime).
        Off,
        /// Exact while the call estimate fits the budget, clustered above.
        Auto,
        /// Always cluster (benches, approximation-error studies).
        Force,
    }

    /// Does the medoid path take over for this selection?
    #[must_use]
    pub fn engages(mode: Mode, exact_calls: usize, budget: usize) -> bool {
        match mode {
            Mode::Off => false,
            Mode::Auto => exact_calls > budget,
            Mode::Force => true,
        }
    }

    /// One medoid cluster: a representative point, its members and the
    /// summed weights it carries in a fit sum.
    #[derive(Debug, Clone)]
    pub struct Cluster {
        /// Index into the clustered point list.
        pub medoid: usize,
        /// Member indices.
        pub members: Vec<usize>,
        /// Summed weight of the members.
        pub weight: f64,
        /// Max member→medoid dissimilarity.
        pub radius: f64,
    }

    /// Dissimilarity `1 − sim` over φ rows.
    #[must_use]
    pub fn dist(rows: &[SimRow], a: usize, b: usize) -> f64 {
        1.0 - sim::sim(&rows[a], &rows[b])
    }

    /// PAM over `points` (φ-row indices) with the given weights: greedy
    /// BUILD (weighted 1-medoid, then max-sum additions) followed by
    /// SWAP rounds until no single medoid swap lowers the total weighted
    /// member distance.
    ///
    /// Returns the clustering iff its radius fits `eps`; the caller
    /// retries smaller `k` or falls back to exact scoring otherwise.
    #[must_use]
    #[allow(clippy::too_many_lines)] // one classic algorithm, kept together
    pub fn pam(
        points: &[usize],
        weights: &[f64],
        k: usize,
        rows: &[SimRow],
        eps: f64,
    ) -> Option<Vec<Cluster>> {
        if points.len() != weights.len() {
            return None; // defensive: broken input asks for the exact path
        }
        if points.is_empty() {
            return Some(Vec::new());
        }
        if k >= points.len() {
            // Every point its own medoid: radius 0.
            return Some(
                (0..points.len())
                    .map(|i| Cluster {
                        medoid: i,
                        members: vec![i],
                        weight: weights[i],
                        radius: 0.0,
                    })
                    .collect(),
            );
        }
        // A signed net impulse must not invert the PAM cost: medoids are
        // chosen by |weight|; cluster weights stay signed sums.
        let aw: Vec<f64> = weights.iter().map(|w| w.abs()).collect();
        // Isolation bail: a point whose nearest partner is farther than ε
        // can only ever be a singleton cluster, so more than `k` of them
        // make radius ≤ ε unreachable. In v1's digraph space this is the
        // common case, and it bails after (k+1)·n distance calls instead
        // of grinding through BUILD + SWAP per retry of the k search.
        let n = points.len();
        let mut lonely = 0;
        for i in 0..n {
            if (0..n)
                .filter(|&j| j != i)
                .all(|j| dist(rows, points[i], points[j]) > eps)
            {
                lonely += 1;
                if lonely > k {
                    return None;
                }
            }
        }
        // Pairwise distances are cached once per call: SWAP evaluates
        // thousands of trial configurations and would otherwise re-dot
        // φ rows for every one. `n` is the clustered point count (the
        // impulse support or one slice's distinct situations), not the
        // corpus — a few hundred at most.
        let mut dm = vec![0.0; n * n];
        for i in 0..n {
            for j in i + 1..n {
                let d = dist(rows, points[i], points[j]);
                dm[i * n + j] = d;
                dm[j * n + i] = d;
            }
        }
        let d = |a: usize, b: usize| dm[a * n + b];
        // BUILD: weighted 1-medoid, then max-sum additions.
        let mut medoids: Vec<usize> = Vec::with_capacity(k);
        let mut best = usize::MAX;
        let mut best_cost = f64::INFINITY;
        for i in 0..n {
            let cost: f64 = (0..n).map(|j| aw[j] * d(i, j)).sum();
            if cost < best_cost {
                best_cost = cost;
                best = i;
            }
        }
        medoids.push(best);
        while medoids.len() < k {
            // Max-sum: the point farthest (weighted) from the medoid set.
            let next = (0..n)
                .filter(|i| !medoids.contains(i))
                .max_by(|a, b| {
                    let dd = |i: &usize| {
                        aw[*i]
                            * medoids
                                .iter()
                                .map(|m| d(*i, *m))
                                .fold(f64::INFINITY, f64::min)
                    };
                    dd(a).total_cmp(&dd(b))
                })
                .unwrap_or(medoids[0]);
            medoids.push(next);
        }
        // SWAP: greedy improvement until stable, bounded — this is the
        // optional escape hatch, and a first-improvement scan over a
        // cached matrix converges in a few rounds (the exact fallback
        // keeps a never-converged clustering harmless).
        let total = |medoids: &[usize]| -> f64 {
            (0..n)
                .map(|i| {
                    aw[i]
                        * medoids
                            .iter()
                            .map(|m| d(i, *m))
                            .fold(f64::INFINITY, f64::min)
                })
                .sum()
        };
        let mut cur = total(&medoids);
        for _ in 0..SWAP_ROUNDS_CAP {
            let mut improved = false;
            for slot in 0..medoids.len() {
                for cand in 0..n {
                    if medoids.contains(&cand) {
                        continue;
                    }
                    let mut trial = medoids.clone();
                    trial[slot] = cand;
                    let t = total(&trial);
                    if t < cur - 1e-12 {
                        medoids = trial;
                        cur = t;
                        improved = true;
                        break;
                    }
                }
                if improved {
                    break;
                }
            }
            if !improved {
                break;
            }
        }
        // Assign members, sum weights, measure radius.
        let mut clusters: Vec<Cluster> = medoids
            .iter()
            .map(|&m| Cluster {
                medoid: m,
                members: Vec::new(),
                weight: 0.0,
                radius: 0.0,
            })
            .collect();
        for (i, &w) in weights.iter().enumerate() {
            let (mut best_c, mut best_d) = (0, f64::INFINITY);
            for (c, medoid_idx) in medoids.iter().enumerate() {
                let dd = d(i, *medoid_idx);
                if dd < best_d {
                    best_d = dd;
                    best_c = c;
                }
            }
            let c = &mut clusters[best_c];
            c.members.push(i);
            c.weight += w;
            c.radius = c.radius.max(best_d);
        }
        if clusters.iter().any(|c| c.radius > eps) {
            return None;
        }
        Some(clusters)
    }

    /// Bound on SWAP rounds (see [`pam`] — the bounded scan plus the
    /// exact fallback makes non-convergence harmless).
    const SWAP_ROUNDS_CAP: usize = 12;

    /// Approximated weakness fit from two clusterings:
    /// `Σ_a ω(n_a)·max(0, Σ_b w_b·sim(med_a, med_b)) / √typed`.
    ///
    /// `slice_clusters` carry `ω(n)` weights, `mem_clusters` the net
    /// impulses; rows are indexed through each side's point list.
    #[must_use]
    pub fn fit_w_approx(
        slice_clusters: &[Cluster],
        slice_points: &[usize],
        mem_clusters: &[Cluster],
        mem_points: &[usize],
        rows: &[SimRow],
        inv_sqrt_len: f64,
    ) -> f64 {
        slice_clusters
            .iter()
            .map(|a| {
                let w: f64 = mem_clusters
                    .iter()
                    .map(|b| {
                        b.weight
                            * sim::sim(&rows[slice_points[a.medoid]], &rows[mem_points[b.medoid]])
                    })
                    .sum();
                a.weight * w.max(0.0) * inv_sqrt_len
            })
            .sum()
    }

    /// Pair-call estimate for the exact path on one candidate set:
    /// `distinct slice situations × (weakness + speed support)`.
    #[must_use]
    pub fn call_estimate(distinct_slice_sits: usize, support: (usize, usize)) -> usize {
        distinct_slice_sits.saturating_mul(support.0.saturating_add(support.1))
    }
}

#[cfg(test)]
mod tests;
