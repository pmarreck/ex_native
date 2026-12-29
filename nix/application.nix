{ pkgs, rust, allocatorSource }:
{ src, release ? true, dynamic ? false, wasi ? false, windows ? null, cargoVendor ? null, actorVendor ? null, tls ? false, mathVendor ? null, libcVendor ? null, actorWorkers ? null, pcre2 ? null, ryu ? null, smallSysroot ? null, fastAllocator ? null, smallAllocatorVendor ? null, cArchives ? [] }:
assert !tls || actorVendor != null;
assert smallSysroot == null || release;
assert fastAllocator == null || (release && smallSysroot == null);
assert smallAllocatorVendor == null || smallSysroot != null;
assert !dynamic || (smallSysroot == null && fastAllocator == null);
assert !wasi || (!dynamic && smallSysroot == null && fastAllocator == null && actorVendor == null && cArchives == [ ]);
assert windows == null || (
  !dynamic && !wasi && smallSysroot == null && fastAllocator == null && actorVendor == null
  && cArchives == [ ] && pcre2 == null && ryu == null
);
assert actorWorkers == null || (actorVendor != null && builtins.match "[1-9][0-9]*" actorWorkers != null);
let
  environment = if dynamic then pkgs.stdenv else pkgs.stdenvNoCC;
  windowsAmd64 = pkgs.pkgsCross.mingw-msvcrt-x86_64;
  windowsArm64 = pkgs.pkgsCross.mingw-ucrt-aarch64;
  windowsTools = {
    mswin-amd64 = {
      triple = "x86_64-pc-windows-gnu";
      cc = windowsAmd64.stdenv.cc;
      driver = "gcc";
      flags = "-Lnative=${windowsAmd64.windows.pthreads}/lib";
    };
    mswin-arm64 = {
      triple = "aarch64-pc-windows-gnullvm";
      cc = windowsArm64.stdenv.cc;
      driver = "clang";
      # Keep the late Clang-injected unwind request on the static archive.
      flags = "-Clink-arg=-Wl,-Bstatic"
        # The cross CRT's prebuilt debug sections contain its Nix header path.
        + pkgs.lib.optionalString (!release) " -Clink-arg=-Wl,--strip-debug";
    };
  }.${windows};
  target = if windows != null then windowsTools.triple else if wasi then "wasm32-wasip1"
    else if dynamic then "x86_64-unknown-linux-gnu" else "x86_64-unknown-linux-musl";
  extension = if windows != null then ".exe" else if wasi then ".wasm" else "";
  targetEnv = pkgs.lib.toUpper (builtins.replaceStrings [ "-" ] [ "_" ] target);
  # Only target links use the host ABI. Cargo's build scripts use Nix's
  # ordinary host linker so they can still execute inside the build sandbox.
  gnuLinker = pkgs.writeShellScript "exnative-gnu-linker" ''
    export NIX_DYNAMIC_LINKER=/lib64/ld-linux-x86-64.so.2
    export NIX_DONT_SET_RPATH=1
    exec cc "$@"
  '';
  windowsLinker = pkgs.writeShellScript "exnative-${windows}-linker" ''
    export NIX_DONT_SET_RPATH=1
    exec ${windowsTools.cc}/bin/${windowsTools.cc.targetPrefix}${windowsTools.driver} "$@"
  '';
  linkerFlags = if windows != null then
    "-Clinker=${windowsLinker} -Ctarget-feature=+crt-static -Clink-arg=-static -Clink-arg=-Wl,--no-insert-timestamp ${windowsTools.flags}"
    else if wasi then "" else if dynamic
    then "-Clinker=${gnuLinker} -Ctarget-feature=-crt-static"
    else "-Clinker=rust-lld -Clinker-flavor=ld.lld -Clink-self-contained=yes";
  releasePanic = if actorVendor != null then "unwind" else "abort";
  vendors = builtins.filter (vendor: vendor != null) [ cargoVendor actorVendor mathVendor libcVendor smallAllocatorVendor ];
  vendor =
    if vendors == [ ] then null
    else if builtins.length vendors == 1 then builtins.head vendors
    else pkgs.symlinkJoin {
      name = "exnative-application-vendor";
      paths = vendors;
    };
in
environment.mkDerivation ({
  pname = "exnative-application";
  version = "0.0.0";
  inherit src;
  nativeBuildInputs = [ rust ] ++ pkgs.lib.optional (mathVendor != null && !dynamic) pkgs.stdenv.cc
    ++ pkgs.lib.optionals tls [ pkgs.cmake pkgs.perl pkgs.stdenv.cc ]
    ++ pkgs.lib.optional (windows != null) windowsTools.cc;
  CC_x86_64_unknown_linux_musl = if tls && !dynamic then "${pkgs.pkgsMusl.stdenv.cc}/bin/cc" else null;
  AR_x86_64_unknown_linux_musl = if tls && !dynamic then "${pkgs.pkgsMusl.stdenv.cc}/bin/ar" else null;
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
    # Cargo writes a message as each unit finishes, so crates that build in
    # parallel come in either order. The evidence keeps the messages in one
    # order, sorted, so that a rebuild writes the same output; every reader
    # selects them by reason or target, never by position.
    cargo ${pkgs.lib.optionalString (smallSysroot != null) "-Z panic-immediate-abort "}build --frozen ${if release then "--release" else ""} \
      --target ${target} --message-format=json-render-diagnostics > cargo-messages.jsonl
    LC_ALL=C sort cargo-messages.jsonl > cargo-build.jsonl
    cargo ${pkgs.lib.optionalString (smallSysroot != null) "-Z panic-immediate-abort "}metadata --frozen --format-version=1 --filter-platform ${target} > cargo-metadata.json
    runHook postBuild
  '';
  installPhase = ''
    runHook preInstall
    install -m 755 target/${target}/${if release then "release" else "debug"}/exnative-application${extension} "$out"
    mkdir -p "$evidence"
    cp Cargo.toml Cargo.lock cargo-build.jsonl cargo-metadata.json reachability.json source-map.json "$evidence/"
    cp src/main.rs "$evidence/main.rs"
    runHook postInstall
  '';
} // pkgs.lib.optionalAttrs tls {
  # CMake builds AWS-LC under Cargo. The generated application itself is Rust.
  dontUseCmakeConfigure = true;
} // pkgs.lib.optionalAttrs (windows != null) {
  __structuredAttrs = true;
  outputChecks.out.allowedReferences = [ ];
})
