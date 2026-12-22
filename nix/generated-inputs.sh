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
# The independent test runner also generates and compiles programs inside
# its sandbox. Follow those inputs even when no package has its own drv.
grep -E '/[a-z0-9]{32}-exnative-independent-source-.+[.]drv$' "$closure" >"$work/matches" || test "$?" = 1
sort -u "$work/matches" >"$work/runners"
if [[ ! -s $work/runners ]]; then
  echo "Missing independent source test builds" >&2
  exit 1
fi
cat "$work/programs" "$work/runners" >"$work/roots"
bash "$walker" "$work/roots" >"$work/inputs"
forbidden='elixir|erlang|exnative-(compiled-frontend|frontend|(parser(-alias)?|project-(source|role))-oracle|parser-alias-join-frames|expander-recordings|evaluator-recordings|erlang-reference-project)'
grep -E "/[a-z0-9]{32}-($forbidden)(-|[.])" "$work/inputs" >"$work/rejected" || test "$?" = 1
if [[ -s $work/rejected ]]; then
  echo 'A generated program depends on the VM or reference data' >&2
  cat "$work/rejected" >&2
  exit 1
fi
echo "$(wc -l <"$work/programs") generated programs have independent build inputs. Verified both stock map controls."
echo "$(wc -l <"$work/runners") independent source test builds have independent inputs."
