# Note: bare `nix fmt` fails (nix 2.35 + current nixfmt)

`nix fmt` with no file arguments dies with "Bare invocation of nixfmt is
deprecated" then "unexpected end of input" — nix feeds an empty stdin and
the new nixfmt refuses it (observed nix 2.35.6, nixpkgs-unstable 2026-12,
exit 1; clean git tree does not help).

Workarounds (both verified): `nix fmt flake.nix` (explicit paths) or
calling `nixfmt <files>` directly. `nix flake check` is unaffected.

Re-test bare `nix fmt` after a nix or nixfmt bump; if it works, delete this
note and restore the bare command wherever referenced.
