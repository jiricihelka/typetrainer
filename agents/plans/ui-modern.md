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
| 1 | Screenshot pipeline: `vhs` in the dev shell, one tape per screen, PNGs under `target/screenshots/`, agent-readable | done |
| 2 | Theme tokens: `ui/theme.rs` owns the palette; no literal `Color::*` left in `ui.rs` | done |
| 3 | Shell: a tab bar replacing the Practice/Config two-state switch, one panel/footer language everywhere | done |
| 4 | Criteria rows as gauges: segmented weight stops, target needle + numeric read-out | done |
| 5 | Practice / results / help restyle, then a screenshot review round per screen | done |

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

- [x] M1: add `pkgs.vhs` to the dev shell; `nix develop -c vhs --version`.
- [x] M1: `tools/screenshots.sh` — builds the binary once (`cargo build -p
      typetrainer-tui`), wipes and exports `XDG_DATA_HOME=target/screenshots/
      data` (VHS passes its environment down, so the app's log and criteria
      file land there and nowhere else), runs each tape; PNGs under
      `target/screenshots/` which is already ignored.
- [x] M1: seven tapes — `01-practice` (untouched), `02-typing` (a typo held in
      the open word), `03-config`, `04-reco` (the five rows, `length` focused
      and at `preference`), `05-results` (`letters/en/lincoln-bixby` with
      `--window-words 3`, a slice short enough to actually finish),
      `06-stats` (empty history), `07-timetrial` (poetry, clock running).
- [x] M1: verification — the script prints the seven paths and each PNG was
      read back and shows its screen (that read-back is the check; exit codes
      prove nothing).
- [x] M1: `tools/README.md` (contract + the VHS 2.0 syntax traps),
      `notes/screenshots.md` (the loop, what the agent remembers), pointer
      from `doc/architecture.md`.
- [x] M2: `ui/theme.rs` — `Fg`/`Style` constructors named for roles
      (`Surface`, `Muted`, `Text`, `Accent`, `Ok`, `Warn`, `Error`, `Rule`)
      over one palette; replace every literal colour in `ui.rs` (start with
      `grep -c 'Color::' ui.rs` and end at 0 outside `theme.rs`); existing
      `TestBackend` colour assertions move to theme constants. → landed; see
      *What M2 put in place* below. `grep -c 'Color::'` outside `theme.rs` is
      0, and `09-ansi-fallback.tape` records the fallback palette.
- [x] M3: a tab bar (practice · config · sources later · help) with a visible
      focus, rounded panels with real titles, and one footer pattern:
      `[key]` caps + description on the left, run status right. Existing keys
      keep working (`f`, `r`, `?`, `esc`, `enter`) — the tabs are added access,
      not a reassignment. → landed; see *What M3 put in place* below. Also
      landed on this milestone (owner ask): a wrong space wears
      `Theme::wrong_block` (a `×` on the mistake ink), visible in text and bar.
- [x] M4: the five rows drawn as segmented gauges: the four stops as blocks
      with the active one filled in the accent, the target as a bell/needle
      with `60 words` style read-out, focus marked by a rule, not by colour
      alone (a colour-blind terminal and a 1-bit terminal must stay legible).
      → landed: `gauge_line`/`needle` in `ui.rs`, `Weight::stop()` in core,
      `Theme::gauge_track` role; `▸` + the words carry focus and value without
      any colour.
- [x] M5: restyle practice (panel, word bar, progress), the results banner,
      the speed chart and help; re-run the tapes after each screen; keep
      every `ui/tests.rs` fixture green, extending them to assert the new
      tab titles. → landed; see *What M5 put in place* below.
- [ ] Gate per milestone: `cargo fmt --all --check`, `clippy --workspace
      --all-targets -- -D warnings`, `test --workspace`; `nix flake check`
      before the plan closes.

## What the first screenshot round showed (M1, 2026-12-16)

Read from `target/screenshots/` — this is the brief for M2–M5, in the order the
images made it obvious:

