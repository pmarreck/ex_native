#!/usr/bin/env bash
set -euo pipefail
decision=$1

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
build_independent_program handler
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

# Only the first setting selects a callback. The same module atom also
# travels as the initial state. Leave the ordinary handler fixture intact.
cp -r configured-handler configured-server
cat >configured-server/lib/main.ex <<'EX'
defmodule MyApp.Handler do
  use GenServer
  @impl true
  def init(label), do: {:ok, label}
end

defmodule MyApp do
  def main do
    {:ok, server} = GenServer.start(
      Application.fetch_env!(:my_app, :handler),
      Application.fetch_env!(:my_app, :label)
    )
    IO.inspect(:sys.get_state(server))
    GenServer.stop(server)
  end
end
EX
exn explain-reachability configured-server --actor |
  jq -e '.source_aliases | map(select(.role=="config")) |
    length==3 and (map(select(.config_receiver) | .config_path)==[["my_app","handler"]])'
exn emit-rust configured-server --actor --out-dir configured-callback
build_independent_program configured-callback
printf 'MyApp.Handler\n' >expected
for count in 1 2 4; do
  env -i PATH=/unavailable EXN_WORKER_THREADS="$count" \
    configured-callback/target/debug/exnative-application >actual
  diff -u expected actual
done
sed -i 's/^defmodule MyApp.Handler do/defmodule MyApp.Other do/' configured-server/lib/main.ex
if exn check configured-server --actor --diagnostics json >stdout 2>stderr; then
  echo 'accepted a missing GenServer module selected by configuration' >&2
  exit 1
fi
tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
diff -u expected-config-error actual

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
build_independent_program through-calls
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
build_independent_program nested-handler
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
build_independent_program runtime-app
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
exn check runtime-project --native
sed -i 's/^app = .*/app = String.to_atom(System.get_env("EXN_APP", "my_app"))/' runtime-project/config/runtime.exs
if exn check runtime-project --native >stdout 2>stderr; then
  echo 'accepted an unbounded runtime application name' >&2
  exit 1
fi
grep -F 'runtime.exs: configuration application is not a literal atom or a finite choice of atoms' stderr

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
build_independent_program boot-handler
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
options = Keyword.put([], :handler, String.to_atom(System.get_env("EXN_HANDLER", "Elixir.MyApp.Other")))
config :my_app, :options, options
EX
if exn check configured-handler --native --diagnostics json >stdout 2>stderr; then
  echo 'accepted a computed receiver in Keyword.put/3' >&2
  exit 1
fi
tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
diff -u expected actual

# A computed options list must not hide an arbitrary module name or
# fall back to a known handler from config.exs. Check the name through
# the helper even when build-time options have no handler field.
cat >configured-handler/config/runtime.exs <<'EX'
import Config
options = Keyword.merge([], handler: String.to_atom(System.get_env("EXN_HANDLER", "Elixir.MyApp.Other")))
config :my_app, :options, options
EX
cp configured-handler/config/config.exs initial.exs
for initial in known absent; do
  if [[ $initial == absent ]]; then
    sed -i 's/handler: MyApp.Handler, //' configured-handler/config/config.exs
  fi
  if exn check configured-handler --native --diagnostics json >stdout 2>stderr; then
    echo "accepted a dynamic container with $initial initial handler" >&2
    exit 1
  fi
  tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
  if [[ $initial == known ]]; then
    diff -u expected actual
  else
    sed 's/, key path \[:handler\]//' expected | diff -u - actual
  fi
done
cp initial.exs configured-handler/config/config.exs

# The first handler is replaced. Its alias and the label must remain data.
cat >configured-handler/config/runtime.exs <<'EX'
import Config
options = [handler: MyApp.Handler, label: MyApp.Handler]
new = Keyword.put(options, :handler, MyApp.Other)
config :my_app, :options, new
EX
exn explain-reachability configured-handler --native | jq -e '
  .source_aliases | map(select(.config_receiver)) |
  length==1 and .[0].line==3 and .[0].atom=="Elixir.MyApp.Other" and
  .[0].config_path==["my_app","options","handler"]'
exn emit-rust configured-handler --native --out-dir replaced
build_independent_program replaced
replaced/target/debug/exnative-application >actual
printf 'true\nnested\n' | diff -u - actual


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
cp configured-handler/config/runtime.exs scalar.exs
# Either branch can supply a keyword list, in either key order. The
# label is only data, even if it has the same spelling as a handler.
cat >configured-handler/config/runtime.exs <<'EX'
import Config
config :my_app, :options, if(System.get_env("EXN_SELECT") == "one",
  do: [handler: MyApp.Other, label: MyApp.Handler],
  else: [label: MyApp.Handler, handler: MyApp.Handler])
EX
if EXN_SELECT=one exn check configured-handler --native --diagnostics json >stdout 2>stderr; then
  echo 'accepted a missing module in a conditional keyword list' >&2
  exit 1
fi
tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
diff -u expected actual
cp configured-handler/config/runtime.exs container.exs
# Both arms of a startup statement must be safe regardless of the
# environment during compilation. Keep the label as ordinary data.
cat >configured-handler/config/runtime.exs <<'EX'
import Config
if System.get_env("EXN_SELECT") == "one" do
  config :my_app, :options, handler: MyApp.Other
  config :my_app, :env, :first
