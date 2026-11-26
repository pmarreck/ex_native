#!/bin/busybox sh
set -eu
/bin/busybox mount -t devtmpfs devtmpfs /dev
exec </dev/console >/dev/console 2>&1
trap '/bin/busybox poweroff -f' EXIT
export PATH=/bin HOME=/home LANG=C.UTF-8
export WINEPREFIX=/home/prefix WINEDEBUG=-all WINEDLLOVERRIDES='mscoree,mshtml='
mount -t proc proc /proc
mount -t sysfs sysfs /sys
mkdir -p /dev/pts /dev/shm
mount -t devpts devpts /dev/pts
test "$(uname -m)" = aarch64
wine_root=$(cat /fixtures/wine-root)
export PATH="$wine_root/bin:$PATH"
case "$(cat /fixtures/test-mode)" in
    application)
        wine --version
        wine /fixtures/probe.exe --probe > /tmp/flag.out
        cmp /fixtures/flag.expected /tmp/flag.out
        wine /fixtures/probe.exe 'display café🍊' > /tmp/unicode.out
        cmp /fixtures/unicode.expected /tmp/unicode.out
        original='Z:\fixtures\flag.expected'
        wine cmd /d /c type "$original" > /tmp/host-drive.raw
        grep -Fq -- '--probe says' /tmp/host-drive.raw
        drive="$WINEPREFIX/drive_c"
        project="$drive/Moved Windows Project"
        rust="$drive/Moved Windows Rust"
        test ! -e "$project"
        test ! -e "$rust"
        ls -ld /fixtures/project /fixtures/rust "$drive"
        mv /fixtures/project "$project"
        mv /fixtures/rust "$rust"
        host_drive="$WINEPREFIX/dosdevices/z:"
        test "$(readlink "$host_drive")" = /
        printf 'Temporary Wine map %s points to / before unlink\n' "$host_drive"
        unlink "$host_drive"
        test ! -L "$host_drive"
        test -f /fixtures/flag.expected
        if wine cmd /d /c type "$original" >/dev/null 2>&1; then
            printf '%s\n' 'Wine can still open the host fixture after unlinking Z:.' >&2
            exit 1
        fi
        cargo='C:\Moved Windows Rust\bin\cargo.exe'
        rustc='C:\Moved Windows Rust\bin\rustc.exe'
        wine "$cargo" -V
        wine "$rustc" -vV > /tmp/rustc.raw
        tr -d '\r' < /tmp/rustc.raw > /tmp/rustc.out
        grep -Fx 'host: aarch64-pc-windows-gnullvm' /tmp/rustc.out
        cd "$project"
        export RUSTC="$rustc" CARGO_HOME='C:\Cargo scratch' CARGO_NET_OFFLINE=true
        export RUSTFLAGS='-Clinker=rust-lld.exe -Clink-self-contained=yes'
        export CARGO_TERM_COLOR=never CARGO_TERM_PROGRESS_WHEN=never
        wine "$cargo" build --frozen --offline --release --target aarch64-pc-windows-gnullvm
        built='C:\Moved Windows Project\target\aarch64-pc-windows-gnullvm\release\exnative-application.exe'
        wine "$built" --probe > /tmp/hosted-flag.out
        cmp /fixtures/flag.expected /tmp/hosted-flag.out
        wine "$built" 'display café🍊' > /tmp/hosted-unicode.out
        cmp /fixtures/unicode.expected /tmp/hosted-unicode.out
        printf '\n%s\n' 'EXN_WINDOWS_ARM64_HOSTED_BUILD_PASSED'
        wineserver -w
        printf '%s\n' 'EXN_WINDOWS_ARM64_WINE_PROBE_PASSED'
        ;;
    compiler)
        wine --version > /tmp/wine.out
        original='Z:\fixtures\probe.exe'
        wine "$original" --about >/dev/null
        moved="$WINEPREFIX/drive_c/Moved Windows Compiler"
        mkdir -p "$moved"
        cp /fixtures/probe.exe "$moved/exn.exe"
        exe='C:\Moved Windows Compiler\exn.exe'

        host_drive="$WINEPREFIX/dosdevices/z:"
        test "$(readlink "$host_drive")" = /
        printf 'Temporary Wine map %s points to / before unlink\n' "$host_drive"
        unlink "$host_drive"
        if wine "$original" --about >/dev/null 2>&1; then
            printf '%s\n' 'Wine can still open the original input after unlinking Z:.' >&2
            exit 1
        fi
        test ! -L "$host_drive"

        PF=linux-amd64 VARIANT=musl wine "$exe" --about > /tmp/about.raw
        wine "$exe" --help > /tmp/help.raw
        wine "$exe" version --verbose > /tmp/version.raw
        for field in about help version; do
            tr -d '\r' < "/tmp/$field.raw" > "/tmp/$field.out"
        done
        test "$(wc -l < /tmp/about.out)" -eq 1
        grep -Eq '^exnative .+ \| Elixir to native executables \| PF=mswin-arm64$' /tmp/about.out
        grep -Fq 'exn emit-rust SOURCE' /tmp/help.out
        grep -Fxq 'Elixir 1.20.5 / OTP 28.5.0.8' /tmp/version.out
        grep -Fxq 'Frontend protocol 1' /tmp/version.out
        grep -Fxq 'Adapter registry 1' /tmp/version.out
        grep -Fxq 'Rust nightly-2026-11-15 / aarch64-pc-windows-gnullvm' /tmp/version.out
        for field in about help version wine; do
            printf 'EXN_%s_BEGIN\n' "$field"
            cat "/tmp/$field.out"
            printf 'EXN_%s_END\n' "$field"
        done
        wineserver -w
        printf '%s\n' 'EXN_WINDOWS_ARM64_COMPILER_PROBE_PASSED'
        ;;
    *) exit 1 ;;
esac
