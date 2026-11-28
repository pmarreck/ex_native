#!/usr/bin/env bash
# ExNative's own standard library agrees with the modules it replaces: the
# same public functions, and the same results and exceptions on BEAM. A
# deliberately changed copy must be caught.
set -uo pipefail
# shellcheck source=tests/cli-helpers.sh
source "$1" || exit
fixtures=$2
frontend=$3
setup stdlib-differential
test_timeout=600s
modules=(Keyword)

run 0 elixir "$fixtures/differential.exs" "$frontend"
cp "$stdout" differential.out || exit
grep -Eq "^stdlib: ${#modules[@]} modules, 0 API differences, 0 behavior differences$" differential.out ||
    { cat differential.out >&2; die 'the standard library differs from the modules it replaces'; }
for module in "${modules[@]}"; do
    grep -Eq "^api $module: [0-9]+ functions, 0 missing, 0 extra$" differential.out ||
        { cat differential.out >&2; die "the API of $module was not compared"; }
    grep -Eq "^behavior $module: [0-9]{5,} calls, 0 differences$" differential.out ||
        { cat differential.out >&2; die "the behavior of $module was not compared"; }
done

run 0 elixir "$fixtures/differential.exs" "$frontend" --control
grep -Eq '^stdlib: [0-9]+ modules, 0 API differences, [1-9][0-9]* behavior differences$' "$stdout" ||
    { cat "$stdout" >&2; die 'the control mutation went undetected'; }
echo "the standard library agreed with ${modules[*]} on BEAM, and the control mutation was detected"
