#!/usr/bin/env bash
set -uo pipefail

# shellcheck source=tests/cli-helpers.sh
source "$1" || exit
sources=$2
paths=$3
setup local-processes
test_env+=(EXN_WORKER_THREADS=2)
logger='Logger.configure(level: :none); '

artifact() {
    jq -er --arg name "$1" --arg field "$2" '.[$name][$field]' "$paths"
}

pair() {
    local app=$1 fixture=$2 expression=$3 status=$4 executable
    shift 4
    run "$status" elixir -r "$sources/$fixture.ex" -e "$expression" -- "$@"
    cp "$stdout" beam.out && cp "$stderr" beam.err || exit
    executable=$(artifact "$app" executable) || exit
    run "$status" "$executable" "$@"
    cmp -s "$stdout" beam.out || { diff -u beam.out "$stdout" >&2; die "stdout differs for $app ($*)"; }
}

# The reports of failed processes, or nothing at all. A location follows each
# report; tests/project/process-reports.ex compares them with Elixir's.
expect_reports() {
    local expected_text=$1
    if [[ -n $expected_text ]]; then
        awk '
            /^\*\* \(/ { if (reports++ && !places) bare = 1; places = 0 }
            /^    [^ ]+\.(ex|erl):[0-9]+: / { places++; next }
            { print >"reports.txt" }
            END { exit !reports || !places || bare }
        ' "$stderr" || { cat "$stderr" >&2; die "a report without a location in ${app-this program}"; }
        expect_bytes reports.txt "$expected_text"
    else
        expect_bytes "$stderr" ''
    fi
}

exact() {
    local app=$1 fixture=$2 expression=$3 output_text=$4 native_error=$5
    shift 5
    pair "$app" "$fixture" "$expression" 0 "$@"
    expect_bytes "$stdout" "$output_text"
    expect_bytes beam.err ''
    expect_reports "$native_error"
}

banner() {
    awk '
        /^\*\* \(/ && !began { began = 1 }
        began && /^    / { exit }
        began { banner = banner $0 "\n" }
        END { sub(/[[:space:]]+$/, "", banner); print banner }
    ' "$1" | sed -E 's/#PID<[^>]+>/#PID/g'
}

expect_banner() {
    local file=$1 expected_banner=$2 value
    value=$(banner "$file") || exit
    [[ $value == "$expected_banner" ]] || { cat "$file" >&2; die "wrong error banner in $file"; }
}

adapters() {
    local app=$1 expects=$2 evidence
    evidence=$(artifact "$app" evidence) || exit
    jq -e --argjson wanted "$expects" '$wanted - (.adapters | keys) == []' \
        "$evidence/reachability.json" >/dev/null || die "missing $app adapters"
}

source_line() {
    grep -nF -- "$2" "$sources/$1.ex" | sed -n '1s/:.*//p'
}

line_contains() {
    local source_name=$1 line=$2 expected_text=$3
    [[ $line =~ ^[1-9][0-9]*$ ]] || die "invalid source line number $line"
    [[ $(sed -n "${line}p" "$sources/$source_name.ex") == *"$expected_text"* ]] ||
        die "wrong source location for $expected_text in $source_name:$line"
}

pair references references 'NativeActorReferences.main()' 0
expect_bytes "$stdout" $'true\ntrue\ntrue\ntrue\ntrue\nmatched reference\n'
adapters references '["erlang.make_ref/0", "Process.alive?/1", "Kernel.is_reference/1"]'

pair registry registry 'NativeActorRegistry.main()' 0
expect_bytes "$stdout" $'true\ntrue\ntrue\nfound by name\ntrue\ntrue\n'
registry_error() {
    pair registry registry 'NativeActorRegistry.main()' 1 "$1"
    expect_bytes "$stdout" ''
    expect_banner beam.err "$2"
    expect_banner "$stderr" "$2"
}
registry_error missing $'** (ArgumentError) errors were found at the given arguments:\n\n  * 1st argument: invalid destination'
registry_error unregister $'** (ArgumentError) errors were found at the given arguments:\n\n  * 1st argument: not a pid'
registry_error reserved '** (FunctionClauseError) no function clause matching in Process.register/2'
registry_error duplicate '** (ArgumentError) could not register #PID with name :second because it is not alive, the name is already taken, or it has already been given another name'
adapters registry '["Process.register/2", "Process.whereis/1", "Process.unregister/1"]'

exact monitors monitors 'NativeActorMonitors.main()' \
    $'normal\nfalse\nnoproc\nfinished\ntrue\nfalse\ntrue\nnormal\nfalse\nretained second tuple\nretained unrelated message\nnormal\nrequested\n' ''
adapters monitors '["erlang.monitor/2", "Process.demonitor/1", "erlang.demonitor/2", "erlang.spawn_monitor/1", "erlang.spawn_monitor/3"]'

for workers in 1 2; do
    test_env+=(EXN_WORKER_THREADS="$workers")
    exact process-dictionary process-dictionary 'NativeActorDictionary.main()' \
        $'nil\n"root"\nnil\nnil\nevaluated default\n"root"\n{"first", nil}\n{"second", nil}\n"root"\n:undefined\n:undefined\n:fallback\nnil\n:ready\n:undefined\nnil\n' ''
    unset 'test_env[-1]'
done
adapters process-dictionary '["Process.put/2", "Process.get/1", "Process.get/2", "Process.delete/1", "erlang.put/2", "erlang.get/1", "erlang.erase/1"]'

exact signals signals 'NativeActorSignals.main()' \
    $'false\ntrue\ntrue\nno exit signal\ntrue\ntrue\nabnormal\nfalse\nnormal\nfalse\ntrue\ntrue\nkill\nno exit signal\ntrue\nnoproc\ntrue\nkilled\ntrue\nshutdown\nno exit signal\ntrue\nnormal\nfailed\nfalse\nfalse\n' ''
for mode in invalid_flag missing_link; do
    pair signals signals 'NativeActorSignals.main()' 1 "$mode"
    expect_bytes "$stdout" ''
    case $mode in
        invalid_flag) message=$'** (ArgumentError) errors were found at the given arguments:\n\n  * 2nd argument: invalid value for this process flag' ;;
        missing_link) message=$'** (ErlangError) Erlang error: :noproc:\n\n  * 1st argument: the pid does not refer to an existing process' ;;
    esac
    expect_banner beam.err "$message"
    expect_banner "$stderr" "$message"
