# The stats tab — EWPM, the year, the sidebar tabs, and run replays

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
» Statistics > By Type > Books > English > alice > Slice 0-11
```

Under it rides the **EWPM** of exactly that scope, with the run count.
The line at the **bottom**, just above the footer, is the *navigation
bar*: its first element names the open sidebar tab — `By Lang` or
`By Type` — followed by the step-down chain and the open page, e.g.
`» By Type │ Books │ English │ alice` — capitalized, and separated by
pipes, so it never reads like the arrowed location above it. Every
entry is clickable and pops the stack to that depth: clicking a middle
crumb closes the page and steps the chain back to it, clicking the tab
crumb lands at the tab's root.
`esc` steps back one place at a time too — page, then one chain level,
then the tab, then the tab itself.

The whole tab is a **stack**: menus and views push a layer on top of
the page below, and `esc` pops exactly one layer — back to the previous
option, never out of everything at once.

## Reading the screen

- **The sidebar** (left): its tabs sit *inside* the panel's top border
  — `by lang │ by type` — told apart by colour alone: the active tab
  bold in the accent, the quiet one grey (no arrow mark next to
  highlighted selections). Click a tab on the border, or `←/→`
  (`h`/`l`) to switch. Inside a tab the **Alt chords navigate**:
  `Alt+→`, `Alt+Enter` (or `o`, or a click) open the highlighted row,
  `Alt+←` steps one place back, `Alt+↑/↓` move the row. The **by
  lang** tab lists `all` and one row per language (most-run first).
  The **by type** tab *steps down* the log: kinds
  first, opening a kind lists its languages, opening a language lists
  their texts, opening a text opens its page — and the root `all` row
  answers the same keys by stepping one category *up*. Each level
  remembers its own highlighted row, entering by type from the lang tab
  starts clean at the kinds, and `Alt+←`/`esc` steps one level back.
  The row's scope is the run list's scope at every level. More rows
  than the panel can show scroll their window, `Alt+↑/↓` walking past
  the end and the wheel over the sidebar scrolling it — the
  same way the run list scrolls. The run count on each row sits flush
  with the panel's right edge, so the numbers form one column. The rows
  wear the runs table's hues — kinds and languages the tag sage, slices
  the slice rose, `all` the accent, texts the plain ink, counts quiet
  grey; the selected row is its colour in bold.
- **The chart** (top right): one dot per finished run of the scope, at
  its moment and its speed — dots only, nothing drawn through them.
  Two dates under the plot name the window's ends, the left one at the
  left edge, the right one at the right. The window is **up to a year**:
  while your log is younger the axis stretches down to its own span (a
  day, a week, …), so three hours of fresh practice fill the screen with
  hours instead of 364 empty days — and a window of a day or two shows
  the clock with the date, so the two edges never say the same thing
  twice. Dots older than the window count in the EWPM but not on the
  plot. The plot never moves: its axis labels keep a fixed width, so
  the graph sits in the same columns whether the fastest run is `42`
  or `107`.
- **Runs** (below the chart, `↑/↓` or wheel): a table of the scope's
  runs, newest first, under a column heading — `date lang kind text
  mode slice wpm acc`. Dates carry the year (`2026-12-18 19:18`);
  `kind` is the text's category and `slice` the practiced range,
  `start-end`. The text column takes all the width the fixed columns
  leave, so a long title shows in full on a wide terminal. Languages
  have a four-column and kinds a ten-column; a name longer than its
  column wears a short alias — `javascript` becomes `js`, `python`
  `py`, `encyclopedic` `wiki` — everything that fits is spelled out.
  Elsewhere (sidebar, panel titles, navigation bars) kinds print in
  full. The columns are colour-coded with quiet accents
  — blue dates, sage language and kind, rose slices, grey mode and
  accuracy, the wpm in the value ink. The count rides the panel border.

## A text's page

Opening a text gives it a *page*, not a folder: its sidebar lists the
**text itself first** (every run of it), and under it **one row per
practiced slice**. `Alt+↑/↓` (or a click) moves between the entries and
the view follows — select a slice and the chart and the run list show
the runs that overlapped it. Nothing is pushed, `esc` still pops the
whole page at once.

## The run menu

`Enter` (or a click) on a highlighted run opens its menu — five actions.
The menu dims the page; the popup itself stays at full brightness
against it, colour-coded like the table its run came from (the info
jumps in the date blue, the views in the tag sage):

- **replay** — see below.
- **text info** — leaves the menu and moves the sidebar: the by-type
  page of this text, its chain (`by type > kind > language`) filled
  from the text's id so the location reads in full.
- **slice info** — the same page, focused on that run's slice row.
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

Replay and text views are **their own pages**: they fill the whole
empty part of the screen, headline included, the stats page is not
drawn behind them, and only the navigation bar at the bottom stays lit
and clickable the whole time.

The mouse is honoured only on this tab: clicks pick navigation-bar
entries, the tabs in the sidebar's top border, sidebar rows and runs (a run click
opens its menu), the menu's items answer clicks too; the wheel follows
the pointer — over the sidebar it scrolls that list, otherwise the run
list, the viewer or the menu; everywhere else clicks pass through to the
terminal as usual.
