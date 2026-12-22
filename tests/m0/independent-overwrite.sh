#!/usr/bin/env bash
set -euo pipefail

# Only the winning handler may be called. Unavailable labels and
# displaced handlers must remain valid data in either target.
mkdir -p overwrite/{lib,config}
cat >overwrite/mix.exs <<'EX'
defmodule MyApp.MixProject do
  use Mix.Project
  def project, do: [app: :my_app, version: "0.1.0"]
end
EX
cat >overwrite/config/config.exs <<'EX'
import Config
config :my_app, :router, handler: Missing.Default, label: MyApp.Handler
config :my_app, :other, handler: Missing.Second
EX
cat >overwrite/lib/main.ex <<'EX'
defmodule MyApp.Handler do
  def run, do: "selected"
end

defmodule MyApp do
  defp field, do: String.to_atom(System.get_env("KEY", "label"))
  defp first do
    options = Application.fetch_env!(:my_app, :router)
    IO.puts(apply(Keyword.get(options, :handler, MyApp.Fallback), :run, []))
  end
  defp last do
    settings = Application.fetch_env!(:my_app, :router)
    IO.puts(apply(Map.fetch!(Map.new(settings), :handler), :run, []))
  end
  defp current do
    settings = Application.get_env(:my_app, :router, [handler: MyApp.Handler])
    IO.puts(apply(Keyword.fetch!(settings, :handler), :run, []))
  end

  defp originals do
    key = field()
    Application.put_env(:my_app, :router, [{key, MyApp.Handler}, {:label, MyApp.Handler}])
    first()
    Application.put_env(:my_app, :router, [{:handler, MyApp.Handler}, {key, Missing.Handler}, {:handler, Missing.Handler}])
    first()
    Application.put_env(:my_app, :router, [{:handler, Missing.Handler}, {key, Missing.Handler}, {:handler, MyApp.Handler}])
    last()
    Application.put_env(:my_app, :router, [])
    first()
    labels = [label: Missing.Label]
    Application.put_env(:my_app, :router, labels)
    first()
    Application.put_all_env(my_app: [router: [label: Missing.Label], other: [handler: Missing.Wrong]])
    first()
    Application.delete_env(:my_app, :router)
    current()
    Application.put_env(:my_app, :router, [{field(), MyApp.Handler}, {:label, MyApp.Handler}])
    first()
    middle()
    first()
    last()
    Application.put_env(:my_app, :router, [handler: MyApp.Handler, label: Missing.Label, handler: MyApp.Handler])
    settings = Application.fetch_env!(:my_app, :router)
    for {:handler, mod} <- settings, do: IO.puts(apply(mod, :run, []))
    :ok
  end

  defp middle do
    key = field()
    Application.put_all_env(my_app: [router: [{:handler, MyApp.Handler}, {key, Missing.Middle}, {:handler, MyApp.Handler}]])
  end

  def every do
    middle()
    settings = Application.fetch_env!(:my_app, :router)
    for {:handler, mod} <- settings, do: IO.puts(apply(mod, :run, []))
  end

  def all_values do
    middle()
    settings = Application.fetch_env!(:my_app, :router)
    for mod <- Keyword.get_values(settings, :handler), do: IO.puts(apply(mod, :run, []))
  end

  def duplicates do
    Application.put_env(:my_app, :router, [handler: MyApp.Handler, handler: Missing.Middle, handler: MyApp.Handler])
    settings = Application.fetch_env!(:my_app, :router)
    for {:handler, mod} <- settings, do: IO.puts(apply(mod, :run, []))
  end

  def after_map do
    Application.delete_env(:my_app, :router)
    Application.put_env(:my_app, :router, %{label: MyApp.Handler, handler: MyApp.Handler})
    settings = Application.fetch_env!(:my_app, :router)
    IO.puts(apply(Map.fetch!(settings, :handler), :run, []))
  end

  def map_missing do
    Application.delete_env(:my_app, :router)
    Application.put_env(:my_app, :router, %{handler: Missing.Handler})
    settings = Application.fetch_env!(:my_app, :router)
    IO.puts(apply(Map.fetch!(settings, :handler), :run, []))
  end

  defp input, do: Application.fetch_env!(:my_app, :router)
  defp all(opts) do
    for {:handler, mod} <- opts, do: IO.puts(apply(mod, :run, []))
  end
  defp many(opts, k) do
    for mod <- Keyword.get_values(opts, k), do: IO.puts(apply(mod, :run, []))
  end
  defp forward(opts, field), do: many(opts, field)
  defp pick(k) do
    for mod <- Keyword.get_values(input(), k), do: IO.puts(apply(mod, :run, []))
  end
  defp filtered_by(opts, tag) do
    for {k, m} <- opts, tag === k, do: IO.puts(apply(m, :run, []))
  end
  defp except(opts, tag) do
    for {k, m} <- opts, k != tag, do: IO.puts(apply(m, :run, []))
  end
  defp set(mod) do
    Application.put_env(:my_app, :router, [handler: MyApp.Handler, handler: mod, handler: MyApp.Handler])
  end
  defp set_list(list), do: Application.put_env(:my_app, :router, list)
  defp labels do
    Application.put_env(:my_app, :router, [handler: MyApp.Handler, label: Missing.Label, handler: MyApp.Handler])
  end

  def main do
    pick(:label)
    originals()
    labels()
    filtered_by(input(), :handler)
    except(input(), :label)
    forward(input(), :handler)
    for {k, m} <- input(), k == :handler, do: IO.puts(apply(m, :run, []))
    set(MyApp.Handler)
    all(input())
    set_list([handler: MyApp.Handler, handler: MyApp.Handler, handler: MyApp.Handler])
    all(input())
    :ok
  end

  def endpoint_only do
    set(Missing.Middle)
    first()
    last()
  end
  def startup, do: pick(:handler)
  def runtime, do: pick(field())
  def reader do
    middle()
    all(input())
  end
  def reader_many do
    middle()
    forward(input(), :handler)
  end
  def setter do
    set(Missing.Middle)
    all(input())
  end
  def through_list do
    set_list([handler: MyApp.Handler, handler: Missing.Middle, handler: MyApp.Handler])
    all(input())
  end
  def unbounded do
    set(String.to_atom(System.get_env("MODULE", "Elixir.MyApp.Handler")))
    all(input())
  end
  def fail_label do
    labels()
    filtered_by(input(), :label)
  end
  def fail_except do
    labels()
    except(input(), :handler)
  end
  def fail_runtime do
    labels()
    filtered_by(input(), field())
  end
  def snapshot_read do
    opts = input()
    labels()
    all(opts)
  end

  def put_other do
    opts = Keyword.put(input(), :label, MyApp.Handler)
    for mod <- Keyword.get_values(opts, :handler), do: IO.puts(apply(mod, :run, []))
  end
  def put_pairs do
    opts = Keyword.put(input(), :label, MyApp.Handler)
    for {:handler, mod} <- opts, do: IO.puts(apply(mod, :run, []))
  end
  def put_copied do
    handler = Keyword.fetch!(Application.fetch_env!(:my_app, :other), :handler)
    opts = Keyword.put(input(), :handler, handler)
    for mod <- Keyword.get_values(opts, :handler), do: IO.puts(apply(mod, :run, []))
  end
  def delete_other do
    opts = Keyword.delete(input(), :label)
    for mod <- Keyword.get_values(opts, :handler), do: IO.puts(apply(mod, :run, []))
  end
  def edited do
    opts = Keyword.delete(input(), :handler)
    for mod <- Keyword.get_values(opts, :handler), do: IO.puts(apply(mod, :run, []))
    opts = Keyword.put(input(), :handler, MyApp.Handler)
    for mod <- Keyword.get_values(opts, :handler), do: IO.puts(apply(mod, :run, []))
    :ok
  end

  def before_delete do
    settings = Application.fetch_env!(:my_app, :router)
    Application.delete_env(:my_app, :router)
    IO.puts(apply(Keyword.fetch!(settings, :handler), :run, []))
  end

  def optional do
    if System.get_env("CLEAR"), do: Application.delete_env(:my_app, :router), else: :ok
    current()
  end

  def batch do
    Application.put_all_env(my_app: [router: [label: Missing.Label], other: [handler: Missing.Wrong]])
    settings = Application.fetch_env!(:my_app, :other)
    IO.puts(apply(Keyword.fetch!(settings, :handler), :run, []))
  end

  def first_unknown do
    key = field()
    Application.put_env(:my_app, :router, [{key, Missing.Handler}, {:handler, MyApp.Handler}])
    first()
  end

  def last_unknown do
    key = field()
    Application.put_env(:my_app, :router, [{:handler, MyApp.Handler}, {key, Missing.Handler}])
    last()
  end

  def last_missing do
    key = field()
    Application.put_env(:my_app, :router, [{:handler, MyApp.Handler}, {key, MyApp.Handler}, {:handler, Missing.Handler}])
    last()
  end

  def computed do
    key = field()
    handler = String.to_atom(System.get_env("MODULE", "Elixir.MyApp.Handler"))
    Application.put_env(:my_app, :router, [{:label, Missing.Label}, {key, handler}])
    first()
  end
