# typetrainer — the stats tab (`s`) with history, its run menu, a run
# replay and the *Go to Text* crosslink to the Texts tab.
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
# Esc opens the quick menu over the run; `r` restarts it there, Esc types on.
Escape
Sleep 0.3s
Type "r"
Sleep 0.4s
Escape
Sleep 0.3s
Set TypingSpeed 320ms
Type "TO MRS. BIXBY."
Sleep 0.8s
# The run is finished, so `s` answers from practice itself: straight to stats.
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
# run keys `t`/`s` (round 12) cross to the Texts tab since plan
# `texts-tab`: *Go to slice* opens the run's text as its own page —
# the meta card above the preview, the node rows under the text row in
# the sidebar — above a marker that keeps the way back to this list.
Escape
Sleep 0.3s
Escape
Sleep 0.3s
Type "s"
Sleep 0.5s
Screenshot "target/screenshots/13-showtext.png"

# The crosslink escapes as a unit (the owner's review): one Esc closes
# the page and pops the marker together, back on the stats list the
# jump came from. From the root, Esc steps out of the row scope and out
# of the tab; the quick menu takes the last one and `q` quits from it.
Escape
Sleep 0.3s
Escape
Sleep 0.3s
Escape
Sleep 0.3s
Escape
Sleep 0.3s
Type "q"
