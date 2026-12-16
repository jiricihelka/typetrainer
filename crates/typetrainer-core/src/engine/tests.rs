//! Unit tests for [`super::Session`] (mdt convention: module tests live in
//! a sibling `tests.rs`, wired in with `#[cfg(test)] mod tests;`).

use super::*;

#[test]
fn wpm_math() {
    assert!((wpm_at(50, 60.0) - 10.0).abs() < f64::EPSILON);
    assert!((wpm_at(25, 30.0) - 10.0).abs() < f64::EPSILON);
    assert!((wpm_at(0, 0.0)).abs() < f64::EPSILON);
}

#[test]
fn counts_correct_and_incorrect_keystrokes() {
    let mut s = Session::new("ab");
    s.on_char('a');
    s.on_char('x'); // wrong hit, still advances
    assert!((s.accuracy() - 0.5).abs() < f64::EPSILON);
    assert_eq!(s.pos(), 2);
    assert!(s.is_finished());
    assert!(!s.is_early_finish(), "typed every character");
}

#[test]
fn no_input_means_perfect_accuracy_and_zero_wpm() {
    let s = Session::new("abc");
    assert!((s.accuracy() - 1.0).abs() < f64::EPSILON);
    assert!((s.wpm()).abs() < f64::EPSILON);
    assert!(!s.started());
    assert!(!s.is_finished());
}

#[test]
fn backspace_rewinds_cursor_without_rewinding_stats() {
    let mut s = Session::new("abc");
    s.on_char('a');
    s.on_char('z');
    s.on_backspace();
    assert_eq!(s.pos(), 1);
    assert!((s.accuracy() - 0.5).abs() < f64::EPSILON);
}

#[test]
fn typing_past_the_end_is_ignored() {
    let mut s = Session::new("a");
    s.on_char('a');
    s.on_char('b');
    assert_eq!(s.pos(), 1);
    assert!((s.accuracy() - 1.0).abs() < f64::EPSILON);
}

#[test]
fn restart_resets_everything() {
    let mut s = Session::new("ab");
    s.on_char('x');
    s.restart();
    assert_eq!(s.pos(), 0);
    assert_eq!(s.text(), "ab");
    assert!((s.accuracy() - 1.0).abs() < f64::EPSILON);
    assert!(!s.is_finished());
}

#[test]
fn correct_and_raw_wpm_split_on_mistakes() {
    let mut s = Session::new("aaaa");
    s.on_char('a');
    s.on_char('x'); // wrong: cursor moves, correct count does not
    // Both rates read the same frozen clock only after finishing; while
    // typing they share `elapsed_secs`, so raw >= net always.
    assert!(s.raw_wpm() >= s.wpm());
}

#[test]
fn finish_now_stops_the_run_and_marks_it_early() {
    let mut s = Session::new("abcdef");
    s.finish_now(); // before the first keystroke: no-op
    assert!(!s.is_finished());
    s.on_char('a');
    assert!(s.started());
    s.finish_now();
    assert!(s.is_finished());
    assert!(s.is_early_finish());
    assert!(s.final_wpm() >= 0.0);
    let before = s.pos();
    s.on_char('b'); // keys after finish are ignored
    assert_eq!(s.pos(), before);
}

#[test]
fn current_exposes_the_expected_char() {
    let mut s = Session::new("a");
    assert_eq!(s.current(), Some('a'));
    s.on_char('a');
    assert_eq!(s.current(), None);
}

#[test]
fn per_char_correctness_tracks_input() {
    let mut s = Session::new("abc");
    assert_eq!(s.typed_at(0), None);
    s.on_char('a');
    s.on_char('x');
    assert_eq!(s.typed_at(0), Some(Typed::Correct));
    assert_eq!(s.typed_at(1), Some(Typed::Wrong));
    s.on_backspace();
    assert_eq!(s.typed_at(1), None, "backspace opens the slot for a retry");
    s.on_char('b');
    assert_eq!(s.typed_at(1), Some(Typed::Correct), "retry wins");
    assert_eq!(s.typed_at(1), Some(Typed::Correct), "retry wins");
    assert!(
        (s.accuracy() - 2.0 / 3.0).abs() < 1e-9,
        "the wrong key still counts: {}",
        s.accuracy()
    );
    s.on_char('c');
    assert!(s.is_finished());
}

