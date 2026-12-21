# ExNative playground

[Open the playground](https://pmarreck.github.io/ex_native/) and edit any example or replace it with a module defining `main/0`. Choose **Run** or press Ctrl+Enter (Command+Enter on macOS). The browser compiles your source, runs it with one string argument, and shows the output. Download the resulting WASI executable and try a different argument locally.

```sh
wasmtime run program.wasm Ada
```

## What runs in the browser

The worker loads the Rust compiler for ExNative as WebAssembly. Every run gets a new in-memory filesystem and fresh compiler and program instances. After the initial load you can edit and run with the network disconnected. Reloading or stopping the worker can require a connection. The playground never uploads your source.

The experimental backend in `backend/` generates Wasm instructions from the compiler's typed expressions. It adds functions to a WASI runtime built with Rust and PCRE2. Examples and edits use the same path. The Rust and Analysis tabs show the compiler's separate Rust output and reachability report.

Try integers, floats, UTF-8 strings, simple tuples and lists, function calls, recursion, comparisons, pattern matching, macros, and literal regex matches. This is a subset of native mode. Maps, actor programs, and many library operations are unavailable. Compilation errors, unsupported operations, and runtime failures appear in Output. Inspection, numeric formatting, and resource limits can differ from Elixir. The worker limits each run to 30 seconds. Generated programs use signed 64-bit integers, a bounded term arena, and a 64 MiB memory limit.

For the broader native backend, save your source and use the [ExNative SDK](https://github.com/pmarreck/ex_native) locally.

```sh
exn build main.ex --native --release --platform wasm32-wasip1 --out demo.wasm
wasmtime run demo.wasm Ada
```

## Build and verify

The `gh-pages` branch contains the site and its tests. Nix pins the compiler source, SDK, Elm toolchain, and browser WASI adapter. GitHub Pages serves `docs/`. Regenerate this directory from the Nix output before committing.

Run `nix build` on Linux AMD64. The build compares the output of each browser-generated program with the pinned SDK version and its expected output. Only the compiler is shipped. Run `./test` with Node and Chromium available for Elm tests and review, a byte comparison against the optimized build, and browser tests. Set `CHROME` to select a Chromium executable. The tests separately compare fixed formatting and recursion cases with pinned Elixir. Browser tests compile edits offline and run downloaded modules with fresh inputs using Wasmtime.
