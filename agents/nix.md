# Nix flake

## Outputs

- `packages.<system>.typetrainer` (= `.default`) — `rustPlatform.buildRustPackage`.
  Version is read from `Cargo.toml` (single source of truth). `src` is a
  `lib.sourceByRegex` whitelist (`Cargo.toml`, `Cargo.lock`, `src/`) that keeps
  the source pure and the vendor hash stable — **add new top-level dirs here**.
  Tests run during the build (`doCheck` default-on).
- `devShells.<system>.default` — pinned stable rust (`rust-bin.stable.latest.minimal`
  + clippy, rustfmt, rust-analyzer, rust-src), `pkg-config`, `git`, `nixfmt`.
  This host has no system rust or `cc`: do *all* cargo work inside it.
- `formatter` — `nixfmt`. Invoke as `nix fmt flake.nix`; bare `nix fmt` is
  broken on this toolchain ([`notes-nixfmt.md`](notes-nixfmt.md)).
- Systems: x86_64/aarch64 linux + darwin; only x86_64-linux is exercised locally.

## Adding / updating dependencies (mandated flow)

1. `nix develop` → `cargo add <crate>` (or edit `Cargo.toml`; `Cargo.lock` must
   be updated and committed with it).
2. Refresh the vendor hash: set `cargoHash = pkgs.lib.fakeHash;`, then

   ```sh
   nix build 2>&1 | grep -o 'sha256-[A-Za-z0-9+/=]*' | tail -1
   ```

   and paste the reported hash into `flake.nix`.
3. `nix build && nix flake check` green before committing.

## Updating inputs

`nix flake update` (or per input). `cargoHash` follows only `Cargo.lock`
changes, not nixpkgs bumps — after an input update, `nix flake check` suffices.

## Notes

- The binary needs a real terminal: `./result/bin/typetrainer` from a script
  without a TTY panics inside `ratatui::init` ("No such device or address") —
  that is ratatui's init contract, not a bug.
- No runtime libs needed beyond libc (crossterm is pure-syscall), so the
  package works on NixOS out of the box.
- `nix flake check` skips foreign systems without `--all-systems`.
