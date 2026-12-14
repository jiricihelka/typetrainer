# Decisions log

Newest last. One short entry per decision: date, what, why.

## 2026-12-15 — Workspace layout (mtw-style)

Split into `typetrainer-core` (pure logic: sessions, scoring, texts) and
`typetrainer-tui` (binary `typetrainer`: loop, state, rendering). Chosen so
domain logic is testable without a terminal and the UI stays a thin layer.
Deps flow one way only. Rules ported from `../mtw` (style) and `../mdt`
(inspiration) per owner instruction.

## 2026-12-15 — Nightly toolchain, pinned in one place

`rust-toolchain.toml` is the single source of truth: rustup honors it
outside Nix; the flake reads the same file via
`rust-bin.fromRustupToolchainFile`. Nightly is used for rustfmt options
(`group_imports`, `imports_granularity`) — not for language features;
prefer stable-compatible code (mdt rule).

## 2026-12-15 — rust-version = 1.88

ratatui 0.30 requires Rust 1.88. Also matters for the MSRV-aware resolver:
with a lower value cargo locks older transitive deps.

## 2026-12-15 — No direct crossterm dependency

ratatui 0.30 splits backends (`ratatui-crossterm`) and re-exports the crate
as `ratatui::crossterm`; a separately declared crossterm would desync.

## 2026-12-15 — Rules live inline in AGENTS.md

Owner decision (2026-12-15, question round): full workflow/git/commit rules
in AGENTS.md itself (mtw pattern) rather than a brief charter + rules doc;
`agents/` is memory only (notes/plans/todos), human docs go to `doc/`,
end-user help lives in-app. Supersedes the init-era `agents/design.md` +
`agents/nix.md` layout (content moved to `doc/architecture.md` and
`notes/nix-workflow.md`).

## 2026-12-15 — Dependency policy: propose + justify (mtw)

New deps are proposed and justified during planning (what/why-not-hand-roll/
size), not gated on per-dep user approval (mdt's stricter rule rejected for
this project).
