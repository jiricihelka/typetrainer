# typetrainer — the working profile saved and loaded (plan
# `improved-config` round 2 M8): `s` bundles the set, the sliders and the
# filters under one name, `l` puts a saved bundle back. The tape first
# makes and activates a set (as `04c-set` does), lights one type chip and
# one language chip, saves the panel as `deep` — the dialog with the
# typed name, then the headline ` profile deep · set focus ` — and finally
# opens the load list and puts the profile back.
Set Width 1250
Set Height 620
Set FontSize 14
Set Padding 18
Set Theme "Catppuccin Mocha"
Set TypingSpeed 14ms
Set WaitTimeout 8s

Type "./target/debug/typetrainer --id books/en/alice --mode whole --window-words 80"
Enter
Sleep 1.2s
Tab
Sleep 0.4s
# A named set for the profile to carry (`n` name, tree mark, `a`ctivate).
PageDown
Sleep 0.4s
Type "n"
Sleep 0.2s
Type "focus"
Enter
Sleep 0.4s
Right
Sleep 0.2s
Space
Sleep 0.3s
Left
Sleep 0.2s
Type "a"
Sleep 0.4s
Escape
Sleep 0.4s
# The filters: the types row's first chip lit, then a language chip.
Down 6
Sleep 0.3s
Space
Sleep 0.3s
Down
Sleep 0.3s
Right
Sleep 0.2s
Space
Sleep 0.5s
Screenshot "target/screenshots/19-filters.png"

# `s`: the save dialog takes the name, enter files it.
Type "s"
Sleep 0.3s
Type "deep"
Sleep 0.4s
Screenshot "target/screenshots/19-save.png"

Enter
Sleep 0.5s
Screenshot "target/screenshots/19-saved.png"

# `l`: the load list names every profile and the set it gates; enter
# puts it back — the headline never stopped naming it.
Type "l"
Sleep 0.4s
Screenshot "target/screenshots/19-load.png"

Enter
Sleep 0.5s
Screenshot "target/screenshots/19-loaded.png"

Type "q"
