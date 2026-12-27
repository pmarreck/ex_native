# shellcheck shell=bash
# Sourced by check.sh with the same fixtures, helpers, and work counters.
arithmetic_blame() {
    local entry=$1 operator=$2 operand=$3 function banner frames
    shift 3
    pair 1 "arithmetic-blame-$entry" arithmetic-blame "NativeArithmeticBlame.$entry" "$operator" "$@"
    expect_bytes "$stdout" $'left\nright\n'
    printf -v banner '** (ArithmeticError) bad argument in arithmetic expression: %s(%s, 0)\n    :erlang.%s(%s, 0)\n' \
        "$operator" "$operand" "$operator" "$operand"
    [[ $(head -n 2 beam.err) == "${banner%$'\n'}" ]] || die 'wrong pinned arithmetic blame'
    frames=$(grep -F "    $sources/arithmetic-blame.ex:" beam.err) || die 'missing pinned arithmetic frames'
    if [[ $operator == div ]]; then function=divide; else function=remainder; fi
    [[ $frames == *"NativeArithmeticBlame.$function/2"* &&
        $frames == *"NativeArithmeticBlame.$entry/0"* ]] || die 'wrong pinned arithmetic frames'
    expect_bytes "$stderr" "$banner$frames"$'\n'
}
for operation in div rem; do
    arithmetic_blame small "$operation" -17 zero
    arithmetic_blame wide "$operation" 123456789012345678901 123456789012345678901 0
done
check_clean arithmetic-blame-small arithmetic-blame NativeArithmeticBlame.small $'left\nright\n-5\n' div nonzero
check_clean arithmetic-blame-small arithmetic-blame NativeArithmeticBlame.small $'left\nright\n-2\n' rem nonzero
check_clean arithmetic-blame-wide arithmetic-blame NativeArithmeticBlame.wide $'left\nright\n9223372036854775808\n' div -9223372036854775808 -1
check_clean arithmetic-blame-wide arithmetic-blame NativeArithmeticBlame.wide $'left\nright\n0\n' rem -9223372036854775808 -1
no_dependencies arithmetic-blame-small integer-arithmetic
check_graph arithmetic-blame-wide '.dependencies == ["ibig"] and (.capabilities | has("integer-arithmetic"))'
float_multiply_blame() {
    local left=$1 right=$2 banner frames
    pair 1 float-multiply-blame float-multiply-blame NativeFloatMultiplyBlame.main print "$left" "$right"
    expect_bytes "$stdout" ''
    printf -v banner '** (ArithmeticError) bad argument in arithmetic expression: %s * %s\n    :erlang.*(%s, %s)\n' \
        "$left" "$right" "$left" "$right"
    [[ $(head -n 2 beam.err) == "${banner%$'\n'}" ]] || die 'wrong pinned float multiplication blame'
    frames=$(grep -F "    $sources/float-multiply-blame.ex:" beam.err) || die 'missing pinned float frames'
    [[ $frames == *'NativeFloatMultiplyBlame.multiply/2'* &&
        $frames == *'NativeFloatMultiplyBlame.main/0'* ]] || die 'wrong pinned float frames'
    expect_bytes "$stderr" "$banner$frames"$'\n'
}
float_multiply_blame 1.7976931348623157e308 2.0
float_multiply_blame 1000000000000000.0 1.0e305
check_clean float-multiply-blame float-multiply-blame NativeFloatMultiplyBlame.main $'3.0\n' print 1.5 2.0
check_clean float-multiply-blame float-multiply-blame NativeFloatMultiplyBlame.main $'3.0\n' mixed 1.5 8.0
check_clean float-multiply-blame float-multiply-blame NativeFloatMultiplyBlame.main \
    $'bad argument in arithmetic expression\n' rescue -1.0e308 9.0
check_clean float-multiply-blame float-multiply-blame NativeFloatMultiplyBlame.main \
    $'raw badarith\n' catch -1.0e308 9.0
