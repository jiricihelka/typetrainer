# Plan: Profiles — `-p` selects an isolated data and configuration root

Status: **done** 2026-12-18 — six milestones on `feat/profiles` (M4
`$TYPETRAINER_ROOT` and M5/M6 profile management added from owner
follow-ups the same day), awaiting owner review + merge (move to `notes/`
after merging; rebase onto `main` once `feat/history-binary` merges first)
Created: 2026-12-18

## Goal

`typetrainer -p <name>` runs against a **profile**: a data root that shares
nothing with any other profile — its own attempt store, `recommendation.json`
and `keyboard.json`. No flag, or `-p default`, means the **default profile**:
the root of the data dir itself, i.e. exactly today's paths and behaviour.

## Milestones

| # | Milestone | Status |
| --- | --- | --- |
| 1 | `persist`: pure profile resolution (`data_root`, `profile_root`, `*_for(profile)` paths, profile-parameterised `load_history`/`append_attempt`/`reset_history`), unit tests; default paths byte-identical to today | done |
| 2 | CLI `-p/--profile` (clap-validated), startup refusal of `-p` + env override, every persisted surface wired through the profile root, `App.profile`; isolation tests | done |
| 3 | Help panel names the profile, docs, screenshot tape, full gate | done |
| 4 | `$TYPETRAINER_ROOT` — the profile-layout root as env var: replaces the XDG/HOME data dir, works with `-p` (exempt from the refusal), docs + tests + gate | done |
| 5 | `list-profiles` / `delete-profile <name>` subcommands: store summaries (runs, first/last run date), type-the-name delete confirmation, `default` undeletable; tests + e2e | done |
| 6 | `-f/--force` + create-confirm: starting with an explicit `-p` naming a missing profile asks before the session begins (TTY; non-TTY creates, `-f` never asks), docs + gate | done |

## Context

- Owner requirements (`todo.md` conversation, 2026-12-18): `-p/--profile`;
  names `[A-Za-z0-9_-]+`; non-default profiles live in
  `<data>/profiles/<name>/`; "if no profile is selected (or default) the
  functionality must not differ from current".
- **Stacked branch** (owner choice): `feat/profiles` starts on
  `feat/history-binary`, which rewrites the same path-resolution code. When
  history-binary merges, rebase — the profiles commits rebase cleanly
  because they sit on top.
- Crate placement: everything lives in `typetrainer-tui::persist` (paths,
  env, files). Core and stats stay profile-ignorant — they never see a path.

## The layout

```
<data>/                                = $TYPETRAINER_ROOT when set, else
             $XDG_DATA_HOME/typetrainer (else $HOME/.local/share/typetrainer)
├── history/                 default profile: attempt store (history-binary)
├── history.jsonl(.v1.bak)   default profile: legacy log (migration)
├── recommendation.json      per profile
├── keyboard.json            per profile
└── profiles/<name>/         every non-default profile: exactly the four
                             above, inside it — nothing is shared or inherited
```

- Name rule: non-empty, `[A-Za-z0-9_-]+`. The charset alone excludes `.`
  `..` `/`, so a valid name can never escape the `profiles/` directory.
- A profile directory is **created lazily** by the first write (as today);
  `-p newname` simply starts fresh. No copy-in from default, no migration
  between profiles.
- `--reset-history` wipes the *selected profile's* store + log + backup only.
- `$TYPETRAINER_TEXTS` / `--texts` are corpus input, not profile data.

## Decisions (agreed in scope, 2026-12-18)

- **`-p` + env override is refused at startup** (owner choice): passing
  `--profile` explicitly together with a non-empty
  `$TYPETRAINER_HISTORY` / `_HISTORY_DIR` / `$TYPETRAINER_CONFIG` /
  `$TYPETRAINER_KEYBOARD` exits 2 with a message — a silent split of one
  profile's files across two roots is worse than a loud stop. Without the
  explicit flag (implicit default profile) the overrides keep working
  exactly as today, so tests and dev flows are untouched.
- **Validation via clap** `value_parser`: an invalid name is a usage error
  (clap exits 2). `cli.rs` also hosts the pure env-conflict check so the
  refusal rule is unit-testable without launching the process.
