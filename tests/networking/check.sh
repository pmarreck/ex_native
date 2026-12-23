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
compare reuseaddr-tcp NativeTcpReuseaddr.main
# The VM logs every payload it refuses to send, for UDP too.
compare iodata-tcp 'Logger.configure(level: :none); NativeTcpIodata.main'
compare ipv6-tcp NativeTcpIpv6.main
compare passive-udp NativePassiveUdp.main
compare shared-udp NativeSharedUdp.main
compare ipv6-udp 'Logger.configure(level: :none); NativeUdpIpv6.main'
compare inet-dns NativeInetDns.main
# Payloads that are not iodata make the VM log here too.
compare host-names 'Logger.configure(level: :none); NativeHostNames.main'
compare socket-owner NativeSocketOwner.main
compare socket-options NativeSocketOptions.main
compare socket-buffers NativeSocketBuffers.main
compare socket-endings NativeSocketEndings.main
compare active-tcp NativeActiveTcp.main
compare active-owner NativeActiveOwner.main
compare active-udp NativeActiveUdp.main
compare tcp-packet NativeTcpPacket.main
compare tcp-lines NativeTcpLines.main
compare inet-stats NativeInetStats.main
compare file-sendfile NativeFileSendfile.main
compare send-queue NativeSendQueue.main
compare reset-race NativeResetRace.main
# The calls that do no I/O need no actors.
compare_native() {
    local fixture=$1 executable
    compare "$@"
    executable=$(jq -er --arg fixture "$fixture-native" '.[$fixture].executable' "$paths") || exit
    run 0 "$executable"
    expect_bytes "$stderr" ''
    diff -u beam.out "$stdout" || die "$fixture differed on the native target"
}

compare http-server NativeHttpServer.main
# The packet types that only the program knows and that it does not have.
tcp_lines=$(jq -er '."tcp-lines".executable' "$paths") || exit
no_http='native sockets do not decode HTTP; receive raw bytes with packet: :raw and take them apart with :erlang.decode_packet/3'
packet_types='the :packet option of a native socket may be :raw, :line, 0, 1, 2 or 4'
run 1 env PACKET_TYPE=http "$tcp_lines"
expect_bytes "$stderr" "error[EXN-ACTOR-UNSUPPORTED]: $no_http"$'\n'
run 1 env PACKET_TYPE=asn1 "$tcp_lines"
expect_bytes "$stderr" "error[EXN-ACTOR-UNSUPPORTED]: $packet_types"$'\n'
compare_native inet-text NativeInetText.main
compare_native inet-errors NativeInetErrors.main
compare_native decode-packet NativeDecodePacket.main
compare_native decode-http NativeDecodeHttp.main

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

# A program that ends right after a large send still sends all of it, to a peer
# that reads only later.
send_queue_ends=$(jq -er '."send-queue-ends".executable' "$paths") || exit
for workers in 1 4; do
    coproc SENDER {
        timeout "${test_backstop:-10m}" env EXN_WORKER_THREADS="$workers" "$send_queue_ends" 2>send-queue.err
    }
    sender_pid=${SENDER_PID:-}
    [[ -n $sender_pid ]] && IFS= read -r -t 15 sender_port <&"${SENDER[0]}" ||
        die 'the program that ends after a send did not report a port'
    exec {peer}<>"/dev/tcp/127.0.0.1/$sender_port" || die 'connection to the ending program failed'
    IFS= read -r -t 15 sent <&"${SENDER[0]}" || die 'the large send did not return before the peer read'
    [[ $sent == :ok ]] || die "the large send returned $sent"
    received=$(timeout 60s head -c 20000001 <&"$peer" | wc -c)
    exec {peer}>&-
    [[ $received == 20000000 ]] || die "the peer of a program that ended after a send got $received bytes"
    wait "$sender_pid" || die 'the program that ends after a send failed'
    expect_bytes send-queue.err ''
done

