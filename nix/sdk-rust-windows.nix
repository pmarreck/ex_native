{ pkgs, rustSpec, arch ? "amd64" }:
let
  platforms = {
    amd64 = {
      target = "x86_64-pc-windows-gnu";
      mingw = pkgs.pkgsCross.mingw-msvcrt-x86_64;
    };
    arm64 = {
      target = "aarch64-pc-windows-gnullvm";
      mingw = pkgs.pkgsCross.mingw-ucrt-aarch64;
    };
  };
  inherit (platforms.${arch}) target mingw;
  gnuBinutils = arch == "amd64";
  release = mingw.rust-bin.nightly.${pkgs.lib.removePrefix "nightly-" rustSpec.channel};
  names = [ "cargo" "rustc" "rust-std" "rust-mingw" ];
  archives = pkgs.lib.genAttrs names (name: let source = release.${name}.src; in pkgs.fetchurl {
    inherit (source) url;
    sha256 = source.outputHash;
  });
  producerName = "x86_64-14.2.0-release-posix-seh-msvcrt-rt_v12-rev2.7z";
  assembler = {
    url = "https://ci-mirrors.rust-lang.org/rustc/${producerName}";
    hash = "sha256-m4850EUhwHjWp/iK5PnwUutXTzA/QTTHthQHTTTiE2M=";
    member = "mingw64/bin/as.exe";
  };
  producerArchive = pkgs.fetchurl {
    inherit (assembler) url hash;
  };
  provenance = pkgs.writeText "windows-rust-components.json" (builtins.toJSON ({
    inherit (rustSpec) channel;
    host = target;
    inherit target;
    components = pkgs.lib.genAttrs names (name: {
      inherit (release.${name}.src) url outputHash;
    });
  } // pkgs.lib.optionalAttrs gnuBinutils { inherit assembler; }));
in
assert pkgs.lib.hasPrefix "nightly-" rustSpec.channel;
assert builtins.all (name: release.${name}.platform == target) names;
pkgs.runCommand "exnative-sdk-rust-mswin-${arch}" {
  sources = map (name: archives.${name}) names;
  allowedReferences = [ ];
  nativeBuildInputs = [ pkgs.gnutar pkgs.xz ] ++ pkgs.lib.optional gnuBinutils pkgs._7zz;
} ''
  set -euo pipefail
  mkdir -p "$out/share/exnative-rust"
  install -m644 ${provenance} "$out/share/exnative-rust/components.json"
  target_bin=lib/rustlib/${target}/bin
  excluded=(
    --exclude=bin/rust-gdb
    --exclude=bin/rust-gdbgui
    --exclude=bin/rust-lldb
    --exclude=bin/rustdoc.exe
    "--exclude=$target_bin/rust-objcopy.exe"
    "--exclude=$target_bin/wasm-component-ld.exe"
  )
  ${pkgs.lib.optionalString gnuBinutils ''
    excluded+=("--exclude=$target_bin/gcc-ld" "--exclude=$target_bin/rust-lld.exe")
  ''}
  for archive in $sources; do
    staging=$(mktemp -d)
    tar -xJf "$archive" --strip-components=1 -C "$staging"
    test "$(cat "$staging/rust-installer-version")" = 3
    while IFS= read -r component; do
      directory="$staging/$component"
      cut -d: -f2- "$directory/manifest.in" |
        tar -C "$directory" "''${excluded[@]}" --verbatim-files-from -cf - -T - |
        tar -C "$out" -xf -
      notices="$out/share/exnative-rust/notices/$component"
      mkdir -p "$notices"
      for name in LICENSE-APACHE LICENSE-MIT COPYRIGHT LICENSE-THIRD-PARTY; do
        test ! -f "$staging/$name" || install -m644 "$staging/$name" "$notices/$name"
      done
    done < "$staging/components"
  done
  test -f "$out/bin/rustc.exe"
  test -f "$out/bin/cargo.exe"
  test -f "$out/lib/rustlib/${target}/lib/self-contained/libkernel32.a"
  ${if gnuBinutils then ''
    # GNU dlltool finds the assembler next to itself when generating import libraries.
    7zz x -y "-o$PWD/mingw" ${producerArchive} ${assembler.member} >/dev/null
    install -Dm755 "mingw/${assembler.member}" "$out/$target_bin/self-contained/as.exe"
    test -f "$out/$target_bin/self-contained/ld.exe"
    test -f "$out/$target_bin/self-contained/dlltool.exe"
    test ! -e "$out/$target_bin/rust-lld.exe"
  '' else ''
    test -f "$out/$target_bin/rust-lld.exe"
    test -f "$out/lib/rustlib/${target}/lib/self-contained/libunwind.a"
  ''}
  if grep -arlF '/nix/store/' "$out"; then
    printf '%s\n' 'The Windows Rust payload contains a Nix store path.' >&2
    exit 1
  fi
  true
''
