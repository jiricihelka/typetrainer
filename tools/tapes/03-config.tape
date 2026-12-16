# typetrainer — the configuration screen (`Esc` from practice): the key map
# and the run's identity. Judged on whether the keys are findable at a glance.
Set Width 1000
Set Height 620
Set FontSize 14
Set Padding 18
Set Theme "Catppuccin Mocha"
Set TypingSpeed 14ms
Set WaitTimeout 8s

Type "./target/debug/typetrainer --id books/en/alice --mode whole"
Enter
Sleep 1.2s
Escape
Sleep 0.6s
Screenshot "target/screenshots/03-config.png"

Type "q"