1. The recommendation configuration is a small box floating in the middle of a
   mostly empty frame, and its five "sliders" are the words `off` and
   `preference`. There is no gauge anywhere: nothing to see, only to read.
2. Practice is a 30-row border around four lines of text. At any real terminal
   size the run occupies a tenth of the panel and the rest is void.
3. Almost nothing is coloured. Correct/wrong are green/red and the rest is one
   grey, so a screen has no hierarchy — no accent, no surface, no depth.
4. Long values are cut at the panel edge mid-word with no ellipsis: the text
   id and the history path on the config screen, the attribution URL on the
   results screen. Truncation has to be a deliberate, visible act.
5. On the results screen the braille chart dominates and its legend box sits
   on top of the plot; the axis reads `792 / 396 / 0`.
6. Footer hints are lowercase grey prose (`esc config · bksp undo word`), with
   no key caps — they read as commentary, not as controls.

## What M2 put in place (2026-12-17)

`crates/typetrainer-tui/src/ui/theme.rs` is now the only file that names a
colour. Roles, each a `Style`: `text` (the terminal's own default — a TUI that
hard-codes light text disappears on a light terminal), `muted` (labels), `faint`
(what has not been typed yet), `accent` (focus, the sliced-range tag, the why
label), `ok`, `warn` (caps lock, paused clock, store warnings), `error`, `rule`
(panel borders, via the shared `ui::panel`), `gauge_fill`, `chart_speed`,
`chart_avg`; `value()` and `mistake()` are the two composites the screens use
over and over. `App::theme` carries the resolved palette — every render function
already took `&App`, so a test asserts against `app.theme.ok()` and stays true
at either depth.

One palette, two tables: the hex column is Catppuccin-Mocha-adjacent, the ANSI
column is hand-picked (green / red / yellow / cyan for the four roles that carry
meaning; one grey for everything quiet). `ui/tests.rs` pins the invariants — the
four meaningful roles never share a colour at either depth, no role resolves to
"no colour", both depths render the same symbols — and `09-ansi-fallback.tape`
(`Env COLORTERM ""`) is the same frame as `02-typing` for the eye test.

## What M3 put in place (2026-12-17)

`draw` is a shell now: tab bar (row 1), the active tab (body), footer (last
row) — the bar and footer render **after** the tab, so the overlays' `Clear`
never eats them. `Screen` grew `Help` and the tab vocabulary (`TABS`, `label`,
`index`, `shifted`); `Tab`/`Shift-Tab` cycle everywhere outside the overlays
(`Tab` was never a keystroke — `Ctrl-I` types a tab char), `?` from config
opens the manual, and `Enter`/`Esc` leave every non-practice tab the way
config always did. The clock pauses on any tab but practice.

The footer is one language on all tabs: `[key] what` caps left (M1 finding 6),
run status right — mistakes first, then paused/caps/warning, and the `mode ·
clock` read-out only when nothing is alerting, so a warning can never truncate
away. The legend left the config panel for the help tab; config keeps the run
and its keys. The speed chart's average moved from the legend (which `Chart`
hides on short frames) into its title.

Also landed here (owner ask 2026-12-17): **a wrong space is visible at last**.
A mistake on whitespace gets `Theme::wrong_block` — a `×` on the mistake ink
as a *background*: coloured ink on an empty cell was invisible. Same mark in
the practice panel and the word bar; `11-wrong-space.tape` frames it.

## What M4 put in place (2026-12-17)

The configuration overlay is no longer a list of words (M1 finding 1): every
row is `▸ name ────┼────── 90 words ▰▰▱▱ preference`. The needle is a glyph at
the target's position on its slider axis (window 10–400, length 10–500,
difficulty 3–9 ch/word — the same numbers the arrows clamp to); the four
weight stops fill `▰` up to `Weight::stop()` (core gained that index beside
`label`/`next`). `Theme::gauge_track` is the empty half of every gauge. Focus
is `▸` + bold, values are always also words — nothing here needs colour to be
read. `reco_rows_are_gauges_needle_and_stops` pins the shape language.

