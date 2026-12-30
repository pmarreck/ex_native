#!/usr/bin/env bash
# The Nix daemon charges unrelated projects to the same memory controller.
# Use its live counters where available. Other hosts keep their Nix settings.
gib=1073741824
daemon_group=/sys/fs/cgroup/system.slice/nix-daemon.service
host_pressure=/proc/pressure/memory
admission_cores=4

# Each input has one "some" line. Missing data cannot count as clear.
clear_pressure() {
  awk '
    $1=="some" && $2 ~ /^avg10=[0-9]+[.][0-9]+$/ && $3 ~ /^avg60=[0-9]+[.][0-9]+$/ &&
      substr($2,7)+0 < 0.5 && substr($3,7)+0 < 0.5 { ok[FILENAME]++ }
    END { exit !(ok[ARGV[1]]==1 && ok[ARGV[2]]==1) }
  ' "$host_pressure" "$daemon_group/memory.pressure"
}

# A clear host can use the measured eight-job configuration. Focused
# builds share with other work only with the larger 9 GiB Rust allowance.
# Keep at least 4 GiB in reserve on both the host and the daemon.
job_count() {
  local mode=$1 current=$2 high=$3 available_kib=$4 builders=$5 bootstrap=$6
  local free host jobs
  [[ $current =~ ^[0-9]+$ && $high =~ ^[0-9]+$ && $available_kib =~ ^[0-9]+$ &&
     $builders =~ ^[0-9]+$ && $bootstrap =~ ^(inactive|active)$ ]] || return 1
  [[ $mode == full || $mode == focused ]] || return 1
  (( current < high )) || return 1
  if [[ $mode == full && $bootstrap == inactive ]] && (( builders == 0 &&
      current < 12*gib && high >= 48*gib && available_kib >= 32*1048576 )); then
    echo 8
    return
  fi
  free=$((high-current))
  host=$((available_kib*1024))
  if (( free > 40*gib-current )); then free=$((40*gib-current)); fi
  if (( free > host )); then free=$host; fi
  (( free >= 8*gib )) || return 1
  if (( builders == 0 && current < 12*gib )) && [[ $bootstrap == inactive ]]; then
    jobs=$(((free-4*gib)/(4*gib)))
  else
    jobs=$(((free-4*gib)/(9*gib)))
    if [[ $bootstrap == active ]]; then jobs=1; fi
  fi
  if ((jobs<1)); then jobs=1; fi
  if [[ $mode == full && $jobs -ge 8 ]]; then jobs=7; fi
  echo "$((jobs < 8 ? jobs : 8))"
}

watermark() {
  local high maximum
  read -r high < "$daemon_group/memory.high" || return 1
  # An unlimited high watermark still has the same 40 GiB stop.
  if [[ $high == max ]]; then high=$((48*gib)); fi
  read -r maximum < "$daemon_group/memory.max" || return 1
  if [[ $maximum != max ]]; then
    [[ $maximum =~ ^[0-9]+$ && $high =~ ^[0-9]+$ ]] || return 1
    if (( maximum < high )); then high=$maximum; fi
  fi
  [[ $high =~ ^[0-9]+$ ]] || return 1
  echo "$high"
}

stop_limit() {
  local high
  high=$(watermark) || return 1
  if (( high < 48*gib )); then echo "$((high*5/6))"
  else echo "$((40*gib))"; fi
}

capacity() {
  local current high available builders state=inactive jobs
  read -r current < "$daemon_group/memory.current" || return 1
  high=$(watermark) || return 1
  clear_pressure || return 1
  available=$(awk '$1=="MemAvailable:"{print $2}' /proc/meminfo) || return 1
  builders=$(ps -eo user:32=,comm= | awk -v extra="${EXN_OTHER_BUILDERS:-}" '
    $1 ~ /^nixbld[0-9]+$/ || (extra != "" && $2 ~ extra) {++n}
    END {print n+0}') || return 1
  if [[ -n ${EXN_BOOTSTRAP_UNIT:-} ]]; then
    state=$(systemctl --user show "$EXN_BOOTSTRAP_UNIT" --value -p ActiveState) || return 1
    case $state in
      inactive|failed) state=inactive ;;
      activating|active|reloading|deactivating) state=active ;;
      *) return 1 ;;
    esac
  fi
  jobs=$(job_count "$1" "$current" "$high" "$available" "$builders" "$state") || return 1
  echo "$1 capacity $jobs jobs, daemon $current of $high bytes, host ${available} KiB available, $builders builders, bootstrap $state" >&2
  echo "$jobs"
}

