# typetrainer — race mode (plan `improved-ui` M4): `r` on a run in the
# stats list starts the same slice again as a **race** against the stored
# keystrokes. The recording replays behind the text as a ghost: text it
# reached but the hands have not wears yellow, text typed AHEAD of it
# darkens and bolds, and the recorded cursor shows as a yellow block once
# it sits more than three chars away.
#
# One instance records the ghost first — the 14-char head of the Bixby
# dedication, sealed clean with `Ctrl-D` exactly as `13-stats` does, typed
# at 320 ms a char — then races it at the tape's own 60 ms: the hands pull
# ahead of the 320 ms recording, so the lead reads plainly. The race of a
# sealed time trial retypes the whole slice; the tape types only the head
# and quits it with `b`, which records nothing.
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
# Record the ghost: a careful hand at 320 ms a char, sealed clean.
Set TypingSpeed 320ms
Type "TO MRS. BIXBY."
Ctrl+D
Sleep 0.8s
# Walk to the stats tab (practice → config → texts → stats) where the
# single run now sits.
Tab
Sleep 0.3s
Tab
Sleep 0.3s
Tab
Sleep 0.8s
# `r` on the run races it — practice again at once, the headline marked
# as a race. The clock waits for the first stroke, so the ghost stands
# where the recording began.
Type "r"
Sleep 0.6s
Screenshot "target/screenshots/21-race.png"
# Type at the tape's own pace: the recording lags far behind, so the
# typed stretch ahead of it reads as the lead and the recorded cursor
# trails as a yellow block.
Set TypingSpeed 60ms
Type "TO MRS."
Sleep 0.2s
Screenshot "target/screenshots/21-ahead.png"
# The quick menu of a race: no `n`/`p` walk, a `b` naming the list. `b`
# returns there; the unfinished race records nothing, so the list holds
# only the run the race chased.
Escape
Sleep 0.4s
Screenshot "target/screenshots/21-quick.png"
Type "b"
Sleep 0.5s
Screenshot "target/screenshots/21-back.png"
Type "q"
Sleep 0.4s
