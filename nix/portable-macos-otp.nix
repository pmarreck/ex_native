{ pkgs, elixir, erlang }:
let
  openssl = pkgs.stdenv.mkDerivation {
    pname = "exnative-portable-macos-openssl";
    inherit (pkgs.openssl) version src;
    nativeBuildInputs = [ pkgs.perl ];
    strictDeps = true;
    enableParallelBuilding = true;
    postPatch = "patchShebangs --build .";
    configurePhase = ''
      runHook preConfigure
      ./Configure darwin64-arm64-cc shared no-tests no-docs --prefix=/usr \
        --openssldir=/etc/ssl --libdir=lib
      runHook postConfigure
    '';
    installPhase = ''
      runHook preInstall
      make DESTDIR="$PWD/staged" install_sw
      mkdir -p "$out"
      cp -R staged/usr/lib "$out/lib"
      runHook postInstall
    '';
  };
in
assert pkgs.stdenv.hostPlatform.isAarch64 && pkgs.stdenv.hostPlatform.isDarwin;
pkgs.runCommand "exnative-portable-macos-otp" {
  nativeBuildInputs = [ pkgs.cctools pkgs.file ];
  inherit elixir erlang openssl;
  sourceOpenssl = pkgs.lib.getLib pkgs.openssl;
  libutil = pkgs.lib.getLib pkgs.darwin.libutil;
  ncurses = pkgs.lib.getLib pkgs.ncurses;
  zlib = pkgs.lib.getLib pkgs.zlib;
  allowedReferences = [ ];
} ''
  bash ${./stage-portable-macos-otp.sh}

  notices="$out/share/licenses/exnative-sdk-otp"
  mkdir -p "$notices"
  install -m644 ${elixir.src}/LICENSE "$notices/Elixir-LICENSE"
  install -m644 ${erlang.src}/LICENSE.txt "$notices/OTP-LICENSE"
  install -m644 ${erlang.src}/erts/emulator/asmjit/LICENSE.md "$notices/OTP-AsmJit-LICENSE"
  install -m644 ${erlang.src}/erts/emulator/ryu/LICENSE-Apache2 "$notices/OTP-Ryu-LICENSE-Apache2"
  install -m644 ${erlang.src}/erts/emulator/ryu/LICENSE-Boost "$notices/OTP-Ryu-LICENSE-Boost"
  install -m644 ${erlang.src}/erts/emulator/zstd/LICENSE "$notices/OTP-Zstandard-LICENSE"
  install -m644 ${erlang.src}/erts/emulator/zstd/COPYING "$notices/OTP-Zstandard-COPYING"
  install -m644 ${erlang.src}/erts/emulator/openssl/LICENSE.txt "$notices/OTP-OpenSSL-LICENSE"
  install -m644 ${erlang.src}/lib/eldap/LICENSE "$notices/OTP-eldap-LICENSE"
  tar -xOf ${pkgs.ncurses.src} ncurses-${pkgs.ncurses.version}/COPYING > "$notices/Ncurses-COPYING"
  tar -xOf ${pkgs.zlib.src} zlib-${pkgs.zlib.version}/LICENSE > "$notices/zlib-LICENSE"
  tar -xOf ${openssl.src} openssl-${openssl.version}/LICENSE.txt > "$notices/OpenSSL-LICENSE"
  cp -pR ${pkgs.darwin.libutil.src} "$notices/Apple-open-source-libutil"
  cat > "$notices/SOURCE-VERSIONS" <<'VERSIONS'
Elixir ${elixir.version} https://github.com/elixir-lang/elixir/releases/tag/v${elixir.version}
Erlang/OTP ${erlang.version} https://github.com/erlang/otp/releases/tag/OTP-${erlang.version}
Ncurses ${pkgs.ncurses.version} https://ftp.gnu.org/gnu/ncurses/ncurses-${pkgs.ncurses.version}.tar.gz
zlib ${pkgs.zlib.version} https://zlib.net/fossils/zlib-${pkgs.zlib.version}.tar.gz
OpenSSL ${openssl.version} https://github.com/openssl/openssl/releases/tag/openssl-${openssl.version}
Apple open-source libutil ${pkgs.darwin.libutil.version} ${pkgs.darwin.libutil.src.url}
VERSIONS
  (cd "$notices" && find . -type f ! -name SHA256SUMS -print0 | sort -z | xargs -0 sha256sum -- > SHA256SUMS)
''
