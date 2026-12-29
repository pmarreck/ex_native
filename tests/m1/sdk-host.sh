#!/usr/bin/env bash
set -uo pipefail

sdk=$1
busybox=$2
fixtures=$3
compiler_notices=$4
scratch=$(mktemp -d -t exnative-sdk-XXXXXXXX) || exit
cleanup() {
    local status=$?
    trap - EXIT
    if [[ -s $scratch/command-seconds ]]; then
        printf 'SDK command wall times, in seconds:\n' >&2
        cat -- "$scratch/command-seconds" >&2
    fi
    if ! rm -rf -- "$scratch"; then
        printf 'ExNative SDK scratch cleanup failed: %s\n' "$scratch" >&2
        exit 1
    fi
    exit "$status"
}
trap cleanup EXIT

fail() {
    printf 'ExNative SDK check failed: %s\n' "$*" >&2
    exit 1
}

# The SDK carries the license notices of every Cargo package its compiler
# is built from.
diff -r -- "$compiler_notices" "$sdk/share/exnative/notices/compiler" ||
    fail "the SDK lacks the compiler's Cargo notices"

mkdir -p -- "$scratch"/{bin,work} || exit
: >"$scratch/bin/busybox" || exit
"$busybox" --list | while IFS= read -r applet; do
    [[ $applet == busybox ]] || ln -s -- busybox "$scratch/bin/$applet" || exit
done || exit

# Every command runs under tests/progress-limit.sh instead of a deadline:
# the SDK's compiler builds release and actor programs here, which takes
# minutes on a busy host. A command ends after 60 s in which it and every
# process it started used no CPU, or at a backstop of 20 minutes, either
# way with a report of its processes. Each command's wall time is reported
# at the end, which shows the backstop's margin. EXN_PROGRESS_LIMIT and
# EXN_CLI_HELPERS name tests/progress-limit.sh and tests/cli-helpers.sh.
inside() {
    local start=$SECONDS status=0 label=$*
    inside_limited "$@" || status=$?
    printf '%s\t%s\n' "$((SECONDS - start))" "${label//$'\n'/ }" >> "$scratch/command-seconds" || exit
    return "$status"
}

inside_limited() {
    bash "${EXN_PROGRESS_LIMIT:?}" "${EXN_CLI_HELPERS:?}" 60 20m bwrap --unshare-all --die-with-parent --clearenv \
        --ro-bind "$scratch/bin" /bin --ro-bind "$busybox" /bin/busybox \
        --ro-bind "$sdk" '/portable SDK' --ro-bind "$fixtures" /fixtures \
        --bind "$scratch/work" /work --chdir /work --dev /dev --proc /proc \
        --tmpfs /tmp --dir /home --setenv HOME /home --setenv PATH /bin \
        --setenv LANG C.UTF-8 "$@"
}

expect() {
    local want=$1
    shift
    if ! inside "$@" >"$scratch/stdout" 2>"$scratch/stderr"; then
        cat "$scratch/stdout" "$scratch/stderr" >&2
        fail "command failed: $*"
    fi
    printf '%s' "$want" >"$scratch/expected" || exit
    cmp -s "$scratch/expected" "$scratch/stdout" || {
        diff -u "$scratch/expected" "$scratch/stdout" >&2
        fail "wrong output: $*"
    }
}

exn='/portable SDK/bin/exn'
printf '%s\n' 'extern crate proc_macro;' '#[proc_macro]' \
    'pub fn identity(input: proc_macro::TokenStream) -> proc_macro::TokenStream { input }' \
    > "$scratch/work/identity.rs" || exit
expect '' '/portable SDK/lib/exnative/rust/bin/rustc' --crate-type proc-macro identity.rs -o macro.so
readelf -d "$scratch/work/macro.so" > "$scratch/macro-libs" || exit
for library in libc.so libgcc_s.so.1; do
    grep -Fq "Shared library: [$library]" "$scratch/macro-libs" || fail "host macro omitted $library"
done
expect '' /bin/sh -c '
    test ! -e /nix && test ! -e /usr/bin &&
    ! command -v elixir && ! command -v erl && ! command -v mix &&
    ! command -v nix && ! command -v cc && ! command -v rust-lld
