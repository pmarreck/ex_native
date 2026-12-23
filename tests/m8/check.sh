#!/usr/bin/env bash
set -uo pipefail

fail() {
    printf 'ExNative actor source check failed: %s\n' "$*" >&2
    exit 1
}

if [[ ${1-} != --isolated ]]; then
    sources=$(realpath "$1") && examples=$(realpath "$2") && paths=$(realpath "$3") || exit
    expect_segv=$(realpath "$4") || exit
    work=$(mktemp -d -t exnative-actor-wait-XXXXXXXX) || exit
    trap 'rm -rf -- "$work"' EXIT
    env -i -C "$work" PATH="$PATH" HOME="$work" TMPDIR="$work" LANG=C.UTF-8 ERL_FLAGS='+S 2:2' \
        bash "$(realpath "$0")" --isolated "$sources" "$examples" "$paths" "$expect_segv"
    exit $?
fi
sources=$2
examples=$3
paths=$4
expect_segv=$5

run() {
    local expected_status=$1 output=$2 status=0
    shift 2
    timeout 30s "$@" >"$output" 2>diagnostics || status=$?
    if [[ $status != "$expected_status" ]]; then
        cat "$output" diagnostics >&2
        fail "expected exit $expected_status, got $status from $*"
    fi
}

require_output() {
    printf '%s' "$2" >expected.out
    diff -u expected.out "$1" || fail "unexpected output in $1"
}

artifact() {
    jq -er --arg name "$1" --arg field "$2" '.[$name][$field]' "$paths" || fail "missing $1 $2"
}

wait_app=$(artifact wait executable) || exit
wait_source=$sources/wait.ex
oracle=(elixir -r "$wait_source" -e 'NativeActorWait.main()' --)
export EXN_WORKER_THREADS=1

check_wait() {
    local result=$1
    shift
    run 0 beam.out "${oracle[@]}" "$@"
    require_output beam.out "$result"
    run 0 native.out "$wait_app" "$@"
    diff -u beam.out native.out || fail "wait output differs for $*"
}

check_wait $'timeout\nelapsed\n'
for value in 0 2; do
    check_wait $'timeout\nelapsed\ncleanup\n' "$value"
done
for value in -1 4294967296 bad-atom bad-binary huge; do
    check_wait $'timeout\nbad timeout\ncleanup\n' "$value"
done
check_wait $'rescued\n' raised
check_wait $'2\n0,1\n' resource
check_wait $'13\n' collector
check_wait $'repeated\n' self 40
check_wait $'first\n' mutual 40
check_wait $'second\n' mutual 41
check_wait $'820\n' sum 40

run 1 beam.out "${oracle[@]}" native-error -1
IFS= read -r beam_error <diagnostics || fail 'missing Elixir timeout error'
[[ $beam_error == '** (ErlangError) Erlang error: :timeout_value' ]] || fail "$beam_error"
require_output beam.out $'timeout\n'
run 1 native.out "$wait_app" native-error -1
IFS= read -r native_error <diagnostics || fail 'missing native timeout error'
[[ $native_error == "$beam_error" ]] || fail "$native_error"
diff -u beam.out native.out || fail 'wrong output before timeout error'

(
    ulimit -Ss 256 && ulimit -Sv 65536 || fail 'could not set stack and address space limits'
    run 0 native.out "$wait_app" self 10000000
    require_output native.out $'repeated\n'
    run 0 native.out "$wait_app" mutual 10000000
    require_output native.out $'first\n'
) || exit

evidence=$(artifact wait evidence) || exit
jq -e '.capabilities | has("actor-wait")' "$evidence/reachability.json" >/dev/null || fail 'missing actor wait capability'
for fragment in 'async fn exn_dispatch_' "continue 'exn_dispatch" "continue 'exn_self" 'Box::pin(exn_'; do
    grep -Fq "$fragment" "$evidence/main.rs" || fail "missing generated $fragment"
done
# A native program is one process whose mailbox nothing can fill, so a
# receive without clauses only waits; a receive with clauses needs actors.
run 0 discarded.out exn check "$wait_source" --native --entry NativeActorWait.main/0 --diagnostics json
cat > receive-clauses.ex <<'ELIXIR' || exit
defmodule NativeReceiveClauses do
  def main do
    receive do
      :ping -> IO.puts("pong")
    after
      1 -> IO.puts("idle")
    end
  end
