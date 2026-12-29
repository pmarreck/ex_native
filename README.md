# ExNative playground

[Open the playground](https://pmarreck.github.io/ex_native/), edit an example or replace it with a module defining `main/0`. Choose **Run** or press Ctrl+Enter (Command+Enter on macOS). The program receives one string argument. Download the WASI command and run it again with a different input.

```sh
wasmtime run program.wasm Ada
```

## What runs in the browser

1. The regular ExNative WASI compiler reads your Elixir source and runs `exn emit-rust main.ex --native --out-dir rust` in memory. **Analysis** shows its reachability report.
2. The worker hands the exact bytes of `src/main.rs` to a WebAssembly build of Rust's compiler. **Rust** shows the application excerpt. **Download .rs** saves the full source, including the generated runtime. The source may require the libraries and flags supplied by the SDK.
3. Rustc uses LLVM and its bundled linker to produce a new `wasm32-wasip1` executable. The worker instantiates it separately, with standard streams and no preopened directories. **Download .wasm** saves those executable bytes.

Change the argument to rerun as you type. Each edit interrupts the previous run and starts a fresh instance of the compiled program. During compilation, the latest argument wins. After editing the source, press **Run** to compile your changes.

The tab keeps one compiled module for the exact source. Once the tools have loaded, you can disconnect, change the source and recompile. Reloading clears the module and needs the site again.

- **Compile** includes ExNative, rustc, linking and browser compilation of the resulting Wasm. **Cached** means the tab reused the module.
- **Start** includes dispatch to the program worker, WASI setup and Wasm instantiation.
- **Run** includes program execution and output capture.

These measurements exclude loading the toolchain and rendering the UI.

### First load

The deployment pins [rust_wasm v3.0.0](https://github.com/oligamiq/rust_wasm/releases/tag/v3.0.0-release), a threaded WASI build of `rustc 1.83.0-dev`. It bundles the WASI standard library and compatible runtime dependencies. Only the website deployment packages this toolchain. Normal ExNative builds are unchanged.

| Asset | Bytes | Encoding |
| --- | ---: | --- |
| Rust compiler with LLVM and linker | 30,041,729 | gzip |
| WASI libraries, runtime dependencies and math sources | 28,737,002 | gzip |
| ExNative | 13,254,696 | Wasm before HTTP compression |

The progress bar tracks the two Rust archives. Both are verified against the deployment manifest using SHA-256, including on cache hits. Cache storage is optional. The deployment omits the Rust test harness, procedural macro library and reactor startup object. The compiler itself is the upstream optimized binary.

Use a recent browser supporting WebAssembly threads, shared memory and gzip decompression. Serve over HTTPS or localhost. On GitHub Pages a service worker adds cross-origin isolation to playground documents and workers. The page can reload once before the editor opens. Loading and compiling require more memory than the download sizes suggest. The compiler can grow its shared Wasm memory from 128 MiB to 1 GiB. The library data and browser engine also need memory.

### Limits and errors

This playground accepts single-file native programs within ExNative's supported Elixir subset. It cannot install packages or run an arbitrary Mix project. The browser rustc cannot generate explicit tail calls between functions. Self-recursion lowered to loops works. Errors stay visible, and the Rust remains available when emission succeeded. For the local SDK, save the source and run

```sh
exn build main.ex --native --release --platform wasm32-wasip1 --out demo.wasm
wasmtime run demo.wasm Ada
```

The editor accepts up to 32,768 source characters and 1,024 argument characters. The worker stops a job after 30 seconds of compilation and execution. The program has a 64 MiB linear memory limit and 131,072 characters per output stream. Stop cancels the current worker and preserves the source.

## Integers and memory

Try [Fibonacci](https://pmarreck.github.io/ex_native/#fibonacci) with `@max 100` and argument `100`. The answer is `354224848179261915075`. The generated runtime uses checked 64-bit arithmetic with automatic promotion to `ibig` on overflow. Larger numbers can require more time and memory. The same 966,978-byte program handles F(90) and F(100).

Programs use the SDK's Rust ownership and reference counting. The old direct emitter's integer and garbage collection settings do not apply. Wasm memory can be reused after a value is released. A fresh program instance starts each run. These measured high-water marks include allocator slack and exclude compilation.

| Program | Input | Peak linear memory |
| --- | --- | ---: |
| Self-recursive tuple and accumulator | 1,000 through 14,000 steps | 1,280 KiB |
| Streaming π | 200 and 500 places | 1,344 KiB |
| Streaming π | 1,000 places | 1,408 KiB |
| Retain 4,500 distinct 4 KiB strings | 1,024-character argument | 19,840 KiB |

## Streaming π

[Streaming π](https://pmarreck.github.io/ex_native/#pi) takes a count of decimal places, from 0 through 1,000. Try 0 for just `3` or 50 for the first 50 places. The stream uses the seven-value state and digit recurrence from `elixir_snippets/streaming_pi.exs`. The demo drops the trace output, takes one extra digit for the integer part and inserts the decimal point. Large intermediate values need bignums even when the requested result is short.

The example uses `Stream.resource/3` with list batches consumed by `Enum.take/2`. Zero skips initialization. Positive counts stop as soon as the requested list is full. Negative counts keep a suffix and require a finite stream. Cleanup receives the latest state on normal completion, including early termination. The browser's hard resource limits can terminate a program without cleanup. This demo does not imply support for every Stream operator.

## Floating point

[Float · 3D](https://pmarreck.github.io/ex_native/#float) rotates a cube around the vertical axis. The argument is in hundredths of a radian. Try 0, 79 or 131. The generated Wasm prints the cosine, sine and eight vertices. Elm projects the vertices and orders the faces by depth. The recorded comparison always refers to the default, even after edits.

For `x = 131 / 100`, the same binary64 input led to these observations.

| Implementation | cos(x) | Binary64 bits |
| --- | ---: | --- |
| Elixir 1.20.5, OTP 28.5.0.8, Linux x86-64 | 0.2578500325326696 | `3fd0809d6c4005c4` |
| ExNative native and Wasm, MPFR reference | 0.25785003253266964 | `3fd0809d6c4005c5` |

Both gave `0.966184951612734` for sine. Elixir delegates to Erlang. The measured BEAM executable imports the platform's `cos` and `sin` from libm. A given library can repeat its result while another rounds the last bit differently. ExNative pins [core_math_rs](https://github.com/pmarreck/core_math_rs/tree/65e949d8ae0eb1af2daa58a16686dded8e15ad89) for these operations to target the same correctly rounded answer on each supported platform.

For an independent check, compute `i / 10000.0` in binary64 for i from 1 through 62,832. Set an MPFR variable from that exact double. Evaluate `mpfr_sin_cos` at 53 bits with `MPFR_RNDN` and compare the binary64 bits. All 125,664 results from native Rust and generated Wasm matched MPFR in this scan. The recorded Elixir run differed on 98 sines and 92 cosines. This is a sample of inputs and implementations, not an exhaustive proof.

The browser tests compile an argument parser with no trigonometry, sine only, cosine only and both functions. They check every answer in the tab and under Wasmtime, and verify the linker drops unused functions.

## Build and verify

Use the `gh-pages` branch on Linux AMD64. Run `nix build` for the static site or `nix build .#dist` for a tar archive. Extract the archive into a fresh directory and compare it with `docs/` before replacing the published tree. GitHub Pages serves `docs/` on this branch.

The footer links to the exact ExNative revision in `flake.lock`. When updating the compiler, record its commit count in `nix/compiler-count.json` under the full revision. The build compares generated Rust, reachability reports and diagnostics from that revision's WASI and native compilers. It also requires a deliberate Rust type error to produce E0308. All example programs compile in the browser when you run them.

Run `./test` for the full local gate, including Elm checks, byte comparison of the site, Chromium, offline editing, downloaded programs with new inputs, exact Wasmtime fuel boundaries, memory bounds and independent Elixir comparisons. Set `CHROME` to override pinned Chromium. The historical integer and collector tests use a fixed copy of the previous release in the test environment. No part of that emitter ships with the playground.
