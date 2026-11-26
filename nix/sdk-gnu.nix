{ pkgs, rustSpec }:
let
  target = "x86_64-unknown-linux-gnu";
  release = pkgs.rust-bin.nightly.${pkgs.lib.removePrefix "nightly-" rustSpec.channel};
  source = release.rust-std.src;
  rustStd = pkgs.fetchurl {
    inherit (source) url;
    sha256 = source.outputHash;
  };
  sources = import ./sdk-gnu-sources.nix { inherit pkgs; };
  inherit (sources) glibcVersion gccVersion;
  deb = pool: name: version: sha256: pkgs.fetchurl {
    url = "https://deb.debian.org/debian/pool/main/${pool}/${name}_${version}_amd64.deb";
    inherit sha256;
  };
  libc = deb "g/glibc" "libc6" glibcVersion
    "ba4f88f73dbc3ae9055f3c20f4523bfdbaf1ad13ff95e258924f77d20b4fbedf";
  libcDev = deb "g/glibc" "libc6-dev" glibcVersion
    "0218fc2befcd784c1b0c6292c0a137ce89fad054efaa579ad083bee0f2c01aae";
  libgcc = deb "g/gcc-12" "libgcc-s1" gccVersion
    "3016e62cb4b7cd8038822870601f5ed131befe942774d0f745622cc77d8a88f7";
  libgccDev = deb "g/gcc-12" "libgcc-12-dev" gccVersion
    "d720259380a84f2ffc6fe516eff5cbe9c8a005138e8d6a5748747ba4b3404a82";
  gccBase = deb "g/gcc-12" "gcc-12-base" gccVersion
    "1896a2aacf4ad681ff5eacc24a5b0ca4d5d9c9b9c9e4b6de5197bc1e116ea619";
  provenance = pkgs.writeText "gnu-target-components.json" (builtins.toJSON {
    channel = rustSpec.channel;
    inherit target;
    rust-std = {
      inherit (source) url outputHash;
    };
    link-abi = {
      versions = { glibc = glibcVersion; gcc = gccVersion; };
      inputPackages = map (package: {
        url = builtins.head package.urls;
        sha256 = package.outputHash;
      }) [ libc libcDev libgcc libgccDev gccBase ];
      glibcSource = "https://deb.debian.org/debian/pool/main/g/glibc/glibc_${glibcVersion}.dsc";
      gccSource = "https://deb.debian.org/debian/pool/main/g/gcc-12/gcc-12_${gccVersion}.dsc";
    };
  });
in
assert pkgs.lib.hasPrefix "nightly-" rustSpec.channel;
assert release.rust-std.platform == target;
pkgs.runCommand "exnative-sdk-gnu-linux-amd64" {
  allowedReferences = [ ];
  passthru = {
    inherit (sources) correspondingSources;
    runtimeRoot = pkgs.runCommand "exnative-sdk-gnu-debian-runtime" {
      allowedReferences = [ ];
      nativeBuildInputs = [ pkgs.dpkg ];
    } ''
      dpkg-deb -x ${libc} "$out"
      dpkg-deb -x ${libgcc} "$out"
    '';
  };
  nativeBuildInputs = [ pkgs.dpkg pkgs.gnutar pkgs.xz ];
} ''
  set -euo pipefail
  abi="$out/lib/rustlib/${target}/link-abi"
  notices="$out/share/exnative-rust/notices"
  mkdir -p "$abi" "$out/bin" "$notices"/{rust-std-gnu,glibc-debian,libgcc-debian}
  install -m644 ${provenance} "$out/share/exnative-rust/gnu-target-components.json"
  install -m755 ${./sdk-gnu-linker.sh} "$out/bin/exn-gnu-linker"

  mkdir std
  tar -xJf ${rustStd} --strip-components=1 -C std
  test "$(cat std/rust-installer-version)" = 3
  while IFS= read -r component; do
    directory="std/$component"
    cut -d: -f2- "$directory/manifest.in" |
      tar -C "$directory" --verbatim-files-from -cf - -T - |
      tar -C "$out" -xf -
  done < std/components
  for notice in LICENSE-APACHE LICENSE-MIT COPYRIGHT LICENSE-THIRD-PARTY; do
    test ! -f "std/$notice" || install -m644 "std/$notice" "$notices/rust-std-gnu/$notice"
  done

  for package in ${libc} ${libcDev} ${libgcc} ${libgccDev} ${gccBase}; do
    dpkg-deb -x "$package" debian
  done
  install -m644 debian/lib/x86_64-linux-gnu/{libc.so.6,libm.so.6,libmvec.so.1,ld-linux-x86-64.so.2,libgcc_s.so.1} "$abi"
  install -m644 debian/usr/lib/x86_64-linux-gnu/{Scrt1.o,crti.o,crtn.o,libc_nonshared.a,libdl.a,libpthread.a,librt.a,libutil.a} "$abi"
  install -m644 debian/usr/lib/gcc/x86_64-linux-gnu/12/{crtbeginS.o,crtendS.o} "$abi"
  ln -s libgcc_s.so.1 "$abi/libgcc_s.so"
  # Debian's original scripts refer to paths in a full multiarch sysroot.
  # Resolve these files beside each other inside the SDK at its installed path.
  cat > "$abi/libc.so" <<'SCRIPT'
OUTPUT_FORMAT(elf64-x86-64)
GROUP ( libc.so.6 libc_nonshared.a AS_NEEDED ( ld-linux-x86-64.so.2 ) )
SCRIPT
  cat > "$abi/libm.so" <<'SCRIPT'
OUTPUT_FORMAT(elf64-x86-64)
GROUP ( libm.so.6 AS_NEEDED ( libmvec.so.1 ) )
SCRIPT
  install -m644 debian/usr/share/doc/libc6/copyright "$notices/glibc-debian/COPYRIGHT"
  install -m644 debian/usr/share/doc/gcc-12-base/copyright "$notices/libgcc-debian/COPYRIGHT"
  tar -xOJf ${sources.glibc."glibc_2.36.orig.tar.xz"} glibc-2.36/COPYING.LIB > "$notices/glibc-debian/COPYING.LIB"
  tar -xOJf ${sources.glibc."glibc_2.36.orig.tar.xz"} glibc-2.36/COPYING > "$notices/glibc-debian/COPYING"
  tar -xzf ${sources.gcc."gcc-12_12.2.0.orig.tar.gz"} gcc-12-12.2.0/gcc-12.2.0-dfsg.tar.xz
  tar -xJf gcc-12-12.2.0/gcc-12.2.0-dfsg.tar.xz gcc-12.2.0/COPYING3 gcc-12.2.0/COPYING.RUNTIME
  install -m644 gcc-12.2.0/{COPYING3,COPYING.RUNTIME} "$notices/libgcc-debian"

  if LC_ALL=C grep -rlaF -- /nix/store/ "$out"; then
    echo "Store path embedded in GNU SDK files" >&2
    exit 1
  fi
''
