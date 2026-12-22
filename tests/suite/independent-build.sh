#!/usr/bin/env bash
# Exercise the actual sandbox build helper with a controlled Cargo stream.
set -euo pipefail
source "$1"
mkdir cargo-fixture
cd cargo-fixture

cargo() {
  # A broken test setup must not look like a rejected artifact.
  test "${CARGO_INCREMENTAL-}" = 0 || return 67
  local manifest= artifacts= program
  while (( $# )); do
    case $1 in
      --manifest-path) manifest=$2; shift ;;
      --target-dir) artifacts=$2; shift ;;
    esac
    shift
  done
  test "$manifest" = "$project/Cargo.toml"
  test "$artifacts" = "$PWD/cargo-target"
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
for project in first second stale foreign wrong none duplicate; do
  mkdir "$project"
  status=0
  project=$project CARGO_INCREMENTAL=1 bash -euo pipefail -c '
    build_independent_program "$project"
    test "$CARGO_INCREMENTAL" = 1
  ' || status=$?
  case $project in
    first|second) test "$status" = 0 ;;
    *)
      test "$status" = 1
      test ! -e "$project/target/debug/exnative-application"
      ;;
  esac
done

# Later builds overwrite the shared binary. Neither private copy may change.
for project in first second; do
  printf '%s\n' "$project" | cmp - "$project/target/debug/exnative-application"
done
