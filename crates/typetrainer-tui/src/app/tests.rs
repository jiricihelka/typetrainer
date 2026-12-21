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
                      "category":"books","license":"cc0-1.0",
                      "author":"Ada Lovelace","year":1843,"tags":["fixture"]}}"#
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

/// One-entry corpus with a caller-written sidecar tail (slice trees,
/// extra fields) on top of the standard fixture metadata.
pub(crate) fn corpus_meta(name: &str, content: &str, meta_tail: &str) -> Corpus {
    let json = format!(
        r#"{{"id":"books/en/{name}","title":"{name}","language":"en",
              "category":"books","license":"cc0-1.0",{meta_tail}}}"#
    );
    let (corpus, errors) = Corpus::from_sources([RawSource {
        location: format!("books/en/{name}"),
        category: "books",
        language: "en",
        name,
        metadata_json: &json,
        content,
    }]);
    assert!(errors.is_empty(), "fixture rejected: {errors:?}");
    corpus
}

/// The fixture text "aa bb\n\ncc dd" cut into two paragraph nodes — the
/// tree the picker may offer: `P1`, `P2` and their sibling join.
pub(crate) const TWO_SLICES: &str = r#""slices":[
    {"name":"P1","start":0,"len":5},{"name":"P2","start":7,"len":5}]"#;

fn app() -> App {
    let corpus = corpus_with(&[
        ("one", "hello world"),
        ("two", "aa bb\n\ncc dd"),
        ("three", "a few more words in this one"),
    ]);
    App::with_rng(
        corpus,
        Filter::default(),
        RowSet::default(),
        TrialMode::Whole,
        Some("books/en/one"),
        SmallRng::seed_from_u64(1),
    )
    .expect("corpus has texts")
}

fn press(app: &mut App, code: KeyCode) {
    app.on_key(KeyEvent::from(code));
}

fn press_alt(app: &mut App, code: KeyCode) {
    let mut key = KeyEvent::from(code);
    key.modifiers = KeyModifiers::ALT;
    app.on_key(key);
}

/// The one-word name of the current scope — the sidebar's selected row
/// spelled for assertions (a kind, a language, or a text title; `all`
/// when the row-scope is released or the log has no rows). The UI
/// carries the same words in the location bar.
pub(crate) fn scope_of(app: &App) -> String {
    // A text page answers with its own focused row, even past the end of
    // the list (the log shifted under it) — that falls back to the text.
    if let Some((id, entry)) = app.stats_page() {
        return match app.selector_rows().get(entry) {
            Some((SelectorRow::Slice(start, len), _)) => {
                format!("slice {start}-{}", start + len)
            }
            _ => id.rsplit('/').next().unwrap_or(id).to_owned(),
        };
    }
    if app.stats_scope == StatsScope::AllRuns {
        return "all".to_owned();
    }
    let row = app.selector_selected();
    match app.selector_rows().get(row).map(|(row, _)| row) {
        Some(SelectorRow::Text(id)) => id.rsplit('/').next().unwrap_or(id).to_owned(),
        Some(SelectorRow::Kind(kind)) => kind.clone(),
        Some(SelectorRow::Lang(lang)) => lang.clone(),
        Some(SelectorRow::Slice(..)) => unreachable!("slices live on pages"),
        // One step out, or nothing to highlight: the whole (empty) log.
        Some(SelectorRow::All) | None => "all".to_owned(),
    }
}

/// The run being replayed, while a replay layer tops the stack — the
/// shape [`Layer`] hides, spelled for assertions.
pub(crate) fn replay_of(app: &App) -> Option<&Replay> {
    match app.top_layer() {
        Some(Layer::Replay(replay)) => Some(replay),
        _ => None,
    }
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
    press(&mut app, KeyCode::Tab); // config -> texts
    assert_eq!(app.screen, Screen::Texts);
    press(&mut app, KeyCode::Tab); // texts -> stats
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
    press(&mut app, KeyCode::Tab); // to config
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
    press(&mut app, KeyCode::Tab); // to config
    assert!(app.session.is_paused(), "config freezes the clock");
    press(&mut app, KeyCode::Esc); // the home page closes onto typing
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
    // Restart left the config tab with plan `improved-config`; the
    // `Esc` menu over typing reclaims `r` in M3. The behaviour itself
    // — restart clears the hint — is unchanged.
    let mut app = app();
    type_str(&mut app, "HEL");
    assert!(app.caps_hint, "three shifted misses raise the hint");
    press(&mut app, KeyCode::Esc);
    app.restart_trial();
    assert_eq!(app.session.pos(), 0);
    assert!(!app.caps_hint);
}

#[test]
fn caps_hint_clears_on_a_correct_lowercase_key() {
    let mut app = app();
    type_str(&mut app, "HEL");
    assert!(app.caps_hint);
    press(&mut app, KeyCode::Esc);
    app.restart_trial();
    press(&mut app, KeyCode::Esc);
    type_str(&mut app, "h");
    assert!(!app.caps_hint);
}

#[test]
fn next_and_prev_walk_through_history() {
    let mut app = app();
    app.filter.include = vec!["books/en/two".to_owned()];
    app.next_text();
    assert_eq!(app.trial.text_id, "books/en/two");
    assert_eq!(app.history.last().expect("history entry"), "books/en/one");
    app.prev_text();
    assert_eq!(app.trial.text_id, "books/en/one");
}

#[test]
fn switching_texts_reseats_the_session() {
    // Regression: F2/F4 updated `trial` but `restart_trial` reset the
    // session to its *own* old text, so the practice screen never changed.
    let mut app = app();
    type_str(&mut app, "hel");
    app.filter.include = vec!["books/en/two".to_owned()];
    app.next_text();
    assert_eq!(app.session.text(), app.trial.text, "session follows trial");
    assert_eq!(app.session.pos(), 0);
    assert_eq!(app.session.typed_text(), "", "the new run starts clean");
}

#[test]
fn every_mode_windows_the_text_it_loads() {
    // Owner ruling: the unit of practice is a slice, so no mode serves an
    // uncut text — whole mode cuts at a paragraph boundary too (round 2
    // M7: the length target is the window).
    let ten = "one two three four five six seven eight nine ten";
    let corpus = corpus_with(&[("cut", &format!("{ten}\n\n{ten}\n\n{ten}"))]);
    let mut rows = RowSet::default();
    rows.length.target = 20.0;
    let mut app = App::with_rng(
        corpus,
        Filter::default(),
        rows,
        TrialMode::Whole,
        Some("books/en/cut"),
        SmallRng::seed_from_u64(1),
    )
    .expect("fixture");
    assert_eq!(
        app.trial.text,
        format!("{ten}\n\n{ten}"),
        "whole mode cuts to the length target"
    );
    assert_eq!(app.trial.start, 0, "an explicit load starts at the top");
    app.cycle_mode();
    assert_eq!(app.mode, TrialMode::TimeTrial { secs: 30 });
    assert_eq!(
        app.trial.text,
        format!("{ten}\n\n{ten}"),
        "time trial windows the same way"
    );
    assert_eq!(app.session.pos(), 0, "mode switch restarts the run");
}

#[test]
fn zero_second_time_trial_expires_on_next_tick() {
    let corpus = corpus_with(&[("long", "a b c d e f g h i j k l m n o p q r s t")]);
    let mut app = App::with_rng(
        corpus,
        Filter::default(),
        RowSet::default(),
        TrialMode::TimeTrial { secs: 0 },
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
fn recommender_page_edits_and_commits() {
    let mut app = app();
    press(&mut app, KeyCode::Tab); // to config — the page opens at home
    assert_eq!(app.config_nav.top(), ConfigPage::Recommender);
    press(&mut app, KeyCode::Down); // set row -> length row
    press(&mut app, KeyCode::Left); // unselected: the slider does not answer
    assert!(
        (app.draft.rows.length.target - 60.0).abs() < 1e-9,
        "arrows walk, they do not edit"
    );
    press(&mut app, KeyCode::Enter); // select the length row — off -> preference
    press(&mut app, KeyCode::Left); // length row: 60 -> 50
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.screen, Screen::Practice, "esc commits and leaves");
    assert!(
        (app.rows.length.target - 50.0).abs() < 1e-9,
        "the length row committed"
    );
    // Back in: the page re-seeds from what is committed. The cursor
    // opens on the set row, so it steps down to length first; `enter`
    // selects it at `preference`, the slider moves, `esc` applies and
    // closes.
    press(&mut app, KeyCode::Tab);
    assert!(
        (app.draft.rows.length.target - 50.0).abs() < 1e-9,
        "the draft shows what is in force"
    );
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        app.draft.rows.length.weight,
        Weight::Preference,
        "selecting an off row starts it at preference"
    );
    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Right); // 50 -> 80 words
    press(&mut app, KeyCode::Up); // relevance, not the cursor: preference -> priority
    assert_eq!(app.draft.rows.length.weight, Weight::Priority);
    press(&mut app, KeyCode::Down);
    assert_eq!(app.draft.rows.length.weight, Weight::Preference);
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.screen, Screen::Practice);
    assert!(
        (app.rows.length.target - 80.0).abs() < 1e-9,
        "target {}",
        app.rows.length.target
    );
    assert_eq!(app.rows.length.weight, Weight::Preference);
    assert_eq!(app.rows.novelty.weight, Weight::Off, "still off");
}

#[test]
fn slider_steps_are_one_bar_char_shift_fifth_ctrl_three() {
    let mut app = app();
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Down); // set row -> length row
    press(&mut app, KeyCode::Enter); // select the length row
    let press_mods = |app: &mut App, code: KeyCode, mods: KeyModifiers| {
        app.on_key(KeyEvent::new(code, mods));
    };
    press_mods(&mut app, KeyCode::Right, KeyModifiers::NONE); // 60 + 10
    assert!((app.draft.rows.length.target - 70.0).abs() < 1e-9);
    press_mods(&mut app, KeyCode::Right, KeyModifiers::SHIFT); // + 2
    assert!(
        (app.draft.rows.length.target - 72.0).abs() < 1e-9,
        "shift is a fifth of a bar char"
    );
    press_mods(&mut app, KeyCode::Left, KeyModifiers::CONTROL); // - 30
    assert!((app.draft.rows.length.target - 42.0).abs() < 1e-9);
    // Clamped into the 20–200 word axis.
    for _ in 0..10 {
        press_mods(&mut app, KeyCode::Right, KeyModifiers::CONTROL);
    }
    assert!(
        (app.draft.rows.length.target - 200.0).abs() < 1e-9,
        "the axis tops out at 200"
    );
    // Difficulty runs 3–9 ch/word on its own axis.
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
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Down); // set -> length
    press(&mut app, KeyCode::Down); // length -> difficulty
    press(&mut app, KeyCode::Down); // difficulty -> weakness, on by default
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
    for _ in 0..5 {
        // the cursor answers now: difficulty → length → set → the
        // filters row → wrap up into novelty (round 3 M10: the shut
        // fold shortens the walk by two)
        press(&mut app, KeyCode::Up);
    }
    assert_eq!(app.draft.rows.weakness.weight, Weight::Priority);
    press(&mut app, KeyCode::Enter); // the cursor walked to novelty: it starts
    assert_eq!(
        app.draft.rows.novelty.weight,
        Weight::Preference,
        "selecting an off row starts it at preference"
    );
}

#[test]
fn config_esc_commits_and_closes_the_tab() {
    // One `Esc` on the home page: an edited draft commits, the tab
    // closes onto typing; quitting still needs an explicit `q` (plan
    // `improved-config`).
    let mut app = app();
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Down); // set row -> length row
    press(&mut app, KeyCode::Enter); // select the length row
    press(&mut app, KeyCode::Right); // 60 -> 70
    assert_eq!(app.screen, Screen::Config);
    press(&mut app, KeyCode::Esc); // commit and leave
    assert_eq!(app.screen, Screen::Practice);
    assert!((app.rows.length.target - 70.0).abs() < 1e-9);
    assert!(!app.should_quit);
    // An unedited page just closes: no commit, no re-cut, no warning.
    let text = app.trial.text.clone();
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.screen, Screen::Practice);
    assert_eq!(app.trial.text, text, "looking around changes nothing");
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
    press(&mut app, KeyCode::Tab); // to config
    app.restart_trial(); // the run key, until M3's menu reclaims `r`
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
    press(&mut app, KeyCode::Tab); // config…
    press(&mut app, KeyCode::Tab); // …texts…
    press(&mut app, KeyCode::Tab); // …stats (M6 retired the `s` crosslink)
    assert_eq!(
        app.screen,
        Screen::Stats,
        "Tab walks the tabs: config, texts, stats",
    );
    assert_eq!(app.lang_level(), 0, "the whole log by default");
    assert_eq!(scope_of(&app), "all");
    press_alt(&mut app, KeyCode::Down);
    assert_eq!(
        scope_of(&app),
        "all",
        "a fresh user has no rows to stand on"
    );
    press(&mut app, KeyCode::Char('l'));
    assert_eq!(app.sidebar_tab, SidebarTab::Type, "`l` opens the tabs");
    press(&mut app, KeyCode::Char('h'));
    assert_eq!(app.sidebar_tab, SidebarTab::Lang, "and `h` closes it");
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
    press(&mut app, KeyCode::Tab);
    assert_eq!(
        app.screen,
        Screen::Stats,
        "practice → config → texts → stats in three tabs"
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
    press(&mut app, KeyCode::Tab); // config…
    press(&mut app, KeyCode::Tab); // …texts…
    press(&mut app, KeyCode::Tab); // …stats (M6 retired the `s` crosslink)

    assert_eq!(
        app.selector_rows(),
        vec![
            (SelectorRow::Lang("cs".to_owned()), 1),
            (SelectorRow::Lang("en".to_owned()), 1),
        ],
        "the log's languages, most-run first — no `all` row leads them"
    );
    // Round 10 opens scoped to the first row (`cs`, the tie broken by
    // name); round 11 steps back *out* of the tab, to `all runs`.
    assert_eq!(scope_of(&app), "cs");
    assert_eq!(
        app.stats_ewpm(),
        Some(20.0),
        "only the cs run counts at first"
    );
    assert_eq!(app.stats_runs().len(), 1);
    press_alt(&mut app, KeyCode::Left);
    assert_eq!(scope_of(&app), "all", "a step back shows every run");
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
    press_alt(&mut app, KeyCode::Right);
    assert_eq!(
        scope_of(&app),
        "cs",
        "alt+right steps out of `all runs` back into the tab"
    );
    press_alt(&mut app, KeyCode::Down);
    assert_eq!(
        scope_of(&app),
        "en",
        "moving the row scopes it again — skipping past `cs`"
    );
    assert_eq!(app.stats_ewpm(), Some(60.0));
    assert_eq!(
        app.stats_selected, 0,
        "the highlight starts over per language"
    );
    press_alt(&mut app, KeyCode::Down);
    assert_eq!(
        scope_of(&app),
        "en",
        "the tab's rows do not wrap — `en` is the last one"
    );
    press_alt(&mut app, KeyCode::Up);
    assert_eq!(scope_of(&app), "cs", "and the top row stops the walk");
    press_alt(&mut app, KeyCode::Left);
    assert_eq!(
        scope_of(&app),
        "all",
        "stepping back off the row releases the scope"
    );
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
    // Round 2 M6: the finished screen has no `s` crosslink any more —
    // `s` types nothing there and `Tab` is the way to the tabs.
    press(&mut app, KeyCode::Char('s'));
    assert_eq!(app.screen, Screen::Practice, "s no longer opens Stats");
    assert_eq!(
        app.session.pos(),
        "hello world".len(),
        "and s typed nothing"
    );
}

#[test]
fn cold_pick_repeats_from_the_same_seed() {
    // The dart flies at the candidate list — the slice candidates of every
    // surviving text, in corpus order — so the same seed must land on the
    // same slice of the same text, and explain the pick by that pool. This
    // fixture has no trees: each text offers its whole self exactly once
    // (plan `named-slices`).
    let pairs = [
        ("one", "hello world"),
        ("two", "aa bb\n\ncc dd"),
        ("three", "a few more words in this one"),
    ];
    let fixture = |seed| {
        App::with_rng(
            corpus_with(&pairs),
            Filter::default(),
            RowSet::default(),
            TrialMode::Whole,
            Some("books/en/one"),
            SmallRng::seed_from_u64(seed),
        )
        .expect("fixture")
    };
    for seed in [7u64, 11, 404] {
        let mut app = fixture(seed);
        app.next_text();
        let mut again = fixture(seed);
        again.next_text();
        assert_eq!(
            (again.trial.text_id.as_str(), again.trial.start),
            (app.trial.text_id.as_str(), app.trial.start),
            "same seed, same slice"
        );
        assert!(
            [
                "hello world",
                "aa bb\n\ncc dd",
                "a few more words in this one"
            ]
            .contains(&app.trial.text.as_str()),
            "a tree-less text is offered whole, got {:?}",
            app.trial.text
        );
        let why = app.why.clone().expect("a recommender pick explains itself");
        assert_eq!(why.of, 3, "one implicit candidate per tree-less text");
        assert!((1..=3).contains(&why.rank), "rank within the pool");
    }
}

#[test]
fn named_pick_offers_only_nodes_and_joins() {
    // With a slice tree the dart can only land on a named node or a join
    // of contiguous siblings (plan `named-slices`) — and the trial carries
    // the slice's name for the header.
    for seed in [1u64, 5, 99] {
        let mut app = App::with_rng(
            corpus_meta("two", "aa bb\n\ncc dd", TWO_SLICES),
            Filter::default(),
            RowSet::default(),
            TrialMode::Whole,
            Some("books/en/two"),
            SmallRng::seed_from_u64(seed),
        )
        .expect("fixture");
        app.next_text();
        assert_eq!(app.trial.text_id, "books/en/two");
        let why = app.why.clone().expect("a recommender pick explains itself");
        assert_eq!(why.of, 3, "P1, P1 – P2, P2 are the whole pool");
        let label = match (app.trial.start, app.trial.text.as_str()) {
            (0, "aa bb") => "P1",
            (0, "aa bb\n\ncc dd") => "P1 – P2",
            (7, "cc dd") => "P2",
            other => panic!("the dart left the tree: {other:?}"),
        };
        assert_eq!(app.trial.slice_label.as_deref(), Some(label));
    }
}

#[test]
fn time_mode_pick_lands_on_paragraph_slices() {
    // 30 s at the default reference speed bands 150 chars — bigger than
    // the fixture text, so every node and join is a candidate; whatever
    // the dart picks must be one of them.
    let mut app = App::with_rng(
        corpus_meta("two", "aa bb\n\ncc dd", TWO_SLICES),
        Filter::default(),
        RowSet::default(),
        TrialMode::TimeTrial { secs: 30 },
        Some("books/en/two"),
        SmallRng::seed_from_u64(3),
    )
    .expect("fixture");
    app.next_text();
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
        corpus_meta("two", "aa bb\n\ncc dd", TWO_SLICES),
        Filter::default(),
        RowSet::default(),
        TrialMode::TimeTrial { secs: 30 },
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
    app.rows.weakness.weight = Weight::Requirement; // drive the pick hard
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
fn the_length_target_recuts_the_current_text() {
    let ten = "one two three four five six seven eight nine ten";
    let corpus = corpus_with(&[("cut", &format!("{ten}\n\n{ten}\n\n{ten}\n\n{ten}"))]);
    let mut rows = RowSet::default();
    rows.length.target = 20.0;
    let mut app = App::with_rng(
        corpus,
        Filter::default(),
        rows,
        TrialMode::Whole,
        Some("books/en/cut"),
        SmallRng::seed_from_u64(1),
    )
    .expect("fixture");
    assert_eq!(
        app.trial.text,
        format!("{ten}\n\n{ten}"),
        "cut to the 20-word target"
    );
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Down); // set row -> length row
    press(&mut app, KeyCode::Enter); // select the length row
    press(&mut app, KeyCode::Right); // 20 → 30 words
    press(&mut app, KeyCode::Esc);
    assert!(
        (app.rows.length.target - 30.0).abs() < 1e-9,
        "the row committed"
    );
    assert_eq!(
        app.trial.text,
        format!("{ten}\n\n{ten}\n\n{ten}"),
        "applying the configuration re-cuts the run in hand"
    );
}

