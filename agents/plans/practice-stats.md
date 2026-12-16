# Plan: practice-stats

Status: active
Created: 2026-12-16

## Goal

typetrainer remembers every trial on disk, turns that history into a
statistical **weakness model** (a "situation" = a character typed in a
context; failed situations weigh, recent ones weigh more, repeated failures
compound, successes dampen past failures) **and a speed model** over the
same situations (how much slower than the user's own baseline they get
typed). Situations carry a **similarity kernel**, so a text's fit sums
every situation × every failure/slow event weighted by similarity, decay
and importance — near-misses count, not just exact repeats. Selection
samples texts by that fit, blended with the existing filter/slider
weights. A stats overlay and enriched results screen expose the history.

## Milestones

Agreed in the scope phase; keep statuses current through implementation
(`planned` | `active` | `done`).

| # | Milestone | Status |
| --- | --- | --- |
| 1 | History store: attempt log persisted to the XDG data dir, crash-tolerant, clock-free core types | planned |
| 2 | Stats views: aggregation, situation attribution, weakest-situations/trend/category tables in a stats overlay; personal-best delta on results | planned |
| 3 | Weakness recommender: recency-decayed, similarity-kernel deficit model (correctness **and speed** layers) → per-text need → selection metric → sampling probability | planned |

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

Engine keylog entry grows to `(elapsed_secs, pos, correct)`, plus the
**typed char on failed keystrokes** (`correct` ⇒ typed == expected, so the
char is only stored when it adds information). Backspaces are not logged
(they carry no target situation); every logged keystroke is self-describing
via `pos`.

One JSONL line per finished trial, schema-tagged:

```json
{"v":1,"t":1766000000,"id":"songs/en/annie","mode":"time:60",
 "dur_s":58.9,"wpm":41.2,"acc":0.94,
 "keys":[[0.31,4,true],[0.55,5,false,"y"],[0.80,5,true]]}
```

- `keys`: full keylog `(elapsed_secs, pos, correct[, typed])`; `typed`
  present only on failures — the trial context needs what was pressed,
  and correct keystrokes carry it implicitly (`typed == text[pos]`).
  Everything below is derivable offline and past trials can be
  re-analyzed under future model versions.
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

### Situation model (M2) — owner formalization, 2026-12-16

Two context records describe every logged keystroke:

```rust
/// Everything known about one keystroke, including run-time state.
pub struct TrialContext {
    pub target: char,        // the char to type (expected at `index`)
    pub typed: char,         // the char actually pressed (== target when ok)
    pub before: [Option<char>; 2], // the two chars before the target
    pub after: Option<char>,       // the one char after the target
    pub since_error: u8,     // keystrokes since the last failed keystroke,
                             // capped; u8::MAX (255) = none (yet)
    pub latency: Option<f64>,// seconds since the previous logged
                             // keystroke; None at trial start (no previous)
    pub word: String,        // the word being typed (full word in the text
                             // containing `index`)
    pub index: usize,        // char index in the written text
}

/// The pure-text part: `TrialContext` minus the run-time measurements
/// (`typed`, `since_error`, `latency`).
pub struct StaticContext { /* target, before, after, word, index */ }
```

All fields are reconstructible offline from `(text, keys)` by the
attribution walk (typed chars come from failure entries; `since_error` is
recounted from the keylog; `latency` is the delta of consecutive keylog
timestamps; word/index from the text), so persisting the full trial
context is unnecessary — the log stays minimal. Latency in particular
costs **zero storage**: the keylog timestamps already carry it. The split
between the two records is exactly text-derived vs run-time-derived,
which is what keeps `StaticContext` computable for *candidate* texts that
have never been typed.

The algorithm exposes exactly **three tuning functions**, and the rest of
the model is functionally agnostic about them (owner formalization,
round 2: whatever a situation is, the model must be able to state **how
similar two situations are** — that kernel is what turns raw failures
into a *fit* for any text):

```rust
/// Turns the static part of a keystroke into its situation identity.
pub fn identify(&StaticContext) -> SituationKey; // interned string key

/// Weights one outcome event given the full trial context.
pub fn importance(&TrialContext, ok: bool) -> f64;

/// Similarity of two situations, in [0, 1]: 1 = same, 0 = unrelated.
/// (Equivalently a distance 1 - sim; the model only ever uses sim.)
pub fn sim(&StaticContext, &StaticContext) -> f64; // v1 symmetric
```

- `identify` maps a context to a hashable situation id. Its role shrank
  in round 2: with `sim` doing soft generalization, `identify` is no
  longer where thin-sample fallback lives — it stays as the **display
  identity** (grouping for the weakest-situations stats list) and as the
  dedup key for text situation sets. **v1**: key = `(prev1 lowercased or
  ∅, target case-sensitive)` — the digraph model.
