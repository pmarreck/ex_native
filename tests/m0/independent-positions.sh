#!/usr/bin/env bash
set -euo pipefail

# A missing module can be ordinary data before or after the chosen
# receiver. A recursive walk, however, reaches every remaining position.
mkdir -p positions/{lib,config}
cat >positions/mix.exs <<'EX'
defmodule MyApp.MixProject do
  use Mix.Project
  def project, do: [app: :my_app, version: "0.1.0"]
end
EX
cat >positions/config/config.exs <<'EX'
import Config
config :my_app, :mods, [MyApp.Handler, Missing.Raw]
config :my_app, :reverse, [Missing.Raw, MyApp.Handler]
config :my_app, :triple, [Missing.First, Missing.Middle, MyApp.Handler]
config :my_app, :late, [MyApp.Handler, MyApp.Handler, Missing.Late]
config :my_app, :same, [MyApp.Handler, MyApp.Handler, MyApp.Handler]
config :my_app, :pairs, handler: Missing.First, label: Missing.Ignore, handler: MyApp.Handler, handler: Missing.Third
EX
cat >positions/lib/main.ex <<'EX'
defmodule MyApp.Handler do
  def run, do: "selected"
end

defmodule MyApp do
  defp mods, do: Application.fetch_env!(:my_app, :mods)
  defp triple, do: Application.fetch_env!(:my_app, :triple)
  defp invoke(mod), do: IO.puts(apply(mod, :run, []))
  defp field, do: String.to_atom(System.get_env("KEY", "label"))
  defp second_of([_, m | _]), do: m
  defp rest_of([_, _ | rest]), do: rest
  defp reduced(xs), do: invoke(hd(rest_of(xs)))
  defp walker([]), do: :ok
  defp walker([m | more]) do
    invoke(m)
    walker(more)
  end

  def good_second do
    [_, mod | _] = Application.fetch_env!(:my_app, :reverse)
    invoke(mod)
  end
  def bad_second, do: invoke(second_of(mods()))
  def last_of_tail, do: invoke(List.last(tl(triple())))
  def middle_of_tail, do: invoke(hd(tl(triple())))
  def hidden_third do
    [_, _, mod] = triple()
    invoke(mod)
  end
  def via_rest, do: reduced(triple())
  def via_second, do: invoke(second_of(triple()))
  def via_walk, do: walker(tl(triple()))
  def via_walk_last, do: walker(tl(tl(triple())))
  def via_walk_missing, do: walker(Application.fetch_env!(:my_app, :late))
  def same, do: invoke(second_of(Application.fetch_env!(:my_app, :same)))
  def walk_same, do: walker(Application.fetch_env!(:my_app, :same))

  def w_past do
    Application.put_env(:my_app, :mods, [field(), MyApp.Handler])
    invoke(List.last(mods()))
  end
  def w_skip_bad do
    Application.put_env(:my_app, :mods, [field(), Missing.Last])
    invoke(second_of(mods()))
  end
  def w_skip_unknown do
    Application.put_env(:my_app, :mods, [MyApp.Handler, field()])
    invoke(second_of(mods()))
  end
  def w_skip_three do
    Application.put_env(:my_app, :mods, [Missing.First, MyApp.Handler, Missing.Last])
    invoke(second_of(mods()))
  end
  def w_late do
    Application.put_env(:my_app, :mods, [Missing.First, Missing.Last, MyApp.Handler])
    reduced(mods())
  end
  defp pairs, do: Application.fetch_env!(:my_app, :pairs)
  defp handlers, do: Keyword.get_values(pairs(), :handler)
  defp get_second(opts, key), do: invoke(hd(tl(Keyword.get_values(opts, key))))
  def kw_second, do: invoke(second_of(handlers()))
  def kw_direct, do: invoke(hd(tl(Keyword.get_values(pairs(), :handler))))
  def kw_helper, do: get_second(pairs(), :handler)
  def kw_walk, do: walker(tl(handlers()))
  def kw_third, do: reduced(handlers())
  def kw_last, do: invoke(List.last(tl(handlers())))
  defp store([]), do: Application.put_env(:my_app, :mods, [Missing.Skip, MyApp.Handler])
  defp store([_ | tail]), do: store(tail)
  defp store_bad([]), do: Application.put_env(:my_app, :mods, [MyApp.Handler, Missing.Selected])
  defp store_bad([_ | tail]), do: store_bad(tail)
  defp store_unknown([]), do: Application.put_env(:my_app, :mods, [MyApp.Handler, field()])
  defp store_unknown([_ | tail]), do: store_unknown(tail)
  def after_store do
    store([1, 2])
    invoke(second_of(mods()))
  end
  def after_bad do
    store_bad([1, 2])
    invoke(second_of(mods()))
  end
  def after_unknown do
    store_unknown([1, 2])
    invoke(second_of(mods()))
  end
  defp cycle([]), do: :ok
  defp cycle([_ | tail]) do
    Application.put_env(:my_app, :mods, [Missing.Skip, MyApp.Handler])
    invoke(second_of(mods()))
    cycle(tail)
  end
  def each_write, do: cycle([1, 2])
  defp maybe([]), do: :ok
  defp maybe([_ | tail]) do
    Application.put_env(:my_app, :mods, [Missing.Skip, MyApp.Handler])
    maybe(tail)
  end
  def optional_store do
    maybe(if System.get_env("KEY") == "handler", do: [], else: [1, 2])
    invoke(second_of(mods()))
  end
  defp visit([]), do: invoke(second_of(mods()))
  defp visit([_ | tail]) do
    Application.put_env(:my_app, :mods, [Missing.Ignore, Missing.Inside])
    visit(tail)
  end
  def inside do
    Application.put_env(:my_app, :mods, [Missing.Ignore, MyApp.Handler])
    visit([1, 2])
  end
  defp optional([]), do: :ok
  defp optional([_ | tail]) do
    Application.put_env(:my_app, :reverse, [Missing.Skip, MyApp.Handler])
    optional(tail)
  end
  def choose do
    optional(if System.get_env("KEY") == "handler", do: [], else: [1, 2])
    invoke(second_of(Application.fetch_env!(:my_app, :reverse)))
  end
  defp via, do: mods()
  def after_via do
    Application.put_env(:my_app, :mods, [MyApp.Handler, Missing.Selected])
    invoke(second_of(via()))
  end
  defp a([]), do: :ok
  defp a([_ | tail]) do
    invoke(second_of(mods()))
    b(tail)
  end
  defp b(tail) do
    Application.put_env(:my_app, :mods, [Missing.Skip, MyApp.Handler])
    a(tail)
  end
  def mutual, do: a([1, 2, 3])
  def mutual_ok do
    Application.put_env(:my_app, :mods, [Missing.Skip, MyApp.Handler])
    a([1, 2, 3])
  end
  def except do
    try do
      Application.put_env(:my_app, :mods, [Missing.Skip, Missing.Rescue])
      raise ArgumentError
    rescue
      ArgumentError -> invoke(second_of(mods()))
    end
  end
  def except_ok do
    try do
      Application.put_env(:my_app, :mods, [Missing.Skip, MyApp.Handler])
      raise ArgumentError
    rescue
      ArgumentError -> invoke(second_of(mods()))
    end
  end
  def early do
    try do
      if System.get_env("KEY") == "handler", do: raise(ArgumentError), else: :ok
      Application.put_env(:my_app, :mods, [Missing.Skip, MyApp.Handler])
      raise ArgumentError
    rescue
      ArgumentError -> invoke(second_of(mods()))
    end
  end
  def main do
    kw_second()
    kw_direct()
    kw_helper()
    good_second()
    last_of_tail()
    hidden_third()
    via_rest()
    via_walk_last()
    same()
    walk_same()
    w_past()
    after_store()
    each_write()
    choose()
    mutual_ok()
    except_ok()
  end
