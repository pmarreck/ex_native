# ExNative playground

[Open the playground](https://pmarreck.github.io/ex_native/) and edit any example or replace it with a module defining `main/0`. Choose **Run** or press Ctrl+Enter (Command+Enter on macOS). The browser compiles your source, runs it with one string argument, and shows the output. Download the resulting WASI executable and try a different argument locally.

```sh
wasmtime run program.wasm Ada
```

## What runs in the browser

The worker loads the Rust compiler for ExNative as WebAssembly. Every run gets a new in-memory filesystem and fresh compiler and program instances. After the initial load you can edit and run with the network disconnected. Reloading or stopping the worker can require a connection. The playground never uploads your source.

The experimental backend in `backend/` generates Wasm instructions from the compiler's typed expressions. It adds functions to a WASI runtime built with Rust and PCRE2. Examples and edits use the same path. The Rust and Analysis tabs show the compiler's separate Rust output and reachability report.

Try integers, floats, UTF-8 strings, simple tuples and lists, function calls, recursion, comparisons, pattern matching, macros, and literal regex matches. This is a subset of native mode. Maps, actor programs, and many library operations are unavailable. Compilation errors, unsupported operations, and runtime failures appear in Output. Inspection, numeric formatting, and resource limits can differ from Elixir. The worker limits each run to 30 seconds. Generated programs limit integer magnitude to 65,536 bits with promotion enabled. Both modes use a bounded term arena, a 64 MiB memory limit and binary64 floats.

For the broader native backend, save your source and use the [ExNative SDK](https://github.com/pmarreck/ex_native) locally.

```sh
exn build main.ex --native --release --platform wasm32-wasip1 --out demo.wasm
wasmtime run demo.wasm Ada
```

**Compile** shows elapsed time in the worker from setting up the source through generating and compiling the program Wasm. **Run** includes instantiating that program, WASI setup, execution and output capture. Neither includes the initial download and compilation of the compiler, or rendering in the editor. A failed compilation shows that execution was skipped. These per-run browser observations use the monotonic clock and depend on system load.

## Garbage collection

Select **GC** before running or set `EXN_BROWSER_GC` when compiling with `EXN_BROWSER=1`. The setting travels with the downloaded Wasm. Changing it in the editor invalidates the previous result. It applies to every supported program. Native and actor executables use Rust ownership and reference counting separately.

| Setting | When to use it | Initial collection interval |
| --- | --- | --- |
| `adaptive` (default) | Start here for general use. | 2,048 terms or 256 KiB |
| `compact` | Trade more frequent collections for less temporary storage. | 128 terms or 16 KiB |
| `arena` | Compare a short, bounded job without collection. All allocations survive until exit. | None |

At a normal call, the runtime protects the caller's values, including incomplete containers. On return it can reclaim temporary terms while preserving the result. A tail call reuses the frame and keeps only its new arguments and their reachable values above the protected boundary. Stream callbacks keep the next state and retained output through cleanup. The collector follows nested lists and tuples iteratively, moves each shared value once, then updates references. Larger surviving graphs get longer intervals between collections.

The limits still apply to 200,000 allocated terms, 16 MiB of accounted payload, 64 MiB of linear memory and 500,000 runtime operations. A separate limit of eight million scanned terms, roots and child references bounds repeated collection near the memory cap. Exhausting it reports `garbage collection work limit exceeded`. Collection cannot recover live results. Long expressions between collection points, suspended calls, and deeply nested ordinary recursion can still exhaust resources. Wasm reuses freed storage inside its existing memory. Closing the instance releases the whole arena.

### Measurements

The [recursion test](tests/collection.ex) makes 12,000 mutually recursive steps, then sums 12,000 integers. All three programs produced identical output. Peak linear memory includes the runtime and allocator slack.

| Policy | Wasm bytes | Peak KiB | Median CPU, one CPU available | Median CPU, 12 CPUs available |
| --- | ---: | ---: | ---: | ---: |
| Adaptive | 488,958 | 1,408 | 11.82 ms | 11.91 ms |
| Compact | 488,958 | 1,280 | 12.48 ms | 12.75 ms |
| Arena | 488,917 | 9,472 | 13.79 ms | 14.09 ms |

Execution is single-threaded. These observations used optimized Node 26.14.0 on Linux x86-64, with five warmups followed by 11 alternating batches of five fresh instances. CPU time includes instantiation, WASI setup and output capture. It excludes compilation. Run `node --no-liftoff --no-wasm-lazy-compilation tests/heap.mjs docs/assets/exn.wasm --measure` with the desired CPU affinity. The test checks each result and uses memory bounds for regression checks.

At 12,500 steps the two collecting modes used the same capacity as at 1,000 steps. Arena hit the term limit. Streaming π with Adaptive used 1,728 KiB at 200, 500 and 1,000 places. Compact used 1,472 KiB at 1,000 places. Retaining 4,500 distinct 3 KiB strings succeeded with both collectors and failed in Arena. Retaining 4,500 distinct 4 KiB strings still exceeded the payload limit in every mode.

## Streaming π

[Streaming π](https://pmarreck.github.io/ex_native/#pi) takes a count of decimal places, from 0 through 1,000. Try 0 for just `3` or 50 for the first 50 places. The stream uses the seven-value state and digit recurrence from `elixir_snippets/streaming_pi.exs`. The demo drops the trace output, takes one extra digit for the integer part and inserts the decimal point. Large intermediate values need bignums even when the requested result is short.

The browser backend supports `Stream.resource/3` with list batches consumed by `Enum.take/2`. Zero skips initialization. Positive counts stop as soon as the requested list is full. Negative counts keep a suffix and require a finite stream. Cleanup receives the latest state on normal completion, including early termination. The browser's hard resource limits can terminate a program without cleanup. This demo does not imply support for every Stream operator.

## Floating point

[Float · 3D](https://pmarreck.github.io/ex_native/#float) rotates a cube around the vertical axis. The argument is in hundredths of a radian. Try 0, 79 or 131. The generated Wasm prints the cosine, sine and eight vertices. Elm projects the vertices and orders the faces by depth. The recorded comparison always refers to the default, even after edits.

For `x = 131 / 100`, the same binary64 input led to these observations.

| Implementation | cos(x) | Binary64 bits |
| --- | ---: | --- |
| Elixir 1.20.5, OTP 28.5.0.8, Linux x86-64 | 0.2578500325326696 | `3fd0809d6c4005c4` |
| ExNative native and Wasm, MPFR reference | 0.25785003253266964 | `3fd0809d6c4005c5` |

Both gave `0.966184951612734` for sine. Elixir delegates to Erlang. The measured BEAM executable imports the platform's `cos` and `sin` from libm. A given library can repeat its result while another rounds the last bit differently. ExNative pins [core_math_rs](https://github.com/pmarreck/core_math_rs/tree/65e949d8ae0eb1af2daa58a16686dded8e15ad89) for these operations to target the same correctly rounded answer on each supported platform.

For an independent check, compute `i / 10000.0` in binary64 for i from 1 through 62,832. Set an MPFR variable from that exact double. Evaluate `mpfr_sin_cos` at 53 bits with `MPFR_RNDN` and compare the binary64 bits. All 125,664 results from native Rust and generated Wasm matched MPFR in this scan. The recorded Elixir run differed on 98 sines and 92 cosines. This is a sample of inputs and implementations, not an exhaustive proof.

The compiler selects one of four runtime variants per integer mode according to the reachable trig calls. The browser test compiles the same argument parser with four different expressions, checks the results and runs each download under Wasmtime.

| Integer mode | No trig | Sine | Cosine | Both |
| --- | ---: | ---: | ---: | ---: |
| Checked, bytes | 439,686 | 456,278 | 456,183 | 471,527 |
| Promotion, bytes | 487,801 | 504,411 | 504,332 | 519,660 |

## Choosing the integer runtime

**Auto-promote integers to bignums** is on by default. Arithmetic first tries checked signed 64-bit operations. On overflow the runtime uses the SDK's pinned `ibig` implementation. Results that fit in 64 bits return to the small representation. Clearing the checkbox selects a smaller program that reports overflow. The choice happens at compile time and travels with the downloaded Wasm. It applies to this browser backend. The SDK's Rust preview and analysis have their own dependency selection.

To try [Fibonacci](https://pmarreck.github.io/ex_native/#fibonacci), change `@max 90` to `@max 100`, enter `100` and run. The answer is `354224848179261915075`. With promotion off, 92 is the last Fibonacci index that fits. The sample uses the attribute for the guard and range message.

The browser compiler accepts `EXN_BROWSER_INTEGERS=promote` (default) or `EXN_BROWSER_INTEGERS=checked` alongside `EXN_BROWSER=1`. For example, from a directory containing `main.ex` run

```sh
wasmtime run --dir=. --env EXN_BROWSER=1 --env EXN_BROWSER_INTEGERS=checked \
  path/to/exn.wasm emit-rust main.ex --native --out-dir result
wasmtime run result/program.wasm 90
```

### Measured costs

The same Fibonacci source with `@max 1000` produced the following standalone WASI programs. Sizes include the application and runtime.

| Integer mode | Bytes | gzip -9 bytes | F(90) Wasmtime fuel | F(90) median CPU |
| --- | ---: | ---: | ---: | ---: |
| Checked | 440,343 | 138,813 | 433,477 | 283 µs |
| Promote | 488,458 | 156,982 | 450,544 | 310 µs |

Promotion adds 48,115 bytes (10.9%) to this download with Adaptive GC. The compiler embeds all eight runtime templates and loads once per worker. It grew from 13,578,653 bytes at `9a57f22` to 13,604,646 bytes (4,173,581 to 4,183,802 with gzip level 9). At F(90), the previous programs used 426,730 and 336,763 fuel units respectively. The new runtime uses more Wasm instructions in both modes, especially with promotion.

The CPU measurements used Node 26.14.0 on Linux x86-64, a single pinned CPU, optimized V8, and the playground WASI shim. Each measurement includes fresh instantiation, argument setup in WASI, execution and output capture. It excludes compiling the source and Wasm module. Each case warmed up 50 times, then ran 11 batches of 100 with alternating order and every answer checked. Batch ranges overlap (236–415 µs checked, 289–376 µs promoting). On the same run the promoting version used 342 µs for F(100) and 1032 µs for F(1000). CPU cost varies by machine and engine.

Run `taskset -c 0 node --no-liftoff --no-wasm-lazy-compilation tests/measure.mjs` on an available CPU to repeat the measurement. Run `./big_o` to verify the answers and deterministic work counts at multiple sizes in pinned Wasmtime 50.0.1. This check is also part of `./test`. Fuel is an engine-specific measure of Wasm work. It does not measure CPU time.

## Build and verify

The `gh-pages` branch contains the site and its tests. Nix pins the compiler source, SDK, Elm toolchain, and browser WASI adapter. GitHub Pages serves `docs/`. Regenerate this directory from the Nix output before committing.

Run `nix build` on Linux AMD64. The build compares the output of each browser-generated program with the pinned SDK version and its expected output. Only the compiler is shipped. Run `./test` with Node and Chromium available for Elm tests and review, a byte comparison against the optimized build, and browser tests. Set `CHROME` to select a Chromium executable. The tests separately compare fixed formatting and recursion cases with pinned Elixir. Browser tests compile edits offline and run downloaded modules with fresh inputs using Wasmtime.
