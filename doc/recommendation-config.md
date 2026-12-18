# Recommendation configuration (`f`)

What makes a text *relevant*, and how much you care. Open it with `f` from
either screen; `esc` applies and closes. It replaces the old filters'
"length 200–800 words" style ranges: nothing here excludes a text, every row
only decides how strongly one is preferred.

Two panels share the keys: `tab` walks **criteria** ⇄ **sources**, and on
the criteria panel `k` switches which **profile** — prose or code — the
five rows belong to. `esc` commits everything the overlay holds: both
profiles and the pool selection.

## The practice unit is a slice

Every text is cut into **slices** — paragraph runs within the run's budget —
and the trainer offers a slice, never a whole file. A 5 000-word book is
therefore as good a source of a six-minute run as an essay is. A paragraph is
the atom: it is never split, so a text with no blank lines stays one piece
and that is as far as anything is ever cut.

Because of that, the criteria measure **the run you are offered**, not the
file it came from: `length` counts the slice's words. (`difficulty` is a
property of the text: a slice's vocabulary is its text's vocabulary.)

## Two profiles: prose · code

Every row exists twice, once per kind: a slice is scored against the profile
of the text it came from, and the three model-measured rows normalize their
weights **within the kind** — the strongest code slice and the strongest
prose slice each carry their row's full weight, even if one pool holds five
files and the other sixty songs.

A text's kind comes from its metadata: category `algorithms` is code, and so
is any language that is not a two-letter ISO 639-1 code (`c`, `bash`,
`rust`, `javascript` read as code, `en` and `de` as prose). A `code` or
`prose` **tag** overrides the rule — the documented escape hatch for
anything ambiguous.

Why code wants its own rows: brackets, operators and indentation are what go
wrong there, and the runs worth offering are shorter and denser than prose
ones. One shared profile would tune the trainer for one kind and mis-tune it
for the other.

Keys: `↑/↓` move the cursor, `enter` selects the row under it (a row at
`off` starts at `preference`); `enter` again deselects it and keeps the
level. On a selected row the arrows change meaning: `↑/↓` set its relevance,
`←/→` its slider — a plain arrow moves the needle one character of the bar,
`shift` a fifth of one and `ctrl` three, rounded per axis to 10 / 2 / 30
words and 0.5 / 0.1 / 1.5 ch/word. `k` flips the panel to the other kind's
rows — edits on either side survive the flip and `esc` commits both. The
panel title names the profile it is showing. The keys that matter are always
in the footer, and a selected row explains itself at the bottom of the
window.

## The five rows

| Row | Measures | Target | Starts at |
| --- | --- | --- | --- |
| `window` | longest run to offer | words, 20–200 | `--window-words` (60) |
| `length` | the run's own word count | words, 20–200 | off, 60 |
| `difficulty` | average characters per word | chars/word, 3–9 | off, 5.0 |
| `weakness` | how often you mistype situations in the run | — | preference |
| `speed` | how much slower than usual you are there | — | preference |
| `novelty` | texts you have never finished | — | off |

## The sources panel

`tab` from the criteria switches to a board of chips: one per language and
one per category the corpus holds, busiest first, with counts. `↑↓←→` walk
the chips, `space` or `enter` toggles the one under the cursor, and `a`
lights the whole board or — on a full board — clears it. A toggled board is
a **selection**: a text is offered only when its language *and* its category
are lit; an empty dimension means *all*, so an empty board offers everything
(the footer shows `12 of 108 texts` as you toggle). A selection that would
leave no text to practise is refused on `esc`: the panel reopens as it was
and the footer says why. The selection is saved with the criteria (below)
and is what `--category` / `--language` flags write too — a flag seeds its
dimension at startup.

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
every term is read from the slice's **own kind's profile**:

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
model rows of a kind are off, the model is not even asked for that kind — a
preference-only pick costs no fit. The one exception is the `requirement`
damper: a dart thrown proportionally at these metrics weighs one ideal slice
against the summed mass of every mediocre one, and the additive term alone
lost that fight — 20-word requirements still served 200+-word slices.
Punishing a far miss multiplicatively is what makes a requirement mean what
it says.

## Where it is saved

`esc` writes the profiles and the selection to `recommendation.json` beside
the attempt store (`$TYPETRAINER_ROOT` if set, else
`$XDG_DATA_HOME/typetrainer/` or `$HOME/.local/share/typetrainer/`, or
`$TYPETRAINER_CONFIG` for an explicit
path), and they are read back at startup, so the very first pick already
honours them. The file is per **data profile** (`-p <name>`, see
`architecture.md`, "Data and profiles") — a named profile keeps its own copy
under `profiles/<name>/`; the *profiles* in the JSON above are the prose and
code criteria sets, a different thing. The file is small, pretty-printed and
meant to be edited by hand:

```json
{
  "v": 2,
  "profiles": {
    "prose": {
      "length": { "weight": "off", "target": 60.0 },
      "difficulty": { "weight": "off", "target": 5.0 },
      "weakness": { "weight": "preference" },
      "speed": { "weight": "preference" },
      "novelty": { "weight": "off" }
    },
    "code": { "length": { "weight": "preference", "target": 40.0 } }
  },
  "sources": { "languages": ["en"], "categories": [] }
}
```

Loading is tolerant in every direction: a profile or row you left out keeps
its built-in default, unknown keys and a newer `v` are ignored, and a file
that is not JSON at all falls back to the defaults with one line in the
footer — a typo in a preference never keeps the trainer from starting. A
**v1 file** (one flat set of rows, no `profiles`) is read as the prose
profile, with code at the built-ins — per-kind profiles added themselves to
every existing file. The `sources` section is optional in either shape; an
absent one means the whole pool. The model rows save no `target` because
they have none; one you write there is read past. An empty list inside
`sources` means *all*, same as the panel.

The `window` row is **not** saved: it comes from `--window-words`, so a run
length you want every session belongs in the command line.

## Retuning

- Nothing you want ever appears: a row's weight is too strong relative to the
  others, or its target is off — move the target before the weight.
- It keeps offering long runs when you asked for short ones: `length` is at
  `advice`; raise it — `requirement` damps far misses to a twentieth. The
  `window` row is the hard ceiling on what is offered at all.
- You want to practise your mistakes and still see new material: `weakness`
  `requirement` with `novelty` at `advice`.
- Code picks feel mis-tuned while prose is fine (or the reverse): that is the
  point of two profiles — `k` to the other one and tune it alone.
- The why-line under the results banner names the row that won the pick
  (`weakness · rank 3/412`), which is the quickest way to see what the
  configuration is actually doing. When the pool mixes prose and code the
  line names the kind too (`code · weakness · rank 3/5`), and the rank is
  counted within that kind — the competition the profile actually ranked.
  `even` means no row is on and the history alone decided.
