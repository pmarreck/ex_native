{ pkgs, rust, rustWithSources, target, linkerFlags ? [
  "-Clinker=rust-lld" "-Clinker-flavor=ld.lld" "-Clink-self-contained=yes"
] }:
let
  host = pkgs.stdenv.hostPlatform.rust.rustcTarget;
  # Cargo.lock from the pinned Rust source, library/Cargo.lock at
  # rust-lang/rust commit 5f4effd579500175af844241eb179e756190f1e7.
  # Check it against the installed source during the build so evaluation
  # can compute the vendor graph without first realizing the toolchain.
  lockFile = ./rust-std.Cargo.lock;
  vendor = pkgs.rustPlatform.importCargoLock {
    inherit lockFile;
  };
in
pkgs.stdenvNoCC.mkDerivation {
  pname = "exnative-small-sysroot";
  inherit (rust) version;
  nativeBuildInputs = [ rustWithSources pkgs.jq ] ++ pkgs.lib.optional pkgs.stdenv.hostPlatform.isDarwin pkgs.stdenv.cc;
  dontUnpack = true;
  dontFixup = true;
  buildPhase = ''
    runHook preBuild
    ${pkgs.lib.optionalString pkgs.stdenv.hostPlatform.isDarwin ''
      export DEVELOPER_DIR=${pkgs.apple-sdk}
      export SDKROOT=${pkgs.apple-sdk.sdkroot}
      export MACOSX_DEPLOYMENT_TARGET=${pkgs.stdenv.hostPlatform.darwinMinVersion}
    ''}
    cmp -- ${lockFile} ${rustWithSources}/lib/rustlib/src/rust/library/Cargo.lock || {
      printf '%s\n' 'Refresh nix/rust-std.Cargo.lock from the Rust source pinned by rust-toolchain.toml.' >&2
      exit 1
    }
    export CARGO_HOME="$TMPDIR/cargo"
    mkdir -p src "$CARGO_HOME"
    cat > Cargo.toml <<'EOF'
    [package]
    name = "exnative-build-std"
    version = "0.0.0"
    edition = "2024"

    [profile.release]
    opt-level = "s"
    lto = "fat"
    codegen-units = 1
    panic = "immediate-abort"
    strip = "symbols"
    EOF
    printf '%s\n' 'fn main() {}' > src/main.rs
    cat > "$CARGO_HOME/config.toml" <<'EOF'
    [source.crates-io]
    replace-with = "vendored"
    [source.vendored]
    directory = "${vendor}"
    EOF
    rustflags=(
      ${pkgs.lib.escapeShellArgs linkerFlags}
      "--remap-path-prefix=${rustWithSources}=/exnative-rust-std"
      "--remap-path-prefix=${vendor}=/exnative-rust-std/vendor"
      "--remap-path-prefix=$PWD=/exnative-rust-std/build"
    )
    for source in ${vendor}/*; do
      resolved=$(realpath -- "$source")
      if [[ $source != "$resolved" ]]; then
        rustflags+=("--remap-path-prefix=$resolved=/exnative-rust-std/vendor/''${source##*/}")
      fi
    done
    CARGO_ENCODED_RUSTFLAGS=$(IFS=$'\x1f'; printf '%s' "''${rustflags[*]}")
    export CARGO_ENCODED_RUSTFLAGS
    cargo -Z build-std=std,panic_abort -Z build-std-features= -Z panic-immediate-abort build \
      --offline --release --target ${target} --message-format=json-render-diagnostics > cargo-build.jsonl
    runHook postBuild
  '';
  installPhase = ''
    runHook preInstall
    targetLib="$out/lib/rustlib/${target}/lib"
    mkdir -p "$targetLib"
    jq -ers --arg triple ${target} '
      [ .[] | select(.reason == "compiler-artifact") | .target.name as $crate |
        .filenames[] | select((split("/") | index($triple)) != null) |
        capture("^(?<file>.*)\\.(?<suffix>rlib|rmeta)$") |
        { path: (.file + "." + .suffix), crate: $crate, suffix }
      ] as $artifacts |
      [ ("core", "alloc", "std", "panic_abort") as $crate |
        ("rlib", "rmeta") as $suffix |
        select(all($artifacts[]; .crate != $crate or .suffix != $suffix)) |
        "\($crate).\($suffix)"
      ] as $missing |
      if $missing == [] then $artifacts[].path
      else error("missing standard-library artifacts: " + ($missing | join(", ")))
      end
    ' cargo-build.jsonl > artifacts
    while IFS= read -r artifact; do
      cp -- "$artifact" "$targetLib/"
    done < artifacts
    ${pkgs.lib.optionalString (!pkgs.stdenv.hostPlatform.isDarwin) ''
      ln -s "${rust}/lib/rustlib/${target}/lib/self-contained" "$targetLib/self-contained"
    ''}
    ${pkgs.lib.optionalString (host != target) ''
      ln -s "${rust}/lib/rustlib/${host}" "$out/lib/rustlib/${host}"
    ''}
    runHook postInstall
  '';
}