check_graph float-multiply-blame '.dependencies == ["otp-ryu"] and (.capabilities | has("float-formatting"))'
# Arithmetic on an operand that may be nil compiles, as Elixir's does, and
# raises ArithmeticError only when the operand is nil: the report blames the
# operation where BEAM does, a guard is false, and rescue and catch see
# Elixir's exception and reason.
nil_arithmetic_failure() {
    local output=$1 banner=$2 frames
    shift 2
    pair 1 nil-arithmetic nil-arithmetic NativeNilArithmetic.main "$@"
    expect_bytes "$stdout" "$output"
    [[ $(head -n "$(printf '%s' "$banner" | wc -l)" beam.err) == "${banner%$'\n'}" ]] ||
        { cat beam.err >&2; die "wrong pinned arithmetic report for $*"; }
    frames=$(grep -F "    $sources/nil-arithmetic.ex:" beam.err) || die "missing pinned frames for $*"
    [[ $frames == *'NativeNilArithmetic.main/0'* ]] || die "wrong pinned frames for $*"
    expect_bytes "$stderr" "$banner$frames"$'\n'
}
blamed='** (ArithmeticError) bad argument in arithmetic expression'
nil_arithmetic_failure '' "$blamed: nil + 10"$'\n    :erlang.+(nil, 10)\n' + nil 10
# The closure that Keyword.get_and_update/3 calls with nil for a missing key.
# Between the fixture's frames each report has one frame of its own Keyword:
# Elixir's get_and_update/4, and ExNative's independent get_and_update_missing/3.
keyword_report() {
    awk -v fixture="    $sources/nil-arithmetic.ex:" -v library="$1" '
        NR <= 2 || index($0, fixture) == 1 { print; next }
        $0 ~ library { print "    KEYWORD" }' "$2"
}
pair 1 nil-arithmetic nil-arithmetic NativeNilArithmetic.main missing
expect_bytes "$stdout" ''
# Not $expected or $actual: expect_bytes writes the expected output to the
# file $expected names.
beam_report=$(keyword_report '^    [(]elixir 1[.]20[.]5[)] lib/keyword[.]ex:[0-9]+: Keyword[.]get_and_update/4$' beam.err) || exit
native_report=$(keyword_report '^    ([^ ]*/)?stdlib/keyword[.]ex:[0-9]+: Keyword[.]get_and_update_missing/3$' "$stderr") || exit
[[ $beam_report == "$blamed: nil + 10"$'\n    :erlang.+(nil, 10)\n'*$'\n    KEYWORD\n'*'NativeNilArithmetic.main/0' ]] ||
    { cat beam.err >&2; die 'wrong pinned report for the missing key'; }
[[ $native_report == "$beam_report" && $(wc -l <"$stderr") == $(wc -l <<<"$native_report") ]] ||
    { cat "$stderr" >&2; die 'wrong report for the missing key'; }
