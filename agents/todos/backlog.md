# Backlog

Format: `- [ ] item` — check off when done, add date when finished.

## Roadmap (scoped 2026-12-15, see decisions.md)

- [ ] `feat/text-corpus` — corpus format + loader, trials (whole/time,
  paragraph windows), set + probabilistic slider filters, bundled English
  corpus — merged to main (9355d5d); still awaiting owner live feel-check
  in a real terminal: plan: `plans/text-corpus.md`
- [ ] `feat/practice-stats` — history store, stats views, weakness
  recommender (sliced picks), M4 reduction lab + `--stats-lab` tuning
  feed — all four milestones done on the branch, awaiting owner review +
  merge (then: first real-data tuning iteration per
  `doc/practice-stats.md`); plan: `plans/practice-stats.md`
- [ ] `feat/recommendation-config` (runs on `feat/practice-stats`) — the
  filter overlay is a **recommendation configuration** now: five weighted
  criteria (`off · advice · preference · priority · requirement`; a
  `requirement` miss is dampened to a twentieth, so it is decisive yet
  never a wall) added into one metric
  instead of range filters, every text cut into slices so a run is never an
  uncut text, and the criteria saved to `recommendation.json` — all five
  milestones done on the branch, awaiting owner review + merge together with
  practice-stats (then the first tuning round on real history); the screen
  is cursor-and-select now (`↑↓` cursor, `enter` picks; `shift`/`ctrl`
  modifier steps — a live-terminal feel-check should confirm the modifiers
  arrive, plain arrows work everywhere);
  docs: `doc/recommendation-config.md`; plan: `plans/recommendation-config.md`
