# typetrainer — the sources panel (`Esc`, `f`, `Tab`): chips over the corpus's
# languages and categories, busiest first. The cursor opens on `en`, so one
# `Space` narrows the pool to plain-English texts: the image shows a lit,
# bracketed chip under the cursor and the read-out counting what is left.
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
Sleep 0.4s
Tab
Sleep 0.4s
Space
Sleep 0.6s
Screenshot "target/screenshots/04b-sources.png"

Escape
Type "q"
