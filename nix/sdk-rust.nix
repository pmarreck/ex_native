{ pkgs, rustSpec, hostPackages ? pkgs.pkgsMusl }:
let
  host = hostPackages.stdenv.hostPlatform;
  target = host.config;
  platform = if host.isAarch64 then "linux-arm64" else "linux-amd64";
  release = hostPackages.rust-bin.nightly.${pkgs.lib.removePrefix "nightly-" rustSpec.channel};
  names = [ "cargo" "rustc" "rust-std" ];
  archives = pkgs.lib.genAttrs names (name: let source = release.${name}.src; in pkgs.fetchurl {
    inherit (source) url;
    sha256 = source.outputHash;
  });
  sources = map (name: archives.${name}) names;
  musl = hostPackages.musl;
  gcc = hostPackages.gccForLibs;
  libgcc = gcc.libgcc;
  provenance = pkgs.writeText "rust-components.json" (builtins.toJSON {
    channel = rustSpec.channel;
    host = target;
    inherit target;
    components = pkgs.lib.genAttrs names (name: {
      inherit (release.${name}.src) url outputHash;
    });
    runtime = {
      musl = {
        inherit (musl) version;
        inherit (musl.src) url outputHash;
        license = "MIT";
      };
      libgcc = {
        inherit (gcc) version;
        inherit (gcc.src) url outputHash;
        license = "GPL-3.0-or-later WITH GCC-exception-3.1";
      };
    };
  });
in
assert pkgs.lib.hasPrefix "nightly-" rustSpec.channel;
assert host.isLinux && host.isMusl && (host.isAarch64 || host.isx86_64);
assert builtins.all (name: release.${name}.platform == target) names;
pkgs.runCommand "exnative-sdk-rust-${platform}" {
  inherit sources;
  allowedReferences = [ ];
  nativeBuildInputs = [ pkgs.gnutar pkgs.xz pkgs.patchelf ];
} ''
  set -euo pipefail
  mkdir -p "$out/share/exnative-rust"
  install -m644 ${provenance} "$out/share/exnative-rust/components.json"
  for archive in $sources; do
    staging=$(mktemp -d)
    tar -xJf "$archive" --strip-components=1 -C "$staging"
    test "$(cat "$staging/rust-installer-version")" = 3
    while IFS= read -r component; do
      # Upstream Rust distribution manifests list relative file and directory payloads.
      directory="$staging/$component"
      cut -d: -f2- "$directory/manifest.in" |
        tar -C "$directory" --verbatim-files-from -cf - -T - |
        tar -C "$out" -xf -
      notices="$out/share/exnative-rust/notices/$component"
      mkdir -p "$notices"
      for name in LICENSE-APACHE LICENSE-MIT COPYRIGHT LICENSE-THIRD-PARTY; do
        test ! -f "$staging/$name" || install -m644 "$staging/$name" "$notices/$name"
      done
    done < "$staging/components"
  done
  install -m755 ${musl}/lib/libc.so "$out/lib/libc.so"
  install -m644 ${libgcc}/lib/libgcc_s.so.1 "$out/lib/libgcc_s.so.1"
  ln -s libgcc_s.so.1 "$out/lib/libgcc_s.so"
  mkdir -p "$out/share/exnative-rust/notices"/{musl,libgcc}
  tar -xOz -f ${musl.src} "musl-${musl.version}/COPYRIGHT" > "$out/share/exnative-rust/notices/musl/COPYRIGHT"
  for notice in COPYING3 COPYING.RUNTIME; do
    tar -xOJ -f ${gcc.src} "gcc-${gcc.version}/$notice" > "$out/share/exnative-rust/notices/libgcc/$notice"
  done
  # Replacing the long original string clears its store path bytes, whereas
  # removing the RUNPATH tag alone leaves the original string in .dynstr.
  patchelf --set-rpath '$ORIGIN' "$out/lib/libc.so"
  patchelf --remove-rpath "$out/lib/libc.so"
  patchelf --remove-rpath "$out/lib/libgcc_s.so.1"
  wrap() {
    mv -- "$out/$1" "$out/$1.upstream"
    install -m755 ${./sdk-rust-tool.sh} "$out/$1"
  }
  for tool in cargo rustc rustdoc; do wrap "bin/$tool"; done
  for tool in rust-lld rust-objcopy wasm-component-ld gcc-ld/ld.lld gcc-ld/wasm-ld gcc-ld/lld-link gcc-ld/ld64.lld; do
    wrap "lib/rustlib/${target}/bin/$tool"
  done
  if LC_ALL=C grep -aFl -- /nix/store/ "$out/lib/libc.so" "$out/lib/libgcc_s.so.1"; then
    echo "Store path embedded in SDK runtime" >&2
    exit 1
  fi

  test -x "$out/bin/cargo"
  test -x "$out/bin/rustc"
  test -x "$out/lib/rustlib/${target}/bin/rust-lld"
  test -d "$out/lib/rustlib/${target}/lib/self-contained"
''
