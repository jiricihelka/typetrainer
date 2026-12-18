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

/// Every language present in the log with its run count, sorted by name
/// — the vertical selector's rows (an `All` pseudo-row is the UI's).
///
/// Every entry point here takes `Borrow<Attempt>` so a caller holding
/// `&[&Attempt]` — the Stats screen filters the log every frame — pays
/// for the filter, never for cloning keystroke logs.
#[must_use]
pub fn languages<A: Borrow<Attempt>>(attempts: &[A]) -> Vec<(String, usize)> {
    rollup(attempts, |id| language_of(id))
}

/// Every category present in the log with its run count, sorted by name —
/// the drill-down's first level (`books`, `songs`, …).
#[must_use]
pub fn categories<A: Borrow<Attempt>>(attempts: &[A]) -> Vec<(String, usize)> {
    rollup(attempts, |id| category_of(id))
}

/// The languages typed within one `category`, sorted, with run counts.
#[must_use]
pub fn languages_in<A: Borrow<Attempt>>(attempts: &[A], category: &str) -> Vec<(String, usize)> {
    let mut counts: std::collections::BTreeMap<&str, usize> = std::collections::BTreeMap::new();
    for attempt in attempts {
        let id = &attempt.borrow().text_id;
        if category_of(id) == category {
            *counts.entry(language_of(id)).or_default() += 1;
        }
    }
    counts
        .into_iter()
        .map(|(name, runs)| (name.to_owned(), runs))
        .collect()
}

/// The texts typed in one `category` + `language`, sorted by id, with run
/// counts — the drill-down's leaf list.
#[must_use]
pub fn texts_in<A: Borrow<Attempt>>(
    attempts: &[A],
    category: &str,
    language: &str,
) -> Vec<(String, usize)> {
    let mut counts: std::collections::BTreeMap<&str, usize> = std::collections::BTreeMap::new();
    for attempt in attempts {
        let id = &attempt.borrow().text_id;
        if category_of(id) == category && language_of(id) == language {
            *counts.entry(id.as_str()).or_default() += 1;
        }
    }
    counts
        .into_iter()
        .map(|(id, runs)| (id.to_owned(), runs))
        .collect()
}

/// Group the log by a name extracted from the id, counting runs.
fn rollup<A: Borrow<Attempt>>(attempts: &[A], key: impl Fn(&str) -> &str) -> Vec<(String, usize)> {
    let mut counts: std::collections::BTreeMap<&str, usize> = std::collections::BTreeMap::new();
    for attempt in attempts {
        *counts.entry(key(&attempt.borrow().text_id)).or_default() += 1;
    }
    counts
        .into_iter()
        .map(|(name, runs)| (name.to_owned(), runs))
        .collect()
}

/// The headline EWPM of a selection (module docs for the formula);
/// `None` = empty selection (render an em-dash). The newest-first order
/// is taken by sorting on `finished_at` (ties keep the caller's order).
#[must_use]
pub fn ewpm<'a, A: Borrow<Attempt> + 'a>(attempts: &'a [A], span: usize) -> Option<f64> {
    let span = span.max(1);
    let decay = 2.0 / (f64::from(u32::try_from(span).unwrap_or(u32::MAX)) + 1.0);
    let mut newest_first: Vec<&Attempt> = attempts.iter().map(Borrow::borrow).collect();
    newest_first.sort_by_key(|attempt| std::cmp::Reverse(attempt.finished_at));
    let mut weight_sum = 0.0;
    let mut value_sum = 0.0;
    for (i, attempt) in newest_first.into_iter().take(span).enumerate() {
        let i = f64::from(u32::try_from(i).unwrap_or(u32::MAX));
        let w = f64::from(u32::try_from(attempt.len).unwrap_or(u32::MAX)) * (1.0 - decay).powf(i);
        weight_sum += w;
        value_sum += w * attempt.wpm;
    }
    (weight_sum > 0.0).then_some(value_sum / weight_sum)
}

/// The chart's trend line: for every attempt (oldest first) the running
/// EWPM over the attempts up to and including it — `(finished_at, ewpm)`
/// pairs, x strictly non-decreasing. One point per attempt; the last
/// point equals `ewpm(attempts, span)`.
#[must_use]
pub fn ewpm_trend<'a, A: Borrow<Attempt> + 'a>(attempts: &'a [A], span: usize) -> Vec<(i64, f64)> {
    let mut oldest_first: Vec<&Attempt> = attempts.iter().map(Borrow::borrow).collect();
    oldest_first.sort_by_key(|attempt| attempt.finished_at);
    let span = span.max(1);
    oldest_first
        .iter()
        .enumerate()
        .filter_map(|(i, attempt)| {
            let start = i.saturating_sub(span - 1);
            ewpm(&oldest_first[start..=i], span).map(|v| (attempt.finished_at, v))
        })
        .collect()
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

#[cfg(test)]
mod tests;
