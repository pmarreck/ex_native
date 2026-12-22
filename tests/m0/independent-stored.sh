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
  for entry in first reverse_last joined; do
    exn check stored-settings --"$target" --entry "MyApp.$entry/0"
  done
  for entry in variable helper computed envelope dynamic batch nested concat append last reverse_first joined_last many computed_last bound forwarded indirect; do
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
