# Plan: improved-ui

Status: active
Created: 2026-12-21
Branch: `feat/improved-ui` (off `main` after `feat/improved-config` merged)

## Goal

QoL pass over the shell's sections: hotkeys that carry the cursor between
Texts, Stats and Practice; a run-info page (text + WPM graph + summary)
replacing the replay view; `r` to practice a hand-picked continuous slice
range; and a race mode that types against a saved run.

## Milestones

| # | Milestone | Status |
| --- | --- | --- |
| M1 | Hotkey moves: `v` takes over the slice-map cycle and **persists** it (all screens, across runs); `s` on Texts jumps to Stats by-type at the deepest matching chain level; the results screen gains `t` (text's first slice on Texts) and `s` (Stats by that text) | done |
| M2 | Run-info page replaces the replay view: text left, WPM graph top-right, run summary (words, chars, time, incorrect, accuracy) bottom-right; `space` animates the replay — text colours in, graph marks the current position; `+`/`-`/End/esc survive | done |
| M3 | Pick-to-practice: `r` on a text opens the continuous range picker (vertical node list, `↑↓` start · `Shift+↑↓` end, enter starts); `r` on a slice starts it at once; quick menu gains `b` (back to Texts) and loses `n`/`p` for pick/race runs; enter-after-graph ≡ `b` for those runs | done |
| M4 | Race mode: `r` on a Stats run races it — untyped-but-recorded text yellow, typed-ahead text bold darker green, recorded cursor (yellow) when >3 chars away; the finish saves a standard run | done |
| R2 | Owner review round (2026-12-21, eight items — see *Review round* below) | done |

## Context

- `agents/notes/improved-config.md`, `notes/improved-statistics.md`,
  `notes/texts-tab.md` — the config pages, the Stats chains/crosslinks and
  the Texts explorer this rides on.
- Stats scopes through `SidebarTab::{Lang,Type}` + `ChainNav`
  (by type: kinds ▸ languages ▸ texts) + `StatsScope`; the highlighted
  sidebar row names the scope. `Layer::Link { from }` is the crosslink
  marker that lets `Esc` walk back along a jump.
- Texts rows (`app::TextsRow`): Source ▸ Category ▸ Lang ▸ Text, then a
  text page lists the text (`entry 0`) and its named slice nodes. The
  tab-wide slice map is `App::texts_map` (`SliceMap`), cycled by `s` in
  `on_preview_key`; `Layer::Viewer` carries its own `map` field today.
- `Settings` (core `select.rs`) is the whole `recommendation.json`, read
  **by shape**, version stamped (v4). `main.rs` diffs `app.settings()`
  after each loop turn and writes — a new field persists for free.
- The finish overlay is `ui::draw_results` (score, provenance, braille
  WPM chart, misses); `enter` → `next_text()`. The quick menu is
  `Overlay::Quick` (`Esc` over practice, clock paused; `n`/`p`/`m`/`r`).
- Trials build from `typetrainer_core::trial::build_slice(entry, mode,
  Some(Slice))`; `resolve_slice_label` names joins of contiguous siblings
  and leaves hand-made ranges nameless. The clock already starts on the
  first keystroke (pause-until-`on_char`).
- `Attempt` (stats `history.rs`) holds `start/len/dur_s/wpm/acc/keys`
  (`KeyRecord.at` = seconds into the run); `Replay::played()` reconstructs
  per-char state from the keylog at time `t` — the replay machinery M2
  animates and M4's ghost reads.
- Selection hotkeys on the Stats lists are `v`/`w`/`t`/`s`
  (`on_selection_hotkey`); `r` is free there and on the Texts tab.

## Dependencies

None. Everything hand-rolls on the existing engine/chart/theme machinery.

## Decisions

### M1 — `v`, `s`, and the results jumps

- **Persist the slice map.** Core `Settings` gains
  `slice_map: Option<String>` ("off" | "markings" | "colours" | "both";
  *revised at implementation*: `None` = never saved = off, the file omits
  the section until the first save, and `read_doc` refuses unknown words
  into `None`), read by shape; `FILE_VERSION` → 5. TUI `SliceMap` gains
  `as_str`/`parse`; the App seeds `texts_map` from settings at startup
  (`App::set_slice_map`) and `settings()` writes it back.
- **One mode everywhere.** `Layer::Viewer` sheds its `map` field and
  renders `app.texts_map`; the openers *set* it (View Slice → both, View
  Text → off). `s` → `v` in `on_preview_key` and `on_viewer_key`; Stats'
  sidebar `v` (open the viewer) is untouched. Changing it anywhere is a
  settings change → saved like any edit.
- **`s` on Texts → Stats by type.** New `App::goto_stats_row(&TextsRow)`:
  `goto(Screen::Stats)`, select `SidebarTab::Type`, `StatsScope::Row`, and
  descend the chain to the deepest match — Category → that kind; Lang →
  kind+lang; Text/Slice → chain to the texts level with that text as the
  highlighted row; Source → the kinds root. A row the log holds no runs of
  refuses with a footer note (`no runs for {name} yet`) and stays put.
  *Revised at implementation*: no `Layer::Link` is pushed — the chain
  levels are fields, not layers, nothing else handles a Link on Stats'
  `esc`, and `Tab`/`Shift-Tab` already walk the Texts↔Stats pair with the
  nav stack kept, so the plain jump is also the round trip.
- **Results screen keys.** While finished (no overlay): `t` jumps to the
  practiced text's page on Texts focused on its **first slice node**
  (whole text when it has none); `s` jumps to Stats by-type scoped to that
  text — the finished run leads the list. `enter` keeps `next_text` for
  now; M3 gives pick/race runs their own answer.

### M2 — the run-info page

- `Layer::Replay(Replay)` stays the carrier (menu item *Replay* → **Run
  info**, `w` unchanged). Layout: run text left, WPM graph top-right,
  summary bottom-right — words · chars · time to finish · incorrect words
  · accuracy, all computed from the `Attempt` (incorrect = failed
  keystrokes in the keylog).
  *Implemented as*: `Replay` gained `attempt: Attempt` plus `words()`
  (slice word count, `len/5` fallback for a vanished text) and
  `incorrect()` (miss keystrokes); text side is `Percentage(58)`, the
  side column `Min(30)` split `Percentage(60)` chart over `Length(7)`
  summary; a terminal narrower than 20 columns for the side column
  keeps the text alone (every panel guards its own floor).
- Graph: a braille WPM chart over the attempt's own keylog — new pure
  `run_wpm_series(keys, dur_s)` (5 s sliding average, same reading as the
  practice chart). While replaying, the played stretch is drawn in the
  accent colour and a marker dot sits at `(t, wpm(t))` — the "different
  coloured dots" the owner asked for; paused/parked states read from the
  static series.
  *Implemented as*: `run_wpm_series` returns `(t, wpm)` points (the step
  clamp is the practice chart's: `dur/200` within 0.05–0.25 s); the chart
  is three datasets over the one axis pair — whole trace `Line` in
  `chart_speed`, played prefix `Line` in `chart_avg`, cursor dot
  `GraphType::Scatter` bold `chart_avg`. An empty keylog (a legacy line)
  says "no keystrokes — no speed to chart" and the summary still reads.
- Replay animation: `space` play/pause (restart at end, as today) paints
  the left text via `Replay::played()`; `+`/`-` speed, `End` finished,
  `esc` pops — the current key set survives intact.

### M3 — pick-to-practice

- **`run_origin`.** New `App::run_origin: RunOrigin { Recommender, Pick,
  Race }` (Race carries the ghost `Attempt`); set when a run starts, reset
  to Recommender by `next_text`/`prev_text`. *Implemented as*: `RunOrigin
  { Recommender, Pick }` so far (M4 adds Race); only the two walk keys
  reset it — `m` and `r` keep a pick's origin.
- **`r` on the Texts tab** (page level): on the text row `entry 0`, open
  `Overlay::RangePick` — the text's slice nodes as one vertical list (the
  same rows the text page sidebar shows, minus the text row), `↑↓` moves
  the **start** cursor, `Shift+↑↓` the **end**, the span start..=end
  inclusive highlighted, `enter` starts, `esc` cancels. The recommender's
  splitting rules do not apply — any span of nodes goes. A text with no
  slice tree offers one whole-text row. On a slice row, `r` starts that
  slice immediately (no popup). Elsewhere `r` is a no-op. *Implemented
  as*: the overlay carries `(id, start, end)` row cursors; dragging one
  endpoint across the other carries it along, nesting is guarded by the
  min/max of the covered rows, and clicks are refused behind the panel.
- **Starting a pick**: `build_slice` over `start..end` char span; a
  contiguous named join may label itself via the existing resolver. Time
  starts on the first keystroke (already the pause semantics).
- **The pause menu answers back.** Quick menu while origin ≠ Recommender:
  **`b`** quits the run (nothing is recorded — attempts land on finish)
  and lands on Texts at the run's text (focused on its slice where the run
  had one); `n`/`p` are hidden and refused (they are the recommender's
  text-walk); `m`/`r` stay. `enter` after the graph screen does the same
  thing as `b`; Recommender runs are untouched. *Implemented as*: `b`
  restarts an unfinished session before leaving (a quit run starts over
  if you walk back to it) and keeps a finished one intact;
  `back_to_origin` rides the M1 crosslink — the run's exact `(start,
  len)` focuses the matching node row, a join lands on the text row.

### M4 — race

- **`r` on a Stats run** (in `on_selection_hotkey`): race the selected
  run — the trial is the attempt's text + `(start, len)` range, always
  `TrialMode::Whole`; `run_origin = Race { attempt }`. A text no longer
  installed refuses with a footer note.
- **Ghost position**: pure core `fn ghost_pos(keys, at_s) -> usize` —
  chars correctly typed at `at_s` (mirrors the `played()` walk; unit
  tests). The TUI asks it with the live session's elapsed seconds.
- **Reading the race** (practice renderer): a pending char the recording
  has already reached is **yellow**; a typed char ahead of the recording
  is **bold, darker green** (new theme token); the recorded cursor renders
  as a **yellow** cursor when it sits >3 chars from the live one. The
  race trial's heading reads `Race · <title>` and the finish saves a
  standard attempt (no schema change). `b`/enter-after-graph returns to
  Stats, where the new run heads the list.
- *Implemented as*: `ghost_pos(keys, at_s) -> Option<usize>` walks the
  log for the first stroke recorded **after** `at_s` — the replay
  cursor's rule, misses included; `None` once the log has played out,
  and then the TUI pins the ghost to the slice end. The origin is
  `RunOrigin::Race(Attempt)` (`PartialEq` only — attempts hold floats).
  `race_selected_run` clamps the stored `(start, len)` to the text as it
  stands, forces `TrialMode::Whole`, and refuses a text no longer in the
  corpus with a footer note. The renderer's `race_style` ranks: live
  cursor > far recorded cursor (yellow block) > lead (bold darker green)
  > gap (yellow) > plain typed styles; a nearby recorded cursor merges
  with the hands. The inks are theme tokens `race_ahead`/`race_ghost`.

## Review round (2026-12-21)

The owner reviewed the finished M1–M4 build and asked for eight
interaction/rendering changes; all landed on this branch:

1. **Results `s` returns.** The end-screen `s` now pushes its `Layer::Link`
   above the landed scope, so one `Esc` on Stats walks back to the graph —
   the same return the text-page jump always had. The strip names it
   *back to practice*.
2. **`v` retired from Stats.** The *View Text*/*View Slice* row-menu items
   and the `v` hotkey are gone — run info and the *Go to* jumps replace
   them. The slice reader still opens through *Open* (menu item 0),
   `Enter`/`Alt+→` on the page's slice row, and stays a `Layer::Viewer`.
3. **Run info re-shaped.** Opens **finished and paused** — nothing is
   greyed before the first `space`, which rewinds and plays. The chart is
   the end-screen style: the full-area filled curve always, with the
   played line + cursor dot overlaid only while `now > 0`. Split is
   2/5 text · 3/5 graphs; the clock/rate/`paused` line rides the text
   panel's **bottom** border (the 2/5 column clips it out of a title).
   `b`/enter-after-graph return to the *place*, not the index (item 8's
   snapshot below).
4. **Focus keys.** `t` over a highlighted slice row crosses to that node;
   `s` on a Texts slice row lands on its stats page with the node row
   focused; on a record `s` = *Focus Text* (descend the chain, no layer)
   and `S` = *Focus Slice* (chain + the text's page on the run's row).
   Landing by identity needed `App::page_entry_for`/`text_slice` — page
   `entry` counts the text row, `page_rows()` does not, and five sites
   indexed one row off.
5. **Menus.** The selector-row menus gained *Go to Text* (Text rows) and
   *Go to Slice* (slice rows); the run menu is the owner's six items in
   order: View Run Info · Race Against · Focus Text · Focus Slice · Go to
   Slice · Go to Text (`RUN_MENU_ITEMS`).
6. **Red border.** The practice panel's whole border wears `theme.error()`
   while the session holds a mistake (`first_mistake`), dimming back once
   the wrong keystroke is deleted.
7. **`r` on a slice with subslices** opens the range picker with both
   cursors on the slice's own row (`node_has_subs`/`slice_has_subs`);
   a plain slice still starts at once.
8. **Escape stack persists.** `run_nav_return: Vec<Layer>` snapshots the
   browsing stack when a pick (`start_pick_run`) or race
   (`race_selected_run`) leaves it; `back_to_origin` restores it whole —
   a race re-lands on the raced run's row (re-marked by identity),
   a pick onto the exact page it stood on.

## Steps

Each milestone ends green on: `cargo fmt --all --check`, clippy
`-D warnings`, `cargo test --workspace`, `nix flake check`; then its own
commit, with the tapes/PNG pass and doc + help-manual re-aiming in it.

- [x] M1: settings field + `v` cycle (tests: JSON round trip, cycle keys,
  viewer follows the app mode, `s` no longer cycles); `goto_stats_row` +
  results `t`/`s` (tests: chain level per row kind, the refusal for an
  untyped row, links from the results screen); manual lines re-aimed,
  PNGs re-rendered.
- [x] M2: `run_wpm_series` unit tests; run-info render tests (TestBackend:
  title/summary/time/accuracy, the reversed-block cursor, the accent
  stretch appearing with the clock; the no-keystrokes chart note); the
  empty-log guards; menu item, escape strip, footer and docs re-aimed;
  `13-replay.png` → `13-runinfo.png`, menu + page PNGs reviewed.
- [x] M3: `RangePick` key walk tests (start/end clamps, enter starts the
  right span, slice row immediate start); `RunOrigin` quick-menu
  visibility (`b` in, `n`/`p` out); return-to-sender on `b` and enter;
  tests + tape for the picker.
- [x] M4: `ghost_pos` unit tests; race render tests with a fixture
  attempt (ahead/behind/cursor); race start from Stats, finish saves an
  ordinary attempt; race PNGs.
- [x] Backlog + index updates; leave the branch for owner review.
- [x] R2: review round (eight items above) — tests for each, docs and
  tapes re-aimed, PNGs re-rendered, gate green.

## Notes / open questions

- Owner rulings (2026-12-21, scope): milestones as above; `s` descends to
  the deepest match; replay keys all kept; `b` only for pick/race runs;
  enter-after-graph ≡ `b`; `n`/`p` hidden in the non-recommender pause
  menus.
- Shift+arrow arrives as `KeyCode::Up` + `SHIFT` — the range picker must
  read modifiers, and plain arrows must keep ignoring them (sets-tree
  precedent).
- `v` overload is deliberate: sidebar `v` opens the viewer, viewer `v`
  cycles the (now global) map — the same letter meaning "the picture over
  the text" wherever it is pressed.
- Race vs TimeTrial: the race itself is always Whole; the recorded run's
  mode does not constrain it.
