# Sourced in a single independentTest sandbox. Each generated application
# has the same package and binary names. Share dependency artifacts, but
# require a new application from this manifest before saving its binary.
# Pin the cache to this sandbox before fixture scripts change directory.
# The fixtures run serially. The manifest and private copies remain local.
export EXN_INDEPENDENT_ARTIFACTS="$PWD/cargo-target"
build_independent_program() {
  local package=$1 artifacts="$EXN_INDEPENDENT_ARTIFACTS"
  local binary="$artifacts/debug/exnative-application"
  # Each fixture requires a fresh application. Keep Cargo's shared
  # dependencies, but skip rustc's per-application incremental cache.
  # Treat trait solver overflow as a build failure on the pinned toolchain.
  # Preserve native library paths and keep the flag local to this build.
  RUSTFLAGS="${RUSTFLAGS:+$RUSTFLAGS }-Drecursion-depth-exceeding-limit" \
  CARGO_INCREMENTAL=0 cargo build --offline --frozen --manifest-path "$package/Cargo.toml" \
    --target-dir "$artifacts" --message-format=json-render-diagnostics >"$package/build.jsonl"
  jq -se --arg manifest "$PWD/$package/Cargo.toml" --arg binary "$binary" '
    [.[] | select(.reason == "compiler-artifact" and .target.name == "exnative-application")] |
    length == 1 and .[0].fresh == false and .[0].manifest_path == $manifest and .[0].executable == $binary
  ' "$package/build.jsonl" >/dev/null
  mkdir -p "$package/target/debug"
  cp "$binary" "$package/target/debug/exnative-application"
}
export -f build_independent_program
