# typetrainer — the stats tab (`s`) with history, its run menu, a run
# replay and the plain text view.
#
# Two finished runs are typed first (one fast, one slow at 320 ms/char so
# there is something to watch mid-replay), because the tab is only worth
# looking at once there is a log. The private data dir is wiped by the
# script, so the list, the chart and the EWPM are the same on every run.
Set Width 1250
Set Height 620
Set FontSize 14
Set Padding 18
Set Theme "Catppuccin Mocha"
Set TypingSpeed 60ms
Set WaitTimeout 8s

Type "./target/debug/typetrainer --id letters/en/lincoln-bixby --mode whole --window-words 3"
Enter
Sleep 1.2s
Type "TO MRS. BIXBY."
Sleep 0.6s
Escape
Sleep 0.3s
Type "r"
Sleep 0.4s
Escape
Sleep 0.3s
Set TypingSpeed 320ms
Type "TO MRS. BIXBY."
Sleep 0.8s
Escape
Sleep 0.3s
Type "s"
Sleep 0.8s
Screenshot "target/screenshots/13-stats.png"

# The highlighted (slowest) run's menu — two actions (plan
# improved-statistics round 10): Go to Text, Replay.
Enter
Sleep 0.4s
Screenshot "target/screenshots/13-menu.png"

# `j` Enter picks Replay (the second item) and catches it mid-keystroke.
# The replay is its own page now: the list does not stand behind it.
Type "j"
Sleep 0.2s
Enter
Sleep 1.4s
Screenshot "target/screenshots/13-replay.png"

# Esc pops the replay back onto its menu, Esc retires the menu. The
# plain reader answers `v` on the selected row (round 12): `s` jumps
# to the selected run's own slice row — the page opens with the text
# and its practiced slices listed — and `v` reads that slice, the
# practiced range in reading ink, metadata under the title, filling
# the whole screen above the navbar. (The row menu's `Alt+Enter` twin
# needs chords VHS cannot send.)
Escape
Sleep 0.3s
Escape
Sleep 0.3s
Type "s"
Sleep 0.4s
Type "v"
Sleep 0.5s
Screenshot "target/screenshots/13-showtext.png"

# Esc pops one layer each: the view, the page, one chain level, the
# level, the release to the whole log, the way out to practice and
# config, where q quits.
Escape
Sleep 0.3s
Escape
Sleep 0.3s
Escape
Sleep 0.3s
Escape
Sleep 0.3s
Escape
Sleep 0.3s
Escape
Sleep 0.3s
Type "q"
