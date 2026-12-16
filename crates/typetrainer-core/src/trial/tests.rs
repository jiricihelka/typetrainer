//! Unit tests for [`super::trial`].

use super::*;
use crate::corpus::{Metadata, TextEntry};

fn entry(text: &str, word_count: usize) -> TextEntry {
    TextEntry {
        meta: Metadata {
            id: "books/en/test".to_owned(),
            title: "Test".to_owned(),
            language: "en".to_owned(),
            category: "books".to_owned(),
            author: None,
            year: None,
            source: None,
            license: Some("cc0-1.0".to_owned()),
            tags: Vec::new(),
        },
        text: text.to_owned(),
        word_count,
        avg_word_len: 3.0,
    }
}

#[test]
fn short_text_is_returned_whole() {
    let text = "one two three";
    assert_eq!(paragraph_window(text, 60), text);
}

#[test]
fn window_cuts_only_on_blank_lines() {
    let text = "a b c\n\nd e f\n\ng h i";
    // target 4 words: second paragraph is needed, third is not.
    let window = paragraph_window(text, 4);
    assert_eq!(window, "a b c\n\nd e f");
    assert!(!window.contains("g h i"));
}

#[test]
fn text_without_paragraphs_never_splits() {
    let dense = "fn main() { loop { panic!(\"in a single paragraph\") } }";
    assert_eq!(paragraph_window(dense, 1), dense);
}

#[test]
fn whole_mode_takes_the_full_text() {
    let e = entry("a b\n\nc d", 4);
    let trial = build(&e, TrialMode::Whole, 1);
    assert_eq!(trial.text, "a b\n\nc d");
    assert_eq!(trial.text_id, "books/en/test");
    assert_eq!(trial.title, "Test");
}

#[test]
fn time_trial_mode_windows_the_text() {
    let e = entry("a b\n\nc d\n\ne f", 6);
    let trial = build(&e, TrialMode::TimeTrial { secs: 30 }, 2);
    assert_eq!(trial.text, "a b");
}

#[test]
fn mode_cycle_wraps_at_the_end() {
    let cycle = [
        TrialMode::Whole,
        TrialMode::TimeTrial { secs: 30 },
        TrialMode::TimeTrial { secs: 60 },
        TrialMode::TimeTrial { secs: 120 },
    ];
    for (i, mode) in cycle.iter().enumerate() {
        assert_eq!(mode.next(), cycle[(i + 1) % cycle.len()]);
    }
    assert_eq!(TrialMode::Whole.label(), "whole text");
    assert_eq!(TrialMode::TimeTrial { secs: 60 }.label(), "time 60s");
}

#[test]
fn paragraph_ranges_count_chars_and_skip_empty_runs() {
    assert_eq!(paragraph_ranges("ab\n\ncd"), vec![(0, 2), (4, 2)]);
    assert_eq!(paragraph_ranges("x\n\ny"), vec![(0, 1), (3, 1)]);
    assert_eq!(paragraph_ranges("solo"), vec![(0, 4)]);
    assert_eq!(paragraph_ranges(""), Vec::<(usize, usize)>::new());
    // A lone newline does not split: the run continues through it, and
    // the empty text yields no candidates at all.
    assert_eq!(paragraph_ranges("x\ny"), vec![(0, 3)]);
}

#[test]
fn whole_mode_offers_exactly_the_whole_text() {
    let slices = slice_candidates("ab\n\ncd", TrialMode::Whole, 1);
    assert_eq!(slices, [Slice { start: 0, len: 6 }]);
}

#[test]
fn band_slices_are_paragraph_runs_and_bounded() {
    // paragraphs "one" (0..3), "two" (5..8), "three" (10..15).
    let text = "one\n\ntwo\n\nthree";
    let all = slice_candidates(text, TrialMode::TimeTrial { secs: 30 }, 99);
    let starts: Vec<usize> = all.iter().map(|s| s.start).collect();
    assert_eq!(starts, [0, 0, 0, 5, 5, 10], "all six paragraph runs");
    // "one\n\ntwo" spans the separator: 0..8.
    assert!(all.contains(&Slice { start: 0, len: 8 }));
    // Band 3 keeps single paragraphs (8 chars) but no two-run: 0..8 is over.
    let tight = slice_candidates(text, TrialMode::TimeTrial { secs: 30 }, 3);
    assert_eq!(tight.len(), 3, "only the three single paragraphs");
}

#[test]
fn oversized_single_paragraph_is_kept_not_cut() {
    let text = "x".repeat(500);
    let band = slice_candidates(&text, TrialMode::TimeTrial { secs: 30 }, 10);
    assert_eq!(band, [Slice { start: 0, len: 500 }]);
}

#[test]
fn slice_end_never_trails_into_blank_lines() {
    let text = "ab\n\n\n\ncd"; // blank-run between paragraphs
    let band = slice_candidates(text, TrialMode::TimeTrial { secs: 30 }, 99);
    for s in &band {
        let cut = s.cut(text);
        assert!(!cut.ends_with('\n'), "trailing newline in {s:?}");
    }
}

#[test]
fn build_slice_cuts_text_and_carries_the_offset() {
    let e = entry("a b\n\nc d\n\ne f", 6);
    // "c d" starts after "a b" (3 chars) and the "\n\n" separator (2).
    let trial = build_slice(
        &e,
        TrialMode::TimeTrial { secs: 60 },
        Slice { start: 5, len: 3 },
    );
    assert_eq!(trial.text, "c d");
    assert_eq!(trial.start, 5);
    assert_eq!(trial.mode, TrialMode::TimeTrial { secs: 60 });
    // Legacy build stays offset-free.
    assert_eq!(build(&e, TrialMode::Whole, 1).start, 0);
}