#[test]
fn weight_keys_walk_the_five_stops() {
    let mut app = app();
    press(&mut app, KeyCode::Tab);
    for _ in 0..3 {
        press(&mut app, KeyCode::Down); // set → length → difficulty → weakness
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
        app.rows.weakness.weight,
        Weight::Preference,
        "the draft is what got applied"
    );
    assert_eq!(
        app.rows.speed.weight,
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
        RowSet::default(),
        TrialMode::Whole,
        Some("books/en/one"),
        SmallRng::seed_from_u64(3),
    )
    .expect("corpus has texts")
}

/// Leave typing (the config tab opens on its home page) and step into
/// the open filter lists (round 2 M8: the filters are rows of the same
/// panel; round 3 M10/M11: `enter` opens the fold *into* the types list).
fn open_sources(app: &mut App) {
    press(app, KeyCode::Tab); // to config
    for _ in 0..Draft::FILTERS {
        press(app, KeyCode::Down);
    }
    press(app, KeyCode::Enter); // open the folded filters, stepping in
    assert!(app.draft.filters_in, "the keyboard is inside the lists");
    assert_eq!(app.draft.filters_col, FiltersCol::Types, "types first");
}

#[test]
fn filter_lists_follow_the_tally_and_an_empty_selection_offers_everything() {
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
fn toggling_a_value_narrows_the_pool_and_the_committed_filter_follows() {
    let mut app = mixed_app();
    open_sources(&mut app); // inside the types list, cursor on `songs`
    press(&mut app, KeyCode::Right); // cross to the languages list
    press(&mut app, KeyCode::Down); // value cursor: en -> de
    press(&mut app, KeyCode::Char(' '));
    assert_eq!(app.draft_pool(), (1, 5), "only the `de` song is left");
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.sources.languages, ["de"]);
    assert!(
        app.filter.languages.contains(&"de".to_owned()),
        "the runtime filter mirrors the tab"
    );
    assert!(app.warning.is_none());
    // The reopened page starts its cursor on the set row; walk to the
    // filters, cross into the languages, step from `en` onto the lit
    // `de` and switch it off — the pool opens up again, and the empty
    // selection is the spelling of *all*.
    press(&mut app, KeyCode::Tab); // back onto the tab, re-seeded at the top
    for _ in 0..Draft::FILTERS {
        press(&mut app, KeyCode::Down);
    }
    press(&mut app, KeyCode::Enter); // open the filters, into the types
    press(&mut app, KeyCode::Right); // ... and across to the languages
    press(&mut app, KeyCode::Down); // cursor rests on `en`: step to `de`
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.draft_pool(), (5, 5));
    press(&mut app, KeyCode::Esc);
    assert!(app.sources.is_all(), "the emptied selection reads as all");
}

#[test]
fn a_lights_its_own_list_and_a_second_press_clears_it() {
    let mut app = mixed_app();
    open_sources(&mut app); // inside the types list
    press(&mut app, KeyCode::Char('a')); // types: every category
    assert_eq!(app.draft.sources.categories, ["songs", "books"]);
    assert!(app.draft.sources.languages.is_empty(), "langs untouched");
    press(&mut app, KeyCode::Char('a'));
    assert!(app.draft.sources.is_all(), "full list -> cleared");
    press(&mut app, KeyCode::Right); // languages list
    press(&mut app, KeyCode::Char('a'));
    assert_eq!(app.draft.sources.languages, ["en", "de"]);
    assert!(app.draft.sources.categories.is_empty(), "types untouched");
    press(&mut app, KeyCode::Esc);
    assert!(
        app.sources.is_all(),
        "and committing an all-board keeps all"
    );
}

#[test]
fn a_selection_with_no_texts_is_undone_with_a_note() {
    let mut app = mixed_app();
    open_sources(&mut app); // inside the types list
    press(&mut app, KeyCode::Right); // languages list
    press(&mut app, KeyCode::Down); // value cursor: en -> de
    press(&mut app, KeyCode::Char(' ')); // de on
    press(&mut app, KeyCode::Left); // back to the types list
    // The value cursor rides along: `books` is the types list's second
    // value, and books has no `de` text — the intersection is empty.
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
    open_sources(&mut app); // inside the types list
    press(&mut app, KeyCode::Char(' ')); // songs on (the types list's first)
    press(&mut app, KeyCode::Right); // the languages those songs are written in
    press(&mut app, KeyCode::Down); // en -> de
    press(&mut app, KeyCode::Char(' ')); // de on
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
        app.next_text();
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
    open_sources(&mut app); // inside the types list
    press(&mut app, KeyCode::Char(' ')); // songs on (the types list's first)
    press(&mut app, KeyCode::Esc);
    crate::persist::save_settings_to(&path, &app.settings()).expect("save");
    let src = std::fs::read_to_string(&path).expect("read");
    assert!(
        src.contains("\"filters\""),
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
        loaded.rows,
        TrialMode::Whole,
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
fn the_cursor_walks_the_whole_panel_and_wraps() {
    // Round 2 M8: one panel — `↑`/`↓` must be able to walk from the
    // set, past every row, back to where they started. Round 3 M11:
    // the walk is seven rows open *or* shut — the lists fold inside
    // the filters row and answer `↑`/`↓` as values, not as rows.
    let mut app = mixed_app();
    press(&mut app, KeyCode::Tab); // to config
    assert_eq!(app.draft.row, Draft::SET, "the panel opens on the set row");
    for _ in 0..Draft::ROWS {
        press(&mut app, KeyCode::Down);
    }
    assert_eq!(
        app.draft.row,
        Draft::SET,
        "the cursor wraps below the filters"
    );
    press(&mut app, KeyCode::Up);
    assert_eq!(
        app.draft.row,
        Draft::FILTERS,
        "and wraps above the set row onto the filters"
    );
    press(&mut app, KeyCode::Down);
    assert_eq!(
        app.draft.row,
        Draft::SET,
        "shut, the filters row leads back to the set"
    );
    press(&mut app, KeyCode::Up);
    press(&mut app, KeyCode::Enter); // on the header: opens, and steps in
    assert!(app.draft.filters_open, "enter opens the lists");
    assert!(app.draft.filters_in, "and lands inside them");
    press(&mut app, KeyCode::Down);
    assert_eq!(app.draft.row, Draft::FILTERS, "the lists are not rows");
    assert_eq!(app.draft.chip, 1, "↑↓ step the value instead");
    press(&mut app, KeyCode::Left); // types → the header
    assert!(!app.draft.filters_in, "← steps out");
    assert!(app.draft.filters_open, "the fold stays open");
    press(&mut app, KeyCode::Down);
    assert_eq!(
        app.draft.row,
        Draft::SET,
        "open, the walk is still seven rows"
    );
    press(&mut app, KeyCode::Up);
    press(&mut app, KeyCode::Enter); // back on the header: it closes
    assert!(!app.draft.filters_open, "enter closes the fold again");
}

// ------------------------------------------------------------
// The single Recommender panel (plan `improved-config` round 2 M8):
// the set row cycles the gate, the chips follow the set, and `s`/`l`
// save and load the working profile.
// ------------------------------------------------------------

/// Mixed app with two named sets standing by, so the set row's `←`/`→`
/// has somewhere to cycle and the chips have more than one reading.
fn gated_app() -> App {
    let mut app = mixed_app();
    app.set_sets(TextSets {
        active: TextSets::DEFAULT.to_owned(),
        sets: vec![
            typetrainer_core::select::TextSet {
                name: "songs".to_owned(),
                nodes: vec!["songs".to_owned()],
            },
            typetrainer_core::select::TextSet {
                name: "books".to_owned(),
                nodes: vec!["books".to_owned()],
            },
        ],
    });
    app
}

#[test]
fn the_set_row_cycles_the_gate_and_the_chips_follow_the_set() {
    let mut app = gated_app();
    press(&mut app, KeyCode::Tab); // to config, cursor on the set row
    press(&mut app, KeyCode::Right); // default -> songs
    assert_eq!(app.sets.active, "songs");
    let chips = app.source_chips();
    assert_eq!(
        chips
            .categories
            .iter()
            .map(|(v, c)| (v.as_str(), *c))
            .collect::<Vec<_>>(),
        vec![("songs", 3)],
        "a songs-only set offers one type"
    );
    assert_eq!(
        chips
            .languages
            .iter()
            .map(|(v, c)| (v.as_str(), *c))
            .collect::<Vec<_>>(),
        vec![("en", 2), ("de", 1)],
        "the set's own languages, busiest first"
    );
    press(&mut app, KeyCode::Right); // songs -> books
    assert_eq!(app.sets.active, "books");
    let chips = app.source_chips();
    assert_eq!(chips.categories.len(), 1);
    assert_eq!(chips.languages, vec![("en".to_owned(), 2)]);
    press(&mut app, KeyCode::Left); // back to songs
    assert_eq!(app.sets.active, "songs");
    assert!(app.warning.is_none(), "a passable gate says nothing");
    assert_eq!(
        app.draft.row,
        Draft::SET,
        "cycling leaves the cursor on the set row"
    );
}

#[test]
fn cycling_refuses_a_set_the_committed_filters_would_empty() {
    let mut app = gated_app();
    open_sources(&mut app); // inside the types list
    press(&mut app, KeyCode::Right); // languages list
    press(&mut app, KeyCode::Down); // en -> de
    press(&mut app, KeyCode::Char(' ')); // only the german song survives
    press(&mut app, KeyCode::Esc); // commit and leave
    press(&mut app, KeyCode::Tab); // back onto the panel, set row
    press(&mut app, KeyCode::Right); // default -> songs: it holds the de song
    assert_eq!(app.sets.active, "songs");
    press(&mut app, KeyCode::Right); // songs -> books: no german book exists
    assert_eq!(app.sets.active, "songs", "the starved set cannot gate");
    let note = app.warning.expect("the refusal says why");
    assert!(
        note.contains("books") && note.contains("cannot gate"),
        "{note}"
    );
}

#[test]
fn a_set_swap_prunes_the_chips_the_new_set_cannot_offer() {
    let mut app = gated_app();
    open_sources(&mut app); // inside the types list, cursor on `songs`
    press(&mut app, KeyCode::Char(' ')); // lit across the whole corpus
    assert_eq!(app.draft.sources.categories, ["songs"]);
    press(&mut app, KeyCode::Left); // out of the lists, onto the header
    for _ in 0..Draft::FILTERS {
        press(&mut app, KeyCode::Up); // back onto the set row
    }
    press(&mut app, KeyCode::Right); // -> songs set: `songs` still exists there
    press(&mut app, KeyCode::Right); // -> books set: it cannot offer `songs`
    assert_eq!(app.sets.active, "books");
    assert!(
        app.draft.sources.categories.is_empty(),
        "the stale chip was pruned, not left to empty the pool"
    );
    assert_eq!(app.draft_pool(), (2, 2), "the books set is the pool now");
}

#[test]
fn the_languages_list_offers_only_what_the_types_list_admits() {
    let mut app = mixed_app();
    open_sources(&mut app); // inside the types list: `songs` first
    press(&mut app, KeyCode::Char(' ')); // songs on
    let chips = app.source_chips();
    assert_eq!(
        chips
            .languages
            .iter()
            .map(|(v, c)| (v.as_str(), *c))
            .collect::<Vec<_>>(),
        vec![("en", 2), ("de", 1)],
        "only the songs' languages, counted over the songs"
    );
    press(&mut app, KeyCode::Down); // the types list's second value
    press(&mut app, KeyCode::Char(' ')); // songs + books = everything again
    let chips = app.source_chips();
    assert_eq!(
        chips
            .languages
            .iter()
            .map(|(v, c)| (v.as_str(), *c))
            .collect::<Vec<_>>(),
        vec![("en", 4), ("de", 1)],
        "the books' english rides the count too"
    );
}

#[test]
fn s_saves_the_working_profile_as_shown_on_the_panel() {
    let mut app = mixed_app();
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Down); // length row
    press(&mut app, KeyCode::Enter); // off -> preference, drafted but unapplied
    assert!(app.draft_changed());
    press(&mut app, KeyCode::Char('s'));
    assert!(
        matches!(app.overlay, Overlay::ProfileSave { ref buf, confirm: false } if buf.is_empty())
    );
    type_name(&mut app, " deep "); // the saved name trims
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.overlay, Overlay::None);
    assert_eq!(app.profile_name.as_deref(), Some("deep"));
    assert_eq!(app.profiles.len(), 1);
    assert_eq!(app.profiles[0].name, "deep");
    assert_eq!(app.profiles[0].set, TextSets::DEFAULT);
    assert_eq!(
        app.profiles[0].rows.length.weight,
        Weight::Preference,
        "the save takes the panel as shown"
    );
    assert_eq!(
        app.rows.length.weight,
        Weight::Preference,
        "and applies it on the way"
    );
    assert!(!app.draft_changed());
    let text = app.settings().to_json().expect("json");
    let back = Settings::from_json(&text).expect("round trip");
    assert_eq!(
        back.profiles, app.profiles,
        "profiles ride the settings file"
    );
    // Still on the page, `s` pre-types the current name for a one-enter
    // re-save.
    press(&mut app, KeyCode::Char('s'));
    assert!(matches!(&app.overlay, Overlay::ProfileSave { buf, confirm: false } if buf == "deep"));
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.overlay, Overlay::None, "esc cancels the dialog");
}

#[test]
fn the_save_dialog_refuses_empty_and_default_names() {
    let mut app = mixed_app();
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Char('s'));
    press(&mut app, KeyCode::Enter); // the name is still empty
    assert!(matches!(app.overlay, Overlay::ProfileSave { .. }));
    let note = app.warning.clone().expect("the refusal says why");
    assert!(note.contains("name"), "{note}");
    type_name(&mut app, "default"); // `default` names the open pool
    press(&mut app, KeyCode::Enter);
    assert!(
        matches!(app.overlay, Overlay::ProfileSave { .. }),
        "still open"
    );
    let note = app.warning.clone().expect("default is refused too");
    assert!(note.contains("default"), "{note}");
    assert!(app.profiles.is_empty(), "nothing was saved");
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.overlay, Overlay::None);
}

#[test]
fn saving_over_a_saved_name_asks_once_and_then_overwrites() {
    let mut app = mixed_app();
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Char('s'));
    type_name(&mut app, "deep");
    press(&mut app, KeyCode::Enter); // a free name saves at once
    assert_eq!(app.profiles.len(), 1);
    // Change the working profile, then re-save under the same name.
    press(&mut app, KeyCode::Down); // length row
    press(&mut app, KeyCode::Enter); // select: off -> preference
    press(&mut app, KeyCode::Char('s')); // buf pre-typed: the name still fits
    press(&mut app, KeyCode::Enter); // first press only asks
    assert!(
        matches!(&app.overlay, Overlay::ProfileSave { confirm: true, .. }),
        "the taken name asks once"
    );
    press(&mut app, KeyCode::Enter); // the second overwrites
    assert_eq!(app.overlay, Overlay::None);
    assert_eq!(app.profiles.len(), 1, "overwriting is not a second copy");
    assert_eq!(app.profiles[0].rows.length.weight, Weight::Preference);
    assert_eq!(app.rows.length.weight, Weight::Preference);
}

#[test]
fn l_loads_a_saved_profile_whole_and_names_the_working_state() {
    let mut app = gated_app();
    // Save `wide`: the length row pulled to 70 words, the pool open.
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Down); // length row
    press(&mut app, KeyCode::Enter); // select
    press(&mut app, KeyCode::Right); // 60 -> 70
    press(&mut app, KeyCode::Char('s'));
    type_name(&mut app, "wide");
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.profile_name.as_deref(), Some("wide"));
    // Move away: deselect, cycle the gate to the songs set...
    press(&mut app, KeyCode::Enter); // deselect, keeping the draft
    press(&mut app, KeyCode::Up); // back onto the set row
    press(&mut app, KeyCode::Right); // default -> songs
    assert_eq!(app.sets.active, "songs");
    assert_eq!(app.profile_name, None, "the gate is part of the profile");
    // ...and load the profile back.
    press(&mut app, KeyCode::Char('l'));
    assert!(matches!(
        app.overlay,
        Overlay::ProfileLoad {
            sel: 0,
            rename: None
        }
    ));
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.overlay, Overlay::None);
    assert_eq!(
        app.sets.active,
        TextSets::DEFAULT,
        "the saved gate came back"
    );
    assert!((app.rows.length.target - 70.0).abs() < 1e-9);
    assert_eq!(app.profile_name.as_deref(), Some("wide"));
    assert_eq!(app.draft.rows, app.rows, "the panel shows the loaded state");
    assert!(app.sources.is_all(), "the profile saved no filters");
}

#[test]
fn loading_a_profile_whose_set_was_deleted_reopens_the_pool() {
    let mut app = mixed_app();
    app.profiles.push(Profile {
        name: "ghost".to_owned(),
        set: "lastyear".to_owned(),
        rows: RowSet::default(),
        filters: Sources::default(),
    });
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Char('l'));
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.overlay, Overlay::None);
    assert_eq!(
        app.sets.active,
        TextSets::DEFAULT,
        "the deleted set falls back to the open pool"
    );
    let note = app.warning.expect("the fallback is said out loud");
    assert!(
        note.contains("ghost") && note.contains("lastyear"),
        "{note}"
    );
    assert_eq!(app.profile_name.as_deref(), Some("ghost"));
}

#[test]
fn l_on_an_empty_store_says_so_instead_of_opening_a_panel() {
    let mut app = mixed_app();
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Char('l'));
    assert_eq!(app.overlay, Overlay::None, "no panel without profiles");
    let note = app.warning.expect("the footer explains");
    assert!(note.contains("nothing saved"), "{note}");
}

// ------------------------------------------------------------
// The filters dropdown and the profile manager (plan `improved-config`
// round 3 M10).
// ------------------------------------------------------------

/// A saved profile under `name`, gating the open pool with the default
/// criteria — enough for the manager's keys to act on.
fn profile_named(name: &str) -> Profile {
    Profile {
        name: name.to_owned(),
        set: TextSets::DEFAULT.to_owned(),
        rows: RowSet::default(),
        filters: Sources::default(),
    }
}

