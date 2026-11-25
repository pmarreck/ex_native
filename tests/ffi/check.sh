#!/usr/bin/env bash
set -uo pipefail

# shellcheck source=tests/cli-helpers.sh
source "$1" || exit
compiler=$(realpath -e "$2") && scalars=$(realpath -e "$3") && executable=$(realpath -e "$4") &&
    evidence=$(realpath -e "$5") && oracle=$(realpath -e "$6") &&
    callback_source=$(realpath -e "$7") && callbacks=$(realpath -e "$8") || exit
setup ffi

check_output() {
    local status=$1 actual_stdout=$2 actual_stderr=$3
    shift 3
    run "$status" "$@"
    expect_bytes "$stdout" "$actual_stdout"
    expect_bytes "$stderr" "$actual_stderr"
}

output=$'-2147483631\n-9223372036854775737\n4294967294\n18446744073709551614\n-2.5\n-5.75\n93\n33463\n5\n68\n-2.5\n18446744073709551608\n23\n2147483647\n-14\n-2147483647\n1.5\n18446744073709551615\n81\n0\n49\n0\n0\n0\n'
check_output 0 "$output" '' "$oracle"
check_output 0 "$output" '' "$executable"
for mode in overflow array-overflow; do
    check_output 1 '' $'** (ArgumentError) C argument 1 does not fit int32_t\n' "$executable" "$mode"
done
check_output 1 '' $'** (RuntimeError) C acquisition function exnative_fixture_open returned null\n' "$executable" null

jq -e '.adapters | has("ExNative.FFI.call/2") and has("ExNative.FFI.with_handle/4")' \
    "$evidence/reachability.json" >/dev/null || die 'missing FFI adapters'
emitted=$evidence/main.rs
IFS= read -r header <"$emitted" || die 'missing emitted Rust'
[[ $header == '#![feature(explicit_tail_calls)]' ]] || die 'unexpected generated Rust header'
for fragment in 'exnative_fixture_u64' 'f1: [i32; 3],' \
    'fn exn_c_exnative_fixture_array(arg0: *const i32, arg1: i32)' \
    '#[link_name = "exnative_fixture_close"]' \
    'arg0: *const u8, len0: usize, arg1: u32, arg2: *const u8, len2: usize'; do
    grep -Fq -- "$fragment" "$emitted" || die "generated Rust is missing $fragment"
done
if grep -Fq exnative_unreachable_symbol "$emitted"; then die 'unreachable C declaration was emitted'; fi
[[ $(grep -Fo '#[link_name = "exnative_fixture_i32"]' "$emitted" | wc -l) == 1 ]] ||
    die 'expected exactly one i32 C declaration'
awk 'prior == "#[repr(C)]" && /^struct ExnCRecord_exn_window/ { count++ } { prior = $0 } END { exit count != 1 }' \
    "$emitted" || die 'expected exactly one C window definition'

check_ffi_error() {
    local source_file=$1 entry=$2 target=$3 message=$4
    run 1 "$compiler" check "$source_file" "--$target" --entry "$entry/0" --diagnostics json
    last_diagnostic EXN-FFI "$message"
}

while IFS='|' read -r entry message; do
    check_ffi_error "$scalars" "NativeCScalars.$entry" native "$message"
done <<'CASES'
conflict|conflicting C declarations for exnative_fixture_i32
conflicting_records|conflicting C definitions for struct exn_pair
flexible_array|C struct arrays require a fixed length from 1 to 256
wrong_record|C argument 1 requires a matching tuple for struct exn_window
wrong_array|C argument 1 requires a matching tuple for const int32_t[4]
mutable_array|borrowed C arrays require a const scalar element type
unspecified_array|borrowed C arrays require a fixed length from 1 to 256
pointer|unsupported C return type
missing_length|a borrowed C byte pointer must be followed by size_t
wrong_length|a borrowed C byte pointer must be followed by size_t
mutable_pointer|unsupported C parameter type
wrong_binary|C argument 1 requires an Elixir Binary for const uint8_t *, size_t
handle_result|a C handle result requires ExNative.FFI.with_handle/4
handle_escape|a borrowed C handle cannot escape its callback
handle_throw|a borrowed C handle cannot leave its scope through a throw or exit
handle_release|a scoped C release function can only be invoked by ExNative.FFI.with_handle/4
wrong_release|a C release function must return void and take the acquired handle type
CASES
check_ffi_error "$scalars" NativeCScalars.main actor 'scoped C handles require the native target'

output=$'callback factory\n-2\n-1\n0\n27\nvoid callback\n3.875\n'
check_output 0 "$output" '' "$oracle" callbacks
check_output 0 "$output" '' "$callbacks"
check_output 0 $'0\n1\nraised by callback\n3\n' '' "$callbacks" raise
check_output 0 $'0\n1\ncaught callback\n3\n' '' "$callbacks" throw
check_output 0 $'0\n1\n7\n3\n' '' "$callbacks" exit
check_output 1 '' $'** (ArgumentError) C callback ran on a different thread\n' "$callbacks" thread
check_output 1 $'entered callback\n' $'** (ArgumentError) C callback reentered its own context\n' "$callbacks" reentry
check_output 1 $'0\n' $'** (ArgumentError) C callback result does not fit int64_t\n' "$callbacks" overflow

check_ffi_error "$callback_source" NativeCCallback.bad_arity native 'C callback must resolve to a function of arity 2'
check_ffi_error "$callback_source" NativeCCallback.bad_result native 'C callback must return an Elixir Integer for int64_t'
check_ffi_error "$callback_source" NativeCCallback.missing_context native 'a C callback parameter must be followed by void * context'
check_ffi_error "$callback_source" NativeCCallback.main actor 'scoped C callbacks require a native direct C call'

printf 'C scalars, arrays, structs, handles, and scoped callbacks passed the musl checks\n'
