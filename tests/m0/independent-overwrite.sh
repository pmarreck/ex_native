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
config :my_app, :mods, [MyApp.Handler, Missing.Raw]
config :my_app, :identical, [MyApp.Handler, MyApp.Handler]
config :my_app, :reverse, [Missing.Raw, MyApp.Handler]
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
    labels()
    via(input(), :handler)
    for mod <- selected(input(), :handler), reduce: :ok do
      _ -> invoke(mod)
    end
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

  defp run_selected(modules) do
    for mod <- modules, do: IO.puts(apply(mod, :run, []))
  end
  defp feed(items), do: run_selected(items)
  defp selected(opts, k), do: Keyword.get_values(opts, k)
  defp via(opts, k), do: feed(selected(opts, k))

  def startup_feed, do: via(input(), :handler)
  def startup_label, do: via(input(), :label)
  def missing_feed do
    set(Missing.Middle)
    via(input(), :handler)
  end
  def unbounded_feed do
    set(String.to_atom(System.get_env("MODULE", "Elixir.MyApp.Handler")))
    run_selected(Keyword.get_values(input(), :handler))
  end

  defp invoke(mod), do: IO.puts(apply(mod, :run, []))
  defp first_of(opts, k), do: List.first(selected(opts, k))
  defp last_of(items), do: List.last(items)
  defp external, do: String.to_atom(System.get_env("MODULE", "Elixir.MyApp.Handler"))

  def selected_ends do
    set(Missing.Middle)
    invoke(first_of(input(), :handler))
    invoke(last_of(selected(input(), :handler)))
  end
  def first_bad do
    set_list([handler: Missing.Handler, handler: MyApp.Handler])
    invoke(first_of(input(), :handler))
  end
  def last_bad do
    set_list([handler: MyApp.Handler, handler: Missing.Handler])
    invoke(last_of(selected(input(), :handler)))
  end
  def selected_head, do: invoke(hd(selected(input(), :handler)))
  def selected_pattern do
    [mod | _] = selected(input(), :handler)
    invoke(mod)
  end
  def reduce_bad do
    set(Missing.Middle)
    Enum.reduce(selected(input(), :handler), :ok, fn mod, _ -> invoke(mod) end)
  end
  def head_write do
    set(hd([external()]))
    all(input())
  end
  def first_write do
    set(List.first([external()]))
    all(input())
  end
  def last_write do
    set(List.last([external()]))
    all(input())
  end
  def pattern_write do
    [handler | _] = [external()]
    set(handler)
    all(input())
  end

  defp store_first(items), do: set(List.first(items))
  defp store_head([mod | _]), do: set(mod)

  def wrapped_write do
    store_first([external()])
    all(input())
  end
  def wrapped_head do
    store_head([external()])
    all(input())
  end
  def wrapped_return do
    set(last_of([external()]))
    all(input())
  end
  def wrapped_known do
    store_first([MyApp.Handler, Missing.Label, MyApp.Handler])
    all(input())
  end
  def wrapped_missing do
    store_first([Missing.Middle])
    all(input())
  end

  defp walker([]), do: :ok
  defp walker([mod | more]) do
    invoke(mod)
    walker(more)
  end
  def rec_mid do
    set(Missing.Middle)
    walker(selected(input(), :handler))
  end
  def second do
    set(Missing.Middle)
    [_, mod | _] = selected(input(), :handler)
    invoke(mod)
  end
  def seed_write do
    for mod <- selected(input(), :handler), reduce: set(MyApp.Handler) do
      _ -> invoke(mod)
    end
  end
  def nested do
    for outer <- selected(input(), :handler), reduce: :ok do
      _ ->
        for inner <- selected(input(), :label), reduce: :ok do
          _ -> invoke(inner)
        end
        invoke(outer)
    end
  end
  def discarded do
    _ = List.first(selected(input(), :absent), MyApp.Handler)
    set(MyApp.Handler)
    all(input())
  end
  def none do
    set(List.first(selected(input(), :absent), MyApp.Handler))
    all(input())
  end
  def plain, do: invoke(hd([Missing.Plain]))
  defp mods, do: Application.fetch_env!(:my_app, :mods)
  def head_raw, do: invoke(hd(mods()))
  def last_raw, do: invoke(List.last(mods()))
  def each_raw, do: run_selected(mods())
  def write_raw do
    set(hd(mods()))
    all(input())
  end
  def write_bad do
    set(List.last(mods()))
    all(input())
  end
  def identical do
    handlers = Application.fetch_env!(:my_app, :identical)
    invoke(List.last(handlers))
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

  def w_hd do
    Application.put_env(:my_app, :mods, [Missing.W])
    invoke(hd(mods()))
  end
  def w_last do
    Application.put_env(:my_app, :mods, [MyApp.Handler, Missing.W])
    invoke(List.last(mods()))
  end
  def w_good do
    Application.put_env(:my_app, :mods, [Missing.W, MyApp.Handler])
    invoke(List.last(mods()))
  end
  def w_walk do
    Application.put_env(:my_app, :mods, [Missing.W])
    walker(mods())
  end
  def w_unknown do
    Application.put_env(:my_app, :mods, [field()])
    invoke(hd(mods()))
  end
  def tl_raw, do: invoke(hd(tl(mods())))
  def tl_good, do: invoke(hd(tl(Application.fetch_env!(:my_app, :reverse))))
  def via_delete do
    opts = Keyword.delete(input(), :x)
    set(MyApp.Handler)
    all(tl(opts))
  end
  def via_put do
    opts = Keyword.put(input(), :x, MyApp.Handler)
    set(MyApp.Handler)
    all(tl(opts))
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
  exn explain-reachability overwrite --"$target" --entry MyApp.startup_label/0 |
    jq -e '[.source_aliases[] | select(.config_receiver or .receiver_argument) |
        [.line, .column, .atom]] == [[2, 59, "Elixir.MyApp.Handler"]]'
  exn explain-reachability overwrite --"$target" --entry MyApp.selected_ends/0 |
    jq -e '[.source_aliases[] | select(.config_receiver or .receiver_argument) |
        [.line, .column, .atom]] | sort == [[103, 53, "Elixir.MyApp.Handler"], [103, 91, "Elixir.MyApp.Handler"]]'
  exn explain-reachability overwrite --"$target" --entry MyApp.wrapped_known/0 |
    jq -e '[.source_aliases[] | select(.config_receiver or .receiver_argument) |
        [.line, .column, .atom]] | sort == [[103, 53, "Elixir.MyApp.Handler"], [103, 91, "Elixir.MyApp.Handler"],
        [254, 18, "Elixir.MyApp.Handler"]]'
  for entry in selected_ends wrapped_known plain none discarded w_good tl_good via_delete; do
    exn check overwrite --"$target" --entry "MyApp.$entry/0" --diagnostics json
  done
  exn explain-reachability overwrite --"$target" --entry MyApp.head_raw/0 |
    jq -e '[.source_aliases[] | select(.config_receiver or .receiver_argument) |
        [.line, .column, .atom]] == [[4, 25, "Elixir.MyApp.Handler"]]'
  exn explain-reachability overwrite --"$target" --entry MyApp.identical/0 |
    jq -e '[.source_aliases[] | select(.config_receiver or .receiver_argument) |
        [.line, .column, .atom]] == [[5, 45, "Elixir.MyApp.Handler"]]'
  exn explain-reachability overwrite --"$target" --entry MyApp.write_raw/0 |
    jq -e '[.source_aliases[] | select(.config_receiver or .receiver_argument) |
        [.line, .column, .atom]] | sort == [[4, 25, "Elixir.MyApp.Handler"],
        [103, 53, "Elixir.MyApp.Handler"], [103, 91, "Elixir.MyApp.Handler"]]'
  for entry in w_hd w_last w_walk w_unknown; do
    if exn check overwrite --"$target" --entry "MyApp.$entry/0" --diagnostics json >stdout 2>stderr; then
      echo "accepted a written module through $entry ($target)" >&2
      exit 1
    fi
    tail -n1 stderr | jq -e --arg entry "$entry" '.code == "EXN-CONFIG-MODULE" and
      (.message | startswith((if $entry == "w_unknown" then "An application write computes a module for"
        else "configuration names module Missing.W" end) + "\n(config :my_app, :mods)"))'
  done
  for entry in last_raw each_raw write_bad tl_raw; do
    if exn check overwrite --"$target" --entry "MyApp.$entry/0" --diagnostics json >stdout 2>stderr; then
      echo "accepted Missing.Raw through $entry ($target)" >&2
      exit 1
    fi
    tail -n1 stderr | jq -e '.code == "EXN-CONFIG-MODULE" and
      (.message | startswith("configuration names module Missing.Raw\n(config :my_app, :mods)"))'
  done
  for entry in via_put rec_mid second seed_write nested wrapped_write wrapped_head wrapped_return wrapped_missing \
               first_bad last_bad selected_head selected_pattern reduce_bad head_write first_write last_write pattern_write \
               startup_feed missing_feed unbounded_feed put_other put_pairs put_copied delete_other \
               startup runtime reader reader_many setter through_list unbounded fail_label fail_except fail_runtime snapshot_read \
               every all_values duplicates map_missing before_delete optional batch first_unknown last_unknown last_missing computed; do
    if exn check overwrite --"$target" --entry "MyApp.$entry/0" --diagnostics json >stdout 2>stderr; then
      echo "accepted an invalid handler after $entry ($target)" >&2
      exit 1
    fi
    tail -n1 stderr | jq -e --arg entry "$entry" '
      .code == "EXN-CONFIG-MODULE" and
      (.message | startswith(
        (if (["computed","unbounded","unbounded_feed","head_write","first_write","last_write","pattern_write","wrapped_write","wrapped_head","wrapped_return"] | index($entry)) then "An application write computes a module for"
         elif (["every","all_values","duplicates","reader","reader_many","setter","through_list","missing_feed","reduce_bad","wrapped_missing","rec_mid","second"] | index($entry)) then "configuration names module Missing.Middle"
         elif $entry == "put_copied" then "configuration names module Missing.Second"
         elif $entry == "batch" then "configuration names module Missing.Wrong"
         elif ($entry | startswith("fail_")) then "configuration names module Missing.Label"
         elif (["via_put","optional","before_delete","startup","runtime","snapshot_read","put_other","put_pairs","delete_other","startup_feed","selected_head","selected_pattern","seed_write","nested"] | index($entry)) then "configuration names module Missing.Default"
         else "configuration names module Missing.Handler" end) +
        "\n(config :my_app, " + (if $entry == "batch" or $entry == "put_copied" then ":other" else ":router" end) + ", key path [:" +
        (if ($entry | startswith("fail_")) then "label" else "handler" end) + "])"))'
  done
done
