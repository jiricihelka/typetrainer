//! Series math: the length-weighted EWPM rule, language rollups and the
//! chart window mapping.

use super::*;

fn run(id: &str, finished_at: i64, len: usize, wpm: f64) -> Attempt {
    Attempt {
        finished_at,
        text_id: id.to_owned(),
        mode: crate::history::ModeTag::Whole,
        start: 0,
        len,
        dur_s: 60.0,
        wpm,
        acc: 0.95,
        keys: Vec::new(),
    }
}

#[test]
fn a_single_run_is_its_own_average() {
    let one = run("books/en/one", 1_000, 120, 42.5);
    assert_eq!(ewpm(&[one], DEFAULT_SPAN), Some(42.5));
    assert_eq!(
        ewpm(&[] as &[Attempt], DEFAULT_SPAN),
        None,
        "an empty selection renders a dash"
    );
    assert!(
        ewpm(&[run("t/x/y", 1, 0, 10.0)], DEFAULT_SPAN).is_none(),
        "zero weight everywhere: no number"
    );
}

#[test]
fn length_weights_the_average() {
    // Newest: a long slow run; older: a short fast one (α = 2/101).
    let long_slow = run("books/en/a", 2_000, 300, 30.0);
    let short_fast = run("books/en/b", 1_000, 100, 60.0);
    let mixed = ewpm(&[long_slow, short_fast], DEFAULT_SPAN).expect("two runs");
    assert!(
        (mixed - 37.388).abs() < 0.01,
        "w = len·(1−α)^i gives the long run 3× the pull: {mixed}"
    );
    let equal = ewpm(
        &[
            run("books/en/a", 2_000, 100, 30.0),
            run("books/en/b", 1_000, 100, 60.0),
        ],
        DEFAULT_SPAN,
    )
    .expect("two runs");
    assert!(
        equal > mixed,
        "without the length edge the fast run wins ground"
    );
    assert!((equal - 44.85).abs() < 0.01, "{equal}");
}

#[test]
fn recency_decays_a_spikes_influence() {
    let quiet = |i: i64| run("books/en/q", 10_000 - i * 100, 100, 10.0);
    let spike = |i: i64| run("books/en/s", 10_000 - i * 100, 100, 100.0);
    let at = |spike_at: i64| {
        let runs: Vec<Attempt> = (0..12i64)
            .map(|i| if i == spike_at { spike(i) } else { quiet(i) })
            .collect();
        ewpm(&runs, DEFAULT_SPAN).expect("twelve runs")
    };
    assert!(
        at(10) > 10.0,
        "a run ten steps back still moves the average"
    );
    assert!(at(0) > at(10), "and it matters most when it is the newest");
}

#[test]
fn the_window_is_capped_at_span_runs() {
    let mut runs: Vec<Attempt> = (0..150i64)
        .map(|i| run("books/en/q", 100_000 - i * 10, 100, 10.0))
        .collect();
    let baseline = ewpm(&runs, DEFAULT_SPAN).expect("150 runs");
    for r in &mut runs[100..] {
        r.wpm = 999.0;
    }
    assert_eq!(
        ewpm(&runs, DEFAULT_SPAN),
        Some(baseline),
        "run 101+ is outside the window entirely"
    );
    assert_eq!(
        ewpm(&runs, 0),
        Some(10.0),
        "span 0 is clamped to 1: only the newest run counts"
    );
}

#[test]
fn language_is_the_second_id_segment() {
    assert_eq!(language_of("books/en/alice"), "en");
    assert_eq!(language_of("algorithms/rust/quicksort"), "rust");
    assert_eq!(language_of("books"), NO_LANGUAGE);
    assert_eq!(language_of("songs//annie"), NO_LANGUAGE);
    assert_eq!(language_of(""), NO_LANGUAGE);
}

#[test]
fn languages_roll_up_sorted_with_counts() {
    let log = [
        run("books/en/alice", 5, 10, 40.0),
        run("letters/cs/list", 4, 10, 30.0),
        run("songs/en/annie", 3, 10, 50.0),
        run("orphan", 2, 10, 20.0),
        run("books/en/hamlet", 1, 10, 45.0),
    ];
    assert_eq!(
        languages(&log),
        vec![
            (NO_LANGUAGE.to_owned(), 1),
            ("cs".to_owned(), 1),
            ("en".to_owned(), 3),
        ]
    );
}

#[test]
fn dots_map_the_window_onto_day_offsets() {
    let day = 86_400;
    let log = [
        run("books/en/a", 0, 10, 30.0),
        run("books/en/b", day, 10, 40.0),
        run("books/en/c", day + 1, 10, 50.0),
        run("books/en/d", -1, 10, 60.0),
    ];
    let got = dots(&log, 0, day);
    assert_eq!(got.len(), 2, "both window edges inclusive, nothing outside");
    assert_eq!(got[0], (0.0, 30.0));
    assert_eq!(got[1], (1.0, 40.0));
}

#[test]
fn trend_runs_once_through_and_ends_at_the_headline() {
    let log = [
        run("books/en/c", 3_000, 50, 55.0),
        run("books/en/a", 1_000, 80, 30.0),
        run("books/en/b", 2_000, 65, 42.0),
    ];
    let trend = ewpm_trend(&log, DEFAULT_SPAN);
    assert_eq!(trend.len(), 3, "one point per attempt");
    assert_eq!(
        trend.iter().map(|p| p.0).collect::<Vec<_>>(),
        vec![1_000, 2_000, 3_000],
        "x is time, oldest first whatever the caller's order"
    );
    let headline = ewpm(&log, DEFAULT_SPAN).expect("three runs");
    assert!(
        (trend.last().expect("non-empty").1 - headline).abs() < 1e-9,
        "the trend's last point is the headline"
    );
    assert_eq!(ewpm_trend(&[] as &[Attempt], DEFAULT_SPAN).len(), 0);
}

#[test]
fn the_drilldown_rollups_group_by_id_segments() {
    let log = [
        run("songs/en/love", 1, 10, 40.0),
        run("songs/en/love", 2, 10, 40.0),
        run("songs/de/lied", 3, 10, 40.0),
        run("books/en/alice", 4, 10, 40.0),
        run("mystery", 5, 10, 40.0),
    ];
    assert_eq!(category_of("songs/en/love"), "songs");
    assert_eq!(
        category_of("mystery"),
        "mystery",
        "a bare id is its own category"
    );
    assert_eq!(category_of("/x"), NO_CATEGORY);
    assert_eq!(
        categories(&log),
        vec![
            ("books".to_owned(), 1),
            ("mystery".to_owned(), 1),
            ("songs".to_owned(), 3),
        ]
    );
    assert_eq!(
        languages_in(&log, "songs"),
        vec![("de".to_owned(), 1), ("en".to_owned(), 2)],
        "only the songs' languages, sorted"
    );
    assert_eq!(
        texts_in(&log, "songs", "en"),
        vec![("songs/en/love".to_owned(), 2)],
        "the leaf list names whole ids with counts"
    );
    let german_books = texts_in(&log, "books", "de");
    assert!(german_books.is_empty(), "no German books: {german_books:?}");
}
