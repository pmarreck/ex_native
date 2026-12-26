#!/usr/bin/env bash
set -uo pipefail

# shellcheck source=tests/cli-helpers.sh
source "$1" || exit
sources=$2
paths=$3
setup case

artifact() {
    jq -er --arg name "$1" --arg field "$2" '.[$name][$field]' "$paths"
}

pair() {
    local status=$1 application=$2 source_name=$3 entry=$4 executable
    shift 4
    run "$status" elixir -r "$sources/$source_name.ex" -e "$entry()" -- "$@"
    cp "$stdout" beam.out && cp "$stderr" beam.err || exit
    executable=$(artifact "$application" executable) || exit
    run "$status" "$executable" "$@"
    cmp -s "$stdout" beam.out || { diff -u beam.out "$stdout" >&2; die "stdout differs for $application ($*)"; }
}

check() {
    local application=$1 fixture=$2 entry=$3 output_text=$4
    shift 4
    pair 0 "$application" "$fixture" "$entry" "$@"
    expect_bytes "$stdout" "$output_text"
}

check_clean() {
    check "$@"
    expect_bytes beam.err ''
    expect_bytes "$stderr" ''
}

check_failure() {
    check_failure_messages "$1" "$2" "$3" "$4" "$5" "$5" "${@:6}"
}

check_failure_messages() {
    local application=$1 fixture=$2 entry=$3 output_text=$4 reference=$5 error=$6 actual frames prefix
    shift 6
    pair 1 "$application" "$fixture" "$entry" "$@"
    expect_bytes "$stdout" "$output_text"
    actual=$(cat beam.err; printf '.') || exit
    [[ ${actual%.} == *"$reference"* ]] || { cat beam.err >&2; die "wrong reference error for $entry"; }
    if [[ $error == '** (CaseClauseError)'* || $error == '** (TryClauseError)'* ||
        $error == '** (MatchError)'* || $error == '** (WithClauseError)'* ||
        $error == '** (KeyError)'* || $error == '** (BadMapError)'* ]]; then
        prefix="    $sources/$fixture.ex:"
        frames=$(awk -v prefix="$prefix" 'index($0, prefix) == 1 {print}' beam.err) || exit
        [[ -n $frames ]] || die "missing reference source frames for $entry"
        if [[ $entry == NativeCleanup.main && $error == *$'    :cleanup_failed\n\n' ]]; then
            local try_line assignment_line
            try_line=$(awk '/^      try do$/ {print NR; exit}' "$sources/$fixture.ex") || exit
            assignment_line=$(awk '/^        :clean = / {print NR; exit}' "$sources/$fixture.ex") || exit
            [[ -n $try_line && -n $assignment_line &&
                $frames == "$prefix$try_line: $entry/0" ]] || die 'unexpected reference cleanup frame'
            frames="$prefix$assignment_line: $entry/0"
        fi
        error+="$frames"$'\n'
    fi
    expect_bytes "$stderr" "$error"
}

check_graph() {
    local evidence
    evidence=$(artifact "$1" evidence) || exit
    jq -e "$2" "$evidence/reachability.json" >/dev/null || die "unexpected graph for $1"
}

no_dependencies() {
    local name=$1 capability=$2
    check_graph "$name" ".dependencies == [] and (.capabilities | has(\"$capability\"))"
}

suffix=$'zero\npositive\nguard fallthrough\nvalue\nrepeated variable\ntuple fallthrough\nnegative zero\npositive zero\n'
case_result() {
    local selected=$1
    shift
    check case case NativeCase.main $'subject\n'"$selected"$'\n'"$suffix" "$@"
}
case_result empty
case_result 'matched binary literal' literal
case_result 'matched pin' pin
case_result guarded guard
case_result fallback fallback

pair 1 missing case NativeCase.missing
expect_bytes "$stdout" $'before\n'
for file in beam.err "$stderr"; do
    grep -Fq '(CaseClauseError)' "$file" || die 'missing case clause error'
    grep -Fq :miss "$file" || die 'missing failed case value'
