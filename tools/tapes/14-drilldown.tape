# typetrainer — the stats drill-down (plan improved-statistics, round 2).
#
# Two finished runs from two categories (a letter and a poem) give the
# tree something to show. The tape enters the `texts` row, walks the
# breadcrumb trail category ▸ language ▸ text ▸ slice, and opens the run
# menu over the drilled scope — `esc` would now pop exactly one layer
# back up that trail.
Set Width 1000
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

# letters ▸ en — the trail grows one crumb per layer.
Type "o"
Sleep 0.4s
Type "o"
Sleep 0.5s
Screenshot "target/screenshots/14-text.png"

# The text's slices; the run list is now only runs overlapping the
# drilled slice. Enter menus that run, floating over the drilled screen.
Type "o"
Sleep 0.4s
Enter
Sleep 0.5s
Screenshot "target/screenshots/14-menu.png"

# q quits from anywhere on the stats tab.
Type "q"
