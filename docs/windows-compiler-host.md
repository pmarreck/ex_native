# Windows AMD64 compiler and frontend qualification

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
Native Windows hardware and a Windows-hosted application build toolchain remain
separate qualification cases. [Pinned OTP archive](https://github.com/erlang/otp/releases/tag/OTP-28.5.0.8) [Microsoft Visual C++ runtime documentation](https://learn.microsoft.com/en-us/cpp/windows/latest-supported-vc-redist)
