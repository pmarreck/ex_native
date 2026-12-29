# Version 1 release checklist

Use the locked Git revision for the builds and checks below. Record the
revision, host or guest platform, command and exit status for each check.
The [compatibility matrix](compatibility.md) records the language and runtime
gates. G11 remains open.

The `r392-235b7b` source passed `./test`. The release gate reports G11 as
the remaining unverified row.

## Build and test

The required `arm64SdkExecution` check uses an Apple ARM64 Nix builder
for both the native macOS SDK and a Linux guest. The guest runs with
four virtual CPUs and 4 GiB of memory. QEMU must use Apple's hypervisor.
The release check also runs the same kernel and root archive in software
emulation on Linux. Record the results separately.

To run just the hardware tests from the Linux development host, use
`nix build --no-link -L .#checks.x86_64-linux.arm64SdkExecution`.
The Linux guest checks the relocated compiler, shared PCRE2 machine code,
glibc shared-library calls and loopback HTTP. The macOS check builds
signed applications with the development linker and exercises the
compact standard library and mimalloc.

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

The extracted `r392-235b7b` Linux AMD64 archive built and ran the public
examples in an isolated filesystem and network namespace. The codec,
actor lifecycle, and Mandelbrot results matched the bundled pinned Elixir,
including Mandelbrot runs with one and 128 workers. The HTTP responses
matched both pinned Elixir and the expected 200 and 404 bytes. The five
ETF workers passed the bundled BEAM peer, the libc FFI example printed
`42`, and Wasmtime ran the codec with the same output as Elixir.
The compiler identified bundled Elixir 1.20.5, OTP 28.5.0.8, and Rust
`nightly-2026-11-15`. [Benchmark results](../benchmarks/README.md)

## Platform qualification

Run the platform checks from the shipping revision. Test a relocated SDK in
a path with spaces and the resulting application's declared runtime
environment. Record hardware and emulator results separately.

