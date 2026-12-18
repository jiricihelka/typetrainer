# typetrainer — the stats tab (`s`) with history, and a run replay.
#
# Two finished runs are typed first (one fast, one slow at 320 ms/char so
# there is something to watch mid-replay), because the tab is only worth
# looking at once there is a log. The private data dir is wiped by the
# script, so the list, the chart and the EWPM are the same on every run.
Set Width 1000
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

# Replay the highlighted (slowest) run and catch it mid-keystroke.
Enter
Sleep 1.4s
Screenshot "target/screenshots/13-replay.png"

Escape
Sleep 0.3s
Escape
Sleep 0.3s
Escape
Type "q"
