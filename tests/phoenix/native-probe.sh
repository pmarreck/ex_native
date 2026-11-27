#!/usr/bin/env bash
# Stage the generated Phoenix acceptance application with its locked
# dependencies and record what the native compiler reports for it.
set -uo pipefail

source_tree=$1
dependencies=$2
out=$3
git_assets=$4
frontend=$5
profile=$6
shift 6
work=$(mktemp -d "$TMPDIR/exnative-phoenix-native.XXXXXXXX") || exit

fail() {
    printf 'Phoenix native staging failed: %s\n' "$*" >&2
    exit 1
}

mkdir -p "$work/project" "$work/home" "$out" || exit
export HOME=$work/home
export MIX_HOME=$HOME/mix
export HEX_HOME=$HOME/hex
export HEX_OFFLINE=1
export MIX_ENV=${EXN_PHOENIX_MIX_ENV:-prod}
export MIX_DEPS_PATH=$work/project/deps
export GIT_CONFIG_NOSYSTEM=1
export GIT_CONFIG_GLOBAL=/dev/null
cp -r --no-preserve=mode,ownership "$source_tree/." "$work/project/" || exit
cp -r --no-preserve=mode,ownership "$dependencies/." "$MIX_DEPS_PATH" || exit
cd "$work/project" || exit
cmp -s mix.lock "$MIX_DEPS_PATH/exnative.fixture.lock" || fail 'source lock differs from pinned dependency bundle'

# Mix validates Git dependencies from their checkout metadata.
source "$git_assets" || exit
stage_git_assets "$MIX_DEPS_PATH" "$work" "$@" || fail 'Git dependencies could not be verified'

status=0
started=$EPOCHREALTIME
# PROBE_TARGET selects the target; a Phoenix server needs actor processes.
exn check . "--${PROBE_TARGET:-native}" --diagnostics json > "$out/stdout" 2> "$out/diagnostics.jsonl" || status=$?
printf '%s\n' "$status" > "$out/status"
printf '%s\n' "$started" "$EPOCHREALTIME" > "$out/elapsed"
printf 'MIX_ENV=%s exit=%s\n' "$MIX_ENV" "$status"
jq -r 'select(.severity == "error") | "\(.code) \(.message | split("\n")[0])"' "$out/diagnostics.jsonl" |
    head -n 40 || cat "$out/diagnostics.jsonl"

# Keep the compiled project and dependency bytecode for the inventory.
mkdir "$out/lib" || exit
for app in "$work/project/_build/$MIX_ENV/lib"/*; do
    [[ -d $app/ebin ]] || continue
    mkdir "$out/lib/${app##*/}" && cp -r "$app/ebin" "$out/lib/${app##*/}/ebin" || exit
done

# Measure the frontend frame for the already compiled project: capture and
# conversion time, and the frame size the compiler must accept.
started=$EPOCHREALTIME
elixir -r "$frontend/capture.exs" -r "$frontend/bindings.exs" -r "$frontend/closures.exs" \
    -r "$frontend/enumerable_delegates.exs" -r "$frontend/exchange.exs" "$frontend/main.exs" \
    . "$work/frame" > "$out/frontend.out" 2>&1 || fail 'direct frontend run failed'
printf 'frontend seconds: %s\nframe bytes: %s\n' \
    "$(bc <<< "$EPOCHREALTIME - $started")" "$(stat -c %s "$work/frame")" | tee "$out/frame.txt"

# Where frontend time and frame bytes go.
elixir -r "$frontend/capture.exs" -r "$frontend/bindings.exs" -r "$frontend/closures.exs" \
    -r "$frontend/enumerable_delegates.exs" -r "$frontend/exchange.exs" "$profile" \
    "$frontend" . "$work/frame-profile" "$out/profile" > "$out/profile.out" 2>&1 || fail 'frontend profile failed'
