#!/usr/bin/env bash
# Exercises the actual ./test against a disposable Nix boundary fixture.
# The declared check inventory supplies the expected build arguments.
set -uo pipefail
runner=$1
declarations=$2
fixture=$3
launcher=$4
suite=$5
work=$PWD/suite-fixture
mkdir -p "$work/bin" "$work/tree/nix" "$work/tree/.mechatron-prime" || exit
cp "$runner" "$work/tree/test" || exit
cp "$launcher" "$work/tree/nix/build-admission.sh" || exit
cp "$suite" "$work/tree/nix/test-suite.sh" || exit
cp "$declarations" "$work/tree/.push-checks" || exit
cp "$declarations" "$work/tree/.mechatron-prime/targets" || exit
printf '#!%s\nexec bash %q "$@"\n' "$(command -v bash)" "$fixture" > "$work/bin/nix" || exit
stat -c '%n %a' "$work/bin/nix" > "$work/permission-changes.log" || exit
chmod +x "$work/bin/nix" || exit
export PATH="$work/bin:$PATH"

fail() { printf 'suite orchestration: %s\n' "$*" >&2; exit 1; }
default=()
safe=()
while IFS= read -r check; do
  [[ -z $check || $check == '#'* ]] && continue
  if [[ $check == checks.*.preferSafe-* ]]; then
    safe+=(".#$check")
  else
    default+=(".#$check")
  fi
done < "$declarations"
printf 'build %s --no-link --keep-going -L\n' "${default[*]} ${safe[*]}" > "$work/expected-build" || exit
printf '%s\n' host-check windows-host-check sdk-linux-amd64-host-check \
  sdk-linux-amd64-gnu-host-check sdk-linux-arm64-host-check | sort > "$work/expected-hosts" || exit

for mode in success build-fails host-fails native-host-fails; do
  export SUITE_MODE=$mode SUITE_STATE=$work/$mode
  mkdir -p "$SUITE_STATE/project/original-code" "$SUITE_STATE/calls" || exit
  mkfifo "$SUITE_STATE/build-to-host" "$SUITE_STATE/host-to-build" || exit
  mkfifo "$SUITE_STATE/arm-to-host" "$SUITE_STATE/host-to-arm" || exit
  printf 'fixture original-code report\n' > "$SUITE_STATE/project/original-code/report.txt" || exit
  status=0
  (cd "$work/tree" && timeout 20s bash ./test) > "$SUITE_STATE/stdout" 2> "$SUITE_STATE/stderr" || status=$?
  if [[ $mode == success ]]; then
    [[ $status == 0 ]] || { cat "$SUITE_STATE/stderr" >&2; fail "success returned $status"; }
    cmp "$SUITE_STATE/stdout" "$SUITE_STATE/project/original-code/report.txt" || fail 'lost original-code report'
  else
    [[ $status == 1 ]] || { cat "$SUITE_STATE/stderr" >&2; fail "$mode returned $status instead of 1"; }
    [[ ! -s $SUITE_STATE/stdout ]] || fail 'printed success report after failure'
  fi
  cat "$SUITE_STATE"/calls/call.* > "$SUITE_STATE/calls.txt" || exit
  sed -n '/^build .*checks\..* --no-link --keep-going -L$/p' "$SUITE_STATE/calls.txt" > "$SUITE_STATE/builds" || exit
  cmp "$work/expected-build" "$SUITE_STATE/builds" || fail 'required check omitted, duplicated or split into separate builds'
  sed -n 's/^run \.#//p' "$SUITE_STATE/calls.txt" | sort > "$SUITE_STATE/hosts" || exit
  cmp "$work/expected-hosts" "$SUITE_STATE/hosts" || fail 'host check omitted, duplicated or abandoned on failure'
done
# Named checks: ./test CHECK builds CHECK and preferSafe-CHECK and nothing
# else, --one or a preferSafe- name one configuration, an undeclared name
# nothing, and a failed build fails it.
first=${default[0]#.#checks.x86_64-linux.}
grep -qxF "checks.x86_64-linux.preferSafe-$first" "$declarations" || fail "no preferSafe-$first to name"
case_number=0
named() {
  local want_status=$1 want_build=$2 mode=$3 status=0
  shift 3
  case_number=$((case_number + 1))
  export SUITE_MODE=$mode SUITE_STATE=$work/named-$case_number
  mkdir -p "$SUITE_STATE/calls" || exit
  (cd "$work/tree" && timeout 20s bash ./test "$@") > "$SUITE_STATE/stdout" 2> "$SUITE_STATE/stderr" || status=$?
  [[ $status == "$want_status" ]] || { cat "$SUITE_STATE/stderr" >&2; fail "./test $* returned $status instead of $want_status"; }
  : > "$SUITE_STATE/calls.txt"
  for call in "$SUITE_STATE"/calls/call.*; do
    [[ -e $call ]] && cat "$call" >> "$SUITE_STATE/calls.txt"
  done
  printf '%s' "$want_build" > "$SUITE_STATE/expected" || exit
  [[ -z $want_build ]] || printf '\n' >> "$SUITE_STATE/expected"
  cmp "$SUITE_STATE/expected" "$SUITE_STATE/calls.txt" || fail "./test $* built other than: $want_build"
}
both="build .#checks.x86_64-linux.$first .#checks.x86_64-linux.preferSafe-$first --no-link --keep-going -L"
named 0 "$both" named "$first"
named 0 "build .#checks.x86_64-linux.$first --no-link --keep-going -L" named --one "$first"
named 0 "build .#checks.x86_64-linux.preferSafe-$first --no-link --keep-going -L" named "preferSafe-$first"
named 2 '' named not-a-declared-check
named 1 "$both" named-fails "$first"
# ./test --unit builds the unit-tests package alone and fails as it does.
named 0 'build .#unit-tests --no-link -L' named --unit
named 1 'build .#unit-tests --no-link -L' named-fails --unit
named 2 '' named --unit "$first"
printf 'Nix and both host lanes overlap, cover every declaration and propagate failures in either host lane\n'
printf 'Named checks build alone, in the configurations asked for, and fail as their builds do\n'
printf 'The unit tests build alone and fail as their build does\n'
