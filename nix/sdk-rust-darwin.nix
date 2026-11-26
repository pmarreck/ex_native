{ pkgs, rustSpec }:
let
  target = "aarch64-apple-darwin";
  release = pkgs.rust-bin.nightly.${pkgs.lib.removePrefix "nightly-" rustSpec.channel};
  names = [ "cargo" "rustc" "rust-std" ];
  archives = pkgs.lib.genAttrs names (name: let source = release.${name}.src; in pkgs.fetchurl {
    inherit (source) url;
    sha256 = source.outputHash;
  });
  provenance = pkgs.writeText "rust-components.json" (builtins.toJSON {
    inherit (rustSpec) channel;
    host = target;
    inherit target;
    components = pkgs.lib.genAttrs names (name: {
      inherit (release.${name}.src) url outputHash;
    });
  });
in
assert pkgs.stdenv.hostPlatform.isAarch64 && pkgs.stdenv.hostPlatform.isDarwin;
assert pkgs.lib.hasPrefix "nightly-" rustSpec.channel;
assert builtins.all (name: release.${name}.platform == target) names;
pkgs.runCommand "exnative-sdk-rust-macos-arm64" {
  sources = map (name: archives.${name}) names;
  allowedReferences = [ ];
  nativeBuildInputs = [ pkgs.gnutar pkgs.xz pkgs.cctools ];
} ''
  set -euo pipefail
  mkdir -p "$out/share/exnative-rust"
  install -m644 ${provenance} "$out/share/exnative-rust/components.json"
  for archive in $sources; do
    staging=$(mktemp -d)
    tar -xJf "$archive" --strip-components=1 -C "$staging"
    test "$(cat "$staging/rust-installer-version")" = 3
    while IFS= read -r component; do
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

  for tool in cargo rustc rustdoc; do
    test -x "$out/bin/$tool"
    /usr/bin/codesign --verify --strict "$out/bin/$tool"
    otool -L "$out/bin/$tool"
  done
  if grep -arlF '/nix/store/' "$out"; then
    printf '%s\n' 'Rust payload still contains Nix store paths.' >&2
    exit 1
  fi
  true
''
