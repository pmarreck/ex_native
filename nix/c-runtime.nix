{ pkgs, erlang }:
{
  buildRegexPcre2 = libc: libc.pcre2.overrideAttrs (_: {
    version = "10.47";
    src = pkgs.fetchurl {
      url = "https://github.com/PCRE2Project/pcre2/releases/download/pcre2-10.47/pcre2-10.47.tar.bz2";
      hash = "sha256-R/6MmUYSUNQviebo/a66naBXhV0G63/AjZygP9CNe8c=";
    };
    configureFlags = [ "--enable-static" "--disable-shared" "--disable-jit" ];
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
    meta.license = pkgs.lib.licenses.boost;
  };
}
