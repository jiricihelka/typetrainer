# Plan/log: text-corpus

Status: merged into main 2026-12-16 (feat branch, fast-forward to aee74bc)
Created: 2026-12-15

## Goal

`typetrainer` selects real, pre-made texts from a structured corpus and turns
them into typing trials in two modes (whole-text, time trial). Done = a real
bundled corpus validates, loads from embedded + runtime dirs, is filterable by
set/text-list plus probabilistic sliders, and produces trials the existing
engine can run.

## Milestones

| # | Milestone | Status |
| --- | --- | --- |
| 1 | Corpus format: metadata schema, loader, validation (core) | done |
| 2 | Trial model: whole-text / time-trial, paragraph windowing (core) | done |
| 3 | Selection: set filter + probabilistic slider weights + sampling (core) | done |
| 4 | Bundled corpus (`resources/texts/`), English-first | done |
| 5 | TUI: mode/text switching, trial end conditions, caps-lock hint | done |
| 6 | Corpus expansion: ≥30 English texts, 9 categories + seed-corpus lint | done (49 texts) |

## Milestone 6 — corpus expansion (scope agreed 2026-12-15)

The recommender feature needs a large pool to choose from, and whole-text
runs of the current 7 entries take under a minute. Goal: **≥ 30 embedded
English texts (~40 aimed)** across nine categories, curated so whole-text
mode is a 1–3 minute run for typical speeds. No code-language expansion
beyond a small CC0 code set; no other human languages.

| # | Sub-milestone | Status |
| --- | --- | --- |
| 6.1 | Seed-corpus lint test (embedded corpus gate: size, charset, metadata) | done (gate 17 → 30 at final QA) |
| 6.2 | books: +10 public-domain prose excerpts | done |
| 6.3 | speeches + letters (PD) | done |
| 6.4 | poetry + songs (PD/traditional) | done (+2 song drops after QA) |
| 6.5 | encyclopedic-entries + recipes (CC0 originals) | done |
| 6.6 | tech-docs + code entries (CC0 originals) | done |
| 6.7 | Docs (architecture corpus section) + final QA | done |

### Content policy

- **Licenses: `public-domain`, `cc0-1.0`, `cc-by-4.0` or `cc-by-sa-4.0`**
  (set widened 2026-12-15 for modern lyrics; BY-NC/ND rejected — NC
  encumbers a commercial future, ND blocks our typography normalization;
  BY-SA admitted once the app itself was committed to the MIT/Apache-2.0
  dual license: code and content are licensed per component — see
  `LICENSES.md` — so SA never conflicts with the code license). PD prose
  is fetched from Project Gutenberg with the ebook URL in `source`; CC BY
  text is taken only from an artist-published page stating the BY license
  (the `source` URL serves as the attribution, shown in the TUI
  provenance line); anything we author is written as CC0. No site-scraped
  modern text, no modern lyrics without an explicit dedication.
- **Length:** prose/docs 150–600 words (whole-text ≈ 1–3 min at
  50–80 wpm); poems/songs/short speeches may go down to the lint floor
  of 20 — a recommender picks fitting texts per run later, so the gate
  only rejects scraps. Excerpts
  cut at paragraph boundaries, title marked "(excerpt)" or "(opening)".
- **Text hygiene:** LF line endings, no tabs, no trailing spaces, PG
  boilerplate stripped, archaic glyphs normalised (long-s, ligatures).
  Charset whitelist (lint-enforced): printable ASCII plus `’ “ ” – — … é`.
- **Metadata:** author/year/source/license always set; `tags` carry the
  style facets a future recommender wants (era, genre, tone) plus content
  flags — entries with profanity carry `explicit` for user filtering.
- **Size budget:** embedded corpus < 200 KB total (excerpts, not books).

### Inventory (new; existing 7 kept)

