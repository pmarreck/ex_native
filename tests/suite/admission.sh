#!/usr/bin/env bash
# Use synthetic cgroup inputs and a real, isolated process group. No Nix
# daemon, host resource assumptions, elapsed-time assertions or retries.
set -euo pipefail
# shellcheck source=nix/build-admission.sh
source "$1"
work=$(mktemp -d "$PWD/admission.XXXXXXXX")
cd "$work"
reject() {
  if "$@" >/dev/null; then echo "unexpected success: $*" >&2; exit 1; fi
}
expect() {
  local expected=$1 result
  shift
  result=$("$@")
  [[ $result == "$expected" ]] || { echo "$* gave $result, wanted $expected" >&2; exit 1; }
}
# No controller means preserving the original Nix configuration and status.
daemon_group=$work/absent
nix() {
  [[ $* == 'store info' ]] || return 1
  echo connected > store-info
  if [[ -f socket-active ]]; then
    mkdir "$daemon_group"
    cp memory.current memory.pressure memory.high memory.max "$daemon_group"
  fi
}
export NIX_CONFIG='cores = 1'
rc=0
# shellcheck disable=SC2016 # Inspect the child's configuration.
(admit_build full bash -c '[[ $NIX_CONFIG == "cores = 1" ]] && exit 42') || rc=$?
[[ $rc == 42 && -s store-info ]]
daemon_group=$work
host_pressure=$work/host
hi=$((48*gib))
free=$((32*1048576))
expect 8 job_count full "$((12*gib-1))" "$hi" "$free" 0 inactive
expect 2 job_count full "$((12*gib))" "$hi" "$free" 0 inactive
expect 7 job_count full 0 "$((hi-1))" "$free" 0 inactive
expect 6 job_count full 0 "$hi" "$((free-1))" 0 inactive
expect 3 job_count full 0 "$hi" "$free" 1 inactive
expect 1 job_count full 0 "$hi" "$free" 0 active
expect 3 job_count full 0 "$((16*gib))" "$((16*1048576))" 0 inactive
expect 1 job_count full 0 "$((16*gib))" "$((8*1048576))" 1 inactive
reject job_count full 0 "$hi" 1024 0 inactive
echo max > memory.high
echo max > memory.max
expect "$hi" watermark
expect "$((40*gib))" stop_limit
echo "$((16*gib))" > memory.max
expect "$((16*gib))" watermark
expect "$((16*gib*5/6))" stop_limit
echo max > memory.max
reject job_count full missing "$hi" "$free" 0 inactive
reject job_count full 0 "$hi" "$free" 0 missing
expect 8 job_count focused 0 "$hi" "$((free*2))" 0 inactive
expect 4 job_count focused "$((10*gib))" "$hi" "$((20*1048576))" 0 inactive
expect 3 job_count focused 0 "$hi" "$free" 1 inactive
expect 1 job_count focused 0 "$hi" "$free" 1 active
expect 1 job_count focused "$((20*gib))" "$hi" "$free" 0 inactive
reject job_count focused "$((33*gib))" "$hi" "$free" 0 inactive
reject job_count focused 0 "$hi" 1024 0 inactive

psi() { echo "some avg10=$1 avg60=$2 avg300=0.00 total=0"; }
psi 0.49 0.49 > host
psi 0.49 0.49 > memory.pressure
clear_pressure
psi 0.50 0.00 > host
reject clear_pressure
psi 0.00 0.00 > host
psi 0.00 0.50 > memory.pressure
reject clear_pressure
echo 'some invalid' > memory.pressure
reject clear_pressure
reject some_avg10 memory.pressure
# Three consecutive clear readings, including a reset after the second.
# shellcheck disable=SC2329 # Called by the production admission loop.
capacity() {
  local next
  read -r next < position
  echo "$((next+1))" > position
  [[ $next != 2 && $next -lt 6 ]] || return 1
  echo 8
}
# shellcheck disable=SC2329 # await_capacity uses a simulated clock.
sleep() { :; }
echo 0 > position
expect 8 await_capacity full
grep -qx 6 position
reject await_capacity full
unset -f sleep

busy_since=-1 previous=-1 duration=0
for ((i=0;i<155;i++)); do
  pressure_sample "$((100*i))" "$((40*gib-1))" 5.60
  [[ $reason == clear ]]
done
# December 29 incident. Exercise the two stop conditions separately too.
pressure_sample 15500 55467016192 78.49
[[ $reason == memory ]]
pressure_sample 15600 1 0.00
for ((i=157;i<217;i++)); do
  pressure_sample "$((100*i))" 1 20.00
  [[ $reason == clear ]]
done
pressure_sample 21700 1 20.00
[[ $reason == pressure && $duration == 60 ]]
pressure_sample 22300 1 78.49
[[ $reason == clear && $duration == 0 ]]
pressure_sample 22400 1 19.99
[[ $reason == clear && $busy_since == -1 ]]
pressure_sample 22500 1 missing
[[ $reason == missing ]]
pressure_sample 22600 missing 0.00
[[ $reason == missing ]]

