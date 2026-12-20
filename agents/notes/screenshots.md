# Judging the TUI: screenshots, not imagination

2026-12-16, from `plans/ui-modern.md` M1.

**The loop that works**: `nix develop -c bash tools/screenshots.sh` → PNGs in
`target/screenshots/` → `read` the PNG → the model sees the actual screen. The
`read` tool renders images to the model, so an agent can judge layout and
colour instead of guessing from cell dumps. Any UI change should arrive with
fresh images.

Everything about the tool (contract, how to add a tape) is in
`../../tools/README.md`. The traps that are *ours* to remember:

- `vhs` is a **dev-shell** package only; `nix flake check` never touches it and
  `tools/` is deliberately outside the flake's `src` regex.
- Probe nixpkgs availability through `legacyPackages`
  (`notes/nix-workflow.md`) — that mistake almost ruled out the whole pipeline.
- VHS 2.0 removed `Run` and `--out`; `vhs validate` catches parse errors only.
- The tapes type real key sequences, so they double as a crude smoke test of
  the key map: writing tape 07 discovered that `Enter` during a live run is
  swallowed by `on_practice_key` (`app.rs:303`) and that a stray letter at a
  gap vanishes without a trace — both are exactly what `plans/edit-model.md`
  removes. A tape that cannot express a keystroke is a hint the keystroke
  should exist.
- A colour change is **two** images: `02-typing` and `09-ansi-fallback` are the
  same session with and without `COLORTERM`, which is the only way to see the
  ANSI-16 half of `ui/theme.rs`. Read them as a pair (2026-12-17, M2).
- **No Alt chords, no clicks in VHS** (2026-12-19, improved-statistics r5):
  there is no `Key`/`Click` command and `Type "{alt+down}"` types the letters
  literally (the `l` even fires the app's `l` binding). Anything reachable
  only via Alt chords or the mouse is verified by `TestBackend` tests, never
  by a tape; a full syntax list lives in `tools/README.md`.
- **The batch wall is the slowest tape, not serialisation** (2026-12-19,
  measured with `perf`-free timing + per-tape wall logs): 16 tapes at
  `JOBS=nproc` finish in 34 s on 24 cores — exactly `14-drilldown`'s solo
  wall (33.8 s, only 6 s of it CPU). Tapes are real-time recordings, so
  ~2.5 % total CPU is the *expected* profile, and `TypingSpeed` is content
  (it is the wpm the shots display), not overhead. Speed-ups must shorten
  the sleeps/number of keystrokes inside the long tapes. `screenshots.sh`
  now prints the per-tape table (`target/screenshots/timings.txt`) so the
  floor is always named.
- **A fresh instance opens ON the practice tab** (2026-12-19, `16-viewer`
  derailed twice; updated by `improved-config` M4): there `s`/`n`/`f` are
  typed keystrokes. A *finished* run answers `s` itself (straight to
  stats); a *live* one needs `Tab` to config first — `Esc` opens the
  quick menu, which holds `n`/`p`/`m`/`r` plus the shell keys but not
  `s`. And put an anchor `Screenshot` right after the setup that
  positions the dart (`16-dart.png` must read `Fat Dracula · Verse 1`):
  when a shot derails, the anchor says immediately whether the seed moved
  or the keys did.
- **A tape can only show what literal keys can reach** (2026-12-20,
  `improved-config` M4): the Text sets page was Alt-chord-only, so the
  `18-config` tape was un-writable — the fix went into the app
  (`PageUp`/`PageDown` walk the config pages too). A screen a tape
  cannot drive is a missing key binding, not a missing tape feature.
- **Startup prompts are line-buffered** (2026-12-20, `12-profile`): the
  `-p` create-profile prompt is `read_line`, so a tape sends `Type "y"`
  *and* `Enter`; a bare `y` only echoes. Per-tape wiped data dirs hit
  the prompt on every render — that silently broke this tape.
- **The footer right half truncates away** when the left hint row fills
  the line (`pad_line` in `ui.rs`): on the sets page at 1000 px there is
  no room for `app.warning`, so refusal warnings never render on tape
  (`18-default.png`). Backlog: prune hint caps when alerting.
