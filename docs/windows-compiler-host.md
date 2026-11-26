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
Native Windows hardware remains a separate qualification case. [Windows AMD64 SDK](windows-sdk.md) [Pinned OTP archive](https://github.com/erlang/otp/releases/tag/OTP-28.5.0.8) [Microsoft Visual C++ runtime documentation](https://learn.microsoft.com/en-us/cpp/windows/latest-supported-vc-redist)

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

The pinned OTP release provides Windows x86 and AMD64 archives. ARM64 OTP
packaging, frontend capture, application compilation on Windows, and physical
Windows host validation remain open.
[Pinned OTP release assets](https://github.com/erlang/otp/releases/expanded_assets/OTP-28.5.0.8)
