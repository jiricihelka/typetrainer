//! typetrainer domain logic: practice sessions, corpus and selection.
//!
//! Pure crate: no terminal I/O and no wall-clock reads inside the math
//! (the `Session` takes its own `Instant`s only at event boundaries and
//! every rate calculation is exposed as a function of `elapsed_secs`), so
//! everything here is unit-testable without a terminal.

// usize -> f64 casts feed display-only statistics; precision loss would
// need > 2^53 keystrokes or corpus words in one session to matter.
#![allow(clippy::cast_precision_loss)]

pub mod corpus;
pub mod engine;
pub mod select;
pub mod trial;