done
adapters signals '["erlang.spawn_link/1", "erlang.spawn_link/3", "erlang.link/1", "erlang.unlink/1", "erlang.process_flag/2", "erlang.exit/2"]'
pair signals signals "${logger}NativeActorSignals.main()" 0 unregistered_error
expect_bytes "$stdout" $'true\ntrue\nfalse\n'
expect_bytes beam.err ''
expect_banner "$stderr" $'** (ArgumentError) errors were found at the given arguments:\n\n  * 2nd argument: invalid value for this process flag'

exact reasons reasons 'NativeActorReasons.main()' $'caught throw\nreason payload\ntrue\n17\nlinked reason\n' ''

pair failures failures "${logger}NativeActorFailures.main()" 0
expect_bytes beam.err ''
expect_reports \
    $'** (RuntimeError) runtime message\n** (ArgumentError) argument message\n** (throw) {:data, [17, 32]}\n** (RuntimeError) nested message\n** (RuntimeError) deep message\n** (RuntimeError) varied message\n** (RuntimeError) anonymous message\n'
mapfile -t lines <"$stdout"
[[ ${lines[0]} == 'runtime message' && ${lines[1]} == runtime_failure &&
    ${lines[4]} == 'argument message' && ${lines[5]} == argument_failure &&
    ${lines[8]} == 'uncaught throw' && ${lines[9]} == transfer &&
    ${lines[12]} == 'nested message' && ${lines[13]} == result_or_failure &&
    ${lines[16]} == non_tail_to_error ]] || die 'wrong function failures'
