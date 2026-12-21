# shellcheck shell=bash
# Shared helpers for the Nix-backed Bash test runners.

die() {
    printf 'ExNative %s check failed: %s\n' "$check_name" "$*" >&2
    exit 1
}

# The work budget table, tests/work-budgets.tsv, travels with this file; a
# Nix check gets only its own rows of it (check_work_budgets), and
# count-work, built from tests/count-work.c, which counts the instructions a
# command retires.
work_helpers=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
work_budget_table=$work_helpers/work-budgets.tsv
work_counter=$work_helpers/count-work
# In a Nix check the flake names the rows, one name per derivation, and the
# check's configuration, whose column of the rows holds its baselines:
# default, or safe where the compiler prefers the safe side of every pair.
# Outside it the name a check gives setup does, in the default column.
work_budget_flake_name=''
work_configuration=default
if [[ -f $work_helpers/work-budget-name ]]; then
    read -r work_budget_flake_name < "$work_helpers/work-budget-name"
fi
if [[ -f $work_helpers/work-configuration ]]; then
    read -r work_configuration < "$work_helpers/work-configuration"
fi

setup() {
    check_name=$1
    work_budget_name=${work_budget_flake_name:-$1}
    [[ $work_configuration =~ ^(default|safe)$ ]] || die "unknown work budget configuration $work_configuration"
    # A backstop row sets the check's backstop: at least ten times its
    # longest command (check_work_budgets prints one), else 10 minutes.
    work_check_backstop=10m
    if [[ -f $work_budget_table ]]; then
        local check kind seconds
        while IFS=$'\t' read -r check kind seconds _; do
            if [[ $check == "$work_budget_name" && $kind == backstop && $seconds =~ ^[1-9][0-9]*$ ]]; then
                work_check_backstop=${seconds}s
            fi
        done < "$work_budget_table"
    fi
    work=$(mktemp -d -t "exnative-$check_name-XXXXXXXX") || exit
    trap 'finish_check "$?"' EXIT
    cd -- "$work" || exit
    stdout=$work/stdout
    stderr=$work/stderr
    expected_output_file=$work/expected
    work_measured=$work/work-measured.tsv
    work_longest=$work/work-longest
    # Idle schedulers that spin retire instructions for as long as they wait,
    # which a busy host makes longer. Every other source of VM flags,
    # ERL_FLAGS included, overrides ERL_AFLAGS.
    test_env=(PATH="$PATH" HOME="$work" TMPDIR="$work" LANG=C.UTF-8 'ERL_FLAGS=+S 2:2'
        'ERL_AFLAGS=+sbwt none +sbwtdcpu none +sbwtdio none')
    # These differential checks compile ordinary Elixir fixtures, including
    # unmatched cases and implicit returns. Keep the default for other checks.
    case "$check_name" in
        values|case|bit-segments|comprehensions|pruning|local-processes|supervision|snippets|project)
            test_env+=(EXN_ALLOW_MISSING_ELSE=1) ;;
    esac
}

# Ends a check: one that passed must also have stayed within its work
# budgets.
finish_check() {
    local status=$1 seconds label
    if [[ -s $work_longest ]]; then
        IFS=$'\t' read -r seconds label < "$work_longest"
        printf 'ExNative %s check: the longest command took %s s: %s\n' "$check_name" "$seconds" "$label" >&2
    fi
    if ((status == 0)); then
        check_work_budgets || status=1
    fi
    rm -rf -- "$work"
    exit "$status"
}

