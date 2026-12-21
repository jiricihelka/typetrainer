# typetrainer — the stats sidebar tabs (plan improved-statistics,
# rounds 5–10).
#
# A prose run (a stanza of The Tyger) and a code run (a timed run at the
# head of a shell script) give the by-lang tab two languages and the
# kinds below `by type` two rows of their own. The tape opens the stats
# tab on the Lang tab — its tabs set into the sidebar's top border, one
# row per language, most-run first, no `all` row (round 10) — steps
# into by type with `l`, menus the prose run (the six-item menu of the
# 2026-12-21 review), lets *Go to Text* cross to that text's page on the
# Texts tab (plan `texts-tab`), cycles the slice map over its preview,
# and walks the escape stack back. The Alt chords that drive the
# sidebar rows cannot be sent by VHS (see tools/README.md), so every
# move here is a plain key the app binds literally.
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
# The run is finished; `Tab` ×3 walks over to the stats tab.
Tab
Sleep 0.3s
Tab
Sleep 0.3s
Tab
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
# page, the six actions of the 2026-12-21 review (View Run Info · Race
# Against · Focus Text · Focus Slice · Go to Slice · Go to Text). The
# first kind scopes the list, so its single timed run is what the menu
# offers.
Enter
Sleep 0.4s
Screenshot "target/screenshots/14-menu.png"

# Five steps down and Enter pick *Go to Text*: the page of the run's
# text opens on the Texts tab — the corpus tree in its sidebar, the meta
# card above the preview — while the stats menu waits below a marker,
# `Esc`'s way back. `v` cycles the slice map over the preview: the
# script's node rows gain a marking rule each.
Down
Sleep 0.15s
Down
Sleep 0.15s
Down
Sleep 0.15s
Down
Sleep 0.15s
Down
Sleep 0.3s
Enter
Sleep 0.5s
Screenshot "target/screenshots/14-page.png"
Type "v"
Sleep 0.5s
Screenshot "target/screenshots/14-map.png"

# One Esc closes the crosslink as a unit (the owner's review): page and
# marker go together, back onto the stats menu it crossed from. Esc
# retires the menu. One more steps the root out of the row scope into
# the single `all runs` entry (round 11), the screenshot; two more
# leave the tab for practice and open the quick menu over the run,
# where `q` quits.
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
