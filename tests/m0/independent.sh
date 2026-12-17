#!/usr/bin/env bash
set -euo pipefail
sources=$1
decision=$2
pcre=$3
ryu=$4
fixtures=$sources/m0
sdk=$sources/m1/fixtures
export EXN_ELIXIR=/no/elixir EXN_FRONTEND=/no/frontend EXN_PARSER=/no/parser
for tool in erl elixir mix; do
  if command -v "$tool"; then exit 1; fi
done
for source in hello independent independent-values independent-clauses independent-closures calls defaults puts sigil; do
  case "$source" in
    hello|independent|independent-values|independent-clauses|independent-closures) directory=$fixtures ;;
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
printf '3\n13\ntrue\ntrue\ntrue\nfalse\n' >expected
diff -u expected independent-values.out
printf 'true\nfalse\npositive\nnegative\nzero\n6\n' >expected
diff -u expected independent-clauses.out
printf 'outer\ninner\nnew\nfalse\ntrue\nnamed\n' >expected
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
printf 'first\nsecond\ntrue\ntrue\ntrue\n' >expected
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

# This is the same source tree and sequence of edits as the Mix oracle
# check. This derivation never reads the oracle's output or its _build.
cp -r --no-preserve=mode,ownership "$sources/project/simple" project
project_output() {
  MIX_ENV=$1 exn emit-rust project --native --out-dir "$2"
  cargo build --manifest-path "$2/Cargo.toml" --offline --frozen
  "$2/target/debug/exnative-application" >"$2.out"
  printf '%s\n' "$3" >expected
  diff -u expected "$2.out"
  jq -e '.entry=="ProjectEntrypoint.main/0"' "$2/reachability.json"
}
project_output dev development 41
project_output test testing 49
sed -i 's/value \* 2/value * 3/' project/packages/util/lib/util.ex
project_output dev updated 61
mv project/lib project/source
sed -i 's/app: :native_project,/app: :native_project, elixirc_paths: ["source"],/' project/mix.exs
project_output dev configured 61
exn explain-reachability project --native | jq -e '.source_aliases |
  any(.atom=="Elixir.ProjectUtility" and .confirmed_call and (.file|endswith("/helper/lib/helper.ex")))'
project_error() {
  if exn check project --native >stdout 2>stderr; then
    echo "accepted invalid project: $1" >&2
    exit 1
  fi
  grep -F "$1" stderr
}
cp project/mix.exs manifest
sed -i 's/project_helper/unknown/' project/mix.exs
project_error 'expected dependency unknown, found project_helper'
cat >project/mix.exs <<'EX'
defmodule NativeProject.MixProject do
  use Mix.Project
  def project do
    [app: :native_project, elixirc_paths: ["source"], version: "0.1.0",
     deps: [{:project_helper, path: "."}]]
  end
end
EX
project_error 'cyclic dependency'
cat >project/mix.exs <<'EX'
defmodule NativeProject.MixProject do
  use Mix.Project
  def project do
    [app: :native_project, elixirc_paths: ["source"], custom: true, version: "0.1.0",
     deps: [{:project_helper, path: "packages/helper"}]]
  end
end
EX
project_error 'unsupported Mix project definition'
cp manifest project/mix.exs
cp project/source/z_model.ex project/source/duplicate.ex
project_error 'duplicate project module'

# Split the receiver example across three applications.
# The entry file has no dynamic call itself. Its arguments travel through
# a local function and two dependency functions before reaching read/1.
cp -r --no-preserve=mode,ownership "$sources/project/simple" forwarding
cat >forwarding/packages/util/lib/providers.ex <<'EX'
defmodule Independent.First do
  def read(value), do: {"first", value}
end

defmodule Independent.Second do
  def read(value), do: {"second", value}
end
EX
cat >forwarding/packages/helper/lib/forward.ex <<'EX'
defmodule Independent.Forward do
  def send_to(data, receiver), do: dispatch(receiver, data)
  defp dispatch(target, value), do: target.read(value)
end
EX
cat >forwarding/lib/a_entry.ex <<'EX'
defmodule Independent.Receivers do
  alias Independent.{First, Second}

  def main do
    {one, atom} = forward(First, First)
    {two, other} = forward(Second, First)
    IO.puts(one)
    IO.puts(two)
    IO.puts(atom === other)
    IO.puts(atom === :"Elixir.Independent.First")
    IO.puts([name: First] === [name: atom])
  end

  defp forward(receiver, ordinary), do: Independent.Forward.send_to(ordinary, receiver)
