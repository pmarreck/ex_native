{ pkgs, compiler }:
let
  # The pin publishes a compiler bundle but keeps its compiler derivation
  # private. Extend just that WASI binary using the pin's existing overlay
  # entry point. Keep its validation, tests, WASI runner and notices intact.
  original = compiler.inputs.rust-overlay;
  inject = final: prev: {
    stdenv = prev.stdenv // {
      mkDerivation = args:
        prev.stdenv.mkDerivation (if builtins.isAttrs args && args ? EXN_BUILD_TARGET
          && !(args ? EXN_WASM_RUNTIME)
          && args.EXN_BUILD_TARGET == "wasm32-wasip1" && args.pname == "exnative"
          then args // additions args else args);
    };
  };
  inputs = compiler.inputs // {
    self = compiler;
    rust-overlay = original // {
      overlays.default = pkgs.lib.composeExtensions original.overlays.default inject;
    };
  };
  pinned = (import (compiler.outPath + "/flake.nix")).outputs inputs;
  rust = import compiler.inputs.nixpkgs {
    system = pkgs.stdenv.hostPlatform.system;
    overlays = [ original.overlays.default ];
  };
  spec = (builtins.fromTOML (builtins.readFile (compiler.outPath + "/rust-toolchain.toml"))).toolchain;
  libraries = import (compiler.outPath + "/nix/c-runtime.nix") {
    inherit pkgs;
    erlang = pkgs.beam28Packages.erlang;
  };
  tools = {
    crossRust = rust.rust-bin.fromRustupToolchain (spec // {
      targets = spec.targets ++ [ "wasm32-wasip1" "aarch64-unknown-linux-musl" ];
    });
    wasiRuntime = libraries.buildRegexPcre2 pkgs.pkgsCross.wasi32;
    wasiFloatShort = libraries.buildFloatShort pkgs.pkgsCross.wasi32;
  };
  runtime = pkgs.runCommand "exnative-wasi-runtime" {
    nativeBuildInputs = [ tools.crossRust pkgs.wasm-tools ];
    allowedReferences = [];
    FLOAT_SOURCE = compiler.outPath + "/crates/exnative-cli/src/runtime/float_text.rs";
  } ''
    mkdir "$out"
    rustc --remap-path-prefix=${compiler.outPath}=exnative --remap-path-prefix=${../backend}=backend --edition 2024 -C opt-level=s -C strip=symbols -C panic=abort \
      -C link-arg=--export=program_entry -C link-arg=--export=space -C link-arg=--export=term \
      -C link-arg=--max-memory=67108864 --target wasm32-wasip1 \
      -L native=${tools.wasiFloatShort}/lib -L native=${tools.wasiRuntime.out}/lib ${../backend}/runtime.rs -o "$out/runtime.wasm"
    wasm-tools validate "$out/runtime.wasm"
  '';
  extension = ''
    (
      cd crates/exnative-cli/src
      mkdir emit/browser
      cp --no-preserve=mode ${../backend}/*.rs emit/browser/
      awk -f ${../backend}/names.awk analysis.rs >emit/browser/names.rs
      sed -i -e '1i mod browser;' -e '/fs::write(directory.join("source-map.json")/a\    browser::emit(program, directory)?;' emit.rs
    )
    cargo fmt --all
  '';
  additions = old: {
    EXN_WASM_RUNTIME = "${runtime}/runtime.wasm";
    postPatch = (old.postPatch or "") + extension;
  };
in {
  inherit runtime;
  compiler = pinned.packages.x86_64-linux.compiler-wasi;
  formatter = tools.crossRust;
  host = (compiler.packages.x86_64-linux.independent.overrideAttrs additions).overrideAttrs (_: {
    CARGO_PROFILE_RELEASE_OPT_LEVEL = "0";
    CARGO_PROFILE_RELEASE_LTO = "false";
    CARGO_PROFILE_RELEASE_CODEGEN_UNITS = "32";
  });
}