done
check segment case NativeCase.segment $'65\n'
check_failure compound-failure case NativeCase.compound_failure $'before\n' \
    $'** (CaseClauseError) no case clause matching:\n\n    {:received, ["text", <<0, 255>>, 4096], ~c"ab"}\n\n'
check_clean source-match-frames source-frames NativeMatchFrames.main $'case\naccepted\n' case match
check_clean source-match-frames source-frames NativeMatchFrames.main $'try\naccepted\n' try match
check_clean source-match-frames source-frames NativeMatchFrames.main $'assignment\naccepted\n' assignment match
check_clean source-match-frames source-frames NativeMatchFrames.main $'with\naccepted\n' with match
check_clean source-match-frames source-frames NativeMatchFrames.main $'with\nskipped\n' with 'two,values'
check_failure source-match-frames source-frames NativeMatchFrames.main '' \
    $'** (CaseClauseError) no case clause matching:\n\n    "café"\n\n' case café
check_failure source-match-frames source-frames NativeMatchFrames.main '' \
    $'** (TryClauseError) no try clause matching:\n\n    "café"\n\n' try café
for mode in assignment with; do
    check_failure source-match-frames source-frames NativeMatchFrames.main '' \
        $'** (MatchError) no match of right hand side value:\n\n    "café"\n\n' "$mode" café
done
check_clean tuple-guards tuple-guards NativeTupleArity.main $'two\nfallthrough\n2\n' pair
check_clean tuple-guards tuple-guards NativeTupleArity.main $'three\nlarger tuple\n3\n' triple
check_clean tuple-guards tuple-guards NativeTupleArity.main $'many\nfallthrough\n2\n' other
check_clean tuple-guards tuple-guards NativeTupleArity.main $'scalar\nfallthrough\nexpected tuple\n' scalar
check_clean tuple-guard-invalid tuple-guard-invalid NativeTupleInvalidGuard.main $'fallback\nno branch\n' two
check_clean tuple-guard-invalid tuple-guard-invalid NativeTupleInvalidGuard.main $'{"a", "b", "c"}\nfirst branch\n' three
check_clean tuple-guard-invalid tuple-guard-invalid NativeTupleInvalidGuard.main $'fallback\nsecond branch\n' map
check_clean bit-size-guard bit-size-guard NativeBitSizeGuard.main $'<<5::size(3)>>\n<<5::size(3)>>\nno branch\n' partial
check_clean bit-size-guard bit-size-guard NativeBitSizeGuard.main $'fallback\nfallback\nfirst branch\n' binary
check_clean bit-size-guard bit-size-guard NativeBitSizeGuard.main $'fallback\nfallback\nsecond branch\n' map
check_clean map-size-guard map-size NativeMapSize.main $'input\n{:empty, 0}\nempty map\n' empty
check_clean map-size-guard map-size NativeMapSize.main $'input\n{:positive, 1, 1}\natom or nonempty map\n' plain
check_clean map-size-guard map-size NativeMapSize.main $'input\n{:positive, 3, 3}\natom or nonempty map\n' struct
check_clean map-size-guard map-size NativeMapSize.main $'input\nnot a map\natom or nonempty map\n' bad
check_clean map-size-rescue map-size NativeMapSize.rescued $'input\n0\n' empty
check_clean map-size-rescue map-size NativeMapSize.rescued $'input\n1\n' plain
check_clean map-size-rescue map-size NativeMapSize.rescued $'input\n3\n' struct
check_clean map-size-rescue map-size NativeMapSize.rescued \
    $'input\n%BadMapError{term: :incorrect}\nexpected a map, got:\n\n    :incorrect\n\n' bad
