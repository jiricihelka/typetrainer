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
| 1 | History store: new `typetrainer-stats` crate; attempt log persisted to the XDG data dir, crash-tolerant, clock-free record types | done |
| 2 | Stats views: aggregation, situation attribution, weakest-situations/trend/category tables in a stats overlay; personal-best delta on results | done |
| 3 | Weakness recommender: recency-decayed, similarity-kernel deficit model (correctness **and speed** layers) → per-slice need → selection metric → sampling probability | done |
| 4 | Reduction design: quality criteria + lab for the `identify`/`sim` pair, candidate scoring on corpus & planted logs, decision log, post-merge tuning protocol | done |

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
- Owner refinements same day: round 2 — similarity kernel, fit as
  situation×event sum; round 3 — similarity lives on the **reduced**
  situations (speed), **occurrence counts** in the fit, and every bit of
  it in a **separate stats crate** with real tests *and* benchmarks;
  round 4 — `identify`+`sim` are *the* tuning surface with split cost
  contracts (identify slow/precomputable, sim vectorizable/quadratic),
  keyboard layout + finger assignments as static input with an English
  default, configurable; round 5 — the candidate unit is a **slice** of
  a text, and **slices may only be cut at paragraph breaks** (blank
  lines), never mid-paragraph or mid-word; round 6 — optional
  **k-medoids** compression of both kernel sides (slice situations,
  memory weaknesses) for the near-bijective reduction worst case;
  round 7 — **no pairwise distance table**: `sim` runs on the fly, a
  vector dot that is faster than a hash lookup, so the n_sit² memory is
  never spent; round 8 — the implementation round must explicitly
  **design** the reduction/similarity pair: milestone 4 is a measurable
  design lab (planted-weakness recovery, density, size, keyboard
  coherence, cost), not just their implementation.
- Conventions that bind: core is clock-free (every function takes `now` as
  an explicit parameter), no `crossterm` direct dep, TestBackend fixtures
  must include multi-paragraph/scrolled content (see `notes/corpus-curation.md`
  sibling gotcha in `agents/notes/`).

## Architecture

### Crate placement — new `typetrainer-stats` (owner round 3)

All statistics code gets **its own crate**, `crates/typetrainer-stats` —
it is the test-heavy and benchmarked half of the feature:

- **`typetrainer-stats`** (new): attempt record types + JSONL codec
  (string↔record is pure, no file I/O), attribution walk, the three
  tuning functions, situation interning, both model layers, text
  scoring. Dependencies: `serde`/`serde_json` from
  `[workspace.dependencies]` at runtime and **nothing else — not even
  core**: it takes `&str` texts and its own key-record types, so corpus
  and engine are not needed to test it (dev-only: workspace `rand` for
  the M4 synthetic-log generator). Clock-free: all time enters as
  `now_secs` parameters.
- `typetrainer-core`: unchanged domain, plus the M1 engine keylog
  fields. It gains no dependency on stats (no cycle risk, core stays
  the pure base).
- `typetrainer-tui`: the only crate depending on both — resolves the
  data path, loads the log at startup, appends on trial finish, adapts
  engine keylogs to stats records, feeds corpus texts into scoring,
  renders stats/results, owns the user-dialed tunables.

Workspace mechanics: add `crates/typetrainer-stats` to `members` (the
flake's `crates(/.*)?` source regex already covers it); the new member
changes `Cargo.lock` ⇒ flake `cargoHash` refresh in the same commit, per
AGENTS.md.

**Tests & benchmarks** live in the stats crate: sibling `tests.rs` unit
modules, `tests/` integration tests (engine-driven attribution fixtures
re-implemented as scripted keystroke vectors), property-style tests per
model, and a `benches/` target using nightly `#![feature(test)]`
libtest benches — the toolchain is already pinned nightly, so this is
**zero new dependencies**; `criterion` was considered and rejected
(dev-dep churn on `Cargo.lock` + `cargoHash` for signal the pinned
harness gives for free). Required benches, each with an agreed rough
budget recorded beside it: `identify_corpus` (reduction pass over the
seed corpus), `sim_call` (microbench: one similarity dot, target ≤ one
hash lookup), `score_slices`
(all paragraph-aligned seed slices × 100k synthetic events, the metric
of record for the no-sharing slice scoring, exact and forced-medoids
variants).

### Data shapes (M1)

Engine keylog entry grows to `(elapsed_secs, pos, correct)`, plus the
**typed char on failed keystrokes** (`correct` ⇒ typed == expected, so the
char is only stored when it adds information). Backspaces are not logged
(they carry no target situation); every logged keystroke is self-describing
via `pos`.

One JSONL line per finished trial, schema-tagged:

```json
{"v":1,"t":1766000000,"id":"songs/en/annie","mode":"time:60",
 "start":1810,"len":420,
 "dur_s":58.9,"wpm":41.2,"acc":0.94,
 "keys":[[0.31,4,true],[0.55,5,false,"y"],[0.80,5,true]]}
```

- `keys`: full keylog `(elapsed_secs, pos, correct[, typed])`; `typed`
  present only on failures — the trial context needs what was pressed,
  and correct keystrokes carry it implicitly (`typed == text[pos]`).
  Everything below is derivable offline and past trials can be
  re-analyzed under future model versions.
- `start`/`len`: the **char range of the practiced slice** (round 5),
  paragraph-aligned by construction; whole-text mode records `(0,
  text_len)`. `pos` values are always whole-text indices, so attribution
  simply walks the keys with `start ≤ pos < start + len` and reads
  contexts from the whole text.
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
    pub index_in_word: Option<usize>, // 0-based position in `word`,
                             // None on whitespace (empty `word`)
    pub index: usize,        // char index in the written text
}

