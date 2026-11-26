# Windows compiler host qualification

The `compiler-mswin-amd64` package contains a Windows console `bin/exn.exe`
compiled with pinned Rust and MinGW. It reports `PF=mswin-amd64` and uses the
Windows system libraries listed by the PE import check.

```bash
nix build .#compiler-mswin-amd64
nix build .#compiler-mswin-amd64-wine-check
nix build .#frontend-mswin-amd64-wine-check
```

The frontend check copies `frontend-mswin-amd64-fixture` into a temporary Wine
prefix and runs Windows `exn`, Elixir 1.20.5, and Erlang/OTP 28.5.0.8. The
fixture covers `exn check` and `exn emit-rust`. It keeps compiler, frontend,
and runtime paths relative to the moved directory. The test removes Wine's
default host-drive mapping and confirms it can no longer open the original
Nix input. A Unicode filename and a macro that normalizes text and computes
a SHA-256 digest exercise the full frontend capture path.

The stock Windows OTP archive requires Microsoft's Visual C++ Redistributable
on a conventional Windows host. Wine supplies its own implementations for the
runtime check. The launcher and PE check use pinned Wine 11.0 on Linux AMD64.
The relocated SDK also built applications on Windows 10 AMD64.
[Windows AMD64 SDK](windows-sdk.md) [Pinned OTP archive](https://github.com/erlang/otp/releases/tag/OTP-28.5.0.8) [Microsoft Visual C++ runtime documentation](https://learn.microsoft.com/en-us/cpp/windows/latest-supported-vc-redist)

The `compiler-mswin-arm64` package builds a Windows ARM64 `bin/exn.exe`
with pinned Rust, LLVM and MinGW UCRT. The PE check verifies its machine
header, console subsystem, system DLL imports and empty Nix references.
The optional guest check runs `--about`, `--help` and `version --verbose`
under ARM64 Wine in a full AArch64 Linux QEMU guest. It runs the relocated
compiler from the Wine `C:` drive after removing the guest's `Z:` mapping.

```bash
nix build .#compiler-mswin-arm64
nix build .#compiler-mswin-arm64-wine-check
```

The `nightly-2026-11-15` Rust pin publishes ARM64-hosted Cargo, rustc, the
standard library, and the MinGW component. The `rust-mswin-arm64` build
stages those four components and the bundled Rust linker. It records the
upstream archive hashes and includes their notices.
[Rust Windows GNU LLVM host support](https://doc.rust-lang.org/rustc/platform-support/windows-gnullvm.html)

```bash
nix build .#rust-mswin-arm64
nix build .#windows-arm64-wine-check
```

The Wine check runs the cross-built application, then relocates the emitted
Rust project and the ARM64 toolchain onto the guest's Windows drive. It
verifies that the original host-drive path is inaccessible before Cargo
builds with `--frozen --offline`. Both executables use the same pinned
Elixir oracle for a flag and a Unicode argument.

An offline actor probe also built the lifecycle example with vendored Tokio
1.48.0 and this ARM64 toolchain. Its output matched pinned Elixir at one
and four workers in the ARM64 Wine guest.

An experimental LLVM-MinGW cross-build produced ARM64 PE files for the
pinned OTP emulator, `erl.exe`, `erlexec.dll`, and the crypto NIFs. The
probe disabled OTP's built-in `:socket` NIF. The stock launcher reported
ERTS 16.4.0.7 under ARM64 Wine. Instrumented builds reached kernel
application startup. Both the JIT and interpreter raised an access
violation in `garbage_collect` during that step. The fault also occurred
with full-sweep collections forced. Separately, a source-built
ARM64 OpenSSL 3.5.9 executable produced the expected SHA-256 digest in the
same guest setup.

The interpreter trace located a boxed null term in a hash-array mapped trie
node. Under the ARM64 Windows ABI, OTP's 64-bit map hash reached a Clang
intrinsic whose `unsigned long` input is 32 bits. A compiler control
confirmed that the original expression emitted a 32-bit leading-zero
count. Changing the intrinsic to accept the full 64-bit hash let the
interpreter finish starting the kernel and standard library. It then
printed the correct OTP release repeatedly during the diagnostic evaluation
until the probe timed out. Through the stock launcher, both the patched JIT
and interpreter then passed a 512-entry map test across garbage collection.
Elixir 1.20.5 ran in both variants and produced the expected SHA-256 using
the ARM64 crypto NIF. Both tests ran in ARM64 Wine with the host drive
unmapped.
[Pinned map intrinsic](https://github.com/erlang/otp/blob/OTP-28.5.0.8/erts/emulator/beam/erl_map.h)
[Windows integer widths](https://learn.microsoft.com/en-us/windows/win32/winprog64/abstract-data-models)

The experimental SDK also ran `r392-235b7b exn check` on a Unicode source
filename with `ELIXIR_ERL_OPTIONS=-noinput`. The next `exn emit-rust` call
timed out. Invoking the pinned frontend directly produced frames for both
the Unicode macro and the actor lifecycle example.

The pinned OTP source includes native ARM64 and x64-to-ARM64 Windows build
modes. Its release provides Windows x86 and AMD64 archives. The ARM64 SDK
still needs a reproducible OTP build, repeatable capture through `exn`,
and hosted application verification on Windows ARM64.
[Pinned OTP build script](https://github.com/erlang/otp/blob/OTP-28.5.0.8/otp_build) · [Pinned OTP release assets](https://github.com/erlang/otp/releases/expanded_assets/OTP-28.5.0.8)
