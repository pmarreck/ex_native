#!/usr/bin/env bash
# shellcheck disable=SC2016
set -uo pipefail

# shellcheck source=tests/cli-helpers.sh
source "$1" || exit
fixtures=$2
paths=$3
baseline=$4
frontend=$5
default_argument_reference=$7
out=$6
setup m1
for variable in XDG_CONFIG_HOME XDG_DATA_HOME XDG_STATE_HOME XDG_CACHE_HOME XDG_RUNTIME_DIR; do
    mkdir -m 700 -- "$work/$variable" || exit
    test_env+=("$variable=$work/$variable")
done

compiler() {
    local status=$1 command=$2 source_file=$3 entry=$4
    shift 4
    run "$status" exnative "$command" "$source_file" --entry "$entry" --target native "$@"
}

artifact() {
    jq -er --arg key "$1" --arg field "$2" '.[$key][$field]' "$paths"
}

check_json() {
    local file=$1
    shift
    jq -e "$@" "$file" >/dev/null || { cat "$file" >&2; die 'unexpected JSON'; }
}

check_exchange() {
    cat >wire.ex <<'ELIXIR'
defmodule NativeWireFixture do
  IO.puts("capture output")
  def main, do: {:tag, 9007199254740993, -0.0, <<0, 255>>, :"::"}
end
ELIXIR
    local -a scripts=()
    local name frame size format_high format_low a b c d files packet frontend_path member text
    # Single-file compilation needs the standard library and its tracer.
    # Loading the Mix and Erlang project frontend here delays every check.
    cp -R --no-preserve=mode,ownership -- "$frontend" "$work/single-file-frontend" || exit
    cat > "$work/single-file-frontend/project.exs" <<'ELIXIR' || exit
raise "single-file compilation loaded the project frontend"
ELIXIR
    for frame in first.frame second.frame; do
        frontend_path=$frontend
        if [[ $frame == second.frame ]]; then
            frontend_path=$work/single-file-frontend
        fi
        scripts=()
        for name in capture bindings closures enumerable_delegates exchange; do
            scripts+=(-r "$frontend_path/$name.exs")
        done
        run 0 elixir "${scripts[@]}" "$frontend_path/main.exs" "$work/wire.ex" "$work/$frame"
        expect_bytes "$stdout" $'capture output\n'
        expect_bytes "$stderr" ''
        [[ $(head -c 4 "$frame") == EXNF ]] || die 'bad exchange magic'
        # Protocol 2: a file table section, then the packet section, each
        # with a big-endian length.
        od -An -tu1 -j4 -N6 "$frame" >frame-header || exit
        read -r format_high format_low a b c d <frame-header || die 'truncated exchange header'
        [[ $format_high == 0 && $format_low == 2 && $d =~ ^[0-9]+$ ]] || die 'bad exchange header'
        files=$((a << 24 | b << 16 | c << 8 | d))
        od -An -tu1 -j$((10 + files)) -N4 "$frame" >frame-header || exit
        read -r a b c d <frame-header || die 'truncated exchange packet header'
        [[ $d =~ ^[0-9]+$ ]] || die 'bad exchange packet header'
        packet=$((a << 24 | b << 16 | c << 8 | d))
        size=$(stat -c '%s' "$frame") || exit
        (( packet == size - 14 - files )) || die 'bad exchange section lengths'
        head -c $((10 + files)) "$frame" | tail -c "$files" >"$frame.files" || exit
        tail -c +$((15 + files)) "$frame" >"$frame.packet" || exit
        # The packet names the directory of the frontend that wrote it, whose
        # own files a program's stack frames and source-map.json name relative
        # to it. That value is the one part of the exchange that depends on
        # where the frontend is, so the frames are compared without it.
        check_json "$frame.packet" --arg directory "$frontend_path" '.frontend_directory == $directory'
        member="\"frontend_directory\":$(jq -cn --arg directory "$frontend_path" '$directory')" || exit
        IFS= read -r -d '' text <"$frame.packet"
        [[ $text == *"$member"* && ${text#*"$member"} != *"$member"* ]] ||
            die 'the exchange packet does not name its frontend directory exactly once'
        printf '%s' "${text/"$member"/\"frontend_directory\":null}" >"$frame.rest" || exit
    done
    cmp -s first.frame.files second.frame.files || die 'source exchange file tables changed between invocations'
    cmp -s first.frame.rest second.frame.rest || die 'source exchange bytes changed between invocations'
    # The writer stops after the table and the reader drains to EOF, so no
    # stage can fail on a closed pipe however the writes are split.
    head -c $((10 + files)) first.frame | tail -c "$files" >files.json || exit
    tail -c +$((15 + files)) first.frame >packet.json || exit
    check_json files.json --arg path "$work/wire.ex" '.[0] == $path'
    # Spans leave out unknown end positions instead of writing null.
    check_json packet.json '[.. | objects | to_entries[] | select(.key == "end_line" or .key == "end_column") | .value] | all(. != null)'
    check_json packet.json '
        .status == "ok" and .diagnostics == [] and (.functions | length == 1) and
        (.functions[0] |
            [.module, .name, .arity] == ["NativeWireFixture", "main", 0] and
            (.implementation.body |
                .span.file == 0 and .span.line == 3 and .node.kind == "tuple" and
                [.node.items[].node] == [
                    {kind: "atom", value: "tag"},
                    {kind: "integer", decimal: "9007199254740993"},
                    {kind: "float", bits: "8000000000000000"},
                    {kind: "binary", hex: "00ff"},
                    {kind: "atom", value: "::", inspected: ":\"::\""}
                ]
            )
        )
    '
}

check_exchange
jq -er 'keys[]' "$paths" >declared || exit
printf '%s\n' calls defaults hello pruned puts sigil >expected-apps
cmp -s declared expected-apps || die 'required M1 applications differ'
find "$fixtures" -maxdepth 1 -name '*.ex' -printf '%f\n' | sed 's/\.ex$//' | LC_ALL=C sort >fixture-names || exit
{ cat expected-apps; printf '%s\n' actor unsupported duplicate-default; } | LC_ALL=C sort >expected-fixtures || exit
cmp -s fixture-names expected-fixtures || die 'required M1 fixtures differ'

: >results.jsonl
check_application() {
    local name=$1 entry=$2 application evidence graph package line_count size
    shift 2
    local module=${entry%%.*} source_file=$fixtures/$name.ex
    printf '%b' "$1" >oracle.out || exit
    run 0 elixir -r "$source_file" -e "$module.main()"
    cmp -s "$stdout" oracle.out || die "wrong Elixir output for $name"

    application=$(artifact "$name" executable) && evidence=$(artifact "$name" evidence) || exit
    run 0 env -i PATH=/unavailable LC_ALL=C "$application"
    cmp -s "$stdout" oracle.out || die "$name differs from Elixir"
    expect_bytes "$stderr" ''
    run 0 readelf -hlWd "$application"
    grep -Fq 'Advanced Micro Devices X86-64' "$stdout" || die "bad architecture for $name"
    if grep -Eq '\b(INTERP|NEEDED|RPATH|RUNPATH)\b' "$stdout"; then die "dynamic dependency in $name"; fi
    if grep -aFq /nix/store/ "$application"; then die "embedded Nix path in $name"; fi

    local metadata=$evidence/cargo-metadata.json
    # The runtime alternatives enabled by default, as the resolver reports them.
    check_json "$metadata" --argjson features "${EXN_EXPECTED_FEATURES:-[]}" '
        (.packages | length == 1) and (.packages[0].name == "exnative-application") and
        (.packages[0].dependencies == []) and
        (.packages[0].id as $id | .resolve.nodes | length == 1 and
            (.[0] | .id == $id and .deps == [] and .features == $features))
    '
    package=$(jq -er '.packages[0].id' "$metadata") || exit
    check_json "$evidence/cargo-build.jsonl" -s --arg package "$package" '
        map(select(.reason == "compiler-artifact")) | length == 1 and
        (.[0] | .package_id == $package and (.fresh | not))
    '
    graph=$evidence/reachability.json
    check_json "$graph" --arg entry "$entry" '
        .entry == $entry and .dependencies == [] and
        .capabilities == {stdout: (.adapters["IO.puts/1"] + ["stdout"])} and
        .adapters["IO.puts/1"][0] == $entry
    '
    compiler 0 check "$source_file" "$entry"
    expect_bytes "$stdout" ''
    compiler 0 explain-reachability "$source_file" "$entry"
    # Only the direct CLI has the source occurrence table. Check it
    # independently of the program graph, which must match in full.
    check_json "$stdout" --slurpfile expected_graph "$graph" --arg file "$source_file" --arg module "Elixir.$module" '
        del(.source_aliases) == $expected_graph[0] and
        (.source_aliases |
            all(.file == $file and .line > 0 and .column > 0) and
            any(.atom == $module and .role == "definition" and .confirmed_call == false) and
            any(.atom == "Elixir.IO" and .role == "call" and .confirmed_call) and
            all(.[] | select(.confirmed_call); .role == "call"))
    '
    if [[ $name == sigil ]]; then
        check_json "$stdout" '.source_aliases |
            any(.atom == "Elixir.NativeSigils" and .role == "directive" and .confirmed_call == false)'
    fi
    if [[ $name == defaults ]]; then
        # Rust supplies the wrapper and expands the attribute itself.
        # Pin both provenance reports and compare every other field.
        check_json "$graph" '
            .original == {} and .original_macro_expansions == {} and
            .unmeasured_macro_functions == []
        '
        check_json "$default_argument_reference" --slurpfile expected_graph "$graph" '
            . == ($expected_graph[0] + {
                original: {"injected:elixir_def": ["Defaults.output/0"]},
                original_macro_expansions: {"Defaults.output/0": {"Kernel.@/1": 2}}
            })
        '
    fi
    line_count=$(wc -l <"$evidence/main.rs") || exit
    check_json "$evidence/source-map.json" --arg suffix "$name.ex" --argjson lines "$line_count" '
        length > 0 and all(.[]; .generated_line >= 1 and .generated_line <= $lines and
            (.source.file | endswith($suffix)) and .source.line >= 1 and (.node | length > 0))
    '
    size=$(stat -Lc %s "$application") || exit
    jq -nc --arg key "$name" --argjson bytes "$size" '
        {key: $key, value: {$bytes, compiled_packages: ["exnative-application"], features: []}}
    ' >>results.jsonl || exit
}
check_application hello Hello.main/0 'hello world\n'
check_application pruned Hello.main/0 'hello world\n'
check_application puts PutCases.main/0 'café\nready\n-47\n\nend\n\nleft\x00right\n\ninner\nok\n'
check_application calls Calls.main/0 'from a cross-module call\n'
check_application defaults Defaults.main/0 'from a default argument\nfrom an explicit argument\n'
check_application sigil NativeSigil.main/0 'CAFÉ\n'

run 0 exnative explain-reachability "$fixtures/hello.ex" --native
check_json "$stdout" '.entry == "Hello.main/0"'

cat >ambiguous.ex <<'ELIXIR'
defmodule FirstEntry do
  def main, do: IO.puts("first")
end

defmodule SecondEntry do
  def main, do: IO.puts("second")
end
ELIXIR
run 1 exnative check ambiguous.ex --native --diagnostics json
check_json "$stderr" '
    .code == "EXN-ENTRY" and (.message | contains("FirstEntry.main/0, SecondEntry.main/0"))
'
run 0 exnative explain-reachability ambiguous.ex --native --entry SecondEntry.main/0
check_json "$stdout" '.entry == "SecondEntry.main/0"'

cat >no-entry.ex <<'ELIXIR'
defmodule NoEntry do
  def main(_), do: :wrong_arity
  defp main, do: :private
  def other, do: main()
end
ELIXIR
run 1 exnative check no-entry.ex --native --diagnostics json
check_json "$stderr" '.code == "EXN-ENTRY" and (.message | contains("no public main/0"))'

cat >script.exs <<'ELIXIR'
defmodule ScriptEntry do
  def main, do: IO.puts("main entry")
  def start, do: IO.puts("script entry")
end

ScriptEntry.start()
ELIXIR
run 0 exnative explain-reachability script.exs --native
expect_bytes "$stderr" ''
check_json "$stdout" '.entry == "ScriptEntry.start/0"'
compiler 0 explain-reachability script.exs ScriptEntry.main/0
expect_bytes "$stderr" ''
check_json "$stdout" '.entry == "ScriptEntry.main/0"'

hello=$(artifact hello executable) && pruned=$(artifact pruned executable) || exit
cmp -s "$hello" "$pruned" || die 'unreached code changed the executable'
hello_evidence=$(artifact hello evidence) && pruned_evidence=$(artifact pruned evidence) || exit
cmp -s "$hello_evidence/main.rs" "$pruned_evidence/main.rs" || die 'unreached code changed emitted Rust'
for word in spawn tokio ibig unreachable puts_integer puts_atom pcre2_compile_8 unicode_segmentation split_words exnative_float_short \
    ArithmeticCall ArithmeticOperands ArithmeticSite integer_binary_at integer_zero_divisor \
    IDENTIFIER_RANGES CANONICAL_DECOMPOSITION; do
    if grep -Fq "$word" "$hello_evidence/main.rs"; then die "unreachable $word was emitted"; fi
done
check_json "$pruned_evidence/reachability.json" '
    .excluded_functions == ["Hello.unreachable/0", "UnreachedText.float/1", "UnreachedText.graphemes/0",
        "UnreachedText.regex/0", "UnreachedText.words/0"]
'
baseline_bytes=$(stat -c '%s' "$baseline/bin/handwritten-hello") || exit
hello_bytes=$(stat -Lc '%s' "$hello") || exit
budget_bytes=$((baseline_bytes / 4))
if ((budget_bytes < 32768)); then budget_bytes=32768; fi
overhead_bytes=$((hello_bytes - baseline_bytes))
((overhead_bytes <= budget_bytes)) || die 'hello exceeded its size budget'

compiler 1 check "$fixtures/actor.ex" ActorCase.main/0 --diagnostics json
check_json "$stderr" '
    .code == "EXN-TARGET" and .path[:2] == ["ActorCase.main/0", "ActorCase.worker/0"] and
    .path[-1] == "actors" and .span.line == 3 and .span.column > 1
'
compiler 0 check "$fixtures/unsupported.ex" Unsupported.finite_list/0
compiler 1 check "$fixtures/unsupported.ex" Unsupported.main/0 --diagnostics json
check_json "$stderr" '
    .code == "EXN-UNSUPPORTED" and (.message | contains("prepending to a recursive list")) and
    .span.line == 6 and .path == ["Unsupported.main/0"]
'

cat >invalid.ex <<'ELIXIR'
defmodule Broken do
  def main, do: :ok
  def uncalled, do: missing()
end
ELIXIR
compiler 1 check "$work/invalid.ex" Broken.main/0 --diagnostics json
check_json "$stderr" -s 'any(.[]; .code == "EXN-SOURCE" and .severity == "error" and
    .span.line == 3 and .span.column == 21 and .span.end_line == 3 and .span.end_column == 28 and
    (.message | contains("missing/0")))'
compiler 1 check "$work/invalid.ex" Broken.main/0
grep -Fq '3 |   def uncalled, do: missing()' "$stderr" || die 'missing source excerpt'
grep -Fq '  |                     ^^^^^^^' "$stderr" || die 'missing source underline'
if grep -Fq $'\e[' "$stderr"; then die 'unexpected color in noninteractive output'; fi

cat >deprecated-sigil.ex <<'ELIXIR'
defmodule DeprecatedSigil do
  def main, do: :ok
  def regex, do: ~R/item/
end
ELIXIR
compiler 0 check "$work/deprecated-sigil.ex" DeprecatedSigil.main/0 --diagnostics json
check_json "$stderr" -s --arg path "$work/deprecated-sigil.ex" 'any(.[];
    .severity == "warning" and (.message | contains("~R/.../ is deprecated")) and .span.file == $path and .span.line == 3)'
run 1 elixir -r "$fixtures/duplicate-default.ex" -e ':ok'
grep -Fq 'defines defaults multiple times' "$stderr" || die 'Elixir did not reject duplicate defaults'
compiler 1 check "$fixtures/duplicate-default.ex" DuplicateDefault.main/0 --diagnostics json
check_json "$stderr" -s 'any(.[]; .code == "EXN-SOURCE" and .span.line == 4 and
    (.message | contains("defines defaults multiple times")))'

