{ pkgs, rust, allocatorSource }:
{ src, release ? true, cargoVendor ? null, actorVendor ? null, pcre2 ? null, ryu ? null, smallSysroot ? null, fastAllocator ? null, smallAllocatorVendor ? null, cArchives ? [] }:
assert smallSysroot == null || release;
assert fastAllocator == null || (release && smallSysroot == null);
assert smallAllocatorVendor == null || smallSysroot != null;
let
  vendors = builtins.filter (vendor: vendor != null) [ cargoVendor actorVendor smallAllocatorVendor ];
  vendor =
    if vendors == [ ] then null
    else if builtins.length vendors == 1 then builtins.head vendors
    else pkgs.symlinkJoin {
      name = "exnative-application-vendor";
      paths = vendors;
    };
in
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
    ${pkgs.lib.optionalString (vendor != null) ''
      mkdir -p "$CARGO_HOME"
      cat > "$CARGO_HOME/config.toml" <<'EOF'
      [source.crates-io]
      replace-with = "vendored"
      [source.vendored]
      directory = "${vendor}"
      EOF
    ''}
    ${pkgs.lib.optionalString (smallSysroot != null) ''
      substituteInPlace Cargo.toml --replace-fail 'panic = "abort"' 'panic = "immediate-abort"'
    ''}
    ${pkgs.lib.optionalString (fastAllocator != null) ''
      cat ${allocatorSource} >> src/main.rs
    ''}
    export CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS="-Clinker=rust-lld -Clinker-flavor=ld.lld -Clink-self-contained=yes${pkgs.lib.optionalString (pcre2 != null) " -Lnative=${pcre2}/lib"}${pkgs.lib.optionalString (ryu != null) " -Lnative=${ryu}/lib"}${pkgs.lib.optionalString (smallSysroot != null) " --sysroot ${smallSysroot}"}${pkgs.lib.optionalString (vendor != null) " --remap-path-prefix=${vendor}=/exnative-vendor"}${pkgs.lib.optionalString (fastAllocator != null) " -Clink-arg=${fastAllocator}/lib/libmimalloc.a"}${pkgs.lib.concatMapStrings (archive: " -Clink-arg=${archive}") cArchives}"
    cargo ${pkgs.lib.optionalString (smallSysroot != null) "-Z panic-immediate-abort "}build --frozen ${if release then "--release" else ""} \
      --target x86_64-unknown-linux-musl --message-format=json-render-diagnostics > cargo-build.jsonl
    cargo ${pkgs.lib.optionalString (smallSysroot != null) "-Z panic-immediate-abort "}metadata --frozen --format-version=1 --filter-platform x86_64-unknown-linux-musl > cargo-metadata.json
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
