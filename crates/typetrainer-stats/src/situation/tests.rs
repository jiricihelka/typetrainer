//! Unit tests for [`super::situation`] — the v1 reduction and interning.

use super::*;
use crate::context::{StaticContext, TrialContext};

fn ctx(before: [Option<char>; 2], target: char, word: &str) -> StaticContext<'_> {
    StaticContext {
        target,
        before,
        after: None,
        word,
        index_in_word: (!word.is_empty()).then_some(1),
        index: 1,
    }
}

#[test]
fn identify_v1_is_the_digraph() {
    let profile = KeyboardProfile::default_us();
    let s = identify(&ctx([Some('e'), Some('q')], 'u', "qu"), &profile);
    assert_eq!(
        s,
        Situation {
            prev: Some('q'),
            target: 'u'
        },
        "before[1] is the immediate predecessor"
    );
    assert_eq!(s.to_string(), "qu");
    let edge = identify(&ctx([Some('q'), None], 'u', "qu"), &profile);
    assert_eq!(edge.prev, None, "a hole at before[1] is the edge");
    assert_eq!(edge.to_string(), "\u{b7}u", "∅ renders as a middle dot");
}

#[test]
fn identify_folds_prev_case_but_not_target() {
    let profile = KeyboardProfile::default_us();
    let upper_prev = identify(&ctx([None, Some('Q')], 'u', "Qu"), &profile);
    let lower_prev = identify(&ctx([None, Some('q')], 'u', "qu"), &profile);
    assert_eq!(upper_prev, lower_prev, "prev is lowercased");
    let upper_target = identify(&ctx([None, Some('q')], 'U', "qU"), &profile);
    assert_ne!(upper_target, lower_prev, "target keeps its case");
}

#[test]
fn identify_collapses_whitespace_and_edges_to_empty_prev() {
    let profile = KeyboardProfile::default_us();
    let after_space = identify(&ctx([Some('e'), Some(' ')], 'q', "qu"), &profile);
    let text_start = identify(&ctx([None, None], 'q', "qu"), &profile);
    assert_eq!(after_space, text_start, "both are the ∅|q situation");
}

#[test]
fn importance_double_weights_stumbling_failures() {
    let stumbling = |since_error| {
        let tc = TrialContext {
            target: 'q',
            typed: 'x',
            before: [None, Some('a')],
            after: None,
            since_error,
            latency: None,
            at: 1.0,
            word: String::new(),
            index_in_word: None,
            index: 1,
        };
        importance(&tc, false)
    };
    assert_eq!(stumbling(0), 2.0, "failed right after a failure");
    assert_eq!(stumbling(3), 2.0, "inside the stumbling window");
    assert_eq!(stumbling(4), 1.0, "out of it again");
    assert_eq!(
        stumbling(u8::MAX),
        1.0,
        "no earlier failure is not stumbling"
    );
    let hit = TrialContext {
        target: 'q',
        typed: 'q',
        before: [None, Some('a')],
        after: None,
        since_error: 0,
        latency: None,
        at: 1.0,
        word: String::new(),
        index_in_word: None,
        index: 1,
    };
    assert_eq!(importance(&hit, true), 1.0, "success weighs 1");
}

#[test]
fn interning_is_dense_and_stable() {
    let mut store = Situational::new();
    assert!(store.is_empty());
    let a = store.intern(Situation {
        prev: Some('q'),
        target: 'u',
    });
    let b = store.intern(Situation {
        prev: None,
        target: 'z',
    });
    assert_eq!(
        store.intern(Situation {
            prev: Some('q'),
            target: 'u',
        }),
        a,
        "same situation, same id"
    );
    assert_ne!(a, b);
    assert_eq!(store.len(), 2);
    assert_eq!(store.get(a).expect("interned").target, 'u');
    assert_eq!(store.get(b).expect("interned").prev, None);
    assert_eq!(store.get(99), None, "unknown ids stay unknown");
    assert_eq!(store.all().len(), 2);
}
