# Architecture

Status: v0.1.0 scaffold — decisions below are provisional; the working set
lives in `agents/notes/decisions.md`.

## Product

Typing practice in the terminal: show a text, the user types it, live
wpm/accuracy/time readouts update while typing; finishing shows the final
score. Data is embedded sample text for now.

## Crates

- `crates/typetrainer-core` (lib) — `engine::Session` (keystroke ledger,
  cursor, rates) + `wpm_at` math + `data::sample_texts`. **Pure**: no
  terminal I/O; the clock is read only at event boundaries and every rate
  is a function of `elapsed_secs`, so all math is unit-testable.
- `crates/typetrainer-tui` (bin `typetrainer`) — `main.rs`: `ratatui::run`
  (raw mode, alt screen, restoring panic hook) + 250 ms-poll event loop;
  `app.rs`: `App { session, should_quit }` maps keys to engine calls;
  `ui.rs`: stateless `draw(frame, &app)` — stats bar, practice area with
  per-char coloring (green = typed, reversed = cursor), viewport scrolling
  when text outgrows the width, centered done-banner.

Key map: printable chars type · `Backspace` retries (keystroke totals are
*not* rewound — accuracy counts every key hit) · `Tab` restarts ·
`Esc`/`Ctrl-C` quits.

## Build

Nix flake (toolchain pinned via `rust-toolchain.toml`, vendor hash via
`Cargo.lock`) — details in `agents/notes/nix-workflow.md`. Plain cargo
(also via the dev shell) is the day-to-day path; `nix flake check` is CI.

## Open design questions

- CLI parsing (`clap`?) and config file format for the selection/settings
  features (see `agents/todos/backlog.md`).
- Timed mode vs text-complete mode (or both?).
- Persistence format and location.
