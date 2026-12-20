//! Attempt-log series for the Stats screen (plan `improved-statistics`):
//! language rollups, the headline EWPM and the year chart's raw dots and
//! trend line.
//!
//! The headline metric is **EWPM** — the exponentially weighted average of
//! recent run speeds, *weighted by text length* (owner rule: a long run
//! says more about the hands than a short one). Order the selection newest
//! first, cap it to `span` runs and give run `i` the weight
//! `w_i = len_i · (1 − α)^i` with `α = 2/(span+1)`; then
//! `EWPM = Σ wᵢ·wpmᵢ / Σ wᵢ`. `len` is the slice length in chars — a
//! relative weight only, its unit cancels. Clock-free like the rest of
//! the crate: "now" enters only through the explicit `since`/`until` of
//! [`dots`].

use std::borrow::Borrow;

use crate::history::Attempt;

/// The run window the Stats screen headline uses.
pub const DEFAULT_SPAN: usize = 100;

/// The bucket for an attempt whose id carries no language segment.
pub const NO_LANGUAGE: &str = "(none)";

/// The bucket for an attempt whose id carries no category segment.
pub const NO_CATEGORY: &str = "(none)";

/// The category an attempt was typed in: the first `id` segment
/// (`books/en/alice` → `books`) — the top level of the Stats drill-down.
/// Ids with no usable first segment bucket into [`NO_CATEGORY`].
#[must_use]
pub fn category_of(text_id: &str) -> &str {
    text_id
        .split('/')
        .next()
        .filter(|cat| !cat.is_empty())
        .unwrap_or(NO_CATEGORY)
}

/// The language an attempt was typed in: the second `id` segment
/// (`books/en/alice` → `en`); for `algorithms` that is the programming
/// language, which counts as a typed language. Ids with fewer segments
/// (or an empty middle one) bucket into [`NO_LANGUAGE`].
#[must_use]
pub fn language_of(text_id: &str) -> &str {
    text_id
        .split('/')
        .nth(1)
        .filter(|lang| !lang.is_empty())
        .unwrap_or(NO_LANGUAGE)
}

/// Every language present in the log with its run count, ordered as
/// asked (default [`Order::Runs`] — most-run first) — the vertical
/// selector's rows (an `All` pseudo-row is the UI's). The root selector,
/// the root-language index math and the crumbs all read this same
/// order, so the index arithmetic stays aligned.
///
/// Every entry point here takes `Borrow<Attempt>` so a caller holding
/// `&[&Attempt]` — the Stats screen filters the log every frame — pays
/// for the filter, never for cloning keystroke logs.
#[must_use]
pub fn languages<A: Borrow<Attempt>>(attempts: &[A], order: Order) -> Vec<(String, usize)> {
    ordered(rollup(attempts, |id| language_of(id)), order)
}

/// The kinds (first id segments) typed in the log in the asked order —
/// the by-type tab's kind rows.
#[must_use]
pub fn kinds<A: Borrow<Attempt>>(attempts: &[A], order: Order) -> Vec<(String, usize)> {
    ordered(rollup(attempts, |id| category_of(id)), order)
}

/// The languages typed within one kind in the asked order — the by-type
/// tab's second level.
#[must_use]
pub fn languages_in<A: Borrow<Attempt>>(
    attempts: &[A],
    kind: &str,
    order: Order,
) -> Vec<(String, usize)> {
    let within: Vec<&Attempt> = attempts
        .iter()
        .map(Borrow::borrow)
        .filter(|a| category_of(&a.text_id) == kind)
        .collect();
    languages(&within, order)
}

/// The kinds typed within one language in the asked order — the by-lang
/// tab's second level (the mirror of [`languages_in`], owner 2026-12-19:
/// "the by language tab should be just the same as the by type, but the
/// type and language are swapped").
#[must_use]
pub fn kinds_in<A: Borrow<Attempt>>(
    attempts: &[A],
    lang: &str,
    order: Order,
) -> Vec<(String, usize)> {
    let within: Vec<&Attempt> = attempts
        .iter()
        .map(Borrow::borrow)
        .filter(|a| language_of(&a.text_id) == lang)
        .collect();
    kinds(&within, order)
}

