# Networking and benchmark work

## Socket compatibility

The first TCP slice should let an actor serve HTTP over passive binary
sockets. Cover `:gen_tcp.listen/2`, `accept/1,2`, `connect/3,4`, `recv/2,3`,
`send/2`, `shutdown/2`, `close/1`, and `:inet.port/1`. Start with raw packet
mode, IP addresses, port zero, finite timeouts, and `:infinity`. Socket API
results and errors should retain their Elixir tuple and atom shapes. Active
mailbox delivery, ownership transfer, DNS, and packet modes need their own
compatibility checks. [Pinned OTP TCP source](https://github.com/erlang/otp/blob/OTP-28.5.0.8/lib/kernel/src/gen_tcp.erl)

Use pinned Elixir with ephemeral loopback ports as the differential oracle.
The actor networking adapters and their one-worker and four-worker tests cover
IPv4 and IPv6 passive and active (`true`, `:once`, `N`, `false`) TCP and UDP
sockets, `reuseaddr`, iodata sends, socket ownership transfer
(`controlling_process/2`), `:inet` address inspection/parsing/formatting
(`sockname/1`, `peername/1`, `port/1`, `getaddr/2,3`, `getaddrs/2,3`,
`parse_*address/1`, `ntoa/1`, `gethostname/0`, `format_error/1`), hostname
connect/send, socket options (`setopts/2`, `getopts/2`, `nodelay`, `keepalive`,
`send_timeout`, `send_timeout_close`, `show_econnreset`, `buffer`, `sndbuf`,
`recbuf`, `linger`, `backlog`, `exit_on_close`), `:inet.getstat/1,2`,
`:erlang.decode_packet/3` (`:raw`, `0`, `1`, `2`, `4`, `:line`, `:http`,
`:http_bin`, `:httph`, `:httph_bin`), TCP `:packet` / `:packet_size` /
`:line_delimiter` framing, `:file.sendfile/2,5` (Linux kernel `sendfile` via
`socket2` with positional fallback elsewhere), and an active-socket HTTP/1.1
mini-server fixture. TLS (`:ssl`), WebSockets, and full Phoenix compatibility
remain open. [Networking fixtures](../../tests/networking)

As in OTP, `send/2` returns `:ok` once a connection has accepted the data, which
may be before the system has taken all of it. A task sends the rest. While 8 KiB
or more are left, the next sender waits, and only that wait can time out. A close
waits for the rest too, for up to three minutes, or five seconds if the peer takes
nothing. After that, or when the owner exits, the rest still goes out.

A program that ends waits for its connections to take what is left. OTP waits
without a limit, so a peer that never reads keeps it from ending. A native program
gives up after ten seconds and says so on standard error.
`EXN_EXIT_FLUSH_TIMEOUT_MS` sets another limit in milliseconds. Zero does not
wait at all, and `infinity` waits as OTP does. While a socket that the program
has closed still sends, `:inet.port/1` returns `:einval`, where OTP still knows
the port. [Send queue fixture](../../tests/networking/send-queue.ex)

Passive raw IPv4 UDP supports `:gen_udp.open/2`, `send/4`, `recv/2,3`,
`close/1`, and `:inet.port/1` on the actor target. Reads report the source
address and port and preserve empty packets and datagram boundaries. The
pinned `inet` backend ignores the requested receive length and uses a
9,216-byte buffer. Linux truncates a larger datagram to that size. The
Windows backend consumes it and returns `{:error, :emsgsize}`.
Tests compare empty and finite waits, queued
packets, invalid lengths and timeouts, and owner-exit cleanup. A fixture sends
the socket itself in a tagged mailbox message. [UDP fixtures](../../tests/networking)
[Pinned OTP UDP source](https://github.com/erlang/otp/blob/OTP-28.5.0.8/lib/kernel/src/gen_udp.erl)

Reached TCP or UDP calls enable Tokio's I/O driver and `net` feature. The actor
pruning check confirms that an unreachable TCP function adds no networking
dependencies. The shared listener fixture checks that a pending accept leaves
another actor free to run. Native builds diagnose the actor-only operations.
[Tokio 1.48 UDP socket](https://docs.rs/tokio/1.48.0/tokio/net/struct.UdpSocket.html)

## Phoenix comparison

Use a Phoenix endpoint with a pinned HTTP adapter and an equivalent ExNative
endpoint. Match HTTP version, keep-alive behavior, status, response body,
request and connection limits, client concurrency, and server CPU affinity.
Record requests per second, p50 and p99 latency, failed responses, and
startup separately. Identify framework and protocol features each endpoint
exercises. [Phoenix endpoint](https://phoenix.hexdocs.pm/Phoenix.Endpoint.html) · [Bandit server](https://bandit.hexdocs.pm/Bandit.html)

## Optimization after scoped compatibility

The reference run identifies three hotspots. These are starting points for
profiling the existing workloads with the same checksums and CPU affinity:

- `:binary.match/2,3`, `:binary.matches/2,3`, `:binary.split/2,3`, and
  `:binary.replace/3,4` now lower through `:exnative_bif.binary_first_match/4`
  to a pure safe Rust byte-slice searcher (Crochemore-Perrin Two-Way with
  vector-skip first-byte scans for single needles and a 256-bit stack bitmap
  for multi-needle earliest-longest matches, zero `unsafe`, zero heap
  allocations for 1 to 8 needles). On 50,000 4 KiB HTTP-header single-needle
  searches, 50,000 multi-needle searches, and 10,000 periodic searches
  (440 MB scanned total), the `--release` native binary matched BEAM output
  in 0.376 s total CPU (0.375 s user, 0.001 s sys) versus 8.679 s total CPU
  (5.716 s user, 2.963 s sys) for precompiled BEAM.
- With `[:global]`, these functions and `String.replace/3,4` get all matches from one
  call (`runtime/binary_search.rs`), which also makes the parts or the new binary
  (`runtime/binary_cut.rs`). Before, there was a call for each match. The search was
  linear, but took only 5% of the instructions. Most of the others were for the result of
  each call, for lists that were built and then reversed, and for `malloc`. Millions of
  instructions in user mode for 160,000 matches in 960 kB, without the start of the
  program:

  | Function | Before, `--release` | Now | Before, `--fast` | Now | BEAM |
  |---|---:|---:|---:|---:|---:|
  | `:binary.matches/2` | 227 | 121 | 104 | 46 | 55 |
  | `:binary.matches/2`, 2 patterns, 320,000 matches | 526 | 288 | 272 | 139 | 107 |
  | `:binary.split/3` | 433 | 83 | 224 | 45 | 58 |
  | `:binary.replace/4` | 644 | 35 | 339 | 30 | 292 |
  | `String.replace/3` | 644 | 35 | 339 | 30 | 215 |

  A function as the replacement, and `insert_replaced`, still take a step for each match.
- Prime counting emits tagged integer operations for multiplication,
  remainder, and comparison in the trial division loop. Measure the cost of
  small-integer checks, promotion branches, and division in optimized code.
- Fixed-width record decoding emits a view for each field and a binary slice
  for the remaining records. Measure bit extraction and slice ownership
  separately. Look for fixed-width byte loads and a reusable cursor in the
  optimized code before choosing a change.
- Mailbox round trips are near parity with one worker in the reference run.
  With twelve workers they take substantially longer. Profile cross-thread
  wakeups, queue operations, and scheduling before choosing a change.

The generated Rust gives candidate explanations. CPU and scheduler profiles
are needed to establish the costs. Use the existing benchmark suite and repeat
single-worker and multi-worker measurements for changes. [Reference run](../../benchmarks/README.md)
