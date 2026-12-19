# typetrainer — the stats sidebar tabs (plan improved-statistics, round 5).
#
# A prose run (a stanza of The Tyger) and a code run (a timed run at the
# head of a shell script) give the by-lang tab two languages and the runs
# table a kind that needs its short name (`algorithms` → `algo`). The tape
# opens the stats tab on the Lang tab, steps to the Texts tab with `l`,
# menus the prose run, jumps to the text's page via "text info", and ends
# on the full-screen slice view. The Alt chords that drive the sidebar
# rows cannot be sent by VHS (see tools/README.md), so every move here is
# a plain key the app binds literally.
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

# The Lang tab: `all` and one row per language, most-run first, the run
# counts flush in one right column, the rows in the table's hues.
Screenshot "target/screenshots/14-lang.png"

# `l` steps to the Texts tab: `all` and the texts of the whole log,
# each listed by its title.
Type "l"
Sleep 0.4s
Screenshot "target/screenshots/14-texts.png"

# `j` highlights the older (Tyger) run — newest first, so it sits below;
# Enter opens its menu — the one dialog that dims its page, colour-coded
# like the table.
Type "j"
Sleep 0.3s
Enter
Sleep 0.4s
Screenshot "target/screenshots/14-menu.png"

# `j` Enter = "text info": not a view but a jump — the page of this
# text, its sidebar listing the text and its practiced slices.
Type "j"
Sleep 0.3s
Enter
Sleep 0.4s
Screenshot "target/screenshots/14-page.png"

# Enter menus the page's run again; four steps down to "show slice" —
# the text itself, the practiced range in reading ink, filling the whole
# screen above the navbar.
Enter
Sleep 0.3s
Type "jjjj"
Sleep 0.4s
Enter
Sleep 0.5s
Screenshot "target/screenshots/14-slice.png"

# Esc pops one layer each: the view, the menu, the page, the tab; `q`
# then quits from the tab's root.
Escape
Sleep 0.3s
Escape
Sleep 0.3s
Escape
Sleep 0.3s
Escape
Sleep 0.3s
Type "q"
