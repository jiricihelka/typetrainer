# typetrainer — the config tab (`Tab` from practice, plan
# `improved-config`): its home page shows the Recommender — the page sidebar
# with its two pages down the left, the one panel on the body (set row,
# five gauges, the folded filters row), the help window under it. Judged on
# whether the shell reads at a glance. (`Esc` over a run is the quick menu
# now, not this tab.)
Set Width 1000
Set Height 620
Set FontSize 14
Set Padding 18
Set Theme "Catppuccin Mocha"
Set TypingSpeed 14ms
Set WaitTimeout 8s

Type "./target/debug/typetrainer --id books/en/alice --mode whole"
Enter
Sleep 1.2s
Tab
Sleep 0.6s
Screenshot "target/screenshots/03-config.png"

Type "q"
