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
  bigintLock = compiler.outPath + "/crates/exnative-cli/src/runtime/Cargo.bigint.lock";
  bigintVendor = pkgs.rustPlatform.importCargoLock { lockFile = bigintLock; };
  mathVendor = pkgs.rustPlatform.importCargoLock { lockFile = compiler.outPath + "/crates/exnative-cli/src/runtime/Cargo.core_math.lock"; };
  runtime = pkgs.runCommand "exnative-wasi-runtime" {
    nativeBuildInputs = [ tools.crossRust pkgs.wasm-tools ];
    allowedReferences = [];
    CHECKED_SOURCE = compiler.outPath + "/crates/exnative-cli/src/runtime/int_checked.rs";
    FLOAT_BIG_SOURCE = compiler.outPath + "/crates/exnative-cli/src/runtime/float_big.rs";
    FLOAT_SOURCE = compiler.outPath + "/crates/exnative-cli/src/runtime/float_text.rs";
  } ''
    mkdir "$out"
    export INTEGER_SOURCE="$PWD/integer_impl.rs"
    flags=(
      --remap-path-prefix=${compiler.outPath}=exnative --remap-path-prefix=${../backend}=backend
      -C opt-level=s -C strip=symbols -C panic=abort
      -C link-arg=--export=program_entry -C link-arg=--export=space -C link-arg=--export=term
      -C link-arg=--max-memory=67108864
      -L native=${tools.wasiFloatShort}/lib -L native=${tools.wasiRuntime.out}/lib
    )
    integer_source() {
      sed 's|/\*exn:integer zero\*/|RuntimeError::ZeroDivisor|g' ${compiler.outPath}/crates/exnative-cli/src/runtime/"$1" >"$INTEGER_SOURCE"
    }
    # Only the SDK's locked versions are available to Cargo. Use one
    # closure of vendored sources for both optional dependencies.
    export CARGO_HOME="$TMPDIR/cargo"
    mkdir -p .cargo vendor
    for src in ${bigintVendor}/* ${mathVendor}/*; do
      if test -d "$src"; then ln -s "$src" vendor/; fi
    done
    cat >.cargo/config.toml <<CONFIG
    [source.crates-io]
    replace-with = "vendored-sources"
    [source.vendored-sources]
    directory = "$PWD/vendor"
    CONFIG
    cat >Cargo.toml <<'MANIFEST'
    [package]
    name = "exnative-application"
    version = "0.0.0"
    edition = "2024"
    [[bin]]
    name = "runtime"
    path = "${../backend}/runtime.rs"
    [features]
    promoted = ["dep:ibig"]
    sine = ["dep:core_math_rs"]
    cosine = ["dep:core_math_rs"]
    [dependencies]
    ibig = { version = "=0.3.6", default-features = false, features = ["std"], optional = true }
    core_math_rs = { path = "${compiler.inputs.core-math-rs}", optional = true }
    [profile.release]
    opt-level = "s"
    panic = "abort"
    [profile.release.package.core_math_rs]
    opt-level = 3
    MANIFEST
    cargo generate-lockfile --offline
    export RUSTFLAGS="--remap-path-prefix=$PWD=build --remap-path-prefix=${compiler.inputs.core-math-rs}=core_math_rs"
    for integers in checked promoted; do
      opts=()
      if [[ $integers = promoted ]]; then
        integer_source int_big.rs
        opts+=(--features promoted)
      else
        integer_source int_small.rs
      fi
      for trig in none sine cosine sine,cosine; do
        features=("''${opts[@]}")
        if [[ $trig != none ]]; then features+=(--features "$trig"); fi
        cargo rustc --frozen --release --target-dir target --target wasm32-wasip1 "''${features[@]}" -- "''${flags[@]}"
        file="$out/$integers-$trig.wasm"
        cp target/wasm32-wasip1/release/runtime.wasm "$file"
        wasm-tools validate "$file"
      done
    done
  '';
  extension = ''
    (
      cd crates/exnative-cli/src
      mkdir emit/browser
      cp --no-preserve=mode ${../backend}/*.rs emit/browser/
      awk -f ${../backend}/names.awk analysis.rs >emit/browser/names.rs
      # Browser jobs need the Rust preview and report only. The standalone
      # runtime already links the pinned math implementation. Keep normal
      # emit-rust package checks and source copying on the SDK path.
      sed -i '/let core_math = core_math_source(\&program, sdk.as_ref())?;/s/= core_math_source(\&program, sdk.as_ref())?;/= if std::env::var_os("EXN_BROWSER").is_some() { None } else { core_math_source(\&program, sdk.as_ref())? };/' main.rs
      sed -i -e '1i mod browser;' -e '/let math_libraries: Vec<MathLibrary> =/i\    if std::env::var_os("EXN_BROWSER").is_some() {\n        fs::create_dir(directory.join("src"))?;\n        fs::write(directory.join("src/main.rs"), rust)?;\n        fs::write(directory.join("source-map.json"), source_map)?;\n        fs::write(directory.join("reachability.json"), report)?;\n        return browser::emit(program, directory);\n    }' emit.rs
    )
    cargo fmt --all
  '';
  additions = old: {
    EXN_WASM_RUNTIME = runtime;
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
