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

## The location bar

The panel across the top is a location bar, like an IDE's: the trail
`» All runs > Texts > songs > en > love-song > Slice 123-234` says
exactly which runs the chart and the list are about, and every crumb is
clickable — click one to pop back to that depth. Below it rides the
**EWPM** of exactly that scope, with the run count. A trail too long for
the bar drops its leading crumbs behind `…`.

The whole tab is a **stack**: every drill, menu and view pushes a layer
on top of the one that opened it, and `esc` pops exactly one layer —
back to the previous option, never out of everything at once.

## Reading the screen

- **The selector column** (left, `←/→` or click): at the root it lists
  `all`, one row per language, and a `texts` row; deeper in the
  drill-down it lists the level below the scope (see below). `o` (or
  `Enter` when there are no runs to menu) opens the highlighted row.
- **The chart** (top right): one faint dot per finished run of the scope
  at its moment and speed, and a bright line — the running EWPM over the
  same window. The window is **up to a year**: while your log is younger
  the axis stretches down to its own span (a day, a week, …), so three
  hours of fresh practice fill the screen with hours instead of 364
  empty days. Dots older than the window count in the EWPM but not on
  the plot.
- **Runs** (below the chart, `↑/↓` or wheel): every run of the scope,
  newest first — date, text, mode, wpm, accuracy. The count rides the
  panel border.

## Drilling down

The `texts` row opens the tree: **category ▸ language ▸ text ▸ slice**.
Each level scopes the chart and the run list to its runs and lists the
level below — `songs` charts your songs, `en` inside it only the English
ones. A text's level is "text info": every run of that text. Under a
text sit the practiced **slices**; a slice's list is the runs that
overlapped it (`o` drills, `esc` pops back).

## The run menu

`Enter` (or a click) on a highlighted run opens its menu — five actions,
each a layer on top of the menu:

- **replay** — see below.
- **text info** — the whole tab scoped to that text.
- **slice info** — scoped to the runs overlapping that run's slice.
- **show text** / **show slice** — the text itself, wrapped to the
  panel, the practiced range in reading ink and the rest dimmed; `↑/↓`
  and the wheel scroll it. A text that left the corpus says so.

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

The mouse is honoured only on this tab: clicks pick crumbs, selector
rows and runs (a run click opens its menu), the menu's items answer
clicks too, and the wheel scrolls the list, the viewer or the menu;
everywhere else clicks pass through to the terminal as usual.
