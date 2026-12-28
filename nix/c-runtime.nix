{ pkgs, erlang, regexJit ? false }:
{
  buildRegexPcre2 = libc: let
    wasi = libc.stdenv.hostPlatform.isWasi;
  in libc.pcre2.overrideAttrs (_: {
    version = "10.47";
    src = pkgs.fetchurl {
      url = "https://github.com/PCRE2Project/pcre2/releases/download/pcre2-10.47/pcre2-10.47.tar.bz2";
      hash = "sha256-R/6MmUYSUNQviebo/a66naBXhV0G63/AjZygP9CNe8c=";
    };
    configureFlags = [ "--enable-static" "--disable-shared"
      (if regexJit && !wasi then "--enable-jit" else "--disable-jit") ]
      ++ pkgs.lib.optionals wasi [
        "--disable-pcre2grep-callout" "--disable-pcre2grep-callout-fork"
      ];
  } // pkgs.lib.optionalAttrs wasi {
    # The standalone test utility uses process resource limits unavailable in WASI.
    outputs = [ "out" ];
    buildPhase = ''
      runHook preBuild
      make -j"$NIX_BUILD_CORES" libpcre2-8.la
      runHook postBuild
    '';
    installPhase = ''
      runHook preInstall
      install -Dm644 .libs/libpcre2-8.a "$out/lib/libpcre2-8.a"
      runHook postInstall
    '';
  });
  buildFloatShort = libc: libc.stdenv.mkDerivation {
    pname = "exnative-otp-float-short";
    inherit (erlang) src version;
    strictDeps = true;
    dontConfigure = true;
    buildPhase = ''
      runHook preBuild
      cat > float_short.c <<'EOF'
      #include <stddef.h>
      #include "ryu.h"

      size_t exnative_float_short(double value, unsigned char *output, size_t capacity) {
          if (capacity < 25) {
              return 0;
          }
          return (size_t)d2s_buffered_n(value, (char *)output);
      }
      EOF
      "$CC" -O2 -Ierts/emulator/ryu -c erts/emulator/ryu/d2s.c -o d2s.o
      "$CC" -O2 -Ierts/emulator/ryu -c float_short.c -o float_short.o
      "$AR" rcs libexnative_float_short.a float_short.o d2s.o
      runHook postBuild
    '';
    installPhase = ''
      runHook preInstall
      install -Dm644 libexnative_float_short.a "$out/lib/libexnative_float_short.a"
      runHook postInstall
    '';
    # d2s.c is Apache-2.0 OR BSL-1.0 (BSL-1.0 chosen); the to_chars.h it
    # includes is Apache-2.0 WITH LLVM-exception AND BSL-1.0.
    meta.license = with pkgs.lib.licenses; [ boost asl20 llvm-exception ];
  };
}
