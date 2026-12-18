//! Unit tests for [`super::App`].

use typetrainer_core::corpus::RawSource;
use typetrainer_core::select::Weight;

use super::*;

/// Small CC0 corpus of `books/en/<name>` fixtures shared with `ui::tests`.
pub(crate) fn corpus_with(pairs: &[(&str, &str)]) -> Corpus {
    struct Fixture {
        name: String,
        json: String,
        content: String,
    }
    let fixtures: Vec<Fixture> = pairs
        .iter()
        .map(|(name, content)| Fixture {
            name: (*name).to_owned(),
            json: format!(
                r#"{{"id":"books/en/{name}","title":"{name}","language":"en",
                      "category":"books","license":"cc0-1.0"}}"#
            ),
            content: (*content).to_owned(),
        })
        .collect();
    let (corpus, errors) = Corpus::from_sources(fixtures.iter().map(|f| RawSource {
        location: format!("books/en/{}", f.name),
        category: "books",
        language: "en",
        name: &f.name,
        metadata_json: &f.json,
        content: &f.content,
    }));
    assert!(errors.is_empty(), "fixture rejected: {errors:?}");
    corpus
}

fn app() -> App {
    let corpus = corpus_with(&[
        ("one", "hello world"),
        ("two", "aa bb\n\ncc dd"),
        ("three", "a few more words in this one"),
    ]);
    App::with_rng(
        corpus,
        Filter::default(),
        RecoConfig::default(),
        TrialMode::Whole,
        60,
        Some("books/en/one"),
        SmallRng::seed_from_u64(1),
    )
    .expect("corpus has texts")
}

fn press(app: &mut App, code: KeyCode) {
    app.on_key(KeyEvent::from(code));
}

/// A finished whole-text attempt over `id` (2 s clock, clean score
/// line) shared by the stats-overlay tests in `app` and `ui`.
pub(crate) fn stored_attempt(
    id: &str,
    finished_at: i64,
    wpm: f64,
    keys: Vec<typetrainer_stats::history::KeyRecord>,
) -> Attempt {
    Attempt {
        finished_at,
        text_id: id.to_owned(),
        mode: typetrainer_stats::history::ModeTag::Whole,
        start: 0,
        len: 11,
        dur_s: 2.0,
        wpm,
        acc: 0.9,
        keys,
    }
}

fn type_str(app: &mut App, text: &str) {
    for c in text.chars() {
        press(app, KeyCode::Char(c));
    }
}

#[test]
fn starts_on_preferred_id_with_full_text() {
    let app = app();
    assert_eq!(app.trial.text_id, "books/en/one");
    assert_eq!(app.trial.text, "hello world");
    assert_eq!(app.session.pos(), 0);
}

#[test]
fn typing_the_whole_text_finishes_it_fully() {
    let mut app = app();
    type_str(&mut app, "hello world");
    assert!(app.session.is_finished());
    assert!(!app.session.is_early_finish());
}

#[test]
fn practice_mode_keeps_typing_and_esc_only() {
    // While typing: function keys do nothing, and the only other keys are the
    // ones the shell claims — `Tab` walks the tab bar instead of typing.
    let mut app = app();
    press(&mut app, KeyCode::F(2));
    press(&mut app, KeyCode::F(4));
    assert_eq!(app.screen, Screen::Practice, "F-keys do nothing");
    assert_eq!(app.trial.text_id, "books/en/one", "trial untouched");
    assert!(!app.should_quit);
    press(&mut app, KeyCode::Tab);
    assert_eq!(app.screen, Screen::Config, "tab leaves typing");
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.screen, Screen::Practice, "esc is the way back");
}

#[test]
fn tab_walks_the_bar_wrapping_and_pauses_the_clock() {
    let mut app = app();
    press(&mut app, KeyCode::Char('h'));
    assert!(!app.session.is_paused(), "typing runs the clock");
    press(&mut app, KeyCode::Tab); // practice -> config
    press(&mut app, KeyCode::Tab); // config -> stats
    assert_eq!(app.screen, Screen::Stats);
    assert!(app.session.is_paused(), "any tab but practice pauses");
    press(&mut app, KeyCode::Tab); // stats -> help
    assert_eq!(app.screen, Screen::Help);
    press(&mut app, KeyCode::Tab); // help -> practice (wrap)
    assert_eq!(app.screen, Screen::Practice);
    assert!(
        app.session.is_paused(),
        "returning keeps it frozen until the first keystroke"
    );
    press(&mut app, KeyCode::BackTab); // back into help (wrap the other way)
    assert_eq!(app.screen, Screen::Help);
    press(&mut app, KeyCode::Enter); // help leaves like the others
    assert_eq!(app.screen, Screen::Practice);
}

#[test]
fn help_opens_from_config_and_closes_like_a_tab() {
    let mut app = app();
    press(&mut app, KeyCode::Esc); // to config
    press(&mut app, KeyCode::Char('?'));
    assert_eq!(app.screen, Screen::Help, "? opens the manual");
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.screen, Screen::Practice);
}

#[test]
fn esc_returns_and_q_quits_from_config() {
    let mut app = app();
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.screen, Screen::Practice, "esc returns to typing");
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('q'));
    assert!(app.should_quit);
}

#[test]
fn enter_on_the_end_screen_starts_the_next_text() {
    let mut app = app();
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        app.trial.text_id, "books/en/one",
        "enter cannot advance mid-run"
    );
    assert_eq!(
        app.session.pos(),
        1,
        "enter is a keystroke now: a newline where 'h' belongs"
    );
    assert!(
        !app.session.is_finished(),
        "and a mistake, so the run stays open"
    );
    app.session.restart();
    app.filter.include = vec!["books/en/two".to_owned()];
    type_str(&mut app, "hello world");
    assert!(app.session.is_finished());
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        app.trial.text_id, "books/en/two",
        "enter advances on the end screen"
    );
    assert!(!app.session.is_finished(), "the new run is ready to type");
    assert_eq!(app.screen, Screen::Practice);
}

