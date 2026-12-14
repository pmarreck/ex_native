#!/usr/bin/env bash
# shellcheck disable=SC2016
set -uo pipefail

# shellcheck source=tests/cli-helpers.sh
source "$1" || exit
sources=$2
paths=$3
setup snippets
export LC_ALL=C.UTF-8
: >checked-applications

artifact() {
    jq -er --arg name "$1" --arg field "$2" '.[$name][$field]' "$paths"
}

fixture() {
    app=$1
    source_file=$sources/$2.ex
    entry=$3
    executable=$(artifact "$app" executable) || exit
}

reference() {
    local status=$1
    shift
    run "$status" elixir -r "$source_file" -e "$entry()" -- "$@"
}

compare_native() {
    local status=$1
    shift
    printf '%s\n' "$app" >>checked-applications || exit
    work_processes=${native_processes:-1} run "$status" "$executable" "$@"
    cmp -s "$stdout" beam.out || { diff -u beam.out "$stdout" >&2; die "stdout differs for $app"; }
}

pair() {
    local status=$1
    shift
    reference "$status" "$@"
    cp "$stdout" beam.out && cp "$stderr" beam.err || exit
    compare_native "$status" "$@"
}

clean() {
    expect_bytes beam.err ''
    expect_bytes "$stderr" ''
}

check() {
    local result=$1
    shift
    pair 0 "$@"
    expect_bytes "$stdout" "$result"
    clean
}

failure() {
    local style=$1 output_text=$2 error=$3 file actual
    shift 3
    pair 1 "$@"
    expect_bytes "$stdout" "$output_text"
    for file in beam.err "$stderr"; do
        case $style in
            prefix)
                actual=$(cat "$file"; printf '.') || exit
                [[ $actual == "$error"* ]] || { cat "$file" >&2; die "wrong error in $app"; } ;;
            first)
                head -n 1 "$file" >banner || exit
                expect_bytes banner "$error"$'\n' ;;
            banner)
                grep '^\*\* ' "$file" | sed 's/[[:space:]]*$//' >banner || die "missing error for $app"
                expect_bytes banner "$error"$'\n' ;;
        esac
    done
}

oracle_value() {
    run 0 elixir "$sources/oracles.exs" "$@"
    expect_bytes "$stderr" ''
    golden=$(cat "$stdout"; printf '.') || exit
    golden=${golden%.}
}

graph() {
    local artifact_name=$1 evidence
    shift
    evidence=$(artifact "$artifact_name" evidence) || exit
    jq -e "$@" "$evidence/reachability.json" >/dev/null || die "unexpected reachability graph for $artifact_name"
}

fixture population workloads NativeSnippetWorkloads.population
values=(-257 -256 -1 255 256 257 1361129467683753853853498429727072846077)
oracle_value population "${values[@]}"
check "$golden" "${values[@]}"
fixture reverse workloads NativeSnippetWorkloads.reverse
words=('' Peter café '👩‍🔬' 'a b')
oracle_value reverse-bytes "${words[@]}"
check "$golden" "${words[@]}"
fixture greet workloads NativeSnippetWorkloads.greet
check $'Hello, Sean, Steve\nHello, Ada\n'
check $'Hola, Ana, Mañana\nHello, Ada\n' es Ana Mañana
check $'Hello, \nHello, Ada\n' en
fixture repeat_values workloads NativeSnippetWorkloads.repeat_values
check $'repeat\nrepeat\nrepeat\n3\n'
check $'repeat\n1\nrepeat\nrepeat\nrepeat\nrepeat\nrepeat\n5\n' 1 5
pair 0 0 -2 3
expect_bytes "$stdout" $'repeat\nrepeat\n2\nrepeat\nrepeat\nrepeat\nrepeat\n4\nrepeat\nrepeat\nrepeat\n3\n'
warning='warning: Range.new/2 and first..last default to a step of -1 when last < first. Use Range.new(first, last, -1) or first..last//-1, or pass 1 if that was your intention'
[[ $(grep -Fxc "$warning" beam.err) == 1 ]] || die 'expected one descending-range warning'
expect_bytes "$stderr" "$warning"$'\n'
fixture fibonacci workloads NativeSnippetWorkloads.fibonacci
values=(0 1 2 10 93 250 1024)
oracle_value fib-pairs "${values[@]}"
check "$golden" "${values[@]}"
fixture population_benchmark workloads NativeSnippetWorkloads.population_benchmark
for rounds in 0 1 256 1234; do
    oracle_value population-sum "$rounds"
    check "$golden" "$rounds"
done
fixture population_warmed workloads NativeSnippetWorkloads.population_warmed
check $'17\n1024\n' 10 256
graph population '.functions | has("Population.count/1")'
graph reverse '.dependencies == [] and (.functions | has("StringReverser.reverse/1"))'
graph greet '.dependencies == [] and (.functions | has("Greeter.hello/1"))'
graph fibonacci '.functions | has("Fib.run_recursive/1") and has("Fib.run_enumerative/1")'
graph repeat_values '.capabilities | has("range-construction") and has("for-range")'

