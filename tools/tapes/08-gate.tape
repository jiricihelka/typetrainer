# typetrainer — the finish gate: every character is typed, one is wrong, and the
# run refuses to end. The footer is what tells you why the cursor has nowhere
# to go; the results screen only appears once the text is clean.
Set Width 1000
Set Height 620
Set FontSize 14
Set Padding 18
Set Theme "Catppuccin Mocha"
Set TypingSpeed 14ms
Set WaitTimeout 8s

Type "./target/debug/typetrainer --id letters/en/lincoln-bixby --mode whole --window-words 3"
Enter
Sleep 1s
Type "TO MRS. BIXBX."
Sleep 0.8s
Screenshot "target/screenshots/08-gate.png"

Escape
Type "q"