nil_arithmetic_failure '' "$blamed: 7 - nil"$'\n    :erlang.-(7, nil)\n' - 7 nil
nil_arithmetic_failure '' "$blamed: nil * nil"$'\n    :erlang.*(nil, nil)\n' '*' nil nil
nil_arithmetic_failure '' "$blamed: div(nil, 2)"$'\n    :erlang.div(nil, 2)\n' div nil 2
nil_arithmetic_failure '' "$blamed: rem(9, nil)"$'\n    :erlang.rem(9, nil)\n' rem 9 nil
nil_arithmetic_failure '' "$blamed: -(nil)"$'\n    :erlang.-(nil)\n' - nil
nil_arithmetic_failure '' "$blamed: nil + 0"$'\n    :erlang.+(nil, 0)\n' + nil
# BEAM's float instructions raise without naming the operation.
nil_arithmetic_failure '' "$blamed"$'\n' / nil 2
nil_arithmetic_failure '' "$blamed"$'\n' float nil 0
# Both operands are evaluated before the operation fails.
nil_arithmetic_failure $'left\nright\n' "$blamed: nil + 5"$'\n    :erlang.+(nil, 5)\n' order nil 5
check_clean nil-arithmetic nil-arithmetic NativeNilArithmetic.main $'{1, [a: 11, b: 2]}\n' get_and_update
check_clean nil-arithmetic nil-arithmetic NativeNilArithmetic.main $'bad argument in arithmetic expression\n' rescue nil
check_clean nil-arithmetic nil-arithmetic NativeNilArithmetic.main $'15\n' rescue 5
check_clean nil-arithmetic nil-arithmetic NativeNilArithmetic.main $'{:error, :badarith}\n' catch nil
check_clean nil-arithmetic nil-arithmetic NativeNilArithmetic.main $':other\n' guard nil
check_clean nil-arithmetic nil-arithmetic NativeNilArithmetic.main $':big\n' guard 5
check_clean nil-arithmetic nil-arithmetic NativeNilArithmetic.main $':other\n' guard 1
check_clean nil-arithmetic nil-arithmetic NativeNilArithmetic.main $'left\nright\n12\n' order 7 5
check_clean nil-arithmetic nil-arithmetic NativeNilArithmetic.main $'-3\n' - 4 7
check_clean nil-arithmetic nil-arithmetic NativeNilArithmetic.main $'2.5\n' / 5 2
check_clean nil-arithmetic nil-arithmetic NativeNilArithmetic.main $'17.5\n' float 7 0
check_clean nil-arithmetic nil-arithmetic NativeNilArithmetic.main $'-4\n' - 4
check_graph nil-arithmetic '.capabilities | has("partial-arithmetic")'
(
    mkdir -p frame-file/src && cd frame-file || exit
    cp "$sources/float-multiply-blame.ex" src/failure.ex || exit
    run 0 exn emit-rust "$PWD/src/failure.ex" --entry NativeFloatMultiplyBlame.main/0 --native --out-dir generated
    grep -Eq 'function: "multiply", arity: 2, file: "src/failure.ex"' generated/src/main.rs ||
        die 'compiled native frame lost the pinned relative filename'
    grep -Eq 'function: "-main/0-fun-0-", arity: 3, file: "src/failure.ex"' generated/src/main.rs ||
        die 'the native frame of an anonymous function lost the pinned relative filename'
    jq -e --arg file "$PWD/src/failure.ex" 'any(.[]; .source.file == $file)' generated/source-map.json >/dev/null ||
        die 'diagnostic frame filename replaced the original source map path'
) || exit
for entry in unproven_parse unproven_float; do
    run 1 exn check "$sources/bound-rescue-division.ex" --native --entry "NativeBoundRescueDivision.$entry/0" --diagnostics json
    tail -n 1 "$stderr" | jq -e --arg file "$sources/bound-rescue-division.ex" --arg entry "NativeBoundRescueDivision.$entry/0" '
        .code == "EXN-UNSUPPORTED" and (.message | contains("proven exception classes"))
        and .span.file == $file and (.span.line > 0) and .path == [$entry]
    ' >/dev/null || die 'wrong unproven arithmetic rescue diagnostic'
done
for mode in case assignment; do
    if [[ $mode == case ]]; then
        exception=CaseClauseError
        prefix='no case clause matching:'
    else
        exception=MatchError
        prefix='no match of right hand side value:'
    fi
    check_clean bound-rescue-structural bound-rescue-structural NativeBoundRescueStructural.main $'returned\n' "$mode" ordinary
    for word in binary café; do
        if [[ $word == binary ]]; then term='"unexpected"'; else term='{:unexpected, 12, "café"}'; fi
        report=$(printf '%%%s{term: %s}\n%s\n%s\n\n    %s' "$exception" "$term" "$term" "$prefix" "$term")
        check_clean bound-rescue-structural bound-rescue-structural NativeBoundRescueStructural.main "$report"$'\n\n' "$mode" "$word"
    done
done
run 1 exn check "$sources/bound-rescue-structural.ex" --native --entry NativeBoundRescueStructural.unproven/0 --diagnostics json
tail -n 1 "$stderr" | jq -e --arg file "$sources/bound-rescue-structural.ex" '
    .code == "EXN-UNSUPPORTED" and (.message | contains("proven exception classes"))
    and .span.file == $file and (.span.line > 0) and .path == ["NativeBoundRescueStructural.unproven/0"]
' >/dev/null || die 'wrong unproven structural rescue diagnostic'
for failure in case assignment else normal; do
    case $failure in
        case) prefix='no case clause matching:' ;;
        assignment) prefix='no match of right hand side value:' ;;
        else) prefix='no try clause matching:' ;;
        normal) prefix='' ;;
    esac
    for layout in binary tuple; do
        if [[ $layout == binary ]]; then displayed='"bad"'; else displayed='{:lost, 12, "word"}'; fi
        output_text=$'evaluated value\n'
        if [[ $failure == else ]]; then output_text+=$'inner cleanup\n'; fi
        if [[ -n $prefix ]]; then
            output_text+=$'true\n'"$prefix"$'\n\n    '"$displayed"$'\n\n'
        else
            output_text+=$'normal\n'
        fi
        check cleanup-match-terms cleanup NativeCleanup.rescued_match_terms "$output_text"$'outer cleanup\n' "$failure" "$layout"
    done
