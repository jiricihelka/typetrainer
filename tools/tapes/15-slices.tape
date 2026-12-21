# typetrainer — named slices (plan `named-slices`).
#
# The recommender's dart is pinned with TYPETRAINER_SEED (the same seed
# lands on the same slice — the env var exists exactly so this shot can
# repeat): seed 57 over the song pool picks `Fat Dracula`'s `Verse 1`
# node. The first session types that node to the end, so the practice
# header and the results banner read `Fat Dracula · Verse 1` — the name
# replaces the raw char span.
#
# The second session is a timed run at the head of the same song,
# sealed a dozen chars into the chorus, so its stored range names the
# `Verse 1 – Verse 2` join while its keys stop inside the chorus. On
# the `Verse 1` row both runs then carry the SAME node but different
# numbers: the whole run shows its full wpm, the timed run only its
# in-slice keystrokes' pace — the partial metrics of plan
# `named-slices`. The slice column carries the SHORT labels (M6):
# `V1` for the node, `V1 – V2` for the timed run's join.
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
Sleep 1.2s
# Esc opens the quick menu over the run, `n` = next text (the menu holds,
# the seeded dart lands on the `Verse 1` node), Esc closes it again.
Escape
Sleep 0.3s
Type "n"
Sleep 0.6s
# Back to practice — the header now carries the node's name.
Escape
Sleep 0.5s
Screenshot "target/screenshots/15-title.png"

# The node is verse 1's five lines; one `Space` seals each gap between
# lines (a whitespace key writes the whole whitespace run), since Type
# itself cannot carry a newline.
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
Screenshot "target/screenshots/15-results.png"
Escape
Sleep 0.3s
Type "q"
Sleep 0.5s

# A timed run at the head of the same song, sealed a dozen chars into
# the chorus. Ctrl+D ends only a clean run, and a timed run stores the
# range it was offered, so this one is assigned to every slice its
# window spans — while its keys only reach into the chorus.
Type "./target/debug/typetrainer --id songs/en/fat-dracula --mode time --seconds 30"
Enter
Sleep 1.2s
Type "Behold the day we walk into the grey,"
Space
Type "A sacrosanct return to this decay."
Space
Type "A time to decompose,"
Space
Type "A fitting end I know."
Space
Type "The last of all the toil you sweat in vain..."
Space
Type "A dead tonne"
Sleep 0.4s
Ctrl+D
Sleep 0.5s
# The run is finished; `Tab` ×3 walks over to the stats tab.
Tab
Sleep 0.3s
Tab
Sleep 0.3s
Tab
Sleep 0.8s

# The run list is newest first: `Down` (a plain arrow moves the run
# list; the sidebar rows would need an Alt chord, which no tape can
# send) selects the FIRST session's run — the whole run that is exactly
# the `Verse 1` node. `S` = *focus slice* (the 2026-12-21 review): the
# text's stats page opens with that node's row in focus, so the chart,
# the EWPM and the runs table all speak of verse 1 — and the timed run's
# wpm cell there is its in-slice part only, a different number than the
# same run's own full pace.
Down
Sleep 0.4s
Type "S"
Sleep 0.4s
Screenshot "target/screenshots/15-partial.png"

Escape
Sleep 0.3s
Type "q"
