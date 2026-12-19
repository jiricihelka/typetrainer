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
fn metriced_runs_reuse_the_exact_formula() {
    // The stored-values route and the caller-metriced route agree when
    // the caller passes the same numbers (plan `named-slices`, M2).
    let runs = [
        run("books/en/a", 2_000, 300, 30.0),
        run("books/en/b", 1_000, 100, 60.0),
    ];
    let metriced: Vec<(i64, f64, f64)> = runs
        .iter()
        .map(|a| (a.finished_at, a.wpm, a.len as f64))
        .collect();
    assert_eq!(
        ewpm_metriced(&metriced, DEFAULT_SPAN),
        ewpm(&runs, DEFAULT_SPAN)
    );
    // A scope-local weight shifts the average like any other weight.
    let skewed = [(2_000, 30.0, 1.0), (1_000, 60.0, 1_000.0)];
    assert!(
        ewpm_metriced(&skewed, DEFAULT_SPAN).is_some_and(|v| v > 30.0 && v < 60.0),
        "the heavier, faster run pulls the average up"
    );
    assert_eq!(ewpm_metriced(&[], DEFAULT_SPAN), None);
}

#[test]
fn metriced_dots_share_the_chart_window() {
    let dots = dots_metriced(&[(1_000, 40.0), (87_400, 55.0)], 1_000, 86_400);
    assert_eq!(
        dots.len(),
        1,
        "the window end is inclusive, the far run waits"
    );
    assert_eq!(dots[0], (0.0, 40.0));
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
        languages(&log, Order::Runs),
        vec![
            ("en".to_owned(), 3),
            // one run each: `(none)` and `cs` tie, so names order them.
            (NO_LANGUAGE.to_owned(), 1),
            ("cs".to_owned(), 1),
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
fn the_rollups_group_by_id_segments() {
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
        texts_by(&log, None, None, Order::Name),
        vec![
            ("books/en/alice".to_owned(), 1),
            ("mystery".to_owned(), 1),
            ("songs/de/lied".to_owned(), 1),
            ("songs/en/love".to_owned(), 2),
        ],
        "every text of the log, by name, with run counts"
    );
    assert_eq!(
        texts_by(&log, None, Some("de"), Order::Runs),
        vec![("songs/de/lied".to_owned(), 1)],
        "a language lists only its own texts, whole ids and counts"
    );
    assert_eq!(
        texts_by(&log, Some("songs"), Some("en"), Order::Runs),
        vec![("songs/en/love".to_owned(), 2)],
        "kind and language together name the by-type tab's third level"
    );
    let czech = texts_by(&log, Some("books"), Some("cs"), Order::Runs);
    assert!(czech.is_empty(), "no Czech runs: {czech:?}");
    assert_eq!(
        kinds(&log, Order::Runs),
        vec![
            ("songs".to_owned(), 3),
            ("books".to_owned(), 1),
            ("mystery".to_owned(), 1),
        ],
        "kinds most-run first, ties by name"
    );
    assert_eq!(
        languages_in(&log, "songs", Order::Runs),
        vec![("en".to_owned(), 2), ("de".to_owned(), 1)],
        "only the kind's languages, most-run first"
    );
}

#[test]
fn kinds_in_mirrors_languages_in() {
    let log = vec![
        run("songs/en/love", 3, 10, 40.0),
        run("songs/en/love", 2, 10, 40.0),
        run("books/en/alice", 1, 10, 40.0),
        run("songs/de/lied", 0, 10, 40.0),
    ];
    assert_eq!(
        kinds_in(&log, "en", Order::Runs),
        vec![("songs".to_owned(), 2), ("books".to_owned(), 1)],
        "only that language's kinds, most-run first"
    );
    assert!(
        kinds_in(&log, "sk", Order::Runs).is_empty(),
        "an unused language lists nothing"
    );
}

#[test]
fn robust_bounds_ignore_the_fluke() {
    assert_eq!(robust_bounds(&[]), (0.0, 0.0), "nothing to bound");
    // 19..22 wpm with one 300 wpm fluke: the Tukey fence sits below it,
    // so the axis keeps the field's detail and the fluke clamps to the
    // top edge instead of over-expanding it.
    assert_eq!(
        robust_bounds(&[20.0, 22.0, 21.0, 19.0, 300.0]),
        (17.0, 25.0),
        "q3 + 1.5 * iqr fences the fluke out of the axis"
    );
    assert_eq!(
        robust_bounds(&[40.0, 40.0, 40.0]),
        (40.0, 41.0),
        "a zero IQR widens by one, so the caller never divides by zero"
    );
    let (lo, _) = robust_bounds(&[2.0, 2.0, 2.0, 2.0, 2.0, 2.0, 60.0]);
    assert!(lo >= 0.0, "the floor never dips below zero: {lo}");
}

#[test]
fn the_order_cycles_and_the_rollups_obey_it() {
    // Round 14 (owner: "ordered by number of runs. There should be a
    // 'o' hotkey that cycles the order, 'shift + o' cycles the opposite
    // way").
    assert_eq!(Order::default(), Order::Runs, "runs is the default");
    assert_eq!(Order::Runs.next(false), Order::Name);
    assert_eq!(Order::Name.next(false), Order::Recent);
    assert_eq!(Order::Recent.next(false), Order::Runs, "the cycle wraps");
    assert_eq!(Order::Runs.next(true), Order::Recent, "Shift+O walks back");
    assert_eq!(Order::Recent.next(true).next(true), Order::Runs);

    let log = [
        run("books/en/alice", 9, 10, 40.0),
        run("songs/en/love", 8, 10, 40.0),
        run("songs/en/love", 7, 10, 40.0),
        run("letters/en/oxford", 6, 10, 40.0),
        run("letters/en/oxford", 5, 10, 40.0),
        run("letters/en/oxford", 4, 10, 40.0),
    ];
    // The texts give the three orders room to differ.
    let texts = |order| {
        texts_by(&log, None, None, order)
            .into_iter()
            .map(|(name, _)| name)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        texts(Order::Runs),
        vec!["letters/en/oxford", "songs/en/love", "books/en/alice"],
        "most runs first, ties by name"
    );
    assert_eq!(
        texts(Order::Name),
        vec!["books/en/alice", "letters/en/oxford", "songs/en/love"],
        "A to Z"
    );
    assert_eq!(
        texts(Order::Recent),
        vec!["books/en/alice", "songs/en/love", "letters/en/oxford"],
        "newest run first — alice at ts 9 leads whatever the counts"
    );
}
