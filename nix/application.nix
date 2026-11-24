{ pkgs, rust }:
{ src, release ? true }:
pkgs.stdenvNoCC.mkDerivation {
  pname = "exnative-application";
  version = "0.0.0";
  inherit src;
  nativeBuildInputs = [ rust ];
  outputs = [ "out" "evidence" ];
  dontFixup = true;
  buildPhase = ''
    runHook preBuild
    export CARGO_HOME="$TMPDIR/cargo"
    export CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS="-Clinker=rust-lld -Clinker-flavor=ld.lld -Clink-self-contained=yes"
    cargo build --frozen ${if release then "--release" else ""} \
      --target x86_64-unknown-linux-musl --message-format=json > cargo-build.jsonl
    cargo metadata --frozen --format-version=1 --filter-platform x86_64-unknown-linux-musl > cargo-metadata.json
    runHook postBuild
  '';
  installPhase = ''
    runHook preInstall
    install -m 755 target/x86_64-unknown-linux-musl/${if release then "release" else "debug"}/exnative-application "$out"
    mkdir -p "$evidence"
    cp Cargo.toml Cargo.lock cargo-build.jsonl cargo-metadata.json reachability.json source-map.json "$evidence/"
    cp src/main.rs "$evidence/main.rs"
    runHook postInstall
  '';
}
