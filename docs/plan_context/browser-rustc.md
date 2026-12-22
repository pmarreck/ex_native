# Compiling Rust inside the browser

The [public playground](https://pmarreck.github.io/ex_native/) runs the stock WASI compiler from ExNative d62c3ac9. The [Pages release](https://github.com/pmarreck/ex_native/commit/c8a59ced8a7cc77944832f338fc148244125c252) packages a threaded Wasm build of rustc, LLVM, a linker and matching libraries during deployment. Normal application builds have no dependency on these assets.

The worker gives the exact emitted main.rs bytes to rustc. A guest WASI instance runs the linked command without preopened files. The saved command accepts new inputs in Wasmtime. The two verified gzip archives total 58,778,731 bytes. The ExNative WASI module is 9,731,670 bytes before HTTP compression. The first run reports the Rust transfer separately from compile and run time.

The Pages branch passed its complete local test and the live Chromium checks on December 21, 2026. The deployed archives and frontend matched the Nix output. The tests compared six programs with the SDK, checked fresh edits offline, measured bounded memory use for recursion and streaming π, checked integer work counts, compared selected outputs with pinned Elixir and verified downloaded programs independently. An isolated negative control injected an invalid Rust assignment after emission. Rustc returned E0308, the original source remained available, and the next edit compiled offline. Corrupting a cached archive caused a verification error and a fresh fetch on reset.

Rustc 1.83.0-dev cannot generate the explicit tail calls used for some mutually recursive functions. The editor reports this limitation. The SDK's integer promotion and ownership rules apply. Historical collector and checked-integer controls remain covered by a frozen test fixture on the Pages branch.
