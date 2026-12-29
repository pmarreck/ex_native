#!/usr/bin/env bash
set -euo pipefail

sdk=${1:?relocatable SDK path}
busybox=${2:?static BusyBox path}
abi=${3:?Debian 12 runtime root}
shared_source=${4:?ExNative FFI input}
shared_libraries=${5:?FFI fixture directory}
tls_source=${6:?TLS startup project}
scratch=$(mktemp -d -t exnative-sdk-gnu-XXXXXXXX)
cleanup() {
    local status=$?
    trap - EXIT
    if [[ -s $scratch/build-seconds ]]; then
        printf 'GNU SDK build wall times, in seconds:\n' >&2
        cat -- "$scratch/build-seconds" >&2
    fi
    rm -rf -- "$scratch"
    exit "$status"
}
trap cleanup EXIT

mkdir -p "$scratch"/{bin,work}
: > "$scratch/bin/busybox"
"$busybox" --list | while IFS= read -r applet; do
    [[ $applet == busybox ]] || ln -s -- busybox "$scratch/bin/$applet"
done

cat > "$scratch/work/text.ex" <<'ELIXIR'
defmodule PortableGnuText do
  def main do
    [text] = System.argv()
    IO.puts(Regex.match?(~r/^café/u, text))
    handle = ExNative.Regex.jit!(~r/(*LIMIT_DEPTH=1)^(café)/u)
    true = ExNative.Regex.match?(handle, text)
    IO.puts(Float.to_string(:math.sqrt(1.5625)))
  end
end
ELIXIR

sdk_path='/SDK with spaces'
# A build runs under tests/progress-limit.sh instead of a deadline, as
# release builds take minutes on a busy host: it ends after 60 s in which
# it and every process it started used no CPU, or at a backstop of 20
# minutes, either way with a report of its processes. Each build's wall
# time is reported at the end, which shows the backstop's margin.
# EXN_PROGRESS_LIMIT and EXN_CLI_HELPERS name tests/progress-limit.sh and
# tests/cli-helpers.sh. A run of a built program keeps its deadline, which
# is many times what the program takes.
build() {
    local start=$SECONDS status=0
    build_limited "$@" || status=$?
    printf '%s\t%s\n' "$((SECONDS - start))" "$1" >> "$scratch/build-seconds"
    return "$status"
}

build_limited() {
    bash "${EXN_PROGRESS_LIMIT:?}" "${EXN_CLI_HELPERS:?}" 60 20m bwrap --unshare-all --die-with-parent --clearenv \
        --ro-bind "$scratch/bin" /bin --ro-bind "$busybox" /bin/busybox \
        --ro-bind "$sdk" "$sdk_path" --bind "$scratch/work" /work \
        --ro-bind "$shared_source" /work/shared.ex \
        --ro-bind "$tls_source" /work/tls-startup \
        --chdir /work --dev /dev --proc /proc --tmpfs /tmp --dir /home \
        --setenv HOME /home --setenv PATH /bin --setenv LANG C.UTF-8 \
        /bin/sh -c 'test ! -e /nix && test ! -e /lib64 && test ! -e /usr/bin &&
            ! command -v cc && ! command -v ld && exec "$@"' sh "$sdk_path/bin/exn" \
        build "$@" --dynamic --release
}

run() {
    local application=$1
    shift
    timeout 20s bwrap --unshare-all --die-with-parent --clearenv \
        --ro-bind "$abi/lib" /lib --ro-bind "$abi/lib64" /lib64 \
        --ro-bind "$abi/usr/lib" /usr/lib --ro-bind "$busybox" /bin/sh \
        --ro-bind "$scratch/work/$application" /application \
        --ro-bind "$shared_libraries" '/ffi libraries' --chdir / \
        --setenv PATH /unavailable \
        /bin/sh -c 'test ! -e /nix && test ! -e "/SDK with spaces" && exec /application "$@"' sh "$@"
}

for application in shared text; do
    if ! build "$application.ex" --native --out "$application" > "$scratch/$application.build" 2>&1; then
        cat "$scratch/$application.build" >&2
        exit 1
    fi
done
build tls-startup --actor --entry Service.main/0 --workers 4 --out tls
run tls > "$scratch/tls.actual"
printf '%s\n' 'TLS ready' 'TLS restarted' | diff -u - "$scratch/tls.actual"
printf '%s\n' library value 31 32 211 33 2.5 24 54 > "$scratch/shared.expected"
printf '%s\n' true 1.25 > "$scratch/text.expected"
run shared '/ffi libraries/library one.so' '/ffi libraries/library two.so' > "$scratch/shared.actual"
run text café🍊 > "$scratch/text.actual"
diff -u "$scratch/shared.expected" "$scratch/shared.actual"
diff -u "$scratch/text.expected" "$scratch/text.actual"
for application in shared text tls; do
    binary="$scratch/work/$application"
    [[ -f $binary && -x $binary && ! -L $binary ]]
    readelf -lWdV "$binary" > "$scratch/elf.info"
    grep -F 'Requesting program interpreter: /lib64/ld-linux-x86-64.so.2' "$scratch/elf.info"
    if grep -Eq 'RPATH|RUNPATH|GLIBC_PRIVATE' "$scratch/elf.info" ||
        LC_ALL=C grep -aqF -- /nix/store/ "$binary"; then
        printf 'Nonportable ELF metadata in %s\n' "$application" >&2
        exit 1
    fi
    sed -nE 's/^.*Name: (GLIBC_[0-9.]+).*Flags: none.*$/\1/p' "$scratch/elf.info" > "$scratch/strong-abi"
    printf '%s uses up to %s and is %s bytes\n' "$application" \
        "$(sort -V "$scratch/strong-abi" | tail -1)" "$(stat -c %s "$binary")"
done
printf '%s\n' 'Relocated SDK compiled dynamic FFI, PCRE2, and Ryu applications without Nix or a host compiler.'
