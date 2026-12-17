# Plan: Free editing and a clean finish

Status: done (2026-12-17, M1–M5 on `feat/practice-stats`) — plan moves to
`notes/` once the owner merges the branch.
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
| 2 | Engine: strokes as a stack — backspace unseals across a gap, the fix-now lock is gone, a stray key at a gap is a visible correctable mistake | done |
| 3 | Finish gate: a whole run ends only on a clean text; `remaining_mistakes()` accessors; timed clock unchanged | done |
| 4 | Progress in keystroke units; word bar becomes pure output; footer says what is left | done |
| 5 | Replay-property test against a reference plain-text editor, UI tests, in-app help, docs | done |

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
- [x] M2: `Stroke` stack in `Session`; `pos` is the end of the last stroke and
      `on_backspace` pops one, so a gap comes back in a single key. Tests:
      `backspace_brings_the_previous_word_back`,
      `one_backspace_undoes_a_whole_paragraph_gap`, backspace past 0 is inert.
- [x] M2: the fix-now lock is gone from `on_char`. A non-whitespace key at a gap
      commits `Wrong` at the gap's first cell and advances one cell into it; a
      whitespace key still seals the whole run as one `gap` stroke. Tests:
      `a_stray_key_at_a_gap_is_a_mistake_not_a_no_op` (including the accuracy
      keeping the stray key: 5/6 after it is deleted and re-sealed).
- [x] M2: `on_practice_key` forwards `Enter` as the whitespace keystroke it is
      (`on_type('\n')`), keeping *next text* on the end screen; other
      control/combo keys are ignored rather than typing their bare letter.
      Tests: `a_line_break_seals_like_a_space_and_replays_exactly` (core) and
      the rewritten `enter_on_the_end_screen_starts_the_next_text` (app).
- [x] M3: `remaining_mistakes()`, `first_mistake()`, and `maybe_finish` — a run
      ends at the last cell **only** when clean. `finish_now` (the clock) is
      untouched; the new `try_finish()` is the gated explicit finish and returns
      the count that held it open. Added the key for it: **`Ctrl-D` ends a time
      trial** (not whole mode — ending a whole run early is not offered), with
      no refusal message because the footer already counts the mistakes.
      `first_mistake()` has no UI consumer yet; the `Tab`-to-next-mistake idea in
      the backlog is its. Tests: `the_run_can_be_closed_only_on_a_clean_text`,
      `counts_correct_and_incorrect_keystrokes`,
      `a_wrong_word_still_seals_and_holds_the_run_open`.
- [x] M4: `progress()` = correct strokes / `required_keystrokes` (non-space
      chars + whitespace runs, now a free public function with a doc example).
      A wrong key that is still on the stack is not progress, so the bar cannot
      fill on a dirty text. `progress_counts_keystrokes_and_only_correct_ones`
      and the 5/7 → 3/7 assertions in `one_backspace_undoes_a_whole_paragraph_gap`
      are the exact case from the report.
- [x] M4: `Session::current_word()` replaces the bar's `pos - typed.len()`
      index arithmetic (and `current_word_is_correct` is deleted); the bar colors
      each key by its own outcome instead of "from the first divergence onward",
      and the footer reads its count straight off the session — no new `App`
      state, so nothing can drift. Fixtures cover a paragraph gap
      (`one_backspace_brings_a_paragraph_gap_word_back`,
      `a_wrong_word_still_seals_and_the_footer_counts_the_slip`);
      `tools/tapes/08-gate.png` shows the gate. `config_panel` grew past
      clippy's line budget, so the help block is now `legend()`.
- [x] M5: `assert_replays_like_a_plain_editor` in `engine/tests.rs` — a
      (`Vec<char>`, push/pop) reference editor compared **after every key**, plus
      the no-holes invariant (every cell before the cursor is written). Seven
      scripts: clean, typo+fix, typo+keep going, stray key at a gap, unseal a
      paragraph gap, rewrite a sealed word, backspaces past the start, line break
      via Enter. It caught two of my own wrong scripts (typing past the end of
      the target), which is the assertion working.
- [x] M5: in-app help — the config-screen legend (there is no `?` overlay: help
      is folded into config) now says editing is free and a run ends only when
      clean; `doc/architecture.md` carries the new engine contract and key map;
      `notes/decisions.md` records why the lock is gone and what replaced it.
- [x] Gate: `cargo fmt --all --check`, `clippy --workspace --all-targets
      -- -D warnings`, `test --workspace` (73 core, 83 tui, 85+5 stats,
      12+5 doctests), `nix flake check`.

## Notes / follow-ups

- `Session::typed_text()` kept its `&str` shape (it is the stack projected to
  one character per key), but the bar no longer reads it: it reads
  `current_word()`, which is the region the stack can still reach.
- The gate does leave a run sitting at the last cell with the cursor nowhere to
  go; the footer says `1 mistake left · the run ends once they are fixed` and
  `08-gate.png` is the image of that state. If it still reads as a freeze, the
  next thing to try is pointing at the word (`first_mistake`).
- Deliberately not here: arrow-key movement (the cursor only ever sits at the
  end of the typed prefix), paste/import, any change to how slices are cut.
- Follow-ups filed in `todos/backlog.md`: `Tab` jumping to the next mistake
  (consuming `first_mistake`) and the accepted cost of free editing — fixing an
  early mistake means retyping its tail.
- The weakness model and history recording are untouched: a run corrected after
  mistakes still records the mistakes it ever had, which is what the model needs.