check_clean length-guard length-guard NativeLengthGuard.main $'café:word\ncafé/word\ntuple or nonempty list\n' list café word
check_clean length-guard length-guard NativeLengthGuard.main $'café:last\ncafé/last\ntuple or nonempty list\n' linked café
check_clean length-guard length-guard NativeLengthGuard.main $'{:empty, 0}\nother\n'
check_clean length-guard length-guard NativeLengthGuard.main $'{:empty, 0}\nother\n' list
check_clean length-guard length-guard NativeLengthGuard.main $'length failed\nother\n' improper café
check_clean length-guard length-guard NativeLengthGuard.main $'length failed\ntuple or nonempty list\n' tuple café
check_clean map-key-guard map-key-guard NativeMapKeyGuard.main $'[known: "café"]\nother\nother\n' known café
check_clean map-key-guard map-key-guard NativeMapKeyGuard.main $'[known: "café"]\nfirst branch\nfirst branch\n' other café
check_clean map-key-guard map-key-guard NativeMapKeyGuard.main $'map key guard failed\nfirst branch\nother\n' bytes café
check_clean map-key-guard map-key-guard NativeMapKeyGuard.main $'map key guard failed\nother\nother\n' absent
check_clean bit-size-message bit-size-message NativeBitSizeMessage.main $'3\n' bits partial
check_clean bit-size-message bit-size-message NativeBitSizeMessage.main $'1\n' bytes partial
printf -v bit_size_error '%s\n' '"errors were found at the given arguments:\n\n  * 1st argument: not a bitstring\n"'
for operation in bits bytes; do
    check_clean bit-size-message bit-size-message NativeBitSizeMessage.main "$bit_size_error" "$operation" invalid
done
for app in case missing segment; do no_dependencies "$app" ordered-case; done

check_clean composite-key case NativeCase.composite_key $'absent\n2\n'
check_clean composite-key case NativeCase.composite_key $'absent\n3\n' key
check_clean composite-key case NativeCase.composite_key $'absent\nabsent\n' other
run 1 exn check "$sources/case.ex" --native --entry NativeCase.unsupported_key/0 --diagnostics json
tail -n 1 "$stderr" | jq -e --arg file "$sources/case.ex" '
    .code == "EXN-TYPE" and .span.file == $file and (.message | contains("map pattern keys"))
' >/dev/null || die 'wrong unsupported map key diagnostic'

suffix=$'true\nfalse\nguard accepted\nguard accepted\nguard fallthrough\n66\nshort\n7\nwrong_prefix\n'
clause_result() {
    local selected=$1
    shift
    check functions functions NativeFunctionClauses.main "$selected"$'\n'"$suffix" "$@"
}
clause_result default
clause_result 'first clause' literal
clause_result 'repeated argument' match
clause_result fallback fallback
pair 1 function-missing functions NativeFunctionClauses.missing
expect_bytes "$stdout" $'before\n'
grep -Fq '(FunctionClauseError)' beam.err || die 'wrong reference function error'
grep -Fq only/2 beam.err || die 'missing reference failed clause'
grep -Fq '(FunctionClauseError)' "$stderr" || die 'wrong native function error'
origin=$(grep -m 1 -nF 'defp only(' "$sources/functions.ex" | cut -d : -f 1) || die 'missing function clause origin'
caller=$(grep -nF '_ -> only(List.first(' "$sources/functions.ex" | cut -d : -f 1) || die 'missing function clause caller'
for error_output in beam.err "$stderr"; do
    for detail in 'The following arguments were given to NativeFunctionClauses.only/2:' \
        '"absent"' '"café"' "functions.ex:$origin: NativeFunctionClauses.only/2" \
        "functions.ex:$caller: NativeFunctionClauses.missing/0"; do
        grep -Fq "$detail" "$error_output" || die "missing $detail in $error_output"
    done