# Runs a command with two limits (bash -c "$deadline_wrapper" deadline
# IDLE_SECONDS BACKSTOP COMMAND...), neither of which limits how long
# healthy work may take, since a busy host makes the same work take longer
# (docs/plan_context/work-budgets.md). Every second the wrapper adds up the
# CPU time of the command and every process it started, and ends them when
# they have used none for IDLE_SECONDS: a busy host still gives runnable
# work some CPU, so they are blocked waiting. The same loop ends a command
# that keeps working without finishing at BACKSTOP of wall time (timeout's
# syntax), and a TERM signal ends it the same way. The wrapper's first
# statement makes TERM set a flag that the loop reads, so neither a signal
# nor the backstop can come before the wrapper can report: under memory
# throttling its start once outlasted a 6 s backstop. Either way the
# wrapper records the state of every process the command started before
# ending them, so a stopped check shows where it stalled:
# each thread's scheduling state, kernel wait channel, CPU ticks (user and
# system apart, since reclaim done for an allocating thread counts as its
# system time) and major page faults (reads from disk or swap), each
# process's resident and swapped-out memory, the cgroup (whose limits a
# Nix build cannot read: the sandbox has no /sys), and the host's load,
# available memory, swap and pressure. It then kills the command's process
# group, which the command runs in alone, and every process it found, so
# that a process outside the tree, or started while the wrapper looked,
# ends too. The command keeps the wrapper's stdin and
# stderr and its exit status; the wrapper's own stderr is silenced so that
# bash's reports of commands killed by signals do not reach the check.

