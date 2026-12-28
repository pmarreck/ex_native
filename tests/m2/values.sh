#!/usr/bin/env bash
set -uo pipefail

# shellcheck source=tests/cli-helpers.sh
source "$1" || exit
fixtures=$2
paths=$3
setup values

artifact() {
    jq -er --arg name "$1" --arg field "$2" '.[$name][$field]' "$paths"
}

differential() {
    local app=$1 fixture=$2 entry=$3 output_text=$4 executable
    shift 4
    executable=$(artifact "$app" executable) || exit
    run 0 elixir -r "$fixtures/$fixture.ex" -e "$entry()" -- "$@"
    expect_bytes "$stdout" "$output_text"
    run 0 "$executable" "$@"
    expect_bytes "$stdout" "$output_text"
}

check_map() {
    local key=$1 value=$2 present_nil=$3 size=$4 selected=$5 bit_key=$6 middle
    printf -v middle '%s\nvalue\ndefault\n%s\n%s\ntrue\ntrue\n42\nfalse\n%s\n' "$key" "$value" "$present_nil" "$size"
    local output_text=$'4\ninteger\nfloat\npositive_zero\nnegative_zero\nfalse\ndifferent\n'
    output_text+="$middle"$'empty\nfalse\nduplicate\nduplicate\n2\n'
    output_text+="$selected"$'\nfalse\nno match\n'"$selected"$'\ntrue\n'
    output_text+=$'map evaluated\npresent\npresent nil\ntrue\ntrue\nready\nmap evaluated\ntrue\n'
    output_text+=$'map evaluated\ninteger key\natom value\ntrue\nfloat key\nbinary value\nmap evaluated\nmatched updated map\n2\n3\n'
    output_text+=$'true\n'"$bit_key"$'\nmissing\nguard_matched\nguard_missed\n'
    output_text+=$'map evaluated\nelixir key\ntrue\nerlang key\nmap evaluated\ntrue\n'
    output_text+=$'true\nbits\nreplaced\ntruncated\n'
    output_text+=$'map evaluated\nupdate key\nupdate value\ntrue\nfalse\ntrue\ntrue\naccess default\ntrue\n'
    output_text+=$'map evaluated\nlookup key\nlookup default\ntrue\n2\nvisited\ntrue\nwest\nabsent\nsouth\nabsent\n'
    differential maps maps TypedMaps.main "$output_text" "$key"
}
check_map 'fresh key' '' true 2 'nested integer' bits
check_map fixed present false 1 'nested float' byte

check_update() {
    local app=$1 entry=$2 missing=$3 executable status=0 output_text
    shift 3
    output_text=$'map evaluated\nupdate key\nupdate value\n'
    executable=$(artifact "$app" executable) || exit
    if [[ -n $missing ]]; then status=1; else output_text+=$'changed\n'; fi
    run "$status" elixir -r "$fixtures/maps.ex" -e "TypedMaps.$entry()" -- "$@"
    expect_bytes "$stdout" "$output_text"
    if ((status)); then
        grep '^\*\* ' "$stderr" >banner || die 'missing oracle KeyError'
        expect_bytes banner "** (KeyError) key $missing not found"$'\n'
    fi
    run "$status" "$executable" "$@"
    expect_bytes "$stdout" "$output_text"
    if ((status)); then
        grep '^\*\* ' "$stderr" >banner || die 'missing native KeyError'
        expect_bytes banner "** (KeyError) key $missing not found"$'\n'
    fi
}
check_update map-update missing '' present
check_update map-update missing 1.0
check_update empty-map-update empty_update '{:vis, 1, 2}'

