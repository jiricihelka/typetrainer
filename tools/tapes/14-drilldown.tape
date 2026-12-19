# typetrainer — the stats sidebar tabs (plan improved-statistics,
# rounds 5–10).
#
# A prose run (a stanza of The Tyger) and a code run (a timed run at the
# head of a shell script) give the by-lang tab two languages and the
# kinds below `by type` two rows of their own. The tape opens the stats
# tab on the Lang tab — its tabs set into the sidebar's top border, one
# row per language, most-run first, no `all` row (round 10) — steps
# into by type with `l`, menus the prose run (the two-item menu: Go to
# Text, Replay), lets *Go to Text* move the sidebar down the filled
# chain, opens the text's page and its slice view, and quits. The Alt
# chords that drive the sidebar rows cannot be sent by VHS (see
# tools/README.md), so every move here is a plain key the app binds
# literally.
Set Width 1250
Set Height 620
Set FontSize 14
Set Padding 18
Set Theme "Catppuccin Mocha"
Set TypingSpeed 60ms
Set WaitTimeout 8s

Type "./target/debug/typetrainer --id poetry/en/tyger --mode whole --window-words 3"
Enter
Sleep 1.2s
# The window snaps to the stanza, so the tape types the whole first one;
# `Space` seals each line break (Type cannot carry a newline).
Type "Tiger, tiger, burning"
Space
Type "bright"
Space
Type "In the forests of the night,"
Space
Type "What immortal hand or eye"
Space
Type "Could frame thy fearful symmetry?"
Sleep 0.8s
Escape
Sleep 0.3s
Type "q"
Sleep 0.5s

# A timed run at the head of the script — clean, so Ctrl+D seals it.
Type "./target/debug/typetrainer --id algorithms/bash/wordcount --mode time --seconds 30"
Enter
Sleep 1.2s
Type "#!/bin/sh"
Space
Type "# wordcount.sh -- rank the words on standard input by frequency."
Sleep 0.5s
Ctrl+D
Sleep 0.5s
Escape
Sleep 0.3s
Type "s"
Sleep 0.8s

# The Lang tab: its tabs sit inside the sidebar's top border (`by lang
# │ by type`, round 10 set them one space apart; the active tab bold in
# the accent), one row per language with its `▸` mark and the run count
# flush in one right column — each identifier wearing its own hue. The
# bottom border names the row order (` runs ▸ name ▸ recent`, `o`
# cycles it, round 14).
Screenshot "target/screenshots/14-lang.png"

# `l` steps into by type — the accent moves with the tab and the list
# shows the log's kinds, scoped to the first row at once.
Type "l"
Sleep 0.4s
Screenshot "target/screenshots/14-types.png"

# Enter opens the highlighted run's menu — the one dialog that dims its
# page, two items: Go to Text and Replay. The first kind scopes the
# list, so its single timed run is what the menu offers.
Enter
Sleep 0.4s
Screenshot "target/screenshots/14-menu.png"

# Enter = *Go to Text*: no page opens — the chain fills from the run's
# id (`» Statistics │ Algorithms │ Bash` in the foot, round 14: the bar
# names only what was descended), the sidebar lists that pair's texts
# with the run's text highlighted, and the run list follows it. `s`
# then jumps to the run's own slice row: the text's page opens with the
# slices listed under the text row (round 12).
Enter
Sleep 0.3s
Type "s"
Sleep 0.4s
Screenshot "target/screenshots/14-page.png"

# `v` reads the selected slice row — the text with the practiced range
# in reading ink, filling the whole screen above the navbar (the row
# menu's *View Slice* is its Alt-chord twin).
Type "v"
Sleep 0.5s
Screenshot "target/screenshots/14-slice.png"

# Esc pops one layer each — the view, the page — then one step back
# per press: level to the kinds' list under Bash, to the kinds, and out
# of the tab to the single `all runs` entry (round 11 — Alt+← never
# switches tabs, and neither do these Escs); two more Escs then leave
# the tab and the app asks nothing more; `q` quits from config.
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
Screenshot "target/screenshots/14-allruns.png"
Sleep 0.3s
Escape
Sleep 0.3s
Escape
Sleep 0.3s
Type "q"
