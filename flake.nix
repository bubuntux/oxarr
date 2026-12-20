{
  description = "oxarr - unified media cataloging, inspection, and streaming daemon";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    nix2container = {
      url = "github:nlewo/nix2container";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs =
    {
      self,
      nixpkgs,
      rust-overlay,
      nix2container,
    }:
    let
      systems = [
        "x86_64-linux"
        "aarch64-linux"
        "aarch64-darwin"
        "x86_64-darwin"
      ];

      rustVersion = (builtins.fromTOML (builtins.readFile ./rust-toolchain.toml)).toolchain.channel;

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
    in
    {
      packages = forAllSystems (
        pkgs:
        let
          rustToolchain = pkgs.rust-bin.stable.${rustVersion}.minimal;
          rustPlatform = pkgs.makeRustPlatform {
            cargo = rustToolchain;
            rustc = rustToolchain;
          };
          oxarr = pkgs.callPackage ./nix/package.nix {
            inherit rustPlatform;
          };
        in
        {
          inherit oxarr;
          default = oxarr;
        }
        // pkgs.lib.optionalAttrs pkgs.stdenv.hostPlatform.isLinux {
          dockerImage = pkgs.callPackage ./nix/container.nix {
            inherit oxarr;
            nix2container = nix2container.packages.${pkgs.stdenv.hostPlatform.system}.nix2container;
          };
        }
      );

      nixosModules = {
        oxarr = import ./nix/module.nix self;
        default = self.nixosModules.oxarr;
      };

      devShells = forAllSystems (
        pkgs:
        let
          rustToolchain = pkgs.rust-bin.fromRustupToolchainFile ./rust-toolchain.toml;

          mkDbMigrate =
            subcmd:
            pkgs.writeShellApplication {
              name = "db-${subcmd}";
              text = ''
                exec cargo run -q -p oxarr-migration --features cli -- ${subcmd} "$@"
              '';
            };

          scripts =
            (map mkDbMigrate [
              "up"
              "down"
              "status"
              "fresh"
            ])
            ++ [
              (pkgs.writeShellApplication {
                name = "server-run";
                text = ''
                  exec cargo run -p oxarr-server "$@"
                '';
              })
              (pkgs.writeShellApplication {
                name = "server-watch";
                text = ''
                  exec cargo-watch -x "run -p oxarr-server"
                '';
              })
              (pkgs.writeShellApplication {
                name = "db-new";
                runtimeInputs = [ pkgs.git ];
                text = ''
                  if [ $# -eq 0 ]; then
                    echo "usage: db-new <snake_case_name>" >&2
                    exit 1
                  fi
                  repo_root="$(git rev-parse --show-toplevel)"
                  exec sea-orm-cli migrate generate -d "$repo_root/oxarr/migration" "$@"
                '';
              })
              (pkgs.writeShellApplication {
                name = "db-entities";
                runtimeInputs = [ pkgs.git ];
                text = ''
                  repo_root="$(git rev-parse --show-toplevel)"
                  db-fresh
                  exec sea-orm-cli generate entity \
                    --entity-format dense \
                    --output-dir "''${1:-$repo_root/target/generated-entities}"
                '';
              })
              (pkgs.writeShellApplication {
                name = "ci-check";
                text = ''
                  cargo fmt --all -- --check
                  cargo clippy --workspace --all-targets -- -D warnings
                  cargo check -p oxarr-types --target wasm32-unknown-unknown
                  cargo nextest run --workspace
                  cargo test --workspace --doc
                  cargo deny check
                '';
              })
            ];
        in
        {
          default = pkgs.mkShell {
            packages = [
              rustToolchain
              pkgs.cargo-deny
              pkgs.cargo-nextest
              pkgs.cargo-watch
              pkgs.ffmpeg-headless
              pkgs.gh
              pkgs.git-cliff
              pkgs.sea-orm-cli
              pkgs.sqlite
            ]
            ++ scripts;

            RUST_LOG = "oxarr=debug,tower_http=debug,info";
            PORT = "8080";

            shellHook = ''
              repo_root="$(git rev-parse --show-toplevel 2>/dev/null || pwd)"
              mkdir -p "$repo_root/.oxarr"
              export DATABASE_URL="''${DATABASE_URL:-sqlite://$repo_root/.oxarr/dev.db?mode=rwc}"
              export GIT_CLIFF_CONFIG="$repo_root/.github/cliff.toml"

              if [ -t 1 ]; then
                echo "🦀 oxarr dev shell ready"
                echo "  rust:   $(rustc --version)"
                echo "  cargo:  $(cargo --version)"
                echo "  server: server-run | server-watch"
                echo "  url:    http://localhost:''${PORT:-8080}"
                echo "  db:     db-up | db-down | db-status | db-fresh | db-new <name> | db-entities"
                echo "  ci:     ci-check"
              fi
            '';
          };
        }
      );
    };
}