#[test]
fn the_filters_row_folds_the_lists_and_summarises_them() {
    let mut app = mixed_app();
    press(&mut app, KeyCode::Tab);
    for _ in 0..Draft::FILTERS {
        press(&mut app, KeyCode::Down);
    }
    assert_eq!(app.draft.row, Draft::FILTERS);
    assert!(!app.draft.filters_open, "collapsed on every visit");
    assert_eq!(app.draft.filters_summary(), "all texts");
    press(&mut app, KeyCode::Enter);
    assert!(app.draft.filters_open, "enter opens the lists");
    assert!(app.draft.filters_in, "and steps inside them");
    press(&mut app, KeyCode::Char(' ')); // `songs` on, first type
    assert_eq!(app.draft.filters_summary(), "songs");
    press(&mut app, KeyCode::Right); // cross to the languages
    press(&mut app, KeyCode::Char(' ')); // `en` on
    assert_eq!(app.draft.filters_summary(), "songs · en", "types first");
    press(&mut app, KeyCode::Left); // languages → types
    assert_eq!(app.draft.filters_col, FiltersCol::Types);
    press(&mut app, KeyCode::Left); // types → the header
    assert!(!app.draft.filters_in);
    assert!(app.draft.filters_open, "stepping out keeps the fold");
    press(&mut app, KeyCode::Enter); // back on the header: closes
    assert!(!app.draft.filters_open);
    // Leaving and revisiting re-seeds the fold — the choices are kept,
    // the openness is not.
    press(&mut app, KeyCode::Esc); // apply and leave
    press(&mut app, KeyCode::Tab); // back onto the panel
    assert!(!app.draft.filters_open, "the fold is runtime-only");
    assert!(!app.draft.filters_in, "and so is the step inside");
    assert_eq!(
        app.draft.filters_summary(),
        "songs · en",
        "the values rode in"
    );
}

#[test]
fn the_profile_manager_renames_in_place() {
    let mut app = mixed_app();
    app.profiles.push(profile_named("deep"));
    app.profiles.push(profile_named("light"));
    app.profile_name = Some("deep".to_owned());
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Char('l'));
    press(&mut app, KeyCode::Char('r')); // rename the marked `deep`
    assert!(
        matches!(&app.overlay, Overlay::ProfileLoad { rename: Some((0, n)), .. } if n == "deep"),
        "the input starts pre-typed with the old name"
    );
    // An empty name is refused and the input stays open.
    for _ in 0..4 {
        press(&mut app, KeyCode::Backspace);
    }
    press(&mut app, KeyCode::Enter);
    assert!(
        app.warning
            .take()
            .is_some_and(|w| w.contains("needs a name")),
        "the footer says why"
    );
    assert!(matches!(
        &app.overlay,
        Overlay::ProfileLoad {
            rename: Some((0, _)),
            ..
        }
    ));
    // A taken name is refused too.
    type_name(&mut app, "light");
    press(&mut app, KeyCode::Enter);
    assert!(app.warning.take().is_some_and(|w| w.contains("taken")));
    // The real rename moves the working name along with it.
    for _ in 0..5 {
        press(&mut app, KeyCode::Backspace);
    }
    type_name(&mut app, "deep2");
    press(&mut app, KeyCode::Enter);
    assert!(matches!(
        app.overlay,
        Overlay::ProfileLoad { rename: None, .. }
    ));
    assert_eq!(app.profiles[0].name, "deep2");
    assert_eq!(
        app.profile_name.as_deref(),
        Some("deep2"),
        "the headline follows"
    );
    // `esc` cancels a rename but keeps the manager open.
    press(&mut app, KeyCode::Char('r'));
    press(&mut app, KeyCode::Char('x'));
    press(&mut app, KeyCode::Esc);
    assert!(matches!(
        app.overlay,
        Overlay::ProfileLoad {
            sel: 0,
            rename: None
        }
    ));
    assert_eq!(
        app.profiles[0].name, "deep2",
        "the cancel left the name alone"
    );
}

#[test]
fn the_profile_manager_deletes_at_once_and_closes_over_an_empty_store() {
    let mut app = mixed_app();
    app.profiles.push(profile_named("deep"));
    app.profiles.push(profile_named("light"));
    app.profile_name = Some("deep".to_owned());
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Char('l'));
    press(&mut app, KeyCode::Down); // mark `light`
    press(&mut app, KeyCode::Char('d'));
    assert_eq!(app.profiles.len(), 1);
    assert_eq!(app.profiles[0].name, "deep");
    assert!(
        app.warning
            .take()
            .is_some_and(|w| w.contains("light") && w.contains("deleted")),
        "the footer names what went"
    );
    assert_eq!(
        app.profile_name.as_deref(),
        Some("deep"),
        "another profile still works"
    );
    press(&mut app, KeyCode::Char('d')); // and now the working one
    assert_eq!(app.profiles.len(), 0, "the store is emptied");
    assert_eq!(app.profile_name, None, "the headline reads unsaved again");
    assert_eq!(
        app.overlay,
        Overlay::None,
        "an empty store closes the manager"
    );
}

#[test]
fn tab_leaves_the_tab_and_the_draft_rides_out_unrecut() {
    // `Tab` is lateral (plan `improved-config`): it walks to the next
    // tab, applying an edited draft silently — the run in hand keeps
    // its text, only the *next* pick feels the change.
    let mut app = app();
    let text = app.trial.text.clone();
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Down); // set row -> length row
    press(&mut app, KeyCode::Enter); // select the length row
    press(&mut app, KeyCode::Right); // 60 -> 70
    press(&mut app, KeyCode::Tab); // config -> texts
    assert_eq!(app.screen, Screen::Texts, "tab leaves the config tab");
    assert!(
        (app.rows.length.target - 70.0).abs() < 1e-9,
        "the edit applied on the way out"
    );
    assert_eq!(app.trial.text, text, "but the run was left in hand");
}

#[test]
fn f_lands_on_the_recommender_page_from_any_tab() {
    let mut app = app();
    press(&mut app, KeyCode::Tab); // to config
    press(&mut app, KeyCode::Tab); // ... and off to texts
    press(&mut app, KeyCode::Char('f'));
    assert_eq!(app.screen, Screen::Config);
    assert_eq!(app.config_nav.top(), ConfigPage::Recommender);
    assert!(
        app.config_nav.stack.is_empty(),
        "the home page is not pushed"
    );
}

#[test]
fn alt_steps_pages_and_esc_peels_them() {
    let alt = |app: &mut App, code: KeyCode| app.on_key(KeyEvent::new(code, KeyModifiers::ALT));
    let mut app = app();
    press(&mut app, KeyCode::Tab); // to config — home page
    alt(&mut app, KeyCode::Down); // Recommender -> Text sets
    assert_eq!(app.config_nav.top(), ConfigPage::TextSets);
    alt(&mut app, KeyCode::Down); // wraps back home, peeling the stack
    assert_eq!(app.config_nav.top(), ConfigPage::Recommender);
    alt(&mut app, KeyCode::Down); // Text sets again, pushed once
    press(&mut app, KeyCode::Esc); // peels the page, stays on the tab
    assert_eq!(app.screen, Screen::Config);
    assert_eq!(app.config_nav.top(), ConfigPage::Recommender);
    press(&mut app, KeyCode::Esc); // and the second Esc closes the tab
    assert_eq!(app.screen, Screen::Practice);
}

