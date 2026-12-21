# Architecture

Status: `feat/text-corpus` — corpus, trial modes, selection and picker UI
implemented (plan: `../agents/plans/text-corpus.md`). Working-set decisions
live in `agents/notes/decisions.md`.

## Product

Typing practice on **real, pre-made texts** from a structured corpus. A
trial shows a text; live wpm / raw / accuracy / clock update while typing;
the results banner shows the score. Texts are picked by absolute filters
plus five weighted criteria, and the practice unit is always a **slice** —
a node of the text's named slice tree (or a join of contiguous siblings),
paragraph runs where a text ships no tree — so no text
is ever served uncut. See `text-corpus` and `recommendation-config`.

## Crates

- `crates/typetrainer-core` (lib) — pure domain logic:
  - `corpus` — metadata sidecar types, validation (`build_entry`),
    `Corpus` merge-by-id, computed `word_count`/`avg_word_len`.
  - `trial` — `TrialMode` (`Whole` / `TimeTrial { secs }`),
    `paragraph_window` (cuts only on blank lines), `build` (windows in both modes),
    `named_candidates` (nodes of the text's named slice tree within the
    mode's limit: words in `Whole`, chars in `TimeTrial`, plus joins of
    contiguous siblings) with `resolve_slice_label` naming a practiced
    range, and `slice_candidates` as the paragraph-run fallback for
    tree-less texts).
  - `select` — `Filter` (absolute categories/languages/include/exclude)
    + `RecoConfig` (five criteria, each a `Dial`: a target and a `Weight`
    stop `off · advice · preference · priority · requirement`), weighted
    sampling with all-zero uniform fallback. Nothing in `RecoConfig` excludes
    a text: `shape_score` (its `shape_terms` are the `length` and
    `difficulty` contributions) decays quadratically away from each target
    and is added onto a neutral `1`, while `shape_damp` multiplies a
    `requirement` miss down towards a twentieth of its weight — the soft
    filter that keeps a mass of far misses from out-sampling a hit; the
    model-measured rows (`weakness`, `speed`,
    `novelty`) are weights the app hands to the stats kernel, which adds
    them as further terms of the same sum (`score::Prefs`, `score::Terms`).
  - `engine` — `Session` keystroke ledger; `wpm` counts correct keys,
    `raw_wpm` every keystroke; clock starts on first keystroke and
    `pause`/`resume` freeze it (config screen); `finish_now`/
    `is_early_finish` drive time trials; per-position `typed_at`
    (green/red), `typed_text` (word bar) and `progress` (bar) back the
    practice view. **Free editing**: the run is a stack of `Stroke`s (what
    was pressed, which target cells it wrote), the cursor is the end of the
    last stroke, and backspace pops one — so nothing is ever refused and a
    sealed word is not locked (`current_word` reports the editable region,
    `typed_text` is the run in *engine keystroke units*, one character per
    key). One whitespace keystroke writes a whole whitespace run, so a
    paragraph gap costs one key and one backspace takes it back; a
    non-whitespace key at a gap is a visible `Wrong` at that cell, not a
    no-op. `progress` counts correct keystrokes against
    `required_keystrokes` (non-space chars + whitespace runs), never the
    character index. A run ends only when the text is written **and clean**
    (`remaining_mistakes`, `first_mistake`, `try_finish`); the expired
    time-trial clock is the one thing that still ends a dirty run.
    `misspelled_words` (ever-hit-wrong words) and `speed_series` over the
    pure `sliding_wpm` (5 s average) feed the end screen.
  **Pure**: no terminal I/O, no wall-clock reads inside the math.
