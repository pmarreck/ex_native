#!/usr/bin/env bash
set -euo pipefail
sources=$1
pcre=$2
ryu=$3
fixtures=$sources/m0
sdk=$sources/m1/fixtures
exn emit-rust "$fixtures/independent-capture.ex" --native --out-dir callback
cargo build --manifest-path callback/Cargo.toml --offline --frozen
for choice in left right missing; do
  env -i PATH=/unavailable EXN_CALLBACK="$choice" callback/target/debug/exnative-application >actual
  printf '%s\n' "$choice" | diff -u - actual
done
# The maps have different field sets but neither can contain a struct tag.
exn emit-rust "$fixtures/independent-capture.ex" --native --entry NestedOptions.run/0 --out-dir nested
cargo build --manifest-path nested/Cargo.toml --offline --frozen
for choice in atom number; do
  env -i PATH=/unavailable EXN_CHOICE="$choice" nested/target/debug/exnative-application >actual
  fields='enabled: true, mode: :normal, type: :first'
  if [[ $choice == number ]]; then fields='enabled: true, level: 3, mode: :normal, name: :second'; fi
  printf '{%%{%s}, &:logger_std_h.adding_handler/1}\n&:thing."two words"/0\n' "$fields" | diff -u - actual
done
for entry in computed_put computed_merge struct_tag; do
  if exn check "$fixtures/independent-capture.ex" --native --entry "NestedOptions.$entry/0" --diagnostics json >stdout 2>stderr; then exit 1; fi
  tail -n1 stderr | jq -e '.code == "EXN-TYPE" and (.message | contains("inspect"))'
done
# The query proves only the checked name and arity on this binding.
for change in "module, :other, 0" "module, :run, 1" "other, :run, 0"; do
  # parser corpus: captured capture-mismatch
  sed -e "/^    callback =/i\    other = if System.get_env(\"OTHER\") == \"right\", do: Capture.Right, else: Capture.Absent" \
      -e "s/make_fun(module, :run, 0)/make_fun($change)/" "$fixtures/independent-capture.ex" >mismatch.ex
  capture_parser_source capture-mismatch mismatch.ex
  if exn check mismatch.ex --native >stdout 2>stderr; then
    echo "export check authorized an unrelated capture of $change" >&2
    exit 1
  fi
  grep -F "native make_fun/3 requires a statically resolved module" stderr
done
for source in hello independent independent-use independent-use-group independent-values independent-clauses independent-closures calls defaults puts sigil; do
  case "$source" in
    hello|independent|independent-use|independent-use-group|independent-values|independent-clauses|independent-closures) directory=$fixtures ;;
    *) directory=$sdk ;;
  esac
  cp "$directory/$source.ex" .
  exn check "$PWD/$source.ex" --native
  exn check "$directory/$source.ex" --native
  exn emit-rust "$source.ex" --native --out-dir "$source"
  cargo build --manifest-path "$source/Cargo.toml" --offline --frozen
  "$source/target/debug/exnative-application" > "$source.out"
done
printf 'hello world\n' > expected
diff -u expected hello.out
printf 'from a macro\nIndependent.Target\nUnregistered.Name\n' > expected
diff -u expected independent.out
bash "$fixtures/independent-characters.sh" "$fixtures" "$ryu"
# Expansion supplies the alias installed by __using__/1. A later binding
# shadows it without changing earlier definitions or the quoted function.
printf 'shadow\nlayout\nlayout\nlayout\ntrue\n' >expected
diff -u expected independent-use.out
exn emit-rust independent-use.ex --actor --out-dir using-actor
cargo build --manifest-path using-actor/Cargo.toml --offline --frozen
using-actor/target/debug/exnative-application | diff -u expected -
exn explain-reachability independent-use.ex --native >using.json
jq -e '.source_aliases |
  any(.atom == "Elixir.Injected.Shadow.Layouts" and .confirmed_call) and
  any(.atom == "Elixir.Injected.Helpers" and .role == "use" and (.assumed | not)) and
  (map(select(.atom == "Elixir.Injected.Layouts" and .role != "definition") |
     [.role, .assumed, .confirmed_call, .receiver_argument]) ==
    [["call",false,true,false], ["value",false,false,true], ["value",false,false,false]]) and
  all(.atom != "Elixir.Layouts")' using.json
