# Recommendation configuration (the Recommender page)

What makes a text *relevant*, and how much you care. `f` lands on the page
from every shell tab (it is the Config tab's home page); `esc` applies and
closes. Nothing here excludes a text: every criterion row only decides how
strongly one is preferred. The filter lists folded behind the **filters**
header do narrow the pool — they select which texts the recommender may
offer at all.

The page is **one panel** (plan `improved-config` round 2): one cursor
walks seven rows — the active **set**, the five criterion **gauges**, and
the **filters** header, behind which the **types** and **languages**
filter lists the set feeds are folded (round 3); the fold lives *inside*
the header the way the corpus tree lives inside the sets page, so the
walk stays seven open or shut and `enter` or `→` on the header opens the
lists and steps into them. The headline
names what the page works on: ` profile deep · set focus ` (or
`unsaved` for a working profile never saved, or edited since).

## The practice unit is a slice

Every text is cut into **slices** — paragraph runs within the run's budget —
and the trainer offers a slice, never a whole file. A 5 000-word book is
therefore as good a source of a six-minute run as an essay is. A paragraph is
the atom: it is never split, so a text with no blank lines stays one piece
and that is as far as anything is ever cut.

Because of that, the criteria measure **the run you are offered**, not the
file it came from: `length` counts the slice's words. (`difficulty` is a
property of the text: a slice's vocabulary is its text's vocabulary.)

## One working profile

There is one set of five rows — the **working profile** — and it tunes every
pick whatever kind of text the pool holds (round 2 M7 retired the separate
prose and code profiles; `--window-words` folded into the `length` row on
the way). Kind survives only as metadata: when the pool mixes prose and
code the why-line names the kind of the slice that won, and the model rows
still normalize within a kind so a small pool cannot out-shout a large one.

A working profile is **saved** with `s`: the dialog names the bundle — the
active set, the five rows, the two filters — and the save files it in the
profile list; a taken name asks once and overwrites on the second `enter`.
`l` opens the **profile manager**: `enter` puts a saved bundle back, `r`
renames the marked one in place (empty and taken names are refused), `d`
deletes it at once — deleting the profile in hand turns the headline back
to `unsaved`, and an edit afterwards does the same. A profile names its
set, never
copies it: load one whose set has since been deleted and the pool reopens
to `default`, said out loud in the footer.