done
cleanup_case cleanup-throw caught_throw $'skip\ncatch skip\ncleanup\nskipped\n' ''
cleanup_case cleanup-throw caught_throw $'retry\ncatch retry\ncleanup\nretrying\n' '' retry
cleanup_case cleanup-throw caught_throw $'else\ncleanup\nreturned\n' '' normal
cleanup_case cleanup-throw caught_throw $'rescue\ncleanup\nrescued\n' '' raise
cleanup_case cleanup-throw caught_throw $'miss\ncleanup\n' $'** (throw) :miss\n' miss
cleanup_case cleanup-throw caught_throw $'skip\ncatch skip\ncleanup\ncleanup\n' $'** (throw) :cleanup\n' cleanup
cleanup_case cleanup-throw-payload caught_payload $'2\natom\n' ''
cleanup_case cleanup-throw-payload caught_payload $'3\natom\n' '' tuple
cleanup_case cleanup-throw-payload caught_payload $'128\natom\n' '' binary
cleanup_case cleanup-throw-payload caught_payload $'café\natom\n' '' café
cleanup_case cleanup-throw-payload caught_payload '' $'** (throw) {:other, <<0, 255>>}\n' miss

exit_case() {
    local name=$1 entry=$2 status=$3 output_text=$4 error=$5 argument=$6
    pair "$status" "$name" cleanup "NativeCleanup.$entry" "$argument"
    expect_bytes "$stdout" "$output_text"
    head -n 1 beam.err >banner || exit
    expect_bytes banner "$error"
    expect_bytes "$stderr" "$error"
}
exit_case cleanup-exit caught_exit 0 $'2\ncleanup\ncaught exit\n' '' exit
exit_case cleanup-exit caught_exit 0 $'cleanup\ncaught throw\n' '' throw
exit_case cleanup-exit caught_exit 0 $'cleanup\nrescued\n' '' raise
exit_case cleanup-exit caught_exit 0 $'cleanup\nelse\n' '' ordinary
exit_case cleanup-exit caught_exit 1 $'cleanup\n' $'** (exit) {:unmatched, <<0, 255>>}\n' miss
exit_case cleanup-exit caught_exit 47 $'cleanup\n' '' override
exit_case terminate-exit terminates 0 '' '' normal
exit_case terminate-exit terminates 0 '' '' shutdown
exit_case terminate-exit terminates 0 '' '' 'other reason'
exit_case terminate-exit terminates 37 '' '' 37
exit_case terminate-exit terminates 5 '' '' 4294967301
exit_case terminate-exit terminates 251 '' '' 9999999999999999999999999995
exit_case terminate-exit terminates 1 '' $'** (exit) time out\n' timeout
exit_case terminate-exit terminates 1 '' $'** (exit) <<0, 255, 3::size(2)>>\n' unexpected
test_env+=(ERL_CRASH_DUMP_SECONDS=0)
terminate=$(artifact terminate-exit executable) || exit
for status in -1 -1267650600228229401496703205376; do
    run 1 elixir -r "$sources/cleanup.ex" -e 'NativeCleanup.terminates()' -- "$status"
    grep -Fq -- "erlang,halt,[$status]" "$stdout" || die 'missing reference shutdown failure term'
    grep -Fq -- "erlang,halt,[$status]" "$stderr" || die 'missing reference invalid shutdown status'
    [[ ! -e erl_crash.dump ]] || die 'unexpected Erlang crash dump'
    run 1 "$terminate" "$status"
    expect_bytes "$stdout" ''
    expect_bytes "$stderr" "** (ArgumentError) shutdown exit status must be nonnegative, got $status"$'\n'
done

check_clean argument-error cleanup NativeCleanup.argument_error \
    $'keyword message\nkeyword message\nargument error\nbinary message\ncaught error\n'
check_failure uncaught-argument-error cleanup NativeCleanup.uncaught_argument_error \
    $'bad argument\n' $'** (ArgumentError) bad argument\n'

