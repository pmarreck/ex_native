#!/usr/bin/env bash
set -euo pipefail

tool_path=$1
elixir=$2
driver=$3
native=$4
phoenix=$5
shift 5

arguments=()
json=
while (( $# )); do
    case $1 in
        --json|--json=*)
            if [[ -n $json ]]; then
                printf '%s\n' 'Specify --json only once.' >&2
                exit 2
            fi
            if [[ $1 == --json ]]; then
                json=${2-}
                (( $# >= 2 )) || { printf '%s\n' '--json requires a file path.' >&2; exit 2; }
                shift
            else
                json=${1#--json=}
            fi
            if [[ -z $json || -e $json || -L $json ]]; then
                printf '%s\n' '--json requires a new output file.' >&2
                exit 2
            fi
            arguments+=(--json /tmp/report/metrics.json)
            ;;
        *)
            arguments+=("$1")
            ;;
    esac
    shift
done

# Only the new report directory is writable on the host. The rest of the
# benchmark's state and all its children live in the disposable namespace.
report=$(mktemp -d -t exnative-http-report-XXXXXXXX)
trap 'rm -f -- "$report/metrics.json"; rmdir -- "$report"' EXIT
# The command string is expanded by the shell inside Bubblewrap.
# shellcheck disable=SC2016
bwrap --unshare-all --die-with-parent --new-session --ro-bind / / \
    --proc /proc --dev /dev --tmpfs /run --tmpfs /tmp \
    --bind "$report" /tmp/report --chdir /tmp --clearenv \
    --setenv PATH "$tool_path" --setenv LANG C.UTF-8 \
    --setenv PERFORMANCE_CPUS "${PERFORMANCE_CPUS-}" \
    --setenv ERL_FLAGS '+S 1:1' --setenv ERL_CRASH_DUMP_SECONDS 0 \
    "${tool_path%%:*}/bash" -c '
        set -euo pipefail
        scratch=$(mktemp -d -t exnative-http-run-XXXXXXXX)
        export HOME="$scratch" TMPDIR="$scratch" RELEASE_TMP="$scratch"
        cd "$scratch"
        exec "$@"
    ' bash "$elixir" "$driver" "$native" "$phoenix" "${arguments[@]}"

if [[ -n $json && -f $report/metrics.json ]]; then
    (set -o noclobber; cat -- "$report/metrics.json" > "$json")
fi