differential list-ops list-ops NativeListOps.main $'32\n0\n9223372036854775809\n-9223372036854775813\n10\n0\n-7 -7 0 3 3 5 5 9 9 12\n\n-9223372036854775813 3 7 9223372036854775812\n5 3 9 -7 0 12\n\n9223372036854775812 3\n5 3 9 3 -7 0 9 12 5 -7\n\n,apple,apple,banana,fig,fig,pear\npear,apple,fig,banana,\nBanana,apple,apple,fig,fig,pear,zebra\npear,apple,fig,zebra,Banana\n552385\n' 
differential map-aliasing map-aliasing NativeMapAliasing.main $'1 100 2 2\n5 10 15 1055\n5 7 15 7028\n1 11 1 11\n8 8 99 8\n2 2 4\n7 8 1\n20\n1 2\n'
differential map-sizes map-sizes NativeMapSizes.main $'0 0 true 0 0 true 0\n1 1 true 10 1 false 11\n2 2 true 30 2 false 32\n3 3 true 60 3 false 63\n4 4 true 100 4 false 104\n5 5 true 150 5 false 155\n15 15 true 1200 15 false 1215\n16 16 true 1360 16 false 1376\n17 17 true 1530 17 false 1547\n18 18 true 1710 18 false 1728\n33 33 true 5610 33 false 5643\n64 64 true 20800 64 false 20864\n6840\n'
# Equal maps iterate the same at every size, so iterating one gives the same bytes
# on every run, even for maps that no code updates. The control prints
# its arguments, so the same comparison must see runs with different arguments differ.
check_determinism() {
    local small large control run_index
    small=$(artifact map-determinism-small executable) || exit
    large=$(artifact map-determinism-large executable) || exit
    control=$(artifact map-determinism-control executable) || exit
    run 0 "$small"
    cp "$stdout" determinism-first.out
    [[ -s determinism-first.out ]] || die 'small map determinism program printed nothing'
    for run_index in 1 2 3 4 5; do
        run 0 "$small"
        cmp -s determinism-first.out "$stdout" || { diff -u determinism-first.out "$stdout" >&2; die 'small map iteration differs between runs'; }
    done
    run 0 "$large"
    cp "$stdout" determinism-large.out
    [[ $(head -n 1 determinism-large.out) == true ]] || die 'equal large maps iterate differently'
    for run_index in 1 2 3 4 5; do
        run 0 "$large"
        cmp -s determinism-large.out "$stdout" || die 'large map iteration differs between runs'
    done
    run 0 "$control" one two
    cp "$stdout" determinism-control-a.out
    run 0 "$control" one two
    cmp -s determinism-control-a.out "$stdout" || die 'control differs for equal arguments'
    run 0 "$control" two one
    ! cmp -s determinism-control-a.out "$stdout" || die 'control failed: different arguments printed identical bytes'
}
check_determinism

# Compare output and require the same missing key and all map entries.
check_deep() {
    local app=$1 entry=$2 status=$3 executable
    executable=$(artifact "$app" executable) || exit
    run "$status" elixir -r "$fixtures/deep-maps.ex" -e "NativeDeepMaps.$entry()"
    cp "$stdout" deep-beam.out
    banner() { awk '/^\*\* \(KeyError\)/ { show = 1 } show { print } show && /%\{/ { exit }' "$1"; }
    if ((status)); then banner "$stderr" >deep-beam.banner; fi
    run "$status" "$executable"
    cmp -s deep-beam.out "$stdout" || { diff -u deep-beam.out "$stdout" >&2; die "deep map output differs for $entry"; }
    if ((status)); then
        banner "$stderr" >deep-native.banner
        # A KeyError prints the map in the order in which it iterates. For these
        # keys that is the same as in Elixir, also in nested maps.
        local prefix="** (KeyError) key $4 not found in:"$'\n\n    '
        expect_bytes deep-beam.banner "$prefix$5"$'\n'
        expect_bytes deep-native.banner "$prefix$5"$'\n'
    fi
}
check_deep deep-maps main 0
check_deep deep-maps-inner missing_inner 1 :middle \
    '%{left: %{m: 2, n: 1}, right: %{m: 4, n: 3}}'
check_deep deep-maps-update missing_update 1 :top '%{m: 2, n: 1}'
check_deep deep-maps-fetch missing_fetch 1 :two '%{one: 1}'

collection_prefix=$'0\n1\npayload\n42\nnone\nmissing\nevaluate default\nfirst\n\n'
collection_suffix=$'append left\nappend right\nnorth south west east\ntrue\ntrue\ntrue\ntrue\n'
differential collections collections TypedCollections.main \
    "$collection_prefix"$'one\n3\n0\n2\n'"$collection_suffix"$'one two last\n' one two
differential collections collections TypedCollections.main \
    "$collection_prefix"$'no arguments\n3\n0\n0\n'"$collection_suffix"$'empty last\n'

printf -v first '%s\n' true true true true true true true true true list index
printf -v second '%s\n' true true true true true true true true true true true true true \
    element count true true 'negative count'
