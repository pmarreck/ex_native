#!/usr/bin/env bash
set -uo pipefail

# shellcheck source=tests/cli-helpers.sh
source "$1" || exit
fixtures=$(realpath -e "$2") && paths=$(realpath -e "$3") && control=$(realpath -e "$4") || exit
setup tail

artifact() {
    jq -er --arg name "$1" --arg field "$2" '.[$name][$field]' "$paths"
}

bounded() {
    (
        ulimit -c 0 || exit
        ulimit -Ss 256 || exit
        ulimit -Sv 32768 || exit
        exec env -i "${test_env[@]}" timeout "${test_backstop:-10m}" "$@"
    )
}

assert_bounded() {
    local expected_output=$1
    shift
    bounded "$@" >"$stdout" 2>"$stderr" || { cat "$stderr" >&2; die "bounded execution failed for $*"; }
    expect_bytes "$stdout" "$expected_output"
}

check_profiles() {
    local name=$1 argument=$2 expected_output=$3 key executable evidence optimization assertions
    for key in "$name" "$name-debug"; do
        optimization=s
        assertions=false
        if [[ $key == *-debug ]]; then optimization=0; assertions=true; fi
        executable=$(artifact "$key" executable) && evidence=$(artifact "$key" evidence) || exit
        assert_bounded "$expected_output" "$executable" "$argument"
        jq -es --arg level "$optimization" --argjson assertions "$assertions" '
            first(.[] | select(.reason == "compiler-artifact" and .target.name == "exnative-application"))
            | .profile.opt_level == $level and .profile.debug_assertions == $assertions
        ' "$evidence/cargo-build.jsonl" >/dev/null || die "wrong build profile for $key"
    done
}

assert_graph() {
    local evidence
    evidence=$(artifact "$1" evidence) || exit
    jq -e "$2" "$evidence/reachability.json" >/dev/null || die "unexpected tail graph for $1"
}

oracle() {
    local entry=$1 expected_output=$2
    shift 2
    run 0 elixir -r "$fixtures/cycles.ex" -e "$entry()" -- "$@"
    expect_bytes "$stdout" "$expected_output"
}

assert_bounded $'20100\n' "$control" 200
run 0 "$control" 10000
expect_bytes "$stdout" $'50005000\n'
status=0
{ bounded "$control" 10000 >"$stdout" 2>"$stderr"; } 2>control-shell.err || status=$?
[[ $status == 134 || $status == 139 ]] || die "wrong stack exhaustion status $status"
expect_bytes "$stdout" ''
if [[ $status == 134 ]]; then
    grep -Fq 'stack overflow' "$stderr" || die 'missing stack overflow diagnostic'
fi

for count in 0 1 101 10000000; do
    if ((count % 2 == 0)); then even=true odd=false; else even=false odd=true; fi
    printf -v output_text '%s\n%s\n%s\n%d\n' "$count" "$even" "$odd" "$(( ${#count} + count % 2 ))"
    oracle NativeTailCycles.main "$output_text" "$count"
    check_profiles tail-cycles "$count" "$output_text"
done

ordinary=$'5\n2\n3\n0\n12\n'
inferred=$'if\ncond\nwith\nbinary payload\natom_payload\n'
indirect=$'finished\n'
oracle NativeTailCycles.nontail_entry "$ordinary"
oracle NativeTailCycles.inferred_conditionals "$inferred"
oracle NativeTailCycles.indirect "$indirect"
executable=$(artifact ordinary-recursion executable) || exit
assert_bounded "$ordinary" "$executable"
assert_graph ordinary-recursion '.capabilities |
    has("non-tail-recursion") and has("tail-loop") and has("function-specialization") and
    (has("tail-dispatcher") | not) and (has("tail-become") | not)'