done
check_clean function-missing functions NativeFunctionClauses.missing $'before\ncafé\n' present
run 0 elixirc -o "$work/beam" "$sources/functions.ex"
function_app=$(artifact function-missing executable) || exit
clause_attempts() {
    local line_count=$1
    shift
    local section='/Attempted function clauses|^ +defp (only|composite|independent|conditional|queued|compound|many)\(|^ +\.\.\.$|^ +\([0-9]+ clause(s)? not shown\)$/ {sub(/^ +/, ""); print}'
    run 1 elixir -pa "$work/beam" -e 'NativeFunctionClauses.missing()' -- "$@"
    expect_bytes "$stdout" $'before\n'
    awk "$section" "$stderr" >beam-clauses
    [[ $(wc -l <beam-clauses) == "$line_count" ]] || die 'reference did not report all attempted clauses'
    run 1 "$function_app" "$@"
    expect_bytes "$stdout" $'before\n'
    awk "$section" "$stderr" >native-clauses
    diff -u beam-clauses native-clauses || die 'attempted function clauses differ from Elixir'
}
clause_attempts 4 present ''
clause_attempts 4 absent ''
clause_attempts 2 shape x same same
clause_attempts 2 shape x first second
clause_attempts 2 shape longer first second
clause_attempts 2 shape x earliest short
clause_attempts 2 independent wrong a second right q
clause_attempts 2 independent first a wrong right q
clause_attempts 2 independent first a second right longer
check_clean function-missing functions NativeFunctionClauses.missing $'before\naright\n' \
    independent first a second right q
clause_attempts 2 conditional wrong a right
clause_attempts 2 conditional wrong a ''
check_clean function-missing functions NativeFunctionClauses.missing $'before\naright\n' \
    conditional first a right
clause_attempts 2 queued missing
clause_attempts 2 queued ""
clause_attempts 2 queued "!long" first second
clause_attempts 2 queued x x
clause_attempts 2 queued s first
clause_attempts 2 queued second first
clause_attempts 2 queued second ""
check_clean function-missing functions NativeFunctionClauses.missing $'before\n!pass\n' queued "!pass" "!pass"
check_clean function-missing functions NativeFunctionClauses.missing $'before\nwide\n' queued wide wide
clause_attempts 13 many unknown
clause_attempts 4 compound café 0123456789
clause_attempts 4 compound café ""
check_clean function-missing functions NativeFunctionClauses.missing $'before\n!café\n' compound "!café" ""
for app in functions function-missing; do no_dependencies "$app" function-clauses; done

# The map of an error has the order in which it iterates. For these keys that is the
# same as in Elixir. The reference error has the source frames of BEAM.
map_error() {
    local error=$'** (CaseClauseError) no case clause matching:\n\n    '"$1"$'\n\n'
    shift
    check_failure_messages map-failure case NativeCase.map_failure $'before\n' \
        "$error" "$error" "$@"
}
map_error '%{a: %NativeDetail{z: 1, a: 2}, "bad key": 10}'
map_error '%{-20 => :neg, 10 => :ten, -12.5 => :other, 1.0 => :one, "key" => :end}' keys
map_error '%{{:b} => :s, {:a, 1} => :i, {:a, 1.0} => :f, "z" => :b}' tuples
map_error '%{}' empty

suffix=$'8\n9\n42\na\nb\ntail\ntrue\nempty tail\ntrue\ntail\ntrue\ntrue\nprefix\ntail\ntrue\ntrue\n'
list_pattern() {
    local first=$1
    shift
    check lists lists NativeListPatterns.main "$first$suffix" "$@"
}
list_pattern $'empty\n'
list_pattern $'literal\n' literal
list_pattern $'repeated\n' word word
list_pattern $'a\nb|c\n' a b c
list_pattern $'single\n\n' single
check_graph lists '.dependencies == []'

list_access() {
    local first=$1
    shift
    check list-access lists NativeListPatterns.access "$first"$'A\nwrong width\n' "$@"
    expect_bytes "$stderr" ''
}
list_access $'guard fallthrough\nnot a nonempty list\n'
list_access $'matched head\nmatch\n1\n' match tail
list_access $'guard fallthrough\ntyped list\n1\n' mixed
list_access $'guard fallthrough\nnot a nonempty list\n' nonlist
message=$'** (ArgumentError) errors were found at the given arguments:\n\n  * 1st argument: not a nonempty list\n\n'
check_failure list-access-error lists NativeListPatterns.access_error '' "$message"
check_failure list-access-error lists NativeListPatterns.access_error '' "$message" head