for offset in 1 5 9 13 16; do
    location=${lines[offset+1]}
    [[ ${location##*/} == failures.ex ]] || die 'wrong failure source file'
    line_contains failures "${lines[offset+2]}" "def ${lines[offset]}("
done
printf '%s\n' "${lines[@]:19:6}" >progress
expect_bytes progress $'2\n8\nsibling progressed\nrescued in the parent\nparent cleanup\ncaught\n'
location=${lines[27]}
[[ ${#lines[@]} == 29 && ${lines[25]} == 'anonymous message' &&
    ${lines[26]} == '-spawn_anonymous/1-fun-0-' && ${location##*/} == failures.ex ]] ||
    die 'wrong anonymous failure'
line_contains failures "${lines[28]}" 'spawn_monitor(fn -> raise(message) end)'

match_failure() {
    pair match-failures failures "${logger}NativeActorFailures.matched()" 0 "$1"
    expect_bytes beam.err ''
    [[ $(<"$stdout") == "$2"$'\n'"$3"$'\n'* ]] || die "wrong match failure for $1"
}
match_failure case case_clause case_failure
match_failure assignment badmatch match_failure
match_failure try try_clause try_failure

with_failure() {
    local mode=$1 name=$2 arity=$3 count=$4
    pair with-failures failures "${logger}NativeActorFailures.with_frames()" 0 "$mode"
    expect_bytes beam.err ''
    expect_reports $'** (WithClauseError) no with clause matching:\n\n    {:payload, "with failure"}\n\n'
    mapfile -t lines <"$stdout"
    [[ ${#lines[@]} == "$((1 + count * 4))" && ${lines[0]} == else_clause &&
        ${lines[1]} == "-$name/"* && ${lines[2]} == "$arity" ]] || die "wrong with frames for $mode"
    if ((count == 2)); then
        [[ ${lines[5]} == "$name" && ${lines[4]} == "${lines[8]}" ]] || die 'wrong with caller frame'
    fi
}
with_failure tail with_tail 1 1
with_failure non-tail with_non_tail 2 2

with_frame_error=$'** (WithClauseError) no with clause matching:\n\n    {:payload, "café"}\n\n'
for mode in first second; do
    if [[ $mode == first ]]; then arity=1; else arity=2; fi
    pair with-frame-identity with-frame-identity "${logger}NativeWithFrameIdentity.main()" 0 distinct "$mode" retry other
    expect_bytes beam.err ''
    expect_reports "$with_frame_error"
    mapfile -t lines <"$stdout"
    [[ ${#lines[@]} == 4 && ${lines[0]} == '-distinct/3-fun-'* &&
        ${lines[1]} == "$arity" && ${lines[2]} == "$sources/with-frame-identity.ex" ]] ||
        die "wrong same-line with identity for $mode"
    line_contains with-frame-identity "${lines[3]}" 'NativeWithFrameExpansion.distinct(mode, input, retry)'
done

# Equal arity and a shared macro call site cannot distinguish these
# helpers by location. Compare both complete identities in expansion order.
ambiguous_frames=()
for mode in first second; do
    pair with-frame-identity with-frame-identity "${logger}NativeWithFrameIdentity.main()" 0 ambiguous "$mode" retry other
    expect_bytes beam.err ''
    expect_reports "$with_frame_error"
    mapfile -t lines <"$stdout"
    [[ ${#lines[@]} == 4 && ${lines[0]} == '-ambiguous/4-fun-'* &&
        ${lines[1]} == 2 && ${lines[2]} == "$sources/with-frame-identity.ex" ]] ||
        die "wrong equal-arity with identity for $mode"
    line_contains with-frame-identity "${lines[3]}" 'NativeWithFrameExpansion.ambiguous(mode, input, first, second)'
    ambiguous_frames+=("${lines[0]}")
done
[[ ${ambiguous_frames[0]} != "${ambiguous_frames[1]}" ]] || die 'reused one with helper'

for operator in and or; do
    if [[ $operator == and ]]; then boolean=false; else boolean=true; fi
    for value in on off café; do
        output_text=$boolean$'\n'
        if [[ $value == café ]]; then
            printf -v output_text '%s\ntrue\n%%BadBooleanError{term: {:payload, "café"}, operator: :%s}\n' "$operator" "$operator"
        fi
        exact rescue-bad-boolean bad-boolean 'NativeBadBoolean.rescue_bindings()' "$output_text" '' "$operator" "$value"
        pair bad-boolean bad-boolean "${logger}NativeBadBoolean.main()" 0 "$operator" "$value"
        expect_bytes beam.err ''
        if [[ $value == café ]]; then
            printf -v message '** (BadBooleanError) expected a boolean on left-side of "%s", got:\n\n    {:payload, "café"}\n\n' "$operator"
            expect_reports "$message"
            mapfile -t lines <"$stdout"
            [[ ${#lines[@]} == 5 && ${lines[0]} == "$operator" && ${lines[1]} == perform &&
                ${lines[2]} == 2 && ${lines[3]} == "$sources/bad-boolean.ex" ]] || die 'wrong bad boolean frame'
            line_contains bad-boolean "${lines[4]}" "perform(\"$operator\", value)"
        else
            expect_bytes "$stdout" $'normal\n'
            expect_reports ''
        fi
    done
done

(
    root="$work/frame-file"
    mkdir -p "$root/project" "$root/sibling" "$root/local-beam" "$root/outside-beam" || exit
    cp -- "$sources/bad-boolean.ex" "$root/project/bad-boolean.ex" || exit
    cd -- "$root/project" || exit
    run 0 elixirc "$PWD/bad-boolean.ex" -o "$root/local-beam"
    expect_reports ''
    run 0 elixirc "$sources/bad-boolean.ex" -o "$root/outside-beam"
    expect_reports ''
    origin=$(source_line bad-boolean 'def perform("and", value)') || die 'missing compiled actor frame origin'
    expression="${logger}NativeBadBoolean.main()"
    for variant in local outside; do
        if [[ $variant == local ]]; then
            executable=$(artifact bad-boolean-local executable) || exit
            file=bad-boolean.ex
        else
            executable=$(artifact bad-boolean executable) || exit
            file="$sources/bad-boolean.ex"
        fi
        printf -v output_text 'and\nperform\n2\n%s\n%s\n' "$file" "$origin"
        for directory in "$root/project" "$root/sibling"; do
            cd -- "$directory" || exit
            run 0 elixir -pa "$root/$variant-beam" -e "$expression" -- and café
            expect_bytes "$stdout" "$output_text"
            expect_reports ''
            run 0 "$executable" and café
            expect_bytes "$stdout" "$output_text"
            expect_reports $'** (BadBooleanError) expected a boolean on left-side of "and", got:\n\n    {:payload, "café"}\n\n'
        done
    done
    evidence=$(artifact bad-boolean-local evidence) || exit
    jq -e 'any(.[]; .source.file | startswith("/") and endswith("/bad-boolean.ex"))' \
        "$evidence/source-map.json" >/dev/null || die 'compiled actor filename replaced the original source map path'
) || exit

for mode in binary tuple; do
    expression=word
    if [[ $mode == tuple ]]; then expression='{:entry, word}'; fi
    line=$(source_line map-key "%{map | $expression => 2}") || die 'missing map update line'
    for word in present 'café 🍊'; do
        key=\"$word\"
        if [[ $mode == tuple ]]; then key="{:entry, $key}"; fi
        message="key $key not found"
        for kind in monitor rescue; do
            pair "$kind-map-key" map-key "${logger}NativeMapKey.${kind}_key()" 0 "$mode" "$word"
            expect_bytes beam.err ''
            if [[ $word == present ]]; then
                expect_bytes "$stdout" $'updated\n'
                expect_banner "$stderr" ''
            elif [[ $kind == monitor ]]; then
                printf -v output_text '%s\n%s\n' "$key" "$line"
                expect_bytes "$stdout" "$output_text"
                expect_banner "$stderr" "** (KeyError) $message"
            else
                printf -v output_text '%%KeyError{key: %s, term: nil, message: nil}\n%s\n' "$key" "$message"
                expect_bytes "$stdout" "$output_text"
                expect_banner "$stderr" ''
            fi
        done
    done
done

error='expected a function, got: {:invalid, "café"}'
exact catch-bad-function bad-function 'NativeBadFunction.caught()' $'27\ncleanup\n' '' valid café
exact catch-bad-function bad-function 'NativeBadFunction.caught()' \
    $'%BadFunctionError{term: {:invalid, "café"}}\n'"$error"$'\ncleanup\n' '' rescue café
exact catch-bad-function bad-function 'NativeBadFunction.caught()' $'{:invalid, "café"}\ncleanup\n' '' catch café
exact monitor-bad-function bad-function "${logger}NativeBadFunction.monitored()" $'27\nnormal\n' '' valid café
origin=$(source_line bad-function 'target.(27)') || die 'missing failure origin'
caller=$(source_line bad-function 'result = invoke(') || die 'missing failure caller'
printf -v output_text '%s\n%s\n' "$origin" "$caller"
exact monitor-bad-function bad-function "${logger}NativeBadFunction.monitored()" "$output_text" \
    "** (BadFunctionError) $error"$'\n' invalid café

for word in valid café; do
    expression="${logger}NativeMapUpdateFrame.main()"
    exact monitor-map-update map-update-frames "$expression" "$word"$'\nnormal\n' '' map "$word"
    pair monitor-map-update map-update-frames "$expression" 0 invalid "$word"
    expect_bytes beam.err ''
    mapfile -t lines <"$stdout"
    [[ ${#lines[@]} == 3 && ${lines[0]} == '&NativeMapUpdateFrame.print/1' &&
        ${lines[1]} == true && ${lines[2]} == true ]] || die 'wrong Map.update failure frame'
    printf -v error '** (BadMapError) expected a map, got:\n\n    {:invalid, "%s"}\n\n' "$word"
    expect_reports "$error"
    # The frame names the file of the Map each runs, as a stable relative
    # path: never the frontend's absolute build path.
    run 0 elixir -r "$sources/map-update-frames.ex" -e "$expression" -- invalid "$word" file
    mapfile -t lines <"$stdout"
    [[ ${lines[1]} == lib/map.ex ]] || die "BEAM Map.update frame names ${lines[1]}"
    run 0 "$(artifact monitor-map-update executable)" invalid "$word" file
    mapfile -t lines <"$stdout"
    [[ ${lines[1]} == frontend/stdlib/map.ex ]] || die "native Map.update frame names ${lines[1]}"
done

caller=$(source_line map-key-argument 'result = erlang_key(') || die 'missing map key caller'
for api in kernel map wrapped; do
    case $api in
        kernel) function=kernel_key ;;
        map) function=map_key ;;
        wrapped) function=erlang_key ;;
    esac
    origin=$(source_line map-key-argument "def $function(") || die 'missing map key origin'
    expected_caller='no caller'
    if [[ $api == wrapped ]]; then expected_caller=$caller; fi
    expression="${logger}NativeMapKeyArgument.main()"
    for word in present café; do
        exact monitor-map-key-argument map-key-argument "$expression" $'normal\n' '' "$api" map "$word"
    done
    printf -v output_text '%s\n%s\n%s\n' "$function" "$origin" "$expected_caller"
    exact monitor-map-key-argument map-key-argument "$expression" "$output_text" \
        $'** (BadMapError) expected a map, got:\n\n    {:bad, "café"}\n\n' "$api" invalid café
done

map_size_origin=$(source_line map-size 'def size(') || die 'missing map size origin'
map_size_caller=$(source_line map-size 'size = size(') || die 'missing map size caller'
for selection in direct wrapped; do
    expression="${logger}NativeActorMapSize.main()"
    exact monitor-map-size map-size "$expression" $'1\nnormal\n' '' "$selection" map café
    caller='no caller'
    if [[ $selection == wrapped ]]; then caller=$map_size_caller; fi
    printf -v output_text '%s\n%s\n' "$map_size_origin" "$caller"
    exact monitor-map-size map-size "$expression" "$output_text" \
        $'** (BadMapError) expected a map, got:\n\n    :not_a_map\n\n' "$selection" atom café
    exact monitor-map-size map-size "$expression" "$output_text" \
        $'** (BadMapError) expected a map, got:\n\n    "café"\n\n' "$selection" binary café
done

length_origin=$(source_line list-length 'def check_length(') || die 'missing length origin'
length_caller=$(source_line list-length 'length = check_length(') || die 'missing length caller'
length_error=$'** (ArgumentError) errors were found at the given arguments:\n\n  * 1st argument: not a list\n\n'
for selection in direct wrapped; do
    expression="${logger}NativeActorListLength.main()"
    exact monitor-list-length list-length "$expression" $'normal\n' '' "$selection" proper café
    caller='no caller'
    if [[ $selection == wrapped ]]; then caller=$length_caller; fi
    printf -v output_text '%s\n%s\n' "$length_origin" "$caller"
    for mode in improper tuple; do
        exact monitor-list-length list-length "$expression" "$output_text" "$length_error" "$selection" "$mode" café
    done
done

tuple_origin=$(source_line tuple-size 'def check_size(') || die 'missing tuple size origin'
tuple_caller=$(source_line tuple-size 'size = check_size(') || die 'missing tuple size caller'
tuple_error=$'** (ArgumentError) errors were found at the given arguments:\n\n  * 1st argument: not a tuple\n\n'
for selection in direct wrapped; do
    expression="${logger}NativeActorTupleSize.main()"
    exact monitor-tuple-size tuple-size "$expression" $'2\nnormal\n' '' "$selection" pair café
    exact monitor-tuple-size tuple-size "$expression" $'0\nnormal\n' '' "$selection" empty café
    caller='no caller'
    if [[ $selection == wrapped ]]; then caller=$tuple_caller; fi
    printf -v output_text '%s\n%s\n' "$tuple_origin" "$caller"
    for mode in binary atom; do
        exact monitor-tuple-size tuple-size "$expression" "$output_text" "$tuple_error" "$selection" "$mode" café
    done
done

element_origin=$(source_line tuple-element 'def fetch_element(') || die 'missing tuple element origin'
element_caller=$(source_line tuple-element 'element = fetch_element(') || die 'missing tuple element caller'
element_error=$'** (ArgumentError) errors were found at the given arguments:\n\n  * 2nd argument: not a tuple\n\n'
for selection in direct wrapped; do
    expression="${logger}NativeActorTupleElement.main()"
    exact monitor-tuple-element tuple-element "$expression" $'café\nnormal\n' '' "$selection" tuple café
    caller='no caller'
    if [[ $selection == wrapped ]]; then caller=$element_caller; fi
    printf -v output_text '%s\n%s\n' "$element_origin" "$caller"
    for mode in binary atom; do
        exact monitor-tuple-element tuple-element "$expression" "$output_text" "$element_error" "$selection" "$mode" café
    done
done
run 1 exn check "$sources/tuple-element.ex" --actor --entry NativeActorTupleElement.short_tuple/0 --diagnostics json
tail -n 1 "$stderr" | jq -e --arg file "$sources/tuple-element.ex" '
    .code == "EXN-TYPE" and .message == "tuple index 1 is out of bounds for a tuple of arity 1"
    and .span.file == $file and (.span.line > 0)
' >/dev/null || die 'wrong out-of-bounds tuple element diagnostic'

element_effects=$'tuple\nindex\n'
range_error=$'** (ArgumentError) errors were found at the given arguments:\n\n  * 1st argument: out of range'
type_error=$'** (ArgumentError) errors were found at the given arguments:\n\n  * 2nd argument: not a tuple'
both_errors=$range_error$'\n  * 2nd argument: not a tuple'
element_values=(':first' '"café"' '27')
for index in 0 1 2; do
    exact runtime-tuple-element runtime-tuple-element 'NativeRuntimeTupleElement.main()' \
        "$element_effects${element_values[index]}"$'\n' '' tuple "$index"
done
for values in 'tuple -1' 'tuple 3' 'empty 0' 'non 1' 'non -1' 'non -9223372036854775809'; do
    read -r kind index <<< "$values"
    expected=$range_error
    if [[ $kind == non ]]; then
        expected=$type_error
        if [[ $index == -* ]]; then expected=$both_errors; fi
    fi
    pair runtime-tuple-element runtime-tuple-element 'NativeRuntimeTupleElement.main()' 1 "$kind" "$index"
    expect_bytes "$stdout" "$element_effects"
    expect_banner beam.err "$expected"
    # A native program does not name the place of this error yet.
    expect_bytes "$stderr" "$expected"$'\n\n'
done
for values in 'tuple 3' 'non 1' 'non -1'; do
    read -r kind index <<< "$values"
    exact handled-tuple-element runtime-tuple-element 'NativeRuntimeTupleElement.handled()' \
        "$element_effects"$'caught badarg\n' '' catch "$kind" "$index"
done
exact handled-tuple-element runtime-tuple-element 'NativeRuntimeTupleElement.handled()' \
    "$element_effects""${both_errors#'** (ArgumentError) '}"$'\n\n' '' rescue non -1

runtime_element_origin=$(source_line runtime-tuple-element 'def fetch_element(') || die 'missing runtime tuple element origin'
runtime_element_caller=$(source_line runtime-tuple-element 'result = fetch_element(') || die 'missing runtime tuple element caller'
for selection in direct wrapped; do
    expression="${logger}NativeRuntimeTupleElement.monitored()"
    exact monitor-runtime-tuple-element runtime-tuple-element "$expression" \
        "$element_effects"$'"café"\nnormal\n' '' "$selection" tuple 1 2
    caller='no caller'
    if [[ $selection == wrapped ]]; then caller=$runtime_element_caller; fi
    printf -v output_text '%s%s\n%s\n' "$element_effects" "$runtime_element_origin" "$caller"
    exact monitor-runtime-tuple-element runtime-tuple-element "$expression" "$output_text" \
        "$range_error"$'\n\n' "$selection" tuple 9223372036854775807 9223372036854775808
    exact monitor-runtime-tuple-element runtime-tuple-element "$expression" "$output_text" \
        "$type_error"$'\n\n' "$selection" non 1 2
    exact monitor-runtime-tuple-element runtime-tuple-element "$expression" "$output_text" \
        "$both_errors"$'\n\n' "$selection" non -9223372036854775809 -9223372036854775808
done

atom_origin=$(source_line atom-binary 'def render_atom(') || die 'missing atom conversion origin'
atom_caller=$(source_line atom-binary 'result = render_atom(') || die 'missing atom conversion caller'
atom_error=$'** (ArgumentError) errors were found at the given arguments:\n\n  * 1st argument: not an atom\n\n'
expression="${logger}NativeActorAtomBinary.main()"
for selection in direct wrapped; do
    exact monitor-atom-binary atom-binary "$expression" $'café\nnormal\n' '' "$selection" atom café
    caller='no caller'
    if [[ $selection == wrapped ]]; then caller=$atom_caller; fi
    printf -v output_text '%s\n%s\n' "$atom_origin" "$caller"
    for mode in binary tuple; do
        exact monitor-atom-binary atom-binary "$expression" "$output_text" "$atom_error" "$selection" "$mode" café
    done
done
printf -v output_text '%s\nno caller\n' "$atom_origin"
exact monitor-atom-binary atom-binary "$expression" "$output_text" "$atom_error" binary-only binary café

bit_caller=$(source_line bit-size 'size = check_size(') || die 'missing bitstring size caller'
bit_error=$'** (ArgumentError) errors were found at the given arguments:\n\n  * 1st argument: not a bitstring\n\n'
for unit in bits bytes; do
    expression="${logger}NativeActorBitSize.main()"
    if [[ $unit == bits ]]; then
        origin=$(source_line bit-size 'IO.puts(bit_size(')
        binary_size=40 partial_size=3
    else
        origin=$(source_line bit-size 'IO.puts(:erlang.byte_size(')
        binary_size=5 partial_size=1
    fi
    for selection in direct wrapped; do
        exact monitor-bit-size bit-size "$expression" "$binary_size"$'\nnormal\n' '' "$unit" "$selection" binary café
        exact monitor-bit-size bit-size "$expression" "$partial_size"$'\nnormal\n' '' "$unit" "$selection" partial café
        caller='no caller'
        if [[ $selection == wrapped ]]; then caller=$bit_caller; fi
        printf -v output_text '%s\n%s\n' "$origin" "$caller"
        exact monitor-bit-size bit-size "$expression" "$output_text" "$bit_error" "$unit" "$selection" atom café
    done
done

for fixture in binary-part binary-part-pair; do
    entry=NativeActorBinaryPart.main
    if [[ $fixture == binary-part-pair ]]; then entry=NativeActorBinaryPartPair.main; fi
    part_origin=$(source_line "$fixture" 'binary_part(input,') || die 'missing binary part origin'
    part_caller=$(source_line "$fixture" 'result = slice(') || die 'missing binary part caller'
    for selection in direct wrapped; do
        caller='no caller'
        if [[ $selection == wrapped ]]; then caller=$part_caller; fi
        for bounds in '1 2' '3 -2' '-1 -1 2nd 2nd' '12 0 2nd generic' '2 19 3rd 2nd' '2 -19 3rd 2nd' \
            '9223372036854775808 0 2nd generic' '-9223372036854775809 0 2nd 2nd' \
            '2 -9223372036854775809 3rd 2nd'; do
            read -r position length argument pair_argument <<< "$bounds"
            if [[ $fixture == binary-part-pair ]]; then argument=$pair_argument; fi
            output_text=$'af\nnormal\n'
            message=''
            if [[ -n $argument ]]; then
                printf -v output_text '%s\n%s\n' "$part_origin" "$caller"
                if [[ $argument == generic ]]; then
                    message=$'** (ArgumentError) argument error\n'
                else
                    printf -v message '** (ArgumentError) errors were found at the given arguments:\n\n  * %s argument: out of range\n\n' "$argument"
                fi
            fi
            exact "monitor-$fixture" "$fixture" "${logger}${entry}()" \
                "$output_text" "$message" "$selection" "$position" "$length" café
        done
    done
done

for arity in two three; do
    function="slice_$arity"
    part_origin=$(source_line binary-part-union "def $function(") || die 'missing union binary part origin'
    wrapper="wrap_$arity"
    part_caller=$(source_line binary-part-union "result = $function(") || die 'missing union binary part caller'
    for selection in direct wrapped; do
        caller=$'no caller\n'
        if [[ $selection == wrapped ]]; then printf -v caller '%s\n%s\n' "$wrapper" "$part_caller"; fi
        for bounds in 'binary 1 2' 'tuple 0 1 type' 'tuple -1 1 type-and-position' 'binary -1 1 2nd' \
            'tuple -9223372036854775809 1 type-and-position' \
            'binary 99 1 2nd generic' 'binary 2 -19 3rd 2nd' 'binary 2 9223372036854775808 3rd 2nd'; do
            read -r kind position length failure pair_failure <<< "$bounds"
            if [[ $arity == two && -n $pair_failure ]]; then failure=$pair_failure; fi
            if [[ -z $failure ]]; then
                output_text=$'af\nnormal\n'
                message=''
            else
                printf -v output_text '%s\n%s\n%s' "$function" "$part_origin" "$caller"
                case $failure in
                    type|type-and-position)
                        message=$'** (ArgumentError) errors were found at the given arguments:\n\n  * 1st argument: not a binary\n'
                        if [[ $failure == type-and-position ]]; then
                            message+=$'  * 2nd argument: out of range\n'
                        fi
                        message+=$'\n'
                        ;;
                    generic)
                        message=$'** (ArgumentError) argument error\n'
                        ;;
                    *)
                        printf -v message '** (ArgumentError) errors were found at the given arguments:\n\n  * %s argument: out of range\n\n' "$failure"
                        ;;
                esac
            fi
            exact monitor-binary-part-union binary-part-union "${logger}NativeActorBinaryPartUnion.main()" \
                "$output_text" "$message" "$arity" "$selection" "$kind" "$position" "$length" café
        done
    done
done

branch_origin=$(source_line branch-closure 'def choose(') || die 'missing branch closure origin'
for tag in left right; do
    if [[ $tag == left ]]; then index=0; else index=1; fi
    printf -v output_text -- '-choose/1-fun-%s-\n%s\n' "$index" "$branch_origin"
    exact monitor-branch-closure branch-closure "${logger}BranchClosureProbe.main()" "$output_text" \
        $'** (RuntimeError) failure\n' "$tag"
done

integer_branch_origin=$(source_line integer-branch-closure 'def choose(') || die 'missing integer branch closure origin'
for tag in negative positive; do
    if [[ $tag == negative ]]; then index=0; else index=1; fi
    printf -v output_text -- '-choose/1-fun-%s-\n%s\n' "$index" "$integer_branch_origin"
    exact monitor-integer-branch-closure integer-branch-closure "${logger}IntegerBranchClosureProbe.main()" "$output_text" \
        $'** (RuntimeError) failure\n' "$tag"
done

for order in atom-first reverse; do
    chooser=choose
    if [[ $order == reverse ]]; then chooser=choose_reverse; fi
    mixed_origin=$(source_line mixed-branch-closure "def $chooser(") || die 'missing mixed branch closure origin'
    for tag in atom integer; do
        index=1
        if [[ $order:$tag == atom-first:atom || $order:$tag == reverse:integer ]]; then index=0; fi
        printf -v output_text -- '-%s/1-fun-%s-\n%s\n' "$chooser" "$index" "$mixed_origin"
        exact monitor-mixed-branch-closure mixed-branch-closure "${logger}MixedBranchClosureProbe.main()" \
            "$output_text" $'** (RuntimeError) failure\n' "$order" "$tag"
    done
done

binary_branch_expression="${logger}NativeBinaryBranchClosure.main()"
for style in direct reversed expanded; do
    origin=$(source_line binary-branch-closure "def $style(") || die 'missing binary branch closure origin'
    for tag in left café; do
        index=1
        if [[ $style:$tag == direct:left || $style:$tag == reversed:café || $style:$tag == expanded:left ]]; then index=0; fi
        printf -v output_text -- '-%s/1-fun-%s-\n%s\n' "$style" "$index" "$origin"
        exact monitor-binary-branch-closure binary-branch-closure "$binary_branch_expression" \
            "$output_text" $'** (RuntimeError) failure\n' "$style" "$tag"
    done
done
origin=$(source_line binary-branch-closure 'def shared_prefix(') || die 'missing binary branch boundary origin'
for tag in left leaf; do
    if [[ $tag == left ]]; then index=0; else index=1; fi
    printf -v output_text -- '-shared_prefix/1-fun-%s-\n%s\n' "$index" "$origin"
    exact monitor-binary-branch-closure binary-branch-closure "$binary_branch_expression" \
        "$output_text" $'** (RuntimeError) failure\n' shared_prefix "$tag"
done
origin=$(source_line binary-branch-closure 'def captured(') || die 'missing captured macro closure origin'
for tag in false true; do
    if [[ $tag == false ]]; then index=0; else index=1; fi
    printf -v output_text -- '-captured/2-fun-%s-\n%s\n' "$index" "$origin"
    exact monitor-binary-branch-closure binary-branch-closure "$binary_branch_expression" \
        "$output_text" $'** (RuntimeError) failure\n' captured "$tag"
    exact monitor-binary-branch-closure binary-branch-closure "$binary_branch_expression" $'live\nnormal\n' '' live "$tag"
done

message='no cond clause evaluated to a truthy value'
for value in first second missing; do
    output_text=$value$'\n'
    if [[ $value == missing ]]; then output_text=$'%CondClauseError{}\n'"$message"$'\n'; fi
    exact rescue-cond cond-clause 'NativeCondClause.rescue_cond()' "$output_text" '' "$value"
done
origin=$(source_line cond-clause '== "second"') || die 'missing cond failure origin'
caller=$(source_line cond-clause 'result = evaluate(value)') || die 'missing cond failure caller'
for mode in direct wrapped; do
    output_text=$'normal\n'
    if [[ $mode == wrapped ]]; then output_text=$'first\nnormal\n'; fi
    exact monitor-cond cond-clause "${logger}NativeCondClause.monitor_cond()" "$output_text" '' "$mode" first
    pair monitor-cond cond-clause "${logger}NativeCondClause.monitor_cond()" 0 "$mode" missing
    expect_bytes beam.err ''
    printf -v output_text 'evaluate\n%s\n' "$origin"
    if [[ $mode == wrapped ]]; then output_text+=$'wrapped\n'"$caller"$'\n'; fi
    expect_bytes "$stdout" "$output_text"
    expect_banner "$stderr" "** (CondClauseError) $message"
done

timeout_source="$sources/receive-timeout.ex"
timeout_caller=$(source_line receive-timeout 'result = selective(timeout)') || die 'missing receive timeout caller'
timeout_expression="${logger}NativeActorReceiveTimeout.main()"
timeout_error=$'** (ErlangError) Erlang error: :timeout_value\n'
for mode in wait selective wrapped; do
    function=$mode
    if [[ $mode == wrapped ]]; then function=selective; fi
    origin=$(source_line receive-timeout "def $function(") || die 'missing receive timeout origin'
    printf -v output_text 'timeout_value\n%s\n%s\n%s\n' "$function" "$timeout_source" "$origin"
    if [[ $mode == wrapped ]]; then
        printf -v output_text '%swrapped\n%s\n%s\n' "$output_text" "$timeout_source" "$timeout_caller"
    fi
    for timeout in -1 4294967296 123456789012345678901 -123456789012345678901; do
        exact monitor-receive-timeout receive-timeout "$timeout_expression" "$output_text" "$timeout_error" "$mode" "$timeout"
    done
done
for mode in wait wrapped; do
    exact monitor-receive-timeout receive-timeout "$timeout_expression" $'timed out\n:normal\n' '' "$mode" 0
done
exact monitor-receive-timeout receive-timeout "$timeout_expression" \
    $'matched before timeout validation\n:normal\n' '' primed -1

call_origin=$(source_line receive-timeout 'IO.puts("called in message arm")') || die 'missing message arm call'
call_wrapper=$(source_line receive-timeout 'result = with_call(timeout)') || die 'missing receive wrapper call'
for mode in called called-wrapped; do
    printf -v output_text 'timeout_value\nwith_call\n%s\n%s\n' "$timeout_source" "$call_origin"
    if [[ $mode == called-wrapped ]]; then
        printf -v output_text '%scalled_wrapper\n%s\n%s\n' "$output_text" "$timeout_source" "$call_wrapper"
    fi
    exact monitor-receive-timeout receive-timeout "$timeout_expression" "$output_text" "$timeout_error" "$mode" -1
done
exact monitor-receive-timeout receive-timeout "$timeout_expression" $':normal\n' '' called 0
exact monitor-receive-timeout receive-timeout "$timeout_expression" $'timed_out\n:normal\n' '' called-wrapped 0
exact monitor-receive-timeout receive-timeout "$timeout_expression" \
    $'called in message arm\nreceived\n:normal\n' '' called-primed -1

for mode in tail-call multiple; do
    case $mode in
        tail-call) function=tail_call; marker='def tail_call(timeout)' ;;
        multiple) function=multiple_arms; marker='IO.puts("called among multiple arms")' ;;
    esac
    origin=$(source_line receive-timeout "$marker") || die 'missing receive boundary origin'
    printf -v output_text 'timeout_value\n%s\n%s\n%s\n' "$function" "$timeout_source" "$origin"
    exact monitor-receive-timeout receive-timeout "$timeout_expression" "$output_text" "$timeout_error" "$mode" -1
done

origin=$(source_line function-clause 'def choose("known"') || die 'missing function clause origin'
caller=$(source_line function-clause 'result = choose(value') || die 'missing function clause caller'
for mode in direct wrapped; do
    for value in missing known xy; do
        pair monitor-function-clause function-clause "${logger}NativeFunctionClause.monitor_clause()" 0 "$mode" "$value"
        expect_bytes beam.err ''
        error=''
        if [[ $value == missing ]]; then
            printf -v output_text 'choose\n%s\n' "$origin"
            if [[ $mode == wrapped ]]; then output_text+=$'wrapped\n'"$caller"$'\n'; fi
            error='** (FunctionClauseError) no function clause matching in NativeFunctionClause.choose/2'
        else
            output_text=$'normal\n'
            if [[ $mode == wrapped ]]; then
                if [[ $value == known ]]; then output_text=$'found\n'"$output_text"; else output_text=$'two\n'"$output_text"; fi
            fi
        fi
        expect_bytes "$stdout" "$output_text"
        expect_banner "$stderr" "$error"
    done
done

for operator in div rem; do
    if [[ $operator == div ]]; then function=divide; else function=remainder; fi
    for value in 17 -1208925819614629174706176 1208925819614629174706176; do
        pair arithmetic-failures failures "${logger}NativeActorFailures.arithmetic()" 0 "$operator" "$value"
        expect_bytes beam.err ''
        [[ $(<"$stdout") == "$operator"$'\n'"$function"$'\n'* ]] || die 'wrong arithmetic failure'
    done
done

pair anonymous-frames failures "${logger}NativeActorFailures.distinct_frames()" 0 first second
expect_bytes beam.err ''
grep -Fq -- '-launch_distinct/2-fun-0-' "$stdout" || die 'missing first closure name'
grep -Fq -- '-launch_distinct/2-fun-1-' "$stdout" || die 'missing second closure name'

check_same_line() {
    local app=$1 expression=$2 launcher=$3 left=$4 right=$5
    shift 5
    pair "$app" failures "$expression" 0 "$@"
    expect_bytes beam.err ''
    mapfile -t lines <"$stdout"
    [[ ${#lines[@]} == 8 && ${lines[0]} == "$left" && ${lines[4]} == "$right" &&
        ${lines[1]} == "-$launcher-fun-1-" && ${lines[5]} == "-$launcher-fun-0-" &&
        ${lines[2]} == "$sources/failures.ex" && ${lines[6]} == "${lines[2]}" &&
        ${lines[3]} == "${lines[7]}" ]] || die "wrong source identities in $app"
}
check_same_line same-line-frames "${logger}NativeActorFailures.same_line_frames()" \
    launch_same_line/0 'same-line first' 'same-line second'
line_contains failures "${lines[3]}" 'defp launch_same_line'
check_same_line captured-same-line-frames "${logger}NativeActorFailures.captured_same_line_frames()" \
    launch_captured_same_line/2 α β α β
check_same_line captured-same-line-frames "${logger}NativeActorFailures.captured_same_line_frames()" \
    launch_captured_same_line/2 same same same same

line=$(source_line tuple-frames 'defp triple(') || die 'missing tuple closure line'
printf -v direct_frames '%s\n' '-triple/1-fun-2-' "$line" '-triple/1-fun-1-' "$line" '-triple/1-fun-0-' "$line"
line=$(source_line tuple-frames 'defp bound_triple(') || die 'missing bound tuple closure line'
printf -v bound_frames '%s\n' '-bound_triple/1-fun-2-' "$line" '-bound_triple/1-fun-0-' "$line" '-bound_triple/1-fun-1-' "$line"
for word in same café; do
    printf -v error '** (RuntimeError) %s\n' "$word" "$word" "$word"
    exact tuple-frames tuple-frames "${logger}NativeTupleFrames.main()" "$direct_frames" "$error" "$word"
    exact tuple-frames tuple-frames "${logger}NativeTupleFrames.main()" "$bound_frames" "$error" bound "$word"
done

for selection in first second; do
    pair local-call-frames local-call-frames "${logger}NativeLocalCallFrame.main()" 0 "$selection"
    expect_bytes beam.err ''
    if [[ $selection == first ]]; then closure='-pair/0-fun-1-'; else closure='-pair/0-fun-0-'; fi
    printf -v output_text '%s\n0\n%s\n0\n' "$selection" "$closure"
    expect_bytes "$stdout" "$output_text"
    expect_banner "$stderr" '** (RuntimeError) failed'
done
exact races races 'NativeActorRaces.main()' $'registration, monitor, and unlink races passed\n' ''
exact isolation isolation "${logger}NativeActorIsolation.main()" \
    $'worker failed\nworker failed\ntrue\noriginal\nfirst,second\ntrue\nsibling finished\ntrue\n' \
    $'** (RuntimeError) worker failed\n'
pair messages messages 'NativeActorMessages.main()' 0
expect_bytes beam.err ''
expect_reports ''
pair no-return no-return 'NoReturnServer.main()' 0
# A server that stops, and a sleep that ends, do return.
while IFS='|' read -r entry line detail; do
    run 1 exn check "$sources/no-return.ex" --actor --entry "NoReturnServer.$entry/0" --diagnostics json
    tail -n 1 "$stderr" | jq -e --argjson line "$line" --arg detail "$detail" '
        .code == "EXN-TYPE-CONTRACT" and .span.line == $line and (.message | contains($detail))
    ' >/dev/null || { cat "$stderr" >&2; die "wrong no_return() diagnostic for $entry"; }
done <<'CASES'
stops|42|expected no_return() for the return value of NoReturnServer.stopping/1
wakes|51|expected no_return() for the return value of NoReturnServer.waking/0
CASES

printf 'Local actor references, name registration, monitors, and typed exit signals passed\n'