fixture maze-render maze Maze.render_fixture
maze_render() {
    pair 0 "$2" "$3"
    expect_bytes "$stdout" "$1"
    expect_bytes "$stderr" ''
}
maze_render $'+---+\n|   |\n+---+\n' 1 1
maze_render $'+---+---+\n|       |\n+   +---+\n|   |   |\n+---+---+\n' 2 2
maze_render $'+---+---+---+\n|       |   |\n+   +---+---+\n|   |   |   |\n+---+   +---+\n|   |   |   |\n+---+---+---+\n' 3 3
graph maze-render '(.functions | has("Maze.get/3")) and
    (["enum-each", "enum-map", "enum-map-join", "binary-assembly", "binary-copy"] - (.capabilities | keys) == [])'
fixture duplicate maze Maze.repeat_fixture
for test_case in '0:x:' '1:x:x' '18446744073709551615::' '5:é+:é+é+é+é+é+'; do
    IFS=: read -r repetitions text result <<<"$test_case"
    pair 0 "$text" "$repetitions"
    expect_bytes "$stdout" "$result"$'\n'
done
failure banner '' '** (ArgumentError) errors were found at the given arguments:' x -1
for file in beam.err "$stderr"; do
    grep -Fq '  * 2nd argument: out of range' "$file" || die 'wrong negative repeat argument'
done
failure banner '' '** (SystemLimitError) a system limit has been reached' x 18446744073709551615
failure banner '' '** (ArgumentError) argument error' '' 1208925819614629174706176
fixture maze-render-benchmark maze Maze.benchmark
for rounds in 0 1 5; do
    checksum=0
    for ((index=1; index<=rounds; index++)); do
        ((checksum += 41 * (4 * (20 + index % 3) + 1) + 21 * (43 + 45) + 20 * (124 + 32) - (index % 2 == 0 ? 13 : 0)))
    done
    printf -v result 'ready\n%d\n' "$checksum"
    pair 0 "$rounds"
    expect_bytes "$stdout" "$result"
    expect_bytes "$stderr" ''
done

fizzbuzz() {
    local limit=$1 fizz=$2 buzz=$3 value word
    result=''
    for ((value=1; value<=limit; value++)); do
        word=''
        if ((value % 3 == 0)); then word=$fizz; fi
        if ((value % 5 == 0)); then word+=$buzz; fi
        result+=${word:-$value}$'\n'
    done
}
fixture fizzbuzz additional NativeAdditionalSnippets.fizzbuzz
for limit in 1 20 40; do
    fizzbuzz "$limit" fizz buzz
    check "$result" "$limit"
done
for number in 0 1 21 35; do
    oracle_value factorial "$number"
    for implementation in factorial plain_factorial fixed_factorial; do
        fixture "$implementation" additional "NativeAdditionalSnippets.$implementation"
        check "$golden" "$number"
    done
done
fixture damerau additional NativeAdditionalSnippets.damerau
check $'3\n' '' abc
check $'1\n' abc ab
check $'1\n' cab acb
check $'1\n' café cafe
check $'3\n' kitten sitting
huge=1267650600228229401496703205376
fixture quicksort additional NativeAdditionalSnippets.quicksort
check ''
check $'7\n' 7
check $'1\n2\n3\n4\n4\n6\n' 6 2 4 4 3 1
check "-$huge"$'\n0\n7\n7\n'"$huge"$'\n' "$huge" 0 7 "-$huge" 7
fixture collection_division additional NativeAdditionalSnippets.collection_division
nums=(6 2 4 4 3 1)
check $'bucket\n1\n3\n4\n4\n2\n6\n' 1 "${nums[@]}"
check $'bucket\n1\n4\n2\nbucket\n3\n4\n6\n' 2 "${nums[@]}"
check $'bucket\n1\n6\nbucket\n3\n2\nbucket\n4\n4\n' 3 "${nums[@]}"
check $'bucket\nbucket\n1\nbucket\n3\nbucket\n4\nbucket\n4\nbucket\n2\nbucket\n6\n' 7 "${nums[@]}"
check $'bucket\nbucket\n' 2
check $'bucket\n'"-$huge"$'\n'"$huge"$'\n' 1 "$huge" "-$huge"
fixture integer_power additional NativeAdditionalSnippets.integer_power
for data in '0 0' '0 4' '2 180' '-3 17' '123 69' '1180591620717411303425 7'; do
    read -r base exponent <<<"$data"
    oracle_value power "$base" "$exponent"
    check "$golden" "$base" "$exponent"
