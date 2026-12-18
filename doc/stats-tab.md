# The stats tab — EWPM, the year, and run replays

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

## Reading the screen

- **Languages** (left, `←/→` or click): the whole log (`all`) or one
  language — the language is the second segment of a text id
  (`books/en/alice` → `en`). The selection drives every number on the
  tab, the headline included.
- **Year chart** (top right): one faint dot per finished run of the
  selection at its day and speed, and a bright line — the running EWPM
  over the same window of the last 365 days. The chart averages what the
  axis can show, so dots older than a year count in the headline but not
  on the plot.
- **Runs** (below the chart, `↑/↓` or wheel): every run of the selected
  language, newest first — date, text, mode, wpm, accuracy. The count
  rides the panel border.

## Replaying a run

`Enter` (or a click) on a highlighted run plays it back: the practiced
slice appears with the keystrokes unrolling over it in the recorded
timing — green hits, the pressed glyph at each miss (a `×` block where a
wrong *space* was), the cursor marching through exactly as your hands
did.

- `space` plays or pauses; at the end it restarts.
- `-` / `+` step the rate: `0.5× · 1× · 2× · 4× · 8×`.
- `end` jumps to the finished run; `esc` closes back onto the list.

A replay is *playback of what was recorded* — nothing is typed and
nothing is recorded while you watch. If the text has since left the
corpus the viewer says so instead of showing an empty panel. Re-typing a
stored run (typing along, with `Shift` marking the slice to practice) is
a later, separate feature and deliberately not part of this one.

The mouse is honoured only on this tab: clicks pick a language or replay
a run, the wheel scrolls the list; everywhere else clicks pass through
to the terminal as usual.
