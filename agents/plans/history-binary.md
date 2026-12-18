# Plan: History binary store

Status: **done** 2026-12-18 — all three milestones on `feat/history-binary`,
awaiting owner review + merge (move to `notes/` after merging)
Created: 2026-12-18

## Goal

The attempt log becomes an **append-only versioned binary** store with **one
file per day**, per the owner's `todo.md`. The old `history.jsonl` is read
once at startup, migrated into the new store, and renamed
`history.jsonl.v1.bak` — never parsed again.

## Milestones

| # | Milestone | Status |
| --- | --- | --- |
| 1 | `typetrainer-stats`: pure row codec (`encode_row` / `decode_rows` over byte buffers) + UTC day-name math (epoch seconds → `YYYY-MM-DD`), with tests | done |
| 2 | `typetrainer-tui` persist: day-file store — store-dir resolution, load-all-days sorted by name, append (header on create), reset — temp-dir tests | done |
| 3 | One-shot migration (jsonl → day files → rename `.v1.bak`), read-time dedup, env/CLI/help/doc updates, full gate | done |

## Context

- Owner ruling (2026-16, `todo.md` line quoted in the goal) plus the scoping
  decision "read once, rename old" — migration keeps a `.v1.bak` as the user's
  backup; it is never re-read once the rename happened.
- The current split is the model to keep: `typetrainer-stats::history` owns
  the pure codec (`encode_line`/`decode_line`/`parse_log`, `SCHEMA_V = 1` —
  JSONL today), `typetrainer-tui::persist` owns the filesystem
  (`history_path`, `load_history`/`load_from`, `append_attempt`/`append_to`,
  `reset_history`). Binary codec goes to stats (bytes in/out, unit-testable);
  file I/O stays in tui. `Attempt`, `KeyRecord`, `ModeTag` do not change.

### The store format (header version 1)

Store dir with one file per **UTC** day of `finished_at`, named
`YYYY-MM-DD.bin`:

- Header once per new file: ASCII `TTH1` + `u8` version (`1`).
- Then rows, append-only, each a length-prefixed payload (all little-endian;
  floats as IEEE-754 `f64` bit patterns, so a round trip is exact):
  `u32` payload length, then
  `i64 finished_at` · `u8 mode` (0 = whole, 1 = time trial followed by
  `u16` secs) · `u32 start` · `u32 len` · `f64 dur_s` · `f64 wpm` ·
  `f64 acc` · `u16` byte-len + UTF-8 `text_id` · `u32` key count, then per
  key: `f64 at` · `u32 pos` · `u8 ok` · `u32 typed` codepoint (`0` = none —
  the engine never logs NUL).
- Tolerance mirrors the JSONL reader's philosophy: an unknown version byte
  rejects that one file with a note; a truncated or malformed **tail** row
  (the realistic crash-during-append damage) is dropped with everything
  before it kept, reported once.
- `f64` everywhere rather than `f32`: round-trip equality keeps the tests
  boring, and a keystroke costs ~17 bytes against the ~70 of JSONL.
- Day naming: `finished_at.div_euclid(86_400)` to a civil date via
  days-from-civil (Hinnant's algorithm, ~15 lines, pure). File names then
  sort lexicographically = chronologically.

### Migration — read once, rename old

`load_history` first runs the migration: if the legacy `history.jsonl`
exists, parse it with the **kept** `parse_log` (it becomes the v1 reader),
append every attempt to its day file, then rename the file to
`history.jsonl.v1.bak` and note "migrated N attempts". The rename is what
makes it once-only; a crash between appending and renaming would replay, so
the loader **deduplicates** attempts by `(finished_at, text_id, start, len)`
(first wins) and mentions any dedup in the note.

### Surfaces that follow

- Env vars: `$TYPETRAINER_HISTORY_DIR` (new) points at the store dir;
  `$TYPETRAINER_HISTORY` keeps its old meaning — the v1 *file* — and is
  consulted only by the migration. Defaults: store `<data>/history/`,
  legacy `<data>/history.jsonl` (`<data>` = `$XDG_DATA_HOME/typetrainer` or
  `$HOME/.local/share/typetrainer`).
- `--reset-history` removes the store dir **and** the legacy file **and**
  the `.v1.bak` — a wipe is a wipe.
- The help panel's `history: N attempts · <path>` line names the store dir;
  `doc/` mentions of `history.jsonl` (persistence paragraphs) gain the store.

## Dependencies

**None.** The framing is hand-rolled over `u*::from_le_bytes` (~150 lines:
self-documenting, and a bespoke format is the point — serde binary formats
bake their layout into the dependency). No `chrono`: the one date algorithm
above is all the calendar the store needs.

## Steps

- [x] M1: stats row codec + day name (`src/history.rs` or a `row` submodule);
      tests: full round trip (unicode id, typed char, zero keys), truncated
      tail keeps earlier rows + note, unknown version rejects the buffer,
      known epoch↔date fixtures (epoch day 0, a leap day, today).
      Verify: `cargo test -p typetrainer-stats`.
- [x] M2: persist store I/O: `history_dir()`, load-all (files sorted by name,
      bytes concatenated through the tolerant decoder), append (one buffered
      write: header when creating + row), reset; temp-dir tests incl. an
      attempt landing in *yesterday's* file by timestamp.
      Verify: `cargo test -p typetrainer-tui`.
- [x] M3: migration + dedup wired into `load_history`; reset/help/docs;
      end-to-end temp-dir test: v1 fixture → attempts load, day files exist,
      jsonl renamed, a second load adds nothing and never re-migrates.
      Verify: `cargo test --workspace`.
- [x] Gate: `cargo fmt --all --check` · `clippy --workspace --all-targets
      -D warnings` · `test --workspace` · `nix flake check`.

## Notes / open questions

- **Source-selection merged 2026-12-18 (PR #2)**; branch rebased onto the
  moved-up `main` (only `agents/README.md` overlapped). Both branches
  touched `persist.rs`/`persist/tests.rs`, in different areas, and the
  rebase confirmed the overlap was index-only.
- `.bin` as the extension is a naming call, nothing depends on it.
- Landed as `history/binary.rs` (the plan's "or a `row` submodule");
  `resolve_dir` derives the default store from the **legacy file's parent**,
  so a lone `$TYPETRAINER_HISTORY` dev override redirects the whole store.
- The tui wrappers `load_from`/`append_to` were dropped as dead code (the
  bin never needed them after migration); the public v1 codec stays exported
  from `typetrainer_stats::history` (`parse_log`/`encode_line`) as planned.
- `parse_log`/`encode_line` stay exported (the v1 reader is part of the
  public story: backups can always be re-imported by restoring the `.bak`).
