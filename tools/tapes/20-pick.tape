# typetrainer — pick-a-slice-range practice (plan `improved-ui` M3).
#
# One instance walks the explorer to a text with a named tree (the
# alphabetically-first path Built in ▸ Algorithms ▸ Bash ▸ *Word
# Frequency*, as in tape 17) and presses `r` on its text row: the range
# picker floats over the page, one row per node. `↓` walks the START
# cursor (the end rides along) and `enter` starts the run over the span —
# practice, with the picked slice awaiting the first keystroke. The
# quick menu over that run holds no `n`/`p` (there is no recommender
# walk to walk) but a `b` that quits the run back onto its page.
Set Width 1250
Set Height 620
Set FontSize 14
Set Padding 18
Set Theme "Catppuccin Mocha"
Set TypingSpeed 60ms
Set WaitTimeout 8s

Type "./target/debug/typetrainer"
Enter
Sleep 2.5s
# Two `Tab`s onto the texts tab, then `Enter` down the first row of
# every directory until the page of Word Frequency opens, its node rows
# under the text row in the sidebar.
Tab
Sleep 0.3s
Tab
Sleep 0.4s
Enter
Sleep 0.3s
Enter
Sleep 0.3s
Enter
Sleep 0.3s
Enter
Sleep 0.5s

# `r` on the text row opens the picker: both cursors on the first node,
# the footer teaching its two keys. `↓` walks the start cursor down the
# node list (the span follows it); `Shift+↓` would reach the end, but a
# Shift+arrow chord is out of a tape's reach (tools/README.md), so the
# two-cursor span is a `TestBackend` story. `enter` runs what the span
# covers.
Type "r"
Sleep 0.5s
Screenshot "target/screenshots/20-picker.png"
Down
Sleep 0.3s
Screenshot "target/screenshots/20-span.png"

# The span starts at once: practice, the footer back to typing's own,
# the clock waiting for the first keystroke.
Enter
Sleep 0.5s
Screenshot "target/screenshots/20-run.png"

# The quick menu of a picked run: `b` where `n`/`p` were. `b` quits the
# run — nothing was typed, nothing is recorded — and lands on the text's
# page the pick came from.
Escape
Sleep 0.4s
Screenshot "target/screenshots/20-quick.png"
Type "b"
Sleep 0.5s
Screenshot "target/screenshots/20-back.png"

# The crosslink `b` landed on escapes as a unit onto practice; one more
# Esc opens the quick menu again and `q` quits from it.
Escape
Sleep 0.3s
Escape
Sleep 0.3s
Type "q"
Sleep 0.4s
