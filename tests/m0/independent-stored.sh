#!/usr/bin/env bash
set -euo pipefail

# A list layout joins all values. Only the handler feeds apply/3.
mkdir -p stored-settings/{lib,config}
cat >stored-settings/mix.exs <<'EX'
defmodule MyApp.MixProject do
  use Mix.Project
  def project, do: [app: :my_app, version: "0.1.0"]
end
EX
cat >stored-settings/config/config.exs <<'EX'
import Config
config :my_app, :router, handler: MyApp.Handler, label: Missing.Before
config :my_app, :nested, outer: [handler: MyApp.Handler]
EX
cat >stored-settings/lib/main.ex <<'EX'
defmodule MyApp.Handler do
  def run, do: "ok"
end
defmodule MyApp do
  defp opts(mod), do: [handler: mod, label: Missing.Label]
  defp options(handler, label), do: [handler: handler, label: label]
  def reused do
    store(opts(Missing.Earlier))
    store(options(MyApp.Handler, MyApp.Handler))
    invoke()
    store(opts(MyApp.Handler))
    invoke()
  end
  def replacement do
    Application.put_env(:my_app, :router, opts(MyApp.Handler))
    invoke()
  end

  def earlier do
    store(opts(Missing.Earlier))
    Application.put_env(:my_app, :router, opts(MyApp.Handler))
    invoke()
  end

  def replaced_batch do
    Application.put_all_env(my_app: [router: opts(MyApp.Handler)])
    invoke()
  end
  def literals do
    Application.put_env(:my_app, :router, handler: MyApp.Handler, label: MyApp.Handler)
    invoke()
    Application.put_all_env(my_app: [router: [label: MyApp.Handler, handler: MyApp.Handler]])
    invoke()
  end

  def saved_default do
    settings = Application.fetch_env!(:my_app, :router)
    store(opts(MyApp.Handler))
    IO.puts(apply(Keyword.fetch!(settings, :handler), :run, []))
  end

  def saved_app do
    settings = Application.get_all_env(:my_app)
    store(opts(MyApp.Handler))
    opts = Keyword.fetch!(settings, :router)
    IO.puts(apply(Keyword.fetch!(opts, :handler), :run, []))
  end

  def optional_write do
    if System.get_env("GOOD"), do: store(opts(MyApp.Handler)), else: :ok
    invoke()
  end

  defp flatten(lists), do: Enum.concat(lists)
  defp parts(mod), do: [opts(mod), []]
  def bound do
    lists = [opts(Missing.Handler), []]
    store(Enum.concat(lists))
    invoke()
  end

  def forwarded do
    store(flatten([opts(Missing.Handler), []]))
    invoke()
  end

  def indirect do
    store(Enum.concat(parts(Missing.Handler)))
    invoke()
  end

  def joined do
    store(opts(MyApp.Handler) ++ opts(Missing.Handler))
    invoke()
  end

  def joined_last do
    store(Enum.concat(opts(MyApp.Handler), opts(Missing.Handler)))
    copied()
  end

  def many do
    store(Enum.concat([opts(Missing.Handler), []]))
    invoke()
  end

  def computed_last do
    mod = String.to_atom(System.get_env("MODULE", "Elixir.MyApp.Handler"))
    store([handler: MyApp.Handler, handler: mod])
    copied()
  end

  def concat do
    store(Enum.concat(opts(Missing.Handler), []))
    invoke()
  end

  def append do
    store([extra: :ok] ++ opts(Missing.Handler))
    invoke()
  end

  defp pair(mod), do: [handler: mod, handler: Missing.Handler]
  def first do
    store(pair(MyApp.Handler))
    invoke()
  end

  def last do
    store(pair(MyApp.Handler))
    copied()
  end

  def reverse_first do
    Application.put_env(:my_app, :router, handler: Missing.Handler, handler: MyApp.Handler)
    invoke()
  end

  def reverse_last do
    Application.put_env(:my_app, :router, handler: Missing.Handler, handler: MyApp.Handler)
    copied()
  end

  defp copied do
    settings = Application.fetch_env!(:my_app, :router)
    IO.puts(apply(Map.fetch!(Map.new(settings), :handler), :run, []))
  end

  defp store(value), do: Application.put_env(:my_app, :router, value)
  defp invoke do
    settings = Application.fetch_env!(:my_app, :router)
    IO.puts(apply(Keyword.fetch!(settings, :handler), :run, []))
  end
  def inline_read do
    Application.put_env(:my_app, :router, opts(MyApp.Handler))
    IO.puts(apply(Keyword.fetch!(Application.fetch_env!(:my_app, :router), :handler), :run, []))
  end

  def two_settings do
    Application.put_env(:my_app, :other, opts(MyApp.Handler))
    inline_read()
    IO.puts(apply(Keyword.fetch!(Application.fetch_env!(:my_app, :other), :handler), :run, []))
  end

  def maybe_replaced do
    if System.get_env("GOOD"), do: store(opts(MyApp.Handler)), else: :ok
    IO.puts(apply(Keyword.fetch!(Application.fetch_env!(:my_app, :router), :handler), :run, []))
  end
  defp fallback do
    settings = Application.fetch_env!(:my_app, :router)
    handler = Keyword.get(settings, :handler, MyApp.Handler)
    IO.puts(apply(handler, :run, []))
  end

  def removed do
    Application.put_env(:my_app, :router, label: Missing.Label)
    fallback()
  end

  def removed_batch do
    Application.put_all_env(my_app: [router: [label: Missing.First, label: Missing.Last]])
    fallback()
  end

  def maybe_removed do
    if System.get_env("GOOD"), do: Application.put_env(:my_app, :router, label: Missing.Label), else: :ok
    fallback()
  end
  def replaced_key do
    key = String.to_atom(System.get_env("KEY", "label"))
    Application.put_env(:my_app, :router, [{key, MyApp.Handler}])
    fallback()
  end

  def missing_key do
    key = String.to_atom(System.get_env("KEY", "label"))
    Application.put_env(:my_app, :router, [{key, Missing.Handler}])
    fallback()
  end

  def variable do
    list = [handler: Missing.Handler, label: :data]
    Application.put_env(:my_app, :router, list)
    invoke()
  end

  def helper do
    store(opts(Missing.Handler))
    invoke()
  end

  def computed do
    store(opts(String.to_atom(System.get_env("MODULE", "Elixir.MyApp.Handler"))))
    invoke()
  end

  def envelope do
    store(Keyword.put(opts(Missing.Handler), :label, :new))
    invoke()
  end

  def dynamic do
    key = String.to_atom(System.get_env("FIELD", "handler"))
    store(Keyword.put(opts(MyApp.Handler), key, Missing.Handler))
    invoke()
  end

  def batch do
    Application.put_all_env(my_app: [router: opts(Missing.Handler)])
    invoke()
  end

  def nested do
    Application.put_env(:my_app, :nested, outer: opts(Missing.Handler))
    settings = Application.fetch_env!(:my_app, :nested)
    IO.puts(apply(Keyword.fetch!(settings[:outer], :handler), :run, []))
  end

  # Each snapshot retains the writer visible when it was read.
  def ordered do
    first()
    reverse_last()
    main()
  end

  def snapshot do
    Application.put_env(:my_app, :router, handler: MyApp.Handler, handler: Missing.Handler)
    settings = Application.fetch_env!(:my_app, :router)
    Application.put_env(:my_app, :router, handler: Missing.Handler, handler: MyApp.Handler)
    IO.puts(apply(Keyword.fetch!(settings, :handler), :run, []))
  end

  def stale do
    Application.put_env(:my_app, :router, handler: Missing.Handler, handler: MyApp.Handler)
    settings = Application.fetch_env!(:my_app, :router)
    Application.put_env(:my_app, :router, handler: MyApp.Handler, handler: Missing.Handler)
    IO.puts(apply(Keyword.fetch!(settings, :handler), :run, []))
  end

  def conditional do
    Application.put_env(:my_app, :router, handler: Missing.Handler, handler: MyApp.Handler)
    if System.get_env("GOOD"), do: store(pair(MyApp.Handler)), else: :ok
    invoke()
  end

  def concurrent do
    spawn(fn -> Application.put_env(:my_app, :router, handler: Missing.Handler, handler: MyApp.Handler) end)
    store(pair(MyApp.Handler))
    invoke()
  end

  def repeated do
    Application.put_env(:my_app, :router, label: :other)
    store(pair(MyApp.Handler))
    copied()
  end

  def main do
    store(opts(MyApp.Handler))
    invoke()
    store(Keyword.put(opts(Missing.Handler), :handler, MyApp.Handler))
    invoke()
  end