# Prints a duration in timeout's syntax (whole numbers, with s, m, h or d)
# in seconds; fails on anything else. run and the wrapper share it.
# shellcheck disable=SC2016
deadline_duration='
duration_seconds() {
    local number=${1%[smhd]} unit=${1##*[0-9]}
    [[ $number =~ ^[0-9]+$ ]] || return 1
    case $unit in
        "" | s) printf "%s\n" "$number" ;;
        m) printf "%s\n" "$((number * 60))" ;;
        h) printf "%s\n" "$((number * 3600))" ;;
        d) printf "%s\n" "$((number * 86400))" ;;
        *) return 1 ;;
    esac
}
'
eval "$deadline_duration"
# shellcheck disable=SC2016
deadline_wrapper='
exec 3>&2 2>/dev/null
# Fills started with every process descended from $1, then every other
# process of the process group of the command with those descended from
# it, reading /proc with builtins only, so that it stays fast however many
# processes there are. A program wine starts leaves the tree at once (wine
# forks twice) and keeps the group.
descendants() {
    local -A children=() listed=()
    local entry stat ppid pgrp queue=("$1") pid child
    local -a group=()
    started=()
    for entry in /proc/[0-9]*/stat; do
        read -r stat < "$entry" || continue
        read -r _ ppid pgrp _ <<< "${stat##*) }"
        pid=${entry//[^0-9]/}
        children[$ppid]+=" $pid"
        [[ $pgrp != "${command-}" ]] || group+=("$pid")
    done
    while ((${#queue[@]})); do
        pid=${queue[0]}
        queue=("${queue[@]:1}")
        for child in ${children[$pid]-}; do
            [[ -z ${listed[$child]-} ]] || continue
            listed[$child]=1
            started+=("$child")
            queue+=("$child")
        done
        if ((${#queue[@]} == 0)); then
            for pid in "${group[@]}"; do
                [[ -z ${listed[$pid]-} ]] || continue
                listed[$pid]=1
                started+=("$pid")
                queue+=("$pid")
            done
            group=()
        fi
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
# Adds to ticks the CPU time, in clock ticks, of each process in the
# trees under the processes given that seen does not hold yet, with the
# descendants that have ended and been waited for, which their parents
# count. The kernel lists the children of each thread, so this reads only
# the trees.
walk_ticks() {
    local queue=("$@") pid stat utime stime cutime cstime task
    local -a children
    while ((${#queue[@]})); do
        pid=${queue[0]}
        queue=("${queue[@]:1}")
        [[ -z ${seen[$pid]-} ]] || continue
        seen[$pid]=1
        read -r stat < "/proc/$pid/stat" || continue
        read -r _ _ _ _ _ _ _ _ _ _ _ utime stime cutime cstime _ <<< "${stat##*) }"
        ticks=$((ticks + utime + stime + cutime + cstime))
        for task in /proc/"$pid"/task/*/children; do
            children=()
            read -r -a children < "$task"
            queue+=("${children[@]}")
        done
    done
}
# Sets ticks to the CPU time that the command, process $1, has used: its
# tree, and the processes of its process group that have left the tree
# with theirs. Wine forks twice to start each program, so every program a
# command under wine starts leaves the tree at once and keeps the group.
# Only when the walks show no CPU since the last count, $2, does a pass
# over /proc look for more of the group, since a pass costs half a second
# of CPU on a host of 3,400 processes; a process it finds stays a root of
# the later walks while it stays in the group, and counts as progress
# once, when it is found.
outside=()
tree_ticks() {
    local -A seen=()
    local entry stat pgrp pid
    local -a kept=() found=()
    for pid in "${outside[@]}"; do
        read -r stat < "/proc/$pid/stat" || continue
        read -r _ _ pgrp _ <<< "${stat##*) }"
        [[ $pgrp != "$1" ]] || kept+=("$pid")
    done
    outside=("${kept[@]}")
    ticks=0
    walk_ticks "$1" "${outside[@]}"
    [[ -n ${2-} && $ticks == "$2" ]] || return 0
    for entry in /proc/[0-9]*/stat; do
        read -r stat < "$entry" || continue
        read -r _ _ pgrp _ <<< "${stat##*) }"
        pid=${entry//[^0-9]/}
        [[ $pgrp != "$1" || -n ${seen[$pid]-} ]] || found+=("$pid")
    done
    ((${#found[@]})) || return 0
    outside+=("${found[@]}")
    walk_ticks "${found[@]}"
}
snapshot() {
    local pid stat comm state ppid majflt utime stime task wchan birth command arg pressure
    local key value total available swap_total swap_free rss swapped
    printf "%s; processes the command started:\n" "$1"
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

        # The VM writes its stack information and then ends, and
        # ERL_CRASH_DUMP_SECONDS ends it if writing takes longer. Wait for
        # it to end, a little past that, however slowly a throttled host
        # lets it write.
        stop=$((SECONDS + ${ERL_CRASH_DUMP_SECONDS:-60} + 10))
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

stop_command() {
    if [[ -n ${sleeper-} ]]; then
        kill "$sleeper"
        wait "$sleeper"
    fi
    # The work of a stopped command depends on when it was stopped, so run
    # records none of it.
    if [[ -n ${EXN_WORK_REPORT-} ]]; then
        printf "stopped\n" >> "$EXN_WORK_REPORT"
    fi
    descendants "$$"
    snapshot "$1" >&3
    if [[ -n ${EXN_TEST_MIX_LOCK_REPORT-} ]]; then
        timeout --kill-after=1s 1s bash "$EXN_TEST_MIX_LOCK_REPORT" >&3 ||
            printf "Mix lock report did not finish\n" >&3
    fi
    if capture_beam_waiters >&3; then
        descendants "$$"
        if ((${#started[@]} > 0)); then
            printf "Processes remaining after BEAM capture:\n" >&3
            snapshot "$1" >&3
        fi
    fi
    # The process group of the command, then the processes found in its tree,
    # some of which may have moved to groups of their own.
    kill -KILL -- "-$command"
    if ((${#started[@]} > 0)); then
        kill -KILL "${started[@]}"
    fi
    exit 124
}

idle_limit=$1
backstop=$2
shift 2
backstop_seconds=$(duration_seconds "$backstop") || {
    printf "deadline: the backstop %s is not a duration\n" "$backstop" >&3
    exit 2
}
start=$SECONDS
# The command gets a process group of its own (job control, set -m), which
# every process it starts keeps unless it asks for another, so stopping it
# also ends a process that has left its tree, such as one whose parent
# exited, or that it started after stop_command looked.
set -m
"$@" <&0 2>&3 3>&- &
command=$!
set +m
idle=0
tree_ticks "$command"
last=$ticks
while :; do
    if [[ -n ${deadline_term-} ]] || ((SECONDS - start >= backstop_seconds)); then
        stop_command "backstop of $backstop passed"
    fi
    sleep 1 &
    sleeper=$!
    finished=
    wait -n -p finished "$sleeper" "$command"
    status=$?
    if [[ $finished == "$command" ]]; then
        kill "$sleeper"
        wait "$sleeper"
        exit "$status"
    fi
    sleeper=
    tree_ticks "$command" "$last"
    if ((ticks != last)); then
        idle=0
        last=$ticks
    elif ((++idle >= idle_limit)); then
        stop_command "no CPU for $idle_limit s"
    fi
done
'
deadline_wrapper="trap \"deadline_term=1\" TERM
$deadline_duration$deadline_wrapper"

# Prints the duration after which run's timeout ends a wrapper that hangs:
# ten minutes past BACKSTOP, which the wrapper itself enforces.
deadline_guard() {
    local seconds
    seconds=$(duration_seconds "$1") || die "the backstop $1 is not a duration"
    printf '%ss\n' "$((seconds + 600))"
}

# Runs a command with the limits of deadline_wrapper: test_idle_limit seconds
# without CPU (60) and test_backstop of wall time, the check's backstop
# unless set. Its exit status must
# be WANTED. count-work counts the instructions it retires, and the work it
# does is recorded for check_work_budgets. The command's text names its rows
# of tests/work-budgets.tsv, so a test that edits, adds, removes or reorders
# a run must replace its check's rows too (that file's header says how).
#
# work_processes, an odd count, runs the command in that many processes, one
# after another, for a command whose instructions depend on how its threads
# interleave, such as a generated program with several worker threads: each
# process must exit WANTED and print the same stdout and stderr as the first,
# every count is printed, and the median is the command's row
# (docs/plan_context/work-budgets.md).
run() {
    local wanted=$1 status dump_dir report start backstop=${test_backstop:-$work_check_backstop}
    local processes=${work_processes:-1} process capture first_capture
    local -a deadline_env=() reports=()
    shift
    [[ $processes =~ ^[1-9][0-9]*$ ]] && ((processes % 2 == 1)) ||
        die "work_processes must be an odd count of processes, not $processes"
    [[ -z ${test_timeout+set} ]] ||
        die 'test_timeout is retired: a command ends after test_idle_limit seconds without CPU or at test_backstop (docs/plan_context/work-budgets.md)'
    if [[ ${deadline_beam_dump:-0} == 1 ]]; then
        dump_dir=$(mktemp -d "$work/deadline-beam.XXXXXXXX") || die 'could not isolate the BEAM dump'
        deadline_env=("EXN_TEST_BEAM_DUMP=$dump_dir/beam.dump"
            "ERL_CRASH_DUMP=$dump_dir/beam.dump" ERL_CRASH_DUMP_SECONDS=60)
        if [[ -n ${deadline_mix_lock_report:-} ]]; then
            deadline_env+=("EXN_TEST_MIX_LOCK_REPORT=$deadline_mix_lock_report")
        fi
    fi
    [[ -x $work_counter ]] || die "the instruction counter $work_counter is missing"
    for ((process = 1; process <= processes; process++)); do
        # Never truncate a previous process's output. A background run
        # must still leave the parent shell's capture names usable.
        capture=$(mktemp -d "$work/capture.XXXXXXXX") || die 'could not isolate output'
        report=$capture/work-report
        : >"$report" || die 'could not create a work report'
        reports+=("$report")
        status=0
        start=$SECONDS
        # The wrapper ends the command at its backstop itself. timeout is a
        # last resort for a wrapper that hangs, ten minutes past the
        # backstop: with its cgroup held at its memory limit, a wrapper that
        # timeout signaled at the backstop, and killed ten seconds later, did
        # not report a busy loop.
        env -i "${test_env[@]}" "${deadline_env[@]}" EXN_WORK_REPORT="$report" \
            timeout --foreground --kill-after=1m "$(deadline_guard "$backstop")" \
            bash -c "$deadline_wrapper" deadline "${test_idle_limit:-60}" "$backstop" \
            "$work_counter" "$report" "$@" >"$capture/stdout" 2>"$capture/stderr" || status=$?
        if [[ $status != "$wanted" ]]; then
            # Capture the file identities before the exit trap cleans up.
            stat -c 'capture %n inode=%i bytes=%s' -- "$capture/stdout" "$capture/stderr" >&2 || :
            cat "$capture/stdout" "$capture/stderr" >&2
            die "expected exit $wanted, got $status from $*"
        fi
        record_longest "$((SECONDS - start))" "$@"
        if ((process == 1)); then
            first_capture=$capture
        else
            cmp -s "$capture/stdout" "$first_capture/stdout" && cmp -s "$capture/stderr" "$first_capture/stderr" || {
                diff -u "$first_capture/stdout" "$capture/stdout" >&2
                diff -u "$first_capture/stderr" "$capture/stderr" >&2
                die "process $process of $processes printed other output than the first: $*"
            }
        fi
    done
    mv -f -- "$capture/stdout" "$capture/stderr" "$work/" || die 'could not publish output'
    if [[ ${work_unbudgeted:-0} == 1 ]]; then
        log_unbudgeted_work "${reports[@]}" -- "$@"
    elif ((processes == 1)); then
        record_work "$report" "$@"
    else
        record_median_work "${reports[@]}" -- "$@"
    fi
}

# Prints the instructions of a command run outside the budgets
# (work_unbudgeted=1), REPORT... -- COMMAND...: one a check runs for its
# output alone, because how its threads interleave decides its count. It has
# no row in tests/work-budgets.tsv; none of its processes may have been
# stopped.
log_unbudgeted_work() {
    local report kind value extra
    local -a reports=() counts=()
    while [[ $1 != -- ]]; do
        reports+=("$1")
        shift
    done
    shift
    for report in "${reports[@]}"; do
        ! grep -Fxq stopped "$report" || die "a process of an unbudgeted command was stopped: $*"
        while IFS=$'\t' read -r kind value extra; do
            [[ $kind != instructions ]] || counts+=("$value")
        done < "$report"
    done
    printf 'unbudgeted work of %s processes: instructions %s: %s\n' \
        "${#reports[@]}" "${counts[*]}" "$(work_label "$@")" >&2
}

# Records the work of a command run in an odd number of processes
# (work_processes), REPORT... -- COMMAND...: prints each process's
# instructions, then records their median as the command's, so that how the
# threads of one process interleaved does not decide its row. Such a command
# reports only its instructions; none may have been stopped.
record_median_work() {
    local report kind value extra count median
    local -a reports=() counts=()
    while [[ $1 != -- ]]; do
        reports+=("$1")
        shift
    done
    shift
    for report in "${reports[@]}"; do
        ! grep -Fxq stopped "$report" || die "a process of a command run in several processes was stopped: $*"
        count=''
        while IFS=$'\t' read -r kind value extra; do
            [[ $kind == instructions && $value =~ ^[0-9]+$ && -z $extra && -z $count ]] ||
                die "a command run in several processes reports its instructions alone, once: $kind $value $extra"
            count=$value
        done < "$report"
        [[ -n $count ]] || die "a process reported no instructions: $*"
        counts+=("$count")
    done
    median=$(printf '%s\n' "${counts[@]}" | sort -n | sed -n "$(((${#counts[@]} + 1) / 2))p") ||
        die 'could not take the median of the processes'
    printf 'work of %s processes: instructions %s, median %s: %s\n' \
        "${#counts[@]}" "${counts[*]}" "$median" "$(work_label "$@")" >&2
    report=$(mktemp "$work/work-report.XXXXXXXX") || die 'could not create a work report'
    printf 'instructions\t%s\n' "$median" > "$report" || die 'could not write the median work report'
    record_work "$report" "$@"
}

# Keeps the longest command of the check and its seconds, which finish_check
# reports, so that a check's backstop can be sized to its work.
record_longest() {
    local seconds=$1 longest=-1
    shift
    if [[ -s $work_longest ]]; then
        IFS=$'\t' read -r longest _ < "$work_longest"
    fi
    if ((seconds > longest)); then
        printf '%s\t%s\n' "$seconds" "$(work_label "$@")" > "$work_longest" || die 'could not record a duration'
    fi
}

# Records the work of a command for check_work_budgets, in this order: the
# reductions the compiler reported for its frontend (EXN_WORK_REPORT),
# summed over the compiler runs of the command; the instructions count-work
# counted; and the bytes of Rust a cargo build compiles. A command the
# wrapper stopped records nothing.
record_work() {
    local report=$1 kind value extra total=0 frontend=0 instructions='' manifest bytes
    shift
    if grep -Fxq stopped "$report"; then
        return 0
    fi
    if ((BASH_SUBSHELL == 0)) && [[ $(trap -p EXIT) != *finish_check* ]]; then
        die 'the EXIT trap no longer checks work budgets (finish_check)'
    fi
    while IFS=$'\t' read -r kind value extra; do
        [[ $value =~ ^[0-9]+$ && -z $extra ]] || die "malformed work report line: $kind $value $extra"
        case $kind in
            frontend)
                frontend=1
                total=$((total + value))
                ;;
            instructions)
                [[ -z $instructions ]] || die "a repeated instruction count from $*"
                instructions=$value
                ;;
            *) die "malformed work report line: $kind $value $extra" ;;
        esac
    done < "$report"
    if ((frontend)); then
        work_row frontend "$total" "$@"
    fi
    if [[ -n $instructions ]]; then
        work_row instructions "$instructions" "$@"
    fi
    if manifest=$(cargo_manifest "$@"); then
        bytes=$(find "$(dirname -- "$manifest")/src" -type f -name '*.rs' -printf '%s\n' |
            awk '{ bytes += $1 } END { print bytes + 0 }') || die "could not measure the Rust of $manifest"
        work_row rust-bytes "$bytes" "$@"
    fi
}

# Prints the manifest of the cargo build a command runs, the current
# directory's when it names none, and fails when the command runs none.
cargo_manifest() {
    local word cargo=0 build=0 next=0
    for word; do
        if ((next)); then
            printf '%s\n' "$word"
            return 0
        fi
        case $word in
            cargo | */cargo) cargo=1 ;;
            build) ((cargo == 0)) || build=1 ;;
            --manifest-path) ((build == 0)) || next=1 ;;
            --manifest-path=*)
                if ((build)); then
                    printf '%s\n' "${word#--manifest-path=}"
                    return 0
                fi
                ;;
        esac
    done
    ((build)) || return 1
    printf '%s\n' "$PWD/Cargo.toml"
}

# Appends KIND VALUE and the command to the measured table.
work_row() {
    local kind=$1 value=$2
    shift 2
    printf '%s\t%s\t%s\n' "$kind" "$value" "$(work_label "$@")" >>"$work_measured" ||
        die 'could not record work'
}

# Prints a command's words with the check's directory and store hashes taken
# out, on one line of printable ASCII: tabs and newlines become spaces and
# other bytes "?", a word longer than 64 bytes keeps its first 48 and its
# length, and so does a line longer than 200 bytes its first 160. The label
# names a row for people and keeps the rows of a check in step with its
# commands; the work, not the label, shows what changed.
work_label() {
    local LC_ALL=C word label
    local -a words=()
    for word; do
        word=${word//"$work"/WORK}
        while [[ $word =~ ^(.*)/nix/store/[0-9a-z]{32}-(.*)$ ]]; do
            word=${BASH_REMATCH[1]}${BASH_REMATCH[2]}
        done
        word=${word//[$'\t\n']/ }
        word=${word//[^[:print:]]/?}
        if ((${#word} > 64)); then
            word="${word:0:48}...(${#word} bytes)"
        fi
        words+=("$word")
    done
    label=${words[*]}
    if ((${#label} > 200)); then
        label="${label:0:160}...(${#label} bytes)"
    fi
    printf '%s\n' "$label"
}

# Prints the check's backstop row: ten times its longest command, at least
# two minutes, in whole minutes, and never less than its current backstop.
work_backstop_row() {
    local seconds=0 label='' backstop current=${work_check_backstop%s}
    if [[ -s $work_longest ]]; then
        IFS=$'\t' read -r seconds label < "$work_longest"
    fi
    backstop=$(((seconds * 10 + 59) / 60 * 60))
    ((backstop >= 120)) || backstop=120
    [[ $current =~ ^[0-9]+$ ]] && ((current > backstop)) && backstop=$current
    printf '%s\tbackstop\t%s\t-\tten times the longest command, %s s: %s\n' \
        "$work_budget_name" "$backstop" "$seconds" "$label" >&2
}

# Compares the work the check measured with its rows of the work budget
# table, which name the check: one row for each measured command, in order,
# holding its kind, its baseline in each configuration (default and safe,
# "-" for none) and the command. Work above 1.25 times its baseline fails,
# and so does work below the baseline divided by 1.25, so that an
# improvement becomes the baseline before a later regression can hide under
# the old one. A missing or extra row fails too, and so does a row of
# another kind or command, whose baseline belongs to other work: editing,
# adding, removing or reordering a command a test runs fails its check even
# when the work stays the same, and the failure says so. A failure prints
# the measured rows, keeping the other configuration's baselines, to
# replace the check's rows once the change in work is understood.
check_work_budgets() {
    local check kind value label default safe configuration
    local base column i rows=0 failed=0 unmatched=0 cells change largest=-1 largest_row=0
    local -a t_kind=() t_default=() t_safe=() t_label=()
    local -a m_kind=() m_value=() m_label=() same=()
    if [[ -f $work_measured ]]; then
        while IFS=$'\t' read -r kind value label; do
            m_kind+=("$kind") m_value+=("$value") m_label+=("$label")
        done < "$work_measured"
    fi
    if ((${#m_kind[@]})) && [[ ! -f $work_budget_table ]]; then
        printf 'ExNative %s check failed: no work budget table %s\n' "$check_name" "$work_budget_table" >&2
        return 1
    fi
    if [[ -f $work_budget_table ]]; then
        while IFS=$'\t' read -r check kind default safe label; do
            [[ $check == "$work_budget_name" && $kind != backstop ]] || continue
            t_kind+=("$kind") t_default+=("$default") t_safe+=("$safe") t_label+=("$label")
        done < "$work_budget_table"
    fi
    # same[i] is 1 when row i measured the work of the table's row i.
    for ((i = 0; i < ${#m_kind[@]}; i++)); do
        same[i]=0
        if ((i < ${#t_kind[@]})) && [[ ${t_kind[i]} == "${m_kind[i]}" && ${t_label[i]} == "${m_label[i]}" ]]; then
            same[i]=1
        fi
    done
    rows=${#m_kind[@]}
    ((${#t_kind[@]} > rows)) && rows=${#t_kind[@]}
    for ((i = 0; i < rows; i++)); do
        if ((i >= ${#m_kind[@]})); then
            printf 'work row %d (%s) was not measured: %s\n' "$((i + 1))" "${t_kind[i]}" "${t_label[i]}" >&2
            failed=1 unmatched=1
            continue
        fi
        if ((i >= ${#t_kind[@]})); then
            printf 'work row %d (%s) has no baseline row: %s\n' "$((i + 1))" "${m_kind[i]}" "${m_label[i]}" >&2
            failed=1 unmatched=1
            continue
        fi
        if ((same[i] == 0)); then
            printf 'work row %d (%s) has another command or kind than its baseline row (%s):\n    measured: %s\n    baseline: %s\n' \
                "$((i + 1))" "${m_kind[i]}" "${t_kind[i]}" "${m_label[i]}" "${t_label[i]}" >&2
            failed=1 unmatched=1
            continue
        fi
        column="t_$work_configuration[$i]"
        base=${!column}
        value=${m_value[i]}
        if [[ ! $base =~ ^[1-9][0-9]*$ ]]; then
            printf 'work row %d (%s) has no %s baseline: %s\n' "$((i + 1))" "${m_kind[i]}" "$work_configuration" "${m_label[i]}" >&2
            failed=1
        elif ((value * 4 > base * 5)); then
            printf 'work row %d (%s, %s) is %d, over 1.25 times its baseline %d: %s\n' \
                "$((i + 1))" "${m_kind[i]}" "$work_configuration" "$value" "$base" "${m_label[i]}" >&2
            failed=1
        elif ((value * 5 < base * 4)); then
            printf 'work row %d (%s, %s) is %d, under its baseline %d divided by 1.25: %s\n' \
                "$((i + 1))" "${m_kind[i]}" "$work_configuration" "$value" "$base" "${m_label[i]}" >&2
            failed=1
        else
            # The largest change from a baseline, in parts per million.
            change=$(((value - base) * 1000000 / base))
            if ((${change#-} > largest)); then
                largest=${change#-} largest_row=$i
            fi
        fi
    done
    if ((failed == 0)); then
        if ((largest >= 0)); then
            column="t_$work_configuration[$largest_row]"
            base=${!column}
            change=$(((m_value[largest_row] - base) * 1000000 / base))
            printf 'ExNative %s check: work within its budgets; the largest change, %s%d.%04d%%, is row %d (%s): %s\n' \
                "$check_name" "$( ((change < 0)) && printf -- - || printf + )" "$((${change#-} / 10000))" \
                "$((${change#-} % 10000))" "$((largest_row + 1))" "${m_kind[largest_row]}" "${m_label[largest_row]}" >&2
        fi
        return 0
    fi
    if ((unmatched)); then
        # The usual cause is an edit to the test, not a change in work.
        printf '%s\n' \
            "The commands this check ran no longer match its rows of tests/work-budgets.tsv. A row" \
            "belongs to the exact text of its command, in order, so editing, adding, removing or" \
            "reordering a command fails the check even when its work is the same. Once that change" \
            "is intended, replace the check's rows with the rows below. A \"-\" left in the other" \
            "configuration's column, where the check has a preferSafe- counterpart, comes from that" \
            "check's own failure (see the header of tests/work-budgets.tsv)." >&2
        printf 'ExNative %s check failed: its commands do not match its rows of work-budgets.tsv; its measured rows:\n' \
            "$check_name" >&2
    else
        printf 'ExNative %s check failed: work outside its budgets; its measured rows of work-budgets.tsv:\n' \
            "$check_name" >&2
    fi
    for ((i = 0; i < ${#m_kind[@]}; i++)); do
        cells=''
        for configuration in default safe; do
            if [[ $configuration == "$work_configuration" ]]; then
                value=${m_value[i]}
            elif ((same[i])); then
                column="t_$configuration[$i]"
                value=${!column}
            else
                value=-
            fi
            cells+=$'\t'$value
        done
        printf '%s\t%s%s\t%s\n' "$work_budget_name" "${m_kind[i]}" "$cells" "${m_label[i]}" >&2
    done
    work_backstop_row
    return 1
}

expect_bytes() {
    printf '%s' "$2" >"$expected_output_file" || die 'could not write expected output'
    cmp -s "$1" "$expected_output_file" ||
        { diff -u "$expected_output_file" "$1" >&2; die "unexpected output in ${1##*/}"; }
}

last_diagnostic() {
    local code=$1 message=$2
    tail -n 1 "$stderr" |
        jq -e --arg code "$code" --arg message "$message" \
            '.code == $code and .message == $message' >/dev/null ||
        { cat "$stderr" >&2; die 'unexpected compiler diagnostic'; }
}