#[test]
fn config_pauses_the_session_clock() {
    let mut app = app();
    press(&mut app, KeyCode::Char('h'));
    assert!(!app.session.is_paused());
    press(&mut app, KeyCode::Esc);
    assert!(app.session.is_paused(), "config freezes the clock");
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.screen, Screen::Practice);
    assert!(
        app.session.is_paused(),
        "returning keeps the clock frozen until first type"
    );
    press(&mut app, KeyCode::Char('e'));
    assert!(
        !app.session.is_paused(),
        "first keystroke resumes the clock"
    );
    assert_eq!(app.session.pos(), 2, "and the keystroke counts");
}

#[test]
fn tab_restarts_and_clears_caps_hint() {
    // Restart now lives on the config screen as `r`.
    let mut app = app();
    type_str(&mut app, "HEL");
    assert!(app.caps_hint, "three shifted misses raise the hint");
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('r'));
    assert_eq!(app.session.pos(), 0);
    assert!(!app.caps_hint);
}

#[test]
fn caps_hint_clears_on_a_correct_lowercase_key() {
    let mut app = app();
    type_str(&mut app, "HEL");
    assert!(app.caps_hint);
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('r'));
    press(&mut app, KeyCode::Esc);
    type_str(&mut app, "h");
    assert!(!app.caps_hint);
}

#[test]
fn next_and_prev_walk_through_history() {
    let mut app = app();
    app.filter.include = vec!["books/en/two".to_owned()];
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('n'));
    assert_eq!(app.trial.text_id, "books/en/two");
    assert_eq!(app.history.last().expect("history entry"), "books/en/one");
    press(&mut app, KeyCode::Char('p'));
    assert_eq!(app.trial.text_id, "books/en/one");
}

#[test]
fn switching_texts_reseats_the_session() {
    // Regression: F2/F4 updated `trial` but `restart_trial` reset the
    // session to its *own* old text, so the practice screen never changed.
    let mut app = app();
    type_str(&mut app, "hel");
    app.filter.include = vec!["books/en/two".to_owned()];
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('n'));
    assert_eq!(app.session.text(), app.trial.text, "session follows trial");
    assert_eq!(app.session.pos(), 0);
    assert_eq!(app.session.typed_text(), "", "the new run starts clean");
}

#[test]
fn every_mode_windows_the_text_it_loads() {
    // Owner ruling: the unit of practice is a slice, so no mode serves an
    // uncut text — whole mode cuts at a paragraph boundary too.
    let corpus = corpus_with(&[("cut", "aa bb\n\ncc dd\n\nee ff")]);
    let mut app = App::with_rng(
        corpus,
        Filter::default(),
        RecoConfig::default(),
        TrialMode::Whole,
        2,
        Some("books/en/cut"),
        SmallRng::seed_from_u64(1),
    )
    .expect("fixture");
    assert_eq!(app.trial.text, "aa bb", "whole mode cuts to the window");
    assert_eq!(app.trial.start, 0, "an explicit load starts at the top");
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('m'));
    assert_eq!(app.mode, TrialMode::TimeTrial { secs: 30 });
    assert_eq!(app.trial.text, "aa bb", "time trial windows the same way");
    assert_eq!(app.session.pos(), 0, "mode switch restarts the run");
}

#[test]
fn zero_second_time_trial_expires_on_next_tick() {
    let corpus = corpus_with(&[("long", "a b c d e f g h i j k l m n o p q r s t")]);
    let mut app = App::with_rng(
        corpus,
        Filter::default(),
        RecoConfig::default(),
        TrialMode::TimeTrial { secs: 0 },
        60,
        Some("books/en/long"),
        SmallRng::seed_from_u64(1),
    )
    .expect("fixture");
    press(&mut app, KeyCode::Char('a'));
    assert!(!app.session.is_finished(), "only the tick expires it");
    app.on_tick(1000);
    assert!(app.session.is_finished());
    assert!(app.session.is_early_finish());
}

#[test]
fn reco_screen_edits_and_commits() {
    let mut app = app();
    press(&mut app, KeyCode::Esc); // to config
    press(&mut app, KeyCode::Char('f'));
    assert_eq!(app.overlay, Overlay::Reco);
    press(&mut app, KeyCode::Left); // unselected: the slider does not answer
    assert_eq!(app.draft.window_words, 60, "arrows walk, they do not edit");
    press(&mut app, KeyCode::Enter); // select the window row
    press(&mut app, KeyCode::Left); // window row: 60 -> 50
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.overlay, Overlay::None);
    assert_eq!(app.screen, Screen::Config, "esc leaves you on config");
    assert_eq!(app.window_words, 50, "the window row committed");
    assert_eq!(
        app.config,
        RecoConfig::default(),
        "untouched criteria keep their weights"
    );
    // Cursor down to the length row, enter selects it at `preference`, the
    // slider moves, esc applies.
    press(&mut app, KeyCode::Char('f'));
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        app.draft.rows.length.weight,
        Weight::Preference,
        "selecting an off row starts it at preference"
    );
    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Right); // 60 -> 90 words
    press(&mut app, KeyCode::Up); // relevance, not the cursor: preference -> priority
    assert_eq!(app.draft.rows.length.weight, Weight::Priority);
    press(&mut app, KeyCode::Down);
    assert_eq!(app.draft.rows.length.weight, Weight::Preference);
    assert_eq!(app.draft.window_words, 50, "the window row was left alone");
    press(&mut app, KeyCode::Esc);
    assert!(
        (app.config.prose.length.target - 90.0).abs() < 1e-9,
        "target {}",
        app.config.prose.length.target
    );
    assert_eq!(app.config.prose.length.weight, Weight::Preference);
    assert_eq!(app.config.prose.novelty.weight, Weight::Off, "still off");
}

