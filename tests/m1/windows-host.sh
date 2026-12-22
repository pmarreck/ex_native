#!/usr/bin/env bash
set -euo pipefail

# shellcheck source=../cli-helpers.sh
source "$1"
compiler=${2:?development compiler}
sdk=${3:?portable toolchain fixture}
fixture=${4:?application fixture}
ffi=${5:?FFI fixture}
pe_check=${6:?PE inspector}
wine_check=${7:?Wine comparison}
setup windows
# The host compiler must accept source without a VM. The Wine check
# invokes pinned Elixir separately to produce its expected output.
test_env+=(EXN_ELIXIR=/unavailable EXN_FRONTEND=/unavailable EXN_PARSER=/unavailable)
exn=$compiler/bin/exn

cat >regex.ex <<'ELIXIR'
defmodule WindowsRegex do
  def main, do: IO.puts(Regex.match?(~r/^café/u, "café"))
end
ELIXIR
cat >float-text.ex <<'ELIXIR'
defmodule WindowsFloatText do
  def main, do: IO.puts(Float.to_string(1.25))
end
ELIXIR

for arch in amd64 arm64; do
    platform=mswin-$arch
    mkdir "$arch"
    cd -- "$arch"
    ln -s -- "$fixture" cross-target.ex
    run 0 "$exn" check cross-target.ex --native --platform "$platform"
    run 0 "$exn" build cross-target.ex --native --platform "$platform" --release
    mkdir release-pe
    bash "$pe_check" cross-target.exe release-pe "$arch"
    run 0 nix-store -q --references "$(realpath cross-target.exe)"
    [[ ! -s $stdout ]] || die "Nix runtime references in $platform release"
    run 0 "$exn" build cross-target.ex --native --platform "$platform" --out 'debug application.exe'
    mkdir debug-pe
    bash "$pe_check" 'debug application.exe' debug-pe "$arch"
    run 0 nix-store -q --references "$(realpath 'debug application.exe')"
    [[ ! -s $stdout ]] || die "Nix runtime references in $platform debug"

    run 2 "$exn" build cross-target.ex --actor --platform "$platform" --out unsupported.exe --diagnostics json
    last_diagnostic EXN-INVOCATION "$platform requires --native and does not accept --link-static"
    [[ ! -e unsupported.exe ]] || die "unsupported actor build published output"
    run 2 "$exn" build cross-target.ex --native --platform "$platform" --link-static missing.a --diagnostics json
    last_diagnostic EXN-INVOCATION "$platform requires --native and does not accept --link-static"
    run 2 "$exn" build cross-target.ex --native --platform "$platform" --dynamic --diagnostics json
    last_diagnostic EXN-INVOCATION '--dynamic cannot be combined with --platform or another --dynamic'
    run 2 "$exn" build cross-target.ex --native --dynamic --platform "$platform" --diagnostics json
    last_diagnostic EXN-INVOCATION '--platform cannot be combined with --dynamic or another --platform'
    for profile in --small --fast; do
        run 2 "$exn" build cross-target.ex --native --platform "$platform" "$profile" --diagnostics json
        last_diagnostic EXN-INVOCATION "$platform requires the release or debug profile"
    done
    run 1 "$exn" check "$ffi" --native --platform "$platform" --diagnostics json
    last_diagnostic EXN-FFI 'C FFI requires a host application target'
    run 1 "$exn" build ../regex.ex --native --platform "$platform" --out unsupported.exe --diagnostics json
    last_diagnostic EXN-TARGET "$platform does not include the PCRE2 regular expression runtime"
    run 1 "$exn" build ../float-text.ex --native --platform "$platform" --out unsupported.exe --diagnostics json
    last_diagnostic EXN-TARGET "$platform does not include the OTP Ryu float formatting runtime"
    [[ ! -e unsupported.exe ]] || die "unsupported runtime build published output"
    run 2 "$exn" run cross-target.ex --native --platform "$platform" --diagnostics json
    last_diagnostic EXN-INVOCATION 'unexpected or repeated argument --platform'
    run 1 "$sdk/bin/exn" build cross-target.ex --native --platform "$platform" --out unsupported.exe --diagnostics json
    last_diagnostic EXN-BUILD "the portable toolchain does not include a $platform application target"
    [[ ! -e unsupported.exe ]] || die "unavailable portable target published output"
    cd -- ..
done

mkdir mismatch
if bash "$pe_check" amd64/cross-target.exe mismatch arm64 >"$stdout" 2>"$stderr"; then
    die 'ARM64 header check accepted an amd64 image'
fi
run 0 bash "$wine_check" "$work/amd64/cross-target.exe" "$fixture" "$work/wine"
cat "$stdout"
printf '%s\n' 'Windows development CLI builds passed for amd64 and ARM64.'
