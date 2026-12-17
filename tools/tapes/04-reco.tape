# typetrainer — the recommendation configuration (`Esc` then `f`): a cursor
# and select screen. The cursor walks down to the length row, enter selects it
# (starting it at `preference`), the slider moves and the relevance climbs to
# `requirement`, so the image shows a selected row with its help line next to
# off rows.
Set Width 1000
Set Height 620
Set FontSize 14
Set Padding 18
Set Theme "Catppuccin Mocha"
Set TypingSpeed 14ms
Set WaitTimeout 8s

Type "./target/debug/typetrainer --id books/en/alice --mode whole --window-words 80"
Enter
Sleep 1.2s
Escape
Sleep 0.4s
Type "f"
Sleep 0.6s
Down
Sleep 0.2s
Enter
Sleep 0.2s
Right 8
Sleep 0.2s
Up 2
Sleep 0.6s
Screenshot "target/screenshots/04-reco.png"

Escape
Type "q"
