//! Unit tests for [`super::trial`].

use super::*;
use crate::corpus::{Metadata, SliceNode, TextEntry};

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
            slices: Vec::new(),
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
fn whole_mode_windows_to_the_word_budget() {
    let e = entry("a b\n\nc d\n\ne f", 6);
    let short = build(&e, TrialMode::Whole, 1);
    assert_eq!(short.text, "a b", "no trial is an uncut long text");
    let full = build(&e, TrialMode::Whole, 60);
    assert_eq!(
        full.text, "a b\n\nc d\n\ne f",
        "under the window: the whole text"
    );
    assert_eq!(full.text_id, "books/en/test");
    assert_eq!(full.title, "Test");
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
    assert_eq!(TrialMode::Whole.label(), "whole run");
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
fn whole_mode_offers_every_run_fitting_the_budget() {
    // paragraphs "ab" (0..2) and "cd" (4..6): a 2-word budget fits both.
    let slices = slice_candidates("ab\n\ncd", TrialMode::Whole, 0, 2);
    assert_eq!(
        slices,
        [
            Slice {
                start: 0,
                len: 2,
                words: 1
            },
            Slice {
                start: 0,
                len: 6,
                words: 2
            },
            Slice {
                start: 4,
                len: 2,
                words: 1
            },
        ]
    );
    // A 1-word budget cannot span the paragraphs, so the whole text is not a
    // candidate at all: a long text is always cut down.
    let tight = slice_candidates("ab\n\ncd", TrialMode::Whole, 0, 1);
    assert_eq!(
        tight,
        [
            Slice {
                start: 0,
                len: 2,
                words: 1
            },
            Slice {
                start: 4,
                len: 2,
                words: 1
            }
        ]
    );
}

#[test]
fn whole_mode_never_yields_an_uncut_text() {
    // 8 paragraphs of 30 words: nothing near the 60-word budget is the whole text.
    let para = "lorem ipsum dolor sit amet ".repeat(6);
    let text = vec![para.clone(); 8].join("\n\n");
    let total = text.chars().count();
    let slices = slice_candidates(&text, TrialMode::Whole, 0, 60);
    assert!(
        slices.len() > 8,
        "runs, not just paragraphs: {}",
        slices.len()
    );
    for s in &slices {
        assert!(
            s.words <= 60,
            "a {}-word run overshoots the budget",
            s.words
        );
        assert!(s.len < total, "slice {s:?} is the uncut text");
    }
    // And every paragraph is reachable: each start position contributes a run.
    let starts: Vec<usize> = slices.iter().map(|s| s.start).collect();
    assert_eq!(
        starts.iter().filter(|&&x| x == 0).count(),
        2,
        "one and two paragraphs"
    );
}

#[test]
fn budget_picks_paragraph_runs_near_the_target() {
    // Twelve 10-word paragraphs, target 30: the fullest runs per start are 30.
    let para = "word ".repeat(10);
    let text = vec![para; 12].join("\n\n");
    let slices = slice_candidates(&text, TrialMode::Whole, 0, 30);
    let best = slices.iter().map(|s| s.words).max().expect("candidates");
    assert_eq!(best, 30, "a run fills the budget exactly");
    let per_start = slices.iter().filter(|s| s.start == 0).count();
    assert_eq!(per_start, 3, "runs of 10, 20 and 30 words from paragraph 0");
}

#[test]
fn whole_mode_keeps_an_oversized_paragraph_whole() {
    let text = "x ".repeat(500); // 500 words, one paragraph
    let slices = slice_candidates(&text, TrialMode::Whole, 0, 10);
    assert_eq!(slices.len(), 1, "a paragraph is the atom: never split");
    assert_eq!(slices[0].words, 500);
}

#[test]
fn slice_words_agree_with_the_cut_text() {
    // Multi-paragraph, with a blank run and a trailing gap: the shapes real
    // corpus texts have.
    let text = "one two three\n\n\n\nfour\nfive\n\n  six  \n\n";
    for mode in [TrialMode::Whole, TrialMode::TimeTrial { secs: 30 }] {
        for s in slice_candidates(text, mode, 99, 2) {
            assert_eq!(
                s.words,
                s.cut(text).split_whitespace().count(),
                "word count of {s:?}"
            );
        }
    }
}

#[test]
fn band_slices_are_paragraph_runs_and_bounded() {
    // paragraphs "one" (0..3), "two" (5..8), "three" (10..15).
    let text = "one\n\ntwo\n\nthree";
    let all = slice_candidates(text, TrialMode::TimeTrial { secs: 30 }, 99, 999);
    let starts: Vec<usize> = all.iter().map(|s| s.start).collect();
    assert_eq!(starts, [0, 0, 0, 5, 5, 10], "all six paragraph runs");
    // "one\n\ntwo" spans the separator: 0..8.
    assert!(
        all.contains(&Slice {
            start: 0,
            len: 8,
            words: 2
        }),
        "the two-paragraph run spans the separator"
    );
    // Band 3 keeps single paragraphs (8 chars) but no two-run: 0..8 is over.
    let tight = slice_candidates(text, TrialMode::TimeTrial { secs: 30 }, 3, 999);
    assert_eq!(tight.len(), 3, "only the three single paragraphs");
}

#[test]
fn oversized_single_paragraph_is_kept_not_cut() {
    let text = "x".repeat(500);
    let band = slice_candidates(&text, TrialMode::TimeTrial { secs: 30 }, 10, 1);
    assert_eq!(
        band,
        [Slice {
            start: 0,
            len: 500,
            words: 1
        }]
    );
}

#[test]
fn slice_end_never_trails_into_blank_lines() {
    let text = "ab\n\n\n\ncd"; // blank-run between paragraphs
    let band = slice_candidates(text, TrialMode::TimeTrial { secs: 30 }, 99, 999);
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
        Slice {
            start: 5,
            len: 3,
            words: 2,
        },
    );
    assert_eq!(trial.text, "c d");
    assert_eq!(trial.start, 5);
    assert_eq!(trial.mode, TrialMode::TimeTrial { secs: 60 });
    // Legacy build stays offset-free.
    assert_eq!(build(&e, TrialMode::Whole, 60).start, 0);
}

