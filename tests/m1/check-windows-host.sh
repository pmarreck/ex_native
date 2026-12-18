#!/usr/bin/env bash
set -euo pipefail

mode=${1:?compiler, frontend, sdk, or sdk-actors}
product=${2:?Windows artifact}
out=${3:?evidence directory}
fixture=${4:-}
# An SDK carries the license notices of every Cargo package its compiler is
# built from, which EXN_COMPILER_NOTICES names.
case $mode in
    sdk | sdk-actors)
        diff -r -- "${EXN_COMPILER_NOTICES:?}" "$product/share/exnative/notices/compiler"
        ;;
esac
export HOME="$PWD/home" WINEPREFIX="$PWD/wine-prefix" WINEARCH=win64
export XDG_CONFIG_HOME="$HOME/config" XDG_CACHE_HOME="$HOME/cache" XDG_DATA_HOME="$HOME/data"
export XDG_RUNTIME_DIR="$HOME/runtime"
export WINEDEBUG=-all WINEDLLOVERRIDES='mscoree,mshtml=' LANG=C.UTF-8
export ERL_FLAGS='+S 2:2' ERL_CRASH_DUMP_SECONDS=0
unset DISPLAY WAYLAND_DISPLAY WINEPATH
mkdir -p "$HOME" "$out"
install -d -m700 "$XDG_RUNTIME_DIR"

# A command under wine (the compiler, its Elixir frontend on a Windows
# BEAM, Rust's tools, a built program) starts slowly on a busy host, so it
# gets the idle limit too, with a backstop of 10 minutes, and its wall time
# goes to command-seconds.tsv in the evidence. The label keeps the last
# component of each path, so the evidence names no store path (the
# derivation allows no references).
limited() {
    local backstop=$1 start=$SECONDS status=0 label='' word
    shift
    for word in "$@"; do
        label+="${word##*[\\/]} "
    done
    bash "${EXN_PROGRESS_LIMIT:?}" "${EXN_CLI_HELPERS:?}" 60 "$backstop" "$@" || status=$?
    printf '%s\t%.120s\n' "$((SECONDS - start))" "${label//$'\n'/ }" >> "$out/command-seconds.tsv"
    return "$status"
}

run_windows() {
    limited 10m wine "$@"
}

# A build under wine compiles the program's Rust, and for an actor program
# the crates it uses, with the SDK's tools under emulation, which takes
# minutes on a busy host. So instead of a deadline it gets the idle limit
# and a backstop (tests/progress-limit.sh): it ends after 60 s in which it
# and every process it started used no CPU, or at 20 minutes. Each build's
# wall time goes to the evidence, which shows the backstop's margin.
# EXN_PROGRESS_LIMIT and EXN_CLI_HELPERS name tests/progress-limit.sh and
# tests/cli-helpers.sh.
run_windows_build() {
    local start=$SECONDS status=0
    bash "${EXN_PROGRESS_LIMIT:?}" "${EXN_CLI_HELPERS:?}" 60 20m wine "$@" || status=$?
    printf '%s\t%s %s\n' "$((SECONDS - start))" "$2" "${3##*\\}" >> "$out/build-seconds.tsv"
    return "$status"
}

audit_application() {
    local application=$1 report=$2 dll
    llvm-readobj --file-headers --coff-imports "$application" > "$out/$report.pe.txt"
    grep -Fx '  Machine: IMAGE_FILE_MACHINE_AMD64 (0x8664)' "$out/$report.pe.txt"
    grep -Fx '  Subsystem: IMAGE_SUBSYSTEM_WINDOWS_CUI (0x3)' "$out/$report.pe.txt"
    awk '/^Import [{]$|^DelayImport [{]$/ { active = 1 } active && /^  Name: / { print tolower($2) } /^}$/ { active = 0 }' \
        "$out/$report.pe.txt" | sort -u > "$out/$report.imports.txt"
    while IFS= read -r dll; do
        case "$dll" in
            api-ms-win-core-synch-l1-2-0.dll|advapi32.dll|bcrypt.dll|bcryptprimitives.dll|kernel32.dll|msvcrt.dll|ntdll.dll|userenv.dll|ws2_32.dll) ;;
            *) printf 'Unexpected Windows import in %s: %s\n' "$application" "$dll" >&2; exit 1 ;;
        esac
    done < "$out/$report.imports.txt"
    if LC_ALL=C grep -aqF '/nix/store/' "$application"; then
        printf 'Generated %s contains a Nix store path.\n' "$application" >&2
        exit 1
    fi
}

wine --version > "$out/wine.txt"
limited 10m wineboot --init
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

