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
wine --version
wine /fixtures/probe.exe --probe > /tmp/flag.out
cmp /fixtures/flag.expected /tmp/flag.out
wine /fixtures/probe.exe 'display café🍊' > /tmp/unicode.out
cmp /fixtures/unicode.expected /tmp/unicode.out
wineserver -w
printf '%s\n' 'EXN_WINDOWS_ARM64_WINE_PROBE_PASSED'
