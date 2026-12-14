# Design — typetrainer

Status: scaffold v0.1.0 — a working skeleton, decisions below are provisional.

## Product

Typing practice in the terminal: show a text, the user types it, live
wpm/accuracy/time readouts update while typing; finishing shows the final
score. Data is embedded sample text for now.

## Architecture

- `main.rs` — `ratatui::run` (installs raw mode + alt screen + restoring panic
  hook) and the crossterm event loop (250 ms poll so stats refresh while idle).
- `app.rs` — `App { session, should_quit }`; maps key presses to engine calls.
- `engine.rs` — `Session`: keystroke ledger + wpm/accuracy math. **Pure**: no
  terminal I/O; the clock is read only at the boundary and the math takes
  `elapsed_secs` as a parameter, so every rate is unit-testable.
- `ui.rs` — stateless `draw(frame, &app)`: stats bar, practice area with
  per-char coloring (green = typed, reversed = cursor) and a viewport that
  scrolls once the text outgrows the width, done-banner when finished.
- `data.rs` — embedded texts.

Key map: printable chars type · `Backspace` retries (keystroke totals are *not*
rewound — accuracy counts every key hit) · `Tab` restarts · `Esc`/`Ctrl-C` quit.

## Roadmap (candidate order)

1. Multiple texts / rounds and text selection (CLI args).
2. Per-key statistics and lessons (home row …).
3. Word-list mode (generated drills), difficulty presets.
4. Persistence of results (JSON under `$XDG_DATA_HOME/typetrainer`).
5. Configuration (themes, timed mode).

## Open questions

- CLI parsing: `clap`? Config file format: TOML?
- Timed mode (fixed 30/60 s) vs text-complete mode — or both?
- Persistence format and location.

## Stack

Edition 2024 (rust ≥ 1.85; flake pins stable via rust-overlay) ·
`ratatui` 0.30 (`ratatui::run`/`init` manage the terminal; backends live in
`ratatui::backend`) · `crossterm` 0.29 for events · lints in `Cargo.toml`
(`unsafe_code = forbid`, `unwrap_used` warn).