/// The row order the Stats sidebar cycles through with `o` / `Shift+O`
/// (round 14, owner: "All the elements in the left bar should be by
/// default ordered by number of runs. There should be a 'o' hotkey that
/// cycles the order, 'shift + o' cycles the opposite way").
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    /// Most runs first, ties by name — the default.
    #[default]
    Runs,
    /// By name, A to Z.
    Name,
    /// Most recent run first, ties by name.
    Recent,
}

impl Order {
    /// The cycle `o` walks; `Shift+O` walks it backwards.
    pub const CYCLE: [Order; 3] = [Self::Runs, Self::Name, Self::Recent];

    /// The order after this one, `back` walking the cycle in reverse.
    #[must_use]
    pub fn next(self, back: bool) -> Self {
        let at = Self::CYCLE
            .iter()
            .position(|o| *o == self)
            .unwrap_or_default();
        let step = if back { Self::CYCLE.len() - 1 } else { 1 };
        Self::CYCLE[(at + step) % Self::CYCLE.len()]
    }

    /// The word the sidebar's bottom border shows for this order.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Runs => "runs",
            Self::Name => "name",
            Self::Recent => "recent",
        }
    }
}

/// Order a rollup (`name`, runs, newest run) as asked, dropping the
/// recency value the sort consumed.
fn ordered(
    rows: impl IntoIterator<Item = (String, usize, i64)>,
    order: Order,
) -> Vec<(String, usize)> {
    let mut rows: Vec<(String, usize, i64)> = rows.into_iter().collect();
    rows.sort_by(|a, b| match order {
        Order::Runs => b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)),
        Order::Name => a.0.cmp(&b.0),
        Order::Recent => b.2.cmp(&a.2).then_with(|| a.0.cmp(&b.0)),
    });
    rows.into_iter()
        .map(|(name, runs, _)| (name, runs))
        .collect()
}

/// The texts typed in the log in the asked order, with run counts — the
/// by-type tab's text rows. `kind` and `language` keep only the runs
/// of that slice of the corpus; both `None` lists every text.
#[must_use]
pub fn texts_by<A: Borrow<Attempt>>(
    attempts: &[A],
    kind: Option<&str>,
    language: Option<&str>,
    order: Order,
) -> Vec<(String, usize)> {
    ordered(
        rollup(attempts, |id| id).into_iter().filter(|(id, _, _)| {
            kind.is_none_or(|want| category_of(id) == want)
                && language.is_none_or(|lang| language_of(id) == lang)
        }),
        order,
    )
}

/// Group the log by a name extracted from the id, counting runs and
/// remembering each group's newest run for [`Order::Recent`].
fn rollup<A: Borrow<Attempt>>(
    attempts: &[A],
    key: impl Fn(&str) -> &str,
) -> Vec<(String, usize, i64)> {
    let mut counts: std::collections::BTreeMap<&str, (usize, i64)> =
        std::collections::BTreeMap::new();
    for attempt in attempts {
        let attempt = attempt.borrow();
        let entry = counts.entry(key(&attempt.text_id)).or_default();
        entry.0 += 1;
        entry.1 = entry.1.max(attempt.finished_at);
    }
    counts
        .into_iter()
        .map(|(name, (runs, newest))| (name.to_owned(), runs, newest))
        .collect()
}

/// The headline EWPM of a selection (module docs for the formula);
/// `None` = empty selection (render an em-dash). The newest-first order
/// is taken by sorting on `finished_at` (ties keep the caller's order).
#[must_use]
pub fn ewpm<'a, A: Borrow<Attempt> + 'a>(attempts: &'a [A], span: usize) -> Option<f64> {
    let runs: Vec<(i64, f64, f64)> = attempts
        .iter()
        .map(Borrow::borrow)
        .map(|a| {
            (
                a.finished_at,
                a.wpm,
                f64::from(u32::try_from(a.len).unwrap_or(u32::MAX)),
            )
        })
        .collect();
    ewpm_metriced(&runs, span)
}

