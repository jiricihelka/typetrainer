//! Unit tests for [`super::context`] — attribution rebuilt from
//! `(text, keys)`, never from hand-typed contexts.

use super::*;
use crate::history::KeyRecord;

#[test]
fn static_context_neighbors_and_word() {
    let text = "the quick brown";
    let q = static_context(text, 4).expect("the 'q' of quick");
    assert_eq!(q.target, 'q');
    assert_eq!(q.before, [Some('e'), Some(' ')]);
    assert_eq!(q.after, Some('u'));
    assert_eq!(q.word, "quick");
    // Mid-word sees both neighbors inside the word.
    let u = static_context(text, 5).expect("the 'u'");
    assert_eq!(u.before, [Some(' '), Some('q')]);
    assert_eq!(u.word, "quick");
    // Text edges clip instead of wrapping.
    let t = static_context(text, 0).expect("first char");
    assert_eq!(t.before, [None, None]);
    let n = static_context(text, 14).expect("last char");
    assert_eq!(n.after, None);
    assert_eq!(n.word, "brown");
}

#[test]
fn static_context_whitespace_gets_an_empty_word() {
    let space = static_context("hi there", 2).expect("the space");
    assert_eq!(space.target, ' ');
    assert_eq!(space.word, "");
    assert_eq!(static_context("hi there", 3).expect("t").word, "there");
}

#[test]
fn static_context_rejects_only_out_of_range() {
    assert_eq!(static_context("qu", 5), None);
    assert_eq!(static_context("", 0), None);
    assert!(static_context("qu", 1).is_some());
}

#[test]
fn static_contexts_matches_the_one_off_api() {
    // Multi-paragraph, and a newline inside the char view — the corpus
    // keeps real text shapes (AGENTS render-fixture lesson, same spirit).
    let text = "qu\n\nthe quick\nbrown fox";
    let bulk = static_contexts(text);
    assert_eq!(bulk.len(), text.chars().count());
    for (i, got) in bulk.iter().enumerate() {
        let one = static_context(text, i).expect("index inside the text");
        assert_eq!(*got, one, "index {i}");
    }
}

fn keys(items: &[(f64, usize, bool, Option<char>)]) -> Vec<KeyRecord> {
    items
        .iter()
        .map(|&(at, pos, ok, typed)| {
            if ok {
                KeyRecord::correct(at, pos)
            } else {
                KeyRecord::wrong(at, pos, typed.expect("misses store typed"))
            }
        })
        .collect()
}

#[test]
fn attribution_rebuilds_fields_across_backspaces() {
    // "ab cd": miss 'b' (pressed 'x'), backspace (unlogged), retry, space
    // seal at the run start, then 'c'.
    let text = "ab cd";
    let log = keys(&[
        (1.0, 0, true, None),
        (1.4, 1, false, Some('x')),
        (2.0, 1, true, None),
        (2.3, 2, true, None),
        (2.9, 3, true, None),
    ]);
    let ctxs = contexts(text, &log);
    assert_eq!(ctxs.len(), 5, "every logged keystroke, revisits included");

    let (first, miss, retry, space, c) = (&ctxs[0], &ctxs[1], &ctxs[2], &ctxs[3], &ctxs[4]);
    assert!(first.ok() && !miss.ok() && retry.ok());
    assert_eq!(miss.typed, 'x', "pressed char from the failure entry");
    assert_eq!(retry.typed, 'b', "a hit implies the target");

    assert_eq!(first.since_error, u8::MAX, "nothing failed before the 1st");
    assert_eq!(
        miss.since_error,
        u8::MAX,
        "the chain breaks *after* the failure"
    );
    assert_eq!(retry.since_error, 0, "the previous keystroke failed");
    assert_eq!(space.since_error, 1, "one clean key since the failure");

    assert_eq!(first.latency, None, "no previous key at trial start");
    assert!((miss.latency.expect("delta") - 0.4).abs() < 1e-9);
    assert_eq!(miss.index, 1);
    assert_eq!(miss.word, "ab");
    assert_eq!(space.word, "", "the space run is not a word");
    assert_eq!(c.word, "cd");
    assert_eq!(c.before, [Some('b'), Some(' ')]);
}

