# typetrainer — the help tab, reached with `?` from config.
#
# The app's only manual lives here (root AGENTS.md): colours, free editing,
# the finish gate, the key map and which palette the terminal actually got.
Set Width 1000
# 760px, not the usual 620: the manual is a 41-row panel since the
# texts tab joined it (plan `texts-tab`), and at 620 the terminal would
# clip its bottom sections.
Set Height 760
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
