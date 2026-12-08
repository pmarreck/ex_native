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
# each thread's scheduling state, kernel wait channel, CPU ticks (user and
# system apart, since reclaim done for an allocating thread counts as its
# system time) and major page faults (reads from disk or swap), each
# process's resident and swapped-out memory, the cgroup (whose limits a
# Nix build cannot read: the sandbox has no /sys), and the host's load,
# available memory, swap and pressure. The command keeps the wrapper's stdin and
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
read_task() {
    local stat
    read -r stat < "$1/stat" || return 1
    comm=${stat#*\(}
    comm=${comm%\)*}
    read -r state ppid _ _ _ _ _ _ _ majflt _ utime stime _ _ _ _ _ _ birth _ <<< "${stat##*) }"
    # Linux exposes wchan without a trailing newline. read can obtain
    # its value and still return nonzero at EOF.
    wchan=""
    read -r wchan < "$1/wchan"
    wchan=${wchan:-unavailable}
}
snapshot() {
    local pid stat comm state ppid majflt utime stime task wchan birth command arg pressure
    local key value total available swap_total swap_free rss swapped
    printf "deadline of %s passed; processes the command started:\n" "$limit"
    for pid in "${started[@]}"; do
        read_task "/proc/$pid" || continue
        command=""
        while IFS= read -r -d "" arg; do
            command+="$arg "
            ((${#command} < 300)) || break
        done < "/proc/$pid/cmdline"
        rss="?" swapped="?"
        while read -r key value _; do
            case $key in
                VmRSS:) rss=$value ;;
                VmSwap:) swapped=$value ;;
            esac
        done < "/proc/$pid/status"
        printf "  pid %s (parent %s, start %s) %s: state %s, wchan %s, cpu ticks %s (user %s, system %s), major faults %s, rss %s kB, swapped %s kB\n    %.300s\n" \
            "$pid" "$ppid" "$birth" "$comm" "$state" "$wchan" "$((utime + stime))" "$utime" "$stime" \
            "$majflt" "$rss" "$swapped" "$command"
        for task in /proc/"$pid"/task/*/stat; do
            task=${task%/stat}
            [[ ${task##*/} != "$pid" ]] || continue
            read_task "$task" || continue
            printf "    tid %s %s: state %s, wchan %s, cpu ticks %s (user %s, system %s), major faults %s\n" \
                "${task##*/}" "$comm" "$state" "$wchan" "$((utime + stime))" "$utime" "$stime" "$majflt"
        done
    done
    read -r stat < /proc/loadavg && printf "load %s\n" "$stat"
    read -r stat < /proc/self/cgroup && printf "cgroup %s\n" "${stat#0::}"
    while read -r key value _; do
        case $key in
            MemTotal:) total=$value ;;
            MemAvailable:) available=$value ;;
            SwapTotal:) swap_total=$value ;;
            SwapFree:) swap_free=$value ;;
        esac
    done < /proc/meminfo
    printf "host memory: available %s of %s kB, swap free %s of %s kB\n" \
        "${available-?}" "${total-?}" "${swap_free-?}" "${swap_total-?}"
    for pressure in io memory cpu; do
        read -r stat < "/proc/pressure/$pressure" && printf "%s pressure: %s\n" "$pressure" "$stat"
    done
}
capture_beam_waiters() {
    local dump=${EXN_TEST_BEAM_DUMP-} pid comm state birth original_birth
    local ppid majflt utime stime wchan cwd setting stop
    [[ -n $dump && ! -e $dump ]] || return 1
    for pid in "${started[@]}"; do
        read_task "/proc/$pid" || continue
        [[ $comm == beam.smp ]] || continue
        original_birth=$birth
        cwd=$(readlink "/proc/$pid/cwd") || continue
        [[ $cwd == "$HOME" || $cwd == "$HOME/"* ]] || continue
        setting=""
        while IFS= read -r -d "" setting; do
            if [[ $setting == "ERL_CRASH_DUMP=$dump" ]]; then
                break
            fi
        done < "/proc/$pid/environ"
        [[ $setting == "ERL_CRASH_DUMP=$dump" ]] || continue
        read_task "/proc/$pid" || continue
        [[ $comm == beam.smp && $birth == "$original_birth" ]] || continue
        printf "Requesting BEAM crash snapshot from pid %s (start %s)\n" "$pid" "$birth"
        kill -USR1 "$pid" || continue

        # The check has already expired. Use part of its cleanup interval
        # to let the VM write its stack information.
        stop=$((SECONDS + 4))
        while ((SECONDS < stop)) && read_task "/proc/$pid" &&
            [[ $state != Z && $birth == "$original_birth" ]]; do
            sleep 0.1
        done
        if [[ -s $dump ]]; then
            # OTP writes its completion marker last. Read it separately so
            # the stack scan can stop before the literals and binary data.
            # The VM can leave its crash-progress line unterminated.
            if tail -c 5 "$dump" | cmp -s - <(printf "=end\n"); then
                printf "\nBEAM crash snapshot complete\n"
            else
                printf "\nBEAM crash snapshot incomplete\n"
            fi
            LC_ALL=C awk "
                /^=literals\$|^=binary:|^=atoms\$/ { exit }
                /^=/ { process = (\$0 ~ /^=proc:/) }
                /^=proc_stack:/ { deep = 1 }
                /^Slogan: |^=proc:|^=proc_stack:|^Name: |^State: |^Current call: |^Program counter: |:SReturn addr / {
                    if (++count <= 4096) print substr(\$0, 1, 240)
                    if (deep && count >= 4096) exit
                }
                process && /^(Spawned as: |Spawned by: |Message queue length: |Link list: )/ {
                    if (++details <= 2048) print substr(\$0, 1, 240)
                }
                END {
                    if (details > 2048) print \"BEAM process details truncated\"
                }
            " "$dump"
        else
            printf "BEAM did not write a crash snapshot before cleanup\n"
        fi
        return 0
    done
    return 1
}

deadline_exceeded() {
    descendants "$$"
    snapshot >&3
    if [[ -n ${EXN_TEST_MIX_LOCK_REPORT-} ]]; then
        timeout --kill-after=1s 1s bash "$EXN_TEST_MIX_LOCK_REPORT" >&3 ||
            printf "Mix lock report did not finish\n" >&3
    fi
    if capture_beam_waiters >&3; then
        descendants "$$"
        if ((${#started[@]} > 0)); then
            printf "Processes remaining after BEAM capture:\n" >&3
            snapshot >&3
        fi
    fi
    if ((${#started[@]} > 0)); then
        kill -KILL "${started[@]}"
    fi
    exit 124
}

limit=$1
shift
trap deadline_exceeded TERM
"$@" <&0 2>&3 3>&- &
wait "$!"
'

run() {
    local wanted=$1 status=0 dump_dir
    local -a deadline_env=()
    shift
    if [[ ${deadline_beam_dump:-0} == 1 ]]; then
        dump_dir=$(mktemp -d "$work/deadline-beam.XXXXXXXX") || die 'could not isolate the BEAM dump'
        deadline_env=("EXN_TEST_BEAM_DUMP=$dump_dir/beam.dump"
            "ERL_CRASH_DUMP=$dump_dir/beam.dump" ERL_CRASH_DUMP_SECONDS=3)
        if [[ -n ${deadline_mix_lock_report:-} ]]; then
            deadline_env+=("EXN_TEST_MIX_LOCK_REPORT=$deadline_mix_lock_report")
        fi
    fi
    env -i "${test_env[@]}" "${deadline_env[@]}" timeout --foreground --kill-after=10s "${test_timeout:-30s}" \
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