#[test]
fn pause_freezes_the_elapsed_clock() {
    let mut s = Session::new("abcd");
    s.on_char('a');
    std::thread::sleep(std::time::Duration::from_millis(30));
    s.pause();
    assert!(s.is_paused());
    let before = s.elapsed_secs();
    std::thread::sleep(std::time::Duration::from_millis(30));
    let during = s.elapsed_secs();
    assert!(
        (during - before).abs() < 0.005,
        "clock frozen while paused: {before} -> {during}"
    );
    // The first keystroke unpauses *and* counts.
    s.on_char('b');
    assert!(!s.is_paused(), "the first keystroke unpauses");
    assert_eq!(s.pos(), 2, "the resumed keystroke still counts");
    std::thread::sleep(std::time::Duration::from_millis(30));
    let after = s.elapsed_secs();
    assert!(
        after - during > 0.02,
        "clock runs again: {during} -> {after}"
    );
}

#[test]
fn a_word_seals_only_when_typed_perfectly() {
    let mut s = Session::new("hi there you");
    for c in "hi ".chars() {
        s.on_char(c);
    }
    assert_eq!(s.pos(), 3);
    assert_eq!(s.typed_text(), "hi ", "a perfect word seals normally");
    for c in "thexe".chars() {
        s.on_char(c); // 'x' misses the 'r'
    }
    let acc = s.accuracy();
    s.on_char(' ');
    assert_eq!(
        s.pos(),
        8,
        "the sealing space is refused while the word is wrong"
    );
    assert!(
        (s.accuracy() - acc).abs() < f64::EPSILON,
        "a refused key counts as nothing"
    );
    s.on_char('y');
    assert_eq!(s.pos(), 8, "no key gets past a wrong word at its gap");
    s.on_backspace();
    s.on_backspace();
    assert_eq!(s.pos(), 6, "backspace stays inside the word");
    s.on_char('r');
    s.on_char('e');
    s.on_char(' ');
    assert_eq!(s.pos(), 9, "fixed — the space goes through");
    assert_eq!(s.typed_text(), "hi there ", "and the bar is empty again");
}

#[test]
fn one_space_writes_the_whole_whitespace_gap() {
    let mut s = Session::new("hi\n\nthere");
    for c in "hi ".chars() {
        s.on_char(c);
    }
    assert_eq!(s.pos(), 4, "one space crossed the whole paragraph gap");
    assert_eq!(s.current(), Some('t'));
    assert_eq!(s.typed_text(), "hi ", "the gap is one keystroke");
    assert_eq!(s.typed_at(2), Some(Typed::Correct));
    assert_eq!(
        s.typed_at(3),
        Some(Typed::Correct),
        "the gap chars are marked through"
    );
    let mut s = Session::new("a  b");
    s.on_char('a');
    s.on_char(' ');
    assert_eq!(s.pos(), 3, "a double space goes down to one keystroke too");
    assert_eq!(s.current(), Some('b'));
}

#[test]
fn misspelled_words_remember_ever_wrong_keystrokes() {
    let mut s = Session::new("hi there");
    s.on_char('h');
    s.on_char('x'); // a miss inside "hi"
    s.on_backspace();
    s.on_char('i');
    s.on_char(' '); // seals cleanly — the slip is still remembered
    for c in "there".chars() {
        s.on_char(c);
    }
    assert!(s.is_finished());
    assert_eq!(s.misspelled_words(), ["hi"]);
}

