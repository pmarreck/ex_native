#!/usr/bin/env bash
# Hold the frontend at a FIFO and deliver the deadline signal after it starts.
# The compiler worker must appear separately from the sleeping main thread.
set -uo pipefail
source "$1" || exit
source_file=$2
setup deadline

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
    bash -c "$deadline_wrapper" deadline 60s exnative check "$source_file" --native \
    > "$stdout" 2> "$stderr" &
wrapper=$!
read -r frontend < "$work/ready" || exit
read -r frontend_stat < "/proc/$frontend/stat" || exit
read -r _ compiler _ <<< "${frontend_stat##*) }"
read -r compiler_stat < "/proc/$compiler/stat" || exit
read -r _ supervisor _ <<< "${compiler_stat##*) }"
[[ $supervisor == "$wrapper" ]] || die 'the held frontend did not belong to the test command'
cat "/proc/$wrapper/stat" "/proc/$wrapper/cmdline" >> "$work/operations.log" || exit
kill -TERM "$wrapper" || exit
status=0
wait "$wrapper" || status=$?
[[ $status == 124 ]] || die "expected deadline exit 124, got $status"

grep -Eq "^  pid $compiler \(parent $wrapper, start [0-9]+\) exnative: state " "$stderr" &&
    grep -Eq '^    tid [0-9]+ exnative: state ., wchan [^,]+, cpu ticks [0-9]+, major faults [0-9]+$' "$stderr" &&
    grep -Eq "^  pid $frontend \(parent $compiler, start [0-9]+\) .*: state " "$stderr" ||
    { cat "$stderr" >&2; die 'deadline snapshot lost the compiler worker or its process ancestry'; }
