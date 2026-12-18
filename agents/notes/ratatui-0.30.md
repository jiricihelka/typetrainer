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
- Mouse capture is the crossterm **commands** `EnableMouseCapture` /
  `DisableMouseCapture` (`ExecutableCommand::execute` on stdout) — the old
  `event::enable_mouse_capture(flags)` free function is gone in the 0.29
  crossterm ratatui 0.30 re-exports (stats tab M4, 2026-12-18).
- `GraphType` has no `Point` — scatter plotting is `GraphType::Scatter`
  (the old `Point` variant is renamed; stats tab year chart, 2026-12-18).
- A `Chart` draws no legend unless a `Dataset` is `.name`d — the house
  style is to leave them unnamed and put what the series are in the
  `Block` title, so nothing floats over the plot.
- Dimming an already-drawn region: there is no buffer-wide style op —
  loop `Buffer::cell_mut(Position::new(x, y))` and patch non-blank cells
  (`cell.symbol() != " "`); `Buffer::area()` returns `&Rect` in 0.30,
  so deref it before passing (stats tab M12, 2026-12-18).