printf '{"ok", "ok"}\n' | diff -u - independent-use-group.out
exn explain-reachability independent-use-group.ex --native >group.json
jq -e '.source_aliases |
  any(.atom == "Elixir.Used" and .role == "use") and
  all(.atom != "Elixir.Left" and .atom != "Elixir.Right")' group.json
printf '3\n13\ntrue\ntrue\ntrue\nfalse\n' >expected
diff -u expected independent-values.out
printf 'true\nfalse\npositive\nnegative\nzero\n6\n' >expected
diff -u expected independent-clauses.out
printf 'outer\ninner\nnew\nfalse\ntrue\nnamed\n' >expected
printf '{:callbacks, [#Function<0>, #Function<1>]}\n' >>expected
diff -u expected independent-closures.out
printf 'from a cross-module call\n' > expected
diff -u expected calls.out
printf 'from a default argument\nfrom an explicit argument\n' > expected
diff -u expected defaults.out
printf 'café\nready\n-47\n\nend\n\nleft\0right\n\ninner\nok\n' >expected
diff -u expected puts.out
printf 'CAFÉ\n' >expected
diff -u expected sigil.out
exn explain-reachability independent.ex --native > reach.json
jq -e '.source_aliases |
  any(.atom == "Elixir.Independent.Target" and .role == "call" and .confirmed_call) and
  any(.atom == "Elixir.Independent.Target" and .role == "value" and (.confirmed_call | not)) and
  any(.atom == "Elixir.Unregistered.Name" and .role == "value" and (.confirmed_call | not))' reach.json
if exn check "$fixtures/invalid.ex" --native >stdout 2>stderr; then
  echo "independent compiler accepted undefined function" >&2
  exit 1
fi
grep -F 'missing_function' stderr

# This fixture ends its case with a named binding, not a wildcard.
if exn check "$fixtures/lexical.ex" --native --entry M0.Lexical.sample/0 >stdout 2>stderr; then
  echo "accepted a case without the required wildcard" >&2
  exit 1
fi
grep -F "lexical.ex:37:7:" stderr
grep -F "EXN_ALLOW_MISSING_ELSE=1" stderr
EXN_ALLOW_MISSING_ELSE=1 exn explain-reachability "$fixtures/lexical.ex" --native --entry M0.Lexical.sample/0 >lexical.json
jq -e '.source_aliases |
  any(.atom == "Elixir.M0.Outer" and .confirmed_call) and
  any(.atom == "Elixir.M0.Inner" and .confirmed_call)' lexical.json
cat >unused.ex <<'EX'
defmodule Hello do
  alias Unused.Module
  def main(), do: IO.puts("hello world")
end
EX
exn check unused.ex --native >stdout 2>stderr
grep -F 'unused alias' stderr
if exn check unused.ex --native --warnings-as-errors >stdout 2>stderr; then
  echo "independent compiler ignored --warnings-as-errors" >&2
  exit 1
fi
grep -F EXN-WARNINGS stderr
exn check "$sources/m2/values/equality.ex" --native

exn emit-rust "$fixtures/independent-handlers.ex" --native --out-dir handlers
cargo build --manifest-path handlers/Cargo.toml --offline --frozen
for mode in ok error throw exit; do
  handlers/target/debug/exnative-application "$mode"
done >handlers.out
printf 'returned\ncleanup\nrescued\ncleanup\nthrown\ncleanup\nstopped\ncleanup\n' >expected
diff -u expected handlers.out

for app in independent-actor pid; do
  case "$app" in
    independent-actor) src=$fixtures/independent-actor.ex ;;
    pid) src=$sources/m8/pid.ex ;;
  esac
  exn emit-rust "$src" --actor --out-dir "$app"
  cargo build --manifest-path "$app/Cargo.toml" --offline --frozen
  timeout 60s "$app/target/debug/exnative-application" >"$app.out"
done
printf 'from a worker\nsaved message\nempty mailbox\n' >expected
diff -u expected independent-actor.out
printf 'true\ntrue\ntrue\ntrue\nsame actor after suspension\n' >expected
diff -u expected pid.out

for app in sdk-macro cross-target; do
  case "$app" in
    sdk-macro) src=$sources/m1/sdk-macro.ex ;;
    cross-target) src=$sources/m1/cross-target.ex ;;
  esac
  exn emit-rust "$src" --native --out-dir "$app"
  cargo build --manifest-path "$app/Cargo.toml" --offline --frozen
  "$app/target/debug/exnative-application" world >"$app.out"