end
EX
for target in native actor; do
  exn check stored-settings --"$target"
  for entry in first reverse_last joined ordered snapshot; do
    exn check stored-settings --"$target" --entry "MyApp.$entry/0"
  done
  invalid=(variable helper computed envelope dynamic batch nested concat append last reverse_first joined_last many computed_last bound forwarded indirect stale conditional)
  if [[ $target == actor ]]; then invalid+=(concurrent); fi
  for entry in "${invalid[@]}"; do
    if exn check stored-settings --"$target" --entry "MyApp.$entry/0" --diagnostics json >stdout 2>stderr; then
      echo "accepted invalid handler in $entry ($target)" >&2
      exit 1
    fi
    field=':router, key path [:handler]'
    if [[ $entry == nested ]]; then field=':nested, key path [:outer, :handler]'; fi
    tail -n1 stderr | jq -e --arg field "$field" --arg entry "$entry" '
      .code == "EXN-CONFIG-MODULE" and
      (.message | startswith(
        (if $entry == "computed" or $entry == "computed_last" then "An application write computes a module for"
         else "configuration names module Missing.Handler" end) +
        "\n(config :my_app, " + $field + ")"))'
  done
done

# The file and role of each alias distinguish two equal handler names.
for target in native actor; do
  exn explain-reachability stored-settings --"$target" --entry MyApp.replacement/0 |
    jq -e '[.source_aliases[] | select(.config_receiver or .receiver_argument) |
        [(.file | endswith("/lib/main.ex")), .line, .column, .atom]] ==
      [[true, 15, 48, "Elixir.MyApp.Handler"]]'
  exn explain-reachability stored-settings --"$target" --entry MyApp.reused/0 |
    jq -e '[.source_aliases[] | select(.config_receiver or .receiver_argument) |
        [.role, .line, .column, .atom]] | sort ==
      [["value", 9, 19, "Elixir.MyApp.Handler"], ["value", 11, 16, "Elixir.MyApp.Handler"]]'
