# Curating texts into the seed corpus (Gutenberg + hygiene)

Recipes proven while expanding the corpus to 49 texts (milestone 6,
2026-12-15). The lint gate (`loader/tests.rs::seed_corpus_passes_the_lint_gate`)
enforces the result; this note is about producing clean files cheaply.

## Getting a clean plain text from Project Gutenberg

- Find the ebook id: `ebooks/search/?query=…` page, then **verify the
  `<title>`** of the top hits — ids lie (2427 is not the Scarlet Letter;
  the real one is 33).
- Try URLs in order: `files/<id>/<id>-0.txt`, `files/<id>/<id>.txt`,
  `files/<id>/<id>-8.txt`. The `cache/epub/<id>/pg<id>.txt` variant has
  **no blank lines between paragraphs** (awk `RS=""` then matches nothing)
  — prefer a `files/` edition.
- Old files are CRLF: `tr -d '\r'` first, then `grep -c '^$'` to confirm
  the blank-line paragraph format before extracting.
- Frequent artifacts: page-number columns at poetry line ends (`sed` strip
  ` +[0-9]+$`), `_italics_` underscores, `--` for em dashes, `. . .` for
  ellipses, `[15]` footnote markers, footnote blocks, `* * *` rules.

## Extraction recipes (see milestone 6 commits for the scripts)

- Prose: awk `RS=""` paragraph mode, start/stop on distinctive first/last
  sentences, unwrap each paragraph to ONE line, collapse space runs.
- Poetry/songs: keep line structure — cut exact line ranges or awk
  start/stop line patterns; de-indent, keep stanza blank lines.
- Final hygiene pass on every file: no tabs, no trailing spaces, no double
  blank lines, trimmed ends (the loader trims, but keep files honest).

## Gotchas found the hard way

- `include_dir!` corpus additions do NOT retrigger a tui rebuild on their
  own: a cached test run can show a stale embedded corpus (the count tests
  passed with 7 texts after 10 books were already installed). Touch a tui
  source file, or trust only a run that recompiled the crate.
- Hard-coded `entries().len() == 7` in a loader test breaks every corpus
  addition — keep counts as `>=` floors and let the lint gate's MIN_TEXTS
  be the only size assertion.
- The lint gate counts code files by whitespace tokens: a code entry needs
  ~60 real tokens, so no one-liner stubs.
