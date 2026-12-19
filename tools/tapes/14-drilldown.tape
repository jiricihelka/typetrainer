# typetrainer — the stats sidebar tabs (plan improved-statistics, rounds
# 5–7).
#
# A prose run (a stanza of The Tyger) and a code run (a timed run at the
# head of a shell script) give the by-lang tab two languages and the
# kinds below `by type` two rows of their own. The tape opens the stats
# tab on the Lang tab, steps into by type with `l` — its tabs inside
# the sidebar's top border, the log's kinds below — menus the prose
# run, jumps to the text's page via "text info" (which fills the chain
# and shows it as `By Type │ Poetry │ English │ The Tyger`), and
# ends on the full-screen slice view. The Alt chords that drive the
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
Escape
Sleep 0.3s
Type "s"
Sleep 0.8s

# The Lang tab: its tabs sit inside the sidebar's top border (`by lang
# │ by type`, the active tab bold in the accent, the quiet one grey),
# `all` and one row
# per language, most-run first, the run counts flush in one right
# column.
Screenshot "target/screenshots/14-lang.png"

# `l` steps into by type — the accent moves with the tab, the list shows
# the log's kinds, and the language row is left behind (entering is
# clean).
Type "l"
Sleep 0.4s
Screenshot "target/screenshots/14-types.png"

# `j` highlights the older (Tyger) run — newest first, so it sits below;
# Enter opens its menu — the one dialog that dims its page, colour-coded
# like the table.
Type "j"
Sleep 0.3s
Enter
Sleep 0.4s
Screenshot "target/screenshots/14-menu.png"

# `j` Enter = "text info": not a view but a jump — the page of this
# text with its whole chain filled from the id, the foot's escape
# stack `» By Type │ Poetry │ English │ The Tyger`, its sidebar
# listing the text and its practiced slices.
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

# Esc pops one layer each — the view, the menu, the page — then one
# step back per press: level to the language, to the kinds, out to the
# lang tab and off the stats tab; `q` then quits from where you type.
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
Escape
Sleep 0.3s
Type "q"