/// The pure-text part: `TrialContext` minus the run-time measurements
/// (`typed`, `since_error`, `latency`).
pub struct StaticContext { /* target, before, after, word,
                              index_in_word, index */ }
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

The algorithm exposes exactly **three tuning functions**, applied in a
fixed pipeline — `context →identify→ situation →sim→ kernel →fit→ text`
— and the **main tuning surface is `identify` together with its
associated `sim`** (owner round 4); `importance` is secondary, and the
rest of the model is functionally agnostic about all three. The two main
knobs carry *deliberately different performance contracts*:
`identify` may be slow (runs only in the precompute pass), `sim` must be
very fast and vectorizable (run quadratically many times in raw slice
scoring, so it is evaluated on the fly as a dot — never tabulated):

```rust
/// MAIN KNOB #1 — REDUCTION: context -> situation. MAY BE SLOW: it runs
/// once per keystroke-context and once per corpus char, both only in the
/// load-time precompute pass (cache key: identify-version +
/// keyboard-profile). What it collapses, sim can never distinguish.
pub fn identify(&StaticContext, &KeyboardProfile) -> Situation;

/// Weights one outcome event given the full trial context (secondary).
pub fn importance(&TrialContext, ok: bool) -> f64;

/// MAIN KNOB #2 — similarity between SITUATIONS, in [0, 1], a feature
/// vector kernel: fixed-length f32 features, similarity = their
/// weighted dot product, evaluated ON THE FLY (round 7 — no n_sit²
/// table). The dot is branch-free, cache-resident and autovectorizable:
/// single-digit ns per call, at or below the cost of a hash lookup into
/// a precomputed table, without ever paying the table's memory.
pub fn sim_features(&Situation, &KeyboardProfile) -> &[f32]; // fixed len K
```

- `identify` is where the model compresses: distinct situations are
  orders of magnitude fewer than contexts or keystrokes (v1: English
  digraphs, a few hundred), so the sim matrix, event aggregation and
  per-text counts are all fixed-size cheap structures. It also serves
  as the display identity of the weakest-situations stats list.
  **v1**: key = `(prev1 lowercased or ∅, target case-sensitive)` — the
  digraph model; the keyboard profile is accepted but used only for
  feature extraction in `sim`. Since identify may be slow, the natural
  v2 territory opens up: reduce whole situations into *keyboard classes*
  (e.g. all same-finger-reuse transitions into one "awkward" situation)
  — a revision of this one function + its sim features. Raising
  granularity (trigrams, word state) is likewise an `identify`+`sim`
  pair revision; history re-scores on load.
- `importance` multiplies each outcome impulse in the weakness sum.
  **v1**: 1.0 everywhere, except a failure with `since_error <= 3` counts
  2.0 — an error while already stumbling is the strongest weakness signal.
  (Whitespace keystrokes never enter the model at all.)
- `sim` v1 expressed as exactly such a feature vector — three scaled
  one-hot blocks:

  ```
  φ(s) = [ √⅓·onehot(lower(target)) ∥ √⅓·onehot(target) ∥ √⅓·onehot(prev ∪ {∅}) ]
  sim(A, B) = ⟨φ(A), φ(B)⟩
  ```

  which reproduces the intended transfer exactly: same digraph **1**,
  same target other prev (or same letter, other case) **⅔**, same prev
  only **⅓**, nothing shared **0**. Symmetric, bounded, self-sim 1 by
  construction. Failing `…q|u…` transfers at full strength to every
  other `qu`, at ⅔ to any `X|u`, at ⅓ to `q|z` — weakness bleeds along
  the habits it actually shares. The one-hot structure means the "dot"
  is a handful of compares — the dot-product *specification* is what
  keeps any richer v2 automatically vectorizable; per-call cost is
  pinned by the `sim_call` bench. The context fields identify collapses
  (`after`, `before[0]`, `word`, `index`) are invisible to sim unless
  the new identify puts them back into the situation — the
  speed-for-fidelity trade stays an open question, not an oversight.
- Because all three are pure functions of persisted data *plus the
  keyboard profile*, the whole history re-scores under new versions at
  any time (recompute-on-load).

#### `KeyboardProfile` — static keyboard input (owner round 4)

A data description of how the user's keyboard is typed, feeding **both**
main knobs as a static input:

- **per char**: key position (col, row), hand, and the touch-typing
  finger assigned to it;