#[test]
fn since_error_chain_counts_caps_and_resets() {
    // 300 clean keys, one failure, 255 clean keys: the tail saturates at
    // 254 and never aliases the 255 "none" sentinel.
    let text = "a".repeat(556);
    let mut items = Vec::new();
    for i in 0..300 {
        items.push((i as f64, i, true, None));
    }
    items.push((300.0, 300, false, Some('z')));
    for i in 301..556 {
        items.push((i as f64, i, true, None));
    }
    let ctxs = contexts(&text, &keys(&items));
    assert_eq!(ctxs[0].since_error, u8::MAX);
    assert_eq!(ctxs[301].since_error, 0, "right after the failure");
    assert_eq!(ctxs[302].since_error, 1);
    assert_eq!(
        ctxs[304].since_error, 3,
        "still inside the stumbling window"
    );
    let last = ctxs.last().expect("non-empty");
    assert_eq!(last.since_error, 254, "saturates below the sentinel");
}

#[test]
fn out_of_range_positions_are_skipped_not_fatal() {
    // Corrupt line (or edited text): the bogus key leaves no context but
    // does advance the latency clock; the error chain ignores it.
    let log = keys(&[
        (1.0, 0, true, None),
        (2.0, 99, false, Some('q')),
        (2.5, 1, true, None),
    ]);
    let ctxs = contexts("ab", &log);
    assert_eq!(ctxs.len(), 2);
    assert_eq!(ctxs[1].index, 1);
    assert!((ctxs[1].latency.expect("kept ticking") - 0.5).abs() < 1e-9);
    assert_eq!(
        ctxs[1].since_error,
        u8::MAX,
        "an outcome we cannot see must not reset the chain"
    );
}

#[test]
fn clock_skew_clamps_negative_gaps_to_zero() {
    let log = keys(&[(1.0, 0, true, None), (0.5, 1, true, None)]);
    let ctxs = contexts("ab", &log);
    assert_eq!(ctxs[1].latency, Some(0.0), "never a negative latency");
}

#[test]
fn static_ctx_splits_off_the_run_time_fields() {
    let log = keys(&[(1.0, 1, false, Some('x'))]);
    let ctx = contexts("qu", &log).remove(0);
    let s = ctx.static_ctx();
    assert_eq!(s.target, 'u');
    assert_eq!(s.before, [None, Some('q')]);
    assert_eq!(s.word, "qu");
    assert_eq!(s.index, 1);
}

#[test]
fn index_in_word_counts_from_the_word_start() {
    let text = "re do";
    assert_eq!(static_context(text, 0).expect("r").index_in_word, Some(0));
    assert_eq!(static_context(text, 1).expect("e").index_in_word, Some(1));
    assert_eq!(static_context(text, 2).expect("space").index_in_word, None);
    assert_eq!(static_context(text, 3).expect("d").index_in_word, Some(0));
    assert_eq!(static_context(text, 4).expect("o").index_in_word, Some(1));
    // The word-length horizon the field exists for: distance to the end.
    let last = static_context("quick", 4).expect("k");
    let from_end = last.word.chars().count() - 1 - last.index_in_word.expect("in a word");
    assert_eq!(from_end, 0, "the last letter is zero from the end");
    // Char units, not bytes — accents count as one step.
    assert_eq!(
        static_context("héllo", 2).expect("l").index_in_word,
        Some(2)
    );
}

#[test]
fn attribution_carries_index_in_word() {
    let keys = vec![KeyRecord::correct(0.1, 0), KeyRecord::wrong(0.5, 1, 'x')];
    let ctxs = contexts("ab cd", &keys);
    assert_eq!(ctxs[0].index_in_word, Some(0), "a is first in ab");
    assert_eq!(
        ctxs[1].index_in_word,
        Some(1),
        "b is second even when missed"
    );
    assert_eq!(
        ctxs[0].static_ctx().index_in_word,
        Some(0),
        "the pure-text part carries it too"
    );
}
