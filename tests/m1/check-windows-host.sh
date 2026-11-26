#!/usr/bin/env bash
set -euo pipefail

mode=${1:?compiler or frontend}
product=${2:?Windows artifact}
out=${3:?evidence directory}
fixture=${4:-}
export HOME="$PWD/home" WINEPREFIX="$PWD/wine-prefix" WINEARCH=win64
export XDG_CONFIG_HOME="$HOME/config" XDG_CACHE_HOME="$HOME/cache" XDG_DATA_HOME="$HOME/data"
export XDG_RUNTIME_DIR="$HOME/runtime"
export WINEDEBUG=-all WINEDLLOVERRIDES='mscoree,mshtml=' LANG=C.UTF-8
export ERL_FLAGS='+S 2:2' ERL_CRASH_DUMP_SECONDS=0
unset DISPLAY WAYLAND_DISPLAY WINEPATH
mkdir -p "$HOME" "$out"
install -d -m700 "$XDG_RUNTIME_DIR"

run_windows() {
    timeout 45s wine "$@"
}

wine --version > "$out/wine.txt"
timeout 45s wineboot --init
sdk="$WINEPREFIX/drive_c/Moved Windows SDK"
win_sdk='C:\Moved Windows SDK'
mkdir -p "$sdk"
cp -R -- "$product/." "$sdk/"
cd "$WINEPREFIX/drive_c"
exe="$win_sdk\bin\exn.exe"

# Remove only the host drive mapping created in this disposable Wine prefix.
host_drive="$WINEPREFIX/dosdevices/z:"
sentinel="Z:${product//\//\\}\bin\exn.exe"
if ! run_windows "$sentinel" --about > /dev/null; then
    printf 'Wine could not open the known input before removing the host drive.\n' >&2
    exit 1
fi
test "$(readlink "$host_drive")" = '/'
printf 'Temporary Wine drive z: mapped to %s before unlink\n' "$(readlink "$host_drive")"
unlink "$host_drive"
if run_windows "$sentinel" --about > /dev/null 2>&1; then
    printf 'Wine can still open the known input through the removed host drive.\n' >&2
    exit 1
fi
test ! -L "$host_drive"
printf '%s\n' 'The Windows process cannot open the original Nix input.' > "$out/isolation.txt"

PF=linux-arm64 VARIANT=musl run_windows "$exe" --about | tr -d '\r' > "$out/about.txt"
run_windows "$exe" --help | tr -d '\r' > "$out/help.txt"
run_windows "$exe" version --verbose | tr -d '\r' > "$out/version.txt"
[[ $(wc -l < "$out/about.txt") == 1 ]]
grep -E '^exnative .+ \| Elixir to native executables \| PF=mswin-amd64$' "$out/about.txt"
grep -F 'exn emit-rust SOURCE' "$out/help.txt"
grep -Fx 'Elixir 1.20.5 / OTP 28.5.0.8' "$out/version.txt"
grep -Fx 'Rust nightly-2026-11-15 / x86_64-pc-windows-gnu' "$out/version.txt"

