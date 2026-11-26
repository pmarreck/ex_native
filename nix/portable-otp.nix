{
  pkgs,
  elixir,
  muslPackages ? pkgs.pkgsMusl,
  erlang ? muslPackages.beamMinimal28Packages.erlang,
}:
let
  target = muslPackages.stdenv.hostPlatform;
  architecture = target.parsed.cpu.name;
  gcc = muslPackages.stdenv.cc.cc;
  openssl = muslPackages.stdenv.mkDerivation {
    pname = "exnative-portable-otp-openssl";
    inherit (muslPackages.openssl) version src;
    strictDeps = true;
    nativeBuildInputs = [ pkgs.perl ];
    postPatch = "patchShebangs --build .";
    enableParallelBuilding = true;
    configurePhase = ''
      runHook preConfigure
      ./Configure linux-${architecture} shared no-tests no-docs --prefix=/usr \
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
assert target.isLinux && target.isMusl && (target.isx86_64 || target.isAarch64);
pkgs.runCommand "exnative-portable-otp" {
  nativeBuildInputs = [ pkgs.binutils pkgs.patchelf pkgs.luajit pkgs.gnugrep ];
  inherit elixir erlang openssl;
  loaderName = "ld-musl-${architecture}.so.1";
  normalizeParserBeams = if target.system == pkgs.stdenv.hostPlatform.system then "0" else "1";
  bundleLibatomic = if target.isAarch64 then "1" else "0";
  erlcPackage = if target.system == pkgs.stdenv.hostPlatform.system then erlang else pkgs.beamMinimal28Packages.erlang;
  libc = muslPackages.stdenv.cc.libc;
  ncurses = pkgs.lib.getLib muslPackages.ncurses;
  zlib = pkgs.lib.getLib muslPackages.zlib;
  gcc = pkgs.lib.getLib gcc;
  allowedReferences = [ ];
} ''
  bash ${./stage-portable-otp.sh} ${./relocate-otp-metadata.lua} ${./relocate-otp-parser-beams.exs}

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
  tar -xOf ${muslPackages.musl.src} musl-${muslPackages.musl.version}/COPYRIGHT > "$notices/musl-COPYRIGHT"
  tar -xOf ${muslPackages.ncurses.src} ncurses-${muslPackages.ncurses.version}/COPYING > "$notices/Ncurses-COPYING"
  tar -xOf ${muslPackages.zlib.src} zlib-${muslPackages.zlib.version}/LICENSE > "$notices/zlib-LICENSE"
  tar -xOf ${openssl.src} openssl-${openssl.version}/LICENSE.txt > "$notices/OpenSSL-LICENSE"
  tar -xOf ${gcc.src} gcc-${gcc.version}/COPYING3 > "$notices/GCC-COPYING3"
  tar -xOf ${gcc.src} gcc-${gcc.version}/COPYING.RUNTIME > "$notices/GCC-COPYING.RUNTIME"
  cat > "$notices/SOURCE-VERSIONS" <<'VERSIONS'
Elixir ${elixir.version} https://github.com/elixir-lang/elixir/releases/tag/v${elixir.version}
Erlang/OTP ${erlang.version} https://github.com/erlang/otp/releases/tag/OTP-${erlang.version}
musl ${muslPackages.musl.version} https://www.musl-libc.org/releases/musl-${muslPackages.musl.version}.tar.gz
Ncurses ${muslPackages.ncurses.version} https://ftp.gnu.org/gnu/ncurses/ncurses-${muslPackages.ncurses.version}.tar.gz
zlib ${muslPackages.zlib.version} https://zlib.net/fossils/zlib-${muslPackages.zlib.version}.tar.gz
OpenSSL ${openssl.version} https://github.com/openssl/openssl/releases/tag/openssl-${openssl.version}
GCC runtime libraries ${gcc.version} https://gcc.gnu.org/releases.html
VERSIONS
  (cd "$notices" && sha256sum -- * > SHA256SUMS)
''
