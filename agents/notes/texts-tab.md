Plan: texts-tab — text explorer tab

Status: done — merged 2026-12-20 (PR #5 with named-slices)
Created: 2026-12-20

## Goal

A fifth tab, **texts**, between config and stats: a read-only text
explorer over the corpus. Left sidebar mirrors the corpus directory
structure (corpus ▸ Built in ▸ category ▸ language ▸ text), the body of a
text page shows its **metadata and a scrollable preview** (with the
slice map) instead of stats' graphs and runs. Stats' *Go to Text* /
*Go to slice* actions point here, and the two tabs share the escape
stack so `Esc` returns from a crosslink.

Branch: stays on `feat/named-slices` (owner: "this relates to named
slices") — it rewires that feature's crosslinks and reuses its viewers.

## Milestones

| # | Milestone | Status |
| --- | --- | --- |
| 1 | Screen + tab bar + explorer sidebar (corpus ▸ Built in ▸ dir tree, alt-arrows) + top location bar + crumb strip | done |
| 2 | Text page: metadata panel + preview (arrows scroll, `s` slice map, slice rows in the sidebar) | done |
| 3 | Crosslinks: *Go to Text* / *Go to slice* re-aimed; shared escape stack (`Layer::Link`) | done |
| 4 | Help-screen keys, tape 17 + audit of Tab-using tapes, full gate, docs | done |
| R | Owner review round: preview follows the explorer cursor, autoscrolls to the highlighted slice, crosslink `Esc` in one press | done |
| R2 | Same round, follow-up: the slice map works over the selection too (`s` on the peek, state carried into the page) | done |
| R3 | Same round, follow-up: the slice map is one tab-wide viewing mode — kept when switching between entries (peek, page, crosslink) | done |

## Context

Owner scope (2026-12-20, question tool): structured like stats but
metadata + preview; sidebar = explorer, top level a single **Built in**
corpus entry; **alt-arrows navigate the sidebar, normal arrows scroll
the preview**; same top location bar; preview **reuses the slice map**
(`s` cycle); *Go to slice* — "the texts tab will show slices the same
way the statistics tab does now" (sidebar rows like a stats text page).

Machinery to mirror (app.rs): `App::nav: Vec<Layer>` escape stack
(`Esc` pops exactly one layer), `ChainNav` remembered-row chains,
`selector_rows`/`open_selector_row`, `on_stats_key` dispatch
(alt-chords → `on_sidebar_alt`, top-layer views first), `crumbs()` /
`location()` / `crumb_strip` chrome, `Layer::Viewer` + `viewer_lines`
(ui.rs) for the wrapped text and `SliceMap` rendering, `focus_text` /
`focus_slice` (the stats-side jump targets, ~app.rs:1851/…:).

Gotcha honored: TestBackend fixtures must include multi-paragraph and
scrolled content (AGENTS.md — a single-line fixture hid a range panic).

## Dependencies

None new — all rendering and navigation reuses ratatui 0.30 and the
existing crates.

## Architecture decisions (phase 2, locked here)

1. **Screen** — `Screen::Texts` between `Config` and `Stats` in
   `Screen::TABS` (Practice, Config, Texts, Stats, Help), label
   `texts`; `index()`/`shifted()` shift stats/help. No dedicated letter
   hotkey — reach it with `Tab`/`Shift+Tab` like the others reach help
   (only stats got a shortcut, `s`); revisit if the owner asks.

2. **Shared escape stack** — `App::nav` becomes one cross-tab
   back-stack with two new layers:
   - `Layer::Link { from: Screen }` — a marker pushed *by a crosslink*.
     While it is the top layer the destination tab shows its root; the
     stack below it is the source tab's untouched state. `Esc` pops it
     and sets `screen = from` (so stats reappears exactly where the run
     menu was opened).
   - `Layer::TextsPage { id, entry, scroll, map }` — the texts text
     page; `entry` picks the sidebar row (0 = the text, `k` = the
     `k`th slice), `scroll`/`map` drive the embedded preview.
   Rule for mixed stacks: each tab's keys and drawing read
   `nav.last()`; a top layer belonging to the *other* tab behaves like
   this tab's root (lists drawn, stack untouched). `Link` is "root"
   for whichever tab is active. `Esc` at the texts root steps the
   explorer back first (like stats' `all runs` release), and only
   leaves the tab once at the corpus root with no `Link` below.

3. **Explorer state** — `App::explore: ExplorerNav { category:
   Option<String>, lang: Option<String>, sel: [usize; 4] }`, the
   `ChainNav` mirror for four levels: source → category → language →
   text. Levels derive from `corpus.entries()` **alphabetically** (the
   directory structure), not from attempts: Built in (count = texts),
   categories and languages (count = texts inside), texts (count =
   words). New submodule `app/texts.rs` (`impl App`) holds rows, key
   handling and the crosslink — app.rs is 3 k lines already.

4. **Text page** — sidebar: row 0 the text itself, rows the **named
   tree flattened in document order** (every node, practiced or not —
   unlike stats' `page_rows`), count = node word count. Body: metadata
   panel (title, author, year, language, category, licence, source,
   tags, words, slice count) + preview pane built on `viewer_lines`
   (wrap + `SliceMap` marks/colours). Keys: `Alt+↑/↓` the sidebar,
   `Enter`/`o` on a slice row focuses it (bold highlight + scroll to
   its first line, row 0 = whole text), `↑/↓ PgUp PgDn Home End`
   scroll, `s` cycles the map, `Tab`/`?`/`q` shell keys, `Esc` closes
   the page. Plain `←/→` do nothing (no sidebar tabs here).

5. **Crosslinks** — one target `goto_texts_text(id, slice:
   Option<(start, len)>)`, called from the run menu's *Go to Text*
   (replacing the `nav.clear()` + `focus_text`) and the `t`/`s`
   run hotkeys: push `Layer::Link { from: Screen::Stats }` (a top
   `Link` is replaced, never stacked), fill `explore` from the id
   (rows = alphabetical positions), push `TextsPage` with `entry` at
   the node whose range the slice names (+1; no node → row 0, the
   stats rule). Stats' own nav stays intact below the marker.
   *View Text* / *View Slice* selector-menu items stay stats viewers —
   only the *Go to* actions move (owner).

6. **Chrome** — `location()`/`crumbs()` grow a texts branch:
   `Texts > Built in > books > english > <title>`; the bottom crumb
   strip mirrors it (clickable pops, reusing the hit-test pattern);
   footer hint row for the texts keys. Mouse: crumbs + sidebar rows
   clickable in M3; clicking the preview body is a follow-up.

## Steps

- [x] M1: `Screen::Texts` (+ TABS/index/label, tab bar, `goto`),
      `ExplorerNav` + `explore_rows()` in `app/texts.rs`, sidebar panel
      rendering (counts column, highlight), alt-arrow + `Enter`/`o`
      navigation incl. back/forward, location bar + crumb strip, body
      placeholder. Test: rows per level + counts, chain step in/out,
      TestBackend smoke render.
- [x] M2: `Layer::TextsPage`, page sidebar rows (text + full tree),
      metadata panel, preview via `viewer_lines` with map + highlight
      + scroll, `on_texts_key` dispatch (alt chords → sidebar, plain
      arrows → scroll, `s`, Enter focuses slice). Test: multi-paragraph
      scrolled fixture renders, slice focus scrolls to node, `s` cycle.
- [x] M3: `Layer::Link`, `goto_texts_text`, rewire run menu item 0 +
      `t`/`s` hotkeys, Esc-across-tabs semantics (page → explorer root
      → stats stack), foreign-top-layer-as-root rule in both tabs.
      Test: full round trip stats run-menu → texts → Esc → Esc → stats
      with its layers on top; `Link` replacement not stacking.
- [x] M4: help-screen texts section + footer hints, tape
      `17-texts.tape` (open tab, walk tree, open text, map cycle,
      Go-to crosslink) + re-render + review PNGs, audit
      `04b-sources.tape` (the only Tab-pressing tape) and re-render if
      the tab order change shows, gate: `fmt --check`, `clippy -D
      warnings`, `cargo test --workspace`, `nix flake check`.
- [x] Verify each milestone with `nix develop -c cargo test -p
      typetrainer-tui` + targeted TestBackend tests; tapes via
      `XDG_DATA_HOME=... vhs --quiet tools/tapes/17-texts.tape`.
- [x] R (owner review 2026-12-20): a *selected* text previews without
      `Enter` (`App::texts_preview` + an `ExplorerNav::preview` browse
      scroll, `↑/↓` and the wheel scroll the peek); `texts_follow`
      rides every cursor move, so the page autoscrolls to keep the
      highlighted slice in focus; a crosslink escapes as one unit —
      page + marker pop together (`Alt+←` stays the stepwise walk);
      help and hints reworded, tape 13/14 escape tails one shorter,
      `17-preview.png` shows the peek, all PNGs re-rendered/reviewed.
- [x] R2 (same round, owner: "the slice preview should also work on
      selection"): the peek carries a slice map — `s` cycles it over
      the merely selected text (tree-less texts stay plain), the wheel
      and arrows keep the map, and entering carries the chosen state
      into the page; footer gains the `[s] …` hint over a peek; tape
      17 shows `17-peekmap.png` and its map shots shift one cycle.
- [x] R3 (owner: "the slice map should remain the same when switching
      between entries"): the map becomes one tab-wide viewing mode —
      `App::texts_map` replaces the per-page `Layer::TextsPage.map`
      and the peek's own; `s` anywhere cycles it, every peek, page and
      crosslink opens in it (stats' viewers keep theirs); tape 17's
      crosslink now opens in the kept `both`.

## Notes / open questions

- Built in is the only corpus entry; future roots (`--texts` dirs) can
  appear as sibling source rows — `ExplorerNav` may then need a
  `source` field (kept at level 0 with one row for now).
- Explorer order is alphabetical (it mirrors directories); stats'
  run-count ordering (`o`) does not apply — no sort cycling here.
- Count column meanings differ per tab by design (texts: words/texts,
  stats: runs).
- Mouse hit-testing on the texts sidebar is kept cheap (rows +
  crumbs); a click-to-scroll preview is a follow-up if wanted.
- Review rounds R–R3 softened three locked calls: decision 4's *Enter
  focuses a slice* became **follow on every move** (the pane scrolls
  with the highlight, and a selected text previews without entering);
  decision 2's one-layer-per-`Esc` now holds only for browsing — above
  a `Link` marker the page and marker pop together, since the explorer
  under them was *placed* by the jump, never walked to (`Alt+←`
  remains the directory-at-a-time walk); and decision 2's
  `Layer::TextsPage { .. map }` is gone — the slice map is a **tab-wide
  viewing mode** (`App::texts_map`, R2+R3): `s` anywhere cycles it and
  every peek, page and crosslink opens in it, so it stays the same as
  the entries switch. Stats' own viewers keep their per-view map.
