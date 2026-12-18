# typetrainer — a named data profile: `-p demo` (plan `profiles`).
#
# The help tab's store line names the active profile and points at the
# private root under profiles/ — a named profile shares no store, no
# configuration and no keyboard file with the default one.
Set Width 1000
Set Height 620
Set FontSize 14
Set Padding 18
Set Theme "Catppuccin Mocha"
Set TypingSpeed 14ms
Set WaitTimeout 8s

Type "./target/debug/typetrainer --id books/en/alice --mode whole -p demo"
Enter
Sleep 1s
Escape
Sleep 0.4s
Type "?"
Sleep 0.6s
Screenshot "target/screenshots/12-profile.png"

Type "q"