- `books/en` +10: moby-dick, huckleberry-finn, time-machine, dorian-gray,
  frankenstein, war-of-the-worlds, jekyll-and-hyde, scarlet-letter,
  dracula, emma — openings/excerpts from Gutenberg.
- `speeches/en` +4 (delivered): gettysburg (1863), henry-liberty (1775,
  closing excerpt), lincoln-second-inaugural (1865), douglass-john-brown
  (1881, excerpt) — the planned douglass-freemen and anthony-suffrage have
  no usable plain-text Gutenberg edition.
- `letters/en` +4 (delivered): adams-1776 ("Remember the Ladies", excerpt),
  lincoln-bixby (1864), austen-1813 (on Pride and Prejudice, excerpt),
  chesterfield-style (on style, excerpt) — replaces dickinson/keats, not
  available as plain text.
- `poetry/en` +6 (delivered): raven (excerpt, first 10 stanzas), tyger,
  ozymandias, if, road-not-taken, in-flanders-fields (replaces
  invite-to-love, no verified PD source found).
- `songs/en` +2 (delivered): auld-lang-syne (Burns), barbara-allan
  (traditional, from the Bates Ballad Book) — replaces early-morn.
  Second drop +12: Burns (a-red-red-rose, ae-fond-kiss, scots-wha-hae,
  kenmures-on-and-awa, my-hearts-in-the-highlands, green-grow-the-rashes,
  john-barleycorn) + Bates ballads (sir-patrick-spens, gay-goss-hawk,
  young-redin, the-gardener, lamkin).
  Modern-lyrics batch +7: start-none + big-plans (Kellee Maize, CC BY —
  Aligned Archetype album page carries the BY license tag) + third-eye,
  city-of-champions, mothership (same album; profanity tagged
  `explicit`), sharing-is-caring (Dan Bull, CC0, `explicit`),
  i-was-raised-to-love-my-neighbor (Marian Call, 2026 self-release into
  the public domain). Batch 2 via the cc-bc Bandcamp CC index +7: Sunflo'er
  (7-trumpets-in-astoria `explicit`, someday-you-will-control-the-birds,
  fifty-ways-to-leave-a-housefire) + Feed Me Jack (rosies, you-wake,
  big-epic), all CC BY; story-of-me (Maize, `cc-by-sa-4.0` — first BY-SA
  entry, under LICENSES.md rules). Batch 3, full-surface
  sweep (BY + BY-SA) +14: Dan Bull the-garden ×3 (summer-rain,
  kelsey-bears, top-down `explicit`), Psalters diggers-all, Skagos
  broken-branches-november-moon, Little Waist cops-confiscated-my-lipstick
  `explicit`, State Cows turn-your-love-around (CC BY); Allt
  the-deep-blue-silent, This Is The Glasshouse october, Momma Swift
  the-wild-is-calling-to-our-minds, Shitty Kickflips scared-of-sex
  `explicit`, Midi Bunny moonlight-in-the-mirror, Ivy Synthetic
  the-grinning-smiler, Candy Says favourite-flavour (CC BY-SA). Batch 4,
  sweep 2 (next 220 by sales) +8: Fog Lake (novocaine, rattlesnake) CC BY,
  Neurotech (atlas, the-longest-time) + Dog Park Dissidents (bad-dog
  `explicit`) BY-SA, Exociety (the-price, runnin-man `explicit`,
  i-bet-you-think-this-song-is-about-you `explicit`) CC BY. Batch 5,
  sweep 3 (poetry/acappella/choral tags) +7: This Is The Glasshouse
  annie (BY-SA); The Joe klondike-days + hire-me `explicit`, Poison X
  Planet eyes-wide-open `explicit`, Klame these-trees (CC BY); John J
  Renns the-park + love `explicit` (BY-SA). Batch 6, sweep 4 +3: Sugar
  Horse (fat-dracula, shouting-judas-at-bob-dylan `explicit`,
  the-live-long-after) CC BY.
