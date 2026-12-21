# typetrainer — the filters dropdown of the Recommender panel (`Tab` from
# practice, plan `improved-config` round 3 M10/M11). The two vertical
# filter lists fold behind a single *filters* row summarising them; `Down`
# onto it and `Enter` opens the fold *into* the lists, the values
# following the active set — busiest first, one per line. One `Space`
# lights the value under the cursor: the languages list re-counts
# over the admitted texts only, and the read-out names what is left. `s`/`l`
# (save · manage) stand in the footer.
Set Width 1250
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
Down 6
Sleep 0.3s
Enter
Sleep 0.3s
Space
Sleep 0.6s
Screenshot "target/screenshots/04b-sources.png"

Type "q"