- **per bigram (optional override)**: "what fingers for what key
  combination" — combos whose real fingering deviates from the
  per-char defaults;
- **derived features** used in `sim_features`: hand alternation,
  same-finger reuse, key distance — added as extra feature dimensions,
  which is what makes a keyboard-aware similarity *just more features*
  in the same dot, no new machinery.

Rules:

- **Default**: US-QWERTY touch-typing table (home row `asdfjkl;`,
  standard finger assignment) as const data in the stats crate — zero
  configuration for English.
- **Configurable**: `TYPETRAINER_KEYBOARD=/path/profile.json` —
  `{ "name": "dvorak-jir", "keys": { "a": { "finger": "left-pinky",
  "pos": [0,1] }, … }, "bigrams": { "gh": "right-index-right-middle" } }`,
  parsed with the existing serde_json (no new dependency). A char with
  no entry lands in an `unknown` finger/position class — sim treats
  that class as a distinct bucket, so non-English corpus chars degrade
  gracefully instead of crashing.
- The profile name + content hash joins the **cache key** of every
  precomputed artifact (situation interning, φ feature rows, text
  `SitId` sequences):
  switching layout re-derives everything on next start.
- Per-language defaults keyed by the corpus's `meta.language` are the
  natural follow-up (the language data already exists); this feature
  ships the default + the env override.
- The profile never touches `importance` — that function is about
  run-time behaviour, not the board.

Attribution: `fn events(text: &str, keys: &[Key]) -> Vec<SituationEvent>`
walks the keylog via `pos` — backspace-safe by construction — builds each
`TrialContext`, applies `identify` (the reduction) and `importance`, and
interns situations to dense indices:

```rust
pub struct SituationEvent {
    pub sit: SitId,           // dense situation index — φ-row coord
    pub ok: bool,
    pub imp: f64,             // importance(context, ok)
    pub latency: Option<f64>, // from the trial context
}
```

Dense interning (`Situation → 0..n_sit` at load) is what the reduction
buys: each situation's `φ` feature row is stored **once** (linear n_sit
memory — no pairwise table anywhere), the event history collapses to one
net impulse per situation, and a text is just a `SitId` sequence
(from which each candidate slice derives its own `(SitId, count)` map).
Both model layers consume this one event stream.
Attribution is validated against a `Session` driven by synthetic
keystrokes (integration test in the stats crate), never hand-written
keylogs, so engine semantics cannot silently drift from the model.

### Fit math (M3) — similarity kernel over situations, round 3

The unit of scoring is a **slice σ** (round 5) — a contiguous run of
paragraphs inside a text; the whole text is just the maximal slice.
Events collapse to **net impulses per situation**, the precomputed sim
matrix smears them over similar situations, and the slice side sums the
result **weighted by occurrence count** (owner round 3: a slice that
contains `qu` twelve times drills it twelve times — the round-2
set-sum was wrong):

```
I_w(s') = Σ_{i: sit_i = s'} imp_i · (ok_i ? -κ : +1) · e^(-(T - t_i)/τ)
W(s)    = Σ_{s' : I_w(s') ≠ 0} sim(s, s') · I_w(s')   // over the SPARSE impulse
                                                      // support, sim on the fly

n_s(σ)  = occurrences of situation s within the slice σ (non-whitespace
          chars reduced through identify)
fit_w(σ) = Σ_s ω(n_s) · max(0, W(s)) / sqrt(len(σ))
ω(n) = n^γ                                                // γ default 0.5
```

- exponential recency decay `τ` (default 14 days) and `importance`
  weighting are exactly the round-1 semantics, smeared over similar
  situations by the kernel;
- **occurrence weight `ω` with diminishing returns**: the 12th `qu` in a
  slice helps, the 40th `the` barely adds. γ is the dial: 0 = round-2 set
  semantics, 1 = raw counts. History-side counts need no dial — the
  impulse sum is already linear in observation count;
- the **clamp is per slice-situation**, so a success on some situation
  can damp weaknesses near it but can never make a slice's fit negative;
  a slice containing nothing similar to any event has fit 0;
- `√len(σ)` keeps the score a density — **slices of different lengths
  become directly comparable**, which matters now that slices themselves
  are the candidates;
- situation ids and the W/V fields are global precomputations, so a
  never-seen slice is fully scoreable — but the `(SitId, count)` multiset
  is **per slice: overlapping slices share no counting** (round 5,
  see Cost).

### Speed fit (M3) — latency layer, same shape

Slowness stays **relative to the user's own baseline**, and the layer is
the identical construction over correct-keystroke events:

```
R(T) = weighted median of latency of all correct keystrokes,
       weights e^(-(T - t_i)/τ_v)      // the user's reference speed
d_i  = max(0, lat_i / R(T) - 1)        // relative slowness of event i

I_v(s') = Σ_{i correct, sit_i = s'} d_i · e^(-(T - t_i)/τ_v)
V(s)    = Σ_{s' : I_v(s') ≠ 0} sim(s, s') · I_v(s')   // same sparse support

fit_v(σ) = Σ_s ω(n_s) · V(s) / sqrt(len(σ))              // same ω, same counts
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
  question: reintroduce a per-event `1/n(s'_i)` normalization (decayed
  event count at the event's situation) if real
  logs show rare one-off slow keystrokes dominating).