- `crates/typetrainer-tui` (bin `typetrainer`) —
  - `cli` — clap: `--texts`, `--id`, `--mode`, `--seconds`,
    `--window-words`, `--category`, `--language`, `--exclude`,
    `-p/--profile` (validated name), `--reset-history`, `--stats-lab`.
  - `loader` — pairs `<name>.json` + `<name>.<ext>` across embedded
    (`include_dir`) / `$TYPETRAINER_TEXTS` / `--texts` roots (later wins
    per id); broken entries warn, never fail.
  - `app` — `App` state machine: a four-tab shell (`Practice` · `Config` ·
    `Stats` · `Help`) plus an `Overlay` (`Reco`), a `Filter` draft, history
    stack, mode cycling, caps-lock heuristic, clock expiry in `on_tick`.
    `Tab`/`Shift-Tab` walk the bar (never a keystroke while typing); every
    tab but `Practice` pauses the session clock — it stays frozen until the
    first keystroke back in practice. The Stats tab owns a **layer stack**
    (`nav`): the text page, a menu (the run's, or the highlighted row's), the
    keystroke replay (the run-info page) and the plain text viewer each push
    a layer, `esc`
    pops exactly one. Below the stack sit **two sidebar tabs** —
    by lang and by type, switched by the tabs in the panel's top border
    or plain `←/→` (the Alt chords navigate inside the list) — each
    *stepping down* a chain of its own (`stats_type` / `stats_lang`:
    kinds ▸ languages ▸ texts by type, the mirror by lang, one remembered
    row per level); the highlighted row scopes the chart and the run
    list, and one step out of the root replaces the list with a single
    `all runs` entry holding the whole log (`StatsScope`, round 11 —
    the Alt chords never hop between the tabs). The event loop feeds the
    replay a frame-derived `dt`;
    leaving the tab drops the whole stack — a hand-picked run or a race
    keeps a snapshot of it, and the return from the run puts the trail
    back whole (owner review 2026-12-21).
  - `ui` — stateless draw: a tab bar (active tab bold in the accent,
    no glyph), rounded panels with a stats row (dim labels, bold values) and a
    `Gauge` progress bar, and one footer on every tab — key caps
    (`[esc] config`) on the left, run status on the right. No colour is named
    outside `ui::theme`: the palette is resolved once at startup into **role**
    tokens (`ok`, `error`, `warn`, `accent`, `muted`, `faint`, `rule`, …),
    hex values when the terminal claims `COLORTERM=truecolor` and the
    nearest of the 16 ANSI colours everywhere else. The practice area
    word-wraps the text with the correct / mistake ink per character (a wrong
    key shows the expected char, a wrong *space* a filled `×` block — a
    coloured space would be invisible); the cursor is a bold reversed block on
    the first untyped character; a race against a stored run reads its own
    inks — yellow where the recording leads, bold darker green where the
    hands do, a yellow block for the recorded cursor (plan `improved-ui` M4);
    a bottom word bar echoes the current word
    being typed, a wrong keystroke staying in the mistake ink (or the block)
    until it is deleted; the end screen is a results view inside the tab body
    — headline stats, a dim provenance line (id · author · license · source
    from the corpus metadata), a braille WPM chart (5 s sliding average as an
    area filled to the zero baseline, axis labels, the average in the title)
    whose average-WPM line is painted by hand as one row of cell-centred `⠶`
    glyphs, and an auto-sized "words you missed" panel listing every miss;
    the help tab is the app's manual (colours, free editing, the finish gate,
    the key map, which palette loaded); the stats tab draws the attempt log —
    a location line (`» Statistics > Books > English > …`, dictionary human
    names) over the
    scoped EWPM with a
    clickable navigation bar (`Statistics`, then the descended facets,
    then the page — no tab names, round 14) at the foot,
    a sidebar whose top border carries the tabs (by lang │ by type,
    the active one bold in the accent, its windowed list scrolling
    like the run list, each row a `▸` mark plus its
    identifier's own stable hue) and whose bottom border carries the
    row-order chips (` runs ▸ name ▸ recent`, round 14, the current
    one bold in the accent),
    a chart whose window is up to a year
    stretched down to the data's span while young (painted cell-by-cell:
    `·` dots that stack brighter where runs overlap, a caption naming
    scope · count · window, outlier-fenced axis bounds with the flukes
    clamped to the edge, its two edge dates under the plot, its axis
    labels a fixed width so the plot
    never moves), the scoped run table (full-width text
    column, per-identifier tints, `wpm`/`acc` graded red▸green across the
    whole scope, aliased short names for
    languages and kinds outgrowing their columns), the six-item run menu
    and the sidebar row menus (`Alt+Enter`) — the run menu the one
    dialog that dims its page — and the run-info /
    plain-text viewers, each filling the whole headline-to-navbar
    region while open
    (`doc/stats-tab.md`) — and is the only tab
    that honours the mouse (`ui::stats_hit` shares its layout so a click
    hits what was drawn — navigation-bar crumbs, the sidebar border's
    tabs, sidebar rows, runs, menu items — and `ui::stats_wheel`
    scrolls whatever list the pointer is over);
    overlays (all tested via `TestBackend`).

