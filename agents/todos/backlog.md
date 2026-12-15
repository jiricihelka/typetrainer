# Backlog

Format: `- [ ] item` — check off when done, add date when finished.

## Roadmap (scoped 2026-12-15, see decisions.md)

- [ ] `feat/text-corpus` — corpus format + loader, trials (whole/time,
  paragraph windows), set + probabilistic slider filters, bundled English
  corpus — implemented on the branch (all milestones), awaiting owner
  review + manual TUI run; plan: `plans/text-corpus.md`
- [ ] `feat/run-stats` — per-word / leading-3 / trailing-1 / per-key
  mistakes+speed stats, record & learn switches, JSON store under XDG
- [ ] `feat/recommender` — next-text scoring from the stats axes above,
  blended with filter probabilities
- [ ] Corpus growth: English pass done — 108 texts across 9 categories with
  a lint gate (milestone 6 + song drops incl. modern CC lyrics,
  2026-12-15); remaining: more
  languages (format is ready; content-only work), more code languages under
  `algorithms/`, continued growth for the recommender pool

## Product

- [ ] In-app user help: `?` help overlay grows with each feature (policy:
  user help lives in-app, see AGENTS.md "Documentation")
- [ ] No-repeat trial sampling (Typre-style bag) if repetition annoys in
  practice — see plans/text-corpus.md notes
- [ ] Themes / config file (TOML) once settings exist worth persisting
- [ ] Command palette (keyboard-first config, monkeytype-style)

## Engineering

- [ ] UI tests with `ratatui::backend::TestBackend` (render fixed buffer,
  assert cells) — pattern set in plans/text-corpus.md step 3.2
- [ ] Add `LICENSE` (repo currently has none) and set `meta.license` in flake
- [ ] Consider a CI workflow that only runs `nix flake check`
- [ ] Cross-check other systems occasionally: `nix flake check --all-systems`

## Done

- [x] Timed vs whole-text mode decision → both, as trial modes (2026-12-15)
- [x] Text selection story → corpus filters (2026-12-15)
- [x] Word-list generation mode → dropped, real texts only (2026-12-15)
