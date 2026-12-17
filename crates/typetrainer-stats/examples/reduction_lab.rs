//! The reproducible reduction decision table:
//! `cargo run -p typetrainer-stats --example reduction_lab`.
//!
//! Reproduces the numbers behind the v1 `identify`+`sim` decision in
//! `agents/plans/practice-stats.md` and `doc/practice-stats.md` — rerun
//! after any tuning change to real logs (post-merge protocol).

use typetrainer_stats::keyboard::KeyboardProfile;
use typetrainer_stats::reduction_lab::{LabConfig, format_table, run};

fn main() {
    let profile = KeyboardProfile::default_us();
    let cfg = LabConfig::lab();
    println!(
        "planted-weakness lab — seed {}, {} texts × {} chars, {} keystrokes, \
         {} weak digraphs, k={}",
        cfg.seed, cfg.texts, cfg.chars, cfg.events, cfg.weak, cfg.k
    );
    print!("{}", format_table(&run(&profile, &cfg)));
    println!(
        "\nv1 ships `digraph (v1)`: highest discrimination per situation, \
         coherent buckets, a few hundred situations. Rejected: target-only \
         (precision), lowered (case-blind), finger-pair (blind to word \
         start), trigraph (needs a Situation type revision — see the plan)."
    );
}