#[test]
fn slider_steps_are_one_bar_char_shift_fifth_ctrl_three() {
    let mut app = app();
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('f'));
    press(&mut app, KeyCode::Enter); // select the window row
    let press_mods = |app: &mut App, code: KeyCode, mods: KeyModifiers| {
        app.on_key(KeyEvent::new(code, mods));
    };
    press_mods(&mut app, KeyCode::Right, KeyModifiers::NONE); // 60 + 10
    assert_eq!(app.draft.window_words, 70);
    press_mods(&mut app, KeyCode::Right, KeyModifiers::SHIFT); // + 2
    assert_eq!(app.draft.window_words, 72);
    press_mods(&mut app, KeyCode::Left, KeyModifiers::CONTROL); // - 30
    assert_eq!(app.draft.window_words, 42);
    // Clamped into the shared 20–200 axis.
    for _ in 0..10 {
        press_mods(&mut app, KeyCode::Right, KeyModifiers::CONTROL);
    }
    assert_eq!(app.draft.window_words, 200, "the axis tops out at 200");
    // Length shares the axis and the steps; difficulty runs 3–9 ch/word.
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('f'));
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Enter);
    press_mods(&mut app, KeyCode::Right, KeyModifiers::SHIFT); // 60 + 2 words
    assert!(
        (app.draft.rows.length.target - 62.0).abs() < 1e-9,
        "shift is a fifth of a bar char: {}",
        app.draft.rows.length.target
    );
    press(&mut app, KeyCode::Enter); // deselect — the cursor is free again
    press(&mut app, KeyCode::Down); // difficulty row
    press(&mut app, KeyCode::Enter);
    let before = app.draft.rows.difficulty.target;
    press(&mut app, KeyCode::Right); // + 0.5 ch/word
    assert!(
        (app.draft.rows.difficulty.target - (before + 0.5)).abs() < 1e-9,
        "a plain arrow is half a character: {}",
        app.draft.rows.difficulty.target
    );
}

#[test]
fn selecting_keeps_the_level_and_frees_the_cursor() {
    let mut app = app();
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('f'));
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Down); // onto weakness, on by default
    press(&mut app, KeyCode::Enter); // select — already on, level untouched
    assert_eq!(app.draft.rows.weakness.weight, Weight::Preference);
    press(&mut app, KeyCode::Up);
    assert_eq!(app.draft.rows.weakness.weight, Weight::Priority);
    press(&mut app, KeyCode::Enter); // deselect, keeping the level
    assert_eq!(
        app.draft.rows.weakness.weight,
        Weight::Priority,
        "deselecting is not switching off"
    );
    for _ in 0..3 {
        press(&mut app, KeyCode::Up); // the cursor answers now: 3 → 2 → 1 → 0
    }
    assert_eq!(app.draft.rows.weakness.weight, Weight::Priority);
    press(&mut app, KeyCode::Enter); // window row: select for its slider
    press(&mut app, KeyCode::Left);
    assert_eq!(
        app.draft.window_words, 50,
        "the cursor walked to the window"
    );
}

#[test]
fn config_filter_stays_within_config() {
    // Opening filters from config and committing keeps you on config, quit
    // requires an explicit `q`.
    let mut app = app();
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('f'));
    press(&mut app, KeyCode::Esc); // commit
    assert_eq!(app.overlay, Overlay::None);
    assert_eq!(app.screen, Screen::Config);
    assert!(!app.should_quit);
}

#[test]
fn finished_trial_is_recorded_exactly_once() {
    use typetrainer_stats::history::ModeTag;

    let mut app = app();
    assert!(
        app.take_finished_attempt(1000).is_none(),
        "unfinished session records nothing"
    );
    type_str(&mut app, "hello world");
    assert!(app.session.is_finished());

    let attempt = app.take_finished_attempt(4242).expect("finish records");
    assert_eq!(attempt.text_id, "books/en/one");
    assert_eq!(attempt.mode, ModeTag::Whole);
    assert_eq!((attempt.start, attempt.len), (0, 11));
    assert_eq!(attempt.keys.len(), 11, "every keystroke of the clean run");
    assert_eq!(attempt.finished_at, 4242);
    assert_eq!(app.attempts.len(), 1, "the live log sees the run too");
    assert_eq!(app.best_wpm("books/en/one"), Some(attempt.wpm));
    assert!(
        app.take_finished_attempt(4243).is_none(),
        "one record per session"
    );

    // The record survives the real store: its day file, one row.
    let dir = std::env::temp_dir().join(format!("typetrainer-app-record-{}", std::process::id()));
    // A crashed earlier run could have left a dir under this very pid.
    let _ = std::fs::remove_dir_all(&dir);
    crate::persist::append_store(&dir, &attempt).expect("append");
    let (loaded, warning) = crate::persist::load_store(&dir);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(warning.is_none());
    assert_eq!(loaded, vec![attempt]);
}

#[test]
fn restarted_trial_records_again() {
    let mut app = app();
    type_str(&mut app, "hello world");
    assert!(app.take_finished_attempt(1).is_some());
    press(&mut app, KeyCode::Esc); // to config
    press(&mut app, KeyCode::Char('r')); // restart the run
    press(&mut app, KeyCode::Esc); // back to typing
    assert!(!app.session.is_finished());
    type_str(&mut app, "hello world");
    assert!(
        app.take_finished_attempt(2).is_some(),
        "a new session is a new attempt"
    );
}

#[test]
fn stats_tab_opens_from_config_and_walks_its_lists() {
    let mut app = app();
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('s'));
    assert_eq!(
        app.screen,
        Screen::Stats,
        "s goes to the stats tab from config"
    );
    assert_eq!(app.stats_lang, 0, "the whole log by default");
    assert_eq!(app.stats_scope(), ALL_LANG);
    press(&mut app, KeyCode::Right);
    assert_eq!(app.stats_lang, 0, "a fresh user has one row: `all`");
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::PageDown);
    assert_eq!(app.stats_selected, 0, "and no runs to highlight");
    press(&mut app, KeyCode::Char('?'));
    assert_eq!(app.screen, Screen::Help, "the shell keys work here too");
    press(&mut app, KeyCode::BackTab);
    assert_eq!(
        app.screen,
        Screen::Stats,
        "the tab bar reaches stats from help"
    );
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.screen, Screen::Practice, "esc is back to typing");
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Tab);
    assert_eq!(
        app.screen,
        Screen::Stats,
        "practice → config → stats in two tabs"
    );
    press(&mut app, KeyCode::Char('q'));
    assert!(
        app.should_quit,
        "q quits from the stats tab like from config"
    );
}

