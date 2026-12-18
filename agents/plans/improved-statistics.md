# Plan: Improved statistics — a Stats main tab with EWPM, year chart, run list and replay

Status: active
Created: 2026-12-18

## Goal

`Stats` is a **main tab** (not a config overlay): headline **EWPM** —
length-weighted exponentially weighted average of the last 100 runs —
followed by a vertical **language selector**; below it a **year chart** of
the selected language's attempts (dots per attempt + EWPM trend line) and a
scrollable **list of all runs**; clicking (or Enter on) a run **replays**
its recorded keystrokes as an animation. Re-typing is a later feature,
explicitly out of scope (owner, 2026-12-18).

## Milestones

| # | Milestone | Status |
| --- | --- | --- |
| 1 | `typetrainer-stats::series`: language extraction/rollups, length-weighted EWPM (span 100), running EWPM trend + attempt dots for a day window; pure unit tests | done |
| 2 | `Screen::Stats` tab shell: tab bar 4 tabs, keys, headline EWPM following the selector, vertical language selector, footer hints; `Overlay::Stats` and its 's' paths removed; render/app tests | done |
| 3 | Year chart: ratatui `Chart` — faint per-attempt dots + bright length-weighted EWPM line over the last 365 days, theme roles, friendly empty state, render tests | done |
| 4 | Run list (scroll, filter, selection) + replay viewer (keystroke playback, speed/pause) + mouse capture with hit-testing through a shared layout fn; tests | done |
| 5 | Help-tab key map, docs (`practice-stats.md` screen section), screenshot tapes + review, full gate | done |

## Context

- Stacked on `feat/profiles` (itself on `feat/history-binary`) — both
  unmerged; the tab reads the same `app.attempts` store. Merge order on
  landing: history-binary → profiles → this.
- Current stats live in `Overlay::Stats` opened by `s` from practice-when-
  finished / config / help. The overlay is **replaced outright**: its
  weakest-spots/baseline/categories blocks leave the UI. The lib functions
  (`aggregate::weekly`, `by_category`, …) stay — a lib crate's pub items
  never warn, and lab/docs still reference them.
- `Attempt` (stats crate): `finished_at` unix secs, `text_id`
  (`cat/lang/name` — for `algorithms` the 2nd segment is the programming
  language, still a "typed language" for the selector), `mode`, `start` +
  `len` (**chars**) of the practiced slice, `dur_s`, `wpm`, `acc`,
  `keys: Vec<KeyRecord>`. `KeyRecord { at: secs-since-first-keystroke,
  pos: whole-text index, ok, typed: Option<char> (misses only) }` — a
  complete replay timeline: show all keys with `at <= t`.
- Tab shell: `Screen::{Practice, Config, Help}` with `TABS`, `Tab`/
  `Shift-Tab` cycling, `?` → help, `Esc` → practice; clock paused on every
  tab but practice (the replay has its own clock, see M4).
- Chart precedent: the results-screen speed chart already uses
  `Chart` + `Marker::Braille` and the "no legend, the title says it all"
  finding (ui.rs). Same house style here.
- Mouse: nothing captures mouse events today. `ratatui::crossterm`
  `EnableMouseCapture` (never add a bare crossterm dep — repo rule).
  Terminal-native copy/paste keeps working under Shift+select.

## Design decisions (agreed in scope, 2026-12-18)

