{
  pkgs, compiler, layout, rust, vendor, coreMath, pcre2, ryu,
  smallSysroot, fastAllocator, notices, compilerNotices, validator,
  platform, triple, tls, dynamicTls,
  jitPcre2, gnu ? null, dynamicPcre2 ? null, dynamicJitPcre2 ? null, dynamicRyu ? null, wasi ? null,
}:

assert (gnu == null) == (dynamicPcre2 == null);
assert (gnu == null) == (dynamicJitPcre2 == null);
assert (gnu == null) == (dynamicRyu == null);
pkgs.runCommand "exnative-sdk-${platform}" {
  allowedReferences = [ ];
} ''
  sdk="$out/lib/exnative"
  install -Dm755 ${compiler}/bin/exn "$out/bin/exn"
  install -Dm644 ${layout} "$sdk/toolchain.json"
  cp -R -- ${rust} "$sdk/rust"
  cp -R -- ${tls} "$sdk/tls"
  chmod -R u+w "$sdk/rust"
  ${pkgs.lib.optionalString (gnu != null) ''
    cp -R -- ${gnu}/. "$sdk/rust"
    cp -R -- ${dynamicTls} "$sdk/dynamic-tls"
    install -Dm644 ${dynamicPcre2}/lib/libpcre2-8.a "$sdk/dynamic-pcre2/lib/libpcre2-8.a"
    install -Dm644 ${dynamicJitPcre2}/lib/libpcre2-8.a "$sdk/dynamic-jit-pcre2/lib/libpcre2-8.a"
    install -Dm644 ${dynamicRyu}/lib/libexnative_float_short.a "$sdk/dynamic-ryu/lib/libexnative_float_short.a"
  ''}
  ${pkgs.lib.optionalString (wasi != null) ''
    cp -R -- ${wasi}/rust/. "$sdk/rust"
    cp -R -- ${wasi}/wasi "$sdk/"
  ''}
  cp -RL -- ${vendor} "$sdk/vendor"
  cp -R -- ${coreMath} "$sdk/core-math"
  install -Dm644 ${pcre2}/lib/libpcre2-8.a "$sdk/pcre2/lib/libpcre2-8.a"
  install -Dm644 ${jitPcre2}/lib/libpcre2-8.a "$sdk/jit-pcre2/lib/libpcre2-8.a"
  install -Dm644 ${ryu}/lib/libexnative_float_short.a "$sdk/ryu/lib/libexnative_float_short.a"
  install -Dm644 ${fastAllocator}/lib/libmimalloc.a "$sdk/fast-allocator/lib/libmimalloc.a"

  triple=${pkgs.lib.escapeShellArg triple}
  small="$sdk/small-sysroot/lib/rustlib/$triple"
  mkdir -p "$small/lib"
  cp -- ${smallSysroot}/lib/rustlib/$triple/lib/*.{rlib,rmeta} "$small/lib/"
  ln -s "../../../../rust/lib/rustlib/$triple/bin" "$small/bin"
  ln -s "../../../../../rust/lib/rustlib/$triple/lib/self-contained" "$small/lib/self-contained"

  mkdir -p "$out/share/exnative/notices"
  cp -R -- ${notices} "$out/share/exnative/notices/applications"
  cp -R -- ${compilerNotices} "$out/share/exnative/notices/compiler"
  install -Dm644 ${validator.src}/LICENCE.md "$out/share/exnative/notices/pcre2-${validator.version}/LICENCE.md"
  for component in frontend elixir erlang; do
    test ! -e "$sdk/$component" && test ! -L "$sdk/$component" || exit 1
  done
  test -z "$(find "$out" -name '*.beam' -print -quit)"

  while IFS= read -r -d "" symlink; do
    target=$(readlink -- "$symlink")
    case "$target" in
      /*) echo "absolute SDK symlink: $symlink -> $target" >&2; exit 1 ;;
    esac
    resolved=$(realpath -e -- "$symlink")
    case "$resolved" in
      "$out"/*) ;;
      *) echo "SDK symlink escapes the package: $symlink -> $target" >&2; exit 1 ;;
    esac
  done < <(find "$out" -type l -print0)
''