#[test]
fn stats_window_cuts_a_year_and_follows_the_newest_run() {
    let day = 86_400;
    let mut app = app();
    app.attempts
        .push(stored_attempt("books/en/new", 100 * day, 40.0, Vec::new()));
    app.attempts
        .push(stored_attempt("books/en/old", 10 * day, 10.0, Vec::new()));
    // No clock fed yet: the window ends at the newest run, not in 1970.
    let (runs, (_, until)) = app.stats_window();
    assert_eq!(until, 100 * day);
    assert_eq!(runs.len(), 2, "both runs fit in a year ending today");
    app.now = 400 * day;
    let (runs, (_, until)) = app.stats_window();
    assert_eq!(until, 400 * day, "a fed clock owns the right edge");
    assert_eq!(
        runs.iter().map(|a| a.text_id.as_str()).collect::<Vec<_>>(),
        vec!["books/en/new"],
        "the 390-day gap drops the older run out of the year"
    );
}

#[test]
fn stats_window_stretches_to_young_data() {
    let day = 86_400;
    let mut app = app();
    app.now = 1_000 * day;
    // A log a few hours old gets its own hour on screen, padded up to the
    // smallest round step — not 365 mostly empty days (owner, round 2).
    app.attempts.push(stored_attempt(
        "books/en/a",
        1_000 * day - 3 * 3_600,
        40.0,
        Vec::new(),
    ));
    let (runs, (from, until)) = app.stats_window();
    assert_eq!(
        (from, until),
        (999 * day, 1_000 * day),
        "three hours stretch to one day"
    );
    assert_eq!(runs.len(), 1);
    app.attempts
        .push(stored_attempt("books/en/b", 990 * day, 30.0, Vec::new()));
    let (_, (from, _)) = app.stats_window();
    assert_eq!(until - from, 14 * day, "ten days pad up to the 14d step");
    app.attempts
        .push(stored_attempt("books/en/c", 600 * day, 55.0, Vec::new()));
    let (_, (from, _)) = app.stats_window();
    assert_eq!(until - from, 365 * day, "the window never exceeds a year");
}

#[test]
fn stats_headline_and_list_follow_the_language() {
    let mut app = app();
    let mut long_slow = stored_attempt("books/cs/dva", 1_000, 20.0, Vec::new());
    long_slow.len = 400; // a long run says more about the hands
    app.attempts
        .push(stored_attempt("books/en/one", 2_000, 60.0, Vec::new()));
    app.attempts.push(long_slow);
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('s'));

    assert_eq!(
        app.stats_languages(),
        vec![
            ("all".to_owned(), 2),
            ("cs".to_owned(), 1),
            ("en".to_owned(), 1)
        ],
        "the pseudo-row first, then the log sorted by name"
    );
    assert_eq!(
        app.stats_runs()
            .iter()
            .map(|a| a.text_id.as_str())
            .collect::<Vec<_>>(),
        vec!["books/en/one", "books/cs/dva"],
        "newest first"
    );
    // Length-weighted: the 400-char run out-weighs the short fast one.
    let all = app.stats_ewpm().expect("two runs");
    assert!(all < 30.0, "{all} sits near the long run, not the middle");
    press(&mut app, KeyCode::Down);
    assert_eq!(app.stats_selected, 1, "both runs are listable");
    press(&mut app, KeyCode::Right);
    assert_eq!(app.stats_scope(), "cs");
    assert_eq!(app.stats_ewpm(), Some(20.0), "only the cs run counts now");
    assert_eq!(app.stats_runs().len(), 1);
    assert_eq!(
        app.stats_selected, 0,
        "the highlight starts over per language"
    );
    press(&mut app, KeyCode::Right);
    assert_eq!(app.stats_scope(), "en");
    assert_eq!(app.stats_ewpm(), Some(60.0));
    press(&mut app, KeyCode::Right);
    assert_eq!(app.stats_scope(), ALL_LANG, "the selector wraps");
    assert_eq!(app.stats_ewpm(), Some(all), "back to the whole log");
}

#[test]
fn end_screen_offers_stats_but_typing_still_types() {
    let mut app = app();
    press(&mut app, KeyCode::Char('s'));
    assert_eq!(app.screen, Screen::Practice, "mid-run s is a keystroke");
    assert_eq!(app.session.pos(), 1, "and it went to the session");
    // The 's' made the first word unsealable, so undo it before typing.
    press(&mut app, KeyCode::Backspace);
    type_str(&mut app, "hello world");
    assert!(app.session.is_finished());
    press(&mut app, KeyCode::Char('s'));
    assert_eq!(app.screen, Screen::Stats, "on the end screen it opens");
}

#[test]
fn cold_pick_repeats_from_the_same_seed() {
    // The dart flies at the candidate list — every paragraph run of every
    // surviving text, in corpus order — so the same seed must land on the
    // same slice of the same text, and explain the pick by that pool.
    let pairs = [
        ("one", "hello world"),
        ("two", "aa bb\n\ncc dd"),
        ("three", "a few more words in this one"),
    ];
    let fixture = |seed| {
        App::with_rng(
            corpus_with(&pairs),
            Filter::default(),
            RecoConfig::default(),
            TrialMode::Whole,
            60,
            Some("books/en/one"),
            SmallRng::seed_from_u64(seed),
        )
        .expect("fixture")
    };
    for seed in [7u64, 11, 404] {
        let mut app = fixture(seed);
        press(&mut app, KeyCode::Esc);
        press(&mut app, KeyCode::Char('n'));
        let mut again = fixture(seed);
        press(&mut again, KeyCode::Esc);
        press(&mut again, KeyCode::Char('n'));
        assert_eq!(
            (again.trial.text_id.as_str(), again.trial.start),
            (app.trial.text_id.as_str(), app.trial.start),
            "same seed, same slice"
        );
        assert!(
            [
                "aa bb",
                "cc dd",
                "aa bb\n\ncc dd",
                "hello world",
                "a few more words in this one"
            ]
            .contains(&app.trial.text.as_str()),
            "a paragraph-edge cut, got {:?}",
            app.trial.text
        );
        let why = app.why.clone().expect("a recommender pick explains itself");
        assert_eq!(why.of, 5, "one candidate per paragraph run");
        assert!((1..=5).contains(&why.rank), "rank within the pool");
    }
}