sequence=$first$second
differential sequence sequence NativeListSequence.main "$sequence"$'north\nempty enumeration\n'
for argument in 1267650600228229401496703205376 -1267650600228229401496703205376; do
    differential sequence sequence NativeListSequence.main "$sequence"$'outside list\nempty enumeration\n' "$argument"
done

contracts=$fixtures/contracts.ex
differential contracts contracts ContractValues.main $'contract\n1\n0\n'
differential module-contracts contracts ContractValues.module_main $'[String, :not_loaded, {:otp, :lists}]\n'
while IFS='|' read -r entry code line spec_line detail; do
    run 1 exn check "$contracts" --native --entry "ContractValues.$entry/0" --diagnostics json
    tail -n 1 "$stderr" | jq -e --arg code "$code" --argjson line "$line" \
        --argjson related "$spec_line" --arg detail "$detail" --arg source "$contracts" \
        --arg entry "ContractValues.$entry/0" '
        .code == $code and .span.line == $line and .span.file == $source and .path[0] == $entry and
        (.message | contains($detail)) and (if $related == null then true else .related[0].span.line == $related end)
    ' >/dev/null || { cat "$stderr" >&2; die "wrong contract diagnostic for $entry"; }
done <<'CASES'
bad_argument|EXN-TYPE-CONTRACT|12|18|argument 1
bad_result|EXN-TYPE-CONTRACT|22|21|return value
bad_nested|EXN-TYPE-CONTRACT|24|9|[number() | atom()]
unsupported|EXN-TYPESPEC|15|null|reference()
overload_entry|EXN-TYPESPEC|26|null|overloaded @spec
bad_map|EXN-TYPE-CONTRACT|38|32|%{optional(binary()) => [integer()]}
unresolved|EXN-TYPE-UNRESOLVED|43|null|read/1
bad_module|EXN-TYPE-CONTRACT|132|125|argument 1
bad_module_result|EXN-TYPE-CONTRACT|135|134|return value
CASES

signed_prefix=$'0\n1\n-9223372036854775809\n'
differential sign-contracts contracts ContractValues.signed_main "$signed_prefix"$'0\n'
differential sign-contracts contracts ContractValues.signed_main "$signed_prefix"$'17\n' 17
differential sign-contracts contracts ContractValues.signed_main "$signed_prefix"$'negative argument\n' -1
while IFS='|' read -r entry detail; do
    run 1 exn check "$contracts" --native --entry "ContractValues.$entry/0" --diagnostics json
    tail -n 1 "$stderr" | jq -e --arg entry "ContractValues.$entry/0" --arg detail "$detail" '
        .code == "EXN-TYPE-CONTRACT" and (.message | contains($detail)) and .path[0] == $entry and
        .related[0].message == "declared @spec" and
        (if $entry == "ContractValues.cached_sign_violation/0"
         then .span.line == 71 and (.message | contains("argument 1")) else true end)
    ' >/dev/null || { cat "$stderr" >&2; die "wrong sign diagnostic for $entry"; }
done <<'CASES'
cached_sign_violation|pos_integer()
nested_sign_violation|{[non_neg_integer()]}
invalid_sign_result|non_neg_integer()
branch_sign_violation|non_neg_integer()
assignment_sign_violation|non_neg_integer()
case_sign_violation|non_neg_integer()
cleanup_sign_violation|non_neg_integer()
rescued_sign_violation|non_neg_integer()
comprehension_sign_violation|[non_neg_integer()]
unary_sign_violation|non_neg_integer()
unary_zero_violation|pos_integer()
CASES
differential unchecked-sign contracts ContractValues.unchecked_sign $'-1\n-2\n1\n' -1
differential unchecked-sign contracts ContractValues.unchecked_sign \
    $'4611686018427387909\n9223372036854775818\n1\n' 4611686018427387909

endless=$fixtures/no-return.ex
differential no-return no-return NoReturnContracts.main \
    $'caught raised\ncaught called\ncaught done\ncaught pong\ncaught text\n\ncaught no number\ncaught repeated\ncaught repeated\n'
while IFS='|' read -r entry line detail; do
    for target in native actor; do
        run 1 exn check "$endless" "--$target" --entry "NoReturnContracts.$entry/0" --diagnostics json
        tail -n 1 "$stderr" | jq -e --argjson line "$line" --arg detail "$detail" '
            .code == "EXN-TYPE-CONTRACT" and .span.line == $line and (.message | contains($detail)) and
            .related[0].message == "declared @spec"
        ' >/dev/null || { cat "$stderr" >&2; die "wrong no_return() diagnostic for $entry on $target"; }
    done