end
ELIXIR
run 1 discarded.out exn check receive-clauses.ex --native --entry NativeReceiveClauses.main/0 --diagnostics json
jq -e '.code == "EXN-TARGET" and (.path | index("receive") != null)' diagnostics >/dev/null ||
    { cat diagnostics >&2; fail 'missing native receive rejection'; }

check_process() {
    local key=$1 source=$2 module=$3 result=$4
    local application evidence report
    application=$(artifact "$key" executable) && evidence=$(artifact "$key" evidence) || exit
    report=$evidence/reachability.json
    run 0 beam.out elixir -r "$source" -e "$module.main()"
    require_output beam.out "$result"
    run 0 native.out "$application"
    diff -u beam.out native.out || fail "actor output differs for $key"
    jq -e '(.dependencies | index("tokio") != null) and (.adapters | has("erlang.self/0"))' "$report" >/dev/null ||
        fail "actor graph differs for $key"
    if [[ $key != pid ]]; then
        local spawn=erlang.spawn/1
        if [[ $key == lifecycle ]]; then spawn=erlang.spawn/3; fi
        if [[ $key == monitor-tuple-tag ]]; then spawn=erlang.spawn_monitor/1; fi
        jq -e --arg spawn "$spawn" '.adapters | has($spawn) and has("erlang.send/2")' "$report" >/dev/null ||
            fail "actor graph is missing spawn and send for $key"
    fi
    if [[ $key == selective || $key == lifecycle || $key == monitor-tuple-tag ]]; then
        jq -e '.capabilities | has("selective-receive")' "$report" >/dev/null ||
            fail "actor graph is missing selective receive for $key"
    fi
}

export EXN_WORKER_THREADS=2
check_process pid "$sources/pid.ex" NativeActorPid $'true\ntrue\ntrue\ntrue\nsame actor after suspension\n'
check_process processes "$sources/processes.ex" NativeActorProcesses $'true\nfalse\ntrue\n192\n'
check_process selective "$sources/selective.ex" NativeSelective \
    $'earlier\nfirst\n17\nlater\nlast\nempty\ntimeout evaluated\ntimer expired after 2\ntimeout evaluated\nmatched with invalid timeout\ntimeout evaluated\ninvalid timeout after scan\nretained after timeout\n128\nreply from child\nroot finished\n'
check_process list-transfer "$sources/list-transfer.ex" NativeListTransfer $'3601440080\n160026\n40000\n2400060000\n'
check_process lifecycle "$examples/actor-lifecycle.ex" ExNativeActorLifecycle $'worker ready\nhellohello\nworker stopped\n'
check_process monitor-tuple-tag "$sources/monitor-tuple-tag.ex" NativeMonitorTupleTag $'X\nworker down\nserver down\n'

mandelbrot=$(artifact mandelbrot executable) || exit
for actors in 1 17 64; do
    run 0 beam.out elixir -r "$examples/parallel-mandelbrot.ex" -e 'ExNativeParallelMandelbrot.main()' -- 32 40 "$actors"
    require_output beam.out $'13047\n'
    for workers in 1 4; do
        run 0 native.out env EXN_WORKER_THREADS="$workers" "$mandelbrot" 32 40 "$actors"
        diff -u beam.out native.out || fail "Mandelbrot output differs with $actors actors and $workers workers"
    done
done

panic=$(artifact panic executable) || exit
fault=$(artifact fault executable) || exit
ulimit -c 0 || fail 'could not disable core dumps'
for workers in 1 2; do
    run 0 native.out env EXN_WORKER_THREADS="$workers" "$panic"
    require_output native.out $'actor panic isolated\n'
    require_output diagnostics $'actor #PID<0.3.0> panicked\nactor #PID<0.4.0> panicked\nactor #PID<0.5.0> panicked\nactor #PID<0.6.0> panicked\nactor #PID<0.7.0> panicked while stopping\n'
    run 0 native.out env EXN_WORKER_THREADS="$workers" "$expect_segv" "$fault"
    require_output native.out $'sibling ready\nactor touching protected page\nprocess terminated by SIGSEGV\n'
    require_output diagnostics ''
done

printf 'Actor source checks, release panic isolation, and process termination on SIGSEGV passed\n'
