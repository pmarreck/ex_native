#!/usr/bin/env bash
# A callback can see its own callers, never the process that installed it.
# Compare every source frame with the pinned Elixir run in applicationFixture.
set -euo pipefail
# shellcheck source=tests/m0/independent-observe.sh
source "$1"
mode=$2
export MIX_ENV=dev HOME=$PWD
mkdir "${out:?}"
check_callbacks() {
  local project=$1 result=$2
  if [[ $mode == oracle ]]; then
    (cd "$project" && mix compile)
  fi
  observe "$project" actor CallbackTrace.main "$result"
  for stage in caller start init child prepare stop last; do
    grep -F "{:$stage, :trace, 1," "$out/$result"
  done
  grep -Fx completed "$out/$result"
}

mkdir -p trace/lib original/lib
cp "$3/mix.exs" trace/
cp "$3/mix.exs" original/
cp "$3/lib/trace.ex" trace/lib/
# Keep the original application, including the line numbers and the
# worker's generated callbacks, alongside the explicit SDK fixture.
awk '/^end$/ { skip = 0 }
     !skip { print }
     /^  def init\(:ready\),/ { skip = 1 }' trace/lib/trace.ex > original/lib/trace.ex
grep -Fq 'def code_change(' trace/lib/trace.ex
if grep -Fq 'def code_change(' original/lib/trace.ex; then exit 1; fi
check_callbacks original defaults
check_callbacks trace callbacks
