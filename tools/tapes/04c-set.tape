# typetrainer — the gate row of the Recommender (plan `improved-config`
# round 2 M8). The prose · code profile switch (`k`) is gone: the panel
# opens on the *set* row instead, the named subset the pool is cut
# through. The tape makes one on the Text sets page first — `n` names it,
# `→` opens its tree, one `Space` marks a whole part, `←` back to the
# list, `a` activates — then pops back to the Recommender, where the
# headline reads ` profile unsaved · set focus ` and the filters offer
# only the marked part's values (`enter` opens the folded filter lists —
# round 3 M10/M11). `←`/`→` on that row cycle every set. `q` quits from the
# tab.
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
PageDown
Sleep 0.4s
Type "n"
Sleep 0.2s
Type "focus"
Enter
Sleep 0.4s
Right
Sleep 0.2s
Space
Sleep 0.3s
Left
Sleep 0.2s
Type "a"
Sleep 0.4s
Escape
Sleep 0.6s
Screenshot "target/screenshots/04c-set.png"

Type "q"
