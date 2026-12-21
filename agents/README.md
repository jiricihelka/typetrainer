# agents/ — persistent state index

Machine-friendly scratch space for notes, plans and todos. **Read this file
first**, then open only the entries you need. Keep every file here small
(~50 lines); split by topic instead of growing one file. (This index lives
as `README.md` per the repo owner's preference; it plays the role of mtw's
`agents/INDEX.md`.)

## Rules

- New file → add a one-line entry here (starts at 0 uses).
- Prefer creating a new dated/topic file over appending to old ones.
- **Grouping:** when a topic grows to ~4+ related notes, move them into
  `notes/<topic>/` with its own index (same small-files + usefulness table
  rules); this top-level index keeps a single pointer entry, so it stays
  shallow regardless of note count. Sub-indexes are read only when the
  topic is relevant.
- Mark todo items `[x]` when done; move finished plans to `notes/` as a log.
- Nothing here is load-bearing for the build — it is agent working memory.
- **Usefulness tracking (table below):** increment `Uses` only when the
  note actually taught you something relevant in the moment it was
  consulted — a real finding, not merely being opened; also set `Last
  useful`. Stale notes (0 uses after a long time, or superseded) are
  candidates for deletion or merge.
- If AGENTS.md and a file here disagree, the file wins — fix AGENTS.md.

## Index

| Path | What it is | Uses | Last useful |
| --- | --- | --- | --- |
| `notes/decisions.md` | Log of project decisions (why things are the way they are) | 1 | 2026-12-16 |
| `notes/agent-tooling.md` | Host/tooling gotchas: edit-tool drops long params, use perl; no python; one-LLM-slot cost model | 0 | — |
| `notes/ratatui-0.30.md` | ratatui 0.30 API gotchas learned while scaffolding | 2 | 2026-12-18 |
| `notes/nix-workflow.md` | Practical flake / cargoHash / checks notes; probing a package needs `legacyPackages` | 2 | 2026-12-16 |
| `notes/nixfmt.md` | bare `nix fmt` is broken on this toolchain; pass paths | 1 | 2026-12-15 |
| `notes/rust-gotchas.md` | pinned-nightly traps: no `FRAC_1_E`, the `App` bool budget, doc examples in a bin crate | 0 | — |
| `notes/screenshots.md` | the UI-judgement loop: `tools/screenshots.sh` → PNG → `read`; VHS 2.0 traps; tapes as key-map smoke tests | 2 | 2026-12-20 |
| `notes/corpus-curation.md` | Gutenberg/Bandcamp recipes, hygiene, typography-pass gotchas | 2 | 2026-12-15 |
| `notes/corpus-scaffolding.md` | Why `[Verse 1]`-style lines are banned, the shape-based lint rule, and why code keeps two blank lines | 0 | — |
| `notes/text-corpus.md` | MERGED 2026-12-16: text-corpus plan/log — corpus format, trials, filters, 108-text seed | 0 | — |
| `todos/backlog.md` | Open tasks for the project | 0 | — |
| `plans/recommendation-config.md` | PLAN, 5/5 milestones done on `feat/practice-stats`: the recommendation configuration (5 weighted criteria, additive metric, every text sliced, `recommendation.json`) — awaits owner review/merge | 0 | — |
| `plans/practice-stats.md` | ACTIVE PLAN: `feat/practice-stats` — M1–M4 done, branch awaits review/merge; reduction-lab decision + tuning protocol in `doc/practice-stats.md` | 0 | — |
| `plans/ui-modern.md` | PLAN: VHS screenshot pipeline **done** (M1: `tools/`, 7 tapes, images reviewed); then theme tokens, tab shell, criteria gauges, whole-app restyle | 1 | 2026-12-16 |
| `plans/edit-model.md` | PLAN **done** 2026-12-17 (`feat/practice-stats`): free editing + clean finish — stroke-stack backspace across gaps, no swallowed keys, finish gate, keystroke progress, corpus section tags; the replay property is a test | 1 | 2026-12-17 |
| `notes/source-selection.md` | MERGED 2026-12-18 (PR #2): source-selection plan/log — sources tab chips, per-kind prose/code profiles, config file v2, `k` profile switch | 1 | 2026-12-18 |
| `plans/history-binary.md` | PLAN **done** 2026-12-18 on `feat/history-binary` (3/3): TTH1 binary day-file store, one-shot v1 migration, dedup — awaits owner review/merge | 0 | — |
| `plans/profiles.md` | PLAN **done** 2026-12-18, **merged** (PR #3): `-p/--profile` isolated data+config roots, `$TYPETRAINER_ROOT` layout root, `list-profiles`/`delete-profile`, create-prompt, file-override refusal | 0 | — |
| `notes/improved-statistics.md` | MERGED 2026-12-19 (PR #4): improved-statistics plan/log — Stats tab, EWPM, hand-painted chart, by lang · by type chains, run menu · replay · viewers, named-slice ordering | 1 | 2026-12-19 |
| `notes/named-slices.md` | MERGED 2026-12-20 (PR #5): named-slices plan/log — metadata slice trees (named nodes, char ranges), tree-bound autoslicer (nodes + sibling joins), stats split by named slices with partial (in-slice) wpm/acc, 108-text corpus tree authoring | 0 | — |
| `notes/texts-tab.md` | MERGED 2026-12-20 (PR #5): texts-tab plan/log — texts explorer tab (corpus ▸ Built in ▸ dir tree sidebar, metadata + preview page with tab-wide slice map), stats Go-to crosslinks share the escape stack | 0 | — |
| `notes/improved-config.md` | MERGED 2026-12-21 (PR #6): improved-config plan/log — Recommender/Text-sets config pages + help window, set store gating the pool, Esc quick menu, escape strip, filters dropdown, named profiles, `l` manager, vertical filter lists | 0 | — |
| `plans/improved-ui.md` | DONE, awaiting review+merge: `feat/improved-ui` — cross-section hotkeys (`v` slice map persists, `s`/`t` jumps), run-info page replacing replay, `r` pick-a-range practice, race mode against a saved run | 0 | — |
| `plans/TEMPLATE.md` | Template for new plan files (feature workflow: AGENTS.md) | 0 | — |
