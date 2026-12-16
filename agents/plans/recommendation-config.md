# Plan: recommendation configuration

Status: active
Created: 2026-12-16

## Goal

Replace the `filters` overlay (min/max range sliders) with a **recommendation
configuration** screen: five criteria, each a slider (target value) plus a
named **weight** (`off · advice · preference · requirement`). Their scores are
added to the model's weakness and speed terms and the selector samples the
sum, so a text is never excluded — it is only more or less relevant.

## Milestones

| # | Milestone | Status |
| --- | --- | --- |
| 1 | core: `Weight`/`Dial`/`RecoConfig` + shape terms; `Slider` and `Filter`'s range fields deleted; startup sampler scores the config | done |
| 2 | core: **every text is cut into slices** — whole mode gains a word budget, `trial::build` windows whole texts too | done |
| 3 | stats: additive normalized metric in `selection_weights`, per-row term breakdown, `dominant_factor` names the winning row, fit skipped when the model rows are off; budgets re-measured | planned |
| 4 | tui: the configuration overlay (window + 5 rows), Tab/Enter/←→/↑↓/Esc keys, config-screen copy (`f` retitled, `g` key dropped) | done |
| 5 | persistence (`recommendation.json` in the data dir, tolerant load) + docs, in-app help, backlog | planned |

## Context

Supersedes the slider half of `plans/practice-stats.md` (its hard set filters
stay). Runs **on `feat/practice-stats`** by owner choice — the recommender it
tunes does not exist on `main`.

Today (verified): `core::select::Slider{enabled,low,high}` decays linearly
outside a range; `Filter::weight` = product of two such sliders and is the
*only* soft input to `stats::score` (`Candidate.slider`). `Overlay::Filter`
edits a `Draft` of 5 rows (`↑↓` cursor, `enter` toggle, `←→` nudge, `esc`
commits); the metric is `slider · history · (1 + gain·need/need_max)` with
`gain` on the `g` dial. A candidate is a paragraph-aligned slice; in `Whole`
mode a text contributes exactly one slice (the whole text), in time mode every
paragraph run up to the band.

## Dependencies

None. `serde` (core, for the config file) and `serde_json` (tui) are already
workspace deps.

## Architecture

**Data model — `typetrainer-core::select` (owner of user intent).**

```rust
/// Strength of one criterion: the three named weights plus off.
pub enum Weight { Off, Advice, Preference, Requirement }
// value(): 0.0 · 0.5 · 1.0 · 2.5  (consts WEIGHT_ADVICE/_PREFERENCE/_REQUIREMENT)
// next()/prev() cycle the four stops; label() -> "off"|"advice"|…

/// One row: where the criterion should sit, and how much it matters.
pub struct Dial { pub weight: Weight, pub target: f64 }

/// The five criteria the screen tunes.
pub struct RecoConfig {
    pub length: Dial,     // words;     axis 10..=500, step 10,   default target 60
    pub difficulty: Dial, // chars/word; axis 3.0..=9.0, step 0.1, default target 5.0
    pub weakness: Dial,   // model-driven: weight only, target unused
    pub speed: Dial,      // model-driven: weight only
    pub novelty: Dial,    // model-driven: weight only
}
```

`RecoConfig::shape_score(words, avg_word_len) -> f64` = `1 + Σ wᵢ·gᵢ` over the
two text-shape rows, with the *quadratic* falloff

```text
g(value) = exp( -((value - target) / span)² )     span_len  = max(0.5·target, 10)
                                                  span_diff = 1.0 chars
```

`exp(-d²)` is the requested quadratic distance in a form that never reaches 0:
a requirement miss costs almost all of that row's 2.5 but cannot starve the
pool (owner decision: "soft but crushing"). `Weight::Off` contributes 0, so an
off row leaves the `1` base untouched.

