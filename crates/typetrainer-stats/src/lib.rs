//! typetrainer statistics: attempt history, situation attribution and the
//! weakness/speed model behind practice selection.
//!
//! Pure crate (mirroring `typetrainer-core`'s contract): no file I/O and no
//! wall-clock reads — every decay, rate and recency factor is a function of
//! explicit `now_secs` parameters, and persistence is a pure string↔record
//! JSONL codec. The TUI owns paths, files and the clock.
//!
//! The crate deliberately does **not** depend on `typetrainer-core`: it
//! takes `&str` texts and its own key-record types, so attribution, both
//! model layers and the scoring pipeline are testable without the engine
//! (core appears only as a dev-dependency in tests that drive real
//! `Session`s).

// i64 -> f64 casts feed derived event clocks only; precision loss would
// need sub-microsecond resolution on epoch-scale timestamps to matter.
#![allow(clippy::cast_precision_loss)]
// φ rows are f32 by design (SIMD dot products): the f64 -> f32 narrowing
// of feature weights is precision-only and bounded (values in 0..=1).
#![allow(clippy::cast_possible_truncation)]

pub mod aggregate;
pub mod attribution;
pub mod context;
pub mod history;
pub mod keyboard;
pub mod model;
pub mod reduction_lab;
pub mod score;
pub mod series;
pub mod sim;
pub mod situation;
pub mod slice_metrics;
pub mod tunables;
