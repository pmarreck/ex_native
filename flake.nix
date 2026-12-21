{
  description = "ExNative browser playground";
  inputs.nixpkgs.url = "github:NixOS/nixpkgs/2786a2a72088ecf32aea5b3ec52099e6a7cff78f";
  inputs.compiler.url = "github:pmarreck/ex_native/d62c3ac92d81f79e0e6585fad6b266b0a3ad7676";
  outputs = { self, nixpkgs, compiler }:
    let pkgs = nixpkgs.legacyPackages.x86_64-linux;
        browser = import ./nix/browser.nix { inherit pkgs compiler; };
    in {
      packages.x86_64-linux = {
        browser-tools = browser.formatter;
        browser-compiler = browser.compiler;
        browser-host = browser.host;
        browser-runtime = browser.runtime;
        wasmtime = pkgs.wasmtime;
        oracle = compiler.packages.x86_64-linux.elixir;
        default = import ./default.nix { inherit pkgs browser; tools = compiler.packages.x86_64-linux; };
        assets = import ./assets.nix { inherit pkgs browser; tools = compiler.packages.x86_64-linux; };
        formatter = pkgs.elmPackages.elm-format;
        elm = pkgs.elmPackages.elm;
        playwright = pkgs.playwright-driver;
        images = pkgs.imagemagick;
      };
      checks.x86_64-linux = {
        build = self.packages.x86_64-linux.default;
        integerWork = pkgs.runCommand "exnative-integer-work" {
          nativeBuildInputs = [ pkgs.wasmtime ];
        } ''
          bash ${./big_o} ${browser.compiler}/bin/exn.wasm ${./samples/fibonacci.ex}
          touch "$out"
        '';
        elm = import ./checks.nix { inherit pkgs; };
      };
    };
}
