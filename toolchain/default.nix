{ pkgs, compiler, wasi }:
let
  rust = name: sha256: pkgs.fetchurl {
    url = "https://oligamiq.github.io/rust_wasm/v3.0.0/${name}.tar.gz";
    inherit sha256;
  };
  rustc = rust "rustc_opt.wasm" "77befc453f3ec12b5466ddff10f75e8f8734cc9d0fc71c3cc1f90f5165dcdb9d";
  sysroot = rust "wasm32-wasip1" "c821557a915c62d523cdf70372ec5fc37b305ed8c12c5bdd0d9ad318598b010d";
  libraries = import (compiler.outPath + "/nix/c-runtime.nix") {
    inherit pkgs;
    erlang = pkgs.beam28Packages.erlang;
  };
  vendor = name: pkgs.rustPlatform.importCargoLock {
    lockFile = compiler.outPath + "/crates/exnative-cli/src/runtime/Cargo.${name}.lock";
  };
in pkgs.runCommand "exnative-playground-rustc" {
  nativeBuildInputs = [ pkgs.nodejs ];
  BIGINT = vendor "bigint";
  MATH = vendor "core_math";
  CORE = compiler.inputs.core-math-rs;
  PCRE = (libraries.buildRegexPcre2 pkgs.pkgsCross.wasi32).out;
  FLOAT = libraries.buildFloatShort pkgs.pkgsCross.wasi32;
  allowedReferences = [];
} ''
  mkdir -p "$out" sysroot toolchain static/assets/wasi
  tar xzf ${rustc} rustc_opt.wasm
  tar xzf ${sysroot} -C sysroot
  tar xzf ${wasi}
  cp package/dist/*.js static/assets/wasi/
  cp ${./package.mjs} toolchain/package.mjs
  cp ${./node-thread.mjs} toolchain/node-thread.mjs
  cp ${../static/rustc.js} static/rustc.js
  cp ${../static/rustc-thread.js} static/rustc-thread.js
  DEST="$out" node toolchain/package.mjs
''