fn tree(json: &str) -> Vec<SliceNode> {
    serde_json::from_str(json).expect("test tree parses")
}

/// "ab c\n\nde\n\nfgh" (13 chars) with two chapters: `C1` covers
/// `"ab c\n\nde"` (children `C1P1` = "ab c", `C1P2` = "de"), `C2` = "fgh".
const NAMED_TEXT: &str = "ab c\n\nde\n\nfgh";

fn named_tree() -> Vec<SliceNode> {
    tree(
        r#"[{"name":"C1","start":0,"len":8,"slices":[
             {"name":"C1P1","start":0,"len":4},{"name":"C1P2","start":6,"len":2}]},
           {"name":"C2","start":10,"len":3}]"#,
    )
}

fn ranges(cands: &[Slice]) -> Vec<(usize, usize)> {
    cands.iter().map(|s| (s.start, s.len)).collect()
}

#[test]
fn named_offers_every_node_and_sibling_join_once() {
    let cands = named_candidates(NAMED_TEXT, &named_tree(), TrialMode::Whole, usize::MAX, 99);
    // C1 (0..8) and the C1P1–C1P2 join span the same text: one candidate.
    assert_eq!(
        ranges(&cands),
        [
            (0, 8),  // C1
            (0, 13), // C1 – C2, the root join
            (10, 3), // C2
            (0, 4),  // C1P1
            (6, 2),  // C1P2
        ]
    );
}

#[test]
fn named_joins_never_cross_to_cousins() {
    let t = tree(
        r#"[{"name":"C1","start":0,"len":8,"slices":[
             {"name":"C1P1","start":0,"len":4},{"name":"C1P2","start":6,"len":2}]},
           {"name":"C2","start":10,"len":3,"slices":[
             {"name":"C2P1","start":10,"len":3}]}]"#,
    );
    let got = ranges(&named_candidates(
        NAMED_TEXT,
        &t,
        TrialMode::Whole,
        usize::MAX,
        99,
    ));
    assert!(!got.contains(&(6, 7)), "C1P2 – C2P1 spans a chapter edge");
    assert!(got.contains(&(10, 3)), "C2P1 equals C2: still offered once");
}

