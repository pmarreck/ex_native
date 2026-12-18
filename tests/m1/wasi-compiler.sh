#!/usr/bin/env bash
set -euo pipefail

module=$1
frontend=$2
fixture=$3
notices=$4
application_notices=$5
compiler_notices=$6
source_application=$7
export ERL_FLAGS='+S 2:2'
work=$(mktemp -d)
cd "$work"
cp -- "$fixture" macro.ex

capture() {
    elixir -r "$frontend/capture.exs" -r "$frontend/bindings.exs" \
        -r "$frontend/closures.exs" -r "$frontend/enumerable_delegates.exs" \
        -r "$frontend/exchange.exs" "$frontend/main.exs" "$@"
}

guest() {
    wasmtime run -C cache=n --dir=. "$module" "$@"
}

test "$(od -An -tx1 -N8 "$module")" = ' 00 61 73 6d 01 00 00 00'
# The bundle carries the SDKs' notices, Elixir's Apache 2.0 license among
# them, for the code exn.wasm adapts from Elixir and OTP, and the notices of
# the Cargo packages the compiler is built from.
diff -r -- "$application_notices" "$notices/applications"
diff -r -- "$compiler_notices" "$notices/compiler"
grep -qF 'Apache License' "$notices/applications/elixir/LICENSE"
if grep -aqF /nix/store/ "$module"; then exit 1; fi
guest --about | grep -F 'PF=wasm32-wasip1 VARIANT=wasi'
# Keep the explicit frame input as a compatibility check. The source build
# was completed separately before this derivation acquired Elixir.
capture macro.ex macro.frame
guest check macro.ex --native --frontend-frame macro.frame
guest explain-reachability macro.ex --native --frontend-frame macro.frame > guest.json
exn explain-reachability macro.ex --native > host.json
diff -u host.json guest.json
guest emit-rust macro.ex --native --frontend-frame macro.frame --out-dir guest-package
exn emit-rust macro.ex --native --out-dir host-package
diff -qr host-package guest-package

cargo build --manifest-path guest-package/Cargo.toml --frozen --release --target wasm32-wasip1
elixir -r macro.ex -e 'PortableMain.main()' -- café > expected
wasmtime run -C cache=n guest-package/target/wasm32-wasip1/release/exnative-application.wasm café > actual
diff -u expected actual
wasmtime run -C cache=n "$source_application" café > direct
diff -u expected direct

expect_failure() {
    local expected=$1 status=0
    shift
    guest "$@" > stdout 2> stderr || status=$?
    if [[ $status -ne $expected ]]; then
        cat stderr >&2
        printf 'Expected WASI compiler exit %s, got %s\n' "$expected" "$status" >&2
        exit 1
    fi
    test ! -s stdout
}

cat > broken.ex <<'ELIXIR'
defmodule Incomplete do
ELIXIR
expect_failure 1 check broken.ex --native --diagnostics json
grep -F '"file":"broken.ex"' stderr
capture broken.ex broken.frame
expect_failure 1 check broken.ex --native --frontend-frame broken.frame --diagnostics json
grep -F '"file":"broken.ex"' stderr
expect_failure 2 check macro.ex --native --frontend-frame
grep -F -- '--frontend-frame' stderr
expect_failure 2 build macro.ex --native
grep -F 'use emit-rust in the WASI compiler' stderr
printf '%s\n' 'WASI compiler checked and emitted the same Rust as the native compiler'
