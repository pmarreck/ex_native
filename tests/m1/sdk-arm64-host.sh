#!/usr/bin/env bash
# The quoted shell variables below belong to the mounted launchers.
# shellcheck disable=SC2016
set -euo pipefail

sdk=$1
qemu=$2
busybox=$3
fixtures=$4
mode=${5:-profiles}
# The SDK carries the license notices of every Cargo package its compiler
# is built from, which EXN_COMPILER_NOTICES names.
diff -r -- "${EXN_COMPILER_NOTICES:?}" "$sdk/share/exnative/notices/compiler"
scratch=$(mktemp -d -t exnative-arm64-sdk-XXXXXXXX)
cleanup() {
    local status=$?
    if [[ -s $scratch/command-seconds ]]; then
        printf 'ARM64 SDK command wall times, in seconds:\n' >&2
        cat -- "$scratch/command-seconds" >&2
    fi
    if (( status == 0 )); then
        rm -rf -- "$scratch"
    else
        printf 'ARM64 SDK failure evidence in %s\n' "$scratch" >&2
    fi
}
trap cleanup EXIT
mount='/portable ARM64 SDK'
runner=/test/qemu-aarch64
printf 'ARM64 SDK probe workspace %s\n' "$scratch"

fail() {
    printf 'ARM64 SDK check failed: %s\n' "$*" >&2
    exit 1
}

mkdir -p "$scratch/bin" "$scratch/work"
: >"$scratch/bin/busybox"
"$busybox" --list | while IFS= read -r applet; do
    [[ $applet == busybox ]] || ln -s -- busybox "$scratch/bin/$applet"
done