#[test]
fn page_keys_walk_the_sidebar_where_alt_cannot_reach() {
    // `PageUp`/`PageDown` are the same step the Alt chords take,
    // spelled in literal keys — the only page walk a VHS tape can send
    // (plan `improved-config` M4).
    let mut app = app();
    press(&mut app, KeyCode::Tab); // to config — home page
    assert_eq!(app.location(), ["Config", "Recommender"]);
    press(&mut app, KeyCode::PageDown); // Recommender -> Text sets
    assert_eq!(app.config_nav.top(), ConfigPage::TextSets);
    assert_eq!(app.escape_strip(), ["Text sets"], "the strip follows");
    assert_eq!(app.location(), ["Config", "Text sets"]);
    press(&mut app, KeyCode::PageDown); // wraps home, peeling the stack
    assert_eq!(app.config_nav.top(), ConfigPage::Recommender);
    assert!(
        app.escape_strip().is_empty(),
        "wrapping home peels the strip"
    );
    press(&mut app, KeyCode::PageUp); // the other way reaches the page too
    assert_eq!(app.config_nav.top(), ConfigPage::TextSets);
    press(&mut app, KeyCode::Esc); // peels it, stays on the tab
    assert_eq!(app.config_nav.top(), ConfigPage::Recommender);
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
fn the_page_opens_on_the_committed_criteria_and_commits_them() {
    // Round 2 M7: prose and code score through the one working profile —
    // the page opens on it whatever kind the run sits on, and a commit
    // writes the one slot there.
    let mut app = App::with_rng(
        kinds_corpus(),
        Filter::default(),
        RowSet::default(),
        TrialMode::Whole,
        Some("algorithms/c/sort"),
        SmallRng::seed_from_u64(7),
    )
    .expect("corpus has texts");
    press(&mut app, KeyCode::Tab); // to config
    assert_eq!(
        app.draft.rows, app.rows,
        "the page shows the criteria in force, kind-blind"
    );
    press(&mut app, KeyCode::Down); // set row -> length row
    press(&mut app, KeyCode::Enter); // select the length row: off -> preference
    press(&mut app, KeyCode::Esc); // commit
    assert_eq!(
        app.rows.length.weight,
        Weight::Preference,
        "the drafted rows land in the one working profile"
    );
}

#[test]
fn edits_reseed_and_the_page_survives_a_kind_change() {
    let mut app = App::with_rng(
        kinds_corpus(),
        Filter::default(),
        RowSet::default(),
        TrialMode::Whole,
        Some("books/en/one"),
        SmallRng::seed_from_u64(5),
    )
    .expect("corpus has texts");
    app.rows.length.weight = Weight::Priority;
    press(&mut app, KeyCode::Tab); // to config
    assert_eq!(
        app.draft.rows.length.weight,
        Weight::Priority,
        "the draft re-seeds from what is committed"
    );
    // Light the row further and leave mid-edit for the Texts tab: the
    // silent apply keeps it; coming back re-seeds from the commit.
    press(&mut app, KeyCode::Enter); // select — Priority is kept
    press(&mut app, KeyCode::Up); // Priority wraps along the stops
    press(&mut app, KeyCode::Tab); // config -> texts, applying on the way
    assert_eq!(app.screen, Screen::Texts);
    assert_eq!(app.rows.length.weight, app.draft.rows.length.weight);
    press(&mut app, KeyCode::Char('f')); // back to the Recommender page
    assert_eq!(app.screen, Screen::Config);
    assert_eq!(
        app.draft.rows.length.weight, app.rows.length.weight,
        "a fresh draft matches the commit"
    );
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
    press(&mut app, KeyCode::Tab); // config…
    press(&mut app, KeyCode::Tab); // …texts…
    press(&mut app, KeyCode::Tab); // …stats (M6 retired the `s` crosslink)
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    let replay = replay_of(&app)
        .cloned()
        .expect("enter opens the menu, its first item opens the run info");
    assert_eq!(replay.text.as_deref(), Some("hello world"));
    // The page opens **finished and paused** (2026-12-21 review): the
    // clock at the last keystroke, the recording painted, no cursor
    // waiting over greyed text.
    assert!(!replay.playing, "the page opens on the finished run");
    assert_eq!(replay.at(), 3.0, "the clock stands at the last keystroke");
    assert_eq!(
        &replay.played()[..3],
        [Played::Right, Played::Right, Played::Right],
        "the finished page already wears the last fix at every key"
    );
    assert_eq!(replay.cursor(), None);

    // The first `space` rewinds and plays; the clock then unrolls the
    // recording exactly as it used to from the moment it opened.
    press(&mut app, KeyCode::Char(' '));
    app.on_replay_tick(0.5);
    let replay = replay_of(&app).cloned().expect("still open");
    assert_eq!(replay.played()[0], Played::Right, "the 'h' is down");
    assert_eq!(replay.played()[1], Played::Pending, "the 'e' is not yet");
    assert_eq!(replay.cursor(), Some(1), "the hands wait on the next key");

    app.on_replay_tick(1.0);
    let replay = replay_of(&app).cloned().expect("still open");
    assert_eq!(
        replay.played()[2],
        Played::Wrong('x'),
        "the miss shows what was pressed"
    );

    app.on_replay_tick(1.0);
    let replay = replay_of(&app).cloned().expect("still open");
    assert_eq!(
        replay.played()[2],
        Played::Right,
        "the later hit at the same spot overwrites the miss"
    );

    app.on_replay_tick(10.0);
    let mut replay = replay_of(&app).cloned().expect("still open");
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
fn enter_menus_the_run_replays_it_and_esc_walks_the_stack_back() {
    let mut app = app();
    app.attempts
        .push(stored_attempt("books/en/one", 5_000, 40.0, Vec::new()));
    app.attempts
        .push(stored_attempt("songs/pl/oberek", 6_000, 30.0, Vec::new()));
    press(&mut app, KeyCode::Tab); // config…
    press(&mut app, KeyCode::Tab); // …texts…
    press(&mut app, KeyCode::Tab); // …stats (M6 retired the `s` crosslink)
    // Release the first row's `en` scope so the Polish run is listed —
    // it is the newest and starts highlighted.
    press_alt(&mut app, KeyCode::Left);
    press(&mut app, KeyCode::Enter);
    assert!(
        matches!(app.top_layer(), Some(Layer::Menu { .. })),
        "enter on a run opens its menu, not the replay"
    );
    press(&mut app, KeyCode::Enter);
    let replay = replay_of(&app)
        .cloned()
        .expect("the menu's first item opens the run info");
    assert_eq!(replay.text_id, "songs/pl/oberek", "the newest run");
    assert_eq!(
        replay.text, None,
        "a text the corpus no longer carries opens anyway, and says so"
    );
    // The viewer's keys are its own; 'q' and '?' still reach the shell.
    press(&mut app, KeyCode::Char('-'));
    assert_eq!(replay_of(&app).expect("open").speed, 0.5);
    press(&mut app, KeyCode::Esc);
    assert!(
        replay_of(&app).is_none() && matches!(app.top_layer(), Some(Layer::Menu { .. })),
        "esc pops one layer: back to the menu, not out of it"
    );
    assert_eq!(app.screen, Screen::Stats);
    press(&mut app, KeyCode::Tab);
    assert_eq!(app.screen, Screen::Help);
    assert!(app.nav.is_empty(), "the stack is the stats tab's own view");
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

    app.on_hit(Hit::Selector(1));
    assert_eq!(
        app.sidebar_tab,
        SidebarTab::Lang,
        "round 10: a language row opens its own chain on the spot"
    );
    assert_eq!(app.lang_level(), 1);
    assert_eq!(
        scope_of(&app),
        "books",
        "the language's kinds scope the view"
    );
    assert_eq!(app.stats_runs().len(), 1, "only the books·en run");
    press_alt(&mut app, KeyCode::Left);
    assert_eq!(scope_of(&app), "en", "a step back remembers the row");

    app.on_hit(Hit::Run(0));
    assert_eq!(
        app.stats_selected, 0,
        "the clicked row is the highlighted one — the en scope lists only it"
    );
    app.on_hit(Hit::MenuItem(0));
    let replay = replay_of(&app).cloned().expect("a menued run plays");
    assert_eq!(
        replay.text_id, "books/en/one",
        "the menu's first item opens the run info"
    );
    app.on_hit(Hit::Selector(2));
    assert!(
        matches!(app.top_layer(), Some(Layer::Replay(_))),
        "with the replay up, clicks wait"
    );
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Esc);
    assert!(app.nav.is_empty(), "esc walks back: replay, menu, root");
    press(&mut app, KeyCode::Esc);
    assert_eq!(scope_of(&app), "all", "esc releases the lang row");

    app.attempts
        .push(stored_attempt("books/en/two", 3_000, 55.0, Vec::new()));
    app.attempts
        .push(stored_attempt("books/en/three", 4_000, 57.0, Vec::new()));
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

#[test]
fn the_sidebar_tabs_walk_the_log_and_the_strip_follows() {
    let day = 86_400;
    let mut app = app();
    app.attempts
        .push(stored_attempt("songs/en/love", 10 * day, 40.0, Vec::new()));
    app.attempts
        .push(stored_attempt("books/en/alice", 11 * day, 30.0, Vec::new()));
    app.screen = Screen::Stats;
    // The Lang tab's own chain leads with the language (round 10);
    // switching tabs is plain `←/→`.
    press_alt(&mut app, KeyCode::Down);
    assert_eq!(scope_of(&app), "en");
    press(&mut app, KeyCode::Char('l'));
    assert_eq!(app.sidebar_tab, SidebarTab::Type);
    assert!(
        app.escape_strip().is_empty(),
        "a root holds nothing to unwind (plan `improved-config` M4)"
    );
    assert_eq!(
        scope_of(&app),
        "books",
        "the tab opens scoped to its first row"
    );
    assert_eq!(app.stats_runs().len(), 1, "only that kind's run");
    // `Alt+→` descends into the kind, and the kind's own languages
    // list below it (owner: "text types and then languages").
    press_alt(&mut app, KeyCode::Right);
    assert_eq!(app.type_level(), 1, "`alt+→` descends one level");
    assert_eq!(app.escape_strip(), ["Books"]);
    assert_eq!(scope_of(&app), "en", "the kind's languages lead the view");
    press_alt(&mut app, KeyCode::Right);
    assert_eq!(app.type_level(), 2);
    assert_eq!(app.escape_strip(), ["Books", "English"]);
    assert_eq!(scope_of(&app), "alice", "the pair's texts lead the view");
    // The text row opens its page with `Alt+→` too; plain `Enter`
    // belongs to the run list and `Alt+Enter` opens the row's menu.
    press_alt(&mut app, KeyCode::Right);
    assert!(
        matches!(
            app.top_layer(),
            Some(Layer::Text { id, entry: 0 }) if id == "books/en/alice"
        ),
        "alt+right opens the selected text's page"
    );
    assert_eq!(
        app.escape_strip(),
        ["Books", "English", "alice"],
        "the page hangs on top of the stack"
    );
    // The page lists the text, then its slices — switching rows switches
    // the view in place, no layer is pushed.
    let depth = app.nav.len();
    press_alt(&mut app, KeyCode::Down);
    assert_eq!(scope_of(&app), "slice 0-11");
    assert_eq!(app.nav.len(), depth, "switching entries is not drilling");
    // Clicking the kind's item pops the page first, then stops the
    // chain there — the strip's walk is the `Esc` walk.
    app.pop_strip(0);
    assert!(app.nav.is_empty(), "the page pops with its item");
    assert_eq!(app.type_level(), 1, "the chain steps back to the kind");
    // The deepest item names where you stand: it asks for nothing —
    // one `Esc` steps past it onto the root.
    app.pop_strip(0);
    assert_eq!(app.type_level(), 1, "the deepest item asks for nothing");
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.type_level(), 0, "one esc steps past it");
    assert_eq!(scope_of(&app), "books", "its root scopes the first row");
    // Esc steps back through the whole model: out to all runs, exit.
    press(&mut app, KeyCode::Esc);
    assert_eq!(
        scope_of(&app),
        "all",
        "esc at the type root steps out to all runs"
    );
    assert_eq!(
        app.sidebar_tab,
        SidebarTab::Type,
        "stepping out never switches tabs (round 11)"
    );
    assert_eq!(app.location(), ["Statistics", "All runs"]);
    press(&mut app, KeyCode::Esc);
    assert_eq!(
        app.screen,
        Screen::Practice,
        "once out, home leaves the tab"
    );
}

#[test]
fn the_alt_arrows_walk_the_chain_and_plain_arrows_hop_tabs() {
    // Owner, 2026-12-19: "make alt arrows navigate inside the menu
    // (together with alt enter) and switching between the tabs is just
    // left right arrows".
    let mut app = app();
    app.attempts
        .push(stored_attempt("songs/en/love", 100, 40.0, Vec::new()));
    app.attempts
        .push(stored_attempt("books/en/alice", 101, 30.0, Vec::new()));
    app.screen = Screen::Stats;
    press(&mut app, KeyCode::Right);
    assert_eq!(
        app.sidebar_tab,
        SidebarTab::Type,
        "plain right opens the tab"
    );
    press_alt(&mut app, KeyCode::Down);
    press_alt(&mut app, KeyCode::Right);
    assert_eq!(app.type_level(), 1, "alt+right opens the highlighted kind");
    press_alt(&mut app, KeyCode::Left);
    assert_eq!(app.type_level(), 0, "alt+left steps back one level");
    assert_eq!(
        app.sidebar_tab,
        SidebarTab::Type,
        "it never leaves the tab on the way"
    );
    press_alt(&mut app, KeyCode::Left);
    assert_eq!(
        app.sidebar_tab,
        SidebarTab::Type,
        "alt+left never switches the sidebar tabs (round 11)"
    );
    assert_eq!(
        scope_of(&app),
        "all",
        "at the chain's root alt+left steps out"
    );
    assert_eq!(
        app.selector_rows(),
        [(SelectorRow::All, 2)],
        "one step out is a single `all runs` entry"
    );
    assert_eq!(app.location(), ["Statistics", "All runs"]);
    press_alt(&mut app, KeyCode::Right);
    assert_eq!(
        scope_of(&app),
        "books",
        "alt+right on it steps back into the tab"
    );
    press_alt(&mut app, KeyCode::Left);
    press(&mut app, KeyCode::Left);
    assert_eq!(
        app.sidebar_tab,
        SidebarTab::Lang,
        "plain left hops the tab even from all runs"
    );
    assert_eq!(scope_of(&app), "en", "a tab lands on its own root list");
    press(&mut app, KeyCode::Right);
    assert_eq!(app.sidebar_tab, SidebarTab::Type, "plain right comes back");
}

#[test]
fn the_selection_hotkeys_open_info_jump_and_focus_the_sidebar() {
    // Owner, 2026-12-19 (round 12) added the hotkeys; the 2026-12-21
    // review re-aimed them: `v` is gone, `s`/`S` **focus** the sidebar
    // on the run's text · slice instead of jumping away.
    let mut app = app();
    app.attempts
        .push(stored_attempt("books/en/one", 5_000, 40.0, Vec::new()));
    app.attempts
        .push(stored_attempt("songs/en/love", 6_000, 30.0, Vec::new()));
    app.screen = Screen::Stats;
    press(&mut app, KeyCode::Char('w'));
    assert!(
        matches!(app.top_layer(), Some(Layer::Replay(_))),
        "w opens the selected run's info"
    );
    press(&mut app, KeyCode::Esc);
    assert!(app.nav.is_empty(), "esc pops the replay back");
    press(&mut app, KeyCode::Char('t'));
    assert_eq!(app.screen, Screen::Texts, "t crosses to the texts tab");
    assert_eq!(
        app.texts_page().map(|(id, _)| id.as_str()),
        Some("songs/en/love"),
        "t opens the selected run's text"
    );
    press(&mut app, KeyCode::Esc);
    assert_eq!(
        app.screen,
        Screen::Stats,
        "one esc closes the crosslink: page and marker go together, \
         back on the tab the jump came from"
    );
    assert!(
        app.nav.is_empty(),
        "the stats stack under the jump is as it was"
    );
    press(&mut app, KeyCode::Char('s'));
    assert_eq!(app.screen, Screen::Stats, "focus text stays on Stats");
    assert!(app.nav.is_empty(), "focusing pushes no layer");
    assert_eq!(
        scope_of(&app),
        "love",
        "the chain has descended onto the run's text row"
    );
    press(&mut app, KeyCode::Char('S'));
    assert!(
        matches!(app.top_layer(), Some(Layer::Text { id, entry })
            if id == "songs/en/love" && *entry == 1),
        "focus slice opens the text's page on the run's own slice row — \
         a tree-less page lists its practiced slices under the text row"
    );
}

#[test]
fn o_opens_no_page_and_changes_no_scope() {
    // Round 14's `o` only reorders: it opens no layer and the selected
    // row keeps the scope it stood on.
    let mut app = app();
    app.attempts
        .push(stored_attempt("books/en/one", 5_000, 40.0, Vec::new()));
    app.screen = Screen::Stats;
    press(&mut app, KeyCode::Char('o'));
    assert!(app.nav.is_empty(), "o opens no page");
    assert_eq!(scope_of(&app), "en", "and changes no scope");
}

#[test]
fn o_cycles_the_row_order_and_the_selection_travels_with_it() {
    // Owner, 2026-12-19 (round 14): "All the elements in the left bar
    // should be by default ordered by number of runs. There should be
    // a 'o' hotkey that cycles the order, 'shift + o' cycles the
    // opposite way."
    let mut app = app();
    app.attempts.extend([
        stored_attempt("letters/en/a", 1_000, 40.0, Vec::new()),
        stored_attempt("letters/en/a", 2_000, 40.0, Vec::new()),
        stored_attempt("letters/en/a", 3_000, 40.0, Vec::new()),
        stored_attempt("songs/en/b", 4_000, 40.0, Vec::new()),
        stored_attempt("songs/en/b", 5_000, 40.0, Vec::new()),
        stored_attempt("books/en/c", 6_000, 40.0, Vec::new()),
    ]);
    app.screen = Screen::Stats;
    press(&mut app, KeyCode::Char('l')); // the by-type tab: kind rows
    assert_eq!(app.sort, Order::Runs, "runs is the default");
    assert_eq!(scope_of(&app), "letters", "three runs lead");
    press(&mut app, KeyCode::Char('o'));
    assert_eq!(app.sort, Order::Name);
    assert_eq!(
        scope_of(&app),
        "letters",
        "the held row is still the selected one"
    );
    assert_eq!(app.selector_selected(), 1, "books ▸ letters ▸ songs");
    press(&mut app, KeyCode::Char('o'));
    assert_eq!(app.sort, Order::Recent);
    assert_eq!(
        app.selector_selected(),
        2,
        "books 6s ▸ songs 5s ▸ letters 3s"
    );
    press(&mut app, KeyCode::Char('O'));
    assert_eq!(app.sort, Order::Name, "shift+O walks back");
    assert_eq!(app.selector_selected(), 1);
    press(&mut app, KeyCode::Char('O'));
    assert_eq!(app.sort, Order::Runs);
    assert_eq!(
        app.selector_selected(),
        0,
        "and the busiest row leads again"
    );
    // The order lives on the app, not the tab: the lang tab's rows and
    // a text page's slices follow the same cycle.
    press(&mut app, KeyCode::Char('h'));
    assert_eq!(app.sort, Order::Runs, "switching tabs keeps the order");
}

#[test]
fn slice_rows_follow_the_same_order() {
    // Round 14: "All the elements in the left bar" — a page's slice
    // rows are left-bar rows too, and they cycle with the same `o`.
    let mut app = app();
    let mut short = stored_attempt("books/en/one", 1_000, 40.0, Vec::new());
    short.start = 5;
    short.len = 3;
    let mut again = short.clone();
    again.finished_at = 2_000;
    let mut whole = stored_attempt("books/en/one", 1_500, 40.0, Vec::new());
    whole.start = 0;
    whole.len = 11;
    app.attempts.extend([short, again, whole]);
    app.screen = Screen::Stats;
    app.nav.push(Layer::Text {
        id: "books/en/one".to_owned(),
        entry: 0,
    });
    let slices = |app: &App| {
        app.selector_rows()[1..]
            .iter()
            .map(|(row, _)| match row {
                SelectorRow::Slice(s, l) => format!("{s}-{l}"),
                other => unreachable!("only slices below the text: {other:?}"),
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(slices(&app), ["5-3", "0-11"], "two runs beat one");
    press(&mut app, KeyCode::Char('o'));
    assert_eq!(slices(&app), ["0-11", "5-3"], "by name reads numerically");
    press(&mut app, KeyCode::Char('o'));
    assert_eq!(slices(&app), ["5-3", "0-11"], "5-3 owns the newest run");
    // The text row itself leads whatever the order — it is the page.
    assert!(matches!(
        app.selector_rows().first().map(|(row, _)| row),
        Some(SelectorRow::Text(_))
    ));
}

#[test]
fn the_alt_enter_menu_opens_sidebar_rows() {
    // Owner, 2026-12-19: "Alt + enter should open the interaction menu
    // for the currently selected element in the left bar".
    let mut app = app();
    app.attempts
        .push(stored_attempt("songs/en/love", 100, 40.0, Vec::new()));
    app.attempts
        .push(stored_attempt("books/en/alice", 101, 30.0, Vec::new()));
    app.screen = Screen::Stats;
    press(&mut app, KeyCode::Char('l'));
    press_alt(&mut app, KeyCode::Down);
    press_alt(&mut app, KeyCode::Enter);
    assert!(
        matches!(
            app.top_layer(),
            Some(Layer::Menu { target: MenuTarget::Selector(SelectorRow::Kind(k)), item: 0 })
                if k == "songs"
        ),
        "alt+enter floats a menu over the highlighted kind"
    );
    press(&mut app, KeyCode::Esc);
    assert!(app.nav.is_empty(), "esc retires the menu");
    press_alt(&mut app, KeyCode::Right);
    assert_eq!(
        app.type_level(),
        1,
        "the menu's subject descends like `alt+→`"
    );
    press_alt(&mut app, KeyCode::Right);
    assert_eq!(app.type_level(), 2);
    assert_eq!(scope_of(&app), "love", "the pair's texts lead");
    press_alt(&mut app, KeyCode::Enter);
    assert!(
        matches!(
            app.top_layer(),
            Some(Layer::Menu { target: MenuTarget::Selector(SelectorRow::Text(id)), .. })
                if id == "songs/en/love"
        ),
        "a text row's menu offers Open first"
    );
    press(&mut app, KeyCode::Enter);
    assert!(
        matches!(
            app.top_layer(),
            Some(Layer::Text { id, entry: 0 }) if id == "songs/en/love"
        ),
        "item 0 is Open: the text's page"
    );
    press(&mut app, KeyCode::Esc);
    assert!(
        app.nav.is_empty(),
        "esc pops the page back to the lists — the menu retired itself"
    );
}

#[test]
fn the_slice_scope_keeps_the_runs_that_overlap_it() {
    let mut app = app();
    let mut within = stored_attempt("books/en/one", 1_000, 40.0, Vec::new());
    within.start = 10; // 10..21 misses the focused 25..29
    let mut crossing = stored_attempt("books/en/one", 2_000, 40.0, Vec::new());
    crossing.start = 20;
    crossing.len = 20; // 20..40 crosses it
    let mut inside = stored_attempt("books/en/one", 3_000, 40.0, Vec::new());
    inside.start = 25;
    inside.len = 4; // 25..29 is the focused slice itself
    let mut other_text = stored_attempt("songs/en/love", 4_000, 40.0, Vec::new());
    other_text.start = 25;
    other_text.len = 4; // overlaps, but belongs to another text
    for attempt in [within, crossing, inside, other_text] {
        app.attempts.push(attempt);
    }
    app.screen = Screen::Stats;
    // The text page, its focus on the slice row `25-29`: the rows are the
    // text itself, then (10,11), (20,20) and (25,4) in start order.
    app.nav.push(Layer::Text {
        id: "books/en/one".to_owned(),
        entry: 3,
    });
    assert_eq!(
        scope_of(&app),
        "slice 25-29",
        "the focused row names the scope"
    );
    assert_eq!(
        app.stats_runs().len(),
        2,
        "the two overlapping runs of this text, nothing else"
    );
    // A focus past the end (the log shifted under the page) falls
    // back to the whole text.
    if let Some(Layer::Text { entry, .. }) = app.nav.last_mut() {
        *entry = 99;
    }
    assert_eq!(scope_of(&app), "one");
    assert_eq!(app.stats_runs().len(), 3, "all three runs of the text");
}

#[test]
fn the_text_page_lists_the_text_then_its_slices() {
    let mut app = app();
    let mut second_slice = stored_attempt("books/en/one", 2_000, 40.0, Vec::new());
    second_slice.start = 20;
    second_slice.len = 5; // 20..25, away from the first row
    app.attempts
        .push(stored_attempt("books/en/one", 1_000, 30.0, Vec::new()));
    app.attempts.push(second_slice);
    app.attempts
        .push(stored_attempt("books/en/one", 3_000, 40.0, Vec::new()));
    app.screen = Screen::Stats;
    app.nav.push(Layer::Text {
        id: "books/en/one".to_owned(),
        entry: 0,
    });
    let rows = app.selector_rows();
    let kinds: Vec<String> = rows
        .iter()
        .map(|(row, runs)| match row {
            SelectorRow::Text(_) => format!("text {runs}"),
            SelectorRow::Slice(s, l) => format!("slice {s}-{} {runs}", s + l),
            other => format!("{other:?}"),
        })
        .collect();
    assert_eq!(
        kinds,
        ["text 3", "slice 0-11 2", "slice 20-25 1"],
        "the text itself first, then its practiced slices"
    );
    // `Alt+↑/↓` moves the focus, the scope follows, nothing is pushed.
    press_alt(&mut app, KeyCode::Down);
    assert_eq!(app.nav.len(), 1, "switching entries is not drilling");
    assert_eq!(app.selector_selected(), 1);
    assert_eq!(scope_of(&app), "slice 0-11");
    assert_eq!(app.stats_selected, 0, "the new scope starts on its top run");
    assert_eq!(app.stats_runs().len(), 2);
    press_alt(&mut app, KeyCode::Down);
    assert_eq!(scope_of(&app), "slice 20-25");
    assert_eq!(app.stats_runs().len(), 1, "only the run that is that slice");
}

/// The fixture text under a chapter tree: `C1` wraps the two paragraph
/// nodes `P1` and `P2`.
pub(crate) const CHAPTER: &str = r#""slices":[{"name":"C1","start":0,"len":12,"slices":[
    {"name":"P1","start":0,"len":5},{"name":"P2","start":7,"len":5}]}]"#;

pub(crate) fn named_app(text: &str, tail: &str) -> App {
    App::with_rng(
        corpus_meta("one", text, tail),
        Filter::default(),
        RowSet::default(),
        TrialMode::Whole,
        Some("books/en/one"),
        SmallRng::seed_from_u64(3),
    )
    .expect("fixture")
}

#[test]
fn a_named_page_lists_the_tree_with_overlap_counts() {
    let mut app = named_app("aa bb\n\ncc dd", CHAPTER);
    let mut on_p1 = stored_attempt("books/en/one", 1_000, 30.0, Vec::new());
    on_p1.start = 0;
    on_p1.len = 5;
    let mut on_p2 = stored_attempt("books/en/one", 2_000, 40.0, Vec::new());
    on_p2.start = 7;
    on_p2.len = 5;
    let mut on_p2_again = stored_attempt("books/en/one", 3_000, 41.0, Vec::new());
    on_p2_again.start = 7;
    on_p2_again.len = 5;
    for attempt in [on_p1, on_p2, on_p2_again] {
        app.attempts.push(attempt);
    }
    app.screen = Screen::Stats;
    app.nav.push(Layer::Text {
        id: "books/en/one".to_owned(),
        entry: 0,
    });
    let labels: Vec<String> = app
        .selector_rows()
        .iter()
        .map(|(row, runs)| match row {
            SelectorRow::Text(_) => format!("text {runs}"),
            SelectorRow::Slice(s, l) => format!("{} {runs}", app.slice_label_at(*s, *l)),
            other => format!("{other:?}"),
        })
        .collect();
    assert_eq!(
        labels,
        ["text 3", "C1 3", "  P2 2", "  P1 1"],
        "every node of the tree, a run counted for each node it overlaps,\n         busiest first (the default order), children indented"
    );
    app.sort = Order::Name;
    let order: Vec<String> = app
        .selector_rows()
        .iter()
        .filter_map(|(row, _)| match row {
            SelectorRow::Slice(s, l) => Some(app.slice_label_at(*s, *l)),
            _ => None,
        })
        .collect();
    assert_eq!(
        order,
        ["C1", "  P1", "  P2"],
        "the name order reads the tree in document order"
    );
    if let Some(Layer::Text { entry, .. }) = app.nav.last_mut() {
        *entry = 1;
    }
    assert_eq!(
        app.location(),
        ["Statistics", "one", "C1"],
        "the named node replaces the raw range in the location"
    );
}

/// `named_app` on the `Head`/`Tail` tree over "hello world" with two
/// runs: a whole-text run (five hits in `Head`, three hits and a miss
/// in `Tail`) and a graze that typed `Tail` only. The page is open on
/// row 1 (`Head`). Shared with `ui::tests`.
pub(crate) fn head_tail_app() -> App {
    use typetrainer_stats::history::KeyRecord;
    let mut app = named_app(
        "hello world",
        r#""slices":[{"name":"Head","start":0,"len":5},
                   {"name":"Tail","start":6,"len":5}]"#,
    );
    // The stored whole-run values (40 wpm, 40 % acc) say something else,
    // so any agreement between them and the shown partials is a lie.
    let mut full = stored_attempt(
        "books/en/one",
        1_000,
        40.0,
        vec![
            KeyRecord::correct(0.0, 0),
            KeyRecord::correct(0.5, 1),
            KeyRecord::correct(1.0, 2),
            KeyRecord::correct(1.5, 3),
            KeyRecord::correct(2.0, 4),
            KeyRecord::correct(2.5, 6),
            KeyRecord::correct(3.0, 7),
            KeyRecord::wrong(3.5, 8, 'x'),
            KeyRecord::correct(4.0, 9),
        ],
    );
    full.acc = 0.4;
    full.dur_s = 20.0;
    // A graze: a run over the lead-in that never typed inside `Head`.
    let mut graze = stored_attempt(
        "books/en/one",
        2_000,
        10.0,
        vec![KeyRecord::correct(0.0, 5), KeyRecord::correct(1.0, 10)],
    );
    graze.len = 6;
    app.attempts.push(full);
    app.attempts.push(graze);
    app.screen = Screen::Stats;
    app.nav.push(Layer::Text {
        id: "books/en/one".to_owned(),
        entry: 1,
    });
    app
}