done
printf 'world!\n' >expected
diff -u expected sdk-macro.out
printf 'world says café\n239\nabc\n' >expected
diff -u expected cross-target.out

exn emit-rust "$fixtures/independent-branches.ex" --native --out-dir branches
cargo build --manifest-path branches/Cargo.toml --offline --frozen
branches/target/debug/exnative-application >branches.out
printf 'positive\nnegative\n12\n4\n0\ntrue\n6\n' >expected
diff -u expected branches.out

exn emit-rust "$fixtures/independent-raise.ex" --native --out-dir raises
cargo build --manifest-path raises/Cargo.toml --offline --frozen
for mode in default named literal dynamic; do
  raises/target/debug/exnative-application "$mode"
done >raises.out
printf 'runtime error\nnamed message\nliteral message\ndynamic\n' >expected
diff -u expected raises.out

EXN_ALLOW_MISSING_ELSE=1 exn emit-rust "$sources/m9/tuple-size.ex" --actor --out-dir tuple-size
cargo build --manifest-path tuple-size/Cargo.toml --offline --frozen
for selection in direct wrapped; do
  timeout 60s tuple-size/target/debug/exnative-application "$selection" pair café
  timeout 60s tuple-size/target/debug/exnative-application "$selection" empty café
done >tuple-size.out
printf '2\nnormal\n0\nnormal\n2\nnormal\n0\nnormal\n' >expected
diff -u expected tuple-size.out

src=$fixtures/independent-receivers.ex
exn emit-rust "$src" --native --out-dir receivers
cargo build --manifest-path receivers/Cargo.toml --offline --frozen
receivers/target/debug/exnative-application >receivers.out
printf 'first\nsecond\ntrue\ntrue\ntrue\nfalse\ntrue\n' >expected
diff -u expected receivers.out
exn explain-reachability "$src" --native >receivers.json
jq -e '
  (.capabilities | has("literal-module-call")) and
  (.source_aliases |
    (map(select(.receiver_argument) | .atom) | sort) == ["Elixir.Independent.First", "Elixir.Independent.Second"] and
    any(.role=="name" and .atom=="Elixir.Independent.First" and (.receiver_argument|not)) and
    (map(select(.role=="value" and .atom=="Elixir.Independent.First" and (.receiver_argument|not)))|length)==2)
' receivers.json

exn emit-rust "$sources/m2/values/structs.ex" --native --out-dir structs
cargo build --manifest-path structs/Cargo.toml --offline --frozen
structs/target/debug/exnative-application >structs.out
printf '0\ndefault\nElixir.NativeRecord\n7\ntrue\nfalse\nfalse\ntrue\ntrue\nfalse\nfalse\n9\n10\nfirst\nsecond\n11\n' >expected
diff -u expected structs.out
exn explain-reachability "$sources/m2/values/structs.ex" --native >structs.json
jq -e '.source_aliases |
  any(.confirmed_struct and .atom=="Elixir.NativeRecord") and
  any(.role=="value" and .atom=="Elixir.NativeRecord" and (.confirmed_struct|not))' structs.json
if exn check "$sources/m2/values/structs.ex" --native --entry NativeStructs.updated/0 >stdout 2>stderr; then
  echo "independent compiler accepted unsupported struct update" >&2
  exit 1
fi
grep -F 'struct update' stderr

EXN_ALLOW_MISSING_ELSE=1 exn emit-rust "$sources/m2/values/contracts.ex" --native --out-dir contracts
cargo build --manifest-path contracts/Cargo.toml --offline --frozen
contracts/target/debug/exnative-application >contracts.out
printf 'contract\n1\n0\n' >expected
diff -u expected contracts.out
while IFS='|' read -r entry code line related; do
  if EXN_ALLOW_MISSING_ELSE=1 exn check "$sources/m2/values/contracts.ex" --native --entry "ContractValues.$entry/0" --diagnostics json >stdout 2>stderr; then
    echo "independent compiler accepted bad contract for $entry" >&2
    exit 1
  fi
  tail -n1 stderr | jq -e --arg code "$code" --argjson line "$line" --argjson related "$related" '
    .code==$code and .span.line==$line and
    ($related==null or .related[0].span.line==$related)' || { cat stderr >&2; exit 1; }
