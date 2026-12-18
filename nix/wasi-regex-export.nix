# WebAssembly has no ELF symbol localization. Prefix the exact symbols
# defined by the runtime archive when rebuilding it for the compiler.
# The application itself still links the ordinary, unmodified archive.
{ pkgs, runtime, wrapper }:
runtime.overrideAttrs (_: old: {
  pname = "exnative-wasi-regex-export";
  nativeBuildInputs = (old.nativeBuildInputs or []) ++ [ pkgs.llvmPackages.llvm ];
  preBuild = (old.preBuild or "") + ''
    llvm-nm --extern-only --defined-only --format=posix ${runtime}/lib/libpcre2-8.a |
      awk '$1 ~ /^_?pcre2_[[:alnum:]_]+$/ { print "#define", $1, "exn_runtime_" $1 }' |
      sort -u > export-symbols.h
    grep -qx '#define pcre2_compile_8 exn_runtime_pcre2_compile_8' export-symbols.h
    sed -i '1i#include "export-symbols.h"' src/pcre2.h
    cp export-symbols.h src/
  '';
  postBuild = (old.postBuild or "") + ''
    "$CC" -O2 -std=c11 -Wall -Wextra -Werror -Isrc \
      -c ${wrapper} -o export.o
    "$AR" rcs .libs/libpcre2-8.a export.o
    llvm-nm --defined-only --extern-only --format=posix .libs/libpcre2-8.a > exported
    if grep -E '^_?pcre2_[[:alnum:]_]+ ' exported; then
      echo 'runtime regex symbol escaped isolation' >&2
      exit 1
    fi
  '';
  installPhase = ''
    runHook preInstall
    install -Dm644 .libs/libpcre2-8.a "$out/lib/libexnative-regex-export.a"
    runHook postInstall
  '';
})
