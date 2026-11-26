{ pkgs, rust }:
let
  producer = {
    name = "x86_64-14.2.0-release-posix-seh-msvcrt-rt_v12-rev2.7z";
    url = "https://github.com/niXman/mingw-builds-binaries/releases/download/14.2.0-rt_v12-rev2/${producer.name}";
    mirrorUrl = "https://ci-mirrors.rust-lang.org/rustc/${producer.name}";
    hash = "sha256-m4850EUhwHjWp/iK5PnwUutXTzA/QTTHthQHTTTiE2M=";
    workflowCommit = "af38076dbb6181f5b07537039921720931b620df";
  };
  recipe = {
    commit = "24c3b8b43fe9d9602041fa165d5ad0038b103c89";
    archive = "mingw-builds-${recipe.commit}.tar.gz";
    url = "https://codeload.github.com/niXman/mingw-builds/tar.gz/${recipe.commit}";
    hash = "sha256-xkOy4fDurPnqJJ2O8RV/cSdsvRp76s8R3LW9+Ft+amw=";
    association = "historical-branch-and-embedded-build-flags";
  };
  sources = {
    binutils = {
      archive = "binutils-2.44.tar.xz";
      record = "x86_64-binutils-2.44-nomulti";
      script = "binutils.sh";
      version = "2.44";
      reportedUrl = "https://ftpmirror.gnu.org/gnu/binutils/binutils-2.44.tar.xz";
      url = "https://ftp.gnu.org/gnu/binutils/binutils-2.44.tar.xz";
      hash = "sha256-ziAX4FnWPmfduSQOnU7EnCiTYFA1zWDpKtUxd/Q3cjc=";
    };
    gcc = {
      archive = "gcc-14.2.0.tar.xz";
      record = "gcc-14.2.0";
      script = "gcc-14.2.0.sh";
      version = "14.2.0";
      reportedUrl = "https://ftpmirror.gnu.org/gnu/gcc/gcc-14.2.0/gcc-14.2.0.tar.xz";
      url = "https://ftp.gnu.org/gnu/gcc/gcc-14.2.0/gcc-14.2.0.tar.xz";
      hash = "sha256-p7Obxpy/niWCbFpgqyZHcAH3wI2FzsBLwOKcq+1vPMk=";
    };
    mingw-w64 = {
      archive = "mingw-w64-d06a9560188fe468c183127f6f5a1e5202bb3ca3.tar.gz";
      record = "x86_64-mingw-w64-crt-v12-nomulti";
      recordsWithoutPatches = [ "x86_64-mingw-w64-headers-v12-nomulti" "x86_64-winpthreads-v12" ];
      script = "mingw-w64-crt.sh";
      sourceRepository = "https://git.code.sf.net/p/mingw-w64/mingw-w64";
      ref = "v12.x";
      commit = "d06a9560188fe468c183127f6f5a1e5202bb3ca3";
      tree = "ec554477d34a6c9b885a1851a2efd8ceed3a7d52";
      url = "https://codeload.github.com/mingw-w64/mingw-w64/tar.gz/d06a9560188fe468c183127f6f5a1e5202bb3ca3";
      hash = "sha256-DDfvvQl5Q4dHUUS2fi4mlsl+T6s3poXM6AD78rMN+tA=";
      association = "historical-branch-and-matching-source-tree";
    };
    libiconv = {
      archive = "libiconv-1.17.tar.gz";
      record = "x86_64-libiconv-static";
      script = "libiconv.sh";
      version = "1.17";
      reportedUrl = "https://ftpmirror.gnu.org/gnu/libiconv/libiconv-1.17.tar.gz";
      url = "https://ftp.gnu.org/gnu/libiconv/libiconv-1.17.tar.gz";
      hash = "sha256-j3QhO1YjjIWlClMp934GGYdx5w3Zpzl3n0wC9l2XExM=";
    };
    zlib = {
      archive = "zlib-1.2.13.tar.gz";
      record = "x86_64-zlib-1.2.13-static";
      script = "zlib.sh";
      version = "1.2.13";
      reportedUrl = "https://github.com/madler/zlib/archive/refs/tags/v1.2.13.tar.gz";
      url = sources.zlib.reportedUrl;
      hash = "sha256-FSWVKgpWdYF5JhOpcjMz1/jMILh6gfkg+4vH4/IlFCg=";
    };
    gmp = {
      archive = "gmp-6.2.1.tar.xz";
      record = "x86_64-gmp-6.2.1-static";
      script = "gmp.sh";
      version = "6.2.1";
      reportedUrl = "https://ftpmirror.gnu.org/gmp/gmp-6.2.1.tar.xz";
      url = "https://ftp.gnu.org/gnu/gmp/gmp-6.2.1.tar.xz";
      hash = "sha256-/UgpkSzd0S+EGBw0Ucx1K+IkZD6H+sSXtp7d2txJtPI=";
    };
    mpfr = {
      archive = "mpfr-4.1.0.tar.xz";
      record = "x86_64-mpfr-4.1.0-static";
      script = "mpfr.sh";
      version = "4.1.0";
      reportedUrl = "https://ftpmirror.gnu.org/gnu/mpfr/mpfr-4.1.0.tar.xz";
      url = "https://ftp.gnu.org/gnu/mpfr/mpfr-4.1.0.tar.xz";
      hash = "sha256-DJij8XMv9spOppBVIHnanFl4ctMOluwoQU7iPJVVin8=";
    };
    mpc = {
      archive = "mpc-1.2.1.tar.gz";
      record = "x86_64-mpc-1.2.1-static";
      script = "mpc.sh";
      version = "1.2.1";
      reportedUrl = "https://ftpmirror.gnu.org/gnu/mpc/mpc-1.2.1.tar.gz";
      url = "https://ftp.gnu.org/gnu/mpc/mpc-1.2.1.tar.gz";
      hash = "sha256-F1A9LDld/PEGtiLcFCaDwRmUMdCVNnxqrLpu7DA0BFk=";
    };
    isl = {
      archive = "isl-0.25.tar.xz";
      record = "x86_64-isl-0.25-static";
      script = "isl.sh";
      version = "0.25";
      reportedUrl = "https://libisl.sourceforge.io/isl-0.25.tar.xz";
      url = sources.isl.reportedUrl;
      hash = "sha256-vnshBkfMrfkKLwsAD8oRpNQFRjdKhQ22etsy+tSyMNk=";
    };
  };
  upstream = pkgs.fetchurl {
    inherit (producer) name hash;
    urls = [ producer.mirrorUrl producer.url ];
  };
  fetch = source: pkgs.fetchurl {
    name = source.archive;
    inherit (source) url hash;
  };
  manifest = pkgs.writeText "windows-gnu-source-provenance.json" (builtins.toJSON {
    inherit producer recipe sources;
    rustCommit = "5f4effd579500175af844241eb179e756190f1e7";
    rustMingwArchiveHash = "hfpKqBk50XCJ4rQGmmyjKKuqo0ETtSTK1AAc64hcUZ4=";
  });
