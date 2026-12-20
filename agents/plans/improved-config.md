# Plan: improved-config

Status: implemented — branch awaiting owner review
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
