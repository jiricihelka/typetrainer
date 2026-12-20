# typetrainer — the config tab's pages and the quick menu (plan
# `improved-config` M3/M4). From a live run `Esc` opens the quick menu —
# the run's identity, the gating set, the four run keys. `Tab` reaches the
# config tab, its home page the Recommender with the page sidebar and an
# empty strip. `PageDown` walks to the Text sets page — `default` on top,
# the pushed page lit in the escape strip. `n` names a fresh set, `→`
# opens its empty tree, `Space` marks a whole part, and `t` jumps to the
# Texts tab with that node, the crosslink's `back to config` item held in
# the strip. One `Esc` walks the jump back; `p`/`↑` return to `default`,
# where `r` is refused — the help window names it read-only, `cannot be
# renamed, deleted, or edited` (the footer's warning line is truncated
# away at tape width by the page's long hint row). `q` quits from config.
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
Sleep 0.6s
Screenshot "target/screenshots/18-quick.png"

# Esc closes the menu onto the run; `Tab` leaves typing for the config
# tab — its home page, nothing pushed, the strip row empty.
Escape
Sleep 0.3s
Tab
Sleep 0.6s
Screenshot "target/screenshots/18-config.png"

# `PageDown` walks the page sidebar (the literal twin of `Alt+↓`, which
# no tape can send): the Text sets page is pushed and the strip names it.
PageDown
Sleep 0.6s
Screenshot "target/screenshots/18-sets.png"

# `n` names a fresh set — the list cursor follows it — `→` browses its
# empty tree, and one `Space` marks a whole part.
Type "n"
Sleep 0.3s
Type "focus"
Enter
Sleep 0.4s
Right
Sleep 0.3s
Space
Sleep 0.6s
Screenshot "target/screenshots/18-tree.png"

# `t` jumps to the Texts tab on the marked node; the escape strip carries
# the way back across tabs. Esc walks that jump back in one press.
Type "t"
Sleep 0.8s
Screenshot "target/screenshots/18-jump.png"

Escape
Sleep 0.4s

# `p` back to the list, `↑` onto `default`, and `r` there: the read-only
# set refuses — the help window above says `cannot be renamed`. `q`
# quits from the tab.
Type "p"
Sleep 0.2s
Up
Sleep 0.2s
Type "r"
Sleep 0.6s
Screenshot "target/screenshots/18-default.png"

Type "q"
