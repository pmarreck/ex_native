#!/usr/bin/env bash
# Native differential check of translated Erlang. The oracle functions in
# native-manifest.txt run in one native program, built by Nix from the
# project native-source.sh assembles, and in the same program on BEAM; both
# must print the same bytes. A manifest entry that stops compiling natively
# fails the application build, so native coverage cannot shrink silently.
set -uo pipefail
# shellcheck source=tests/cli-helpers.sh
source "$1" || exit
project=$2
application=$3
manifest=$4
actors=$5
setup erlang-native
entries=$(grep -cv '^\(#.*\)\?$' "$manifest")
(( entries >= 155 )) || die "expected at least 155 native oracle entries, found $entries"
# The two manifests must partition every returning call in the pinned
# survey. Sorting without deduplication catches overlap between targets.
grep -vE '^(#|$)' "$manifest" >"$work/covered" || exit
cat "$actors" >>"$work/covered" || exit
LC_ALL=C sort "$work/covered" >"$work/actual" || exit
LC_ALL=C sort "$project/entries.txt" >"$work/expected" || exit
diff -u "$work/expected" "$work/actual" || die 'Erlang survey coverage differs'
cp -r --no-preserve=mode,ownership "$project" "$work/project" || exit
run 0 env -i PATH=/unavailable "$application"
cp "$stdout" "$work/native.out" || exit
pushd "$work/project" >/dev/null || exit
# Compiling separately keeps Mix's progress lines out of the program output.
run 0 mix compile
run 0 mix run --no-start --no-compile -e 'NativeOracle.main()'
popd >/dev/null || exit
[[ -s "$stdout" ]] || die 'the BEAM oracle printed nothing'
cmp -s "$stdout" "$work/native.out" ||
    { diff "$stdout" "$work/native.out" | head -40 >&2; die 'native Erlang oracle output differs from BEAM'; }
echo "Native Erlang oracle: $entries functions, $(wc -l < "$work/native.out") lines identical to BEAM"
