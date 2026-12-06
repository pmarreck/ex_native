#!/usr/bin/env bash
set -uo pipefail
aggregate=$1
measure=$2
work=$PWD/project-artifacts-fixture
parts=()
mkdir "$work" || exit
for name in alpha beta; do
    part="$work/test-hash-exnative-project-loading-$name"
    parts+=("$part")
    for program in {1..10}; do
        directory=$part/programs/$program
        mkdir -p "$directory" || exit
        printf '{"entry":"%s.%s","original":{},"original_macro_expansions":{},"unmeasured_macro_functions":[]}\n' \
            "$name" "$program" > "$directory/reachability.json" || exit
        printf '%s.%s\n' "$name" "$program" >> "$work/expected-entries" || exit
    done
    printf 'compared output from %s\n' "$name" > "$part/1.native.out" || exit
done

bash "$aggregate" "$work/out" "$measure" "${parts[@]}" || exit
cmp "${parts[0]}/1.native.out" "$work/out/native-output/alpha/1.native.out" || exit
cmp "${parts[1]}/1.native.out" "$work/out/native-output/beta/1.native.out" || exit
jq -e '.programs == 20' "$work/out/original-code/summary.json" > /dev/null || exit
jq -r '.entry' "$work/out/original-code/programs.jsonl" | LC_ALL=C sort > "$work/observed-entries" || exit
LC_ALL=C sort "$work/expected-entries" | cmp - "$work/observed-entries" || exit

# A measure that has reached zero fails the summary when it rises; injected
# definitions, which have not reached zero, do not.
for source in library:Enum adapted:Kernel injected:Kernel; do
    control=$work/control-${source%%:*}
    mkdir -p "$control/program" || exit
    printf '{"entry":"Control.main","original":{"%s":["Control.f/1"]},"original_macro_expansions":{},"unmeasured_macro_functions":[]}\n' \
        "$source" > "$control/program/reachability.json" || exit
    bash "$measure" "$control/out" "$control/program" > "$control/stdout" 2> "$control/stderr"
    status=$?
    if [[ $source == injected:* ]]; then
        [[ $status == 0 ]] || { cat "$control/stderr" >&2; printf 'the measure rejected %s\n' "$source" >&2; exit 1; }
    else
        [[ $status != 0 ]] || { printf 'the measure accepted %s\n' "$source" >&2; exit 1; }
        grep -Fqx 'original library functions or adapted adapters rose above zero' "$control/stderr" &&
            grep -Fq "  $source: 1 in 1 programs" "$control/stderr" ||
            { cat "$control/stderr" >&2; exit 1; }
    fi
done
printf 'Project outputs with the same basename and all reachability reports were retained\n'