- No slow events near a text → `fit_v = 0`, same non-deficit semantics
  as before (novelty stays in the history factor).
- τ_v default 14 days, separate from τ so each layer can forget at its
  own pace.

### Combined need (M3)

```
need(σ) = fit_w(σ) + speed_gain · fit_v(σ)
```

`speed_gain` default 1.0 keeps the layers commensurate (fit_w in
decayed importance units, fit_v in fractions-of-baseline slowness). The
stats overlay still shows W / V per situation and fit_w / fit_v / need
for the top candidate slices, so the layers stay separately inspectable
even though selection sees only `need`.

`sqrt` length normalization keeps a long text from winning by sheer
situation count while still preferring it over a short text with
identical hit density.

### Selection integration (M3)

New `score.rs` in the stats crate; `select.rs` keeps the sampler
(refactored to take weighted candidates). The candidate unit is a
**slice** (round 5), never a whole text by assumption:

- **Slice = contiguous paragraph run — cutting only at paragraph breaks**
  (blank lines), never mid-paragraph or mid-word. For the seed corpus
  that is **3,703 candidates** (108 texts, 668 paragraphs, avg 6.2/text:
  Σ p(p+1)/2), vs ~1.5×10⁸ for raw char windows — the paragraph rule is
  a ~40,000× space reduction, and slice edges keep char contexts
  slice-independent (a paragraph always starts at word/sentence onset).
- **Length band per mode**: whole mode → the single whole-text slice;
  time 30/60/120 s → slices capped at roughly `secs × ref_wpm × 5`
  chars (ref from `R(T)`), the seed corpus band holding 1,090 slices.
- The metric depends on the char index and the slice's own occurrence
  counts, so **overlapping slices share no counting** — scoring a slice
  is an O(len) pass over the text's cached `SitId` sequence. Speed comes
  from the bounded candidate space (paragraph rule + band), not from
  sharing.

```
metric(σ) = filter.weight(σ.text)                   // existing sliders
          × history(σ.text)                         // recency & novelty, text-level
          × (1 + gain · need(σ) / need_max)         // need_max over candidate slices
```

- `history(text) = (1 + visits(text))^-0.5 · (1 + novel_boost·[never tried])`
  — visited texts settle, untouched texts get a mild boost; the *recently*
  practiced get an extra penalty `e^(-Δt/τ_rec)` blended around 1
  (`τ_rec` default 10 min). Slice choice *within* a chosen text is
  driven by `need`; text-level recency only (slice-level penalties:
  open question).
- `gain` = the user dial: `0` = today's behavior, default `1`, high =
  need-dominant. Cold start (no history): `need ≡ 0` and whole mode
  offers only the whole-text slice ⇒ selection is bit-identical to
  `text-corpus` behavior; time-trial modes gain off-start slices — a
  deliberate behavior change, pinned by a test.
