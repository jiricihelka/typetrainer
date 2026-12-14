# AGENTS.md — typetrainer

TUI typing-practice trainer written in Rust. This file holds only the
always-needed charter; details live in `agents/` — index: `agents/README.md`.

## Commands

```sh
nix develop                            # dev shell — this host has NO system rust or cc
cargo build | run | test               # inside the dev shell
cargo fmt --all && cargo clippy --all-targets -- -D warnings   # the gate, every commit
nix build                              # release binary → ./result/bin/typetrainer
nix flake check && nix fmt flake.nix  # flake gate, when flake.nix/Cargo.* changed
                                      # (pass files to fmt — bare `nix fmt` broken, agents/notes-nixfmt.md)
```

## Rules

- fmt + clippy clean + tests green = allowed to commit. Never push.
- Keep `src/engine.rs` pure: no terminal I/O, no clock inside the math
  (elapsed time flows in / is read only at the boundary), so it stays unit-testable.
- `unsafe_code = forbid`, `unwrap_used` warns — both set in `Cargo.toml [lints]`.
- Dependency changes move `Cargo.toml`, `Cargo.lock` and the flake `cargoHash`
  in one commit (procedure: `agents/nix.md`).
- New top-level dirs must be added to the flake's `src` regex or they won't build.

## Layout

`main.rs` entry + event loop · `app.rs` state + key routing · `engine.rs` pure
practice logic (tested) · `ui.rs` stateless rendering · `data.rs` embedded texts.
Product/architecture: `agents/design.md`.
