//! Partial metrics of named slices (plan `named-slices`). A run is
//! attributed to every slice it **overlaps**, but a slice page shows
//! only the part of the run that lies inside the slice: the accuracy of
//! its in-slice keystrokes and the engine's net-WPM definition restricted
//! to their span. History keeps storing whole runs — everything here is
//! recomputed from the keylog, nothing is a new record.

use typetrainer_core::engine::wpm_at;

use crate::history::Attempt;

/// Whether two char ranges `(start, len)` overlap. Half-open: ranges
/// that only touch at an edge do not.
///
/// ```
/// # use typetrainer_stats::slice_metrics::overlaps;
/// assert!(overlaps((0, 10), (5, 10)));
/// assert!(!overlaps((0, 10), (10, 5)), "touching edges are not overlap");
/// assert!(overlaps((0, 100), (20, 10)), "containment is overlap");
/// ```
#[must_use]
pub fn overlaps(a: (usize, usize), b: (usize, usize)) -> bool {
    a.0 < b.0.saturating_add(b.1) && b.0 < a.0.saturating_add(a.1)
}

/// Chars shared by two `(start, len)` ranges; 0 when disjoint. The
/// weight a run carries in its slice's EWPM.
#[must_use]
pub fn shared_chars(a: (usize, usize), b: (usize, usize)) -> usize {
    let lo = a.0.max(b.0);
    let hi = a.0.saturating_add(a.1).min(b.0.saturating_add(b.1));
    hi.saturating_sub(lo)
}

/// The measurable part of a run inside a slice range.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Partial {
    /// Net WPM over the in-slice keystrokes (correct keystrokes only,
    /// 5 chars = 1 word — the engine's definition, restricted).
    pub wpm: f64,
    /// Accuracy over the in-slice keystrokes: `correct / keys`.
    pub acc: f64,
    /// In-slice keystrokes logged.
    pub keys: usize,
    /// In-slice keystrokes that hit.
    pub correct: usize,
    /// Chars the run shares with the slice (its EWPM weight).
    pub in_chars: usize,
}

/// Recompute the metrics of `attempt` restricted to `range`
/// (`start..start+len` in whole-text coords).
///
/// * **No keylog at all** (old or trimmed logs): the attempt's stored
///   `wpm`/`acc` stand for the slice too — better than showing nothing.
/// * **A log but no keystroke inside the range**: `None`. The run grazed
///   the slice without being measured in it; the page lists it with an
///   em-dash and EWPM/charts skip it.
///
/// Time in range spans the first to the last in-slice keystroke: pauses
/// inside the slice count, pauses outside it do not. A lone in-slice
/// keystroke (or a zero-span log) takes the run's average pace for its
/// dt.
///
/// ```
/// # use typetrainer_stats::history::{Attempt, KeyRecord, ModeTag};
/// # use typetrainer_stats::slice_metrics::partial;
/// let attempt = Attempt {
///     finished_at: 1_000,
///     text_id: "books/en/x".into(),
///     mode: ModeTag::Whole,
///     start: 0,
///     len: 20,
///     dur_s: 60.0,
///     wpm: 20.0,
///     acc: 0.8,
///     keys: vec![
///         KeyRecord::correct(0.0, 2),
///         KeyRecord::wrong(12.0, 14, 'x'),
///         KeyRecord::correct(60.0, 15),
///     ],
/// };
/// let p = partial(&attempt, (10, 10)).expect("two keys inside");
/// assert_eq!((p.keys, p.correct), (2, 1));
/// assert!((p.acc - 0.5).abs() < 1e-9);
/// // 1 correct key over 48 s: (1/5) words per (48/60) min.
/// assert!((p.wpm - 0.25).abs() < 1e-9, "outside keys never count");
/// ```
#[must_use]
pub fn partial(attempt: &Attempt, range: (usize, usize)) -> Option<Partial> {
    let shared = shared_chars((attempt.start, attempt.len), range);
    if attempt.keys.is_empty() {
        return Some(Partial {
            wpm: attempt.wpm,
            acc: attempt.acc,
            keys: 0,
            correct: 0,
            in_chars: shared,
        });
    }
    let end = range.0.saturating_add(range.1);
    let mut keys = 0_usize;
    let mut correct = 0_usize;
    let mut first_at = 0.0;
    let mut last_at = 0.0;
    for key in &attempt.keys {
        if key.pos < range.0 || key.pos >= end {
            continue;
        }
        if keys == 0 {
            first_at = key.at;
        }
        keys += 1;
        last_at = key.at;
        if key.ok {
            correct += 1;
        }
    }
    if keys == 0 {
        return None;
    }
    let mut secs = last_at - first_at;
    if secs <= 0.0 {
        // A single in-slice keystroke (or a simultaneous log): the
        // run's average pace stands for its dt.
        let pace = attempt.dur_s / attempt.keys.len().max(1) as f64;
        secs = pace.max(f64::EPSILON);
    }
    Some(Partial {
        wpm: wpm_at(correct, secs),
        acc: correct as f64 / keys as f64,
        keys,
        correct,
        in_chars: shared,
    })
}

#[cfg(test)]
mod tests;
