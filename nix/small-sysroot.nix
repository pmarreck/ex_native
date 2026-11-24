{ pkgs, rust, rustWithSources, target }:
let
  host = pkgs.stdenv.hostPlatform.rust.rustcTarget;
  vendor = pkgs.rustPlatform.importCargoLock {
    lockFile = "${rustWithSources}/lib/rustlib/src/rust/library/Cargo.lock";
  };
in
pkgs.stdenvNoCC.mkDerivation {
  pname = "exnative-small-sysroot";
  inherit (rust) version;
  nativeBuildInputs = [ rustWithSources pkgs.python3 ];
  dontUnpack = true;
  dontFixup = true;
  buildPhase = ''
    runHook preBuild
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
    export CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS="-Clinker=rust-lld -Clinker-flavor=ld.lld -Clink-self-contained=yes"
    cargo -Z build-std=std,panic_abort -Z build-std-features= -Z panic-immediate-abort build \
      --offline --release --target ${target} --message-format=json-render-diagnostics > cargo-build.jsonl
    runHook postBuild
  '';
  installPhase = ''
    runHook preInstall
    targetLib="$out/lib/rustlib/${target}/lib"
    mkdir -p "$targetLib"
    python3 - "$targetLib" ${target} <<'PY'
    import json
    from pathlib import Path
    import shutil
    import sys

    output = Path(sys.argv[1])
    target = sys.argv[2]
    crates = set()
    with Path("cargo-build.jsonl").open() as report:
        for line in report:
            event = json.loads(line)
            if event["reason"] != "compiler-artifact":
                continue
            for filename in event["filenames"]:
                artifact = Path(filename)
                if target in artifact.parts and artifact.suffix in {".rlib", ".rmeta"}:
                    shutil.copyfile(artifact, output / artifact.name)
                    crates.add((event["target"]["name"], artifact.suffix))
    required = {(name, extension) for name in ("core", "alloc", "std", "panic_abort")
                for extension in (".rlib", ".rmeta")}
    if missing := required - crates:
        raise SystemExit(f"missing standard-library artifacts {sorted(missing)}")
    PY
    ln -s "${rust}/lib/rustlib/${target}/lib/self-contained" "$targetLib/self-contained"
    ln -s "${rust}/lib/rustlib/${host}" "$out/lib/rustlib/${host}"
    runHook postInstall
  '';
}
