# typetrainer — the stats tab (walked with `Tab` ×3) with history, its run
# menu, a run's info page (plan `improved-ui` M2) and the *Go to Text*
# crosslink to the Texts tab.
#
# Two finished runs are recorded first, both of the Bixby dedication — 14
# characters a tape can type twice. They are time trials, so a clean
# `Ctrl-D` seals one: the first fast, the second at 320 ms/char so there is
# something to watch mid-replay. The private data dir is wiped by the
# script, so the list, the chart and the EWPM are the same on every run.
Set Width 1250
Set Height 620
Set FontSize 14
Set Padding 18
Set Theme "Catppuccin Mocha"
Set TypingSpeed 60ms
Set WaitTimeout 8s

Type "./target/debug/typetrainer --id letters/en/lincoln-bixby --mode time --seconds 60"
Enter
Sleep 1.2s
Type "TO MRS. BIXBY."
Ctrl+D
Sleep 0.6s
# Esc opens the quick menu over the sealed run; `r` restarts it there,
# Esc types on.
Escape
Sleep 0.3s
Type "r"
Sleep 0.4s
Escape
Sleep 0.3s
Set TypingSpeed 320ms
Type "TO MRS. BIXBY."
Ctrl+D
Sleep 0.8s
# The run is finished; `Tab` walks the tabs — practice → config → texts
# → stats (`s` no longer crosses tabs; it saves the Recommender's profile).
Tab
Sleep 0.3s
Tab
Sleep 0.3s
Tab
Sleep 0.8s
Screenshot "target/screenshots/13-stats.png"

# The highlighted (slowest) run's menu — the six actions of the
# 2026-12-21 review: View Run Info, Race Against, Focus Text, Focus
# Slice, Go to Slice, Go to Text.
Enter
Sleep 0.4s
Screenshot "target/screenshots/13-menu.png"

# Enter picks the first item: the run's own info page. It opens on the
# finished run — the text fully coloured, its speed chart filled (the
# end screen's style) — and `space` rewinds and plays, so this shot
# catches the run mid-keystroke: the graph's dots recoloured in the accent
# hue across the whole 2-dots-wide column at the clock, the text colouring
# in behind the cursor. It is its own page: the list does not stand behind
# it.
Enter
Sleep 0.4s
Type " "
Sleep 0.9s
Screenshot "target/screenshots/13-runinfo.png"

# Esc pops the info page back onto its menu, Esc retires the menu. Then
# `t` — the run key for *to text* — crosses to the Texts tab: the run's
# text as its own page (the meta card above the preview, the node rows
# under the text row in the sidebar), above a marker that keeps the way
# back to this list. (`s` and `S` stay on Stats: they focus the sidebar
# on the run's text and slice.)
Escape
Sleep 0.3s
Escape
Sleep 0.3s
Type "t"
Sleep 0.5s
Screenshot "target/screenshots/13-showtext.png"

# The crosslink escapes as a unit (the owner's review): one Esc closes
# the page and pops the marker together, back on the stats list the
# jump came from. From the root, Esc steps out of the row scope and out
# of the tab; the quick menu takes the last one and `q` quits from it.
Escape
Sleep 0.3s
Escape
Sleep 0.3s
Escape
Sleep 0.3s
Escape
Sleep 0.3s
Type "q"
