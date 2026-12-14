#!/usr/bin/env bash
set -uo pipefail

# shellcheck source=tests/cli-helpers.sh
source "$1" || exit
fixtures=$2
paths=$3
setup numeric
: >checked-fixtures
huge=340282366920938463463374607431768211456

artifact() {
    jq -er --arg name "$1" --arg field "$2" '.[$name][$field]' "$paths"
}

check_numeric() {
    local name=$1 module=$2 status=$3 bigint=$4 exception=$5
    shift 5
    local source_file=$fixtures/$name.ex executable evidence
    printf '%s\n' "$@" >reference || exit
    printf '%s\n' "$name" >>checked-fixtures || exit
    run "$status" elixir -r "$source_file" -e "$module.main()"
    cmp -s "$stdout" reference || { diff -u reference "$stdout" >&2; die "wrong oracle output for $name"; }
    if ((status)); then grep -Fq "$exception" "$stderr" || die "wrong oracle exception for $name"; fi
    if [[ $name == float-zero || $name == float-overflow ]]; then
        sed -n '1,3p' "$stderr" > beam-float-error || exit
    fi

    executable=$(artifact "$name" executable) && evidence=$(artifact "$name" evidence) || exit
    run "$status" "$executable"
    cmp -s "$stdout" reference || { diff -u reference "$stdout" >&2; die "wrong native output for $name"; }
    if ((status)); then
        grep -Fq "$exception" "$stderr" || die "wrong native exception for $name"
        if grep -Fq panicked "$stderr"; then die "native panic for $name"; fi
        if [[ $name == float-zero || $name == float-overflow ]]; then
            diff -u beam-float-error "$stderr" || die "float source frames differ for $name"
        fi
    else
        expect_bytes "$stderr" ''
    fi

    jq -ne --slurpfile meta "$evidence/cargo-metadata.json" --slurpfile trace "$evidence/cargo-build.jsonl" \
        --argjson bigint "$bigint" '
        $meta[0] as $cargo |
        ($cargo.packages | map({key: .id, value: .name}) | from_entries) as $names |
        (if $bigint then ["ibig"] else [] end) as $dependencies |
        (if $bigint then ["cfg-if", "exnative-application", "ibig", "static_assertions"]
         else ["exnative-application"] end) as $packages |
        ([$cargo.packages[] | select(.name == "exnative-application") | [.dependencies[].name]] == [$dependencies]) and
        ([$cargo.resolve.nodes[] | $names[.id]] | sort) == $packages and
        ([$trace[] | select(.reason == "compiler-artifact" and (.fresh | not)) | $names[.package_id]] | unique) == $packages and
        (if $bigint then
            [$cargo.resolve.nodes[] | select($names[.id] == "ibig") | .features] == [["std"]]
         else true end)
    ' >/dev/null || die "numeric Cargo graph differs for $name"
    jq -e --argjson bigint "$bigint" --arg name "$name" '
        .dependencies == (if $bigint then ["ibig"] else [] end) and
        (.capabilities | has("bigint")) == $bigint and
        (if $name | startswith("float") then .capabilities | has("float-arithmetic") else true end)
    ' "$evidence/reachability.json" >/dev/null || die "reachability graph differs for $name"
}

check_numeric bitwise BoundedBitwise 0 false '' \
    1 9 11 -12 -1 9223372036854775807 -9223372036854775808 -2 -2 20 0 -1 0
check_numeric bitwise-big BigBitwise 1 true SystemLimitError \
    9223372036854775808 340282366920938463463374607431768211459 -340282366920938463463374607431768211457 \
    "$huge" -340282366920938463463374607431768211455 -2 2 -1 0 0 0 1 'before limit'
check_numeric bounded BoundedIntegers 0 false '' \
    2 9223372036854775806 42 42 42 -31 63 4 -4 -4 4 9 9 -9 -9 0 4 -5 -5 4 9 -2 2 -9 0
check_numeric promotion PromotedIntegers 0 true '' \
    9223372036854775808 -9223372036854775809 9223372037000250000 \
    9223372036854775808 9223372036854775808 9223372036854775808 0 9223372036854775806 \
    "$huge" 680564733841876926926749214863536422912 -680564733841876926926749214863536422912 \
    -1020847100762815390390123822295304634368 \
    -113427455640312821154458202477256070485 -1 -113427455640312821154458202477256070486 \
    113427455640312821154458202477256070485 -2 2 \
    true false true true true true large demoted true false
check_numeric comparison ScalarComparisons 0 false '' \
    true false true true false true true false true true true true true true true true \
    true true true true true left right false
check_numeric float FloatArithmetic 0 false '' true true true true true true true true true true true true true
check_numeric float-big FloatBigArithmetic 1 true ArithmeticError true true true true true right
check_numeric float-overflow FloatOverflow 1 false ArithmeticError before
check_numeric float-zero FloatZeroDivisor 1 false ArithmeticError before
printf -v binary_power -- '-1%063d' 0
check_numeric radix RadixConversions 0 false '' FF -Z "$binary_power" 42 0 42 171 0 -9223372036854775808
check_numeric radix-big RadixBigConversions 0 true '' -80000000000000000000000000000000 "$huge" "$huge"
check_numeric radix-invalid RadixInvalidText 1 true ArgumentError before
check_numeric radix-base RadixInvalidBase 1 false ArgumentError before
check_numeric zero ZeroDivisor 1 false ArithmeticError before
check_numeric zero-big BigZeroDivisor 1 true ArithmeticError before