cat >macro-failure.ex <<'ELIXIR'
defmodule RaiseMacro do
  defmacro explode, do: raise("expansion failed")
end
defmodule BrokenExpansion do
  require RaiseMacro
  def main, do: RaiseMacro.explode()
end
ELIXIR
compiler 1 check "$work/macro-failure.ex" BrokenExpansion.main/0 --diagnostics json
check_json "$stderr" -s 'any(.[]; .code == "EXN-SOURCE" and (.message | contains("expansion failed")))'
run 2 exnative check
[[ $(<"$stderr") == 'error[EXN-INVOCATION]'* ]] || die 'missing invocation diagnostic'

# Settings resolve through the command line, the environment, the project's
# exnative.json, and the global config.json (decision 0009). XDG_CONFIG_HOME
# points into this run's directory, so the global file is isolated.
mkdir -p cfg/app || exit
cp "$fixtures/hello.ex" cfg/app/hello.ex && chmod u+w cfg/app/hello.ex || exit
run 2 exnative check cfg/app/hello.ex --diagnostics json
last_diagnostic EXN-INVOCATION 'choose --native or --actor, set EXN_TARGET, or save a target with --save; see exn config'
run 2 exnative check cfg/app/hello.ex --save --diagnostics json
last_diagnostic EXN-CONFIG 'saving needs a setting on the command line, such as --actor'
[[ ! -e cfg/app/exnative.json ]] || die 'a failed save wrote the project configuration'
run 0 exnative check cfg/app/hello.ex --native --persist --diagnostics json
check_json "$stderr" -s 'any(.[]; .code == "EXN-CONFIG" and .severity == "info" and
    .message == "saved target=native to cfg/app/exnative.json")'
