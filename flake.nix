{
  description = "typetrainer — a TUI typing-practice trainer written in Rust";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";
    rust-overlay.url = "github:oxalica/rust-overlay";
    rust-overlay.inputs.nixpkgs.follows = "nixpkgs";
  };

  outputs =
    { nixpkgs, rust-overlay, ... }:
    let
      systems = [
        "x86_64-linux"
        "aarch64-linux"
        "x86_64-darwin"
        "aarch64-darwin"
      ];

      mkPkgs =
        system:
        import nixpkgs {
          inherit system;
          overlays = [ rust-overlay.overlays.default ];
        };

      # All per-system outputs, so each attrset can be mapped over `systems`
      # separately (packages.<system>, checks.<system>, devShells.<system>).
      mkOutputs =
        pkgs:
        let
          # The Rust toolchain is pinned in rust-toolchain.toml so that the
          # dev shell, the nix package and `nix flake check` all agree on one
          # compiler version (rustup users outside Nix honor the same file).
          rust = pkgs.rust-bin.fromRustupToolchainFile ./rust-toolchain.toml;
          rustDev = rust.override {
            extensions = [
              "rust-analyzer"
              "rust-src"
            ];
          };

          # Single source of truth for the version: the root Cargo.toml.
          version = (builtins.fromTOML (builtins.readFile ./Cargo.toml)).workspace.package.version;

          # Explicit file list keeps the source pure and the vendor hash
          # stable (target/, result/ etc. never leak in). Update the regex
          # list when adding top-level dirs — see agents/notes/nix-workflow.md.
          src = pkgs.lib.sourceByRegex ./. [
            "Cargo\.toml"
            "Cargo\.lock"
            "rust-toolchain\.toml"
            "rustfmt\.toml"
            "crates(/.*)?"
            "resources(/.*)?"
          ];

          typetrainer = pkgs.rustPlatform.buildRustPackage {
            pname = "typetrainer";
            inherit version src;

            # Hash of the crate dependency tree, derived from Cargo.lock.
            # Refresh procedure: agents/notes/nix-workflow.md.
            cargoHash = "sha256-AJGvLsw3xIFHk/BJjq1vKoUVFKE5hf0VRcqmLxTJmmU=";

            # Put the pinned toolchain first on PATH so its cargo/rustc win
            # over the stable ones from rustPlatform.
            nativeBuildInputs = [
              rust
              pkgs.pkg-config
            ];

            meta = {
              description = "TUI typing-practice trainer";
              homepage = "https://github.com/jiric/typetrainer";
              mainProgram = "typetrainer";
              platforms = pkgs.lib.platforms.all;
            };
          };

          # Runs clippy over the whole workspace with warnings as errors.
          clippy = typetrainer.overrideAttrs (
            finalAttrs: previousAttrs: {
              pname = "typetrainer-clippy";
              buildAndTestTarget = "";
              doCheck = false;
              buildPhase = ''
                runHook preBuild
                cargo clippy --workspace --all-targets --all-features -- -D warnings
                runHook postBuild
              '';
              installPhase = "touch $out";
              meta = builtins.removeAttrs previousAttrs.meta [ "mainProgram" ];
            }
          );

          # Verifies `cargo fmt` compliance (nightly rustfmt, per rustfmt.toml).
          fmt = pkgs.stdenvNoCC.mkDerivation {
            pname = "typetrainer-fmt-check";
            inherit version src;

            nativeBuildInputs = [ rust ];

            setSourceRoot = "sourceRoot=$(echo */ | cut -f1 -d'/')";
            patchPhase = "true";
            configurePhase = "true";
            buildPhase = ''
              runHook preBuild
              cargo fmt --all --check -- --color never
              runHook postBuild
            '';
            installPhase = "touch $out";
          };
        in
        {
          packages = {
            inherit typetrainer;
            default = typetrainer;
          };

          checks = {
            inherit typetrainer clippy fmt;
          };

          devShells.default = pkgs.mkShell {
            name = "typetrainer-dev";

            packages = [
              rustDev
              pkgs.pkg-config
              pkgs.git
              pkgs.nixfmt
              # Terminal screenshots of the TUI (tools/screenshots.sh); a dev
              # tool only — the package and checks never touch it.
              pkgs.vhs
            ];

            RUST_BACKTRACE = "1";

            shellHook = ''
              echo "typetrainer dev shell (nightly toolchain pinned by rust-toolchain.toml)"
              echo "  cargo check --workspace       # type check"
              echo "  cargo clippy --workspace      # lints (see workspace lints)"
              echo "  cargo test --workspace        # tests"
              echo "  cargo run -p typetrainer-tui  # launch the TUI"
              echo "  nix flake check               # fmt + clippy + build (CI)"
            '';
          };
        };
    in
    {
      packages = nixpkgs.lib.genAttrs systems (system: (mkOutputs (mkPkgs system)).packages);
      checks = nixpkgs.lib.genAttrs systems (system: (mkOutputs (mkPkgs system)).checks);
      devShells = nixpkgs.lib.genAttrs systems (system: (mkOutputs (mkPkgs system)).devShells);
      formatter = nixpkgs.lib.genAttrs systems (system: (mkPkgs system).nixfmt);
    };
}
