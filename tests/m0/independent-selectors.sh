#!/usr/bin/env bash
set -euo pipefail

# The same helper can return a label or a module. When the second
# argument is unrestricted, every field can become the receiver.
mkdir -p projected/{config,lib}
cp configured-handler/mix.exs projected/mix.exs
for api in Keyword.get Map.get Map.fetch!; do
  case "$api" in
    Keyword.get) options='[handler: MyApp.Other, alternate: MyApp.Handler, label: MyApp.MissingLabel]' ;;
    *) options='%{handler: MyApp.Other, alternate: MyApp.Handler, label: MyApp.MissingLabel}' ;;
  esac
  for selector in bounded unrestricted; do
    case "$selector" in
      bounded) key='if System.get_env("EXN_SELECT") == "one", do: :handler, else: :alternate' ;;
      unrestricted) key='String.to_atom(System.get_env("EXN_SELECT", "handler"))' ;;
    esac
    # parser corpus: captured projected-options
    printf 'import Config\nconfig :my_app, :options, %s\n' "$options" >projected/config/config.exs
    capture_parser_source projected-options projected/config/config.exs
    # parser corpus: captured projected-main
    cat >projected/lib/main.ex <<EX
defmodule MyApp.Other do
  def run, do: "configured"
end

defmodule MyApp do
  def main do
    options = Application.fetch_env!(:my_app, :options)
    IO.puts(lookup(options, :label) == MyApp.MissingLabel)
    key = $key
    IO.puts(apply(lookup(options, key), :run, []))
  end

  defp lookup(options, key), do: $api(options, key)
end
EX
    capture_parser_source projected-main projected/lib/main.ex
    if EXN_SELECT=one exn check projected --native --diagnostics json >stdout 2>stderr; then
      echo "$api accepted a missing module through a $selector key" >&2
      exit 1
    fi
    tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
    sed 's/config :my_app, :handler/config :my_app, :options, key path [:alternate]/' expected-config-error >expected
    diff -u expected actual
    sed -i 's/alternate: MyApp.Handler/alternate: MyApp.Other/' projected/config/config.exs
    if [[ $selector == unrestricted ]]; then
      if exn check projected --native --diagnostics json >stdout 2>stderr; then
        echo "$api ignored the label despite an unrestricted key" >&2
        exit 1
      fi
      tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
      sed 's/MyApp.Handler/MyApp.MissingLabel/g;s/\[:alternate\]/[:label]/' expected | diff -u - actual
    else
      exn explain-reachability projected --native | jq -e '
        .source_aliases | map(select(.config_receiver) | .config_path) | sort ==
        [["my_app","options","alternate"],["my_app","options","handler"]]'
    fi
  done
done

# An export query returns a boolean. Its module operand must still
# resolve. A known module without the requested export simply returns false.
mkdir -p exports/{config,lib}
cp configured-handler/mix.exs exports/mix.exs
for query in 'function_exported?' ':erlang.function_exported'; do
  output=export-kernel
  if [[ $query == :erlang.* ]]; then output=export-erlang; fi
  cat >exports/config/config.exs <<'EX'
import Config
config :my_app, :handler, MyApp.Handler
config :my_app, :label, MyApp.Handler
EX
  # parser corpus: captured exports
  cat >exports/lib/main.ex <<EX
defmodule MyApp.Other do
  def run, do: "other"
end
defmodule MyApp do
  def main do
    IO.puts(Application.get_env(:my_app, :label) == MyApp.Handler)
    IO.inspect(exports(Application.fetch_env!(:my_app, :handler)))
  end
  defp exports(candidate), do: {$query(candidate, :run, 0), $query(candidate, :absent, 0)}
end
EX
  capture_parser_source exports exports/lib/main.ex
  if exn check exports --native --diagnostics json >stdout 2>stderr; then
    echo "$query ignored a missing configured module" >&2
    exit 1
  fi
  tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
  diff -u expected-config-error actual
  sed -i 's/:handler, MyApp.Handler/:handler, MyApp.Other/' exports/config/config.exs
  exn explain-reachability exports --native | jq -e '
    .source_aliases | map(select(.config_receiver) | .config_path) == [["my_app","handler"]]'
  exn emit-rust exports --native --out-dir "$output"
  build_independent_program "$output"
  "$output/target/debug/exnative-application" >actual
  printf 'true\n{true, false}\n' | diff -u - actual
