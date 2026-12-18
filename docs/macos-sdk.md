# macOS ARM64 SDK qualification

The SDK contains the Rust-based `exn` compiler, pinned Rust and Cargo,
vendored Rust dependencies and the native PCRE2 and Ryu archives.
It needs no Elixir or Erlang installation. The package includes component sources
and notices where applicable under `share/exnative/notices`. The distribution
uses the system macOS libraries. Apple Command Line Tools provide the linker
and platform SDK used to build applications.

Build the package with Nix using an ARM64 Darwin builder. The project also
uses Linux build inputs for the compiler data and release notices.

```bash
nix build .#sdk-macos-arm64-archive
```

Extract `exnative-sdk-macos-arm64.tar.zst` on macOS and invoke `bin/exn` directly.
Keep `bin`, `lib`, and `share` together. The compiler resolves its Rust tools
relative to the executable. Once the Apple developer tools
are selected, use the regular application commands.

```bash
/path/to/sdk/bin/exn check app.ex --native
/path/to/sdk/bin/exn build app.ex --native --release --out ./app
./app
```

The qualification targets run on native ARM64. They relocate the package
to a directory with spaces and verify its pinned toolchain, Unicode macro
capture, and the generated Rust. The link check supplies development-only
linker inputs on the builder and exercises compiled applications.
It also checks that a passive UDP send above the kernel's datagram limit
returns `{:error, :emsgsize}` and that the next valid send reaches the
receiver. The native build and execution finish before a separate check
runs the pinned Elixir reference with the same datagram size. The
existing loopback probes compare the actor lifecycle and passive
TCP and UDP behavior with pinned Elixir at one and four workers.

```bash
nix build .#portable-macos-arm64-frontend-check
nix build .#sdk-macos-arm64-check
nix build .#sdk-macos-arm64-link-check
```

## System linker evidence

The `r387-2ac91d` SDK archive passed on a native Apple ARM64 Mac running
macOS 27.2.1. The archive was 195,681,322 bytes with SHA-256
`3f8cc1c609be0f6c868e02aea18eed883c61ea7df84947394c7d15c216e7c422`.
The check unpacked it into a path with spaces and selected the installed
Apple Command Line Tools through a process-scoped `DEVELOPER_DIR`.
`xcrun` reported macOS SDK 15.1 and Apple clang 16.0.0.

The SDK's pinned frontend checked, emitted, built, and ran a Unicode macro
fixture. Its result matched Elixir and an independent SHA-256 check. The
actor lifecycle executable matched pinned Elixir at one and four workers.
The compiler and these two applications passed strict ad hoc signature
verification and imported only `/usr/lib/libSystem.B.dylib`.
The native overflow fixture matched the operands and application frames
reported by pinned Elixir. Its finite multiplication completed successfully.

Archive extraction used an existing zstd decoder. The tools and executables
then ran under a local sandbox that denied reads and execution under
`/nix` and `/System/Volumes/Data/nix` and denied network access. The check
verified that the archive path was inaccessible and a loopback network
canary was denied. The application profiles are debug and release.

The system linker check ran on the packaged `r387-2ac91d` revision.
Developer ID signing, Gatekeeper distribution verification, and notarization
remain release work.