#[test]
fn time_mode_pick_lands_on_paragraph_slices() {
    // 30 s at the default reference speed bands 150 chars — bigger than
    // the fixture text, so every paragraph run is a candidate; whatever
    // the dart picks must be one of them, cut at blank-line edges.
    let mut app = App::with_rng(
        corpus_with(&[("two", "aa bb\n\ncc dd")]),
        Filter::default(),
        RecoConfig::default(),
        TrialMode::TimeTrial { secs: 30 },
        60,
        Some("books/en/two"),
        SmallRng::seed_from_u64(3),
    )
    .expect("fixture");
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('n'));
    let len = app.trial.text.chars().count();
    let cut: String = "aa bb\n\ncc dd"
        .chars()
        .skip(app.trial.start)
        .take(len)
        .collect();
    assert_eq!(app.trial.text, cut, "trial is the slice it claims to be");
    assert!(
        matches!(
            (app.trial.start, app.trial.text.as_str()),
            (0, "aa bb" | "aa bb\n\ncc dd") | (7, "cc dd")
        ),
        "paragraph-aligned only: ({}, {:?})",
        app.trial.start,
        app.trial.text
    );
    assert!(app.why.is_some(), "the pick comes with a why-line");
}

#[test]
fn weakness_pulls_the_pick_to_the_failing_paragraph() {
    use typetrainer_stats::history::KeyRecord;
    let mut app = App::with_rng(
        corpus_with(&[("two", "aa bb\n\ncc dd")]),
        Filter::default(),
        RecoConfig::default(),
        TrialMode::TimeTrial { secs: 30 },
        60,
        Some("books/en/two"),
        SmallRng::seed_from_u64(11),
    )
    .expect("fixture");
    // Fail hard on the first `d` of "cc dd" (char 10 of the FULL text).
    app.attempts.push(stored_attempt(
        "books/en/two",
        900,
        30.0,
        vec![KeyRecord::wrong(1.0, 10, 'x')],
    ));
    app.now = 100_000;
    app.set_keyboard(KeyboardProfile::default_us());
    assert_eq!(app.seqs.len(), 1, "the text is indexed for scoring");
    press(&mut app, KeyCode::Esc);
    app.config.prose.weakness.weight = Weight::Requirement; // drive the pick hard
    let mut failing = 0;
    let mut clean = 0;
    for _ in 0..20 {
        press(&mut app, KeyCode::Char('n'));
        match app.trial.text.as_str() {
            "cc dd" | "aa bb\n\ncc dd" => failing += 1,
            "aa bb" => clean += 1,
            other => panic!("unexpected slice {other:?}"),
        }
    }
    assert!(
        failing > clean,
        "the failing paragraph must win most darts: {failing} vs {clean}"
    );
}

#[test]
fn finished_trial_absorbs_into_the_model() {
    let mut app = app();
    app.set_keyboard(KeyboardProfile::default_us());
    assert_eq!(app.seqs.len(), 3, "every text indexed");
    assert!(app.model.events().is_empty(), "no attempts, no events");
    type_str(&mut app, "hello world");
    assert!(app.session.is_finished());
    app.take_finished_attempt(1000);
    assert!(
        !app.model.events().is_empty(),
        "the finished run grew the live model in memory"
    );
}

#[test]
fn the_window_row_recuts_the_current_text() {
    let corpus = corpus_with(&[("cut", "aa bb\n\ncc dd\n\nee ff")]);
    let mut app = App::with_rng(
        corpus,
        Filter::default(),
        RecoConfig::default(),
        TrialMode::Whole,
        2,
        Some("books/en/cut"),
        SmallRng::seed_from_u64(1),
    )
    .expect("fixture");
    assert_eq!(app.trial.text, "aa bb", "cut to the 2-word window");
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('f'));
    press(&mut app, KeyCode::Enter); // select the window row — its 2 is off-axis
    assert_eq!(
        app.draft.window_words, 20,
        "a sub-axis window loads clamped"
    );
    press(&mut app, KeyCode::Right); // 20 → 30 words
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.window_words, 30, "the row committed");
    assert_eq!(
        app.trial.text, "aa bb\n\ncc dd\n\nee ff",
        "applying the configuration re-cuts the run in hand"
    );
}

#[test]
fn weight_keys_walk_the_five_stops() {
    let mut app = app();
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('f'));
    for _ in 0..3 {
        press(&mut app, KeyCode::Down); // window → length → difficulty → weakness
    }
    let before = app.draft.rows.weakness;
    press(&mut app, KeyCode::Right);
    assert_eq!(app.draft.rows.weakness, before, "unselected, nothing edits");
    press(&mut app, KeyCode::Enter); // select the weakness row
    press(&mut app, KeyCode::Right);
    assert_eq!(app.draft.rows.weakness, before, "a model row has no slider");
    press(&mut app, KeyCode::Up);
    assert_eq!(
        app.draft.rows.weakness.weight,
        Weight::Priority,
        "priority sits between preference and requirement"
    );
    press(&mut app, KeyCode::Up);
    assert_eq!(app.draft.rows.weakness.weight, Weight::Requirement);
    press(&mut app, KeyCode::Up);
    assert_eq!(
        app.draft.rows.weakness.weight,
        Weight::Off,
        "wraps past the top"
    );
    press(&mut app, KeyCode::Down);
    assert_eq!(
        app.draft.rows.weakness.weight,
        Weight::Requirement,
        "down wraps below off"
    );
    press(&mut app, KeyCode::Down);
    assert_eq!(app.draft.rows.weakness.weight, Weight::Priority);
    press(&mut app, KeyCode::Down);
    assert_eq!(app.draft.rows.weakness.weight, Weight::Preference);
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        app.draft.rows.weakness.weight,
        Weight::Preference,
        "deselecting keeps the level"
    );
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        app.draft.rows.weakness.weight,
        Weight::Preference,
        "and selecting an on row does not move it"
    );
    press(&mut app, KeyCode::Esc);
    assert_eq!(
        app.config.prose.weakness.weight,
        Weight::Preference,
        "the draft is what got applied"
    );
    assert_eq!(
        app.config.prose.speed.weight,
        Weight::Preference,
        "its neighbour untouched"
    );
}

