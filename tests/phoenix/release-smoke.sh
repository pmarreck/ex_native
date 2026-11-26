#!/usr/bin/env bash
set -uo pipefail
release=$1
smoke=$2
work=$(mktemp -d "$TMPDIR/exnative-phoenix-release.XXXXXXXX") || exit
server_input=
server=

cleanup() {
    local status=$?
    trap - EXIT
    if [[ -n $server_input ]]; then
        printf 'stop\n' >&"$server_input" || status=1
        exec {server_input}>&-
    fi
    if [[ -n $server ]]; then
        wait "$server" || status=1
    fi
    exit "$status"
}
trap cleanup EXIT
trap '' PIPE

fail() {
    printf 'Phoenix release check failed: %s\n' "$*" >&2
    [[ ! -f $work/server.log ]] || cat "$work/server.log" >&2
    exit 1
}

createdb -h "$PGHOST" -U fixture exnative_phoenix_release || fail 'could not create private release database'
export DATABASE_URL=postgres://fixture@localhost/exnative_phoenix_release
export SECRET_KEY_BASE=exnative-reference-only-secret-not-for-production-0000000000000000
export PHX_HOST=localhost
export RELEASE_DISTRIBUTION=none
export RELEASE_COOKIE=exnative_reference_test_only
export EXN_PHOENIX_SMOKE=$smoke
mkfifo "$work/stdin" || exit
timeout 60s "$release/bin/exnative_phoenix" eval \
    'Code.eval_file(System.fetch_env!("EXN_PHOENIX_SMOKE"))' \
    < "$work/stdin" > "$work/server.log" 2>&1 &
server=$!
exec {server_input}> "$work/stdin" || exit
deadline=$((SECONDS + 45))
port=
while [[ $SECONDS -lt $deadline ]]; do
    port=$(sed -n 's/^EXN_PHOENIX_READY \([0-9][0-9]*\)$/\1/p' "$work/server.log")
    [[ -z $port ]] || break
    kill -0 "$server" 2>/dev/null || fail 'server exited before readiness'
    sleep .05
done
[[ $port =~ ^[0-9]+$ && $port -gt 0 && $port -lt 65536 ]] || fail 'no valid ephemeral port'
curl -fsS --max-time 10 "http://127.0.0.1:$port/counter" > "$work/counter.html" || fail 'counter request failed'
grep -Eq 'id="counter-value"[^>]*>0</p>' "$work/counter.html" || fail 'counter value missing from release response'
curl -fsS --max-time 10 "http://127.0.0.1:$port/assets/js/app.js" > "$work/app.js" || fail 'JavaScript request failed'
curl -fsS --max-time 10 "http://127.0.0.1:$port/assets/css/app.css" > "$work/app.css" || fail 'CSS request failed'
[[ -s $work/app.js && -s $work/app.css ]] || fail 'empty production assets'
printf 'Production release served the database-backed counter and assets\n'
