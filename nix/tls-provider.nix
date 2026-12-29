{ pkgs, rust, vendor, target, cc, gnu }:
let
  cpu = builtins.replaceStrings [ "-" ] [ "_" ] target;
  prefix = cc.targetPrefix;
  multiarch = builtins.replaceStrings [ "-unknown" ] [ "" ] target;
in
pkgs.runCommandCC "exnative-tls-provider-${target}" {
  nativeBuildInputs = [ rust pkgs.cmake pkgs.perl pkgs.jq ]
    ++ pkgs.lib.optional (gnu != null) pkgs.binutils;
  allowedReferences = [ ];
  "CC_${cpu}" = "${cc}/bin/${prefix}cc";
  "AR_${cpu}" = "${cc.bintools}/bin/${prefix}ar";
} ''
  export CARGO_HOME="$TMPDIR/cargo" CARGO_TARGET_DIR="$TMPDIR/target"
  mkdir -p "$CARGO_HOME"
  cat > "$CARGO_HOME/config.toml" <<'EOF'
  [source.crates-io]
  replace-with = "vendored"
  [source.vendored]
  directory = "${vendor}"
  EOF
  cd ${../crates/exnative-tls}
  export CARGO_BUILD_JOBS="$NIX_BUILD_CORES"
  export CFLAGS_${cpu}="-g0 -ffile-prefix-map=$TMPDIR=/build -ffile-prefix-map=${vendor}=/vendor"
  ${pkgs.lib.optionalString (gnu != null) ''
    CFLAGS_${cpu}+=" -I${gnu.headers}/${multiarch} -I${gnu.headers} -ffile-prefix-map=${gnu.headers}=/include"
  ''}
  cargo build --frozen --release --target ${target} -p aws-lc-sys \
    --message-format=json-render-diagnostics > "$TMPDIR/result.jsonl"
  jq -es '
    [.[] | select(.reason == "build-script-executed" and (.package_id | contains("aws-lc-sys@")))]
    | if length == 1 then .[0] else error("missing or ambiguous AWS-LC build output") end
  ' "$TMPDIR/result.jsonl" > "$TMPDIR/provider.json"
  directory=$(jq -er .out_dir "$TMPDIR/provider.json")
  # Cargo's links override skips the native build script in the SDK.
  # Fail here on changes to that contract, before shipping a broken SDK.
  jq -e '
    (.cfgs | sort) == ["aws_lc_has_native_private_seed", "universal"] and
    .linked_libs == ["static=aws_lc_0_48_0_crypto"] and .env == []
  ' "$TMPDIR/provider.json"
  mkdir -p "$out/lib"
  install -m644 "$directory/libaws_lc_0_48_0_crypto.a" "$out/lib/"
  cp -R "$directory/include" "$out/"
  test -s "$out/include/openssl/crypto.h"
  ${pkgs.lib.optionalString (gnu != null) ''
    # Check every object, including those a startup-only test never extracts.
    # Only default symbol versions are available to an unversioned reference.
    export LC_ALL=C
    runtime=${gnu}/lib/rustlib/${target}
    archive="$out/lib/libaws_lc_0_48_0_crypto.a"
    nm -u "$archive" | awk '$1=="U" && $2!="_GLOBAL_OFFSET_TABLE_" { print $2 }' |
      sort -u > "$TMPDIR/needed"
    {
      nm -g --defined-only "$archive" "$runtime"/lib/libcompiler_builtins-*.rlib
      nm -D -g --defined-only "$runtime"/link-abi/{libc.so.6,libm.so.6,libgcc_s.so.1}
    } | awk 'NF==3 { sub(/@@.*/, "", $3); print $3 }' | sort -u > "$TMPDIR/defined"
    test -s "$TMPDIR/needed"
    comm -23 "$TMPDIR/needed" "$TMPDIR/defined" > "$TMPDIR/unresolved"
    if test -s "$TMPDIR/unresolved"; then
      echo "Unsupported AWS-LC references on ${target}" >&2
      cat "$TMPDIR/unresolved" >&2
      exit 1
    fi
  ''}
''
