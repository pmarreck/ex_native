#!/usr/bin/env bash
# Hold the frontend at a FIFO and deliver the backstop signal after it starts.
# The compiler worker must appear separately from the sleeping main thread.
# Then end a waiting VM for lack of CPU, a busy loop at its backstop, and
# let work that progresses slowly, or in a process that left the command's
# tree, run past the idle limit, and give progress-limit.sh (the third
# argument) the same controls.
set -uo pipefail
source "$1" || exit
source_file=$2
setup deadline

parent_of() {
    local stat parent
    read -r stat < "/proc/$1/stat" || return 1
    read -r _ parent _ <<< "${stat##*) }"
    printf '%s\n' "$parent"
}

# Prints the line that the command of a run in the background (RUNNER)
# writes to FIFO, waiting as long as the run lasts, which its own limits
# end, rather than for a fixed time a throttled host can exceed; prints
# nothing if the run ends first. Opening the FIFO for reading and writing
# does not wait for the writer.
read_announcement() {
    local runner=$2 fifo line='' part=''
    exec {fifo}<> "$1" || return 1
    while :; do
        # A read that times out keeps the part of a line it got.
        if read -r -t 1 -u "$fifo" part; then line+=$part; break; fi
        line+=$part
        if ! kill -0 "$runner" 2>/dev/null; then
            # The command may have written just before the run ended, after
            # the last read gave up: read once more before deciding.
            if read -r -t 1 -u "$fifo" part; then line+=$part; else line=; fi
            break
        fi
    done
    exec {fifo}<&-
    printf '%s\n' "$line"
}

mkfifo "$work/ready" "$work/held" || exit
shim=$work/held-frontend
{
    printf '#!%s\n' "$BASH"
    cat <<'SHIM'
printf '%s\n' "$BASHPID" > "$TMPDIR/ready" || exit
read -r ignored < "$TMPDIR/held"
SHIM
} > "$shim" || exit
stat -c '%n %a' "$shim" > "$work/operations.log" || exit
chmod u+x "$shim" || exit

env -i "${test_env[@]}" EXN_ELIXIR="$shim" \
    bash -c "$deadline_wrapper" deadline 600 10m exnative check "$source_file" --native \
    > "$stdout" 2> "$stderr" &
wrapper=$!
# This control needs a compiler that actually starts the external
# frontend. A compiler which exits before the handshake cannot supply
# the process ancestry this test asserts.
frontend=$(read_announcement "$work/ready" "$wrapper") || exit
if [[ ! $frontend =~ ^[0-9]+$ ]]; then
    wait "$wrapper"
    cat "$stderr" >&2
    die 'external frontend did not announce its PID'
fi
compiler=$(parent_of "$frontend") || exit
[[ $(parent_of "$compiler") == "$wrapper" ]] || die 'the held frontend did not belong to the test command'
cat "/proc/$wrapper/stat" "/proc/$wrapper/cmdline" >> "$work/operations.log" || exit
kill -TERM "$wrapper" || exit
status=0
wait "$wrapper" || status=$?
[[ $status == 124 ]] || die "expected deadline exit 124, got $status"

grep -Eq "^  pid $compiler \(parent $wrapper, start [0-9]+\) exnative: state " "$stderr" &&
    grep -Eq '^    tid [0-9]+ exnative: state ., wchan [^,]+, cpu ticks [0-9]+ \(user [0-9]+, system [0-9]+\), major faults [0-9]+$' "$stderr" &&
    grep -Eq "^  pid $frontend \(parent $compiler, start [0-9]+\) .*: state " "$stderr" ||
    { cat "$stderr" >&2; die 'deadline snapshot lost the compiler worker or its process ancestry'; }

# User and system time are reported apart, since reclaim on behalf of an
# allocating thread counts as its system time, and they add up to the
# total. Each process's resident and swapped-out memory follow, then its
# cgroup (a build's limits are not readable inside the sandbox) and the
# host's available memory and swap.
line=$(grep -Em1 '^    tid [0-9]+ exnative: ' "$stderr")
[[ $line =~ cpu\ ticks\ ([0-9]+)\ \(user\ ([0-9]+),\ system\ ([0-9]+)\) ]] &&
    ((BASH_REMATCH[1] == BASH_REMATCH[2] + BASH_REMATCH[3])) ||
    { cat "$stderr" >&2; die 'deadline snapshot CPU ticks are not user plus system time'; }
