# Backlog

Format: `- [ ] item` — check off when done, add date when finished.

## Product

- [ ] Text selection: multiple built-in texts + picking one (`Tab` cycles
  today only within a session; needs CLI args / keys)
- [ ] Timed mode (fixed 30/60 s) vs text-complete mode — decide, then build
- [ ] Word-list mode (generated drills) and difficulty presets
- [ ] Persistence of results (JSON under `$XDG_DATA_HOME/typetrainer`)
- [ ] In-app user help: `?` help overlay / tooltips instead of external
  user docs (policy set 2026-12-15, see AGENTS.md "Documentation")
- [ ] Per-key statistics and lessons (home row …)

## Engineering

- [ ] UI tests with `ratatui::backend::TestBackend` (render fixed buffer,
  assert cells) — none exist yet
- [ ] Add `LICENSE` (repo currently has none) and set `meta.license` in flake
- [ ] Consider a CI workflow that only runs `nix flake check`
- [ ] Cross-check other systems occasionally: `nix flake check --all-systems`