if [[ $mode == frontend || $mode == sdk ]]; then
    runtime="$sdk/lib/exnative/erlang"
    otp_bins=("$runtime"/erts-*/bin/beam.smp.dll)
    (( ${#otp_bins[@]} == 1 ))
    for binary in "$runtime/bin/erl.exe" "${otp_bins[0]}"; do
        llvm-readobj --file-headers --coff-imports "$binary" > "$out/${binary##*/}.pe.txt"
        grep -Fx '  Machine: IMAGE_FILE_MACHINE_AMD64 (0x8664)' "$out/${binary##*/}.pe.txt"
    done
    for dll in MSVCP140.dll VCRUNTIME140.dll VCRUNTIME140_1.dll; do
        grep -Fi "Name: $dll" "$out/beam.smp.dll.pe.txt"
    done

    win_erl="$win_sdk\lib\exnative\erlang\bin\erl.exe"
    run_windows "$win_erl" -noshell -eval '{ok,V} = file:read_file(filename:join([code:root_dir(), "releases", erlang:system_info(otp_release), "OTP_VERSION"])), io:format("~p ~s~n", [os:type(), string:trim(V)]), halt().' |
        tr -d '\r' > "$out/erlang.txt"
    grep -Fx '{win32,nt} 28.5.0.8' "$out/erlang.txt"
    elixir_lib="$win_sdk\lib\exnative\elixir\lib"
    run_windows "$win_erl" -noshell -elixir_root "$elixir_lib" -pa "$elixir_lib\elixir\ebin" \
        -s elixir start_cli -extra --version | tr -d '\r' > "$out/elixir.txt"
    grep -E '^Elixir 1\.20\.5 \(' "$out/elixir.txt"

    cp -- "$fixture" "$WINEPREFIX/drive_c/macro café.ex"
    source='C:\macro café.ex'
    generated='C:\generated café'
    run_windows "$exe" check "$source" --native > "$out/check.txt"
    run_windows "$exe" emit-rust "$source" --native --out-dir "$generated" > "$out/emit.txt"
    text='café🍊'
    hash=$(printf '%s' "$text" | sha256sum)
    literal=$(printf '%s|%s' "$text" "${hash%% *}" | od -An -v -t u1 | xargs | sed 's/ /, /g')
    grep -F "&[$literal]" "$WINEPREFIX/drive_c/generated café/src/main.rs" > "$out/macro-literal.txt"
    if LC_ALL=C grep -arFq '/nix/store/' "$WINEPREFIX/drive_c/generated café"; then
        printf '%s\n' 'Generated Rust contains a Nix store path.' >&2
        exit 1
    fi
elif [[ $mode != compiler ]]; then
    printf 'Unknown Windows host check: %s\n' "$mode" >&2
    exit 1
fi

if [[ $mode == sdk ]]; then
    app_fixture=${5:?Windows-hosted build fixture}
    export CARGO_NET_OFFLINE=true CARGO_TERM_COLOR=never CARGO_TERM_PROGRESS_WHEN=never
    win_rust="$win_sdk\lib\exnative\rust"
    win_ld="$win_rust\lib\rustlib\x86_64-pc-windows-gnu\bin\self-contained\ld.exe"
    run_windows "$win_rust\bin\rustc.exe" --version --verbose | tr -d '\r' > "$out/rustc.txt"
    run_windows "$win_rust\bin\cargo.exe" --version | tr -d '\r' > "$out/cargo.txt"
    run_windows "$win_ld" --version | tr -d '\r' > "$out/linker.txt"
    grep -Fx 'host: x86_64-pc-windows-gnu' "$out/rustc.txt"
    grep -F 'release: 1.102.0-nightly' "$out/rustc.txt"
    grep -F 'cargo 1.102.0-nightly' "$out/cargo.txt"
    grep -Fx 'GNU ld (GNU Binutils) 2.44' "$out/linker.txt"
    test "$(run_windows "$win_rust\bin\rustc.exe" --print sysroot | tr -d '\r')" = "$win_rust"

    cp -- "$app_fixture" "$WINEPREFIX/drive_c/Windows app café.ex"
    source='C:\Windows app café.ex'
    argument=$'cafe\u0301🍊'
    run_windows "$win_erl" -noshell -elixir_root "$elixir_lib" -pa "$elixir_lib\elixir\ebin" \
        -s elixir start_cli -extra -r "$source" -e 'WindowsSdkApp.main()' -- "$argument" |
        tr -d '\r' > "$out/beam.stdout"
    printf '5\n%s\n' "$argument" | diff -u - "$out/beam.stdout"
    if ! run_windows "$exe" build "$source" --native --release --out 'C:\Windows app.exe' 2> build.stderr; then
        cat build.stderr >&2
        exit 1
    fi
    run_windows 'C:\Windows app.exe' "$argument" | tr -d '\r' > "$out/app.stdout"
    diff -u "$out/beam.stdout" "$out/app.stdout"
    if ! run_windows "$exe" run "$source" --native -- "$argument" 2> run.stderr | tr -d '\r' > "$out/run.stdout"; then
        cat run.stderr >&2
        exit 1
    fi
    diff -u "$out/beam.stdout" "$out/run.stdout"
    llvm-readobj --file-headers --coff-imports 'Windows app.exe' > "$out/app.pe.txt"
    grep -Fx '  Machine: IMAGE_FILE_MACHINE_AMD64 (0x8664)' "$out/app.pe.txt"
    grep -Fx '  Subsystem: IMAGE_SUBSYSTEM_WINDOWS_CUI (0x3)' "$out/app.pe.txt"
    awk '/^Import [{]$|^DelayImport [{]$/ { active = 1 } active && /^  Name: / { print tolower($2) } /^}$/ { active = 0 }' \
        "$out/app.pe.txt" | sort -u > "$out/app.imports.txt"
    while IFS= read -r dll; do
        case "$dll" in
            api-ms-win-core-synch-l1-2-0.dll|advapi32.dll|bcrypt.dll|bcryptprimitives.dll|kernel32.dll|msvcrt.dll|ntdll.dll|userenv.dll|ws2_32.dll) ;;
            *) printf 'Unexpected Windows application import: %s\n' "$dll" >&2; exit 1 ;;
        esac
    done < "$out/app.imports.txt"
    if LC_ALL=C grep -aqF '/nix/store/' 'Windows app.exe'; then
        printf '%s\n' 'Generated application contains a Nix store path.' >&2
        exit 1
    fi
    install -Dm755 'Windows app.exe' "$out/bin/application.exe"
fi

test ! -L "$host_drive"
timeout 45s wineserver -w