done

cat >stored-settings/config/config.exs <<'EX'
import Config
config :my_app, :router, handler: Missing.Default, label: Missing.Before
config :my_app, :nested, outer: [handler: MyApp.Handler]
config :my_app, :other, handler: Missing.Second, label: Missing.Label
EX
for target in native actor; do
  exn explain-reachability stored-settings --"$target" --entry MyApp.literals/0 |
    jq -e '[.source_aliases[] | select(.config_receiver or .receiver_argument) |
        [.role, .line, .column, .atom]] | sort ==
      [["value", 30, 52, "Elixir.MyApp.Handler"], ["value", 32, 78, "Elixir.MyApp.Handler"]]'
  exn explain-reachability stored-settings --"$target" --entry MyApp.removed/0 |
    jq -e 'any(.source_aliases[]; .atom == "Elixir.Missing.Default" and .role == "config") and
      all(.source_aliases[]; .config_receiver == false)'
  for entry in replacement earlier replaced_batch two_settings removed removed_batch replaced_key; do
    exn check stored-settings --"$target" --entry "MyApp.$entry/0"
  done
  for entry in saved_default saved_app optional_write maybe_replaced maybe_removed missing_key helper; do
    if exn check stored-settings --"$target" --entry "MyApp.$entry/0" --diagnostics json >stdout 2>stderr; then
      echo "accepted a missing module after $entry ($target)" >&2
      exit 1
    fi
    tail -n1 stderr | jq -e --arg entry "$entry" '
      .code == "EXN-CONFIG-MODULE" and
      (.message | startswith("configuration names module " +
        (if $entry == "helper" or $entry == "missing_key" then "Missing.Handler" else "Missing.Default" end) +
        "\n(config :my_app, :router, key path [:handler])"))'
  done
done

# The last handler remains visible even without an initial handler.
sed -i 's/handler: Missing.Default, label: Missing.Before/label: :before/' stored-settings/config/config.exs
for target in native actor; do
  if exn check stored-settings --"$target" --entry MyApp.repeated/0 --diagnostics json >stdout 2>stderr; then
    echo "accepted the missing last handler without a startup value ($target)" >&2
    exit 1
  fi
  tail -n1 stderr | jq -e '.code == "EXN-CONFIG-MODULE" and
    (.message | startswith("configuration names module Missing.Handler\n(config :my_app, :router, key path [:handler])"))'
done

# The receiver may come from a different setting. Keep the original
# field, duplicate order and diagnostic even through several copies.
mkdir -p copied-settings/{lib,config}
cp stored-settings/mix.exs copied-settings/
cat >copied-settings/config/config.exs <<'EX'
import Config
config :my_app, :source, handler: MyApp.Handler, handler: Missing.Handler
config :my_app, :middle, handler: MyApp.Handler
config :my_app, :router, handler: MyApp.Handler
config :my_app, :backup, handler: Missing.Handler, label: MyApp.Handler
EX
cat >copied-settings/lib/main.ex <<'EX'
defmodule MyApp.Handler do
  def run, do: "ok"