prefix=$'present nil\npresent\nabsent\n'
suffix=$'record\nsame_tag\nwrong_module\nmap\nfloat\nnested\n'
map_pattern() {
    local lookup=$1 matched=$2
    shift 2
    check maps maps NativeMapPatterns.main "$prefix$lookup$suffix$matched" "$@"
}
map_pattern $'42\n' $'named\n2\nnamed\n'
map_pattern $'missing\n' $'record\nrecord\n' record
map_pattern $'missing\n' $'tagged\ntagged\n' tag
map_pattern $'missing\n' $'other map\npinned\n' dynamic
map_pattern $'missing\n' $'other map\nkey absent\n' empty
map_pattern $'missing\n' $'other term\nkey absent\n' other
check_graph maps '.dependencies == []'

while IFS='|' read -r argument value; do
    check with-struct-patterns with NativeWith.struct_patterns "$value"$'\n' "$argument"
    expect_bytes "$stderr" ''
done <<'CASES'
uri|pinned
record|Elixir.NativeWithRecord
map|custom
tag|tag_only
nonatom|ordinary_map
plain|ordinary_map
CASES
expect_rescued_with() {
    local argument=$1 checks=$2 term=$3
    check with-rescued-term with NativeWith.rescued_term \
        "$checks"$'\nno with clause matching:\n\n    '"$term"$'\n\n' "$argument"
    expect_bytes "$stderr" ''
}
expect_rescued_with atom $'true\nfalse' :denied
expect_rescued_with payload $'false\ntrue' '{:denied, "payload"}'
check_failure with-rescued-term with NativeWith.rescued_term '' \
    $'** (WithClauseError) no with clause matching:\n\n    46\n\n' unhandled
check with with NativeWith.main $'after read\nafter assignment\n7\nfalse\n'
check with with NativeWith.main $'after read\nafter assignment\nguard failed\nfalse\n' low
check with with NativeWith.main $'denied\ntrue\n' other
check with-nested with NativeWith.nested $'inner\ninner\nnote\nnote\nstep\nouter\ninner\nnote\nstep\ncopied\ncopied\nnote\nouter\n'
check with-nested with NativeWith.nested $'inner\ninner\nouter\nouter\n' denied
check_failure with-else-error with NativeWith.unmatched_else $'before\n' \
    $'** (WithClauseError) no with clause matching:\n\n    :bad\n\n'
check_failure with-else-error with NativeWith.unmatched_else $'before\n' \
    $'** (WithClauseError) no with clause matching:\n\n    {:payload, "café"}\n\n' non-tail café
check_clean with-else-error with NativeWith.unmatched_else $'before\nafter with\ncafé\n' matched café
check_clean with-else-error with NativeWith.unmatched_else $'before\nafter with\nretried\n' non-tail retry
check_failure with-match-error with NativeWith.bad_assignment $'before\n' \
    $'** (MatchError) no match of right hand side value:\n\n    :bad\n\n'
for app in with with-nested with-else-error with-match-error; do no_dependencies "$app" with; done

