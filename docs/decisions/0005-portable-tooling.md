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

The linux-amd64 SDK contains regular files and relative symlinks. Its bundled
Elixir and Rust launchers use `/bin/sh` and their own musl loaders. The package
has an empty Nix reference list. The host check places it at a path with spaces
in a fresh namespace without `/nix`, a system C compiler, or an ambient linker.
It exercises macro expansion, UTF-8 arguments, actor workers, static C FFI
against an independent C executable, and PCRE2, OTP float formatting, and
`:math` together in a fast build. It checks that the generated executables
are regular, static ELF files with no store paths.

Use the following from the development checkout to build the distribution.

```bash
nix build .#sdk-linux-amd64-archive
```

On the destination Linux amd64 system, extract the archive into a directory
and keep its `bin`, `lib`, and `share` trees together. The application build
commands use the bundled toolchain and Cargo sources.

```bash
mkdir exnative-sdk
tar --zstd -xf exnative-sdk-linux-amd64.tar.zst -C exnative-sdk
./exnative-sdk/bin/exn run hello.ex --native --release
```

The SDK supports static native and actor applications and GNU dynamic builds.
The dynamic link inputs pin the Debian 12 glibc ABI. A separate Debian 12
runtime test runs shared C FFI and programs using regexes, float formatting,
and `:math` through the ordinary system loader. Those fixtures require at most
`GLIBC_2.34`. The loader resolves the host's ABI and any user libraries.
The glibc and GCC corresponding sources for the GNU link components are
available from `nix build .#sdk-linux-amd64-gnu-sources`.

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
