# Plan: Named slices — metadata-authored slice trees, tree-bound autoslicer, slice-split stats

Status: done — merged 2026-12-20 (PR #5, `feat/named-slices`)
Created: 2026-12-19

## Goal

The autoslicer stops inventing odd paragraph runs: every offered run is a
slice **named in the text's metadata slice tree** (or a join of contiguous
siblings). The stats text page splits by those named slices — a run joins
every slice it touches, showing only the in-slice part of its wpm/acc.
History stays readable as-is (arbitrary stored ranges, no schema change).

## Milestones

Agreed in the scope phase 2026-12-19; keep statuses current
(`planned` | `active` | `done`).

| # | Milestone | Status |
| --- | --- | --- |
| M1 | core: `SliceNode` tree in `Metadata` + `build_entry` validation; tree-bound candidate generation (nodes + contiguous sibling joins, budget rules, implicit whole-text fallback) | done |
| M2 | stats: partial metrics from the keylog (`slice_metrics` — in-slice wpm/acc/overlap), series consume caller-provided metrics | done |
| M3 | tui: text page lists the named tree (indented rows, overlap counts), scope/chart/EWPM/runs follow with partial metrics, slice names in the runs table | done |
| M4 | corpus: seed tool + hand-named slice trees for all 108 texts, per-category commits, corpus validation test | done |
| M5 | practice + docs: slice name in the run title and end screen, docs, tape, screenshots, gate | done |
| M6 | short: `short` label on slice nodes (optional, validated ≤ 12, name fallback), runs-table slice column prints shorts, seeder rules + hand-checked algorithm shorts, corpus + docs refreshed | done |
| M7 | viewer: `s` in the text browser toggles the slice map — `── Verse 1 ──` marker rules over each node, every second node banded, the viewed node highlighted | done |
| M8 | viewer: `s` cycles four map states — off → markings → colours → both; band shading retires for a recursive family palette (children split their parent's hue, the viewed slice reads bold) | done |
| M9 | corpus: aggressive re-slice pass — every leaf over 50 words split at sentence ends (verse: meaningful line ends) into ≥ 20-word `Part N` children, all 108 texts, no node removed or renamed | done |

## Context

- The current autoslicer (`core::trial::slice_candidates`) offers **every
  paragraph-aligned contiguous run** inside the budget — the source of the
  weird slices (e.g. `P2–P4`). One caller matters: `App::pick_candidate`
  (`app.rs`, ~2345); `build`/`paragraph_window` serve only the `--id` CLI
  first-run path and stay.
- History (`stats::history::Attempt`) logs the full keylog
  `(at_secs, pos in whole text, ok[, typed])`, so **any char range can be
  re-metriced after the fact**; `attribution::events` already walks
  "inside the slice, skip whitespace" — the same shape the partial metric
  needs. No history/binary-store schema change is planned anywhere here.
- `App::stats_runs` **already filters by overlap** (`start < a.start +
  a.len && a.start < start + len`) for the current page slice rows — the
  overlap-attribution rule is existing behaviour, only the row source
  changes.
- Corpus: `resources/texts/<cat>/<lang>/<name>.txt|.json`, embedded with
  `include_dir` (`tui/src/loader.rs`) plus on-disk override. 103 texts
  (62 songs, 13 books, 6+6+4+4+4+4 prose/code). Metadata sidecars parse
  into `corpus::Metadata` via serde; a new `#[serde(default)]` field
  keeps every existing sidecar valid.
- Slice rows on a text page today come from history `(start,len)`
  grouping (`App::slices_of`, ordered by `App.sort` from round 14).

## Dependencies

**None.** serde/serde_json already in `[workspace.dependencies]`; the tree
is plain serde; the seed tool is a committed cargo example (justified
under M4) rather than a new dependency.

## Design

### Slice tree (M1, `core::corpus`)

```json
"slices": [
  { "name": "Chapter 1", "start": 0, "len": 1820, "slices": [
      { "name": "Paragraph 1", "start": 0, "len": 410 },
      { "name": "Paragraph 2", "start": 410, "len": 380 } ] },
  { "name": "Chapter 2", "start": 1820, "len": 1602 }
]
```

- `SliceNode { name, start, len, subs }` in `corpus.rs`; char offsets,
  same unit as `Attempt.start/len`. `Metadata.slices: Vec<SliceNode>`,
  `#[serde(default)]` — absent means "no tree".
- `build_entry` validates (one error line per problem, never a panic):
  name non-empty; `len > 0` and `start + len ≤` trimmed text char count;
  siblings sorted by `start` and non-overlapping; every child fully
  inside its parent; depth ≤ 4; total nodes ≤ 256 (pathological trees).
  Gaps between siblings are **allowed** (unattributed text); children
  need not tile the parent.
- Owner ruling (scope phase): a long paragraph with semantically separate
  sentences **may be split mid-paragraph** — ranges are char offsets, so
  nothing forces paragraph edges; the seed script only proposes
  paragraph-aligned leaves.

### Candidate generation (M1, `core::trial`)

- New `named_candidates(text, tree: &[SliceNode], mode, band_chars,
  budget_words) -> Vec<Slice>` — plain `Slice` ranges; labels are
  resolved from the range later (ranges are the identity), so no new
  candidate type was needed.
- Candidate set: for **every sibling list** (the root list and each
  node's children), every **contiguous run of siblings** whose span fits
  the mode's budget (Whole → words, `TimeTrial` → chars, both including
  the gaps between joined siblings, exactly like today's paragraph runs).
  A one-item run of a list is the named node itself. This yields the
  owner's examples: `C1P1`, `C1P2`, `C1P1–C1P2` (children list), `C2…`,
  and `C1–C2` (root list). Joins are **siblings only** — never cousins
  (`C1P2 + C2P1` spans a chapter edge and is not offered).
- Deduplicate identical ranges, preferring the named-node label
  (`C1P1–C1P2` usually equals `C1` → label `C1`).
- Labels: single node → its `name`; a join → `"{first} – {last}"`;
  implicit whole text → `None`. Labels are display-only; **ranges are the
  identity** everywhere else (stats resolve names by range lookup).
- Budget rules keep today's behaviour: a lone oversized node is still
  offered (never cut mid-node); longer joins break at the limit.
  Trailing whitespace is trimmed off the span as today.
- **No tree** (user corpora, future texts): one implicit whole-text
  slice — still offered, never weird.
- `pick_candidate` switched to `named_candidates`; the old
  `slice_candidates` loses its recommender role (kept for
  `build`/`paragraph_window` and the benches). `Trial` gained
  `slice_label: Option<String>`, resolved by `build_slice` through
  `resolve_slice_label(tree, start, len)`: exact node range → its name,
  exact sibling join → `"{first} – {last}"`, anything else → `None`.

### Partial metrics (M2, `stats::slice_metrics`)

- `overlaps((start, len), (start, len)) -> bool` — the shared overlap test.
- `partial(attempt, range) -> Option<Partial>` with
  `Partial { wpm, acc, keys, correct, in_chars }`:
  walk the keylog keeping keystrokes whose `pos` lies in `range`;
  `acc = correct / keys`; time in range = `at(last in) − at(first in)`
  (single keystroke → the run's average pace);
  `wpm = correct / 5 / minutes` — the **net-wpm definition already used
  by the engine**, restricted to the range.
- Fallback: keylog empty (old/trimmed logs) → `wpm/acc` = the attempt's
  stored values; non-empty log but zero keys in range (touching only
  trimmed/never-acked chars) → `None` (the run lists under the slice,
  its metrics show `—`, it is excluded from EWPM/chart).
- Attribution rule (owner): a run belongs to **every** slice it overlaps,
  at every tree depth; each slice's page shows only this partial
  metric. EWPM over a slice scope weights runs by **in-slice chars**;
  chart dots plot the partial wpm. `series::ewpm`/`dots` grow a variant
  taking `(attempt, wpm, weight)` pairs so whole-text scopes keep passing
  the stored values.

### Stats page (M3, tui)

- A text **with a tree**: page rows = text row 0, then the tree flattened
  in document order, indent 2 per depth (`▸ Verse 1`, `  ▸ Refrain`); the
  count is the number of runs overlapping that node (ancestors count
  their own overlaps too — a run in `C1P1` also counts for `C1`).
  Selecting a row scopes chart + EWPM + runs table to the overlap set
  with partial metrics; `v` reads the node range in the viewer; the
  location/caption name the node.
- A text **without a tree**: the page keeps today's history-derived
  `(start,len)` rows — full compat for user corpora.
- Runs table under a slice scope: `wpm`/`acc` columns show the partial
  values; the slice column shows the run's own range resolved against
  the tree — exact node match → name, exact sibling-join match →
  `first – last`, otherwise the raw `s-e` (legacy runs keep raw ranges).
- `Layer::Text.entry` indexes the flattened row list — same shape as the
  round-14 sort (`slices_of` replaced by a `page_rows` that reads
  `meta.slices` first, falling back to history; it keeps honouring
  `App.sort`: runs/name/recent map onto nodes naturally).

### Corpus trees (M4)

- Seed tool: `cargo run -p typetrainer-core --example seed-slices --
  resources/texts` rewrites each sidecar's `slices` from paragraph
  ranges with category-heuristic names (`Verse N` for stanzas with
  repeated-stanza chorus detection, `Paragraph N`, `Part N`, code split
  on comment banners). Justification: 103 texts make hand-drawing ranges
  error-prone; ranges stay mechanical, **names get the hand pass**.
- Hand-naming per category, one commit each: songs/poetry (Verse/Chorus/
  Bridge/Stanza), books (Chapters → Paragraphs, split long paragraphs
  into parts where the owner ruling applies), algorithms (function and
  banner-comment sections), the prose kinds (Section/Paragraph).
- Guard test (loads the embedded corpus): every entry has a non-empty,
  valid tree; every node's cut is non-whitespace-padded; song choruses
  share one name family. The test is the CI gate — a bad tree fails
  `nix flake check`.

### Practice surface (M5)

- Header/end-screen title: `{title} · {slice_label}` when present.
- The why-line and `--id` CLI path unchanged.
- Docs: `doc/stats-tab.md` (named slices), a data-format note in
  `doc/text-corpus.md`, `doc/architecture.md` keys/log untouched except
  the slice wording. Tape `15-slices.tape`: a song with Verse/Chorus,
  practice shot with the named slice in the title, stats page split by
  named slices with partial wpm. Screenshots + full gate.

### Short slice labels (M6, owner scope 2026-12-19)

Every slice also specifies a **short name** for the narrow columns —
starting with the runs table's slice column (12 wide:
`Verse 1 – Chorus` fits as `V1 – C`).

- Schema: `SliceNode.short` — optional (`short` JSON key), validated
  when present: trimmed, non-empty, ≤ 12 chars (`MAX_SLICE_SHORT`,
  the column's width). Missing → the full name is the short, so
  existing sidecars keep loading.
- `resolve_slice_short` (`trial`) mirrors `resolve_slice_label` on
  short labels, nodes and joins alike; the full-name resolvers are
  untouched — sidebar rows, location, chart caption and the practice
  titles keep spelling names out (owner: runs table only).
- The runs table's slice column prints the short
  (`App::slice_cell`); ellipsis stays for tree-less raw spans and
  > 12-char names from hand-made corpora.
- Seeder rules: `Verse k`→`V k` `V1`…; `Chorus k`→`C`, `C2`…;
  `Part k`→`P`, `P2`…; otherwise the name when ≤ 12, else the name
  cut to ≤ 12 at a word boundary. The seed corpus emits an **explicit
  short on every node**; the guard test asserts every shipped node's
  short (present, trimmed, ≤ 12, same name ⇒ same short). The five
  algorithm trees get hand-checked shorts after the re-seed.
- Docs: `architecture.md` sidecar note, `stats-tab.md` slice-column
  sentence; the `15-partial` PNG re-renders with the shortened column.

### Viewer slice map (M7, owner scope 2026-12-19)

The text browser (`Layer::Viewer`, opened by *View Text* / *View Slice*
/ `o`) gains a slice overlay toggled with **`s`** — where the practiced
ranges actually sit in the text.

- `Layer::Viewer` gains `show_slices: bool`. *View Slice* opens with it
  **on** (a slice shown in its tree context is the point of that mode);
  *View Text* opens **off** — the plain reader stays as it is. `s`
  flips the flag; the viewer's shell keys never claimed `s`, so no
  conflict (config/help `s` = stats stays).
- Rendering (`viewer_lines` gains the tree + the flag, the tree comes
  from the layer's own `meta`):
  - **markers** — a rule line before each node's first char:
    `──── Verse 1 ────…` at the top level, children indented two
    columns per level (`  · Chorus ────…`); rule ink, name muted; the
    viewed node's marker is **accented** (whole tree shows, owner
    call). Full names — the viewer has room (M6 scope: shorts live in
    the runs table only). A node starting mid-line breaks the line;
    parent and child markers at one offset stack parent-first.
  - **bands** — every second top-level node wears a background tint
    (`th.faint()`'s ink), so neighbouring nodes contrast while the gaps
    keep the plain page; no band inside the viewed slice, whose
    fg highlight keeps carrying it. Bands shade text cells only, never
    marker lines.
- No tree (or a vanished text): `s` does nothing and the footer shows
  no `s` hint (round-12 rule: hints name only what works).
- Footer gains `s — slices` over the viewer; help screen gets one
  `stats tab` note line. Docs: `stats-tab.md` viewer paragraph, tape
  `16-viewer` (a stored run → text page → View Text → `s` shot;
  View Slice highlight shot), `16-*.png`.

### Viewer map states (M8, owner scope 2026-12-19)

The M7 boolean toggle becomes a four-state cycle: **off → markings →
colours → both → off**. The band shading **retires** — its separating
job is taken by the palette, and three layers at once read as noise.

- `Layer::Viewer.show_slices: bool` becomes `map: SliceMap` — a new
  `pub enum SliceMap { Off, Markings, Colours, Both }` beside `Layer`
  (`Copy + Eq`), with `next()` for the cycle and `label()` for the
  footer. *View Text* opens `Off`, *View Slice* opens `Both` (the M7
  default). `s` (tree present, as before) advances the cycle; the
  footer hint names the state `s` will switch **to** (`s — marks`,
  …, `s — off`).
- **colours** — a recursive *family* palette: `Theme::slice_ink(path)`.
  Top-level nodes take successive hues from the existing `TINTS` ring
  (eight hues, eight distinct ANSI names). Each node's children then
  split **their parent's** hue into two variants — one rotated a few
  degrees toward blue and blended toward white, one toward yellow and
  blended toward the faint ink (hand-rolled HSL trio: `hue_raw`,
  `shift_hue`, `toward`) — alternating by child index, so the two split
  parts still read as the parent's one colour while never wearing it
  themselves. Brightness alone barely reads apart on pastels, hence
  the hue nudge (owner note). The same split recurses at level three;
  level four and below keep their level-three colour (owner scope). The
  ANSI fallback cannot express families: it shifts the ring two steps
  per level and swaps twins for their ring opposites.
- Attribution: the **deepest node containing a char** wears its hue
  (children inside a parent override it); gap text keeps the reader's
  own ink (plain, or muted outside a viewed slice). The viewed slice's
  chars stay **bold** over their hue (owner call); the rest of the M7
  highlight vocabulary (dimmed surroundings, accent rule) is untouched.
- **markings** — the M7 marker rules alone; **both** — markers + hues.
- Removed: `band_regions`, `pad_band`, the band tests — their coverage
  returns as colour and cycle tests (`viewer_lines` takes the `SliceMap`;
  the M7 tests walk the states). New tests: the four-state key cycle;
  nested children variants of their parent (CHAPTER fixture); the
  viewed slice bold in colours; palette top-level siblings distinct and
  families split at both depths, the palette frozen below level three.
- Footer/help wording follows the cycle; `stats-tab.md`'s reader
  paragraph rewritten for the four states. Tape `16-viewer` reworked:
  the three map states over Fat Dracula (`16-marks`, `16-colors`,
  `16-map` = both), the slice view opens `Both` (`16-slice`), and a new
  timed run at the head of *Dorian Gray* whose `Part 1`/`Part 2`
  children nest inside `Paragraph 2` proves the recursion on screen
  (`16-nested.png`).

### Corpus re-slice pass (M9, owner scope 2026-12-19)

Owner rule: splitting large paragraphs/verses may be **more aggressive** —
a leaf over 50 words gets parts; **never** split a single sentence; the
parts created here are **never under 20 words** (pre-existing short
stanzas/paragraphs are natural units and stay). Thresholds are in words.
Implemented by a throwaway generator (not committed): it walks every tree
and only **adds** children — existing nodes are never removed, renamed or
moved, so stored runs keep resolving.

- **Parts never nest inside parts** (owner revision 2026-12-19): the
  third tree level is reserved for chapter-like structure (`Chapter >
  Paragraph > Part`), not for sub-parts of a short excerpt. The generator
  first split oversized `Part N` nodes into `Part Na` children — a
  follow-up flattening dissolved all 27 such containers: the leaves are
  promoted and the paragraph's whole part series is renumbered `Part 1…N`
  / `P1…N` (frankenstein `Paragraph 2` → ten flat parts). Renumbering
  renames some pre-existing leaf parts too — unavoidable for a dense
  series, and harmless pre-release.
- **prose** units = sentences (cut after `[.?!]` + optional closing quote
  only when the next token starts `["'(A-Z0-9]` — guards `Mr.`); boundary
  score 4 at a paragraph end, else 3.
- **verse** units (`songs`, `poetry`) = whole lines — never a mid-line
  cut; scores: stanza break 4, terminal punctuation 3, `,;:"` or `--` 2,
  bare line 1 (owner: line ends, but "ideally only those that make
  semantic sense").
- The planner greedily packs units into chunks of 20–55 words, cutting at
  the best-scored boundary closest to 40 words; a sub-20-word tail merges
  back; a unit that alone exceeds 55 words (one long sentence) may push a
  chunk over 55 and the cut lands right after it — never inside it. If no
  legal second cut exists the node stays whole.
- Result: 63 of 108 files gained 496 parts, then the flattening pass
  dissolved 27 `Part`-inside-`Part` containers across 11 files — every
  part now sits at exactly one level under its paragraph/verse. All 108
  trees re-validated by the loader lint gate. The dart's candidate pool
  went 1050 → 1577 → 1555; tape seed 57 still anchors `Verse 1`.

## Steps

- [x] M1: `SliceNode` + serde + validation (`corpus`), `named_candidates`
      + `resolve_slice_label` (`trial`), `Trial.slice_label`,
      `pick_candidate` switch. Verified: `cargo test --workspace` green
      (92 core incl. 8 new tree tests, 202 tui incl. named-pick test),
      clippy `-D warnings` clean, doc examples pass.
- [x] M2: `stats::slice_metrics` (`overlaps`, `shared_chars`, `partial` →
      `Partial { wpm, acc, keys, correct, in_chars }`) + `series::ewpm_metriced`
      / `dots_metriced` (`ewpm` now delegates — one formula). Verified:
      `cargo test -p typetrainer-stats` (synthetic-keylog cases, doctests),
      workspace green, clippy `-D warnings` clean.
- [x] M3: `page_rows` (tree-or-history), tree rows sorted by `App.sort`
      with 2-col indent + overlap counts; `slice_scope`/`run_metrics`/
      `chart_dots`/`slice_cell`; named `location`/`chart_scope`/
      `stats_ewpm` (partial, weighted by in-slice chars); runs table
      gains a 12-col named slice column + em-dash for unmeasurable
      grazes. Verified: 207 tui tests (5 new: tree list+sort, partial
      scope, slice cell, sidebar names+dash, tree indent), clippy
      `-D warnings` clean, `fmt --check` clean.
- [x] M4: `seed-slices` example (paragraph ranges, song repeat-group
      choruses, book sentence-aligned `Part` branches, code banners);
      seeded all 108 texts (= 103 `.txt` + 5 code files), hand-named
      the algorithm trees, loader guard test over the embedded corpus.
      Verified: `every_seed_text_ships_a_named_slice_tree`, seed tool
      idempotent under `--force`, all cuts non-padded.
- [x] M5: `trial_heading` names the slice in the practice header and the
      results banner (raw span only for unnamed ranges); `TYPETRAINER_SEED`
      pins the recommender dart for the tape; tape `15-slices` (seed 57 —
      re-seeded from 40 in the M9 pass, the corpus change moved the dart —
      → `Fat Dracula · Verse 1`, timed straddle, Verse 1 row with partial
      metrics) rendered and reviewed; docs: `stats-tab.md` named tree +
      partial-metric rules, `architecture.md` `slices` sidecar format,
      `tools/README.md` one-gap-one-keystroke rule.
- [x] M6: `SliceNode.short` + validation + `resolve_slice_short` (core,
      `fn`-pointer pickers — closures as `impl Fn` blew the trait
      recursion limit), `App::slice_cell` prints shorts (tui; sidebar,
      location, caption and titles keep names), seeder `short_for`/`fit`
      + 108-tree re-seed + hand algorithm shorts + guard test demanding
      an explicit short everywhere, docs, tape comment; `15-partial`
      re-rendered — column reads `V1` and `V1 – V2`.
- [x] M7: `Layer::Viewer.show_slices` (*View Slice* on, *View Text*
      off), `s` flips it when the text has a tree (footer `s — plain/
      slices` only then), `viewer_lines` + `marker_rules` +
      `band_regions` + `pad_band`: a rule per node (children indented,
      viewed node accented) and a full-width background band over every
      second top-level node — bands on *nodes* not gaps, owner saw the
      first shot and called gap-banding unreadable. Two bugs the render
      loop caught that TestBackend alone missed: `is_none_or` made every
      char "inside" a slice-less reader so bands never drew there (now
      tested through both entry modes), and a fresh tape instance opens
      ON the practice tab where `s` types (tape 16 escapes first,
      `16-dart` anchors the seed); a probe PTY at 0×0 also exposed the
      year-chart underflow (separate fix commit). 4 ui tests, docs,
      tape `16-viewer` with `16-dart/-plain/-map/-slice.png`.
- [x] M8: `SliceMap` enum (Off/Markings/Colours/Both, `next`/`marks`/
      `colours`/`label`) replaces the M7 bool — View Text off, View
      Slice Both, footer names the state `s` switches *to*; `band_regions`
      + `pad_band` retire for `Theme::slice_ink(path)` — a family
      palette: the root sibling picks the TINTS hue, each child splits
      its parent's into a lighter/darker variant alternating by index
      (twins apart, family intact), the split recurses once more at
      level three and freezes below; Ansi16 shifts the ring two steps
      per level with twins at ring opposites) and `colour_ranges` — a
      document-order containment stack gives the deepest node per char,
      the viewed slice bold over its hue. 4 ui tests (cycle, bold
      slice, nested overpaint, treeless) + 3 theme palette tests — note
      `ink_of` scans below row 0, the muted breadcrumb hides a
      lowercase `a` in `Statistics`; tape 16 reworked with
      `16-marks/-colors` and a Dorian Gray head run whose `Part 1`/
      `Part 2` children prove the recursion (`16-nested.png`).
- [x] M9: corpus re-slice pass (throwaway generator, rules in the M9
      section): 63 files, 496 `Part` children added, then all 27
      `Part`-inside-`Part` containers flattened into their paragraph's
      renumbered `Part 1…N` series (owner: level three is for chapters);
      only node rows touched in the diff, trees re-validated by the
      loader gate, tapes 15/16 re-rendered — the pass moved the dart, so
      the anchor seed became 57 (a throwaway scan test found 57/269,
      deleted after).

## Notes / open questions

- Joins restricted to siblings (scope examples are all sibling joins);
  same-depth-across-parents joins would cross chapter edges — revisit
  only if a real text demands it.
- Partial-wpm denominator is first→last in-slice keystroke (pauses inside
  the slice count, pauses outside do not). Sanity-check on real replays
  during M3; alternatives (sum of in-slice `dt`) rejected for splitting
  boundary dt across ranges.
- Replay always replays the whole run (a run is a unit); starting a
  replay at the slice offset is a possible follow-up, not in scope.
- Whether a parent's own text outside its children ("Chapter 1" with a
  lead-in line before "Paragraph 1") counts for the parent's partial
  metric: yes — the parent is just a range like any node.