#[test]
fn a_named_slice_scope_measures_only_the_in_slice_part() {
    let mut app = head_tail_app();
    assert_eq!(app.slice_scope(), Some((0, 5)), "row 1 is `Head`");
    assert_eq!(
        app.location(),
        ["Statistics", "one", "Head"],
        "the named scope, not a range"
    );
    assert_eq!(app.chart_scope(), "one: Head", "the chart caption too");
    assert_eq!(app.stats_runs().len(), 2, "both runs overlap Head");
    assert_eq!(
        app.run_metrics(&app.attempts[0]),
        Some((30.0, 1.0)),
        "five hits over 2 s, the out-of-slice keys ignored"
    );
    assert_eq!(
        app.run_metrics(&app.attempts[1]),
        None,
        "no in-slice keystroke: measurable by no one, rendered a dash"
    );
    assert_eq!(
        app.stats_ewpm(),
        Some(30.0),
        "the graze drops out of the average, the in-slice part stands"
    );
    if let Some(Layer::Text { entry, .. }) = app.nav.last_mut() {
        *entry = 2;
    }
    let (wpm, acc) = app
        .run_metrics(&app.attempts[0])
        .expect("`Tail` is measurable");
    assert!(
        (wpm - 24.0).abs() < 1e-9 && (acc - 0.75).abs() < 1e-12,
        "`Tail`: three hits over 1.5 s, got {wpm} wpm at {acc}"
    );
    assert_eq!(
        app.chart_dots(&app.stats_runs(), 0, 3_000).len(),
        1,
        "only the whole-text run overlaps `Tail` — the graze touched its edge"
    );
    if let Some(Layer::Text { entry, .. }) = app.nav.last_mut() {
        *entry = 0;
    }
    assert_eq!(app.slice_scope(), None, "the text row is no slice scope");
    assert_eq!(
        app.run_metrics(&app.attempts[0]),
        Some((40.0, 0.4)),
        "the stored whole-run values stand again"
    );
}

#[test]
fn the_slice_cell_names_what_the_tree_knows() {
    let mut plain = app();
    let mut app = named_app("aa bb\n\ncc dd", TWO_SLICES);
    let mut join = stored_attempt("books/en/one", 1_000, 40.0, Vec::new());
    join.len = 12; // 0..12 is the `P1 – P2` join
    let unknown = stored_attempt("books/en/one", 2_000, 40.0, Vec::new()); // 0..11 fits no node
    app.attempts.push(join.clone());
    app.attempts.push(unknown.clone());
    assert_eq!(app.slice_cell(&join), "P1 – P2");
    assert_eq!(
        app.slice_cell(&unknown),
        "0-11",
        "a hand-made range keeps its raw face"
    );
    let legacy = stored_attempt("books/en/one", 1_000, 40.0, Vec::new());
    plain.attempts.push(legacy.clone());
    assert_eq!(
        plain.slice_cell(&legacy),
        "0-11",
        "a tree-less text names nothing"
    );
}

#[test]
fn the_location_line_names_the_place_in_the_menu_tree() {
    let mut app = app();
    app.attempts
        .push(stored_attempt("books/en/one", 5_000, 40.0, Vec::new()));
    app.screen = Screen::Stats;
    assert_eq!(
        app.location(),
        ["Statistics", "English"],
        "the first row scopes the view at once"
    );
    app.stats_scope = StatsScope::AllRuns;
    assert_eq!(
        app.location(),
        ["Statistics", "All runs"],
        "one step out is the all runs entry (round 11)"
    );
    app.stats_scope = StatsScope::Row;
    // By type spells its step-down chain into the location (round 6),
    // the highlighted row naming the scope one level below it.
    press(&mut app, KeyCode::Char('l'));
    assert_eq!(
        app.location(),
        ["Statistics", "Books"],
        "the kind row names the scope"
    );
    app.stats_type.kind = Some("books".to_owned());
    assert_eq!(
        app.location(),
        ["Statistics", "Books", "English"],
        "one down, the kind's languages lead"
    );
    app.stats_type.lang = Some("en".to_owned());
    assert_eq!(
        app.location(),
        ["Statistics", "Books", "English", "one"],
        "two down, the pair's text row finishes it"
    );
    // Its page hangs under the chain, slice focus and all.
    app.nav.push(Layer::Text {
        id: "books/en/one".to_owned(),
        entry: 0,
    });
    assert_eq!(app.location(), ["Statistics", "Books", "English", "one"]);
    if let Some(Layer::Text { entry, .. }) = app.nav.last_mut() {
        *entry = 1;
    }
    assert_eq!(
        app.location(),
        ["Statistics", "Books", "English", "one", "Slice 0-11"],
        "the focused slice belongs to the location"
    );
    // The replay appends its own word; the menu leaves the place
    // where it is.
    press(&mut app, KeyCode::Esc);
    app.nav.clear();
    app.sidebar_tab = SidebarTab::Lang;
    app.stats_type = ChainNav::default();
    press(&mut app, KeyCode::Enter); // the run menu
    assert_eq!(app.location(), ["Statistics", "English"]);
    press(&mut app, KeyCode::Enter); // its first item: View Run Info
    assert_eq!(
        app.location(),
        ["Statistics", "English", "Run info"],
        "the replay appends its word"
    );
}

#[test]
fn the_run_menu_opens_the_run_info_and_go_to_text_crosses_to_texts() {
    // Round 10 gave the run menu "just options"; the 2026-12-21 review
    // set its six items: View Run Info · Race Against · Focus Text ·
    // Focus Slice · Go to Slice · Go to Text. Plan `texts-tab` aims
    // *Go to Text* at the Texts tab, leaving the stats stack — the menu
    // itself included — below the marker so `Esc` returns along the
    // jump.
    let mut app = app();
    app.attempts
        .push(stored_attempt("books/en/one", 5_000, 40.0, Vec::new()));
    app.screen = Screen::Stats;
    press(&mut app, KeyCode::Enter);
    assert!(matches!(
        app.top_layer(),
        Some(Layer::Menu {
            target: MenuTarget::Run { .. },
            item: 0
        })
    ));
    // Item 0: View Run Info, pushed above the menu it came from.
    press(&mut app, KeyCode::Enter);
    assert!(
        matches!(app.top_layer(), Some(Layer::Replay(_))),
        "the menu's first item opens the run"
    );
    assert_eq!(
        app.location().last().map(String::as_str),
        Some("Run info"),
        "the navbar's place line names the replay"
    );
    press(&mut app, KeyCode::Esc);
    assert!(
        matches!(app.top_layer(), Some(Layer::Menu { .. })),
        "esc pops the replay back to its menu"
    );
    // Item 5: Go to Text. The page opens on the Texts tab above the
    // marker, the menu waits below it.
    for _ in 0..5 {
        press(&mut app, KeyCode::Down);
    }
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.screen, Screen::Texts, "the jump crosses tabs");
    assert_eq!(
        app.texts_page().map(|(id, _)| id.as_str()),
        Some("books/en/one"),
        "the run's text is open"
    );
    assert!(
        matches!(
            app.nav.as_slice(),
            [
                _,
                Layer::Link {
                    from: Screen::Stats
                },
                Layer::TextsPage { .. }
            ]
        ),
        "marker between the menu and the page: {:?}",
        app.nav
    );
    press(&mut app, KeyCode::Esc);
    assert_eq!(
        app.screen,
        Screen::Stats,
        "one esc closes page and marker together (owner's review)"
    );
    assert!(
        matches!(app.top_layer(), Some(Layer::Menu { .. })),
        "stats reappears at the menu the jump came from"
    );
    press(&mut app, KeyCode::Esc);
    assert!(app.nav.is_empty(), "and esc walks back to the lists");
}

#[test]
fn the_text_viewer_scrolls_and_pops_back_to_the_page() {
    // The reader scrolls with the keys and the wheel and pops back onto
    // the page it opened from. 2026-12-21: it opens through `Alt+→` on
    // the page's slice row — the `v` hotkey and the *View* menu items
    // retired with run info and the *Go to* jumps taking over.
    let mut app = app();
    app.attempts
        .push(stored_attempt("books/en/one", 5_000, 40.0, Vec::new()));
    app.screen = Screen::Stats;
    press_alt(&mut app, KeyCode::Right); // into `en`
    press_alt(&mut app, KeyCode::Right); // into `books`
    press_alt(&mut app, KeyCode::Right); // the text's page
    press_alt(&mut app, KeyCode::Down); // the practiced slice row
    press_alt(&mut app, KeyCode::Right); // Open — the reader
    let scroll = |app: &App| match app.top_layer() {
        Some(Layer::Viewer { scroll, .. }) => *scroll,
        other => panic!("the viewer should be on top, got {other:?}"),
    };
    assert_eq!(scroll(&app), 0);
    press(&mut app, KeyCode::PageDown);
    assert_eq!(scroll(&app), 10);
    press(&mut app, KeyCode::Down);
    app.on_scroll(false);
    app.on_scroll(false);
    assert_eq!(
        scroll(&app),
        17,
        "the wheel scrolls the viewer, three lines"
    );
    press(&mut app, KeyCode::Home);
    assert_eq!(scroll(&app), 0);
    press(&mut app, KeyCode::End);
    assert_eq!(
        scroll(&app),
        u16::MAX,
        "End means the bottom, render clamps"
    );
    press(&mut app, KeyCode::Up);
    let above = scroll(&app);
    assert!(
        above > 100,
        "a wheel-up from End stays past the last line, so the render stays pinned: {above}"
    );
    press(&mut app, KeyCode::Esc);
    assert!(
        matches!(app.top_layer(), Some(Layer::Text { .. })),
        "esc pops the reader back to the page it opened from — the menu retired itself"
    );
}

#[test]
fn the_seed_env_pin_parses_and_falls_back() {
    assert_eq!(dart_seed(Some("57".to_owned())), 57);
    assert_eq!(dart_seed(Some(" 57\n".to_owned())), 57);
    // A value that is not a number is no seed at all: the dart draws a
    // fresh random one, like an unset env — a broken pin must never
    // silently become a fixed number.
    let draws: std::collections::HashSet<u64> =
        (0..8).map(|_| dart_seed(Some("song".to_owned()))).collect();
    assert!(draws.len() > 1, "an unpinned dart repeats: {draws:?}");
}

#[test]
fn texts_explorer_walks_the_corpus_tree() {
    // Plan `texts-tab` M1: corpus ▸ Built in ▸ category ▸ language ▸
    // text, counted per level, `Esc` stepping back out of each.
    let mut app = app();
    app.screen = Screen::Texts;
    assert_eq!(
        app.texts_rows(),
        vec![(TextsRow::Source("built-in".to_owned()), 3)],
        "the explorer opens on the single corpus, counting its texts"
    );
    press_alt(&mut app, KeyCode::Down);
    assert_eq!(app.texts_selected(), 0, "one row cannot move");
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.texts_level(), 1);
    assert_eq!(
        app.texts_rows(),
        vec![(TextsRow::Category("books".to_owned()), 3)]
    );
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.texts_rows(), vec![(TextsRow::Lang("en".to_owned()), 3)]);
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        app.texts_rows(),
        vec![
            (TextsRow::Text("books/en/one".to_owned()), 2),
            (TextsRow::Text("books/en/three".to_owned()), 7),
            (TextsRow::Text("books/en/two".to_owned()), 4),
        ],
        "texts sort by title and count their words"
    );
    press_alt(&mut app, KeyCode::End);
    assert_eq!(app.texts_selected(), 2);
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        app.texts_page().map(|(id, _)| id.as_str()),
        Some("books/en/two"),
        "enter opens the highlighted text's page"
    );
    // Plain arrows scroll the preview; they never move the tree.
    press(&mut app, KeyCode::Down);
    assert!(
        matches!(app.nav.last(), Some(Layer::TextsPage { scroll: 1, .. })),
        "the preview takes the plain arrows"
    );
    press_alt(&mut app, KeyCode::Down);
    assert!(
        matches!(app.nav.last(), Some(Layer::TextsPage { entry: 0, .. })),
        "a tree-less page lists only the text itself, so alt stops at row 0"
    );
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        app.nav.len(),
        1,
        "enter on the page's own rows never stacks a second page"
    );
    press(&mut app, KeyCode::Esc);
    assert!(app.texts_page().is_none(), "esc closes the page");
    assert_eq!(app.texts_selected(), 2, "the explorer remembers its row");
    for level in [2, 1, 0] {
        press(&mut app, KeyCode::Esc);
        assert_eq!(app.texts_level(), level, "esc steps one directory out");
    }
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.screen, Screen::Practice, "at home, esc leaves the tab");
}

#[test]
fn the_shared_stack_survives_tabbing_between_the_pair() {
    // Plan `texts-tab`: Stats and Texts share the escape stack, so the
    // tab bar between them keeps it — crossing any other boundary
    // still leaves it behind.
    let mut app = app();
    app.screen = Screen::Texts;
    for _ in 0..4 {
        press(&mut app, KeyCode::Enter); // Built in ▸ books ▸ en ▸ one
    }
    assert!(app.texts_page().is_some());
    press(&mut app, KeyCode::Tab);
    assert_eq!(app.screen, Screen::Stats);
    assert!(
        !app.nav.is_empty(),
        "tabbing to stats keeps the shared stack"
    );
    press(&mut app, KeyCode::BackTab);
    assert_eq!(app.screen, Screen::Texts);
    assert!(app.texts_page().is_some(), "the page waits where it was");
    press(&mut app, KeyCode::Tab); // texts -> stats
    press(&mut app, KeyCode::Tab); // stats -> help: leaves the pair
    assert!(
        app.nav.is_empty(),
        "crossing out of the Stats/Texts pair clears the stack"
    );
}

#[test]
fn texts_page_lists_the_tree_and_enter_scrolls_to_the_slice() {
    // M2 (plan `texts-tab`): the page lists the whole named tree, and
    // Enter on a slice row scrolls its first line to the top of the
    // preview — at the renderer's own wrap, once a frame has set the
    // viewport.
    let corpus = corpus_meta("t", "aa bb\n\ncc dd", TWO_SLICES);
    let mut app = App::with_rng(
        corpus,
        Filter::default(),
        RowSet::default(),
        TrialMode::Whole,
        Some("books/en/t"),
        SmallRng::seed_from_u64(1),
    )
    .expect("fixture");
    app.screen = Screen::Texts;
    for _ in 0..3 {
        press(&mut app, KeyCode::Enter); // Built in ▸ books ▸ en
    }
    assert_eq!(
        app.texts_rows(),
        vec![(TextsRow::Text("books/en/t".to_owned()), 4)]
    );
    press(&mut app, KeyCode::Enter); // open the text
    assert_eq!(
        app.texts_rows(),
        vec![
            (TextsRow::Text("books/en/t".to_owned()), 4),
            (TextsRow::Slice(0, 5), 2),
            (TextsRow::Slice(7, 5), 2),
        ],
        "row 0 is the text, then both nodes, each counted by its own words"
    );
    // No frame yet: focus cannot know the wrap and leaves the scroll.
    press_alt(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Enter);
    assert!(
        matches!(
            app.nav.last(),
            Some(Layer::TextsPage {
                entry: 1,
                scroll: 0,
                ..
            })
        ),
        "without a drawn frame the scroll simply stays put"
    );
    // A 100x24 frame: the preview wraps "aa bb / (blank) / cc dd" at
    // its width, so P2 (char 7) begins on rendered line 2.
    app.viewport = ratatui::layout::Rect::new(0, 0, 100, 24);
    press_alt(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Enter);
    assert!(
        matches!(
            app.nav.last(),
            Some(Layer::TextsPage {
                entry: 2,
                scroll: 2,
                ..
            })
        ),
        "enter scrolls P2's first line to the top: {:?}",
        app.nav.last()
    );
}

#[test]
fn a_selected_text_previews_before_it_is_opened() {
    // Owner's review (plan `texts-tab`): "The text preview should
    // appear when a text is selected, it doesn't have to be entered."
    let corpus = corpus_meta("t", "aa bb\n\ncc dd", TWO_SLICES);
    let mut app = App::with_rng(
        corpus,
        Filter::default(),
        RowSet::default(),
        TrialMode::Whole,
        Some("books/en/t"),
        SmallRng::seed_from_u64(5),
    )
    .expect("fixture");
    app.screen = Screen::Texts;
    app.viewport = ratatui::layout::Rect::new(0, 0, 100, 24);
    assert!(
        app.texts_preview().is_none(),
        "the source row has nothing to preview"
    );
    for _ in 0..3 {
        press(&mut app, KeyCode::Enter); // Built in ▸ books ▸ en
    }
    assert_eq!(
        app.texts_preview(),
        Some(("books/en/t".to_owned(), 0, 0, SliceMap::Off)),
        "the cursor resting on the text previews it plain, from the top"
    );
    // The peek is readable: plain arrows scroll it.
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Down);
    assert_eq!(
        app.texts_preview().map(|(_, _, scroll, _)| scroll),
        Some(2),
        "the explorer preview keeps its hand-made scroll"
    );
    // The slice map works over the selection too (review round 2):
    // `v` cycles the peek as it cycles a page (plan `improved-ui` M1).
    press(&mut app, KeyCode::Char('v'));
    assert_eq!(
        app.texts_preview(),
        Some(("books/en/t".to_owned(), 0, 1, SliceMap::Markings)),
        "the selected text maps its slices without entering (the map's \
         marker row sits over the text, so char 0 rides at line 1)"
    );
    press(&mut app, KeyCode::Char('v'));
    press(&mut app, KeyCode::Char('v'));
    press(&mut app, KeyCode::Char('v'));
    assert_eq!(
        app.texts_preview().map(|(_, _, _, map)| map),
        Some(SliceMap::Off),
        "the cycle walks marks -> colours -> both -> off"
    );
    press(&mut app, KeyCode::Char('v'));
    // Entering opens the page, which starts its own scroll at the top;
    // the tab's map is already the one chosen while peeking. Escaping
    // back lands on the text again, so the peek comes back.
    press(&mut app, KeyCode::Enter);
    assert!(
        matches!(
            app.nav.last(),
            Some(Layer::TextsPage {
                entry: 0,
                scroll: 0,
                ..
            })
        ),
        "the page opens on its own row, in the tab's map: {:?}",
        app.nav.last()
    );
    press(&mut app, KeyCode::Esc);
    assert_eq!(
        app.texts_preview().map(|(id, _, _, map)| (id, map)),
        Some(("books/en/t".to_owned(), SliceMap::Markings)),
        "the selection still previews with its map after closing the page"
    );
    // One level up the cursor rests on a directory: no preview.
    press_alt(&mut app, KeyCode::Left);
    assert!(
        app.texts_preview().is_none(),
        "a directory row previews nothing"
    );
}

#[test]
fn the_slice_map_rides_across_entries() {
    // Owner (plan `texts-tab` review round 3): the map is a viewing
    // mode, not entry state — switching entries, pages and crosslinks
    // keeps whatever `v` last left it at (plan `improved-ui` M1 made
    // that mode the app's own).
    let corpus = corpus_meta("t", "aa bb\n\ncc dd", TWO_SLICES);
    let mut app = App::with_rng(
        corpus,
        Filter::default(),
        RowSet::default(),
        TrialMode::Whole,
        Some("books/en/t"),
        SmallRng::seed_from_u64(9),
    )
    .expect("fixture");
    app.attempts
        .push(stored_attempt("books/en/t", 5_000, 40.0, Vec::new()));
    app.screen = Screen::Stats;
    press(&mut app, KeyCode::Char('t'));
    assert_eq!(
        app.texts_preview().map(|(_, _, _, map)| map),
        Some(SliceMap::Off),
        "a fresh instance reads plain"
    );
    press(&mut app, KeyCode::Char('v'));
    press(&mut app, KeyCode::Char('v'));
    assert_eq!(
        app.texts_preview().map(|(_, _, _, map)| map),
        Some(SliceMap::Colours),
        "the page's v sets the app's mode"
    );
    press(&mut app, KeyCode::Esc); // one press, back on stats
    assert_eq!(app.screen, Screen::Stats);
    press(&mut app, KeyCode::Char('t')); // a new entry — same mode
    assert!(
        matches!(app.nav.last(), Some(Layer::TextsPage { .. })),
        "the crosslink opened its page: {:?}",
        app.nav
    );
    assert_eq!(
        app.texts_preview().map(|(_, _, _, map)| map),
        Some(SliceMap::Colours),
        "the crosslink opens in the mode kept from the last entry"
    );
}