grep -Eq "^  pid $compiler \(parent $wrapper, start [0-9]+\) exnative: .*, major faults [0-9]+, rss [1-9][0-9]* kB, swapped [0-9]+ kB$" "$stderr" ||
    { cat "$stderr" >&2; die 'deadline snapshot lacks the compiler process memory'; }
grep -Eq '^cgroup /' "$stderr" ||
    { cat "$stderr" >&2; die 'deadline snapshot lacks the cgroup'; }
line=$(grep -Em1 '^host memory: ' "$stderr")
[[ $line =~ ^host\ memory:\ available\ ([0-9]+)\ of\ ([0-9]+)\ kB,\ swap\ free\ ([0-9]+)\ of\ ([0-9]+)\ kB$ ]] &&
    ((BASH_REMATCH[1] <= BASH_REMATCH[2] && BASH_REMATCH[3] <= BASH_REMATCH[4])) ||
    { cat "$stderr" >&2; die 'deadline snapshot lacks the host memory and swap'; }

# The VM announces readiness only after its caller has a stable waiting stack.
cat > "$work/waiting.exs" <<'ELIXIR' || exit
defmodule WaitingFrontend do
  def announce(parent, ready) do
    case Process.info(parent, [:status, :current_function]) do
      [status: :waiting, current_function: {Process, :sleep, 1}] ->
        File.write!(ready, System.pid() <> "\n")
        Process.sleep(:infinity)

      _ ->
        announce(parent, ready)
    end
  end
end

parent = self()
[ready] = System.argv()
Process.register(parent, :exnative_deadline_waiter)
send(parent, :exnative_deadline_mailbox_payload)
spawn_monitor(fn -> WaitingFrontend.announce(parent, ready) end)
Process.sleep(:infinity)
ELIXIR