- `encyclopedic-entries/en` +5 CC0: solar-system, printing-press,
  roman-roads, democracy-athens, deep-sea.
- `recipes/en` +3 CC0: omelette, granola, vinaigrette.
- `tech-docs/en` +4 CC0: git-basics, regex-primer, http-methods,
  css-selectors.
- `algorithms` +4 CC0 code: python/binary-search, c/linked-list,
  javascript/debounce, bash/wordcount.

### Test strategy

`crates/typetrainer-tui/src/loader/tests.rs::seed_corpus_passes_the_lint_gate`
(bin-only crate, so the gate is a unit test, not `tests/`): load the
*embedded* corpus through the real loader; assert zero load errors,
`entries().len() >= MIN_TEXTS` (raised to 30 at final QA), every text
passes the charset whitelist + 20–900 word bounds, and metadata discipline
(license in the allowed set, PD carries source+author). This gate keeps
future corpus drops honest without re-reviewing each file.

## Corpus format

Directory tree: category dir → language dir → pair of files sharing a stem.

```
resources/texts/
  books/en/alice.json          alice.txt
  songs/en/scarborough.json    scarborough.txt
  recipes/en/pancakes.json     pancakes.txt
  algorithms/rust/quicksort.json  quicksort.rs
  encyclopedic-entries/en/bee.json bee.txt
```

Categories are the five above (open list — a new category is just a new
dir). Language dir = ISO 639-1 code for prose, programming language name
(lowercase) for code.

`<stem>.json` is the metadata sidecar; `<stem>.<ext>` is the literal text the
user types (extension preserved so code keeps its syntax colour).

```json
{
  "id": "books/en/alice",
  "title": "Alice's Adventures in Wonderland",
  "author": "Lewis Carroll",
  "year": 1865,
  "source": "https://gutenberg.org/ebooks/11",
  "license": "public-domain",
  "language": "en",
  "category": "books",
  "word_count": 26425,
  "tags": ["novel", "prose"]
}
```

Fields `id`, `title`, `language`, `category` required; the rest optional, but
`source` + `license` are **required for anything non-original** (enforced by
the validator, not the schema, so CC0 originals may omit them).

Corpus roots resolve in order, later overriding same-`id` entries: built-in
(embedded at build) → `$TYPETRAINER_TEXTS` → repeated `--texts <dir>`.
A directory with no usable entries is a warning, not an error; a malformed
entry is a per-entry error listed at startup and skipped, never a panic.

`word_count` and `avg_word_len` are computed at load from the text, not read
from JSON, so the sliders always match what the user actually types.

## Trial model

A `Trial` is `(text: String, mode: TrialMode)` with

```rust
pub enum TrialMode { Whole, TimeTrial { secs: u16 } }
```

Texts longer than the trial window are cut **only at paragraph boundaries**
(blank line): a window starts at a paragraph boundary and grows paragraph by
paragraph until it reaches the target word count, so no trial ends mid-
sentence. `TrialMode::Whole` runs the whole text regardless of length —
intended for the short entries; long texts default to a windowed run.

Window targets: **slider-configurable** (in-app `F5` panel + `--window-words`),
default 60. Long prose (a whole novel) therefore yields many short trials
instead of one impossible session. Both trial kinds start the clock on the
**first keystroke** (owner decision 2026-12-15); a time trial with no input
never runs down.

Existing engine contract from `doc/architecture.md` still holds: the clock is
read only at event boundaries. Time-trial end state is decided by the caller
passing elapsed time in, so `typetrainer-core` stays clock-free and testable.

## Selection

```rust
pub struct Filter {
    pub categories: Vec<Category>,   // absolute; empty = all
    pub languages: Vec<String>,      // absolute; empty = all
    pub include: Vec<String>,        // absolute; id prefixes
    pub exclude: Vec<String>,        // absolute; wins over include
    pub word_count: Slider,          // probabilistic
    pub avg_word_len: Slider,        // probabilistic
}

pub struct Slider { pub low: f64, pub high: f64 }
```

