# typetrainer — the sources panel (`Tab` to config, `f`, then `p`): chips
# over the corpus's languages and categories, busiest first. The cursor
# opens on `en`, so one `Space` narrows the pool to plain-English texts: the
# image shows a lit, bracketed chip under the cursor and the read-out
# counting what is left. `p` walks the criteria · sources panels — plain
# `Tab` belongs to the tab bar since the pages shell (plan
# `improved-config`).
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
Tab
Sleep 0.4s
Type "f"
Sleep 0.4s
Type "p"
Sleep 0.4s
Space
Sleep 0.6s
Screenshot "target/screenshots/04b-sources.png"

Type "q"
