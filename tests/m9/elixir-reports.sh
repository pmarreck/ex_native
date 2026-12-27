#!/usr/bin/env bash
# elixir-reports.sh elixir COUNT PROGRAM MODULE FUNCTION: the reports of the
#   failed processes of PROGRAM, from Elixir's log
# elixir-reports.sh native COUNT REPORTS: those an actor program wrote to REPORTS
# Either fails unless there are COUNT reports. Both name a source file without
# its directory, which differs between the two. Elixir's log also has the line
# that names the process, and the frames of the functions of OTP and Elixir,
# which an actor program does not show yet.
set -euo pipefail
script=${ELIXIR_REPORTS:-$(dirname -- "${BASH_SOURCE[0]}")/elixir-reports.exs}
file='s#^    /[^ ]*[-/]([A-Za-z0-9_]+\.ex:[0-9]+: )#    \1#'

case $1 in
  elixir)
    if ! log=$(elixir -r "$3" "$script" "$4" "$5" "$2" 2>&1 >/dev/null); then
      printf '%s\n' "$log" >&2
      exit 1
    fi
    reports=$(sed -E -e '/^Process #PID<[0-9.]+> .*(raised an exception|terminating)$/d' \
      -e '/^    \((elixir|stdlib) [0-9.]+\) /d' -e "$file" <<<"$log")
    ;;
  native) reports=$(sed -E "$file" "$3") ;;
  *)
    echo "usage: elixir-reports.sh elixir COUNT PROGRAM MODULE FUNCTION | native COUNT REPORTS" >&2
    exit 2
    ;;
esac
found=$(grep -c '^\*\* (' <<<"$reports" || true)
if [[ $found != "$2" ]]; then
  echo "elixir-reports: expected $2 reports, found $found" >&2
  exit 1
fi
printf '%s\n' "$reports"