# A peer that never reads does not keep a program that has ended for good. The
# default limit has a unit test. Exits print nothing else.
stuck_peer() {
    local limit=$1 status=0 port in peer
    coproc SENDER {
        timeout "${test_backstop:-10m}" env EXN_EXIT_FLUSH_TIMEOUT_MS="$limit" "$send_queue_ends" 2>send-queue.err
    }
    local pid=$SENDER_PID
    exec {in}<&"${SENDER[0]}"
    IFS= read -r -t 15 port <&"$in" || die 'the program with a stuck peer did not report a port'
    exec {peer}<>"/dev/tcp/127.0.0.1/$port" || die 'connection of the stuck peer failed'
    wait "$pid" || status=$?
    exec {in}<&- {peer}>&-
    ((status == 0)) || die "the program with a stuck peer exited with $status"
}
for limit in 0 300; do
    stuck_peer "$limit"
    expect_bytes send-queue.err "warning: 1 connection(s) did not take all that the program had sent within $limit ms (EXN_EXIT_FLUSH_TIMEOUT_MS)"$'\n'
done
run 1 env EXN_EXIT_FLUSH_TIMEOUT_MS=soon "$send_queue_ends"
expect_bytes "$stdout" ''
expect_bytes "$stderr" 'EXN_EXIT_FLUSH_TIMEOUT_MS requires a number of milliseconds or infinity'$'\n'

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
    grep -Eq 'mod (tcp|udp|inet|socket|decode_packet)_runtime \{' pruned/src/main.rs; then
    die 'unreached network code or dependencies reached the actor package'
fi

run 0 exn emit-rust "$sources/inet-dns.ex" --actor --entry NativeInetDns.lookup_only/0 --out-dir lookup
jq -e '.dependencies == ["tokio"] and (.capabilities | has("tcp") or has("udp") | not)' \
    lookup/reachability.json >/dev/null || die 'looking up a host changed actor dependencies'

# Only a program that makes a socket active has the code and the messages.
run 0 exn emit-rust "$sources/passive-tcp.ex" --actor --entry NativePassiveTcp.main/0 --out-dir passive
jq -e '.capabilities | has("tcp") and (has("active-sockets") | not)' passive/reachability.json >/dev/null ||
    die 'passive TCP has the capability of active sockets'
if grep -Eq 'enum Statistic|"recv_oct"' passive/src/main.rs; then
    die 'unreached socket statistics reached a passive package'
fi
if grep -Eq 'fn send_file|move_part' passive/src/main.rs || grep -q '^default = .*"send-file"' passive/Cargo.toml; then
    die 'unreached code that sends files reached a passive package'
fi
# A file that a program sends by its name needs no handle.
run 0 exn emit-rust "$sources/file-sendfile.ex" --actor --entry NativeFileSendfile.name_only/0 --out-dir send-name
jq -e '.dependencies == ["tokio", "socket2"] and (.capabilities | has("send-file") and (has("raw-file") | not))' \
    send-name/reachability.json >/dev/null || die 'sending a file by its name needs more than a socket'
if grep -Eq 'SocketMessages|TcpEvent|"tcp_closed"' passive/src/main.rs ||
    grep -Eq '^default = .*"active-sockets"' passive/Cargo.toml; then
    die 'unreached code of active sockets reached a passive package'
fi

for text in parse format; do
    run 0 exn emit-rust "$sources/inet-text.ex" --native --entry "NativeInetText.${text}_only/0" --out-dir "$text"
    jq -e '.dependencies == []' "$text/reachability.json" >/dev/null || die "inet $text calls added dependencies"
done
if grep -Eq 'mod inet_(format_)?runtime \{' parse/src/main.rs ||
    grep -Eq 'mod inet_(parse_)?runtime \{' format/src/main.rs; then
    die 'unreached address code reached a native package'
fi

# The text of an error and the name of the system need nothing of the network.
for call in error name; do
    run 0 exn emit-rust "$sources/inet-errors.ex" --native --entry "NativeInetErrors.${call}_only/0" --out-dir "inet-$call"
    jq -e '.dependencies == []' "inet-$call/reachability.json" >/dev/null || die "the inet $call call added dependencies"
