# Recommendation configuration (`f`)

What makes a text *relevant*, and how much you care. Open it with `f` from
either screen; `esc` applies and closes. It replaces the old filters'
"length 200–800 words" style ranges: nothing here excludes a text, every row
only decides how strongly one is preferred.

## The practice unit is a slice

Every text is cut into **slices** — paragraph runs within the run's budget —
and the trainer offers a slice, never a whole file. A 5 000-word book is
therefore as good a source of a six-minute run as an essay is. A paragraph is
the atom: it is never split, so a text with no blank lines stays one piece
and that is as far as anything is ever cut.

Because of that, the criteria measure **the run you are offered**, not the
file it came from: `length` counts the slice's words. (`difficulty` is a
property of the text: a slice's vocabulary is its text's vocabulary.)

## The five rows

| Row | Measures | Target | Starts at |
| --- | --- | --- | --- |
| `window` | longest run to offer | words, 20–200 | `--window-words` (60) |
| `length` | the run's own word count | words, 20–200 | off, 60 |
| `difficulty` | average characters per word | chars/word, 3–9 | off, 5.0 |
| `weakness` | how often you mistype situations in the run | — | preference |
| `speed` | how much slower than usual you are there | — | preference |
| `novelty` | texts you have never finished | — | off |

Keys: `↑/↓` move the cursor, `enter` selects the row under it (a row at
`off` starts at `preference`); `enter` again deselects it and keeps the
level. On a selected row the arrows change meaning: `↑/↓` set its relevance,
`←/→` its slider — a plain arrow moves the needle one character of the bar,
`shift` a fifth of one and `ctrl` three, rounded per axis to 10 / 2 / 30
words and 0.5 / 0.1 / 1.5 ch/word. `esc` applies. The keys that matter are
always in the footer, and a selected row explains itself at the bottom of
the window.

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

Each row contributes a term; the metric a dart is thrown at is the sum:

```text
length(σ)    = w_length    · falloff(words(σ),  target, span)
difficulty(σ)= w_difficulty · falloff(ch/word(t), target, 1.0)
weakness(σ)  = w_weakness  · fit_w(σ) / max fit_w
speed(σ)     = w_speed     · fit_v(σ) / max fit_v
novelty(t)   = w_novelty   · nov(t) / max nov,   nov(t) = 1 / (1 + visits(t))
damp(σ)      = Π over the rows set to requirement of (1 − 0.95 · (1 − falloff))
metric(σ)    = cool(t) · (1 + length + difficulty + weakness + speed + novelty) · damp(σ)
```

with `falloff(v, target, span) = exp(−((v − target)/span)²)` — a bell around
the target, so twice the words you asked for costs more than a little over.
The length span is half the target (never under 10 words): at the target a
row contributes its whole weight, one span away 37 % of it, two spans away 2 %.

The three model-measured rows normalize over their own maximum in the current
pool, so `preference` means the same strength whether the library is code or
limericks, and the rows cannot crowd each other out. `cool(t)` is the text's
history: settled texts dip, a just-finished text cools off briefly.

Why additive rather than multiplied: with weights as products, a
`requirement` (2.5) against an `advice` (0.5) is a 5:1 ratio that swamps every
other row; as terms, the same stops stay comparable, and a row you turned off
is exactly absent (`0`) instead of silently rescaling the rest. When both
model rows are off the model is not even asked — a preference-only pick costs
no fit. The one exception is the `requirement` damper: a dart thrown
proportionally at these metrics weighs one ideal slice against the summed
mass of every mediocre one, and the additive term alone lost that fight —
20-word requirements still served 200+-word slices. Punishing a far miss
multiplicatively is what makes a requirement mean what it says.

## Where it is saved

`esc` writes the criteria to `recommendation.json` next to the attempt log
(`$XDG_DATA_HOME/typetrainer/`, `$HOME/.local/share/typetrainer/`, or
`$TYPETRAINER_CONFIG` for an explicit path), and they are read back at
startup, so the very first pick already honours them. The file is small,
pretty-printed and meant to be edited by hand:

```json
{
  "v": 1,
  "length": { "weight": "off", "target": 60.0 },
  "difficulty": { "weight": "off", "target": 5.0 },
  "weakness": { "weight": "preference" },
  "speed": { "weight": "preference" },
  "novelty": { "weight": "off" }
}
```

Loading is tolerant: a row you left out keeps its built-in default, unknown
keys and a newer `v` are ignored, and a file that is not JSON at all falls
back to the defaults with one line in the footer — a typo in a preference
never keeps the trainer from starting. The model rows save no `target`
because they have none; one you write there is read past.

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
- The why-line under the results banner names the row that won the pick
  (`weakness · rank 3/412`), which is the quickest way to see what the
  configuration is actually doing. `even` means no row is on and the history
  alone decided.