end

defmodule MyApp.Fallback do
  def run, do: "fallback"
end
EX

for target in native actor; do
  exn explain-reachability overwrite --"$target" |
    jq -e '[.source_aliases[] | select(.config_receiver or .receiver_argument) |
        [.line, .column, .atom]] | sort ==
      [[2, 59, "Elixir.MyApp.Handler"], [22, 50, "Elixir.MyApp.Handler"], [24, 55, "Elixir.MyApp.Handler"], [26, 108, "Elixir.MyApp.Handler"],
       [37, 54, "Elixir.MyApp.Handler"], [42, 53, "Elixir.MyApp.Handler"], [42, 99, "Elixir.MyApp.Handler"],
       [50, 58, "Elixir.MyApp.Handler"], [50, 108, "Elixir.MyApp.Handler"],
       [103, 53, "Elixir.MyApp.Handler"], [103, 91, "Elixir.MyApp.Handler"],
       [107, 53, "Elixir.MyApp.Handler"], [107, 99, "Elixir.MyApp.Handler"],
       [118, 9, "Elixir.MyApp.Handler"], [120, 24, "Elixir.MyApp.Handler"],
       [120, 48, "Elixir.MyApp.Handler"], [120, 72, "Elixir.MyApp.Handler"]]'
  exn explain-reachability overwrite --"$target" --entry MyApp.after_map/0 |
    jq -e '[.source_aliases[] | select(.config_receiver or .receiver_argument) |
        [.line, .column, .atom]] == [[73, 76, "Elixir.MyApp.Handler"]]'
  exn explain-reachability overwrite --"$target" --entry MyApp.endpoint_only/0 |
    jq -e '[.source_aliases[] | select(.config_receiver or .receiver_argument) |
        [.line, .column, .atom]] | sort == [[103, 53, "Elixir.MyApp.Handler"], [103, 91, "Elixir.MyApp.Handler"]]'
  exn explain-reachability overwrite --"$target" --entry MyApp.edited/0 |
    jq -e '[.source_aliases[] | select(.config_receiver or .receiver_argument)] == []'
  for entry in put_other put_pairs put_copied delete_other \
               startup runtime reader reader_many setter through_list unbounded fail_label fail_except fail_runtime snapshot_read \
               every all_values duplicates map_missing before_delete optional batch first_unknown last_unknown last_missing computed; do
    if exn check overwrite --"$target" --entry "MyApp.$entry/0" --diagnostics json >stdout 2>stderr; then
      echo "accepted an invalid handler after $entry ($target)" >&2
      exit 1
    fi
    tail -n1 stderr | jq -e --arg entry "$entry" '
      .code == "EXN-CONFIG-MODULE" and
      (.message | startswith(
        (if $entry == "computed" or $entry == "unbounded" then "An application write computes a module for"
         elif (["every","all_values","duplicates","reader","reader_many","setter","through_list"] | index($entry)) then "configuration names module Missing.Middle"
         elif $entry == "put_copied" then "configuration names module Missing.Second"
         elif $entry == "batch" then "configuration names module Missing.Wrong"
         elif ($entry | startswith("fail_")) then "configuration names module Missing.Label"
         elif (["optional","before_delete","startup","runtime","snapshot_read","put_other","put_pairs","delete_other"] | index($entry)) then "configuration names module Missing.Default"
         else "configuration names module Missing.Handler" end) +
        "\n(config :my_app, " + (if $entry == "batch" or $entry == "put_copied" then ":other" else ":router" end) + ", key path [:" +
        (if ($entry | startswith("fail_")) then "label" else "handler" end) + "])"))'
  done
done