- `importance` multiplies each outcome impulse in the weakness sum.
  **v1**: 1.0 everywhere, except a failure with `since_error <= 3` counts
  2.0 — an error while already stumbling is the strongest weakness signal.
  (Whitespace keystrokes never enter the model at all.)
- `sim` decides how much one situation's history rubs off on another.
  **v1** is a weighted field-match over the static context:

  ```
  sim(a, b) = ( 2·tc(a.target, b.target)
              + 1·eqc(a.before[1], b.before[1])      // prev char
              + 0.5·eqc(a.after, b.after)
              + 0.5·eqc(a.before[0], b.before[0]) ) / 4
  tc = 1 same char · 0.5 same letter, different case · 0 else
  eqc = 1 same char (case-sensitive) · 0 else; both ∅ ⇒ 1, one ∅ ⇒ 0
  ```

  Symmetric, bounded, `sim = 1` exactly for identical digraph-class
  contexts. Failing `…q|u…` transfers fully to every other `qu`, half to
  `q` + other continuation, a quarter to `Xq` with other continuation —
  weakness bleeds along the keyboard habits it actually shares. `word`
  and `index` take no v1 weight (open question); adding a term there is
  a `sim` revision, not a schema change.
- Because all three are pure functions of persisted data, the whole
  history can be re-scored under new versions at any time
  (recompute-on-load).

Attribution: `fn events(text: &str, keys: &[Key]) -> Vec<SituationEvent>`
walks the keylog via `pos` — backspace-safe by construction — builds each
`TrialContext` and applies `importance`; the static part is interned:

```rust
pub struct SituationEvent {
    pub ctx: CtxId,           // interned StaticContext — `sim`'s input
    pub ok: bool,
    pub imp: f64,             // importance(context, ok)
    pub latency: Option<f64>, // from the trial context
}
```

Interning (`StaticContext → u32` id table at load) is what makes the
pairwise kernel affordable: every `sim(a, b)` call site is a pair of ids,
so results memoize in a flat map. Both model layers consume this one
event stream. Attribution is validated against a `Session` driven by
synthetic keystrokes (integration test in core), never hand-written
keylogs, so engine semantics cannot silently drift from the model.

### Fit math (M3) — the similarity kernel, owner formalization round 2

Both layers score a **text** directly, as a sum over every situation of
the text times every history event, coupled by `sim` — no exact-match
requirement anywhere. The per-situation view is kept as a named field
over *any* static context `c`, which the stats overlay and tests use:

```
W(c) = Σ_i imp_i · sim(c, ctx_i) · e^(-(T - t_i)/τ) · (ok_i ? -κ : +1)
```

over **all** events `i` (successes damp, failures raise), then:

```
fit_w(text)  = Σ_{s ∈ S(text)} max(0, W(s)) / sqrt(char_len(text))
```

- exponential recency decay `τ` (default 14 days) and `importance`
  weighting are exactly the round-1 semantics, now smeared over similar
  situations by the kernel;
- the **clamp is per text-situation**, so a success on some situation can
  damp weaknesses near it but can never make a text's fit negative; a
  text containing nothing similar to any event has fit 0;
- `S(text)` = the text's deduplicated static contexts (whitespace
  keystroke positions skipped) — computed by `identify`'s sibling walk
  over the text alone, so *never-tried texts are fully scoreable*.

### Speed fit (M3) — latency layer, same shape

Slowness stays **relative to the user's own baseline**:

```
R(T) = weighted median of latency of all correct keystrokes,
       weights e^(-(T - t_i)/τ_v)      // the user's reference speed
d_i  = max(0, lat_i / R(T) - 1)        // relative slowness of event i

V(c)     = Σ_i d_i · sim(c, ctx_i) · e^(-(T - t_i)/τ_v)   // over correct events
fit_v(text) = Σ_{s ∈ S(text)} V(s) / sqrt(char_len(text))
```

- **Baseline `R(T)`**: time-decayed weighted median over *correct*
  keystroke latencies of the whole log (~15 lines: sort, accumulate
  weights to half). Median rather than mean because thinking pauses make
  latency heavy-tailed; the decay keeps the baseline tracking the user's
  current speed as they improve.
- **v1: only correct keystrokes contribute latency events.** A failed
  keystroke and its correction inflate latency, but that damage is
  already counted by W — the speed layer measures how smoothly a
  situation is typed *when it goes right*. (Open question below.)
- Round 2 replaces the round-1 decayed-mean-plus-confidence with this
  plain kernel sum, mirroring the correctness layer per owner spec —
  repeated slow passes now accumulate like repeated failures (open
  question: reintroduce a per-event `1/n_d(ctx_i)` normalization if real
  logs show rare one-off slow keystrokes dominating).