await_capacity() {
  local mode=$1 i slots streak=0
  for ((i=0;i<60;i++)); do
    if slots=$(capacity "$mode"); then
      streak=$((streak+1))
      if [[ $mode == focused || $streak == 3 ]]; then echo "$slots"; return; fi
    else
      streak=0
    fi
    sleep 5
  done
  echo "No clear build capacity, holding $mode run" >&2
  return 75
}

# Use monotonic centiseconds. An observation gap breaks the streak.
# The host PSI is diagnostic only after admission.
pressure_sample() {
  local now=$1 live=$2 daemon=$3
  reason=clear
  if [[ ! $daemon =~ ^[0-9]{1,3}[.][0-9]+$ || ! $live =~ ^[0-9]+$ ||
        ! $now =~ ^[0-9]+$ ]]; then
    reason=missing
    return
  fi
  if ((10#${daemon%%.*} < 20)); then
    busy_since=-1
    duration=0
  else
    if ((busy_since<0 || now<previous || now-previous>500)); then busy_since=$now; fi
    duration=$(((now-busy_since)/100))
  fi
  previous=$now
  if ((live>=${stop_bytes:-42949672960})); then reason=memory
  elif ((duration>=60)); then reason=pressure
  fi
}

some_avg10() {
  local kind value rest
  read -r kind value rest < "$1" || return 1
  [[ $kind == some && $value =~ ^avg10=[0-9]{1,3}[.][0-9]+$ && -n $rest ]] || return 1
  echo "${value#avg10=}"
}

# Strip comm first. It may contain whitespace or closing parentheses.
identity() {
  local stat
  read -r stat < "/proc/$1/stat" || return 1
  awk '{print $3,$4,$20}' <<< "${stat##*) }"
}

stop_group() {
  local pid=$1 birth=$2 where=$3
  [[ $pid =~ ^[1-9][0-9]+$ && $birth =~ ^[0-9]+$ &&
     $(identity "$pid") == "$pid $pid $birth" ]] || return 1
  {
    printf '%s TERM group %s session %s start %s\n' "$(date -Is)" "$pid" "$pid" "$birth"
    ps -eo pid=,pgid=,sid=,lstart=,comm= | awk -v id="$pid" '$2==id && $3==id'
  } >> "$where/stop.log" || return 1
  [[ $(identity "$pid") == "$pid $pid $birth" ]] || return 1
  builtin kill -TERM -- "-$pid"
}

watch_group() {
  local pid=$1 birth=$2 where=$3 now live daemon host
  local busy_since=-1 previous=-1 duration=0 reason stop_bytes
  stop_bytes=$(stop_limit) || stop_bytes=0
  while [[ -r /proc/$pid/stat ]]; do
    read -r live < "$daemon_group/memory.current" || live=missing
    daemon=$(some_avg10 "$daemon_group/memory.pressure") || daemon=missing
    host=$(some_avg10 "$host_pressure") || host=missing
    if read -r now _ < /proc/uptime && [[ $now =~ ^[0-9]+[.][0-9]{2}$ ]]; then
      pressure_sample "$((10#${now/./}))" "$live" "$daemon"
    else
      reason=missing
    fi
    if [[ $stop_bytes == 0 ]]; then reason=missing; fi
    echo "$now $live daemon_avg10=$daemon host_avg10=$host seconds=$duration $reason" \
      >> "$where/memory.log" || reason=missing
    if [[ $reason != clear ]]; then
      echo "Stopping for $reason, $live bytes, daemon avg10 $daemon for $duration seconds" >&2
      stop_group "$pid" "$birth" "$where" || return 76
      echo "$reason" > "$where/stopped" || return 76
      return 75
    fi
    sleep 1
  done
}

# A continuation needs explicit operator review of the previous log.
# Never retry a failed check, a lost monitor or a second stop.
verified_stop() {
  local prior=$1
  [[ $prior == "$history"/run.* && ${prior##*/} =~ ^run[.][a-zA-Z0-9]{8}$ &&
     $prior == "$history/${prior##*/}" && ! -L $prior && -s $prior/stop.log ]] || return 1
  grep -qx '8' "$prior/jobs" && grep -qxE 'pressure|memory' "$prior/stopped" &&
    grep -qx 'guard 75 suite 143' "$prior/status" &&
    cmp -s "$prior/command" "$where/command"
}

# Cover the whole process group even if the monitor itself is killed.
# setpriv installs the parent death signal before this shell starts.
build_session() {
  local parent=$1 where=$2 stat
  shift 2
  read -ra stat < "/proc/$$/stat"
  [[ ${stat[4]} == "$$" && ${stat[5]} == "$$" ]] || exit 76
  trap 'stop_group "$$" "${stat[21]}" "$where" || exit 76' USR1
  # Catch a parent lost before setpriv installed the signal.
  [[ $PPID == "$parent" ]] || exit 76
  echo "$$ ${stat[21]}"
  exec >&3 3>&-
  "$@" <&0 &
  wait "$!"
}

guarded_run() {
  local jobs=$1 pid birth rc=0 guard=0
  shift
  export NIX_CONFIG="${NIX_CONFIG:+$NIX_CONFIG
}max-jobs = $jobs
cores = $admission_cores"
  echo "$jobs" > "$where/jobs"
  echo "Admitted $jobs jobs, $admission_cores cores each. Evidence $where" >&2
  # The leader identifies itself after setsid. It closes the pipe before
  # launching the command, so very short commands have a stable identity.
  local output ready leader supervisor=$BASHPID
  exec {output}>&1
  exec {ready}< <(
    # shellcheck disable=SC2016 # The new session reads its own arguments.
    exec setsid -- setpriv --pdeathsig USR1 bash -ec '
      source "$1"
      shift
      build_session "$@"
    ' _ "${BASH_SOURCE[0]}" "$supervisor" "$where" "$@" 3>&"$output" {output}>&-
  )
  pid=$!
  exec {output}>&-
  if read -r leader birth <&"$ready" && [[ $leader == "$pid" && $birth =~ ^[0-9]+$ ]]; then
    trap 'stop_group "$pid" "$birth" "$where" || true; exit 129' HUP
    trap 'stop_group "$pid" "$birth" "$where" || true; exit 143' TERM
    trap 'stop_group "$pid" "$birth" "$where" || true; exit 130' INT
    echo "$pid $birth" > "$where/leader"
    watch_group "$pid" "$birth" "$where" || guard=$?
  else
    echo "Could not verify the build session" >&2
    guard=76
  fi
  exec {ready}<&-
  wait "$pid" || rc=$?
  trap - INT TERM HUP
  echo "guard $guard suite $rc" > "$where/status"
  if ((guard)); then return "$guard"; fi
  return "$rc"
}

admit_build() {
  local mode=$1 jobs history where locks
  shift
  if [[ ! -d $daemon_group ]]; then
    # Socket activation creates the group on first connection after boot.
    nix store info >/dev/null || return 75
    if [[ ! -d $daemon_group ]]; then
      [[ -z ${EXN_AFTER_PRESSURE:-} ]] || return 65
      echo 'Unguarded build. No Nix daemon cgroup after store connection, retaining Nix settings.' >&2
      exec "$@"
    fi
  fi
  umask 077
  locks=${XDG_STATE_HOME:-$HOME/.local/state}/exnative
  history=$PWD/docs/local/admission
  mkdir -p "$locks" "$history"
  await_capacity "$mode" >/dev/null || return 75
  # Waiting does not reserve a slot. Recheck after taking the lease,
  # which the kernel releases when the build exits.
  exec 7>>"$locks/build.lock"
  flock -n 7 || { echo 'Another local ExNative build is active' >&2; return 75; }
  jobs=$(capacity "$mode") || return 75
  where=$(mktemp -d "$history/run.XXXXXXXX")
  # Bind any continuation to this command and its tracked source, including
  # working tree edits, without writing the arguments themselves to the log.
  {
    printf '%s\0' "$PWD" "$mode" "$@"
    if [[ -e .git ]]; then
      git ls-files --stage -z
      git diff --no-ext-diff --no-textconv --binary
    fi
  } | sha256sum > "$where/command"
  if [[ -n ${EXN_AFTER_PRESSURE:-} ]]; then
    verified_stop "$EXN_AFTER_PRESSURE" || { echo 'Invalid pressure continuation' >&2; return 65; }
    mkdir "$EXN_AFTER_PRESSURE/continued" || return 65
    if ((jobs>6)); then jobs=6; fi
  fi
  guarded_run "$jobs" "$@"
}

if [[ ${BASH_SOURCE[0]} == "$0" ]]; then
  set -euo pipefail
  admit_build "$@"
fi