# Keep the supplied SDK read-only. Only the probe overlays shell launchers
# that must run nested ARM ELF programs explicitly on an x86-64 kernel.
launchers=()
while IFS= read -r -d '' tool; do
    launcher=${tool%.upstream}
    relative=${launcher#"$sdk/"}
    shims="$scratch/shims/$relative"
    mkdir -p -- "${shims%/*}"
    grep -Fq 'exec "$root/lib/libc.so"' "$launcher"
    sed 's@^exec "\$root/lib/libc.so"@exec /test/qemu-aarch64 "$root/lib/libc.so"@' "$launcher" >"$shims"
    chmod u+x "$shims"
    launchers+=(--ro-bind "$shims" "$mount/$relative")
done < <(find "$sdk/lib/exnative/rust" -type f -name '*.upstream' -print0)
(( ${#launchers[@]} > 0 ))

# Every command runs under tests/progress-limit.sh instead of a deadline:
# the SDK's compiler, and the Rust tools it starts, run under
# qemu-user here, and at a load average near 180 a healthy release build
# ran out the 240 s it had. A command ends after 60 s in which it and every
# process it started used no CPU, or at a backstop of an hour (the actor's
# release build took 225 s at a load of 23), either way with a report of
# its processes. Each command's wall time is reported
# at the end, which shows the backstop's margin. EXN_PROGRESS_LIMIT and
# EXN_CLI_HELPERS name tests/progress-limit.sh and tests/cli-helpers.sh.
inside() {
    local start=$SECONDS status=0 label=$*
    label=${label#"$runner "}
    # The depth control passes a 32 KiB subject. Keep timing logs readable.
    if (( ${#label} > 256 )); then label="${label:0:253}..."; fi
    inside_limited "$@" || status=$?
    printf '%s\t%s\n' "$((SECONDS - start))" "${label//$'\n'/ }" >> "$scratch/command-seconds"
    return "$status"
}

inside_limited() {
    bash "${EXN_PROGRESS_LIMIT:?}" "${EXN_CLI_HELPERS:?}" 60 60m bwrap --unshare-all --die-with-parent --clearenv --tmpfs / \
        --ro-bind "$scratch/bin" /bin --ro-bind "$busybox" /bin/busybox \
        --ro-bind "$sdk" "$mount" "${launchers[@]}" --ro-bind "$fixtures" /fixtures \
        --ro-bind "$qemu" "$runner" \
        --bind "$scratch/work" /work --chdir /work \
        --dev /dev --proc /proc --tmpfs /tmp --dir /home \
        --setenv HOME /home --setenv PATH /bin --setenv TMPDIR /tmp \
        --setenv LANG C.UTF-8 \
        --setenv QEMU_GUEST_BASE 0x2000000000 \
        --setenv CARGO_NET_OFFLINE true "$@"
}

expect() {
    local expected=$1
    shift
    if ! inside "$@" >"$scratch/stdout" 2>"$scratch/stderr"; then
        cat "$scratch/stdout" "$scratch/stderr" >&2
        fail "command failed: $*"
    fi
    printf '%s' "$expected" >"$scratch/expected"
    if ! diff -u "$scratch/expected" "$scratch/stdout"; then
        fail "unexpected stdout: $*"
    fi
}

static_elf() {
    local file=$1 header dynamic
    header=$(readelf -hlW "$file")
    dynamic=$(readelf -dW "$file")
    [[ $header == *AArch64* && $header != *INTERP* ]] ||
        fail "expected a static AArch64 ELF: $file"
    [[ $dynamic != *NEEDED* && $dynamic != *RPATH* && $dynamic != *RUNPATH* ]] ||
        fail "unexpected dynamic dependencies: $file"
    if grep -aqF /nix/store/ "$file"; then fail "store path in $file"; fi
}

build_actor() {
    printf '%s\n' 'Building and running the offline actor example'
    inside "$runner" "$exn" build /fixtures/actor.ex --actor --release --workers 1 --out actor
    static_elf "$scratch/work/actor"
    expect $'worker ready\nhellohello\nworker stopped\n' "$runner" ./actor
}

exn="$mount/bin/exn"
static_elf "$sdk/bin/exn"
expect '' /bin/sh -c '
    test ! -e /nix && test ! -e /usr/bin &&
    test ! -e /lib/ld-musl-aarch64.so.1 &&
    ! command -v elixir && ! command -v erl && ! command -v mix &&
    ! command -v nix && ! command -v cc && ! command -v rust-lld &&
    ! command -v qemu-aarch64
'
inside "$runner" "$exn" --about >"$scratch/about"
grep -F 'PF=linux-arm64 VARIANT=musl' "$scratch/about"
inside "$runner" "$exn" version --verbose >"$scratch/version"
grep -F 'aarch64-unknown-linux-musl' "$scratch/version"

if [[ $mode == limits ]]; then
    printf '%s\n' 'Checking nested process execution under user-mode QEMU'
    if inside "$runner" "$exn" run /fixtures/macro.ex --native --release -- café \
        >"$scratch/run.stdout" 2>"$scratch/run.stderr"; then
        [[ $(cat "$scratch/run.stdout") == 'café!' ]] || fail 'incorrect exn run output'
        printf '%s\n' 'The host kernel handled the nested application exec.'
    else
        grep -E 'cannot start generated application.*Exec format error' "$scratch/run.stderr" ||
            fail 'unexpected exn run failure'
    fi

    printf '%s\n' 'Checking the Cargo build-script execution boundary'
    if inside "$runner" "$exn" build /fixtures/http.ex --actor --release --out http \
        >"$scratch/http.stdout" 2>"$scratch/http.stderr"; then
        static_elf "$scratch/work/http"
        printf '%s\n' 'The host kernel handled the nested Cargo build-script exec.'
    else
        if ! grep -E 'build[-_]script[-_]build' "$scratch/http.stderr" ||
            ! grep -F 'Exec format error' "$scratch/http.stderr"; then
            cat "$scratch/http.stderr" >&2
            fail 'unexpected failure before nested Cargo script execution'
        fi
    fi
    exit
fi
if [[ $mode == actor ]]; then
    build_actor
    exit
fi
[[ $mode == profiles ]] || fail "unknown test selection $mode"

printf '%s\n' 'Checking a source macro with the emulated SDK'
inside "$runner" "$exn" check /fixtures/nif-macro.ex --native

printf '%s\n' 'Building and running an optimized static AArch64 executable'
inside "$runner" "$exn" build /fixtures/nif-macro.ex --native --release --out macro
static_elf "$scratch/work/macro"
unicode='café🍊'
digest=$(printf '%s' "$unicode" | sha256sum)
expect "$unicode|${digest%% *}"$'\n' "$runner" ./macro

printf '%s\n' 'Building and running the small profile with the staged sysroot'
inside "$runner" "$exn" build /fixtures/macro.ex --native --small --out 'macro small'
static_elf "$scratch/work/macro small"
expect $'café!\n' "$runner" './macro small' café

cat >"$scratch/work/text.ex" <<'ELIXIR'
defmodule PortableArm64Text do
  def main do
    [text] = System.argv()
    IO.puts(Regex.match?(~r/^café/u, text))
    IO.puts(Float.to_string(1.25))
  end
end
ELIXIR
printf '%s\n' 'Building and running the fast profile with PCRE2, OTP Ryu and mimalloc'
inside "$runner" "$exn" build text.ex --native --fast --out text
static_elf "$scratch/work/text"
expect $'true\n1.25\n' "$runner" ./text café🍊

printf '%s\n' 'Building WASI offline and comparing it with the ARM64 application'
inside "$runner" "$exn" build text.ex --native --release --platform wasm32-wasip1 --out text.wasm
wasmtime run "$scratch/work/text.wasm" café🍊 > "$scratch/wasi.out"
printf 'true\n1.25\n' | diff -u - "$scratch/wasi.out"
if grep -aqF /nix/store/ "$scratch/work/text.wasm"; then fail 'store path in WASI application'; fi

printf '%s\n' 'Linking glibc applications against the bundled ARM64 ABI'
inside "$runner" "$exn" build /fixtures/shared.ex --native --dynamic --release --out shared
inside "$runner" "$exn" build /fixtures/jit.ex --native --dynamic --release --warnings-as-errors \
    --entry SdkJit.depth/0 --out jit-gnu
for app in shared jit-gnu; do
    readelf -hlWd "$scratch/work/$app" > "$scratch/$app.elf"
    grep -F 'AArch64' "$scratch/$app.elf"
    grep -F 'Requesting program interpreter: /lib/ld-linux-aarch64.so.1' "$scratch/$app.elf"
    grep -F 'Shared library: [libc.so.6]' "$scratch/$app.elf"
    if grep -E 'RPATH|RUNPATH' "$scratch/$app.elf" || grep -aqF /nix/store/ "$scratch/work/$app"; then
        fail "host-dependent path in $app"
    fi
done
expect $'library\nvalue\n31\n32\n211\n33\n2.5\n24\n54\n' "$runner" -L /fixtures ./shared \
    '/fixtures/library one.so' '/fixtures/library two.so'
expect '' "$runner" -L /fixtures ./jit-gnu a

printf '%s\n' 'Building and running shared PCRE2 machine code'
inside "$runner" "$exn" build /fixtures/jit.ex --actor --entry SdkJit.main/0 \
    --warnings-as-errors --workers 4 --release --out jit
static_elf "$scratch/work/jit"
printf -v repeated '%032768d' 0
expect $'shared JIT matched\n' "$runner" ./jit "${repeated//0/a}"

build_actor

printf '%s\n' 'The unmodified SDK compiler built and ran static AArch64 output via the explicit emulator.'