suffix=$'unless branch\nright evaluated\nright\nleft\nfalse\nzero\nhigh\ntruthy number\n'
check conditionals conditionals NativeConditionals.main $'falsy\n'"$suffix"
check conditionals conditionals NativeConditionals.main $'truthy\n'"$suffix" ''
check conditionals conditionals NativeConditionals.main $'truthy\n'"$suffix" word
pair 1 cond-error conditionals NativeConditionals.missing
expect_bytes "$stdout" $'before\n'
grep -Fq '(CondClauseError)' beam.err || die 'wrong reference cond error'
grep -Fq '(CondClauseError)' "$stderr" || die 'wrong native cond error'
for app in conditionals cond-error; do no_dependencies "$app" cond; done

check bindings bindings NativeBindings.main \
    $'evaluated\npayload\nrebound\ntrue\nevaluated\npayload\nnew\nnew\nold\nnew\nfirst\nsecond\nfirst\nsecond\nsecond\nsecond\nsubject\npinned\nsubject\n'
check_failure binding-error bindings NativeBindings.missing $'before\n' \
    "$match_error"$':bad\n\n'
check_failure nested-binding-error bindings NativeBindings.nested_failure $'first\nmismatch\n' \
    "$match_error"$'"mismatch"\n\n'
for app in bindings binding-error nested-binding-error; do no_dependencies "$app" pattern-assignment; done
# Special-form names are ordinary variables when they carry an atom context.
check_clean special-names special-names NativeSpecialNames.main \
    $'with!,for!,case!,cond!,receive!,try!,super!\nfor!/with!\nmatched\ncase!+cond!\n'

prefix=$'true\nfalse\npassed\n7\nreceiver\nargument\nargument\nremote\ntrue\ninitial\n'
capture_argv() {
    local value=$1 selection=$2
    shift 2
    check captures captures NativeCaptures.main "$prefix$value"$'\ntrue\nfalse\nouter\ninner\nlater\nshorthand\ntrue\nfalse\n'"$selection" "$@"
}
capture_argv pinned $'choose\nselected\nselected\n'
capture_argv plain $'choose\nselected\nselected\n' plain
capture_argv wrong $'choose\nselected\nlater\nselected\n' wrong
check_graph captures '
    .dependencies == [] and
    (.capabilities | has("function-capture") and has("closure") and has("closure-dispatch") and has("function-specialization")) and
    (.excluded_functions | index("NativeCaptures.other/1") != null)
'
check capture-arity captures NativeCaptures.arity $'choose arity\n2\n0\n2\n'
check capture-arity captures NativeCaptures.arity $'choose arity\n1\n0\n2\n' closure
check_graph capture-arity '
    .dependencies == [] and (.adapters | has("erlang.fun_info/2")) and
    (.excluded_functions | index("NativeCaptures.metadata_only/2") != null)
'

prefix=$'true\n3\nfalse\ntrue\n'
check aliases aliases NativePatternAliases.main "$prefix"$'true\n65\nB\n7\n7\n'
check aliases aliases NativePatternAliases.main "$prefix"$'empty\n7\n7\n' ''
check aliases aliases NativePatternAliases.main "$prefix"$'true\n90\n\ntext record\ntext record\n' Z
check strict strict-booleans NativeStrictBooleans.main $'right evaluated\nright\ntrue\nfalse\n'
check strict strict-booleans NativeStrictBooleans.main $'false\nright evaluated\nright\ntrue\n' no
prefix='** (BadBooleanError) expected a boolean on left-side of '
check_failure strict-and strict-booleans NativeStrictBooleans.invalid_and $'before\n' "$prefix"$'"and", got:\n\n    nil\n\n'
check_failure strict-and strict-booleans NativeStrictBooleans.invalid_and $'before\n' "$prefix"$'"and", got:\n\n    "word"\n\n' word
check_failure strict-or strict-booleans NativeStrictBooleans.invalid_or $'before\n' "$prefix"$'"or", got:\n\n    "word"\n\n'
check_failure strict-not strict-booleans NativeStrictBooleans.invalid_not $'before\n' $'** (ArgumentError) argument error\n'

