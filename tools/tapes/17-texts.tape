# typetrainer — the Texts tab (plan `texts-tab`): the corpus as a
# directory tree, a text's page of its own, and the run keys' crosslink.
#
# The first instance types one run of `Fat Dracula · Verse 1` (seed 57
# lands the dart on that node, as in tapes 15 and 16) so the log holds
# a run for the crosslink at the end. The second instance walks the
# explorer with the only literal keys it answers — `Enter` opens the
# highlighted row, so the walk follows the alphabetically-first path
# Built in ▸ Algorithms ▸ Bash ▸ *Word Frequency*, whose page then
# shows its meta card, its node rows and the slice map (`v`). Alt
# chords and the wheel are out of a tape's reach (tools/README.md), so
# everything off the first row is a `TestBackend` story.
Set Width 1250
Set Height 620
Set FontSize 14
Set Padding 18
Set Theme "Catppuccin Mocha"
Set TypingSpeed 60ms
Set WaitTimeout 8s
Env "TYPETRAINER_SEED" "57"

Type "./target/debug/typetrainer --category songs --language en --mode whole --window-words 60"
Enter
Sleep 2.5s
# The quick menu over the run answers `n`: the seeded dart lands on the
# `Verse 1` node; the second Esc closes the menu and typing can start.
Escape
Sleep 0.5s
Type "n"
Sleep 0.8s
Escape
Sleep 0.5s
Type "Behold the day we walk into the grey,"
Space
Type "A sacrosanct return to this decay."
Space
Type "A time to decompose,"
Space
Type "A fitting end I know."
Space
Type "The last of all the toil you sweat in vain..."
Sleep 0.8s
Escape
Sleep 0.3s
Type "q"
Sleep 0.5s

# Two `Tab`s from practice: onto config, then onto the texts tab (the bar
# order is practice · config · texts · stats · help): the explorer at the
# corpus root, its one source row, the counts column, and the key lesson
# in the footer — alt walks the tree, enter opens.
Type "./target/debug/typetrainer"
Enter
Sleep 2.5s
Tab
Sleep 0.4s
Tab
Sleep 0.4s
Screenshot "target/screenshots/17-explorer.png"

# `Enter` opens the highlighted row: Built in, then its categories —
# nine directories with their text counts, the location bar above the
# lists already walking the path.
Enter
Sleep 0.4s
Screenshot "target/screenshots/17-tree.png"

# Three steps deeper still — Algorithms, Bash. The text row needs no
# `Enter` to be readable: the selected text previews at once, the meta
# card above the reading pane (the owner's review), and `v` rides its
# slice map over the peek too (review round 2). `Enter` on the pair's
# one text then opens its page with that map — its node rows join the
# sidebar under the text row, the crumb strip appears at the foot.
Enter
Sleep 0.3s
Enter
Sleep 0.4s
Screenshot "target/screenshots/17-preview.png"
Type "v"
Sleep 0.4s
Screenshot "target/screenshots/17-peekmap.png"
Enter
Sleep 0.5s
Screenshot "target/screenshots/17-page.png"

# The page carries the peek's map in, and `v` cycles it on over the
# preview — a hue per sibling under the marker rules, then the two
# together: the `Part` children one shade under their parent.
Type "v"
Sleep 0.4s
Screenshot "target/screenshots/17-colors.png"
Type "v"
Sleep 0.4s
Screenshot "target/screenshots/17-both.png"

# The crosslink: `Tab` to the stats list, `Enter` menus the stored run,
# four steps down and `Enter` pick *Go to Slice* (the 2026-12-21
# review's menu, which took the crosslinks off the plain keys) — the
# page of Fat Dracula opens with the run's own node row lit and its
# first line scrolled up, the escape strip holding the marker that leads
# back to this list. The slice map of the text just read rides over too:
# it is a viewing mode, kept across entries (the owner's review), so
# here it opens in `both`.
Tab
Sleep 0.3s
Enter
Sleep 0.4s
Down
Sleep 0.15s
Down
Sleep 0.15s
Down
Sleep 0.15s
Down
Sleep 0.3s
Enter
Sleep 0.6s
Screenshot "target/screenshots/17-crosslink.png"

Escape
Sleep 0.3s
Escape
Sleep 0.3s
Type "q"