Absolute predicates first (the user's "text list filter is absolute"). Every
surviving text then gets a weight: 1.0 inside a slider's range, decaying
linearly to 0 outside it over a tolerance of half the slider span, weights
summed and sampled by cumulative scan over `rng.random_range(0.0..total)`
(manual scan instead of `rand::seq::TryWeightedIndex` — fewer feature flags
for six lines of logic). A corpus where every weight is
0 falls back to uniform over the surviving set, so selection can never fail
while any text survives the absolute filters.

Weighted sampling takes a seeded `SmallRng` from the TUI layer so core
selection is deterministic under test.

## Bundled corpus

English-first: `en/` for all prose categories, plus one `algorithms/rust/`
entry to prove the code path. Licensing decides what is allowed — see
`agents/notes/decisions.md`.

- Public-domain prose: Alice, The Adventures of Sherlock Holmes, Pride and
  Prejudice (Gutenberg), each excerpted to a bounded window so the bundled
  corpus stays small and the built-in binary does not bloat.
- CC0 originals written for this repo: one song, one recipe, one encyclopedic
  entry — `"license": "cc0-1.0"`, no `source` needed.
- No modern song lyrics or copyrighted fiction. If a milestone-4 entry cannot
  be proven public domain, it does not ship.

## TUI

**Keymap — revised again during the config-screen pass (2026-12-15).**
Plain letters belong to typing, so the **typing screen is minimal**: type
to score, `bksp` to undo within the current word, `Esc` to leave. All
commands moved to a dedicated **config screen** (where letters are free to
be hotkeys); the config screen also pauses the session clock and folds in
the former help overlay:

- `n` next text (re-runs selection, remembers this one), `p` previous text
  from the history stack
- `m` cycles trial mode (whole → time 30s → 60s → 120s → whole)
- `r` restarts the current run, `f` filter panel overlay (sliders for
  window words, word count and avg word length; up/down rows, left/right
  adjust, enter toggles, `Esc` closes+applies back to config)
- `enter`/`Esc` return to typing (the clock stays frozen until the first
  keystroke), `q` quits; `Ctrl-C` always quits
- caps-lock hint in the footer when repeated shifted letters hit an all-lower
  expectation (raw-mode terminals expose no real caps-lock state — heuristic)

Time-trial ends on the clock; whole-text ends on the last character. Both show
the existing results overlay.

## Dependencies

All into `[workspace.dependencies]` in the root `Cargo.toml`.

- `serde` + `serde_json` — metadata sidecar parsing. Hand-rolling a JSON
  parser is not a fair trade; these are already transitive deps of the tree.
- `rand` — `SeedableRng` (`SmallRng`) for reproducible weighted selection;
  the standard choice, maintained, small when features are trimmed to
  `std` + `small_rng` + `os_rng`.
- `clap` (derive) — `--texts`, `--id`, `--mode`, `--seconds`,
  `--window-words`, `--category`, `--language`, `--exclude`. Needed for
  this feature's filters; mtw uses the same. (Word-count/avg-length stay
  in-app sliders, not CLI flags.)
- `include_dir` — embeds `resources/texts/` into the binary for the built-in
  corpus, which keeps `nix run .#typetrainer` working with no data files on
  disk. Alternative (build.rs + generated Rust) is more code for no gain.

## Steps

- [x] 1.1 `corpus.rs` in `typetrainer-core`: types, sidecar parse, root
      merge, per-entry validation. Verified: 8 unit tests (good entry, bad
      json, mismatches grouped, empty/source rules, slug rules, override,
      skip-bad, find).
- [x] 1.2 `trial.rs`: paragraph windowing + `TrialMode`. Verified: 6 unit
      tests (no cut, blank-line cuts, no-paragraph text, whole/time build,
      mode cycle + labels).