suffix=$'boolean\natom\nevaluated\ntrue\ntrue\nfalse\ntrue\ntrue\ntrue\ntrue\n'
guard_result() {
    local start=$1 narrowed=$2
    shift 2
    check guards guards NativeTypeGuards.main "$start"$'\n'"$suffix$narrowed" "$@"
}
guard_result 29 $'5\n2\n3\n5\n1B\n2\nrejected\ninvalid_size\n5\n'
guard_result 5 $'16\n65\n1\n16\nother\naccepted\nvalid_size\nunavailable\n' bytes
guard_result 9 $'16\n65\nother\n16\nother\naccepted\nvalid_size\nunavailable\n' unaligned
guard_result 5 $'0\nother\nother\n0\nother\nrejected\ninvalid_size\n0\n' empty
guard_result 5 $'other\nother\nother\nother\nother\naccepted\nvalid_size\nunavailable\n' other
no_dependencies guards type-predicates
message=$'** (ArgumentError) errors were found at the given arguments:\n\n  * 1st argument: not a binary\n'
check_failure binary-guard-arguments guards NativeTypeGuards.binary_part_arguments $'source\nstart\nlength\n' "$message"
check_failure binary-guard-arguments guards NativeTypeGuards.binary_part_arguments $'source\nstart\nlength\n' "$message" pair
check binary-guard-arguments guards NativeTypeGuards.binary_part_arguments $'source\nstart\nlength\nA\n' AB
expect_bytes "$stderr" ''
check binary-guard-arguments guards NativeTypeGuards.binary_part_arguments $'source\nstart\nlength\nA\n' pair AB
expect_bytes "$stderr" ''
message=$'** (ArgumentError) errors were found at the given arguments:\n\n  * 1st argument: not a bitstring\n'
check_failure bit-size-arguments guards NativeTypeGuards.size_arguments $'source\n' "$message"
check_failure bit-size-arguments guards NativeTypeGuards.size_arguments $'source\n' "$message" bytes
for options in 'bits bits 3' 'bytes bits 1' 'bytes binary 2'; do
    read -r first second length <<<"$options"
    check bit-size-arguments guards NativeTypeGuards.size_arguments $'source\n'"$length"$'\n' "$first" "$second"
    expect_bytes "$stderr" ''
done

cleanup_case() {
    local key=$1 entry=$2 output_text=$3 error=$4
    shift 4
    if [[ -z $error ]]; then
        check "$key" cleanup "NativeCleanup.$entry" "$output_text" "$@"
        expect_bytes "$stderr" ''
    else
        check_failure "$key" cleanup "NativeCleanup.$entry" "$output_text" "$error" "$@"
    fi
}

body_cleanup=$'body\ncleanup\n'
match_error=$'** (MatchError) no match of right hand side value:\n\n    '
try_error=$'** (TryClauseError) no try clause matching:\n\n    '
body_error=$match_error$':body_failed\n\n'
cleanup_error=$match_error$':cleanup_failed\n\n'
cleanup_case cleanup main "$body_cleanup"$'returned\n' ''
cleanup_case cleanup main "$body_cleanup" "$body_error" body-error
cleanup_case cleanup main "$body_cleanup" "$cleanup_error" cleanup-error
cleanup_case cleanup main "$body_cleanup" "$cleanup_error" both
cleanup_case cleanup-else else_result $'body\nelse\nouter\ncleanup\nbody\n' ''
cleanup_case cleanup-else else_result "$body_cleanup" "$body_error" body-error
cleanup_case cleanup-else else_result "$body_cleanup" "$try_error"$'{:wrong, "body"}\n\n' else-error
cleanup_case cleanup-rescue rescued $'try\nelse\ncleanup\nsuccess\n' ''
cleanup_case cleanup-rescue rescued $'try\ncase rescue\ncleanup\ncase handled\n' '' case
cleanup_case cleanup-rescue rescued $'try\nmatch rescue\ncleanup\nmatch handled\n' '' match
cleanup_case cleanup-rescue rescued $'try\nother rescue\ncleanup\nother handled\n' '' cond
cleanup_case cleanup-rescue rescued $'try\ncleanup\n' "$try_error"$':unexpected\n\n' else-error
cleanup_case raise-error explicit_raise $'cleanup\n9\n' '' caught
cleanup_case raise-error explicit_raise '' $'** (RuntimeError) café\n'
cleanup_case raise-error explicit_raise $'evaluated\n' $'** (RuntimeError) evaluated\n' dynamic

