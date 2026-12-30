#!/usr/bin/env bash
set -u

cmp -s .push-checks .mechatron-prime/targets || {
  printf 'Push and CI check declarations must match.\n' >&2
  exit 1
}
# The suite runs once as configured and once with a compiler that prefers the
# safe side of every safe/unsafe runtime pair (the preferSafe- checks).
checks=()
safe_checks=()
while IFS= read -r check; do
  [[ -z $check || $check == \#* ]] && continue
  if [[ $check == checks.*.preferSafe-* ]]; then
    safe_checks+=(".#$check")
  else
    checks+=(".#$check")
  fi
done < .push-checks || exit 1
((${#checks[@]} > 0 && ${#safe_checks[@]} > 0)) || { printf 'No required checks declared.\n' >&2; exit 1; }
timed_build() {
  local label=$1 start=$SECONDS status
  shift
  nix build "$@" --no-link --keep-going -L
  status=$?
  printf 'suite configuration %s: %ds wall time\n' "$label" $((SECONDS - start)) >&2
  return "$status"
}
host_lane() {
  local status=0
  local host start
  for host in "$@"; do
    start=$SECONDS
    nix run ".#$host" || status=1
    printf 'suite host %s: %ds wall time\n' "$host" $((SECONDS - start)) >&2
  done
  return "$status"
}
host_checks() {
  local status=0 arm_pid native_pid
  # Two fixed lanes bound host concurrency. Start the longest checks first;
  # keep short checks behind ARM64 and the native SDK behind deployment.
  host_lane sdk-linux-arm64-host-check windows-host-check sdk-linux-amd64-gnu-host-check &
  arm_pid=$!
  host_lane host-check sdk-linux-amd64-host-check &
  native_pid=$!
  wait "$arm_pid" || status=1
  wait "$native_pid" || status=1
  return "$status"
}
test_all() {
  local status=0 build_pid host_pid
  # Give Nix both configurations in one graph, using its configured job and
  # core limits. Two bounded host lanes overlap their builds.
  timed_build "default and prefer-safe" "${checks[@]}" "${safe_checks[@]}" &
  build_pid=$!
  host_checks &
  host_pid=$!
  # Reap both lanes even after a failure, so no required check is abandoned.
  wait "$build_pid" || status=1
  wait "$host_pid" || status=1
  return "$status"
}
# What native programs still take from original Elixir or Erlang code
# (docs/plan_context/original-code-measure.md).
original_code_report() {
  local project
  project=$(nix build --no-link --print-out-paths .#checks.x86_64-linux.projectLoading) &&
    cat "$project/original-code/report.txt"
}
if [[ $# == 0 ]]; then
  test_all || exit $?
  original_code_report
  exit $?
fi
if [[ $# == 1 && $1 == --release ]]; then
  test_all || exit $?
  nix build .#release-check --no-link -L || exit $?
  exec nix build --no-link -L \
    .#sdk-linux-arm64-system-check \
    .#sdk-macos-arm64-link-check \
    .#windows-arm64-wine-check \
    .#compiler-mswin-arm64-wine-check \
    .#sdk-mswin-amd64-source-built-binutils-check
fi
# ./test --unit: only the Rust tests, the compiler's and the parser crates'
# (the unit-tests package), without building any check. A commit still needs
# the whole suite.
if [[ $# == 1 && $1 == --unit ]]; then
  exec nix build .#unit-tests --no-link -L
fi
# ./test [--one] CHECK...: builds only the named required checks, each in
# both configurations where it runs in both (CHECK and preferSafe-CHECK),
# or in one when --one or a preferSafe- name asks, to iterate on a change.
# A commit still needs the whole suite.
declared() { grep -qxF "checks.x86_64-linux.$1" .push-checks; }
one=
if [[ $1 == --one ]]; then
  one=1
  shift
fi
if (($# > 0)) && [[ $1 != -* ]]; then
  targets=()
  for name in "$@"; do
    declared "$name" || { printf 'Not a required check in .push-checks: %s\n' "$name" >&2; exit 2; }
    targets+=(".#checks.x86_64-linux.$name")
    if [[ -z $one && $name != preferSafe-* ]] && declared "preferSafe-$name"; then
      targets+=(".#checks.x86_64-linux.preferSafe-$name")
    fi
  done
  exec nix build "${targets[@]}" --no-link --keep-going -L
fi
echo "Usage: ./test [--release | --unit | [--one] CHECK...]" >&2
exit 2