done

# The function name also needs specialization across a call boundary.
# Only the module argument may be marked as a receiver.
mkdir -p export-forward/lib
cp configured-handler/mix.exs export-forward/mix.exs
cat >export-forward/lib/main.ex <<'EX'
defmodule MyApp.Other do
  def run, do: "other"
end
defmodule MyApp do
  def main do
    IO.inspect(forward(MyApp.Other, :run, MyApp.Other))
    IO.inspect(forward(MyApp.Other, :absent, MyApp.Other))
  end
  defp forward(owner, operation, data), do: {query(operation, owner), data == owner}
  defp query(operation, owner), do: function_exported?(owner, operation, 0)
end
EX
exn explain-reachability export-forward --native | jq -e '
  .source_aliases | map(select(.receiver_argument) | [.line,.column]) | sort == [[6,24],[7,24]]'
exn emit-rust export-forward --native --out-dir forwarded-exports
build_independent_program forwarded-exports
forwarded-exports/target/debug/exnative-application >actual
printf '{true, true}\n{false, true}\n' | diff -u - actual

# Configuration can supply a single known function name. Only the owner
# needs to be a compiled module, even if both values spell the same atom.
mkdir -p configured-query/{config,lib}
cp configured-handler/mix.exs configured-query/mix.exs
cat >configured-query/config/config.exs <<'EX'
import Config
config :my_app, :callback, MyApp.Callback
config :my_app, :owner, MyApp.Callback
config :my_app, :factory, MyApp.Callback
config :my_app, :method, :run
config :my_app, :same, MyApp.Callback
config :my_app, :label, MyApp.Missing
EX
cat >configured-query/lib/main.ex <<'EX'
defmodule MyApp.Callback do
  def run, do: :called
end

defmodule MyApp do
  def main do
    callback = Application.fetch_env!(:my_app, :callback)
    method = Application.fetch_env!(:my_app, :method)
    IO.inspect(query(callback, method))
    IO.inspect(query(callback, Application.fetch_env!(:my_app, :same)))
    IO.inspect(query(callback, Application.fetch_env!(:my_app, :label)))
    owner = MyApp.Callback
    IO.inspect(capture(owner, method))
    f = named(Application.fetch_env!(:my_app, :owner))
    g = :erlang.make_fun(Application.fetch_env!(:my_app, :factory), :run, 0)
    IO.inspect({f.(), g.(), f === g})
  end

  defp query(owner, operation), do: function_exported?(owner, operation, 0)
  defp capture(owner, operation), do: :erlang.make_fun(owner, operation, 0).()
  defp named(owner), do: &owner.run/0
end
EX
exn explain-reachability configured-query --native | jq -e '
  .source_aliases | map(select(.config_receiver) | .config_path) | sort ==
  [["my_app","callback"],["my_app","factory"],["my_app","owner"]]'
exn emit-rust configured-query --native --out-dir queried
build_independent_program queried
env -i PATH=/unavailable queried/target/debug/exnative-application >actual
printf 'true\nfalse\nfalse\n:called\n{:called, :called, true}\n' | diff -u - actual

# A captured module participates even when other settings contain the
# same atom as ordinary data. Check both capture syntaxes independently.
for key in owner factory; do
  cp -r configured-query "missing-$key"
  sed -i "s/:$key, MyApp.Callback/:$key, MyApp.Absent/" "missing-$key/config/config.exs"
  if exn check "missing-$key" --native --diagnostics json >stdout 2>stderr; then
    echo "accepted a missing configured capture via $key" >&2
    exit 1
  fi
  tail -n1 stderr | jq -e --arg key "$key" '.code == "EXN-CONFIG-MODULE" and
    (.message | contains($key) and contains("MyApp.Absent"))'
done

cp -r configured-query unbounded-owner
cat >unbounded-owner/config/runtime.exs <<'EX'
import Config
config :my_app, :owner, String.to_atom(System.get_env("EXN_OWNER", "Elixir.MyApp.Callback"))
EX
if exn check unbounded-owner --native --diagnostics json >stdout 2>stderr; then
  echo 'accepted a configured capture with an unbounded owner' >&2
  exit 1
fi
tail -n1 stderr | jq -e '.code == "EXN-CONFIG-MODULE" and
  (.message | contains("config :my_app, :owner") and contains("unknown at build time"))'