- [x] 1.3 `select.rs`: absolute filters, slider weights, weighted sample.
      Verified: 7 unit tests (decay, hard cuts, sliders never exclude,
      uniform fallback, weight dominance, seed determinism, empty set).
- [x] 1.4 `cargo test --workspace`, `cargo clippy -D warnings` green.
- [x] 2.1 `resources/texts/` seed entries + metadata (7 texts, 5
      categories), embedded via `include_dir!`. Verified:
      `loader::tests::embedded_corpus_validates_completely` rejects any
      invalid bundled entry.
- [x] 2.2 `resources(/.*)?` added to the flake `src` regex. Verified:
      `nix build .#typetrainer` succeeds with the corpus embedded.
- [x] 3.1 CLI wiring in `typetrainer-tui`. Verified: `App::new` honours
      `--id` (unit test); `loader::tests::later_root_overrides_same_id`
      covers the fixture-dir override.
- [x] 3.2 Keymap + footer + caps-lock handling (F-keys — see TUI revision).
      Verified: 6 `TestBackend` render tests (text, footer, done banner,
      caps hint, help, filter panel). **Manual run: still owed by the user.**
- [x] 4.1 `doc/architecture.md` and README updated for the corpus model.
      Verified: `nix flake check` (fmt + clippy + build incl. tests).

## Notes / open questions

- **Resolved 2026-12-15 (owner):** clock starts on first keystroke for all
  modes; sampling with replacement first (no-repeat bag deferred); window
  length is a configurable slider (`F5` panel + `--window-words`).
- **Implementation deltas** vs the sketch above: `Trial` also carries
  `text_id` + `title`; `Slider` has an `enabled` flag (off = weight 1.0);
  `Filter::categories` is `Vec<String>` (open category list — no enum);
  `Vec<Category>` would freeze the list. Warnings from loading print to
  stderr before the TUI starts (not a startup screen).
- **Manual-run fix 2026-12-15:** practice view panicked on every
  multi-paragraph text — non-cursor rows fed a `usize::MAX/2` sentinel
  into the slice range. Horizontal scroll is now computed only on the
  cursor row, clamped to the line. Regression tests: multi-paragraph,
  blank-line cursor, deep cursor in a long line, finished multi-line run
  (the lesson for fixtures is recorded in AGENTS.md "Testing").
- **Design pass 2026-12-15** (user feedback: per-char colors, obvious
  cursor, wrapping, modern look): `Session` gained a per-position
  `typed: Vec<Option<Typed>>` plus `typed_at`/`progress`; backspace
  clears a slot for the retry (counters still count). The view now
  word-wraps (break after last space, mid-word only for over-long words),
  colors typed chars green/red (wrong shows the *expected* char), marks
  the cursor as a bold reversed block on the first untyped char, and uses
  rounded panels + a `Gauge` + a one-line dim footer (opencode-ish).
  New render tests assert cell styles and wrap/scroll behaviour.
- **Polish pass 2 2026-12-15** (user feedback): event poll 250→100 ms so
  clocks tick smoothly; **fix — text switching did nothing**: `restart_trial`
  called `Session::restart()`, which re-seats the session on its *own*
  text, so swapping `trial` (F2/F3/F4/F5) never changed the screen — it
  now builds a fresh `Session` from `trial.text` (regression test
  `switching_texts_reseats_the_session`); `Session` records the actual
  keystrokes (`typed_text`, backspace pops) and a bottom **word bar**
  echoes them, red from the first divergence.
- **Polish pass 3 2026-12-15** (user feedback): the word bar shows only the
  **current word** (keystrokes after the last space/newline), and
  `on_backspace` now stops at the start of that word — a word sealed by a
  space is final and can no longer be erased (the bar is exactly the
  undo-able region). Engine test
  `backspace_stops_at_the_start_of_the_current_word`.
