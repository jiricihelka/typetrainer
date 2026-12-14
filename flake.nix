{
  description = "typetrainer — a TUI typing-practice trainer written in Rust";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";
    rust-overlay.url = "github:oxalica/rust-overlay";
    rust-overlay.inputs.nixpkgs.follows = "nixpkgs";
  };

  outputs =
    {
      self,
      nixpkgs,
      rust-overlay,
      ...
    }:
    let
      systems = [
        "x86_64-linux"
        "aarch64-linux"
        "x86_64-darwin"
        "aarch64-darwin"
      ];
      forAllSystems =
        f:
        nixpkgs.lib.genAttrs systems (
          system:
          f (
            import nixpkgs {
              inherit system;
              overlays = [ rust-overlay.overlays.default ];
            }
          )
        );

      # Single source of truth for the version: Cargo.toml.
      version = (builtins.fromTOML (builtins.readFile ./Cargo.toml)).package.version;
    in
    {
      packages = forAllSystems (pkgs: {
        typetrainer = pkgs.rustPlatform.buildRustPackage {
          inherit version;

          pname = "typetrainer";

          # Explicit file list keeps the source pure and the vendor hash
          # stable (target/, result/ etc. never leak in). Update the regex
          # list when adding top-level dirs — see agents/nix.md.
          src = pkgs.lib.sourceByRegex ./. [
            "Cargo\.toml"
            "Cargo\.lock"
            "src(/.*)?"
          ];

          cargoHash = "sha256-xYhYl0L+za+9j83LPw++uyCBkfNWK4YnVcrLlR8Yts0=";

          meta = {
            description = "TUI typing-practice trainer";
            homepage = "https://github.com/jiric/typetrainer";
            mainProgram = "typetrainer";
            platforms = pkgs.lib.platforms.all;
          };
        };
        default = self.packages.${pkgs.system}.typetrainer;
      });

      devShells = forAllSystems (pkgs: {
        default = pkgs.mkShell {
          name = "typetrainer-dev";

          packages = [
            (pkgs.rust-bin.stable.latest.minimal.override {
              extensions = [
                "clippy"
                "rustfmt"
                "rust-analyzer"
                "rust-src"
              ];
            })
            pkgs.pkg-config
            pkgs.git
            pkgs.nixfmt
          ];

          RUST_BACKTRACE = "1";

          shellHook = ''
            echo "typetrainer dev shell: $(rustc --version)"
          '';
        };
      });

      formatter = forAllSystems (pkgs: pkgs.nixfmt);
    };
}
