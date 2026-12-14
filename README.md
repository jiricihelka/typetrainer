# typetrainer

A TUI typing-practice trainer written in Rust: type the shown text and watch
wpm, accuracy and time live.

## Run

```sh
nix run .#typetrainer
```

## Develop

```sh
nix develop                 # pinned nightly rust, clippy, rustfmt, rust-analyzer
cargo run -p typetrainer-tui   # the TUI needs a real terminal
cargo test --workspace
nix flake check                # fmt + clippy + build (the CI)
```

Plain cargo works too with a rustup toolchain (pinned by
`rust-toolchain.toml`) and a working `cc` — the flake is optional, just
pinned.

## Keys

Type to practice · `Backspace` retries the previous char · `Tab` restarts ·
`Esc` / `Ctrl-C` quits.

## Layout

`crates/typetrainer-core` — pure practice engine (tested) ·
`crates/typetrainer-tui` — event loop, state, rendering.
Details: [`doc/architecture.md`](doc/architecture.md).

Contributors and AI agents: start at [`AGENTS.md`](AGENTS.md); working memory
in [`agents/`](agents/README.md).