end
EX
{ cat forwarding/packages/util/lib/providers.ex; echo; cat forwarding/packages/helper/lib/forward.ex; echo; cat forwarding/lib/a_entry.ex; } | diff -u "$fixtures/independent-receivers.ex" -
exn explain-reachability forwarding --native >forwarding.json
jq -e '.source_aliases | map(select(.receiver_argument)) |
  (map(.atom) | sort)==["Elixir.Independent.First","Elixir.Independent.Second"] and
  all(.file|endswith("/lib/a_entry.ex"))' forwarding.json
exn emit-rust forwarding --native --out-dir forwarded
cargo build --manifest-path forwarded/Cargo.toml --offline --frozen
forwarded/target/debug/exnative-application >forwarded.out
diff -u receivers.out forwarded.out

# A configuration value is a module when used as an apply receiver.
# A second setting naming the same atom must remain ordinary data.
mkdir -p configured-handler/{config,lib}
cat >configured-handler/mix.exs <<'EX'
defmodule MyApp.MixProject do
  use Mix.Project
  def project, do: [app: :my_app, version: "0.1.0"]
end
EX
cat >configured-handler/config/config.exs <<'EX'
import Config
config :my_app, :handler, MyApp.Handler
config :my_app, label: MyApp.Handler, other: Missing.Name
EX
cat >configured-handler/lib/main.ex <<'EX'
defmodule MyApp.Handler do
  def run, do: "configured"
end

defmodule MyApp do
  def main do
    IO.puts(Application.get_env(:my_app, :label) == MyApp.Handler)
    IO.puts(Application.fetch_env!(:my_app, :other) == Missing.Name)
    IO.puts(apply(Application.fetch_env!(:my_app, :handler), :run, []))
  end
end
EX
exn explain-reachability configured-handler --native >handler.json
jq -e '.source_aliases | map(select(.role=="config")) |
  length==3 and (map(select(.config_receiver) | .config_path)==[["my_app","handler"]])' handler.json
exn emit-rust configured-handler --native --out-dir handler
cargo build --manifest-path handler/Cargo.toml --offline --frozen
handler/target/debug/exnative-application >handler.out
printf 'true\ntrue\nconfigured\n' >expected
diff -u expected handler.out
sed -i 's/^defmodule MyApp.Handler do/defmodule MyApp.Other do/' configured-handler/lib/main.ex
if exn check configured-handler --native --diagnostics json >stdout 2>stderr; then
  echo 'accepted a missing module selected by configuration' >&2
  exit 1
fi
sed -n '/^error\[EXN-CONFIG-MODULE\]/,/^  See docs/p' "$decision" >expected
test -s expected
cp expected expected-config-error
tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
diff -u expected actual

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

# Read two different cells through branches and aliases, with a third
# cell as the condition only. The other branch remains possible at build
# time even though this process has no arguments.
cat >configured-handler/lib/main.ex <<'EX'
defmodule MyApp.Other do
  def run, do: "other"
end

defmodule MyApp do
  def main do
    gate = Application.get_env(:my_app, :other)
    selected = if gate == Missing.Name and System.argv() == [] do
      Application.fetch_env!(:my_app, :alternate)
    else
      Application.get_env(:my_app, :handler)
    end
    target = selected
    IO.puts(apply(target, :run, []))
  end
end
EX
cat >configured-handler/config/config.exs <<'EX'
import Config
config :my_app, :handler, MyApp.Handler
config :my_app, label: MyApp.Handler, other: Missing.Name
config :my_app, alternate: MyApp.Other
EX
if exn check configured-handler --native --diagnostics json >stdout 2>stderr; then
  echo 'accepted a missing module forwarded through a branch and a local variable' >&2
  exit 1
fi
tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
diff -u expected-config-error actual
sed -i 's/:handler, MyApp.Handler/:handler, MyApp.Other/' configured-handler/config/config.exs
exn explain-reachability configured-handler --native | jq -e '
  .source_aliases | map(select(.config_receiver) | .config_path) | sort ==
  [["my_app","alternate"],["my_app","handler"]]'

EXN_ALLOW_MISSING_ELSE=1 exn emit-rust "$sources/m5/chardata.ex" --native --out-dir chardata
cargo build --manifest-path chardata/Cargo.toml --offline --frozen
chardata/target/debug/exnative-application >chardata.out
body=$'code points é\ncafé/€\none\ntwo\none\\ntwo\nraw\\n\ntrue\ntrue\n'
printf '5\ncafé💡\n%s\ntrue\n' "$body" >expected
diff -u expected chardata.out
chardata/target/debug/exnative-application $'e\xcc\x81' >combining.out
printf '2\né\n%sé\ntrue\n' "$body" >expected
diff -u expected combining.out

bash "$fixtures/independent-enumerable.sh" "$sources"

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