- No slow events near a text → `fit_v = 0`, same non-deficit semantics
  as before (novelty stays in the history factor).
- τ_v default 14 days, separate from τ so each layer can forget at its
  own pace.

### Combined need (M3)

```
need(text) = fit_w(text) + speed_gain · fit_v(text)
```

`speed_gain` default 1.0 keeps the layers commensurate (fit_w in
decayed importance units, fit_v in fractions-of-baseline slowness). The
stats overlay still shows W / V per situation and fit_w / fit_v / need
per text, so the layers stay separately inspectable even though
selection sees only `need`.

`sqrt` length normalization keeps a long text from winning by sheer
situation count while still preferring it over a short text with
identical hit density.

### Selection integration (M3)

New `score.rs` in core; `select.rs` keeps the sampler (refactored to take
weights). The pipeline per selection:

```
metric(text) = filter.weight(text)                  // existing sliders
             × history(text)                        // recency & novelty
             × (1 + gain · need(text) / need_max)   // need_max = max over survivors
```

- `history(text) = (1 + visits(text))^-0.5 · (1 + novel_boost·[never tried])`
  — visited texts settle, untouched texts get a mild boost; the *recently*
  practiced get an extra penalty `e^(-Δt/τ_rec)` blended around 1
  (`τ_rec` default 10 min, so a text just typed is unlikely to repeat
  immediately).
- `gain` = the user dial: `0` = today's behavior, default `1`, high =
  need-dominant. Cold start (no history): `need ≡ 0`, history factor ≡ 1,
  selection is bit-identical to `text-corpus` behavior.
