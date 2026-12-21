# Plan: improved-config

Status: **merged** 2026-12-21 (PR #6) — plan + log, kept as history
(M1–M11, Rounds 1–3 complete)
Created: 2026-12-20
Branch: `feat/improved-config` (off `main` after `feat/named-slices` merged)

## Goal

The Config tab reads like the Texts/Stats tabs: a left sidebar of **config
pages**, the page's controls on the right, and a **help window** below the
controls (beside the sidebar) explaining the focused option. Two pages:
**Recommender** (the whole `f`-overlay configuration) and **Text sets**
(user-created named subsets of the corpus, picked in a tree). The run
leftovers (`n`/`p`/`m`/`r`) move to a **popup over Practice** — what `Esc`
actually brings up. The bottom strip stops mirroring the location bar and
instead **describes the escape stack**: rightmost item disappears per `Esc`,
navigation pushes a new one.

## Milestones

| # | Milestone | Status |
| --- | --- | --- |
| M1 | Config-tab shell: page sidebar + body + focused-option help window; Recommender page replaces `Overlay::Reco` (`f` lands on the page) | done |
| M2 | Text sets: core store (`recommendation.json` v3) + page — create/rename/delete sets (`default` locked), corpus-tree subtree picker, `t` jumps to that node in Texts | done |
| M3 | Active-set wiring into the recommender pool + Practice `Esc` popup with the leftovers (`n`/`p`/`m`/`r`, current text, active set) | done |
| M4 | Escape strip: replace the crumb mirror on every stacking tab (Texts, Stats, Config) + help screen + tapes + gate | done |
| M5 | Config picker UX: full-width escape strip at Config's foot; sidebar gloss lines removed; set tree red/yellow/green marks + collapsible sections | done |
| M6 | Unbind `s` from every Stats-tab crosslink (keep slice-map `s`, Texts preview map `s`, all `t` bindings) | done |
| M7 | Core rework: one `RowSet` (prose/code gone from the recommender), `window` merged into `length`, v4 persistence with profiles — the TUI rewired mechanically, the single-panel rebuild is M8 | done |
| M8 | Profile UI: single-panel Recommender page (set row + 5 sliders + set-derived type→language filters), `s` save / `l` load dialogs, `k`/`p` gone | done |
| M9 | Tapes + in-app help re-aimed, every PNG reviewed, full gate | done |
| M10 | Round 3: filters dropdown (`enter` expands the chip rows), denser page sidebar, `l` profile manager (select · `r` rename · `d` delete), static body-panel titles | done |
| M11 | Filter lists go vertical: open dropdown stacks a *types* and a *languages* list, one value per line (the Text sets shape), and the board answers the sets-page keys — `↑↓` value, `←→` cross/enter/exit, `space` toggle, `a` all | done |

## Context

- Today: `Screen::Config` is a centered panel of hotkeys; `Esc` from
  Practice *switches tabs* to it (`goto_config`). `Overlay::Reco` (the `f`
  screen, `Draft`/`DraftPanel` in app.rs) edits `RecoConfig` + `Sources` and
  persists via `persist` to `$TYPETRAINER_ROOT/<profile>/recommendation.json`
  (v2, tolerant reader in core `select.rs`).
- Layouts to copy: `stats_layout` / `texts_layout` in ui.rs — sidebar |
  body with a 1-row bottom strip; top location bar unchanged.
- The shared escape stack (`Layer` nav vec, `Link` markers) and
  `ExplorerNav` tree come from `feat/named-slices` (merged).
- Scope-phase decisions (owner, 2026-12-20): page replaces the `f` overlay;
  an *active set* gates the recommender (`default` = today's behaviour);
  `Esc` from Practice opens a popup, Config tab is reached by `Tab` only;
  the escape strip shows on every tab that stacks; Tab-switching is lateral
  and pushes nothing.

## Design decisions

### Crate placement

- **core** `select::sets` (new submodule): `TextSet` / `TextSets` — pure
  data + membership, serde, unit-tested like the rest of `select`.
- **tui** `app/config.rs` (new module, mirrors `app/texts.rs`): the config
  nav state (`ConfigNav`) and its key handling; ui.rs renders it. No UI in
  core, no rules in ui.

### Data shape (core)

```rust
pub struct TextSet { pub name: String, pub nodes: Vec<String> }
pub struct TextSets { pub sets: Vec<TextSet>, pub active: String }
```

- `nodes` are **corpus node paths** (id prefixes: `"books/en"`, or a full
  text id). A text belongs to the set iff its id equals a node or starts
  with `node + "/"` — so a whole subtree is one stored path, and texts a
  user later adds under that dir join the set automatically.
- `default` is **implicit**: never a `sets` entry, the reserved name,
  active-by-default, and active `default` = no gating at all (today's
  behaviour). Membership API: `TextSet::contains(id)`,
  `TextSets::active_set() -> Option<&TextSet>` (`None` for `default`).
- Persistence rides `recommendation.json` → **v3**: new `sets` + `active`
  members beside `profiles`/`sources`; the reader stays tolerant (a v2 or
  older file just means "no sets, active default"), `FILE_VERSION` bumps.
- Sets gate the pool *with* `Sources`, not instead of it: a candidate must
  pass the filter (CLI + sources chips) **and** the active set.

### Config tab shell (M1)

- Geometry copies `stats_layout`: left sidebar lists the pages; body = the
  focused page's controls; **help window** under the body, right of the
  sidebar, rendering help for the currently focused option; escape strip
  row along the bottom (M4 fills it). The top location bar stays.
- `pub enum ConfigPage { Recommender, TextSets }`; `App::config`
  (a `ConfigNav`) carries the page, the per-page widgets' cursors, and a
  **page history** (config's own escape stack — separate from the
  Stats/Texts `nav`, which stays crosslink-owned and is cleared on tab
  crossing).
- Each option the pages expose names itself and carries a help text; the
  help strings live with the option vocabulary in `app/config.rs` so state
  and manual cannot drift. `↑/↓` (and `←/→` inside a page) move focus;
  `Tab`/`BackTab` still cycle *tabs* (lateral, never pushes).
- **Recommender page** hosts what `Overlay::Reco` had — trial window,
  per-kind row sets (prose/code dials), sources chips — laid out in the
  body; commit persists as `commit_config` does today. `Overlay::Reco` and
  its drawing code are **removed**; `f` from anywhere → Config tab,
  Recommender page.
- `Esc` pops the page history; at the root page it goes to Practice.

### Text sets page (M2)

- Body splits into **set list** (left) and **corpus tree** (right) of the
  selected set. Tree = same shape as the Texts explorer (source roots →
  dirs → text leaves), each node with a tri-state mark: all / some / none
  of its texts in the set. `Space` toggles a **whole part** (subtree all-in
  or all-out).
- Keys: `↑/↓` in the focused column, `←/→` (or `Tab` inside the page)
  between set list and tree; `n` new set (name input), `r` rename, `d`
  delete — all refused on `default` (it may be *browsed*: fully-lit,
  read-only tree). `t` on a tree node jumps to the **Texts tab with the
  explorer placed on that node**, reusing the crosslink machinery (a
  `Link` marker so one `Esc` returns).
- Changes commit + save immediately (same path as the reco config).

### Active set + Practice popup (M3)

- Active set is chosen on the sets page (`a` on a row); the row is marked.
- Gating point: wherever `App` enumerates candidates for the next text
  (recommender pool, `n`'s "next"), keep entries that pass the filter
  **and** the active set; `default` gates nothing. The why-line/footer
  names the set when one is active.
- **Practice popup**: `Overlay` grows a `Quick` variant. `Esc` while
  Practice is up opens it (clock pauses, exactly like `goto_config` did);
  `Esc`/`Enter` closes it back to typing. Contents: the current text's
  identity, `n`/`p` next/prev text, `m` mode, `r` restart, the active set's
  name. These keys leave the Config screen's handler; `?`/`q`/`Tab` stay
  everywhere.

### Escape strip (M4)

- Replace `App::crumbs()` (which re-renders the location path) with
  `App::escape_strip() -> Vec<String>`: **one item per `Esc` still pressed**,
  left→right = bottom→top of the stack. `Esc` removes the rightmost item;
  a navigation action pushes one onto the right. Clicking an item pops to
  that level (replaces the crumb click-hit test).
- Sources per tab (state already stacks — render it as steps, not place):
  Texts = explorer descent history + page + `Link` marker; Stats =
  descended chain facets in descent order + page + viewer/replay layer +
  `Link`; Config = page history; Practice popup = one item. Tab switches
  reset the strip to the new tab's stack; they never push.
- The top **location bar is untouched** — separating "where I am" (top)
  from "what Esc unwinds" (bottom) is the point of the fix.

## Dependencies

None new — serde/serde_json and the persist paths already exist.

## Steps

- [x] M1: `app/config.rs` + `ConfigNav` + layout + Recommender page widgets
      moved from `Overlay::Reco`; help window; `f` rerouted. Verify: unit
      tests (page nav, focus, commit-persist round trip), TestBackend
      layout test, `cargo test -p typetrainer-tui`.
- [x] M2: core `select::sets` (serde v3, membership, locked `default`) with
      doc examples; persist wiring; sets page + tree + `t` jump. Verify:
      core unit tests, state tests (subtree toggle, default refused, `t`
      lands explorer + `Link`), render fixture.
- [x] M3: pool gating (`default` no-op test) + `Overlay::Quick` popup with
      moved keys. Verify: gating unit test, popup open/close/state tests,
      render test.
- [x] M4: `escape_strip()` per tab + click-to-pop; help-screen section;
      new tape `18-config` (shell, recommender, sets tree incl. `default`
      read-only, `t` jump) + popup shots; re-aim the strip tails of tapes
      13/14/16/17; review every PNG. Verify: strip-content state tests,
      full gate incl. `nix flake check`.
      Done: every tape whose `Esc` meant "leave typing for Config" now
      uses `Tab`/the quick menu (03, 04, 04b, 04c, 06, 13, 14, 15, 16, 17);
      the sets page gained `PageUp`/`PageDown` page-walk keys because
      VHS cannot send Alt chords and `18-config` must reach it; help
      tapes 10/12 grew to 960px for the 52-row manual; `12-profile` now
      answers the create-profile prompt (`read_line` wants Enter). Found:
      the footer warning is truncated away on the sets page at tape
      width (long hint row fills the line) — backlog.

## Addendum — Config location bar (owner follow-up, 2026-12-20)

"The config tab should also include the location top bar as every other
tab." `App::location()` answers `Config > Recommender` / `Config > Text
sets`; `config_headline` draws the trail plus a detail row — Recommender:
`{kind} profile · window {n} words · offers {pool}`; Text sets: `{n}
set{s} · offers {pool}` (`gate_pool` shares the quick menu's wording).
The trail-span loop moved to `location_trail`, now used by all three
headline builders. The body panel's bold page title became a quiet note
(" nothing here excludes a text " etc.) — the headline owns the page
name. Layout: `Constraint::Length(4)` headline row above the sidebar /
body / help split; `config_hit` follows automatically. All tape
screenshots re-rendered and the config family reviewed.

## Round 2 — profiles reworked (owner request, 2026-12-20)

Owner scope answers: `window` **merges into `length`**; prose/code
**removed entirely**; a profile = **set + sliders + filters**, saved as
**v4 of `recommendation.json`**; the sources chips are **replaced — the
whole Recommender page is one panel**; `t` stays bound where it is,
**only the `s`→Stats tab crosslinks unbind**; the work rides **this
branch**.

### M5 — picker UX (independent of the core rework)

- **Strip placement**: `config_layout` cuts the strip row from the full
  `area` (like `stats_layout`/`texts_layout`) instead of inside the
  right column, so it starts at the left edge like everywhere else.
  `config_hit` follows the layout as always.
- **Sidebar**: `config_pages_panel` drops the muted gloss line — page
  names only (they overflowed at 1000 px and added nothing the headline
  and help don't say).
- **Set tree marks**: `░/▤/▣` keep, plus colour — nothing selected =
  **red**, some = **yellow**, all = **green**. New theme helpers
  (`set_none/set_part/set_all` or reuse of the typo palette) routed
  through the theme so the ANSI-fallback theme still renders.
- **Collapsible sections**: `ConfigNav` gains `collapsed: Vec<String>`
  (paths, not persisted); `set_tree` skips rows under a collapsed
  ancestor; `Enter` toggles a directory row (leaves: no-op; `t` still
  jumps, `space` still toggles membership). `▸`/`▾` marks the collapsed
  state like the Texts tree.

### M6 — unbind `s`→Stats

Remove `Char('s') => goto(Screen::Stats)` from the Config page, the Help
tab and the finished-run Practice screen. Keep: the Texts preview `s`
(slice-map cycle) and the viewer map `s` — those are not tab jumps. All
`t` bindings stay (sets-tree *open on Texts*, results time-trial). The
quick menu is unchanged (it has no `s`). Footer hints and the help
manual follow; tapes that answered a finished run with `s` re-aim to
`Tab` (M9).

### M7 — core rework (`typetrainer-core`)

- **One `RowSet`**: `RecoConfig { prose, code }` → `RecoConfig { rows:
  RowSet }`; `for_kind`/`for_kind_mut`/`Kind::other` go from the
  recommender. `corpus::Kind` (text classification) and the stats
  scoring `kind_prefs` stay untouched.
- **Window merged**: `slice_budget(window_words)` →
  `RowSet::slice_budget()` = the `length` target, round()ed, always;
  weight `Off` now means only "no preference in the pick".
  `trial::build(entry, mode, words)` keeps its word-count parameter —
  the app passes the budget (whole mode: the run; time trial: the
  ceiling). `App::window_words`, `Draft::window_words` and the whole-
  text fallback go; the CLI window flag is re-aimed to *seed the
  starting slice-length target* (clamped to the length axis).
- **v4 file** (tolerant reader unchanged — it still reads by shape, not
  by `v`):
  `{"v":4,"current":{"set":"winter","rows":{…},"filters":{"languages":[…],"categories":[…]}},
  "profiles":[{"name":"…","set":…,"rows":…,"filters":…}], "sets":[…]}`.
  `Profile` is a core type `{ name, set: String, rows: RowSet,
  filters: Sources }` (`Sources` reused as-is: empty group = all).
  `active` lives on `current.set` — the single gate the sets page's `a`
  also writes. Migration: v1 flat rows / v2 or v3 `profiles.prose`
  become `current.rows`; the `code` rows and the two-profile split are
  dropped (owner decision — prose/code gone); v3 `sets`/`active`/
  `sources` carry over. The writer only ever writes v4.

### M8 — the Recommender page, one panel

The page body is a single panel (no criteria/sources split, no `p`, no
`k` — `DraftPanel` and `Draft::other` die). Cursor rows top-down:

1. **set** row — the active set's name; `←/→` cycles every set
   (same gate `a` sets on the Text sets page).
2. **five criterion sliders** — existing edit model unchanged (`Enter`
   selects, `↑↓` weight, `←→` target); the old window row is gone, so
   rows index 0..5 = `length..novelty`.
3. **types** filter — chips for the categories *present in the set*,
   `←→` moves the chip cursor, `space` toggles; empty = all.
4. **languages** filter — chips for the languages of the set's texts
   *after* the type filter; same keys.

Help window under the body follows the cursor row as today. Headline
detail becomes `profile {name|"unsaved"} · set {active}` (`gate_pool`
wording stays for the quick menu). The whole panel edits the working
profile — an in-memory `Profile` in the App; leaving the page applies it
silently exactly as the draft did.

- **`s` save**: a name-input overlay (the sets page's `Naming`
  mechanism); `Enter` on a new name saves, on an existing name asks to
  confirm (`enter again overwrites`), `default` refused as a name,
  `Esc` cancels. Footer/help name the keys.
- **`l` load**: a list overlay of saved profiles (name + its set), `↑↓`
  select, `Enter` applies, `Esc` cancels; empty store → footer warning.
  A profile naming a deleted set loads `default` with a warning.
- Loading/saving never touches `sets` itself; `q`-quit persists the
  working profile into `current` as today's draft-apply persists config.

### M9 — surface + gate

In-app help (`?`) pages for the Recommender keys and the sets tree
rewritten; footer hints re-aimed. Tapes: `04b-sources`/`04c-reco-*`
re-aim (no `p`/`k`), new `19-profile` (filters from a set, save, modify,
load), finished-run `s` presses become `Tab` (05/12/15 family), `10`/
`12` help screens follow the manual; every PNG re-rendered and
reviewed.

Tests: core — `Profile`/v4 round-trip + tolerant legacy reads,
`slice_budget`, derived type/language candidate lists; tui app — save/
load key flows incl. overwrite confirm and deleted-set fallback,
collapse state, `s`-unbind regressions, window removal; ui — single-
panel render, tree colours via cell styles, both dialogs. Gate:
`fmt --check`, clippy `-D warnings`, `cargo test --workspace`,
`nix flake check`. No new dependencies.

### M10 — round 3 (owner review 2026-12-21): dropdown, denser sidebar,
profile manager, honest titles

- **Filters dropdown.** The two chip rows collapse behind a single
  **filters** row (row 6, `Draft::FILTERS`) carrying a summary of the
  chosen chips (`songs · en`, or `all texts` when both rows are empty)
  and a `▸/▾` state mark. `enter` toggles `Draft.filters_open` —
  runtime-only UI state, re-seeded **collapsed** on every visit, never
  persisted. Open, the *types* (7) and *languages* (8) rows walk below
  it and `enter` on the header closes them again; collapsed, the cursor
  wraps from the filters row back to the set row (`Draft::rows()`
  answers 7 shut / 9 open). The body is thereby two rows shorter until
  the chips are wanted. Footer: `[enter] open filters` /
  `[enter] close`; the help window names the hidden rows and their
  keys.
- **Denser sidebar.** One line per page — the blank line between
  Recommender and Text sets is gone.
- **Profile manager.** `l` opens a vertical selector of the saved
  profiles (the load dialog grown up): `↑↓` cursor, `enter` loads,
  `r` renames the marked profile in place (buffer pre-typed, `enter`
  commits the trimmed name — empty or already-taken names are refused
  in the footer, `esc` cancels the rename but keeps the dialog), `d`
  deletes at once with the footer naming what went. Renaming the
  working profile moves the headline name with it; deleting it turns
  the headline back to `unsaved`. Closing over an emptied store closes
  the dialog. `Overlay::ProfileLoad { sel, rename: Option<(usize,
  String)> }`.
- **Titles.** The body panel says what the page *is*:
  ` Recommender options ` on the Recommender, ` Text set manager ` on
  the sets page — the old `nothing here excludes a text` /
  `which texts may be offered` conditional title is gone (its thought
  still lives in the filters row's help line).

Surface: help-manual lines (`l` manages profiles · `enter` opens the
filters), `doc/recommendation-config.md` + `architecture.md` re-aimed,
tapes `04b`/`19` open the dropdown before touching chips, all PNGs
re-rendered and reviewed. Tests: collapsed cursor skips the chip rows,
toggle, summary text, rename flow incl. collision refusal and working-
name tracking, delete flow incl. emptied store, both panel titles,
manager render. Gate: same four commands. No new dependencies.

## Notes / open questions

- Rename/new-set needs a small text input; the `f` overlay's wordlist
  "other" field already has one — lift it rather than hand-roll again.
- `Sources` chips and text sets both gate the pool on purpose (dimension
  filter vs. explicit picks); if the mix gets confusing in practice, a
  follow-up could merge them, but v1 keeps the two knobs.
- The Recommender page is denser than the old overlay (5 panels): body
  layout must stay readable at 100×30; the tape will show whether panels
  stack vertically or the page splits like the overlay did.
- `default` may not be creatable *as a name* either — creating a set named
  `default` is refused, not just editing the implicit one.

### M11 — round 3 (owner 2026-12-21): the filter lists go vertical

The opened dropdown lists its values the way the Text sets page lists
sets and corpus parts — **stacked vertical lists**, one value per line,
*types* first and *languages* under it, not flowing chip rows. The
board answers the **sets-page key contract**: while the cursor is in a
list, `↑`/`↓` step the value (wrapping), `→` crosses types→languages,
`←` steps one level out (languages→types→header→closed), `space`/`enter`
toggles the marked value and `a` lights or clears the list. `enter` or
`→` on the header opens the fold **into** the lists (types, first
value); `enter` on the header closes it. Lit values keep their
brackets (`[songs 3]`), the `▸` marks the cursor, counts stay.

State: `Draft` sheds the open-state pseudo-rows (`TYPES`/`LANGS`, the
9-row walk) for `filters_in: bool` + `filters_col: FiltersCol` — the
panel is always seven rows and the fold is *inside* the filters row,
exactly as the tree lives inside the sets page. `chip` is the value
cursor of the column in hand (re-read modulo the list, as before).
Help window, footer hints, manual, docs, tapes `04b`/`19` and the PNGs
follow. Tests: opening lands in the types list; `←→` crossing and
stepping out; `↑↓` moves values not rows; toggle and `a` per column;
closing keeps the choices; the seven-row walk holds open or shut.
Gate: same four commands. No new dependencies.