- **`$TYPETRAINER_ROOT` is the layout root** (owner follow-up, 2026-12-18):
  when set (non-empty) it *is* the data dir — no `typetrainer/` subdir is
  appended — replacing the whole XDG/HOME lookup: default profile files sit
  directly in it, other profiles in `<root>/profiles/<name>/`. It is the
  one path override that **combines with `-p`** (it defines the root they
  share); the four file/dir overrides stay refused with an explicit
  profile, so `ENV_OVERRIDES` was renamed `ENV_PROFILE_CONFLICTS` to say
  what the list actually is.
- **Subcommands** (owner follow-up 2026-12-18, M5): `list-profiles` and
  `delete-profile <name>` are clap subcommands (`args_conflicts_with_
  subcommands` — no `-p`/action flags alongside). They read the layout under
  the resolved data root only, never the file/dir env overrides.
- **Summary** = one profile's attempt store: `runs` (attempt count) and
  first/last run **dates** (min/max `finished_at`, UTC day). `list-profiles`
  prints `default` first (even at 0 runs, dates `—`) then named profiles
  alphabetically. A store is read **without migration side-effects**
  (`load_store` on the day files, not `load_history`).
- **Delete** (owner choices): `default` is **refused** (it is the data-dir
  root — use `--reset-history`); confirmation is **typing the profile name
  exactly** after printing its summary and path; `-f/--force` skips the
  prompt; a declined/EOF confirmation deletes nothing (exit 1). Deleting
  removes the whole `<root>/profiles/<name>/` directory.
- **Create-confirm** (owner choice, M6): an explicit `-p <name>` whose
  profile root does not exist yet asks `create it? [y/N]` before the TUI
  starts, but **only on a TTY** — non-TTY (CI, pipes) always creates, and
  `-f/--force` never asks. A declined prompt exits 1, nothing created.
  One-shot actions (`--reset-history`, `--stats-lab`) never ask — they
  create nothing. `default` never asks (the data dir itself is not a
  profile that can be "new").
- `valid_profile_name` **moved `cli` → `persist`** so `profile_summaries`
  can validate scanned directory names without depending on the CLI
  (deps flow cli→persist, never back); `cli` keeps only the `value_parser`
  wiring.
- **UI**: help panel history line gains `profile <name>` **only for
  non-default profiles** — `history: 12 attempts · profile rust-drill ·
  <dir>`; the default profile renders exactly as now. `App` grows a public
  `profile: String` field (default `default`), set once in `main`.
- `load_history`/`append_attempt`/`reset_history` take `&str` profile
  parameters (single caller each); `history_path()`-style no-profile helpers
  stay as default-profile wrappers.

## Dependencies

**None.** Resolution is `PathBuf::join` + charset checks; clap already owns
flag parsing. No new deps.

## Steps

