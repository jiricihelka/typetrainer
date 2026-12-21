# The stats tab — EWPM, the year, the sidebar tabs, and the run-info page

`Tab` walks to it; `s` jumps here scoped to a row — the highlighted row
on the Texts tab (a *slice* row lands on its stats page with the slice
focused, 2026-12-21 review), the practiced text on a finished run's end
screen (plan `improved-ui` M1). The end-screen jump lands above a
crosslink marker: one `esc` walks back to the graph it came from, the
same one-press return the Texts tab gives its pages. It reads the stored attempt log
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
» Statistics > Songs > English > Fat Dracula > Verse 1
```

The last crumb names the focused slice: the node's name when the
range is exactly a node of the text's slice tree (or a join of
contiguous siblings, `Verse 1 – Chorus`), a raw `Slice 0-11` span
when it is a hand-made range no node answers to (plan
`named-slices`).
Under it rides the **EWPM** of exactly that scope, with the run count.
The line at the **bottom**, just above the footer, is the *navigation
bar* (round 14, owner: "The navigator bar should not show the By Types
or By languages — that is clear from the type of text that follows"):
`Statistics` first, then only what has actually been descended and the
open page — `» Statistics │ Books │ English │ alice` — capitalized and
separated by pipes, so it never reads like the arrowed location above
it. A root, and the one-step-out `all runs`, show the lone
`» Statistics`: which tab it is reads from its rows. Every entry is
clickable and pops the stack to that depth: clicking a middle crumb
closes the page and steps the chain back to it, clicking `Statistics`
lands at the tab's root.
`esc` steps back one place at a time too — page, then one chain level
per press. At a tab's root `esc` (and `Alt+←`) steps **out** of the tab
(round 11, owner: "Doing alt + left arrow on the root of the menu
should bring you one step out with a single entry named `all runs`"):
the sidebar becomes a single `▸ all runs` entry holding the whole log,
the location reads `Statistics > All runs`, and `esc` there leaves the
tab. The Alt chords **never switch the sidebar tabs**; `Alt+→` on the
entry steps back into the tab.

The whole tab is a **stack**: menus and views push a layer on top of
the page below, and `esc` pops exactly one layer — back to the previous
option, never out of everything at once.

## Reading the screen

- **The sidebar** (left): its tabs sit *inside* the panel's top border
  — `by lang │ by type`, one space apart — told apart by colour alone:
  the active tab bold in the accent, the quiet one grey (no arrow mark
  next to the tabs; the *rows* carry a `▸` mark on their selected line).
  Click a tab on the border, or `←/→` (`h`/`l`) to switch — switching
  never carries a scope across. Inside a tab the **Alt chords
  navigate**: `Alt+→` (or a click) opens the highlighted row,
  `Alt+←` steps one place back, `Alt+↑/↓` move the row, and `Alt+Enter`
  floats the row's *menu*. **Both tabs step down the same way** (round
  10): **by type** goes kinds ▸ a kind's languages ▸ their texts,
  **by lang** mirrors it with languages ▸ kinds ▸ texts — descending
  never switches tabs, and neither does stepping back (round 11).
  There is no `all` row *inside* a tab: the view opens scoped to the
  first row. One step **out** of the root the list is replaced by a
  single `▸ all runs` entry — the whole log, counted like any row —
  and `Alt+→` steps back in. Each level remembers its own
  highlighted row, and the row's scope is the run list's scope at every
  level. More rows than the panel can show scroll their window,
  `Alt+↑/↓` walking past the end and the wheel over the sidebar
  scrolling it — the same way the run list scrolls. The run count on
  each row sits flush with the panel's right edge, so the numbers form
  one column. Every row wears a *stable hue of its own* — `Theme::tint`
  hashes the identifier, so a language, kind or text keeps its colour
  everywhere it appears; slices use the slice rose, counts quiet grey;
  the selected row is its colour in bold with the `▸`.
- **The chart** (top right): the caption names the dots — the scope, the
  run count, the window (`English Songs · 31 runs · year`). One `·` dot
  per finished run of the scope, at its moment and its speed, nothing
  drawn through them; runs landing in the same cell **stack into one
  brighter dot**. Two dates under the plot name the window's ends, the
  left one at the left edge, the right one at the right. The window is
  **up to a year**: while your log is younger the axis stretches down to
  its own span (a day, a week, …), so three hours of fresh practice fill
  the screen with hours instead of 364 empty days — and a window of a
  day or two shows the clock with the date, so the two edges never say
  the same thing twice. Dots older than the window count in the EWPM but
  not on the plot. The speed axis is fenced around the bulk of the runs
  (Tukey's fences), so one fluke fast run cannot flatten the field;
  runs beyond the fence still draw, clamped to the top edge. The plot
  never moves: its axis labels keep a fixed width, so the graph sits in
  the same columns whether the fastest run is `42` or `107`.
- **Runs** (below the chart, `↑/↓` or wheel): a table of the scope's
  runs, newest first, under a column heading — `date lang kind text
  mode slice wpm acc`. Dates carry the year (`2026-12-18 19:18`);
  `kind` is the text's category and `slice` the practiced range — the
  node's **short** label when the range is exactly one (`V1`, a join
  `V1 – C`; the full name where a tree ships no shorts), else the raw
  `start-end`. On a named slice
  row `wpm`/`acc` are the run's **in-slice part** only (see
  [A text's page](#a-texts-page)); elsewhere they are the whole run.
  The text column takes all the width the fixed columns
  leave, so a long title shows in full on a wide terminal. Languages
  have a four-column and kinds a ten-column; a name longer than its
  column wears a short alias — `javascript` becomes `js`, `python`
  `py`, `encyclopedic` `wiki` — everything that fits is spelled out.
  Elsewhere (sidebar, panel titles, navigation bars) kinds print in
  dictionary words — `encyclopedic-entries` reads *Encyclopedic
  entries*. The columns are colour-coded: dates a quiet blue, the
  language, kind and text cells the *stable hues* of their identifiers
  (the same tint the sidebar rows wear), mode quiet grey — and the two
  measured columns, `wpm` and `acc`, ride a **green-to-red gradient
  spanning the whole scope**, not just the visible page, so scrolling
  cannot change what green means. The selected row is bold, its date
  in the accent, and it wears the same `▸` as every row selector —
  arrows mark selections everywhere (round 12): the sidebar, the runs
  table, the menu's chosen item. The count rides the panel border.

## Row order

Every left-bar list — languages, kinds, texts, and a text page's slice
rows — is ordered by **number of runs** by default (ties by name). `o`
cycles the order `runs ▸ name ▸ recent`, `Shift+O` walks it backwards;
the selected row is carried along, so the same language or text stays
highlighted while it moves. The sidebar's **bottom border** spells the
cycle out — `runs ▸ name ▸ recent`, the current one bold in the accent,
like the tabs on the top border (round 14, owner: "All the elements in
the left bar should be by default ordered by number of runs… The current
ordering should be described at the bottom of the left bar").

## A text's page

Opening a text gives it a *page*, not a folder: its sidebar lists the
**text itself first** (every run of it), and under it the text's
**named slice tree** — one row per node, plan `named-slices` (a text
whose corpus ships no tree still lists its practiced ranges, so old
history keeps its rows). A run counts for **every slice it
overlaps**: the run that starts mid-verse and drifts into the chorus
stands on the verse row, on the chorus row, and on the text.
`Alt+↑/↓` (or a click) moves between the entries and the view follows
— select a slice and the chart and the run list show
the runs that overlapped it. `Alt+→` on a slice row opens its reader,
`Alt+Enter` floats its menu. Nothing is pushed when you move between
entries, `esc` still pops the whole page at once.

On a named slice row the numbers speak of the **in-slice part**: a
run may cross node edges, so its `wpm` and `acc` in the runs table,
its dot on the chart and its weight in the EWPM come from its
keystrokes *inside the slice only*. The time it is divided by runs
from the first in-slice keystroke to the last (a lone in-slice
keystroke takes the run's own pace), and a run that sits on the
slice's chars without ever typing one shows an em-dash instead of a
lie. The `slice` column says which story each row tells: the node's
short label when the range is exactly one, the raw `start-end` span when it
is history's hand-made range.

## The run menu and the row menus

`Enter` (or a click) on a run — anywhere on the stats lists — opens the
run's menu (round 10: the one menu a run gets; the item list is the
2026-12-21 review's six). The menu dims the page; the popup itself stays
at full brightness against it:

- **View Run Info** — see below; `esc` from the page returns to the menu.
- **Race Against** — race the run; `r` on the list is the same door
  ([Racing a run](#racing-a-run)).
- **Focus Text** — `s`: the sidebar of the tab in view fills its chain
  from the run's text id and highlights that text's own row, so the
  chart, the list and the location all land on it. Staying *inside*
  Stats is the point — the crosslink to the Texts tab is the *Go to*
  item's job.
- **Focus Slice** — `Shift+S`: the same descent, then the text's page
  opens with the run's own slice row focused.
- **Go to Slice** — cross to the Texts tab, the run's slice node
  highlighted on its page; `esc` walks back.
- **Go to Text** — cross to the Texts tab on the run's text; `esc`
  walks back.

`Alt+Enter` opens the *menu of the highlighted sidebar row* instead:
**Open** for a kind or language row; **Open** and **Go to Text** for a
text row; **Open**, **Go to Slice** and **Go to Text** for a slice row
(2026-12-21: the old *View Text* / *View Slice* items retired — run
info and the Texts tab carry their jobs). *Open* is what the row's own
open keys do: a text row opens its page; a slice row opens its plain
reader — the text wrapped to the panel, the practiced range in reading
ink and the rest dimmed; `↑/↓` and the wheel scroll it. Over a
text with a named tree, `v` cycles the **slice map** through four
states — off, **marks** (a `──── Verse 1 ────` rule before every node,
children indented under their parent), **colours** (every node's text
in its own hue: top-level siblings walk a colour ring, and each node's
children split their parent's hue into a lighter, cooler and a darker,
warmer variant — a subtree reads as one family inside its parent's
colour, so the tree itself reads from the colours and the viewed slice
reads **bold**), and **both**. Opening a slice row opens on *both* —
the slice seen in its tree. Under
the title, a metadata line names what the text carries — author, year,
licence, kind, `#tags` — skipping whatever the entry lacks. A text that
left the corpus says so.