done
fixture id3 additional NativeAdditionalSnippets.id3
printf -v pad '%30s' ''
expected_id3=${pad// /T}$'\n'${pad// /A}$'\n'${pad// /L}$'\n2026\n'${pad// /C}$'\n'
for audio in a musique "${pad// /音楽}"; do check "$expected_id3" "$audio"; done
fixture ordered additional NativeAdditionalSnippets.ordered
check $'true\ntrue\nfalse\n'
fixture power_of_two additional NativeAdditionalSnippets.power_of_two
check $'true\n' 1
check $'false\n' 3
check $'true\n' "$huge"
check $'false\n' 1267650600228229401496703205377
fixture returning additional NativeAdditionalSnippets.returning
check $'3\n3\n'
fixture caesar additional NativeAdditionalSnippets.caesar
check $'zab XYZ! é\n' 27 'abc XYZ! é'
check $'ba\n' -1 az
check $'kj\n' "$huge" az
check $'\n' 0 ''
fixture uuid additional NativeAdditionalSnippets.uuid
check $'true\ntrue\nfalse\nfalse\nfalse\nfalse\n' 123e4567-e89b-12d3-a456-426652340000 \
    123E4567-E89B-12D3-A456-426652340000 123e4567e89b12d3a456-426652340000 123e4567-e89b-12d3-a456-42665234000x \
    123e4567-e89b-12d3-a456-42665234000é ''

fixture functional_fizzbuzz functional-fizzbuzz NativeFunctionalFizzbuzz.main
for limit in 15 0 1 5 300; do
    fizzbuzz "$limit" Fizz Buzz
    if [[ $limit == 15 ]]; then check "$result"$'\n'; else check "$result"$'\n' "$limit"; fi
done

fixture rle rle NativeRle.main
rle() {
    local runs=$'encoded\n' decoded=$'decoded\n' value prior='' count=0
    for value; do
        if [[ $value == "$prior" ]]; then
            ((count+=1))
        else
            if ((count == 1)); then runs+=$prior$'\n'
            elif ((count > 1)); then runs+="$prior:$count"$'\n'
            fi
            prior=$value
            count=1
        fi
        decoded+=$value$'\n'
    done
    if ((count == 1)); then runs+=$prior$'\n'
    elif ((count > 1)); then runs+="$prior:$count"$'\n'
    fi
    check "$runs$decoded" "$@"
}
rle
rle 1
rle 1 2 2 3 3 3 3 4 5 6 6 7 8 7 8 8 8 9 10
values=()
for ((i=0; i<5000; i++)); do values+=(0); done
rle "${values[@]}"
values=()
for ((i=0; i<300; i++)); do values+=(-1 0); done
rle "${values[@]}"
run 0 elixir "$sources/oracles.exs" rle-input
expect_bytes "$stderr" ''
mapfile -t values <"$stdout"
[[ ${#values[@]} == 800 ]] || die 'unexpected RLE corpus size'
rle "${values[@]}"

fixture regex_exercise regex-exercise NativeRegexExercise.main
while IFS='|' read -r pattern text matched; do
    if [[ $matched == yes ]]; then result=$'[]\n'; else result=$'false\n'; fi
    check "$result" "$pattern" "$text"
done <<'REGEX_CASES'
/abc/|abc|yes
/a/|abc|yes
/fox/|the quick brown fox|yes
/a/|a|yes
/a/|b|no
/ab?c/|abc|yes
/ab?c/|ac|yes
/ab+c/|ac|no
/ab+c/|abc|yes
/ab+c/|abbbc|yes
/ab+/|abbb|yes
/ab*c/|ac|yes
/ab*c/|abc|yes
/ab*c/|abbbc|yes
/abb*/|abbb|yes
/.Rc/|aRc|yes
/a.c/|aRc|yes
/aR./|aRc|yes
/a[bc]d/|acd|yes
/a[bc]d/|abd|yes
/a[bc]d/|aed|no
/[αβ]z/|βz|yes
/[αβ]z/|δz|no
REGEX_CASES
check $'Beginning regex context\nDefault match on character a in both regex and string\nEnding regex context\nNo regex context left. Returning matches\n[]\n' debug /a/ a
failure banner '' '** (RuntimeError) no regex state to match on (missing / at start and/or end)' ab ab
failure banner '' '** (RuntimeError) empty character set' '/[]/' ab
failure banner '' '** (RuntimeError) unterminated character set' '/[a' ab

fixture random random NativeRandomFixture.main
pair 0 11 22 33 87
expect_bytes "$stdout" $'undefined\n34\n39\n61\n12\n46\n19339,8700,18080\n3,2,4,1,0,6,7,5\n2,0,4,1,6,7,5,3\n1,4,7,5,0,3,6,2\n6,1,4,0,2,5,7,3\n'
expect_bytes "$stderr" ''
for seed in '0 0 0 1' '-11 39614081257132168796771975170 -10633823966279326983230456482242756603 1237940039285380274899124228' \
    '2147483648 -1 4294967295 24'; do
    read -r -a values <<<"$seed"
    pair 0 "${values[@]}"
    expect_bytes "$stderr" ''
done
permutation() {
    tr ',' '\n' <"$stdout" | sort -n >permutation.out || exit
    expect_bytes permutation.out $'0\n1\n2\n3\n4\n5\n6\n7\n'
}
reference 0 unseeded
permutation
run 0 "$executable" unseeded
permutation
pair 0 extrema
expect_bytes "$stdout" $'true\ntrue\ntrue\ntrue\ntrue\n'
failure banner $'undefined\n' '** (FunctionClauseError) no function clause matching in :random.uniform/1' 11 22 33 0
oracle_value power 2 1200
failure banner $'undefined\n' '** (ArithmeticError) bad argument in arithmetic expression' 11 22 33 "${golden%$'\n'}"
run 1 exn check "$source_file" --entry NativeRandomFixture.returned_state/0 --native --diagnostics json
tail -n 1 "$stderr" | jq -e '.code == "EXN-UNSUPPORTED" and (.message | contains("discarding"))' >/dev/null ||
    die 'wrong random state diagnostic'

fixture maze_generation maze-generation NativeMazeGeneration.main
while read -r width height first second third; do
    pair 0 "$width" "$height" "$first" "$second" "$third"
    expect_bytes "$stderr" ''
    run 0 elixir "$sources/oracles.exs" maze "$work/beam.out" "$width" "$height"
    expect_bytes "$stderr" ''
done <<'MAZES'
1 1 1454 367294 550155
2 7 1454 367294 550155
5 5 1454 367294 550155
7 4 -1 0 99
20 20 1267650600228229401496703205376 -9903520314283042199192993792 99
MAZES
evidence=$(artifact maze_benchmark evidence) || exit
generated=$evidence/main.rs
grep -E '^(type|enum) Shape[0-9]+\b' "$generated" | awk '{print $2}' >declared || die 'missing generated shape declarations'
(( $(wc -l <declared) > 10 )) || die 'expected generated maze layouts'
grep -Eo '\bShape[0-9]+\b' "$generated" | sort | uniq -c >references || die 'missing shape references'
awk 'NR == FNR { counts[$2] = $1; next } (counts[$1] <= 1) { print "orphaned shape " $1; failed = 1 } END { exit failed }' \
    references declared || die 'orphaned generated shapes'
for profile in maze_benchmark maze_benchmark_fast; do
    fixture "$profile" maze-generation NativeMazeGeneration.benchmark
    for values in 0 1 3 '3 20'; do
        read -r -a arguments <<<"$values"
        pair 0 "${arguments[@]}"
        expect_bytes "$stderr" ''
    done
done

fixture stream_resource resource NativeResourceStream.main
constructed=$'constructed\n'
started=$constructed$'start\n'
two_steps=$started$'next\n0\nnext\n1\n'
three_steps=$two_steps$'next\n2\n'
exhausted=$three_steps$'next\n3\ncleanup\n99\n'
all_items=$'10\n11\n20\n'
check $'true\n2\n2\ntrue\n' layouts
check "$constructed" take ok 0
check "$constructed" take start 0
check "$two_steps"$'cleanup\n2\n10\n' take ok 1
check "$two_steps"$'cleanup\n2\n10\n11\n' take ok 2
check "$three_steps"$'cleanup\n3\n'"$all_items" take ok 3
check "$exhausted"$'11\n20\n' take ok -2
check "$two_steps"$'cleanup\n2\n10\n' fetch ok 0
check "$two_steps"$'cleanup\n2\n11\n' fetch ok 1
check "$three_steps"$'cleanup\n3\n20\n' fetch ok 2
check "$exhausted"$'20\n' fetch ok -1
check "$exhausted"$'11\n' fetch ok -2
for bound in 4 -9 "$huge" "-$huge"; do check "$exhausted$all_items" take ok "$bound"; done
for bound in 3 -4 "$huge" "-$huge"; do check "$exhausted"$'missing\n' fetch ok "$bound"; done
for case_args in '2 8' '3 10' '7 10' '36893488147419103233 4' '3 0'; do
    read -r base count <<<"$case_args"
    oracle_value fraction-lines "$base" "$count"
    check "$golden" halton "$base" "$count"
done
failure prefix "$started" $'** (RuntimeError) start failed\n' take start 1
failure prefix "$two_steps"$'cleanup\n1\n' $'** (RuntimeError) next failed\n' take next 1
failure prefix "$two_steps"$'cleanup\n1\n' $'** (RuntimeError) next failed\n' fetch next 2
failure prefix "$two_steps"$'cleanup\n2\n' $'** (RuntimeError) cleanup failed\n' take after 1
failure prefix "$exhausted" $'** (RuntimeError) cleanup failed\n' fetch after 9
failure prefix "$two_steps"$'cleanup\n1\n' $'** (RuntimeError) cleanup failed\n' take both 1
failure prefix "$two_steps"$'cleanup\n99\n' \
    $'** (Protocol.UndefinedError) protocol Enumerable not implemented for Atom\n\nGot value:\n\n    :invalid\n' take invalid 1

fixture stream_unfold stream NativeStreamUnfold.main
values=(0 1 8 50 100)
oracle_value fib-prefixes "${values[@]}"
check "$golden" fib "${values[@]}"
prefix=$'seed\ncallback\nconstructed\ntrue\n'
all_steps=$'0\n1\n2\n3\n'
check "$prefix"$'taken\n\n' take 0
check "$prefix"$'0\n1\ntaken\n10,11\n' take 2
check "$prefix$all_steps"$'taken\n10,11,12\n' take 8
check "$prefix$all_steps"$'taken\n11,12\n' take -2
check "$prefix$all_steps"$'taken\n10,11,12\n' take -1237940039285380274899124224
check "$prefix"$'0\n1\n11\n' fetch 1
check "$prefix$all_steps"$'missing\n' fetch 3
check "$prefix$all_steps"$'11\n' fetch -2
check "$prefix$all_steps"$'missing\n' fetch -4
check $'a,1,2\n' layouts
check $'unmatched\nfalse\ntrue\nfalse\n' arity 1
check $'matched\ntrue\nfalse\nfalse\n' arity 2
check $'unmatched\nfalse\nfalse\nfalse\n' arity 1237940039285380274899124224
failure prefix '' $'** (CaseClauseError) no case clause matching:\n\n    {:invalid}' invalid
failure prefix $'unmatched\n' \
    $'** (ArgumentError) errors were found at the given arguments:\n\n  * 2nd argument: out of range' arity -1
failure prefix '' \
    $'** (ArgumentError) errors were found at the given arguments:\n\n  * 2nd argument: not an integer' arity-type bad

fixture stream_iterate stream NativeStreamIterate.main
values=(0 1 12 93 100 1000)
oracle_value fib "${values[@]}"
check "$golden" fib "${values[@]}"
prefix=$'seed\ncallback\nconstructed\ntrue\n2\ntrue\n10\n'
check "$prefix"$'taken\nnext\nnext\n12\n' effects 0
check "$prefix"$'taken\n10\nnext\nnext\n12\n' effects 1
check "$prefix"$'next\nnext\nnext\ntaken\n10\n11\n12\n13\nnext\nnext\n12\n' effects 4
check $'true\n' layouts
for operation in take fetch; do
    failure prefix $'0\n1\n2\n' $'** (RuntimeError) past boundary\n' negative "$operation"
done

fixture sparkline sparkline NativeFloatParse.main
check $'▁▅█\n▁▄█\n▁▂▃▅▆▇█\n▁█▁▄▇\n' sparkline '1 2 3' '0.1,1e0,2.5' '-3 -2 -1 0 1 2 3' '1,100,2,50,80'
check $'error\nerror\n-0.0\n""\n1.0\n".e2"\n1.0\n"e+"\n1230.0\n"!"\nerror\n0.0\n""\n-0.0\n""\n2.0e-5\n"suffix"\n5.0e-324\n""\n2.2250738585072014e-308\n""\n1.7976931348623157e308\n""\n1.0\n"_000"\nerror\n' \
    parse '' .5 -0 1.e2 1e+ '1.23e3!' 1e400 0e40000 -1e-400 +2E-5suffix 5e-324 2.2250738585072014e-308 1.7976931348623157e308 1_000 ' a'
check $'1.0\n<<0, 255>>\n' raw
oracle_value largest-float-as-int
check $'-2\n-1\n0\n0\n1\n2\n-9223372036854775808\n9223372036854775808\n'"$golden-$golden" \
    round -1.5 -0.5 -0.49999999999999994 0.49999999999999994 0.5 1.5 -9.223372036854776e18 9.223372036854776e18 \
    1.7976931348623157e308 -1.7976931348623157e308
check $'1.0\n1\n' max
run 0 elixir "$sources/oracles.exs" decimals
expect_bytes "$stderr" ''
mapfile -t values <"$stdout"
[[ ${#values[@]} == 256 ]] || die 'wrong decimal corpus size'
pair 0 parse "${values[@]}"
clean
failure prefix '' $'** (Enum.EmptyError) empty error\n' empty
failure prefix '' $'** (ArgumentError) errors were found at the given arguments:\n\n  * 2nd argument: not a tuple\n' round bad
failure prefix '' $'** (ArithmeticError) bad argument in arithmetic expression\n' sparkline '1 1 1'

fixture printable printable NativePrintableSnippet.main
pair 0 all
actual=$(cat "$stdout"; printf '.') || exit
[[ $actual == *$'\ntrue\n.' ]] || die 'wrong printable suffix'
clean
cat >inspection <<'INSPECTION'
""
"\a\b\t\n\v\f\r\e\d\"\\\#{"
<<0, 1, 255>>
<<194, 159>>
"\u00A0\u061C\u200D \u2060\uFEFF"
<<239, 191, 190>>
INSPECTION
printf -v rows '%200s' ''
repeat_values=${rows// /1, }
printf '<<%s1>>\n' "${repeat_values:0:594}" "${repeat_values:0:597}" >>inspection || exit
printf '<<%s...>>\n' "$repeat_values" >>inspection || exit
printf -v padding '%4096s' ''
accents=${padding// /é}
printf '"%s"\n"%s" <> ...\n"%s" <> ...\n' "$accents" "$accents" "$accents" >>inspection || exit
printf -v padding '%2048s' ''
escaped=${padding// /\\\#{}
printf -v padding '%2047s' ''
printf '"%s\\xFF%s" <> ...\n' "$escaped" "${padding// /z}" >>inspection || exit
pair 0 inspect
cmp -s "$stdout" inspection || { diff -u inspection "$stdout" >&2; die 'inspection boundary output differs'; }
clean
check $'\n\n' decode ⇩
check $'<<1>>\n' segment integer 1
check $'""\n' segment integer 0
failure first '' '** (RuntimeError) Character "☃" with codepoint 9731 and length 3 was not in the decode list' decode ☃
failure first '' '** (RuntimeError) Character "\u200D" with codepoint 8205 and length 3 was not in the decode list' decode $'\u200d'
prefix="** (ArgumentError) construction of binary failed: segment 1 of type 'integer': "
failure first '' "${prefix}expected an integer but got: nil" segment none 0
failure first '' "${prefix}expected a non-negative integer as size but got: -1" segment none -1

fixture transpose recursive_layouts NativeRecursiveSnippets.transpose
check ''
check '' '' ''
check $'column\n1\n4\ncolumn\n2\n5\ncolumn\n3\n6\n' '1 2 3' '4 5 6'
check $'column\n1\n3\n4\ncolumn\n2\n5\ncolumn\n6\n' '' '1 2' 3 '4 5 6'
check $'column\n'"$huge"$'\n-'"$huge"$'\ncolumn\n0\n1\n' "$huge 0" "-$huge 1"
fixture distance_one recursive_layouts NativeRecursiveSnippets.distance_one
words=(ba ab abc foobar café cfaé)
check $'^(?>ab|ba|ab.|a.b|.ab|a.?|.?b)$\ntrue\ntrue\nfalse\nfalse\nfalse\nfalse\n' ab "${words[@]}"
check $'^(?>café|caéf|cfaé|acfé|café.|caf.é|ca.fé|c.afé|.café|caf.?|ca.?é|c.?fé|.?afé)$\nfalse\nfalse\nfalse\nfalse\ntrue\ntrue\n' café "${words[@]}"
check $'^(?>abcd|abdc|acbd|bacd|abcd.|abc.d|ab.cd|a.bcd|.abcd|abc.?|ab.?d|a.?cd|.?bcd)$\nfalse\nfalse\ntrue\nfalse\nfalse\nfalse\n' abcd "${words[@]}"

fixture numbers_to_words numbers-to-words NativeNumbersToWords.main
printf -v padding '%33s' ''
check $'zero\nseventeen\nnegative forty two\none hundred four\nnegative nine hundred eight\none million one thousand one\none billion one\none septillion eleven\none decillion\n' \
    0 17 -42 104 -908 1001001 1000000001 1000000000000000000000011 "1${padding// /0}"
printf -v padding '%36s' ''
failure first '' "** (ArgumentError) Dude. That number is too long. I don't know how to say it." "1${padding// /0}"
fixture recursive_lists numbers-to-words NativeNumbersToWords.recursive_lists
for size in 0 1 2 5 128; do
    matches=false
    length=2
    if [[ $size == 2 ]]; then matches=true; fi
    if [[ $size == 0 ]]; then length=1; fi
    printf -v result 'true\n%s\ntrue\ntrue\n%s\n%s\nfalse\n%s\n%s\n' "$length" "$matches" "$matches" "$((size+2))" "$matches"
    check "$result" "$size"
done

fixture tails more-samples NativeAdditionalSamples.tails
check $'true\nPeter was \nPeter was her\n' 'Peter was here' here e
check $'false\nPeter was here\nPeter was he\n' 'Peter was here' was re
check $'true\nαβ\nα\n' αββ β β
check $'true\n🐈 café\n🐈 café\n' '🐈 café  ' '  ' ' '
check $'false\n\n\n' '' '' ' '
check $'false\ntail\ntail\n' tail '' ' '
check $'true\n\n\n' same same same
fixture cookie more-samples NativeAdditionalSamples.cookie
check $'none\n'
check $'first\n' one
check $'second\n' two
check $'later\n' other
fixture halton more-samples NativeAdditionalSamples.halton
for case_args in '2 0' '2 17' '3 82' '4 129' '7 257' '18889465931478580854784 5'; do
    read -r base count <<<"$case_args"
    oracle_value fraction "$base" "$count"
    check "$golden" "$base" "$count"
done

fixture deep_values find-deep-values NativeDeepValues.main
check $'true\nfalse\nfalse\n' found
check $'false\ntrue\nfalse\n' unused
check $'false\nfalse\ntrue\n' missing
fixture flat_map_effects find-deep-values NativeDeepValues.effects
check $'empty\nnested\nvalues\ntrue\ntrue\n'

fixture side_by_side side-by-side NativeSideBySide.main
prefix=$'true\nfalse\ntrue\ntrue\n'
check "$prefix"$'true\ntrue\n'
check "$prefix"$'true\ntrue\n' x x y y x x
check "$prefix"$'false\ntrue\n' x y x y
check "$prefix"$'true\ntrue\n' '' '' é é ''
check "$prefix"$'false\ntrue\n' é é é é

fixture myers_apply myers-diff-apply NativeMyersApply.main
check $'nothing\n' skip
check $'[s: 8, d: 3, i: "T", s: 3, i: "!"]\nthis is Test!\n' roundtrip 'this is a test' 'this is Test!'
check $'[s: 2, d: 1, i: "λ", s: 1]\na λ!\n' roundtrip 'a é!' 'a λ!'
check $'nothingman\n' insert
check $'this is Test!\n' ascii
check $'café🙂λ\n' utf8 café
check $'🙂λ\n' utf8 ''
check $'\n' empty
check $'match error\n' short-input
check $'function clause error\n' short-script

fixture string_myers myers-diff-apply NativeStringMyers.main
graph string_myers '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == []'
words=('')
previous=('')
for length in 1 2 3 4; do
    current=()
    for word in "${previous[@]}"; do current+=("${word}a" "${word}b"); done
    words+=("${current[@]}")
    previous=("${current[@]}")
done
words+=('🇺🇸🇨🇦' '🇺🇸' '🇨' 'é' 'café🍊' $'\r\n' '🍊🍊')
arguments=()
for left in "${words[@]}"; do
    for right in "${words[@]}"; do arguments+=("$left" "$right"); done
done
pair 0 "${arguments[@]}"
[[ $(wc -l <"$stdout") == "$((${#words[@]} * ${#words[@]} + 1))" ]] || die 'Myers corpus output has wrong length'
clean

fixture do_block do-block OriginalDoWhat.main
check $'Now\n"what is the meaning"\n'
fixture keyword_lookup do-block NativeKeywordLookup.main
while IFS='|' read -r option matched name; do
    printf -v result 'list\nkey\ndefault\n%s\ntrue\n%s\n%%{"%s" => :single}\nentry\n"once"\n:こんにちは世界\n' \
        "$matched" "$name" "$option"
    check "$result" "$option"
done <<'KEYWORDS'
binary|"binary"|"binary"
mixed|30|"written"
empty|:fallback|nil
KEYWORDS

fixture upto100 upto100 Upto100.go
oracle_value upto100
check "$golden"

fixture streaming_fizzbuzz streaming-fizzbuzz OriginalStreamingFizzBuzz.main
for values in '0 0' '0 10' '0 15' '20 10' '-17 17'; do
    read -r start count <<<"$values"
    oracle_value streaming-fizzbuzz "$start" "$count"
    check "$golden" "$start" "$count"
done

fixture xml_parser xml-parser NativeXmlInspect.main
xml_case() {
    check "$2"$'\n' "$1"
}
xml_case '<root>value</root>' '%{"root" => "value"}'
xml_case '<a></a>' '%{"a" => ""}'
xml_case '<a><b>c</b></a>' '%{"a" => %{"b" => "c"}}'
xml_case '<a><b>foo</b><b>bar</b></a>' '%{"a" => [%{"b" => "bar"}, %{"b" => "foo"}]}'
xml_case '<a href="http">b</a>' '%{"a" => %{attribs: %{"href" => "http"}, vals: "b"}}'
xml_case '<a href="http"><b id="1">foo</b><b>bar</b>text</a>' \
    '%{"a" => %{attribs: %{"href" => "http"}, vals: [%{"b" => %{attribs: %{}, vals: ["bar"]}}, %{"b" => %{attribs: %{"id" => "1"}, vals: ["foo"]}}]}}'
xml_case '<a title="é" b="🍊"><x>漢字</x></a>' '%{"a" => %{attribs: %{"b" => "🍊", "title" => "é"}, vals: [%{"x" => %{attribs: %{}, vals: ["漢字"]}}]}}'
xml_case '<root>value</rot>' 'match error'
xml_case '<a><b>nested</b></a>trailing' 'match error'
xml_case '' 'clause error'
xml=node
result='"node"'
for ((i=0; i<64; i++)); do xml="<a>$xml</a>"; result='%{"a" => '"$result}"; done
xml_case "$xml" "$result"
xml=''
children=()
for ((i=0; i<32; i++)); do xml+="<b>$i</b>"; done
for ((i=31; i>=0; i--)); do children+=("%{\"b\" => \"$i\"}"); done
printf -v result '%s, ' "${children[@]}"
xml_case "<a>$xml</a>" '%{"a" => ['"${result%, }]}"
fixture iodata xml-parser NativeXmlChecks.raw_bytes
for value in '' 'café🍊'; do check $'true\ntrue\ntrue\n' "$value"; done
fixture xml_error xml-parser NativeXmlChecks.uncaught
error=$'** (MatchError) no match of right hand side value:\n\n    {%{"a" => %{"b" => "nested"}}, "trailing"}\n\n'
failure prefix '' "$error" '<a><b>nested</b></a>trailing'
frames=$(awk -v prefix="    $source_file:" 'index($0, prefix) == 1 {print}' beam.err) || exit
[[ -n $frames ]] || die 'missing reference source frames for the XML assignment'
expect_bytes "$stderr" "$error$frames"$'\n'
graph xml_parser '
    (.capabilities | has("recursive-map-return")) and (.adapters | has("IO.iodata_to_binary/1")) and
    (["Xml.parse/1", "Xml.element/2", "Xml.contents/5"] - (.functions | keys) == [])
'
graph iodata '.dependencies == [] and (.capabilities | has("recursive-map-return") | not)'
run 1 exn check "$source_file" --native --entry NativeXmlChecks.etf/0
grep -Fq 'ETF worker handler must return a typed ETF term' "$stderr" || die 'wrong typed ETF diagnostic'

fixture mandelbrot mandelbrot Mandelbrot.set
oracle_value mandelbrot
check "$golden"

fixture parallel parallel NativeParallelMap.main
squares() {
    local count=$1 i
    result=''
    for ((i=1; i<=count; i++)); do result+=$((i*i))$'\n'; done
}
# The rows gate the work of one worker on tokio's multi-thread scheduler,
# which takes the processes in one order: in 100 runs each of 1, 50 and 256
# it counted within 0.063%, 0.046% and 0.028%. The reversed map's children
# reply last first on any scheduler, so the parent takes each reply from
# behind the later ones (docs/plan_context/work-budgets.md).
test_env+=(EXN_WORKER_THREADS=1 EXN_TEST_MULTI_THREAD_SCHEDULER=1)
for count in 1 50 256; do
    squares "$count"
    check "$result" "$count"
done
squares 256
check "$result" 256 reversed
unset 'test_env[-1]'
unset 'test_env[-1]'
# Two workers take the processes in an order each run's timing decides, and
# so does how often they wake each other: one run of 256 counted 3.45 to
# 5.43 million instructions in 600 runs. Seven processes of each must print
# what Elixir prints; their counts are printed, outside the budgets.
test_env+=(EXN_WORKER_THREADS=2)
for args in 1 50 256 '256 reversed'; do
    squares "${args%% *}"
    printf '%s' "$result" > beam.out || exit
    # shellcheck disable=SC2086 # args holds the count and the variant
    work_unbudgeted=1 native_processes=7 compare_native 0 $args
    expect_bytes "$stdout" "$result"
    expect_bytes "$stderr" ''
done
unset 'test_env[-1]'

digits=3141592653589793238462643383279502884197169399375105
check_pi() {
    local count items i
    fixture "$1" streaming-pi "$2"
    for count in 0 6 "${#digits}"; do
        items=''
        for ((i=0; i<count; i++)); do items+="${digits:i:1}, "; done
        pair 0 "$count"
        [[ $(tail -n 1 "$stdout") == "[${items%, }]" ]] || die 'wrong pi digits'
        clean
    done
}
check_pi streaming_pi NativeStreamingPi.main
check_pi streaming_pi_protocol StreamingPiResourceReduction.main
graph streaming_pi_protocol '.original == {}'
fixture streaming_pi_cli streaming-pi NativeStreamingPiCli.main
for count in 1 6 "${#digits}"; do
    pair 0 "$count"
    [[ $(tail -n 1 "$stdout") == "${digits:0:1}.${digits:1:count-1}" ]] || die 'wrong pi CLI digits'
    report="Computing first $count digits of Pi..."$'\n'
    expect_bytes beam.err "$report"
    expect_bytes "$stderr" "$report"
done
error=$'** (ArgumentError) errors were found at the given arguments:\n\n  * 1st argument: not a binary\n'
failure prefix '' "$error"
expect_bytes "$stderr" "$error"

fixture for_syntax for-syntax NativeForSyntax.main
pair 0
cat >syntax.expected <<'OUTPUT'
[2, 4, 6, 8]
[2, 3, 4, 6]
[2, 4, 6]
["JOHN", "MEG"]
[{213, 45, 132}, {64, 76, 32}, {76, 0, 0}, {234, 32, 15}]
"helloworld"
[
  {2, "Table", "21b2de86-7c75-11e7-8acc-00218628f526", 4, 105.0, nil},
  {3, "Chair", "21b2de86-7c75-11e7-8acc-00218628f526", 4, 35.0, nil},
  {8, "Buffet", "21b2de86-7c75-11e7-8acc-00218628f526", 4, 210.0, nil}
]
OUTPUT
cmp -s "$stdout" syntax.expected || die 'comprehension snippet formatting differs'
clean

fixture gambling gambling NativeGambling.main
check $'Ran out of money with 3 games left to play.\nWin odds: 0.0%\nBet per game: $1\n' ruin
check $'We didn\'t go bankrupt!\nWin odds: 100.0%\nBet per game: $1\nCash left: $7\n' survive
check $'We didn\'t go bankrupt!\nWin odds: 49.0%\nBet per game: $1\nCash left: $44\n' original
fixture random_draws gambling NativeRandomDraws.main
for algorithm in exs64 exsss; do
    pair 0 "$algorithm"
    clean
    mapfile -t values <"$stdout"
    [[ ${#values[@]} == 17 ]] || die 'wrong number of random draws'
    printf '%s\n' "${values[8]}" | tr ',' '\n' | sort -n >permutation.out || exit
    expect_bytes permutation.out $'1\n2\n3\n4\n5\n'
    for bits in "${values[@]:0:8}" "${values[@]:9}"; do
        [[ $bits =~ ^[0-9]+$ ]] || die 'noninteger random float bit pattern'
        ((bits >= 0 && bits < 0x3ff0000000000000)) || die 'out-of-range random float bit pattern'
    done
done
printf -v padding '%100s' ''
check "${padding// /$'true\n'}" unseeded
fixture sparkline_idea sparkline-idea NativeSparklineIdea.main
check $'true\ntrue\n▁▄▅█▅▁\n▁▃▅█▃▁\n▁▅█\n' '1 2.5 3 5, 3 1' '1 2 3, 5 2 1' '10 20 30'
fixture map_field sparkline-idea NativeMapFieldProof.main
check $'evaluated fallback\ntrue\ntrue\nevaluated fallback\ntrue\nevaluated fallback\ntrue\n'
fixture closure_pin closure-pin NativeClosurePin.main
check $'18\n19\n'

sort -u checked-applications >checked || exit
jq -er 'keys[]' "$paths" | sort >declared || exit
diff -u declared checked || die 'a declared snippet application has no execution check'
printf 'Original Elixir snippets matched the native executables\n'
