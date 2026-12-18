{ pkgs, compiler, elixir, pcre2, ryu, validator, rust, cargo, vendor, coreMath, erlang, compilerNotices }:
let
  target = "x86_64-pc-windows-gnu";
  mingwNotice = path: hash: pkgs.fetchurl {
    url = "https://raw.githubusercontent.com/mingw-w64/mingw-w64/v12.0.0/${path}";
    inherit hash;
  };
  mingwCopying = mingwNotice "COPYING.MinGW-w64/COPYING.MinGW-w64.txt"
    "sha256-845hlL07+htlTxGOWs7+CurUN7vmae7kOVfMxlpxJ/E=";
  mingwRuntimeCopying = mingwNotice "COPYING.MinGW-w64-runtime/COPYING.MinGW-w64-runtime.txt"
    "sha256-6bLcAkUeopCSofJfoPPAcgftQh8YB9/7DE5tzmne570=";
  winpthreadsCopying = mingwNotice "mingw-w64-libraries/winpthreads/COPYING"
    "sha256-YyY2FM3Sny+Ty6hemS8EGzH5/HtAM2kvMSaUiaihsXc=";
  layout = pkgs.writeText "exnative-windows-amd64-toolchain.json" (builtins.toJSON {
    version = 1;
    cargo = "rust/bin/cargo.exe";
    rustc = "rust/bin/rustc.exe";
    vendor = "vendor";
    core_math = "core-math";
    native = {
      triple = target;
      pcre2 = "pcre2/lib";
      ryu = "ryu/lib";
      linker = "rust/lib/rustlib/${target}/bin/self-contained/ld.exe";
      dlltool = "rust/lib/rustlib/${target}/bin/self-contained/dlltool.exe";
      rustflags = [
        "-Zunstable-options"
        "-Clinker-flavor=gnu"
        "-Clink-self-contained=yes"
        "-Ctarget-feature=+crt-static"
        "-Clink-arg=--no-insert-timestamp"
      ];
    };
  });
in
pkgs.runCommand "exnative-sdk-mswin-amd64" {
  nativeBuildInputs = [ cargo pkgs.jq ];
  allowedReferences = [ ];
} ''
  set -euo pipefail
  sdk="$out/lib/exnative"
  install -Dm755 ${compiler}/bin/exn.exe "$out/bin/exn.exe"
  install -Dm644 ${layout} "$sdk/toolchain.json"
  install -Dm644 ${pcre2.out}/lib/libpcre2-8.a "$sdk/pcre2/lib/libpcre2-8.a"
  install -Dm644 ${ryu}/lib/libexnative_float_short.a "$sdk/ryu/lib/libexnative_float_short.a"
  cp -R ${rust} "$sdk/rust"
  cp -RL ${vendor} "$sdk/vendor"
  cp -R ${coreMath} "$sdk/core-math"
  mkdir -p "$out/share/exnative/notices"
  notices="$out/share/exnative/notices"
  install -Dm644 ${../LICENSE} "$notices/exnative/LICENSE"
  cp -R --no-preserve=mode ${compilerNotices} "$notices/compiler"
  install -Dm644 ${elixir.src}/LICENSE "$notices/elixir/LICENSE"
  install -Dm644 ${validator.src}/LICENCE.md "$notices/pcre2-${validator.version}/LICENCE.md"
  mkdir -p "$notices/pcre2-${pcre2.version}"
  for file in LICENCE.md COPYING; do
    tar -xOf ${pcre2.src} "pcre2-${pcre2.version}/$file" > "$notices/pcre2-${pcre2.version}/$file"
  done
  install -Dm644 ${cargo}/share/doc/rust/licenses/LLVM-exception.txt "$notices/erlang/Ryu-LLVM-exception"
  install -Dm644 ${erlang.src}/erts/emulator/ryu/vendor.info "$notices/erlang/Ryu-vendor.info"
  install -Dm644 ${erlang.src}/erts/emulator/ryu/LICENSE-Apache2 "$notices/erlang/Ryu-LICENSE-Apache2"
  install -Dm644 ${erlang.src}/erts/emulator/ryu/LICENSE-Boost "$notices/erlang/Ryu-LICENSE-Boost"
  cp -R --no-preserve=mode ${rust}/share/exnative-rust "$notices/toolchain"
  for file in COPYING3 COPYING.RUNTIME README.txt; do
    install -Dm644 "${rust}/share/doc/$file" "$notices/toolchain/mingw/$file"
  done
  cp -R ${rust}/share/doc/rust "$notices/toolchain/rust"
  install -Dm644 ${mingwCopying} "$notices/toolchain/mingw/MinGW-w64-LICENSE"
  install -Dm644 ${mingwRuntimeCopying} "$notices/toolchain/mingw/MinGW-w64-runtime-LICENSE"
  install -Dm644 ${winpthreadsCopying} "$notices/toolchain/mingw/Winpthreads-LICENSE"
  cat > "$notices/toolchain/mingw/SOURCE-VERSIONS" <<'SOURCES'
Rust Windows distribution recipe https://github.com/rust-lang/rust/blob/5f4effd579500175af844241eb179e756190f1e7/src/ci/scripts/install-mingw.sh
MinGW-w64 Windows toolchain builds https://github.com/niXman/mingw-builds-binaries/releases/tag/14.2.0-rt_v12-rev2
Exact upstream Windows toolchain archive x86_64-14.2.0-release-posix-seh-msvcrt-rt_v12-rev2.7z
GNU Binutils 2.44 upstream source https://ftp.gnu.org/gnu/binutils/binutils-2.44.tar.xz
GCC 14.2.0 upstream source https://ftp.gnu.org/gnu/gcc/gcc-14.2.0/gcc-14.2.0.tar.xz
MinGW-w64 sources and build recipes https://github.com/niXman/mingw-builds
SOURCES
  mkdir core-math-vendor && ln -s ${coreMath} core-math-vendor/core_math_rs
  bash ${./application-notices.sh} "$notices" "Windows AMD64" ${vendor} "$PWD/core-math-vendor"
  (cd "$notices" && sha256sum --check --strict SHA256SUMS >/dev/null)
  if [[ -n $(find "$out" -type l -print -quit) ]]; then
    printf '%s\n' 'Windows SDK needs an ordinary relocatable directory tree.' >&2
    exit 1
  fi
  if grep -arlF '/nix/store/' "$out"; then
    printf '%s\n' 'The Windows SDK contains an embedded Nix store path.' >&2
    exit 1
  fi
  for component in frontend elixir erlang; do
    test ! -e "$sdk/$component"
  done
  test -z "$(find "$out" -iname '*.beam' -print -quit)"
''
