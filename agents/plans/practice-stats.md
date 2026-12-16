# Plan: practice-stats

Status: active
Created: 2026-12-16

## Goal

typetrainer remembers every trial on disk, turns that history into a
statistical **weakness model** (a "situation" = a character typed in a
context; failed situations weigh, recent ones weigh more, repeated failures
compound, successes dampen past failures) **and a speed model** over the
same situations (how much slower than the user's own baseline they get
typed), and lets selection sample texts by how well they train the user's
current needs — blended with the existing filter/slider weights. A stats
overlay and enriched results screen expose the history.

## Milestones

Agreed in the scope phase; keep statuses current through implementation
(`planned` | `active` | `done`).

| # | Milestone | Status |
| --- | --- | --- |
| 1 | History store: attempt log persisted to the XDG data dir, crash-tolerant, clock-free core types | planned |
| 2 | Stats views: aggregation, situation attribution, weakest-situations/trend/category tables in a stats overlay; personal-best delta on results | planned |
| 3 | Weakness recommender: recency-decayed deficit model (correctness **and speed** layers) → per-text need factor → selection metric → sampling probability | planned |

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

The algorithm exposes exactly **two tuning functions**, and the rest of the
model is functionally agnostic about them:

```rust
/// Turns the static part of a keystroke into its situation identity.
pub fn identify(&StaticContext) -> SituationKey; // interned string key

/// Weights one outcome event given the full trial context.
pub fn importance(&TrialContext, ok: bool) -> f64;
```

- `identify` maps a context to a hashable situation id. **v1**: key =
  `(prev1 lowercased or ∅, target case-sensitive)` — the digraph model —
  with a documented fallback: when a digraph has < N observations (prop.
  3), its weight also feeds the `target`-only key. The richer fields
  (`before[0]`, `after`, `word`, `index`) exist so granularity can be
  raised without any schema change — only this function moves.
- `importance` multiplies each outcome impulse in the weakness sum.
  **v1**: 1.0 everywhere, except a failure with `since_error <= 3` counts
  2.0 — an error while already stumbling is the strongest weakness signal.
  (Whitespace keystrokes never enter the model at all.)
- Because both are pure functions of persisted data, the whole history can
  be re-scored under new versions at any time (recompute-on-load).

Attribution: `fn events(text: &str, keys: &[Key]) -> Vec<SituationEvent>`
walks the keylog via `pos` — backspace-safe by construction — builds each
`TrialContext` and applies `identify`/`importance`:

```rust
pub struct SituationEvent {
    pub key: SituationKey,
    pub ok: bool,
    pub imp: f64,             // importance(context, ok)
    pub latency: Option<f64>, // from the trial context
}
```

Both model layers consume this one event stream. Attribution is validated
against a `Session` driven by synthetic keystrokes (integration test in
core), never hand-written keylogs, so engine semantics cannot silently
drift from the model.

### Weakness math (M3) — correctness layer

For situation `s` at query time `T`, over its attributed events
`(t_i, ok_i, imp_i)` (impulses weighted by `importance`):

```
W(s) = max(0, Σ_i imp_i · e^(-(T - t_i)/τ) · (ok_i ? -κ : +1))
```

