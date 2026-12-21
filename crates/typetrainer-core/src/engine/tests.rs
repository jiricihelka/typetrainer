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
    assert_eq!(s.remaining_mistakes(), 1, "the wrong cell is still there");
    assert!(
        !s.is_finished(),
        "a run does not end while the last cell is wrong"
    );
    s.on_backspace();
    s.on_char('b');
    assert!(s.is_finished(), "clean at the end of the text");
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
fn a_wrong_word_still_seals_and_holds_the_run_open() {
    let mut s = Session::new("hi there you");
    for c in "hi thexe ".chars() {
        s.on_char(c); // 'x' misses the 'r'; the space after it is not refused
    }
    assert_eq!(s.pos(), 9, "free editing: the space goes through anyway");
    assert_eq!(s.typed_at(6), Some(Typed::Wrong), "the slip stays visible");
    assert_eq!(s.remaining_mistakes(), 1);
    assert_eq!(s.first_mistake(), Some(6));
    assert_eq!(s.typed_text(), "hi thexe ", "nothing swallows a keystroke");
    assert!(!s.is_finished(), "the run cannot end while a cell is wrong");

    // Fixing it means walking back to it: three keys (the seal, the 'e', the
    // 'x'), then the same keys again, correctly.
    s.on_backspace();
    s.on_backspace();
    s.on_backspace();
    assert_eq!(s.pos(), 6, "backspace crosses the sealed gap for free");
    assert_eq!(
        s.remaining_mistakes(),
        0,
        "deleting the key deletes the slip"
    );
    for c in "re ".chars() {
        s.on_char(c);
    }
    assert_eq!(s.pos(), 9);
    for c in "you".chars() {
        s.on_char(c);
    }
    assert!(s.is_finished(), "clean at the last cell");
    assert_eq!(
        s.typed_text(),
        "hi there you",
        "the run holds exactly what is left of the typing"
    );
    assert!(
        s.accuracy() < 1.0,
        "the deleted slip still counts against accuracy"
    );
    assert_eq!(s.misspelled_words(), ["there"]);
}

#[test]
fn a_stray_key_at_a_gap_is_a_mistake_not_a_no_op() {
    let mut s = Session::new("a\n\nb");
    s.on_char('a');
    s.on_char('x'); // a letter where the paragraph gap begins
    assert_eq!(s.pos(), 2, "the cursor moves one cell into the gap");
    assert_eq!(s.typed_at(1), Some(Typed::Wrong));
    assert_eq!(s.typed_text(), "ax", "the key is recorded, not swallowed");
    assert_eq!(s.remaining_mistakes(), 1);
    assert_eq!(
        current_word(&s),
        ['a', 'x'],
        "the stray key belongs to the word being typed"
    );

    s.on_char(' ');
    assert_eq!(s.pos(), 3, "the rest of the gap seals in one keystroke");
    assert!(current_word(&s).is_empty(), "the seal closed the word");
    s.on_char('b');
    assert_eq!(s.pos(), 4, "the text is written");
    assert!(
        !s.is_finished(),
        "but the stray key keeps the run open at the end"
    );

    // Undo down to the stray key: b, the gap seal, then the key itself.
    for _ in 0..3 {
        s.on_backspace();
    }
    assert_eq!(s.pos(), 1);
    assert_eq!(s.remaining_mistakes(), 0);
    s.on_char('\n');
    assert_eq!(s.pos(), 3, "a newline seals the gap like any whitespace");
    s.on_char('b');
    assert!(s.is_finished());
    assert!(
        (s.accuracy() - 5.0 / 6.0).abs() < 1e-9,
        "the stray key counts once, forever: {}",
        s.accuracy()
    );
}

/// The current word as plain characters (test shorthand for the bar).
fn current_word(s: &Session) -> Vec<char> {
    s.current_word().iter().map(|&(c, _)| c).collect()
}

#[test]
fn backspace_brings_the_previous_word_back() {
    let mut s = Session::new("hi there");
    for c in "hi t".chars() {
        s.on_char(c);
    }
    assert_eq!(current_word(&s), ['t']);
    s.on_backspace();
    assert_eq!(s.pos(), 3, "the unfinished word is retried");
    assert_eq!(current_word(&s), []);
    s.on_backspace();
    assert_eq!(s.pos(), 2, "crossing the space unseals 'hi'");
    assert_eq!(s.typed_text(), "hi");
    assert_eq!(current_word(&s), ['h', 'i'], "and the bar shows it again");
    s.on_char('a');
    assert_eq!(current_word(&s), ['h', 'i', 'a']);

    for _ in 0..10 {
        s.on_backspace();
    }
    assert_eq!(s.pos(), 0, "backspace at the very start is inert");
    assert_eq!(s.typed_text(), "");
    assert_eq!(s.progress(), 0.0);
}

