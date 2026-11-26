# macOS ARM64 SDK qualification

The experimental SDK contains the `exn` compiler, the pinned Elixir and OTP
frontend, the pinned Rust compiler and Cargo, vendored Rust dependencies, and
the native PCRE2 and OTP Ryu archives. The package includes component sources
and notices where applicable under `share/exnative/notices`. The distribution
uses the system macOS libraries. Apple Command Line Tools provide the linker
and platform SDK used to build applications.

Build the package with Nix using an ARM64 Darwin builder. The project also
uses Linux build inputs for the compiler data and release notices.

```bash
nix build .#sdk-macos-arm64-archive
```

Extract `exnative-sdk-macos-arm64.tar.zst` on macOS and invoke `bin/exn` directly.
Keep `bin`, `lib`, and `share` together. The compiler resolves its frontend
and Rust tools relative to the executable. Once the Apple developer tools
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
receiver. Native loopback probes compare the actor lifecycle and passive
TCP and UDP behavior with pinned Elixir at one and four workers.

```bash
nix build .#portable-macos-arm64-frontend-check
nix build .#sdk-macos-arm64-check
nix build .#sdk-macos-arm64-link-check
```

The native builder lacks a selected Apple Command Line Tools installation.
The system linker workflow on a Mac without a Nix store remains a release
qualification case. The payload and applications under test use ad hoc
signatures. Developer ID signing and notarization remain release work.
The currently staged application profiles are debug and release.
