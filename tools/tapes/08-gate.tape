# typetrainer — the finish gate: every character is typed, one is wrong, and the
# run refuses to end. The footer is what tells you why the cursor has nowhere
# to go; the results screen only appears once the text is clean. The window
# snaps the shot to The Tyger's first stanza (`--window-words 3` cuts at whole
# paragraphs only); the typed `d` for the `n` of `burning` is the one wrong
# character.
Set Width 1000
Set Height 620
Set FontSize 14
Set Padding 18
Set Theme "Catppuccin Mocha"
Set TypingSpeed 14ms
Set WaitTimeout 8s

Type "./target/debug/typetrainer --id poetry/en/tyger --mode whole --window-words 3"
Enter
Sleep 1s
Type "Tiger, tiger, burding"
Space
Type "bright"
Space
Type "In the forests of the night,"
Space
Type "What immortal hand or eye"
Space
Type "Could frame thy fearful symmetry?"
Sleep 0.8s
Screenshot "target/screenshots/08-gate.png"

Escape
Type "q"
