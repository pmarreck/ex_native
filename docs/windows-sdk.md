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
Wine's built-in equivalents. The archive was also tested on Windows with
the redistributable already installed.
[Microsoft Visual C++ runtime documentation](https://learn.microsoft.com/en-us/cpp/windows/latest-supported-vc-redist)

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

## Native Windows verification

The `r387-2ac91d` archive passed on Windows 10 AMD64 build 19045. Its
decoded TAR digest matched the original release asset before extraction.
The verifier unpacked the SDK and source workspace into paths with spaces
and used an ordinary Windows system PATH. The compiler used the bundled
Elixir 1.20.5, OTP 28.5.0.8, and pinned Windows Cargo and Rust. Nix was
unavailable.

The SDK built and ran a Unicode codec, the actor lifecycle example, and
the passive TCP HTTP example in release mode. Bundled Elixir provided the
codec and lifecycle oracles. A loopback client checked the HTTP response
bytes and server exit. The emitted AMD64 executables measured 331,776 bytes
for the codec, 486,912 bytes for the actor lifecycle, and 591,360 bytes for
the HTTP example.

The SDK also ran a debug build from a Unicode source filename and matched
the UTF-8 macro and SHA-256 result from bundled Elixir. The passive UDP
fixture matched pinned BEAM on native Winsock, including empty datagrams,
timeouts, packets above the receive limit, and recovery. The ETF example
exchanged opaque values with its BEAM peer and passed the supervisor
restart check.

The `r392-235b7b` archive repeated the Unicode codec, actor lifecycle,
worker override, and HTTP checks on Windows 10 AMD64 build 19045. The
relocated SDK built with bundled Rust and ran the Elixir comparisons
from script files. The codec, actor lifecycle, and HTTP executables were
331,264, 486,912, and 591,360 bytes.

## Notices

Component license texts, vendor notices, source provenance, and checksums are
under `share/exnative/notices`. The Rust component comes from Rust 1.102.0
nightly's official Windows GNU target. The linker and import libraries come
from that release's official MinGW component. Its `dlltool.exe` uses
`as.exe` from the same MinGW build to assemble raw DLL import libraries.
The SDK build records the assembler's archive hash and path.
[Pinned Rust MinGW configuration](https://github.com/rust-lang/rust/blob/5f4effd579500175af844241eb179e756190f1e7/src/ci/scripts/install-mingw.sh)

The GNU source-materials package records the supplier files, sources,
patches, and checksums used to assess redistribution. [GNU source materials](windows-gnu-sources.md)
