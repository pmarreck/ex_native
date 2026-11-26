{ pkgs, rustSpec, compilerSources, compilerVendor, unicodeCaseData, revision }:
let
  target = "x86_64-pc-windows-gnu";
  mingw = pkgs.pkgsCross.mingw-msvcrt-x86_64;
  cc = mingw.stdenv.cc;
  rust = pkgs.rust-bin.fromRustupToolchain (rustSpec // {
    targets = rustSpec.targets ++ [ target ];
  });
in
pkgs.stdenv.mkDerivation {
  pname = "exnative-compiler-mswin-amd64";
  version = "0.1.0";
  src = compilerSources;
  nativeBuildInputs = [ rust cc pkgs.llvmPackages.llvm ];
  outputs = [ "out" "evidence" ];
  strictDeps = true;
  allowedReferences = [ ];
  dontFixup = true;
  NIX_DONT_SET_RPATH = "1";
  EXN_BUILD_TARGET = target;
  EXN_BUILD_PLATFORM = "mswin-amd64";
  EXN_BUILD_VARIANT = "";
  EXN_BUILD_REVISION = revision;
  EXN_UNICODE_CASE_DATA = unicodeCaseData;
  CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER = "${cc}/bin/${cc.targetPrefix}gcc";
  CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS =
    "-Ctarget-feature=+crt-static -Clink-arg=-static -Clink-arg=-Wl,--no-insert-timestamp -Lnative=${mingw.windows.pthreads}/lib --remap-path-prefix=${compilerVendor}=/exnative-compiler-vendor";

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
    cargo build --frozen --offline --release --target ${target}
    runHook postBuild
  '';
  installPhase = ''
    runHook preInstall
    install -Dm755 target/${target}/release/exnative.exe "$out/bin/exn.exe"
    mkdir -p "$evidence"
    rustc -vV > "$evidence/rustc.txt"
    "$CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER" --version | sed -n '1p' > "$evidence/linker.txt"
    llvm-readobj --file-headers --coff-imports target/${target}/release/exnative.exe > "$evidence/pe.txt"
    grep -Fx '  Machine: IMAGE_FILE_MACHINE_AMD64 (0x8664)' "$evidence/pe.txt"
    grep -Fx '  Subsystem: IMAGE_SUBSYSTEM_WINDOWS_CUI (0x3)' "$evidence/pe.txt"
    awk '/^Import [{]$|^DelayImport [{]$/ { active = 1 } active && /^  Name: / { print tolower($2) } /^}$/ { active = 0 }' \
      "$evidence/pe.txt" | sort -u > "$evidence/imports.txt"
    grep -Fx 'kernel32.dll' "$evidence/imports.txt"
    while IFS= read -r dll; do
      case "$dll" in
        api-ms-win-core-synch-l1-2-0.dll|advapi32.dll|bcrypt.dll|bcryptprimitives.dll|kernel32.dll|msvcrt.dll|ntdll.dll|userenv.dll|ws2_32.dll) ;;
        *) printf 'Unexpected Windows compiler import: %s\n' "$dll" >&2; exit 1 ;;
      esac
    done < "$evidence/imports.txt"
    if LC_ALL=C grep -aqF '/nix/store/' "$out/bin/exn.exe"; then
      printf '%s\n' 'The compiler contains a Nix store path.' >&2
      exit 1
    fi
    strings -e l "$out/bin/exn.exe" > compiler-utf16.txt
    if grep -qF '/nix/store/' compiler-utf16.txt; then
      printf '%s\n' 'The compiler contains a UTF-16 Nix store path.' >&2
      exit 1
    fi
    runHook postInstall
  '';
}