check cleanup-rescue-value cleanup NativeCleanup.rescued_value $'café\ntrue\ncleanup\ncafé\n'
check cleanup-rescue-value cleanup NativeCleanup.rescued_value $'dynamic message\ntrue\ncleanup\ndynamic message\n' 'dynamic message'
check cleanup-rescue-value cleanup NativeCleanup.rescued_value $'cleanup\nno error\n' success
check cleanup-rescue-value cleanup NativeCleanup.rescued_value $'true\ncleanup\nbad argument in arithmetic expression\n' math
check_clean bound-rescue-list bound-rescue-list NativeBoundRescueList.main $'body\ncleanup\nreturned\n'
check_clean bound-rescue-list bound-rescue-list NativeBoundRescueList.main $'body\nruntime café\ncleanup\nruntime runtime café\n' runtime
check_clean bound-rescue-list bound-rescue-list NativeBoundRescueList.main $'body\nargument café\ncleanup\nargument argument café\n' argument
check_clean bound-rescue-list bound-rescue-list NativeBoundRescueList.main $'body\nordered cleanup\npreceding rescue\n' first
check_clean bound-rescue-list bound-rescue-list NativeBoundRescueList.main $'body\nordered runtime café\nordered cleanup\nruntime ordered runtime café\n' ordered-runtime
check_clean bound-rescue-list bound-rescue-list NativeBoundRescueList.main $'body\ncleanup\ncaught throw\n' throw
check_clean bound-rescue-list bound-rescue-list NativeBoundRescueList.main $'body\nordered cleanup\ncaught arithmetic reason\n' raw
pair 1 bound-rescue-list bound-rescue-list NativeBoundRescueList.main unrelated
expect_bytes "$stdout" $'body\ncleanup\n'
for error_output in beam.err "$stderr"; do
    grep -q '^\*\* (ArithmeticError) bad argument in arithmetic expression' "$error_output" ||
        die 'wrong error class or banner after bound rescue fell through'
done
check_failure bound-rescue-list bound-rescue-list NativeBoundRescueList.main $'body\nbody failed\ncleanup\n' \
    $'** (RuntimeError) cleanup failed\n' cleanup
check_clean bound-rescue-mixed bound-rescue-list NativeBoundRescueList.mixed $'body\nmixed cleanup\nreturned\n' ordinary
check_clean bound-rescue-mixed bound-rescue-list NativeBoundRescueList.mixed \
    $'body\nbad argument in arithmetic expression\ntrue\nmixed cleanup\narithmetic bad argument in arithmetic expression\n' arithmetic
check_clean bound-rescue-mixed bound-rescue-list NativeBoundRescueList.mixed $'body\nruntime café\nmixed cleanup\nruntime runtime café\n' runtime
check_clean bound-rescue-mixed bound-rescue-list NativeBoundRescueList.mixed $'body\nargument café\nmixed cleanup\nargument argument café\n' argument
check_clean bound-rescue-typed bound-rescue-list NativeBoundRescueList.typed \
    $'term body\nreturned\nterm cleanup\n' ordinary
check_clean bound-rescue-typed bound-rescue-list NativeBoundRescueList.typed \
    $'term body\n%MatchError{term: {:unexpected, "assignment"}}\nno match of right hand side value:\n\n    {:unexpected, "assignment"}\n\nterm cleanup\n' assignment
check_clean bound-rescue-typed bound-rescue-list NativeBoundRescueList.typed \
    $'term body\n%CaseClauseError{term: {:unexpected, "case"}}\nno case clause matching:\n\n    {:unexpected, "case"}\n\nterm cleanup\n' case
check_clean bound-rescue-typed bound-rescue-list NativeBoundRescueList.typed \
    $'term body\n%CondClauseError{}\nno cond clause evaluated to a truthy value\nterm cleanup\n' cond
check_clean bound-rescue-typed bound-rescue-list NativeBoundRescueList.typed \
    $'term body\n%KeyError{key: :key, term: %{other: 47}, message: nil}\nkey :key not found in:\n\n    %{other: 47}\n\nterm cleanup\n' key
check_clean bound-rescue-shadowed bound-rescue-list NativeBoundRescueList.shadowed \
    $'term body\npreceding match rescue\nshadow cleanup\n' assignment café
check_clean bound-rescue-shadowed bound-rescue-list NativeBoundRescueList.shadowed \
    $'café\nshadow cleanup\n' runtime café
