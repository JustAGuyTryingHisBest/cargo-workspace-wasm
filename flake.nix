{
  description = "Resolve Cargo workspaces in Nix with builtins.wasm — no generated Cargo.nix, no native plugin";

  # nixpkgs-unstable at 7687e73ff439, as a channel tarball.
  inputs.nixpkgs.url = "https://releases.nixos.org/nixpkgs/nixpkgs-27.05pre1133038.7687e73ff439/nixexprs.tar.xz";

  outputs =
    { self, nixpkgs }:
    let
      forAllSystems =
        f:
        nixpkgs.lib.genAttrs [
          "x86_64-linux"
          "aarch64-linux"
          "aarch64-darwin"
        ] (system: f (import nixpkgs { inherit system; }));
    in
    {
      lib = import ./nix/lib;

      # One package per file in ./nix/packages, named after the file.
      packages = forAllSystems (
        pkgs:
        let
          packages = pkgs.lib.packagesFromDirectoryRecursive {
            inherit (pkgs) callPackage;
            directory = ./nix/packages;
          };
        in
        packages // { default = packages.resolver-wasm; }
      );

      devShells = forAllSystems (pkgs: {
        default = pkgs.callPackage ./nix/shell.nix { };
      });

      checks = forAllSystems (
        pkgs:
        import ./nix/tests {
          inherit pkgs;
          cargoWorkspace = self.lib;
          resolverWasm = "${
            self.packages.${pkgs.stdenv.hostPlatform.system}.resolver-wasm
          }/cargo_workspace_wasm.wasm";
        }
      );

      formatter = forAllSystems (pkgs: pkgs.nixfmt-rfc-style);
    };
}