done <<'CONTRACTS'
bad_argument|EXN-TYPE-CONTRACT|12|18
bad_result|EXN-TYPE-CONTRACT|22|21
bad_nested|EXN-TYPE-CONTRACT|24|9
unsupported|EXN-TYPESPEC|15|null
overload_entry|EXN-TYPESPEC|26|null
bad_map|EXN-TYPE-CONTRACT|38|32
unresolved|EXN-TYPE-UNRESOLVED|43|null
CONTRACTS

exn emit-rust "$sources/m1/sdk-arm64-macro.ex" --native --out-dir greeting
cargo build --manifest-path greeting/Cargo.toml --offline --frozen
greeting/target/debug/exnative-application >greeting.out
printf 'café🍊|f5d41c656499b4c459bf1e3f6c13e2bc4425ca9c7058a720ca7ba45483c4a136\n' >expected
diff -u expected greeting.out

EXN_ALLOW_MISSING_ELSE=1 exn check "$sources/m2/values/maps.ex" --native
exn emit-rust "$fixtures/independent-keys.ex" --native --out-dir keys
cargo build --manifest-path keys/Cargo.toml --offline --frozen
keys/target/debug/exnative-application >keys.out
printf 'three\nfour\nnested\n' >expected
diff -u expected keys.out

for name in independent-script independent-script-entry; do
  cp "$fixtures/$name.exs" .
  exn emit-rust "$name.exs" --native --out-dir "$name"
  cargo build --manifest-path "$name/Cargo.toml" --offline --frozen
  "$name/target/debug/exnative-application" >"$name.out"
done
printf 'script body\nsecond statement\n' >expected
diff -u expected independent-script.out
printf 'run\n' >expected
diff -u expected independent-script-entry.out
hash=$(printf independent-script.exs | sha256sum | cut -d' ' -f1 | tr a-f A-F)
jq -e --arg entry "ExNative.Script.S$hash.__exnative_script__/0" '.entry == $entry' independent-script/reachability.json
jq -e '.entry == "StandaloneEntry.run/0"' independent-script-entry/reachability.json
exn explain-reachability independent-script.exs --native --entry StandaloneScript.main/0 |
  jq -e '.entry == "StandaloneScript.main/0"'

# Runtime definitions from the same library the evaluator used.
exn emit-rust "$sources/m2/values/deep-maps.ex" --native --out-dir deep-maps
jq -e '.capabilities | has("fused-map-path-update")' deep-maps/reachability.json
EXN_ALLOW_MISSING_ELSE=1 exn check "$sources/m3/nil-arithmetic.ex" --native
exn emit-rust "$sources/m2/values/map-aliasing.ex" --native --out-dir aliasing
cargo build --manifest-path aliasing/Cargo.toml --offline --frozen
aliasing/target/debug/exnative-application >aliasing.out
printf '1 100 2 2\n5 10 15 1055\n5 7 15 7028\n1 11 1 11\n8 8 99 8\n2 2 4\n7 8 1\n20\n1 2\n' >expected
diff -u expected aliasing.out
jq -e '.functions | keys | any(startswith("Map.update!/3"))' aliasing/reachability.json
cat >shadow.ex <<'EX'
defmodule Map do
  def local, do: :mine
end
defmodule Shadow do
  def main, do: Map.update!(%{a: 2}, :a, &(&1 + 1))
end
EX
if exn check shadow.ex --native >stdout 2>stderr; then
  echo 'linked a library definition into a source-defined module' >&2
  exit 1
fi
grep -F "redefining module Map (current version defined in memory)" stderr || { cat stderr >&2; exit 1; }
grep -F 'no native definition or adapter for Map.update!/3' stderr || { cat stderr >&2; exit 1; }

EXN_ALLOW_MISSING_ELSE=1 exn emit-rust "$sources/m3/bindings.ex" --native --out-dir bindings
cargo build --manifest-path bindings/Cargo.toml --offline --frozen
bindings/target/debug/exnative-application >bindings.out
printf 'evaluated\npayload\nrebound\ntrue\nevaluated\npayload\nnew\nnew\nold\nnew\nfirst\nsecond\nfirst\nsecond\nsecond\nsecond\nsubject\npinned\nsubject\n' >expected
diff -u expected bindings.out
exn check "$sources/m3/lists.ex" --native
EXN_ALLOW_MISSING_ELSE=1 exn emit-rust "$sources/m5/bit-bindings.ex" --native --out-dir bit-bindings
cargo build --manifest-path bit-bindings/Cargo.toml --offline --frozen
bit-bindings/target/debug/exnative-application abc >bit-bindings.out
printf 'new byte\nold byte\nBA\n66\npayload\nwidth\nsuffix\nabc!\n1\n' >expected
diff -u expected bit-bindings.out
exn check "$sources/m6/filters.ex" --native
exn check "$sources/m8/selective.ex" --actor
exn check "$sources/m8/wait.ex" --actor

