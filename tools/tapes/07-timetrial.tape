# typetrainer — a time trial in progress: the clock, the speed chart growing,
# poetry so the shot also shows how line breaks are drawn.
#
# Note for future tapes: `Type` types its string literally — a `\n` inside it is
# a backslash and an n, never a newline. Press the whitespace as its own key:
# `Space` seals a gap while the run is live (`Enter` works too, but it means
# *next text* on the end screen, so `Space` is the unambiguous choice).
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
