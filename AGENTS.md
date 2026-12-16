# AGENTS.md — typetrainer

`typetrainer` is a TUI typing-practice application built as a Rust Cargo
workspace with Nix for reproducible dev/build/CI.

## Stack

- Rust **nightly** (pinned in `rust-toolchain.toml`), edition **2024**
- **ratatui 0.30** with crossterm for the TUI
- Nix flake: dev shell, package, and checks (`nix flake check` = CI)
- `rustfmt.toml` uses nightly-only options (`group_imports`,
  `imports_granularity`) — always format with the pinned nightly

## Layout

- `crates/typetrainer-core` — pure domain logic: practice sessions, scoring,
  built-in texts. No UI, no I/O, no ratatui. Unit test everything here.
- `crates/typetrainer-tui` — binary `typetrainer`: event loop, app state,
  ratatui rendering. Calls into `typetrainer-core` for state and rules.

Dependencies flow one way: `typetrainer-tui -> typetrainer-core`. Keep UI
out of core and business rules out of the TUI. Core stays clock-free inside
its math (rates take `elapsed_secs` as input) so scoring is unit-testable.

## Commands

Use the Nix dev shell (`nix develop`) unless you know a working rustup/cargo
is installed — **this host has neither rust nor `cc` on PATH**:

```sh
nix develop -c cargo check --workspace         # type check
nix develop -c cargo clippy --workspace --all-targets -- -D warnings
nix develop -c cargo fmt --all                 # format (nightly rustfmt)
nix develop -c cargo test --workspace          # unit tests
nix develop -c cargo run -p typetrainer-tui    # run the TUI
```

CI is `nix flake check`, which runs fmt, clippy (`-D warnings`) and the
package build (including its tests) on every default system. Run it before
considering work done.

- `nix build .#typetrainer` / `nix run .#typetrainer` — packaged binary

Single tests: `cargo test -p typetrainer-core <name>`, add `-- --exact` for
an exact path or `-- --nocapture` to see output.

## Conventions

- Lints come from `[workspace.lints]` in the root `Cargo.toml`:
  `unsafe_code = forbid`, `missing_docs = warn`, `unwrap_used = warn`,
  clippy `all` + `pedantic` as warnings (CI promotes them with
  `-D warnings`). Every public item needs a doc comment.
- **Fix warnings, never silence them.** If an `#[allow(...)]` is truly
  unavoidable, justify it in a comment.
- Do **not** add `crossterm` as a direct dependency — use the re-export
  `ratatui::crossterm` (ratatui 0.30 splits backends into `ratatui-crossterm`
  and re-exports the crate; a separate version would desync).
- ratatui 0.30 API notes: `ratatui::run` / `try_init` / `try_restore` manage
  the terminal; `DefaultTerminal` is the terminal type; backends live in
  `ratatui::backend`; there is no `ratatui::Result` — return `std::io::Result`.

## Dependencies

- Dependencies may be added freely, but **every new dependency is proposed
  and justified during the planning phase** (what it solves, why not
  hand-roll it, maintenance/size concerns) before first use. Trivial-fix
  branches: justify in the scope conversation instead.
- **All versions live in `[workspace.dependencies]`** in the root
  `Cargo.toml` — crates use `.workspace = true` and never declare versions
  themselves.
- A dependency needing native system libraries also goes into the flake's
  `buildInputs`/`nativeBuildInputs`.
- After dependency changes: update `Cargo.lock` and refresh the flake's
  `cargoHash` in the same commit (see "Cargo.lock / flake hash").

## Cargo.lock / flake hash

The flake's `cargoHash` is derived from `Cargo.lock`. After changing
dependencies:

1. Update the lockfile: `nix develop -c cargo generate-lockfile` (or any
   `cargo` build command).
2. Refresh the hash: set `cargoHash` to a bogus value, run
   `nix build .#typetrainer`, copy the "wanted: sha256-..." from the error
   into `flake.nix`, and build once more to confirm.

New top-level dirs must also be added to the flake's `src` regex or they
won't build.

## Testing

- Logic tests live in the owning crate (`typetrainer-core` in particular).
  Module unit tests go in a sibling `tests.rs` wired with
  `#[cfg(test)] mod tests;`; prefer doc examples for small public APIs;
  integration tests go in the crate's `tests/` dir.
- UI tests use `ratatui::backend::TestBackend` — render into a fixed-size
  buffer, assert on cell symbols.
- Render fixtures must include multi-paragraph (blank-line) and otherwise
  scrolled content — single-line fixtures hid a range-arithmetic panic
  that crashed the whole TUI on every real text (text-corpus manual run,
  2026-12-15).

## Development workflow

Feature work (any non-trivial feature, bug fix, or update) runs in three
phases. Trivial fixes (typos, tiny obvious bugs) may skip straight to
phase 2 + 3 on a `fix/` branch — but **ask the user first** (question tool)
before skipping; "trivial" is never assumed.

