# typetrainer — the recommendation configuration (`Esc` then `f`): five rows of
# weighted criteria. Tab lands on the length row and a couple of nudges make
# one row active, so the image shows both an off row and a live one.
Set Width 1000
Set Height 620
Set FontSize 14
Set Padding 18
Set Theme "Catppuccin Mocha"
Set TypingSpeed 14ms
Set WaitTimeout 8s

Type "./target/debug/typetrainer --id books/en/alice --mode whole --window-words 80"
Enter
Sleep 1.2s
Escape
Sleep 0.4s
Type "f"
Sleep 0.6s
Tab
Sleep 0.2s
Right 8
Sleep 0.2s
Up 2
Sleep 0.6s
Screenshot "target/screenshots/04-reco.png"

Escape
Type "q"
