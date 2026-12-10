#!/usr/bin/env bash
set -uo pipefail

# shellcheck source=tests/cli-helpers.sh
source "$1" || exit
sources=$2
paths=$3
setup networking

compare() {
    local fixture=$1 entry=$2 executable workers
    executable=$(jq -er --arg fixture "$fixture" '.[$fixture].executable' "$paths") || exit
    run 0 elixir -r "$sources/$fixture.ex" -e "$entry()"
    expect_bytes "$stderr" ''
    cp -- "$stdout" beam.out || exit
    for workers in 1 4; do
        run 0 env EXN_WORKER_THREADS="$workers" "$executable"
        expect_bytes "$stderr" ''
        diff -u beam.out "$stdout" || die "$fixture differed with $workers workers"
    done
}

compare passive-tcp NativePassiveTcp.main
compare shared-listener NativeSharedTcpListener.main
compare shutdown-tcp NativeTcpShutdown.main
compare passive-udp NativePassiveUdp.main
compare shared-udp NativeSharedUdp.main

http_server=$(jq -er '."http-loopback".executable' "$paths") || exit
coproc HTTP_SERVER {
    timeout "${test_backstop:-10m}" env EXN_WORKER_THREADS=1 "$http_server" 0 2 2>http-server.err
}
server_pid=${HTTP_SERVER_PID:-}
if [[ -z $server_pid ]] || ! IFS= read -r -t 15 port <&"${HTTP_SERVER[0]}" ||
    [[ ! $port =~ ^[1-9][0-9]*$ ]]; then
    cat http-server.err >&2
    die 'HTTP server did not report a bound port'
fi

request() {
    local path=$1 wanted=$2 socket
    exec {socket}<>"/dev/tcp/127.0.0.1/$port" || die 'HTTP connection failed'
    printf 'GET %s HTTP/1.1\r\n' "$path" >&"$socket" || die 'HTTP request line failed'
    printf 'Host: localhost\r\n\r\n' >&"$socket" || die 'HTTP header failed'
    timeout 10s cat <&"$socket" >http-reply || die 'HTTP response did not finish'
    exec {socket}>&-
    expect_bytes http-reply "$wanted"
}
request / $'HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 3\r\nConnection: close\r\n\r\nok\n'
request /missing $'HTTP/1.1 404 Not Found\r\nContent-Type: text/plain\r\nContent-Length: 10\r\nConnection: close\r\n\r\nnot found\n'
wait "$server_pid" || { cat http-server.err >&2; die 'HTTP server failed'; }
expect_bytes http-server.err ''

run 0 exn emit-rust "$sources/shared-listener.ex" --actor \
    --entry NativeSharedTcpListener.unrelated/0 --out-dir pruned
jq -e '.dependencies == ["tokio"] and (.capabilities | has("tcp") | not)' \
    pruned/reachability.json >/dev/null || die 'unreached TCP changed actor dependencies'
if grep -Eq '^name = "(socket2|mio)"' pruned/Cargo.lock ||
    grep -Eq 'mod (tcp|udp)_runtime \{' pruned/src/main.rs; then
    die 'unreached TCP code or dependencies reached the actor package'
fi

run 1 exn check "$sources/passive-tcp.ex" --native --entry NativePassiveTcp.main/0 --diagnostics json
last_diagnostic EXN-TARGET 'gen_tcp.listen/2 requires the actor target; build with --actor'
run 1 exn check "$sources/passive-udp.ex" --native --entry NativePassiveUdp.main/0 --diagnostics json
last_diagnostic EXN-TARGET 'gen_udp.open/2 requires the actor target; build with --actor'
printf 'Passive IPv4 TCP and UDP behavior matched pinned Elixir with one and four actor workers\n'