[[ $(jq -r .target cfg/app/exnative.json) == native ]] || die 'project configuration not saved'
run 0 exnative check cfg/app/hello.ex --diagnostics json
run 0 exnative config cfg/app --json
check_json "$stdout" '.project.exists and .settings == [{"name": "target", "value": "native",
    "source": "project configuration", "without_value": "required: choose --native or --actor",
    "values": ["native", "actor"], "variable": "EXN_TARGET"}]'
run 0 exnative configs cfg/app --actor --save-global --json
[[ $(jq -r .target XDG_CONFIG_HOME/exnative/config.json) == actor ]] || die 'global configuration not saved'
check_json "$stdout" '.settings[0].source == "command line" and .global.exists and
    .global.directory_from == "XDG_CONFIG_HOME"'
run 0 exnative config cfg/app --json
check_json "$stdout" '.settings[0].value == "native" and .settings[0].source == "project configuration"'
run 0 env EXN_TARGET=actor exnative config cfg/app --json
check_json "$stdout" '.settings[0].value == "actor" and .settings[0].source == "environment"'
mv cfg/app/exnative.json cfg/project.json || exit
run 0 exnative config cfg/app --json
check_json "$stdout" '(.project.exists | not) and .settings[0].value == "actor" and
    .settings[0].source == "global configuration"'
