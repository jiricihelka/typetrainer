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

## Modern lyrics (2026-12-15 batch)

- License truth lives on the artist's own pages, album by album — verify
  each, never trust "artist uses CC" blurbs: on bandcamp the `### license`
  section of the ALBUM page is authoritative (Kellee Maize's Aligned
  Archetype tags CC BY 4.0; Age of Feminine is CC **BY-SA** — SA is not in
  the policy set, so that album is out despite the CC case study saying
  "all of her music").
- Marian Call dedicates songs one by one ("released directly into the
  public domain") — her site's `public domain` tag page lists them; song
  lyrics may only exist in an image's alt text (neighbor).
- Dan Bull CC0'd only the Sharing is Caring single (documented on
  creativecommons.org); no lyrics text on his site, Genius is the sole
  full transcription — for a CC0 work the dedication is what matters,
  reformat the text yourself instead of copying the site's markup.
- Content policy (2026-12-15, owner decision): profanity is fine, but any
  entry containing it carries the tag `explicit` so users can filter on
  it — (re)admitted: City of Champions, Mothership, Third Eye; tagged
  after install: sharing-is-caring.
- Curated set: start-none, big-plans (Maize CC BY), sharing-is-caring
  (Bull CC0), i-was-raised-to-love-my-neighbor (Call PD). Marian Call's
  "The Boulder" joined once the lint word floor dropped 60 → 20 (~52
  words, 2026-12-15: recommender picks lengths later, gate only rejects
  scraps).

## Finding modern CC lyrics at scale (2026-12-15 batch 2)

- The cc-bc index (github.com/handeyeco/cc-bc, `public/urls.json` +
  `tags.json` + `licenses.json`) lists Bandcamp releases by CC license
  id (6 = BY 4.0, 8 = BY-SA) and tags — filter license==6 + vocal-genre
  tags, sort by sales.
- Bandcamp publishes lyrics in the track page JSON-LD
  (`recordingOf.lyrics.text`) and flags them per track in the album
  page's `data-tralbum` JSON (`has_lyrics`) — perl/jq extract, no scraping
  of third-party lyrics sites needed. Album pages state the license
  (`creativecommons.org/licenses/...`).
- Script: /tmp/opencode/bclyrics.sh (extraction), cc-bc filter one-liner
  in shell history; batch 2 found Sunflo'er + Feed Me Jack (CC BY,
  lyrics published) → 6 songs; story-of-me (Maize, BY-SA) proves the
  BY-SA path.
- Editorial non-license rejects: Sugar Horse "Whats your ETA" (raw
  partisan current-affairs politics), Eurobeat Brony (parody/derivative
  uncertainty), Exciting!!excellent!! lyrics published as one unbroken
  line (poor typing material).

## Full-surface sweep, batch 3 (2026-12-15, +14 → 90 texts)

- bcscan pipeline over 160 next-by-sales BY/BY-SA vocal-tag albums:
  52 with published lyrics (~33% — the `has_lyrics` prefilter pays off);
  pass 2 extracted 207 lyric files; hygiene+editorial review shipped 14.
- Non-license editorial rejects found this sweep: Spanish-language lyrics
  (Stonehenge Records comp, Los Blenders — charset lint catches most),
  one French line inside an otherwise-English Candy Says song
  (hummingbird "À pas lents" — swap to another track, charset lint
  saves you), novelty chant tracks (Wazama), satire that reads worse as
  text than sung (Shitty Kickflips "It Isn't Slander"), very-local
  ballot-measure topicality (United Sons of Soft Oil "Rumford Fair
  Housing Act"), cover compilations (start-the-track vols, London Celtic
  Punks rebel-songs comp), instrumentals slipping past genre tags.
- Dead-end sources ruled out: ccMixter API — no lyrics text at all, and
  `search_licenses=by` also matches by-nc; Jamendo — no lyrics display;
  Marian Call's PD tag archive — only two dedications, both used.
- Artist-proven transpo typos in bandcamp lyrics fields ("ofa", "aA") —
  BY entries may be fixed in place (adaptation allowed); note it if ever
  normalizing a BY-SA entry verbatim-ness matters.
- Remaining vetted-but-unshipped pool for the next batch: Glasshouse
  (wolf-and-shark, i-was-an-ocean…), Dan Bull (roots, acknowledge,
  friends-with-benefits), Psalters (psalm-27, altisidora…), Skagos
  (other 3 albums), Sea Cats same-team, Arimelody falling-asleep,
  plus crustband/pupilslicer/tyrannyistyranny unread. Sweep 2 (next 220
  by sales) surfaced Foglake (×15 CC BY albums, lyrics unverified),
  Neurotech (vocal synthwave BY-SA), Dog Park Dissidents, The L-Train,
  Exociety, Psalmone — extraction in flight.

## Sweep 2 results (2026-12-15, batch 4 +8 → 98)

- 49/220 albums had lyrics. Shipped: Fog Lake dragonchaser ×2 (CC BY
  dream-pop), Neurotech ×2 (BY-SA vocal synthwave), Dog Park Dissidents
  bad-dog (BY-SA queer-punk), Exociety ×3 (CC BY post-punk/rap).