- [ ] Scoped 2026-12-16 from the owner's `todo.md`, all three on
  `feat/practice-stats` (owner ruling: no further branches), in this order:
  `plans/ui-modern.md` M1 (VHS screenshots) ✅ → `plans/edit-model.md` (free
  editing, finish gate, keystroke progress, corpus section tags) ✅ →
  `plans/ui-modern.md` M2–M5 (theme tokens, tab shell, gauges, restyle) ✅ →
  `plans/source-selection.md` ✅ 5/5 — merged 2026-12-18 as PR #2 (branch
  cut from main after practice-stats merged; owner OK'd that branch
  2026-12-18). Corpus tags audited against the kind
  rule: the bundled corpus reads clean as-is, no retags (2026-12-18).
  `plans/history-binary.md` implemented 2026-12-18 on `feat/history-binary`
  (3/3: TTH1 day files, one-shot v1 migration, dedup) — awaits review + merge.
  `plans/profiles.md` implemented 2026-12-18 on `feat/profiles`, stacked on
  history-binary (6/6: `-p/--profile` roots under `<data>/profiles/<name>/`,
  clap-validated names, `$TYPETRAINER_ROOT` as the layout root that combines
  with `-p`, `list-profiles`/`delete-profile <name>` with typed-name
  confirmation and `-f`, create-prompt for missing `-p` profiles (TTY-only,
  non-TTY creates), `-p` + file override refused at exit 2, panels name a
  non-default profile; real-binary e2e in `tests/profile_commands.rs`) —
  merged 2026-12-18 (PR #3). `plans/improved-statistics.md` implemented
  2026-12-19 on `feat/improved-statistics`, stacked on profiles (14/14:
  round 1 — Stats main tab, length-weighted EWPM headline, language
  selector, year chart of dots + EWPM line, run list, keystroke replay
  viewer, mouse (`series`, `stamp.rs`, `13-stats`); round 2 — adaptive
  chart window (≤ 1y stretched to the data span), breadcrumb location bar,
  stack-based nav (`Esc` pops one layer), By-Texts drill-down category ▸
  language ▸ text ▸ slice, five-item run menu (replay · text info · slice
  info · show text · show slice), text/slice viewer, `o` drills a
  selector row; tape `14-drilldown`, `doc/stats-tab.md` reworked); round 3
  — languages by run count, dots-only chart with the two edge dates,
  `YYYY-MM-DD` dates, runs table (heading + lang/kind/slice columns),
  40-wide selector, text page = text + one row per slice switching the
  view (slice info focuses one), top location line + bottom clickable
  escape stack, dialogs dim the page behind them, viewer metadata line);
  round 4 — right-aligned selector counts, full-width text column in the
  runs table, quiet per-column colour accents (new theme roles table_date
  / table_tag / table_slice), replay and show-text as own pages (the stats
  page is not drawn behind them), run-menu popup full brightness over the
  dimmed page); round 5 — the drill-down tree replaced by two sidebar tabs
  (by lang · texts) on Alt chords (Alt+←/→ tabs, Alt+↑/↓ rows, Alt+Enter
  opens a row), per-tab selections, `Layer::Text` the only list layer,
  `series::texts_by` rollups, short names in table + sidebar
  (`js · py · algo · wiki`), sidebar + run menu wear the table hues,
  replay/view fill headline→navbar, chart plot fixed whatever the WPM
  digits; round 6 — clickable tab strip atop the sidebar (`Hit::Tab`
  closes a page first), the sidebar list windowed and scrolling like the
  run list incl. the wheel over it (`ui::stats_wheel`), and the Texts
  tab renamed `by type`, stepping down kinds ▸ languages ▸ texts
  (`TypeNav` chain with a remembered row per level, crumbs/location
  over the chain, info jumps fill it from the run's id, entering is
  unscoped); round 7 — the tabs set inside the sidebar panel's top
  border (`▸ by lang │ by type`, active tab bold in the accent, the
  border row clickable, the level title moved to the bottom border;
  `rule_fill`/`tab_notch` from the first cut rejected by the owner and
  removed), Alt+←/→ only switch tabs, and Alt+Enter on the root `all`
  row steps one category up; round 8 — the runs-table kind column is
  ten wide (`short_kind` aliases only what will not fit), kind and
  text names print in full everywhere else (`App::text_title` = the
  metadata title, `short::lang_name` = English…), the crumb strip
  joins with ` │ ` and the location line says `statistics`; round 9 —
  the `▸` marks left the colour-highlighted selections (shell tabs,
  border tabs, sidebar, runs, menu; the f-screen cursor keeps its `▸`),
  plain `←/→`/`h`/`l` only switch tabs while the Alt arrows navigate
  inside the menu with `Alt+Enter`, and both bars print capitalized
  names (`Statistics`, `By Type`, `Songs`) —
  merged 2026-12-19 (PR #4). The
  rest of that todo file (history tab, text→slice tree tab) stays
  unscheduled. Owner:
  the edit model wants a live-terminal feel-check (backspace across a space,
  a typo kept and finished-around, `Ctrl-D` in a time trial), plus the new
  prompts on a real TTY (`-p newname` create-prompt, `delete-profile`
  type-the-name).
- [x] `feat/named-slices` — metadata slice trees: the autoslicer may only
  offer named nodes (+ contiguous sibling joins), the stats text page splits
  by the named slices with partial (in-slice) wpm/acc, all 108 corpus texts
  ship authored trees — M1–M9 done (M9 = aggressive re-slice pass: >50-word
  leaves split into ≥20-word parts); merged 2026-12-20 (PR #5);
  log: `notes/named-slices.md`
- [x] `texts-tab` (on `feat/named-slices`, owner: stay on the branch) —
  the Texts explorer tab: corpus tree sidebar, text page with meta card +
  slice-mapped preview, *Go to Text*/*Go to slice* crosslinks over a
  Stats↔Texts shared escape stack (`Layer::Link`) — M1–M4 + the owner's
  review rounds done (selection previews without entering, slice map
  on the peek and tab-wide — one `s` mode kept across entries, preview
  autoscrolls to the highlighted slice, crosslink escapes in one press;
  tape `17-texts`, help-screen
  section, tapes 13/14/16/17 re-aimed at the new crosslinks, full
  gate); merged 2026-12-20 with named-slices (PR #5); log:
  `notes/texts-tab.md`
- [ ] `improved-ui` (branch `feat/improved-ui` off main, **M1–M4 + the
  owner's 2026-12-21 review round done — awaiting owner review + merge**)
  — M1 the
  slice map cycles on `v` everywhere (persisted in settings v5) and `s`
  on Texts jumps to scoped Stats, results `t`/`s` crosslinks; M2 the
  run-info page (slice + animating speed chart + five-number summary)
  replaces the replay view; M3 pick-to-practice: `r` on a text opens the
  range picker over the slice map, `r` on a slice runs it at once, quick
  menu `b` returns pick/race runs to where they started (`n`/`p` refused
  there); M4 race mode: `r` on a Stats run re-types its slice against
  the stored keystrokes — yellow gap, bold-green lead, yellow recorded
  cursor, `Race ·` headline, finish records an ordinary attempt. Tape
  `20-pick` + `21-race`, help manual + docs re-aimed, full gate per
  milestone; plan: `plans/improved-ui.md`. Review round (owner
  2026-12-21, eight items): results `s` escapes back to the graph; stats
  `v` and the *View* menu items retired (run info + *Go to* replace
  them); run info opens **finished + paused** with the filled
  end-screen chart, 2/5 text · 3/5 side, clock on the bottom border;
  `t` follows the focused slice; `s`/`S` **focus** the sidebar (record →
  text, record → slice page, Texts slice row → its page); the run menu
  is the six-item row (View Run Info · Race Against · Focus Text · Focus
  Slice · Go to Slice · Go to Text) and selector menus gained *Go to*;
  a mistake lights the whole practice border red; `r` on a slice with
  parts opens the picker on its row; pick/race returns restore the
  escape stack and land by identity (`run_nav_return`). Tapes 13–17/20
  re-aimed, docs re-aimed, full gate. Known limits accepted:
  `Shift+↑/↓` (picker end cursor) cannot be taped (VHS shift-chord rule,
  `tools/README.md`) — TestBackend covers it; the help manual is exactly
  full (54 lines, panel 56) — any new line needs another height bump.
- [x] `improved-config` (branch `feat/improved-config` off main, all
  ten milestones done 2026-12-21 — round 1 M1–M4, round 2 M5–M9, round
  3 M10 — merged 2026-12-21, PR #6) —
  config tab as pages (Recommender replaces the `f` overlay, Text sets =
  named corpus subsets gating the recommender) with a focused-option
  help window; Practice `Esc` quick menu for the run leftovers; escape
  strip replacing the crumb mirror on Texts/Stats/Config; sets pages
  also walk on `PageUp`/`PageDown` (VHS cannot send Alt chords); tape
  `18-config`, all tapes re-aimed at the quick-menu key paths; plan:
  `plans/improved-config.md`. Round 2 (owner scope 2026-12-20): the
  working profile is **one** — the window row merged into `length`
  (`slice_budget`, clamped axis), the prose · code kind profiles retired
  (per-kind normalisation stays in the stats kernel); profiles are named
  save/load bundles (set + rows + filters) in `recommendation.json` v4,
  read by **shape** not version, with `s`/`l` dialogs (overwrite asks
  once, deleted set falls back to `default`); the Recommender is one
  eight-row panel — set row (`←→` cycles, starvation-guarded), five
  gauges, types · languages chips derived from the active set (chosen-
  but-missing values ride at 0, set swaps prune); `s` unbound from every
  Stats crosslink (`Tab` ×3 walks there), `k`/`p` and the draft panel
  gone; tapes 04/04b re-aimed, `04c-kinds`→`04c-set`, new `19-profile`,
  06/13/14/15/16 walk over with `Tab`; every PNG re-rendered + reviewed,
  full gate incl. `nix flake check`. Round 3 (owner scope 2026-12-21,
  M10): the chip rows fold behind a **filters** header (`enter` toggles
  the two rows, summary `songs · en` / `all texts`, collapsed on every
  visit); the page sidebar is one line per page; `l` is a **profile
  manager** — `enter` loads, `r` renames in place (empty/taken refused,
  working name follows), `d` deletes at once (emptied store closes the
  dialog); static body titles `Recommender options` / `Text set
  manager`. Tapes 04b/19 re-aimed (open the fold; new `19-rename`
  shot), manual + docs re-aimed, every PNG re-rendered + reviewed, full
  gate. M11 (owner 2026-12-21): the two chip rows became **stacked
  vertical lists** (types first, languages below, one value per line —
  the Text sets page's shape) folded inside the filters row; the board
  answers the sets-page keys — `↑↓` value, `←→` cross types↔languages /
  step out (`←` past the header closes the fold), `enter`/`→` on the
  header opens *into* the lists, `space` toggles, `a` lights a list;
  `Draft` trades the pseudo-rows for `filters_in` + `filters_col` and
  the panel is always seven rows. Tapes 04b/19 re-aimed, manual + docs
  re-aimed, every PNG re-rendered + reviewed, full gate.
  Follow-ups found on the tape pass:
- [ ] Footer warning truncates away on the sets page at tape width (the
  long hint row fills the line, `pad_line`): refusal warnings never
  render there (see `18-default.png`) — prune hint caps when
  `app.warning` is set
- [ ] The Recommender's filter-list and selected-row footers overflow ~100
  columns outright (the round-2 `[s] save [l] load` made them longer):
  the status right side collides mid-word ("quitwhole") on a 100-col
  terminal — same `pad_line` family as the item above; the 04b/19/04
  tapes went to 1250 px to render clean, terminals need the prune
- [ ] `screenshots.sh` wipes the per-tape data dirs but never `$OUT`:
  PNGs of deleted tapes linger (the retired `04c-kinds` shots did) —
  prune `$OUT/*.png` whose tape is gone
- [ ] Superseded by practice-stats (2026-12-16): `feat/run-stats`
  per-word/per-key stats store and `feat/recommender` next-text scoring
  — both are implemented there in richer form (situation model)
- [ ] Corpus growth: English pass done — 108 texts across 9 categories with
  a lint gate (milestone 6 + song drops incl. modern CC lyrics,
  2026-12-15); remaining: more
  languages (format is ready; content-only work), more code languages under
  `algorithms/`, continued growth for the recommender pool

## Product

- [ ] Re-typing a stored run, replay-anchored variant: type along a
  replay and mark the slice to practice with `Shift` — the owner
  deferred it beyond `improved-statistics` (2026-12-18); the race
  (`improved-ui` M4, `r` on a stats row) already re-types a stored run's
  whole slice against its keystrokes; what remains is the replay-page
  entry with `Shift`-marked sub-ranges
- [ ] `Tab` jumps to the next mistake (consumes the new
  `Session::first_mistake()`): under free editing a slip can sit anywhere
  behind the cursor, and fixing an early one currently means backspacing over
  everything after it. Accepted cost for now — see `plans/edit-model.md`
- [ ] Practice footer when a run is stuck at its last cell: point at the word
  that is wrong, not just the count (`08-gate.png` is that state)
- [ ] In-app user help: `?` help overlay grows with each feature (policy:
  user help lives in-app, see AGENTS.md "Documentation")
- [ ] No-repeat trial sampling (Typre-style bag) if repetition annoys in
  practice — see plans/text-corpus.md notes
- [ ] Themes / config file (TOML) once settings exist worth persisting
- [ ] Command palette (keyboard-first config, monkeytype-style)
- [ ] Timed runs store the range they were *offered*, not the typed prefix:
  a Ctrl+D run early-stopped in the chorus is still assigned to every slice
  of its window (untouched nodes show it with em-dash metrics — the
  `named-slices` partial rule). Feature (the intent was measured) or noise
  (a run "on" chars never typed)? Revisit with real history (2026-12-19)

## Engineering

- [ ] Add `LICENSE` (repo currently has none) and set `meta.license` in flake
- [ ] Consider a CI workflow that only runs `nix flake check`
- [ ] Cross-check other systems occasionally: `nix flake check --all-systems`

## Done

- [x] Timed vs whole-text mode decision → both, as trial modes (2026-12-15)
- [x] Text selection story → corpus filters (2026-12-15)
- [x] Word-list generation mode → dropped, real texts only (2026-12-15)
- [x] UI tests with `ratatui::backend::TestBackend` — pattern used
  throughout text-corpus + practice-stats (2026-12-16)
