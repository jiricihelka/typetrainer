//! Calendar arithmetic against known instants, and the two labels the run
//! list and the replay show.

use super::*;

#[test]
fn the_epoch_and_a_random_afternoon() {
    assert_eq!(civil(0), (1970, 1, 1, 0, 0), "day zero is the epoch");
    // 2023-11-14 22:13:20 UTC.
    assert_eq!(civil(1_700_000_000), (2023, 11, 14, 22, 13));
}

#[test]
fn leap_days_and_year_edges() {
    // 2024-02-29 00:00 UTC — the day the March-based eras exist for.
    assert_eq!(civil(1_709_164_800), (2024, 2, 29, 0, 0));
    // The last minute of that day, then the new year's first minute.
    assert_eq!(civil(1_709_164_800 + 86_399), (2024, 2, 29, 23, 59));
    assert_eq!(civil(1_735_689_599), (2024, 12, 31, 23, 59));
    assert_eq!(civil(1_735_689_600), (2025, 1, 1, 0, 0));
}

#[test]
fn before_the_epoch_counts_backwards_the_same_way() {
    assert_eq!(
        civil(-1),
        (1969, 12, 31, 23, 59),
        "one second before day zero"
    );
    assert_eq!(civil(-86_400), (1969, 12, 31, 0, 0));
}

#[test]
fn the_list_shows_month_day_and_time() {
    assert_eq!(stamp(1_700_000_000), "11-14 22:13");
    assert_eq!(stamp(0), "01-01 00:00");
}

#[test]
fn the_replay_clock_counts_minutes() {
    assert_eq!(clock(0.0), " 0:00");
    assert_eq!(clock(9.4), " 0:09");
    assert_eq!(clock(75.0), " 1:15");
    assert_eq!(clock(600.0), "10:00");
    assert_eq!(clock(-3.0), " 0:00", "never a negative clock");
}

#[test]
fn the_chart_ticks_split_the_stamp() {
    // 2023-11-14 22:13:20 UTC — the same afternoon as above.
    assert_eq!(day(1_700_000_000), "11-14");
    assert_eq!(hm(1_700_000_000), "22:13");
    assert_eq!(day(0), "01-01");
    assert_eq!(hm(0), "00:00");
}