# A runtime name with a default has no proven singleton.
cat >configured-query/config/runtime.exs <<'EX'
import Config
config :my_app, :method, String.to_atom(System.get_env("EXN_METHOD", "run"))
EX
if exn check configured-query --native --diagnostics json >stdout 2>stderr; then
  echo 'accepted an unrestricted function name' >&2
  exit 1
fi
tail -n1 stderr | jq -e '.code == "EXN-TYPE-UNRESOLVED" and
  .message == "native function_exported/3 requires a statically resolved function"'

# Only one arm writes the handler. Either the initial setting or the
# override can supply the receiver, independent of the build environment.
mkdir -p optional/{lib,config}
cp configured-handler/mix.exs optional/mix.exs
cat >optional/config/config.exs <<'EX'
import Config
config :my_app, :handler, MyApp.Handler
EX
cat >optional/config/runtime.exs <<'EX'
import Config
if System.get_env("EXN_SELECT") == "one" do
  config :my_app, :handler, MyApp.Other
else
  config :my_app, :label, MyApp.Handler
end
EX
cat >optional/lib/main.ex <<'EX'
defmodule MyApp.Other do
  def run, do: "other"
end

defmodule MyApp do
  def main do
    IO.puts(apply(Application.fetch_env!(:my_app, :handler), :run, []))
    IO.inspect(Application.get_env(:my_app, :label, :absent))
  end
end
EX
for missing in default override; do
  if [[ $missing == override ]]; then
    sed -i 's/MyApp.Handler/MyApp.Other/' optional/config/config.exs
    sed -i 's/MyApp.Other/MyApp.Handler/' optional/config/runtime.exs
  fi
  for target in native actor; do
    if EXN_SELECT=one exn check optional "--$target" --diagnostics json >stdout 2>stderr; then
      echo "accepted a missing $missing handler in a one-sided write for $target" >&2
      exit 1
    fi
    tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
    diff -u expected-config-error actual
  done
done
# parser corpus: captured optional
cat >>optional/lib/main.ex <<'EX'
defmodule MyApp.Handler do
  def run, do: "handler"
end
EX
capture_parser_source optional optional/lib/main.ex
exn explain-reachability optional --native | jq -e '
  .source_aliases | map(select(.config_receiver)) |
  (map(.atom) | sort) == ["Elixir.MyApp.Handler","Elixir.MyApp.Other"] and
  all(.[]; .config_path == ["my_app","handler"])'
exn emit-rust optional --native --out-dir one-sided
build_independent_program one-sided
EXN_SELECT=one one-sided/target/debug/exnative-application >actual
EXN_SELECT=two one-sided/target/debug/exnative-application >>actual
printf 'handler\n:absent\nother\nMyApp.Handler\n' | diff -u - actual

# A change to a sibling keyword field leaves the previous handler
# available. A runtime-computed handler remains unbounded.
mkdir -p inherited/{config,lib}
cp configured-handler/mix.exs inherited/mix.exs
cat >inherited/config/config.exs <<'EX'
import Config
config :my_app, :options, handler: MyApp.Handler, label: MyApp.Missing
EX
cat >inherited/config/runtime.exs <<'EX'
import Config
if System.get_env("EXN_SELECT") == "one" do
  config :my_app, :options, handler: MyApp.Other
else
  config :my_app, :options, label: MyApp.Missing
end
EX
cat >inherited/lib/main.ex <<'EX'
defmodule MyApp.Other do
  def run, do: "override"
end
defmodule MyApp do
  def main do
    options = Application.fetch_env!(:my_app, :options)
    IO.puts(Keyword.get(options, :label) == MyApp.Missing)
    IO.puts(apply(Keyword.get(options, :handler), :run, []))
  end
end
EX
if EXN_SELECT=one exn check inherited --native --diagnostics json >stdout 2>stderr; then
  echo "accepted a missing inherited handler" >&2
  exit 1
fi
tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
sed 's/config :my_app, :handler/config :my_app, :options, key path [:handler]/' expected-config-error | diff -u - actual
# parser corpus: captured inherited
cat >>inherited/lib/main.ex <<'EX'
defmodule MyApp.Handler do
  def run, do: "default"
end
EX
capture_parser_source inherited inherited/lib/main.ex
exn explain-reachability inherited --native | jq -e '
  .source_aliases | map(select(.config_receiver)) |
  (map(.atom) | sort) == ["Elixir.MyApp.Handler","Elixir.MyApp.Other"] and
  all(.[]; .config_path == ["my_app","options","handler"])'
