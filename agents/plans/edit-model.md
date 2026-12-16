# Plan: Free editing and a clean finish

Status: active (starts after `plans/ui-modern.md` M1)
Created: 2026-12-16

## Goal

The practice engine behaves like a text editor over a fixed target: no
keystroke is silently refused, everything you have typed stays editable, and
a run cannot end while a single character is wrong. Plus the two mechanical
bugs from the list — the progress bar counts keystrokes instead of character
indices, and the bundled songs stop offering `[Verse 1]` as practice copy.

## Milestones

| # | Milestone | Status |
| --- | --- | --- |
| 1 | Corpus: strip section tags from the 7 tagged song texts, add a lint rule so they cannot come back | done |
| 2 | Engine: strokes as a stack — backspace unseals across a gap, the fix-now lock is gone, a stray key at a gap is a visible correctable mistake | planned |
| 3 | Finish gate: a whole run ends only on a clean text; `remaining_mistakes()` accessors; timed clock unchanged | planned |
| 4 | Progress in keystroke units; word bar becomes pure output; footer says what is left | planned |
| 5 | Replay-property test against a reference plain-text editor, UI tests, in-app help, docs | planned |

## Context

Owner rulings for this plan (2026-12-16, scope phase):

- **Free edit, clean finish.** Backspace always deletes the last typed
  keystroke; crossing a space unseals the previous word and brings it back
  into the bar. The "a word must be 100 % correct before you may leave it"
  lock is removed — it is exactly what breaks plain-text replay.
- **Gate the whole mode only.** A timed trial still ends when the clock runs
  out (the clock *is* the mode); its explicit finish key requires a clean
  text to take effect.
- **A stray key is a mistake, not a no-op.** A non-whitespace key at an
  unsealed gap is recorded as wrong at that position and must be deleted or
  sealed, like a typo in a plain editor.

What the code does today, and why it has to change:

- `on_backspace` (`engine.rs:353`) returns early when
  `chars[pos - 1].is_whitespace()`: "a completed word can no longer be
  erased". That is the bug, not a guard.
- `on_char` (`engine.rs:237-242`) drops *any* key that is not whitespace
  while the cursor sits on whitespace and the current word is not correct —
  a silently swallowed keystroke, so a stroke replay diverges from the run.
- `on_char` auto-finishes once `pos == chars.len()` (`engine.rs:262`, `282`)
  even when the final word's slots are `Typed::Wrong`: the seal-the-word rule
  protects every word *except* the last, which has no trailing gap.
- `on_practice_key` (`app.rs:296-305`) ends in `_ => {}`, so **`Enter` during a
  live run is swallowed**: a target with line breaks can only be crossed with
  the space bar (discovered while writing `tools/tapes/07-timetrial.tape`,
  which had to type `Space` to get onto the next line). Under "no keystroke is
  silently refused" that key has to mean something — it seals a gap like any
  other whitespace, and keeps its `next text` meaning on the end screen.
- `progress()` is `pos / chars.len()` (`engine.rs:150`) with exactly one
  consumer, the bar at `ui.rs:313`. A gap of 2 newlines is one keystroke but
  3 indices, hence the jump.
- `typed_bar` (`ui.rs:834`) already shows only the current word; what is wrong
  is its contract — its own doc comment says the bar "is also the region the
  user can still undo within". After M2 the region comes from the stroke
  stack and the bar only reports it.

**The replay property, stated exactly.** Keystrokes and target characters do
not have the same count: one whitespace keystroke writes a whole gap
(`type_whitespace`, `engine.rs:271`). So the property is over *engine
keystrokes*: replaying a script of (character | backspace) keystrokes, with a
gap entered and deleted by one keystroke each, must leave the engine holding
the same text as the same script replayed into a plain editor. A script that
hits `x` where a space belongs and then backspaces ends identically in both.

**Data shape.** `pos` stops being a field and becomes derived: strokes are a
strict stack, so `pos` is the end of the last stroke's written range. Each
stroke records the character hit, the first target index it wrote and how
many characters it wrote (1, or the whole gap). Backspace pops the stroke and
clears those slots, which is what makes "one keystroke in, one keystroke out"
true without a second index book. `typed: Vec<Option<Typed>>` keeps its
meaning (per-position outcome, `None` = not typed). A keystroke that lands on
an occupied cell overwrites it, which is how the stray key at a gap becomes a
`Wrong` at the gap's first character and then a `Correct` once the space is
typed.

