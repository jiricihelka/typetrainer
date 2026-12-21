# typetrainer — the Recommender page (`Tab` from practice): the one panel
# of plan `improved-config` round 2 M8. The cursor opens on the *set* row;
# one `Down` steps to the length row, enter selects it (starting it at
# `preference`), the slider moves and the relevance climbs to
# `requirement`, so the image shows a selected row with its help line next
# to off rows and the filters row under the gauges, folded shut. 1250px
# wide: the selected row's footer names its edit keys too and wants the
# room.
Set Width 1250
Set Height 620
Set FontSize 14
Set Padding 18
Set Theme "Catppuccin Mocha"
Set TypingSpeed 14ms
Set WaitTimeout 8s

Type "./target/debug/typetrainer --id books/en/alice --mode whole --window-words 80"
Enter
Sleep 1.2s
Tab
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

Type "q"
