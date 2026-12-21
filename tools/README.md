# tools/ — developer tooling

Nothing in here ships with the binary: `nix build` never reads this directory
(it is deliberately absent from the flake's `src` regex). Run tools from the
repo root, inside the Nix dev shell.

## `screenshots.sh` — real images of the TUI

```sh
nix develop -c bash tools/screenshots.sh      # -> target/screenshots/*.png
```

Each tape in `tapes/` boots the built binary in a real PTY (VHS), types a
scripted session and writes one PNG. It exists because the UI is a visual
artifact: a `TestBackend` assertion can prove a string is on screen but not
that the screen looks good, and this repo's agent can *look at* a PNG.

The script builds first, then gives **each tape its own wiped data dir**
under `target/screenshots/data/<tape>` via `$XDG_DATA_HOME` — VHS passes its
own environment to the shell it runs, so the app writes its attempt log and
`recommendation.json` there. A recording therefore never reads your real
history, never appends junk to it, and never sees another tape's runs: every
PNG is reproducible on its own. Tapes are independent and render
**concurrently** — one per core by default (`JOBS=n` adapts/throttles;
the count comes from `nproc`), a failing tape prints its VHS log and
fails the script. Afterwards the script prints a per-tape wall-time
table (kept in `target/screenshots/timings.txt`).

**The batch is the slowest tape's wall clock, not CPU.** A tape is a
real-time recording: its seconds are `Sleep` lines and keystrokes typed
at `TypingSpeed`, so with every tape running at once the machine still
looks nearly idle — measured on a 24-core box: 34 s batch wall at ~2.5 %
total CPU, because `14-drilldown` takes 33.8 s of wall for 6 s of CPU
(all other tapes finish under 6 s). Nothing serialises it; making
screenshots faster means shortening that tape's sleeps or its two typed
runs — and a tape's typed runs are *content*: their tempo is the wpm
the screenshots display, so `TypingSpeed` is not overhead to trim.

### The contract a tape obeys

- **Pin the content**: an explicit `--id`, plus `--mode`/`--seconds`/
  `--window-words` where the screen depends on them. No random pick.
- **Pin the canvas**: same `Set Width/Height/FontSize/Padding/Theme` in every
  tape, so two images taken a month apart are comparable.
- **Sleep instead of race**: `Sleep` after start (the app needs ~1 s to draw)
  and after any burst of `Type`, then `Screenshot`.
- **Exit cleanly**: `q` quits from every shell tab (config, stats, texts,
  help) and from the quick menu, but never from practice, where it types.
  A tape therefore ends with a plain `q` on a shell tab, or with `Escape`
  (the quick menu over the run) and then `q` (plan `improved-config`).
- Relative paths (`./target/debug/typetrainer`, `target/screenshots/x.png`)
  because the VHS PTY inherits the script's cwd.
- **A race needs two tempos**: `21-race` records the ghost itself at
  `Set TypingSpeed 320ms`, then races it at the tape's own 60 ms, so the
  lead (bold green ahead, the yellow recording trailing) is visible in
  one frame. `r` on the stats list starts the race at once; `b` from its
  quick menu lands back on that list, which is where the closing `q`
  waits.
- **Judge the fallback too**: `09-ansi-fallback.tape` re-runs the session of
  `02-typing.tape` with `Env COLORTERM ""`, so the same frame exists at both
  colour depths. Read the pair together — a palette change is only reviewed
  once the 16-colour version is legible as well.

### VHS 2.0 syntax, the parts that cost an hour

- **There is no `Run`** and no `--out`. Start the program like a person:
  `Type "./target/debug/typetrainer --id recipes/en/vinaigrette"`, `Enter`.
  Output comes from `Screenshot "<path>"` inside the tape; `-o` is for the
  GIF/video the tapes deliberately do not produce.
- `Screenshot` and `Type` arguments must be **quoted**; unquoted paths fail to
  parse with a confusing `Invalid command:`.
- `Set Theme` takes a **name** (`vhs themes`, e.g. `"Catppuccin Mocha"`). The
  old inline `{background: '#…'}` form no longer parses.
- `Type` types its string **literally**: a `\n` in it is a backslash and an
  `n`, never a newline. Use `Space`/`Enter` commands to cross whitespace.
- Inside typetrainer, `Space` and `Enter` both write a whitespace gap while a run
  is live, but `Enter` also means *next text* on the end screen — so tapes seal
  a line break with `Space` and reserve `Enter` for advancing. One gap is **one**
  keystroke: a whitespace key writes the *whole* whitespace run it sits on, the
  stanza gap's `\n\n` included; a second `Space` is a mistake that shifts the
  rest of the run (`15-slices` burned a render learning this).
- **A fresh instance opens ON the practice tab**, where `s`, `n`, `f` are typed
  keystrokes, not the navigation keys. Nothing crosses tabs from a *live* run
  but `Tab` itself, so a tape walks `Tab` three times (practice → config →
  texts → stats). `s` on a **finished** run's end screen jumps to stats
  scoped to the typed text (`improved-config` round 2 took it away,
  `improved-ui` M1 gave it back), `s` on the Texts tab jumps to stats at the
  highlighted row, and `s` on the Recommender page opens the profile save;
  `v` cycles the slice map everywhere. `Escape` no longer opens config — it
  opens the quick
  menu, which holds `n`/`p`/`m`/`r` and the shell keys but not `s`. A run
  picked with `r` on the Texts page answers that menu with `b` where `n`/`p`
  were, and its end screen's `enter` goes back to the text instead of the
  next pick (`improved-ui` M3, `20-pick`). Wait
  generously after the launch `Enter` before the first key — a render that
  starts while the build tools are still settling gives the app more time to
  paint than the sleep promises.
- **Arrows through `Type` are unreliable**: `Type "Right"` moves the selector,
  but `Type "Down"` / `Type "Down 3"` reach the menu as letters and do nothing
  (verified against a live menu, M13). Where a tape must move a selection,
  prefer the keys the app binds as literals — `j` / `k` walk the run menu,
  `h` / `l` the sidebar tabs. Bare `Down` / `Up` commands do reach the app
  (`20-pick` walks the range picker with them).
- **`Shift+arrow` cannot be sent either**: `Shift+` expects a *character*,
  and `Shift+Down` fails the parse with "Expected shift character, got +"
  (`20-pick`, M3). A second cursor kept on `Shift+↑/↓` is therefore a
  `TestBackend` story; the tape shows only what plain keys can reach.
- **`Alt` chords cannot be sent**: there is no `Key` command, and
  `Type "{alt+down}"` types the letters `{alt+down}` literally (their `l`
  even lands the stats tab on Texts — verified against a live app, M14).
  There is no `Click` either, so the mouse the Stats tab honours is out of
  reach too. Whatever a feature can only do through Alt chords or clicks
  (the sidebar rows' `Alt+↑/↓`) is verified by `TestBackend` tests, not by
  a tape; the tape tells the story with plain literal keys. A screen that
  *should* be taped but only answers Alt chords needs literal keys: the
  config tab's pages walk on `PageUp`/`PageDown` as well as `Alt+↑/↓`
  exactly so `18-config.tape` can reach the Text sets page.
- **`\"` inside `Type` parses only mid-string**: `Type "a\"b"` is fine, but
  a string *starting* with a quote (`Type "\"\"\"doc…"`) fails with a
  cascade of `Invalid command:`. Tapes therefore avoid texts whose first
  characters are quotes — `#!/bin/sh` beats `"""` for a code run (M14).
- `vhs validate <tape>` only parses; a tape can validate and still fail at run
  time (that is how the theme syntax bit us). The real check is the PNG.
- `Env <NAME> <value>` sets the PTY's environment, which the typed command
  inherits. `Env COLORTERM ""` (`09-ansi-fallback.tape`) is how the ANSI-16
  palette is rendered: the app resolves its role tokens at startup from that
  variable, so the fallback needs no flag and no test hook.

### Adding a screen

Copy a tape, change the `Run` line to the flags that reach the screen, drive
to it with `Type`/key commands, add the `Screenshot` path, and look at the
result. Name the file `NN-<screen>.tape`: the number is the order they are
listed in and roughly the order of a session — tapes must not depend on each
other, they render in parallel with their own data dirs.
