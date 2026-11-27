#!/usr/bin/env bash
set -uo pipefail

# shellcheck source=tests/cli-helpers.sh
source "$1" || exit
compiler=$(realpath -e "$2") && source=$(realpath -e "$3") && executable=$(realpath -e "$4") || exit
setup supervision
test_env+=(EXN_WORKER_THREADS=2)
test_timeout=20s

check_trace() {
    local mode=$1 trace=$2
    run 0 elixir -r "$source" -e 'Logger.configure(level: :none); NativeSupervisorOracle.main()' -- "$mode"
    expect_bytes "$stdout" "$trace"
    expect_bytes "$stderr" ''
    run 0 "$executable" "$mode"
    expect_bytes "$stdout" "$trace"
    expect_bytes "$stderr" ''
}

initial=$'started first\nstarted second\nstarted third\n'
shutdown=$'stopping third\nstopping first\nrestart intensity reached\n'
check_trace one_for_one "$initial"$'started second\n'"$shutdown"
check_trace one_for_all "$initial"$'stopping third\nstopping first\n'"$initial$shutdown"
check_trace rest_for_one "$initial"$'stopping third\nstarted second\nstarted third\n'"$shutdown"
check_trace policies "$initial"$'started second\nstarted first\nnon-restarting children stopped\nstopping first\nparent stopped supervisor\n'
check_trace rollback $'started first\nstopping first\nreturned startup failure\n'
check_trace window $'started first\nstarted first\nstarted first\nexpired attempt was replaced\n'
check_trace nested $'started leaf\nstarted leaf\nnested shutdown escalated\n'
check_trace service $'started first\nstarted second\n42\nservice failed\nstarted first\n99\n7\nstopping second\nstopping first\nservice stopped\n'
check_trace deadlines $'started graceful\nstarted immediate\nimmediate kill\nshutdown delivered\ndeadline kill\ndeadline shutdown completed\n'

run 1 elixir -r "$source" -e 'IO.inspect(NativeSupervisorOracle.duplicate())'
expect_bytes "$stdout" ''
grep -Fq 'more than one child specification has the id: :duplicate' "$stderr" ||
    die 'missing duplicate child reference error'

run 1 "$compiler" check "$source" --entry NativeSupervisorOracle.duplicate/0 --actor --diagnostics json
expect_bytes "$stdout" ''
last_diagnostic EXN-SUPERVISOR 'duplicate child ID'
run 1 "$compiler" check "$source" --entry NativeSupervisorOracle.empty/0 --native --diagnostics json
expect_bytes "$stdout" ''
last_diagnostic EXN-TARGET 'Supervisor.start_link/2 requires the actor target; build with --actor'

printf 'Supervisor startup, ordered restart strategies, and shutdown matched Elixir\n'