## Data and profiles

Everything persisted lives under the **data dir** — `$TYPETRAINER_ROOT` when
set, else `$XDG_DATA_HOME/typetrainer`, else `$HOME/.local/share/typetrainer`:

```
<data>/                          the default profile (no `-p`, or `-p default`)
├── history/YYYY-MM-DD.bin       binary attempt store, one `TTH1` file per UTC day
├── history.jsonl(.v1.bak)       the v1 log — migrated once, then only the backup
├── recommendation.json          working profile + saved profiles + text sets
├── keyboard.json                optional layout override
└── profiles/<name>/             any `-p <name>`: exactly the above, inside it
```

`typetrainer -p <name>` (names `a-z A-Z 0-9 _ -`) runs against a **profile**: a
data root sharing nothing with any other — no inherited configuration, no
shared history, and `--reset-history` wipes only the selected one. Omitting
the flag lands on the data dir itself, so existing installs are untouched.
Profile dirs appear lazily on the first write. `$TYPETRAINER_ROOT` **is** the
data dir when set — the whole layout, every profile included, lives under it,
and it is the one path override that combines with `-p` (it defines their
shared root). The `$TYPETRAINER_HISTORY` / `$TYPETRAINER_HISTORY_DIR` /
`$TYPETRAINER_CONFIG` / `$TYPETRAINER_KEYBOARD` overrides stay absolute
escape hatches that ignore the profile layout — combined with an explicit
`-p` the app refuses to start (exit 2) rather than silently split one
profile's files across two roots. Help and config panels name the active
profile next to the store path (plan `profiles`).

Managing them from the CLI: `typetrainer list-profiles` prints every profile
with its run count and first/last run date; `typetrainer delete-profile
<name>` prints the same summary and removes the profile root after you type
its name to confirm (`-f` skips prompts, for scripts; `default` is the data
dir itself and cannot be deleted — `--reset-history` is the wipe). Starting
with an explicit `-p <name>` that does not exist yet asks *create it? [y/N]*
on a terminal — a non-terminal run creates (a script passed the name on
purpose) and `-f` never asks. The subcommands take no session flags and work
through the profile layout, honouring `$TYPETRAINER_ROOT` (plan `profiles`,
M5/M6).

## Corpus format

```
resources/texts/<category>/<language>/<name>.json   metadata sidecar
resources/texts/<category>/<language>/<name>.<ext>  the text itself
```