- **EWPM** (owner formula shape: "exponentially weighted average of last
  100 runs", "weighted by the text length"): order the selection newest
  first, cap to 100 attempts, weight `w_i = len_i · (1 − α)^i` with
  `α = 2/(100+1)`; `EWPM = Σ wᵢ·wpmᵢ / Σ wᵢ`. `len` is the slice length in
  chars — a relative weight only, its unit cancels. Empty selection →
  em-dash. One core function feeds headline, chart trend (running: EWPM
  of the prefix ending at each attempt) and any future use.
- **Headline follows the selector** (owner): `All` is the first pseudo-
  entry, so the default screen answers "how am I doing overall".
- **Year graph = all attempts of the current selection** (owner): x =
  last 365 days, one faint dot per attempt (`wpm`), one bright running-
  EWPM line. That is the multi-line answer: two named series, `Chart`
  with `Marker::Braille`, info in the title (house style) — a third line
  would read as noise at 80 cols; per-language comparison comes from the
  selector, not stacked lines.
- **Replay = playback, not re-typing** (owner correction): Enter/click on
  a run animates its `keys` over the slice text (`text[start..start+len]`,
  needs the corpus entry; absent → footer note, no crash). Correct keys
  paint the expected char, misses paint the recorded `typed` char in the
  error role until a later key revisits that position. Controls: `Space`
  play/pause, `+`/`-` cycle speed `0.5×…8×`, `End` jump to end, `Esc` back
  to the list (selection kept). A replay is **never recorded** — nothing
  is typed.
- **Clock-free**: the replay advances `t += dt · speed` with `dt` passed
  in by the event loop (loop tick, ~100 ms) — app logic stays
  injectable/clock-free like the rest of the repo.
- **Mouse**: capture on for the whole TUI, but events are only honoured
  on the Stats screen: left-click a language row (select) or a run row
  (select + open replay), wheel scrolls the run list. Hit-testing uses a
  `stats_layout(area) -> StatsRects` fn shared by the renderer and the
  click handler, so geometry exists exactly once.
- **Keys on the Stats tab**: `Tab`/`Shift-Tab` leave (shell), `s` from
  anywhere (except mid-typing… practice already routes `s`-when-finished)
  jumps here, `↑/↓` (+ `j/k`) move the run selection, `←/→` (or `h/l`)
  change language, `Enter` replay, `Esc` back to practice. Footer hints
  list them; help tab gains a section (it is the manual).

## Layout

```
┌ practice  config  [stats]  help ┐
│ EWPM 52 · 137 runs · last 100   │  ← headline, follows selector
│ ┌ languages ─┐ ┌ year ────────┐ │
│ │ All    137 │ │ ·  EWPM line │ │  ← chart title carries the legend
│ │ en     120 │ │ ./../·./~/‾  │ │
│ │ cs       9 │ └──────────────┘ │
│ │ rust     8 │ ┌ runs ────────┐ │
│ └────────────┘ │ 12-17 alice… │ │  ← scrollable, newest first
│                └──────────────┘ │
└ j/k runs · ←/→ language · ↵ replay ┘
```

## Dependencies

**None.** `Chart`/`Marker` are ratatui core; mouse comes from the
`ratatui::crossterm` re-export; EWPM is ~15 lines of math (hand-rolled:
no dep does exactly the length-weighted span-100 rule).

## Steps

- [x] M1: `crates/typetrainer-stats/src/series.rs` (+ `tests.rs`):
      `language_of(&Attempt) -> &str` (2nd id segment, `"(none)"` if
      absent), `languages(&[Attempt]) -> Vec<(String, usize)>` (sorted by
      name, counts), `ewpm(&[Attempt], span) -> Option<f64>` (newest
      first, ≤span, length-weighted), `ewpm_trend(&[Attempt], span) ->
      Vec<(i64, f64)>` (running, `(finished_at, ewpm)`), `dots(&[Attempt],
      since, until) -> Vec<(f64, f64)>` (day-offset, wpm). Tests: weight
      of a long run dominates at equal recency; decay favours recent;
      cap at span; empty → None; trend is non-empty iff input is; window
      filters. `cargo test -p typetrainer-stats`.
- [x] M2: `Screen::Stats` (TABS 4: practice, config, **stats**, help);
      `s` → `goto(Screen::Stats)` from practice-finished/config/help,
      `Overlay::Stats` + `draw_stats` overlay + `open_stats` +
      `stats_scroll` deleted (`Overlay::Reco` untouched); headline EWPM +
      language selector rendering + `←/→` selection + footer hints.
      App tests (selection change, headline value via fixture attempts)
      + TestBackend renders incl. multi-paragraph/empty-log fixtures
      (repo gotcha). `cargo test -p typetrainer-tui`.
      Landed shape: `App::{stats_languages, stats_runs, stats_scope,
      stats_ewpm}` (`stats_lang == 0` means `ALL_LANG` — every `series`
      entry point now takes `Borrow<Attempt>` so `stats_runs` returns
      `Vec<&Attempt>` instead of cloning keylogs per frame),
      `ALL_LANG = "all"`, and `ui::{stats_layout, StatsRects}` — M3 fills
      `StatsRects::chart`, M4 fills `runs` and reuses the fn for
      hit-testing. Keys: `←/→`/`h/l` language (wraps, resets the run
      highlight), `↑/↓`/`j/k`, `PgUp/PgDn` (10), `Home`/`End`, `?`, `q`,
      `Esc` → practice.
- [x] M3: chart block via `series::*`; new theme roles `chart_dot` +
      `chart_trend` (palette: two hues distinct at both depths — theme
      tests guard); y = `0..=max·1.1` of visible dots, x fixed 365 d with
      `−12m/−6m/now` labels; empty window → friendly line. Render tests
      assert cell symbols present (Braille cluster somewhere in the plot
      rect, title text).
      Landed shape: `App::stats_window(secs) -> (Vec<&Attempt>, until)` —
      the one place the year window is cut (`ui::render_year_chart` is its
      only client: the run list shows *all* runs of the selected language,
      owner wording "list of all runs"), `ui::render_year_chart` with
      `GraphType::Line` +
      `GraphType::Scatter` (0.30 renamed `Point`, see
      `notes/ratatui-0.30.md`), `ui::YEAR_SECS`, and `main` seeding
      `app.now` at startup so the first frame's window is right.
- [x] M4: run list (`←/→`/`↑↓`/`j/k`/`Enter`, wheel, fixed-width cols
      `MM-DD hh:mm · title · mode · wpm · acc%`), `Replay` state +
      viewer (styled-slice paragraph from the keylog prefix at `t`,
      progress line `mm:ss / mm:ss · speed`), `run()` passes `dt`,
      `EnableMouseCapture`/`DisableMouseCapture` wrapped around the loop
      (disable on every exit path), `stats_layout` shared by draw +
      click handler. Tests: replay state machine pure fn (keys→styled
      prefix at t), speed/pause transitions, hit-test fn (row→run id),
      missing-text run says so; render test for the viewer.
      Landed shape: `Replay`/`Played`/`Hit`/`SPEEDS` in `app.rs`
      (newest key at a position overwrites an earlier one; a slice char
      shows the pressed glyph when wrong, `×` on a wrong space);
      `App::{open_replay, on_replay_key, on_hit, on_scroll,
      on_replay_tick}` — `on_hit` selects *and* replays a clicked run
      (owner: "click on a run and run it"), the wheel is three rows,
      and `goto` drops the replay (it is the Stats tab's own view).
      `ui::{runs_panel, list_window, replay_lines, draw_replay,
      stats_hit, row_in, shell_rows, title_of}` — `shell_rows` cuts bar/
      body/footer so the hit-test sees the geometry `draw` used;
      `stamp.rs` hand-rolls the `MM-DD hh:mm` / `mm:ss` labels
      (Hinnant `civil_from_days`, no date dependency). `main.rs`:
      `MouseCapture` Drop-guard, `Instant`-derived `dt`
      (`now_unix()` is whole seconds, too coarse), frame-area capture,
      `Event::Mouse` routing (left-down + wheel only).
- [x] M5: help-tab `stats` section (keys + how to read the chart), a new
      `doc/stats-tab.md` (EWPM formula, replay notes, mouse note), a screen
      section added to `doc/architecture.md`'s tab/overlay description,
      tapes `13-stats.tape` (+ replay state) — screenshots re-recorded
      and reviewed; gate: `cargo fmt --all --check` · clippy
      `-D warnings` · `cargo test --workspace` · `nix flake check`.
      Landed shape: the help panel grew a `stats tab` block and its
      `centered_rect` height 26 → 32 (the help render test at 100×36);
      `doc/stats-tab.md` is the new screen doc (indexed in `doc/README.md`;
      the plan's earlier wording "retarget `practice-stats.md`" was a
      mis-reference — that file documents the weakness reduction and is
      untouched); `doc/architecture.md` now describes the four-tab shell,
      the Stats tab and its keys. New tape `13-stats.tape` (two typed runs
      → tab → replay caught mid-keystroke); `06-stats.tape` reworded —
      its data dir holds the single run `05-results` left, which is day
      one, not empty. All 17 PNGs re-recorded; 13-stats, 13-replay,
      06-stats and 10-help reviewed.

## Notes / open questions

- Owner phrasing "EWPM" adopted verbatim for the headline label so the UI
  matches the mental model; rustdoc spells it out.
- Old overlay's weakest-spots/baseline blocks: gone from the UI with no
  replacement (owner spec listed the new screen exactly). If the owner
  wants them back they fit under the chart in a later pass.
- `algorithms/*` texts land under their programming language — intended.
- This replay is **not** the engine "replay property" (engine/tests): the
  store keeps outcome records (`pos`/`ok`/`typed`/`at`), not raw strokes,
  so the viewer derives per-char display state from the keylog prefix
  directly — no `Session` needed.
- Click on a run = select **and** open the replay immediately (owner:
  "click on a run and run it").
- Very long runs (10 min at 1×) are why speed exists; no seek bar yet.
- Mouse capture hides native terminal selection unless Shift is held —
  noted in help + docs (M5).
