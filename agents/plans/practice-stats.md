# Plan: practice-stats

Status: active
Created: 2026-12-16

## Goal

typetrainer remembers every trial on disk, turns that history into a
statistical **weakness model** (a "situation" = a character typed in a
context; failed situations weigh, recent ones weigh more, repeated failures
compound, successes dampen past failures), and lets selection sample texts
by how well they train the user's current weaknesses — blended with the
existing filter/slider weights. A stats overlay and enriched results screen
expose the history.

## Milestones

Agreed in the scope phase; keep statuses current through implementation
(`planned` | `active` | `done`).

| # | Milestone | Status |
| --- | --- | --- |
| 1 | History store: attempt log persisted to the XDG data dir, crash-tolerant, clock-free core types | planned |
| 2 | Stats views: aggregation, situation attribution, weakest-situations/trend/category tables in a stats overlay; personal-best delta on results | planned |
| 3 | Weakness recommender: recency-decayed weakness model → per-text weakness factor → selection metric → sampling probability | planned |

## Context

- Engine today keeps an in-memory keylog `(elapsed_secs, correct)`;
  **errors advance the cursor** (`engine.rs::on_char`, no in-place retry)
  and whitespace runs collapse into one keystroke (`type_whitespace`).
  Backspaces rewind the cursor, so keylog index ↔ text index is only
  positionally consistent without backspaces — hence M1 extends keylog
  entries with the cursor position (see Data shapes).
