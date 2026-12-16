//! Unit tests for [`super`] — fast profile inside `cargo test`, heavy
//! sweep `#[ignore]`d (the example prints the same table).

use super::*;

fn rows() -> Vec<LabRow> {
    run(&KeyboardProfile::default_us(), &LabConfig::fast())
}

const TARGET: usize = 0;
const LOWERED: usize = 1;
const FINGER: usize = 2;
const DIGRAPH: usize = 3;
const DIGRAPH_KBD: usize = 4;

#[test]
fn lab_is_deterministic() {
    assert_eq!(rows(), rows(), "same seed, same table — bit for bit");
}

#[test]
fn reductions_order_by_granularity() {
    let r = rows();
    assert!(
        r[TARGET].n_sit < r[LOWERED].n_sit && r[LOWERED].n_sit < r[DIGRAPH].n_sit,
        "fewer context distinctions ⇒ fewer situations: {:?}",
        r.iter().map(|x| (x.name, x.n_sit)).collect::<Vec<_>>()
    );
    assert!(
        r[FINGER].n_sit <= 100,
        "finger pairs over ten fingers: {}",
        r[FINGER].n_sit
    );
    assert_eq!(
        r[DIGRAPH_KBD].n_sit, r[DIGRAPH].n_sit,
        "kbd is a sim knob, not a reduction"
    );
}

#[test]
fn digraph_outdiscriminates_the_coarser_reductions() {
    let r = rows();
    assert!(
        r[DIGRAPH].precision > r[TARGET].precision,
        "target-only buckets smear planted mass with clean contexts: {:?} vs {:?}",
        r[DIGRAPH].precision,
        r[TARGET].precision
    );
    assert!(
        r[DIGRAPH].coverage >= r[TARGET].coverage,
        "digraph must find at least the planted mass target-only finds"
    );
}

#[test]
fn planted_weakness_is_found() {
    let d = rows()[DIGRAPH];
    // Coverage is a *mass* fraction: with uneven digraph frequencies the
    // top-k can legitimately hold most planted mass even with k < weak.
    // What matters: it finds a solid majority, and does so precisely.
    assert!(d.coverage >= 0.5, "coverage {}", d.coverage);
    assert!(
        d.precision >= 0.75,
        "top-k is mostly planted mass: {}",
        d.precision
    );
}

#[test]
fn v1_buckets_are_coherent() {
    let d = rows()[DIGRAPH];
    assert!(
        d.coherence >= 1.0,
        "members feel at least alike: {}",
        d.coherence
    );
}

#[test]
fn kbd_variant_same_space_different_kernel() {
    let r = rows();
    assert_eq!(
        r[DIGRAPH_KBD].precision, r[DIGRAPH].precision,
        "same buckets, same scores"
    );
    assert_ne!(
        r[DIGRAPH_KBD].coherence, r[DIGRAPH].coherence,
        "kbd dims change what coherence means"
    );
}

/// The heavy sweep: four seeds at the table profile. Prints the tables
/// used in plan and doc; `cargo test -- --ignored --nocapture`.
#[test]
#[ignore = "heavy: 4 seeds × 40k keystrokes — prints the decision tables"]
fn heavy_sweep_prints_the_decision_tables() {
    for seed in [1, 7, 0x5EED, 99] {
        let cfg = LabConfig {
            seed,
            ..LabConfig::lab()
        };
        let rows = run(&KeyboardProfile::default_us(), &cfg);
        println!("seed {seed}\n{}", format_table(&rows));
        assert!(
            rows[DIGRAPH].coverage >= 0.5 && rows[DIGRAPH].precision >= 0.7,
            "v1 must hold across seeds"
        );
    }
}

fn feed_attempt(id: &str, finished_at: i64) -> crate::history::Attempt {
    use crate::history::{KeyRecord, ModeTag};
    crate::history::Attempt {
        finished_at,
        text_id: id.to_owned(),
        mode: ModeTag::Whole,
        start: 0,
        len: 6,
        dur_s: 3.5,
        wpm: 41.2,
        acc: 0.9,
        keys: vec![KeyRecord::wrong(1.25, 2, 'x'), KeyRecord::correct(2.0, 3)],
    }
}

#[test]
fn feed_round_trips_log_and_texts() {
    let attempts = vec![
        feed_attempt("t/one", 100),
        feed_attempt("t/gone", 200),
        feed_attempt("t/one", 300),
    ];
    let texts = [("t/one", "aa bb\n\ncc dd")];
    let (src, summary) = encode_feed(&attempts, 999, |id| {
        texts
            .iter()
            .find(|(i, _)| *i == id)
            .map(|(_, t)| (*t).to_owned())
    });
    assert_eq!(summary.texts, 1, "each referenced text embedded once");
    assert_eq!(summary.attempts, 3);
    assert_eq!(summary.missing, vec!["t/gone".to_owned()]);

    let feed = parse_feed(&src);
    assert_eq!(feed.exported_at, 999);
    assert_eq!(
        feed.texts,
        vec![("t/one".to_owned(), "aa bb\n\ncc dd".to_owned())]
    );
    assert_eq!(feed.attempts, attempts, "records survive bit-exactly");

    // Forward-compat rule (same as the history codec): unknown kinds,
    // garbage and blank lines are skipped, never fatal.
    let mut mixed = src.clone();
    mixed.push_str("{\"kind\":\"future\",\"x\":1}\nnot json\n\n");
    assert_eq!(parse_feed(&mixed), feed);
}
