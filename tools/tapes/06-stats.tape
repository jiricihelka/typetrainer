# typetrainer — the stats overlay (`s`) with an empty history: what a first run
# looks like before there is anything to show. Reproducible because the script
# wipes the private data dir it points $XDG_DATA_HOME at.
Set Width 1000
Set Height 620
Set FontSize 14
Set Padding 18
Set Theme "Catppuccin Mocha"
Set TypingSpeed 14ms
Set WaitTimeout 8s

Type "./target/debug/typetrainer --id recipes/en/pancakes --mode whole"
Enter
Sleep 1.2s
Escape
Sleep 0.4s
Type "s"
Sleep 0.8s
Screenshot "target/screenshots/06-stats.png"

Escape
Type "q"