- [x] M1: `persist.rs` — `DEFAULT_PROFILE`, `data_root(get)` (extracted
      from `resolve_named`), `profile_root(get, profile)`,
      `history_dir_for`/`history_path_for`/`config_path_for`/
      `keyboard_path_for`, and profile parameters on `load_history`/
      `append_attempt`/`reset_history`/`load_store` call sites. Tests:
      default resolution equals today's exactly; `x` lands under
      `profiles/x/`; env overrides ignore the profile (absolute escape
      hatch — the refusal of `-p` + env is the CLI's job, M2); append +
      load in profile `a` are invisible to `b` and to default; reset is
      scoped. Verify: `cargo test -p typetrainer-tui`.
      (Revision: `valid_profile_name` moved to M2 — it lives in `cli.rs`
      with its only user, `value_parser`; in M1 it would be dead code
      under `-D warnings`.)
- [x] M2: `cli.rs` — `-p/--profile` with `value_parser` validation +
      `conflicting_env(profile_given) -> Option<&'static str>`; `main.rs`
      refusal check, pass the profile to persist calls and `App.profile`.
      Tests: name accept/reject table; conflict check pure. Verify:
      `cargo test -p typetrainer-tui`.
      (As landed: `profile: Option<String>` — `Some` means the flag was
      explicit, which is exactly what the refusal keys on; the override
      list lives in `persist::ENV_OVERRIDES` (single source of truth).
      Real binary: invalid name and each refusal exit 2, `-p drill` paths
      route under `profiles/drill/`, default paths unchanged.)
- [x] M3: `ui.rs` help line for non-default profiles (+ render test);
      `doc/architecture.md` data-dir paragraph, `doc/recommendation-config.md`
      "Where it is saved", `doc/practice-stats.md` env note; new tape
      `12-profile.tape` (run with `-p demo`, help open), screenshots
      re-recorded and reviewed; gate: fmt · clippy `-D warnings` · tests ·
      `nix flake check`. (As landed: the config store line names the profile
      too; the temporary `history_dir()` wrapper was deleted with the wiring.)
- [x] Real-binary e2e (agent shell, no TTY): `-p drill --stats-lab` with a
      seeded per-profile store; refusal of `-p` + env; invalid name exit 2.
      (As run: invalid name and refusal exit 2; `-p drill --reset-history`
      and `--reset-history` name the routed paths; and the screenshot pair
      itself proves the load wiring — tape 12 shows `0 attempts` on profile
      `demo` while tape 10 shows `1 attempts` from the same shared
      `$XDG_DATA_HOME` root: the profile really reads its own store.)
- [x] M4: `ENV_ROOT` in `data_root` (wins over XDG/HOME, empty = unset),
      exempt from the conflict list (`ENV_PROFILE_CONFLICTS`), tests for
      precedence and root+`-p` resolution, doc updates, real-binary e2e
      (rooted reset paths, `-p` + root starts fine, root + file override
      still refused), full gate.
- [x] M5: `persist` — `data_dir()`/`profile_root_for()`, `ProfileSummary`,
      `profile_summary_at` (runs + first/last UTC day via `load_store`),
      `profile_summaries(root)` (default first, named dirs sorted, invalid
      names ignored), `valid_profile_name` moved in from `cli`. `cli` —
      `Command::{ListProfiles, DeleteProfile{name}}` subcommands
      (`args_conflicts_with_subcommands`, name via `value_parser`).
      `main` — list table on stdout; delete: default refused (2), missing
      refused (2), summary printed, confirm by typing the name (`-f`
      skips), remove_dir_all, declined exits 1.
      (As landed: summaries live in `persist/summary.rs`; `list_profiles`
      is infallible. E2e became a **permanent integration suite**:
      `tests/profile_commands.rs` drives the real binary via
      `CARGO_BIN_EXE_typetrainer` against a `$TYPETRAINER_ROOT` scratch
      layout — table contents incl. junk entries ignored, delete by typed
      name, EOF and wrong-name aborts at 1, `-f`, default/missing refused
      at 2, name rule on the positional, flag+subcommand conflicts.)
- [x] M6: `-f/--force` flag; `cli::create_decision(exists, force, tty)` +
      `answered_yes` pure; `main` TUI path asks before the session when an
      explicit named profile has no root yet (TTY only; non-TTY creates
      with a stderr note; declined exits 1). Docs (architecture section +
      help text), full gate.
      (As landed: decision enum named `Gate`; `-f` is a global flag but
      clap's conflict guard rejects it *before* a subcommand too, so the
      scripted form is `delete-profile <name> -f` — pinned by test. The
      gate lives in `main::confirm_new_profile` (main hit clippy's 100-line
      cap otherwise) and only the TUI path reaches it — one-shots create
      nothing. The TTY prompt itself is covered by the pure matrix; a live
      terminal feel-check remains with the owner.)

## Notes / open questions

- Pre-existing data is always the *default* profile's; no migration exists
  or is wanted.
- The four file/dir `$TYPETRAINER_*` overrides stay absolute escape
  hatches — with them set the run is intentionally outside the profile
  layout (hence the refusal). `$TYPETRAINER_ROOT` is the opposite: it
  *moves* the layout, so every profile keeps living inside it.
- Profile name length is unbounded beyond the charset; a 200-char name is
  the user's own problem.