if [[ $mode == frontend ]]; then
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
    # This prefix contains only the pinned comparison distribution.
    # Run the reference programs here. The SDK tests use another prefix.
    reference() {
        local file=$1 source=$2 entry=$3
        shift 3
        cp -- "$file" "$source"
        run_windows "$win_erl" -noshell -elixir_root "$elixir_lib" -pa "$elixir_lib\elixir\ebin" \
            -s elixir start_cli -extra -r "C:\\$source" -e "$entry" "$@" | tr -d '\r'
    }
    argument=$'cafe\u0301🍊'
    reference "$5" 'Windows app café.ex' 'WindowsSdkApp.main()' -- "$argument" > "$out/beam.stdout"
    printf '5\n%s\ntrue\n0.125\n' "$argument" | diff -u - "$out/beam.stdout"
    reference "$6" 'Actor lifecycle.ex' 'ExNativeActorLifecycle.main()' > "$out/actor.beam.stdout"
    printf '%s\n' 'worker ready' 'hellohello' 'worker stopped' | diff -u - "$out/actor.beam.stdout"
    reference "$7" 'Shared TCP listener.ex' 'NativeSharedTcpListener.main()' > "$out/tcp.beam.stdout"
    grep -Fx 'listener accepted another connection after the worker exited' "$out/tcp.beam.stdout"
    reference "$8" 'Passive UDP.ex' 'NativeWindowsPassiveUdp.main()' > "$out/udp.beam.stdout"
    test "$(grep -Fxc '{:error, :emsgsize}' "$out/udp.beam.stdout")" = 2
else
    for component in frontend elixir erlang; do
        test ! -e "$sdk/lib/exnative/$component"
    done
    test -z "$(find "$sdk" -iname '*.beam' -print -quit)"

fi

if [[ $mode == compiler || $mode == frontend || $mode == sdk || $mode == sdk-actors ]]; then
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

if [[ $mode == sdk || $mode == sdk-actors ]]; then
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
    if ! run_windows_build "$exe" build "$source" --native --release --out 'C:\Windows app.exe' 2> build.stderr; then
        cat build.stderr >&2
        exit 1
    fi
    run_windows 'C:\Windows app.exe' "$argument" | tr -d '\r' > "$out/app.stdout"
    printf '5\n%s\ntrue\n0.125\n' "$argument" | diff -u - "$out/app.stdout"
    if ! run_windows_build "$exe" run "$source" --native -- "$argument" 2> run.stderr | tr -d '\r' > "$out/run.stdout"; then
        cat run.stderr >&2
        exit 1
    fi
    diff -u "$out/app.stdout" "$out/run.stdout"
    audit_application 'Windows app.exe' app
    install -Dm755 'Windows app.exe' "$out/bin/application.exe"
fi

if [[ $mode == sdk-actors ]]; then
    lifecycle_fixture=${6:?actor lifecycle example}
    tcp_fixture=${7:?shared TCP listener fixture}
    udp_fixture=${8:?passive UDP fixture}


    cp -- "$lifecycle_fixture" 'Actor lifecycle.ex'
    actor_source='C:\Actor lifecycle.ex'
    actor_exe='C:\Actor lifecycle.exe'
    if ! run_windows_build "$exe" build "$actor_source" --actor --release --workers 2 --out "$actor_exe" 2> actor-build.stderr; then
        cat actor-build.stderr >&2
        exit 1
    fi
    limited 10m env -u ERL_FLAGS wine "$actor_exe" | tr -d '\r' > "$out/actor.default.stdout"
    limited 10m env -u ERL_FLAGS EXN_WORKER_THREADS=1 wine "$actor_exe" |
        tr -d '\r' > "$out/actor.app.stdout"
    worker_status=0
    EXN_WORKER_THREADS=0 run_windows "$actor_exe" > "$out/actor.invalid.stdout" 2> "$out/actor.invalid.stderr" || worker_status=$?
    test "$worker_status" = 1
    test ! -s "$out/actor.invalid.stdout"
    grep -F 'EXN_WORKER_THREADS requires a positive integer' "$out/actor.invalid.stderr"
    if ! EXN_WORKER_THREADS=0 run_windows_build "$exe" run "$actor_source" --actor --workers 1 2> actor-run.stderr |
        tr -d '\r' > "$out/actor.run.stdout"; then
        cat actor-run.stderr >&2
        exit 1
    fi

    cp -- "$tcp_fixture" 'Shared TCP listener.ex'
    tcp_source='C:\Shared TCP listener.ex'
    tcp_exe='C:\Shared TCP listener.exe'
    if ! run_windows_build "$exe" build "$tcp_source" --actor --release --workers 1 --out "$tcp_exe" 2> tcp-build.stderr; then
        cat tcp-build.stderr >&2
        exit 1
    fi
    limited 10m env -u ERL_FLAGS wine "$tcp_exe" | tr -d '\r' > "$out/tcp.app.stdout"

    diff -u "$out/actor.default.stdout" "$out/actor.app.stdout"
    diff -u "$out/actor.default.stdout" "$out/actor.run.stdout"
    audit_application 'Actor lifecycle.exe' actor
    audit_application 'Shared TCP listener.exe' tcp
    grep -Fx 'ws2_32.dll' "$out/tcp.imports.txt"

    cp -- "$udp_fixture" 'Passive UDP.ex'
    udp_source='C:\Passive UDP.ex'
    udp_exe='C:\Passive UDP.exe'
    if ! run_windows_build "$exe" build "$udp_source" --actor --release --workers 1 --out "$udp_exe" 2> udp-build.stderr; then
        cat udp-build.stderr >&2
        exit 1
    fi
    limited 10m env -u ERL_FLAGS wine "$udp_exe" | tr -d '\r' > "$out/udp.app.stdout"
    audit_application 'Passive UDP.exe' udp
    grep -Fx 'ws2_32.dll' "$out/udp.imports.txt"
fi

test ! -L "$host_drive"
# wineserver -w waits for the server to exit, a few seconds after its last
# client; its own process does no work, which the idle limit would read as
# a hang, so a plain backstop many times that bounds it.
timeout 5m wineserver -w
