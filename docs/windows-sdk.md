# Relocatable Windows AMD64 SDK

The `sdk-mswin-amd64` package contains the Windows ExNative compiler, pinned
Windows BEAM and Elixir, Windows-hosted Rust and Cargo, the matching GNU linker
and import libraries, and the vendored Cargo dependencies. The package can be
moved as a directory. Keep `bin`, `lib`, and `share` together.

```bash
nix build .#sdk-mswin-amd64-archive
nix build .#sdk-mswin-amd64-wine-check
```

Extract `exnative-sdk-mswin-amd64.tar.zst` on Windows and use its compiler
from PowerShell.

```powershell
& 'C:\Path to SDK\bin\exn.exe' check .\app.ex --native
& 'C:\Path to SDK\bin\exn.exe' build .\app.ex --native --release --out .\app.exe
.\app.exe
```

The Windows binaries use the portable toolchain beside the compiler. Stock OTP
requires the Microsoft Visual C++ Redistributable on a conventional Windows
system. The qualification runs under pinned Wine 11.0 on Linux AMD64 with
Wine's built-in equivalents. Native Windows hardware remains a separate
qualification case. [Microsoft Visual C++ runtime documentation](https://learn.microsoft.com/en-us/cpp/windows/latest-supported-vc-redist)

The Wine check moves the SDK into a path with spaces and excludes the host
drive after verifying that its original Nix input was reachable through that
drive. It verifies the actual Windows Elixir and OTP releases, UTF-8 macro
capture, Windows-hosted Rust, Cargo and GNU ld. It builds an AMD64 PE in
release mode and runs the same source in debug mode. Both results are
compared with pinned Windows BEAM using a decomposed Unicode argument.

The same check builds and runs the actor lifecycle example and a passive
TCP listener on IPv4 loopback. It exercises a compiled worker default,
`EXN_WORKER_THREADS`, and `exn run --workers` precedence. The TCP fixture
checks that another actor can run during accept, that the accepted socket
closes when its owner exits, and that the listener can accept again. Both
fixtures use stock Windows BEAM as the output oracle.

The passive UDP fixture compares immediate and waiting receives, an empty
datagram, and a finite timeout. A datagram over the default 9,216-byte receive
buffer is consumed and returns `{:error, :emsgsize}` on Windows. A payload
beyond IPv4's UDP send limit returns the same error. A subsequent valid
datagram is delivered normally. Winsock error code 10054 maps to
`{:error, :econnreset}` when the socket reports a connection reset.

Component license texts, vendor notices, source provenance, and checksums are
under `share/exnative/notices`. The Rust component comes from Rust 1.102.0
nightly's official Windows GNU target. The linker and import libraries come
from that release's official MinGW component. Its `dlltool.exe` uses
`as.exe` from the same MinGW build to assemble raw DLL import libraries.
The SDK build records the assembler's archive hash and path.
[Pinned Rust MinGW configuration](https://github.com/rust-lang/rust/blob/5f4effd579500175af844241eb179e756190f1e7/src/ci/scripts/install-mingw.sh)

The GNU source-materials package records the supplier files, sources,
patches, and checksums used to assess redistribution. [GNU source materials](windows-gnu-sources.md)
