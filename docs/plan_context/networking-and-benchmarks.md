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
Five runs of a local probe on OTP 28.5.0.8 returned `{:error, :timeout}` for
an empty nonblocking accept. A fixed-length receive timed out and retained
its partial bytes for the next receive. In the tested half-close sequence the
pending short read returned `{:error, :closed}`, then the next read returned
`{:error, :enotconn}`. Repeated close returned `:ok`. Extend the probes to
separate the receive length, shutdown, and close ordering cases.

UDP can use the same reachability boundary with its own socket type. Start
with `:gen_udp.open/2`, `send/4`, `recv/2,3`, and `close/1`. Compare empty
receive, source address and port, binary payload, and datagram boundaries.
The pinned `inet` backend preserved a four-byte datagram on `recv/3` with a
length argument of two in the loopback probe. [Pinned OTP UDP source](https://github.com/erlang/otp/blob/OTP-28.5.0.8/lib/kernel/src/gen_udp.erl)

The actor runtime already selects Tokio features for scheduling, timers, and
mailboxes. Add the I/O driver and `net` features only for reachable socket
calls. Keep the native target diagnostic for suspending operations and verify
that actor applications without sockets omit networking dependencies. Test
that waiting on a socket leaves other actors free to run. [Tokio 1.48 UDP socket](https://docs.rs/tokio/1.48.0/tokio/net/struct.UdpSocket.html)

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