check_dump() (
    local completeness=$1 byte_limit=${2-} runner beam wrapper timer
    local ready=$work/beam-ready-$completeness
    mkfifo "$ready" || exit
    if [[ -n $byte_limit ]]; then test_env+=("ERL_CRASH_DUMP_BYTES=$byte_limit"); fi

    deadline_beam_dump=1 test_idle_limit=600 run 124 elixir "$work/waiting.exs" "$ready" &
    runner=$!
    beam=$(read_announcement "$ready" "$runner") || exit
    [[ -n $beam ]] || { wait "$runner"; die 'BEAM did not announce its waiting stack'; }
    [[ $beam =~ ^[0-9]+$ ]] || die 'invalid readiness PID'
    counter=$(parent_of "$beam") || die 'the waiting VM has no instruction counter'
    [[ $(< "/proc/$counter/comm") == count-work ]] || die 'the waiting VM is not counted'
    wrapper=$(parent_of "$counter") || die 'the waiting VM has no watchdog'
    timer=$(parent_of "$wrapper") || die 'the watchdog has no timer'
    [[ $(parent_of "$timer") == "$runner" ]] || die 'the waiting VM belongs to another command'
    [[ $(readlink "/proc/$wrapper/cwd") == "$work" ]] || die 'the watchdog is outside the fixture'
    cat "/proc/$wrapper/stat" "/proc/$wrapper/cmdline" >> "$work/operations.log" || exit
    kill -TERM "$wrapper" || exit
    wait "$runner" || exit

    grep -Fq "Requesting BEAM crash snapshot from pid $beam (start " "$stderr" &&
        grep -Fq 'Slogan: Received SIGUSR1' "$stderr" &&
        grep -Fxq "BEAM crash snapshot $completeness" "$stderr" ||
        { cat "$stderr" >&2; die "the watchdog did not report the $completeness BEAM snapshot"; }
    awk -v complete="BEAM crash snapshot $completeness" '
        $0 == complete { classified = 1 }
        /^Slogan: Received SIGUSR1$/ { before_stacks = classified }
        END { exit !before_stacks }
    ' "$stderr" ||
        { cat "$stderr" >&2; die 'the watchdog deferred completeness until after the stack scan'; }
    if [[ $completeness == complete ]]; then
        grep -Fq "'Elixir.Process':sleep/1" "$stderr" ||
            { cat "$stderr" >&2; die 'the watchdog did not report the waiting BEAM stack'; }
        awk '
            /^=/ { waiter = 0 }
            /^Name: exnative_deadline_waiter$/ { waiter = 1 }
            waiter && /^Message queue length: 1$/ { queued = 1 }
            waiter && /^Link list: .*[{]to,</ { monitored = 1 }
            END { exit !(queued && monitored) }
        ' "$stderr" ||
            { cat "$stderr" >&2; die 'the watchdog did not report the waiting BEAM process mailbox and monitor'; }
        if grep -Fq exnative_deadline_mailbox_payload "$stderr"; then
            die 'the watchdog reported the message payload'
        fi
    fi
)

check_dump complete || exit
check_dump incomplete 2048 || exit

# A VM that waits uses no CPU: it is ended after test_idle_limit seconds,
# with the same report and BEAM snapshot as at the backstop.
deadline_beam_dump=1 test_idle_limit=3 run 124 elixir "$work/waiting.exs" "$work/idle-ready" || exit
grep -Fxq 'no CPU for 3 s; processes the command started:' "$stderr" &&
    grep -Fxq 'BEAM crash snapshot complete' "$stderr" &&
    grep -Fq "'Elixir.Process':sleep/1" "$stderr" ||
    { cat "$stderr" >&2; die 'the idle limit did not end and report the waiting VM'; }

# A busy loop uses CPU throughout, so only its backstop ends it, after it
# has run longer than the idle limit.
test_idle_limit=3 test_backstop=6s run 124 bash -c 'while :; do :; done' || exit
grep -Fxq 'backstop of 6s passed; processes the command started:' "$stderr" ||
    { cat "$stderr" >&2; die 'the backstop did not end and report the busy loop'; }
if grep -Fq 'no CPU for' "$stderr"; then
    die 'the idle limit ended a command that used CPU'
fi

# A process that has left the command's tree, as a daemon's double fork
# leaves it, ends with the command: it keeps the command's process group,
# which the stop kills. The orphan holds the only writer of a FIFO, so the
# test learns of its end as an event: end of file.
check_orphan() (
    local ready=$work/orphan-ready alive=$work/orphan-alive runner command counter wrapper orphan line
    mkfifo "$ready" "$alive" || exit
    test_idle_limit=600 run 124 bash -c '
        (sleep 1000 9> "$1/orphan-alive" & printf "%s\n" "$!" > "$1/orphan.pid")
        printf "%s\n" "$$" > "$1/orphan-ready"
        exec sleep 1000
    ' orphan "$work" &
    runner=$!
    # The command announces itself once the orphan's parent has exited; the
    # orphan's open of the FIFO waits for this reader.
    command=$(read_announcement "$ready" "$runner") || exit
    [[ -n $command ]] || { wait "$runner"; die 'the command did not announce itself'; }
    exec {orphan_alive}< "$alive" || exit
    orphan=$(< "$work/orphan.pid") || exit
    [[ $(parent_of "$orphan") != "$command" ]] || die 'the orphan did not leave the command tree'
    counter=$(parent_of "$command") || die 'the command has no instruction counter'
    [[ $(< "/proc/$counter/comm") == count-work ]] || die 'the command is not counted'
    wrapper=$(parent_of "$counter") || die 'the command has no watchdog'
    cat "/proc/$wrapper/stat" "/proc/$wrapper/cmdline" "/proc/$orphan/stat" >> "$work/operations.log" || exit
    kill -TERM "$wrapper" || exit
    wait "$runner" || exit
    # End of file at once when the stop ended the orphan; a minute bounds
    # only the failure, an orphan the stop left running.
    if read -r -t 60 -u "$orphan_alive" line || (($? > 128)); then
        kill -KILL "$orphan"
        die 'a process outside the command tree outlived the stop'
    fi
    exec {orphan_alive}<&-
)
check_orphan || exit

# A process that has left the command's tree and keeps working is the
# command's work, as every program wine starts is (wine forks twice to
# start one): it keeps the command's process group, so its CPU counts, and
# the idle limit does not end a command that only waits for it. Here the
# command reads, through cat, a pipe that only the orphan holds open, while
# the orphan does six fixed amounts of work a second apart: its CPU comes
# within every idle limit, it runs at least 6 s however fast the host is,
# and the instructions it retires do not depend on the host's speed.
start=$SECONDS
test_idle_limit=3 run 0 bash -c '(for piece in 1 2 3 4 5 6; do for ((n = 0; n < 200000; n++)); do :; done; sleep 1; done &) | cat' || exit
((SECONDS - start >= 6)) || die 'the command that waited for its busy orphan ended early'

# Fixed amounts of work a second apart: the command progresses however
# slowly a busy host runs it, and runs past the idle limit.
start=$SECONDS
test_idle_limit=4 run 0 bash -c 'for piece in 1 2 3 4 5 6; do for ((n = 0; n < 200000; n++)); do :; done; sleep 1; done' || exit
((SECONDS - start > 4)) || die 'the slowly progressing command ended within the idle limit'

# progress-limit.sh gives a derivation's commands outside run the same
# limits. It passes the command's input, output, error output and exit
# status through, and ends a command that waits at its idle limit and one
# that keeps working only at its backstop, each with the report of its
# processes.
limit=$3
output=$(printf 'b\na\n' | bash "$limit" "$1" 5 30s sort) && [[ $output == $'a\nb' ]] ||
    die 'progress-limit.sh did not pass input and output through'
status=0
bash "$limit" "$1" 5 30s bash -c 'echo kept >&2; exit 3' 2> "$work/limit.err" || status=$?
((status == 3)) && grep -Fxq kept "$work/limit.err" ||
    { cat "$work/limit.err" >&2; die "progress-limit.sh did not pass error output and exit status 3 through (got $status)"; }
status=0
bash "$limit" "$1" 2 60s sleep 100 2> "$work/limit.err" || status=$?
((status == 124)) && grep -Fxq 'no CPU for 2 s; processes the command started:' "$work/limit.err" &&
    ! grep -Fq 'backstop of' "$work/limit.err" ||
    { cat "$work/limit.err" >&2; die "progress-limit.sh did not end a waiting command at its idle limit (got $status)"; }
status=0
bash "$limit" "$1" 3 5s bash -c 'while :; do :; done' 2> "$work/limit.err" || status=$?
((status == 124)) && grep -Fxq 'backstop of 5s passed; processes the command started:' "$work/limit.err" &&
    ! grep -Fq 'no CPU for' "$work/limit.err" ||
    { cat "$work/limit.err" >&2; die "progress-limit.sh did not end a busy command at its backstop (got $status)"; }

# The same through progress-limit.sh, which the builds under wine run in:
# a command that waits for a busy orphan runs on, and one whose orphan
# waits too ends at the idle limit, with the orphan in the report.
status=0
start=$SECONDS
bash "$limit" "$1" 3 60s bash -c '(for piece in 1 2 3 4 5 6; do for ((n = 0; n < 200000; n++)); do :; done; sleep 1; done &) | cat' \
    2> "$work/limit.err" || status=$?
((status == 0 && SECONDS - start >= 6)) ||
    { cat "$work/limit.err" >&2; die "progress-limit.sh ended a command whose orphan kept working (got $status)"; }
status=0
bash "$limit" "$1" 3 60s bash -c '(bash -c "sleep 100; :" waiting-orphan &) | cat' 2> "$work/limit.err" || status=$?
((status == 124)) && grep -Fxq 'no CPU for 3 s; processes the command started:' "$work/limit.err" &&
    grep -Fq 'sleep 100; : waiting-orphan' "$work/limit.err" ||
    { cat "$work/limit.err" >&2; die "progress-limit.sh did not end and report a command whose orphan waits (got $status)"; }
