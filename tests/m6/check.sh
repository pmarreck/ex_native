#!/usr/bin/env bash
# shellcheck disable=SC2016
set -uo pipefail

# shellcheck source=tests/cli-helpers.sh
source "$1" || exit
sources=$2
paths=$3
event_index=$4
setup comprehensions

artifact() {
    jq -er --arg name "$1" --arg field "$2" '.[$name][$field]' "$paths"
}

reference() {
    local status=$1 fixture=$2 entry=$3
    shift 3
    if [[ $fixture != /* ]]; then fixture=$sources/$fixture.ex; fi
    run "$status" elixir -r "$fixture" -e "$entry()" -- "$@"
}

starts_with_error() {
    local error=$1 actual
    actual=$(cat "$stderr"; printf '.') || exit
    [[ $actual == "$error"* ]] || { cat "$stderr" >&2; die 'unexpected error prefix'; }
}

check() {
    local app=$1 fixture=$2 entry=$3 expected_output=$4 executable
    shift 4
    reference 0 "$fixture" "$entry" "$@"
    expect_bytes "$stdout" "$expected_output"
    executable=$(artifact "$app" executable) || exit
    run 0 "$executable" "$@"
    expect_bytes "$stdout" "$expected_output"
}

failure() {
    local app=$1 fixture=$2 entry=$3 expected_output=$4 error=$5 executable
    shift 5
    reference 1 "$fixture" "$entry" "$@"
    expect_bytes "$stdout" "$expected_output"
    starts_with_error "$error"
    executable=$(artifact "$app" executable) || exit
    run 1 "$executable" "$@"
    expect_bytes "$stdout" "$expected_output"
    starts_with_error "$error"
}

diagnostic() {
    local fixture=$1 entry=$2 code=$3 detail=$4
    run 1 exn check "$sources/$fixture.ex" --native --entry "$entry/0" --diagnostics json
    tail -n 1 "$stderr" | jq -e --arg code "$code" --arg detail "$detail" '
        ($code == "" or .code == $code) and (.message | contains($detail))
    ' >/dev/null || { cat "$stderr" >&2; die "wrong compile diagnostic for $entry"; }
}

check event-index "$event_index" ExNativeEventIndex.main $'3\ninteger\nfloat\ntext\n'
check event-index "$event_index" ExNativeEventIndex.main $'1\nmissing\nfloat\nmissing\n' real:one
check event-index "$event_index" ExNativeEventIndex.main $'2\ninteger\nmissing\ntext\n' int:1 int:+1 int:oops text:label ignored
check event-index "$event_index" ExNativeEventIndex.main $'0\nmissing\nmissing\nmissing\n' text: int: ignored
check event-index "$event_index" ExNativeEventIndex.main $'4\nmissing\nfloat\ntext\n' \
    int:9223372036854775808 int:09223372036854775808 text:λ text:label real:one

for value in 0 2; do
    args=()
    if ((value)); then args=(one two); fi
    check enum-map collectable NativeCustomCollection.mapping \
        $'source\nmapper\na\nb\nprefix:a\nprefix:b\nmapper\ntrue\ntrue\ntrue\nchoose source\nright branch\ntrue\n'"$value"$'\n' "${args[@]}"
done

prefix=$'source\nseed\nreducer\ntrue\nseed\nreducer\ntrue\n3\ntrue\nseed\nreducer\nchoose source\nright branch\ntrue\n'
check enum-reduce collectable NativeCustomCollection.reducing "$prefix"$'empty\n'
check enum-reduce collectable NativeCustomCollection.reducing "$prefix"$'two\n' one two
prefix=$'source\npredicate\na\nb\ntrue\npredicate\ntrue\ntrue\ntrue\npredicate\nchoose source\nright branch\na\nb\ntrue\n'
check enum-filter collectable NativeCustomCollection.filtering "$prefix"$'\n'
check enum-filter collectable NativeCustomCollection.filtering "$prefix"$'this|also\n' this skip also
prefix=$'source\nmapper\na\nb\nok\nmapper\nok\n3\n2\n1\nok\n'
suffix=$'ok\n+---+---+---+\ntrue\nsource\nmapper\na\nb\nseparator\nprefix:a|prefix:b\n'
check enum-each collectable NativeCustomCollection.each "$prefix$suffix"
check enum-each collectable NativeCustomCollection.each "$prefix"$'one\ntwo\n'"$suffix" one two
prefix=$'index source\nindex predicate\nskip\nhit\n1\nindex predicate\n\n'
check enum-find-index collectable NativeCustomCollection.finding_index "$prefix"$'\n2\n'
check enum-find-index collectable NativeCustomCollection.finding_index "$prefix"$'0\n2\n' hit later
check enum-find-index collectable NativeCustomCollection.finding_index "$prefix"$'1\n2\n' skip hit later
prefix=$'index source\nindex predicate\nskip\nhit\nnever\ntrue\nindex predicate\ntrue\n'
check enum-split-with collectable NativeCustomCollection.partitioning "$prefix"$'\n\n'
check enum-split-with collectable NativeCustomCollection.partitioning "$prefix"$'hit|hit\nbefore|later\n' before hit later hit
check list-layouts collectable NativeCustomCollection.list_layouts $'true\n\n0\n0\n'
check list-layouts collectable NativeCustomCollection.list_layouts $'2\n0\n5\n12\n10\n15\ntrue\n2\n3\n0\n' integers
check list-layouts collectable NativeCustomCollection.list_layouts $'two\nfive\nlater\ntrue\n1\n0\n3\n' two five later
prefix=$'source\nmapper\na\nb\nprefix:aprefix:b\nmapper\ntrue\n'
suffix=$'\ntrue\nchoose source\nright branch\nyz\nfirst\nstop\ncaught mapper\n'
check enum-map-join collectable NativeCustomCollection.joining "$prefix$suffix"
check enum-map-join collectable NativeCustomCollection.joining "${prefix}onetwo$suffix" one '' two
check enum-string-join string-join NativeStringJoin.main $'\n'
check enum-string-join string-join NativeStringJoin.main $'one|two\n' one two
check enum-string-join string-join NativeStringJoin.main $'ok|2\n' mixed
check enum-string-join string-join NativeStringJoin.main $'ok||binary|1267650600228229401496703205376|1.5|café\n' scalar 1267650600228229401496703205376
check enum-string-join string-join NativeStringJoin.main $'map a\nmap b\nstringify\nstringify\nab\nseparator\n3-ready\n' effects
check enum-string-join string-join NativeStringJoin.main $'enumerable\nseparator\nmapper\nmap a\nstringify\nmap b\nstringify\na-b\n' map-join full
check enum-string-join string-join NativeStringJoin.main $'enumerable\nseparator\nmapper\n\n' map-join empty

prefix=$'2\n5\n5\ntrue\n'
suffix=$'true\ntrue\ndone\ntrue\ntrue\n'
check comprehensions comprehensions NativeComprehensions.main "$prefix"$'0\nempty\n'"$suffix"
check comprehensions comprehensions NativeComprehensions.main "$prefix"$'1\nyes\n'"$suffix" skip yes
check comprehensions comprehensions NativeComprehensions.main "$prefix"$'2\nother\n'"$suffix" same same other last
check wide-ranges comprehensions NativeComprehensions.wide_ranges $'true\ntrue\ntrue\ntrue\ntrue\n'
check binary-generators binary-generators NativeBinaryGenerators.main $'true\ntrue\ntrue\ntrue\ntrue\n'
check binary-generators binary-generators NativeBinaryGenerators.main $'false\ntrue\ntrue\ntrue\ntrue\n' B0z
check binary-generators binary-generators NativeBinaryGenerators.main $'false\ntrue\ntrue\ntrue\ntrue\n' ''
check map-generators comprehensions NativeComprehensions.maps $'map input\ntrue\n30\ntrue\ntrue\ntrue\n'
reference 1 comprehensions NativeComprehensions.tagged_map
expect_bytes "$stdout" ''
starts_with_error '** (Protocol.UndefinedError) protocol Enumerable not implemented for :missing_enumerable'
diagnostic comprehensions NativeComprehensions.tagged_map EXN-PROTOCOL __struct__

check dynamic-generators dynamic-generators NativeDynamicGenerators.main $'true\ntrue\ntrue\ntrue\ntrue\n'
check external-width dynamic-generators NativeDynamicGenerators.external_width $'2\n13\n5\n0\n' 4
check external-width dynamic-generators NativeDynamicGenerators.external_width $'2\n26\n23\n0\n' 5
check external-width dynamic-generators NativeDynamicGenerators.external_width $'11\n1\n1\n0\n1\n0\n1\n0\n1\n1\n1\n1\n1\n1\n' 1
for width in -1 12 1208925819614629174706176; do
    check external-width dynamic-generators NativeDynamicGenerators.external_width $'0\n0\n' "$width"
done
executable=$(artifact external-width executable) || exit
run 1 "$executable" 0
expect_bytes "$stdout" ''
starts_with_error $'** (ArgumentError) native binary generator matched a zero-width frame\n'

check reductions reductions NativeReductions.main $'initialize\n1\n3\nlater clause\n9\ninitialize\n1\npayload\ninitialize\n4\n'
failure reduce-mismatch reductions NativeReductions.mismatch $'before\n' \
    $'** (CaseClauseError) no case clause matching:\n\n    0\n\n'
prefix=$'words\nseed\n'
check reduce-layouts reductions NativeReductions.layouts "$prefix"$'unset\n'
check reduce-layouts reductions NativeReductions.layouts "$prefix"$'first\none\n' one
check reduce-layouts reductions NativeReductions.layouts "$prefix"$'first\nsecond\none\ntwo\n' one two
check reduce-layouts reductions NativeReductions.layouts "$prefix"$'first\nsecond\nlater\none\nthree\n' one two three
diagnostic reductions NativeReductions.unbounded_layout EXN-LIMIT 'did not stabilize'

expected_output=$'yielded\nyielded\nyielded\nyielded\nyielded\nyielded\ntrue\ntrue\ntrue\ntrue\n1\ntrue\ntrue\n'
check unique options NativeCollectionOptions.unique "$expected_output"
check unique options NativeCollectionOptions.unique "$expected_output" xyz
check into options NativeCollectionOptions.into \
    $'binary seed\nwords\nyielded\nyielded\nyielded\nyielded\nprefix BAC\nmap seed\ntrue\ntrue\nbinary seed\ntrue\nlist seed\ntrue\n'
check into-bits options NativeCollectionOptions.bits $'true\ntrue\ntrue\n6\ntrue\ntrue\n'
check filter-bindings filters NativeFilterBindings.main $'true\ntrue\n1\n2\n3\ntrue\ntrue\n'
failure filter-mismatch filters NativeFilterBindings.mismatch $'before\n' \
    $'** (MatchError) no match of right hand side value:\n\n    :bad\n\n'

check custom-collectable collectable NativeCustomCollection.main $'seed\ninto\nsource\nyield\na\nyield\nb\nyield\ndone\nb\n'
failure custom-collectable collectable NativeCustomCollection.main \
    $'seed\ninto\nsource\nyield\na\nyield\nhalt\ninitial\ninitial\n' $'** (RuntimeError) body failed\n' body-error
failure custom-collectable collectable NativeCustomCollection.main \
    $'seed\ninto\nsource\nyield\na\nyield\nhalt\nhalt-error\nhalt-error\n' $'** (RuntimeError) halt failed\n' halt-error
failure custom-collectable collectable NativeCustomCollection.main \
    $'seed\ninto\nsource\nyield\ndone-error\ndone\n' $'** (RuntimeError) done failed\n' done-error
check custom-empty collectable NativeCustomCollection.empty $'seed\ninto\ndone\ninitial\n'
check custom-enumerable collectable NativeCustomCollection.enumerable \
    $'wrapper\nreduce\nitems\nx\ny\n2\nseed\ninto\nwrapper\nreduce\nitems\nc\ndone\nc\nwrapper\nreduce\nitems\n0\nrange\n2\n2\nwrapper\nreduce seed\nreduce\nitems\ns\n'
check enumerable-completion collectable NativeCustomCollection.post_effect $'value\nafter reduce\n'
check enumerable-completion collectable NativeCustomCollection.post_effect $'empty complete\n' empty
check enumerable-completion collectable NativeCustomCollection.post_effect $'skip complete\n' skip
failure enumerable-completion collectable NativeCustomCollection.post_effect '' $'** (RuntimeError) body failed\n' error
check enumerable-completion collectable NativeCustomCollection.post_effect $'1\n2\nreduce complete\n3\n' reduce
check enumerable-completion collectable NativeCustomCollection.post_effect $'inner a\ninner b\naabb\n' flat
check guarded-enumerable collectable NativeCustomCollection.guarded_enum $'guarded clause\na\nb\n2\n' left
check guarded-enumerable collectable NativeCustomCollection.guarded_enum $'choose source\nright branch\nc\n1\n' right
check guarded-enumerable collectable NativeCustomCollection.guarded_enum $'choose source\nconditional branch\nc\n1\n' again
check guarded-enumerable collectable NativeCustomCollection.guarded_enum $'choose source\nfallback branch\na\nb\n2\n' other
error='** (FunctionClauseError) no function clause matching in Enumerable.NativeGuardedSource.reduce/3'
reference 1 collectable NativeCustomCollection.guarded_enum missing
expect_bytes "$stdout" ''
starts_with_error "$error"$'    \n'
executable=$(artifact guarded-enumerable executable) || exit
run 1 "$executable" missing
expect_bytes "$stdout" ''
starts_with_error "$error"$'\n'
check enumerable-cleanup collectable NativeCustomCollection.enumerable_cleanup $'into\nreduce\nacquire\nyield\nitem\ncleanup\ndone\nitem\n' ok
check enumerable-cleanup collectable NativeCustomCollection.enumerable_cleanup $'into\nreduce\nacquire\ncleanup\ndone\ninitial\n' empty
failure enumerable-cleanup collectable NativeCustomCollection.enumerable_cleanup $'into\nreduce\nhalt\ninitial\ninitial\n' \
    $'** (RuntimeError) before failed\n' before-error
failure enumerable-cleanup collectable NativeCustomCollection.enumerable_cleanup $'into\nreduce\nacquire\ncleanup\nhalt\ninitial\ninitial\n' \
    $'** (RuntimeError) source failed\n' source-error
failure enumerable-cleanup collectable NativeCustomCollection.enumerable_cleanup $'into\nreduce\nacquire\nyield\ncleanup\nhalt\ninitial\ninitial\n' \
    $'** (RuntimeError) body failed\n' body-error
failure enumerable-cleanup collectable NativeCustomCollection.enumerable_cleanup $'into\nreduce\nacquire\nyield\nitem\ncleanup\nhalt\ninitial\ninitial\n' \
    $'** (RuntimeError) cleanup failed\n' cleanup-error
failure enumerable-cleanup collectable NativeCustomCollection.enumerable_cleanup $'into\nreduce\nacquire\nyield\ncleanup\nhalt\ninitial\ninitial\n' \
    $'** (RuntimeError) cleanup failed\n' double-error
check delegated-enumerable collectable NativeCustomCollection.delegated_enum $'selected delegate\nremote delegate\nprivate delegate\nfirst\nsecond\n' take
check delegated-enumerable collectable NativeCustomCollection.delegated_enum $'direct delegate\nfirst\nsecond\n' direct
check protocol-delegate protocol-delegate NativeProtocolDelegate.main $'protocol\nforward\n2\n4\ncleanup\n6\n' list
check protocol-delegate protocol-delegate NativeProtocolDelegate.main $'protocol\nforward\n3\n2\n1\ncleanup\n6\n' range
check protocol-delegate protocol-delegate NativeProtocolDelegate.main $'protocol\nforward\ncleanup\n0\n' empty
check protocol-delegate protocol-delegate NativeProtocolDelegate.main $'protocol\nforward\n2\ncleanup\nreducer failed\n' error
reference 1 protocol-delegate NativeProtocolDelegate.unsupported
expect_bytes "$stdout" $'protocol\nforward\ncleanup\n'
starts_with_error $'** (Protocol.UndefinedError) protocol Enumerable not implemented for Atom\n\nGot value:\n\n    :invalid\n'
diagnostic protocol-delegate NativeProtocolDelegate.unsupported EXN-PROTOCOL 'delegated Enumerable reducer received an incompatible source type'
diagnostic collectable NativeCustomCollection.result_read EXN-PROTOCOL 'requires Enum.reduce/3'
check changing-collector collectable NativeCustomCollection.changing_collector $'first\nsecond\nnext\nthree\n' all
check changing-collector collectable NativeCustomCollection.changing_collector $'empty\n' empty
failure changing-collector collectable NativeCustomCollection.changing_collector $'first\nhalt initial\n' \
    $'** (RuntimeError) collector body failed\n' failure
diagnostic collectable NativeCustomCollection.growing_collector EXN-LIMIT 'custom collector accumulator layouts'
tail -n 1 "$stderr" | jq -e --arg file "$sources/collectable.ex" '.span.file == $file' >/dev/null ||
    die 'wrong collector diagnostic source'

string_split() { check string-split string-split NativeStringSplit.main "$@"; }
string_split $'4\n<<255>>\n<<3>>\n""\n""\n' binary
string_split $'2\n""\n""\n' '' ''
string_split $'1\n""\n' '' x
string_split $'0\n' one '' ''
string_split $'1\n"a<b"\n' one 'a<b' '<'
string_split $'3\n"a"\n"b"\n" c  "\n' trim ' a  b  c  ' ' '
string_split $'2\n""\n"a||b"\n' first '|a||b' '|'
string_split $'4\n"1"\n"2"\n""\n"3"\n' huge '1|2||3'
string_split $'source\npattern\n2\n"left"\n"right:rest"\n' effects left:right:rest :
string_split $'3\n""\n"abc"\n""\n' abababcabab abab
string_split $'3\n""\n""\n"a"\n' aaaaa aa
string_split $'5\n""\n"é"\n"👩\\u200D🔬"\n"\\r\\n"\n""\n' $'é👩‍🔬\r\n' ''
check string-split-literal string-split NativeStringSplit.literal $'2\n"left"\n"tag<tail"\n' 'left<tag<tail'

regex_split() { check regex-split regex-split NativeRegexSplit.main "$@"; }
regex_split $'1\n""\n' default '' ''
regex_split $'0\n' trim '' ''
regex_split $'2\n""\n""\n' default a a
regex_split $'6\n""\n"a"\n""\n""\n"b"\n""\n' default ' ' ' a   b '
regex_split $'3\n"a"\n"b"\n"   c   "\n' trim ' ' ' a   b    c   '
regex_split $'2\n"tag"\n"id=\\"v\\" x=\\"y\\""\n' parts '\s+' 'tag   id="v" x="y"'
regex_split $'2\n""\n"ab"\n' parts '' ab
regex_split $'4\n""\n""\n"b"\n""\n' default '(?:|a)' ab
regex_split $'4\n""\n"b"\n"b"\n""\n' default 'a*' baab
regex_split $'3\n"abc"\n"z"\n"z"\n' default '(?=z)' abczz
regex_split $'5\n""\n"\\r\\n"\n"b"\n"\\r\\n"\n""\n' default '(*CRLF)a*' $'\r\nb\r\n'
regex_split $'7\n""\n"c"\n"a"\n"f"\n"é"\n"🙂"\n""\n' unicode '' 'café🙂'
regex_split $'4\n"x"\n""\n""\n"y"\n' unicode '(?=é)|é' xééy
regex_split $'1\n"unmatched"\n' default -- unmatched

regex_scan() { check regex-scan regex-scan NativeRegexScan.main "$@"; }
regex_scan $'3\nrow\n"ab"\nrow\n"bc"\nrow\n"cd"\n' plain 'ab|bc|cd' abbccd
regex_scan $'2\nrow\n""\nrow\n""\n' plain '^|$' abc
regex_scan $'0\n' plain not abc
regex_scan $'3\nrow\nrow\n"a"\nrow\n' groups '(a)?b' 'b ab b'
regex_scan $'2\nrow\nrow\n' groups b 'b b'
regex_scan $'0\n' all-names b 'b b'
regex_scan $'3\nrow\n""\nrow\n"a"\nrow\n""\n' all-names '(?<word>a)?b' 'b ab b'
regex_scan $'3\nrow\n""\n""\nrow\n""\n"a"\nrow\n""\n""\n' selected '(?<word>a)?b' 'b ab b'
regex_scan $'0\n' none b 'b b'
regex_scan $'2\n0\n1\n9\n3\n' indices '=+' '=ü†ƒ8===' 0
regex_scan $'1\n9\n3\n' indices '=+' '=ü†ƒ8===' 1
regex_scan $'0\n' indices '=+' '=ü†ƒ8===' 100
regex_scan $'6\n0\n0\n1\n0\n2\n0\n3\n0\n5\n0\n9\n0\n' indices '' 'café🙂' 0
failure regex-scan regex-scan NativeRegexScan.main '' \
    $'** (ArgumentError) errors were found at the given arguments:\n\n  * 3rd argument: invalid options' indices '=+' '=ü†ƒ8===' -1
failure regex-scan regex-scan NativeRegexScan.main '' \
    '** (ArgumentError) argument error' indices '=+' '=ü†ƒ8===' 2

map_new() { check map-new regex-scan NativeMapBuild.main "$@"; }
map_new $'callback\nfirst\nlast\n1\nlast\n' list first last
map_new $'callback\n0\n\n' list
map_new $'callback\ntrue\n' empty
map_new $'4\n3\n' range
map_new $'integer\nfloat\n' exact
map_new $'2\nlate\ncafé\n' attributes 'id="early" label="café" id="late"'
map_new $'0\n\n\n' attributes ''

binary_prefix() { check binary-prefix binary-prefix NativePrefix.main "$@"; }
binary_prefix $'true\n' starts abc ab
binary_prefix $'false\n' starts abc abcd
binary_prefix $'true\n' starts '' ''
binary_prefix $'true\n' starts é e
binary_prefix $'true\n' list abc no ab
binary_prefix $'false\n' list abc
binary_prefix $'true\n' list '' ''
binary_prefix $'false\n' dynamic abc none
binary_prefix $'true\n' dynamic abc ab
binary_prefix $'"zabc"\n' replace abcabc abc z
binary_prefix $'""\n' replace abc abc ''
binary_prefix $'"prefix-abc"\n' replace abc '' prefix-
binary_prefix $'"abc"\n' replace abc x unseen
binary_prefix $'"á!"\n' replace 'é!' e a
binary_prefix $'true\n<<128>>\n' binary
binary_prefix $'subject\nprefix\nreplacement\nabc\n' effects
check binary-prefix-literal binary-prefix NativePrefix.literal $'true\nfalse\n'

repeat_items() {
    local i count=$1
    items=''
    for ((i=0; i<count; i++)); do items+=$'item\n'; done
}
for mode in range list empty; do
    for word in café fail; do
        case $mode in
            range) start=$'range source\n'; document=$'[9, 7, 5]\n'; count=3 ;;
            list) start=$'list source\n'; printf -v document '["%s", "last"]\n' "$word"; count=2 ;;
            empty) start=$'empty list\n'; document=$'[]\n'; count=0 ;;
        esac
        repeat_items "$count"
        one=$start$items$'cleanup\n'$document
        final=$start$items$'cleanup\n'$count$'\n'
        if [[ $word == fail ]] && ((count > 0)); then final=$start$'cleanup\n:failed\n'; fi
        check mixed-enumerable mixed-enumerable NativeMixedEnumerable.main "$one$one$final" "$mode" "$word"
    done
done
diagnostic invalid-delegate NativeInvalidDelegate.main '' 'delegated Enumerable reducer received an incompatible source type'

prefix=$'source\ninitial\n'
enum_result() {
    check enumerable-result enumerable-result NativeEnumerableResult.main "$prefix$2" "$1" café
}
enum_result plain $'1\n2\n{:pair, 1, 2}\n'
enum_result list $'1\n2\ncafé\n{:done, {:pair, 1, 2}}\n{:pair, 1, 2}\n'
enum_result range $'2\n1\ncafé\n{:done, {:pair, 2, 1}}\n{:pair, 2, 1}\n'
enum_result empty $'café\n{:done, :seed}\n:seed\n'
enum_result fail $'reducer rejected an item\n'
for_result() {
    check for-enumerable-result enumerable-result NativeEnumerableResult.comprehension "$prefix$2" "$1" café
}
for_result plain $'{:picked, 1}\n'
for_result list $'café\n{:done, {:picked, 1}}\n{:picked, 1}\n'
for_result range $'café\n{:done, {:picked, 1}}\n{:picked, 1}\n'
for_result empty $'café\n{:done, :seed}\n:seed\n'
diagnostic enumerable-result NativeEnumerableResult.unsupported EXN-PROTOCOL 'requires Enum.reduce/3'
enum_transform() {
    check enumerable-transform enumerable-transform NativeEnumerableTransform.main "$transform_prefix$2" "$1" café
}

transform_prefix=$'source\nseed\nreducer\n'
enum_transform plain $'1\n2\n{:pair, 1, 2}\n'
completed_list=$'delegate\nacquire\n1\n2\nfinish\n{:done, {:pair, 1, 2}}\ncleanup\n'
enum_transform list "$completed_list"$'{:transformed, {:pair, 1, 2}, "café"}\n'
enum_transform halted-result "$completed_list"$'{:transformed, {:pair, 1, 2}, "café"}\n'
enum_transform range $'delegate\n2\n1\nfinish\n{:done, {:pair, 2, 1}}\ncleanup\n{:transformed, {:pair, 2, 1}, "café"}\n'
enum_transform empty $'delegate\nacquire\nfinish\n{:done, :seed}\ncleanup\n{:transformed, :seed, "café"}\n'
enum_transform source-error $'delegate\nacquire\ncleanup\nsource failed\n'
enum_transform callback-error $'delegate\nacquire\n1\ncleanup\ncallback failed\n'
enum_transform finish-error "$completed_list"$'finish failed\n'
enum_transform cleanup-error "$completed_list"$'cleanup failed\n'
enum_transform double-error "$completed_list"$'cleanup failed\n'
diagnostic enumerable-transform NativeEnumerableTransform.unsupported EXN-PROTOCOL 'transforms its delegated reduction result and requires Enum.reduce/3'

enum_take() {
    check enumerable-take enumerable-take NativeEnumerableTake.main "$3" "$1" "$2"
}

take_list=$'argument\nsetup\nacquire\ncomplete\n'
take_range=$'argument\nsetup\ncomplete\n'
taken_one="$take_list"$'{:halted, {["a"], 0}}\ncleanup\n'
enum_take one list "$taken_one"$'["a"]\n'
enum_take two list "$take_list"$'{:halted, {["b", "a"], 0}}\ncleanup\n["a", "b"]\n'
enum_take four list "$take_list"$'{:done, {["b", "a"], 2}}\ncleanup\n["a", "b"]\n'
enum_take wide list "$take_list"$'{:done, {["b", "a"], 9223372036854775805}}\ncleanup\n["a", "b"]\n'
enum_take one range "$take_range"$'{:halted, {[3], 0}}\ncleanup\n[3]\n'
enum_take four range "$take_range"$'{:done, {[1, 2, 3], 1}}\ncleanup\n[3, 2, 1]\n'
enum_take one wide-range "$take_range"$'{:halted, {[1], 0}}\ncleanup\n[1]\n'
enum_take one empty "$take_list"$'{:done, {[], 1}}\ncleanup\n[]\n'
enum_take zero list $'argument\n[]\n'
enum_take zero argument-error $'argument\nargument failed\n'
enum_take one setup-error $'argument\nsetup\nsetup failed\n'
enum_take one source-error $'argument\nsetup\nacquire\ncleanup\nsource failed\n'
enum_take one finish-error "$taken_one"$'finish failed\n'
enum_take one cleanup-error "$taken_one"$'cleanup failed\n'
enum_take one double-error "$taken_one"$'cleanup failed\n'
reference 0 enumerable-take NativeEnumerableTake.negative
expect_bytes "$stdout" $'argument\nslice\nsetup\nacquire\ncomplete\n{:done, {["b", "a"], 2}}\ncleanup\n["b"]\n'
diagnostic enumerable-take NativeEnumerableTake.negative EXN-PROTOCOL 'must return {:ok, size, callback} with one nonnegative literal size'

enum_slice() {
    check enumerable-slice enumerable-slice NativeEnumerableSlice.main "$3" "$1" "$2" café
}

slice_prefix=$'argument\nslice\ncallback prepared\n'
enum_slice last ok "$slice_prefix"$'callback 2 1 1\n["café"]\n'
enum_slice two ok "$slice_prefix"$'callback 1 2 1\n["second", "café"]\n'
for amount in exact clamp min; do
    enum_slice "$amount" ok "$slice_prefix"$'callback 0 3 1\n["first", "second", "café"]\n'
done
enum_slice empty ok $'argument\nempty slice\nempty callback prepared\n[]\n'
enum_slice last argument-error $'argument\nargument failed\n'
enum_slice last slice-error $'argument\nslice\nslice failed\n'
enum_slice last callback-error "$slice_prefix"$'callback 2 1 1\ncallback failed\n'

runtime_slice() {
    local expected=$1
    shift
    check enumerable-runtime-slice enumerable-runtime-slice NativeEnumerableRuntimeSlice.main "$expected" "$@"
}

runtime_slice "$slice_prefix"$'callback 2 1 1\n["café"]\n' last ok first second café
runtime_slice "$slice_prefix"$'callback 1 2 1\n["second", "café"]\n' two ok first second café
runtime_slice "$slice_prefix"$'callback 0 1 1\n["café"]\n' two ok café
runtime_slice "$slice_prefix"$'callback 0 2 1\n["first", "café"]\n' clamp ok first café
runtime_slice "$slice_prefix"$'callback 0 2 1\n["first", "café"]\n' min ok first café
runtime_slice "$slice_prefix"$'[]\n' last ok
runtime_slice "$slice_prefix"$'[]\n' min callback-error
runtime_slice $'argument\nargument failed\n' last argument-error café
runtime_slice $'argument\nslice\nslice failed\n' last slice-error café
runtime_slice "$slice_prefix"$'callback 1 1 1\ncallback failed\n' last callback-error first café

source_reduction() {
    local expected=$1
    shift
    check source-enumerable-reduce source-enumerable-reduce NativeOwnReductionProbe.main "$expected" "$@"
}

source_reduction_prefix=$'source\nseed\ncallback prepared\nprotocol\n'
source_reduction "$source_reduction_prefix"$'0\n' normal
source_reduction "$source_reduction_prefix"$'aa\ncallback\nb\ncallback\ncafé\ncallback\n8\n' normal aa b café
source_reduction "$source_reduction_prefix"$'aa\ncallback\n2\n' normal aa stop later
source_reduction "$source_reduction_prefix"$'aa\ncallback\nfail\ncallback\nreducer failed\n' error aa fail later

source_comprehension() {
    local expected=$1
    shift
    check source-enumerable-for source-enumerable-reduce NativeOwnReductionProbe.comprehension "$expected" "$@"
}

source_for_prefix=$'prefix\nsource\nprotocol\n'
source_comprehension "$source_for_prefix"$'[]\n' normal
source_comprehension "$source_for_prefix"$'aa\nbody:aa\nb\nbody:b\ncafé\nbody:café\n["a:aa", "a:b", "a:café"]\n' normal aa b café
source_comprehension "$source_for_prefix"$'aa\nbody:aa\n["a:aa"]\n' normal aa stop later
source_comprehension "$source_for_prefix"$'aa\nbody:aa\nfail\nbody:fail\nbody failed\n' error aa fail later
check source-enumerable-for-builtins source-enumerable-reduce NativeOwnReductionProbe.comprehension_builtins \
    $'["aa", "café"]\n[1, 2]\n' aa café
check source-enumerable-range-shadow source-enumerable-range-shadow NativeSourceEnumerableRange.main \
    $'[1, 2]\n2\n{:done, ["shadowed"]}\n'

enum_list_slice() {
    check enumerable-list-slice enumerable-slice NativeEnumerableSlice.list_callback "$3" "$1" "$2" café
}

list_slice_prefix=$'list argument\nlist slice\nlist callback prepared\nlist callback\n'
enum_list_slice last ok "$list_slice_prefix"$'["café"]\n'
enum_list_slice two ok "$list_slice_prefix"$'["second", "café"]\n'
enum_list_slice clamp ok "$list_slice_prefix"$'["first", "second", "café"]\n'
enum_list_slice last argv-mixed "$list_slice_prefix"$'["café"]\n'
argv_slice_prefix=$'list slice\nlist callback prepared\nlist callback\n'
enum_list_slice argv ok "$argv_slice_prefix"$'["café"]\n'
check enumerable-list-slice enumerable-slice NativeEnumerableSlice.list_callback "$argv_slice_prefix"$'["tail"]\n' argv-tail ok café tail
enum_list_slice empty ok $'list argument\nempty list slice\nempty list callback prepared\n[]\n'
enum_list_slice last argument-error $'list argument\nlist argument failed\n'
enum_list_slice last slice-error $'list argument\nlist slice\nlist slice failed\n'
enum_list_slice last callback-error "$list_slice_prefix"$'list callback failed\n'

slice_clause_details() {
    awk '
        /The following arguments were given to Enum.drop_exact/ { details = 1 }
        details { sub(/[[:blank:]]+$/, ""); print }
        /^ +defp drop_exact\(-\[/ { exit }
    ' "$stderr"
}

error='** (FunctionClauseError) no function clause matching in Enum.drop_exact/2'
executable=$(artifact enumerable-list-slice executable) || exit
for mode in short missing; do
    reference 1 enumerable-slice NativeEnumerableSlice.list_callback last "$mode" café
    expect_bytes "$stdout" "$list_slice_prefix"
    starts_with_error "$error"
    details=$(slice_clause_details) || exit
    [[ -n $details ]] || die 'missing Elixir slice clause details'
    run 1 "$executable" last "$mode" café
    expect_bytes "$stdout" "$list_slice_prefix"
    starts_with_error "$error"
    [[ $(slice_clause_details) == "$details" ]] || { cat "$stderr" >&2; die 'wrong slice clause details'; }
done

for policy in always success; do
    for mode in range list empty; do
        for word in café fail; do
            case $mode in
                range) document=$'[7, 5, 3]\n'; count=3 ;;
                list) printf -v document '["%s", "end"]\n' "$word"; count=2 ;;
                empty) document=$'[]\n'; count=0 ;;
            esac
            prefix="$mode input"$'\n'
            finish=''
            case $mode:$policy in
                range:always) finish="range cleanup $word"$'\n' ;;
                empty:always) finish=$'empty cleanup\n' ;;
                range:success) finish="range completion $word"$'\n' ;;
            esac
            repeat_items "$count"
            mapped=$prefix$items$finish$document
            reduced=$prefix$items$finish$count$'\n'
            if [[ $word == fail ]] && ((count > 0)); then
                if [[ $policy == success ]]; then finish=''; fi
                reduced=$prefix$finish$':failed\n'
            fi
            check enumerable-branches enumerable-branches NativeEnumerableBranches.main "$mapped$mapped$reduced" "$policy" "$mode" "$word"
        done
    done
done

mixed_cleanup() {
    local mode=$1 item=$2 prefix=$3 document=$4 count=$5
    check enumerable-mixed-cleanup enumerable-mixed-cleanup NativeMixedCleanupEntry.main \
        "$prefix$document$prefix$document$prefix$count" "$mode" "$item"
}
mixed_cleanup always item $'range input\n3\n2\n1\nalways completion\n' $'[3, 2, 1]\n' $'3\n'
mixed_cleanup always 'input failure' $'range input\nalways completion\n' $'failed\n' $'failed\n'
mixed_cleanup always 'callback failure' $'range input\n3\nalways completion\n' $'failed\n' $'failed\n'
mixed_cleanup success item $'list input\nitem\nlast\nsuccess completion\n' $'["item", "last"]\n' $'2\n'
mixed_cleanup success 'input failure' $'list input\n' $'failed\n' $'failed\n'
mixed_cleanup success 'callback failure' $'list input\ncallback failure\n' $'failed\n' $'failed\n'
mixed_cleanup empty item $'empty input\n' $'[]\n' $'0\n'
nested_cleanup() {
    local word=$1 output=$2
    check nested-cleanup nested-cleanup NativeNestedCleanupEntry.main "$output$output" "$word"
}
nested_cleanup ok $'source\nfirst\nok\ninner cleanup\nouter cleanup\n["first", "ok"]\n'
nested_cleanup 'source failure' $'source\ninner cleanup\nouter cleanup\nsource failed\n'
nested_cleanup 'callback failure' $'source\nfirst\ninner cleanup\nouter cleanup\ncallback failed\n'
nested_cleanup 'both fail' $'source\nfirst\nboth fail\ninner cleanup\nouter cleanup\nouter failed\n'
scoped_cleanup() {
    local word=$1 output=$2
    check scoped-enumerable scoped-enumerable NativeScopedEnumerableEntry.main "$output$output$output" "$word"
}
scope=$'inner setup\nsource\nfirst\nok\ninner cleanup\nmiddle cleanup\nouter cleanup\n'
list=$'["first", "ok"]\n'
check scoped-enumerable scoped-enumerable NativeScopedEnumerableEntry.main "$scope$list$scope$list$scope"$'"ok"\n' ok
check scoped-enumerable scoped-enumerable NativeScopedEnumerableEntry.main $'bare\n["bare"]\nbare\n["bare"]\nbare\n"bare"\n' bare
scoped_cleanup 'setup failure' $'inner setup\nmiddle cleanup\nouter cleanup\nsetup failed\n'
scoped_cleanup 'source failure' $'inner setup\nsource\ninner cleanup\nmiddle cleanup\nouter cleanup\nsource failed\n'
scoped_cleanup 'callback failure' $'inner setup\nsource\nfirst\ninner cleanup\nmiddle cleanup\nouter cleanup\ncallback failed\n'
scoped_cleanup 'cleanup failure' $'inner setup\nsource\nfirst\ncleanup failure\ninner cleanup\nmiddle cleanup\nouter cleanup\nouter failed\n'
check scoped-result scoped-enumerable NativeScopedResultEntry.main \
    $'{:done, "b"}\nresult cleanup\n"b"\n{:done, "ab"}\nresult cleanup\n"ab"\n'
run 1 exn check "$sources/scoped-enumerable.ex" --native --entry NativeScopedResultEntry.unsupported/0 --diagnostics json
last_diagnostic EXN-PROTOCOL 'Enumerable.NativeScopedResult.reduce/3 observes the native reduction result and requires Enum.reduce/3 or a leading for reduce generator'
while read -r mode tag initial final; do
    prefix="$mode setup"$'\n'
    printf -v result '1\n2\n3\n{:%s, %s}\n' "$tag" "$final"
    check collector-choice collector-choice NativeCollectorChoiceEntry.main "$prefix$result" "$mode" standard
    printf -v result '{:%s, %s}\n' "$tag" "$initial"
    check collector-choice collector-choice NativeCollectorChoiceEntry.main "$prefix$result" "$mode" empty
    printf -v result '1\n2\n%s halt %s\nfailed\n' "$mode" "$initial"
    check collector-choice collector-choice NativeCollectorChoiceEntry.main "$prefix$result" "$mode" fail
done <<'COLLECTORS'
add added 10 16
subtract subtracted 20 14
COLLECTORS

while IFS='|' read -r kind initial result empty done_result; do
    setup=$'destination\n'"$kind setup"$'\n'
    source="$setup"$'source\n'
    previous="$source"$'body a\n'"$kind cont a"$'\nbody b\n'
    complete="$previous$kind cont b"$'\nbody a\n'"$kind done"$'\n'
    halt="$kind halt $initial"$'\n'
    check collector-union collector-union NativeCollectorUnionEntry.main "$complete$result"$'\n' "$kind" ok
    check collector-union collector-union NativeCollectorUnionEntry.main "$source$kind done"$'\n'"$empty"$'\n' "$kind" empty
    check collector-union collector-union NativeCollectorUnionEntry.main "$previous$halt"$'body failed\n' "$kind" body
    check collector-union collector-union NativeCollectorUnionEntry.main "$previous$kind cont b"$'\n'"$halt"$'callback failed\n' "$kind" callback
    check collector-union collector-union NativeCollectorUnionEntry.main $'destination\ndestination failed\n' "$kind" seed
    check collector-union collector-union NativeCollectorUnionEntry.main "$setup"$'setup failed\n' "$kind" setup
    check collector-union collector-union NativeCollectorUnionEntry.main "$source$halt"$'source failed\n' "$kind" source
    check collector-union collector-union NativeCollectorUnionEntry.main "$complete$done_result"$'\n' "$kind" done
    check collector-union collector-union NativeCollectorUnionEntry.main "$previous$halt"$'halt failed\n' "$kind" halt
done <<'COLLECTOR_TYPES'
counter|40|{:counted, 42}|{:counted, 40}|done failed
buffer|start:|"start:ab"|"start:"|"start:ab"
COLLECTOR_TYPES
reference 1 collector-union NativeCollectorUnionEntry.unsupported buffer
expect_bytes "$stdout" ''
starts_with_error '** (Protocol.UndefinedError) protocol Collectable not implemented'
diagnostic collector-union NativeCollectorUnionEntry.unsupported EXN-PROTOCOL 'no native Collectable implementation for NativeUnsupportedCollector'

graph() {
    jq -e "$@" "$report" >/dev/null || { cat "$report" >&2; die "wrong graph for $name"; }
}
require_capabilities() {
    local required
    required=$(printf '%s\n' "$@" | jq -Rsc 'split("\n")[:-1]') || exit
    graph --argjson required "$required" '$required - (.capabilities | keys) == []'
}
reject_capability() {
    graph --arg cap "$1" '.capabilities | has($cap) | not'
}
jq -er 'keys[]' "$paths" >applications || exit
while IFS= read -r name; do
    evidence=$(artifact "$name" evidence) || exit
    report=$evidence/reachability.json
    dependencies='[]'
    case $name in
        wide-ranges|reductions|map-generators|event-index|external-width|list-layouts|enumerable-completion|mixed-enumerable|enumerable-branches|enumerable-mixed-cleanup|filter-bindings|collector-choice|collector-union|protocol-delegate|enumerable-runtime-slice|source-enumerable-reduce)
            dependencies='["ibig"]' ;;
        enum-string-join) dependencies='["ibig", "otp-ryu"]' ;;
        string-split) dependencies='["unicode-segmentation"]' ;;
        regex-split) dependencies='["pcre2"]' ;;
        regex-scan|map-new) dependencies='["ibig", "pcre2"]' ;;
    esac
    graph --argjson required "$dependencies" '.dependencies == $required'
    case $name in
        reductions|reduce-mismatch|reduce-layouts)
            require_capabilities for-reduce
            if [[ $name == reduce-layouts ]]; then require_capabilities for-reduce-layouts; else reject_capability for-reduce-layouts; fi ;;
        unique) require_capabilities for-list for-uniq ;;
        into) require_capabilities for-list for-uniq for-into for-binary-collection ;;
        custom-collectable|custom-empty|custom-enumerable)
            require_capabilities for-into custom-collectable
            graph '.functions | has("Collectable.NativeCollectBuffer.into/1")'
            if [[ $name == custom-enumerable ]]; then require_capabilities custom-enumerable for-range; fi ;;
        guarded-enumerable) require_capabilities custom-enumerable for-list ;;
        enumerable-completion) require_capabilities custom-enumerable enumerable-completion for-list ;;
        enumerable-result) require_capabilities custom-enumerable enumerable-completion enum-reduce-layouts list-or-range-enumerable ;;
        enumerable-transform)
            require_capabilities custom-enumerable enumerable-cleanup enumerable-result-transform enum-reduce-layouts list-or-range-enumerable
            graph '["Enumerable.NativeTransformSource.reduce/3", "Enumerable.NativeTransformSource.acquire/2", "Enumerable.NativeTransformSource.transform/3"]
                - [.functions[][]] == []' ;;
        enumerable-take)
            require_capabilities custom-enumerable enumerable-completion enumerable-cleanup list-or-range-enumerable
            graph '.functions | has("Enumerable.NativeTakeSource.observe/2")' ;;
        enumerable-slice)
            require_capabilities enumerable-slice
            graph '.functions | has("Enumerable.NativeDeclaredSlice.slice/1")
                and has("Enumerable.NativeEmptySlice.callback/0")
                and (has("Enumerable.NativeDeclaredSlice.reduce/3") | not)
                and (has("Enumerable.NativeEmptySlice.empty_result/3") | not)' ;;
        enumerable-list-slice)
            require_capabilities enumerable-slice
            graph '.functions | has("Enumerable.NativeListSliceCallback.callback/1")
                and has("Enumerable.NativeEmptyListSlice.callback/0")
                and (has("Enumerable.NativeListSliceCallback.reduce/3") | not)
                and (has("Enumerable.NativeEmptyListSlice.empty_result/1") | not)' ;;
        enumerable-runtime-slice)
            require_capabilities enumerable-slice enumerable-runtime-slice
            graph '.functions | has("Enumerable.NativeRuntimeSlice.slice/1")
                and has("Enumerable.NativeRuntimeSlice.callback/2")
                and (has("Enumerable.NativeRuntimeSlice.reduce/3") | not)' ;;
        source-enumerable-reduce)
            require_capabilities source-enumerable-reduce
            reject_capability for-list
            graph '.functions | has("Enumerable.NativeOwnReduction.reduce/3")
                and has("Enumerable.NativeOwnReduction.walk/3")
                and has("NativeOwnReductionProbe.callback/1")' ;;
        source-enumerable-for)
            require_capabilities source-enumerable-reduce source-enumerable-for tail-loop
            reject_capability for-list
            graph '.functions | has("Enumerable.NativeOwnReduction.reduce/3")
                and has("Enumerable.NativeOwnReduction.walk/3")
                and any(keys[]; startswith("NativeOwnReductionProbe.__exnative_for_step_"))' ;;
        source-enumerable-for-builtins)
            require_capabilities for-list for-range
            reject_capability source-enumerable-for
            graph '.functions | all(keys[]; contains("__exnative_for_step_") | not)' ;;
        source-enumerable-range-shadow)
            require_capabilities for-range enum-reduce
            reject_capability source-enumerable-for
            reject_capability source-enumerable-reduce
            graph '.functions | has("Enumerable.Range.reduce/3")' ;;
        for-enumerable-result) require_capabilities custom-enumerable enumerable-completion for-reduce for-reduce-layouts list-or-range-enumerable ;;
        enumerable-branches|enumerable-mixed-cleanup)
            require_capabilities custom-enumerable enumerable-cleanup enumerable-completion list-or-range-enumerable ;;
        collector-choice) require_capabilities for-into custom-collectable ;;
        collector-union)
            require_capabilities for-into for-uniq custom-collectable
            graph '.functions | has("Collectable.NativeUnionCounter.into/1") and has("Collectable.NativeUnionBuffer.into/1")' ;;
        mixed-enumerable) require_capabilities custom-enumerable enumerable-cleanup list-or-range-enumerable ;;
        nested-cleanup) require_capabilities custom-enumerable enumerable-cleanup for-list ;;
        scoped-enumerable)
            require_capabilities custom-enumerable enumerable-cleanup for-list
            graph '["Enumerable.NativeScopedEnumerable.reduce/3", "Enumerable.NativeScopedEnumerable.middle/3", "Enumerable.NativeScopedEnumerable.inner/3"]
                - [.functions[][]] == []' ;;
        scoped-result) require_capabilities custom-enumerable enumerable-cleanup for-reduce ;;
        enumerable-cleanup) require_capabilities enumerable-cleanup custom-enumerable custom-collectable ;;
        delegated-enumerable)
            require_capabilities custom-enumerable for-list
            graph '["Enumerable.NativeDelegatedSource.reduce/3", "NativeDelegation.traversal/3", "NativeDelegation.finish/3"]
                - [.functions[][]] == []' ;;
        protocol-delegate)
            require_capabilities custom-enumerable enumerable-cleanup list-or-range-enumerable
            graph '["Enumerable.NativeProtocolSequence.reduce/3", "NativeProtocolBridge.forward/3", "NativeProtocolBridge.finish/3"]
                - [.functions[][]] == []' ;;
        changing-collector) require_capabilities custom-collectable custom-collector-layouts for-into ;;
        event-index) require_capabilities for-into try-rescue typed-map with ;;
        enum-map)
            require_capabilities enum-map custom-enumerable for-map for-range
            reject_capability enum-map-join ;;
        enum-each)
            require_capabilities enum-each binary-assembly for-range
            reject_capability enum-map-join ;;
        enum-filter) require_capabilities enum-filter custom-enumerable for-map for-range ;;
        enum-find-index) require_capabilities enum-find-index ;;
        enum-split-with) require_capabilities enum-split-with ;;
        list-layouts) require_capabilities for-list enum-each enum-map enum-find-index enum-split-with ;;
        enum-map-join)
            require_capabilities enum-map enum-map-join binary-assembly
            if grep -Fq 'List::from_values(_collected.into_iter())' "$evidence/main.rs"; then die 'fused join materializes a list'; fi ;;
        enum-string-join)
            graph '.functions | has("String.Chars.NativeJoinedWord.to_string/1")'
            graph '.adapters | has("Enum.map_join/3")'
            reject_capability enum-map-join ;;
        string-split|string-split-literal)
            require_capabilities split-pattern split-binary-pattern
            if [[ $name == string-split ]]; then require_capabilities split-grapheme-pattern; else reject_capability split-grapheme-pattern; fi ;;
        regex-split)
            require_capabilities regex regex-split split-pattern
            reject_capability split-binary-pattern ;;
        regex-scan|map-new)
            require_capabilities regex regex-scan regex-captures
            if [[ $name == map-new ]]; then require_capabilities map-new; else reject_capability map-new; fi ;;
        binary-prefix|binary-prefix-literal)
            require_capabilities binary-starts-with
            if [[ $name == binary-prefix ]]; then require_capabilities binary-replace-prefix; else reject_capability binary-replace-prefix; fi ;;
        enum-reduce) require_capabilities enum-reduce enum-reduce-layouts custom-enumerable bit-segments ;;
        into-bits) require_capabilities for-uniq for-into bit-writer ;;
        filter-bindings|filter-mismatch) require_capabilities for-list pattern-assignment ;;
        dynamic-generators|external-width) require_capabilities for-list for-binary for-variable-binary ;;
        map-generators) require_capabilities for-map for-reduce for-into ;;
        binary-generators) require_capabilities for-list for-binary ;;
        *) require_capabilities for-list for-range ;;
    esac
done <applications

printf 'Comprehension generators, reductions, and exact uniqueness passed\n'
