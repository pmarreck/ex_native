{
  description = "ExNative compiler bootstrap and qualification probes";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/2786a2a72088ecf32aea5b3ec52099e6a7cff78f";
    rust-overlay = {
      url = "github:oxalica/rust-overlay/ea2084066e0f3fed86a76a2654658ed2eb998046";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs = { nixpkgs, rust-overlay, ... }:
    let
      system = "x86_64-linux";
      pkgs = import nixpkgs { inherit system; overlays = [ rust-overlay.overlays.default ]; };
      rust = pkgs.rust-bin.fromRustupToolchainFile ./rust-toolchain.toml;
      beam = pkgs.beam28Packages;
      elixir = beam.elixir_1_20;
      tools = [ rust elixir beam.erlang pkgs.python3 pkgs.binutils ];
      src = pkgs.lib.fileset.toSource {
        root = ./.;
        fileset = pkgs.lib.fileset.unions [
          ./frontend
          ./tests/m0
          ./examples/root-lifecycle.exs
          ./docs/ExNative-SPEC.md
          ./docs/compatibility.md
        ];
      };
      cargoVendor = pkgs.rustPlatform.importCargoLock {
        lockFile = ./tests/m0/dependency-control/Cargo.lock;
      };
      m0 = pkgs.runCommand "exnative-m0" {
        inherit src;
        nativeBuildInputs = tools;
        allowedReferences = [ ];
      } ''
        python3 -B "$src/tests/m0/run.py" "$out" ${cargoVendor}
      '';
      releaseCheck = pkgs.runCommand "exnative-release-completeness" {
        inherit src;
        nativeBuildInputs = [ pkgs.python3 ];
      } ''
        python3 -B "$src/tests/m0/release.py"
        touch "$out"
      '';
    in
    {
      devShells.${system}.default = pkgs.mkShell { packages = tools; };
      packages.${system} = {
        default = m0;
        release-check = releaseCheck;
      };
      checks.${system}.m0 = m0;
    };
}