Defaults: `length` off, `difficulty` off, `weakness` preference, `speed`
preference, `novelty` off — out of the box the pick stays model-driven as
today (`cool · (1 + 1·weak + 1·speed)`, ceiling 3× vs today's 2×, deliberate).

`Slider`, `Filter::word_count`, `Filter::avg_word_len` and `Filter::weight`
are **deleted**; `Filter` keeps only the hard set lists (`categories`,
`languages`, `include`, `exclude`) and `passes`. `select()` takes the config
and weights survivors by `shape_score` (the model terms are unknown before a
history exists, so the startup pick is shape-only).

**Slices, always — `typetrainer-core::trial` (owner ruling, 2026-12-16).** "We
are not filtering in texts but in slices of texts. There should never be a text
that isn't cut down into slices." Whole mode contributing one whole-text
candidate is therefore wrong: a 5 000-word text must offer short runs like any
other, and the length slider then tunes *which* run of it is relevant.

```text
slice_candidates(text, mode, band_chars, budget_words)
  Whole      → every paragraph run whose word count fits budget_words
               (an oversized single paragraph stays whole — never cut mid-paragraph)
  TimeTrial  → unchanged: runs whose char length fits band_chars
```

plus `trial::build` applying `paragraph_window` in **both** modes, so an
explicit `--id` / `p` / mode-cycle load is a window too, not a novel. The
recommender's budget is `length.target` when that row is on, else the `window`
row — one notion of "how long a run do I practise", tuned by the slider and
defaulted by the window row. With the row on, its score prefers the runs that
fill the budget instead of leaving a text's best paragraphs unpractised.

**Metric — `typetrainer-stats::score` (owner of the math).**
stats keeps its
no-dependency-on-core rule: the TUI hands it digested numbers, never
`RecoConfig`.

```text
score(σ) = cool(text) · ( shape(σ) + weak(σ) + speed(σ) + nov(σ) )

shape(σ) = Candidate.shape                    // core's shape_score, as computed
weak(σ)  = w_weak · fit_w(σ) / max fit_w      // each layer normalized over the pool
speed(σ) = w_speed · fit_v(σ) / max fit_v
nov(t)   = w_nov · nov(t) / max nov,   nov(t) = 1 / (1 + visits)
cool(t)  = TextHistory::factor (unchanged: settling + novel boost + recency)
```

API changes: `Candidate.slider` → `Candidate.shape`; `Kernel::set_gain` →
`Kernel::set_prefs(Prefs { weak, speed, nov })` (plain f64s, defined in stats);
`ScoredSlice` drops `slider`/`need_boost`, gains `terms: Terms { shape, weak,
speed, nov }` and keeps `fit_w`/`fit_v`/`need`/`cool` for display. When
`weak` and `speed` are both 0 the kernel `fit` pass is skipped entirely
(preference-only picks become cheap — bench-checked). `dominant_factor` returns
the largest term's row label: `length | difficulty | weakness | speed |
novelty | settling | even`, which is what the results why-line prints.
`Tunables::gain` is gone (the weakness row replaces the `g` dial);
`speed_gain` survives only inside `need` for the stats overlay's ranking.

**Persistence — `typetrainer-tui::persist`.** `config_path()` =
`$TYPETRAINER_CONFIG`, else the history's directory + `recommendation.json`;
`load_config() -> (RecoConfig, Option<String>)` and `save_config(&RecoConfig)
-> Option<String>` — both tolerant: missing file, unreadable JSON or unknown
keys leave the defaults and return a one-line note for the existing footer
warning. Format is versioned and fully defaulted so it stays forward
compatible:

```json
{"v":1,"length":{"weight":"off","target":60},"difficulty":{"weight":"off","target":5},
 "weakness":{"weight":"preference"},"speed":{"weight":"preference"},"novelty":{"weight":"off"}}
```

`App` owns `config: RecoConfig` + `config_dirty: bool` (app stays I/O-free, as
with the wall clock); `main.rs` loads before `App::new` so the *startup* pick
already honors it, and saves when the flag is set.

**Overlay — `Overlay::Reco`** (renamed from `Overlay::Filter`), six rows:

```text
> window        60 words        —
  length        60 words        preference
  difficulty    5.0 ch/word     off
  weakness      model           preference
  speed         model           advice
  novelty       model           off
  tab row · ←/→ value · ↑/↓ weight · enter toggles · esc applies
```

Keys: `Tab`/`BackTab` move the cursor (`↑/↓` are taken by the weight);
`←/→` step the target (`window` ±10, `length` ±10 words, `difficulty` ±0.1;
inert on the three model rows); `↑/↓` cycle that row's weight through the four
stops (on the `window` row they step the window, which has no weight);
`Enter` toggles the row between off and `preference`; `Esc` commits, saves and re-cuts.
Config-screen copy: `f` reads "recommendation configuration", the `g` row and
the "drive weaknesses" line go away, replaced by a one-line summary of the
rows that are on.

## Steps

- [x] M1: `Weight` + `Dial` + `RecoConfig` + `shape_score` in core, doc examples
      on `Weight::value`/`shape_score`. Verify `cargo test -p typetrainer-core`.
- [x] M1: delete `Slider`/`Filter::weight`, retarget `select()` to
      `shape_score`, rewrite `select/tests.rs` (`dial_weight_stops`,
      `shape_score_is_quadratic_and_never_zero`, `off_rows_change_nothing`,
      `requirement_miss_outranks_nothing_but_loses_to_a_hit`).
- [x] M2: `slice_candidates(text, mode, band_chars, budget_words)` — whole mode
      limits by **words**, time mode by chars as before; `Slice` carries its own
      `words`; `build` windows in both modes; `TrialMode::Whole::label()` is
      `whole run` (the run is a slice, not the file). Rewrote the `trial/tests.rs`
      whole-mode expectations and the doc examples (multi-paragraph fixtures, incl.
      one oversized paragraph): `whole_mode_offers_every_run_fitting_the_budget`,
      `whole_mode_never_yields_an_uncut_text`,
      `budget_picks_paragraph_runs_near_the_target`,
      `whole_mode_keeps_an_oversized_paragraph_whole`,
      `slice_words_agree_with_the_cut_text`, `whole_mode_windows_to_the_word_budget`.
- [x] M2: the pick scores the **run**, not the text — `pick_candidate` passes
      `config.slice_budget(window_words)` and weights each slice by
      `shape_score(s.words, entry.avg_word_len)` (average word length stays a
      text property: a slice's vocabulary is its text's, and per-slice rescanning
      costs a whole corpus pass). TUI: `every_mode_windows_the_text_it_loads`,
      `cold_pick_repeats_from_the_same_seed` (the legacy bit-identical-sampler
      premise is gone: the dart now flies at slices),
      `the_window_row_recuts_the_current_text`.
- [ ] M3: `Candidate.shape`, `Prefs`, `set_prefs`, additive
      `selection_weights`, `Terms`, new `dominant_factor`. Verify
      `cargo test -p typetrainer-stats` (rewrite `cold_start_metric_…`,
      `gain_boost_…`, `dominant_factor_…`; add
      `requirement_miss_is_crushing_but_never_zero`,
      `off_rows_reproduce_the_cold_uniform_pick`,
      `each_layer_normalizes_over_its_own_max`,
      `model_rows_off_skip_the_kernel_fit`).
- [ ] M3: release benches unchanged in budget — `timeout 300 nix develop -c
      cargo bench -p typetrainer-stats --bench recommender -- <name>
      --exact` (band ≤ 5 ms, full corpus ≤ 50 ms), plus the new
      preference-only path (expect well under the band budget).
- [x] M4: `Overlay::Reco`, `Draft { window_words, cfg, row }`, `on_reco_key`,
      `commit_config` (re-cuts the current text through `load_entry`, so the
      window row shows on screen at once; the criteria take effect at the next
      pick). Update `app/tests.rs` (overlay key walk, `g` dial tests removed).
- [x] M4: `ui.rs` panel + summary line + footer hints; `TestBackend` tests for
      row labels, cursor and weight names (the why-line label test lands with
      M3, which is what names the rows there).
- [ ] M5: `persist::config_path`/`load_config`/`save_config` + tests (missing,
      corrupt, partial, round-trip), `main.rs` wiring, `app.config_dirty`.
- [ ] M5: `doc/recommendation-config.md` (the five rows, the math, the weights,
      retuning), `doc/README.md` index, in-app help lines, `practice-stats.md`
      pointer that its slider section is superseded, backlog entry.
- [ ] Gate: `nix develop -c cargo fmt --all --check`; `clippy --workspace
      --all-targets -- -D warnings`; `test --workspace`; `nix flake check`.

## Notes / open questions

- **Interim state (M1 + M4 landed, M2/M3 not yet)**: the config screen edits and
  applies all five rows, but only three do anything yet — `length`/`difficulty`
  weight the pick through `shape_score` (multiplicatively, the old slider's
  slot) and `weakness` is `Kernel::set_gain`. `speed` and `novelty` show their
  weights and take effect when M3 makes the metric additive. Nothing is wired
  to disk until M5, so a configuration lives for one run.

- **Measured cost of always cutting (2026-12-16, release bench)**: the built-in
      corpus (103 texts, 634 paragraphs) offers **944 whole-mode runs** at the
      60-word budget — about 4 ms per pick at the ~4 µs/candidate the scorer pays.
      `score_slices_whole_corpus` (103 texts × 6 000 chars, 8 843 candidates) is
      **37 ms**, inside the 50 ms full-corpus budget with ~25 % headroom; the band
      bench stays at 2 ms of its 5 ms. So the built-in corpus is comfortable and a
      ~10× larger `--texts` dir is what would need the per-text run cap below.
- **Slice-uniform sampling is the price of always cutting**: with every row off
  a text offering 40 runs is 40× as likely as one offering a single run. Time
  mode already worked that way; whole mode now joins it. `novelty` and `cool`
  damp it in practice — if it still reads as repetition, normalize each text by
  its candidate count (the `1/n` idea noted in `practice-stats.md`). Measure
  before changing it.
- Whole-mode slicing multiplies the candidate count, so the M3 bench is the
  gate on it: if the full-corpus pick breaks 50 ms, bound the runs kept per
  text (closest to the budget first) rather than loosening the budget.
- In time mode the length row measures the **slice** (a paragraph run inside
  the band), not the whole text — deliberate: it is what gets practiced.
- `requirement = 2.5` is a reasoned number, not a fitted one. After the owner's
  feel-check: if a requirement miss still wins a pick, raise it; if a wanted
  text never appears, the falloff `span` is too narrow, not the weight.
- `↑/↓` on the three model rows is their *only* control (no target to move);
  if that feels dead, the alternative is letting `←/→` nudge a target on the
  weakness row ("how much exposure do I want"), which needs a normalized
  model scale — deliberately not v1.
- The why-line can now read `length · rank 3/412`; if `settling` disappears
  behind a strong shape term in practice, `cool` may want to move outside the
  parentheses as `cool^w` — later, with logs.