in
pkgs.runCommand "exnative-sdk-mswin-amd64-gnu-source-materials" {
  nativeBuildInputs = [ pkgs._7zz pkgs.jq pkgs.patch pkgs.binutils ];
  allowedReferences = [ ];
} ''
  set -euo pipefail
  bash ${../tests/m1/check-windows-gnu-origin.sh} ${rust} ${upstream} "$out/evidence"
  install -Dm644 ${manifest} "$out/provenance.json"
  install -Dm644 ${fetch recipe} "$out/recipes/${recipe.archive}"
  mkdir -p "$out/sources" producer-recipe
  ${pkgs.lib.concatStringsSep "\n" (map (source: "install -m644 ${fetch source} \"$out/sources/${source.archive}\"") (builtins.attrValues sources))}
  tar -xzf ${fetch recipe} --strip-components=1 -C producer-recipe
  rust_mingw_hash=$(jq -er '.components."rust-mingw".outputHash' ${rust}/share/exnative-rust/components.json)
  jq -e --arg hash "$rust_mingw_hash" '.rustMingwArchiveHash == $hash' "$out/provenance.json" >/dev/null
  grep -Fq -- '--enable-mingw-wildcard' producer-recipe/scripts/gcc-14.2.0.sh
  grep -Fq -- '--enable-mingw-wildcard' "$out/evidence/upstream-build-info.txt"
  strings ${rust}/lib/rustlib/x86_64-pc-windows-gnu/bin/self-contained/x86_64-w64-mingw32-gcc.exe > gcc-strings
  grep -Fq -- '--enable-mingw-wildcard' gcc-strings
  grep -Fq 'branch:$RUNTIME_BRANCH' producer-recipe/scripts/mingw-w64-download.sh
  grep -Fq 'RUNTIME_BRANCH="v12.x"' producer-recipe/build
  bash ${../tests/m1/check-windows-gnu-patches.sh} "$out" "$PWD/producer-recipe"

  groups=(binutils gcc mingw-w64 winpthreads libiconv zlib gmp isl mpfr mpc)
  inputs=( "${upstream}" )
  for group in "''${groups[@]}"; do inputs+=( "mingw64/licenses/$group/*" ); done
  7zz x -y "-o$PWD/upstream" "''${inputs[@]}" >/dev/null
  for group in "''${groups[@]}"; do
    test -n "$(find "upstream/mingw64/licenses/$group" -type f -print -quit)"
  done
  cp -R upstream/mingw64/licenses "$out/notices"
  install -Dm644 ${../docs/windows-gnu-sources.md} "$out/README.md"
  (cd "$out" && find . -type f ! -name SHA256SUMS -print0 | sort -z | xargs -0 sha256sum -- > SHA256SUMS)
  (cd "$out" && sha256sum --check --strict SHA256SUMS >/dev/null)
''
