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
