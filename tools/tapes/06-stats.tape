# typetrainer — the stats tab (`Tab` ×3: practice → config → texts →
# stats) at its very start: every tape gets a wiped data dir of its own, so
# this log is empty — what day one really looks like. With a real log, see
# 13-stats.tape.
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
Tab
Sleep 0.4s
Tab
Sleep 0.4s
Tab
Sleep 0.8s
Screenshot "target/screenshots/06-stats.png"

# An empty log is the tab's home at once: one Esc leaves the tab for the
# run, the next opens the quick menu over it — `q` quits from there.
Escape
Sleep 0.3s
Escape
Sleep 0.3s
Type "q"
