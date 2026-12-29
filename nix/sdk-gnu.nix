{ pkgs, rustSpec, arch ? "amd64" }:
assert builtins.elem arch [ "amd64" "arm64" ];
let
  arm = arch == "arm64";
  machine = if arm then "aarch64" else "x86_64";
  target = "${machine}-unknown-linux-gnu";
  multiarch = "${machine}-linux-gnu";
  loader = if arm then "ld-linux-aarch64.so.1" else "ld-linux-x86-64.so.2";
  format = if arm then "elf64-littleaarch64" else "elf64-x86-64";
  release = pkgs.rust-bin.nightly.${pkgs.lib.removePrefix "nightly-" rustSpec.channel};
  source = release._components.${target}.rust-std.src;
  rustStd = pkgs.fetchurl {
    inherit (source) url;
    sha256 = source.outputHash;
  };
  sources = import ./sdk-gnu-sources.nix { inherit pkgs; };
  inherit (sources) glibcVersion gccVersion;
  deb = pool: name: version: amd64: arm64: pkgs.fetchurl {
    url = "https://deb.debian.org/debian/pool/main/${pool}/${name}_${version}_${arch}.deb";
    sha256 = if arm then arm64 else amd64;
  };
  libc = deb "g/glibc" "libc6" glibcVersion
    "ba4f88f73dbc3ae9055f3c20f4523bfdbaf1ad13ff95e258924f77d20b4fbedf"
    "01f4330719fd4f65580e16ea5a0527f372fca750e8f588d26deaf09f2d3b1cf4";
  libcDev = deb "g/glibc" "libc6-dev" glibcVersion
    "0218fc2befcd784c1b0c6292c0a137ce89fad054efaa579ad083bee0f2c01aae"
    "8bc395bf2ee9939f1a6ae395f974cffdcf541d98f99adfe89ce7e4bef36d159e";
  libgcc = deb "g/gcc-12" "libgcc-s1" gccVersion
    "3016e62cb4b7cd8038822870601f5ed131befe942774d0f745622cc77d8a88f7"
    "576926b283613db80168ddf76380a3bd877602778cf0d226caa7bfbfa71eacf3";
  libgccDev = deb "g/gcc-12" "libgcc-12-dev" gccVersion
    "d720259380a84f2ffc6fe516eff5cbe9c8a005138e8d6a5748747ba4b3404a82"
    "c83d28b7c3397c25f15ae17783fce78716a3d7cd415940940cc2af8dc4db8d6d";
  gccBase = deb "g/gcc-12" "gcc-12-base" gccVersion
    "1896a2aacf4ad681ff5eacc24a5b0ca4d5d9c9b9c9e4b6de5197bc1e116ea619"
    "674cf6cba6d432bd200c45fe866c1652c7a53523cc2e7a613e05bc4abf7b5440";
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
assert release._components.${target}.rust-std.platform == target;
pkgs.runCommand "exnative-sdk-gnu-linux-${arch}" {
  allowedReferences = [ ];
  passthru = {
    inherit (sources) correspondingSources;
    # Compile native archives against the same glibc that will link them.
    headers = pkgs.runCommand "exnative-sdk-gnu-headers-${arch}" {
      nativeBuildInputs = [ pkgs.dpkg ];
    } ''
      dpkg-deb -x ${libcDev} unpacked
      mv unpacked/usr/include "$out"
      test -f "$out/${multiarch}/bits/libc-header-start.h"
    '';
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
  substitute ${./sdk-gnu-linker.sh} "$out/bin/exn-gnu-linker" \
    --replace-fail '@machine@' '${machine}' \
    --replace-fail '@emulation@' '${if arm then "aarch64linux" else "elf_x86_64"}' \
    --replace-fail '@interpreter@' '${if arm then "/lib" else "/lib64"}/${loader}'
  chmod +x "$out/bin/exn-gnu-linker"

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
  install -m644 debian/lib/${multiarch}/{libc.so.6,libm.so.6,${loader},libgcc_s.so.1} "$abi"
  install -m644 debian/usr/lib/${multiarch}/{Scrt1.o,crti.o,crtn.o,libc_nonshared.a,libdl.a,libpthread.a,librt.a,libutil.a} "$abi"
  install -m644 debian/usr/lib/gcc/${multiarch}/12/{crtbeginS.o,crtendS.o} "$abi"
  ln -s libgcc_s.so.1 "$abi/libgcc_s.so"
  # Debian's original scripts refer to paths in a full multiarch sysroot.
  # Resolve these files beside each other inside the SDK at its installed path.
  cat > "$abi/libc.so" <<'SCRIPT'
OUTPUT_FORMAT(${format})
GROUP ( libc.so.6 libc_nonshared.a AS_NEEDED ( ${loader} ) )
SCRIPT
  ${if arm then ''
  ln -s libm.so.6 "$abi/libm.so"
  '' else ''
  install -m644 debian/lib/${multiarch}/libmvec.so.1 "$abi"
  cat > "$abi/libm.so" <<'SCRIPT'
OUTPUT_FORMAT(elf64-x86-64)
GROUP ( libm.so.6 AS_NEEDED ( libmvec.so.1 ) )
SCRIPT
  ''}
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
