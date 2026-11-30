#!/usr/bin/env bash
# A Nix boundary fixture. FIFO rendezvous requires the build and host lanes
# to run concurrently, without a timing assertion or a sleep.
set -uo pipefail
printf '%s\n' "$*" >> "$SUITE_STATE/calls" || exit
case "$1" in
  build)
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
    if [[ $2 == .#host-check ]]; then
      read -r ready < "$SUITE_STATE/build-to-host" || exit
      [[ $ready == 'build ready' ]] || exit 1
      printf 'host ready\n' > "$SUITE_STATE/host-to-build" || exit
    fi
    [[ $SUITE_MODE != host-fails || $2 != .#windows-host-check ]]
    ;;
  *) exit 2 ;;
esac
