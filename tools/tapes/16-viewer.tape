# typetrainer — the slice map on the Texts page (plan `named-slices`
# M7/M8, re-homed onto the Texts tab by plan `texts-tab`).
#
# One stored run of `Fat Dracula · Verse 1` (seed 57 lands the dart on
# that node, exactly as in tape 15) walks the page story: `t` *to
# text* crosses from the stats list to the text's own page — meta card,
# node rows in the sidebar, plain preview — and `s` cycles the four
# map states over the preview: markings (a marker rule per node),
# colours (the recursive palette: a hue per sibling, darker per nesting
# level), and both. Then `s` *to slice* re-aims the same page at the
# run's node: its row lights in the sidebar and the preview scrolls to
# its first line. (The stats *View Text*/*View Slice* reader and the
# row menus need Alt chords VHS cannot send — `TestBackend` tests
# cover them.)
#
# The last session is a timed run at the head of *Dorian Gray*, whose
# `Part 1`/`Part 2` nodes nest inside `Paragraph 2`: its page in
# *colours* is where the recursion shows on screen (`16-nested`).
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
# The generous first sleep: this tape usually renders right after a
# build, and `n` typed before the app is up derails every later block.
Sleep 2.5s
# Esc opens the quick menu over the run, `n` = the seeded dart onto the
# `Verse 1` node (the menu holds), Esc closes it back to typing — then
# one `Space` per line gap (one whitespace key
# writes the whole whitespace run; Type cannot carry a newline).
Escape
Sleep 0.5s
Type "n"
Sleep 0.8s
Escape
Sleep 0.5s
# The dart anchor: the header must read `Fat Dracula · Verse 1` — if
# this shot ever shows another text, every block below is void.
Screenshot "target/screenshots/16-dart.png"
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

# The stats shell; the single stored run is what the run list selects.
# (`Tab` ×3: the fresh instance opens ON practice, and nothing crosses
# tabs but `Tab` itself since round 2 took the `s` crosslinks away.)
Type "./target/debug/typetrainer"
Enter
Sleep 2.5s
Tab
Sleep 0.3s
Tab
Sleep 0.3s
Tab
Sleep 0.8s

# `t` — *to text*: the run's page opens on the Texts tab, the meta
# card above the plain preview, the song's verse rows under the text
# row in the sidebar.
Type "t"
Sleep 0.5s
Screenshot "target/screenshots/16-plain.png"

# `s` — markings: a `──── Verse 1 ────` rule before every node of the
# song, the preview's own ink untouched.
Type "s"
Sleep 0.5s
Screenshot "target/screenshots/16-marks.png"

# `s` — colours: no rules, just the recursive palette, every node in
# its sibling hue.
Type "s"
Sleep 0.5s
Screenshot "target/screenshots/16-colors.png"

# `s` — both at once; the next `s` would return to plain.
Type "s"
Sleep 0.5s
Screenshot "target/screenshots/16-map.png"

# `Tab` walks over to the stats list the jump came from (the pair
# shares one stack, plan `texts-tab`), and `s` *to slice* re-aims the
# page at the run's own node: its row lights in the sidebar and the
# preview scrolls to its first line; one `s` gives the rules back, so
# the node is seen inside its text, named by the bar above the lists.
Tab
Sleep 0.3s
Type "s"
Sleep 0.5s
Type "s"
Sleep 0.5s
Screenshot "target/screenshots/16-slice.png"

Escape
Sleep 0.3s
Type "q"
Sleep 0.5s

# The Dorian Gray session: a timed run at its head, so the newest run
# is Dorian's — and its text is the one whose children nest inside a
# parent (`Part 1`/`Part 2` under `Paragraph 2`).
Type "./target/debug/typetrainer --id books/en/dorian-gray --mode time --seconds 30"
Enter
Sleep 2.5s
Type "The studio was filled with the rich odour of roses,"
Space
Type "and when the light summer wind"
Space
Type "stirred amidst the trees of the garden,"
Sleep 0.5s
Ctrl+D
Sleep 0.8s
# The run is finished, so `s` answers from practice itself and opens
# stats, where the newest run — Dorian — is already the selected row.
Type "s"
Sleep 0.8s
# `t` crosses to Dorian's page, `s` `s` to *colours*: every top node in
# its own hue — and the sidebar's tree is where the recursion lives at
# this terminal size: the `Part` children sit *inside* `Paragraph 2`,
# one indent deeper.
Type "t"
Sleep 0.5s
Type "s"
Sleep 0.4s
Type "s"
Sleep 0.6s
Screenshot "target/screenshots/16-nested.png"

Escape
Sleep 0.3s
Type "q"
