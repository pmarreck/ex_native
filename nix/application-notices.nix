{
  pkgs, rust, elixir, erlang, regexPcre2, fastAllocator, vendors,
  platformLabel ? "Linux AMD64",
  includeGlibc ? true,
  jitGcc ? null,
}:
let
  unicodeLicense = pkgs.fetchurl {
    url = "https://raw.githubusercontent.com/unicode-org/unicodetools/ecd26be2e82be37609090942c14e518e57e905d8/LICENSE";
    hash = "sha256-/lxitUPih5gdsZjyrPoMpzLRJZGhAkU23I/YXazXcQQ=";
  };
  unicodeReadme = pkgs.fetchurl {
    url = "https://www.unicode.org/Public/17.0.0/ucd/ReadMe.txt";
    hash = "sha256-n+GpC9MmWdeVNhYoPcK/+qFlUYqums4CYEDELFWbpgY=";
  };
in
pkgs.runCommand "exnative-application-notices" {
  nativeBuildInputs = [ rust pkgs.jq ];
  allowedReferences = [ ];
} ''
  install -Dm644 ${rust}/share/doc/rust/COPYRIGHT-library.html "$out/rust/COPYRIGHT-library.html"
  mkdir -p "$out/rust/licenses"
  cp -L ${rust}/share/doc/rust/licenses/*.txt "$out/rust/licenses/"

  mkdir -p "$out/musl" "$out/pcre2"
  ${pkgs.lib.optionalString (jitGcc != null) ''
    mkdir -p "$out/gcc-runtime"
    for notice in COPYING3 COPYING.RUNTIME; do
      tar -xOf ${jitGcc.src} gcc-${jitGcc.version}/"$notice" > "$out/gcc-runtime/$notice"
      test -s "$out/gcc-runtime/$notice"
    done
    printf '%s\n' 'GCC ${jitGcc.version} instruction cache support for PCRE2 JIT' > "$out/gcc-runtime/README"
  ''}
  tar -xOf ${pkgs.musl.src} musl-${pkgs.musl.version}/COPYRIGHT > "$out/musl/COPYRIGHT"
  ${pkgs.lib.optionalString includeGlibc ''
    mkdir -p "$out/glibc"
    glibc="glibc-${pkgs.glibc.version}"
    tar -xf ${pkgs.glibc.src} "$glibc"/{COPYING.LESSERv2,COPYING.LIB,COPYINGv2,COPYINGv3,LICENSES}
    cp -L "$glibc"/{COPYING.LESSERv2,COPYING.LIB,COPYINGv2,COPYINGv3,LICENSES} "$out/glibc/"
  ''}
  for file in LICENCE.md COPYING; do
    tar -xOf ${regexPcre2.src} "pcre2-${regexPcre2.version}/$file" > "$out/pcre2/$file"
  done

  install -Dm644 ${fastAllocator.src}/LICENSE "$out/mimalloc/LICENSE"
  # OTP's d2s.c (Apache-2.0 OR BSL-1.0) includes to_chars.h from Microsoft's
  # STL (Apache-2.0 WITH LLVM-exception AND BSL-1.0, Microsoft Corporation
  # and Ulf Adams), as vendor.info records: all three texts come along.
  install -Dm644 ${erlang.src}/erts/emulator/ryu/LICENSE-Boost "$out/otp-ryu/LICENSE-Boost"
  install -Dm644 ${erlang.src}/erts/emulator/ryu/LICENSE-Apache2 "$out/otp-ryu/LICENSE-Apache2"
  install -Dm644 ${rust}/share/doc/rust/licenses/LLVM-exception.txt "$out/otp-ryu/LICENSE-LLVM-exception"
  install -Dm644 ${erlang.src}/erts/emulator/ryu/vendor.info "$out/otp-ryu/vendor.info"
  install -Dm644 ${../LICENSE} "$out/exnative/LICENSE"
  install -Dm644 ${elixir.src}/LICENSE "$out/elixir/LICENSE"
  install -Dm644 ${unicodeLicense} "$out/unicode-16.0/LICENSE"
  install -Dm644 ${erlang.src}/lib/stdlib/uc_spec/vendor.info "$out/unicode-16.0/vendor.info"
  install -Dm644 ${unicodeLicense} "$out/unicode-17.0/LICENSE"
  install -Dm644 ${unicodeReadme} "$out/unicode-17.0/ReadMe.txt"

  bash ${./application-notices.sh} "$out" ${pkgs.lib.escapeShellArg platformLabel} ${pkgs.lib.escapeShellArgs vendors}
''
