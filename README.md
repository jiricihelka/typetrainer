# typetrainer

A TUI typing-practice trainer written in Rust: type the shown text and watch
wpm, accuracy and time live.

## Run

```sh
nix run .#typetrainer
```

## Develop

```sh
nix develop     # pinned stable rust, clippy, rustfmt, rust-analyzer
cargo run       # the TUI needs a real terminal
cargo test
```

Plain cargo also works with a Rust ≥ 1.85 toolchain and a working `cc` —
the flake is optional, just pinned.

## Keys

Type to practice · `Backspace` retries the previous char · `Tab` restarts ·
`Esc` / `Ctrl-C` quits.

## Layout

`src/main.rs` event loop · `src/app.rs` state · `src/engine.rs` practice
engine (pure, unit-tested) · `src/ui.rs` rendering · `src/data.rs` texts.

Contributors and AI agents: start at [`AGENTS.md`](AGENTS.md); detailed docs
live in [`agents/`](agents/README.md).
