# Version 1 release checklist

Use the locked Git revision for the builds and checks below. Record the
revision, host or guest platform, command and exit status for each check.
The [compatibility matrix](compatibility.md) records the language and runtime
gates. G11 remains open.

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

## Platform qualification

Run the platform checks from the shipping revision. Test a relocated SDK in
a path with spaces and the resulting application's declared runtime
environment. Record hardware and emulator results separately.

| Asset | Nix output and existing checks | Open qualification |
| --- | --- | --- |
| Linux AMD64 SDK | `sdk-linux-amd64-archive`, `sdk-linux-amd64-host-check`, `sdk-linux-amd64-gnu-host-check`. The `r383-a024c2` checks cover static native and actor apps and an explicit GNU dynamic build in isolated roots. | Covered for this candidate. |
| Linux ARM64 SDK | `sdk-linux-arm64-archive`, `sdk-linux-arm64-host-check`, `sdk-linux-arm64-system-check`. Checks run the compiler in QEMU and build with direct subprocesses in a full ARM64 guest without Nix. | Run the host workflow on ARM64 hardware. |
| macOS ARM64 SDK | `sdk-macos-arm64-archive`, `sdk-macos-arm64-check`, `sdk-macos-arm64-link-check`. The `r383-a024c2` archive also built and ran native and actor programs on Apple hardware with system Command Line Tools and no access to the Nix store or network. [macOS qualification](macos-sdk.md) | Record Developer ID signing, Gatekeeper distribution verification, and notarization for a signed distribution. |
| WASI Preview 1 compiler and commands | `compiler-wasi`, `wasi-compiler-probe`. The `r383-a024c2` backend and relocated Linux SDK captured source, emitted Rust, and linked and ran an application without access to the Nix store or external network. [WASI scope](compatibility.md#webassembly-application-output) | Covered for the host-assisted workflow on this candidate. |
| Windows AMD64 SDK | `sdk-mswin-amd64-archive`, `sdk-mswin-amd64-wine-check`. The relocated compiler builds native and actor applications under Wine without a Nix store mapping. [Windows SDK](windows-sdk.md) | Verify the relocated SDK and applications on Windows. |
| Windows ARM64 compiler | `compiler-mswin-arm64`, `compiler-mswin-arm64-wine-check`, `windows-arm64-wine-check`. The compiler runs help and version in ARM64 Wine. Independently cross-built applications run in that guest. | Qualify the pinned frontend and application builds from an ARM64 Windows SDK. |

For a direct build of a listed Nix output, run `nix build .#OUTPUT`.
For distribution archives, verify the compressed bytes and extract into a
fresh directory before testing the tools. Confirm that the output launches
with the platform runtime dependencies listed in the compatibility matrix.

The `r383-a024c2` local outputs carry that exact compiler revision, had empty
Nix reference lists, and matched these compressed archive and executable
digests.

| Output | Bytes | SHA-256 |
| --- | ---: | --- |
| Linux AMD64 SDK archive | 414,001,565 | `2df9e8ebcd29bbdf5599f98b02c83a38bc9ef1544114c3d2d193fc8a9d3588ec` |
| Linux ARM64 SDK archive | 337,623,680 | `859db81cda04658c441732f67c1d42689b3237ee4da5611f5067456b364e4f0c` |
| macOS ARM64 SDK archive | 195,701,842 | `5df23740570fd33b1dd28e6c16ecd3725053f3bcc40a729165a4b223b22c2dc3` |
| Windows AMD64 SDK archive | 219,895,574 | `aa7f8887a8e16c031ce60a32755106079c0509db2ddcccea1b0e168d3ac8d3bf` |
| Windows AMD64 compiler | 3,140,608 | `8ebb84cce935b60f5b1b523644562b6c13550c9609f5d4ef6b6fc6c251536717` |
| Windows ARM64 compiler | 2,728,960 | `a57970b1d9f78f631fbff233a05641d1428b31fe74ac2f17fc651c4f002a0324` |
| WASI compiler | 2,746,946 | `3e0488343e32e444224c5ecd4a2749d7d70d1dc1fd4ae60d6fdc5cadbc717758` |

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

For `r383-a024c2`, the archived notice manifests verified 72 files for Linux
AMD64, 67 for Linux ARM64, 113 for macOS ARM64, and 74 for Windows AMD64. The
WASI package's MIT file matched the source license byte for byte. The Windows
GNU materials matched all 72 recorded source and notice checksums.
