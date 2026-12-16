# typetrainer — a time trial in progress: the clock, the speed chart growing,
# poetry so the shot also shows how line breaks are drawn.
#
# Note for future tapes: `Enter` is the next-text key on the end screen and does
# nothing while a run is live, so a line break in the target is sealed with
# `Space` — any whitespace keystroke writes a whole gap.
Set Width 1000
Set Height 620
Set FontSize 14
Set Padding 18
Set Theme "Catppuccin Mocha"
Set TypingSpeed 10ms
Set WaitTimeout 8s

Type "./target/debug/typetrainer --id poetry/en/if --mode time --seconds 120"
Enter
Sleep 1.2s
Type "If you can keep your head when all about you"
Space
Sleep 0.3s
Type "Are losing theirs and blaming it on you;"
Space
Sleep 0.3s
Type "If you can trust yourself when all men doubt you,"
Sleep 1s
Screenshot "target/screenshots/07-timetrial.png"

Escape
Type "q"