exn emit-rust "$sources/m1/macos-sdk-runtime.ex" --native --out-dir text-regex
RUSTFLAGS="-L native=$pcre -L native=$ryu" cargo build --manifest-path text-regex/Cargo.toml --offline --frozen
text-regex/target/debug/exnative-application café >match.out
printf 'true\n1.25\n' >expected
diff -u expected match.out
text-regex/target/debug/exnative-application cafe >miss.out
printf 'false\n1.25\n' >expected
diff -u expected miss.out
EXN_ALLOW_MISSING_ELSE=1 exn check "$sources/m5/regex.ex" --native
EXN_ALLOW_MISSING_ELSE=1 exn emit-rust "$sources/m5/regex.ex" --native --out-dir regex
RUSTFLAGS="-L native=$pcre" cargo build --manifest-path regex/Cargo.toml --offline --frozen
for word in É-É word-other; do
  regex/target/debug/exnative-application "$word" >regex.out
  selected=true
  if [[ $word == word-other ]]; then selected=false; fi
  printf '%s\n' "$selected" true true true true true true true false true >expected
  diff -u expected regex.out
done

EXN_ALLOW_MISSING_ELSE=1 exn emit-rust "$sources/m5/chardata.ex" --native --out-dir chardata
cargo build --manifest-path chardata/Cargo.toml --offline --frozen
chardata/target/debug/exnative-application >chardata.out
body=$'code points é\ncafé/€\none\ntwo\none\\ntwo\nraw\\n\ntrue\ntrue\n'
printf '5\ncafé💡\n%s\ntrue\n' "$body" >expected
diff -u expected chardata.out
chardata/target/debug/exnative-application $'e\xcc\x81' >combining.out
printf '2\né\n%sé\ntrue\n' "$body" >expected
diff -u expected combining.out

# A source struct with an enforced key and a nested map default, and
# one built-in definition, both match with dynamically bound tags.
EXN_ALLOW_MISSING_ELSE=1 exn emit-rust "$sources/m3/with.ex" --native --entry NativeWith.struct_patterns/0 --out-dir struct-defaults
cargo build --manifest-path struct-defaults/Cargo.toml --offline --frozen
while IFS='|' read -r arg result; do
  struct-defaults/target/debug/exnative-application "$arg" >actual
  printf '%s\n' "$result" >expected
  diff -u expected actual
done <<'CASES'
uri|pinned
record|Elixir.NativeWithRecord
map|custom
tag|tag_only
nonatom|ordinary_map
plain|ordinary_map
CASES

exn emit-rust "$sources/m3/direct-arity.ex" --native --entry NativeDirectArity.rescue_error/0 --out-dir bad-arity
cargo build --manifest-path bad-arity/Cargo.toml --offline --frozen
bad-arity/target/debug/exnative-application apply café >actual
cat >expected <<'OUTPUT'
%BadArityError{function: &NativeDirectArity.one/1, args: []}
&NativeDirectArity.one/1 with arity 1 called with no arguments
OUTPUT
diff -u expected actual
bad-arity/target/debug/exnative-application invalid café >actual
cat >expected <<'OUTPUT'
receiver
argument
%BadArityError{function: &NativeDirectArity.zero/0, args: ["café"]}
&NativeDirectArity.zero/0 with arity 0 called with 1 argument ("café")
OUTPUT
diff -u expected actual

# The M10 suite compares the running supervisor with the VM and checks
# the original compiler's diagnostics. Exercise both errors from Rust too.
# The upstream-compatible router has no fallback. Require the default
# diagnostic, then isolate the supervisor checks from this earlier error.
if exn check "$sources/m10/strategies.ex" --entry NativeSupervisorOracle.duplicate/0 --actor --diagnostics json >stdout 2>stderr; then
  exit 1