check tuple-unions tuple-unions NativeTupleUnions.main $'tag\n1\ninner\n10\nparse error\n17\n'
check tuple-unions tuple-unions NativeTupleUnions.main $'tag\n7\ninner\n9\nparsed bytes\n' bytes
check tuple-unions tuple-unions NativeTupleUnions.main $'3\nboolean field\ninner\n10\nparse error\n17\n' flag
check tuple-unions tuple-unions NativeTupleUnions.main $'different shape\ninner\n10\n11\n' atom
no_dependencies tuple-unions tuple-pattern-union
check list-unions list-unions NativeListUnions.main $'3\n1\n4\n'
check list-unions list-unions NativeListUnions.main $'tag\n1\nrest\n' bytes
check list-unions list-unions NativeListUnions.main $'argv\n2\nlong remainder\n' argv x y
check list-unions list-unions NativeListUnions.main $'argv\n0\nempty remainder\n' argv
check list-unions list-unions NativeListUnions.main $'empty\n' empty
check list-unions list-unions NativeListUnions.main $'not a list\n' atom
check list-unions list-unions NativeListUnions.main $'repeated pair\n' repeat
no_dependencies list-unions list-pattern-union
check_clean raising-calls raising-calls NativeRaisingCalls.main $'no options\n2\n{:error, "bad -1"}\n'

apply_result() {
    check apply apply NativeApplyProbe.main "$@"
    expect_bytes "$stderr" ''
}
apply_result $'empty\n13\n27\n5\n'
apply_result $'empty\n' candidate
apply_result $'5\n' one
apply_result $'11\n' two
apply_result $'text\n' text
apply_result $'12\n' number
apply_result $'4,2,0\n' range
apply_result $'bytes!\n' bytes
apply_failure() {
    pair 1 apply apply NativeApplyProbe.main "$1"
    expect_bytes "$stdout" ''
    grep -Fxq -- "$2" beam.err || die "wrong reference apply error for $1"
    expect_bytes "$stderr" "$2"$'\n'
}
apply_failure missing '** (BadArityError) &:erlang.integer_to_binary/1 with arity 1 called with no arguments'
apply_failure extra '** (BadArityError) &:erlang.integer_to_binary/1 with arity 1 called with 2 arguments (3, 21)'
apply_failure invalid '** (BadFunctionError) expected a function, got: "not callable"'
range_error='** (ArgumentError) ranges (first..last//step) expect both sides to be integers and the step to be a non-zero integer, got: '
apply_failure zero-step "${range_error}2..5//0"
apply_failure float-step "${range_error}2..5//1.5"
apply_failure nonbinary "** (ArgumentError) construction of binary failed: segment 1 of type 'binary': expected a binary but got: :nonbinary"

for count in 0 1 50; do
    printf -v inferred 'true\ntrue\n%d\n' "$((count+1))"
    check_clean recursive-maps recursive-maps NativeRecursiveMaps.main "$inferred" inferred "$count"
    printf -v declared 'base\n0\n%d\n%d\n' "$count" "$((count+1))"
    check_clean recursive-maps recursive-maps NativeRecursiveMaps.main "$declared" declared "$count"
done
check_graph recursive-maps '.functions | has("NativeRecursiveMaps.entries/1") and has("NativeRecursiveMaps.frames/2")'

check_clean cond-scope conditionals NativeCondScope.main $'first\n{:first, "outer"}\nouter\n' first ''
check_clean cond-scope conditionals NativeCondScope.main $'first\n{:first, "outer"}\nouter\n' first é漢
check_clean cond-scope conditionals NativeCondScope.main $'first\nsize\n{:size, 5}\nouter\n' binding é漢
check_clean cond-scope conditionals NativeCondScope.main $'first\nsize\nbinding\n{:binding, "inner"}\nouter\n' binding ''
check_clean cond-scope conditionals NativeCondScope.main $'first\nsize\nbinding\n{:fallback, "outer"}\nouter\n' fallback ''

