#!/usr/bin/env bash
set -euo pipefail

application=${1:?PE executable}
fixture=${2:?Elixir fixture}
out=${3:?test output}
export HOME="$TMPDIR/home" WINEPREFIX="$TMPDIR/wine-prefix"
export WINEDEBUG=-all WINEDLLOVERRIDES='mscoree,mshtml='
mkdir -p "$HOME" "$out"
unset DISPLAY WAYLAND_DISPLAY

wine --version > "$out/wine-version.txt"
for argument in --probe "display café🍊"; do
    if [[ $argument == --probe ]]; then case=flag; else case=unicode; fi
    elixir -r "$fixture" -e 'NativeCrossTarget.main()' -- "$argument" > "$out/$case.beam.stdout"
    wine "$application" "$argument" > "$out/$case.wine.stdout"
    diff -u "$out/$case.beam.stdout" "$out/$case.wine.stdout"
done
wineserver -w
printf '%s\n' 'Windows amd64 PE output matched pinned Elixir under Wine.'