exn emit-rust inherited --native --out-dir inherited-key
build_independent_program inherited-key
EXN_SELECT=one inherited-key/target/debug/exnative-application >actual
EXN_SELECT=two inherited-key/target/debug/exnative-application >>actual
printf 'true\noverride\ntrue\ndefault\n' | diff -u - actual
sed -i 's/handler: MyApp.Other/handler: String.to_atom(System.get_env("EXN_HANDLER", "Elixir.MyApp.Other"))/' inherited/config/runtime.exs
if exn check inherited --native --diagnostics json >stdout 2>stderr; then
  echo "accepted an unbounded handler in an optional field" >&2
  exit 1
fi
tail -n1 stderr | jq -e '.code=="EXN-CONFIG-MODULE" and (.message | contains("key path [:handler]) whose possible names are unknown at build time"))'

# A literal inline in a runtime call has the syntax role "config".
# Attach the destination field established by the call to this site.
cat >inherited/config/runtime.exs <<'EX'
import Config
config :my_app, :options, Keyword.put([label: MyApp.Other], :handler, MyApp.Other)
EX
exn explain-reachability inherited --native | jq -e '
  .source_aliases | map(select(.config_receiver)) |
  length == 1 and .[0].role == "config" and .[0].atom == "Elixir.MyApp.Other" and
  .[0].config_path == ["my_app","options","handler"] and .[0].column == 71 and
  (.[0].file | endswith("runtime.exs"))'

# A computed write can update the handler or leave it at its default.
# The key and replacement are still evaluated by the runtime loader.
cat >inherited/config/runtime.exs <<'EX'
import Config
key = if System.get_env("EXN_SELECT") == "one", do: :handler, else: :label
config :my_app, :options, Keyword.put([], key, MyApp.Other)
EX
exn explain-reachability inherited --native | jq -e '
  .source_aliases | map(select(.config_receiver)) |
  (map(.atom) | sort) == ["Elixir.MyApp.Handler","Elixir.MyApp.Other"] and
  all(.[]; .config_path == ["my_app","options","handler"])'
exn emit-rust inherited --native --out-dir computed-write
build_independent_program computed-write
EXN_SELECT=one computed-write/target/debug/exnative-application >actual
EXN_SELECT=two computed-write/target/debug/exnative-application >>actual
printf 'true\noverride\nfalse\ndefault\n' | diff -u - actual

sed -i 's/MyApp.Other/MyApp.Missing/' inherited/config/runtime.exs
if EXN_SELECT=two exn check inherited --native --diagnostics json >stdout 2>stderr; then
  echo "accepted an absent module at a possible destination key" >&2
  exit 1
fi
tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
sed 's/MyApp.Handler/MyApp.Missing/g;s/config :my_app, :handler/config :my_app, :options, key path [:handler]/' expected-config-error | diff -u - actual
sed -i 's/do: :handler/do: :title/' inherited/config/runtime.exs
exn check inherited --native

# A computed setting must evaluate its key and value once. Only the
# selected setting is written. Both defaults are possible at analysis time.
cat >optional/config/config.exs <<'EX'
import Config
config :my_app, :handler, MyApp.Other
config :my_app, :label, MyApp.Missing
EX
cat >optional/config/runtime.exs <<'EX'
import Config
key = if System.get_env("EXN_SELECT") == "one", do: :handler, else: :label
config :my_app, key, MyApp.Handler
EX
exn explain-reachability optional --native | jq -e '
  .source_aliases | map(select(.config_receiver)) |
  (map(.atom) | sort) == ["Elixir.MyApp.Handler","Elixir.MyApp.Other"] and
  all(.[]; .config_path == ["my_app","handler"])'
exn emit-rust optional --native --out-dir computed-setting
build_independent_program computed-setting
EXN_SELECT=one computed-setting/target/debug/exnative-application >actual
EXN_SELECT=two computed-setting/target/debug/exnative-application >>actual
printf 'handler\nMyApp.Missing\nother\nMyApp.Handler\n' | diff -u - actual
sed -i 's/MyApp.Handler/MyApp.Missing/' optional/config/runtime.exs
if EXN_SELECT=two exn check optional --native --diagnostics json >stdout 2>stderr; then
  echo "accepted a missing module in a computed application key" >&2
  exit 1