fi
test ! -s stdout
jq -es 'last | .code == "EXN-FRONTEND" and (.message | contains("final unguarded `_ -> ...` clause for `case`"))' stderr
supervisor_error() {
  local func=$1 mode=$2 code=$3 message=$4
  if EXN_ALLOW_MISSING_ELSE=1 exn check "$sources/m10/strategies.ex" --entry "NativeSupervisorOracle.$func/0" "$mode" --diagnostics json >stdout 2>stderr; then
    exit 1
  fi
  test ! -s stdout
  jq -es --arg code "$code" --arg message "$message" \
    'last | .code == $code and .severity == "error" and .message == $message' stderr
}
supervisor_error duplicate --actor EXN-SUPERVISOR 'duplicate child ID'
supervisor_error empty --native EXN-TARGET 'Supervisor.start_link/2 requires the actor target; build with --actor'

# Stack displays use the relative filename. Source-map consumers still
# need the original absolute source location for the same expressions.
(
  mkdir -p frames/src
  cp "$sources/m3/float-multiply-blame.ex" frames/src/failure.ex
  cd frames
  # The legacy blame fixture intentionally accepts only its listed modes.
  EXN_ALLOW_MISSING_ELSE=1 exn emit-rust "$PWD/src/failure.ex" --entry NativeFloatMultiplyBlame.main/0 --native --out-dir generated
  grep -Fq 'function: "multiply", arity: 2, file: "src/failure.ex"' generated/src/main.rs
  grep -Fq 'function: "-main/0-fun-0-", arity: 3, file: "src/failure.ex"' generated/src/main.rs
  jq -e --arg file "$PWD/src/failure.ex" 'any(.[]; .source.file == $file)' generated/source-map.json
)

# .exn selects an annotation before main/0, and main/0 before statements.
cat > tagged.exn <<'ELIXIR'
defmodule Container do
  def main, do: :main
  defmodule Inner do
    @entry
    def start(value \\ "nested") when is_binary(value), do: value
  end
end
IO.puts("script")
ELIXIR
check_entry() {
  local expected=$1
  shift
  exn explain-reachability "$@" --native | jq -e --arg expected "$expected" '.entry == $expected'
}
check_entry Container.Inner.start/0 tagged.exn
check_entry Container.main/0 tagged.exn --entry Container.main/0
sed '/@entry/d' tagged.exn > main.exn
check_entry Container.main/0 main.exn
cp main.exn main.exs
exn explain-reachability main.exs --native | jq -e '.entry | endswith(".__exnative_script__/0")'
cat > invalid.exn <<'ELIXIR'
defmodule Invalid do
  @entry
  def start(required), do: required
end
ELIXIR
if exn check invalid.exn --native >stdout 2>stderr; then exit 1; fi
grep -F '@entry must immediately precede a public zero-arity function' stderr

# A right-hand replacement changes the field type. Both maps contain
# atoms, but neither can introduce a struct tag.
cat >merged.ex <<'EX'
defmodule Merged do
  def main do
    source = %{count: "old", mode: :debug}
    merged = Map.merge(source, %{count: 42, status: :ok})
    IO.inspect(merged, custom_options: [sort_maps: true])
    IO.inspect(merged.count + 1)
  end
end
EX
exn emit-rust merged.ex --native --out-dir merged
cargo build --manifest-path merged/Cargo.toml --offline --frozen
env -i PATH=/unavailable merged/target/debug/exnative-application >actual
printf '%%{count: 42, mode: :debug, status: :ok}\n43\n' | diff -u - actual

# A computed key could introduce __struct__. No field information from
# the left operand alone can justify ordinary map inspection here.
# parser corpus: captured computed-key
sed 's/status: :ok/String.to_atom(System.get_env("KEY", "status")) => :ok/;s/count: 42, \(String.to_atom.* => :ok\)/\1, count: 42/' merged.ex >unknown-merge.ex
capture_parser_source computed-key unknown-merge.ex
if exn check unknown-merge.ex --native --diagnostics json >stdout 2>stderr; then
  echo "accepted a merged map with an unknown struct tag" >&2
  exit 1
fi
tail -n1 stderr | jq -e '.code == "EXN-TYPE" and (.message | contains("inspect"))'

# Arguments of a checked dynamic call execute only on the exported path.
cat >checked.ex <<'EX'
defmodule Checked.Left do
  def render(value), do: {:left, value}
end
defmodule Checked.Right do
  def render(value), do: {:right, value}
