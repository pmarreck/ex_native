# Version 1 release checklist

Use the locked Git revision for the builds and checks below. Record the
revision, host or guest platform, command and exit status for each check.
The [compatibility matrix](compatibility.md) records the language and runtime
gates. G11 remains open.

The `r387-2ac91d` source passed `./test`. The release gate reports G11 as
the remaining unverified row.

## Build and test

- [ ] Run `./test --release` on the release revision. It runs the full
  repository suite and checks that every mandatory compatibility row is
  verified. Once the matrix passes, it runs the full ARM64 Linux guest,
  native macOS link, Windows ARM64 guest, and Windows AMD64 source-built
  linker checks. Keep the full test log and the Nix output paths.
- [ ] Build the compiler and each shipping asset from that revision. Record
  `exn version --verbose`, file sizes and SHA-256 digests. Compare the pinned
  frontend and Rust versions with the revision's lock files.
  [Toolchain pins](m0.md#pins-and-build-settings)
- [ ] Run the examples with the compiler extracted from the shipping SDK.
  Compare outputs using the pinned Elixir commands and record the platform
  and profile. Include the native codec, actor lifecycle, worker override,
  TCP loopback, ETF exchange, FFI and WASI command where the platform supports
  them. [Example commands](../examples/README.md)
- [ ] Record representative stripped sizes, time to first output, and
  warmed execution with the workload and scheduler settings in each result.
  [Size evidence](compatibility.md#native-executable-size)
  [Benchmark commands](../benchmarks/README.md)

The extracted `r387-2ac91d` Linux AMD64 archive built and ran the public
examples in an isolated filesystem and network namespace. The codec,
actor lifecycle, and Mandelbrot results matched the bundled pinned Elixir,
including Mandelbrot runs with one and 128 workers. The HTTP responses
matched both pinned Elixir and the expected 200 and 404 bytes. The five
ETF workers passed the bundled BEAM peer, the libc FFI example printed
`42`, and Wasmtime ran the codec with the same output as Elixir.

## Platform qualification

Run the platform checks from the shipping revision. Test a relocated SDK in
a path with spaces and the resulting application's declared runtime
environment. Record hardware and emulator results separately.

| Asset | Nix output and existing checks | Open qualification |
| --- | --- | --- |
| Linux AMD64 SDK | `sdk-linux-amd64-archive`, `sdk-linux-amd64-host-check`, `sdk-linux-amd64-gnu-host-check`. The `r387-2ac91d` checks cover static native and actor apps and an explicit GNU dynamic build in isolated roots. | Covered for this candidate. |
| Linux ARM64 SDK | `sdk-linux-arm64-archive`, `sdk-linux-arm64-host-check`, `sdk-linux-arm64-system-check`. The `r387-2ac91d` archive also built and ran apps on Apple ARM64 hardware in a hardware-virtualized Linux guest. | Covered for this candidate. |
| macOS ARM64 SDK | `sdk-macos-arm64-archive`, `sdk-macos-arm64-check`, `sdk-macos-arm64-link-check`. The `r387-2ac91d` archive also built and ran native and actor programs on Apple hardware with system Command Line Tools and no access to the Nix store or network. [macOS qualification](macos-sdk.md) | Record Developer ID signing, Gatekeeper distribution verification, and notarization for a signed distribution. |
| WASI Preview 1 compiler and commands | `compiler-wasi`, `wasi-compiler-probe`. The `r387-2ac91d` backend and relocated Linux SDK captured source, emitted Rust, and linked and ran an application without access to the Nix store or external network. [WASI scope](compatibility.md#webassembly-application-output) | Covered for the host-assisted workflow on this candidate. |
| Windows AMD64 SDK | `sdk-mswin-amd64-archive`, `sdk-mswin-amd64-wine-check`. The exact `r387-2ac91d` archive also built and ran native and actor applications on Windows 10 AMD64 with Nix unavailable. [Windows SDK](windows-sdk.md) | Covered for this candidate. |
| Windows ARM64 compiler | `compiler-mswin-arm64`, `compiler-mswin-arm64-wine-check`, `windows-arm64-wine-check`. The compiler and cross-built applications run in ARM64 Wine. The pinned ARM64 Rust tools in that guest also built and ran an emitted project. | Qualify the pinned frontend and application builds from an ARM64 Windows SDK. [Compiler qualification](windows-compiler-host.md) |

The ARM64 hardware check booted Linux 6.18.64 with four virtual CPUs using
Apple's Virtualization framework. The guest had no Nix store, system
compiler, or network device beyond loopback. The relocated SDK ran the
Unicode macro example, matched pinned Elixir for the small codec and actor
lifecycle, and served the expected HTTP response. It tested actor runs
with one and four workers. The stripped small codec was 124,536 bytes.
[Apple's Linux virtual machine workflow](https://developer.apple.com/documentation/virtualization/creating-and-running-a-linux-virtual-machine)

For a direct build of a listed Nix output, run `nix build .#OUTPUT`.
For distribution archives, verify the compressed bytes and extract into a
fresh directory before testing the tools. Confirm that the output launches
with the platform runtime dependencies listed in the compatibility matrix.

The `r387-2ac91d` local outputs carry that exact compiler revision, had empty
Nix reference lists, and matched these compressed archive and executable
digests.

| Output | Bytes | SHA-256 |
| --- | ---: | --- |
| Linux AMD64 SDK archive | 414,015,891 | `251234feaba459da7fc6cd0ed644171e7ef90d421d6d0030cdba790dd70f7a71` |
| Linux ARM64 SDK archive | 337,634,306 | `a012ed08ce36c836befa8248372b38584e2c4e8052a915271408980031665210` |
| macOS ARM64 SDK archive | 195,681,322 | `3f8cc1c609be0f6c868e02aea18eed883c61ea7df84947394c7d15c216e7c422` |
| Windows AMD64 SDK archive | 219,890,489 | `a73999f682901cfef9c48b7dc034d6608d1507e153c30be54ca65fded342bcc1` |
| Windows AMD64 compiler | 3,154,944 | `f68f027dd9a4f738692882c995048e8566a58ae5d47f8de8f5798f5ffaacdcec` |
| Windows ARM64 compiler | 2,740,736 | `56b4815bbcbaaf5ee65e9e5286fc888fa030f21b9175846104fc7e6e18799197` |
| WASI compiler | 2,759,576 | `0e4cabb29fcd7455c87a76d658e1e65560d45d3b9f30e8c263aacb3bea1e7c1d` |

## Licenses and review

- [ ] Build `nix build .#application-notices` and verify the resulting
  `SHA256SUMS`. Include the project's MIT license and the applicable
  notices for each compiler, SDK and application.
  [Dependency inventory](dependencies.md)
- [ ] Record the reached dependencies and native libraries for each
  distributed executable. Check the source records for the exact bundled
  toolchain binaries, including the GNU components in the Windows SDK.
  [Windows notices and source materials](windows-sdk.md)
- [ ] Record the compatibility, delivery and license review evidence for
  the shipping revision. Describe remaining limitations where the
  [specification](ExNative-SPEC.md) excludes the behavior.

For `r387-2ac91d`, the archived notice manifests verified 72 files for Linux
AMD64, 67 for Linux ARM64, 113 for macOS ARM64, and 74 for Windows AMD64. The
WASI package's MIT file matched the source license byte for byte. The Windows
GNU materials matched all 72 recorded source and notice checksums.
