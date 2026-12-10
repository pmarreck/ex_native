#!/usr/bin/env bash
# Runs a command with the limits run gives the commands of a check, for a
# derivation's commands outside run (docs/plan_context/work-budgets.md):
# it ends the command after IDLE seconds in which it and every process it
# started used no CPU, or at BACKSTOP of wall time (timeout's duration
# syntax), and either way first reports the state of each of their
# processes on stderr. Neither limit depends on how long healthy work takes
# on a busy host. The command keeps this script's stdin, stdout and stderr
# and its exit status; a stopped command exits 124. Its work is not
# budgeted.
# Usage: progress-limit.sh HELPERS IDLE BACKSTOP COMMAND...
# HELPERS is tests/cli-helpers.sh, whose deadline_wrapper this runs.
set -uo pipefail
helpers=$1 idle=$2 backstop=$3
shift 3
[[ $idle =~ ^[1-9][0-9]*$ ]] || { printf 'progress-limit: IDLE must be whole seconds, not %s\n' "$idle" >&2; exit 2; }
# shellcheck source=tests/cli-helpers.sh
source "$helpers" || exit 2
# The wrapper ends the command at BACKSTOP itself; timeout only ends a
# wrapper that hangs, ten minutes later (deadline_guard), as in run.
check_name=progress-limit
guard=$(deadline_guard "$backstop") || exit 2
exec timeout --foreground --kill-after=1m "$guard" \
    bash -c "$deadline_wrapper" deadline "$idle" "$backstop" "$@"
