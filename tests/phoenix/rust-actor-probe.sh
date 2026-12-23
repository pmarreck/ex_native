#!/usr/bin/env bash
# Stage the generated Phoenix acceptance application with its locked
# dependencies and record what the independent Rust frontend reports for the
# actor target without Elixir, Erlang, Mix, or the BEAM capture frontend.
set -uo pipefail

source_tree=$1
dependencies=$2
out=$3
git_assets=$4
shift 4
work=$(mktemp -d "$TMPDIR/exnative-phoenix-rust-probe.XXXXXXXX") || exit

fail() {
    printf 'Phoenix Rust actor probe staging failed: %s\n' "$*" >&2
    exit 1
}

mkdir -p "$work/project" "$work/home" "$out" || exit
export HOME=$work/home
export MIX_ENV=${EXN_PHOENIX_MIX_ENV:-prod}
export MIX_DEPS_PATH=$work/project/deps
export GIT_CONFIG_NOSYSTEM=1
export GIT_CONFIG_GLOBAL=/dev/null
cp -r --no-preserve=mode,ownership "$source_tree/." "$work/project/" || exit
cp -r --no-preserve=mode,ownership "$dependencies/." "$MIX_DEPS_PATH" || exit
cd "$work/project" || exit
cmp -s mix.lock "$MIX_DEPS_PATH/exnative.fixture.lock" || fail 'source lock differs from pinned dependency bundle'

# Verify locked Git dependencies from their checkout metadata.
source "$git_assets" || exit
stage_git_assets "$MIX_DEPS_PATH" "$work" "$@" || fail 'Git dependencies could not be verified'

status=0
started=$EPOCHREALTIME
EXN_ELIXIR=/no/elixir EXN_FRONTEND=/no/frontend EXN_PARSER=/no/parser \
    EXN_ALLOW_MISSING_ELSE=1 \
    exn check . --actor --diagnostics json > "$out/stdout" 2> "$out/diagnostics.jsonl" || status=$?
ended=$EPOCHREALTIME
elapsed=$(bc <<< "$ended - $started")
printf '%s\n' "$status" > "$out/status"
printf '%s\n' "$started" "$ended" > "$out/elapsed"

{
    printf 'MIX_ENV=%s target=actor exit=%s elapsed=%ss\n' "$MIX_ENV" "$status" "$elapsed"
    if jq -s -e 'type == "array"' "$out/diagnostics.jsonl" >/dev/null 2>&1; then
        jq -s -r '
            def by_sev(s): [.[] | select(.severity == s)];
            "diagnostics: total=\(length) errors=\(by_sev("error") | length) warnings=\(by_sev("warning") | length)",
            "",
            "error codes:",
            (by_sev("error")
              | group_by(.code)
              | map({code: .[0].code, count: length})
              | sort_by(-.count, .code)
              | .[] | "  \(.count)\t\(.code)"),
            "",
            "first 40 errors:",
            (by_sev("error")[:40][] |
              "  \(.code) \(.span.file // "<none>"):\(.span.line // 0) \(.message | split("\n")[0])")
        ' "$out/diagnostics.jsonl"
    else
        printf 'non-JSONL stderr:\n'
        head -n 40 "$out/diagnostics.jsonl"
    fi
} | tee "$out/summary.txt"