fi
tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
sed 's/MyApp.Handler/MyApp.Missing/g' expected-config-error | diff -u - actual
sed -i 's/^key = .*/key = String.to_atom(System.get_env("EXN_KEY", "label"))/' optional/config/runtime.exs
if exn check optional --native >stdout 2>stderr; then
  echo "accepted an unknown application key" >&2
  exit 1
fi
grep -F 'configuration key is not literal or a finite choice of atoms' stderr

mkdir -p merge/{config,lib}
cp configured-handler/mix.exs merge/mix.exs
cat >merge/config/config.exs <<'EX'
import Config
x = 1
config :my_app, flags: [ok: 1, ok: 2, other: %{"v" => 42, missing: nil}, empty: nil]
config :my_app, settings: [first: x, nest: [x: x, y: 2], last: 2],
  list: [x], tag: :old, empty: [initial: x], pairs: [x: [a: x], x: [b: 2]]
x = x + 3
config :my_app, settings: [nest: [z: 3, x: x], first: 5],
  list: [2], tag: nil, empty: [], pairs: [x: [z: 3], x: [w: x]]
EX
cat >merge/lib/main.ex <<'EX'
defmodule MyApp do
  @settings Application.compile_env!(:my_app, :settings)
  @first Application.compile_env!(:my_app, [:flags, :ok])
  @v Application.compile_env!(:my_app, [:flags, :other, "v"])
  @nil_value Application.compile_env(:my_app, [:flags, :other, :missing], :default)
  @nested Application.compile_env(:my_app, [:flags, :empty, :x], :default)
  @missing Application.compile_env(:my_app, [:absent, :x], :default)
  def main do
    IO.inspect({@first, @v, @nil_value, @nested, @missing} == {1, 42, nil, :default, :default})
    IO.inspect(@settings == [last: 2, nest: [y: 2, z: 3, x: 4], first: 5])
    IO.inspect(Application.fetch_env!(:my_app, :settings) == @settings)
    IO.inspect(Application.fetch_env!(:my_app, :list) == [2])
    IO.inspect(Application.fetch_env!(:my_app, :tag) == nil)
    IO.inspect(Application.fetch_env!(:my_app, :empty) == [initial: 1])
    IO.inspect(Application.fetch_env!(:my_app, :pairs) == [x: [a: 1, z: 3], x: [b: 2, w: 4]])
  end
end
EX
exn emit-rust merge --native --out-dir merged
build_independent_program merged
merged/target/debug/exnative-application >actual
printf 'true\n%.0s' {1..7} | diff -u - actual

# The first handler has the same atom as its replacement. Only the
# assignment whose value reaches the surviving field is a receiver.
mkdir -p setting-sites/{config,lib}
cp configured-handler/mix.exs setting-sites/mix.exs
cp inherited/lib/main.ex setting-sites/lib/main.ex
cat >setting-sites/config/config.exs <<'EX'
import Config
config :my_app, :options, handler: MyApp.Other
handler = MyApp.Other
config :my_app, :options, handler: handler, label: MyApp.Other
config :my_app, :options, unrelated: MyApp.Other
EX
exn explain-reachability setting-sites --native | jq -e '
  .source_aliases | map(select(.config_receiver)) |
  length == 1 and .[0].role == "value" and .[0].line == 3 and
  .[0].config_path == ["my_app","options","handler"]'

# A map replaces its predecessor wholesale. Rebinding the local after
# the map was built cannot change which site provided its handler.
sed -i 's/Keyword.get(options, /Map.fetch!(options, /g' setting-sites/lib/main.ex
cat >setting-sites/config/config.exs <<'EX'
import Config
config :my_app, :options, %{handler: MyApp.Other}
handler = MyApp.Other
options = %{handler: handler, label: MyApp.Other}
handler = MyApp.Other
config :my_app, :options, options
EX
exn explain-reachability setting-sites --native | jq -e '
  .source_aliases | map(select(.config_receiver)) |
  length == 1 and .[0].role == "value" and .[0].line == 3 and
  .[0].config_path == ["my_app","options","handler"]'

mkdir -p target-config/{config,lib}
cp configured-handler/mix.exs target-config/mix.exs
cat >target-config/config/config.exs <<'EX'
import Config
config :my_app, :build, {config_env(), config_target()}
EX
cat >target-config/lib/main.ex <<'EX'
defmodule MyApp do
  @build Application.compile_env!(:my_app, :build)
  def main, do: IO.inspect(@build)
