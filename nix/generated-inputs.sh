#!/usr/bin/env bash
# Walk the inputs of every generated program reached by the declared checks.
# Pass only the two exact negative controls as exceptions. The reference
# compiler must remain visible there so a broken detector fails the check.
set -euo pipefail
export LC_ALL=C
closure=$1
walker=$2
shift 2
[[ $# == 2 && $1 != "$2" ]]
work=$(mktemp -d)
printf '%s\n' "$@" | sort >"$work/controls"
grep -E '/[a-z0-9]{32}-exnative-generated-.+[.]drv$' "$closure" | sort -u >"$work/generated"
comm -23 "$work/controls" "$work/generated" >"$work/missing"
if [[ -s $work/missing ]]; then
  echo 'Missing stock map expansion control' >&2
  cat "$work/missing" >&2
  exit 1
fi
for control in "$@"; do
  printf '%s\n' "$control" >"$work/root"
  bash "$walker" "$work/root" >"$work/reference"
  grep -Eq -- '-exnative-compiled-frontend[.]drv$' "$work/reference"
done
comm -23 "$work/generated" "$work/controls" >"$work/programs"
test -s "$work/programs"
bash "$walker" "$work/programs" >"$work/inputs"
forbidden='elixir|erlang|exnative-(compiled-frontend|frontend|parser-oracle|parser-alias-join-frames|expander-recordings|evaluator-recordings|erlang-reference-project)'
grep -E "/[a-z0-9]{32}-($forbidden)(-|[.])" "$work/inputs" >"$work/rejected" || test "$?" = 1
if [[ -s $work/rejected ]]; then
  echo 'A generated program depends on the VM or reference data' >&2
  cat "$work/rejected" >&2
  exit 1
fi
echo "$(wc -l <"$work/programs") generated programs have independent build inputs. Verified both stock map controls."