- Rejects: The L-Train — concept "rock operas" are My Little Pony fan
  musicals (Celestia/Luna/Sombra cast) — derivative-work policy, same
  as Eurobeat Brony; Psalmone — lyrics pasted with "- Lyrics"/"Verse 1"
  scaffolding, weak as text; Dog Park "Class Struggle"/"Rainbow Drones"
  read as pure shock-slogan; reissue duplicates (DPD/Neurotech/Foglake
  compilations repeat tracks across albums — cite one source page).

## Sweep 3 results (2026-12-15, batch 5 +7 → 105)

- poetry/acappella/choral/spoken-word tags, 120 albums → 25 with lyrics.
  Shipped: Glasshouse annie (narrative BY-SA folk), The Joe klondike-days
  + hire-me (CC BY rap), Poison X Planet eyes-wide-open, Klame
  these-trees, John J Renns the-park + love (BY-SA folk).
- Rejects: Bleeders (grindcore, title-shock + thin texts), Enlia
  (royalty-free vocal SAMPLES pack — audio material), Uncon + Roxy
  Radclyffe (wall-of-text/scaffolded pastes), Asserter (has_lyrics flag
  but no extractable text), Portuguese acts (charset lint corroborates).
- Roxy Radclyffe re-releases the same tracks across 3 albums under
  DIFFERENT licenses (grimdark=BY, meta=BY-SA) — cite the most
  permissive source when picking one up later.

## Sweep 4 results (2026-12-15, batch 6 +3 → 108)

- Deep sales ranks thin out fast: 10/160 albums with lyrics, nearly all
  chezmonplaisir (French — whole project out). Sugar Horse's
  the-live-long-after (CC BY) shipped ×3 — gothic-literary, a different
  register than the partisan "Whats your ETA" that set the earlier
  reject precedent; skipped "Phil Spector In Hell" (serial-abuser
  eulogy, taste) and "Terrible Things Are Happening As We Speak".
- Index mined to ~sales rank 540; further returns diminishing. Vetted
  back-pool (Glasshouse/Dan Bull/Psalters/Skagos leftovers) remains the
  cheapest future growth.

## Corpus-wide typography pass (2026-12-16)

One-time normalization of all 99 non-code `.txt`: double spaces,
space-before-punctuation, common contraction apostrophes (dont -> don't),
bare `i` -> `I`, line-initial + after-.!? sentence caps. **Quotes stay
straight ASCII** `'` `"` (owner decision): typing practice teaches the keys
people actually press; curly typography is what editors insert for you. 
A later same-day rule went further: the lint now HARD-REJECTS
anything off the English keyboard (curly quotes, dashes, ellipsis, accents).
Converted corpus-wide: dash->-- / ---, ellipsis->..., en-text e-acute
de-accented. Sidecar metadata (titles) is exempt: rendered, not typed.
Gotchas:
- Byte-semantics perl: `\p{L}` treats the first byte (`e2`) of any
  multi-byte quote/dash as a letter — line-initial rules must match those
  byte sequences explicitly, and digit-initial lines must BLOCK
  capitalization ("600 million people").
- The after-`...` cap rule misfires mid-sentence — eyeball every ellipsis
  hunk (time-machine "... very clear indeed" reverted).
- Ballad quoting (barbara-allan, lamkin, young-redin): line-leading `"`
  opens speech, trailing `"` closes it (attribution commas sit outside).
  Matters if quote typography is ever restyled.
- Post-pass audit: `git diff` greps for digit-initial caps and `\bI[a-z]`;
  residual `ill`/`gonna` regex hits are legit diction, not misses.

## 2026-12-16 — scaffolding rules in the lint gate

Song section markers (`[Verse 1]`) are now rejected by the gate and stripped
from the 7 texts that shipped them: see `corpus-scaffolding.md`, which is where
that rule and its code-shape caveat live.

## 2026-12-19 — aggressive slice re-pass (named-slices M9)

Owner rule for tree parts: a leaf over 50 **words** gets split; never inside
a sentence; every created part ≥ 20 words (pre-existing short nodes stay);
verse cuts at whole line ends, preferring stanza breaks and punctuated
lines. The pass only **adds** children — names, ranges and ordering of
existing nodes are load-bearing for stored runs. **Parts never nest inside
parts** (owner 2026-12-19): the 3rd tree level is reserved for a
`Chapter > Paragraph > Part` shape, so a split `Part N` is flattened into
its paragraph's flat, sequentially-numbered `Part 1…N` (`P1…N`) series —
never a `Part Na` sub-part. Renumbering the series renames pre-existing
leaf parts too. Sentence split guards `Mr.` style: cut
after `[.?!]"'` only when the next token starts uppercase/quote/digit. A
single sentence over 55 words cannot split — its chunk goes over and the
cut lands right after it. Re-runnable generator rules live in
`plans/named-slices.md` (M9 section); it rewrites sidecars wholesale, so
`git diff` must show ONLY slice-node rows changed.