/// `en` × 4 (two `books`, two `songs`) plus one `de` song: two dimensions
/// to select along, with counts that decide the chip order —
/// `en 4, de 1` and `songs 3, books 2`.
pub(crate) fn mixed_corpus() -> Corpus {
    let specs: [(&str, &str, &str, &str); 5] = [
        ("books", "en", "one", "hello world hello"),
        ("books", "en", "two", "many words here for a longer run"),
        ("songs", "en", "three", "la la la"),
        ("songs", "en", "four", "tra la la"),
        ("songs", "de", "funf", "guter tag"),
    ];
    let metas: Vec<String> = specs
        .iter()
        .map(|(cat, lang, name, _)| {
            format!(
                r#"{{"id":"{cat}/{lang}/{name}","title":"{name}","language":"{lang}",
                      "category":"{cat}","license":"cc0-1.0"}}"#
            )
        })
        .collect();
    let fixtures: Vec<RawSource> = specs
        .iter()
        .zip(&metas)
        .map(|((cat, lang, name, content), json)| RawSource {
            location: format!("{cat}/{lang}/{name}"),
            category: cat,
            language: lang,
            name,
            metadata_json: json,
            content,
        })
        .collect();
    let (corpus, errors) = Corpus::from_sources(fixtures);
    assert!(errors.is_empty(), "fixture rejected: {errors:?}");
    corpus
}

fn mixed_app() -> App {
    App::with_rng(
        mixed_corpus(),
        Filter::default(),
        RecoConfig::default(),
        TrialMode::Whole,
        60,
        Some("books/en/one"),
        SmallRng::seed_from_u64(3),
    )
    .expect("corpus has texts")
}

/// Leave typing, open the overlay and walk onto the sources panel.
fn open_sources(app: &mut App) {
    press(app, KeyCode::Esc); // to config
    press(app, KeyCode::Char('f'));
    press(app, KeyCode::Tab);
    assert_eq!(app.draft.panel, DraftPanel::Sources);
}

#[test]
fn chip_rows_follow_the_tally_and_an_empty_selection_offers_everything() {
    let mut app = mixed_app();
    assert!(app.sources.is_all(), "a fresh app excludes nothing");
    assert_eq!(app.draft_pool(), (5, 5));
    open_sources(&mut app);
    let chips = app.source_chips();
    assert_eq!(
        chips
            .languages
            .iter()
            .map(|(v, c)| (v.as_str(), *c))
            .collect::<Vec<_>>(),
        vec![("en", 4), ("de", 1)],
        "busiest first, as the corpus tallies"
    );
    assert_eq!(
        chips
            .categories
            .iter()
            .map(|(v, c)| (v.as_str(), *c))
            .collect::<Vec<_>>(),
        vec![("songs", 3), ("books", 2)]
    );
}

#[test]
fn toggling_a_chip_narrows_the_pool_and_the_committed_filter_follows() {
    let mut app = mixed_app();
    open_sources(&mut app);
    press(&mut app, KeyCode::Down); // cursor: en -> de
    press(&mut app, KeyCode::Char(' '));
    assert_eq!(app.draft_pool(), (1, 5), "only the `de` song is left");
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.sources.languages, ["de"]);
    assert!(
        app.filter.languages.contains(&"de".to_owned()),
        "the runtime filter mirrors the tab"
    );
    assert!(app.warning.is_none());
    // The reopened board starts its cursor on `en`; step onto the lit `de`
    // and switch it off — the pool opens up again, and the empty selection
    // is the spelling of *all*.
    press(&mut app, KeyCode::Char('f'));
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Right); // cursor rests on `en`: step to `de`
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.draft_pool(), (5, 5));
    press(&mut app, KeyCode::Esc);
    assert!(app.sources.is_all(), "the emptied selection reads as all");
}

#[test]
fn a_lights_the_whole_board_and_a_second_press_clears_it() {
    let mut app = mixed_app();
    open_sources(&mut app);
    press(&mut app, KeyCode::Char('a'));
    assert_eq!(app.draft.sources.languages, ["en", "de"]);
    assert_eq!(app.draft.sources.categories, ["songs", "books"]);
    press(&mut app, KeyCode::Char('a'));
    assert!(app.draft.sources.is_all(), "full board -> cleared");
    press(&mut app, KeyCode::Esc);
    assert!(
        app.sources.is_all(),
        "and committing an all-board keeps all"
    );
}

#[test]
fn a_selection_with_no_texts_is_undone_with_a_note() {
    let mut app = mixed_app();
    open_sources(&mut app);
    press(&mut app, KeyCode::Down); // de
    press(&mut app, KeyCode::Char(' '));
    // books has no `de` text: the intersection is empty.
    press(&mut app, KeyCode::Down); // de -> songs
    press(&mut app, KeyCode::Down); // songs -> books
    press(&mut app, KeyCode::Char(' '));
    assert_eq!(app.draft_pool(), (0, 5));
    press(&mut app, KeyCode::Esc);
    assert!(app.sources.is_all(), "the tab refuses to offer nothing");
    assert!(
        app.filter.languages.is_empty() && app.filter.categories.is_empty(),
        "the runtime filter was restored too"
    );
    let note = app.warning.expect("the user hears about the undo");
    assert!(note.contains("offering all"), "{note}");
}

#[test]
fn the_run_moves_on_and_picks_stay_inside_the_selection() {
    let mut app = mixed_app();
    open_sources(&mut app);
    press(&mut app, KeyCode::Down); // en -> de
    press(&mut app, KeyCode::Down); // de -> songs
    press(&mut app, KeyCode::Char(' ')); // songs on
    assert_eq!(
        app.trial.text_id, "books/en/one",
        "nothing changes pre-commit"
    );
    press(&mut app, KeyCode::Esc);
    assert!(
        app.trial.text_id.starts_with("songs/"),
        "the run's own text fell out of the pool, so the recommender replaced it"
    );
    for _ in 0..8 {
        press(&mut app, KeyCode::Char('n'));
        assert!(
            app.trial.text_id.starts_with("songs/"),
            "the picker never sees a text outside the selection: {}",
            app.trial.text_id
        );
    }
}