evidence=$(artifact ordinary-recursion evidence) || exit
grep -Fq "continue 'exn_self" "$evidence/main.rs" || die 'missing ordinary tail loop'
if grep -Fq exn_dispatch_ "$evidence/main.rs"; then die 'unexpected ordinary tail dispatcher'; fi
assert_graph tail-cycles '
    (.capabilities | has("tail-loop") and has("tail-become") and has("tail-dispatcher") and has("tail-return-inferred")) and
    (.functions | has("NativeTailParity.even/1") and has("NativeTailParityPeer.odd/1")) and .dependencies == ["ibig"]'
evidence=$(artifact tail-cycles evidence) || exit
[[ $(grep -Fo 'become exn_' "$evidence/main.rs" | wc -l) == 2 ]] || die 'expected two become transfers'
[[ $(grep -Fo "continue 'exn_dispatch" "$evidence/main.rs" | wc -l) == 2 ]] || die 'expected two dispatcher transfers'
grep -Fq "continue 'exn_self" "$evidence/main.rs" || die 'missing generated tail loop'
executable=$(artifact tail-inferred executable) || exit
assert_bounded "$inferred" "$executable"
assert_graph tail-inferred '.capabilities | has("tail-loop") and has("tail-return-inferred") and has("function-specialization")'
executable=$(artifact tail-capture executable) && evidence=$(artifact tail-capture evidence) || exit
assert_bounded "$indirect" "$executable"
assert_graph tail-capture '.capabilities | has("function-capture") and has("tail-loop")'
grep -Fq "continue 'exn_self" "$evidence/main.rs" || die 'missing captured tail loop'

oracle NativeTailCycles.indirect_choice $'left payload\n' 'left payload'
check_profiles tail-choice 'left payload' $'left payload\n'
oracle NativeTailCycles.indirect_choice $'right choice\n' right
check_profiles tail-choice right $'right choice\n'
assert_graph tail-choice '.capabilities | has("closure-dispatch") and has("tail-dispatcher") and has("tail-return-inferred")'

oracle NativeTailCycles.replace_state $'0\n' 0
check_profiles tail-replace 0 $'0\n'
oracle NativeTailCycles.replace_state $'1\n' 2000000
check_profiles tail-replace 2000000 $'1\n'
assert_graph tail-replace '.capabilities | has("tail-loop") and has("bit-construction")'

oracle NativeTailCycles.changing_layout $'atom state\n' 10000000
check_profiles tail-layouts 10000000 $'atom state\n'
oracle NativeTailCycles.changing_layout $'tuple state\n' 10000001
check_profiles tail-layouts 10000001 $'tuple state\n'
assert_graph tail-layouts '.capabilities | has("function-specialization") and has("tail-dispatcher") and has("tail-return-inferred")'

check_tail_result() {
    oracle NativeTailResults.main "$2" "$1"
    expect_bytes "$stderr" ''
    check_profiles tail-results "$1" "$2"
}
check_tail_result 0 $'stop\n0\n'
check_tail_result 1 $'0\n1\n'
check_tail_result 2 $'1\n2\n'
check_tail_result 1000000 $'2\n2\n'
assert_graph tail-results '.capabilities | has("tail-dispatcher") and has("tail-dispatcher-result-union") and has("non-tail-recursion")'

for mode in native actor; do
    workers=(1)
    if [[ $mode == actor ]]; then workers+=(4); fi
    for key in "cons-$mode" "cons-$mode-debug"; do
        executable=$(artifact "$key" executable) || exit
        for count in "${workers[@]}"; do
            timeout "${test_backstop:-10m}" env -i EXN_WORKER_THREADS="$count" "$executable" >"$stdout" 2>"$stderr" ||
                { cat "$stderr" >&2; die "failed $key with $count workers"; }
            diff -u "$fixtures/cons.expected" "$stdout" || die "list construction differs in $key"
            expect_bytes "$stderr" ''
        done
    done
done

printf 'Debug and release tail transfers passed with bounded native stack and address space\n'