- `Trial.text_id` was already reserved for statistics ("future statistics
  attribute to it", `trial.rs`).
- `select.rs`: absolute `Filter::passes`, then product of slider weights,
  cumulative-scan weighted sampling with uniform fallback.
- `App` already has an `Overlay` enum (`None`, `Filter`) — the stats panel
  is a new variant, not new screen plumbing.
- Scope conversation (2026-12-16, owner): track attempt log **and**
  per-char profile **and** full keylog; append-only JSONL; the recommender
  is the owner's situation-based model (formalized below), not a fixed
  novelty/weakness preset.
- Conventions that bind: core is clock-free (every function takes `now` as
  an explicit parameter), no `crossterm` direct dep, TestBackend fixtures
  must include multi-paragraph/scrolled content (see `notes/corpus-curation.md`
  sibling gotcha in `agents/notes/`).

## Architecture

### Crate placement

- `typetrainer-core` (pure, no I/O): attempt record types + serde,
  keylog→situation attribution, aggregation, weakness model, selection
  scoring. All time enters as `now_secs: f64` (unix seconds) parameters.
- `typetrainer-tui`: resolve the data path, load the log at startup,
  append on trial finish, render stats/results, own the tunables the user
  dials. Reuses `serde`/`serde_json` already in the workspace.

### Data shapes (M1)

Engine keylog entry grows a cursor position: `(elapsed_secs, pos, correct)`.
Backspaces are not logged (they carry no target situation); every logged
keystroke is self-describing via `pos`.

One JSONL line per finished trial, schema-tagged:

```json
{"v":1,"t":1766000000,"id":"songs/en/annie","mode":"time:60",
 "dur_s":58.9,"wpm":41.2,"acc":0.94,
 "keys":[[0.31,4,true],[0.55,5,false],[0.80,5,true]]}
```

- `keys`: full keylog `(elapsed_secs, pos, correct)` — the owner chose
  full-keylog persistence, so everything below is derivable offline and
  past trials can be re-analyzed under future model versions.
- `mode`/`wpm`/`acc` are denormalized for cheap display; `keys` is truth.
- Written by tui on trial finish; a failed write warns (footer line) and
  never interrupts practice. Corrupt/unparsable lines are skipped with one
  startup warning (append-only ⇒ truncated last line is the realistic
  failure mode).

Path: `$TYPETRAINER_HISTORY` if set (test/dev override, mirrors
`TYPETRAINER_TEXTS`), else `$XDG_DATA_HOME/typetrainer/history.jsonl`,
else `$HOME/.local/share/typetrainer/history.jsonl`. No dir → file is
simply absent (fresh user), created lazily on first finished trial along
with parent dirs. `--reset-history` CLI flag removes the file and exits
(deliberate, non-interactive — no destructive key inside the TUI).

### Situation model (M2)

A **situation** is what the user faces at one keystroke:

```rust
pub struct Situation { pub prev: Option<char>, pub target: char }
```

- `target` = expected char at the cursor, case-sensitive (shift/capital
  misses are exactly the kind of weakness worth catching).
- `prev` = the *text's* preceding char lowercased; `None` at word start
  (word-initial keystrokes are a distinct, interesting class).
- Whitespace keystrokes are excluded (collapsed runs, rarely informative).
- Fallback granularity: `target`-only aggregates are derived by summing
  over `prev` where per-digraph sample counts are too thin (documented
  threshold, tested).

`fn situations(text: &str, keys: &[(f64, usize, bool)]) -> Vec<(Situation, bool)>`
walks the keylog via `pos` — backspace-safe by construction. Attribution is
validated against a `Session` driven by synthetic keystrokes (integration
test in core), not hand-written keylogs, so engine semantics can't drift
from the model silently.

Wrong *input* chars are not persisted (only the target failed) — the model
needs targets; recorded as an open question.

### Weakness math (M3)

For situation `s` at query time `T`, over its events `(t_i, ok_i)`:

```
W(s) = max(0, Σ_i e^(-(T - t_i)/τ) · (ok_i ? -κ : +1))
```

- exponential recency decay (half-life parameter `τ`, default 14 days),
- failure adds +1 impulse (repeated failures accumulate — "more important"),
- success subtracts `κ` (default 0.7): damps past failures but one success
  cannot erase a deep hole ("if a situation is done correctly, its past
  failures become less important"),
- W < 0 clamps to 0: clean situations are simply not weaknesses.

Per-text weakness factor: collect the text's situation set `S(text)`
(deduplicated), then

```
w(text) = Σ_{s ∈ S(text)} W(s) / sqrt(char_len(text))
```

`sqrt` length normalization keeps a long text from winning by sheer
situation count while still preferring it over a short text with identical
hit density.

### Selection integration (M3)

New `score.rs` in core; `select.rs` keeps the sampler (refactored to take
weights). The pipeline per selection:

```
metric(text) = filter.weight(text)                  // existing sliders
             × history(text)                        // recency & novelty
             × (1 + gain · w(text) / w_max)         // weakness, w_max = max over survivors
```

- `history(text) = (1 + visits(text))^-0.5 · (1 + novel_boost·[never tried])`
  — visited texts settle, untouched texts get a mild boost; the *recently*
  practiced get an extra penalty `e^(-Δt/τ_rec)` blended around 1
  (`τ_rec` default 10 min, so a text just typed is unlikely to repeat
  immediately).
- `gain` = the user dial: `0` = today's behavior, default `1`, high =
  weakness-dominant. Cold start (no history): `w ≡ 0`, history factor ≡ 1,
  selection is bit-identical to `text-corpus` behavior.
- Survivor list is sorted by metric descending (surfaced in a "why this
  text" line on results: title, rank, dominant factor), then **sampled
  with probability ∝ metric** — the sorted list gives determinism for
  display, the stochastic sampling keeps the corpus varied (owner spec:
  "the metric then decides probability of each entry").

Tunables (`τ`, `κ`, `gain`, `novel_boost`, `τ_rec`) live in one `Tunables`
struct with the doc-defaulted values above; the config screen exposes
`gain` (off/low/mid/high) — the rest stay file-untouched constants this
feature (open question: config file is a separate feature).

### UI surfaces (M2, M3)

- `Overlay::Stats` (key `s` from Config; also openable from results):
  overall trend (best/avg WPM by week, braille sparkline), per-category
  table (attempts, avg WPM, avg acc), weakest-situations list, recent
  attempts list. Scrollable — fixtures multi-paragraph per the render-test
  gotcha.
- Results screen: personal best / session best delta line for the text
  just typed, plus the "why this text" factor line (M3).
- Footer/help (`?`) documents `s`, `--reset-history`, data file location.

## Dependencies

**None new, runtime or dev.** serde/serde_json/rand already in
`[workspace.dependencies]`; XDG path resolution is ~10 lines
(`XDG_DATA_HOME`/`HOME` envs) — the `dirs` crate is not worth the flake
hash bump; integration tests use `std::env::temp_dir()` + unique names +
cleanup, so `tempfile` was considered and rejected (a dev-dep would still
touch `Cargo.lock` ⇒ `cargoHash` refresh for zero real gain).

## Steps

Each step independently verifiable; run the AGENTS.md gate chain
(`fmt --check`, clippy `-D warnings`, `cargo test --workspace`,
`nix flake check`) before each commit on this branch.

Milestone 1 — history store:
- [ ] Extend engine keylog to `(elapsed_secs, pos, correct)`; adapt
      `sliding_wpm`/graph callers. Verify: existing engine tests + new test
      asserting positions across backspaces.
- [ ] `history.rs` in core: `Attempt` (+`ModeTag`) serde types, JSONL
      encode/decode, skip-corrupt-line loader returning `(Vec<Attempt>,
      warning)`. Verify: unit tests incl. truncated-last-line recovery.
- [ ] tui `persist.rs`: path resolution (env/XDG/Home), load at startup,
      append-on-finish, `--reset-history`, `TYPETRAINER_HISTORY` override,
      startup+write warnings into the footer. Verify: integration test
      round-trip through a temp file incl. two consecutive runs appending.
- [ ] Results screen keeps working untouched; trial-finish hook records
      the attempt. Verify: TestBackend test that finishing a trial writes
      exactly one parseable line.

Milestone 2 — stats views:
- [ ] `situations()` attribution in core + engine-driven integration test.
- [ ] Aggregations in core: per-text (attempts, best/avg wpm, last seen),
      per-category rollup, weakest-situation ranking at `now`, weekly
      trend buckets. Clock-free. Verify: unit tests with synthetic logs.
- [ ] `Overlay::Stats` rendering (trend sparkline, category table, weakest
      situations, recent attempts) + `s` binding + help legend. Verify:
      TestBackend fixtures with scrolled/multi-paragraph content.
- [ ] Results screen personal-best line. Verify: TestBackend.

Milestone 3 — weakness recommender:
- [ ] `WeaknessModel` (impulse accumulation + decay, clamp) with property
      tests: recent>old fail; repeat fail compounds; success dampens but
      doesn't erase; old fail → 0.
- [ ] `score.rs`: `text_situations`, `w(text)`, `history(text)`,
      `selection_weights(corpus, &Filter, &Tunables, &Attempts, now)`;
      refactor `select.rs` sampler to accept weights. Verify: cold-start
      test equals current selection distribution (fixed seed), weighting
      property tests.
- [ ] Wire into `App`: model built from loaded log at startup, updated in
      memory after each trial (disk stays the source of truth); config dial
      for `gain`; "why this text" line on results. Verify: app-level tests
      with injected log + fixed rng seed.
- [ ] Stats overlay gains the weakness list backed by the live model (same
      numbers the recommender uses). Verify: TestBackend.

## Notes / open questions

- **Situation granularity** is the model's big knob: (prev, target) digraphs
  keep it small and interpretable; word-level or (prev2, prev, target)
  trigram contexts are the natural next step once real logs exist. The
  fallback rule (target-only when digraph samples are thin) needs one
  threshold agreed during M2 — propose ≥3 observations.
- Wrong input characters are not persisted (target-only events). If the
  stats view later wants "you press `j` when you mean `k`", that needs a
  v2 record schema (`keys4` field) — schema tag `v` is in place.
- Full-keylog growth: ~12 B/keystroke ⇒ a 100-trial power user is single-digit
  MB. No rotation this feature; open question: prune raw `keys` of trials
  older than N days once aggregation is cached (keep aggregates, drop raw).
- Tunable values (τ 14 d, κ 0.7, τ_rec 10 min, novel_boost, sqrt
  normalization) are reasoned defaults, not fitted — revisit after the
  owner has real history; every formula lives in one module with tests.
- A future config file (persisting dial settings) is explicitly out of
  scope — `gain` resets per run until then.