end
EX
MIX_ENV=test MIX_TARGET=board exn emit-rust target-config --native --out-dir built-target
build_independent_program built-target
MIX_ENV=dev MIX_TARGET=host built-target/target/debug/exnative-application >actual
printf '{:test, :board}\n' | diff -u - actual

cat >target-config/config/runtime.exs <<'EX'
import Config
target = config_target()
config :my_app, :startup, {config_env(), target, System.get_env("LAUNCH")}
EX
cat >target-config/lib/main.ex <<'EX'
defmodule MyApp do
  def main, do: IO.inspect(Application.fetch_env!(:my_app, :startup))
end
EX
MIX_ENV=prod MIX_TARGET=board exn emit-rust target-config --native --out-dir runtime-target
build_independent_program runtime-target
MIX_ENV=dev MIX_TARGET=host LAUNCH=first runtime-target/target/debug/exnative-application >actual
MIX_ENV=test MIX_TARGET=other LAUNCH=second runtime-target/target/debug/exnative-application >>actual
printf '{:prod, :board, "first"}\n{:prod, :board, "second"}\n' | diff -u - actual

# Both possible reads must resolve, even with the other key selected
# during compilation. A duplicate atom stored as a label remains data.
mkdir -p read-keys/{config,lib}
cp configured-handler/mix.exs read-keys/mix.exs
cat >"read-keys/lib/main.ex" <<'EX'
defmodule MyApp.Handler do
  def run, do: "configured"
end
defmodule MyApp.Other do
  def run, do: "other"
end
defmodule MyApp do
  def main do
    key = if System.get_env("EXN_SELECT") == "first", do: :handler, else: :alternate
    IO.puts(apply(Application.fetch_env!(:my_app, key), :run, []))
    IO.puts(Application.get_env(:my_app, key) == MyApp.Handler)
    IO.inspect(Application.fetch_env(:my_app, key))
    IO.puts(Application.get_env(:my_app, key, fallback()) == MyApp.Other)
  end
  defp fallback do
    IO.puts("eager")
    :missing
  end
end
EX
cat >"read-keys/config/config.exs" <<'EX'
import Config
config :my_app, :handler, MyApp.Handler
config :my_app, :alternate, MyApp.Other
config :my_app, :label, MyApp.Other
EX
exn explain-reachability read-keys --native | jq -e '
  .source_aliases | map(select(.config_receiver) | .config_path) | sort ==
  [["my_app","alternate"],["my_app","handler"]]'
exn emit-rust read-keys --native --out-dir read-output
build_independent_program read-output
EXN_SELECT=first read-output/target/debug/exnative-application >actual
printf 'configured\ntrue\n{:ok, MyApp.Handler}\neager\nfalse\n' | diff -u - actual
EXN_SELECT=second read-output/target/debug/exnative-application >actual
printf 'other\nfalse\n{:ok, MyApp.Other}\neager\ntrue\n' | diff -u - actual
sed -i 's/^defmodule MyApp.Handler do/defmodule MyApp.Unused do/' read-keys/lib/main.ex
if EXN_SELECT=second exn check read-keys --native --diagnostics json >stdout 2>stderr; then
  echo 'accepted an unresolved module behind the other key' >&2
  exit 1
fi
tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
diff -u expected-config-error actual

# The same bound variable cannot select the two off-diagonal cells.
# Their missing modules are labels, even though both keys are read.
mkdir -p read-keys/helper/lib
sed -i 's/version: "0.1.0"/version: "0.1.0", deps: [{:helper, path: "helper"}]/' read-keys/mix.exs
# parser corpus: captured helper
sed -e 's/MyApp.MixProject/Helper.MixProject/' -e 's/:my_app/:helper/' configured-handler/mix.exs >read-keys/helper/mix.exs
capture_parser_source helper read-keys/helper/mix.exs
cat >read-keys/helper/lib/helper.ex <<'EX'
defmodule Helper do
  def run, do: "helper"
end
EX
cat >read-keys/config/config.exs <<'EX'
import Config
config :my_app, my_app: MyApp, helper: Absent.One
config :helper, my_app: Absent.Two, helper: Helper
EX
cat >read-keys/lib/main.ex <<'EX'
defmodule MyApp do
  def run, do: "owner"
  def main do
    choice = if System.get_env("EXN_SELECT") == "helper", do: :helper, else: :my_app
    IO.puts(apply(Application.fetch_env!(choice, choice), :run, []))
  end