- Candidates are sorted by metric descending (surfaced in a "why this
  passage" line on results: title, paragraph range, rank, dominant
  factor), then **sampled with probability ∝ metric** — sorted order
  gives determinism for display, the stochastic sampling keeps practice
  varied (owner spec: "the metric then decides probability of each
  entry").

**Precompute vs hot path (owner round 4).** The cost contracts of the
knobs are deliberately split:

*Once per load* — or whenever the cache key
(`identify-version × sim-version × keyboard-profile`) changes:
`identify` over all history keystrokes and all 108 corpus texts (a slow
identify is fine here), the per-text **`SitId` sequences** cached per
(text content hash, cache key) — slice occurrence maps are *not* cached,
they are candidate-specific — and one `φ` **f32 feature row per
interned situation** (linear memory; the n_sit² table is gone by owner
round 7 — `sim` is a dot over two cache-resident rows, branch-free,
LLVM-autovectorizable, `sim_call`-bench-pinned ns cost).

*Per selection* (the hot path, kept tiny): event log → **sparse**
impulse vectors `I_w`, `I_v` (incremental — only the finished trial's
new events touch them; the nonzero support is "the situations the user
actually fails or crawls through", small and shrinking with decay).
`W`/`V` are then computed lazily **once per distinct situation** across
all candidates into an `n_sit`-sized f64 scratch array with a
generation stamp — array indexing, no hashing — each costing
`|support|` on-the-fly sim dots. Finally the per-candidate O(len)
counting pass over the cached `SitId` sequences reads those slots —
overlapping slices share no counting, by construction.

Total sim calls per selection ≈ `distinct situations across candidates
× impulse support` — for v1's digraph space both factors are hundreds
even with years of history ⇒ 10⁴–10⁵ dots ⇒ µs-scale; it is only the
near-bijective situation space that pushes this toward the medoid
regime below.

Measured seed-corpus budget (2026-12-16): 108 texts · 668 paragraphs ·
182,868 chars → 3,703 paragraph-aligned slices, 3.6 M char visits per
all-slice pass (≈ 10–30 ms release); the time-trial band (≤ 400 chars)
holds 1,090 slices / 245 k visits (≈ 1–2 ms). Exhaustive scoring of the
band per selection is therefore affordable **today**; a bounded pool of
K slices per text (strided paragraph starts) is the pre-agreed escape
hatch when the corpus grows, never a v1 requirement.

**Optional k-medoids compression (owner round 6).** The exact pipeline
above relies on `identify` actually reducing. In the worst case the
reduction approaches a **bijection** (one situation per context — e.g.
rich trigram+index situations): then n_sit ≈ #contexts, the per-slice
situation sets are long, and even the memoized exact path pays
*distinct slice situations × impulse support* on-the-fly dots — 10⁸+
once history broadens. The sanctioned answer is clustering **both sides
of the kernel** around medoids:

- **memory side** — the situations with nonzero net impulse (`I_w`/`I_v`)
  cluster into **m medoids**; a cluster carries summed weights
  `Σ I_w`, `Σ I_v`. Recomputed incrementally: a finished trial assigns
  its new situations to the existing medoids; a full PAM restart runs
  only when drift exceeds ε or m changes;
- **slice side** — each candidate slice's `(SitId, count)` multiset
  clusters into **k medoids** carrying occurrence-count weights. Slices
  are static, so these clusterings are **precomputed at load** (the
  slow-knob budget), never per selection;
- the fit then evaluates a `k × m` medoid-pair table per slice
  (~10² dissimilarity calls) instead of `|S(σ)| × #weaknesses` (~10³ ×
  10³):

  ```
  fit_w(σ) ≈ Σ_{a ≤ k} n_a · max(0, Σ_{b ≤ m} w_bʷ · sim(med_a, med_b))
             / sqrt(len(σ))
  ```

- **quality control**: k-medoids runs (PAM) on `dist = 1 − sim`; sim
  versions that want this path normalize φ to unit rows so dist is a
  metric and the kernel error is bounded by the **cluster radius**. Per
  slice take the smallest k ≤ k_max whose radius ≤ ε (memory side
  likewise for m); if even k_max misses ε, that slice falls back to
  exact O(len) scoring — the approximation is always optional, never
  silently lossy;
- **mode flag** `off | auto | force`, default `auto`: `off` while the
  per-selection call estimate (candidate distinct situations × impulse
  support) fits the call budget — exact is both cheaper *and* exact
  there — clustering engages above it; `force` exists for benches and
  approximation-error studies
  (the `score_slices` bench gains a near-bijective synthetic-identify
  variant running both modes side by side);
- v1 (digraphs, n_sit a few hundred) runs the exact path end to end —
  this machinery is the pre-built road for the granularity upgrades the
  tuning phase will want, not v1 complexity. It lives in the stats
  crate behind a module boundary (`score::medoid`).

Budgets live in **benches**, not prose: `sim_call` (per-dot cost,
target ≤ a hash lookup), `score_slices` (all seed-corpus slices × 100k
synthetic events, plus the forced-medoids near-bijective variant; band
≤ 5 ms, full ≤ 50 ms, release), `identify_corpus` (full seed corpus
pass in tens of ms). Decay cutoff (drop events below ~0.1% weight)
keeps #events bounded as the log grows.

Tunables (`τ`, `τ_v`, `κ`, `speed_gain`, `gain`, `novel_boost`, `τ_rec`,
`k_max`/`m_max`/`ε` and the medoid call-budget, plus the `sim` field
weights) live in one `Tunables` struct with the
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
- Results screen: personal best / session best delta line for the slice
  just typed, plus the "why this passage" factor line (M3).
- Footer/help (`?`) documents `s`, `--reset-history`, data file location
  and the `TYPETRAINER_KEYBOARD` override.

### Reduction design — the tuning lab (M4)

Implementing the pipeline is mechanical; **choosing the reduction is the
empirical heart of the feature** (owner: round 8 flagged that the
implementation round lacked it). `identify` decides what deserves its own
weakness bucket, and it sits on three-way tension the lab quantifies:
*granularity* (predictive power) vs *density* (each situation must
accumulate enough observations to mean something) vs *size* (n_sit ≤
exact-path budget). Without the lab, "v1 = digraph" is just a guess.

**Quality criteria** (all machine-computable, no real history needed):

1. **Planted-weakness recovery** — synthetic logs with known per-
   situation failure/slow models; measure precision@k of the model's
   top-need situations against the planted ones (does the reduction
   *see* the weaknesses it was meant to see?);
2. **Sample density** — percentiles of observations-per-situation over
   a modeled usage log (target: median ≥ N, e.g. 30); fraction of
   corpus keystrokes landing in too-sparse situations;
3. **Size budget** — n_sit ≤ exact-path gate; situations-per-slice
   distribution (feeds the medoid call-budget);
4. **Keyboard coherence** — intra-situation similarity ≥ inter-situation
   margin; known-hard transitions (same-finger reuse, hand-awkward
   bigrams) must land in related situations;
5. **Cost** — `identify_corpus` and `sim_call` budgets hold.

**The lab** lives in the stats crate: a `reduction_lab` test module +
`examples/reduction_lab.rs` harness — synthetic-log generator (planted
weaknesses, speed profiles, usage models) × candidate
`identify`+`sim` **pairs** × the seed corpus, emitting one metrics table
per candidate. Fast profile runs in `cargo test`; the heavy sweep is
`#[ignore]`d and run deliberately.

**Candidates to score** (design round, not implementation backlog):
target-only · digraph (v1 default) · **keyboard-class digraph** (chars
collapsed toward finger/position classes, identity kept per class) ·
trigraph · digraph+sim-feature-hybrid. The chosen pair's numbers go to a
**decision log** in this plan (and `doc/`), rejected alternatives with
reasons.

**Post-merge tuning protocol** (written to `doc/` in M4): real-history
validation is deliberately *after* merge — the recompute-on-load
property makes an `identify`/`sim` version bump free (no schema, no
migration), so the loop is: owner accumulates sessions → export feed
(`--stats-lab <path>` dumps log + corpus refs) → rerun the lab with the
real log mixed into the usage model → plan revision → new function
versions. M4 ships the loop machinery and the v1 decision; the first
real-data iteration is the tuning phase proper.

**Decision log (implemented lab, 2026-12-16)** — v1 = **digraph identify
at `kbd_weight` 0**, measured by `reduction_lab` (planted-weakness
recovery = precision/coverage, density = n_sit at fixed events, size =
n_sit + fit_sims, coherence = intra/global mean `sim`, cost = the M3
benches). Seed 0x5EED table (identical to `doc/practice-stats.md`, ±0.05
across sweep seeds 1/7/0x5EED/99):

```text
reduction          n_sit  precision  coverage  coherence  fit_sims
target-only          46      0.630     0.785     12.017       453
lowered-digraph     135      1.000     0.900     16.938        16
finger-pair          57      0.839     0.823      6.971       244
digraph (v1)        154      1.000     0.862     17.635         0
digraph+kbd0.5      154      1.000     0.862      3.314         0
```

Rejected: *target-only* (precision 0.56–0.65 — clean contexts inherit
the weakness), *finger-pair* (letter- and word-start-blind),
*digraph+kbd0.5* (identical buckets, coherence 17.6→3.3 — keyboard dims
blur the structure the data shows; the knob stays at 0),
*lowered-digraph* (ties v1 only because the generator capitalizes
sentence starts; case-blindness is a real-world loss — re-test on real
logs), *trigraph* (deferred: `Situation` holds one predecessor → a type
revision + model-version bump, not a knob).

Deviations from the checklist, with reasons: the generator is
hand-rolled **xorshift64\***, not the `rand` dev-dep (determinism is the
point; one fewer `Cargo.lock`/`cargoHash` touch); the candidate list
landed as target-only/lowered/finger-pair/digraph/digraph+kbd0.5 —
"keyboard-class digraph" became *finger-pair* + the `kbd_weight` knob,
"sim-feature-hybrid" is the `kbd 0.5` variant; sample density is
measured via n_sit at fixed events (≈260 events/situation ≫ 30 target)
rather than percentile stats; medoids ship as per-`Kernel` clustering
behind the `off|auto|force` gate with a bench-discovered **ε-isolation
bail** (v1's digraph space is ε-unreachable at `medoid_eps` — pre-fix,
one selection pass took > 60 s; post-fix 2.2 ms band / 3.4 ms full), no
load-time cache or incremental medoids because the Kernel is rebuilt
per pass with w/v memos.

## Dependencies

**None new, runtime or dev.** serde/serde_json/rand already in
`[workspace.dependencies]` (the stats crate uses serde/serde_json only);
XDG path resolution is ~10 lines
(`XDG_DATA_HOME`/`HOME` envs) — the `dirs` crate is not worth the flake
hash bump; integration tests use `std::env::temp_dir()` + unique names +
cleanup, so `tempfile` was considered and rejected (a dev-dep would still
touch `Cargo.lock` ⇒ `cargoHash` refresh for zero real gain); benchmarks
use nightly `#![feature(test)]` libtest benches, `criterion` rejected for
the same lockfile-churn reason (toolchain is pinned nightly anyway).

## Steps

Each step independently verifiable; run the AGENTS.md gate chain
(`fmt --check`, clippy `-D warnings`, `cargo test --workspace`,
`nix flake check`) before each commit on this branch.

Milestone 1 — history store:
- [x] Scaffold `crates/typetrainer-stats` (workspace member,
      `[workspace.lints]`, docs-clean, empty `benches/` target with
      `#![feature(test)]`); update `Cargo.lock`, refresh flake
      `cargoHash` in the same commit. Verify: `nix build .#typetrainer`
      green on the new hash.
- [x] Extend engine keylog to `(elapsed_secs, pos, correct[, typed on
      failure])`; adapt `sliding_wpm`/graph callers. Verify: existing
      engine tests + new test asserting positions and typed chars across
      backspaces and mistakes.
- [x] `history.rs` in stats: `Attempt` (+`ModeTag`) serde types, JSONL
      encode/decode, skip-corrupt-line loader returning `(Vec<Attempt>,
      warning)`. Verify: unit tests incl. truncated-last-line recovery.
- [x] tui `persist.rs`: path resolution (env/XDG/Home), load at startup,
      append-on-finish, `--reset-history`, `TYPETRAINER_HISTORY` override,
      startup+write warnings into the footer. Verify: integration test
      round-trip through a temp file incl. two consecutive runs appending.
- [x] Results screen keeps working untouched; trial-finish hook records
      the attempt. Verify: TestBackend test that finishing a trial writes
      exactly one parseable line.

Milestone 2 — stats views:
- [x] Context records + attribution walk in stats: `(text, keys) →
      Vec<TrialContext>` (incl. `latency` from consecutive keylog
      timestamps), `identify(&StaticContext, &KeyboardProfile)` v1 +
      dense interning + `importance()` v1, per-text `SitId` *sequences*
      cached per content hash (slice count-maps are per-candidate,
      never cached), engine-driven integration test.
- [x] Aggregations in stats: per-text (attempts, best/avg wpm, last seen),
      per-category rollup, situation ranking at `now` (W/V fields +
      baseline `R(T)`), weekly trend buckets. Clock-free. Verify: unit
      tests with synthetic logs.
- [x] `Overlay::Stats` rendering (trend sparkline, category table, weakest
      situations, recent attempts) + `s` binding + help legend. Verify:
      TestBackend fixtures with scrolled/multi-paragraph content.
- [x] Results screen personal-best line. Verify: TestBackend.

Milestone 3 — weakness recommender:
- [x] `KeyboardProfile`: default US-QWERTY touch-typing const table,
      `TYPETRAINER_KEYBOARD` JSON loader, `unknown` bucket for unmapped
      chars; tests: known finger/pos, override file, unknown char,
      cache-key change forces rebuild.
- [x] `sim` as feature kernel: fixed-len f32 `sim_features`, on-the-fly
      dot (no pairwise table, round 7), branch-free and SIMD-friendly;
      tests: symmetric, bounded, self-sim 1, exact values (same digraph
      1 · same target other prev ⅔ · same letter other case + same prev
      ⅔ · same prev only ⅓ · nothing 0); keyboard feature dims
      (hand-alternation, same-finger reuse, key distance) added to φ,
      verified with a synthetic profile; `sim_call` bench ≤ hash lookup.
- [x] `WeaknessModel` (net-impulse vec → sparse on-the-fly sim dots with
      per-situational scratch memo → per-situation
      clamp → occurrence-weighted `fit_w`) with property tests: recent>old
      fail; repeat fail compounds; success dampens but doesn't erase; old
      fail → 0; dissimilar history contributes nothing; `ω = n^γ`
      monotonic and γ=0 reproduces set semantics.
- [x] `SpeedModel` (baseline `R(T)` weighted median, relative slowness,
      kernel sum over correct events) with property tests: slow-vs-
      baseline situation > fast one; failures add no latency events;
      baseline tracks improvement (recent data outweighs old); near
      contexts inherit slowness; no events → 0.
- [x] `slice_candidates`: paragraph-aligned ranges only (blank-line
      boundaries), length band per trial mode. `score.rs`: per-slice
      `(SitId, count)` over the cached `SitId` sequence (`ω(n) = n^γ`),
      `fit_w(σ)`, `fit_v(σ)`, `need(σ)`, `history(text)`,
      `selection_weights(candidates, &Filter, &Tunables, &Attempts, now)`;
      refactor `select.rs` sampler to accept weighted candidates.
      Verify: cold-start whole-mode test equals current selection
      (fixed seed); property tests: slice containing a weakness beats a
      same-text slice without it, near-miss-only slice scores nonzero,
      repeated situation beats single occurrence, pure speed-deficit
      slice boosts.
- [x] Slice plumbing: `Trial` gains `(start, len)` (paragraph-aligned);
      engine starts at `start`, whole mode ends at `start + len`; status
      bar shows the range; the M1 record fields get real values.
      Verify: TestBackend + engine tests on sliced sessions.
- [x] Optional medoids (`score::medoid`): PAM on `1 − sim`, slice-side
      clusterings cached at load, memory-side incremental medoids,
      `off | auto | force` gate on the pair-call budget; tests:
      exact-vs-approximated fits within ε on synthetic logs, exact
      fallback when ε unreachable, incremental update ≈ full rebuild
      after two finished trials.
- [x] `benches/` in stats: `identify_corpus` (seed corpus pass),
      `sim_call` (one dot, target ≤ hash lookup), `score_slices`
      (all 3,703 seed slices × 100k synthetic events, exact +
      forced-medoids variants); budgets in
      comments (band ≤ 5 ms, full ≤ 50 ms, release). Verify:
      `cargo bench` runs clean in the dev shell.
- [x] Wire into `App`: model built from loaded log at startup, updated in
      memory after each trial (disk stays the source of truth); config dial
      for `gain`; "why this passage" line on results (title, paragraph
      range, rank, dominant factor). Verify: app-level tests
      with injected log + fixed rng seed.
- [x] Stats overlay gains the weakness list backed by the live model (same
      numbers the recommender uses). Verify: TestBackend.

Milestone 4 — reduction design:
- [x] `reduction_lab` in stats: synthetic-log generator (planted
      per-situation failure/slow models, usage model), metrics per the
      five criteria; fast profile under `cargo test`, heavy sweep
      `#[ignore]`d. No new deps (hand-rolled generator, workspace
      `rand` — its dev-dep edge changes `Cargo.lock` ⇒ `cargoHash`
      refresh same commit). Verify: `cargo test -p
      typetrainer-stats reduction_lab`.
- [x] Score the candidate `identify`+`sim` pairs (target-only, digraph,
      keyboard-class digraph, trigraph, hybrid) on seed corpus + planted
      logs; write the comparison table and the v1 decision (with
      rejected alternatives) into this plan and `doc/`. Verify: table
      reproducible via `cargo run -p typetrainer-stats --example
      reduction_lab`.
- [x] Post-merge tuning protocol in `doc/` (version-bump path via
      recompute-on-load, `--stats-lab <path>` log export from the tui,
      lab rerun procedure, owner feel-check cadence) + help text entry.
      Verify: doc builds into `doc/README.md` index; export flag tested
      against a temp history.

## Notes / open questions

- **The three tuning functions are the contract**, applied in a fixed
  order: `identify` reduces context → situation, `sim` measures distances
  in the reduced space, `importance` weights raw events. **identify's
  reduction is the fidelity ceiling** — what it collapses, sim can never
  separate. Raising granularity (trigrams, word state, keyboard-physical
  similarity) is an `identify`+`sim` pair revision; history re-scores on
  load, no schema change. v1 is deliberately modest so M3 has real data
  to tune against.
- **`since_error` v1 defaults** (inside `importance`'s reach, tunable):
  unit = keystrokes since the last failed keystroke, within-trial, reset
  to 255 at trial start; alternatives to consider with real logs: seconds
  instead of keystrokes, or seeding from the previous trial's tail.
- **`word` v1 = the full word in the target text** containing the cursor,
  not the partially typed prefix (prefix is derivable from `index` + word
  start if `identify` ever wants it). `index_in_word` (0-based, `None` on
  whitespace) is carried alongside so a word-length aware `identify` —
  first/last letter, position from either end, word length as horizon —
  is a reduction change, not a schema change. v1 still ignores it.
- **`sim` v1 design debts** (to settle against real logs): the 2:1
  target:prev weighting and the case half-credit are reasoned, not
  fitted; `after`, `before[0]`, `word`, `index_in_word` and `index` are
  **unreachable**
  because identify v1 collapses them (should failing `the` rub off on
  `their`? only a richer situation can say) — that is the round-3
  speed-for-fidelity trade, watch it in real logs. Keyboard terms ship
  as optional φ dimensions (round 4): open is *which* finger table the
  US default encodes (standard touch-typing method vs measured user
  data), whether keyboard classes should also enter `identify` (a
  same-finger-reuse situation of its own) or stay pure sim features, and
  per-language layout packs keyed by `meta.language`.
- **Slice policy debts** (round 5): exact band formula (`secs × ref_wpm
  × 5` is a placeholder; `R(T)` gives a principled ref speed), whether
  the pool ever needs the K-cap (seed corpus says no), and whether
  recency should descend to slice level (don't re-hand a paragraph typed
  minutes ago inside a still-fitting text) — v1 keeps history factors
  text-level. Song stanzas with internal blank lines produce many tiny
  slices; a min-length floor (e.g. 40 chars) may be wanted.
- **Medoid parameters** (round 6): k/m/ε start as k_max = m_max = 16,
  ε = 0.1 (radius in `1 − sim` units) — all to be calibrated against
  first real granularity upgrade; slice-side stays full PAM while the
  load budget allows (online leader clustering only if precompute
  overruns); memory-side restart trigger (drift vs. every-N-trials) is
  a tuning-phase call; future `sim` versions that want this path must
  ship unit-normalized φ so `1 − sim` is metric enough for the radius
  bound to mean anything.
- **Occurrence weight shape**: `ω = n^γ`, γ 0.5, is a reasoned middle
  between set (γ=0) and raw count (γ=1); alternatives worth a bench +
  feel check once logs exist: saturating `1 - e^(-n/n_sat)`, and whether
  the `√counts / √len` density pairing over/under-penalizes long texts.
- **Speed sum vs mean**: the round-2 kernel sum makes repeated slow
  passes accumulate (mirroring failures, owner spec). Watch for one-off
  glacial keystrokes of rare situations dominating the stats list; the
  fix if needed is a per-event `1/n(s'_i)` normalization inside the V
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
  novel_boost, sqrt normalization, stumbling-chain ≤3 ⇒ ×2, sim 2:1
  target:prev, γ 0.5) are reasoned defaults, not fitted — revisit after
  the owner has real history; every formula lives in one module with
  tests.
- A future config file (persisting dial settings) is explicitly out of
  scope — `gain` resets per run until then.
