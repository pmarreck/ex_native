# Portable compiler and application delivery

The delivered `exn` compiler supports the CLI, including `build` and `run`,
on a host without Nix. The Elixir frontend, Rust compiler, linker, and needed
application dependencies must be available through a portable toolchain.
Generated artifacts must work without references to the Nix store. Nix remains
the canonical build and verification tool for the repository.

The requested compiler platforms are macos-arm64, linux-arm64, linux-amd64,
and WebAssembly. Windows arm64 and amd64 are desired where the toolchain
and verification environment allow them. Application output should cover the
same native platforms and WebAssembly. The WebAssembly host contract must
account for compiling Elixir and Rust, handling input and output, and the
capabilities available to the actor target.

The development linux-amd64 compiler invokes Nix for application builds.
Its default static application profiles run in an empty filesystem root.
Development shared-library applications use the system glibc loader at
`/lib64/ld-linux-x86-64.so.2`. The linked application uses the host's glibc
and GCC runtime. The shared-library fixture passed in an isolated Debian 12
root with glibc 2.36.

The portable compiler build has no Nix store references. It finds its SDK at
`../lib/exnative/toolchain.json` relative to the compiler executable. The
version 1 manifest locates the frontend, Elixir, Erlang, Cargo, Rust, vendored
crates, and target libraries relative to the manifest. The compiler gives
Cargo the supplied vendor directory and uses `--frozen` for offline builds.
An optional dynamic target lets an SDK select its own compiler flags and
libraries for applications using shared libraries.

The linux-amd64 check relocates the compiler and SDK fixture to a path with
spaces and exercises native and actor builds with a `PATH` that has no Nix
executable. It checks static linking, application arguments, build profiles,
PCRE2, OTP float formatting, and a C archive against the native C oracle.
The fixture links to pinned Nix development inputs for its tools and libraries.
The distributable SDK and the portable dynamic target still need qualification.

The development check selects `wasm32-wasip1` and `aarch64-unknown-linux-musl`
in the fixture manifest. Wasmtime and QEMU run the generated applications.
Both match pinned Elixir's output for CLI argument forwarding, byte order,
binary slicing, and UTF-8. Nix verifies that the artifacts have no store
references. [Rust WASI target](https://doc.rust-lang.org/rustc/platform-support/wasm32-wasip1.html)

The `compiler-linux-arm64` output is a static compiler executable. The
development suite checks its platform identity and compiles an arm64
application under QEMU without invoking Nix. The SDK fixture supplies pinned
development tools. A native arm64 host run, broader WASI features, and a
WebAssembly build of the compiler remain open.

Delivery qualification requires building and running applications with the
compiler and SDK in an environment without Nix or its store. Each application
target needs a run with its normal loader and evidence for its dependencies
and size.