#[test]
fn sliding_wpm_counts_only_correct_keys() {
    let keys = [
        KeyStamp::hit(0.0, 0),
        KeyStamp::hit(0.1, 1),
        KeyStamp::hit(0.2, 2),
        KeyStamp::miss(1.0, 3, 'x'),
        KeyStamp::hit(1.1, 3),
    ];
    let series = sliding_wpm(&keys, 1.0, 0.5, 1.2);
    assert_eq!(series.len(), 2);
    assert!((series[0] - 72.0).abs() < 0.01, "{series:?}");
    assert!(
        (series[1] - 36.0).abs() < 0.01,
        "the wrong key at 1.0 stays out"
    );
    assert!(
        sliding_wpm(&keys, 1.0, 0.5, 0.0).is_empty(),
        "an unstarted clock has no samples"
    );
}

#[test]
fn keylog_records_positions_and_mistakes_across_backspaces() {
    let mut s = Session::new("ab  cd"); // two-space gap: one seal keystroke
    s.on_char('a'); // hit pos 0
    s.on_char('x'); // miss pos 1, typed 'x'
    s.on_backspace(); // cursor back, no keylog entry
    s.on_char('b'); // retry hits pos 1
    s.on_char(' '); // one keystroke seals the run starting at pos 2
    s.on_char('c'); // pos 4 — the whole gap was written by the seal
    let log = s.keylog();
    let positions: Vec<usize> = log.iter().map(|k| k.pos).collect();
    assert_eq!(positions, [0, 1, 1, 2, 4], "backspaces leave no entry");
    assert_eq!(
        log.iter().map(|k| k.correct).collect::<Vec<_>>(),
        [true, false, true, true, true]
    );
    assert_eq!(log[1].typed, Some('x'), "misses store what was pressed");
    assert!(
        log.iter()
            .enumerate()
            .all(|(i, k)| i == 0 || log[i - 1].at_secs <= k.at_secs),
        "timestamps are monotonic"
    );
    assert!(
        log.iter().all(|k| k.typed.is_none() == k.correct),
        "typed is stored exactly on misses"
    );
}

#[test]
fn speed_series_samples_a_started_run() {
    let mut s = Session::new("abc");
    assert!(s.speed_series(5.0, 0.1).is_empty(), "not started yet");
    for c in "abc".chars() {
        s.on_char(c);
    }
    assert!(
        !s.speed_series(5.0, 0.1).is_empty(),
        "a started run samples at least once"
    );
}

#[test]
fn backspace_stops_at_the_start_of_the_current_word() {
    let mut s = Session::new("hi there");
    s.on_char('h');
    s.on_char('i');
    s.on_char(' ');
    s.on_char('t');
    s.on_backspace();
    assert_eq!(s.pos(), 3, "the unfinished word can be retried");
    s.on_backspace();
    assert_eq!(s.pos(), 3, "the space sealing 'hi' locks the previous word");
    s.on_char('t');
    s.on_char('w');
    assert_eq!(s.typed_text(), "hi tw", "and typing continues fresh");
}

#[test]
fn typed_text_records_the_actual_keystrokes() {
    let mut s = Session::new("abc");
    assert_eq!(s.typed_text(), "");
    s.on_char('a');
    s.on_char('x'); // wrong, but still recorded as typed
    assert_eq!(s.typed_text(), "ax");
    s.on_backspace();
    assert_eq!(s.typed_text(), "a", "backspace pops the typed char");
    s.on_char('b');
    assert_eq!(s.typed_text(), "ab");
}

#[test]
fn progress_is_the_cursor_share_of_the_text() {
    let mut s = Session::new("abcd");
    assert_eq!(s.progress(), 0.0);
    s.on_char('a');
    s.on_char('b');
    assert!((s.progress() - 0.5).abs() < f64::EPSILON);
    assert_eq!(Session::new("").progress(), 0.0, "empty text: no divide");
}

#[test]
fn restart_clears_per_char_markers() {
    let mut s = Session::new("ab");
    s.on_char('a');
    s.restart();
    assert_eq!(s.typed_at(0), None);
}
