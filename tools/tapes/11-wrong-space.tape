# typetrainer — a wrong space wears a filled block, in text and in the word
# bar. Coloured ink on an empty cell was invisible; the mistake moves to the
# background (`Theme::wrong_block`). Both halves in one frame: the text shows
# the block where a stray letter ate a space, the bar where a space was typed
# mid-word.
Set Width 1000
Set Height 620
Set FontSize 14
Set Padding 18
Set Theme "Catppuccin Mocha"
Set TypingSpeed 14ms
Set WaitTimeout 8s

Type "./target/debug/typetrainer --id recipes/en/vinaigrette --mode whole"
Enter
Sleep 1s
Type "A vinaigrette is the oldest sauce and8the easiest"
Sleep 0.4s
Backspace
Sleep 0.4s
Screenshot "target/screenshots/11-wrong-space.png"

Escape
Type "q"
