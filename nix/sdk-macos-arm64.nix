{
  pkgs, compiler, frontend, beam, rust, vendor, coreMath, pcre2, ryu, notices, compilerNotices,
  rustflags,
}:
let
  layout = pkgs.writeText "exnative-macos-arm64-toolchain.json" (builtins.toJSON {
    version = 1;
    frontend = "frontend";
    elixir = "elixir/bin/elixir";
    erlang_bin = "erlang/bin";
    cargo = "rust/bin/cargo";
    rustc = "rust/bin/rustc";
    vendor = "vendor";
    core_math = "core-math";
    native = {
      triple = "aarch64-apple-darwin";
      inherit rustflags;
      pcre2 = "pcre2/lib";
      ryu = "ryu/lib";
    };
  });
in
pkgs.runCommand "exnative-sdk-macos-arm64" {
  allowedReferences = [ ];
} ''
  sdk="$out/lib/exnative"
  install -Dm755 ${compiler}/bin/exn "$out/bin/exn"
  install -Dm644 ${layout} "$sdk/toolchain.json"
  cp -pR ${frontend} "$sdk/frontend"
  cp -pR ${beam}/elixir ${beam}/erlang "$sdk/"
  cp -pR ${rust} "$sdk/rust"
  cp -pRL ${vendor} "$sdk/vendor"
  cp -pR ${coreMath} "$sdk/core-math"
  install -Dm644 ${pcre2}/lib/libpcre2-8.a "$sdk/pcre2/lib/libpcre2-8.a"
  install -Dm644 ${ryu}/lib/libexnative_float_short.a "$sdk/ryu/lib/libexnative_float_short.a"
  mkdir -p "$out/share/exnative/notices"
  cp -pR ${notices} "$out/share/exnative/notices/applications"
  cp -pR ${compilerNotices} "$out/share/exnative/notices/compiler"
  cp -pR ${beam}/share "$out/share/exnative/notices/frontend"

  while IFS= read -r -d "" symlink; do
    target=$(readlink -- "$symlink")
    case "$target" in
      /*) printf 'absolute SDK symlink: %s -> %s\n' "$symlink" "$target" >&2; exit 1 ;;
    esac
    case "$(realpath -e -- "$symlink")" in
      "$out"/*) ;;
      *) printf 'SDK symlink escapes the package: %s -> %s\n' "$symlink" "$target" >&2; exit 1 ;;
    esac
  done < <(find "$out" -type l -print0)
''
