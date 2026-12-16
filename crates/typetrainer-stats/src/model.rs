//! The weakness + speed model over the event log, evaluated at an
//! explicit `now` (plan `practice-stats` “Fit math” / “Speed fit”).
//!
//! Events collapse to **net impulses per situation**
//! (`imp·(ok ? −κ : +1)·e^(−age/τ)`), the similarity kernel smears them
//! over similar situations, and slowness is measured against the user's
//! own decayed-median baseline `R(T)` — repeated failures compound,
//! successes damp but never go negative, everything forgets.
//!
//! This is the dense evaluation used by the stats overlay (hundreds of
//! interned situations ⇒ hundreds × support dots, trivially cheap). The
//! selection hot path reuses the same math sparse over the impulse
//! support — see [`crate::score`].

use crate::attribution::{SituationEvent, events};
use crate::history::Attempt;
use crate::keyboard::KeyboardProfile;
use crate::sim::{self, SimRow, sim_features};
use crate::situation::{SitId, Situation, Situational};
use crate::tunables::Tunables;

/// One interned situation's aggregate standing at evaluation time.
#[derive(Debug, Clone, PartialEq)]
pub struct SituationStat {
    /// The situation itself (display identity).
    pub situation: Situation,
    /// Smeared net weakness impulse (can be negative: over-practiced).
    pub w: f64,
    /// Smeared relative-slowness fit (≥ 0).
    pub v: f64,
    /// Ranking score `max(0, W) + speed_gain·max(0, V)`.
    pub need: f64,
    /// Logged failures at this exact situation.
    pub fail: u32,
    /// Logged hits at this exact situation.
    pub ok: u32,
    /// Decayed mean latency over baseline `R(T)` (`None` = no baseline
    /// or no measured hits).
    pub lat_ratio: Option<f64>,
}

/// The model: interned situations, their event history, and the knobs.
#[derive(Debug)]
pub struct Model {
    store: Situational,
    events: Vec<SituationEvent>,
    profile: KeyboardProfile,
    tun: Tunables,
}

impl Model {
    /// An empty model with the given keyboard and knobs.
    #[must_use]
    pub fn new(profile: KeyboardProfile, tun: Tunables) -> Self {
        Self {
            store: Situational::new(),
            events: Vec::new(),
            profile,
            tun,
        }
    }

    /// Train on the whole log; `text_of` resolves a text id to its
    /// content (`None` = text gone — those attempts are skipped). The
    /// returned slices live as long as the text store (`'t`), not as
    /// long as the id argument — so closures over a corpus borrow pass
    /// the borrow checker.
    #[must_use]
    pub fn train<'t>(
        attempts: &[Attempt],
        text_of: impl Fn(&str) -> Option<&'t str>,
        profile: KeyboardProfile,
        tun: Tunables,
    ) -> Self {
        let mut model = Self::new(profile, tun);
        for attempt in attempts {
            if let Some(text) = text_of(&attempt.text_id) {
                model.absorb(attempt, text);
            }
        }
        model
    }

    /// Fold one finished attempt into the event history.
    pub fn absorb(&mut self, attempt: &Attempt, text: &str) {
        let fresh = events(attempt, text, &self.profile, &mut self.store);
        self.events.extend(fresh);
    }

    /// The situation store (ids are stable while the model lives).
    #[must_use]
    pub fn store(&self) -> &Situational {
        &self.store
    }

    /// The full attributed event log.
    #[must_use]
    pub fn events(&self) -> &[SituationEvent] {
        &self.events
    }

    /// The knobs.
    #[must_use]
    pub fn tunables(&self) -> &Tunables {
        &self.tun
    }

    /// The keyboard.
    #[must_use]
    pub fn profile(&self) -> &KeyboardProfile {
        &self.profile
    }

    /// `R(T)`: decay-weighted median latency over correct keystrokes —
    /// the user's reference speed (median: thinking pauses make latency
    /// heavy-tailed; decay: it tracks improvement).
    #[must_use]
    pub fn baseline(&self, now: f64) -> Option<f64> {
        let mut samples: Vec<(f64, f64)> = self
            .events
            .iter()
            .filter(|e| e.ok)
            .filter_map(|e| {
                let w = decay(now - e.t, self.tun.tau_v);
                (w > 0.0).then_some((e.latency?, w))
            })
            .collect();
        weighted_median(&mut samples)
    }

    /// Collapse the event log into the two net-impulse vectors at `now`,
    /// with their sparse supports and the baseline the speed layer was
    /// measured against — the raw material of slice scoring
    /// ([`crate::score`]) and of [`Self::weakest`].
    #[must_use]
    pub fn impulses(&self, now: f64) -> Impulses {
        let n = self.store.len();
        let base = self.baseline(now);
        let mut iw = vec![0.0; n];
        let mut iv = vec![0.0; n];
        for e in &self.events {
            let Ok(i) = usize::try_from(e.sit) else {
                continue;
            };
            let w = decay(now - e.t, self.tun.tau);
            if w > 0.0 {
                iw[i] += e.imp * if e.ok { -self.tun.kappa } else { 1.0 } * w;
            }
            if e.ok {
                let wv = decay(now - e.t, self.tun.tau_v);
                if let (Some(lat), Some(r)) = (e.latency, base)
                    && r > 0.0
                    && wv > 0.0
                {
                    iv[i] += (lat / r - 1.0).max(0.0) * wv;
                }
            }
        }
        let sup_w: Vec<usize> = (0..n).filter(|&i| iw[i].abs() > f64::EPSILON).collect();
        let sup_v: Vec<usize> = (0..n).filter(|&i| iv[i].abs() > f64::EPSILON).collect();
        Impulses {
            iw,
            iv,
            sup_w,
            sup_v,
            baseline: base,
        }
    }

    /// The text's `SitId` sequence, interning new situations into this
    /// model's store (candidate scoring's cached per-text precompute).
    #[must_use]
    pub fn seq_of(&mut self, text: &str) -> Vec<Option<SitId>> {
        crate::attribution::sit_sequence(text, &self.profile, &mut self.store)
    }

    /// The φ feature row of every interned situation, id-ordered — the
    /// memory-side precompute the scorer and medoid path share.
    #[must_use]
    pub fn rows(&self) -> Vec<SimRow> {
        self.store
            .all()
            .iter()
            .map(|s| sim_features(s, &self.profile, self.tun.kbd_weight))
            .collect()
    }

    /// Situations ranked by `need = max(0,W) + speed_gain·max(0,V)`,
    /// strongest first, truncated to `limit`.
    #[must_use]
    pub fn weakest(&self, now: f64, limit: usize) -> Vec<SituationStat> {
        let n = self.store.len();
        if n == 0 {
            return Vec::new();
        }
        let imp = self.impulses(now);
        let base = imp.baseline;
        let mut fail = vec![0; n];
        let mut ok = vec![0; n];
        let mut lat_num = vec![0.0; n];
        let mut lat_den = vec![0.0; n];
        for e in &self.events {
            let Ok(i) = usize::try_from(e.sit) else {
                continue;
            };
            if e.ok {
                ok[i] += 1;
                let wv = decay(now - e.t, self.tun.tau_v);
                if let (Some(lat), Some(r)) = (e.latency, base)
                    && r > 0.0
                    && wv > 0.0
                {
                    lat_num[i] += lat * wv;
                    lat_den[i] += wv;
                }
            } else {
                fail[i] += 1;
            }
        }
        let rows: Vec<SimRow> = self
            .store
            .all()
            .iter()
            .map(|s| sim_features(s, &self.profile, self.tun.kbd_weight))
            .collect();
        let mut stats: Vec<SituationStat> = self
            .store
            .all()
            .iter()
            .enumerate()
            .map(|(i, &situation)| {
                let w = smeared(&rows, i, &imp.sup_w, &imp.iw);
                let v = smeared(&rows, i, &imp.sup_v, &imp.iv);
                let lat_ratio = match base {
                    Some(r) if r > 0.0 && lat_den[i] > 0.0 => Some(lat_num[i] / lat_den[i] / r),
                    _ => None,
                };
                SituationStat {
                    situation,
                    w,
                    v,
                    need: w.max(0.0) + self.tun.speed_gain * v.max(0.0),
                    fail: fail[i],
                    ok: ok[i],
                    lat_ratio,
                }
            })
            .filter(|s| s.need > 1e-9)
            .collect();
        stats.sort_by(|a, b| {
            b.need
                .total_cmp(&a.need)
                .then_with(|| b.fail.cmp(&a.fail))
                .then_with(|| a.situation.cmp(&b.situation))
        });
        stats.truncate(limit);
        stats
    }
}