# Coordinate with the session leader via FIFO, never by guessing how
# long setsid takes. A different start time must not signal this process.
where=$(mktemp -d "$work/run.XXXXXXXX")
mkfifo ready blocked
setsid -- bash -c 'echo "$$" > ready; read -r _ < blocked' &
child=$!
read -r leader < ready
[[ $leader == "$child" ]]
read -r pg sid birth < <(identity "$child")
[[ $pg == "$child" && $sid == "$child" ]]
reject stop_group "$child" "$((birth+1))" "$where"
[[ ! -e $where/stop.log ]]
psi 0.00 0.00 > memory.pressure
echo "$((40*gib))" > memory.current
guard=0 rc=0
watch_group "$child" "$birth" "$where" || guard=$?
wait "$child" || rc=$?
[[ $guard == 75 && $rc == 143 && -s $where/stop.log ]]
grep -qx memory "$where/stopped"

prior=$where
history=$work
where=$(mktemp -d "$work/run.XXXXXXXX")
echo 'guard 75 suite 143' > "$prior/status"
echo 8 > "$prior/jobs"
echo full > "$prior/command"
echo focused > "$where/command"
reject verified_stop "$prior"
echo full > "$where/command"
verified_stop "$prior"
echo pressure > "$prior/stopped"
verified_stop "$prior"
echo missing > "$prior/stopped"
reject verified_stop "$prior"
echo memory > "$prior/stopped"
echo 'guard 0 suite 1' > "$prior/status"
reject verified_stop "$prior"
echo 'guard 75 suite 143' > "$prior/status"
echo 6 > "$prior/jobs"
reject verified_stop "$prior"
# Launch through the production handshake with a synthetic controller.
# Verify both streams, exact child status, a single continuation and the
# absence of a lease after the launcher exits.
export XDG_STATE_HOME=$work/state
export NIX_CONFIG='keep-failed = true'
echo 0 > memory.current
echo 0 > position
cat > probe <<'EOF'
echo "child stdout"
echo "child stderr" >&2
echo "$NIX_CONFIG" > settings
exit 41
EOF
launch() {
  local want=$1 status=0
  (admit_build full bash probe) > output 2> diagnostics || status=$?
  if [[ $status != "$want" ]]; then
    cat diagnostics >&2
    echo "launch status $status, expected $want" >&2
    exit 1
  fi
}
# shellcheck disable=SC2329 # The streak is covered above.
await_capacity() { echo 8; }
# shellcheck disable=SC2329 # Recheck after acquiring the lock.
capacity() { echo 8; }
touch socket-active
daemon_group=$work/cold
launch 41
[[ -d $daemon_group ]]
daemon_group=$work
grep -qx 'child stdout' output
grep -qx 'child stderr' diagnostics
grep -qx 'keep-failed = true' settings
grep -qx 'max-jobs = 8' settings
grep -qx "cores = $admission_cores" settings
evidence=$(sed -n 's/.*Evidence //p' diagnostics)
grep -qx 'guard 0 suite 41' "$evidence/status"
export EXN_AFTER_PRESSURE=$evidence
launch 65
# Run a second program under the real monitor. It blocks in the same
# session until the first memory sample, even if that sample is immediate.
unset EXN_AFTER_PRESSURE
echo "$((40*gib))" > memory.current
cat > probe <<'EOF'
if [[ $NIX_CONFIG == *"max-jobs = 8"* ]]; then read -r _ < blocked; fi
echo "$NIX_CONFIG" > settings
EOF
launch 75
evidence=$(sed -n 's/.*Evidence //p' diagnostics)
grep -qx 'guard 75 suite 143' "$evidence/status"
grep -qx memory "$evidence/stopped"
echo 0 > memory.current
export EXN_AFTER_PRESSURE=$evidence
launch 0
grep -qx 'max-jobs = 6' settings
launch 65
unset EXN_AFTER_PRESSURE

# The probe inherits the write side of the lifetime pipe. EOF proves
# that all holders have exited, including the child of the session leader.
mkfifo lifetime
cat > probe <<'EOF'
echo "$$" > ready
read -r _ < blocked
EOF
for signal in HUP KILL; do
  (admit_build full bash probe) 5> lifetime > output 2> diagnostics &
  supervisor=$!
  exec 6< lifetime
  read -r child < ready
  evidence=$(sed -n 's/.*Evidence //p' diagnostics)
  {
    echo "Sending $signal to test launcher $supervisor, child $child"
    identity "$supervisor"
    identity "$child"
    ps -p "$supervisor,$child" -o pid,pgid,sid,lstart,comm
  } >> signals.log
  builtin kill -s "$signal" "$supervisor"
  rc=0
  wait "$supervisor" || rc=$?
  if [[ $signal == HUP ]]; then [[ $rc == 129 ]]; else [[ $rc == 137 ]]; fi
  if read -r -t 30 _ <&6; then exit 1; else [[ $? == 1 ]]; fi
  exec 6<&-
  [[ -s $evidence/stop.log ]]
  if [[ -r /proc/$child/stat ]]; then
    [[ $(awk '{print $3}' "/proc/$child/stat") == Z ]]
  fi
done
echo 'Admission, pressure history, isolated stop, recovery and launcher lifetime checks passed'