run 0 exnative config cfg/app
grep -Eq '^target +actor +global configuration +native, actor +EXN_TARGET$' "$stdout" ||
    { cat "$stdout" >&2; die 'exn config does not show the global target'; }
run 2 env EXN_TARGET=beam exnative check cfg/app/hello.ex --diagnostics json
last_diagnostic EXN-CONFIG 'invalid target "beam" from the EXN_TARGET environment variable; use native or actor'
printf '{"target": 3, "later": true}\n' >cfg/app/exnative.json || exit
run 2 exnative config cfg/app --json
last_diagnostic EXN-CONFIG 'target in cfg/app/exnative.json must be a string, not 3'
printf '{"target": "actor", "later": {"kept": [1]}}\n' >cfg/app/exnative.json || exit
run 0 exnative config cfg/app --native --save --json
check_json cfg/app/exnative.json '. == {"target": "native", "later": {"kept": [1]}}'
check_json "$stdout" '.project.unknown_keys == ["later"]'
run 0 env PF=mswin-arm64 exnative --about
[[ $(wc -l <"$stdout") == 1 && $(<"$stdout") == *'PF=linux-amd64 VARIANT=musl'* ]] || die 'wrong platform identity'
# Each command answers --help and -h with its own usage lines.
for command in check build run emit-rust explain-reachability config version; do
    for flag in --help -h; do
        run 0 exnative "$command" "$flag"
        grep -q "^  exn $command\( \|\$\)" "$stdout" && grep -Fqx 'exn --help describes every option.' "$stdout" ||
            { cat "$stdout" "$stderr" >&2; die "exn $command $flag does not show its usage"; }
        awk -v command="$command" '/^  exn / && $2 != command {exit 1}' "$stdout" ||
            die "exn $command $flag includes another command's usage"
    done
