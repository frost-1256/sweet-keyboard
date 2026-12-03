{
  description = "Sweet Keyboard: Wayland + Fcitx5 on-screen keyboard for Sweet IME and Mozc";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs =
    { self, nixpkgs }:
    let
      systems = [
        "x86_64-linux"
        "aarch64-linux"
      ];
      forAllSystems = f: nixpkgs.lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});
    in
    {
      packages = forAllSystems (pkgs: rec {
        sweet-keyboard = pkgs.callPackage ./nix/package.nix { };
        default = sweet-keyboard;
      });

      overlays.default = final: _prev: {
        sweet-keyboard = final.callPackage ./nix/package.nix { };
      };

      devShells = forAllSystems (
        pkgs:
        {
          default = pkgs.mkShell {
            inputsFrom = [ self.packages.${pkgs.stdenv.hostPlatform.system}.sweet-keyboard ];
            packages = [
              pkgs.rust-analyzer
              pkgs.clippy
              pkgs.rustfmt
            ];
            LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath (import ./nix/gui-libs.nix pkgs);
          };
        }
      );
    };
}
