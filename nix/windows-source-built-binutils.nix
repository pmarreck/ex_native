{ pkgs }:
let
  win = pkgs.pkgsCross.mingw-msvcrt-x86_64;
in
win.stdenv.mkDerivation {
  pname = "exnative-binutils-mswin-amd64-source-probe";
  version = "2.44";
  src = pkgs.fetchurl {
    url = "https://ftp.gnu.org/gnu/binutils/binutils-2.44.tar.xz";
    hash = "sha256-ziAX4FnWPmfduSQOnU7EnCiTYFA1zWDpKtUxd/Q3cjc=";
  };
  strictDeps = true;
  allowedReferences = [ ];
  dontFixup = true;
  enableParallelBuilding = true;
  nativeBuildInputs = [ pkgs.stdenv.cc pkgs.bison pkgs.flex pkgs.texinfo pkgs.llvmPackages.llvm ];
  configureFlags = [
    "--target=x86_64-w64-mingw32"
    "--prefix=/mingw64"
    "--with-sysroot=/mingw64"
    "--disable-nls"
    "--disable-plugins"
    "--disable-shared"
    "--enable-static"
    "--disable-gdb"
    "--disable-gprofng"
    "--disable-gold"
    "--disable-sim"
    "--disable-werror"
    "--without-zstd"
    "--without-debuginfod"
  ];
  LDFLAGS = "-Wl,-Bstatic -Wl,--no-insert-timestamp";
  buildFlags = [ "all-ld" "all-binutils" ];
  installPhase = ''
    runHook preInstall
    ${win.stdenv.cc.targetPrefix}strip --strip-debug ld/ld-new.exe binutils/dlltool.exe
    install -Dm755 ld/ld-new.exe "$out/bin/ld.exe"
    install -Dm755 binutils/dlltool.exe "$out/bin/dlltool.exe"
    mkdir -p "$out/share/binutils"
    strings -a "$out/bin/ld.exe" "$out/bin/dlltool.exe" > pe-strings
    if grep -F /nix/store/ pe-strings; then exit 1; fi
    cp COPYING3 COPYING3.LIB "$out/share/binutils/"
    for artifact in ld/ld-new.exe binutils/dlltool.exe; do
      llvm-readobj --file-headers --coff-imports "$artifact" > "$out/share/binutils/$(basename "$artifact").pe"
      grep -Fx '  Machine: IMAGE_FILE_MACHINE_AMD64 (0x8664)' "$out/share/binutils/$(basename "$artifact").pe"
      awk '/^  Name: / && $2 !~ /^(KERNEL32|msvcrt|ntdll)\.dll$/ { print; invalid = 1 } END { exit invalid }' \
        "$out/share/binutils/$(basename "$artifact").pe"
    done
    runHook postInstall
  '';
}