#[test]
fn a_mapless_text_keeps_the_peek_plain() {
    // Review round 2's boundary: `v` maps *slices* — a text without a
    // tree has none, so the cycle does nothing to its peek.
    let mut app = app();
    app.screen = Screen::Texts;
    app.viewport = ratatui::layout::Rect::new(0, 0, 100, 24);
    for _ in 0..3 {
        press(&mut app, KeyCode::Enter); // Built in ▸ Books ▸ English
    }
    assert!(
        app.texts_preview().is_some(),
        "the fixture's text is selected: {:?}",
        app.texts_rows()
    );
    for _ in 0..3 {
        press(&mut app, KeyCode::Char('v'));
    }
    assert_eq!(
        app.texts_preview().map(|(_, _, _, map)| map),
        Some(SliceMap::Off),
        "a tree-less text has no map to cycle"
    );
}

#[test]
fn the_preview_autoscrolls_to_the_slice_the_cursor_lands_on() {
    // Owner's review (plan `texts-tab`): walking the slice rows keeps
    // the selected slice in focus — the reading pane follows the
    // highlight without `Enter`.
    let corpus = corpus_meta("t", "aa bb\n\ncc dd", TWO_SLICES);
    let mut app = App::with_rng(
        corpus,
        Filter::default(),
        RowSet::default(),
        TrialMode::Whole,
        Some("books/en/t"),
        SmallRng::seed_from_u64(6),
    )
    .expect("fixture");
    app.screen = Screen::Texts;
    app.viewport = ratatui::layout::Rect::new(0, 0, 100, 24);
    for _ in 0..3 {
        press(&mut app, KeyCode::Enter); // Built in ▸ books ▸ en
    }
    press(&mut app, KeyCode::Enter); // open the text
    press_alt(&mut app, KeyCode::Down); // P1 — char 0, still the top
    assert!(
        matches!(
            app.nav.last(),
            Some(Layer::TextsPage {
                entry: 1,
                scroll: 0,
                ..
            })
        ),
        "P1's first line already heads the pane: {:?}",
        app.nav.last()
    );
    press_alt(&mut app, KeyCode::Down); // P2 — char 7, line 2 of the wrap
    assert!(
        matches!(
            app.nav.last(),
            Some(Layer::TextsPage {
                entry: 2,
                scroll: 2,
                ..
            })
        ),
        "P2 is scrolled into focus by the move alone: {:?}",
        app.nav.last()
    );
    press_alt(&mut app, KeyCode::Up); // back to P1
    assert!(
        matches!(
            app.nav.last(),
            Some(Layer::TextsPage {
                entry: 1,
                scroll: 0,
                ..
            })
        ),
        "P1 is back in focus: {:?}",
        app.nav.last()
    );
    press_alt(&mut app, KeyCode::Up); // and to the text's own row
    assert!(
        matches!(
            app.nav.last(),
            Some(Layer::TextsPage {
                entry: 0,
                scroll: 0,
                ..
            })
        ),
        "the text row previews the text from its top: {:?}",
        app.nav.last()
    );
}

#[test]
fn alt_left_steps_onto_the_placed_level_and_esc_leads_home() {
    // The stepwise walk survives the one-press escape (plan
    // `texts-tab` review): `Alt+←` still leaves the page on the
    // explorer it placed, and from there the marker is the way out.
    let mut app = app();
    app.attempts
        .push(stored_attempt("books/en/one", 5_000, 40.0, Vec::new()));
    app.screen = Screen::Stats;
    press(&mut app, KeyCode::Char('t')); // Go to Text
    assert!(matches!(app.nav.last(), Some(Layer::TextsPage { .. })));
    press_alt(&mut app, KeyCode::Left);
    assert_eq!(app.screen, Screen::Texts, "alt+← stays one step");
    assert!(
        matches!(app.nav.last(), Some(Layer::Link { .. })),
        "the page closed onto the placed level: {:?}",
        app.nav
    );
    press(&mut app, KeyCode::Esc);
    assert_eq!(
        app.screen,
        Screen::Stats,
        "the marker under the cursor is the way back"
    );
    assert!(app.nav.is_empty(), "stats reopens at its lists");
}

#[test]
fn a_crosslink_lands_where_the_slice_lives_and_never_stacks() {
    // M3 (plan `texts-tab`): *Go to Slice* over a named tree lands on
    // the node's own row with its line scrolled up; the crosslink
    // escapes as one unit; a second *Go to* replaces the pair instead
    // of stacking a second marker.
    let corpus = corpus_meta("t", "aa bb\n\ncc dd", TWO_SLICES);
    let mut app = App::with_rng(
        corpus,
        Filter::default(),
        RowSet::default(),
        TrialMode::Whole,
        Some("books/en/t"),
        SmallRng::seed_from_u64(3),
    )
    .expect("fixture");
    app.attempts
        .push(stored_attempt("books/en/t", 5_000, 40.0, Vec::new()));
    app.screen = Screen::Stats;
    app.viewport = ratatui::layout::Rect::new(0, 0, 100, 24);
    // Retarget the run onto node P2 (chars 7..12) so *Go to slice* has
    // a node to land on.
    if let Some(last) = app.attempts.last_mut() {
        last.start = 7;
        last.len = 5;
    }
    // 2026-12-21 review: the run's `s` focuses the sidebar instead —
    // the crosslink walks the run menu to *Go to Slice*, its fourth
    // `↓`.
    press(&mut app, KeyCode::Enter); // the run menu
    for _ in 0..4 {
        press(&mut app, KeyCode::Down);
    }
    press(&mut app, KeyCode::Enter); // Go to Slice
    assert_eq!(app.screen, Screen::Texts);
    assert!(
        matches!(
            app.nav.last(),
            Some(Layer::TextsPage {
                entry: 2,
                scroll: 2,
                ..
            })
        ),
        "P2's row is focused and its first line scrolled up: {:?}",
        app.nav.last()
    );
    assert_eq!(
        app.location().last().map(String::as_str),
        Some("P2"),
        "the location names the slice"
    );
    // Tab into stats (the shared stack travels), and cross over again:
    // the old pair is replaced, never stacked behind the new one.
    press(&mut app, KeyCode::Tab);
    assert_eq!(app.screen, Screen::Stats, "tab keeps the pair on the stack");
    press(&mut app, KeyCode::Char('t'));
    assert_eq!(
        app.nav
            .iter()
            .filter(|layer| matches!(layer, Layer::Link { .. }))
            .count(),
        1,
        "one marker under the page: {:?}",
        app.nav
    );
    assert_eq!(
        app.nav.len(),
        3,
        "the replaced pair did not grow the stack: {:?}",
        app.nav
    );
    // One `Esc` closes the whole crosslink (owner's review): page and
    // marker go together, back on Stats at the menu the jump came from.
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.screen, Screen::Stats, "one esc leaves the crosslink");
    assert!(
        matches!(app.top_layer(), Some(Layer::Menu { .. })),
        "the run menu waited below the pair: {:?}",
        app.nav
    );
    press(&mut app, KeyCode::Esc);
    assert!(app.nav.is_empty(), "and esc walks back to the lists");
    // The explorer stayed where the crosslink placed it: the text's own
    // directory, its row highlighted.
    assert_eq!(app.texts_level(), 3);
    assert_eq!(app.texts_selected(), 0);
}

// ------------------------------------------------------------
// The Text sets page (plan `improved-config` M2).
// ------------------------------------------------------------

/// Park the app on the Config tab's Text sets page.
fn open_sets(app: &mut App) {
    press(app, KeyCode::Tab); // to config
    press_alt(app, KeyCode::Down); // Recommender -> Text sets
    assert_eq!(app.config_nav.top(), ConfigPage::TextSets);
}

/// Stand the tree cursor on the node with this path (the `↑/↓` stepping
/// itself rides on the list cursor's tests).
fn tree_at(app: &mut App, path: &str) {
    let at = app
        .set_tree()
        .iter()
        .position(|n| n.path == path)
        .expect("node in the tree");
    app.config_nav.tree_sel = at;
}

fn type_name(app: &mut App, name: &str) {
    for c in name.chars() {
        press(app, KeyCode::Char(c));
    }
}

#[test]
fn a_set_is_named_renamed_and_deleted_from_the_page() {
    let mut app = mixed_app();
    open_sets(&mut app);
    press(&mut app, KeyCode::Char('n'));
    assert!(app.config_nav.naming.is_some(), "n opens the name input");
    type_name(&mut app, "default");
    press(&mut app, KeyCode::Enter);
    assert!(
        app.config_nav.naming.is_some() && app.warning.is_some(),
        "the reserved name is refused and the input stays open"
    );
    press(&mut app, KeyCode::Esc);
    assert!(app.config_nav.naming.is_none(), "esc cancels the input");
    assert!(app.sets.sets.is_empty(), "and nothing was created");
    press(&mut app, KeyCode::Char('n'));
    type_name(&mut app, " winter "); // real names trim around the edges
    press(&mut app, KeyCode::Enter);
    assert!(app.config_nav.naming.is_none());
    assert_eq!(app.sets.sets.len(), 1, "a trimmed real name created a set");
    assert_eq!(app.sets.sets[0].name, "winter");
    assert_eq!(
        app.config_nav.set_sel, 1,
        "the cursor stands on the fresh set"
    );
    // `r` opens the input filled with the old name; clearing it and typing
    // a new one moves the set (and the active name would follow).
    press(&mut app, KeyCode::Char('r'));
    assert_eq!(app.config_nav.naming.as_ref().expect("open").buf, "winter");
    for _ in 0.."winter".len() {
        press(&mut app, KeyCode::Backspace);
    }
    type_name(&mut app, "spring");
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.sets.sets[0].name, "spring", "r renames");
    // `d` deletes the row the cursor stands on.
    press(&mut app, KeyCode::Char('d'));
    assert!(app.sets.sets.is_empty(), "d deletes");
    assert_eq!(
        app.config_nav.set_sel, 0,
        "the cursor falls back to default"
    );
}

#[test]
fn the_default_set_browses_but_refuses_every_edit() {
    let mut app = mixed_app();
    open_sets(&mut app);
    assert!(app.browsing_default());
    press(&mut app, KeyCode::Char('r'));
    assert!(
        app.config_nav.naming.is_none(),
        "no rename input on default"
    );
    assert!(app.warning.is_some(), "and it says why");
    press(&mut app, KeyCode::Char('d'));
    assert!(app.sets.sets.is_empty(), "default cannot be deleted");
    // Its tree opens fully lit — browsable, never editable.
    press(&mut app, KeyCode::Right);
    tree_at(&mut app, "songs");
    assert_eq!(app.set_tree()[app.config_nav.tree_sel].mark(), '▣');
    press(&mut app, KeyCode::Char(' '));
    assert!(
        app.sets.sets.is_empty(),
        "the tree reads, it does not change"
    );
    assert!(
        app.warning.is_some(),
        "and names the way to an editable set"
    );
}

#[test]
fn enter_folds_a_part_a_leaf_still_walks_back() {
    // Plan `improved-config` M5: `enter` on a part shuts its rows away
    // and opens them again; the cursor can never sit on a hidden row,
    // and a text leaf keeps the old `enter` — back to the list.
    let mut app = mixed_app();
    open_sets(&mut app);
    press(&mut app, KeyCode::Right); // onto the tree
    let full = app.set_tree().len();
    tree_at(&mut app, "songs");
    press(&mut app, KeyCode::Enter);
    let folded = app.set_tree();
    assert!(folded.len() < full, "folding hid the part's rows");
    assert!(
        folded.iter().all(|n| !n.path.starts_with("songs/")),
        "nothing under `songs` survives the fold"
    );
    assert!(
        folded.iter().any(|n| n.path == "songs"),
        "the folded part itself stays on the tree"
    );
    tree_at(&mut app, "songs");
    press(&mut app, KeyCode::Enter); // opens again
    assert_eq!(app.set_tree().len(), full, "unfold restored the rows");
    // A text leaf answers `enter` the way it always did.
    tree_at(&mut app, "books/en/one");
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.config_nav.col, SetCol::List);
}

#[test]
fn space_selects_whole_parts_and_a_cut_spares_the_siblings() {
    let mut app = mixed_app();
    open_sets(&mut app);
    press(&mut app, KeyCode::Char('n'));
    type_name(&mut app, "mix");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Right);
    tree_at(&mut app, "songs");
    press(&mut app, KeyCode::Char(' '));
    let set = app.sets.find("mix").expect("just created");
    assert!(
        set.contains("songs/en/four") && set.contains("songs/de/funf"),
        "space took the whole part in"
    );
    assert!(!set.contains("books/en/one"));
    // A cut inside the stored part spares the branches beside the cut.
    tree_at(&mut app, "songs/en");
    press(&mut app, KeyCode::Char(' '));
    let set = app.sets.find("mix").expect("still there");
    assert!(!set.contains("songs/en/four"), "the cut part went");
    assert!(set.contains("songs/de/funf"), "its sibling stayed in");
    // The tree reads the result as tri-state marks.
    let tree = app.set_tree();
    let at = |p: &str| tree.iter().find(|n| n.path == p).expect("node");
    assert_eq!(at("songs").mark(), '▤', "some of songs is left");
    assert_eq!(at("songs/de").mark(), '▣');
    assert_eq!(at("songs/en").mark(), '░');
    assert_eq!(at("books").mark(), '░');
    // space on the cut part puts it back — whole part in, whole part out.
    tree_at(&mut app, "songs/en");
    press(&mut app, KeyCode::Char(' '));
    let tree = app.set_tree();
    assert_eq!(
        tree.iter()
            .find(|n| n.path == "songs")
            .expect("node")
            .mark(),
        '▣',
        "space put the whole part back in"
    );
}

#[test]
fn activating_a_set_gates_the_pool_and_an_empty_one_is_refused() {
    let mut app = mixed_app();
    open_sets(&mut app);
    press(&mut app, KeyCode::Char('n'));
    type_name(&mut app, "narrow");
    press(&mut app, KeyCode::Enter);
    // The cursor stands on the fresh, empty set: it has nothing to
    // gate, so `a` refuses with a warning (plan `improved-config`).
    press(&mut app, KeyCode::Char('a'));
    assert!(app.sets.is_default(), "an empty set cannot gate");
    assert!(
        app.warning
            .as_deref()
            .expect("a refusal says why")
            .contains("no parts"),
        "the warning says the set is empty"
    );
    // Put a text in and the gate goes up.
    press(&mut app, KeyCode::Right);
    tree_at(&mut app, "songs/de");
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('p')); // back to the list
    press(&mut app, KeyCode::Char('a'));
    assert_eq!(
        app.sets.active, "narrow",
        "a set with an offered text may gate"
    );
    // Deleting the active set releases the pool again.
    press(&mut app, KeyCode::Char('d'));
    assert!(app.sets.is_default(), "deleting the gate releases it");
}

#[test]
fn t_lands_the_texts_tab_on_the_node_and_one_esc_walks_back() {
    let mut app = mixed_app();
    open_sets(&mut app);
    press(&mut app, KeyCode::Right); // the default tree is browsable at once
    tree_at(&mut app, "songs/en");
    press(&mut app, KeyCode::Char('t'));
    assert_eq!(app.screen, Screen::Texts, "the jump crosses over");
    assert_eq!(app.explore.category.as_deref(), Some("songs"));
    assert_eq!(app.explore.lang.as_deref(), Some("en"));
    assert!(
        matches!(
            app.nav.last(),
            Some(Layer::Link {
                from: Screen::Config
            })
        ),
        "the jump rides a crosslink marker: {:?}",
        app.nav
    );
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.screen, Screen::Config, "one esc walks it back");
    assert_eq!(
        app.config_nav.top(),
        ConfigPage::TextSets,
        "onto the page it left"
    );
    // A text leaf opens its page instead of standing the explorer — and
    // one esc closes page and marker together, the texts-tab rule.
    tree_at(&mut app, "books/en/one");
    press(&mut app, KeyCode::Char('t'));
    assert_eq!(app.screen, Screen::Texts);
    assert!(matches!(app.nav.last(), Some(Layer::TextsPage { .. })));
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.screen, Screen::Config);
}

#[test]
fn the_page_edits_the_store_the_settings_file_carries() {
    let mut app = mixed_app();
    assert!(
        app.settings().sets.is_empty(),
        "a fresh app has nothing to save"
    );
    open_sets(&mut app);
    press(&mut app, KeyCode::Char('n'));
    type_name(&mut app, "winter");
    press(&mut app, KeyCode::Enter);
    let saved = app.settings();
    assert_eq!(saved.sets.sets.len(), 1);
    let text = saved.to_json().expect("json");
    let back = Settings::from_json(&text).expect("round trip");
    assert_eq!(back.sets, app.sets, "the store rides the settings file");
}

#[test]
fn the_esc_menu_holds_the_run_and_types_on() {
    // `Esc` over a run opens the quick menu (plan `improved-config` M3):
    // it floats over typing, sleeps the keyboard, and closes onto it.
    let mut app = app();
    type_str(&mut app, "he");
    assert_eq!(app.session.pos(), 2);
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.screen, Screen::Practice, "the menu floats over the run");
    assert_eq!(app.overlay, Overlay::Quick);
    assert!(app.session.is_paused(), "the menu pauses like any detour");
    press(&mut app, KeyCode::Char('x'));
    assert_eq!(app.session.pos(), 2, "typing sleeps behind the menu");
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.overlay, Overlay::None, "esc types on");
    assert!(
        app.session.is_paused(),
        "the clock waits for the first keystroke"
    );
    press(&mut app, KeyCode::Char('l'));
    assert!(!app.session.is_paused(), "and the first keystroke runs it");
    assert_eq!(app.session.pos(), 3, "that keystroke is a keystroke");
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.overlay, Overlay::None, "enter types on too");
}

#[test]
fn the_menu_run_keys_act_and_keep_it_open() {
    let mut app = app();
    type_str(&mut app, "he");
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('r'));
    assert_eq!(app.session.pos(), 0, "r restarts the run");
    assert_eq!(app.overlay, Overlay::Quick, "r keeps the menu open");
    press(&mut app, KeyCode::Char('m'));
    assert!(
        matches!(app.mode, TrialMode::TimeTrial { .. }),
        "m cycles the mode"
    );
    assert_eq!(app.overlay, Overlay::Quick);
    app.filter.include = vec!["books/en/two".to_owned()];
    press(&mut app, KeyCode::Char('n'));
    assert_eq!(
        app.overlay,
        Overlay::Quick,
        "the menu stays put naming the new text"
    );
    assert_eq!(
        app.trial.text_id, "books/en/two",
        "n picked it through the menu"
    );
    press(&mut app, KeyCode::Char('p'));
    assert_eq!(
        app.trial.text_id, "books/en/one",
        "p walks back through history"
    );
    assert_eq!(app.overlay, Overlay::Quick);
}