#[test]
fn one_backspace_undoes_a_whole_paragraph_gap() {
    let mut s = Session::new("one\n\ntwo");
    for c in ['o', 'n', 'e', ' ', 't'] {
        s.on_char(c);
    }
    assert_eq!(s.pos(), 6, "the gap was one keystroke in");
    assert!(
        (s.progress() - 5.0 / 7.0).abs() < 1e-9,
        "five of seven keys: {}",
        s.progress()
    );
    s.on_backspace();
    assert_eq!(s.pos(), 5);
    s.on_backspace();
    assert_eq!(
        s.pos(),
        3,
        "and it is one keystroke out: the cursor is back before the gap"
    );
    assert_eq!(current_word(&s), ['o', 'n', 'e']);
    assert!(
        (s.progress() - 3.0 / 7.0).abs() < 1e-9,
        "the bar moves by one key per key, both ways: {}",
        s.progress()
    );
}

#[test]
fn the_run_can_be_closed_only_on_a_clean_text() {
    let mut s = Session::new("abcdef");
    assert_eq!(s.try_finish(), 0, "an unstarted run has nothing to finish");
    assert!(!s.is_finished());
    s.on_char('a');
    s.on_char('x');
    assert_eq!(s.try_finish(), 1, "refused: one mistake is open");
    assert!(!s.is_finished());
    s.on_backspace();
    s.on_char('b');
    assert_eq!(s.try_finish(), 0, "clean — it closes");
    assert!(s.is_finished());
    assert!(s.is_early_finish(), "ended by request, mid-text");
    assert_eq!(s.try_finish(), 0, "finishing twice is inert");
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

/// The race ghost (plan `improved-ui` M4) walks the log exactly as a
/// replay's cursor does: it stands on the first stroke not yet played,
/// misses included, and steps off the end once the log has played out.
#[test]
fn ghost_pos_stands_on_the_next_unplayed_stroke() {
    let keys = [(0.0, 4), (0.5, 5), (1.5, 6)];
    assert_eq!(ghost_pos(keys, -0.1), Some(4), "before the first");
    assert_eq!(ghost_pos(keys, 0.0), Some(5), "a stroke at 0.0 is in");
    assert_eq!(ghost_pos(keys, 1.49), Some(6), "the miss at 0.5 moved on");
    assert_eq!(ghost_pos(keys, 1.5), None, "the log has played out");
    assert_eq!(
        ghost_pos(std::iter::empty::<(f64, usize)>(), 9.9),
        None,
        "no log, no ghost"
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
fn progress_counts_keystrokes_and_only_correct_ones() {
    let mut s = Session::new("abcd");
    assert_eq!(s.progress(), 0.0);
    s.on_char('a');
    s.on_char('b');
    assert!((s.progress() - 0.5).abs() < f64::EPSILON);
    assert_eq!(Session::new("").progress(), 0.0, "empty text: no divide");

    // A wrong key that is still on the stack is not progress, even though the
    // cursor moved past it: the bar cannot fill on a dirty text.
    let mut s = Session::new("abcd");
    s.on_char('a');
    s.on_char('x');
    assert_eq!(s.pos(), 2, "the cursor moved");
    assert!(
        (s.progress() - 0.25).abs() < f64::EPSILON,
        "only the correct key counts: {}",
        s.progress()
    );
}

#[test]
fn restart_clears_per_char_markers() {
    let mut s = Session::new("ab");
    s.on_char('a');
    s.restart();
    assert_eq!(s.typed_at(0), None);
}

/// One keystroke of a replay script: a character, or backspace.
#[derive(Debug, Clone, Copy)]
enum Key {
    Ch(char),
    Back,
}

use Key::{Back, Ch};

/// The property the whole edit model exists to keep: replaying a script of
/// (character | backspace) keystrokes leaves typetrainer holding exactly the
/// text the same script leaves in a plain text editor.
///
/// Checked after *every* key, so a silent refusal anywhere fails immediately —
/// that was the old behaviour (a key at a gap was dropped, and backspace could
/// not cross a space, while a plain editor does both). Units are engine
/// keystrokes: one whitespace key writes a whole gap, so `typed_text` is one
/// character per keystroke, which is precisely the plain editor's buffer.
///
/// The one thing a plain editor allows that this engine does not is writing
/// past the end of its text: the target is fixed, so keys stop at its last
/// cell, and a finished run is a results screen rather than a buffer. Scripts
/// here stop with the run, which the last assertion enforces.
#[track_caller]
fn assert_replays_like_a_plain_editor(text: &str, keys: &[Key]) {
    let mut s = Session::new(text);
    let mut buf: Vec<char> = Vec::new();
    for (i, key) in keys.iter().enumerate() {
        match *key {
            Ch(c) => {
                buf.push(c);
                s.on_char(c);
            }
            Back => {
                buf.pop();
                s.on_backspace();
            }
        }
        let held: String = buf.iter().collect();
        assert_eq!(
            s.typed_text(),
            held,
            "key #{i} ({key:?}) diverged from a plain editor: {:?} != {held:?}",
            s.typed_text()
        );
        assert!(
            (0..s.pos()).all(|j| s.typed_at(j).is_some()),
            "every cell before the cursor must be written"
        );
        assert!(
            !s.is_finished() || i + 1 == keys.len(),
            "the script types past the end of the run"
        );
    }
}

fn keys_of(s: &str) -> Vec<Key> {
    s.chars().map(Ch).collect()
}

#[test]
fn a_clean_run_replays_exactly() {
    assert_replays_like_a_plain_editor("the quick brown", &keys_of("the quick brown"));
}

#[test]
fn a_typo_then_a_fix_replays_exactly() {
    assert_replays_like_a_plain_editor(
        "hi there you",
        &[
            Ch('h'),
            Ch('i'),
            Ch(' '),
            Ch('t'),
            Ch('h'),
            Ch('e'),
            Ch('x'), // missed 'r'
            Back,    // a plain editor: the x is gone
            Ch('r'),
            Ch('e'),
            Ch(' '),
            Ch('y'),
            Ch('o'),
            Ch('u'),
        ],
    );
}

#[test]
fn a_typo_then_keeping_going_replays_exactly() {
    // The case the old engine broke: it refused every key after the typo's
    // space, so the text could not even reach this state. The run stays open
    // here (the 'x' is still wrong) — see `counts_correct_and_incorrect_keystrokes`.
    assert_replays_like_a_plain_editor("hi there you", &keys_of("hi thexe you"));
}

#[test]
fn a_stray_key_at_a_gap_replays_exactly() {
    assert_replays_like_a_plain_editor("a\n\nb", &keys_of("ax b"));
}

#[test]
fn unsealing_a_gap_replays_exactly() {
    assert_replays_like_a_plain_editor(
        "one\n\ntwo",
        &[
            Ch('o'),
            Ch('n'),
            Ch('e'),
            Ch(' '), // one key for the whole paragraph gap
            Ch('t'),
            Back,
            Back, // and one key to take the gap back
            Ch('t'),
            Ch('w'),
            Ch('o'),
        ],
    );
}

#[test]
fn rewriting_a_sealed_word_replays_exactly() {
    // The target is longer than the script: the run is still live when the
    // user walks back through the space and writes a different word.
    assert_replays_like_a_plain_editor(
        "hi there you",
        &[
            Ch('h'),
            Ch('i'),
            Ch(' '),
            Ch('t'),
            Ch('h'),
            Ch('e'),
            Ch('r'),
            Ch('e'),
            Back,
            Back,
            Back,
            Back, // back through the space: "hi "
            Ch('w'),
            Ch('o'),
            Ch('r'),
            Ch('l'),
            Ch('d'),
        ],
    );
}

#[test]
fn a_line_break_seals_like_a_space_and_replays_exactly() {
    assert_replays_like_a_plain_editor(
        "two\nlines",
        &[
            Ch('t'),
            Ch('w'),
            Ch('o'),
            Ch('\n'), // Enter is a whitespace keystroke, not a swallowed key
            Ch('l'),
            Ch('i'),
            Ch('n'),
            Ch('e'),
            Ch('s'),
        ],
    );
}

#[test]
fn backspaces_past_the_start_replay_as_no_ops() {
    assert_replays_like_a_plain_editor("ab", &[Ch('a'), Back, Back, Back, Ch('b')]);
}