end
EX

selected() {
  exn explain-reachability positions --"$target" --entry "MyApp.$1/0" |
    jq -e --argjson expected "$2" --arg role "${3:-config_receiver}" '
      [.source_aliases[] | select(.config_receiver or .receiver_argument)] as $sites |
        all($sites[]; .[$role] and .atom == "Elixir.MyApp.Handler") and
        ([$sites[] | [.line, .column]] | sort) == $expected'
}
rejected() {
  if exn check positions --"$target" --entry "MyApp.$1/0" --diagnostics json >stdout 2>stderr; then
    echo "accepted an unavailable receiver in $1 ($target)" >&2
    exit 1
  fi
  tail -n1 stderr | jq -e --arg module "$2" --arg key "$3" '
    .code == "EXN-CONFIG-MODULE" and
    (.message | startswith((if $module == "unknown" then "An application write computes a module for"
      else "configuration names module " + $module end) + "\n(config :my_app, :" + $key + ")"))'
}
for target in native actor; do
  selected good_second '[[3,41]]'
  for entry in last_of_tail hidden_third via_rest via_walk_last; do
    selected "$entry" '[[4,58]]'
  done
  selected same '[[6,40]]'
  exn emit-rust positions --"$target" --entry MyApp.same/0 --out-dir "same-$target"
  jq -e '[.[] | select(.config_path == ["my_app", "same"]) |
      [.role, .column, .config_receiver]] | sort ==
      [["config",25,false], ["config",40,true], ["config",55,false]]' \
    "same-$target/source-aliases.json"
  selected walk_same '[[6,25],[6,40],[6,55]]'
  selected w_past '[[39,51]]' receiver_argument
  selected w_skip_three '[[51,57]]' receiver_argument
  selected w_late '[[55,71]]' receiver_argument
  for entry in kw_second kw_direct kw_helper; do
    selected "$entry" '[[7,81]]'
  done
  for entry in kw_walk kw_third kw_last; do
    rejected "$entry" Missing.Third 'pairs, key path [:handler]'
  done
  rejected bad_second Missing.Raw mods
  for entry in middle_of_tail via_second via_walk; do
    rejected "$entry" Missing.Middle triple
  done
  rejected via_walk_missing Missing.Late late
  rejected w_skip_bad Missing.Last mods
  rejected w_skip_unknown unknown mods
  selected after_store '[[67,74]]' receiver_argument
  selected each_write '[[87,56]]' receiver_argument
  rejected after_bad Missing.Selected mods
  rejected after_unknown unknown mods
  rejected optional_store Missing.Raw mods
  # The base clause reads the value installed by the previous iteration.
  rejected inside Missing.Inside mods
  rejected after_via Missing.Selected mods
  rejected mutual Missing.Raw mods
  selected mutual_ok '[[130,56],[135,56]]' receiver_argument
  rejected except Missing.Rescue mods
  selected except_ok '[[148,58]]' receiver_argument
  rejected early Missing.Raw mods
  # Zero iterations preserve the startup receiver. Later iterations
  # replace it with a distinct source occurrence of the same atom.
  exn explain-reachability positions --"$target" --entry MyApp.choose/0 |
    jq -e '[.source_aliases[] | select(.config_receiver or .receiver_argument) |
        [.line, .column, .atom, .config_receiver, .receiver_argument]] | sort ==
        [[3,41,"Elixir.MyApp.Handler",true,false], [112,59,"Elixir.MyApp.Handler",false,true]]'
done