- Survivor list is sorted by metric descending (surfaced in a "why this
  text" line on results: title, rank, dominant factor), then **sampled
  with probability ∝ metric** — the sorted list gives determinism for
  display, the stochastic sampling keeps the corpus varied (owner spec:
  "the metric then decides probability of each entry").

**Cost of the kernel.** Selection happens once per trial, not per
keystroke, and the sum collapses aggressively: events are grouped by
interned context id into net impulses (`Σ imp·(±1)·e^(-(T-t_i)/τ)` per
context for W, `Σ d_i·e^(-(T-t_i)/τ_v)` for V), and `sim` results memoize
on the interned id pairs — so one full corpus scoring is
`Σ_texts |S(text)| × |distinct event contexts|` map lookups plus a few
million float ops worst-case, easily milliseconds. Decay cutoff (drop
events below ~0.1% weight) keeps the event side from growing without the
log. If real logs ever outgrow that: bucket by `identify` key and evaluate
`sim` only within/neighboring buckets — a `score.rs` revision, not a
model change.

Tunables (`τ`, `τ_v`, `κ`, `speed_gain`, `gain`, `novel_boost`, `τ_rec`,
plus the `sim` field weights) live in one `Tunables` struct with the
doc-defaulted values above; the config screen exposes `gain`
(off/low/mid/high) — the rest stay file-untouched constants this feature
(open question: config file is a separate feature).

### UI surfaces (M2, M3)

- `Overlay::Stats` (key `s` from Config; also openable from results):
  overall trend (best/avg WPM by week, braille sparkline), per-category
  table (attempts, avg WPM, avg acc), weakest-situations list with
  W / V / latency-vs-baseline columns (ranked by `W + speed_gain·V`),
  recent attempts list.
  Scrollable — fixtures multi-paragraph per the render-test gotcha.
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
- [ ] Extend engine keylog to `(elapsed_secs, pos, correct[, typed on
      failure])`; adapt `sliding_wpm`/graph callers. Verify: existing
      engine tests + new test asserting positions and typed chars across
      backspaces and mistakes.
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
- [ ] Context records + attribution walk in core: `(text, keys) →
      Vec<TrialContext>` (incl. `latency` from consecutive keylog
      timestamps), interning, `identify()` and `importance()` v1,
      engine-driven integration test.
- [ ] Aggregations in core: per-text (attempts, best/avg wpm, last seen),
      per-category rollup, exact-context situation ranking at `now`
      (W/V fields + baseline `R(T)`), weekly trend buckets. Clock-free.
      Verify: unit tests with synthetic logs.
- [ ] `Overlay::Stats` rendering (trend sparkline, category table, weakest
      situations, recent attempts) + `s` binding + help legend. Verify:
      TestBackend fixtures with scrolled/multi-paragraph content.
- [ ] Results screen personal-best line. Verify: TestBackend.

Milestone 3 — weakness recommender:
- [ ] `sim()` v1 (weighted field match) with tests: symmetric, bounded
      [0,1], `sim(c,c) = 1`, ordering same-target+prev > same-prev-only >
      nothing-shared, near-miss contexts inherit (fail `qu`, other `qX`
      gets half).
- [ ] `WeaknessModel` (kernel field W(c): importance × sim × decay,
      success damping, per-situation clamp) with property tests:
      recent>old fail; repeat fail compounds; success dampens but doesn't
      erase; old fail → 0; dissimilar history contributes nothing.
- [ ] `SpeedModel` (baseline `R(T)` weighted median, relative slowness,
      kernel sum over correct events) with property tests: slow-vs-
      baseline situation > fast one; failures add no latency events;
      baseline tracks improvement (recent data outweighs old); near
      contexts inherit slowness; no events → 0.
- [ ] `score.rs`: `text_situations` (dedup static contexts via `identify`),
      `fit_w`, `fit_v`, `need`, `history(text)`,
      `selection_weights(corpus, &Filter, &Tunables, &Attempts, now)`;
      refactor `select.rs` sampler to accept weights. Verify: cold-start
      test equals current selection distribution (fixed seed), property
      tests incl. a text with only near-miss situations scoring nonzero,
      and a text boosted by pure speed deficit (slow but error-free).
- [ ] Wire into `App`: model built from loaded log at startup, updated in
      memory after each trial (disk stays the source of truth); config dial
      for `gain`; "why this text" line on results. Verify: app-level tests
      with injected log + fixed rng seed.
- [ ] Stats overlay gains the weakness list backed by the live model (same
      numbers the recommender uses). Verify: TestBackend.

## Notes / open questions

- **The three tuning functions are the contract.** `identify`/
  `importance`/`sim` are the sanctioned places to iterate the algorithm;
  v1 (digraph key; stumbling-chain importance; weighted field-match sim)
  is deliberately modest so M3 has real data to tune against. Granularity
  and generalization moves (trigrams, word terms, keyboard-physical
  distance) happen inside these functions alone — history re-scores on
  load, no schema change.
- **`since_error` v1 defaults** (inside `importance`'s reach, tunable):
  unit = keystrokes since the last failed keystroke, within-trial, reset
  to 255 at trial start; alternatives to consider with real logs: seconds
  instead of keystrokes, or seeding from the previous trial's tail.
- **`word` v1 = the full word in the target text** containing the cursor,
  not the partially typed prefix (prefix is derivable from `index` + word
  start if `identify` ever wants it).
- **`sim` v1 design debts** (to settle against real logs): the field
  weights 2/1/0.5/0.5 are reasoned, not fitted; prev-char match is
  case-sensitive while target grants half credit across case; `word` and
  `index` carry no weight (should failing `the` rub off on `their`?);
  target similarity is symbolic equality — a **keyboard-distance** term
  (adjacent keys fail alike) is the natural upgrade, but needs a per-
  layout key table, and the corpus is already keyed by language, so the
  data for "which keyboard" exists.
- **Speed sum vs mean**: the round-2 kernel sum makes repeated slow
  passes accumulate (mirroring failures, owner spec). Watch for one-off
  glacial keystrokes of rare situations dominating the stats list; the
  fix if needed is a per-event `1/n_d(ctx_i)` normalization inside the V
  sum, tunable off.
- Full-keylog growth: ~14 B/keystroke ⇒ a 100-trial power user is
  single-digit MB. No rotation this feature; open question: prune raw
  `keys` of trials older than N days once aggregation is cached (keep
  aggregates, drop raw).
- **Latency semantics (v1)**: seconds since the previous logged keystroke
  *within the same trial*; `None` at trial start ⇒ first keystrokes are
  not speed events. Engine elapsed time already excludes away-pauses, but
  mid-trial thinking pauses inflate latency — the weighted-median
  baseline plus relative slowness absorbs moderate outliers; open
  question: cap `d_i` (e.g. at 2.0) or discard latencies above ~1 s as
  thinking rather than typing.
- **Speed events are correct keystrokes only (v1)**: failed-then-corrected
  latency is already charged to W; alternatives (count the correction
  discounted, or count nothing at all in stumbling chains) are for the
  tuning phase.
- **Whitespace keystrokes stay excluded from both layers (v1)** —
  inter-word rhythm may be informative once real logs exist; the
  exclusion currently lives where `identify`/attribution skip them.
- **`importance` does not weight latency impulses (v1)** — W and V stay
  independent channels; letting stumbling chains also count against speed
  would be a third knob, deliberately not taken yet.
- Tunable values (τ 14 d, τ_v 14 d, κ 0.7, speed_gain 1.0, τ_rec 10 min,
  novel_boost, sqrt normalization, stumbling-chain ≤3 ⇒ ×2, sim weights
  2/1/0.5/0.5) are reasoned defaults, not fitted — revisit after the
  owner has real history; every formula lives in one module with tests.
- A future config file (persisting dial settings) is explicitly out of
  scope — `gain` resets per run until then.