rescue_clause() {
    local mode=$1 value=$2 expected_output=$3
    pair 0 function-clause-rescue function-clause NativeFunctionClauseRescue.main "$mode" "$value"
    expect_bytes beam.err ''
    expect_bytes "$stderr" ''
    local actual
    actual=$(cat "$stdout"; printf '.') || exit
    [[ $actual == *"$expected_output". ]] || die "wrong rescued clause result for $mode"
    if [[ $expected_output == 'no function clause'* ]]; then
        [[ $actual == '%FunctionClauseError{module: '* ]] || die "missing rescued struct for $mode"
    fi
}
rescue_clause named allowed $'accepted\n'
rescue_clause quoted allowed $'quoted accepted\n'
rescue_clause builtin 2 $'value,value\n'
rescue_clause named missing $'no function clause matching in NativeFunctionClauseRescue.choose/2\n2\n'
rescue_clause quoted missing $'no function clause matching in NativeFunctionClauseRescue."named choice"/1\n1\n'
rescue_clause builtin -1 $'no function clause matching in List.duplicate/2\n2\n'
rescue_clause invalid value $'no function clause matching in NativeFunctionClauseRescue.attempt/2\n2\n'

check_guard() {
    check "$1" guard-coverage "NativeGuardCoverage.$2" "$4" "$3" '  café  '
    expect_bytes "$stderr" ''
}
check_guard guard-coverage main binary $'café\n'
check_guard guard-coverage main atom $'selected\n'
check_guard guard-coverage main integer $'25\n'
check_guard guard-aliases aliases binary $'café\n'
check_guard guard-aliases aliases atom $'selected\n'
check_guard guard-aliases aliases integer $'25\n25\n'
check_guard guard-overlap overlap binary $'café\n'
check_guard guard-overlap overlap integer $'25\n'
check_guard guard-overlap overlap positive $'positive\n'

raw_case() {
    local failure=$1 output_text=$2 protected=$2
    if [[ $failure == raised ]]; then protected=$'rescued\n'; fi
    check_clean raw-catch raw-catch NativeRawCatch.main "$output_text"$'cleanup\n' catch "$failure"
    check_clean raw-catch raw-catch NativeRawCatch.main "$protected"$'cleanup\n' protected "$failure"
}
raw_case raised $'%RuntimeError{message: "explicit error"}\n'
raw_case argument $'%ArgumentError{message: "explicit argument"}\n'
raw_case thrown $'thrown\n'
raw_case exited $'exited\n'
raw_case cond $':cond_clause\n'
raw_case function $':function_clause\n'
raw_case division $':badarith\n'
raw_case case $'{:case_clause, "other"}\n'
raw_case assignment $'{:badmatch, {:error, "other"}}\n'
raw_case other $'other\n'
check_clean narrowed-catch raw-catch NativeRawCatch.narrow $'caught other\nnarrow cleanup\n' case
pair 1 narrowed-catch raw-catch NativeRawCatch.narrow cond
expect_bytes "$stdout" $'narrow cleanup\n'
[[ $(<"$stderr") == '** (CondClauseError)'* ]] || die 'wrong narrowed catch error'
check_clean narrowed-catch raw-catch NativeRawCatch.narrow $'other\nnarrow cleanup\n' other
check_clean dynamic-catch raw-catch NativeRawCatch.dynamic $'error\n%RuntimeError{message: "explicit error"}\n' raised
check_clean dynamic-catch raw-catch NativeRawCatch.dynamic $'throw\n:signal\n' thrown
check_clean dynamic-catch raw-catch NativeRawCatch.dynamic $'exit\n:signal\n' exited
check_clean dynamic-catch raw-catch NativeRawCatch.dynamic $'error\n{:badmatch, {:error, "other"}}\n' assignment

check_guard guard-negated negated binary $'cafécafé\n'
check_guard guard-negated negated integer $'25\n'

effects=$'receiver\nargument\n'
monitor='Logger.configure(level: :none); NativeDirectArity.monitored'
check_clean direct-arity direct-arity NativeDirectArity.main "${effects}"$'café\ncleanup\n' valid café
check_clean monitor-arity direct-arity "$monitor" "${effects}"$'normal\n' valid café

