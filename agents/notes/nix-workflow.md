# Nix workflow notes (typetrainer)

## Outputs

- `packages.<system>.typetrainer` (= `.default`) — `buildRustPackage`;
  version read from root `Cargo.toml` `[workspace.package]`; toolchain from
  `rust-toolchain.toml` via `fromRustupToolchainFile`, placed first on PATH
  so it wins over rustPlatform's stable. Tests run in-build (`doCheck`).
- `checks.<system>` = `{ typetrainer, clippy, fmt }` — `nix flake check` is
  the CI: package build + tests, workspace clippy `-D warnings`
  (overrideAttrs swapping `buildPhase`), nightly `cargo fmt --check`
  (`stdenvNoCC` derivation; needs `rustfmt.toml` in `src`).
- `devShells.default` — pinned nightly + rust-analyzer/rust-src extensions,
  `pkg-config`, `git`, `nixfmt`.
- Systems: x86_64/aarch64 linux + darwin; only x86_64-linux is exercised
  locally; `nix flake check` skips foreign systems without `--all-systems`.

## cargoHash refresh (the two-line version)

`cargoHash = "bogus";` then
`nix build 2>&1 | grep -o 'sha256-[A-Za-z0-9+/=]*' | tail -1` → paste the
wanted hash → build once more. (Full procedure: AGENTS.md §Cargo.lock.)
`cargoHash` follows only `Cargo.lock` changes — a nixpkgs/rust-overlay bump
needs just `nix flake check`, not a hash refresh.

## src whitelist

`lib.sourceByRegex` over the flake's *git-tracked* tree: `Cargo.toml`,
`Cargo.lock`, `rust-toolchain.toml`, `rustfmt.toml`, `crates/`. New
top-level dirs or build-relevant root files must be added there. Files must
be at least intent-to-add'ed (`git add -N`) before nix can see them —
symptom when forgotten (stats-crate scaffold, 2026-12-16): the nix build
dies with `failed to load manifest for workspace member .../crates/x` while
dev-shell cargo works fine, because the dirty-tree archive silently drops
untracked files (`crates(/.*)?` matching is NOT the problem — check staging
first).

## Env quirks

- Host PATH has **no `python3`, `rust`, `cc`** — one-off analysis scripts
  run via `nix shell nixpkgs#python3 -c python3 - <<'EOF'` (owner
  confirmed 2026-12-16); awk worked too, but nix python is the way.
- cache.nixos.org occasionally times out on narinfo lookups right after
  network hiccups; fixed-output fetch derivations (nightly tarballs) return
  plain 404 narinfo — that is "build from source", not an outage. Retry.
- See `nixfmt.md` for the formatter quirk.

## `nix flake check` can pass without building anything

It can print

```
running 0 flake checks...
all checks passed!
```

which means every check derivation was **already valid in the store** — the
`src` filter (a `sourceByRegex` list) decides what those derivations depend on,
so commits that touch only `agents/`, `doc/`, `tools/` or `flake.nix` itself
leave `packages`/`checks` byte-identical and nothing re-runs. Force the real
thing while iterating:

```sh
nix build --no-link .#checks.x86_64-linux.clippy --rebuild
nix build --no-link .#devShells.x86_64-linux.default   # dev shells are never in checks
```

(devShells are not checked at all, so a broken `packages = [ … ]` list there
only shows up when you build it — e.g. after adding `pkgs.vhs`.)

## Checking whether a package exists in the locked nixpkgs

Query `legacyPackages`, not the flake's top level:

```sh
nix eval --raw --inputs-from . 'nixpkgs#legacyPackages.x86_64-linux.vhs.version'
```

`nixpkgs#vhs` only probes `packages.<system>`, and nixpkgs' flake exposes few
top-level packages there — so that path reports "does not provide attribute"
for packages that are plainly installable. It cost two wrong conclusions here
(`vhs` and `agg` were both declared unavailable, then found at 2.0.0 and 2.5 in
the locked input `5845f988`). A genuine removal looks different: `imagemagick6`
answers "`imagemagick6` was removed because it is outdated".
