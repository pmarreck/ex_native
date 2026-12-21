{ pkgs, compiler }:
let
  # Expose the underlying toolchain and derivations of the pinned compiler
  # bundle so this branch can add the emitter before building that bundle.
  source = pkgs.runCommand "playground-compiler-source" {} ''
    mkdir "$out"
    cp -R ${compiler.outPath}/. "$out/"
    substituteInPlace "$out/flake.nix" --replace-fail \
      'compiler-wasi = wasiCompilerBundle;' \
      'inherit wasiCompiler crossRust wasiRuntime wasiFloatShort; compiler-wasi = wasiCompilerBundle;'
  '';
  tools = ((import (source + "/flake.nix")).outputs
    (compiler.inputs // { self = compiler; })).packages.x86_64-linux;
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
  extend = drv: drv.overrideAttrs (old: {
    EXN_WASM_RUNTIME = "${runtime}/runtime.wasm";
    postPatch = (old.postPatch or "") + extension;
  });
in {
  inherit runtime;
  compiler = extend tools.wasiCompiler;
  formatter = tools.crossRust;
  host = (extend compiler.packages.x86_64-linux.independent).overrideAttrs (_: {
    CARGO_PROFILE_RELEASE_OPT_LEVEL = "0";
    CARGO_PROFILE_RELEASE_LTO = "false";
    CARGO_PROFILE_RELEASE_CODEGEN_UNITS = "32";
  });
}
