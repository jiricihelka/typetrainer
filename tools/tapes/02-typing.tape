# typetrainer — practice, mid-run, with a live mistake in the current word.
#
# The red region of the word bar and of the practice panel is what this image
# exists to be judged on. The typo ("ruon") is deliberate: the word stays open
# until it is corrected, which is the behaviour being designed around.
Set Width 1000
Set Height 620
Set FontSize 14
Set Padding 18
Set Theme "Catppuccin Mocha"
Set TypingSpeed 14ms
Set WaitTimeout 8s

Type "./target/debug/typetrainer --id recipes/en/vinaigrette --mode whole"
Enter
Sleep 1s
Type "A vinaigrette is the oldest sauce and the easiest to ruan"
Sleep 0.6s
Screenshot "target/screenshots/02-typing.png"

Escape
Type "q"
