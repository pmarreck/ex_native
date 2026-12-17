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

# Forward the same atom through both positions of shared helpers. The
# first call returns ordinary data, the second feeds a module receiver.
cat >configured-handler/config/config.exs <<'EX'
import Config
config :my_app, label: MyApp.Handler
config :my_app, :handler, MyApp.Handler
EX
cat >configured-handler/lib/main.ex <<'EX'
defmodule MyApp.Other do
  def run, do: "forwarded"
end

defmodule MyApp do
  def main do
    label = Application.fetch_env!(:my_app, :label)
    selected = Application.get_env(:my_app, :handler)
    IO.puts(second(selected, label) == MyApp.Handler)
    forward(second(label, selected), label)
  end

  defp second(_discard, data), do: data
  defp forward(receiver, label), do: dispatch(label, receiver)
  defp dispatch(_label, target), do: IO.puts(apply(target, :run, []))
end
EX
if exn check configured-handler --native --diagnostics json >stdout 2>stderr; then
  echo "accepted a missing module returned and forwarded through calls" >&2
  exit 1
fi
tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
diff -u expected-config-error actual
sed -i 's/:handler, MyApp.Handler/:handler, MyApp.Other/' configured-handler/config/config.exs
exn explain-reachability configured-handler --native | jq -e '
  .source_aliases | map(select(.config_receiver) | .config_path) == [["my_app","handler"]]'
exn emit-rust configured-handler --native --out-dir through-calls
cargo build --manifest-path through-calls/Cargo.toml --offline --frozen
through-calls/target/debug/exnative-application >actual
printf 'true\nforwarded\n' >expected
diff -u expected actual

# Forward a keyword list, use just the handler as a module and preserve
# the identical, unresolved name in the sibling field as plain data.
cat >configured-handler/config/config.exs <<'EX'
import Config
config :my_app, :options, handler: MyApp.Handler, label: MyApp.Handler
EX
cat >configured-handler/lib/main.ex <<'EX'
defmodule MyApp.Other do
  def run, do: "nested"
end

defmodule MyApp do
  def main do
    options = Application.fetch_env!(:my_app, :options)
    IO.puts(Keyword.get(options, :label) == MyApp.Handler)
    IO.puts(apply(handler(options), :run, []))
  end

  defp handler(options), do: Keyword.get(options, :handler)
end
EX
if exn check configured-handler --native --diagnostics json >stdout 2>stderr; then
  echo "accepted a missing configured module inside a keyword list" >&2
  exit 1
fi
tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
sed 's/config :my_app, :handler/config :my_app, :options, key path [:handler]/' expected-config-error >expected
diff -u expected actual
sed -i 's/handler: MyApp.Handler/handler: MyApp.Other/' configured-handler/config/config.exs
exn explain-reachability configured-handler --native | jq -e '
  .source_aliases | map(select(.config_receiver) | .config_path) == [["my_app","options","handler"]]'
exn emit-rust configured-handler --native --out-dir nested-handler
cargo build --manifest-path nested-handler/Cargo.toml --offline --frozen
nested-handler/target/debug/exnative-application >actual
printf 'true\nnested\n' >expected
diff -u expected actual

# The corresponding Mix oracle lives in tests/project/environment.sh.
# Change the supplied values between launches of one compiled executable.
mkdir -p runtime-project/{lib,config}
cp configured-handler/mix.exs runtime-project/mix.exs
cat >runtime-project/config/config.exs <<'EX'
import Config
config :my_app, greeting: "build", limits: [min: 1, max: 10]
EX
cat >runtime-project/config/runtime.exs <<'EX'
import Config
config :my_app, greeting: System.get_env("EXN_RUNTIME_GREETING", "runtime"), limits: [max: 20]
if config_env() == :dev do
  config :my_app, mode: :runtime_dev
else
  :ok
end
if config_target() == :host do
  config :my_app, target: :host
else
  :ok
end
port = String.to_integer(System.get_env("EXN_RUNTIME_PORT") || "4000")
config :my_app, MyApp.Endpoint, http: [port: port]
EX
cat >runtime-project/lib/main.ex <<'EX'
defmodule MyApp do
  def main do
    IO.inspect(Application.get_env(:my_app, :greeting))
    IO.inspect(Application.get_env(:my_app, :limits))
    IO.inspect(Application.get_env(:my_app, :mode))
    IO.inspect(Application.get_env(:my_app, :target))
    IO.inspect(Application.get_env(:my_app, MyApp.Endpoint))
  end
