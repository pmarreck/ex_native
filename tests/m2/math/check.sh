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
        select(($node.features | index("arch")) == null and ($node.features | index("force-soft-floats")) != null) |
        $math[0].version
    ' "$evidence/cargo-metadata.json" >"$profile.libm" ||
        die "missing portable libm in the $profile Cargo graph"
done
cmp -s musl.libm glibc.libm || die 'the libc profiles use different math versions'
evidence=$(artifact constants evidence) || exit
jq -e '.dependencies | index("libm") == null' "$evidence/reachability.json" >/dev/null ||
    die 'math constants retained libm'
jq -e 'all(.packages[]; .name != "libm")' "$evidence/cargo-metadata.json" >/dev/null ||
    die 'math constants compiled libm'

printf 'Pinned OTP math exports, values, errors, portable bits, and dependency pruning passed\n'
