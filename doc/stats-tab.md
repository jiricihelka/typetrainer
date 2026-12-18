# The stats tab — EWPM, the year, the drill-down, and run replays

`s` opens the stats tab (from the config tab, or from the end screen of a
finished run); `Tab` walks to it too. It reads the stored attempt log
live — every finished run appears on the next frame, nothing to refresh.
Plan: `../agents/plans/improved-statistics.md`.

## EWPM — the headline

**EWPM** is the exponentially weighted average of your last 100 runs,
*each run weighted by the length of its text*: a two-page run says more
about the hands than a two-line one. Ordering the selection newest first
and capping it at `span = 100`, run `i` gets weight

```text
w_i = len_i · (1 − α)^i        with α = 2/(span + 1)

EWPM = Σ wᵢ·wpmᵢ / Σ wᵢ
```

so recent runs count more *and* long runs count more. With no runs yet
the headline shows an em-dash, not a zero.

## Where you are, and how to get out

Two bars frame the screen. The one across the **top** is the *location*
— the path in the menu tree, like an IDE's:

```text
» stats > texts > books > en > alice > slice 0-11
```

Under it rides the **EWPM** of exactly that scope, with the run count.
The line at the **bottom**, just above the footer, is the *escape
stack* — `» All runs > Texts > books > en > alice` — one entry per
layer the `esc` key pops through, and every entry is clickable: click
one to pop back to that depth. A stack too long for the line drops its
leading entries behind `…`.

The whole tab is a **stack**: every drill, menu and view pushes a layer
on top of the one that opened it, and `esc` pops exactly one layer —
back to the previous option, never out of everything at once.

## Reading the screen

- **The selector column** (left, `←/→` or click): at the root it lists
  `all`, one row per language (most-run first), and a `texts` row;
  deeper in the drill-down it lists the level below the scope. The run
  count on each row sits flush with the panel's right edge, so the
  numbers form one column. `o` (or `Enter` when there are no runs to
  menu) opens the highlighted row.
- **The chart** (top right): one dot per finished run of the scope, at
  its moment and its speed — dots only, nothing drawn through them.
  Two dates under the plot name the window's ends, the left one at the
  left edge, the right one at the right. The window is **up to a year**:
  while your log is younger the axis stretches down to its own span (a
  day, a week, …), so three hours of fresh practice fill the screen with
  hours instead of 364 empty days — and a window of a day or two shows
  the clock with the date, so the two edges never say the same thing
  twice. Dots older than the window count in the EWPM but not on the
  plot.
- **Runs** (below the chart, `↑/↓` or wheel): a table of the scope's
  runs, newest first, under a column heading — `date lang kind text
  mode slice wpm acc`. Dates carry the year (`2026-12-18 19:18`);
  `kind` is the text's category and `slice` the practiced range,
  `start-end`. The text column takes all the width the fixed columns
  leave, so a long title shows in full on a wide terminal. The columns
  are colour-coded with quiet accents — blue dates, sage language and
  kind, rose slices, grey mode and accuracy, the wpm in the value ink.
  The count rides the panel border.

## Drilling down

The `texts` row opens the tree: **category ▸ language ▸ text**. Each
level scopes the chart and the run list to its runs and lists the level
below — `songs` charts your songs, `en` inside it only the English
ones.

A text opens a *page*, not another folder: its selector column lists
the **text itself first** (every run of it — this is "text info"), and
under it **one row per practiced slice**. `←/→` (or a click) moves
between the entries and the view follows — select a slice and the chart
and the run list show the runs that overlapped it. Nothing is pushed,
`esc` still pops the whole page at once.

## The run menu

`Enter` (or a click) on a highlighted run opens its menu — five actions,
each a layer on top of the menu. The menu is the one dialog that dims
the page; the popup itself stays at full brightness against it:

- **replay** — see below.
- **text info** — the text page, on its first entry.
- **slice info** — the same page, arriving focused on that run's slice.
- **show text** / **show slice** — the text itself, wrapped to the
  panel, the practiced range in reading ink and the rest dimmed; `↑/↓`
  and the wheel scroll it. Under the title, a metadata line names what
  the text carries — author, year, licence, kind, `#tags` — skipping
  whatever the entry lacks. A text that left the corpus says so.

## Replaying a run

The practiced slice appears with the keystrokes unrolling over it in the
recorded timing — green hits, the pressed glyph at each miss (a `×`
block where a wrong *space* was), the cursor marching through exactly as
your hands did.

- `space` plays or pauses; at the end it restarts.
- `-` / `+` step the rate: `0.5× · 1× · 2× · 4× · 8×`.
- `end` jumps to the finished run; `esc` closes back onto the menu.

A replay is *playback of what was recorded* — nothing is typed and
nothing is recorded while you watch. Re-typing a stored run (typing
along, with `Shift` marking the slice to practice) is a later, separate
feature and deliberately not part of this one.

Replay and text views are **their own pages**: the stats page is not
drawn behind them, nothing peeks through, and only the escape stack
underneath stays lit and clickable the whole time.

The mouse is honoured only on this tab: clicks pick escape-stack
entries, selector rows and runs (a run click opens its menu), the menu's
items answer clicks too, and the wheel scrolls the list, the viewer or
the menu; everywhere else clicks pass through to the terminal as usual.