end
defmodule Checked do
  def main do
    selected =
      case System.get_env("CHOICE") do
        "left" -> Checked.Left
        "right" -> Checked.Right
        _ -> Checked.Missing
      end
    other = if System.get_env("CHOICE") == "left", do: Checked.Right, else: Checked.Left
    IO.puts(selected == other)
    result =
      case :erlang.function_exported(selected, :render, 1) do
        true -> selected.render(argument())
        _ -> :absent
      end
    IO.inspect(result)
  end
  defp argument do
    IO.puts("argument")
    42
  end
end
EX
exn emit-rust checked.ex --native --out-dir checked
cargo build --manifest-path checked/Cargo.toml --offline --frozen
for choice in left right absent; do
  env -i PATH=/unavailable CHOICE="$choice" checked/target/debug/exnative-application >actual
  if [[ $choice == absent ]];then
    printf 'false\n:absent\n' | diff -u - actual
  else
    printf 'false\nargument\n{:%s, 42}\n' "$choice" | diff -u - actual
  fi
done
for edit in 's/selected.render/other.render/' 's/selected.render/selected.missing/' \
            's/render(argument())/render()/' 's/_ -> :absent/_ -> selected.render(42)/' \
            's/IO.inspect(result)/selected.render(result)/'; do
  # parser corpus: captured unproved-export
  sed "$edit" checked.ex >unproved.ex
  capture_parser_source unproved-export unproved.ex
  if exn check unproved.ex --native --diagnostics json >stdout 2>stderr; then
    echo "export proof leaked through $edit" >&2
    exit 1
  fi
  tail -n1 stderr | jq -e '.code == "EXN-TYPE-UNRESOLVED" and (.message | contains("statically resolved module"))'
done

# Preserve known fields when adding the first key and changing its type.
cat >insert.ex <<'EX'
defmodule Insert do
  def main do
    first = Map.put(%{}, :type, :standard_io)
    IO.inspect(first)
    both = Map.put(first, :repeat, :no_repeat)
    final = :maps.put(:repeat, 41, both)
    IO.inspect(final, custom_options: [sort_maps: true])
    IO.inspect(final.repeat + 1)
  end
end
EX
exn emit-rust insert.ex --native --out-dir insert
cargo build --manifest-path insert/Cargo.toml --offline --frozen
env -i PATH=/unavailable insert/target/debug/exnative-application >actual
printf '%%{type: :standard_io}\n%%{repeat: 41, type: :standard_io}\n42\n' | diff -u - actual
# parser corpus: captured unknown-insert
sed 's/:repeat, :no_repeat/String.to_atom(System.get_env("KEY", "repeat")), :no_repeat/' insert.ex >unknown-insert.ex
capture_parser_source unknown-insert unknown-insert.ex
if exn check unknown-insert.ex --native --diagnostics json >stdout 2>stderr; then
  echo 'assumed the unknown insertion could not introduce a struct tag' >&2
  exit 1
fi
tail -n1 stderr | jq -e '.code == "EXN-TYPE" and (.message | contains("inspect"))'

# The first alias names the wakeup module. The second is ordinary data
# delivered to it, even though both occurrences denote the same atom.
exn explain-reachability "$sources/stdlib/native/process_hibernate.ex" --actor \
  --entry NativeRootHibernate.main/0 >hibernate.json
jq -e '
  [.source_aliases[] | select(.atom == "Elixir.NativeWakeTarget" and .role == "value")] |
  sort_by(.column) | map(.receiver_argument) == [true, false]
' hibernate.json

# IO.inspect sorts nested maps and returns the value. Ordinary Inspect
# with an explicit sorting request supplies the same text.
exn emit-rust "$fixtures/independent-report.ex" --native --entry ReportOrder.run/0 --out-dir report
cargo build --manifest-path report/Cargo.toml --offline --frozen
env -i PATH=/unavailable report/target/debug/exnative-application >actual
report='{:report, %{level: :info, meta: %{file: "node.ex", time: 10}, msg: {:string, "ready"}}}'
# Two calls with the same map layout choose different orders. The error
# also uses the order of the map, including the nested map.
cat >expected <<EOF_REPORT
$report
$report
%{z: 3, a: %{z: 1, a: 2}}
%{a: %{a: 2, z: 1}, z: 3}
%{z: 3, a: %{z: 1, a: 2}}
%{a: %{a: 2, z: 1}, z: 3}
key :missing not found in:

    %{z: 3, a: %{z: 1, a: 2}}

%{<<255>> => 2, "a" => 1, <<0>> => 0}
EOF_REPORT
diff -u expected actual