end
EX
MIX_ENV=dev MIX_TARGET=host EXN_RUNTIME_PORT=9000 exn emit-rust runtime-project --native --out-dir runtime-app
cargo build --manifest-path runtime-app/Cargo.toml --offline --frozen
env -i EXN_RUNTIME_PORT=4100 runtime-app/target/debug/exnative-application >actual
printf '"runtime"\n[min: 1, max: 20]\n:runtime_dev\n:host\n[http: [port: 4100]]\n' >expected
diff -u expected actual
env -i EXN_RUNTIME_GREETING=boot runtime-app/target/debug/exnative-application >actual
printf '"boot"\n[min: 1, max: 20]\n:runtime_dev\n:host\n[http: [port: 4000]]\n' >expected
diff -u expected actual
cat >runtime-project/config/runtime.exs <<'EX'
import Config
app = :my_app
config app, greeting: "ignored"
EX
if exn check runtime-project --native >stdout 2>stderr; then
  echo 'accepted nonliteral runtime application name' >&2
  exit 1
fi
grep -F 'runtime.exs: configuration application is not a literal atom' stderr

# Startup configuration can replace the compiled handler while retaining
# its sibling. Only the selected assignment may mark a receiver.
cat >configured-handler/config/runtime.exs <<'EX'
import Config
config :my_app, :options, handler: MyApp.Other
if config_env() == :dev do
  config :my_app, :options, handler: MyApp.Handler
else
  config :my_app, :options, handler: MyApp.Other
end
EX
if exn check configured-handler --native --diagnostics json >stdout 2>stderr; then
  echo "accepted a missing runtime module" >&2
  exit 1
fi
tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
sed 's/config :my_app, :handler/config :my_app, :options, key path [:handler]/' expected-config-error >expected
diff -u expected actual
sed -i 's/handler: MyApp.Handler/handler: MyApp.Other/' configured-handler/config/runtime.exs
exn explain-reachability configured-handler --native | jq -e '
  .source_aliases | map(select(.config_receiver)) |
  length==1 and (.[0].file | endswith("runtime.exs")) and .[0].line==4 and
  .[0].config_path==["my_app","options","handler"]'
sed -i 's/handler: MyApp.Other/handler: MyApp.Handler/' configured-handler/config/config.exs
exn emit-rust configured-handler --native --out-dir boot-handler
cargo build --manifest-path boot-handler/Cargo.toml --offline --frozen
boot-handler/target/debug/exnative-application >actual
printf 'true\nnested\n' >expected
diff -u expected actual

# An environment variable is fine as ordinary data. Using it to choose
# an arbitrary module would depend on code that cannot be loaded later.
cat >configured-handler/config/runtime.exs <<'EX'
import Config
config :my_app, :options,
  label: String.to_atom(System.get_env("EXN_LABEL", "test")),
  handler: String.to_atom(System.get_env("EXN_HANDLER", "Elixir.MyApp.Other"))
EX
if exn check configured-handler --native --diagnostics json >stdout 2>stderr; then
  echo 'accepted an arbitrary module name from the environment' >&2
  exit 1
fi
tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
cat >expected <<'TEXT'
error[EXN-CONFIG-MODULE]: config/runtime.exs computes a module for
(config :my_app, :options, key path [:handler]) whose possible names are unknown at build time

  A module chosen at run time must come from a set compiled into the
  executable. ExNative cannot load additional modules after startup.

  Limit the choice to modules compiled into the executable and name
  them in build-time configuration.

  See docs/decisions/0011-closed-world-modules.md.
TEXT
diff -u expected actual
sed -i 's/handler: String.to_atom.*/handler: MyApp.Other/' configured-handler/config/runtime.exs
exn check configured-handler --native

cat >configured-handler/config/runtime.exs <<'EX'
import Config
config :my_app, :options, handler: if(System.get_env("EXN_SELECT") == "one",
  do: MyApp.Other, else: MyApp.Handler)
EX
if EXN_SELECT=one exn check configured-handler --native --diagnostics json >stdout 2>stderr; then
  echo 'accepted an absent second runtime choice' >&2
  exit 1
fi
tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
sed 's/config :my_app, :handler/config :my_app, :options, key path [:handler]/' expected-config-error >expected
diff -u expected actual
cat >configured-handler/lib/handler.ex <<'EX'
defmodule MyApp.Handler do
  def run, do: "other choice"
end
EX
exn explain-reachability configured-handler --native | jq -e '
  .source_aliases | map(select(.config_receiver)) |
  (map(.atom) | sort) == ["Elixir.MyApp.Handler","Elixir.MyApp.Other"] and
  all(.[]; (.file | endswith("runtime.exs")) and .config_path==["my_app","options","handler"])'
exn emit-rust configured-handler --native --out-dir choices
cargo build --manifest-path choices/Cargo.toml --offline --frozen
EXN_SELECT=one choices/target/debug/exnative-application >actual
EXN_SELECT=two choices/target/debug/exnative-application >>actual
printf 'true\nnested\ntrue\nother choice\n' >expected
diff -u expected actual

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
