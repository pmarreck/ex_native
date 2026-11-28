# shellcheck shell=bash
# Shared helpers for the Nix-backed Bash test runners.

die() {
    printf 'ExNative %s check failed: %s\n' "$check_name" "$*" >&2
    exit 1
}

setup() {
    check_name=$1
    work=$(mktemp -d -t "exnative-$check_name-XXXXXXXX") || exit
    trap 'rm -rf -- "$work"' EXIT
    cd -- "$work" || exit
    stdout=$work/stdout
    stderr=$work/stderr
    expected=$work/expected
    test_env=(PATH="$PATH" HOME="$work" TMPDIR="$work" LANG=C.UTF-8 'ERL_FLAGS=+S 2:2')
}

# Runs a command under timeout's deadline (bash -c "$deadline_wrapper" LIMIT
# COMMAND...). When the deadline passes, timeout signals only this wrapper
# (--foreground), which records the state of every process the command
# started before ending them, so a timed-out check shows where it stalled:
# each process's scheduling state, kernel wait channel, CPU ticks, major page
# faults (reads from disk or swap) and its threads' states, with the
# machine's load and pressure. The command keeps the wrapper's stdin and
# stderr and its exit status; the wrapper's own stderr is silenced so that
# bash's reports of commands killed by signals do not reach the check.
# shellcheck disable=SC2016
deadline_wrapper='
exec 3>&2 2>/dev/null
# Fills started with every process descended from $1, reading /proc with
# builtins only, so that it stays fast however many processes there are.
descendants() {
    local -A children=()
    local entry stat ppid queue=("$1") pid child
    started=()
    for entry in /proc/[0-9]*/stat; do
        read -r stat < "$entry" || continue
        read -r _ ppid _ <<< "${stat##*) }"
        children[$ppid]+=" ${entry//[^0-9]/}"
    done
    while ((${#queue[@]})); do
        pid=${queue[0]}
        queue=("${queue[@]:1}")
        for child in ${children[$pid]-}; do
            started+=("$child")
            queue+=("$child")
        done
    done
}
snapshot() {
    local pid stat comm state ppid majflt utime stime task thread threads letter wchan command pressure
    printf "deadline of %s passed; processes the command started:\n" "$limit"
    for pid in "${started[@]}"; do
        read -r stat < "/proc/$pid/stat" || continue
        comm=${stat#*\(}
        comm=${comm%\)*}
        read -r state ppid _ _ _ _ _ _ _ majflt _ utime stime _ <<< "${stat##*) }"
        local -A counts=()
        for task in /proc/"$pid"/task/*/stat; do
            read -r thread < "$task" || continue
            thread=${thread##*) }
            counts[${thread%% *}]=$(( ${counts[${thread%% *}]:-0} + 1 ))
        done
        threads=""
        for letter in "${!counts[@]}"; do threads+="$letter${counts[$letter]} "; done
        unset counts
        wchan=?
        read -r wchan < "/proc/$pid/wchan"
        command=$(tr "\0" " " < "/proc/$pid/cmdline") || command=?
        printf "  pid %s (parent %s) %s: state %s, wchan %s, cpu ticks %s, major faults %s, threads %s\n    %.300s\n" \
            "$pid" "$ppid" "$comm" "$state" "${wchan:-0}" "$((utime + stime))" "$majflt" "${threads% }" "$command"
    done
    read -r stat < /proc/loadavg && printf "load %s\n" "$stat"
    for pressure in io memory cpu; do
        read -r stat < "/proc/pressure/$pressure" && printf "%s pressure: %s\n" "$pressure" "$stat"
    done
}
limit=$1
shift
trap "descendants \$\$; snapshot >&3; kill -KILL \"\${started[@]}\"; exit 124" TERM
"$@" <&0 2>&3 3>&- &
wait "$!"
'

run() {
    local wanted=$1 status=0
    shift
    env -i "${test_env[@]}" timeout --foreground --kill-after=10s "${test_timeout:-30s}" \
        bash -c "$deadline_wrapper" deadline "${test_timeout:-30s}" "$@" >"$stdout" 2>"$stderr" || status=$?
    if [[ $status != "$wanted" ]]; then
        cat "$stdout" "$stderr" >&2
        die "expected exit $wanted, got $status from $*"
    fi
}

expect_bytes() {
    printf '%s' "$2" >"$expected" || die 'could not write expected output'
    cmp -s "$1" "$expected" || { diff -u "$expected" "$1" >&2; die "unexpected output in ${1##*/}"; }
}

last_diagnostic() {
    local code=$1 message=$2
    tail -n 1 "$stderr" |
        jq -e --arg code "$code" --arg message "$message" \
            '.code == $code and .message == $message' >/dev/null ||
        { cat "$stderr" >&2; die 'unexpected compiler diagnostic'; }
}
