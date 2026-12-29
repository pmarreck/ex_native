{ pkgs, rust, sdk, target, rustflags }:
let
  root = "${sdk}/lib/exnative";
  links = import ./tls-links.nix { triple = target; provider = "${root}/tls"; };
in
# Exercise the actual archive, bindings and vendor tree from the release SDK.
# The test binary runs on the target, including in the offline Linux VM.
pkgs.runCommandCC "exnative-tls-loopback-${target}" {
  nativeBuildInputs = [ rust ];
  allowedReferences = [ ];
} ''
  export CARGO_HOME="$TMPDIR/cargo" CARGO_TARGET_DIR="$TMPDIR/target"
  mkdir -p "$CARGO_HOME"
  cat > "$CARGO_HOME/config.toml" <<'EOF'
  [source.crates-io]
  replace-with = "vendored"
  [source.vendored]
  directory = "${root}/vendor"
  ${links}
  EOF
  cd ${../crates/exnative-tls}
  export CARGO_BUILD_JOBS="$NIX_BUILD_CORES"
  export CARGO_PROFILE_RELEASE_STRIP=true
  export RUSTFLAGS="--remap-path-prefix=${root}=/sdk --remap-path-prefix=$PWD=/tls ${builtins.concatStringsSep " " rustflags}"
  cargo build --frozen --target ${target} --release --example loopback
  install -m755 "$CARGO_TARGET_DIR/${target}/release/examples/loopback" "$out"
''
