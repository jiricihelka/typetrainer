# agents/ — working docs index

Everything an agent should know that is *not* code. Keep files about one
screen long; start a new file instead of growing one, and index it here.

- [`design.md`](design.md) — product goals, architecture, key map, roadmap,
  open questions. Read before implementing any feature.
- [`nix.md`](nix.md) — flake outputs, toolchain, the dependency/hash workflow,
  input updates. Read before touching `flake.nix` or Rust dependencies.
- [`notes-nixfmt.md`](notes-nixfmt.md) — bare `nix fmt` is broken on this
  toolchain; pass explicit file paths.

Conventions:

- After a non-obvious fix, write a short note here (`notes-<topic>.md`) and
  index it above — the next session must not rediscover it.
- AGENTS.md is the charter; if it and a doc here disagree, the doc wins — fix
  AGENTS.md.
