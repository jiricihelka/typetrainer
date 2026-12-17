# typetrainer — the help tab, reached with `?` from config.
#
# The app's only manual lives here (root AGENTS.md): colours, free editing,
# the finish gate, the key map and which palette the terminal actually got.
Set Width 1000
Set Height 620
Set FontSize 14
Set Padding 18
Set Theme "Catppuccin Mocha"
Set TypingSpeed 14ms
Set WaitTimeout 8s

Type "./target/debug/typetrainer --id books/en/alice --mode whole"
Enter
Sleep 1s
Escape
Sleep 0.4s
Type "?"
Sleep 0.6s
Screenshot "target/screenshots/10-help.png"

Type "q"