for name in bitwise bitwise-big; do
    evidence=$(artifact "$name" evidence) || exit
    if grep -Eq 'ArithmeticCall|ArithmeticOperands|ArithmeticSite|ArithmeticBlame|integer_binary_at|integer_zero_divisor' "$evidence/main.rs"; then
        die "unused arithmetic blame was emitted for $name"
    fi
done

sort checked-fixtures >checked || exit
jq -er 'keys[]' "$paths" | sort >built || exit
find "$fixtures" -maxdepth 1 -name '*.ex' -printf '%f\n' | sed 's/\.ex$//' | sort >sources || exit
if ! cmp -s checked built || ! cmp -s checked sources; then die 'uncovered numeric fixture or application'; fi

invalid=$(artifact radix-invalid executable) || exit
for argument in '1_000' '0x10' '+' ' 1' $'1\n' '１７' '10000000000000000000000000000000000G'; do
    run 1 elixir -r "$fixtures/radix-invalid.ex" -e 'RadixInvalidText.main()' -- "$argument"
    expect_bytes "$stdout" $'before\n'
    grep -Fq 'not a textual representation of an integer' "$stderr" || die "Elixir accepted $argument"
    run 1 "$invalid" "$argument"
    expect_bytes "$stdout" $'before\n'
    if ! grep -Fq ArgumentError "$stderr" || ! grep -Fq 'not a textual representation of an integer' "$stderr"; then
        die "native application accepted $argument"
    fi
done
printf -v radix_result 'AB\n%s\n%s\n' "$huge" "$huge"
run 0 elixir -r "$fixtures/radix-big.ex" -e 'RadixBigConversions.main()' -- +aB
expect_bytes "$stdout" "$radix_result"
radix=$(artifact radix-big executable) || exit
run 0 "$radix" +aB
expect_bytes "$stdout" "$radix_result"

cat >wrong-type.ex <<'ELIXIR'
defmodule WrongType do
  def main, do: IO.puts(quotient("five", 2))
  defp quotient(a, b), do: div(a, b)
end
ELIXIR
# Elixir compiles arithmetic on an operand that is never a number, which
# raises when it runs; ExNative warns at the operand.
# Elixir's type checker warns at the call, which the frontend reports first.
run 0 exn check wrong-type.ex --entry WrongType.main/0 --native --diagnostics json
jq -se 'length == 2 and .[0].code == "EXN-SOURCE" and .[0].severity == "warning" and .[0].span.line == 2 and
    .[1].code == "EXN-ARITHMETIC" and .[1].span.line == 3 and (.[1].message | contains("div/2"))
' "$stderr" >/dev/null || { cat "$stderr" >&2; die 'wrong integer type diagnostic'; }

# Arithmetic on a value that may be nil compiles with a warning at the operand,
# none for a guard, where the error makes the guard false; with
# --warnings-as-errors the warning fails the check.
cat >maybe-nil.ex <<'ELIXIR'
defmodule MaybeNil do
  def main do
    value = if System.argv() == [], do: nil, else: 1
    IO.inspect(add(value))
    IO.inspect(guarded(value))
  end

  defp add(value), do: value + 10
  defp guarded(value) when value * 2 > 1, do: :big
  defp guarded(_value), do: :small
end
ELIXIR
warning=$'warning[EXN-ARITHMETIC]: this argument may not be a number, so Kernel.+/2 can raise ArithmeticError here at run time\n  --> maybe-nil.ex:8:24\n  |\n8 |   defp add(value), do: value + 10\n  |                        ^\n  = reachable through MaybeNil.main/0 -> MaybeNil.add/1\n'
run 0 exn check maybe-nil.ex --entry MaybeNil.main/0 --native
expect_bytes "$stderr" "$warning"
run 1 exn check maybe-nil.ex --entry MaybeNil.main/0 --native --warnings-as-errors
expect_bytes "$stderr" "$warning"$'error[EXN-WARNINGS]: compilation failed: the program has 1 warning, which --warnings-as-errors makes errors\n'
run 0 exn check maybe-nil.ex --entry MaybeNil.main/0 --native --diagnostics json
jq -se 'length == 1 and .[0].code == "EXN-ARITHMETIC" and .[0].severity == "warning" and .[0].span.line == 8' "$stderr" >/dev/null ||
    { cat "$stderr" >&2; die 'wrong JSON arithmetic warning'; }
run 1 exn check wrong-type.ex --entry WrongType.main/0 --native --warnings-as-errors
tail -n 1 "$stderr" | grep -Fxq 'error[EXN-WARNINGS]: compilation failed: the program has 2 warnings, which --warnings-as-errors makes errors' ||
    die 'the frontend warning was not counted by --warnings-as-errors'

printf 'M2 numeric differential fixtures passed\n'