- exponential recency decay (half-life parameter `τ`, default 14 days),
- failure adds `+imp` (accumulation of repeated failures = "more
  important"; stumbling chains get doubled by v1's `importance`),
- success subtracts `imp · κ` (κ default 0.7): it dampens past failures,
  but one success cannot erase a deep hole ("when a situation is performed
  correctly, the importance of past failures decreases"),
- W < 0 is clamped to 0: a clean situation simply isn't a weakness.

### Speed math (M3) — latency layer

The same events carry `latency`, so each situation also has a latency
sample set. Slowness is always **relative to the user's own baseline**,
never an absolute ms target:

```
R(T)  = weighted median of latency of all correct keystrokes,
        weights e^(-(T - t_i)/τ_v)          // the user's reference speed
d_i   = max(0, lat_i / R(T) - 1)            // relative slowness of event i
V(s)  = conf(s) · ( Σ_i e^(-(T - t_i)/τ_v) · d_i  /  Σ_i e^(-(T - t_i)/τ_v) )
conf(s) = n_d(s) / (n_d(s) + n₀),  n_d(s) = Σ_i e^(-(T - t_i)/τ_v)
```

- **Baseline `R(T)`**: time-decayed weighted median over *correct*
  keystroke latencies of the whole log (~15 lines: sort, accumulate
  weights to half). Median rather than mean because thinking pauses make
  latency heavy-tailed; the decay keeps the baseline tracking the user's
  current speed as they improve.
- **v1: only correct keystrokes contribute latency events.** A failed
  keystroke and its correction inflate latency, but that damage is already
  counted by W — V measures how smoothly the situation is typed *when it
  goes right*. (Open question below.)
- **V(s) is a decayed mean, not an impulse sum**: slowness is a standing
  property of a situation, not an accumulating event — being slow twice
  doesn't make you twice as slow, and one glacial keystroke of a rare
  situation must not outrank a constantly-slow common one.
- **Confidence `conf`** is what thin samples buy: n₀ = 3 decayed samples
  reaches 0.5; a situation seen once slowly gets V halved; unseen → 0.
- No events → V = 0: never-typed and typed-fast situations are equally
  non-deficits for this layer (novelty is handled by the history factor).
- τ_v default 14 days, separate from the correctness τ so each layer can
  forget at its own pace once real data says they should.

### Combined need (M3)

```
D(s) = W(s) + speed_gain · V(s)                    // per-situation deficit

d(text) = Σ_{s ∈ S(text)} D(s) / sqrt(char_len(text))
```

with `S(text)` = the text's situation set: its static contexts mapped
through `identify` (deduplicated). This is where `identify`'s static
input pays off — candidate texts score on both layers without any
run-time state. `speed_gain` default 1.0 keeps the two layers
commensurate (both are roughly unit-scale: W in impulses, V in fractions
of baseline slowness × confidence).

`sqrt` length normalization keeps a long text from winning by sheer
situation count while still preferring it over a short text with identical
hit density. The stats overlay shows W, V and D per situation, so the two
layers stay separately inspectable even though selection sees only D.

### Selection integration (M3)

New `score.rs` in core; `select.rs` keeps the sampler (refactored to take
weights). The pipeline per selection:

```
metric(text) = filter.weight(text)                  // existing sliders
             × history(text)                        // recency & novelty
             × (1 + gain · d(text) / d_max)         // need, d_max = max over survivors
```

- `history(text) = (1 + visits(text))^-0.5 · (1 + novel_boost·[never tried])`
  — visited texts settle, untouched texts get a mild boost; the *recently*
  practiced get an extra penalty `e^(-Δt/τ_rec)` blended around 1
  (`τ_rec` default 10 min, so a text just typed is unlikely to repeat
  immediately).
- `gain` = the user dial: `0` = today's behavior, default `1`, high =
  need-dominant. Cold start (no history): `D ≡ 0`, history factor ≡ 1,
  selection is bit-identical to `text-corpus` behavior.
- Survivor list is sorted by metric descending (surfaced in a "why this
  text" line on results: title, rank, dominant factor), then **sampled
  with probability ∝ metric** — the sorted list gives determinism for
  display, the stochastic sampling keeps the corpus varied (owner spec:
  "the metric then decides probability of each entry").

Tunables (`τ`, `τ_v`, `κ`, `speed_gain`, `n₀`, `gain`, `novel_boost`,
`τ_rec`) live in one `Tunables` struct with the doc-defaulted values
above; the config screen exposes `gain` (off/low/mid/high) — the rest stay
file-untouched constants this feature (open question: config file is a
separate feature).

### UI surfaces (M2, M3)

- `Overlay::Stats` (key `s` from Config; also openable from results):
  overall trend (best/avg WPM by week, braille sparkline), per-category
  table (attempts, avg WPM, avg acc), weakest-situations list ranked by D
  with W / V / latency-vs-baseline columns, recent attempts list.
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
      timestamps), `identify()` v1 (digraph + fallback threshold) and
      `importance()` v1, engine-driven integration test.
- [ ] Aggregations in core: per-text (attempts, best/avg wpm, last seen),
      per-category rollup, weakest-situation ranking at `now` (W, V, D +
      baseline `R(T)`), weekly trend buckets. Clock-free. Verify: unit
      tests with synthetic logs.
- [ ] `Overlay::Stats` rendering (trend sparkline, category table, weakest
      situations, recent attempts) + `s` binding + help legend. Verify:
      TestBackend fixtures with scrolled/multi-paragraph content.
- [ ] Results screen personal-best line. Verify: TestBackend.

Milestone 3 — weakness recommender:
- [ ] `WeaknessModel` (impulse accumulation + decay, clamp) with property
      tests: recent>old fail; repeat fail compounds; success dampens but
      doesn't erase; old fail → 0.
- [ ] `SpeedModel` (baseline `R(T)` weighted median, relative slowness,
      decayed mean × confidence) with property tests: slow-vs-baseline
      situation > fast one; failures add no latency events; baseline
      tracks improvement (recent data outweighs old); thin samples shrink
      V via `conf`; no events → 0.
- [ ] `score.rs`: `text_situations`, `D(s)`, `d(text)`, `history(text)`,
      `selection_weights(corpus, &Filter, &Tunables, &Attempts, now)`;
      refactor `select.rs` sampler to accept weights. Verify: cold-start
      test equals current selection distribution (fixed seed), weighting
      property tests (incl. a text boosted by pure speed deficit — slow
      but error-free — not only by errors).
- [ ] Wire into `App`: model built from loaded log at startup, updated in
      memory after each trial (disk stays the source of truth); config dial
      for `gain`; "why this text" line on results. Verify: app-level tests
      with injected log + fixed rng seed.
- [ ] Stats overlay gains the weakness list backed by the live model (same
      numbers the recommender uses). Verify: TestBackend.

## Notes / open questions

- **The two tuning functions are the contract.** `identify`/`importance`
  are the sanctioned places to iterate the algorithm; v1 (digraph key;
  stumbling-chain importance) is deliberately modest so M3 has real data
  to tune against. Granularity moves (trigrams, word-level) happen inside
  `identify` alone — history re-scores on load, no schema change.
- **`since_error` v1 defaults** (inside `importance`'s reach, tunable):
  unit = keystrokes since the last failed keystroke, within-trial, reset
  to 255 at trial start; alternatives to consider with real logs: seconds
  instead of keystrokes, or seeding from the previous trial's tail.
- **`word` v1 = the full word in the target text** containing the cursor,
  not the partially typed prefix (prefix is derivable from `index` + word
  start if `identify` ever wants it).
- **`identify` fallback threshold**: digraphs with < N observations also
  feed the target-only key; N proposed 3, to be confirmed against first
  real logs.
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
- Tunable values (τ 14 d, τ_v 14 d, κ 0.7, speed_gain 1.0, n₀ 3,
  τ_rec 10 min, novel_boost, sqrt normalization, stumbling-chain ≤3 ⇒ ×2)
  are reasoned defaults, not fitted — revisit after the owner has real
  history; every formula lives in one module with tests.
- A future config file (persisting dial settings) is explicitly out of
  scope — `gain` resets per run until then.
