# ExNative playground

[Open the playground](https://pmarreck.github.io/ex_native/) to run Elixir examples compiled to WebAssembly, change their arguments, and inspect the generated Rust. The editor sends your source to a local Web Worker running the WASI build of ExNative. It never uploads your code.

For edited source, **Emit Rust** runs the compiler and shows its diagnostics, Rust output, and reachability report. To link a new program, save the source and run the [ExNative SDK](https://github.com/pmarreck/ex_native) locally.

```sh
exn build main.ex --native --release --platform wasm32-wasip1 --out demo.wasm
wasmtime run demo.wasm Ada
```

Each included example uses the same compiler revision for browser compilation and SDK linking. Before running a prebuilt module, the worker checks the generated Rust against its build fingerprint. This playground supports native-mode programs with one command-line argument. Actor programs require a different target.

## Build and verify

The `gh-pages` branch contains the site and its independent tests. Nix pins the compiler source, SDK, Elm toolchain, and browser WASI adapter. GitHub Pages serves the contents of `docs/`.

Run `nix build` to produce the site. Run `./test` on Linux AMD64 with Node and Chromium available to verify the optimized build, run Elm tests and review, compare the distribution byte for byte, and exercise it under the repository subpath. Set `CHROME` to select a Chromium executable.

Changes to the demo source belong in `src/`, `static/`, and `samples/`. Regenerate the Pages distribution from the Nix output before committing. The browser worker has a 30-second limit. New examples use fragment links and share one social preview.