- **Config-screen pass 2026-12-15** (user feedback: minimal hotkeys while
  typing): two-screen model — Practice (typing, backspace, `Esc` only)
  and Config (`n`/`p`/`m`/`r`/`f`/`enter`/`q`), help folded into Config.
  `Session` gained `pause`/`resume`/`is_paused` (elapsed excludes paused
  time; a paused time trial cannot expire); entering Config pauses, and
  the **first keystroke back in practice** unpauses and counts (mirrors
  the first-keystroke start; footer shows `paused · type resumes` until
  then). `Ctrl-C` is now the only instant quit. Fixed en passant: the
  done banner used `\n` inside Spans, which `Paragraph` renders as
  invisible chars (single squeezed row) — banners must use separate
  `Line`s.
- **Polish pass 4 2026-12-15** (user feedback, four rules): (1) a word
  seals only when typed 100% — at its trailing whitespace every key but
  space is refused (nothing counted) until `bksp` fixes the word; the
  word bar title shows `space refused` while blocked; (2) one space
  keystroke writes the **whole** whitespace run (`type_whitespace`,
  gap chars marked correct without counting as extra keys — paragraph
  breaks are one keystroke; this also means input index and text index
  diverge, so the word bar maps via `pos - typed.len()`); (3) corpus
  text is trimmed on load (`build_entry`); (4) `enter` on the end screen
  starts the next text (like `n` in config). End screen grew: `misspelled_words()`
  (history-based — words ever hit wrong, even if fixed; a purely
  final-state list would always be empty under rule 1) and
  `speed_series`/pure `sliding_wpm` (5 s sliding-average WPM, keystroke
  `keylog` timeline) rendered as a sparkline with peak label.
- **Polish pass 5 2026-12-15** (user feedback): the sparkline grew into a
  proper near-fullscreen **results screen** — `Clear` + 80%/86% rounded
  panel: headline row, ratatui `Chart` (braille, `GraphType::Area` with
  `fill_to_y(0.0)` for the zero baseline, flat yellow `avg` line,
  0/mid/peak axis labels; series resolution raised to ~200 buckets,
  `step = elapsed/200` clamped 0.05–0.25 s), and a "words you missed"
  wrapped panel. `hidden_legend_constraints` must be `(Min(0), Min(0))`
  or the default ratio-hiding swallows the legend on normal screens.
- **Polish pass 6 2026-12-15** (user feedback, three asks): (1) the avg
  line is back to **one row** but centred — no `Chart` dataset can be
  (every value snaps to one of the 4 braille sub-rows, and canvas layers
  *replace* rather than merge cell patterns), so `paint_avg_line` paints
  `⠶` (dots 2356, the two middle sub-rows) over the finished chart at
  the row the canvas maps `avg` to; it replicates `Chart`'s layout math
  (title row, x labels + axis rows, y-label width + axis col) and the
  `Painter::get_point` rounding, and dodges the legend only when
  `Chart` would actually show it (it hides it whenever the graph is
  shorter/narrower than the legend box). (2) The end screen shows the
  text's provenance (`id · author · license · source`). (3) The miss
  panel auto-expands to its wrapped content (never truncates with `+N`);
  the chart keeps `Min` and the panel is clamped so it fits.
- `data::sample_texts` is removed — the corpus replaces hardcoded texts.
- Statistics and the recommendation algorithm are the product's main feature
  but are deliberately **not** in this plan — they are `run-stats` then
  `recommender`. This feature only ships the corpus + trial plumbing they will
  consume, so their data shapes must not be invented here by accident.
  Consequence: `Trial` carries its `TextId` so later stats can be attributed
  to a text.
- Do texts repeat? Milestone 3 samples with replacement. A no-repeat bag
  (Typre-style) is a small change to `select.rs`; deferred until repetition
  is actually annoying.
- Open: should `avg_word_len` weight consider code text, whose "words" are
  punctuation-dense? Currently code entries just compute the same way and the
  user filters them out by category if unwanted.
