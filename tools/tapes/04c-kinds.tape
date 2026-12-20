# typetrainer — the prose · code profile switch on the Recommender page
# (`Tab` from practice). The run sits on a code text
# (`algorithms/c/linked-list`), so the page opens on the *code* profile —
# the panel titles it. `k` flips the same five rows onto the *prose*
# profile: same screen, other half of the file. `q` quits from the tab.
Set Width 1000
Set Height 620
Set FontSize 14
Set Padding 18
Set Theme "Catppuccin Mocha"
Set TypingSpeed 14ms
Set WaitTimeout 8s

Type "./target/debug/typetrainer --id algorithms/c/linked-list --mode whole --window-words 80"
Enter
Sleep 1.2s
Tab
Sleep 0.4s
Type "f"
Sleep 0.6s
Screenshot "target/screenshots/04c-reco-code.png"

Type "k"
Sleep 0.6s
Screenshot "target/screenshots/04c-reco-prose.png"

Type "q"