#[test]
fn the_selection_survives_a_restart_through_the_file() {
    static COUNTER: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("typetrainer-sources-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let path = dir.join("recommendation.json");

    let mut app = mixed_app();
    open_sources(&mut app);
    press(&mut app, KeyCode::Down); // de
    press(&mut app, KeyCode::Down); // songs
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Esc);
    crate::persist::save_settings_to(&path, &app.settings()).expect("save");
    let src = std::fs::read_to_string(&path).expect("read");
    assert!(
        src.contains("\"sources\""),
        "the section rides along: {src}"
    );

    let (loaded, note) = crate::persist::settings_at(Some(&path));
    assert_eq!(note, None);
    assert_eq!(loaded.sources, app.sources);
    let mut filter = Filter::default();
    loaded.sources.apply_to(&mut filter);
    let restarted = App::with_rng(
        mixed_corpus(),
        filter,
        loaded.config,
        TrialMode::Whole,
        60,
        None,
        SmallRng::seed_from_u64(9),
    )
    .expect("three songs still match");
    assert_eq!(
        restarted.sources, app.sources,
        "the tab reopens where it closed"
    );
    for entry in restarted.corpus.entries() {
        if entry.meta.category == "songs" {
            assert!(restarted.filter.passes(entry));
        } else {
            assert!(!restarted.filter.passes(entry), "{}", entry.meta.id);
        }
    }
    std::fs::remove_dir_all(&dir).expect("cleanup");
}

#[test]
fn tab_walks_the_panels_and_the_criteria_keys_stay_put() {
    let mut app = mixed_app();
    press(&mut app, KeyCode::Esc); // to config
    press(&mut app, KeyCode::Char('f'));
    assert_eq!(app.draft.panel, DraftPanel::Criteria);
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Tab);
    assert_eq!(
        app.draft.panel,
        DraftPanel::Criteria,
        "the mini tab row wraps like the tab bar"
    );
    // The row cursor survived the round trip: selecting still answers.
    press(&mut app, KeyCode::Down); // window -> length
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        app.draft.rows.length.weight,
        Weight::Preference,
        "`enter` still selects the row the cursor was left on"
    );
}

/// Two prose texts (`books/en`) plus one code text (`algorithms` — the
/// category the kind rule reads as code): a pool where the two profiles
/// can disagree, shared with `ui::tests`.
pub(crate) fn kinds_corpus() -> Corpus {
    let specs: [(&str, &str, &str, &str); 3] = [
        ("books", "en", "one", "hello world hello"),
        ("books", "en", "two", "many words here for a longer run"),
        ("algorithms", "c", "sort", "if a less b then swap"),
    ];
    let metas: Vec<String> = specs
        .iter()
        .map(|(cat, lang, name, _)| {
            format!(
                r#"{{"id":"{cat}/{lang}/{name}","title":"{name}","language":"{lang}",
                      "category":"{cat}","license":"cc0-1.0"}}"#
            )
        })
        .collect();
    let fixtures: Vec<RawSource> = specs
        .iter()
        .zip(&metas)
        .map(|((cat, lang, name, content), json)| RawSource {
            location: format!("{cat}/{lang}/{name}"),
            category: cat,
            language: lang,
            name,
            metadata_json: json,
            content,
        })
        .collect();
    let (corpus, errors) = Corpus::from_sources(fixtures);
    assert!(errors.is_empty(), "fixture rejected: {errors:?}");
    corpus
}

#[test]
fn f_opens_at_the_runs_kind_and_commits_only_that_slot() {
    let mut app = App::with_rng(
        kinds_corpus(),
        Filter::default(),
        RecoConfig::default(),
        TrialMode::Whole,
        60,
        Some("algorithms/c/sort"),
        SmallRng::seed_from_u64(7),
    )
    .expect("corpus has texts");
    assert_eq!(app.trial_kind(), Kind::Code, "the run sits on code");
    // Give the prose profile a loud row first: the draft must not touch it.
    app.config.prose.length.weight = Weight::Requirement;
    press(&mut app, KeyCode::Esc); // to config
    press(&mut app, KeyCode::Char('f'));
    assert_eq!(
        app.draft.kind,
        Kind::Code,
        "the overlay opens on the kind being practised"
    );
    assert_eq!(app.draft.rows, RecoConfig::default().code);
    press(&mut app, KeyCode::Down); // window -> length
    press(&mut app, KeyCode::Enter); // select: off -> preference
    press(&mut app, KeyCode::Esc); // commit
    assert_eq!(
        app.config.code.length.weight,
        Weight::Preference,
        "the drafted rows land in the kind they came from"
    );
    assert_eq!(
        app.config.prose.length.weight,
        Weight::Requirement,
        "the other profile is not the draft's business"
    );
}

#[test]
fn k_flips_the_profile_under_the_draft_and_esc_commits_both() {
    let mut app = App::with_rng(
        kinds_corpus(),
        Filter::default(),
        RecoConfig::default(),
        TrialMode::Whole,
        60,
        Some("books/en/one"),
        SmallRng::seed_from_u64(5),
    )
    .expect("corpus has texts");
    app.config.code.length.weight = Weight::Priority;
    press(&mut app, KeyCode::Esc); // to config
    press(&mut app, KeyCode::Char('f'));
    assert_eq!(app.draft.kind, Kind::Prose);
    // Light prose `length`: off -> preference by selecting it.
    press(&mut app, KeyCode::Down); // window -> length
    press(&mut app, KeyCode::Enter);
    // `k`: the code profile takes the stage, drafts swap, cursor stays put.
    press(&mut app, KeyCode::Char('k'));
    assert_eq!(
        app.draft.kind,
        Kind::Code,
        "the switch lands on the other kind"
    );
    assert_eq!(
        app.draft.rows.length.weight,
        Weight::Priority,
        "its saved rows"
    );
    assert_eq!(
        app.draft.other.length.weight,
        Weight::Preference,
        "the prose edit rides along, nothing lost to the flip"
    );
    // Edit the code side too, flip back to check the drafts swap cleanly.
    press(&mut app, KeyCode::Up); // priority -> requirement
    press(&mut app, KeyCode::Char('k'));
    assert_eq!(
        app.draft.rows.length.weight,
        Weight::Preference,
        "prose again"
    );
    assert_eq!(app.draft.other.length.weight, Weight::Requirement);
    press(&mut app, KeyCode::Char('k'));
    press(&mut app, KeyCode::Esc); // commit both slots
    assert_eq!(app.config.prose.length.weight, Weight::Preference);
    assert_eq!(app.config.code.length.weight, Weight::Requirement);
}

