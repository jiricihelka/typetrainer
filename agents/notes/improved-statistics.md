# Plan: Improved statistics — a Stats main tab with EWPM, year chart, run list and replay

Status: **merged** 2026-12-19 (PR #4) — plan + log, kept as history
(Rounds 1–14 on `feat/improved-statistics`, M1–M22, from `feat/profiles`)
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
| 6 | Round 2 · adaptive chart window: ≤ 1 year, stretched to the data span when younger (min 1 day, round units, adaptive ticks) | done |
| 7 | Round 2 · navigation stack: `Layer`/`TreeLevel`/`Scope`, breadcrumb bar replacing the EWPM headline (clickable), `Esc`/`←` pop one layer, root `texts` row, By-Texts drill (category ▸ language ▸ text ▸ slice) scoping chart + run list | done |
| 8 | Round 2 · run menu: Enter/click on a run opens an actions popup — replay · text info · slice info · show text · show slice — each an action that *pushes* a layer (keyboard + mouse) | done |
| 9 | Round 2 · text/slice viewer: wrapped text, the run's slice highlighted, keys + wheel scroll | done |
| 10 | Round 2 · help-tab lines, `doc/stats-tab.md` reworked for the drill-down, tape `14-drilldown`, screenshots + review, full gate | done |
| 11 | Round 3 · display fixes: language rows ordered by run count, chart without the EWPM line, runs table with a heading + language/kind/slice columns, `YYYY-MM-DD` dates everywhere, chart axis with edge dates only, selector column twice as wide | done |
| 12 | Round 3 · structure: Text page = text entry + per-slice entries that switch the view (slice info focuses one), top bar = logical location, bottom bar = clickable escape stack, dialogs dim the screen behind them, show-text page carries the text metadata | done |
| 13 | Round 4 · polish: right-aligned selector counts, full-width text column, quiet column colour accents, viewer/replay as own pages (no peeking), popup full brightness over the dimmed backdrop | done |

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

## Key decisions (M3/M4 implementation, refined during build)

- **`stats_lang == 0` means ALL languages** ("no filter"), mirroring
  `Attempt::language_id` 0 = unknown → UI `en`. `stats_lang` is
  deliberately `u32`, not `Option<usize>`, so rendering has no `None`
  branch and `App::stats_ewpm()` = `App::stats_ewpm_at(stats_lang)`.
- **EWPM (item 2, refined):** rank newest-first, cap 100 runs
  (`series::EWPM_SPAN`), weight `w_i = len_i · (1−α)^i` with
  `α = 2/(100+1)`; EWPM = Σ(w·cpm)/Σw. Recency decay and length weighting
  multiply; ≤ 5 runs weight `len_i·2` so the first runs are not flat;
  zero-effort runs count with weight but cpm 0; no attempts → 0. Every
  `series` fn takes `Borrow<Attempt>` — owned and stored attempts mix.
- **Year chart (M3, actual implementation):** one ratatui `Chart` per
  series with `GraphType::Scatter` — a `·` Scatter of raw cpms (Muted)
  and a `─` Line of the running EWPM (Accent) sharing one y-scale
  (max × 1.2, min 60). Window = last 365 days cut in `App::stats_window`
  (wall-clock `now_unix() − YEAR_SECS`), split into 60 buckets × 6 days
  (bucket = max cpms in the bucket; dots dedup by rounded point so the
  legend is exactly `· All attempts` + `─ EWPM`; the line is
  `[from, 0]`-anchored until the first real bucket). Fixed ticks
  `−12m / −6m / now` (labels only on the first three bounds).
- **Replay semantics:** the viewer replays the run's recorded `KeyRecord`
  log as a keystroke animation (`Replay::step` consumes records by
  elapsed seconds; backspace retracts; wrong keys flash red then settle
  to Strike through; speed 0 = paused). The session engine is NOT re-run
  and nothing is recorded — replay stays display-only.
- **Mouse scope:** capture is held only while `Screen::Stats` is active
  (refcount guard in `main.rs`); mouse events drive the Stats tab only —
  other screens keep keyboard behaviour and plain clicks stay terminal
  selection. Geometry comes from `ui::stats_hit` reusing the same layout
  fns as render, so hit-testing cannot drift; only the visible window
  rows are hit-tested.

## Design — round 2 (drill-down, owner spec 2026-12-18)

Owner requirements, verbatim from the scope conversation: chart "up to a
year", "stretch the time axis" when data is younger; clicking a run
opens a window "where replay is one of the options — the other will be
text info and slice info"; text info opens "a similar screen to the
language one" listing all runs of that text; the EWPM line is replaced
by an IDE "location bar" — `All runs > By Language > English`,
`All runs > Texts > Songs > English > [song] > Slice 123-234`;
"Show text"/"Show slice" just show the text; and **all menu navigation
is stack based — Esc pops one layer and returns to the previous option**.

### Navigation stack (M7) — supersedes the M4 Notes line "click on a run = replay"

`App::nav: Vec<Layer>` above the root selector; empty = root (All runs +
language rows + a `texts` row). Esc and `Left` pop **exactly one layer**;
`Right`/`Down`/`Up` keep selecting inside the *topmost selecting layer*
(`Layer::Menu` or `Layer::Tree` — see M8 note).

```text
enum Layer { Menu { attempt: usize, item: usize },
             Tree { level: TreeLevel, selected: usize },
             Replay(Replay),          // replaces App::replay (M4)
             Viewer { text_id: TextId, slice: Option<(u32, u32)>, scroll: u16 } }
enum TreeLevel { Categories, Category { c: TextCategory },
                 CategoryLanguage { c: TextCategory, l: String },
                 Text { id: TextId },
                 Slice { id: TextId, start: u32, len: u32 } }
```

**Scope** (`Scope::{All, Language(u32), Category(c), CategoryLanguage(c,l),
Text(id), Slice(id,start,len)}`) derives from the topmost `Tree` layer —
no `Tree` layer → `All`. It filters the **run list and the chart**; the
selector body shows the tree *inside* its scope. Slice scope = runs
whose `start..start+len` overlaps the drilled slice. `stats_lang`/
`stats_ewpm`/`stats_ewpm_at` follow the scope (breadth of the selector
column at that level; `All` = every run); the language selector keeps
working at the root.

**Breadcrumb bar** replaces the headline block (panel rows 1–4): rows
1–2 `» All runs > By texts > Songs > en > Love Song > Slice 123-234`
(ellipsized from the left; every crumb clickable — click pops to that
depth; crumb count = nav depth + 1, so hit-testing is arithmetic);
row 3 `EWPM 71 · 312 runs · this year` (EWPM stays in `Chart`'s title
too); row 4 separator. Root with empty stack reads exactly `All runs`.

**Selector body** by top layer: root = `All runs` + languages + `texts`;
`Categories` = categories with counts; `Category` = languages;
`CategoryLanguage` = run count + `open texts ▸` + `open slices ▸` (two
separate actions, owner); `Text` = run count + `open slices ▸`;
`Slice` = run count + `open runs ▸` (pushes `Text(s.id)`; the breadcrumb
still ends at the slice). Enter on a row pushes/pops tree layers; a
breadcrumb click pops to that depth.

### Run menu (M8)

Enter on / click a run pushes `Menu` — a small centered popup anchored
near the run list: **Replay · Text info · Slice info · Show text ·
Show slice**. `↑↓`+Enter select, Esc pops the menu, a click elsewhere
pops it. Text info pushes `Tree{Text}`; Slice info pushes `Tree{Slice}`;
Show text pushes `Viewer{slice: None}`; Show slice pushes
`Viewer{slice: Some(..)}`; Replay pushes the replay layer (replacing
today's immediate open). While `Menu` is on top, `←→↑↓`+Enter belong to
the menu — drill keys pause while the popup is up.

### Viewers (M7/M9)

- `Tree{Text}` reuses the **stats layout as-is** under `Scope::Text` —
  "a similar screen to the language one" for free; its breadcrumb ends
  in the text name (slice crumbs live in the menu, not the crumb trail
  of the text screen).
- `Viewer` uses `stats_layout().viewer` (M4): text fetched via
  `LoadedTexts::open(id, dir)` (store content, builtin fallback);
  line-wrapped to the panel width; the slice highlighted, dim outside;
  scroll with `↑↓`/`PgUp/PgDn`/Home/End + wheel.

### Chart window (M6) — day-span, supersedes M3's fixed 60×6-day buckets

Window = data span, capped at 1 year, min 1 day, padded to a round unit
so ticks land on real dates. `stats_window` becomes a `(from, until)`
pair: `until = max(now, newest)`; `span = until − oldest` clamped to
`[1d, 365d]`, padded up a ladder `1,2,3,7,14,30,60,90,182,365` days;
`from = until − padded`. Buckets = the window split into ~12 equal
calendar-second buckets (`bounds[i] = from + span·i/n`), so one-day-old
data fills the screen with hour ticks instead of 340 empty days. Ticks:
label the first 3 and last 3 bounds — `< 2d` → `hh:mm`; `< ~92d` →
`MM-DD` (new `stamp::day()`); full year → the M3 form `−12m/−6m/now`.
M3's scatter/line rendering and legend hold unchanged — only the
*window* and the *ticks* change.

## Implementation notes (M6–M9, 2026-12-18)

Deltas the design above met in the build:

- **No `Scope` enum.** The filter derives inline from the deepest
  `Layer::Tree` (`App::stats_tree` → `stats_runs`); same rules, one
  type fewer to keep in sync with `nav`.
- **No `open texts`/`open slices` pseudo-rows.** Each tree level lists
  the level below directly (Categories→categories, Category→languages,
  CategoryLanguage→texts, Text→slices, Slice→leaf with an empty
  selector). New key `o` = open/drill the highlighted selector row — at
  the root it is the way into the `texts` tree; Enter on a run is the
  menu, Enter with *no* runs acts on the selector row. `←/→` still walk
  the selector (popping is `Esc` alone), `↑/↓` the run list.
- **Types**: `TreeLevel` holds plain `String` names (the log is the
  dictionary); slice `start`/`len` are `usize` to match `Attempt`;
  `Layer::Menu` stores `(text_id, finished_at)` and re-finds the run, so
  a list that re-sorts under the menu either keeps the same run or
  retires the menu.
- **Leaf layers** (Replay, Viewer) answer only to breadcrumb clicks —
  the lists behind a full-body view cannot be clicked through it.
- **Breadcrumb bar**: 4-row panel, trail row + `EWPM 45 · 31 runs` row
  (no scope word — the crumbs carry the scope). Too-long trails drop
  leading crumbs behind `…`; click mapping (`crumb_at`) walks the exact
  widths the renderer drew.
- **M6 tick simplification**: three labelled ticks (first/mid/now)
  rather than labelling three bounds at each end: `≤ 2d` → `hh:mm`
  (`stamp::hm`), `< 1y` → `MM-DD` (`stamp::day`), full year keeps
  `−12m/−6m/now`. Empty-window message: `no runs in this window`.
- The selector column grew 18 → 20 columns so titles like
  `books · languages` fit.
- `App::stats_scope` and `App::replay` moved into `app/tests.rs` as
  `scope_of`/`replay_of`: production reads the scope from the crumbs and
  the view from `top_layer()`, so the public accessors would be dead
  code.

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
- Click on a run = select **and** open its menu (round 2 superseded the
  earlier "run it" reading — replay is now one menu item among five).
- Very long runs (10 min at 1×) are why speed exists; no seek bar yet.
- Mouse capture hides native terminal selection unless Shift is held —
  noted in help + docs (M5).

## Round 3 — display fixes and structure (owner spec, 2026-12-18)

Owner asks: languages ordered by run count; no fit line; the runs table
gets a heading plus language / text kind / slice columns; all dates
`YYYY-MM-DD`; the chart shows only the two edge dates (left one
left-aligned, right one right-aligned); the Text-info left bar lists the
text itself first, then one entry per slice, and switching entries
switches the view — slice info opens the same page focused on a slice;
the top bar shows the *location* in the menu tree while the escape stack
moves to the bottom (still clickable); the sidebar about twice as wide;
dialogs dim the screen behind them; the show-text page carries the text
metadata (author, year, license, kind, tags). Scope agreed: two
milestones on this branch (M11, M12).

### M11 — display fixes

- **Selector ordering**: `series::languages` and `series::languages_in`
  sort `(count desc, name asc)` — the root selector, the root-language
  index math in `stats_runs` and `crumbs` all read the same order, so
  the index arithmetic stays aligned. Categories and texts keep their
  alphabetical order; slices keep position order (the row index is a
  slice's identity in M12).
- **Chart**: drop the EWPM `Dataset` (no `GraphType::Line`, no trend
  computation) — dots only; the chart title loses `line EWPM …` and
  keeps `· dots are runs`. The EWPM number stays on the scope-panel
  headline row.
- **Axis**: no in-chart x labels; split the chart rect
  `vertical [Min(1), Length(1)]`, render the plot with a bottom margin,
  then draw one Line below: left date at the left edge, right date
  right-aligned (`pad_line` style). Both always carry the year:
  `YYYY-MM-DD` (windows ≤ 2 days append ` hh:mm`). The old
  `−12m/−6m/now` ladder is gone.
- **Dates**: `stamp::stamp` → `YYYY-MM-DD hh:mm` (run rows, menu title —
  the only callers). `day`/`hm` grow the year as above.
- **Runs table**: a heading line inside the panel, then fixed columns:
  `date(16) lang(2) kind(7) text(12) mode(5) slice(≤9) wpm(5) acc(6)`
  (≈ 72 cols with separators; kind = the id's category, slice =
  `start-len`). At 100 columns with the 40-wide sidebar the line
  truncates on the right — so the stats tapes move to a wider canvas
  (`Set Width 1250`, ~125 cols) and the row keeps `acc` visible there.
- **Sidebar**: selector column 20 → 40.

### M12 — structure

- **Text page = the slice page.** `TreeLevel::Slice` is deleted;
  `TreeLevel::Text { id }` selector rows become *text-name row first*
  (scope = all runs of the text) then one row per practiced slice
  (`0-11  n runs`). The layer's existing `selected` picks the row, and
  the **scope follows the selection**: row 0 → whole text, row `k` →
  runs overlapping slice `k-1`. `stats_tree` therefore also exposes the
  top layer's `selected`, and `stats_runs`/`crumbs`/location derive the
  slice from it. At this level ←/→, `o` and clicks only *move the
  selection* (no push) — switching entries switches the view.
- **Menu actions**: "text info" pushes `Text { id }` with `selected = 0`;
  "slice info" pushes the same level with `selected` = that run's
  `(start, len)` position in `slices_of(id)` + 1 (row 0 when the log has
  shifted and the slice is gone). Same page, focused.
- **Top bar = location**: the scope panel's first row becomes the
  logical path in the menu tree — `» stats > all runs`,
  `» stats > languages > en`,
  `» stats > texts > letters > en > tyger > slice 12-34`; a Menu layer
  leaves it at the page below, Replay appends `> replay`, Viewer `> text`.
  Plain label, not clickable. Second row keeps `EWPM n · m runs`.
- **Bottom bar = escape stack**: today's crumb row (root + tree layers +
  the menu/run entry) moves to a one-line strip at the bottom of the
  stats body, just above the footer, drawn like now (`» …`) and still
  clickable (`Hit::Crumb`, same `crumb_at` math, row starts at x = 1).
- **Darkening**: a `dim_region` helper patches every non-blank cell's fg
  to the theme's faint colour. The run menu dims the stats body before
  drawing. Replay and Viewer stop *replacing* the body: the underlying
  page renders, dims, and the view floats over it as a large modal
  (2-cell margins, same block style as the menu). Footer and tab bar
  stay lit.
- **Show-text metadata**: `Layer::Viewer` captures
  `meta: Option<Metadata>` when pushed; under the title a second line
  reads ` author · year · license · category · tag tag `, omitting
  missing fields (`source` skipped — rarely fits). A text that left the
  corpus keeps its "not in the corpus any more" line and shows no
  metadata.

### Tests & gate

Update the render/hit fixtures for the new geometry (crumb row at the
bottom, sidebar 40, chart title, run heading, dates); new cases for
language ordering, dots-only chart, heading columns, selection-switched
scope, slice-info focus, the location line, dimmed backdrop cells, and
the metadata line. `stamp`/`series` unit tests updated. Definition of
done as before: fmt, clippy `-D warnings`, `cargo test --workspace`,
`nix flake check`; stats tapes re-recorded and reviewed as PNGs.

## Round 4 — display polish (owner follow-up, 2026-12-18)

Owner: right-align the counts in the left selector; make the runs-table
text column fill all remaining width; colour-code the table columns with
light accents (not vibrant); the show-text page must be its own page —
the stats page must not peek through; when the screen dims for a popup,
the popup itself stays full brightness. Agreed in scope: the replay view
becomes an own page as well (only the small run menu dims); the quiet
accent scheme is date = soft blue, lang + kind = sage, slice = dusty
rose, mode and accuracy stay grey, wpm keeps the value ink.

**Design.**

- *Selector counts*: the label is padded to a fixed width (32 inner
  columns, ellipsized) and the count is right-aligned to the row's right
  edge, so all counts share one column.
- *Runs table*: the text column takes everything the fixed columns do
  not need — `panel width − 67` (header overhead 64 including the two
  text pads, minus one spacer), floored at 8 and ellipsized like the
  other cells. `runs_panel` gains a `width` parameter.
- *Column colours*: three new theme roles — `table_date` (soft blue),
  `table_tag` (sage, for language and kind), `table_slice` (dusty rose)
  — truecolour plus dim ANSI fallbacks, quiet by construction. Mode and
  accuracy stay `muted`; the wpm keeps its value-colour rule. The
  active row keeps the accents, inactive rows switch the date from
  `faint` to `table_date` so the palette is consistent; the heading
  stays `muted` (column colours belong to the data).
- *Own pages*: the viewer and the replay view are no longer centred
  floating columns over a dimmed page. While the top view is `Viewer` or
  `Replay`, the body holds only that view: it clears the full body and
  draws its own head (metadata line / replay title) plus a one-line
  location strip naming the run, text, kind and action, with `Back` or
  `esc` returning. Nothing of the stats page is drawn behind them.
- *Popup contrast*: the run menu is the only thing that dims the page
  now; its border uses `muted` instead of the near-black `rule` so the
  popup separates from the darkened backdrop (its text was already full
  brightness — the dim pass runs before the popup is drawn).

**Tests.** The viewer test is rewritten for own-page rendering (no
selector or runs rows visible, metadata + location strip visible); the
replay test checks the page body is clear and the strip names the run;
new cases for aligned counts (right-edge column), the full-width text
column, and per-column colours at the known cells. `stats_clicks`
geometry re-verified (runs rows are unaffected). Docs updated
(`doc/stats-tab.md`, `doc/architecture.md`), help lines checked for the
same width budget as round 3, and the stats tapes re-recorded.

**Deviations from the design.** No separate location-strip line was
added inside the views: their existing head lines already name run,
text, kind and action (the viewer's metadata line, the replay's title —
the latter gained `· lang · kind`). One help line was added, which grew
the fixed-height help panel 34 → 35 rows and its test fixture 38 → 39;
`draw_help` carries the panel height, so the two move together.

---

# Round 5: sidebar tabs, aliases, menu colours, fixed chart axis

Owner follow-ups (2026-12-19):

1. The drill-down tree becomes **two sidebar tabs** — by lang and
   texts — toggled by the first navigation-bar element. `Alt+←/→`
   switch tabs, `Alt+↑/↓` move the row selection, `Alt+Enter` opens
   the selected row (same as `Enter`). Text and slice info jump to the
   selected text on the texts tab.
2. Shorten long names: `javascript→js`, `python→py`, `algorithms→algo`,
   `encyclopedic→wiki`; max lang width 4, kinds alias when longer than
   their column, everything else verbatim.
3. Active menus (sidebar + run actions) carry the table's hues.
4. Replay/viewer fill the whole headline..crumbs region; the navbar
   stays.
5. The detail-tab chart draws at a fixed position regardless of the
   headline WPM digits.

**Milestone status.**

| # | milestone | status |
|---|---|---|
| 14 | sidebar tabs, aliases, menu colours, fixed chart axis | implemented 2026-12-19 |

## M14 — design

- **`SidebarTab` replaces the tree.** `Layer::Tree` becomes
  `Layer::Text { id, entry }` (the text page); `TreeLevel` and
  `slices_of` die. `App` gains `sidebar_tab: SidebarTab { Lang, Texts }`
  and one selection per tab (`sel_lang` — counts the synthetic "all"
  row; `sel_text` — counts `all` + text rows). The tab is an *applied*
  scope, not a view filter: selecting a Lang row applies that language
  to the scope; the Texts tab lists texts for the current scope and a
  second tab press back (Left while Texts is active, no page open)
  clears the scope. While a text page is open the tab is forced to
  Texts and the toggle only closes the page.
- **Opening rows** (`Enter` / `Alt+Enter` / `o`): Text row → open the
  page (entry = row); slice row → open the viewer; Lang row → switch
  to the Texts tab scoped to that language. `l` opens the Texts tab,
  `h` closes the page, then steps back to the Lang tab.
- **Texts tab** shows an "all" first row only when unscoped; scoping
  happens through the Lang tab. `info_text` / `info_slice` set the
  Texts tab + `entry` (and `slice` for a slice) and move focus to the
  sidebar — that *is* "the selected text on the texts tab".
- **Crumbs** are two deep at most: `[tab]` or `[tab, text]`. Crumb 0
  = "go to my tab": the Lang crumb clears the entry; the Texts crumb
  clears entry *and* scope (root). Crumb 1 is the text page root
  (entry cleared).
- **Aliases** in a new `ui/short.rs` (display-only; core keeps raw
  ids): `short_lang` (javascript→js, python→py) and `short_kind`
  (algorithms→algo, encyclopedic→wiki). Applied in the runs table
  (lang column narrows 5 → 4), the selector rows, the replay title and
  the location line. The kind column stays 8 wide — the longest kept
  name (`articles`) is exactly 8, and the aliases exist so the two
  overflowers fit it.
- **Menu colours**, reusing the table roles: sidebar rows — language
  rows `table_tag`, slice rows `table_slice`, "all" row `accent()`,
  text rows `text()`, counts `muted()`, focus bar `accent()`. Run
  menu — Replay/Show rows `table_tag`, Info rows the blue `table_date`
  (info reads the run's own blue date line), the text/slice row plain,
  the active line bold with a `▸` marker (the menu opens on the
  current run, so it is active by construction).
- **Fixed chart axis.** `render_year_chart` pads its label column to
  a fixed 4 chars and its count column to fixed 3, so the sparkline
  starts at a constant x for any peak. The Stats headline keeps the
  real `best_wpm` (2 or 3 digits, owner accepted that width), and
  `render_overview`'s stats block gets fixed-width value fields
  (`{value:>6}`) so the year rows shift at most by one character as
  the year count grows, never by the WPM digits. Inside the panel the
  chart's own geometry is now constant.
- **Full-bleed views**: viewer and replay clear and draw their panels
  over `headline.y .. crumbs.end` (no dim, body not drawn behind),
  then `draw_crumb_row` paints the navbar strip over the panel bottom;
  the strip stays live (crumbs pop, mouse hits still resolve because
  the view layers sit above the sidebar/runs in the hit order).

## M14 — tests

- `app/tests.rs`: tree-drill tests rewritten for tabs — tab toggle
  applies/clears the scope, per-tab selections remembered, Alt chords,
  open from the Texts tab, Lang row → Texts tab, info redirect, crumb
  pop; fixtures gain runs whose lang is `python`/`javascript` so the
  aliases are exercised end to end.
- `ui/tests.rs`: runs table shows aliases in the 4-wide lang column
  and 6-wide kind column; sidebar rows carry their kind colours; the
  year chart draws its sparkline at the same x for peak 42 and peak
  765; viewer/replay fills show headline + crumb strip with the panel
  covering the body between them.
- tape 14 re-recorded as the two-tab story; verify VHS sends Alt
  chords (`{alt+left}`) — if not, drive tabs via crumb clicks in the
  tape and keep the chord coverage in unit tests.

## M14 — implementation notes (2026-12-19)

- **Fixed axis**: the labels format as `{peak:>4.0}` — plain `{:>4}`
  on a float keeps its decimals, and `440.0` outgrew the four columns
  and slid the plot 12 cells (caught by `the_year_chart_keeps_its_plot…`,
  the reason the test exists).
- **Crumbs force the tab label**: while a text page is open, crumb 0
  reads `texts` whatever the stored tab was — a page always belongs to
  the Texts tab, and the escape strip must pop to the right place.
- **`short_kind` also matches `encyclopedic-entries`** — that is the
  id the corpus actually stores; the owner's `encyclopedic` alone would
  never fire on real data.
- **VHS cannot drive Alt chords or the mouse** (verified live): there
  is no `Key` nor `Click` command and `Type "{alt+down}"` types the
  letters literally (the `l` even lands on the Texts tab). So sidebar
  *rows* stay Alt/click-only — no plain binding was added for them (runs
  keep plain `↑/↓` per the owner) — and tape 14 (`14-drilldown.tape`,
  now the two-tab story) tells it with plain keys only: `l` steps to
  the Texts tab, `k` picks the run, Enter/`j`+Enter walk the menu. The
  second logged run is a *bash* script head, not python: a VHS `Type`
  string that *starts* with a `\"` escape fails to parse, and
  `#!/bin/sh` needs no quotes.

---

# Round 6: tab strip, sidebar scroll, by-type step-down

Owner follow-ups (2026-12-19), answered by the scope conversation:

1. The available tabs show at the top of the left bar — a **clickable
   tab strip** as the sidebar's first inner line, active tab bold,
   list starts one row below; Alt+←/→ keep working.
2. Walking the sidebar selection past the panel's end **scrolls the
   list's window** exactly like the run list (same `list_window`), and
   the wheel over the sidebar scrolls it too.
3. The Texts tab is **renamed to `by type`** and steps down: kinds →
   languages → texts → page. `Alt+Enter`/`o`/click opens the selected
   row (descend); `Alt+←`/esc step back one level.
4. Entering `by type` **ignores** the Lang tab's selection — no scope
   carry-over from the language row.

**Milestone status.**

| # | milestone | status |
|---|---|---|
| 15 | sidebar tab strip (clickable, themed) + sidebar viewport scroll + wheel-over-sidebar | implemented 2026-12-19 |
| 16 | `by type` step-down: kinds ▸ languages ▸ texts, crumbs/location over the chain, info jumps fill it; docs, tape, gate | implemented 2026-12-19 |

**Deviations.** The rows are drawn by *slicing* the `list_window` range
into the `Paragraph`, not by `Paragraph::scroll` — scrolling a
paragraph whose lines were already windowed double-scrolls and let the
hit-test drift from the render (AGENTS.md gotcha). `selector_panel`
takes the panel `height` and reserves border + strip, so renderer and
`stats_hit` compute the identical window from the same inputs.

## M15 — design

- `selector_panel(app, rows)` gains the panel height: line 0 is the
  strip — `▸ by lang │ by type`, active in `text()` bold (the top tab
  bar's pattern: a mark, not colour alone), inactive `muted()`, the
  separator dim. The rows below run through `list_window(len,
  inner.height − 1, selected)` like the run list, rendered with
  `Paragraph::scroll((first, 0))`.
- `stats_hit` subtracts the strip line, adds the same window offset, so
  a click lands on the drawn row; a strip press is a new
  `Hit::Tab(SidebarTab)` — it closes a text page and switches tabs.
- The wheel follows the mouse: `main.rs` routes Stats scroll events
  through `ui::stats_wheel(app, area, at, up)`, which moves the
  sidebar row when the pointer is over the sidebar list, else does
  what the wheel did before (menu, viewer, run list).

## M16 — design

- **Chain state.** `stats_scope_lang` and `stats_text` die. The ByType
  tab (renamed from `Texts`) owns `stats_type: TypeNav { kind:
  Option<String>, lang: Option<String>, sel: [usize; 3] }` — one
  remembered row per level; the level is derived (`kind`/`lang` set).
  `selector_selected`/`set_selector_selected` dispatch to the level's
  slot; the page's `entry` wins over all of them, as before.
- **Rows.** `SelectorRow` gains `Kind(String)` (table-sage, alias in
  the label). By type lists at level 0 `all` + `series::kinds` (the
  old `categories` rollup, reborn), at level 1 `all` + the kind's
  `languages_in(kind)`, at level 2 `all` + `texts_by(kind, lang)` —
  series gains `kinds` and `languages_in`, and `texts_by` takes both
  filters. The `all` row names its scope: `all` → the kind → the
  language.
- **Scope.** The run list follows the highlighted row at every level:
  level 0 a kind row scopes the kind, level 1 a language row scopes
  kind+language, level 2 a text row scopes the text (the page then
  narrows to the focused slice, unchanged).
- **Keys.** `Alt+Enter`/`o`/click open the row: Kind ▸ descend keeping
  the kind (deeper selections reset), language ▸ descend keeping both,
  text ▸ push its page, `all` ▸ stay. `Alt+←`/esc step back: page →
  language → kind → tab → lang-row → out. `Alt+→`/`l`: from the Lang
  tab enter by type at level 0 (no carry-over), inside by type it
  descends like opening.
- **Crumbs & location.** by type's crumbs are `by type > kind > lang >
  title` — a crumb click pops the chain to that depth (crumb 0 clears
  chain, selections and page). The location line grows the same chain.
  `show_info` (text/slice info) fills the chain from the run's id so
  the page it jumps to reads `by type > poetry > en > tyger`.

## M15–M16 — tests

- `app/tests.rs`: tab-switch via `Hit::Tab` (closes the page); the
  step-down walk kinds ▸ langs ▸ texts ▸ page and its step-back order;
  crumbs/location over the chain; `show_info` fills the chain; the
  Lang tab's row opens by type unscoped.
- `ui/tests.rs`: the strip renders both tabs with the active bold, and
  clicks map to `Hit::Tab`; a sidebar taller than the panel scrolls —
  the last row shows at `End` and the first scrolled away (fixture:
  many kinds); the wheel over the sidebar moves the sidebar row.
- `series/tests.rs`: `kinds`, `languages_in`, `texts_by(kind, lang)`.
- Docs (`doc/stats-tab.md`, `doc/architecture.md`), tape 14 (the
  `14-texts` shot becomes `14-types`: the strip plus the kind rows),
  PNGs re-recorded and reviewed, full gate.

---

# Round 7: browser tabs above the sidebar frame

Owner (2026-12-19): "The by language and by text tabs should be in the
middle border of the window - like browser tabs." Scope answer: **true
browser tabs above the border** — a one-row tab strip drawn *above* the
sidebar panel, the active tab merging into the border line below it.
Round 7 (M17) on this branch; keys, clicks, the wheel and the step-down
keep their round-6 behaviour — only the strip's home moves.

**Milestone status.**

| # | milestone | status |
|---|---|---|
| 17 | tabs inside the sidebar's top border (revised — the notch cut above the panel was rejected), active tab bold in the accent, hit + wheel move; tests, docs, tape, gate | implemented 2026-12-19 |

**Design.**

- **Layout.** `stats_layout` splits the left column vertically:
  a `tabs` row (`Length(1)`) above the `languages` panel (`Min(3)`).
  The right column keeps the full body height — the sidebar panel
  becomes one row shorter, a toolbar under its tab strip.
- **Tab row.** `tab_strip` renders at the `tabs` rect flush with the
  panel's outer edge: `▸ by lang` (9 cols) + a one-column gap +
  `  by type` (9). Active = bold `text()` on a new **`Theme::rule_fill()`**
  background (the rule grey); inactive = `muted()`; the `▸` mark stays
  for monochrome terminals. No `│` separator — browser tabs do not
  have one.
- **Border notch.** After the panel draws, a run of `rule_fill()`
  spaces is painted over the border row *under the active tab* — the
  notch that joins tab to pane. The panel title (`selector_title`)
  moves right-aligned on the border row so the notch can never clip it.
- **Hit-test.** `stats_hit` (Text/None layers, as before) maps the
  `tabs.y` row by column from its left edge: `0..=8` Lang, `9` and the
  empty tail Nothing, `10..=18` Type. The in-panel `strip_tab_at`
  geometry dies with the strip.
- **Wheel + list.** `stats_wheel` needs no strip special case any
  more: over the panel's inner rows it steps the sidebar row (the
  `row > 0` hack dies). `selector_panel`'s window = `list_window(len,
  height − 2, sel)` — borders only.
- **App.** Zero changes: `Hit::Tab`, the keys and the chain are
  round-6's.

**Tests** (`ui/tests.rs`, 100×26 — tab row y5, panel border y6, list
rows unchanged at y7): the strip renders both tabs, the active cell
carries the fill background; the notch replaces the border cells under
the active tab (space + rule fill) and leaves the border whole under
the inactive one; the title sits right-aligned; clicks map at (5,5)
Lang / (14,5) Type with the gap Nothing; the scroll + wheel tests carry
over. Docs (`doc/stats-tab.md`, `doc/architecture.md`), tape 14's
comments, PNGs re-recorded and reviewed, full gate.

**Revision (owner, 2026-12-19).** "This looks ugly. Just put it inside
the top border and highligh the used one with color/bold." The tab row
and the notch died with it:

- `tab_strip` becomes the panel's *top border title* (`Block::title`):
  `▸ by lang │ by type` set into the border line itself; active =
  **accent + bold**, quiet = `muted`, `▸` kept for monochrome. The
  level title (`selector_title`) moves to the border's *bottom*
  (`title_bottom`, ratatui 0.30 has no `Title` struct), where the tabs
  cannot crowd it out.
- `StatsRects.tabs` is gone — the panel spans the full body again, the
  list keeps its row, window = `list_window(len, height − 2, sel)`,
  and `stats_wheel` needed no change (`row_in` already excludes the
  borders). `Theme::rule_fill` and `tab_notch` deleted.
- Hit: a press on the panel's top border row maps by column from its
  first inner cell (`x − (languages.x + 1)`, wrapping so the corner
  answers Nothing): `0..8` Lang, `9..11` the ` │ ` Nothing, `12..20`
  Type.
- Tests: border geometry (tabs y5, list rows y6), accent/muted cells,
  strip strings `▸ by lang │   by type`, clicks (5,5)/(14,5) with
  (11,5)/(30,5)/(0,5) Nothing.

---

# Round 8: ten-column kinds, piped crumbs, human navbar (owner, 2026-12-19)

Owner follow-ups on the revised look: "Expand all places where text
kind printed and make them support at least 10 char text kind." and
"The escape stack indicator at the bottom should not be separate by
arrows, but with pipes to differentiate it from the logical navbar.
The logical navbar should use human friendly names (Statistics insted
of stats, English instead of en, full names of texts from metadata)."

**Milestone status.**

| # | milestone | status |
|---|---|---|
| 18 | ten-column kind everywhere it prints; location says `statistics`, languages their `lang_name`, texts their metadata title (`App::text_title`); crumb strip joined by ` │ `; help, docs, tape, tests, gate | implemented 2026-12-19 |

**Design.**

- **Kind width.** The runs table's `KIND` column grows 8 → 10.
  `short_kind` now aliases only what still will not fit
  (`encyclopedic*` → `wiki`; `algorithms` spells itself out).
  Everywhere with room prints the *raw* kind: sidebar rows, the
  panel's bottom title, the replay header, crumbs and location.
- **Human names.** `location()` starts at `statistics`; languages
  print through `short::lang_name` (en → English, unknown codes as
  stored); texts print `App::text_title` — the corpus metadata
  title, falling back to the id tail — which also replaces the old
  `title_of` id-tail in the runs table, the sidebar rows, the page
  title and the viewer header, so a name never changes shape mid-
  screen.
- **Pipes.** The bottom `crumb_strip` joins its crumbs with ` │ `;
  the location line keeps ` > ` arrows. The separator is the same
  three columns, so `visible_crumbs`/`crumb_at` hit geometry is
  untouched.
- **Alt chords** (same day, shipped with the round-7 revision):
  `Alt+←/→` call `select_tab` — pure tab hops; opening the root
  `all` row (Enter / `Alt+Enter` / `o`) steps one category up via
  `sidebar_back`.
- The help notes for the stats tab reword to the border tabs and
  the root-up chord.

**Tests.** Location/crumb expectations move to `statistics` /
`English` / metadata titles (fixtures title their texts by name, so
the strings hold); the runs-table accent columns shift two cells
right of the kind; the short-names test flips to `algorithms`
visible; the manual's note assertion tracks the new help line.

---

# Round 9: marks gone, chords swapped, bars capitalized (owner, 2026-12-19)

Three follow-ups, one round: "The arrow should not be to the left of
selected items if they are highlighted using color."; "make alt arrows
navigate inside the menu (together with alt enter) and switching
between the tabs is just left right arrows"; "The texts on the nav bar
should be capitilized (Statistics, Songs, By Type)".

**Milestone status.**

| # | milestone | status |
|---|---|---|
| 19 | `▸` dropped from colour-highlighted selections; plain `←/→` switch tabs, `Alt+←/→` navigate the chain; `short::capitalize` for both bars; help, docs, tape, tests, gate | implemented 2026-12-19 |

**Design.**

- **Marks.** The `▸` became a blank padding column everywhere it
  marked a *selected* item — shell tab bar, border tab strip, sidebar
  rows, runs rows, run-menu items — so every column and click zone
  kept its exact geometry (`TAB_COLS` stays 9). The f-screen cursor
  `▸` stays: there it *is* the selection cue, not a duplicate of one.
  Selected = the colour in bold; the strip tests now read the accent
  cell, not the string.
- **Chords** (the round-7 split reversed): plain `←/→`/`h`/`l` →
  `select_tab` only; `Alt+←` → `sidebar_back`, `Alt+→` →
  `sidebar_forward` (open the row, descend, step out at the root) —
  the Alt family now navigates *inside* the menu alongside
  `Alt+Enter`. Root `Esc` still steps back.
- **Capitalized bars.** `short::capitalize` (first letter of every
  word) decorates `crumbs()` and `location()`: `Statistics`, `By
  Type`, `Books`, `Slice 0-11`, `Replay`/`Text`. Identifiers stay as
  stored; the border tabs, table and titles print raw.

---

# Round 10: mirrored chains, row menus, graded colours, stacked dots (owner, 2026-12-19)

Ten items, one round (owner's batch of 2026-12-19, clarifications the
same day): sidebar rows get their `▸` back (column entries stay
arrow-less); the border tabs come closer together; the chart gains a
title describing its rows (`English Songs`, `The Tyger`,
`The Tyger: Slice 0-11` — then run count, then window) and loses the
`dots are runs` legend; the run menu shrinks to **Go to Text** and
**Replay**; `Alt+Enter` opens an interaction menu on the sidebar row
(Lang/Kind: *Open*; Text: *View Text*, *Open*; Slice: *View Slice*);
**by lang mirrors by type** as a full chain (language ▸ kind ▸ text,
descending never leaves the tab); the `all` row is **gone at every
level** — all-runs is the root with its row-scope released
(owner-confirmed); human names come from a **dictionary**
(`encyclopedic-entries` → `Encyclopedic entries`), not auto-capitalisation;
wpm/acc cells ride a **green→red gradient** over the whole scope
(owner-confirmed), lang/kind/text cells a stable **hue per identifier**;
chart dots **brighten when stacked** and the speed axis uses **robust
bounds** with outliers clamped to the top edge and still drawn
(owner-confirmed).

**Milestone status.**

| # | milestone | status |
|---|---|---|
| 20a | stats crate: `kinds_in`, `robust_bounds` (+ tests) | done |
| 20b | chains: `stats_lang: ChainNav`, `StatsScope` (row/all-runs), no `all` row, mirrored rows/scope/crumbs/goto_crumb | done |
| 20c | menus: `MenuTarget` (Run / Selector), two-item run menu, `Alt+Enter` row menu, `focus_text` | done |
| 20d | dictionary names (`kind_name`), chart caption | done |
| 20e | colours: `Theme::tint`/`grade`/`chart_stack`, table + sidebar, arrows back, tighter strip | done |
| 20f | hand-painted bucketed chart: `·` dots, stacked brightness, robust y-bounds | done |
| 20g | tests, help/footer, docs, tape, screenshots, gate | done (superseded by M21) |

**Design.**

- `TypeNav` renames to `ChainNav` and both tabs keep one each
  (`stats_type`, `stats_lang`); `level = kind.is_some() + lang.is_some()`
  serves both since each tab just lists the other facet at its first
  level. New `stats_unscoped: bool` — `Alt+←`/`Esc` at both chains'
  roots releases it once (scope = all runs) before `Esc` leaves the tab;
  any row move or open re-scopes.
- Scope: `App::scope_parts()` returns the (kind, lang, text) triple the
  highlighted row names (or all-`None` when unscoped/a page is open);
  `stats_runs` filters it exactly as before and `chart_scope()` spells
  it into words.
- `Layer::Menu { target, item }` with `MenuTarget::Run` (Go to Text /
  Replay) or `MenuTarget::Selector(SelectorRow)` — the popup, its
  geometry, keys and clicks all size off `target.items()`.
  *Go to Text* clears the stack and fills the **active tab's** chain
  from the run id (no page opens).
- Chart: `series::robust_bounds` (Tukey: `max(0, q1−1.5·iqr)` …
  `q3+1.5·iqr`) sets the y-bounds; dots are bucketed per cell
  (`·` glyphs painted straight into the buffer) and `Theme::chart_stack`
  brightens the ink with the stack count.
- `Theme::tint` = FNV-1a over the stored identifier into an eight-hue
  palette (sidebar rows and the lang/kind/text table cells share it, so
  `en` is the same blue everywhere); `Theme::grade` interpolates the
  theme's red→peach→green over the scope's min/max.
- Strip tightens to ` by lang │ by type` (one padding column per tab,
  `TAB_COLS` 8), sidebar rows are `▸ label` again — column entries
  (runs table, tabs, menus) stay arrow-less.

## M21 — Rounds 11 + 12 (owner, 2026-12-19)

| # | milestone | status |
|---|---|---|
| 21a | `SelectorRow::All` + `StatsScope::AllRuns`: step *out* of either tab's root = one `▸ all runs` entry (crumb/location `All runs`), `Alt+←` never switches tabs, `Alt+→` steps back in | done |
| 21b | selection hotkeys `v`/`w`/`t`/`s` (view row · replay run · jump to text · jump to slice row); `o` removed | done |
| 21c | footer shows only the hotkeys the current selection answers to; help keys line = `enter — menu · alt — sidebar` | done |
| 21d | `▸` on every row selector: menu items + runs table join the sidebar (round 10's "columns arrow-less" rule superseded) | done |
| 21e | tests (app + TestBackend), docs, tapes `13`/`14` reworked for the plain-key flows, screenshots, gate | done (committed `7598783`) |

**Design.**

- `sidebar_back` pops facets, then at a root sets `AllRuns` (nav row 0,
  crumb path collapses to `All runs`); on `AllRuns` it refuses, so root
  `Esc` leaves the tab. `select_tab` re-enters (`Row` scope).
- Hotkeys act on the two selections: `v` reads the top sidebar row
  (Text → whole text, Slice → the slice; facets answer nothing);
  `w`/`t`/`s` take the selected run — `t` = *Go to Text* clearing the
  stack, `s` = `focus_text` + page pushed with the run's slice row
  selected (`entry = 1 + position`).
- Footer `stats_hints` list branch: `v` only over a readable row;
  `w`/`t`/`s` only when the run list is non-empty; nothing else.

## M22 — Round 14 (owner, 2026-12-19)

| # | milestone | status |
|---|---|---|
| 22a | `series::Order {Runs, Name, Recent}` + `ordered()`; every rollup (`languages`/`kinds`/`*_in`/`texts_by`) and `slices_of` take the order; Runs (count desc, ties by name) is the default | done |
| 22b | `App.sort` + `cycle_sort`: `o` forward, `O` back; the held `SelectorRow` is re-found in the new order (direct sel/entry write — no re-scope, no run-highlight reset) | done |
| 22c | navigator bar = `Statistics` + descended facets + page; roots and `all runs` read the lone `Statistics`; location = `Statistics > … > All runs` (no double word) | done |
| 22d | sidebar foot = order chips ` runs ▸ name ▸ recent` (active bold accent, tab-strip style) replacing the location `selector_title`; `tab_name` retired | done |
| 22e | tests (stats Order cycle + rollups, app cycling + slices, ui chips/accent + crumbs), docs, tapes, screenshots, gate | in progress |

**Design.**

- `Order` lives in the stats crate (the ordering is domain of the
  rollups); the TUI holds one `App.sort` shared by both tabs and the
  slice rows. `rollup` now yields `(name, count, newest ts)` so
  `Order::Recent` has something to sort on; ties everywhere break by
  name (slices by their `(start, len)` range, numerically).
- The crumb indices are unchanged from M21 (`0` = tab root), so
  `goto_crumb` needed no edits — only `crumbs()` lost its tab crumb and
  its `All runs` special case (the location keeps `All runs`).
- Cycling re-selects by row *identity*: `cycle_sort` captures the
  `SelectorRow` before changing `sort`, then writes the new index
  straight into `Layer::Text.entry` or `chain_mut().sel[level]`.
