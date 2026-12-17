# typetrainer — the ANSI-16 fallback, same run as `02-typing`.
#
# `COLORTERM` is forced to an empty value, so the app resolves every role to the
# nearest of the 16 named colours (`ui/theme.rs`). This image exists to be
# compared against `02-typing.png`: right and wrong must stay tellable apart,
# labels still recede, and nothing may go invisible.
Set Width 1000
Set Height 620
Set FontSize 14
Set Padding 18
Set Theme "Catppuccin Mocha"
Set TypingSpeed 14ms
Set WaitTimeout 8s

Env COLORTERM ""

Type "./target/debug/typetrainer --id recipes/en/vinaigrette --mode whole"
Enter
Sleep 1s
Type "A vinaigrette is the oldest sauce and the easiest to ruan"
Sleep 0.6s
Screenshot "target/screenshots/09-ansi-fallback.png"

Escape
Type "q"
