{
  description = "ExNative browser playground";
  inputs.nixpkgs.url = "github:NixOS/nixpkgs/2786a2a72088ecf32aea5b3ec52099e6a7cff78f";
  inputs.compiler.url = "github:pmarreck/ex_native/f6d68bd6c80cdaf1009f2fe1726d83fff3c3aa47";
  outputs = { self, nixpkgs, compiler }:
    let pkgs = nixpkgs.legacyPackages.x86_64-linux;
        # The released direct emitter is a frozen test fixture only.
        reference = pkgs.fetchurl {
          url = "https://raw.githubusercontent.com/pmarreck/ex_native/044925168811f6b733d6055a29b161d95906f590/docs/assets/exn.wasm";
          sha256 = "2e3290b8f4d7b694546120a217fe98936eb8aebf063b66e9bd79d053655bde33";
        };
        browser = { compiler = compiler.packages.x86_64-linux.compiler-wasi; };
    in {
      packages.x86_64-linux = {
        inherit reference;
        test-tools = pkgs.linkFarm "playground-tests" {
          inherit reference;
          site = self.packages.x86_64-linux.default;
          oracle = compiler.packages.x86_64-linux.elixir;
          playwright = pkgs.playwright-driver;
          node = pkgs.nodejs;
          wasmtime = pkgs.wasmtime;
          chromium = pkgs.chromium;
        };
        browser-compiler = browser.compiler;
        wasmtime = pkgs.wasmtime;
        oracle = compiler.packages.x86_64-linux.elixir;
        default = import ./default.nix { inherit pkgs browser compiler; tools = compiler.packages.x86_64-linux; };
        # GitHub Pages serves the files directly, without a Nix installation.
        dist = pkgs.runCommand "exnative-pages.tar" { allowedReferences = []; } ''
          tar --sort=name --hard-dereference --mtime=@1 --owner=0 --group=0 --numeric-owner \
            --mode='u+rwX,go+rX' -cf "$out" -C ${self.packages.x86_64-linux.default} .
        '';
        assets = import ./assets.nix { inherit pkgs browser compiler; tools = compiler.packages.x86_64-linux; };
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
          bash ${./big_o} ${reference} ${./samples/fibonacci.ex}
          touch "$out"
        '';
        elm = import ./checks.nix { inherit pkgs; };
      };
    };
}