#[test]
fn a_tab_switch_or_the_recommender_closes_the_menu() {
    let mut one = app();
    press(&mut one, KeyCode::Esc);
    assert_eq!(one.overlay, Overlay::Quick);
    press(&mut one, KeyCode::Tab);
    assert_eq!(one.screen, Screen::Config);
    assert_eq!(
        one.overlay,
        Overlay::None,
        "the menu belongs to the run it left"
    );
    let mut two = app();
    press(&mut two, KeyCode::Esc);
    press(&mut two, KeyCode::Char('f'));
    assert_eq!(
        two.screen,
        Screen::Config,
        "f still reaches the Recommender"
    );
    assert_eq!(two.overlay, Overlay::None);
}

#[test]
fn the_gate_mirrors_the_store_into_the_filter() {
    // Every change that moves the gate moves the filter's copy with it,
    // so every pool enumeration obeys (plan `improved-config` M3).
    let mut app = mixed_app();
    assert!(app.filter.set_nodes.is_empty(), "default gates nothing");
    open_sets(&mut app);
    press(&mut app, KeyCode::Char('n'));
    type_name(&mut app, "narrow");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Right);
    tree_at(&mut app, "songs/de");
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('p')); // back to the list
    press(&mut app, KeyCode::Char('a'));
    assert_eq!(app.sets.active, "narrow");
    assert_eq!(
        app.filter.set_nodes,
        ["songs/de"],
        "activation mirrors the gate"
    );
    press(&mut app, KeyCode::Right);
    tree_at(&mut app, "songs/en");
    press(&mut app, KeyCode::Char(' '));
    assert_eq!(
        app.filter.set_nodes,
        ["songs/de", "songs/en"],
        "a tree edit moves the live gate"
    );
    tree_at(&mut app, "songs/de");
    press(&mut app, KeyCode::Char(' '));
    assert_eq!(
        app.filter.set_nodes,
        ["songs/en"],
        "and so does cutting one back"
    );
    tree_at(&mut app, "songs/en");
    press(&mut app, KeyCode::Char(' '));
    assert_eq!(
        app.filter.set_nodes,
        ["songs/en"],
        "the gate cannot empty itself"
    );
    assert!(
        app.warning
            .as_deref()
            .is_some_and(|w| w.contains("release")),
        "the refusal says how to empty it: {:?}",
        app.warning
    );
    press(&mut app, KeyCode::Char('p'));
    press(&mut app, KeyCode::Up); // onto `default`
    press(&mut app, KeyCode::Char('a'));
    assert!(app.sets.is_default(), "a on default releases");
    assert!(app.filter.set_nodes.is_empty(), "the release mirrors too");
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Char('a'));
    assert_eq!(
        app.filter.set_nodes,
        ["songs/en"],
        "re-activation gates again"
    );
    press(&mut app, KeyCode::Char('d'));
    assert!(app.sets.is_default());
    assert!(
        app.filter.set_nodes.is_empty(),
        "deletion releases the mirror"
    );
}

#[test]
fn the_strip_stacks_what_each_tab_holds() {
    // Plan `improved-config` M4: the strip lists the steps each tab
    // still has under it, bottom of the stack first.
    //
    // Config: the pages pushed over the home, oldest first.
    let mut cfg = mixed_app();
    press(&mut cfg, KeyCode::Tab); // to config — the home page
    assert!(
        cfg.escape_strip().is_empty(),
        "the home page has nothing to peel"
    );
    cfg.config_nav.open(ConfigPage::TextSets);
    assert_eq!(cfg.escape_strip(), ["Text sets"]);
    // Practice: the quick menu is the one step out of it.
    let mut run = app();
    assert!(
        run.escape_strip().is_empty(),
        "typing keeps esc for the menu"
    );
    press(&mut run, KeyCode::Esc);
    assert_eq!(run.escape_strip(), ["type on"]);
    // Texts: a crosslink jump names its one step back — the explorer
    // the jump only *placed* below is not part of the walk.
    let mut jump = mixed_app();
    open_sets(&mut jump);
    press(&mut jump, KeyCode::Right); // the default tree is browsable at once
    tree_at(&mut jump, "books/en/one");
    press(&mut jump, KeyCode::Char('t'));
    assert_eq!(jump.screen, Screen::Texts, "fixture jumped");
    assert_eq!(
        jump.escape_strip(),
        ["back to config"],
        "page and marker pop as the unit they are"
    );
    // Texts browsing instead: one item per descended part, esc peels
    // the right end, and the deepest item asks for nothing.
    let mut browsed = app();
    browsed.screen = Screen::Texts;
    browsed.texts_open_row(0); // Built in
    browsed.texts_open_row(0); // Books
    assert_eq!(browsed.escape_strip(), ["Built in", "Books"]);
    browsed.pop_strip(1);
    assert_eq!(
        browsed.texts_level(),
        2,
        "the deepest item asks for nothing"
    );
    browsed.pop_strip(0);
    assert_eq!(
        browsed.texts_level(),
        1,
        "clicking Built in steps back to it"
    );
    // Stats: the run menu is not a place, the leaf view is a step.
    let mut stats = app();
    stats
        .attempts
        .push(stored_attempt("books/en/one", 86_400, 40.0, Vec::new()));
    stats.screen = Screen::Stats;
    press(&mut stats, KeyCode::Enter);
    assert!(
        stats.escape_strip().is_empty(),
        "the menu floats without a step of its own"
    );
    press(&mut stats, KeyCode::Enter); // the menu's first item: Run info
    assert_eq!(stats.escape_strip(), ["Run info"]);
}

// — improved-ui M1: the persisted slice map, and the `s` crosslinks —

#[test]
fn the_slice_map_is_a_setting_now() {
    // Plan `improved-ui` M1: `v` cycles the app-wide map, the settings
    // picture carries the word, and main seeds it back at startup.
    let corpus = corpus_meta("t", "aa bb\n\ncc dd", TWO_SLICES);
    let mut app = App::with_rng(
        corpus,
        Filter::default(),
        RowSet::default(),
        TrialMode::Whole,
        Some("books/en/t"),
        SmallRng::seed_from_u64(11),
    )
    .expect("fixture");
    app.screen = Screen::Texts;
    app.viewport = ratatui::layout::Rect::new(0, 0, 100, 24);
    for _ in 0..3 {
        press(&mut app, KeyCode::Enter); // Built in ▸ Books ▸ English ▸ t
    }
    assert_eq!(app.texts_map, SliceMap::Off, "a fresh app reads plain");
    press(&mut app, KeyCode::Char('v'));
    assert_eq!(app.texts_map, SliceMap::Markings);
    assert_eq!(
        app.settings().slice_map.as_deref(),
        Some("markings"),
        "the cycle is a settings change like any other"
    );
    // Seeding, as `main` does it before the loop starts.
    app.set_slice_map(Some("both"));
    assert_eq!(app.texts_map, SliceMap::Both);
    app.set_slice_map(None);
    assert_eq!(app.texts_map, SliceMap::Off, "nothing saved reads plain");
    app.set_slice_map(Some("rainbow"));
    assert_eq!(app.texts_map, SliceMap::Off, "an unknown word reads plain");
}

#[test]
fn s_jumps_texts_rows_into_the_by_type_chain() {
    // Plan `improved-ui` M1: `s` lands on Stats with the cursor's row
    // selected on the by-type chain — the item itself the highlighted
    // row of the level it names, so the scope reads right off it.
    let corpus = corpus_meta("t", "aa bb\n\ncc dd", TWO_SLICES);
    let mut app = App::with_rng(
        corpus,
        Filter::default(),
        RowSet::default(),
        TrialMode::Whole,
        Some("books/en/t"),
        SmallRng::seed_from_u64(12),
    )
    .expect("fixture");
    app.attempts
        .push(stored_attempt("books/en/t", 5_000, 40.0, Vec::new()));
    app.screen = Screen::Texts;

    // The category row: the kinds root with `books` highlighted.
    press(&mut app, KeyCode::Enter); // Built in -> the category list
    assert!(matches!(
        app.texts_rows().first().map(|(r, _)| r),
        Some(TextsRow::Category(c)) if c == "books"
    ));
    press(&mut app, KeyCode::Char('s'));
    assert_eq!(app.screen, Screen::Stats, "the jump crosses over");
    assert_eq!(app.sidebar_tab, SidebarTab::Type);
    assert_eq!(
        app.stats_type,
        ChainNav {
            kind: None,
            lang: None,
            sel: [0, 0, 0],
        },
        "the jump selects at the kinds root, it does not descend past the row"
    );
    assert_eq!(scope_of(&app), "books", "the kind row is the scope");

    // Back along the pair tabs — the explorer kept its place — and one
    // level deeper: the language row now.
    press(&mut app, KeyCode::BackTab);
    assert_eq!(app.screen, Screen::Texts);
    press(&mut app, KeyCode::Enter); // Books -> the language list
    assert!(matches!(
        app.texts_rows().first().map(|(r, _)| r),
        Some(TextsRow::Lang(l)) if l == "en"
    ));
    press(&mut app, KeyCode::Char('s'));
    assert_eq!(app.stats_type.kind.as_deref(), Some("books"));
    assert_eq!(scope_of(&app), "en", "the language row is the scope");

    // And the text row: descended to the pair's texts, the text itself
    // highlighted.
    press(&mut app, KeyCode::BackTab);
    press(&mut app, KeyCode::Enter); // English -> the text list
    assert!(matches!(
        app.texts_rows().first().map(|(r, _)| r),
        Some(TextsRow::Text(id)) if id == "books/en/t"
    ));
    press(&mut app, KeyCode::Char('s'));
    assert_eq!(app.stats_type.lang.as_deref(), Some("en"));
    assert_eq!(app.stats_scope, StatsScope::Row);
    assert_eq!(scope_of(&app), "t", "the text row is the scope");

    // A slice row (on the open page) is scoped through its text too —
    // and since the 2026-12-21 review the landing goes one step deeper:
    // the text's stats page opens with the node's own row focused.
    press(&mut app, KeyCode::BackTab);
    press(&mut app, KeyCode::Enter); // open the page
    press_alt(&mut app, KeyCode::Down); // onto the first slice node
    assert!(matches!(
        app.texts_rows().get(1).map(|(r, _)| r),
        Some(TextsRow::Slice(0, 5))
    ));
    press(&mut app, KeyCode::Char('s'));
    assert_eq!(
        scope_of(&app),
        "slice 0-5",
        "the page opens on the slice's own row"
    );
}

#[test]
fn a_row_no_run_has_typed_refuses_the_jump() {
    // The stats rows come from the log: an item without a run has no
    // place to land, so `s` says so and stays on Texts.
    let mut app = app(); // empty log
    app.screen = Screen::Texts;
    press(&mut app, KeyCode::Enter); // Built in -> the category list
    press(&mut app, KeyCode::Char('s'));
    assert_eq!(app.screen, Screen::Texts, "nowhere to land: stays put");
    assert_eq!(
        app.warning.as_deref(),
        Some("no runs for Books yet"),
        "the footer names the missing runs"
    );
}

#[test]
fn the_results_screen_t_opens_the_page_at_the_first_slice() {
    // Plan `improved-ui` M1: `t` on the end screen lands on the typed
    // text's Texts page, focused on its first slice node.
    let corpus = corpus_meta("t", "aa bb\n\ncc dd", TWO_SLICES);
    let mut app = App::with_rng(
        corpus,
        Filter::default(),
        RowSet::default(),
        TrialMode::Whole,
        Some("books/en/t"),
        SmallRng::seed_from_u64(13),
    )
    .expect("fixture");
    // The paragraph gap is one keystroke: the run of `\n\n` seals whole.
    type_str(&mut app, "aa bb\ncc dd");
    assert!(app.session.is_finished(), "fixture types clean");
    press(&mut app, KeyCode::Char('t'));
    assert_eq!(app.screen, Screen::Texts);
    assert!(
        matches!(
            app.nav.last(),
            Some(Layer::TextsPage { id, entry, .. })
                if id == "books/en/t" && *entry == 1
        ),
        "the first slice node is the page's row 1: {:?}",
        app.nav.last()
    );
}

#[test]
fn the_results_screen_s_scopes_stats_to_the_typed_text() {
    // The run just finished leads its own text's list — `s` lands
    // right on it (plan `improved-ui` M1). The loop drains the finished
    // run into the log between frames; the test does the same.
    let corpus = corpus_meta("t", "aa bb\n\ncc dd", TWO_SLICES);
    let mut app = App::with_rng(
        corpus,
        Filter::default(),
        RowSet::default(),
        TrialMode::Whole,
        Some("books/en/t"),
        SmallRng::seed_from_u64(14),
    )
    .expect("fixture");
    // One Enter seals the paragraph gap, so the run types clean.
    type_str(&mut app, "aa bb\ncc dd");
    let attempt = app.take_finished_attempt(9_000).expect("recorded");
    app.attempts.push(attempt);
    press(&mut app, KeyCode::Char('s'));
    assert_eq!(app.screen, Screen::Stats);
    assert_eq!(app.sidebar_tab, SidebarTab::Type);
    assert_eq!(scope_of(&app), "t", "the typed text is the scope");
}

// — improved-ui M2: the recorded run's speed trace —

#[test]
fn run_wpm_series_reads_the_record_log_like_the_practice_chart() {
    // An empty log or a zero duration charts nothing (a legacy line
    // must not invent dots).
    assert!(run_wpm_series(&[], 5.0).is_empty(), "no keys, no trace");
    assert!(
        run_wpm_series(&[KeyRecord::correct(1.0, 0)], 0.0).is_empty(),
        "no clock, no trace"
    );

    // Steady typing: a keystroke every 0.1 s for 6 s. The 5 s window
    // holds 50 correct strokes at the plateau — the practice chart's
    // reading — so the trace runs the run's length at 120 wpm.
    let keys: Vec<KeyRecord> = (0..60usize)
        .map(|i| KeyRecord::correct(i as f64 * 0.1, i))
        .collect();
    let series = run_wpm_series(&keys, 6.0);
    assert_eq!(
        series.len(),
        120,
        "one sample per step, the practice chart's clamp"
    );
    assert!(
        series
            .first()
            .is_some_and(|(t, _)| (*t - 0.05).abs() < 1e-9),
        "first bucket is one step in"
    );
    assert!(
        series
            .last()
            .is_some_and(|(t, _)| *t <= 6.0 + 1e-9 && *t > 5.9),
        "the trace spans the run"
    );
    assert!(
        series
            .last()
            .is_some_and(|(_, w)| (*w - 120.0).abs() < 0.01),
        "50 correct in 5 s is 120 wpm"
    );
    assert!(
        series.windows(2).all(|p| p[0].0 < p[1].0),
        "times only walk forward"
    );

    // A miss is not a correct keystroke: half the strokes wrong halves
    // the trace's plateau.
    let mixed: Vec<KeyRecord> = (0..60usize)
        .map(|i| {
            if i % 2 == 0 {
                KeyRecord::correct(i as f64 * 0.1, i)
            } else {
                KeyRecord::wrong(i as f64 * 0.1, i, 'x')
            }
        })
        .collect();
    let half = run_wpm_series(&mixed, 6.0);
    assert!(
        half.last().is_some_and(|(_, w)| (*w - 60.0).abs() < 1.0),
        "misses leave the trace"
    );
}

// — improved-ui M3: pick-a-slice-range practice —

fn press_shift(app: &mut App, code: KeyCode) {
    let mut key = KeyEvent::from(code);
    key.modifiers = KeyModifiers::SHIFT;
    app.on_key(key);
}

/// The picker floats over the open page as `r` rides the text row, and
/// its two cursors walk the node list independently (shift for the
/// end), dragging each other across only by carrying the span along.
#[test]
fn r_opens_the_picker_over_the_page_and_both_cursors_walk() {
    let mut app = named_app("aa bb\n\ncc dd", CHAPTER);
    app.goto_texts_text("books/en/one", None);
    assert_eq!(app.screen, Screen::Texts);
    press(&mut app, KeyCode::Char('r'));
    let Overlay::RangePick { id, start, end } = app.overlay.clone() else {
        panic!("r on the text row opens the picker: {:?}", app.overlay);
    };
    assert_eq!(id, "books/en/one");
    assert_eq!((start, end), (0, 0), "both cursors rest on C1");

    press(&mut app, KeyCode::Down); // start rides to P1, end follows
    assert!(matches!(
        app.overlay,
        Overlay::RangePick {
            start: 1,
            end: 1,
            ..
        }
    ));
    press_shift(&mut app, KeyCode::Down); // end reaches P2
    assert!(matches!(
        app.overlay,
        Overlay::RangePick {
            start: 1,
            end: 2,
            ..
        }
    ));
    press_shift(&mut app, KeyCode::Up); // back onto the start
    assert!(matches!(
        app.overlay,
        Overlay::RangePick {
            start: 1,
            end: 1,
            ..
        }
    ));
    press_shift(&mut app, KeyCode::Up); // and carried with it
    assert!(matches!(
        app.overlay,
        Overlay::RangePick {
            start: 0,
            end: 0,
            ..
        }
    ));

    press(&mut app, KeyCode::Esc);
    assert_eq!(app.overlay, Overlay::None, "esc cancels onto the page");
    assert_eq!(app.screen, Screen::Texts);
    press(&mut app, KeyCode::Char('r'));
    press(&mut app, KeyCode::Enter); // the P1–P2 span, C1's range
    assert_eq!(app.screen, Screen::Practice, "enter starts the run");
    assert_eq!(app.overlay, Overlay::None);
    assert_eq!(app.trial.text, "aa bb\n\ncc dd", "the span runs end to end");
    assert_eq!(app.trial.start, 0);
    assert_eq!(
        app.trial.slice_label.as_deref(),
        Some("C1"),
        "a span that names a node wears its name"
    );
    assert_eq!(app.run_origin, RunOrigin::Pick);
    assert_eq!(
        app.session.current(),
        Some('a'),
        "the fresh run awaits typing"
    );
}

/// A single row picked runs exactly that node — and a slice row answers
/// `r` without the detour through the picker at all.
#[test]
fn a_pick_runs_its_node_and_a_slice_row_starts_at_once() {
    let mut app = named_app("aa bb\n\ncc dd", CHAPTER);
    app.goto_texts_text("books/en/one", None);
    press(&mut app, KeyCode::Char('r'));
    press(&mut app, KeyCode::Down); // start on P1
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.trial.text, "aa bb");
    assert_eq!(app.trial.slice_label.as_deref(), Some("P1"));
    assert_eq!(app.trial.start, 0);
    assert_eq!(app.run_origin, RunOrigin::Pick);

    // The slice row itself: `r` there skips the popup (page focused on
    // P2, the last row of Text ▸ C1 ▸ P1 ▸ P2).
    let mut app = named_app("aa bb\n\ncc dd", CHAPTER);
    app.goto_texts_text("books/en/one", Some((7, 5)));
    assert_eq!(app.texts_page(), Some((&"books/en/one".to_owned(), 3)));
    press(&mut app, KeyCode::Char('r'));
    assert_eq!(app.overlay, Overlay::None, "no popup over a slice row");
    assert_eq!(app.screen, Screen::Practice);
    assert_eq!(app.trial.text, "cc dd");
    assert_eq!(app.trial.start, 7);
    assert_eq!(app.trial.slice_label.as_deref(), Some("P2"));
}