## What M5 put in place (2026-12-17)

The practice tab now sizes itself to the run (M1 finding 2): `draw_practice`
wraps the text once and gives the panel the rows it needs — stats 3, gauge 1
and word bar 3 stay fixed, the flexible gap under the panel absorbs all slack
so the word bar stays pinned to the bottom of the tab, and the panel keeps a
floor of 3 rows so even a 12-row terminal gets a border with room inside
rather than a shrinking `Layout` eating the text first. A run longer than the
panel scrolls with the cursor line *centred*, the way a modern typing view
holds the line being typed.

Truncation became a visible act (M1 finding 4): `ellipsize` cuts with `…` and
guards the results provenance line (atlas-width aware — it takes the panel's
inner width), the config history path and the help history path.

The results chart lost the ratatui legend altogether (M1 finding 5): only
*named* datasets get legend rows, so nothing is named, no box floats over the
plot, and the hand-drawn average line runs the graph's full width instead of
dodging the box. Everything the chart says about itself is its title:
`speed · avg 696 wpm` — and the progress gauge answers "how far" on its own
now, with the percent inside the bar.

The screenshot round also caught what fixtures had not: at a 12-row terminal
the first hug layout left the panel with *zero* text rows (a shrinking
`Min` squeezed it), so heights are arithmetic and `long_word_breaks_mid_word`
holds the tiny-terminal case.

## Owner follow-ups on the branch (2026-12-17)

Four live requests landed after M5, all on `feat/practice-stats`:

- The word bar is pinned to the *bottom* of the tab (flexible gap below a
  short text), not trailing the panel (`45e2d61`).
- A fifth relevance stop `priority` (1.75) between `preference` and
  `requirement`; the gauge got `Weight::SEGMENTS` = one segment per
  contributing stop, so `off` is empty and `requirement` fills the bar —
  no cell nobody can reach (`03f3675`).
- The configuration screen is a cursor-and-select screen: `↑/↓` walk the
  cursor, `enter` selects (starting `off` rows at `preference`) and
  deselects keeping the level; on a selected row `↑/↓` set relevance and
  `←/→` step the slider — one bar char plain, a fifth on `shift`, three on
  `ctrl`, nice numbers per axis (10/2/30 words, 0.5/0.1/1.5 ch/word).
  Window and length share a 20–200 word axis, difficulty 3–9; saved
  targets clamp on load (`RecoConfig::clamp_axes`). The keys that matter
  live in the footer (browse vs edit variants) and a selected row gets a
  one-line help at the bottom of the window.
- `requirement` is decisive: a far miss pays a multiplicative
  `REQUIRE_DAMP` damper (full miss → a twentieth of the metric;
  `RecoConfig::shape_damp` → `Candidate::damp`), because one additive
  2.5 term loses proportional sampling to the mass of mediocre slices —
  a 20-word requirement kept serving 200+-word slices.

## Notes / open questions

- **Palette: truecolour, with an ANSI-16 fallback** (owner decision
  2026-12-16). So `ui/theme.rs` owns hex values and resolves each token at
  startup: `Color::Rgb` when the terminal claims truecolour (`COLORTERM`
  `truecolor`/`24bit`), otherwise the nearest of the 16 named colours. Two
  consequences to design for: the fallback table is part of the theme, not an
  afterthought, and every screenshot round should include one run with
  `COLORTERM` unset to prove the fallback is still legible.
- A tab shell touches the `Screen` enum (`app.rs:40`) and every key handler;
  the `Draft`/`commit_config` flow (M5 of `plans/recommendation-config.md`)
  must survive it unchanged — esc still applies and saves.
- `ui.rs` is ~900 lines; M2/M3 are the moment to split it per screen
  (`ui/practice.rs`, `ui/config.rs`, …) as the other modules already do.
- Do not chase GIFs. One PNG per screen is the artifact; a GIF only where
  interaction is the point (the config rows changing).
- Screenshots are compared by eye and by `TestBackend` assertions, never
  byte-diffed: VHS frames depend on its bundled font and renderer version.
