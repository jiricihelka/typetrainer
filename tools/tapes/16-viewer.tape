# typetrainer — the slice map in the text viewer (plan `named-slices` M7/M8).
#
# One stored run of `Fat Dracula · Verse 1` (seed 40 lands the dart on
# that node, exactly as in tape 15) walks the viewer story: *Go to Text*
# points the sidebar at the text, *View Text* opens the plain reader,
# and `s` cycles the four map states — markings (a marker rule per
# node), colours (the recursive palette: a hue per sibling, darker per
# nesting level), and both. Then `s` *to slice* and `v`: *View Slice*
# opens already on *both*, the viewed node accented on the rules and
# bold in its hue — the slice seen inside its text.
#
# The last session is a timed run at the head of *Dorian Gray*, whose
# `Part 1`/`Part 2` nodes nest inside `Paragraph 2`: its reader in
# *colours* is where the recursion shows on screen (`16-nested`).
Set Width 1250
Set Height 620
Set FontSize 14
Set Padding 18
Set Theme "Catppuccin Mocha"
Set TypingSpeed 60ms
Set WaitTimeout 8s
Env "TYPETRAINER_SEED" "40"

Type "./target/debug/typetrainer --category songs --language en --mode whole --window-words 60"
Enter
# The generous first sleep: this tape usually renders right after a
# build, and `n` typed before the app is up derails every later block.
Sleep 2.5s
# Esc to config, `n` = the seeded dart onto the `Verse 1` node, Esc
# back to practice — then one `Space` per line gap (one whitespace key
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
# (`Escape` first: the fresh instance opens ON practice, where `s` is a
# typed keystroke, not the stats key — that key lives on the config tab.)
Type "./target/debug/typetrainer"
Enter
Sleep 2.5s
Escape
Sleep 0.3s
Type "s"
Sleep 0.8s

# Enter — the run's menu; Enter — *Go to Text*: the sidebar of the tab
# in view fills its chain and stops on the Fat Dracula row.
Enter
Sleep 0.4s
Enter
Sleep 0.4s

# `v` — the plain reader for the selected sidebar row (the row's own
# menu would need an Alt chord, which no tape can send): the whole
# text, wrapped, plain.
Type "v"
Sleep 0.6s
Screenshot "target/screenshots/16-plain.png"

# `s` — markings: a `──── Verse 1 ────` rule before every node of the
# song, the reader's own ink untouched.
Type "s"
Sleep 0.6s
Screenshot "target/screenshots/16-marks.png"

# `s` — colours: no rules, just the recursive palette, every node in
# its sibling hue.
Type "s"
Sleep 0.6s
Screenshot "target/screenshots/16-colors.png"

# `s` — both at once; the next `s` would return to plain.
Type "s"
Sleep 0.6s
Screenshot "target/screenshots/16-map.png"

# Esc back onto the text page; `s` *to slice* focuses the run's own
# node row; `v` opens *View Slice* — which opens already on *both*,
# the viewed node's rule accented and its text bold in its hue.
Escape
Sleep 0.3s
Type "s"
Sleep 0.4s
Type "v"
Sleep 0.6s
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
# Escape retires the results banner to config; `s` opens stats, where
# the newest run — Dorian — is already the selected row.
Escape
Sleep 0.3s
Type "s"
Sleep 0.8s
Enter
Sleep 0.4s
Enter
Sleep 0.4s
# `v` the reader, `s` `s` to *colours*: the unattributed head before
# `Paragraph 1` stays plain, and the `Part` children of `Paragraph 2`
# read as lighter and darker variants of their parent's single hue.
Type "v"
Sleep 0.6s
Type "s"
Sleep 0.4s
Type "s"
Sleep 0.6s
Screenshot "target/screenshots/16-nested.png"

Escape
Sleep 0.3s
Type "q"