done
run 2 exnative frobnicate --help

cat >chatter.ex <<'ELIXIR'
defmodule Chat do
  IO.puts("compile phase")
  def main, do: IO.puts("run phase")
end
ELIXIR
compiler 0 emit-rust "$work/chatter.ex" Chat.main/0 --out-dir "$work/emitted" --diagnostics json --warnings-as-errors
expect_bytes "$stdout" ''
check_json "$stderr" '.code == "EXN-FRONTEND-OUTPUT" and .severity == "info" and .message == "stdout: compile phase"'
[[ -f emitted/Cargo.toml && -f emitted/src/main.rs ]] || die 'emit-rust did not produce a project'
printf keep >emitted/do-not-overwrite
compiler 1 emit-rust "$work/chatter.ex" Chat.main/0 --out-dir "$work/emitted"
[[ $(<emitted/do-not-overwrite) == keep ]] || die 'emit-rust replaced an existing project'

mkdir "$out" || exit
jq -s --argjson baseline_bytes "$baseline_bytes" --argjson overhead_bytes "$overhead_bytes" \
    --argjson budget_bytes "$budget_bytes" '{applications: from_entries, $baseline_bytes, $overhead_bytes, $budget_bytes}' \
    results.jsonl >"$out/report.json" || exit

printf 'ExNative M1 compiler and differential fixtures passed\n'
