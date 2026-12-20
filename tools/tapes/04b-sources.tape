# typetrainer — the filter rows of the one Recommender panel (`Tab` from
# practice, plan `improved-config` round 2 M8). The chips no longer live
# behind a `p` panel walk: they are the two bottom rows of the same panel,
# following the active set. The cursor walks the eight rows down to the
# *types* chips — busiest first — and one `Space` lights the chip under
# it: the languages row re-counts over the admitted texts only, and the
# read-out names what is left. `s`/`l` (save · load) stand in the footer.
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
Space
Sleep 0.6s
Screenshot "target/screenshots/04b-sources.png"

Type "q"