/// Net-impulse vectors at evaluation time (the sparse kernel inputs,
/// plan `practice-stats` “Precompute vs hot path”).
#[derive(Debug, Clone)]
pub struct Impulses {
    /// Dense net-impulse vector of the weakness layer.
    pub iw: Vec<f64>,
    /// Dense net-impulse vector of the speed layer.
    pub iv: Vec<f64>,
    /// Indices where `iw` is nonzero — the sim-dot support.
    pub sup_w: Vec<usize>,
    /// Indices where `iv` is nonzero.
    pub sup_v: Vec<usize>,
    /// The baseline `R(T)` the speed layer was measured against.
    pub baseline: Option<f64>,
}

/// Kernel smear: `Σ_{j∈support} sim(row_i, row_j) · imp[j]` — the dot
/// work shared by [`Model::weakest`] and the selection scorer, always
/// over the SPARSE support (sim on the fly, never a table).
#[must_use]
pub(crate) fn smeared(rows: &[SimRow], i: usize, support: &[usize], imp: &[f64]) -> f64 {
    support
        .iter()
        .map(|&j| sim::sim(&rows[i], &rows[j]) * imp[j])
        .sum()
}

/// `e^(−age/τ)` with the [`Tunables::decay_cutoff`] floor applied
/// (weights below it are treated as gone, bounding the working set);
/// future-dated events (clock skew) weigh full.
#[must_use]
pub(crate) fn decay(age: f64, tau: f64) -> f64 {
    let cutoff = Tunables::default().decay_cutoff;
    if age <= 0.0 {
        return 1.0;
    }
    let w = (-age / tau).exp();
    if w >= cutoff { w } else { 0.0 }
}

/// Weighted median of `(value, weight)` samples (~the plan's 15 lines:
/// sort, accumulate weights to half).
#[must_use]
pub(crate) fn weighted_median(samples: &mut [(f64, f64)]) -> Option<f64> {
    if samples.is_empty() {
        return None;
    }
    samples.sort_by(|a, b| a.0.total_cmp(&b.0));
    let total: f64 = samples.iter().map(|(_, w)| w).sum();
    if total <= 0.0 || !total.is_finite() {
        return None;
    }
    let mut acc = 0.0;
    for (value, w) in samples.iter().copied() {
        acc += w;
        if acc >= total / 2.0 {
            return Some(value);
        }
    }
    samples.last().map(|(v, _)| *v)
}

#[cfg(test)]
mod tests;
