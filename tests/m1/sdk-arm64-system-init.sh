#!/bin/busybox sh
set -eu
/bin/busybox mount -t devtmpfs devtmpfs /dev
exec </dev/console >/dev/console 2>&1
trap '/bin/busybox poweroff -f' EXIT
export PATH=/bin HOME=/home TMPDIR=/tmp LANG=C.UTF-8
export CARGO_NET_OFFLINE=true
mount -t proc proc /proc
test "$(uname -m)" = aarch64
for path in /nix /usr/bin /lib/ld-musl-aarch64.so.1; do
    test ! -e "$path"
done
for tool in nix cc qemu-aarch64 elixir erl mix; do
    if command -v "$tool" >/dev/null; then
        printf 'Unexpected host tool in ARM64 guest: %s\n' "$tool" >&2
        exit 1
    fi
done
ip link set lo up
cd /work
exn='/portable ARM64 SDK/bin/exn'
send_file() {
    test -s "$1"
    sha256sum "$1"
    echo "EXN_BEGIN $1"
    base64 "$1"
    echo "EXN_END $1"
}
case "${EXN_SDK_CHECK:?}" in
    sdk) /fixtures/tls-loopback ;;
    capabilities)
        cp /fixtures/sdk-capabilities.ex .
        "$exn" build sdk-capabilities.ex --native --release --out probe --print-reachability > graph
        ./probe missing > missing
        ./probe present > present
        for file in graph missing present; do
            send_file "$file"
        done
        echo EXN_CAPABILITIES_LINUX_ARM64
        exit 0 ;;
    wasi)
        "$exn" build /fixtures/text.ex --native --release --platform wasm32-wasip1 --out text.wasm
        # Return the guest's actual artifact over the offline serial port.
        # Check its digest before running it on the verification host.
        sha256sum text.wasm
        gzip -c < text.wasm > text.gz
        echo EXN_WASI_BEGIN
        base64 text.gz
        echo EXN_WASI_END
        exit 0 ;;
    jit-gnu)
        "$exn" build /fixtures/jit.ex --native --dynamic --release --warnings-as-errors \
            --entry SdkJit.depth/0 --out jit-gnu
        ./jit-gnu a
        echo EXN_ARM64_GNU_JIT_PASSED
        exit 0 ;;
    release|small|fast|dynamic)
        case "$EXN_SDK_CHECK" in
            release) set -- --release --workers 1 ;;
            small|fast) set -- "--$EXN_SDK_CHECK" --workers 4 ;;
            dynamic) set -- --dynamic --release --workers 4 ;;
        esac
        "$exn" build /fixtures/tls-startup --actor --entry Service.main/0 "$@" --out tls \
            --print-reachability > tls-graph
        ./tls > tls.out
        printf '%s\n' 'TLS ready' 'TLS restarted' > tls.expected
        diff -u tls.expected tls.out
        if test "$EXN_SDK_CHECK" = release; then send_file tls-graph; fi
        printf 'EXN_ARM64_TLS_PASSED %s\n' "$EXN_SDK_CHECK"
        exit 0 ;;
    *) exit 1 ;;
esac
"$exn" --about
"$exn" run /fixtures/macro.ex --native --release -- café > run.out
printf 'café!\n' > run.expected
diff -u run.expected run.out
printf 'ARM64 SDK nested application exec matched expected output\n'
(
    cp /fixtures/cons.ex /fixtures/cons.expected .
    development() { "$@"; }
    clean() { env -i "$@"; }
    # shellcheck source=tests/m4/cons-sdk.sh
    . /fixtures/cons-sdk.sh
)
"$exn" build /fixtures/jit.ex --actor --entry SdkJit.main/0 --release \
    --warnings-as-errors --workers 4 --out jit --print-reachability > jit-graph
subject=$(printf '%032768d' 0 | tr 0 a)
test "${#subject}" = 32768
./jit "$subject" > jit.out
printf '[2080, 2080, 2080, 2080]\nshared JIT matched\n' > jit.expected
diff -u jit.expected jit.out
send_file jit-graph
printf 'ARM64 SDK shared PCRE2 machine code matched in the ARM64 Linux guest\n'
(
    callback_project=/fixtures/callback-traces
    # The guest's work directory shares RAM with the compiler. Record
    # remaining memory after each build, including its retained files.
    development() {
        "$@"
        grep '^MemAvailable:' /proc/meminfo
    }
    clean() { env -i "$@"; }
    read -r started _ < /proc/uptime
    grep '^MemAvailable:' /proc/meminfo
    # shellcheck source=tests/m1/callback-traces-sdk.sh
    . /fixtures/callback-traces-sdk.sh
    read -r finished _ < /proc/uptime
    printf 'ARM64 callback trace guest uptime before and after: %s %s\n' "$started" "$finished"
)
"$exn" build /fixtures/shared.ex --native --dynamic --release --out shared
./shared '/fixtures/library one.so' '/fixtures/library two.so' > shared.out
printf '%s\n' library value 31 32 211 33 2.5 24 54 > shared.expected
diff -u shared.expected shared.out
printf 'ARM64 SDK glibc shared libraries and callback passed in the ARM64 Linux guest\n'
"$exn" build /fixtures/http.ex --actor --release --workers 1 --out http
mkfifo port
./http 0 1 > port &
server=$!
read -r bound_port < port
printf '%s\n' "$bound_port" | grep -Eq '^[1-9][0-9]{0,4}$'
printf 'GET / HTTP/1.1\r\nHost: localhost\r\n\r\n' > request
nc -w 3 127.0.0.1 "$bound_port" < request > response
printf 'HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 3\r\nConnection: close\r\n\r\nok\n' > response.expected
cmp response.expected response
wait "$server"
printf 'ARM64 SDK Cargo build scripts and HTTP loopback passed in the ARM64 Linux guest\n'
read -r elapsed _ < /proc/uptime
printf 'ARM64 SDK guest uptime at completion: %s\n' "$elapsed"
grep '^MemAvailable:' /proc/meminfo
printf 'EXN_ARM64_SYSTEM_PROBE_PASSED\n'
