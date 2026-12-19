# typetrainer — the stats tab (`s`) at its very start: a single logged run
# (the one `05-results` just finished — the data dir is wiped only once per
# script run, so this is what day one really looks like). With a real log,
# see 13-stats.tape.
Set Width 1250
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
Sleep 0.3s
Escape
Sleep 0.3s
Type "q"
