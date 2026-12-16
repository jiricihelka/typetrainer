# Agent tooling gotchas (this host)

Facts about the tools available in an agent session, learned the expensive
way. Nothing here is about the project itself.

## Editing files

- The `edit` tool dropped long / backtick-heavy `oldString`/`newString`
  params repeatedly (2026-12-16, practice-stats): it reported the args as
  missing while short edits to the same file worked. Workaround that did
  work: a perl script written with `cat > /tmp/opencode/x.pl <<'EOF'`
  doing exact `index`/`substr` replacements with an occurrence count
  assertion (`die "found $n, want $want"`), so a silent mis-edit is
  impossible. `sed -i 'Nr file'` is fine for replacing one known line.
- Keep perl heredoc bodies on their **own lines**: `my $s = <<'X';` followed
  by content on the *same* line is parsed as code (backticks in Rust doc
  comments then blow up the script).
- Heredocs themselves are accepted by the host shell (zsh) — the older
  claim in `decisions.md` that "the portable shell scanner rejects heredocs"
  did not reproduce on 2026-12-16.

## What is on PATH

`perl` and `gawk` yes; **`python3`/`python` no**. `ripgrep`/`sed`/`git`/
`nix` yes. No `rust`/`cc` outside `nix develop` (AGENTS.md).

## Cost model of a session (owner numbers, 2026-12-16)

One LLM slot; measured **~70 tok/s generated, ~2000 tok/s read**. So input
is ~30× cheaper than output, and idle server time is pure waste.

- **256k window**, and prefix caching is warm only inside one session (a
  subagent switch = cold re-prefill — see the AGENTS.md gotcha). Within a
  session, growing the context is cheap; overflowing it is fatal. So read
  what you will use: whole files when central, `grep` + `sed -n 'a,bp'`
  when not, and never `cat` a big log — filter it on the host first.
- Generate sparingly: short replies, minimal tool-call payloads, targeted
  `perl`/`sed` edits instead of re-emitting a whole file with `write`.
- Batch independent host-side calls in one turn (they run concurrently on
  the host CPU) rather than making many small turns — the unit of waste is
  the round trip plus the tokens written, not the tokens read.
- Never spawn subagents.
