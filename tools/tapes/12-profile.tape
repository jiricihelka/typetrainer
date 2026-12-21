# typetrainer — a named data profile: `-p demo` (plan `profiles`).
#
# The help tab's store line names the active profile and points at the
# private root under profiles/ — a named profile shares no store, no
# configuration and no keyboard file with the default one. The per-tape
# data dir is wiped, so the first launch asks to create `demo` — `y`
# says yes (the prompt reads a line, so it wants `Enter`).
Set Width 1000
# 960px like `10-help`: this is the same 52-row manual panel (plan
# `improved-config` M4), taller than a 620px terminal.
Set Height 960
Set FontSize 14
Set Padding 18
Set Theme "Catppuccin Mocha"
Set TypingSpeed 14ms
Set WaitTimeout 8s

Type "./target/debug/typetrainer --id books/en/alice --mode whole -p demo"
Enter
Sleep 0.6s
Type "y"
Enter
Sleep 1.2s
Escape
Sleep 0.4s
Type "?"
Sleep 0.6s
Screenshot "target/screenshots/12-profile.png"

Type "q"
