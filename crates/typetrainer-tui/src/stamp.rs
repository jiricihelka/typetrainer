//! Wall-clock stamps for the stored attempt log.
//!
//! The log keeps unix seconds (an instant is what a decay needs); the run
//! list shows a date. The calendar arithmetic is Hinnant's `civil_from_days`
//! — twelve lines of division, cheaper than a date dependency for one label.
//! Everything here is UTC, the unit the log is written in: the list is a
//! name for the moment, not a promise about the user's timezone.

/// Seconds in a day, and in the smaller units a stamp shows.
const DAY_SECS: i64 = 86_400;
const HOUR_SECS: i64 = 3_600;
const MIN_SECS: i64 = 60;

/// The civil date and time of a unix timestamp: `(year, month, day, hour,
/// minute)`, `month` in `1..=12`, negative stamps counted back from the
/// epoch the same way (the algorithm works on whole eras, so neither end of
/// the range needs a special case).
#[must_use]
pub fn civil(stamp: i64) -> (i64, u32, u32, u32, u32) {
    let days = stamp.div_euclid(DAY_SECS);
    let secs = stamp.rem_euclid(DAY_SECS);
    // Shift the epoch from 1970-01-01 to 0000-03-01, the day the era-based
    // arithmetic starts (March = month 0 makes leap day the last day).
    let shifted = days + 719_468;
    let era = if shifted >= 0 {
        shifted
    } else {
        shifted - 146_096
    } / 146_097;
    let day_of_era = (shifted - era * 146_097) as u64;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era.cast_signed() + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_pos = (5 * day_of_year + 2) / 153;
    let day = (day_of_year - (153 * month_pos + 2) / 5 + 1) as u32;
    let month = if month_pos < 10 {
        month_pos + 3
    } else {
        month_pos - 9
    } as u32;
    let year = if month <= 2 { year + 1 } else { year };
    (
        year,
        month,
        day,
        u32::try_from(secs / HOUR_SECS).unwrap_or(0),
        u32::try_from(secs % HOUR_SECS / MIN_SECS).unwrap_or(0),
    )
}

/// `MM-DD hh:mm` — the run list's date column. The year is left out: a
/// personal log is read as "this year, then the ones before", and the year
/// the list is sorted by is already on the chart above it.
#[must_use]
pub fn stamp(stamp: i64) -> String {
    let (_, month, day, hour, minute) = civil(stamp);
    format!("{month:02}-{day:02} {hour:02}:{minute:02}")
}

/// `MM-DD` — the chart's date ticks (the run-list stamp without the time).
#[must_use]
pub fn day(stamp: i64) -> String {
    let (_, month, day, ..) = civil(stamp);
    format!("{month:02}-{day:02}")
}

/// `hh:mm` — the chart's ticks when the window is shorter than a day or
/// two and dates would repeat.
#[must_use]
pub fn hm(stamp: i64) -> String {
    let (_, _, _, hour, minute) = civil(stamp);
    format!("{hour:02}:{minute:02}")
}

/// `mm:ss` — the replay's clock (runs are minutes, not hours).
#[must_use]
pub fn clock(secs: f64) -> String {
    let whole = secs.max(0.0).round() as i64;
    format!("{:>2}:{:02}", whole / 60, whole % 60)
}

#[cfg(test)]
mod tests;