end
defmodule MyApp do
  defp read(name), do: Application.fetch_env!(:my_app, name)
  defp store(value), do: Application.put_env(:my_app, :router, value)
  defp invoke, do: apply(Keyword.fetch!(read(:router), :handler), :run, [])
  def main do
    store(read(:source))
    invoke()
    store(Keyword.put(read(:backup), :handler, MyApp.Handler))
    invoke()
  end
  def last do
    store(read(:source))
    apply(Map.fetch!(Map.new(read(:router)), :handler), :run, [])
  end
  def selected do
    store(handler: Keyword.fetch!(read(:backup), :handler))
    invoke()
  end
  def cycle do
    Application.put_env(:my_app, :middle, read(:backup))
    store(read(:middle))
    Application.put_env(:my_app, :backup, read(:router))
    invoke()
  end
  def initial, do: invoke()
end
EX
for target in native actor; do
  exn check copied-settings --"$target"
  # The first call uses the source setting. The second uses the literal
  # in Keyword.put. Both overwrite the initial router before dispatch.
  exn explain-reachability copied-settings --"$target" |
    jq -e '[.source_aliases[] | select(.config_receiver or .receiver_argument) |
      [.line, .column, .atom, .config_receiver, .receiver_argument]] | sort ==
      [[2,35,"Elixir.MyApp.Handler",true,false], [11,48,"Elixir.MyApp.Handler",false,true]]'
  exn explain-reachability copied-settings --"$target" --entry MyApp.initial/0 |
    jq -e '[.source_aliases[] | select(.config_receiver) | [.line, .column, .atom]] ==
      [[4,35,"Elixir.MyApp.Handler"]]'
  for entry in last selected cycle; do
    setting=backup
    if [[ $entry == last ]]; then setting=source; fi
    if exn check copied-settings --"$target" --entry "MyApp.$entry/0" --diagnostics json >stdout 2>stderr; then
      echo "accepted missing module copied from $setting through $entry ($target)" >&2
      exit 1
    fi
    tail -n1 stderr | jq -e --arg setting "$setting" '
      .code == "EXN-CONFIG-MODULE" and
      (.message | startswith("configuration names module Missing.Handler\n(config :my_app, :" + $setting + ", key path [:handler])"))'
  done
done

sed -i 's/:router, handler: MyApp.Handler/:router, handler: Missing.Startup/' copied-settings/config/config.exs
for target in native actor; do
  exn check copied-settings --"$target"
  if exn check copied-settings --"$target" --entry MyApp.initial/0 --diagnostics json >stdout 2>stderr; then
    echo "accepted the initial missing router ($target)" >&2
    exit 1
  fi
  tail -n1 stderr | jq -e '.code == "EXN-CONFIG-MODULE" and
    (.message | startswith("configuration names module Missing.Startup\n(config :my_app, :router, key path [:handler])"))'
done
sed -i 's/:router, handler: Missing.Startup/:router, handler: MyApp.Handler/' copied-settings/config/config.exs

cat >copied-settings/config/runtime.exs <<'EX'
import Config
config :my_app, :backup, handler: String.to_atom(System.get_env("MODULE", "Elixir.MyApp.Handler"))
EX
for target in native actor; do
  if exn check copied-settings --"$target" --entry MyApp.selected/0 --diagnostics json >stdout 2>stderr; then
    echo "accepted an unbounded handler copied from backup ($target)" >&2
    exit 1
  fi
  tail -n1 stderr | jq -e '.code == "EXN-CONFIG-MODULE" and
    (.message | startswith("config/runtime.exs computes a module for\n(config :my_app, :backup, key path [:handler])"))'
done

# Equality with a computed key selects the same ordered pairs as a
# literal. Preserve only the aliases that can reach the chosen output.
mkdir -p filtered-settings/{lib,config}
cp stored-settings/mix.exs filtered-settings/
cat >filtered-settings/config/config.exs <<'EX'
import Config
config :my_app, :router, handler: Missing.Handler, label: MyApp.Handler
config :my_app, :duplicates, handler: Missing.Handler, handler: MyApp.Handler
config :my_app, :labels, handler: MyApp.Handler, label: Missing.Label
EX
cat >filtered-settings/lib/main.ex <<'EX'
defmodule MyApp.Handler do
  def run, do: "ok"
