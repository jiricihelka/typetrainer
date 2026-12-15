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
