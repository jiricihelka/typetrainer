# typetrainer — a finished whole run: the results banner and its numbers.
#
# The text is chosen for the shot: the first paragraph of the Bixby letter is
# three words, so `--window-words 3` yields a slice that a tape can actually
# finish. The numbers are small on purpose — this image judges the layout.
Set Width 1000
Set Height 620
Set FontSize 14
Set Padding 18
Set Theme "Catppuccin Mocha"
Set TypingSpeed 18ms
Set WaitTimeout 8s

Type "./target/debug/typetrainer --id letters/en/lincoln-bixby --mode whole --window-words 3"
Enter
Sleep 1.2s
Type "TO MRS. BIXBY."
Sleep 0.8s
Screenshot "target/screenshots/05-results.png"

Escape
Type "q"