Categories: `books`, `speeches`, `letters`, `poetry`, `songs`, `recipes`,
`encyclopedic-entries`, `tech-docs`, `algorithms` (language dir =
programming language); the list is open — a new category is a new dir.
Required metadata: `id` (= location), `title`, `language`, `category`;
`source` required unless `license` is `cc0-1.0`. Optional `slices` — the
text's **named slice tree** (plan `named-slices`): objects of `name`,
an optional `short` (≤ 12 chars, the compact label the runs table
prints — `V1`, `V1 – C`), `start` and `len` (chars into the
trimmed text) with an optional nested
`slices` for children; the autoslicer practices only these ranges (plus
joins of contiguous siblings) and the stats page names its rows after
them. A name is display — the range is the identity — and a tree-less
text falls back to paragraph slicing with the whole text as one
candidate. Trees are validated with the entry (bounds, size), so a bad
tree fails the load. The shipped corpus gives every text a tree,
generated by `cargo run -p typetrainer-core --example seed-slices` and
hand-named where a reader sees structure a heuristic cannot.
The seed corpus (108
English texts: public-domain and CC BY / CC BY-SA / CC0, including modern
lyrics from artists who explicitly dedicated or CC-licensed them) is
guarded by a lint unit test — typeable charset (printable ASCII: every
character must sit on the language's own keyboard; dashes ship as `--` /
`---`, ellipses as `...`), 20–900 words, layout and metadata discipline —
so new entries cannot ship sloppily. Entries containing profanity carry
the `explicit` tag so users can filter them out. Per-component licensing
(code under MIT/Apache-2.0 vs content under
its sidecar license) is recorded in `LICENSES.md`. Entry text is trimmed
of leading/trailing whitespace at load.

## Keys

Plain letters belong to **typing**, so commands never bind letters while
typing. The typing screen is deliberately minimal — `type` practice ·
`bksp` deletes the last keystroke (crossing a space unseals the word before
it) · `Tab`/`Shift-Tab` walk the tab bar — the only way between tabs ·
`Esc` → **quick menu** over the run. While any typed cell behind the
cursor is still wrong the practice panel's **whole border burns red**
(owner review 2026-12-21) — correcting or deleting the key dims it
again. `enter` is a
whitespace keystroke like space: it writes a line break while a run is live.
`Ctrl-D` ends a *time trial* — but only a clean one. The quick menu (the
clock pauses with it) carries the run hotkeys: `n` next text · `p` back
through history · `m` cycle mode (whole/30/60/120s) · `r` restart — these
keep the menu open; `esc`/`enter` close it. A run picked by hand
(plan `improved-ui` M3) trades the walk pair for **`b`** — quit it and
land back on the page it was started from — and its end screen answers
`enter` the same
way; a **race** against a stored run, started with `r` on a stats row
(plan `improved-ui` M4), trades it the same way but lands back on the
stats list. Both returns **re-aim by identity and restore the escape
stack** (owner review 2026-12-21): the breadcrumb trail as it stood when
the run set off is put back, and the fresh attempt's re-sorting cannot
strand the cursor on the wrong row. Left from its **graph** such a run
is over: the screen closes behind you, its *back to practice* markers
retire with it, and the practice tab resets to a fresh recommender run
— a later `Tab` or `Esc` there finds typing, never a finished race's
graph (owner hot fix 2026-12-21). `f` lands on the **Recommender**
page from every tab that owns shell keys, and the config tab (where the
session clock pauses) hosts it as its home page; `PageUp`/`PageDown` (or
the `Alt+↑/↓` chord) walk its two pages. The **Recommender** is one panel
whose single cursor walks seven rows, open or shut —
the *set* row — `←/→` cycle the named
text sets the pool is cut through; the five criterion gauges — `enter`
selects (an `off` row starting at `preference`), then `↑/↓` set its
relevance and `←/→` its slider, `shift` a fifth, `ctrl` three; and the
*filters* header, behind which the vertical lists *types* · *languages*
fold — `enter`/`→` opens them and steps inside, `↑/↓` step the value,
`←/→` cross the lists and step out, `space` toggles, `a`
lights (or clears) the list. `s` saves the whole panel — set, gauges,
filters — as a named **profile**; `l` opens the **profile manager** —
`enter` loads, `r` renames in place, `d` deletes; the headline names
the profile in hand and its gate. **Text sets** names and curates those
sets: `n` name · `r` rename · `d` delete · `a` activate, `→`/`←` cross the
columns to the membership tree, `space` marks a node. `esc` on the tab
applies, saves and returns to typing. The stats tab (its sidebar tabs in
the panel border switch
`by lang` · `by type` — plain `←/→`/`h`/`l` hop tabs; inside a tab the
Alt chords navigate — **never switching tabs** (round 11): `Alt+↑/↓`
moves the row, `Alt+→` descends the tab's own language ▸ kind ▸ text
(or kind ▸ language ▸ text) chain — a text opens its page, a slice
opens the view —, `Alt+Enter` menus the highlighted row (open; a text
adds *Go to Text*, a slice *Go to Slice* · *Go to Text*), `Alt+←` steps
one place back and at the root steps
*out* to the single `all runs` entry, `↑/↓` runs · `enter` menus a run
— View Run Info · Race Against · Focus Text · Focus Slice · Go to Slice
· Go to Text —; the selection hotkeys act without a menu
(round 12, re-aimed by the 2026-12-21 review): `w` opens the
selected run's info page, `r` races it (plan `improved-ui` M4), `t`
crosses to the highlighted slice's node — else the selected run's text
— on the Texts tab, and `s` · `S` focus the sidebar on the selected
run's text · slice, staying on Stats; the
footer shows only the hotkeys the current selection answers to;
`o`/`O` cycles the row order — runs · name · recent (round 14, run
count first by default), the current one named on the sidebar's bottom
border; the navigation bar carries `Statistics` and the descended
facets only — no tab names;
`space` play/pause (opening finished, the first press rewinds and plays),
`-`/`+` speed on the run-info page; clicks and the wheel
work here only · `esc` pops one layer, at the root steps out to
`all runs`, then `esc` is back to typing) ·
`?` help · `enter`/`esc` back to typing · `q` quit. The help tab is the app's
manual, the stats keys there two lines: `enter — menu · alt — sidebar`
and `runs: w info · r race · t to text · s focus text · S focus slice`.
`Ctrl-C` always quits; on the end screen `enter` starts the next text,
`t` opens that text on the Texts tab and `s` scopes the stats tab
to it — each lands above a crosslink marker, so `esc` walks back to the
graph (plan `improved-ui` M1, one-press return from the 2026-12-21
review). Nothing is silently refused while a run
is live, and a run ends only
when its text is typed **and** correct — the footer then counts what is left
to fix. One whitespace keystroke writes a whole whitespace run (paragraph
gaps included). The caps-lock warning is a heuristic (≥3 shifted-letter
misses) — raw-mode terminals expose no real caps state.

