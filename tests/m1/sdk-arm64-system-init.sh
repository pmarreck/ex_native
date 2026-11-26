#!/bin/busybox sh
set -eu
/bin/busybox mount -t devtmpfs devtmpfs /dev
exec </dev/console >/dev/console 2>&1
trap '/bin/busybox poweroff -f' EXIT
export PATH=/bin HOME=/home TMPDIR=/tmp LANG=C.UTF-8
export ERL_FLAGS='+S 2:2 +SDcpu 1 +SDio 1' ERL_CRASH_DUMP_SECONDS=0 CARGO_NET_OFFLINE=true
mount -t proc proc /proc
test "$(uname -m)" = aarch64
for path in /nix /usr/bin /lib/ld-musl-aarch64.so.1; do
    test ! -e "$path"
done
for tool in nix cc qemu-aarch64; do
    if command -v "$tool" >/dev/null; then
        printf 'Unexpected host tool in ARM64 guest: %s\n' "$tool" >&2
        exit 1
    fi
done
ip link set lo up
cd /work
exn='/portable ARM64 SDK/bin/exn'
"$exn" --about
"$exn" run /fixtures/macro.ex --native --release -- café > run.out
printf 'café!\n' > run.expected
diff -u run.expected run.out
printf 'ARM64 SDK nested application exec matched expected output\n'
"$exn" build /fixtures/http.ex --actor --release --workers 1 --out http
./http 0 1 > port &
server=$!
for _ in $(seq 1 50); do
    if test -s port; then break; fi
    sleep 0.1
done
grep -Eq '^[1-9][0-9]{0,4}$' port
read -r bound_port < port
printf 'GET / HTTP/1.1\r\nHost: localhost\r\n\r\n' > request
nc -w 3 127.0.0.1 "$bound_port" < request > response
printf 'HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 3\r\nConnection: close\r\n\r\nok\n' > response.expected
cmp response.expected response
wait "$server"
printf 'ARM64 SDK Cargo build scripts and HTTP loopback passed in the ARM64 Linux guest\n'
printf 'EXN_ARM64_SYSTEM_PROBE_PASSED\n'
