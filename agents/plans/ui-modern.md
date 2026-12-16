# Plan: Modern visual pass, with screenshots to judge it by

Status: active (M1 lands before `plans/edit-model.md` starts)
Created: 2026-12-16

## Goal

Every screen reads as a modern TUI — one palette from one place, a tab shell
instead of stacked overlays, criteria rows you can read at a glance — and a
screenshot pipeline that produces real PNGs of every screen, so "more modern,
inspired by msedit and opencode, not vim" is judged by looking instead of by
guessing. Owner scope (2026-12-16): whole app, tokens first; VHS tapes.

## Milestones

| # | Milestone | Status |
| --- | --- | --- |
| 1 | Screenshot pipeline: `vhs` in the dev shell, one tape per screen, PNGs under `target/screenshots/`, agent-readable | planned |
| 2 | Theme tokens: `ui/theme.rs` owns the palette; no literal `Color::*` left in `ui.rs` | planned |
| 3 | Shell: a tab bar replacing the Practice/Config two-state switch, one panel/footer language everywhere | planned |
| 4 | Criteria rows as gauges: segmented weight stops, target needle + numeric read-out | planned |
| 5 | Practice / results / help restyle, then a screenshot review round per screen | planned |

Cross-plan order on `feat/practice-stats`: **M1 → edit-model M1–M5 → this M2–M5
→ source-selection**. M1 is first because every later change should be looked
at, not imagined.

## Context

The TUI needs a real PTY — `ratatui::init` panics on a captured pipe by
contract (root `AGENTS.md`, Gotchas) — so an agent cannot otherwise see the
UI. VHS gives us a PTY and rasterizes the result itself, and the `read` tool
shows a PNG to the model, so this is the one pipeline where *I* can judge the
output too.

`vhs` 2.0.0 **is** in the locked nixpkgs (`5845f988`, 2026-12-11):
`nix eval --inputs-from . 'nixpkgs#legacyPackages.x86_64-linux.vhs.version'`.
It is *not* at `nixpkgs#vhs` — a flake input's top level only exposes
`packages.<system>`, and that wrong path is what made an earlier probe
conclude vhs was unavailable. `agg` 2.5, `imagemagick` 7.1.2-36 and `netpbm`
are available too, and unneeded: vhs renders its own frames.

Determinism contract for a tape (what makes an image comparable across
commits):

- `--id <text-id>` pins the pick; `--mode`/`--seconds`/`--window-words` pin
  the trial (`crates/typetrainer-tui/src/cli.rs` already has all of them).
- `Env XDG_DATA_HOME <tmp>`: the attempt log and `recommendation.json` both
  resolve under it (`persist::resolve_named`), so a tape neither pollutes real
  history nor inherits it — novelty, cool-down and the why-line come out empty
  and stable. `$TYPETRAINER_CONFIG` only redirects the criteria file.
- `Sleep`/`Wait` pin the wall clock; elapsed seconds and WPM inside the frame
  are decoration and not asserted.
- Fixed `Set Width 100` / `Set Height 30`, `Set TypeSpeed`, one theme.
- Anything the tape cannot pin (a history-derived stats view) is staged by
  writing a `history.jsonl` fixture into the temp data dir before launch, in
  `tools/screenshots.sh` — no new production code for the sake of screenshots.

## Dependencies

- **Cargo**: none. Zero new Rust dependencies.
- **Flake**: `pkgs.vhs` in `devShells.default.packages` (a dev tool, not a
  build input, so `cargoHash` and the `src` regex are untouched).
- **`tools/`** is a new top-level dir holding `tapes/*.tape` and
  `screenshots.sh`. Deliberately **not** added to the flake `src` regex: the
  package does not read it, so `nix flake check` neither builds nor needs it
  (see `notes/nix-workflow.md` for the rule this is an exception to).

## Steps

- [ ] M1: add `pkgs.vhs` to the dev shell; `nix develop -c vhs --version`.
- [ ] M1: `tools/screenshots.sh` — builds the binary once (`cargo build`),
      makes a temp data dir, runs each tape, writes
      `target/screenshots/<screen>.png` (and `.gif` for animated ones);
      `target/` is already ignored.
- [ ] M1: tapes for the screens that exist today: `home` (practice, untouched),
      `practice-typing` (mid-word, with a wrong char visible), `config`
      (the five rows, a row focused), `results` (after a finished run), `help`.
- [ ] M1: verification = `nix develop -c bash tools/screenshots.sh` lists ≥5
      PNGs, and `read` on each shows the expected screen (this is the check
      that the pipeline actually works, not just exits 0).
- [ ] M1: `tools/README.md` (how to add a tape) + `notes/screenshots.md`
      (determinism contract, the `legacyPackages` trap, PTY note); pointer
      from `doc/architecture.md`.
- [ ] M2: `ui/theme.rs` — `Fg`/`Style` constructors named for roles
      (`Surface`, `Muted`, `Text`, `Accent`, `Ok`, `Warn`, `Error`, `Rule`)
      over one palette; replace every literal colour in `ui.rs` (start with
      `grep -c 'Color::' ui.rs` and end at 0 outside `theme.rs`); existing
      `TestBackend` colour assertions move to theme constants.
- [ ] M3: a tab bar (practice · config · sources later · help) with a visible
      focus, rounded panels with real titles, and one footer pattern:
      dim key + description on the left, run status right. Existing keys keep
      working (`f`, `r`, `?`, `esc`, `enter`) — the tabs are added access, not
      a reassignment.
- [ ] M4: the five rows drawn as segmented gauges: the four stops as blocks
      with the active one filled in the accent, the target as a bell/needle
      with `60 words` style read-out, focus marked by a rule, not by colour
      alone (a colour-blind terminal and a 1-bit terminal must stay legible).
- [ ] M5: restyle practice (panel, word bar, progress), the results banner,
      the speed chart and help; re-run the tapes after each screen; keep
      every `ui/tests.rs` fixture green, extending them to assert the new
      tab titles.
- [ ] Gate per milestone: `cargo fmt --all --check`, `clippy --workspace
      --all-targets -- -D warnings`, `test --workspace`; `nix flake check`
      before the plan closes.

## Notes / open questions

- Contrast budget: ratatui gives 16 ANSI colours reliably plus `Rgb` on
  truecolour terminals. Decision for M2: name the palette in ANSI-16 terms so
  a terminal with a custom theme still looks intentional, and use `Rgb` only
  for the chart fill. Open: whether to probe `COLORTERM` and degrade.
- A tab shell touches the `Screen` enum (`app.rs:40`) and every key handler;
  the `Draft`/`commit_config` flow (M5 of `plans/recommendation-config.md`)
  must survive it unchanged — esc still applies and saves.
- `ui.rs` is ~900 lines; M2/M3 are the moment to split it per screen
  (`ui/practice.rs`, `ui/config.rs`, …) as the other modules already do.
- Do not chase GIFs. One PNG per screen is the artifact; a GIF only where
  interaction is the point (the config rows changing).
- Screenshots are compared by eye and by `TestBackend` assertions, never
  byte-diffed: VHS frames depend on its bundled font and renderer version.
