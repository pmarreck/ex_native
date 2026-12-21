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

## Choosing the integer runtime

**Auto-promote integers** is on by default. Arithmetic first tries checked signed 64-bit operations. On overflow the runtime uses the SDK's pinned `ibig` implementation. Results that fit in 64 bits return to the small representation. Clearing the checkbox selects a smaller program that reports overflow. The choice happens at compile time and travels with the downloaded Wasm. It applies to this browser backend. The SDK's Rust preview and analysis have their own dependency selection.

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
| Checked | 433,850 | 136,279 | 575,377 | 320 µs |
| Promote | 481,041 | 154,284 | 601,034 | 341 µs |

Promotion adds 47,191 bytes (10.9%) to this download. The browser compiler embeds both templates. Its size grew from 10,194,019 to 10,675,827 bytes (3,068,633 to 3,223,012 with gzip level 9) relative to `96610c2`. The compiler loads once per worker regardless of the checkbox.

The CPU measurements used Node 26.14.0 on Linux x86-64, a single pinned CPU, optimized V8, and the playground WASI shim. Each measurement includes fresh instantiation, argument setup in WASI, execution and output capture. It excludes compiling the source and Wasm module. Each case warmed up 50 times, then ran 11 batches of 100 with alternating order and every answer checked. Batch ranges overlap (254–359 µs checked, 323–395 µs promoting). On the same run the promoting version used 365 µs for F(100) and 1,345 µs for F(1000). CPU cost varies by machine and engine.

Run `taskset -c 0 node --no-liftoff --no-wasm-lazy-compilation tests/measure.mjs` on an available CPU to repeat the measurement. Run `./big_o` to verify the answers and deterministic work counts at multiple sizes in pinned Wasmtime 50.0.1. This check is also part of `./test`. Fuel is an engine-specific measure of Wasm work. It does not measure CPU time.

## Build and verify

The `gh-pages` branch contains the site and its tests. Nix pins the compiler source, SDK, Elm toolchain, and browser WASI adapter. GitHub Pages serves `docs/`. Regenerate this directory from the Nix output before committing.

Run `nix build` on Linux AMD64. The build compares the output of each browser-generated program with the pinned SDK version and its expected output. Only the compiler is shipped. Run `./test` with Node and Chromium available for Elm tests and review, a byte comparison against the optimized build, and browser tests. Set `CHROME` to select a Chromium executable. The tests separately compare fixed formatting and recursion cases with pinned Elixir. Browser tests compile edits offline and run downloaded modules with fresh inputs using Wasmtime.
