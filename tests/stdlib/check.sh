#!/usr/bin/env bash
# ExNative's own standard library agrees with the modules it replaces: the
# same public functions, and the same results and exceptions on BEAM. A
# deliberately changed copy of each module must be caught.
set -uo pipefail
# shellcheck source=tests/cli-helpers.sh
source "$1" || exit
fixtures=$2
frontend=$3
setup stdlib-differential
test_timeout=600s
modules=(Config Keyword Integer Process :lists :timer)

run 0 elixir "$fixtures/differential.exs" "$frontend"
cp "$stdout" differential.out || exit
grep -Eq "^stdlib: ${#modules[@]} modules, 0 API differences, 0 behavior differences$" differential.out ||
    { cat differential.out >&2; die 'the standard library differs from the modules it replaces'; }
for module in "${modules[@]}"; do
    grep -Eq "^api $module: [0-9]+ functions, 0 missing, 0 extra$" differential.out ||
        { cat differential.out >&2; die "the API of $module was not compared"; }
    # At least 100 calls, so a generator that produced almost none fails.
    grep -Eq "^behavior $module: [0-9]{3,} calls, 0 differences$" differential.out ||
        { cat differential.out >&2; die "the behavior of $module was not compared"; }
done

run 0 elixir "$fixtures/differential.exs" "$frontend" --control
cp "$stdout" control.out || exit
for module in "${modules[@]}"; do
    grep -Eq "^behavior $module: [0-9]+ calls, [1-9][0-9]* differences$" control.out ||
        { cat control.out >&2; die "the control mutation of $module went undetected"; }
done
echo "the standard library agreed with ${modules[*]} on BEAM, and each control mutation was detected"