check_clean bound-rescue-shadowed bound-rescue-list NativeBoundRescueList.shadowed \
    $'term body\nreturned\nshadow cleanup\n' ordinary café
# A rescue list naming UndefinedFunctionError binds natively, since its
# message/1 is native.
check_clean bound-rescue-unadmitted bound-rescue-list NativeBoundRescueList.unadmitted \
    $'body\nbad argument in arithmetic expression\n'
check_clean bound-catch-all bound-catch-all NativeBoundCatchAll.main $'returned\ncleanup\n' ordinary
check_clean bound-catch-all bound-catch-all NativeBoundCatchAll.main \
    $'%RuntimeError{message: "runtime café"}\nruntime café\ncleanup\n' runtime
check_clean bound-catch-all bound-catch-all NativeBoundCatchAll.main \
    $'%ArgumentError{message: "argument café"}\nargument café\ncleanup\n' argument
check_clean bound-catch-all bound-catch-all NativeBoundCatchAll.main $'caught notice\ncleanup\n' throw
check_clean bound-catch-all-ordered bound-catch-all NativeBoundCatchAll.ordered $'preceding rescue\nordered cleanup\n' runtime
check_clean bound-catch-all-ordered bound-catch-all NativeBoundCatchAll.ordered $'argument café\nordered cleanup\n' argument
check_clean bound-catch-all-without-error bound-catch-all NativeBoundCatchAll.without_error $'returned\n'
check bound-catch-all-shadowed bound-catch-all-shadowed NativeShadowedCatchAll.main $'body\nnormal\n'
grep -Fq 'this clause cannot match because a previous clause' beam.err || die 'missing pinned rescue warning'
expect_bytes "$stderr" ''
run 0 elixir -r "$sources/bound-catch-all.ex" -e 'NativeBoundCatchAll.unknown()'
expect_bytes "$stdout" \
    $'%ArgumentError{\n  message: "errors were found at the given arguments:\\n\\n  * 1st argument: not a list\\n"\n}\n'
expect_bytes "$stderr" ''
run 1 exn check "$sources/bound-catch-all.ex" --native --entry NativeBoundCatchAll.unknown/0 --diagnostics json
tail -n 1 "$stderr" | jq -e --arg file "$sources/bound-catch-all.ex" '
    .code == "EXN-UNSUPPORTED" and (.message | contains("proven exception classes"))
    and .span.file == $file and (.span.line > 0) and .path == ["NativeBoundCatchAll.unknown/0"]
' >/dev/null || die 'wrong unproven rescue class diagnostic'
check bound-rescue-div-small bound-rescue-division NativeBoundRescueDivision.small $'true\nbad argument in arithmetic expression\nbad argument in arithmetic expression\nraw badarith\n' zero
grep -Fq 'this clause cannot match because a previous clause' beam.err || die 'missing pinned rescue-before-catch warning'
check bound-rescue-div-small bound-rescue-division NativeBoundRescueDivision.small $'-5\n-2\n-5\n' normal
check bound-rescue-div-small bound-rescue-division NativeBoundRescueDivision.small $'0\n' minimum
check bound-rescue-div-big bound-rescue-division NativeBoundRescueDivision.big $'true\nbad argument in arithmetic expression\nbad argument in arithmetic expression\nraw badarith\nbad argument in arithmetic expression\n' 123456789012345678901 0
check bound-rescue-div-big bound-rescue-division NativeBoundRescueDivision.big $'41152263004115226300\n1\n41152263004115226300\n1\n' 123456789012345678901 3
check bound-rescue-div-promoted bound-rescue-division NativeBoundRescueDivision.quotient_at_limit $'9223372036854775808\n'
expect_bytes "$stderr" ''

# An error that is caught must not write its report. That took over 30 times
# the instructions of this row.
check_clean caught-calls caught-calls NativeCaughtCalls.main $'2000 caught, 2001000\n'

# shellcheck source=tests/m3/check-runtime.sh
source "$4"
