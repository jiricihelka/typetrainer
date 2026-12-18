# typetrainer — the stats drill-down (plan improved-statistics, rounds 2–3).
#
# Two finished runs from two categories (a letter and a poem) give the
# tree something to show. The tape enters the `texts` row, walks
# category ▸ language ▸ text, opens the run menu over the text page
# (dimmed behind it), then switches the page's own selection to the
# slice row — the view follows without another layer being pushed.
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
Type "q"
Sleep 0.5s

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
Type "s"
Sleep 0.8s

# `all` → `texts` (the last root row) → open it: the category list.
Type "Right 2"
Sleep 0.3s
Type "o"
Sleep 0.5s
Screenshot "target/screenshots/14-categories.png"

# letters ▸ en — the location line grows one segment per layer.
Type "o"
Sleep 0.4s
Type "o"
Sleep 0.5s
Screenshot "target/screenshots/14-text.png"

# `o` opens the text *page*: the text itself as first entry, its slices
# below. Enter menus the run — the popup dims the page behind it.
Type "o"
Sleep 0.4s
Enter
Sleep 0.5s
Screenshot "target/screenshots/14-menu.png"

# Esc closes the menu; → switches to the slice row and the whole view
# follows — the location line names the slice, the list shrinks to the
# runs overlapping it. No layer was pushed.
Escape
Sleep 0.3s
Type "Right"
Sleep 0.5s
Screenshot "target/screenshots/14-slice.png"

# q quits from anywhere on the stats tab.
Type "q"