| Asset | Nix output and existing checks | Open qualification |
| --- | --- | --- |
| Linux AMD64 SDK | `sdk-linux-amd64-archive`, `sdk-linux-amd64-host-check`, `sdk-linux-amd64-gnu-host-check`. The `r392-235b7b` checks cover static native and actor apps and an explicit GNU dynamic build in isolated roots. | Covered for this candidate. |
| Linux ARM64 SDK | `sdk-linux-arm64-archive`, `sdk-linux-arm64-host-check`, `sdk-linux-arm64-system-check`. The `r392-235b7b` archive also built and ran apps on Apple ARM64 hardware in a hardware-virtualized Linux guest. | Covered for this candidate. |
| macOS ARM64 SDK | `sdk-macos-arm64-archive`, `sdk-macos-arm64-check`, `sdk-macos-arm64-link-check`. The `r392-235b7b` archive also built and ran native and actor programs on Apple hardware with system Command Line Tools and no access to the Nix store or network. [macOS qualification](macos-sdk.md) | Record Developer ID signing, Gatekeeper distribution verification, and notarization for a signed distribution. |
| WASI Preview 1 compiler and commands | `compiler-wasi`, `wasi-compiler-probe`. The `r392-235b7b` backend passed the compiler probe. The relocated Linux SDK built a WASI application without access to the Nix store or external network. [WASI scope](compatibility.md#webassembly-application-output) | Covered for the host-assisted workflow on this candidate. |
| Windows AMD64 SDK | `sdk-mswin-amd64-archive`, `sdk-mswin-amd64-wine-check`. The exact `r392-235b7b` archive also built and ran native and actor applications on Windows 10 AMD64 with Nix unavailable. [Windows SDK](windows-sdk.md) | Covered for this candidate. |
| Windows ARM64 compiler | `compiler-mswin-arm64`, `compiler-mswin-arm64-wine-check`, `windows-arm64-wine-check`. The compiler and cross-built applications run in ARM64 Wine. The pinned ARM64 Rust tools in that guest also built and ran an emitted project. | Qualify the pinned frontend and application builds from an ARM64 Windows SDK. [Compiler qualification](windows-compiler-host.md) |

The `r392-235b7b` system checks passed the ARM64 Linux QEMU guest, the
native macOS ARM64 frontend and link checks, the Windows AMD64 SDK and
source-built GNU linker under Wine, both Windows ARM64 Wine probes, and
the WASI compiler probe.

The ARM64 hardware check booted Linux 6.18.64 with four virtual CPUs using
Apple's Virtualization framework. The guest had no Nix store, system
compiler, or network device beyond loopback. The relocated SDK ran the
Unicode macro example, matched pinned Elixir for the small codec and actor
lifecycle, and served the expected HTTP response. It tested actor runs
with one and four workers. The stripped small codec was 124,344 bytes.
[Apple's Linux virtual machine workflow](https://developer.apple.com/documentation/virtualization/creating-and-running-a-linux-virtual-machine)

For a direct build of a listed Nix output, run `nix build .#OUTPUT`.
For distribution archives, verify the compressed bytes and extract into a
fresh directory before testing the tools. Confirm that the output launches
with the platform runtime dependencies listed in the compatibility matrix.

The `r392-235b7b` outputs carry that exact compiler revision and had empty
Nix reference lists. All four compressed archives passed decompression
checks.

| Output | Bytes | SHA-256 |
| --- | ---: | --- |
| Linux AMD64 SDK archive | 414,004,314 | `f41802401f0e022eb81be8ad4a73313563e7f8381e028c00578d193e23b5b474` |
| Linux ARM64 SDK archive | 337,627,940 | `43765807ec9995ae9368145fe49e7312dbecbbddc63eb48c2a42dc072f8d6c73` |
| macOS ARM64 SDK archive | 195,681,340 | `07fa03cb448ee387c6a92bbec54a43cb3b93352d9bba652f65f9dc7092122e4c` |
| Windows AMD64 SDK archive | 219,890,395 | `e48659f08366d05a16b2534b25572acab56ee44429513952dac1d86e805d506f` |
| Windows AMD64 compiler | 3,154,944 | `454c674b9b25bafe38123d00c8e8629ef775ce109d72d77f12920ffd9973db95` |
| Windows ARM64 compiler | 2,740,224 | `2268ebca6d1265ee1690a8aaa580e679f10e3542c4438b1c0425d1a2aa0eb3c6` |
| WASI compiler | 2,759,778 | `cced4f1dd8195f777117830bf1309a3ffd2a4b97e826227cafed90e217957e0b` |

## Licenses and review

- [ ] Build `nix build .#application-notices` and verify the resulting
  `SHA256SUMS`. Include the project's MIT license and the applicable
  notices for each compiler, SDK and application.
  [Dependency inventory](dependencies.md)
- [ ] Confirm that each package that ships the compiler, every SDK and
  `compiler-wasi`, carries the license text of every third-party crate
  linked into `exn` and of the upstream code it adapts, and that a check
  holds it. `nix build .#compiler-notices` gathers the notices of the
  compiler's Cargo packages, which every such package carries in
  `share/exnative/notices/compiler`. Checks hold the copies in
  `compiler-wasi` and the Linux AMD64, Linux ARM64, Windows AMD64 and
  macOS ARM64 SDKs. Cargo resolution checks that each shipped compiler
  target excludes packages omitted from the notice set. Keep the audit
  of adapted upstream files open until those sources are accounted for.
- [ ] Record the reached dependencies and native libraries for each
  distributed executable. Check the source records for the exact bundled
  toolchain binaries, including the GNU components in the Windows SDK.
  [Windows notices and source materials](windows-sdk.md)
- [ ] Record the compatibility, delivery and license review evidence for
  the shipping revision. Describe remaining limitations where the
  [specification](ExNative-SPEC.md) excludes the behavior.

For `r392-235b7b`, the archived notice manifests verified 72 files for Linux
AMD64, 67 for Linux ARM64, 113 for macOS ARM64, and 74 for Windows AMD64. The
application notice package verified all 56 recorded checksums. Its MIT file
and the WASI package's MIT file matched the source license byte for byte.
The Windows GNU materials matched all 72 recorded source and notice checksums.
