{
  pkgs, compiler, validator, rust, vendor, coreMath, pcre2, ryu, notices, compilerNotices,
  rustflags, jitPcre2, smallSysroot, fastAllocator, tls,
}:
let
  layout = pkgs.writeText "exnative-macos-arm64-toolchain.json" (builtins.toJSON {
    version = 1;
    cargo = "rust/bin/cargo";
    rustc = "rust/bin/rustc";
    vendor = "vendor";
    core_math = "core-math";
    native = {
      triple = "aarch64-apple-darwin";
      inherit rustflags;
      pcre2 = "pcre2/lib";
      pcre2_jit = "jit-pcre2/lib";
      tls = "tls";
      small_sysroot = "small-sysroot";
      fast_allocator = "fast-allocator/lib/libmimalloc.a";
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
  cp -pR ${rust} "$sdk/rust"
  cp -pR ${tls} "$sdk/tls"
  cp -pR ${smallSysroot} "$sdk/small-sysroot"
  install -Dm644 ${fastAllocator}/lib/libmimalloc.a "$sdk/fast-allocator/lib/libmimalloc.a"
  cp -pRL ${vendor} "$sdk/vendor"
  cp -pR ${coreMath} "$sdk/core-math"
  install -Dm644 ${pcre2}/lib/libpcre2-8.a "$sdk/pcre2/lib/libpcre2-8.a"
  install -Dm644 ${jitPcre2}/lib/libpcre2-8.a "$sdk/jit-pcre2/lib/libpcre2-8.a"
  install -Dm644 ${ryu}/lib/libexnative_float_short.a "$sdk/ryu/lib/libexnative_float_short.a"
  mkdir -p "$out/share/exnative/notices"
  cp -pR ${notices} "$out/share/exnative/notices/applications"
  cp -pR ${compilerNotices} "$out/share/exnative/notices/compiler"
  install -Dm644 ${validator.src}/LICENCE.md "$out/share/exnative/notices/pcre2-${validator.version}/LICENCE.md"
  for component in frontend elixir erlang; do
    test ! -e "$sdk/$component"
  done
  test -z "$(find "$out" -iname '*.beam' -print -quit)"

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
