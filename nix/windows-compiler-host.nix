{ pkgs, rustSpec, compilerSources, compilerVendor, unicodeCaseData, otpRelease, coreApplications, coreOtpHeaders, revision, independent, sources, frontendFlags, arch ? "amd64" }:
let
  amd64 = pkgs.pkgsCross.mingw-msvcrt-x86_64;
  targets = {
    amd64 = {
      triple = "x86_64-pc-windows-gnu";
      mingw = amd64;
      driver = "gcc";
      flags = "-Lnative=${amd64.windows.pthreads}/lib";
    };
    arm64 = {
      triple = "aarch64-pc-windows-gnullvm";
      mingw = pkgs.pkgsCross.mingw-ucrt-aarch64;
      driver = "clang";
      # Keep the late Clang-injected unwind request on the static archive.
      flags = "-Clink-arg=-Wl,-Bstatic";
    };
  };
  inherit (targets.${arch}) mingw driver flags;
  target = targets.${arch}.triple;
  targetEnv = pkgs.lib.toUpper (builtins.replaceStrings [ "-" ] [ "_" ] target);
  cc = mingw.stdenv.cc;
  linker = "${cc}/bin/${cc.targetPrefix}${driver}";
  rust = pkgs.rust-bin.fromRustupToolchain (rustSpec // {
    targets = rustSpec.targets ++ [ target ];
  });
in
pkgs.stdenv.mkDerivation {
  pname = "exnative-compiler-mswin-${arch}";
  version = "0.1.0";
  src = compilerSources;
  nativeBuildInputs = [ rust cc pkgs.llvmPackages.llvm ];
  outputs = [ "out" "evidence" ];
  strictDeps = true;
  allowedReferences = [ ];
  dontFixup = true;
  NIX_DONT_SET_RPATH = "1";
  EXN_BUILD_TARGET = target;
  EXN_BUILD_PLATFORM = "mswin-${arch}";
  EXN_BUILD_VARIANT = "";
  EXN_BUILD_REVISION = revision;
  EXN_UNICODE_CASE_DATA = unicodeCaseData;
  EXN_LIBRARY_SOURCES = sources;
  EXN_OTP_RELEASE = otpRelease;
  EXN_CORE_APPLICATIONS = coreApplications;
  EXN_OTP_HEADERS = coreOtpHeaders;
  "CARGO_TARGET_${targetEnv}_LINKER" = linker;
  "CARGO_TARGET_${targetEnv}_RUSTFLAGS" =
    "-Ctarget-feature=+crt-static -Clink-arg=-static -Clink-arg=-Wl,--no-insert-timestamp ${flags}${frontendFlags} --remap-path-prefix=${compilerVendor}=/exnative-compiler-vendor";

  configurePhase = ''
    runHook preConfigure
    export CARGO_HOME="$TMPDIR/cargo"
    mkdir -p "$CARGO_HOME"
    cat > "$CARGO_HOME/config.toml" <<'TOML'
    [source.crates-io]
    replace-with = "vendored"
    [source.vendored]
    directory = "${compilerVendor}"
    TOML
    runHook postConfigure
  '';
  buildPhase = ''
    runHook preBuild
    cargo fmt --all --check
    cargo build --frozen --offline --release --target ${target}${pkgs.lib.optionalString independent " --features independent"}
    runHook postBuild
  '';
  installPhase = ''
    runHook preInstall
    install -Dm755 target/${target}/release/exnative.exe "$out/bin/exn.exe"
    mkdir -p "$evidence"
    rustc -vV > "$evidence/rustc.txt"
    ${linker} --version | sed -n '1p' > "$evidence/linker.txt"
    bash ${../tests/m1/check-windows-pe.sh} target/${target}/release/exnative.exe "$evidence" ${arch}
    mv -- "$evidence/pe-headers.txt" "$evidence/pe.txt"
    mv -- "$evidence/windows-libraries.txt" "$evidence/imports.txt"
    strings -e l "$out/bin/exn.exe" > compiler-utf16.txt
    if grep -qF '/nix/store/' compiler-utf16.txt; then
      printf '%s\n' 'The compiler contains a UTF-16 Nix store path.' >&2
      exit 1
    fi
    runHook postInstall
  '';
}
