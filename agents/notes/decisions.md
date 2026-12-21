# Decisions log

Newest last. One short entry per decision: date, what, why.

## 2026-12-15 — Workspace layout (mtw-style)

Split into `typetrainer-core` (pure logic: sessions, scoring, texts) and
`typetrainer-tui` (binary `typetrainer`: loop, state, rendering). Chosen so
domain logic is testable without a terminal and the UI stays a thin layer.
Deps flow one way only. Rules ported from `../mtw` (style) and `../mdt`
(inspiration) per owner instruction.

## 2026-12-15 — Nightly toolchain, pinned in one place

`rust-toolchain.toml` is the single source of truth: rustup honors it
outside Nix; the flake reads the same file via
`rust-bin.fromRustupToolchainFile`. Nightly is used for rustfmt options
(`group_imports`, `imports_granularity`) — not for language features;
prefer stable-compatible code (mdt rule).

## 2026-12-15 — rust-version = 1.88

ratatui 0.30 requires Rust 1.88. Also matters for the MSRV-aware resolver:
with a lower value cargo locks older transitive deps.

## 2026-12-15 — No direct crossterm dependency

ratatui 0.30 splits backends (`ratatui-crossterm`) and re-exports the crate
as `ratatui::crossterm`; a separately declared crossterm would desync.

## 2026-12-15 — Rules live inline in AGENTS.md

Owner decision (2026-12-15, question round): full workflow/git/commit rules
in AGENTS.md itself (mtw pattern) rather than a brief charter + rules doc;
`agents/` is memory only (notes/plans/todos), human docs go to `doc/`,
end-user help lives in-app. Supersedes the init-era `agents/design.md` +
`agents/nix.md` layout (content moved to `doc/architecture.md` and
`notes/nix-workflow.md`).

## 2026-12-15 — Dependency policy: propose + justify (mtw)

New deps are proposed and justified during planning (what/why-not-hand-roll/
size), not gated on per-dep user approval (mdt's stricter rule rejected for
this project).

## 2026-12-15 — Product core: real-text corpus + statistics + recommender

Owner scope decision (phase-1 conversation): the program practices on a
structured corpus of pre-made real texts (category/language dirs; `<name>.json`
metadata sidecar + `<name>.<ext>` content), not generated word lists. Trials:
whole-text and time trial, cut at paragraph boundaries only. Selection:
absolute text-list/set filters + probabilistic slider filters (word count,
avg word length). The main features are the statistics engine and the
recommendation algorithm, measuring mistakes and speed per word, leading
3 chars, trailing 1 char — plus per-key as a 4th axis (owner-approved
addition). Independent switches: record-stats, learn-from-session. Word-list
generation (monkeytype-style) dropped from the roadmap.

## 2026-12-15 — Seed corpus: public domain + CC0 originals, English-first

Bundled texts: public-domain prose (Gutenberg) + CC0 texts written for the
repo; no modern lyrics/copyrighted fiction; `source`+`license` mandatory on
non-original entries (validator-enforced). English content first; the format
stays multilingual so other languages are content-only additions. Feature
order from the scope conversation: `text-corpus` → `run-stats` (stats +
record/learn switches + store) → `recommender` (weakness-driven selection).

## 2026-12-15 — Two screens: minimal typing keys, config holds the hotkeys

Typing has no spare printable keys, so the first cut used `F1`–`F5`/`Tab`
for commands. Revised to a two-screen model (user feedback): the **typing
screen** is minimal — type, `bksp` (undo current word), `Esc` → config. The
**config screen** carries the letter hotkeys (`n`/`p`/`m`/`r`/`f`,
`enter`/`esc` back, `q` quit) where printable keys are free, folds in the
old help overlay, and pauses the session clock (`Session::pause`/`resume`).
The pause is released by the **first keystroke** after returning (like the
fresh-run start), not by leaving config — the footer shows `paused · type
resumes` meanwhile. `Ctrl-C` is the only always-on quit. Printables never
double as commands while typing.

## 2026-12-15 — BY-SA admitted; app will ship MIT/Apache-2.0 dual license

Reverses part of the license-widening note: CC BY-SA 4.0 joins the seed
set because typetrainer (code) will use the Rust dual license and the two
license layers never touch — each `resources/texts` entry is licensed by
its sidecar, SA propagates only to adaptations of *that text* (which stay
labeled BY-SA), and verbatim sharing satisfies SA with attribution
intact. `LICENSES.md` records the per-component split; third-party text
must never be folded into the code license.