'
expect '' /bin/sh -s <<'SH'
cp /fixtures/*.ex /fixtures/ffi.a . || exit
find /fixtures/project -type f | while IFS= read -r source_file; do
    install -D -m 644 "$source_file" "project/${source_file#/fixtures/project/}" || exit
done
SH
expect '' "$exn" build project --native --release --out project-native
expect $'41\n' ./project-native
expect $'41\n' "$exn" run project --native --release
expect $'café!\n' "$exn" run macro.ex --native --release -- café
expect '' "$exn" build macro.ex --native --small --out 'macro small'
expect $'café!\n' './macro small' café
expect '' "$exn" build actor.ex --actor --release --workers 2 --out actor
expect $'worker ready\nhellohello\nworker stopped\n' ./actor
expect '' "$exn" build jit.ex --actor --entry SdkJit.main/0 --release --workers 4 --warnings-as-errors --out jit
printf -v repeated '%032768d' 0
expect $'[2080, 2080, 2080, 2080]\nshared JIT matched\n' ./jit "${repeated//0/a}"
expect '' "$exn" build /fixtures/tls-startup --actor --entry Service.main/0 --workers 1 --release --out tls
expect $'TLS ready\nTLS restarted\n' ./tls
for profile in small fast; do
    expect '' "$exn" build /fixtures/tls-startup --actor --entry Service.main/0 --workers 4 "--$profile" --out "tls-$profile"
    expect $'TLS ready\nTLS restarted\n' "./tls-$profile"
done
expect '' "$exn" build http.ex --actor --release --workers 1 --out http
inside ./http 0 0 >"$scratch/http-port" || fail 'SDK TCP application failed'
grep -Eq '^[1-9][0-9]{0,4}$' "$scratch/http-port" || fail 'SDK TCP application did not report a port'
expect '' "$exn" build udp.ex --actor --release --workers 1 --out udp
inside ./udp >"$scratch/udp-out" || fail 'SDK UDP application failed'
grep -Fxq '{:ok, {{127, 0, 0, 1}, true, "bound"}}' "$scratch/udp-out" ||
    fail 'SDK UDP application did not receive its loopback datagram'

cat >"$scratch/work/text.ex" <<'ELIXIR' || exit
defmodule PortableText do
  def main do
    [text] = System.argv()
    IO.puts(Regex.match?(~r/^café/u, text))
    IO.puts(Float.to_string(:math.sqrt(1.5625)))
  end
end
ELIXIR
expect '' "$exn" build text.ex --native --fast --out text
expect $'true\n1.25\n' ./text café🍊
expect '' "$exn" build text.ex --native --release --platform wasm32-wasip1
wasi="$scratch/work/text.wasm"
[[ -f $wasi && ! -L $wasi ]] || fail 'expected a regular WebAssembly file'
[[ $(od -An -tx1 -N8 "$wasi") == ' 00 61 73 6d 01 00 00 00' ]] || fail 'invalid WebAssembly header'
if grep -aqF '/nix/store/' "$wasi"; then fail 'store path in WASI application'; fi
printf '%s' $'true\n1.25\n' >"$scratch/wasi-expected"
wasmtime run "$wasi" café🍊 >"$scratch/wasi-actual" || fail 'SDK WASI application failed'
diff -u "$scratch/wasi-expected" "$scratch/wasi-actual" || fail 'wrong SDK WASI application output'

expect '' "$exn" build ffi.ex --native --release --link-static ffi.a --out ffi
inside /fixtures/ffi-oracle >"$scratch/ffi-expected" || exit
inside ./ffi >"$scratch/ffi-actual" || fail 'static FFI executable failed'
diff -u "$scratch/ffi-expected" "$scratch/ffi-actual" || fail 'static FFI output differs from C'

for application in 'macro small' actor jit tls tls-small tls-fast http udp text ffi; do
    path="$scratch/work/$application"
    [[ -f $path && ! -L $path && -x $path ]] || fail "expected an executable at $application"
    readelf -l "$path" >"$scratch/program-headers" || exit
    readelf -d "$path" >"$scratch/dynamic-section" || exit
    if grep -Eq 'INTERP|NEEDED|RPATH|RUNPATH' "$scratch/program-headers" "$scratch/dynamic-section"; then
        fail "unexpected dynamic dependency in $application"
    fi
    if grep -aqF '/nix/store/' "$path"; then
        fail "store path in $application"
    fi
done
printf 'Relocated SDK compiled native and actor executables without Nix or its store\n'
