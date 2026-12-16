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

## Cost model of a session

One LLM slot on the inference server (see `decisions.md` 2026-12-16), so
the expensive unit is a **model round-trip**, not the bytes in or out.
Prefer one turn that issues many independent host-side calls (they run
concurrently on the host's CPU) over many small turns, and read whole files
rather than probing them line by line. Never spawn subagents.