## Selection hotkeys and the footer

The menus' actions answer plain keys right on the lists (round 12,
owner: "Add hotkeys in the statistics menu"; re-aimed by the
2026-12-21 review, which dropped `v` — run info and the *Go to* jumps
carry its jobs), so opening a menu is optional:

- `w` — the **selected run**'s info page.
- `r` — **race the selected run** (plan `improved-ui` M4); see below.
- `t` — cross to the Texts tab: over a highlighted **slice** row of a
  text page its own node opens there; otherwise the selected run's
  text does.
- `s` — **focus the selected run's text** in the sidebar, staying on
  Stats (the menu's *Focus Text*).
- `Shift+S` — the same for the run's **slice** (the menu's *Focus
  Slice*).

The footer names **only the hotkeys that work with the current
selection**: the run keys appear only while the list holds a run — and
the help tab keeps the keys to one line:
`runs: w info · r race · t to text · s focus text · S focus slice`. The
old `o` (open row) is gone — `Alt+→` and these hotkeys carry its jobs;
round 14 gave `o` a new one, cycling the row order ([Row order](#row-order)).

## The run-info page

The run opens as a page of its own (plan `improved-ui` M2), **finished
and paused** (2026-12-21 review): the practiced slice fills two fifths
of the width, fully coloured — nothing is greyed out before you press
anything. `space` sets the keystrokes unrolling over it in the recorded
timing — green hits, the pressed glyph at each miss (a `×` block where a
wrong *space* was), the cursor marching through exactly as your hands
did. The right three fifths hold its **speed chart**, drawn like the end
screen's: the **whole trace filled** under
the practice chart's own 5-second average, all of it in the one speed
colour; the replay's mark **mirrors the graph**: it takes the dots the chart
drew in the cell the clock stands in and gives them the accent hue — no dot
is ever drawn, moved or erased, and nothing is coloured over empty plot. A
cell is two dots wide, so the column changes whole and holds while the clock
crosses it; where the clock's own cell is bare (the run's first keystroke)
the mark waits on the nearest cell the graph painted (owner hot fixes
2026-12-21, 2026-12-22). Under
it the run is **told in five numbers** — words, chars, time, incorrect
keystrokes and accuracy. A run
recorded before keystrokes were kept charts no trace but still keeps
its summary; a text that left the corpus says which.

- `space` plays or pauses; from the finished state the first press
  rewinds to the start and plays, so watching always begins at the first
  keystroke.
- `-` / `+` step the rate: `0.5× · 1× · 2× · 4× · 8×`.
- `end` jumps to the finished run; `esc` closes back onto the menu.

Watching a run is *playback of what was recorded* — nothing is typed and
nothing is recorded while you watch. Re-typing a stored run is its own
mode next door: `r` races it ([Racing a run](#racing-a-run)).

The run-info page and the text views are **their own pages**: they fill
the whole
empty part of the screen, headline included, the stats page is not
drawn behind them, and only the navigation bar at the bottom stays lit
and clickable the whole time.

The mouse is honoured only on this tab: clicks pick navigation-bar
entries, the tabs in the sidebar's top border, sidebar rows and runs (a run click
opens its menu), the menu's items answer clicks too; the wheel follows
the pointer — over the sidebar it scrolls that list, otherwise the run
list, the viewer or the menu; everywhere else clicks pass through to the
terminal as usual.

## Racing a run

`r` on a run row races it (plan `improved-ui` M4): the practice tab
reopens the run's own slice — always typed **whole**, whoever recorded
a time trial — against the stored keystrokes as a ghost. The clock
starts on your first stroke and the recording plays from there, so a
pause in the quick menu or a tab switch holds both clocks together.

The text reads the race off its own colours:

- **yellow** — a pending char the recording has reached but your hands
  have not: the gap to close.
- **bold darker green** — a char typed correctly *ahead* of the
  recording: the lead.
- a **yellow block** marks the recorded cursor itself, whenever it sits
  more than three chars from yours; nearer, it merges with the hands.

The headline says `Race · <title>`, and the quick menu swaps the
recommender's `n`/`p` walk for `b` — back to the stats list the race
came from, which the enter-after-graph also takes you to. The return
lands on the **same place, not the same index** (2026-12-21 review):
the finished race added a run to the log, so a list ordered by run
count may have shuffled beneath the cursor — every chain level is
re-pointed at the row its remembered name still names, a page re-focuses
the raced slice, and the run list lands back on the run you raced. The
**escape stack persists** with it: the breadcrumb trail walked before
the race is restored whole, and `esc` steps back through it exactly as
it did before the race set off. Left from its graph the race is over
and the screen closes behind you: the Practice tab resets to a fresh
recommender run, so `Tab` or `Esc` there finds typing again, never the
finished race screen (owner hot fix 2026-12-21). A finished race
records an ordinary
attempt, so it heads that list like any other run; a quit one records
nothing. A run whose text left the corpus refuses with a footer note.
