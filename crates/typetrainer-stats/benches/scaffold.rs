//! Bench harness smoke target — replaced by the real benches in M3
//! (`identify_corpus`, `sim_call`, `score_slices`). Pinned nightly via
//! `#![feature(test)]` ⇒ zero new dependencies (criterion rejected:
//! lockfile churn for no signal, see plan `practice-stats`).
#![feature(test)]

extern crate test;

#[bench]
fn black_box_baseline(b: &mut test::Bencher) {
    b.iter(|| test::black_box(1_u64));
}
