{ pkgs, rust, allocatorSource }:
{ src, release ? true, dynamic ? false, cargoVendor ? null, actorVendor ? null, mathVendor ? null, actorWorkers ? null, pcre2 ? null, ryu ? null, smallSysroot ? null, fastAllocator ? null, smallAllocatorVendor ? null, cArchives ? [] }:
assert smallSysroot == null || release;
assert fastAllocator == null || (release && smallSysroot == null);
assert smallAllocatorVendor == null || smallSysroot != null;
assert !dynamic || (smallSysroot == null && fastAllocator == null);
assert actorWorkers == null || (actorVendor != null && builtins.match "[1-9][0-9]*" actorWorkers != null);
let
  environment = if dynamic then pkgs.stdenv else pkgs.stdenvNoCC;
  target = if dynamic then "x86_64-unknown-linux-gnu" else "x86_64-unknown-linux-musl";
  targetEnv = if dynamic then "X86_64_UNKNOWN_LINUX_GNU" else "X86_64_UNKNOWN_LINUX_MUSL";
  # Only target links use the host ABI. Cargo's build scripts use Nix's
  # ordinary host linker so they can still execute inside the build sandbox.
  gnuLinker = pkgs.writeShellScript "exnative-gnu-linker" ''
    export NIX_DYNAMIC_LINKER=/lib64/ld-linux-x86-64.so.2
    export NIX_DONT_SET_RPATH=1
    exec cc "$@"
  '';
  linkerFlags = if dynamic
    then "-Clinker=${gnuLinker} -Ctarget-feature=-crt-static"
    else "-Clinker=rust-lld -Clinker-flavor=ld.lld -Clink-self-contained=yes";
  releasePanic = if actorVendor != null then "unwind" else "abort";
  vendors = builtins.filter (vendor: vendor != null) [ cargoVendor actorVendor mathVendor smallAllocatorVendor ];
  vendor =
    if vendors == [ ] then null
    else if builtins.length vendors == 1 then builtins.head vendors
    else pkgs.symlinkJoin {
      name = "exnative-application-vendor";
      paths = vendors;
    };
in
environment.mkDerivation {
  pname = "exnative-application";
  version = "0.0.0";
  inherit src;
  nativeBuildInputs = [ rust ] ++ pkgs.lib.optional (mathVendor != null && !dynamic) pkgs.stdenv.cc;
  NIX_NO_SELF_RPATH = if dynamic then "1" else null;
  EXN_ACTOR_DEFAULT_WORKERS = actorWorkers;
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
      substituteInPlace Cargo.toml --replace-fail 'panic = "${releasePanic}"' 'panic = "immediate-abort"'
    ''}
    ${pkgs.lib.optionalString (fastAllocator != null) ''
      cat ${allocatorSource} >> src/main.rs
    ''}
    export CARGO_TARGET_${targetEnv}_RUSTFLAGS="${linkerFlags}${pkgs.lib.optionalString (pcre2 != null) " -Lnative=${pcre2}/lib"}${pkgs.lib.optionalString (ryu != null) " -Lnative=${ryu}/lib"}${pkgs.lib.optionalString (smallSysroot != null) " --sysroot ${smallSysroot}"}${pkgs.lib.optionalString (vendor != null) " --remap-path-prefix=${vendor}=/exnative-vendor"}${pkgs.lib.optionalString (fastAllocator != null) " -Clink-arg=${fastAllocator}/lib/libmimalloc.a"}${pkgs.lib.concatMapStrings (archive: " -Clink-arg=${archive}") cArchives}"
    cargo ${pkgs.lib.optionalString (smallSysroot != null) "-Z panic-immediate-abort "}build --frozen ${if release then "--release" else ""} \
      --target ${target} --message-format=json-render-diagnostics > cargo-build.jsonl
    cargo ${pkgs.lib.optionalString (smallSysroot != null) "-Z panic-immediate-abort "}metadata --frozen --format-version=1 --filter-platform ${target} > cargo-metadata.json
    runHook postBuild
  '';
  installPhase = ''
    runHook preInstall
    install -m 755 target/${target}/${if release then "release" else "debug"}/exnative-application "$out"
    mkdir -p "$evidence"
    cp Cargo.toml Cargo.lock cargo-build.jsonl cargo-metadata.json reachability.json source-map.json "$evidence/"
    cp src/main.rs "$evidence/main.rs"
    runHook postInstall
  '';
}
