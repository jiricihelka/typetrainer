# ratatui 0.30 API gotchas (learned while scaffolding, 2026-12-15)

- Terminal lifecycle: `ratatui::run(closure)` (or `init()`/`restore()`,
  `try_init()`) installs raw mode + alt screen + a restoring panic hook.
  Terminal type: `ratatui::DefaultTerminal`.
- **No `ratatui::Result`** — return `std::io::Result<()>`.
- Backend types moved out of the root: `Backend`, `CrosstermBackend`,
  `TestBackend` live in `ratatui::backend`.
- crossterm is re-exported as `ratatui::crossterm` — do not add a direct
  crossterm dependency (would desync from `ratatui-crossterm`).
- `Frame::area()` replaces the old `size()`; popup pattern:
  `Layout::vertical([Fill(1), Length(h), Fill(1)])` then horizontal.
- Running without a TTY panics in `init` ("No such device or address") —
  expected contract, see AGENTS.md Gotchas.
- `Bordered`-style widgets: `Block::default().borders(Borders::ALL)` still
  works in 0.30.2 despite newer builder hints.