/// Without a tree there is nothing to range over: the picker offers the
/// whole text as its one row and the cursors have nowhere to walk.
#[test]
fn a_tree_less_text_picks_itself_whole() {
    let mut app = named_app("aa bb\n\ncc dd", r#""tags":["fixture"]"#);
    app.goto_texts_text("books/en/one", None);
    press(&mut app, KeyCode::Char('r'));
    assert!(matches!(app.overlay, Overlay::RangePick { .. }));
    press(&mut app, KeyCode::Down); // one row: nowhere to go
    assert!(matches!(
        app.overlay,
        Overlay::RangePick {
            start: 0,
            end: 0,
            ..
        }
    ));
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.screen, Screen::Practice);
    assert_eq!(app.trial.text, "aa bb\n\ncc dd");
    assert_eq!(app.trial.slice_label, None, "the plain text names no node");
    assert_eq!(app.run_origin, RunOrigin::Pick);
}

/// The quick menu of a picked run trades the recommender's walk for the
/// way back: `n`/`p` are refused, `m` still re-cuts, and `b` quits the
/// run — progress and all — onto the text's page.
#[test]
fn a_picked_run_refuses_the_walk_and_walks_back() {
    let mut app = named_app("aa bb\n\ncc dd", CHAPTER);
    app.goto_texts_text("books/en/one", Some((0, 5)));
    press(&mut app, KeyCode::Char('r')); // P1 at once
    assert_eq!(app.screen, Screen::Practice);

    type_str(&mut app, "aa"); // progress the run will not keep
    assert!(app.session.started());
    press(&mut app, KeyCode::Esc); // the quick menu
    assert_eq!(app.overlay, Overlay::Quick);
    press(&mut app, KeyCode::Char('n'));
    assert_eq!(app.trial.text, "aa bb", "no recommender walk over a pick");
    assert!(matches!(app.run_origin, RunOrigin::Pick));
    press(&mut app, KeyCode::Char('p'));
    assert_eq!(app.trial.text, "aa bb", "nor back through the history");
    press(&mut app, KeyCode::Char('m'));
    assert!(
        matches!(app.mode, TrialMode::TimeTrial { .. }),
        "m still re-cuts the same text"
    );
    assert!(
        matches!(app.run_origin, RunOrigin::Pick),
        "m keeps the origin"
    );

    press(&mut app, KeyCode::Char('b'));
    assert_eq!(app.overlay, Overlay::None);
    assert_eq!(app.screen, Screen::Texts, "the run quits back to its page");
    assert_eq!(
        app.texts_page().map(|(id, _)| id.clone()),
        Some("books/en/one".to_owned())
    );
    assert!(!app.session.started(), "the quit run starts over");
    assert!(app.attempts.is_empty(), "a quit run records nothing");
}

/// The finished pick records its attempt like any run, and its `enter`
/// walks back to the page instead of the recommender's next text.
#[test]
fn a_finished_pick_enters_back_to_where_it_started() {
    let mut app = named_app("aa bb\n\ncc dd", CHAPTER);
    app.goto_texts_text("books/en/one", Some((7, 5)));
    press(&mut app, KeyCode::Char('r')); // P2 at once
    type_str(&mut app, "cc dd");
    assert!(app.session.is_finished());
    assert!(
        app.take_finished_attempt(2_000_000_000).is_some(),
        "the run is stored"
    );
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        app.screen,
        Screen::Texts,
        "enter answers the pick, not the walk"
    );
    assert_eq!(
        app.texts_page().map(|(id, entry)| (id.clone(), entry)),
        Some(("books/en/one".to_owned(), 3)),
        "focused on the practiced P2 row"
    );
    assert!(
        matches!(app.run_origin, RunOrigin::Recommender),
        "leaving the graph closes it — the tab is the recommender's \
         again (owner hot fix 2026-12-21)"
    );
}

// — improved-ui M4: race a stored run —

use typetrainer_stats::history::KeyRecord;

/// One stored run of the fixture's `one` ("hello world", 11 chars) with
/// `keys` as its log, on the Stats list at the default `all runs` scope.
fn race_app(keys: Vec<KeyRecord>) -> App {
    let mut app = app();
    app.attempts
        .push(stored_attempt("books/en/one", 2_000_000_000, 60.0, keys));
    app.screen = Screen::Stats;
    assert_eq!(app.stats_runs().len(), 1, "the list holds the run");
    app
}

/// `r` on a run races it: the trial is the recorded slice cut whole,
/// the origin carries the ghost, and its cursor walks the keylog — the
/// session's clock holds at zero before the first stroke, so the ghost
/// stands where the recording faces at t=0.
#[test]
fn r_on_a_run_races_it_whole_and_the_ghost_walks_its_log() {
    let mut app = race_app(vec![
        KeyRecord::correct(0.0, 0),
        KeyRecord::correct(0.5, 3),
        KeyRecord::correct(1.0, 7),
    ]);
    press(&mut app, KeyCode::Char('r'));
    assert_eq!(app.screen, Screen::Practice, "the race starts at once");
    assert!(
        matches!(app.run_origin, RunOrigin::Race(_)),
        "the run remembers what it chases"
    );
    assert!(
        matches!(app.mode, TrialMode::Whole),
        "a race is a whole run, whoever typed a time trial"
    );
    assert_eq!(app.trial.text, "hello world");
    assert_eq!(app.trial.start, 0);
    assert_eq!(
        app.race_ghost(),
        Some(3),
        "at rest the ghost faces the recording's second stroke"
    );
    press(&mut app, KeyCode::Char('x')); // starts the clock, misses
    assert!(app.session.started(), "the race starts on the first stroke");
}

/// A played-out log leaves the ghost standing past the end — every
/// char still pending reads as behind the recording.
#[test]
fn a_finished_recording_leaves_the_ghost_at_the_end() {
    let mut app = race_app(vec![KeyRecord::correct(0.0, 0)]);
    press(&mut app, KeyCode::Char('r'));
    assert_eq!(
        app.race_ghost(),
        Some(11),
        "the log is over before the hands began"
    );
    let plain = crate::app::tests::app();
    assert_eq!(plain.race_ghost(), None, "only a race has a ghost");
}

/// A run whose text left the corpus has nothing to race — the footer
/// says so and the Stats tab keeps the floor.
#[test]
fn a_race_refuses_a_run_whose_text_left_the_corpus() {
    let mut app = app();
    app.attempts.push(stored_attempt(
        "songs/en/gone",
        2_000_000_000,
        60.0,
        Vec::new(),
    ));
    app.screen = Screen::Stats;
    press(&mut app, KeyCode::Char('r'));
    assert_eq!(app.screen, Screen::Stats, "no run to type, no race");
    assert!(
        app.warning
            .as_deref()
            .is_some_and(|w| w.contains("not in the corpus")),
        "the footer names the refusal: {:?}",
        app.warning
    );
    assert!(matches!(app.run_origin, RunOrigin::Recommender));
}

/// A race quit mid-way records nothing and lands back on Stats; the
/// walk keys stay refused there too.
#[test]
fn a_quitted_race_returns_to_stats_and_records_nothing() {
    let mut app = race_app(vec![KeyRecord::correct(0.0, 0)]);
    press(&mut app, KeyCode::Char('r'));
    type_str(&mut app, "hel");
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('n'));
    assert_eq!(app.trial.text, "hello world", "no walk over a race");
    assert!(matches!(app.run_origin, RunOrigin::Race(_)));
    press(&mut app, KeyCode::Char('b'));
    assert_eq!(app.screen, Screen::Stats, "b returns to where it began");
    assert_eq!(app.overlay, Overlay::None);
    assert_eq!(app.attempts.len(), 1, "a quit race records nothing");
    assert!(
        !app.session.started(),
        "the quit race starts over if revisited"
    );
}

/// A raced run that finishes records an ordinary whole attempt, and
/// its end-screen `enter` walks back to the stats list the race came
/// from — where the new run now sits.
#[test]
fn a_finished_race_records_itself_and_enters_back_to_stats() {
    use typetrainer_stats::history::ModeTag;
    let mut app = race_app(vec![KeyRecord::correct(0.0, 0)]);
    press(&mut app, KeyCode::Char('r'));
    type_str(&mut app, "hello world");
    assert!(app.session.is_finished(), "the raced slice types out whole");
    let recorded = app.take_finished_attempt(3_000_000_000);
    assert!(recorded.is_some(), "the race records an ordinary attempt");
    let last = app.attempts.last().expect("the race recorded itself");
    assert!(matches!(last.mode, ModeTag::Whole));
    assert_eq!(last.text_id, "books/en/one");
    assert_eq!(app.attempts.len(), 2, "the ghost run and its chase");
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.screen, Screen::Stats, "enter walks back to the list");
}

// — the 2026-12-21 review: menu shape, focus keys, persistent trails —

/// The run menu's item list, verbatim in the owner's order.
#[test]
fn the_run_menu_holds_the_reviews_six_items_in_order() {
    assert_eq!(
        RUN_MENU_ITEMS,
        [
            "View Run Info",
            "Race Against",
            "Focus Text",
            "Focus Slice",
            "Go to Slice",
            "Go to Text",
        ]
    );
}

/// *Focus Slice* (menu item 3) is the one focus item that opens a page:
/// the text's stats page with the run's own slice row, the menu left
/// below it the way every other menu action leaves its menu.
#[test]
fn focus_slice_opens_the_runs_page() {
    let mut app = app();
    app.attempts
        .push(stored_attempt("books/en/one", 5_000, 40.0, Vec::new()));
    app.screen = Screen::Stats;
    press(&mut app, KeyCode::Enter); // the run menu
    for _ in 0..3 {
        press(&mut app, KeyCode::Down);
    }
    press(&mut app, KeyCode::Enter); // Focus Slice
    assert_eq!(app.screen, Screen::Stats, "focus stays on the tab");
    assert!(
        matches!(
            app.top_layer(),
            Some(Layer::Text { id, entry: 1 }) if id == "books/en/one"
        ),
        "the page opens on the run's `0-11` row, below the text row: {:?}",
        app.top_layer()
    );
    assert_eq!(
        scope_of(&app),
        "slice 0-11",
        "the chart and the list follow the focused slice"
    );
}

/// A finished race returns to **the place, not the index** (owner
/// review 2026-12-21): the page it raced from is back with the raced
/// slice focused, the run list sits on the run just raced though the
/// list grew beneath it, and the escape trail the race took away is
/// restored whole.
#[test]
fn a_race_return_remarks_the_page_and_keeps_the_escape_trail() {
    let mut app = race_app(vec![KeyRecord::correct(0.0, 0)]);
    // Walk down to the raced text's page and stand on its slice row.
    for _ in 0..3 {
        press_alt(&mut app, KeyCode::Right); // english ▸ books ▸ the page
    }
    press_alt(&mut app, KeyCode::Down); // the `0-11` row
    assert!(
        matches!(app.top_layer(), Some(Layer::Text { entry: 1, .. })),
        "the page stands on its slice row: {:?}",
        app.top_layer()
    );
    press(&mut app, KeyCode::Char('r')); // race the listed run
    assert_eq!(app.screen, Screen::Practice);
    type_str(&mut app, "hello world");
    let now = 4_000_000_000;
    assert!(
        app.take_finished_attempt(now).is_some(),
        "the race records itself"
    );
    press(&mut app, KeyCode::Enter); // back to where it began
    assert_eq!(app.screen, Screen::Stats);
    assert!(
        matches!(
            app.top_layer(),
            Some(Layer::Text { id, entry: 1 }) if id == "books/en/one"
        ),
        "the raced page is back, its slice row still focused: {:?}",
        app.top_layer()
    );
    assert_eq!(
        app.stats_runs()[app.stats_selected].finished_at,
        2_000_000_000,
        "the list lands back on the run that was raced — the row the \
         cursor stood on, though a fresh one joined the list"
    );
    assert!(
        app.stats_runs().iter().any(|a| a.finished_at == now),
        "the finished race itself is listed too"
    );
    assert!(
        !app.escape_strip().is_empty(),
        "the trail the race took away is back: {:?}",
        app.escape_strip()
    );
}

/// A hand-picked run answers `b` with the exact page it stood on — the
/// whole breadcrumb trail, cursor where it was left (owner review
/// 2026-12-21), not a rebuilt jump onto the practiced node.
#[test]
fn a_picked_run_walks_back_onto_the_exact_page_it_stood_on() {
    let mut app = named_app("aa bb\n\ncc dd", CHAPTER);
    app.goto_texts_text("books/en/one", Some((7, 5))); // P2's row
    press_alt(&mut app, KeyCode::Home); // up to the text row
    let before = format!("{:?}", app.nav);
    press(&mut app, KeyCode::Char('r')); // the text row opens the picker
    assert!(matches!(app.overlay, Overlay::RangePick { .. }));
    press(&mut app, KeyCode::Enter); // the whole text
    assert_eq!(app.screen, Screen::Practice);
    press(&mut app, KeyCode::Esc); // the quick menu
    press(&mut app, KeyCode::Char('b')); // quit it back
    assert_eq!(app.screen, Screen::Texts);
    assert_eq!(
        format!("{:?}", app.nav),
        before,
        "the trail is exactly as it stood, the text row still under the cursor"
    );
}

/// `t` follows the sidebar (owner review 2026-12-21): over a
/// highlighted slice row it crosses to that node, not to the run list's
/// text row.
#[test]
fn t_over_a_slice_row_crosses_to_that_node() {
    let mut app = named_app("aa bb\n\ncc dd", TWO_SLICES);
    app.attempts
        .push(stored_attempt("books/en/one", 5_000, 40.0, Vec::new()));
    app.screen = Screen::Stats;
    app.nav.push(Layer::Text {
        id: "books/en/one".to_owned(),
        entry: 0,
    });
    press_alt(&mut app, KeyCode::Down); // P1
    press_alt(&mut app, KeyCode::Down); // P2
    press(&mut app, KeyCode::Char('t'));
    assert_eq!(app.screen, Screen::Texts);
    assert_eq!(
        app.texts_page().map(|(_, entry)| entry),
        Some(2),
        "the page opens on P2 — Text ▸ P1 ▸ P2"
    );
}

/// `r` on a slice **with subslices** offers the same picker the text
/// row gets, its cursor standing on the slice's own row (owner review
/// 2026-12-21): plain `enter` still runs the whole slice, the endpoints
/// reach its parts.
#[test]
fn r_on_a_slice_with_subslices_opens_the_picker_on_its_row() {
    const BRANCH: &str = r#""slices":[
        {"name":"A","start":0,"len":5},
        {"name":"B","start":7,"len":5,"slices":[{"name":"B1","start":7,"len":2}]}]"#;
    let mut app = named_app("aa bb\n\ncc dd", BRANCH);
    app.goto_texts_text("books/en/one", Some((7, 5))); // B's row
    assert_eq!(app.texts_page(), Some((&"books/en/one".to_owned(), 2)));
    press(&mut app, KeyCode::Char('r'));
    let Overlay::RangePick { start, end, .. } = app.overlay else {
        panic!("a slice with parts offers the picker: {:?}", app.overlay);
    };
    assert_eq!(
        (start, end),
        (1, 1),
        "the cursors stand on B's own row of the picker (A ▸ B ▸ B1)"
    );
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.screen, Screen::Practice);
    assert_eq!(app.trial.text, "cc dd", "plain enter runs the whole slice");

    app.goto_texts_text("books/en/one", Some((7, 5)));
    press(&mut app, KeyCode::Char('r'));
    press(&mut app, KeyCode::Down); // carry both onto B1
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.trial.text, "cc", "the picked span reaches the part");
    assert_eq!(app.trial.slice_label.as_deref(), Some("B1"));
}

/// `s` on the finished run's graph lands on its stats scope above a
/// crosslink marker (owner review 2026-12-21): one `esc` walks back to
/// the graph, the same return the text page has always had.
#[test]
fn the_results_screen_gives_stats_one_esc_back_to_the_graph() {
    let mut app = app(); // "hello world"
    type_str(&mut app, "hello world");
    assert!(app.session.is_finished(), "fixture types clean");
    // The event loop stores the run before the end screen answers keys —
    // Stats reads the log, and an unrecorded run has no rows to land on.
    assert!(
        app.take_finished_attempt(5_000_000_000).is_some(),
        "the finished run is in the log"
    );
    press(&mut app, KeyCode::Char('s'));
    assert_eq!(app.screen, Screen::Stats, "s shows the text's stats");
    assert!(
        matches!(
            app.nav.last(),
            Some(Layer::Link {
                from: Screen::Practice
            })
        ),
        "a crosslink marker stands over the landed scope: {:?}",
        app.nav
    );
    assert_eq!(
        app.escape_strip().last().map(String::as_str),
        Some("back to practice"),
        "the strip names the way back"
    );
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.screen, Screen::Practice, "one esc is the graph again");
    assert!(
        app.session.is_finished(),
        "the run waits finished, not restarted"
    );
}

/// The owner's hot fix (2026-12-21): leaving a **finished** race with
/// `enter` closes its graph — the next visit to the Practice tab finds
/// a fresh recommender run, not the screen the run ended on.
#[test]
fn a_finished_race_hands_the_practice_tab_back_to_the_recommender() {
    let mut app = race_app(vec![KeyRecord::correct(0.0, 0)]);
    press(&mut app, KeyCode::Char('r'));
    type_str(&mut app, "hello world");
    assert!(app.session.is_finished(), "fixture races clean");
    assert!(app.take_finished_attempt(4_000_000_000).is_some());
    press(&mut app, KeyCode::Enter); // leave the graph to its origin
    assert_eq!(app.screen, Screen::Stats, "fixture returned");
    assert!(
        matches!(app.run_origin, RunOrigin::Recommender),
        "the race is over — the recommender holds the tab again"
    );
    // Two `Tab`s (stats ▸ help ▸ practice): the tab lands on typing.
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Tab);
    assert_eq!(app.screen, Screen::Practice);
    assert!(
        !app.session.is_finished(),
        "a fresh run waits for the hands, not the finished graph"
    );
    assert_eq!(app.race_ghost(), None, "no ghost haunts the new run");
}

/// The same close for a **picked** run — and with it the *back to
/// practice* marker the page was reached by: the graph it led to is
/// gone, so the escape stack may not promise that walk any more.
#[test]
fn a_finished_pick_closes_its_graph_and_its_way_back() {
    let mut app = app(); // "hello world", tree-less
    app.goto_texts_text("books/en/one", None);
    press(&mut app, KeyCode::Char('r')); // the picker, one whole row
    press(&mut app, KeyCode::Enter); // pick it
    assert_eq!(app.screen, Screen::Practice, "fixture picked");
    type_str(&mut app, "hello world");
    assert!(app.take_finished_attempt(4_000_000_000).is_some());
    press(&mut app, KeyCode::Enter); // leave the graph to its page
    assert_eq!(app.screen, Screen::Texts, "the page the `r` stood on");
    assert!(
        app.nav
            .iter()
            .all(|layer| !matches!(layer, Layer::Link { .. })),
        "the stale crosslink is gone: {:?}",
        app.nav
    );
    assert!(
        !app.escape_strip()
            .iter()
            .any(|step| step.contains("practice")),
        "the strip holds no walk back onto the closed graph: {:?}",
        app.escape_strip()
    );
    press(&mut app, KeyCode::Tab); // texts ▸ stats
    press(&mut app, KeyCode::Tab); // stats ▸ practice
    assert!(
        !app.session.is_finished(),
        "the tab holds a fresh recommender run"
    );
    assert!(matches!(app.run_origin, RunOrigin::Recommender));
}
