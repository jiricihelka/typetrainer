# Plan: Source selection and per-kind recommendations

Status: done 2026-12-18 — all five milestones on `feat/source-selection`,
awaiting owner review + merge (move to `notes/` after merging)
Created: 2026-12-16

## Goal

You choose which texts may be offered — languages and categories, from a tab —
and the criteria are tuned **per kind**, so "longer" and "harder" and "what I
mistype" mean one thing for standard-English prose and another for code.
Ends the state where `app.filter` exists but nothing in the app can change it.

## Milestones

| # | Milestone | Status |
| --- | --- | --- |
| 1 | Core: `Corpus::languages()` / `Corpus::categories()` (sorted, with counts) and `Kind` (prose · code) derived from metadata | done |
| 2 | Sources tab: multi-select chips over languages and categories, writes the pool filter, persisted with the criteria | done |
| 3 | Per-kind profiles: `RecoConfig` holds one row set per kind, each candidate scored against its own kind's profile, per-term normalization within kind, file format v2 with v1 read | done |
| 4 | Config screen: a prose · code switch, the row set retargeted to it, screenshots of both | done |
| 5 | Test sweep, `doc/recommendation-config.md` rewrite for two profiles, backlog and index, gate | done |

## Context

The corpus is `category/language/name` on disk and 108 entries ship
(103 text files): `algorithms` in `bash`, `c`, `javascript`, `python`, `rust`
(one text each), then English `books` 13, `songs` 62, `poetry` 6,
`encyclopedic-entries` 6, `letters` 4, `recipes` 4, `speeches` 4,
`tech-docs` 4. `Metadata.language` is already documented as "ISO 639-1 code
(prose) or programming language name (code)" (`corpus.rs:38`), so a language
list mixes natural and programming languages and must be grouped, not sorted
flat.

`Filter { categories, languages, include, exclude }` (`select.rs`) is built
once from the CLI (`cli.rs::filter`) and read once (`app.rs:464`); no key
handler ever writes it, and `Corpus` has no accessor for the values it could
hold. So M1+M2 are mostly wiring plus a picker that behaves.

Measured over the shipped files (2026-12-16, whitespace-split): mean word
length **4.78 in code, 4.37 in prose** — nearly the same. The reason code
needs its own recommendation is therefore *not* the length target: it is that
code fails on different situations (brackets, `->`, `::`, `;`, indentation,
camelCase) while prose fails on letter digraphs, and a single pooled
`difficulty`/`weakness`/`speed` normalization lets 62 English song texts set
the scale that 5 code texts are then scored against. Per-kind normalization
inside the pool (the same trick the model rows already use over their own max)
is what makes `preference` mean the same thing in both.

The saved file today is `{"v":1, length:{weight,target}, …}` written by
`RecoConfig::to_json` in core (see `doc/recommendation-config.md` and the
codec-placement decision in `notes/decisions.md`): codecs stay with the domain
type, `serde` stays out of `typetrainer-tui`, so the TUI only reads and writes
bytes.

## Dependencies

None. `serde`/`serde_json` are already core dependencies; no flake change, no
`Cargo.lock`/`cargoHash` touch.

## Steps

- [x] M1: `Kind` in `corpus.rs` — `Prose | Code`, derived from the metadata
      with a documented rule, `Metadata::kind()`; `Corpus::languages()` and
      `Corpus::categories()` returning `(value, count)` sorted by count then
      name. Table-driven unit tests, including `tech-docs/en/css-selectors`
      (a CSS reference in a prose category) so the rule is pinned.
- [x] M1: verification — `cargo test -p typetrainer-core kind` and a doc
      example on `Metadata::kind`.
- [x] M2: the sources tab UI in the configuration overlay: chip rows for
      languages and categories, `space`/`enter` toggles, `a` for all, a live
      `41 of 108 texts` read-out; empty selection means "all" exactly as the
      CLI flags do today.
- [x] M2: the selection writes `app.filter` and is persisted in the same file
      as the criteria (`sources` section, tolerant load, `esc` still applies
      and saves once). CLI flags seed the selection at startup and never
      fight the tab afterwards.
- [x] M2: tests — toggling narrows the pool, empty means all, the pool
      survives a restart through the file, `pick_candidate` never sees a text
      outside the selection (and never an empty pool: falling back to all with
      a footer note beats offering nothing, matching the "nothing is excluded"
      philosophy one level up).
- [x] M3: `RecoConfig { prose, code }` (a `Kind → RowSet` map), scoring in
      `selection_weights` takes each candidate's kind, per-term normalization
      per kind; the why-line names the kind when both kinds are in the pool
      (`code · weakness · rank 3/5`).
- [x] M3: file format v2 — `{"v":2,"profiles":{"prose":{…},"code":{…}},
      "sources":{…}}`, and a v1 file loads as prose = its rows, code = the
      built-in defaults. Tests: v2 round-trip, v1 migration, an unknown `v`
      ignored, a half file half-applied.
- [x] M4: the prose · code switch (a key, not a mouse-only affordance), with
      the row labels reading the same in both; screenshots of both profiles
      through the pipeline from `plans/ui-modern.md` M1.
- [x] M5: `doc/recommendation-config.md` gains the sources tab and the two
      profiles (and says plainly why code needs its own), `doc/architecture.md`
      key map, `agents/todos/backlog.md`, index entries, then
      `cargo fmt --all --check` · `clippy --workspace --all-targets
      -D warnings` · `test --workspace` · `nix flake check`.

## Notes / open questions

- The `Kind` rule is a data question, not a code question. **Decided
  2026-12-16 (owner): `tech-docs/en/css-selectors` stays prose** — you read it
  like English. So the rule is exactly: `Code` when the category is
  `algorithms` **or** the language is not a natural language (`en` today),
  with `tags` kept as the documented escape hatch for anything ambiguous
  later. No content sniffing.
- Only 5 code texts ship. Two profiles are the right shape before the corpus
  grows, but the recommender cannot tell them apart *yet* with any statistics —
  per-kind normalization is arithmetic over the pool, not a learned prior, so
  this stays honest. Corpus growth for `code` is a separate, larger item
  already implied by the backlog's corpus line.
- Out of scope here, from the same todo file: the history tab and the
  text → slice tree tab under "Next features".
- If the sources tab and the criteria end up fighting for one screen, the tab
  shell from `plans/ui-modern.md` M3 is what makes room — do not stack another
  overlay.
