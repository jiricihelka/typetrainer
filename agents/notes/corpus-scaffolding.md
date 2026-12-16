# No transcription scaffolding in practice texts

2026-12-16, `plans/edit-model.md` M1.

Lyrics sources (Bandcamp and friends) arrive with marker lines — `[Verse 1]`,
`[Chorus 2X]`, `[Chorus:]`, `[Hook]`, `[Repeat]`, `[Bridge]`. 46 of them sat in
7 song texts (big-plans 9, mothership 8, story-of-me 7, third-eye 7,
start-none 7, sharing-is-caring 6, cops-confiscated-my-lipstick 2) and nowhere
in prose. They are now stripped (blank runs collapsed, edges trimmed) and the
lint gate rejects such a line in **any** text, so an import cannot reintroduce
them: `loader/tests.rs::section_tag`, asserted per entry inside
`seed_corpus_passes_the_lint_gate`.

Two things this cost longer than it should have:

- **The rule is about shape, not brackets.** The corpus contains code, and
  "trimmed line starts with `[` and ends with `]`" flags `[value for value in
  row]` and `[ -f file ]` as song markers. A label is therefore: ≤24 chars,
  starts with a capital, and holds only letters, digits, space, `-`, `.`, `'`
  plus an optional trailing colon. Citations (`[1] A footnote`) and lowercase
  brackets pass, which is the point — the gate guards a curated corpus, it does
  not have to be a parser.
- **Do not impose prose layout on code.** The same pass wanted a "one blank
  line between paragraphs" rule; `algorithms/python/binary-search` failed it
  instantly because PEP 8 asks for two blank lines between top-level
  definitions. The gate rejects a run of **three** blank lines instead — enough
  to catch the debris a stripped line leaves, not enough to care what language
  the text is in.

A stripped tag usually sits where a blank line already separates the blocks, so
removal leaves the paragraph structure alone; check `git diff` for any file
where it did not.
