//! Attempt-log rollups for the stats overlay: per text, per category,
//! weekly trend. Pure functions of the attempt log and an explicit
//! `now` — clock-free like the rest of the crate, so every bucket
//! boundary is unit-testable.

use std::collections::BTreeMap;

use crate::history::Attempt;
use crate::tunables::DAY;

/// Seconds in a week — the trend bucket width.
pub const WEEK: f64 = 7.0 * DAY;

/// What the log says about one text.
#[derive(Debug, Clone, PartialEq)]
pub struct TextStat {
    /// Corpus text id.
    pub text_id: String,
    /// Number of finished trials.
    pub attempts: u32,
    /// Best net WPM ever.
    pub best_wpm: f64,
    /// Mean net WPM over attempts.
    pub avg_wpm: f64,
    /// Mean accuracy over attempts (`0..=1`).
    pub avg_acc: f64,
    /// Finish time of the most recent trial (unix secs).
    pub last_seen: i64,
}

/// What the log says about one category (the first `id` path segment,
/// e.g. `songs/en/annie` → `songs`).
#[derive(Debug, Clone, PartialEq)]
pub struct CategoryStat {
    /// Category name.
    pub category: String,
    /// Number of finished trials across the category's texts.
    pub attempts: u32,
    /// Best net WPM ever in the category.
    pub best_wpm: f64,
    /// Mean net WPM over attempts.
    pub avg_wpm: f64,
    /// Mean accuracy over attempts (`0..=1`).
    pub avg_acc: f64,
}

/// One weekly trend bucket.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WeekStat {
    /// Weeks before `now` the bucket covers: 0 = the current week.
    pub age_weeks: usize,
    /// Trials finished in the bucket.
    pub attempts: u32,
    /// Best net WPM in the bucket (`0` when empty).
    pub best_wpm: f64,
    /// Mean net WPM in the bucket (`0` when empty).
    pub avg_wpm: f64,
}

/// Per-text rollups, most recently practiced first (id tie-break for
/// identical finish times).
#[must_use]
pub fn by_text(attempts: &[Attempt]) -> Vec<TextStat> {
    let mut acc: BTreeMap<&str, Roll> = BTreeMap::new();
    for a in attempts {
        acc.entry(&a.text_id).or_default().add(a);
    }
    let mut out: Vec<TextStat> = acc
        .into_iter()
        .map(|(id, r)| TextStat {
            text_id: id.to_owned(),
            attempts: r.attempts,
            best_wpm: r.best_wpm,
            avg_wpm: r.avg_wpm(),
            avg_acc: r.avg_acc(),
            last_seen: r.last_seen,
        })
        .collect();
    out.sort_by(|a, b| {
        b.last_seen
            .cmp(&a.last_seen)
            .then_with(|| a.text_id.cmp(&b.text_id))
    });
    out
}

/// Per-category rollups (`text_id`'s first path segment), most
/// attempts first (name tie-break).
#[must_use]
pub fn by_category(attempts: &[Attempt]) -> Vec<CategoryStat> {
    let mut acc: BTreeMap<&str, Roll> = BTreeMap::new();
    for a in attempts {
        acc.entry(category_of(&a.text_id)).or_default().add(a);
    }
    let mut out: Vec<CategoryStat> = acc
        .into_iter()
        .map(|(c, r)| CategoryStat {
            category: c.to_owned(),
            attempts: r.attempts,
            best_wpm: r.best_wpm,
            avg_wpm: r.avg_wpm(),
            avg_acc: r.avg_acc(),
        })
        .collect();
    out.sort_by(|a, b| {
        b.attempts
            .cmp(&a.attempts)
            .then_with(|| a.category.cmp(&b.category))
    });
    out
}

/// Weekly WPM trend, newest bucket first, exactly `weeks` buckets
/// (empty weeks included, so a sparkline keeps its x-axis). A trial is
/// bucketed by its finish time; future-dated lines (clock skew) land in
/// the current week.
#[must_use]
pub fn weekly(attempts: &[Attempt], now: f64, weeks: usize) -> Vec<WeekStat> {
    let mut buckets = vec![Roll::default(); weeks];
    for a in attempts {
        let age = now - f64::from(i32::try_from(a.finished_at).unwrap_or(0));
        if age < 0.0 {
            buckets[0].add(a);
            continue;
        }
        // First bucket whose end is still ahead of the event.
        let Some(bucket) = buckets
            .iter_mut()
            .enumerate()
            .find(|&(i, _)| age < (i + 1) as f64 * WEEK)
            .map(|(_, b)| b)
        else {
            continue; // older than the window
        };
        bucket.add(a);
    }
    buckets
        .into_iter()
        .enumerate()
        .map(|(age_weeks, r)| WeekStat {
            age_weeks,
            attempts: r.attempts,
            best_wpm: r.best_wpm,
            avg_wpm: r.avg_wpm(),
        })
        .collect()
}

/// `songs/en/annie` → `songs`; ids without a separator are their own
/// category (never fails — history must not depend on id hygiene).
fn category_of(id: &str) -> &str {
    id.split_once('/').map_or(id, |(c, _)| c)
}

/// Running sum/max/last accumulator shared by all three rollups.
#[derive(Debug, Default, Clone, Copy)]
struct Roll {
    attempts: u32,
    wpm_sum: f64,
    acc_sum: f64,
    best_wpm: f64,
    last_seen: i64,
}

impl Roll {
    fn add(&mut self, a: &Attempt) {
        self.attempts += 1;
        self.wpm_sum += a.wpm;
        self.acc_sum += a.acc;
        self.best_wpm = self.best_wpm.max(a.wpm);
        self.last_seen = self.last_seen.max(a.finished_at);
    }

    fn avg_wpm(self) -> f64 {
        if self.attempts == 0 {
            0.0
        } else {
            self.wpm_sum / f64::from(self.attempts)
        }
    }

    fn avg_acc(self) -> f64 {
        if self.attempts == 0 {
            0.0
        } else {
            self.acc_sum / f64::from(self.attempts)
        }
    }
}

#[cfg(test)]
mod tests;
