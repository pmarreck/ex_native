#!/usr/bin/env bash
# A Nix boundary fixture. FIFO rendezvous requires the build and host lanes
# to run concurrently, without a timing assertion or a sleep.
set -uo pipefail
# A cold launcher probes for the daemon before deciding on a portable run.
if [[ $* == 'store info' ]]; then exit 0; fi
# Bash printf may split a long record across writes. Give every concurrent
# invocation its own file; the checker reads them after all lanes exit.
call_record=$(mktemp "$SUITE_STATE/calls/call.XXXXXXXX") || exit
printf '%s\n' "$*" > "$call_record" || exit
case "$1" in
  build)
    # Named checks build alone, with no host lanes to meet.
    if [[ $SUITE_MODE == named* ]]; then
      [[ $SUITE_MODE != named-fails ]]
      exit
    fi
    if [[ $* == *--print-out-paths* ]]; then
      printf '%s\n' "$SUITE_STATE/project"
      exit 0
    fi
    [[ $* == *'.#checks.'* ]] || exit 0
    printf 'build ready\n' > "$SUITE_STATE/build-to-host" || exit
    read -r ready < "$SUITE_STATE/host-to-build" || exit
    [[ $ready == 'host ready' ]] || exit 1
    [[ $SUITE_MODE != build-fails ]]
    ;;
  run)
    if [[ $2 == .#sdk-linux-arm64-host-check ]]; then
      printf 'arm64 ready\n' > "$SUITE_STATE/arm-to-host" || exit
      read -r ready < "$SUITE_STATE/host-to-arm" || exit
      [[ $ready == 'native ready' ]] || exit 1
    fi
    if [[ $2 == .#host-check ]]; then
      read -r ready < "$SUITE_STATE/arm-to-host" || exit
      [[ $ready == 'arm64 ready' ]] || exit 1
      printf 'native ready\n' > "$SUITE_STATE/host-to-arm" || exit
      read -r ready < "$SUITE_STATE/build-to-host" || exit
      [[ $ready == 'build ready' ]] || exit 1
      printf 'host ready\n' > "$SUITE_STATE/host-to-build" || exit
    fi
    [[ ($SUITE_MODE != host-fails || $2 != .#windows-host-check) &&
       ($SUITE_MODE != native-host-fails || $2 != .#host-check) ]]
    ;;
  *) exit 2 ;;
esac
