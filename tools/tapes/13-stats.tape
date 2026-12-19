# typetrainer — the stats tab (`s`) with history, its run menu, a run
# replay and the show-text page.
#
# Two finished runs are typed first (one fast, one slow at 320 ms/char so
# there is something to watch mid-replay), because the tab is only worth
# looking at once there is a log. The private data dir is wiped by the
# script, so the list, the chart and the EWPM are the same on every run.
Set Width 1250
Set Height 620
Set FontSize 14
Set Padding 18
Set Theme "Catppuccin Mocha"
Set TypingSpeed 60ms
Set WaitTimeout 8s

Type "./target/debug/typetrainer --id letters/en/lincoln-bixby --mode whole --window-words 3"
Enter
Sleep 1.2s
Type "TO MRS. BIXBY."
Sleep 0.6s
Escape
Sleep 0.3s
Type "r"
Sleep 0.4s
Escape
Sleep 0.3s
Set TypingSpeed 320ms
Type "TO MRS. BIXBY."
Sleep 0.8s
Escape
Sleep 0.3s
Type "s"
Sleep 0.8s
Screenshot "target/screenshots/13-stats.png"

# The highlighted (slowest) run's menu — replay is one action among five
# (plan improved-statistics round 2).
Enter
Sleep 0.4s
Screenshot "target/screenshots/13-menu.png"

# Pick replay (the first item) and catch it mid-keystroke. The replay is
# its own page now: the list does not stand behind it.
Enter
Sleep 1.4s
Screenshot "target/screenshots/13-replay.png"

# Esc pops the replay; `jjj` walks to "show text" (VHS `Type` sends the
# letters, and `j` is the menu's vim-down). The view fills the whole
# screen above the navbar: metadata under the title, nothing of the
# stats screen behind it.
Escape
Sleep 0.3s
Type "jjj"
Sleep 0.4s
Enter
Sleep 0.5s
Screenshot "target/screenshots/13-showtext.png"

# Esc pops one layer each: the viewer, the menu, the tab to the Lang
# tab's root, then the way out to practice and config, where q quits.
Escape
Sleep 0.3s
Escape
Sleep 0.3s
Escape
Sleep 0.3s
Escape
Sleep 0.3s
Type "q"
