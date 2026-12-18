# practice-stats — the reduction and its tuning protocol

The weakness model reduces every keystroke context to a *situation*
(`identify`), compares situations with a cheap kernel (`sim`), and turns
history into selection pressure. What `identify` collapses, `sim` can
never separate — the reduction is the model's fidelity ceiling, so
changing it is the main tuning move, and it is measured, not guessed
(the full design rationale lives in `../agents/plans/practice-stats.md`).

## The v1 decision (lab, 2026-12-16)

`identify` = **digraphs**: lowercased predecessor (∅ at word/line start)
+ case-sensitive target. `sim` = scaled one-hot digraph kernel at
`kbd_weight 0` (same digraph 1 · same target ⅔ · same prev ⅓ · else 0;
keyboard dims ride the same dot, scaled by `kbd_weight`).

Planted-weakness lab (12 texts × 1500 chars, 40 000 keystrokes, 8 weak
digraphs, top-k = 5, seed 0x5EED — reproducible):

```sh
cargo run -p typetrainer-stats --example reduction_lab
cargo test -p typetrainer-stats reduction_lab -- --ignored --nocapture  # 4 seeds
```

| reduction | n_sit | precision | coverage | coherence | fit_sims |
| --- | --- | --- | --- | --- | --- |
| target-only | 46 | 0.630 | 0.785 | 12.0 | 453 |
| lowered-digraph | 135 | 1.000 | 0.900 | 16.9 | 16 |
| finger-pair | 57 | 0.839 | 0.823 | 7.0 | 244 |
| **digraph (v1)** | **154** | **1.000** | **0.862** | **17.6** | **0** |
| digraph+kbd0.5 | 154 | 1.000 | 0.862 | 3.3 | 0 |

Columns: `precision` = planted share of top-k score mass; `coverage` =
planted mass found in top-k; `n_sit` = distinct situations over the
corpus (array/clustering budget — with 40k events, v1 averages ≈260
events per situation, well above the density target of 30);
`coherence` = intra-bucket mean `sim` / global mean (singleton buckets
are trivially coherent); `fit_sims` = pairwise `sim` calls an exact fit
faces (0 for the exact reduction: nothing is merged).

**Decision: digraph at `kbd_weight` 0.** Stable across the four sweep
seeds (precision 1.0, coverage 0.85–0.90). Rejected, with reasons:

- **target-only** — precision collapses (0.56–0.65): clean contexts
  sharing a target's letter inherit its weakness.
- **lowered-digraph** — ties v1 on the synthetic corpus *because the
  generator capitalizes only sentence starts*, so case never co-occurs
  in a digraph position. Real prose will separate them; case-blindness
  is a real loss (`T|his` ≠ `t|his` physically). Re-test on real logs.
- **finger-pair** — blind to letters and word start; smears all contexts
  of a finger into one bucket (precision 0.81–0.85).
- **digraph+kbd0.5** — identical buckets, but the keyboard dims raise
  `sim` of unrelated pairs (coherence 17.6 → 3.3): physical priors
  blur the digraph structure the data actually shows. Keep the knob;
  let real logs decide whether it deserves weight.
- **trigraph** — deferred, not rejected: one `Situation` holds a single
  predecessor, so a third context char is a type revision (bump the
  model version — see the protocol below), not a knob.

Ready but unused in v1: the context also carries `index_in_word`
(0-based, `None` on whitespace), so a word-length aware reduction —
first/last letter, position from either end, word length as horizon —
is an `identify` change with no schema change. Try it if real logs show
weakness concentrated at word starts or endings rather than on letters.

Cost contracts (release benches, `cargo bench -p typetrainer-stats
--bench recommender`): `identify` 1.7 ms per corpus pass (allowed slow —
precomputed at startup), `sim` ≈ 76 ns per dot, selection 2.2 ms for one
text's band and 3.4 ms for 24 texts (budgets ≤ 5 ms / ≤ 50 ms).

## Post-merge tuning protocol

Real-history validation is deliberately *after* merge: the model is
**recomputed on load** — the attempt store keeps raw key events, never
situation ids — so bumping an `identify`/`sim` version costs no schema
change and no migration. The loop:

1. **Accumulate** normal practice sessions (the store grows
   automatically in the data dir; `$TYPETRAINER_ROOT` relocates the
   whole layout, `$TYPETRAINER_HISTORY_DIR` the store alone,
   `-p <name>` isolates a whole practice dataset).
2. **Export the feed**: `typetrainer --stats-lab ~/feed.jsonl` writes
   the full attempt log plus the *content* of every referenced text
   (so the rerun never depends on the corpus being unchanged) and
   exits; gone texts are reported but their lines kept.
3. **Rerun the lab against the feed**: `typetrainer_stats::reduction_lab`
   exposes `encode_feed`/`parse_feed`; mix the real digraph stream (the
   embedded texts + the real keystroke frequencies from the attempts)
   into the lab's usage model — `LabConfig` takes seed/sizes, and the
   example in `crates/typetrainer-stats/examples/reduction_lab.rs` is
   the template to extend.
4. **Revise** the plan (`agents/plans/practice-stats.md`): record the
   table, the decision, and the version bump. A revision is a new
   `identify`/`sim` code path; histories re-score themselves on next
   load. Tunables that do not change the *space* (decay τ, gains,
   `kbd_weight`) need no bump at all.
5. **Feel-check** after every merge window: does the `weakness` row of the
   configuration screen (`f`) change picks noticeably, does the why-line read
   true, do the weakest spots match felt difficulty? A table that wins while
   the UX lies is wrong — trust the feel, reopen the plan.

## Superseded since

The user-facing half of the plan — `Slider` ranges over text length and
difficulty, plus the `g` drive dial — is replaced by
[`recommendation-config.md`](recommendation-config.md): five weighted
criteria (`off · advice · preference · requirement`) added onto one metric
instead of multiplying a slider weight, an additive `weakness`/`speed`/
`novelty` share of the same sum, and every text cut into slices so the
criteria score the run you are offered. The `identify`/`sim` reduction above,
its lab table and this tuning protocol are unaffected.