end
defmodule MyApp do
  defp rename(v), do: {:picked, v}
  defp forward(v), do: rename(v)
  defp pair(v, k), do: {k, v}
  defp exclude(key) do
    settings = Application.fetch_env!(:my_app, :router)
    table = for {k, v} <- settings, k != key, into: %{}, do: {:picked, v}
    IO.puts(apply(Map.fetch!(table, :picked), :run, []))
  end
  def without_label, do: exclude(:label)
  def without_handler, do: exclude(:handler)

  def retained do
    settings = Application.fetch_env!(:my_app, :router)
    table = for {k, v} <- settings, :label !== k, into: %{}, do: {k, v}
    apply(Map.fetch!(table, :handler), :run, [])
  end

  def replaced do
    settings = Application.fetch_env!(:my_app, :router)
    key = :handler
    table = for {k, v} <- settings, k != key, into: %{picked: settings[:handler]}, do: forward(v)
    IO.puts(apply(Map.fetch!(table, :picked), :run, []))
  end

  def last_kept do
    settings = Application.fetch_env!(:my_app, :duplicates)
    table = for {k, v} <- settings, k !== :label, into: %{}, do: {:picked, v}
    IO.puts(apply(Map.fetch!(table, :picked), :run, []))
  end

  def forwarded do
    settings = Application.fetch_env!(:my_app, :router)
    table = for {_, v} <- settings, into: %{}, do: forward(v)
    IO.puts(apply(Map.fetch!(table, :picked), :run, []))
  end
  def duplicate do
    settings = Application.fetch_env!(:my_app, :duplicates)
    table = Enum.into(settings, %{}, fn {k, v} -> pair(v, k) end)
    IO.puts(apply(Map.fetch!(table, :handler), :run, []))
  end
  def filtered_pair do
    settings = Application.fetch_env!(:my_app, :router)
    table = for {k, v} <- settings, k == :handler, into: %{}, do: forward(v)
    apply(Map.fetch!(table, :picked), :run, [])
  end
  def callback_pair do
    settings = Application.fetch_env!(:my_app, :router)
    table = Enum.into(settings, %{}, fn {k, v} -> pair(v, k) end)
    apply(Map.fetch!(table, :handler), :run, [])
  end

  defp pick(settings, key) do
    table = for {k, v} <- settings, k == key, into: %{}, do: {:picked, v}
    IO.puts(apply(Map.fetch!(table, :picked), :run, []))
  end
  defp dynamic, do: String.to_atom(System.get_env("KEY", "handler"))

  def main do
    settings = Application.fetch_env!(:my_app, :router)
    pick(settings, :label)
    pick(Application.fetch_env!(:my_app, :duplicates), :handler)
    key = :label
    table = for {k, v} <- settings, k == key, into: %{picked: settings[:handler]}, do: {:picked, v}
    IO.puts(apply(Map.fetch!(table, :picked), :run, []))
  end

  def kept do
    settings = Application.fetch_env!(:my_app, :labels)
    key = dynamic()
    table = for {k, v} <- settings, k == key, into: %{}, do: {k, v}
    IO.puts(apply(Map.fetch!(table, :handler), :run, []))
  end

  def passed, do: pick(Application.fetch_env!(:my_app, :router), :handler)

  def bound do
    key = :handler
    settings = Application.fetch_env!(:my_app, :router)
    table = for {k, v} <- settings, key === k, into: %{}, do: {:picked, v}
    apply(Map.fetch!(table, :picked), :run, [])
  end

  def runtime do
    key = dynamic()
    settings = Application.fetch_env!(:my_app, :router)
    table = for {k, v} <- settings, k == key, into: %{}, do: {:picked, v}
    apply(Map.fetch!(table, :picked), :run, [])
  end

  def absent do
    settings = Application.fetch_env!(:my_app, :router)
    key = :absent
    table = for {k, v} <- settings, k == key, into: %{picked: settings[:handler]}, do: {:picked, v}
    apply(Map.fetch!(table, :picked), :run, [])
  end
end
EX
for target in native actor; do
  exn check filtered-settings --"$target"
  exn check filtered-settings --"$target" --entry MyApp.kept/0
  exn check filtered-settings --"$target" --entry MyApp.forwarded/0
  exn check filtered-settings --"$target" --entry MyApp.duplicate/0
  exn check filtered-settings --"$target" --entry MyApp.without_handler/0
  exn check filtered-settings --"$target" --entry MyApp.replaced/0
  exn check filtered-settings --"$target" --entry MyApp.last_kept/0
  for entry in passed bound runtime absent filtered_pair callback_pair retained without_label; do
    if exn check filtered-settings --"$target" --entry "MyApp.$entry/0" --diagnostics json >stdout 2>stderr; then
      echo "accepted missing handler in filter $entry ($target)" >&2
      exit 1
    fi
    tail -n1 stderr | jq -e '.code == "EXN-CONFIG-MODULE" and
      (.message | startswith("configuration names module Missing.Handler\n(config :my_app, :router, key path [:handler])"))'
  done
done