done <<'CASES'
returns|61|expected no_return() for the return value of NoReturnContracts.returned/0
sometimes|66|expected no_return() for the return value of NoReturnContracts.sometimes/1
argument|70|expected no_return() for the argument 1 of NoReturnContracts.impossible/1
other_member|78|expected atom() | no_return() for the return value of NoReturnContracts.union/1
repeated_returns|84|expected no_return() | no_return() for the return value of NoReturnContracts.repeated_return/1
CASES

prefix=$'true\nfalse\ntrue\ntrue\ntrue\ntrue\nfalse\n'
middle=$'false\ntrue\nfalse\ntrue\nfalse\ntrue\nfalse\ntrue\nleft\nright\nfalse\n'
differential equality equality StructuralEquality.main "$prefix"$'true\n'"$middle"$'yes\ntrue\n' hit
differential equality equality StructuralEquality.main "$prefix"$'false\n'"$middle"$'no\nfalse\n'
differential equality-pairs equality StructuralEquality.every_pair "$(cat <<'PAIRS'
false
false
false
false
false
false
false
true
false
false
true
true
true
true
true
true
true
false
false
true
=.....................
=.....................
..=...................
......................
......................
......................
...=..................
...=..................
......................
......................
.....=................
.....=................
......................
......................
.........=............
.........=............
..........=...........
..........=...........
......................
......................
.............=........
.............=........
...............=......
......................
................=.....
......................
...................=..
...................=..
....................=.
......................
.....................=
.....................=
PAIRS
)"$'\n'
# Types without equal values need no comparison function. The one that only
# returns false is for the tuples that the program itself compares.
run 0 exn emit-rust "$fixtures/equality.ex" --native --entry StructuralEquality.every_pair/0 --out-dir pairs
expect_bytes <(grep -cE '^ *fn equal_[a-z0-9_]+\(.*\{ false \}$' pairs/src/main.rs) $'1\n'
differential structs structs NativeStructs.main $'0\ndefault\nElixir.NativeRecord\n7\ntrue\nfalse\nfalse\ntrue\ntrue\nfalse\nfalse\n9\n10\nfirst\nsecond\n11\n'
while IFS='|' read -r entry code detail; do
    run 1 exn check "$fixtures/structs.ex" --native --entry "NativeStructs.$entry/0" --diagnostics json
    tail -n 1 "$stderr" | jq -e --arg code "$code" --arg detail "$detail" --arg source "$fixtures/structs.ex" '
        .code == $code and (.message | contains($detail)) and .span.file == $source
    ' >/dev/null || { cat "$stderr" >&2; die "wrong struct diagnostic for $entry"; }
done <<'CASES'
missing|EXN-FIELD|.missing
updated|EXN-UNSUPPORTED|struct update
CASES

check_graph() {
    local key=$1 capabilities=$2 evidence
    evidence=$(artifact "$key" evidence) || exit
    jq -e '([.packages[].name] == ["exnative-application"]) and (.packages[0].dependencies == [])' \
        "$evidence/cargo-metadata.json" >/dev/null || die "wrong Cargo graph for $key"
    jq -e --argjson expected_capabilities "$capabilities" '
        .dependencies == [] and ($expected_capabilities - (.capabilities | keys) == [])
    ' "$evidence/reachability.json" >/dev/null || die "missing reachability capabilities for $key"
}
check_graph maps '["typed-map"]'
check_graph collections '["typed-list", "typed-tuple"]'
check_graph contracts '["typed-tuple", "stdout"]'
check_graph equality '["comparison", "typed-list", "typed-map", "typed-tuple"]'
check_graph structs '["typed-struct"]'
find "$fixtures" -maxdepth 1 -name '*.ex' -printf '%f\n' | LC_ALL=C sort >known || exit
expect_bytes known $'collections.ex\ncontracts.ex\ndeep-maps.ex\nequality.ex\nlist-ops.ex\nmap-aliasing.ex\nmap-determinism.ex\nmap-sizes.ex\nmaps.ex\nno-return.ex\nsequence.ex\nstructs.ex\n'

printf 'Typed value and native contract checks passed\n'