1. **Scope — interactive, no file writes.** Use the question tool to agree
   with the user on the feature's general scope, its kebab-case name, and a
   rough development timeline (milestones). Nothing is created until the
   basics are agreed.
2. **Branch + planning — interactive, usually a few commits.** Create a
   branch from `main`: `feat/<name>` or `fix/<name>`. Write the thorough
   implementation plan to `agents/plans/<name>.md` (template in
   `agents/plans/`, add it to `agents/README.md`) and commit it on the
   branch. The plan opens with a **milestone status table** (agreed
   timeline) which is kept updated through implementation. **All
   architecture decisions are made in this phase** — interfaces, crate
   placement, data shapes, test strategy. Iterate with the user; commit
   plan revisions.
3. **Implementation — autonomous, non-interactive.** Clarify anything left
   with the question tool *before* starting, then work without asking
   further questions until the requirements are met. Default definition of
   done: the feature is implemented and all relevant tests pass; leave the
   tree green (`cargo test --workspace`, clippy and `nix flake check`).

When done: **leave the branch in place for the user to review and merge** —
report a summary of commits and any follow-ups into
`agents/todos/backlog.md`. After the feature is merged (a later session),
the plan moves to `agents/notes/` as a log entry and the index is updated.

### Git rules (hard constraints, scoped to feature workflow)

These bind everything done *within* the three-phase feature workflow:

- Allowed: creating feature branches; committing on them; syncing a
  feature branch with moved-up `main` (`rebase`/`merge` main **into** it).
- **Forbidden: merging a feature branch anywhere, committing to `main`,
  and pushing.**
- Changes you ask for ad hoc outside the feature workflow (policy/docs
  tweaks like this section, repo maintenance) follow your direct
  instructions — they may land on `main`.

### Commit style

- Commit messages are short — a single concise summary line, no long
  bodies. Information that should survive belongs in repo files (code,
  `agents/notes/`, plans), not in commit messages.

## Documentation

- **Developer-facing**: rustdoc doc comments (required by `missing_docs`)
  plus longer-form material in `./doc/` (start at `doc/README.md`).
- **Human-facing** (architecture, guides): also `./doc/`.
- **Agent files**: always `./agents/` — nothing agent-related outside it
  (the root `AGENTS.md` is the entry pointer; the `agents/README.md` index
  covers the rest).
- **End-user documentation**: lives inside the application itself —
  footer hints, help screens (e.g. a `?` overlay in the TUI). Keep
  user-facing help in-app, not in markdown.

## Persistent state — `agents/`

`agents/` holds agent working memory: notes, plans, todos. Always start at
`agents/README.md` and open only the entries you need — files there are kept
small (~50 lines) and split by topic so they can be read cheaply. Group
growing topics into `notes/<topic>/` sub-directories each with their own
index, leaving a single pointer entry in the top-level index. When you make
a non-obvious decision, learn a gotcha, or finish a todo: update the
relevant file and the index. The index tracks per-note usefulness: bump a
note's `Uses` count and `Last useful` date only when it actually taught you
something relevant, never merely because you opened it. Nothing in
`agents/` is load-bearing for the build.

## Definition of done

```sh
nix develop -c cargo fmt --all --check
nix develop -c cargo clippy --workspace --all-targets -- -D warnings
nix develop -c cargo test --workspace
nix flake check
```

All must pass before a change is complete; there is no external CI, the
gate is on the author.

## Gotchas

- **Never spawn subagents** (owner directive 2026-12-15, restated
  2026-12-16 — see `agents/notes/decisions.md`). This workspace talks to a
  self-hosted inference server with **one LLM slot**, and prompt-prefix
  caching is **not shared across a switch** — a child session adds no
  capacity, it queues, and every switch re-prefills from cold. Work inline.
  The cost model that follows: writes ~70 tok/s (the real bottleneck — keep
  replies and tool payloads small), cold reads ~2000 tok/s, the prefix
  cache stays warm *inside one session* so appending context is cheap, and
  the window holds **256k** so never dump what you will not use. Put
  parallelism on the **host**: batch independent `grep`/`read`/`cargo`/`nix`
  calls in one turn and let them run concurrently. An idle server is waste.

- **Always pass an explicit timeout to shell commands, including background
  jobs** (they default to no timeout). A hung build/test blocks the whole
  machine's nix daemon and the user has to kill it. If a run times out,
  diagnose the hang — don't just re-run it longer.
- The TUI needs a real terminal: `typetrainer` run from a captured pipe
  panics in `ratatui::init` ("No such device or address") by contract. Do
  not drive the UI from an agent shell — verify with
  `check`/`clippy`/`test`/`TestBackend`.
- `rust-toolchain.toml` is only honored by rustup-based setups outside Nix;
  inside the flake the toolchain comes from the same file via
  `rust-bin.fromRustupToolchainFile`, so both stay in sync.
- Bare `nix fmt` is broken on this toolchain — pass file paths explicitly
  (`agents/notes/nixfmt.md`).