## Build

Nix flake (toolchain pinned via `rust-toolchain.toml`, vendor hash via
`Cargo.lock`) — details in `agents/notes/nix-workflow.md`. `resources/` is
embedded via `include_dir` and whitelisted in the flake `src` regex; `tools/`
is the opposite case — developer tooling (the VHS screenshot pipeline,
`tools/README.md`) that the package deliberately never sees.

## Open design questions

- No-repeat sampling (Typre-style bag) if repetition annoys.
- Whether `avg_word_len` means anything for code entries — measured
  2026-12-16 (code 4.78 chars/word, prose 4.37: nearly the same, so the
  difference is *what* goes wrong, not how long the words are). Answered by
  a source selector — text sets and the filter lists (`agents/plans/
  source-selection.md`, `improved-config`); the per-kind criteria that once
  leaned on this measurement were retired with round 2 of the latter.

Answered since this list was written: persisted settings and the XDG stats
store shipped as `recommendation.json` and a per-day binary attempt store
(`history/YYYY-MM-DD.bin`, one `TTH1` file per UTC day, plan
`agents/plans/history-binary.md`; the old `history.jsonl` is migrated once
and kept as `.v1.bak`) (`doc/recommendation-config.md`), and filtering by
category is a planned tab, not a CLI-only affair.