#[test]
fn named_budget_breaks_joins_and_keeps_lone_oversized_nodes() {
    // One-word budget: C1 (3 words) and C1P1 (2) stay as lone atoms, but
    // every join overshoots and breaks (plan `named-slices`).
    let got = ranges(&named_candidates(
        NAMED_TEXT,
        &named_tree(),
        TrialMode::Whole,
        usize::MAX,
        1,
    ));
    assert_eq!(got, [(0, 8), (10, 3), (0, 4), (6, 2)]);
    assert!(
        !got.contains(&(0, 13)),
        "the C1 – C2 join must break at the budget"
    );
    // Time mode measures the span in chars instead: 6 does not reach the
    // 8-char child join nor the 13-char root join.
    let band = ranges(&named_candidates(
        NAMED_TEXT,
        &named_tree(),
        TrialMode::TimeTrial { secs: 30 },
        6,
        999,
    ));
    assert_eq!(band, [(0, 8), (10, 3), (0, 4), (6, 2)]);
}

#[test]
fn named_join_words_count_the_gap_text_too() {
    // Joined runs cover the gap between the siblings, so its words count.
    let t = tree(r#"[{"name":"A","start":0,"len":2},{"name":"B","start":10,"len":3}]"#);
    let cands = named_candidates(NAMED_TEXT, &t, TrialMode::Whole, usize::MAX, 99);
    let join = cands
        .iter()
        .find(|s| s.start == 0 && s.len == 13)
        .expect("the A – B join");
    assert_eq!(join.words, 4, "ab | c de | fgh — gap words counted");
}

#[test]
fn texts_without_a_tree_offer_the_whole_text_once() {
    let cands = named_candidates("a b\n\nc d", &[], TrialMode::Whole, usize::MAX, 99);
    assert_eq!(cands.len(), 1);
    assert_eq!((cands[0].start, cands[0].len, cands[0].words), (0, 8, 4));
    let nothing = named_candidates("", &[], TrialMode::Whole, usize::MAX, 99);
    assert!(
        nothing.is_empty(),
        "no characters, no candidates: {nothing:?}"
    );
}

#[test]
fn labels_resolve_from_ranges_against_the_tree() {
    let t = named_tree();
    assert_eq!(
        resolve_slice_label(&t, 0, 8).as_deref(),
        Some("C1"),
        "a range equal to a node names the node, not its children's join"
    );
    assert_eq!(resolve_slice_label(&t, 6, 2).as_deref(), Some("C1P2"));
    assert_eq!(
        resolve_slice_label(&t, 0, 13).as_deref(),
        Some("C1 – C2"),
        "a join of contiguous siblings"
    );
    assert_eq!(resolve_slice_label(&t, 2, 2), None, "a hand-made range");
    assert_eq!(resolve_slice_label(&[], 0, 5), None, "no tree, no name");
}

#[test]
fn build_slice_labels_named_ranges() {
    let mut e = entry(NAMED_TEXT, 4);
    e.meta.slices = named_tree();
    let named = build_slice(
        &e,
        TrialMode::Whole,
        Slice {
            start: 10,
            len: 3,
            words: 1,
        },
    );
    assert_eq!(named.slice_label.as_deref(), Some("C2"));
    let joined = build_slice(
        &e,
        TrialMode::Whole,
        Slice {
            start: 0,
            len: 13,
            words: 4,
        },
    );
    assert_eq!(joined.slice_label.as_deref(), Some("C1 – C2"));
    let odd = build_slice(
        &e,
        TrialMode::Whole,
        Slice {
            start: 2,
            len: 2,
            words: 1,
        },
    );
    assert_eq!(odd.slice_label, None, "legacy ranges stay unnamed");
    assert_eq!(build(&e, TrialMode::Whole, 60).slice_label, None);
}
