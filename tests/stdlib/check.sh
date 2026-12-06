#!/usr/bin/env bash
# ExNative's own standard library agrees with the modules it replaces: the
# same public functions, and the same results and exceptions on BEAM. A
# deliberately changed copy of each module must be caught. OTP's own
# lists_SUITE passes against OTP's lists and against ours, and fails against
# a changed copy of ours.
set -uo pipefail
# shellcheck source=tests/cli-helpers.sh
source "$1" || exit
fixtures=$2
frontend=$3
otp_suite=$4
setup stdlib-differential
test_timeout=600s
modules=(Base Config Enumerable Keyword Integer List Logger.App Map MapSet OptionParser OptionParser.ParseError Process Range Version
    Version.InvalidVersionError Version.InvalidRequirementError String.Chars.Version String.Chars.Version.Requirement
    :base64 :lists :orddict :ordsets :proplists :queue :timer)

run 0 elixir "$fixtures/struct_rename.exs" "$frontend"
grep -Fxq 'standard-library bytecode preserved the URI struct literal' "$stdout" ||
    { cat "$stdout" >&2; die 'the bytecode rename did not preserve the struct literal'; }

run 0 elixir "$fixtures/timer_oracle.exs"
grep -Fxq 'timer oracle accepted distinct valid intervals and rejected out-of-window values' "$stdout" ||
    { cat "$stdout" >&2; die 'the timer check did not validate its deadline observations'; }

run 0 elixir "$fixtures/differential.exs" "$frontend"
cp "$stdout" differential.out || exit
grep -Eq "^stdlib: ${#modules[@]} modules, 0 API differences, 0 behavior differences$" differential.out ||
    { cat differential.out >&2; die 'the standard library differs from the modules it replaces'; }
for module in "${modules[@]}"; do
    grep -Eq "^api $module: [0-9]+ functions, 0 missing, 0 extra$" differential.out ||
        { cat differential.out >&2; die "the API of $module was not compared"; }
    case $module in
        Logger.App) expected=2 ;; # Its public stop function observes both application states.
        *) expected='[0-9]{3,}' ;;
    esac
    grep -Eq "^behavior $module: $expected calls, 0 differences$" differential.out ||
        { cat differential.out >&2; die "the behavior of $module was not compared"; }
done

run 0 elixir "$fixtures/differential.exs" "$frontend" --control
cp "$stdout" control.out || exit
for module in "${modules[@]}"; do
    grep -Eq "^behavior $module: [0-9]+ calls, [1-9][0-9]* differences$" control.out ||
        { cat control.out >&2; die "the control mutation of $module went undetected"; }
done
for mode in --original ""; do
    run 0 elixir "$fixtures/otp_lists.exs" "$frontend" "$otp_suite" ${mode:+"$mode"}
    grep -Eq '^otp lists_SUITE: ([0-9]{2,}) cases, \1 passed, 0 failed$' "$stdout" ||
        { cat "$stdout" >&2; die "OTP's lists_SUITE did not pass against ${mode:-our lists}"; }
done
run 0 elixir "$fixtures/otp_lists.exs" "$frontend" "$otp_suite" --control
grep -Eq '^otp lists_SUITE: [0-9]+ cases, [0-9]+ passed, [1-9][0-9]* failed$' "$stdout" ||
    { cat "$stdout" >&2; die "OTP's lists_SUITE missed the control mutation of our lists"; }
for mode in original candidate control; do
    run 0 elixir "$fixtures/otp_ordsets.exs" "$frontend/stdlib/erlang/ordsets.ex" "${otp_suite%/*}" "$mode"
    run 0 elixir "$fixtures/otp_orddict.exs" "$frontend/stdlib/erlang/orddict.ex" "${otp_suite%/*}" "$mode"
    run 0 elixir "$fixtures/otp_queue.exs" "$frontend/stdlib/erlang/queue.ex" "${otp_suite%/*}/queue_SUITE.erl" "$mode"
done
run 0 elixir "$fixtures/base64_malformed.exs" "$frontend"
for mode in original candidate; do
    run 0 elixir "$fixtures/otp_base64.exs" "$frontend/stdlib/erlang/base64.ex" "${otp_suite%/*}/base64_SUITE.erl" "$mode"
done
for mode in original candidate; do
    run 0 elixir "$fixtures/otp_proplists.exs" "$frontend/stdlib/erlang/proplists.ex" "${otp_suite%/*}/proplists_SUITE.erl" "$mode"
done
echo "the standard library agreed with ${modules[*]} on BEAM, OTP's lists_SUITE passed against our lists, and each control mutation was detected"
