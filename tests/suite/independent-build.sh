#!/usr/bin/env bash
# Exercise the actual sandbox build helper with a controlled Cargo stream.
set -euo pipefail
export sandbox_root=$PWD
source "$1"
mkdir cargo-fixture
cd cargo-fixture

cargo() {
  # A broken test setup must not look like a rejected artifact.
  test "${CARGO_INCREMENTAL-}" = 0 || return 67
  test "$RUSTFLAGS" = "${prior_flags:+$prior_flags }-Drecursion-depth-exceeding-limit" || return 67
  local manifest= artifacts= program
  while (( $# )); do
    case $1 in
      --manifest-path) manifest=$2; shift ;;
      --target-dir) artifacts=$2; shift ;;
    esac
    shift
  done
  test "$manifest" = "$project/Cargo.toml"
  test "$artifacts" = "$sandbox_root/cargo-target"
  program="$artifacts/debug/exnative-application"
  mkdir -p "$artifacts/debug"
  printf '%s\n' "$project" >"$program"
  jq -cn --arg manifest "$PWD/$manifest" --arg executable "$program" --arg mode "$project" '
    {reason:"compiler-artifact", target:{name:"exnative-application"},
     manifest_path:$manifest, executable:$executable, fresh:false} |
    if $mode=="stale" then .fresh=true
    elif $mode=="foreign" then .manifest_path="other/Cargo.toml"
    elif $mode=="wrong" then .executable="other"
    elif $mode=="none" then empty
    elif $mode=="duplicate" then .,.
    else . end'
}
export -f cargo
export prior_flags="-L native=fixture" RUSTFLAGS="-L native=fixture"
for project in first second stale foreign wrong none duplicate; do
  mkdir "$project"
  status=0
  project=$project CARGO_INCREMENTAL=1 bash -euo pipefail -c '
    build_independent_program "$project"
    test "$CARGO_INCREMENTAL" = 1
    test "${RUSTFLAGS-}" = "$prior_flags"
  ' || status=$?
  case $project in
    first|second) test "$status" = 0 ;;
    *)
      test "$status" = 1
      test ! -e "$project/target/debug/exnative-application"
      ;;
  esac
done

# A sibling project must reuse dependencies and still build its own
# binary even though the invocation changes working directory again.
(
  cd "$sandbox_root"
  mkdir other-fixture
  cd other-fixture
  mkdir third
  unset RUSTFLAGS
  export prior_flags=
  project=third CARGO_INCREMENTAL=1 bash -euo pipefail -c '
    build_independent_program "$project"
    test "$CARGO_INCREMENTAL" = 1
    test "${RUSTFLAGS-}" = "$prior_flags"
  '
  printf 'third\n' | cmp - third/target/debug/exnative-application
)
printf 'third\n' | cmp - "$sandbox_root/cargo-target/debug/exnative-application"

# Later builds overwrite the shared binary. Neither private copy may change.
for project in first second; do
  printf '%s\n' "$project" | cmp - "$project/target/debug/exnative-application"
done