done
if grep -q 'mod host_name_runtime {' inet-error/src/main.rs ||
    grep -q 'unknown POSIX error' inet-name/src/main.rs ||
    grep -Eq 'mod (tcp|udp|inet|socket)_runtime \{' inet-{error,name}/src/main.rs; then
    die 'unreached code reached a native package'
fi

# The packet type decides which code and which types a call needs.
for call in decode-packet:NativeDecodePacket.{line,length}_only decode-http:NativeDecodeHttp.header_only; do
    fixture=${call%:*} entry=${call#*:}
    run 0 exn emit-rust "$sources/$fixture.ex" --native --entry "$entry/0" --out-dir "$entry"
    jq -e '.dependencies == []' "$entry/reachability.json" >/dev/null || die "$entry added dependencies"
done
if grep -Eq 'mod decode_packet_http_runtime \{|"http_' NativeDecodePacket.{line,length}_only/src/main.rs ||
    grep -Eq '"http_(request|response)", ' NativeDecodeHttp.header_only/src/main.rs; then
    die 'a call has code for packets that it cannot find'
fi

run 1 exn check "$sources/passive-tcp.ex" --native --entry NativePassiveTcp.main/0 --diagnostics json
last_diagnostic EXN-TARGET 'gen_tcp.listen/2 requires the actor target; build with --actor'
run 1 exn check "$sources/passive-udp.ex" --native --entry NativePassiveUdp.main/0 --diagnostics json
last_diagnostic EXN-TARGET 'gen_udp.open/2 requires the actor target; build with --actor'
tcp_options='TCP currently requires the :binary option. Listen accepts an IPv4 :ip option and a literal integer :backlog, and connect a literal integer :line_delimiter. Both calls accept a literal :active of true, false, :once or an integer from -32768 to 32767, a literal boolean :exit_on_close, :keepalive, :nodelay, :reuseaddr, :send_timeout_close or :show_econnreset, a literal integer :buffer, :packet_size, :recbuf or :sndbuf, a literal :linger with a boolean and seconds, a literal :packet of :raw, :line, 0, 1, 2 or 4, and a literal :send_timeout in milliseconds or :infinity.'
udp_options='UDP currently requires a literal :binary option with an optional IPv4 :ip, an optional literal :active of true, false, :once or an integer from -32768 to 32767, an optional literal boolean :reuseaddr and optional literal integers :buffer, :recbuf and :sndbuf'
run 1 exn check "$sources/reuseaddr-tcp.ex" --actor --entry NativeTcpReuseaddr.not_boolean/0 --diagnostics json
last_diagnostic EXN-ACTOR-UNSUPPORTED "$tcp_options"
run 1 exn check "$sources/ipv6-tcp.ex" --actor --entry NativeTcpIpv6.not_boolean/0 --diagnostics json
last_diagnostic EXN-ACTOR-UNSUPPORTED \
    'TCP currently requires the :binary option. Listen accepts an IPv6 :ip option and a literal integer :backlog, and connect a literal integer :line_delimiter. Both calls accept a literal :active of true, false, :once or an integer from -32768 to 32767, a literal boolean :exit_on_close, :keepalive, :nodelay, :reuseaddr, :send_timeout_close or :show_econnreset, a literal integer :buffer, :packet_size, :recbuf or :sndbuf, a literal :linger with a boolean and seconds, a literal :packet of :raw, :line, 0, 1, 2 or 4, and a literal :send_timeout in milliseconds or :infinity.'
run 1 exn check "$sources/ipv6-tcp.ex" --actor --entry NativeTcpIpv6.host_name/0 --diagnostics json
last_diagnostic EXN-TYPE 'expected an IPv6 address as an eight-integer tuple'
run 1 exn check "$sources/ipv6-tcp.ex" --actor --entry NativeTcpIpv6.host_name_without_family/0 --diagnostics json
last_diagnostic EXN-TYPE 'expected an IPv4 address as a four-integer tuple'
run 1 exn check "$sources/ipv6-udp.ex" --actor --entry NativeUdpIpv6.not_boolean/0 --diagnostics json
last_diagnostic EXN-ACTOR-UNSUPPORTED \
    'UDP currently requires a literal :binary option with an optional IPv6 :ip, an optional literal :active of true, false, :once or an integer from -32768 to 32767, an optional literal boolean :reuseaddr and optional literal integers :buffer, :recbuf and :sndbuf'
run 1 exn check "$sources/ipv6-udp.ex" --actor --entry NativeUdpIpv6.host_name/0 --diagnostics json
last_diagnostic EXN-TYPE 'expected an IPv4 address as a four-integer tuple'
run 1 exn check "$sources/ipv6-udp.ex" --actor --entry NativeUdpIpv6.host_name_from_ipv6/0 --diagnostics json
last_diagnostic EXN-TYPE 'expected an IPv6 address as an eight-integer tuple'
run 1 exn check "$sources/inet-dns.ex" --native --entry NativeInetDns.lookup_only/0 --diagnostics json
last_diagnostic EXN-TARGET 'inet.getaddrs/2 requires the actor target; build with --actor'
run 1 exn check "$sources/inet-dns.ex" --actor --entry NativeInetDns.not_a_socket/0 --diagnostics json
last_diagnostic EXN-TYPE 'expected a local TCP or UDP socket'
run 1 exn check "$sources/inet-dns.ex" --actor --entry NativeInetDns.bad_timeout/0 --diagnostics json
last_diagnostic EXN-TYPE 'expected a socket timeout in milliseconds or :infinity'
run 1 exn check "$sources/host-names.ex" --actor --entry NativeHostNames.undecided_family/0 --diagnostics json
last_diagnostic EXN-TYPE 'expected an IPv4 address as a four-integer tuple'
for entry in unknown_mode large_count; do
    run 1 exn check "$sources/active-tcp.ex" --actor --entry "NativeActiveTcp.$entry/0" --diagnostics json
    last_diagnostic EXN-ACTOR-UNSUPPORTED "$tcp_options"
done
for entry in unknown_mode small_count; do
    run 1 exn check "$sources/active-udp.ex" --actor --entry "NativeActiveUdp.$entry/0" --diagnostics json
    last_diagnostic EXN-ACTOR-UNSUPPORTED "$udp_options"
done
run 1 exn check "$sources/socket-options.ex" --actor --entry NativeSocketOptions.negative_timeout/0 --diagnostics json
last_diagnostic EXN-ACTOR-UNSUPPORTED "$tcp_options"
for entry in backlog_name backlog_client linger_number size_name; do
    run 1 exn check "$sources/socket-buffers.ex" --actor --entry "NativeSocketBuffers.$entry/0" --diagnostics json
    last_diagnostic EXN-ACTOR-UNSUPPORTED "$tcp_options"
done
for entry in linger_packets exit_packets; do
    run 1 exn check "$sources/socket-buffers.ex" --actor --entry "NativeSocketBuffers.$entry/0" --diagnostics json
    last_diagnostic EXN-ACTOR-UNSUPPORTED "$udp_options"
done
for entry in other_packet negative_size; do
    run 1 exn check "$sources/tcp-packet.ex" --actor --entry "NativeTcpPacket.$entry/0" --diagnostics json
    last_diagnostic EXN-ACTOR-UNSUPPORTED "$tcp_options"
done
for entry in http_client http_listener; do
    run 1 exn check "$sources/tcp-packet.ex" --actor --entry "NativeTcpPacket.$entry/0" --diagnostics json
    last_diagnostic EXN-ACTOR-UNSUPPORTED "$no_http"
done
run 1 exn check "$sources/tcp-packet.ex" --actor --entry NativeTcpPacket.asn1_packet/0 --diagnostics json
last_diagnostic EXN-ACTOR-UNSUPPORTED "$packet_types"
# OTP exits for a listener with a :line_delimiter.
for entry in delimited_listener named_delimiter; do
    run 1 exn check "$sources/tcp-lines.ex" --actor --entry "NativeTcpLines.$entry/0" --diagnostics json
    last_diagnostic EXN-ACTOR-UNSUPPORTED "$tcp_options"
done
run 1 exn check "$sources/tcp-lines.ex" --actor --entry NativeTcpLines.packet_datagrams/0 --diagnostics json
last_diagnostic EXN-ACTOR-UNSUPPORTED "$udp_options"
run 1 exn check "$sources/tcp-lines.ex" --actor --entry NativeTcpLines.set_http/0 --diagnostics json
last_diagnostic EXN-ACTOR-UNSUPPORTED "$no_http"
run 1 exn check "$sources/socket-options.ex" --actor --entry NativeSocketOptions.set_priority/0 --diagnostics json
last_diagnostic EXN-ACTOR-UNSUPPORTED \
    'inet.setopts/2 requires a literal list of options, which may be :active, :buffer, :exit_on_close, :keepalive, :line_delimiter, :linger, :mode, :nodelay, :packet, :packet_size, :recbuf, :reuseaddr, :send_timeout, :send_timeout_close, :show_econnreset and :sndbuf'
run 1 exn check "$sources/socket-options.ex" --actor --entry NativeSocketOptions.get_priority/0 --diagnostics json
last_diagnostic EXN-ACTOR-UNSUPPORTED \
    'inet.getopts/2 requires a literal list of option names, which may be :active, :buffer, :exit_on_close, :keepalive, :linger, :mode, :nodelay, :packet, :packet_size, :recbuf, :reuseaddr, :send_timeout, :send_timeout_close, :show_econnreset and :sndbuf'
run 1 exn check "$sources/socket-options.ex" --actor --entry NativeSocketOptions.not_a_socket/0 --diagnostics json
last_diagnostic EXN-TYPE 'expected a local TCP or UDP socket'
run 1 exn check "$sources/socket-options.ex" --native --entry NativeSocketOptions.not_a_socket/0 --diagnostics json
last_diagnostic EXN-TARGET 'inet.getopts/2 requires the actor target; build with --actor'
run 1 exn check "$sources/file-sendfile.ex" --actor --entry NativeFileSendfile.not_a_socket/0 --diagnostics json
last_diagnostic EXN-TYPE 'expected a local TCP or UDP socket'
run 1 exn check "$sources/file-sendfile.ex" --native --entry NativeFileSendfile.not_a_socket/0 --diagnostics json
last_diagnostic EXN-TARGET 'file.sendfile/2 requires the actor target; build with --actor'
run 1 exn check "$sources/inet-stats.ex" --actor --entry NativeInetStats.not_a_socket/0 --diagnostics json
last_diagnostic EXN-TYPE 'expected a local TCP or UDP socket'
run 1 exn check "$sources/inet-stats.ex" --native --entry NativeInetStats.names_only/0 --diagnostics json
last_diagnostic EXN-TARGET 'inet.getstat/2 requires the actor target; build with --actor'
for entry in other_type any_type; do
    run 1 exn check "$sources/decode-packet.ex" --native --entry "NativeDecodePacket.$entry/0" --diagnostics json
    last_diagnostic EXN-UNSUPPORTED \
        'erlang.decode_packet/3 currently requires a literal packet type, which may be :raw, :line, :http, :http_bin, :httph, :httph_bin, 0, 1, 2 or 4'
done
run 1 exn check "$sources/socket-owner.ex" --actor --entry NativeSocketOwner.not_a_pid/0 --diagnostics json
last_diagnostic EXN-TYPE 'expected a local PID'
printf 'Passive and active TCP and UDP, socket owners, options and statistics, host names, inet errors, addresses as text over IPv4 and IPv6, packets, sockets that frame them, queue them and send files and an HTTP server matched pinned Elixir with one and four actor workers\n'