for mode in apply invalid; do
    if [[ $mode == apply ]]; then
        capture='&NativeDirectArity.one/1'
        arguments='[]'
        arity=1
        count='no arguments'
        prefix=''
        marker='def invoke("apply"'
    else
        capture='&NativeDirectArity.zero/0'
        arguments='["café"]'
        arity=0
        count='1 argument ("café")'
        prefix=$effects
        marker='def invoke(mode, value)'
    fi
    line=$(awk -v marker="$marker" 'index($0, marker) { print NR; exit }' "$sources/direct-arity.ex")
    [[ -n $line ]] || die "missing arity failure origin for $mode"
    message="$capture with arity $arity called with $count"
    error="** (BadArityError) $message"$'\n'
    caught="{$capture, $arguments}"$'\n'
    rescue="%BadArityError{function: $capture, args: $arguments}"$'\n'"$message"$'\n'
    check_clean rescue-arity direct-arity NativeDirectArity.rescue_error "$prefix$rescue" "$mode" café
    check_clean catch-arity direct-arity NativeDirectArity.catch_error "$prefix$caught" "$mode" café
    check monitor-arity direct-arity "$monitor" "$prefix$caught$line"$'\n' "$mode" café
    expect_bytes beam.err ''
    # The report of the process names the place of the call.
    expect_bytes "$stderr" "$error    $sources/direct-arity.ex:$line: NativeDirectArity.invoke/2"$'\n'
    if [[ $mode == invalid ]]; then
        check_failure direct-arity direct-arity NativeDirectArity.main "${effects}"$'cleanup\n' "$error" "$mode" café
    fi
done

receiver=$'receiver\n'
monitor='Logger.configure(level: :none); NativeMapDot.monitored'
for mode in map integer struct runtime; do
    result='"café"'
    guard=matched
    if [[ $mode == integer ]]; then result=123; guard=unmatched; fi
    check_clean map-dot-main map-dot NativeMapDot.main "$receiver$result"$'\n' "$mode" café
    check_clean map-dot-rescue map-dot NativeMapDot.rescued "$receiver$result"$'\n' "$mode" café
    check_clean map-dot-catch map-dot NativeMapDot.caught "$receiver$result"$'\n' "$mode" café
    check_clean map-dot-monitor map-dot "$monitor" "$receiver$result"$'\nnormal\n' "$mode" café
    check_clean map-dot-guard map-dot NativeMapDot.guarded "$guard"$'\n' "$mode" café
done

dot_line=$(awk '/record\(mode, value\)\.text/ { print NR }' "$sources/map-dot.ex")
update_line=$(awk '/%\{map \| text: value\}/ { print NR }' "$sources/map-dot.ex")
dot_caller=$(awk '/spawn_monitor\(fn -> IO.inspect\(read/ { print NR }' "$sources/map-dot.ex")
[[ -n $dot_line && -n $update_line && -n $dot_caller ]] || die 'missing field failure lines'
for mode in absent empty runtime-missing invalid update; do
    line=$dot_line
    case $mode in
        absent) term='%{status: :missing}' ;;
        empty) term='%{}' ;;
        runtime-missing) term='%{other: "café"}' ;;
        invalid) term='{:invalid, "café"}' ;;
        update) term=nil; line=$update_line ;;
    esac
    if [[ $mode == invalid ]]; then
        class=BadMapError
        exception="%BadMapError{term: $term}"
        printf -v message 'expected a map, got:\n\n    %s\n' "$term"
        reason="{:badmap, $term}"
    else
        class=KeyError
        exception="%KeyError{key: :text, term: $term, message: nil}"
        if [[ $mode == update ]]; then
            message='key :text not found'
            reason='{:badkey, :text}'
        else
            printf -v message 'key :text not found in:\n\n    %s\n' "$term"
            reason="{:badkey, :text, $term}"
        fi
    fi
    error="** ($class) $message"$'\n'
    places="    $sources/map-dot.ex:$line: NativeMapDot.read/2"$'\n'
    places+="    $sources/map-dot.ex:$dot_caller: anonymous fn/2 in NativeMapDot.monitored/0"$'\n'
    check_failure map-dot-main map-dot NativeMapDot.main "$receiver" "$error" "$mode" café
    check_clean map-dot-rescue map-dot NativeMapDot.rescued "$receiver$exception"$'\n'"$message"$'\n' "$mode" café
    check_clean map-dot-catch map-dot NativeMapDot.caught "$receiver$reason"$'\n' "$mode" café
    check map-dot-monitor map-dot "$monitor" "$receiver$reason"$'\n'"$line"$'\n' "$mode" café
    expect_bytes beam.err ''
    expect_bytes "$stderr" "$error$places"
    if [[ $mode != update ]]; then
        check_clean map-dot-guard map-dot NativeMapDot.guarded $'unmatched\n' "$mode" café
    fi
done

printf 'Ordered matches, with, guards, booleans, and bindings passed\n'
