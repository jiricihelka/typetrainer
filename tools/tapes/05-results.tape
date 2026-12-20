# typetrainer — a finished whole run: the results banner and its numbers.
#
# The text is chosen for the shot: the window only ever cuts at whole
# paragraphs, so `--window-words 3` over The Tyger yields exactly its first
# stanza — 21 words a tape can actually finish. The numbers are quick on
# purpose (the tape types at 60 ms/char); this image judges the layout.
Set Width 1000
Set Height 620
Set FontSize 14
Set Padding 18
Set Theme "Catppuccin Mocha"
Set TypingSpeed 60ms
Set WaitTimeout 8s

Type "./target/debug/typetrainer --id poetry/en/tyger --mode whole --window-words 3"
Enter
Sleep 1.2s
Type "Tiger, tiger, burning"
Space
Type "bright"
Space
Type "In the forests of the night,"
Space
Type "What immortal hand or eye"
Space
Type "Could frame thy fearful symmetry?"
Sleep 0.8s
Screenshot "target/screenshots/05-results.png"

Escape
Type "q"
