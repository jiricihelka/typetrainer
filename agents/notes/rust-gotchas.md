# Rust / clippy gotchas on this toolchain

Pinned nightly (`rust-toolchain.toml`, edition 2024), 2026-12-16.

## `std::f64::consts::FRAC_1_E` does not exist here

`error[E0425]: cannot find value FRAC_1_E in module std::f64::consts` — the
constant is gone from this nightly. `exp(-1)` has the same value; write the
literal `0.367_879_441_171_442_33` (what `select::falloff` docs use) or call
`core::f64::consts::E.powi(-1)` where a doc example wants to stay readable.
Verified with `nix develop -c rustc --edition 2024` on a one-line program.

## `struct_excessive_bools` caps `App` at three bools

Clippy `pedantic` fires past three `bool` fields in one struct, and CI runs
`-D warnings`. `App` is at the limit (`caps_hint`, `history_recorded`,
`should_quit`), so a new "did something change?" flag is not available: keep
the state comparison where the I/O happens instead. That is how the saved
recommendation configuration works — `main::run` holds the config it wrote
last (`RecoConfig` is `Copy + PartialEq`) and writes on the first frame that
differs, so `App` gained no field and an unchanged file is never rewritten.

## Doc examples in a binary crate cannot `use` its own modules

`typetrainer-tui` is a `[[bin]]`, so a ```rust example that says
`use typetrainer_tui::persist::parse_config;` cannot compile. Put the testable
codec in a library crate (`RecoConfig::from_json` in core) and keep the bin's
doc comments prose; its rules are then covered by the crate's `tests.rs`.
