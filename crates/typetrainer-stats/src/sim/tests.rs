//! Unit tests for [`super::sim`] — the exact v1 transfer values and the
//! kernel properties the pipeline relies on.

use super::*;
use crate::situation::Situation;

fn sit(prev: Option<char>, target: char) -> Situation {
    Situation { prev, target }
}

fn simq(a: Situation, b: Situation) -> f64 {
    sim_situations(&a, &b, &KeyboardProfile::default_us(), 0.0)
}

#[test]
fn v1_exact_transfer_values() {
    let qu = sit(Some('q'), 'u');
    let eps = 1e-6;
    assert!(
        (simq(qu, qu) - 1.0).abs() < eps,
        "same digraph is self-sim 1"
    );
    assert!(
        (simq(qu, sit(Some('x'), 'u')) - 2.0 / 3.0).abs() < eps,
        "same target, other prev: ⅔"
    );
    assert!(
        (simq(qu, sit(Some('q'), 'U')) - 2.0 / 3.0).abs() < eps,
        "same letter other case, same prev: ⅔"
    );
    assert!(
        (simq(qu, sit(Some('q'), 'z')) - 1.0 / 3.0).abs() < eps,
        "same prev only: ⅓"
    );
    assert!(
        simq(qu, sit(Some('z'), 'x')).abs() < eps,
        "nothing shared: 0"
    );
    assert!(
        (simq(sit(None, 'q'), sit(Some('e'), 'q')) - 2.0 / 3.0).abs() < eps,
        "word-start ∅ is just another prev bucket"
    );
}

#[test]
fn kernel_is_symmetric_bounded_and_unit() {
    let profile = KeyboardProfile::default_us();
    let cases = [
        sit(Some('q'), 'u'),
        sit(None, 'q'),
        sit(Some('t'), 't'),
        sit(Some('€'), '€'),
        sit(Some('\n'), 'a'),
    ];
    for w in [0.0, 0.4, 1.0] {
        for a in cases {
            let ra = sim_features(&a, &profile, w);
            assert!(
                (sim(&ra, &ra) - 1.0).abs() < 1e-5,
                "self-sim 1 at kbd weight {w}: {}",
                sim(&ra, &ra)
            );
            for b in cases {
                let rb = sim_features(&b, &profile, w);
                let s = sim(&ra, &rb);
                assert!((0.0..=1.0 + 1e-6).contains(&s), "bounded at {w}: {s}");
                assert!((s - sim(&rb, &ra)).abs() < 1e-6, "symmetric at {w}");
            }
        }
    }
}

#[test]
fn keyboard_weight_moves_credit_to_physical_similarity() {
    let profile = KeyboardProfile::default_us();
    // `f|g` and `d|f`: both same-hand left-index rolls, letter-disjoint.
    let fg = sit(Some('f'), 'g');
    let df = sit(Some('d'), 'f');
    assert!(
        sim_situations(&fg, &df, &profile, 0.0) < 1e-6,
        "letter-only kernel sees nothing"
    );
    let with_kbd = sim_situations(&fg, &df, &profile, 0.5);
    assert!(
        with_kbd > 0.1,
        "keyboard dims recognize the roll: {with_kbd}"
    );

    // Same-finger reuse transfers: `g|h` (L-idx → R-idx) vs `e|w`
    // (L-mid → L-ring, both left hand, adjacent rows) — hand pair shared.
    let gh = sit(Some('g'), 'h');
    let ew = sit(Some('e'), 'w');
    assert!(
        sim_situations(&gh, &ew, &profile, 0.5)
            < sim_situations(&gh, &sit(Some('f'), 'h'), &profile, 0.5),
        "sharing more keyboard structure scores higher"
    );
}

#[test]
fn unknown_chars_share_the_other_buckets() {
    let profile = KeyboardProfile::default_us();
    let euro = sit(Some('€'), '€');
    let pound = sit(Some('£'), '£');
    assert!(sim_situations(&euro, &pound, &profile, 0.0) > 0.9);
}
