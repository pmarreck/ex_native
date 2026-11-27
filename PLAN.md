# PLAN

See [completed work](docs/PLAN_LOG.md) and [the compatibility matrix](docs/compatibility.md).

## M11

- [ ] Verify the full acceptance matrix on each claimed platform and prepare the release evidence, runnable examples, and license report (on hold at owner request, 2026-11-26).

## Future framework compatibility

- [ ] Compile and deploy a full Phoenix application, including a LiveView example, embedded templates, framework runtime dependencies, and packaged assets, with differential application tests and representative benchmarks (context: docs/plan_context/phoenix-application.md).
- [ ] Translate Erlang abstract code from captured dependencies and OTP modules into the native exchange format, keeping native implementations only for BEAM built-in functions (owner decision 2026-11-27; context: docs/plan_context/phoenix-application.md).
- [ ] Qualify IPv6 TCP/UDP, DNS, TLS, HTTP/WebSockets, Plug/session behavior, and real Ecto/PostgreSQL integration for the Phoenix application; inventory other database adapters and development tooling gaps (context: docs/plan_context/phoenix-application.md).

## Future build performance

- [ ] Measure cold and cached compilation costs and parallel build scaling, including Cargo jobs and Rust code-generation/LTO settings, while checking runtime speed and executable size tradeoffs.

## Future runtime performance

- [ ] Profile the remaining BEAM advantage in binary decoding, literal dispatch, and append/checksum workloads; investigate borrowed match cursors and batched field loads with varying payloads and preserved error/arithmetic behavior (context: benchmarks/README.md).
- [ ] Raise runtime performance beyond pinned Elixir with math and binary handling first, then list operations and deeply nested map access and updates, each with matched BEAM benchmarks and differential correctness evidence (owner request 2026-11-27; in progress on branch runtime-optimization).

## Platform delivery

- [ ] Qualify `exn` delivery on Windows ARM64 with the pinned OTP frontend, hosted application builds, and a Windows ARM64 verifier (on hold at owner request, 2026-11-26).
