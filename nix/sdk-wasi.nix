{ pkgs, rustSpec, pcre2, ryu }:
let
  target = "wasm32-wasip1";
  release = pkgs.rust-bin.nightly.${pkgs.lib.removePrefix "nightly-" rustSpec.channel};
  source = release._components.${target}.rust-std.src;
  archive = pkgs.fetchurl {
    inherit (source) url;
    sha256 = source.outputHash;
  };
  provenance = pkgs.writeText "rust-wasi-component.json" (builtins.toJSON {
    inherit target;
    inherit (rustSpec) channel;
    inherit (source) url outputHash;
  });
in
pkgs.runCommand "exnative-sdk-wasi" {
  allowedReferences = [ ];
  nativeBuildInputs = [ pkgs.gnutar pkgs.xz ];
} ''
  set -euo pipefail
  tar -xJf ${archive} --strip-components=1
  directory="rust-std-${target}"
  test "$(cat rust-installer-version)" = 3
  test "$(cat components)" = "$directory"
  mkdir -p "$out/rust"
  cut -d: -f2- "$directory/manifest.in" |
    tar -C "$directory" --verbatim-files-from -cf - -T - |
    tar -C "$out/rust" -xf -
  notices="$out/rust/share/exnative-rust/notices/$directory"
  mkdir -p "$notices"
  for name in LICENSE-APACHE LICENSE-MIT COPYRIGHT LICENSE-THIRD-PARTY; do
    test ! -f "$name" || install -m644 "$name" "$notices/$name"
  done
  install -m644 ${provenance} "$out/rust/share/exnative-rust/wasi-component.json"
  install -Dm644 ${pcre2}/lib/libpcre2-8.a "$out/wasi/pcre2/lib/libpcre2-8.a"
  install -Dm644 ${ryu}/lib/libexnative_float_short.a "$out/wasi/ryu/lib/libexnative_float_short.a"
''
