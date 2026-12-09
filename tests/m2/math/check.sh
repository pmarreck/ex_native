#!/usr/bin/env bash
set -uo pipefail

# shellcheck source=tests/cli-helpers.sh
source "$1" || exit
fixtures=$2
paths=$3
wasm=$4
arm64=$5
gnu_loader=$6
gnu_library_path=$7
notices=$8
musl_source=$9
setup math
test_env+=(ERL_CRASH_DUMP_SECONDS=0)

artifact() {
    jq -er --arg name "$1" --arg field "$2" '.[$name][$field]' "$paths"
}

oracle() {
    local status=$1 entry=$2
    shift 2
    run "$status" elixir -r "$fixtures/fixture.ex" -e "NativeMathFixture.$entry()" -- "$@"
}

error_banner() {
    awk '
        /^\*\* / { print; seen += 1 }
        /^  \* [12](st|nd) argument:/ { print }
        END { if (seen != 1) exit 1 }
    ' "$1"
}

musl=$(artifact musl executable) || exit
glibc=$(artifact glibc executable) || exit
constants=$(artifact constants executable) || exit

readelf -lW "$musl" >musl.elf || die 'could not inspect the musl executable'
if grep -Eq '[[:space:]]INTERP[[:space:]]' musl.elf; then
    die 'the musl executable has a dynamic loader'
fi
readelf -lW "$glibc" >glibc.elf || die 'could not inspect the glibc executable'
grep -Fq '[Requesting program interpreter: /lib64/ld-linux-x86-64.so.2]' glibc.elf ||
    die 'the glibc executable lacks the system interpreter'
readelf -dW "$glibc" >glibc.dynamic || die 'could not inspect the glibc dependencies'
grep -Fq '[libc.so.6]' glibc.dynamic || die 'the glibc executable lacks its libc dependency'
readelf -p .dynstr "$glibc" >glibc.dynstr || die 'could not inspect the glibc dynamic strings'
# The application may name its original source file in a diagnostic. The
# dynamic string table must have no build-time paths, including unused ones.
if grep -Fq '/nix/store/' glibc.dynstr || grep -Eq '\((RPATH|RUNPATH)\)' glibc.dynamic; then
    die 'the glibc executable contains a development runtime path'
fi

run_profile() {
    local status=$1 profile=$2
    shift 2
    case $profile in
        musl) run "$status" "$musl" "$@" ;;
        glibc) run "$status" "$gnu_loader" --library-path "$gnu_library_path" "$glibc" "$@" ;;
    esac
}

compare_profiles() {
    local profile
    for profile in musl glibc; do
        run_profile 0 "$profile" values "$@"
        expect_bytes "$stderr" ''
        cp "$stdout" "$profile.out" || exit
    done
    cmp -s musl.out glibc.out || {
        diff -u musl.out glibc.out >&2
        die 'portable math results depend on the libc profile'
    }
    run 0 wasmtime run "$wasm" values "$@"
    expect_bytes "$stderr" ''
    cmp -s musl.out "$stdout" || { diff -u musl.out "$stdout" >&2; die 'WASI math bits differ'; }
    run 0 qemu-aarch64 "$arm64" values "$@"
    expect_bytes "$stderr" ''
    cmp -s musl.out "$stdout" || { diff -u musl.out "$stdout" >&2; die 'Linux arm64 math bits differ'; }
}

arguments=()
while IFS=$'\t' read -r function _arity left right _accuracy; do
    [[ $function == '#'* ]] || arguments+=("$function" "$left" "$right")
done < "$fixtures/values.tsv"

oracle 0 main values "${arguments[@]}"
expect_bytes "$stderr" ''
cp "$stdout" beam.out || exit
compare_profiles "${arguments[@]}"
run 0 elixir "$fixtures/oracle.exs" "$fixtures/values.tsv" beam.out musl.out glibc.out

arguments=()
{
    read -r _header
    while IFS=$'\t' read -r function left right _expected; do
        arguments+=("$function" "f:$left" "f:$right")
    done
} < "$fixtures/accuracy-vectors.tsv"
compare_profiles "${arguments[@]}"
run 0 elixir "$fixtures/oracle.exs" --mpfr "$fixtures/accuracy-vectors.tsv" musl.out

printf -v call_order 'left\nright\n%u\n' "$((0x4020000000000000))"
oracle 0 main order
expect_bytes "$stdout" "$call_order"
expect_bytes "$stderr" ''
for profile in musl glibc; do
    run_profile 0 "$profile" order
    expect_bytes "$stdout" "$call_order"
    expect_bytes "$stderr" ''
done

