#!/usr/bin/env bash
set -uo pipefail

# shellcheck source=tests/cli-helpers.sh
source "$1" || exit
sources=$(realpath -e "$2") && specialization=$(realpath -e "$3") && paths=$(realpath -e "$4") || exit
setup pruning

artifact() {
    jq -er --arg key "$1" --arg kind "$2" '.[$key][$kind]' "$paths"
}

compare_expansion() {
    local original=$1 expanded=$2 kind
    local original_evidence expanded_evidence
    original_evidence=$(artifact "$original" evidence) || exit
    expanded_evidence=$(artifact "$expanded" evidence) || exit
    for kind in main.rs Cargo.toml Cargo.lock; do
        cmp -s "$original_evidence/$kind" "$expanded_evidence/$kind" ||
            die "unreachable source changed $kind of $expanded"
    done
    original_binary=$(artifact "$original" executable) || exit
    expanded_binary=$(artifact "$expanded" executable) || exit
    cmp -s "$original_binary" "$expanded_binary" || die "unreachable source changed $expanded executable"
    report=$expanded_evidence/reachability.json
    jq -e --slurpfile base "$original_evidence/reachability.json" '
        [.functions, .adapters, .capabilities, .dependencies] ==
        ($base[0] | [.functions, .adapters, .capabilities, .dependencies])
    ' "$report" >/dev/null || die "unreachable source changed $expanded graph"
}

compare_expansion original expanded
source_file=$sources/collectable.ex
args=(before skip after)
run 0 elixir -r "$source_file" -e 'NativeCustomCollection.filtering()' -- "${args[@]}"
[[ $(tail -n 1 "$stdout") == 'before|after' ]] || die 'collector oracle has wrong ending'
cp "$stdout" oracle.out || exit
run 0 "$expanded_binary" "${args[@]}"
cmp -s "$stdout" oracle.out || die 'expanded collector differs from Elixir'
jq -e '
    .dependencies == [] and
    (.functions | keys | any(startswith("Enumerable.NativeGuardedSource.__exnative_enumerable_source_"))) and
    (.functions | has("NativeCustomCollection.filtering_callback/0")) and
    (["NativeUnreachedEnumerable.main/0", "NativeUnreachedEnumerable.loop/1",
      "Enumerable.NativeUnreachedEnumerable.reduce/3"] - .excluded_functions == [])
' "$report" >/dev/null || die 'wrong pruning graph for collector'
run 0 exn explain-reachability "$source_file" --native --entry NativeUnreachedEnumerable.main/0
jq -e '
    (.functions | keys | any(startswith("Enumerable.NativeUnreachedEnumerable.__exnative_enumerable_source_"))) and
    (.dependencies | sort) == ["ibig", "pcre2", "unicode-segmentation"]
' "$stdout" >/dev/null || die 'reached collector dependencies are missing'

evidence=$(artifact specialization evidence) || exit
report=$evidence/reachability.json
entry='NativePrunedLayouts.main/0'
extend='NativePrunedLayouts.extend/2'
jq -e --arg entry "$entry" --arg extend "$extend" '
    (.functions | has($entry) and (has($extend) | not) and length == 2) and
    (.excluded_functions | index($extend) == null) and
    ([.functions | to_entries[] | select(.key | startswith("NativePrunedLayouts.extend$native")) | .value] == [[$entry, $extend]])
' "$report" >/dev/null || die 'wrong specialization graph'
[[ $(grep -Ec '^fn exn_[0-9]+\(' "$evidence/main.rs") == 2 ]] || die 'expected exactly two generated specializations'
jq -e --arg entry "$entry" --rawfile rust "$evidence/main.rs" '
    any(.[]; .node == $entry and
        (.generated_line as $line | ($rust | split("\n") | .[$line - 1] | test("^fn exn_[0-9]+\\("))))
' "$evidence/source-map.json" >/dev/null || die 'missing source position of specialized entry'
specialized=$(artifact specialization executable) || exit
compare_layout() {
    local expected_output=$1
    shift
    run 0 elixir -r "$specialization" -e 'NativePrunedLayouts.main()' -- "$@"
    expect_bytes "$stdout" "$expected_output"
    run 0 "$specialized" "$@"
    expect_bytes "$stdout" "$expected_output"
}
compare_layout $'0\n0\n'
compare_layout $'3\n3\n' ab c ''
compare_layout $'2\n1\n' é

compare_expansion actor-original actor-expanded
source_file=$sources/actors.ex
run 0 elixir -r "$source_file" -e 'NativePrunedActor.main()'
expect_bytes "$stdout" $'reached worker\n'
run 0 "$expanded_binary"
expect_bytes "$stdout" $'reached worker\n'
jq -e '.dependencies == ["tokio"] and (.excluded_functions | index("NativeUnreachedActor.main/0") != null)' \
    "$report" >/dev/null || die 'unreachable actors were retained'
run 0 exn explain-reachability "$source_file" --actor --entry NativeUnreachedActor.main/0
jq -e '(.dependencies | sort) == ["ibig", "pcre2", "tokio", "unicode-segmentation"]' \
    "$stdout" >/dev/null || die 'missing dependencies of reached actor source'

printf 'Expanded native and actor reachability and pruning checks passed\n'
