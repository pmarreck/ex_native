#!/usr/bin/env bash
set -euo pipefail
sources=$1
fixtures=$sources/m0
decision=$2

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

# Invalid Erlang sources must stop the project before reachability
# pruning, even if no entry point calls the broken module.
mkdir project/src
erlang_error() {
  printf '%s\n' "$1" >project/src/dependency.erl
  project_error "$2"
  grep -F 'dependency.erl:' stderr
}
erlang_error '-module(other).' 'Erlang module must match its filename'
erlang_error '-module(dependency). -include("other.hrl").' 'unsupported Erlang attribute'
erlang_error '-module(dependency). -export([missing/1]).' 'missing exported function missing/1'
erlang_error '-module(dependency). f() -> inspect(ok).' 'undefined Erlang function inspect/1'
erlang_error '-module(dependency). inspect(X) -> X.' 'conflicts with an Elixir import'
erlang_error '-module(dependency). f() -> #absent{}.' 'unknown record absent'
erlang_error '-module(dependency). f() -> 1 + .' 'expected an Erlang expression'
grep -F 'dependency.erl:1:33:' stderr
printf '%s\n' '-module(dependency). -export([answer/0]). answer() -> 42.' >project/src/dependency.erl
exn check project --native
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
printf 'first\nsecond\ntrue\ntrue\ntrue\n' >expected
diff -u expected forwarded.out

bash "$3" "$decision"

# The dependency declares two defaults. The project overrides only one.
cp -r --no-preserve=mode,ownership "$sources/project/appenv" appenv
cat >expected <<'TEXT'
"hello"
nil
7
{:ok, [max: 10, min: 1]}
:error
{:fast, 3}
"changed"
nil
1
:auto
5
{:error, {:already_loaded, :native_env}}
{:error, {:already_loaded, :env_helper}}
EnvHelper
TEXT
for target in native actor; do
  exn emit-rust appenv "--$target" --out-dir "env-$target"
  cargo build --manifest-path "env-$target/Cargo.toml" --offline --frozen
  "env-$target/target/debug/exnative-application" >actual
  diff -u expected actual
done
cat >appenv/packages/env_helper/mix.exs <<'EX'
defmodule EnvHelper.MixProject do
  use Mix.Project
  def project, do: [app: :env_helper, version: "0.1.0"]
  def application, do: [env: [mode: :fast, level: read_level()]]
end
EX
if exn check appenv --native >stdout 2>stderr; then
  echo 'accepted an unevaluated application default' >&2
  exit 1
fi
grep -F 'unsupported Mix project definition' stderr

# A direct exception call must select the formatter even when the project
# never calls File.copy/2. The separate Mix probe uses the same source.
exn emit-rust "$sources/project/file-helper-overlay" --native --out-dir copy-error
cargo build --manifest-path copy-error/Cargo.toml --offline --frozen
copy-error/target/debug/exnative-application >copy-error.out
printf '%s\n' 'could not copy from "from" to "to": no such file or directory' >copy-error.expected
diff -u copy-error.expected copy-error.out