while IFS=$'\t' read -r function left right class; do
    [[ $function == '#'* ]] && continue
    oracle 1 main error "$function" "$left" "$right"
    expect_bytes "$stdout" $'before\n'
    grep -Fq "** ($class)" "$stderr" || die "wrong OTP exception for $function ($left, $right)"
    banner=$(error_banner "$stderr") || die "missing OTP error for $function ($left, $right)"
    for profile in musl glibc; do
        run_profile 1 "$profile" error "$function" "$left" "$right"
        expect_bytes "$stdout" $'before\n'
        actual=$(error_banner "$stderr") || die "missing $profile error for $function ($left, $right)"
        if [[ $actual != "$banner" ]]; then
            diff -u <(printf '%s\n' "$banner") <(printf '%s\n' "$actual") >&2
            die "wrong $profile exception for $function ($left, $right)"
        fi
    done
done < "$fixtures/errors.tsv"

# A deliberate difference from BEAM (docs/decisions/0014-correctly-rounded-math.md):
# where core_math_rs cannot establish the correctly rounded result, the
# native call raises ArithmeticError instead of returning a result that may
# be off by an ulp. No known input reaches that in the pinned port: the 25
# pairs of CORE-MATH's atan2.wc on which it gives up are in the accuracy
# vectors with MPFR's results. This input is the first of them. BEAM returns
# a float, the pinned port MPFR's result, and the port with its table of
# those pairs bypassed (the unproven application) raises.
unproven=(atan2 f:3CC8000000000003 f:3FF0000000000003)
oracle 0 main error "${unproven[@]}"
[[ $(<"$stdout") =~ ^before$'\n'[0-9]+$ ]] || die 'BEAM did not return a float for the unproven atan2 input'
expect_bytes "$stderr" ''
run_profile 0 musl error "${unproven[@]}"
expect_bytes "$stdout" "before"$'\n'"$((0x3cc7ffffffffffff))"$'\n'
expect_bytes "$stderr" ''
unproven_build=$(artifact unproven executable) || exit
run 1 "$unproven_build" error "${unproven[@]}"
expect_bytes "$stdout" $'before\n'
grep -Fq '** (ArithmeticError)' "$stderr" ||
    die 'the port without its atan2 table did not raise ArithmeticError on an input it cannot round'

oracle 0 constants
expect_bytes "$stdout" $'true\ntrue\n'
run 0 "$constants"
expect_bytes "$stdout" $'true\ntrue\n'
expect_bytes "$stderr" ''

for profile in musl glibc; do
    evidence=$(artifact "$profile" evidence) || exit
    jq -e '.dependencies | index("libm") != null' "$evidence/reachability.json" >/dev/null ||
        die "missing libm in $profile reachability"
    jq -er '
        (.packages | map(select(.name == "libm"))) as $math |
        select(($math | length) == 1) |
        (.resolve.nodes[] | select(.id == $math[0].id)) as $node |
        select(($node.features | index("arch")) != null and ($node.features | index("force-soft-floats")) == null) |
        $math[0].version
    ' "$evidence/cargo-metadata.json" >"$profile.libm" ||
        die "missing libm with its hardware paths in the $profile Cargo graph"
    # The transcendental functions come from core_math_rs, the copy the
    # compiler copies into the generated project, built at opt-level 3.
    jq -e '.dependencies | index("core_math_rs") != null' "$evidence/reachability.json" >/dev/null ||
        die "missing core_math_rs in $profile reachability"
    jq -e '[.packages[] | select(.name == "core_math_rs")] |
        length == 1 and .[0].source == null' "$evidence/cargo-metadata.json" >/dev/null ||
        die "missing the copied core_math_rs in the $profile Cargo graph"
    jq -se '[.[] | select(.reason == "compiler-artifact" and .target.name == "core_math_rs")] |
        length == 1 and .[0].profile.opt_level == "3"' "$evidence/cargo-build.jsonl" >/dev/null ||
        die "core_math_rs was not built once at opt-level 3 in the $profile profile"
done
cmp -s musl.libm glibc.libm || die 'the libc profiles use different math versions'
evidence=$(artifact constants evidence) || exit
jq -e '.dependencies | index("libm") == null' "$evidence/reachability.json" >/dev/null ||
    die 'math constants retained libm'
jq -e 'all(.packages[]; .name != "libm" and .name != "core_math_rs")' "$evidence/cargo-metadata.json" >/dev/null ||
    die 'math constants compiled a math library'
jq -e '.dependencies | index("core_math_rs") == null' "$evidence/reachability.json" >/dev/null ||
    die 'math constants retained core_math_rs'