end
EX
exn explain-reachability read-keys --native | jq -e '
  .source_aliases | map(select(.config_receiver) | .config_path) | sort ==
  [["helper","helper"],["my_app","my_app"]]'
exn emit-rust read-keys --native --out-dir same-key
build_independent_program same-key
EXN_SELECT=root same-key/target/debug/exnative-application >actual
EXN_SELECT=helper same-key/target/debug/exnative-application >>actual
printf 'owner\nhelper\n' | diff -u - actual

sed -i 's/choice = if .*/choice = String.to_atom(System.get_env("EXN_SELECT", "my_app"))/' read-keys/lib/main.ex
if exn check read-keys --native --diagnostics json >stdout 2>stderr; then
  echo 'accepted an unrestricted application name' >&2
  exit 1
fi
tail -n1 stderr | jq -e '.code == "EXN-TYPE" and (.message | contains("application name"))'

# An unrelated caller of identity must not widen the handler to include
# the missing module registered as a label. Both helper results are live.
cat >read-keys/lib/main.ex <<'EX'
defmodule MyApp do
  def run, do: "owner"
  defp identity(value), do: value
  defp select("helper"), do: identity(:helper)
  defp select(_), do: :my_app
  defp route do
    IO.puts("select")
    picked = select(System.get_env("EXN_SELECT"))
    identity(picked)
  end
  def main do
    choice = route()
    IO.puts(apply(Application.fetch_env!(choice, choice), :run, []))
    IO.inspect(Application.fetch_env!(:my_app, identity(:helper)) == Absent.One)
  end
end
EX
exn explain-reachability read-keys --native | jq -e '
  .source_aliases | map(select(.config_receiver) | .config_path) | sort ==
  [["helper","helper"],["my_app","my_app"]]'
exn emit-rust read-keys --native --out-dir returned-key
build_independent_program returned-key
EXN_SELECT=root returned-key/target/debug/exnative-application >actual
EXN_SELECT=helper returned-key/target/debug/exnative-application >>actual
printf 'select\nowner\ntrue\nselect\nhelper\ntrue\n' | diff -u - actual

sed -i 's/defp select(_), do: :my_app/defp select(value), do: String.to_atom(value)/' read-keys/lib/main.ex
if exn check read-keys --native --diagnostics json >stdout 2>stderr; then
  echo 'accepted a helper with an unrestricted return branch' >&2
  exit 1
fi
tail -n1 stderr | jq -e '.code == "EXN-TYPE" and (.message | contains("application name"))'

# A shared argument stays correlated through reordered parameters. Another
# call with literal arguments reads a missing module strictly as data.
cat >read-keys/lib/main.ex <<'EX'
defmodule MyApp do
  def run, do: "owner"
  defp lookup(app, key), do: Application.fetch_env!(app, key)
  defp forward(key, app), do: lookup(app, key)
  def main do
    choice = if System.get_env("EXN_SELECT") == "helper", do: :helper, else: :my_app
    IO.puts(apply(forward(choice, choice), :run, []))
    IO.inspect(forward(:helper, :my_app) == Absent.One)
  end
end
EX
exn explain-reachability read-keys --native | jq -e '
  .source_aliases | map(select(.config_receiver) | .config_path) | sort ==
  [["helper","helper"],["my_app","my_app"]]'
exn emit-rust read-keys --native --out-dir forwarded-key
build_independent_program forwarded-key
EXN_SELECT=root forwarded-key/target/debug/exnative-application >actual
EXN_SELECT=helper forwarded-key/target/debug/exnative-application >>actual
printf 'owner\ntrue\nhelper\ntrue\n' | diff -u - actual

# A second call with equal sets but independently selected variables can
# reach either missing module. The first specialization must not hide it.
sed -i '/IO.inspect(forward/i\    other = if System.get_env("SECOND") == "helper", do: :helper, else: :my_app\n    IO.puts(apply(forward(choice, other), :run, []))' read-keys/lib/main.ex
if exn check read-keys --native --diagnostics json >stdout 2>stderr; then
  echo 'correlated independent arguments with equal choices' >&2
  exit 1
fi
tail -n1 stderr | jq -e '.code == "EXN-CONFIG-MODULE" and (.message | contains("Absent."))'