#[test]
fn replay_unrolls_the_recording_and_a_later_hit_fixes_an_earlier_miss() {
    use typetrainer_stats::history::KeyRecord;

    let mut app = app();
    app.attempts.push(stored_attempt(
        "books/en/one",
        5_000,
        40.0,
        vec![
            KeyRecord::correct(0.4, 0),
            KeyRecord::correct(0.9, 1),
            KeyRecord::wrong(1.4, 2, 'x'),
            KeyRecord::correct(2.2, 2),
            KeyRecord::correct(3.0, 20),
        ],
    ));
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('s'));
    press(&mut app, KeyCode::Enter);
    let replay = app.replay.clone().expect("enter opens the replay");
    assert_eq!(replay.text.as_deref(), Some("hello world"));
    assert!(
        replay.playing,
        "a replay starts rolling the moment it opens"
    );
    assert!(
        replay.played().iter().all(|cell| *cell == Played::Pending),
        "nothing is typed before the clock moves"
    );
    assert_eq!(replay.cursor(), Some(0));

    app.on_replay_tick(0.5);
    let replay = app.replay.clone().expect("still open");
    assert_eq!(replay.played()[0], Played::Right, "the 'h' is down");
    assert_eq!(replay.played()[1], Played::Pending, "the 'e' is not yet");
    assert_eq!(replay.cursor(), Some(1), "the hands wait on the next key");

    app.on_replay_tick(1.0);
    let replay = app.replay.clone().expect("still open");
    assert_eq!(
        replay.played()[2],
        Played::Wrong('x'),
        "the miss shows what was pressed"
    );

    app.on_replay_tick(1.0);
    let replay = app.replay.clone().expect("still open");
    assert_eq!(
        replay.played()[2],
        Played::Right,
        "the later hit at the same spot overwrites the miss"
    );

    app.on_replay_tick(10.0);
    let mut replay = app.replay.clone().expect("still open");
    assert_eq!(replay.at(), 3.0, "the clock stops at the last keystroke");
    assert!(
        !replay.playing,
        "and the playback rests on the finished run"
    );
    assert_eq!(replay.cursor(), None);

    replay.toggle();
    assert_eq!(replay.at(), 0.0, "play again means from the start");
    assert!(replay.playing);
}

#[test]
fn replay_speed_walks_the_ladder_and_clamps_at_both_ends() {
    let mut replay = Replay::new(&stored_attempt("books/en/one", 1, 10.0, Vec::new()), None);
    assert_eq!(replay.speed, 1.0);
    replay.change_speed(true);
    assert_eq!(replay.speed, 2.0);
    for _ in 0..5 {
        replay.change_speed(true);
    }
    assert_eq!(replay.speed, 8.0, "eight times is as fast as it goes");
    for _ in 0..9 {
        replay.change_speed(false);
    }
    assert_eq!(replay.speed, 0.5, "half speed is as slow as it reads");
    assert_eq!(replay.duration(), 0.0, "no keys, no length");
    replay.jump_end();
    assert_eq!(replay.at(), 0.0);
    assert!(!replay.playing);
    assert!(replay.played().is_empty(), "text gone means no cells");
}

#[test]
fn enter_opens_a_replay_esc_returns_to_the_list_and_tabs_leave_it_behind() {
    let mut app = app();
    app.attempts
        .push(stored_attempt("books/en/one", 5_000, 40.0, Vec::new()));
    app.attempts
        .push(stored_attempt("songs/pl/oberek", 6_000, 30.0, Vec::new()));
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('s'));
    press(&mut app, KeyCode::Enter);
    let replay = app.replay.clone().expect("opens");
    assert_eq!(replay.text_id, "songs/pl/oberek", "the newest run");
    assert_eq!(
        replay.text, None,
        "a text the corpus no longer carries opens anyway, and says so"
    );
    // The viewer's keys are its own; 'q' and '?' still reach the shell.
    press(&mut app, KeyCode::Char('-'));
    assert_eq!(app.replay.as_ref().expect("open").speed, 0.5);
    press(&mut app, KeyCode::Esc);
    assert!(app.replay.is_none(), "esc closes back onto the list");
    assert_eq!(app.screen, Screen::Stats);
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Tab);
    assert_eq!(app.screen, Screen::Help);
    assert!(
        app.replay.is_none(),
        "the replay is the stats tab's own view"
    );
}

#[test]
fn a_click_selects_a_language_and_replays_a_run_and_the_wheel_scrolls() {
    let mut app = app();
    let mut slow = stored_attempt("books/cs/dva", 1_000, 20.0, Vec::new());
    slow.len = 400;
    app.attempts
        .push(stored_attempt("books/en/one", 2_000, 60.0, Vec::new()));
    app.attempts.push(slow);
    app.screen = Screen::Stats;

    app.on_hit(Hit::Language(1));
    assert_eq!(app.stats_scope(), "cs");
    assert_eq!(app.stats_runs().len(), 1);
    app.on_hit(Hit::Language(0));

    app.on_hit(Hit::Run(1));
    assert_eq!(
        app.stats_selected, 1,
        "the clicked row is the highlighted one"
    );
    let replay = app.replay.clone().expect("a clicked run plays");
    assert_eq!(replay.text_id, "books/cs/dva");
    app.on_hit(Hit::Language(2));
    assert_eq!(
        app.stats_scope(),
        ALL_LANG,
        "with the viewer up, clicks wait"
    );

    app.attempts
        .push(stored_attempt("books/en/two", 3_000, 55.0, Vec::new()));
    app.attempts
        .push(stored_attempt("books/en/three", 4_000, 57.0, Vec::new()));
    app.replay = None;
    app.stats_selected = 0;
    app.on_scroll(false);
    assert_eq!(app.stats_selected, 3, "the wheel is three runs");
    app.on_scroll(false);
    assert_eq!(app.stats_selected, 3, "and clamps at the last run");
    app.on_scroll(true);
    assert_eq!(app.stats_selected, 0, "and at the top");
    app.screen = Screen::Practice;
    app.on_scroll(false);
    assert_eq!(
        app.stats_selected, 0,
        "off the stats tab the wheel is silence"
    );
}