# Size budgets (docs/decisions/0014-correctly-rounded-math.md): three programs
# that differ only in the :math functions they call. Link-time optimization
# keeps only the port functions a program calls, so one function must add far
# less than all twenty, and neither may grow past its budget. Measured on
# 2026-12-08: one function added 7,872 bytes and all twenty 302,656.
size_of() {
    local path
    path=$(artifact "$1" executable) || return
    stat -Lc %s "$path"
}
size_budgets() {
    local one=$(($2 - $1)) twenty=$(($3 - $1))
    ((one <= 16384)) ||
        { printf 'one correctly rounded function added %d bytes, over its 16 KiB budget\n' "$one" >&2; return 1; }
    ((twenty <= 458752)) ||
        { printf 'the twenty functions added %d bytes, over their 448 KiB budget\n' "$twenty" >&2; return 1; }
    ((one * 8 < twenty)) ||
        { printf 'one function linked %d of the %d bytes all twenty add\n' "$one" "$twenty" >&2; return 1; }
}
floor_bytes=$(size_of size_floor) && exp_bytes=$(size_of size_exp) && all_bytes=$(size_of size_all) || exit
printf 'Math sizes: libm alone %d bytes, one correctly rounded function +%d, all twenty +%d\n' \
    "$floor_bytes" "$((exp_bytes - floor_bytes))" "$((all_bytes - floor_bytes))"
size_budgets "$floor_bytes" "$exp_bytes" "$all_bytes" || die 'the math programs exceed their size budgets'
# Controls, one for each budget: one function over 16 KiB, twenty over
# 448 KiB, and one function within its budget that links an eighth or more of
# what twenty do.
size_budgets 700000 720000 1000000 2>/dev/null && die 'the size budgets accepted one function adding 20000 bytes'
size_budgets 700000 705000 1200000 2>/dev/null && die 'the size budgets accepted twenty functions adding 500000 bytes'
size_budgets 700000 712000 780000 2>/dev/null && die 'the size budgets accepted one function linking 12000 of 80000 bytes'
size_evidence=$(artifact size_floor evidence) || exit
jq -e 'all(.packages[]; .name != "core_math_rs")' "$size_evidence/cargo-metadata.json" >/dev/null ||
    die 'the libm-only size program compiled core_math_rs'

# Every Cargo package the program links has its notices in the application
# notice bundle, and the bundle carries the NOTICE of the core_math_rs the
# program carries: CORE-MATH's copyright notices, which its LICENSE leaves to
# NOTICE.
check_notices() {
    local bundle=$1 evidence=$2 source=$3 key
    while IFS= read -r key; do
        jq -e --arg key "$key" '.cargo_packages | has($key)' "$bundle/manifest.json" >/dev/null ||
            { printf 'the notice bundle lacks %s\n' "$key" >&2; return 1; }
    done < <(jq -r '.packages[] | select(.name != "exnative-application") | "\(.name)-\(.version)"' \
        "$evidence/cargo-metadata.json")
    key=$(jq -er '.packages[] | select(.name == "core_math_rs") | "\(.name)-\(.version)"' \
        "$evidence/cargo-metadata.json") || { printf 'the program does not link core_math_rs\n' >&2; return 1; }
    jq -e --arg key "$key" '.cargo_packages[$key].notice_files | index("LICENSE") != null and index("NOTICE") != null' \
        "$bundle/manifest.json" >/dev/null ||
        { printf 'the notice bundle lists no LICENSE and NOTICE for %s\n' "$key" >&2; return 1; }
    cmp -s "$source/core_math_rs/NOTICE" "$bundle/cargo/$key/NOTICE" ||
        { printf "the bundled NOTICE of %s is not the one the program carries\n" "$key" >&2; return 1; }
    grep -q 'Copyright (c) ' "$bundle/cargo/$key/NOTICE" ||
        { printf 'the NOTICE of %s names no copyright holder\n' "$key" >&2; return 1; }
}
evidence=$(artifact musl evidence) || exit
check_notices "$notices" "$evidence" "$musl_source" ||
    die 'the application notices do not cover what the math program links'
port=$(jq -er '.packages[] | select(.name == "core_math_rs") | "\(.name)-\(.version)"' \
    "$evidence/cargo-metadata.json") || exit
# Controls: a bundle without core_math_rs, and one with its LICENSE but
# without its NOTICE, must each fail.
mkdir without-port without-notice || exit
cp -r "$notices/." without-port/ && cp -r "$notices/." without-notice/ && chmod -R u+w without-port without-notice || exit
jq --arg key "$port" 'del(.cargo_packages[$key])' "$notices/manifest.json" >without-port/manifest.json || exit
rm -r -- "without-port/cargo/$port" || exit
jq --arg key "$port" '.cargo_packages[$key].notice_files -= ["NOTICE"]' "$notices/manifest.json" \
    >without-notice/manifest.json || exit
rm -- "without-notice/cargo/$port/NOTICE" || exit
for control in without-port without-notice; do
    if check_notices "$control" "$evidence" "$musl_source" 2>/dev/null; then
        die "the notice check accepted the $control control"
    fi
done

printf 'Pinned OTP math exports, values, errors, portable bits, dependency pruning, and notices passed\n'