else
  config :my_app, :env, :second
  config :my_app, :options, handler: MyApp.Handler
end
EX
if EXN_SELECT=one exn check configured-handler --native --diagnostics json >stdout 2>stderr; then
  echo 'accepted a missing handler in a startup statement' >&2
  exit 1
fi
tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
diff -u expected actual
cp configured-handler/config/runtime.exs statement.exs
# A rebinding must not retroactively rewrite the handler in options.
cat >configured-handler/config/runtime.exs <<'EX'
import Config
handler = MyApp.Handler
options = [handler: handler, label: MyApp.Handler]
handler = MyApp.Other
config :my_app, :options, options
config :my_app, :label, handler
EX
if exn check configured-handler --native --diagnostics json >stdout 2>stderr; then
  echo 'accepted a missing handler captured before a rebinding' >&2
  exit 1
fi
tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
diff -u expected actual
cp configured-handler/config/runtime.exs captured.exs
cat >configured-handler/config/runtime.exs <<'EX'
import Config
handler = MyApp.Other
_ = (handler = MyApp.Handler)
config :my_app, :options, handler: handler
EX
if exn check configured-handler --native --diagnostics json >stdout 2>stderr; then
  echo 'retained a stale handler across a nested assignment' >&2
  exit 1
fi
tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
diff -u expected actual
cp scalar.exs configured-handler/config/runtime.exs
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
build_independent_program choices
EXN_SELECT=one choices/target/debug/exnative-application >actual
EXN_SELECT=two choices/target/debug/exnative-application >>actual
printf 'true\nnested\ntrue\nother choice\n' >expected
diff -u expected actual

cp container.exs configured-handler/config/runtime.exs
exn explain-reachability configured-handler --native | jq -e '
  .source_aliases | map(select(.config_receiver)) |
  (map(.atom) | sort) == ["Elixir.MyApp.Handler","Elixir.MyApp.Other"] and
  all(.[]; .config_path == ["my_app","options","handler"])'
exn emit-rust configured-handler --native --out-dir container
build_independent_program container
EXN_SELECT=one container/target/debug/exnative-application >actual
EXN_SELECT=two container/target/debug/exnative-application >>actual
diff -u expected actual
cp statement.exs configured-handler/config/runtime.exs
exn explain-reachability configured-handler --native | jq -e '
  .source_aliases | map(select(.config_receiver)) |
  (map(.atom) | sort) == ["Elixir.MyApp.Handler","Elixir.MyApp.Other"] and
  all(.[]; .config_path == ["my_app","options","handler"])'
exn emit-rust configured-handler --native --out-dir statement
build_independent_program statement
EXN_SELECT=one statement/target/debug/exnative-application >actual
EXN_SELECT=two statement/target/debug/exnative-application >>actual
cp captured.exs configured-handler/config/runtime.exs
exn explain-reachability configured-handler --native | jq -e '
  .source_aliases | map(select(.config_receiver)) |
  length==1 and .[0].role=="value" and .[0].line==2 and
  .[0].config_path==["my_app","options","handler"]'
exn emit-rust configured-handler --native --out-dir captured
build_independent_program captured
captured/target/debug/exnative-application >actual
printf 'true\nother choice\n' >expected
diff -u expected actual

# An empty declaration still exports module_info. It does not export
# run/0. A module with an equal short spelling cannot replace it.
mkdir -p empty-handler/{config,lib}
cp configured-handler/mix.exs empty-handler/mix.exs
cat >empty-handler/config/config.exs <<'EX'
import Config
config :my_app, :handler, MyApp.Empty
config :my_app, :label, MyApp.Empty
EX
cat >empty-handler/lib/main.ex <<'EX'
defmodule MyApp.Empty do
end
defmodule MyApp do
  def main do
    receiver = Application.fetch_env!(:my_app, :handler)
    IO.inspect({function_exported?(receiver, :module_info, 0), function_exported?(receiver, :run, 0)})
    try do
      apply(receiver, :run, [])
    rescue
      e in UndefinedFunctionError -> IO.inspect({e.module, e.function, e.arity})
    end
    IO.inspect(Application.fetch_env!(:my_app, :label))
  end
end
EX
exn explain-reachability empty-handler --native | jq -e '
  .source_aliases | map(select(.role=="config")) |
  length==2 and all(.[]; .atom=="Elixir.MyApp.Empty") and
  (map(select(.config_receiver) | .config_path)==[["my_app","handler"]])'
exn emit-rust empty-handler --native --out-dir empty-program
build_independent_program empty-program
env -i PATH=/unavailable empty-program/target/debug/exnative-application >actual
printf '%s\n' '{true, false}' '{MyApp.Empty, :run, 0}' 'MyApp.Empty' | diff -u - actual
sed -i 's/^defmodule MyApp.Empty do/defmodule :"MyApp.Empty" do/' empty-handler/lib/main.ex
if exn check empty-handler --native --diagnostics json >stdout 2>stderr; then
  echo 'confused MyApp.Empty with the raw atom of the same spelling' >&2
  exit 1
fi
tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
sed 's/MyApp.Handler/MyApp.Empty/g' expected-config-error | diff -u - actual