Totals stay honest: `correct_keys`/`incorrect_keys`, `keylog` and
`word_missed` are **ever-hit** history and are never rewound by backspace, so
accuracy and the misspelled-word report still remember a mistake that was
later deleted. Only the *finish gate* looks at the current state.

## Dependencies

None. No new crates, no flake change, no `Cargo.lock` touch.

## Steps

- [x] M1: dropped 46 bracket-tag lines from the 7 files that carried them
      (`big-plans` 9, `mothership` 8, `story-of-me` 7, `third-eye` 7,
      `start-none` 7, `sharing-is-caring` 6, `cops-confiscated-my-lipstick` 2),
      collapsed the blank runs they opened, trimmed the edges; every text is
      still inside the 20..=900 word range (smallest now 152).
- [x] M1: `section_tag` in `loader/tests.rs`, asserted per entry inside
      `seed_corpus_passes_the_lint_gate`, plus the blank-run rule. Two findings,
      both written up in `notes/corpus-scaffolding.md`: the rule has to be about
      *shape* (≤24 chars, capital start, label-ish charset) because the corpus
      contains code and a naive bracket test flags `[value for value in row]`;
      and the gap rule rejects **three** blank lines, not one — PEP 8 puts two
      between top-level definitions and `algorithms/python/binary-search` failed
      a prose-shaped rule on the first run.
- [x] M1: verified the rule bites — `section_tags_are_caught_and_prose_is_not`
      pins 6 labels in and 10 ordinary lines out.
- [ ] M2: stroke stack in `Session` + `on_backspace` crossing gaps; unit tests
      for unsealing a word, unsealing a paragraph gap (one keystroke), and
      backspace at 0 being inert.
- [ ] M2: remove the fix-now lock in `on_char`; a non-whitespace key at an
      unsealed gap commits `Wrong` at that cell and does not advance past the
      gap; a whitespace key still seals the whole run in one keystroke and
      turns that cell `Correct`. Tests for both orders and for the accuracy
      counters keeping the stray key.
- [ ] M2: `on_practice_key` forwards `Enter` to the session as the whitespace
      keystroke it is (it still means *next text* once the run is finished), so
      a target with line breaks stops needing the space bar. Test: a two-line
      text traversed with `Enter` alone.
- [ ] M3: `remaining_mistakes()`, `first_mistake()`; whole mode refuses to
      finish while `remaining_mistakes() > 0`; `finish_now` in a time trial
      requires 0 mistakes (caller's key handler reports why it did nothing);
      the clock path (`is_early_finish`) untouched. Tests for each path.
- [ ] M4: `progress()` = correct keystroke cells / required keystrokes, where
      required = non-whitespace characters + whitespace runs. Test the exact
      case from the report: a `\n\n` gap moves the bar by one keystroke, and
      backspace moves it back.
- [ ] M4: word bar and footer — the bar shows the current editable region
      (dimming the word before it for context), the footer gains
      `3 mistakes left · backspace to fix`, and the `ui/tests.rs` fixtures
      cover a paragraph-gap run (see the Testing rule in root `AGENTS.md`).
- [ ] M5: the replay test — a ~30-line reference editor (`Vec<char>`,
      insert/delete) in `engine/tests.rs`, a scripted keystroke list per case
      (clean run, wrong letter then backspace, wrong letter then continue,
      stray key at a gap, gap then backspace across it), asserting the engine
      text equals the editor buffer in every case.
- [ ] M5: in-app help (`?` overlay, footer hints) and `doc/architecture.md`
      updated for free editing and the finish gate; `notes/decisions.md`
      records "why the fix-now lock is gone"; backlog note.
- [ ] Gate: `cargo fmt --all --check`, `clippy --workspace --all-targets
      -- -D warnings`, `test --workspace`, `nix flake check`.

## Notes / open questions

- `Session::typed_text()` (the bar's source) is documented as "backspace pops
  it, the retry re-appends" — with the stroke stack it becomes a projection,
  which is what `typed_bar` wants anyway; keep the return type `&str`-shaped
  if possible so the UI barely changes.
- The finish gate means a run can sit at the end of the slice with the cursor
  nowhere to go. The footer must say why, or it reads as a freeze (M4).
- Not in this plan, deliberately: arrow-key movement (the cursor can only
  ever sit at the end of the typed prefix), paste/import, and any change to
  how slices are cut.
- After M2 the config screen's `r` restart and the history recording are
  unchanged; a run that was corrected after mistakes records the mistakes it
  ever had, which is what the weakness model needs.