## 2026-12-15 — Profanity allowed in corpus, flagged via `explicit` tag

Owner decision after the modern-lyrics batch: profanity is no exclusion
criterion; texts containing it must carry the sidecar tag `explicit` so
the (future) picker/filter UI can hide them. Applied retroactively —
scan corpus with a word-boundary regex when adding entries.

## 2026-12-15 — Seed-corpus license set widened to PD + CC0 + CC BY

Owner decision while sourcing modern-lyric songs: modern lyrics are
publisher-controlled and aggressively enforced, so content must be
artist-dedicated — public domain / CC0 dedications (Marian Call "For the
Public", Dan Bull "Sharing is Caring") or CC BY 4.0 (Kellee Maize). BY-NC
was rejected (encumbers a commercial future); ND/SA are moot for verbatim
reproduction. Attribution for CC BY lives in the sidecar author + source
URL, already surfaced by the results-screen provenance line.

## 2026-12-15 — Agent working constraints (user directive)

Never spawn subagents — the user requires exactly one LLM job running at a
time (cost control). All delegation-like work happens inline in the main
session. Also: always pass explicit timeouts to shell commands (AGENTS
gotcha; the portable shell scanner additionally rejects heredocs — create
files with the write tool instead).

## 2026-12-15 — Words seal only when perfect; one space writes the gap

`on_char` at a whitespace expectation accepts **only** whitespace keys,
and only once every keystroke of the current word hit (backspace is the
exit otherwise — the word bar title says `space refused`). One space
consumes the whole whitespace run, paragraph breaks included. Consequence
tracked deliberately: the end-screen miss list must be **history** (a
`word_missed` flag set the moment a key misses), because final-state
misses no longer exist for sealed words. Corpus text is trimmed at load;
`enter` on the end screen jumps to the next text. Engine keeps a
keystroke `keylog` so `sliding_wpm` (pure) can chart the 5 s average.

## 2026-12-15 — text-corpus implemented on feat/text-corpus

Milestones 1-5 done, all gates green incl. `nix flake check`; branch left
for owner review/merge (never merged by agents). Manual TUI run still owed
by the user — headless verification only here (AGENTS.md gotcha).

## 2026-12-16 — Corpus capitalization/punctuation normalized; adaptations stay licensed

Owner decision: typing practice should teach standard conventions, so the
typography pass (spacing, contraction apostrophes, `I`, sentence caps)
applied across the whole corpus — including deliberately lowercase-styled lyrics.
Legally free: PD/CC0 trivially; BY and BY-SA allow adaptations, which remain
under the original license with sidecar attribution. `LICENSES.md` now
records normalization instead of promising verbatim shipping and links each
sidecar `source` for comparison. Diction is NOT corrected (gonna, Scots,
phonetic spellings stay); tech-docs/algorithms code stays untouched. Same-day follow-up: quotation marks stay STRAIGHT
ASCII ' and " — nobody types curly quotes, editors insert them, so curly
typography is the wrong thing to teach in a typing trainer; the whole
corpus was converted back after the first pass.

## 2026-12-16 — Corpus charset = typeable on the language's keyboard (ASCII for en)

Owner decision: no character may appear in practice text unless it is easy
to type on the keyboard of the text's language. Editors auto-insert curly
quotes/dashes/ellipsis, so those are not practice material and the lint
HARD-REJECTS them: seed_char_ok is printable ASCII + newline (English-only
corpus). Converted corpus: `–`->`--`, `—`->`---`, `…`->`...`, and one `é`
de-accented (English text; a future fr entry may keep its own keyboard's
letters — extend the lint per language, do not globalize the exception).
Sidecar metadata (e.g. Kipling's title "If—") is exempt: rendered, never
typed.

## 2026-12-16 — Why "no subagents" (restated; rule moved to AGENTS.md)

An agent broke the 2026-12-15 directive because the rule lived only in this
log, which sessions open on demand. Owner restated it *with the reason*: the
host runs a self-hosted inference server with a **single LLM slot**, so
child sessions never parallelize — they serialize, and each switch reloads
the context. Consequences: (a) never delegate, work inline; (b) do **not**
save tokens — reading whole files and verbose output is free here, while an
idle server is wasted capacity; parallelize host-side commands instead.
Rule now also in AGENTS.md "Gotchas" (always loaded).


## 2026-12-16 — JSON codecs live with the domain type, not in the TUI

`recommendation.json` is produced and read by `RecoConfig::from_json`/
`to_json` in `typetrainer-core`, mirroring `KeyboardProfile::from_json` in
stats; `typetrainer-tui::persist` keeps only the path rules (`resolve_named`,
shared with the attempt log) and the file I/O. Reason: `serde`/`serde_json`
are dependencies of core and stats but **not** of the TUI crate, and adding
them there would touch `Cargo.lock` and force a flake `cargoHash` refresh for
what is really a formatting concern. Deliberate side effect: the file has one
shape (`Saved`/`SavedRow`, private to core), so `Dial`/`RecoConfig` dropped
their `Serialize`/`Deserialize` derives, the three model rows save no
`target`, and a row the file omits means "the built-in default" *including*
its target — not a zero that the use site clamps to the axis minimum.

## 2026-12-17 — Free editing, clean finish (the seal-the-word lock is gone)

Owner requirement: replaying a (character | backspace) script on plain text
must leave typetrainer holding the same text. The old model could not: a key
at a gap while the word was wrong was dropped, and backspace could not cross a
space. So the run became a stack of strokes — `pos` is the end of the last one,
backspace pops one, and nothing is refused. What protects the user instead is
the **finish gate**: a whole run ends only when the text is written and no cell
is wrong (`remaining_mistakes`). Accepted cost: fixing an early mistake means
backspacing back over everything after it.

Consequences worth remembering:

- A stroke records `gap: bool` (it sealed a whitespace run). That flag alone
  defines the word bar's region and keeps "one gap = one keystroke" true in
  both directions.
- Progress counts correct keystrokes against `required_keystrokes`
  (non-space chars + whitespace runs), so a paragraph gap moves the bar by one
  unit and the bar **cannot** reach 1.0 on a dirty text.
- Keystroke totals, `keylog` and `misspelled_words` stay *ever-hit* history:
  deleting a mistake does not launder it out of accuracy or the weakness model.
  Only the gate reads current state.
- Timed trials keep their own rule: the expired clock ends the run even dirty
  (the clock is the mode); `Ctrl-D` is the explicit finish and needs a clean
  text. `Enter` became a whitespace keystroke — it used to be swallowed mid-run
  (a tape could not type a line break, which is how we found it).

## 2026-12-21 — A finished pick/race closes its graph; Practice resets to the recommender

Owner hot fix on `main` after `improved-ui` merged: a race or hand-picked run
used to strand the Practice tab — its finished graph kept coming back on
`Tab`/`Esc`, and the quick menu refuses `n`/`p` for those origins, so the
recommender was unreachable. Ruling: leaving a **finished** pick/race with
`enter`/`b` closes the graph — `back_to_origin` resets Practice to a fresh
recommender run (`next_text` + `restart_trial`) and strips every
`Layer::Link { from: Practice }` marker from the restored trail. A run quit
**before** the end keeps M3's behaviour: its own trial restarts, its origin
stays, and the `back to practice` marker stays with it.

## 2026-12-21/22 — The replay graph marks its clock by recolouring the graph's dots

Owner hot fixes on `main`, in two steps. The run-info speed chart used to
light the whole **played stretch** (line + dot) in the accent hue: that is
gone — the trace keeps its one colour everywhere. The replay's mark is the
**column the clock is playing through**, and it recolours only the graph's
own dots there: a `Marker::Braille` `Line` of two points, `(t, 0)` to
`(t, wpm at t)`, so ratatui merges its braille dots into the filled ones
and no solid rectangle is ever painted over empty plot. Always visible —
the clock has a place even paused, and the finished page shows it at the
right edge.

**Refined twice on 2026-12-22.** First (owner: "make the whole 2 wide column
yellow, so it doesn't flicker"): a `Marker::Braille` grid is **2 dots per cell**,
so one stroke showed half a cell and jumped between its halves as the clock
advanced. Then (owner: "the slider should mirror the graph exactly — no dots
should ever move, only change color") the real cause came out: a canvas layer
*replaces* the symbols of the cells it touches, so **any** second dataset redraws
the graph under the cursor. The mark is therefore not a dataset at all:
`mark_the_clock` (ui.rs) tints the buffer after the chart is rendered — every
cell of the clock's column that the graph dotted keeps its symbol and only
changes fg. `mark_cell` finds the cell (the plot starts after the widest y label
plus the axis; its dot columns step exactly over the axis bounds, two per cell);
a bare cell at the clock — the run's first keystroke — walks to the nearest
painted column, so the mark stays visible without inventing dots. The ui test
asserts the trace's symbols are byte-identical between two clock positions.