/// EWPM over runs the caller has already metriced — `(finished_at, wpm,
/// weight)` — the same exponential-recency formula as [`ewpm`], for
/// scopes whose runs carry a scope-local metric (plan `named-slices`:
/// a slice page passes each run's partial wpm weighted by its in-slice
/// chars).
#[must_use]
pub fn ewpm_metriced(runs: &[(i64, f64, f64)], span: usize) -> Option<f64> {
    let span = span.max(1);
    let decay = 2.0 / (f64::from(u32::try_from(span).unwrap_or(u32::MAX)) + 1.0);
    let mut newest_first = runs.to_vec();
    newest_first.sort_by_key(|run| std::cmp::Reverse(run.0));
    let mut weight_sum = 0.0;
    let mut value_sum = 0.0;
    for (i, &(_, wpm, weight)) in newest_first.iter().take(span).enumerate() {
        let i = f64::from(u32::try_from(i).unwrap_or(u32::MAX));
        let w = weight * (1.0 - decay).powf(i);
        weight_sum += w;
        value_sum += w * wpm;
    }
    (weight_sum > 0.0).then_some(value_sum / weight_sum)
}

/// The chart's raw dots: attempts finished in `[since, until]` mapped to
/// `(days since since, wpm)` — the x unit the chart bounds on.
#[must_use]
pub fn dots<A: Borrow<Attempt>>(attempts: &[A], since: i64, until: i64) -> Vec<(f64, f64)> {
    const SECS_PER_DAY: f64 = 86_400.0;
    attempts
        .iter()
        .map(Borrow::borrow)
        .filter(|a| a.finished_at >= since && a.finished_at <= until)
        .map(|a| ((a.finished_at - since) as f64 / SECS_PER_DAY, a.wpm))
        .collect()
}

/// The chart dots of caller-metriced runs — `(finished_at, wpm)` — the
/// same window and x-mapping as [`dots`] (plan `named-slices`: slice
/// scopes plot each run's partial wpm).
#[must_use]
pub fn dots_metriced(runs: &[(i64, f64)], since: i64, until: i64) -> Vec<(f64, f64)> {
    const SECS_PER_DAY: f64 = 86_400.0;
    runs.iter()
        .filter(|(t, _)| *t >= since && *t <= until)
        .map(|(t, wpm)| ((t - since) as f64 / SECS_PER_DAY, *wpm))
        .collect()
}

/// Robust bounds for the chart's speed axis (owner, 2026-12-19: "an
/// outlier removing algorithm should remove outliers, so the axies
/// aren't overexpanded"): Tukey's fences — the range spans
/// `[max(0, q1 − 1.5·iqr), q3 + 1.5·iqr]` over the quartiles, so one
/// fluke run cannot flatten the field. Empty input yields `(0.0, 0.0)`;
/// a degenerate range (all values equal) widens by one so the caller
/// always divides. The points outside are *not* dropped — the chart
/// clamps them to the edge and still draws them (owner-confirmed).
#[must_use]
pub fn robust_bounds(values: &[f64]) -> (f64, f64) {
    if values.is_empty() {
        return (0.0, 0.0);
    }
    let mut sorted = values.to_vec();
    sorted.sort_unstable_by(f64::total_cmp);
    let quantile = |q: f64| {
        let at = q * (sorted.len() - 1) as f64;
        let last = sorted.len() - 1;
        let low = sorted[usize::try_from(at.floor() as i64).unwrap_or(0).min(last)];
        let high = sorted[usize::try_from(at.ceil() as i64).unwrap_or(0).min(last)];
        low + (high - low) * (at - at.floor())
    };
    let q1 = quantile(0.25);
    let q3 = quantile(0.75);
    let iqr = q3 - q1;
    let lo = (q1 - 1.5 * iqr).max(0.0);
    let mut hi = q3 + 1.5 * iqr;
    if hi <= lo {
        hi = lo + 1.0;
    }
    (lo, hi)
}

#[cfg(test)]
mod tests;