Keys: `↑/↓` walk the seven rows (open or shut — the lists are not rows),
`enter` selects a criterion (a row at
`off` starts at `preference`); `enter` again deselects it and keeps the
level, and on the filters header `enter` opens the fold into the lists —
or closes it when the cursor is back on the header.
On a selected criterion the arrows change meaning: `↑/↓` set its
relevance, `←/→` its slider — a plain arrow moves the needle one character
of the bar, `shift` a fifth of one and `ctrl` three, rounded per axis to
10 / 2 / 30 words and 0.5 / 0.1 / 1.5 ch/word. `←/→` on the set row cycle
every text set (the same gate the Text sets page's `a` lights). Inside an
open list the keys read like the sets page: `↑/↓` step the value, `→`
crosses types→languages, `←` steps one level out (languages→types→header,
a further `←` closes the fold), `space` or `enter` toggles the value under
the cursor and `a` lights the list — a second `a` clears it back to *all*.
The keys that matter are always in the
footer, and the help window under the body names the row the cursor rests
on.

## The five rows

| Row | Measures | Target | Starts at |
| --- | --- | --- | --- |
| `length` | the slice length the pick reaches for — and what the run is cut to | words, 20–200 | off, 60 |
| `difficulty` | average characters per word | chars/word, 3–9 | off, 5.0 |
| `weakness` | how often you mistype situations in the run | — | preference |
| `speed` | how much slower than usual you are there | — | preference |
| `novelty` | texts you have never finished | — | off |

The length target is also the cut: whether or not the row pulls the pick,
a run is windowed to about that many words (`--window-words` seeds it).

## The filter lists

The filters row is a **dropdown header** (round 3): its summary names what
the lists admit — `songs · en`, or `all texts` while neither list has a
value — and `enter` (or `→`) opens the two lists beneath it and steps
inside. Those are **stacked vertical lists** over the
**active set** (round 3 M11, the shape of the sets page): one line per
category the set's texts carry (`types`), then one per language
(`languages`, counted over the texts the types list admits), busiest
first, with counts and the `▸` cursor. A lit value keeps its brackets
(`[songs 3]`). `↑/↓` step the value, `←/→` cross the two lists and step
back out to the header, `space` or `enter` toggles the value under the
cursor, and `a` lights the list or — on a full list — clears it. A toggled
list is a
**selection**: a text is offered only when its category *and* its language
are lit; an empty list means *all*, so an empty board offers everything the
set admits (the read-out says `12 of 108 texts` as you toggle). A selection
that would leave no text to practise is refused on commit: the pool reopens
and the footer says why. Switching sets prunes values the new set cannot
offer, so a swapped gate never silently empties the pool. The selection is
saved with the criteria (below) and is what `--category` / `--language`
flags write too — a flag seeds its dimension at startup.

## Weights

Five named stops, no numbers to guess:

| Stop | Weight | Reads as |
| --- | --- | --- |
| `off` | 0 | ignore this |
| `advice` | 0.5 | a tie-breaker |
| `preference` | 1.0 | what I like |
| `priority` | 1.75 | a strong want, short of a wall |
| `requirement` | 2.5 | strongly, and still not a wall |

Nothing is ever filtered out. A slice that misses every criterion keeps a
base weight of `1` and can still be picked. A `requirement` miss pays twice:
besides the (now small) additive term, the whole metric is multiplied by a
**damper** — a total miss keeps only a twentieth of its weight — so a
requirement is decisive even against a large mass of half-fitting slices,
instead of merely loud. Still not a wall: a pool where everything misses is
damped alike and a pick still happens. That is deliberate: a hard filter on
a small library quietly starves the picker, and a pick you did not ask for
is a cheaper mistake than a screen with nothing on it.

## The math

Each row contributes a term; the metric a dart is thrown at is the sum, and
every term is read from the one working profile:

```text
length(σ)    = w_length    · falloff(words(σ),  target, span)
difficulty(σ)= w_difficulty · falloff(ch/word(t), target, 1.0)
weakness(σ)  = w_weakness  · fit_w(σ) / max fit_w over σ's kind
speed(σ)     = w_speed     · fit_v(σ) / max fit_v over σ's kind
novelty(t)   = w_novelty   · nov(t) / max nov over t's kind,  nov(t) = 1 / (1 + visits(t))
damp(σ)      = Π over the rows set to requirement of (1 − 0.95 · (1 − falloff))
metric(σ)    = cool(t) · (1 + length + difficulty + weakness + speed + novelty) · damp(σ)
```

with `falloff(v, target, span) = exp(−((v − target)/span)²)` — a bell around
the target, so twice the words you asked for costs more than a little over.
The length span is half the target (never under 10 words): at the target a
row contributes its whole weight, one span away 37 % of it, two spans away 2 %.

The three model-measured rows normalize over their own maximum **within
their kind**, so `preference` means the same strength whether the library is
code or limericks, a small pool is not drowned by a large one, and the rows
cannot crowd each other out. `cool(t)` is the text's history: settled texts
dip, a just-finished text cools off briefly.

Why additive rather than multiplied: with weights as products, a
`requirement` (2.5) against an `advice` (0.5) is a 5:1 ratio that swamps every
other row; as terms, the same stops stay comparable, and a row you turned off
is exactly absent (`0`) instead of silently rescaling the rest. When both
model rows are off, the model is not even asked — a preference-only pick
costs no fit. The one exception is the `requirement` damper: a dart thrown
proportionally at these metrics weighs one ideal slice against the summed
mass of every mediocre one, and the additive term alone lost that fight —
20-word requirements still served 200+-word slices. Punishing a far miss
multiplicatively is what makes a requirement mean what it says.

## Where it is saved

Every commit — `esc` off the page, a tab change, a save — writes
`recommendation.json` beside the attempt store (`$TYPETRAINER_ROOT` if set,
else `$XDG_DATA_HOME/typetrainer/` or `$HOME/.local/share/typetrainer/`, or
`$TYPETRAINER_CONFIG` for an explicit path), and it is read back at startup,
so the very first pick already honours it. The file is per **data profile**
(`-p <name>`, see `architecture.md`, "Data and profiles") — a named data
profile keeps its own copy under `profiles/<name>/`; the recommender
*profiles* in the JSON below are saved working states, a different thing.
The file is small, pretty-printed and meant to be edited by hand:

```json
{
  "v": 4,
  "current": {
    "set": "focus",
    "rows": {
      "length": { "weight": "off", "target": 60.0 },
      "difficulty": { "weight": "off", "target": 5.0 },
      "weakness": { "weight": "preference" },
      "speed": { "weight": "preference" },
      "novelty": { "weight": "off" }
    },
    "filters": { "languages": ["en"], "categories": [] }
  },
  "profiles": [
    { "name": "deep", "set": "focus", "rows": { "length": { "weight": "requirement", "target": 120.0 } }, "filters": {} }
  ],
  "sets": { "active": "focus", "sets": [ { "name": "focus", "nodes": ["songs/en"] } ] }
}
```

`current` is the working profile — the rows, the filters and the gate
standing on screen; `profiles` is the `s`/`l` list (each entry may name
only the rows it cares to change); `sets` is the Text sets page's store.

Loading is tolerant in every direction: a section or row you left out keeps
its built-in default, unknown keys are ignored, and a file that is not JSON
at all falls back to the defaults with one line in the footer — a typo in a
preference never keeps the trainer from starting. The version is read by
**shape**, not by the `v` number: a `current` object is a v4 working
profile; a `profiles` *array* is the v4 saved list; a `profiles` *object*
is an old v2/v3 two-kind file, whose prose rows seed the working criteria
and whose code half is dropped with the two-kind mechanism; a flat body is
a v1 file. The `sources`/`filters` section is optional in every shape; an
absent one means the whole pool. The model rows save no `target` because
they have none; one you write there is read past. An empty list means *all*,
same as the panel.

The length target is saved — with the rows it is ordinary; only the CLI
`--window-words` flag merely seeds it at startup.

## Retuning

- Nothing you want ever appears: a row's weight is too strong relative to the
  others, or its target is off — move the target before the weight.
- It keeps offering long runs when you asked for short ones: `length` is at
  `advice`; raise it — `requirement` damps far misses to a twentieth. The
  target is also what the run is cut to, pull it or not.
- You want to practise your mistakes and still see new material: `weakness`
  `requirement` with `novelty` at `advice`.
- Two standing ways to practise — say long prose and short drills — are two
  **saved profiles**: set the panel up, `s` names it; `l` swaps back. The
  profile carries its set and filters too, so one load moves the whole view
  of the library.
- The why-line under the results banner names the row that won the pick
  (`weakness · rank 3/412`), which is the quickest way to see what the
  configuration is actually doing. When the pool mixes prose and code the
  line names the kind too (`code · weakness · rank 3/5`), and the rank is
  counted within that kind. `even` means no row is on and the history alone
  decided.
