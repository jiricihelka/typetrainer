# typetrainer — the first screen: practice, nothing typed yet.
#
# Tape contract (tools/README.md): pin the text id, pin the canvas, sleep
# instead of racing, exit cleanly. VHS 2.0 has no `Run` and no `--out`, so the
# program is started the way a person starts it — typed, then Enter — and the
# `Screenshot` path is the output. $XDG_DATA_HOME comes from the wrapper, so a
# tape never reads or writes the real history.
Set Width 1000
Set Height 620
Set FontSize 14
Set Padding 18
Set Theme "Catppuccin Mocha"
Set TypingSpeed 12ms
Set WaitTimeout 8s

Type "./target/debug/typetrainer --id recipes/en/vinaigrette --mode whole"
Enter
Sleep 1.5s
Screenshot "target/screenshots/01-practice.png"

Escape
Type "q"
