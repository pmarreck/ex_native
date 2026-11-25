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

The current linux-amd64 compiler invokes Nix for application builds. Its
default static application profiles run in an empty filesystem root.
Shared-library applications currently use the glibc loader in the Nix
store. Other platform builds remain to be qualified.

To qualify delivery, run the compiler in an environment without Nix or its
store, then build and run applications there with the portable toolchain.
Check application targets with their normal loaders, actual run coverage,
and target-specific dependency and size evidence.
