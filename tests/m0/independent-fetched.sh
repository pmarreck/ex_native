#!/usr/bin/env bash
# A successful fetch wraps the configured module in {:ok, value}.
# Check the origin in the caller and across a helper boundary.
set -euo pipefail

# Sibling checks share the sandbox and Cargo target. Require a fresh
# fixture so a stale runtime.exs cannot change the expected diagnostic.
mkdir fetched
mkdir fetched/{config,lib}
cp configured-handler/mix.exs fetched/mix.exs
for projection in match helper element snapshot argument parameter; do
  case $projection in
    match) read='{:ok, handler} = Application.fetch_env(:my_app, :handler)' ;;
    helper) read='handler = unpack(Application.fetch_env(:my_app, :handler))' ;;
    element) read='handler = elem(:application.get_env(:my_app, :handler), 1)' ;;
    snapshot) read='handler = Keyword.get(Application.get_all_env(:my_app), :handler)' ;;
    argument) read='handler = lookup(:application.get_all_env(:my_app), :handler)' ;;
    parameter) read='handler = configured(:handler)' ;;
  esac
  cat >fetched/config/config.exs <<'EX'
import Config
config :my_app, :handler, MyApp.Handler
config :my_app, :label, MyApp.Handler
EX
  # parser corpus: captured fetched
  cat >fetched/lib/main.ex <<EX
defmodule MyApp.Other do
  def run, do: "other"
end
defmodule MyApp do
  def main do
    $read
    IO.puts(apply(handler, :run, []))
  end
  def unpack({:ok, value}), do: value
  def lookup(options, key), do: Keyword.get(options, key)
  def configured(key), do: Keyword.get(Application.get_all_env(:my_app), key)
end
EX
  capture_parser_source fetched fetched/lib/main.ex
  if exn check fetched --native --diagnostics json >stdout 2>stderr; then
    echo "accepted a missing module via $projection" >&2
    exit 1
  fi
  tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
  diff -u expected-config-error actual
  sed -i 's/:handler, MyApp.Handler/:handler, MyApp.Other/' fetched/config/config.exs
  exn explain-reachability fetched --native | jq -e '
    .source_aliases | map(select(.config_receiver) | .config_path) == [["my_app","handler"]]'

  # A sibling with another storage layout must not obscure the selected
  # module. Test direct, forwarded snapshot and forwarded key separately.
  case "$projection" in
    snapshot|argument|parameter)
      cp -r fetched "mixed-$projection"
      (
        cd "mixed-$projection"
        cat >config/runtime.exs <<'EX'
import Config
config :my_app, :options, 5
EX
        sed -i 's/:handler, MyApp.Other/:handler, MyApp.Handler/' config/config.exs
        if exn check . --native --diagnostics json >stdout 2>stderr; then
          echo "accepted a missing module in a mixed snapshot via $projection" >&2
          exit 1
        fi
        tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
        diff -u ../expected-config-error actual
      )
      ;;
  esac
done

# The success tag and equality comparisons never turn the missing
# handler into a module reference, even through the same helpers.
sed -i 's/:handler, MyApp.Other/:handler, MyApp.Handler/' fetched/config/config.exs
sed -i '/^    handler = /,/^    IO.puts/c\
    result = Application.fetch_env(:my_app, :handler)\
    IO.puts(function_exported?(elem(result, 0), :run, 0))\
    IO.puts(unpack(result) == configured(:handler))' fetched/lib/main.ex
exn explain-reachability fetched --native | jq -e '
  [.source_aliases[] | select(.config_receiver)] == []'

# One shared helper selects a module, an integer and a data atom. The
# projections differ only by their key. Exercise the generated conversions.
sed -i 's/:handler, MyApp.Handler/:handler, MyApp.Other/' mixed-argument/config/config.exs
cat >mixed-argument/lib/main.ex <<'EX'
defmodule MyApp.Other do
  def run, do: "ran"
end
defmodule MyApp do
  def lookup(options, key), do: Keyword.get(options, key)
  def main do
    options = Application.get_all_env(:my_app)
    IO.puts(apply(lookup(options, :handler), :run, []))
    IO.inspect(lookup(options, :options))
    IO.inspect(lookup(options, :label))
    IO.inspect(lookup(options, :missing))
    IO.inspect(lookup(options, String.to_atom(System.get_env("KEY", "options"))))
    IO.inspect(Keyword.get(options, :missing, "absent"))
    IO.inspect(lookup([{:options, 41} | options], :options))
    IO.inspect(lookup([{:extra, 17} | options], :extra))
  end
end
EX
for target in native actor; do
  exn emit-rust mixed-argument "--$target" --out-dir "snapshot-$target"
  exn explain-reachability mixed-argument "--$target" | jq -e '
    [.source_aliases[] | select(.config_receiver) | .config_path] == [["my_app","handler"]]'
  jq -e '.original == {} and .original_macro_expansions == {} and
    .unmeasured_macro_functions == []' "snapshot-$target/reachability.json"
  build_independent_program "snapshot-$target"
  for workers in 1 2 4; do
    env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" \
      "snapshot-$target/target/debug/exnative-application" >actual 2>stderr
    test ! -s stderr
    printf '%s\n' ran 5 MyApp.Handler nil 5 '"absent"' 41 17 | diff -u - actual
  done
done

# The same map supplies a callback and an equal-valued label. Its
# representation may change between the configuration and the call.
mkdir -p converted/{lib,config}
cp configured-handler/mix.exs converted/mix.exs
cat >converted/config/config.exs <<'EX'
import Config
config :my_app, :maybe_first, handler: MyApp.Other, label: MyApp.Handler
config :my_app, :maybe_last, handler: MyApp.Other, limit: 1
config :my_app, :mixed, handler: MyApp.Other, limit: 2
config :my_app, :unknown_choice, handler: MyApp.Other, limit: 2
config :my_app, :maybe_base, handler: MyApp.Handler, label: MyApp.Other
config :my_app, :runtime_first, handler: MyApp.Other, label: MyApp.Other
config :my_app, :runtime_last, handler: MyApp.Other, label: MyApp.Other
config :my_app, :repeat, label: MyApp.Other
config :my_app, :repeat, handler: MyApp.Other
config :my_app, :boot_first, handler: MyApp.Handler, handler: MyApp.Other
config :my_app, :boot_last, handler: MyApp.Other, handler: MyApp.Handler
config :my_app, :routes, %{handler: MyApp.Handler, label: MyApp.Other}
config :my_app, :settings, handler: MyApp.Handler, label: MyApp.Other
config :my_app, :equal_keyword, handler: MyApp.Other, handler: MyApp.Other
config :my_app, :equal_map, handler: MyApp.Other, handler: MyApp.Other
config :my_app, :first, handler: MyApp.Handler, handler: MyApp.Other
config :my_app, :last, handler: MyApp.Other, handler: MyApp.Handler
config :my_app, :reversed, label: MyApp.Other, handler: MyApp.Handler
config :my_app, :live, %{handler: MyApp.Other, label: MyApp.Handler}
config :my_app, :root, MyApp.Other
config :my_app, :options, handler: MyApp.Other, label: MyApp.Handler
config :my_app, :opts, %{router: %{handler: MyApp.Other, label: MyApp.Handler}}
EX
cat >converted/config/runtime.exs <<'EX'
import Config
if System.get_env("EXN_OVERRIDE") == "yes" do
  config :my_app, :maybe_first, handler: MyApp.Handler, handler: MyApp.Override
  config :my_app, :maybe_last, handler: MyApp.Override, handler: MyApp.Handler
  config :my_app, :maybe_base, handler: MyApp.Override
  config :my_app, :unknown_choice, handler: String.to_atom(System.get_env("CHOSEN", "Elixir.MyApp.Override"))
  config :my_app, :mixed, handler: MyApp.Handler, handler: MyApp.Override
else
  :ok
end
config :my_app, :runtime_first, handler: MyApp.Handler, handler: MyApp.Other
config :my_app, :runtime_last, handler: MyApp.Other, handler: MyApp.Handler
config :my_app, :boot_first, label: MyApp.Other
config :my_app, :boot_last, label: MyApp.Other
EX
cat >converted/lib/main.ex <<'EX'
defmodule MyApp.Override do
  def run, do: "override"
end

defmodule MyApp.Other do
  def run, do: "other"
end

defmodule MyApp do
  def main do
    routes = Application.fetch_env!(:my_app, :live)
    # An unknown deleted key invalidates presence facts. It cannot add
    # a __struct__ field or make this ordinary map unsafe to inspect.
    key = String.to_atom(System.get_env("DELETE_KEY", "label"))
    deleted = Map.delete(routes, key)
    IO.inspect(Map.get(deleted, :label, :missing))
    IO.inspect(deleted)
    try do
      IO.inspect(deleted.label)
    rescue
      _error in KeyError -> IO.puts("caught KeyError")
    end
    {_, popped} = Map.pop!(routes, key)
    IO.inspect(popped)
    {label, rest} = Map.pop!(routes, :label)
    IO.inspect(label == MyApp.Handler)
    IO.inspect(apply(after_pop(routes, :label), :run, []))
    {_, first} = Map.pop!(routes, :handler)
    {_, second} = Map.pop!(first, :label)
    IO.inspect(apply(Map.get(second, :label, MyApp.Other), :run, []))
    {_, remaining} = Map.pop(routes, :label)
    IO.inspect(apply(Map.get(remaining, :label, MyApp.Other), :run, []))
    IO.inspect(apply(Map.get(rest, :label, MyApp.Other), :run, []))
    IO.inspect(apply(Map.fetch!(rest, :handler), :run, []))
    IO.inspect(apply(Map.fetch!(Map.new(routes), :handler), :run, []))
    IO.inspect(apply(Keyword.fetch!(Map.to_list(routes), :handler), :run, []))

    IO.inspect(invoke_module(put_pick(:label, routes.label)))
    IO.inspect(invoke_module(put_pick(42, routes.label)))
    IO.inspect(invoke_module(selected_keyword(:label, routes.label)))
    IO.inspect(invoke_module(wrapped_value(:second, routes)))
    rhs = %{handler: MyApp.Other}
    left = Application.fetch_env!(:my_app, :routes)
    IO.inspect(invoke_module(Map.merge(left, rhs).handler))
    IO.inspect(invoke_module(drop_field(left.handler, :handler)))
    replacement = [handler: MyApp.Other]
    overlaid = for pair <- replacement, into: left, do: pair
    IO.inspect(invoke_module(Map.fetch!(overlaid, :handler)))
    IO.inspect(invoke_module(Map.fetch!(Enum.into(replacement, left), :handler)))
    copy = for {key, value} <- Map.to_list(routes), into: %{}, do: {key, value}
    IO.inspect(invoke_module(Map.fetch!(copy, :handler)))
    renamed = for {:handler, value} <- Map.to_list(routes), into: %{}, do: {:picked, value}
    IO.inspect(invoke_module(Map.fetch!(renamed, :picked)))
    key = :handler
    replacements = [{key, left.handler}, {key, MyApp.Other}]
    IO.inspect(invoke_module(Map.fetch!(Enum.into(replacements, left), :handler)))
    direct = for pair <- replacements, into: left, do: pair
    IO.inspect(invoke_module(Map.fetch!(direct, :handler)))
    IO.inspect(invoke_module(Map.fetch!(:maps.from_list(replacements), :handler)))
    IO.inspect(invoke_module(Keyword.fetch!([handler: MyApp.Other, handler: left.handler], key)))
    # The selected field overwrites the seed only on a match.
    updates = [src: left.handler, src: MyApp.Other]
    table = for {:src, v} <- updates, into: left, do: {:handler, v}
    IO.inspect(invoke_module(Map.fetch!(table, :handler)))
    all = for {_, v} <- updates, into: left, do: {:handler, v}
    IO.inspect(invoke_module(Map.fetch!(all, :handler)))
    settings = Application.fetch_env!(:my_app, :settings)
    last = for {_, v} <- settings, into: %{}, do: {:picked, v}
    IO.inspect(invoke_module(Map.fetch!(last, :picked)))
    filtered = for {k, v} <- settings, :label === k, into: left, do: {:handler, v}
    IO.inspect(invoke_module(Map.fetch!(filtered, :handler)))
    right = %{key => MyApp.Other}
    IO.inspect(invoke_module(Map.fetch!(Map.merge(left, right), :handler)))
    untouched = for {k, _} = pair <- [handler: left.handler], k == :label, into: routes, do: pair
    IO.inspect(invoke_module(Map.fetch!(untouched, :handler)))
    first = Application.fetch_env!(:my_app, :first)
    last = Application.fetch_env!(:my_app, :last)
    IO.inspect(invoke_module(Map.fetch!(Enum.into(first, %{}), :handler)))
    IO.inspect(invoke_module(Keyword.fetch!(last, :handler)))
    keyword = Application.fetch_env!(:my_app, :equal_keyword)
    map = Enum.into(Application.fetch_env!(:my_app, :equal_map), %{})
    IO.inspect(invoke_module(Keyword.fetch!(keyword, :handler)))
    IO.inspect(invoke_module(Map.fetch!(map, :handler)))
    IO.inspect(invoke_module(Map.fetch!(Enum.into(replacement, left, &Function.identity/1), :handler)))
    renamed = Enum.into([src: MyApp.Other], left, fn {_, v} -> {:handler, v} end)
    IO.inspect(invoke_module(Map.fetch!(renamed, :handler)))
    constant = Enum.into([src: left.handler], left, fn _ -> {:handler, MyApp.Other} end)
    IO.inspect(invoke_module(Map.fetch!(constant, :handler)))
    table = Enum.into([src: left.handler], routes, fn {_, v} -> {:unused, v} end)
    IO.inspect(invoke_module(Map.fetch!(table, :handler)))
    IO.inspect(invoke_module(Keyword.fetch!(Application.fetch_env!(:my_app, :repeat), :handler)))
    boot_list = Application.fetch_env!(:my_app, :boot_last)
    IO.inspect(invoke_module(Keyword.fetch!(boot_list, :handler)))
    boot_map = Enum.into(Application.fetch_env!(:my_app, :boot_first), %{})
    IO.inspect(invoke_module(Map.fetch!(boot_map, :handler)))
    added = Application.fetch_env!(:my_app, :runtime_last)
    IO.inspect(invoke_module(Keyword.fetch!(added, :handler)))
    gathered = Enum.into(Application.fetch_env!(:my_app, :runtime_first), %{})
    IO.inspect(invoke_module(Map.fetch!(gathered, :handler)))
    IO.inspect(apply(Keyword.fetch!(Application.fetch_env!(:my_app, :maybe_last), :handler), :run, []))
    updates = Application.fetch_env!(:my_app, :maybe_first)
    IO.inspect(invoke_module(Map.fetch!(Enum.into(updates, %{}), :handler)))
  end

  def unknown_choice do
    apply(Keyword.fetch!(Application.fetch_env!(:my_app, :unknown_choice), :handler), :run, [])
  end

  def mixed do
    apply(Keyword.fetch!(Application.fetch_env!(:my_app, :mixed), :handler), :run, [])
  end

  def maybe_keyword do
    list = Application.fetch_env!(:my_app, :maybe_first)
    invoke_module(Keyword.fetch!(list, :handler))
  end

  def maybe_collect do
    list = Application.fetch_env!(:my_app, :maybe_last)
    invoke_module(Map.fetch!(Enum.into(list, %{}), :handler))
  end

  def maybe_default do
    list = Application.fetch_env!(:my_app, :maybe_base)
    invoke_module(Keyword.fetch!(list, :handler))
  end

  def runtime_keyword do
    list = Application.fetch_env!(:my_app, :runtime_first)
    invoke_module(Keyword.fetch!(list, :handler))
  end

  def runtime_collect do
    list = Application.fetch_env!(:my_app, :runtime_last)
    invoke_module(Map.fetch!(Enum.into(list, %{}), :handler))
  end

  def boot_keyword do
    list = Application.fetch_env!(:my_app, :boot_first)
    invoke_module(Keyword.fetch!(list, :handler))
  end

  def boot_collect do
    list = Application.fetch_env!(:my_app, :boot_last)
    invoke_module(Map.fetch!(Enum.into(list, %{}), :handler))
  end

  def key_callback do
    Enum.into([{missing(), 1}], %{}, fn {mod, v} ->
      apply(mod, :run, [])
      {mod, v}
    end)
  end

  def captured do
    routes = Application.fetch_env!(:my_app, :routes)
    mod = routes.handler
    label = System.get_env("LABEL")
    callback = fn {k, v} ->
      IO.inspect(label)
      apply(mod, :run, [])
      {k, v}
    end
    Enum.into([{:ok, 1}], %{}, callback)
  end

  def identity do
    source = Application.fetch_env!(:my_app, :settings)
    invoke_module(Map.fetch!(Enum.into(source, %{}, &Function.identity/1), :handler))
  end

  def forward_pair do
    source = Application.fetch_env!(:my_app, :settings)
    table = Enum.into(source, %{}, fn {k, v} -> {k, v} end)
    invoke_module(Map.fetch!(table, :handler))
  end

  def transform do
    table = Enum.into([src: missing()], %{}, fn {_, v} -> {:handler, v} end)
    invoke_module(Map.fetch!(table, :handler))
  end

  def inside do
    # The first callback runs even though its result will be overwritten.
    Enum.into([src: missing(), src: MyApp.Other], %{}, fn {_, v} ->
      apply(v, :run, [])
      {:handler, MyApp.Other}
    end)
  end

  def first_entry do
    opts = Application.fetch_env!(:my_app, :first)
    invoke_module(Keyword.fetch!(opts, :handler))
  end

  def last_entry do
    opts = Application.fetch_env!(:my_app, :last)
    invoke_module(Map.fetch!(Enum.into(opts, %{}), :handler))
  end

  def skip_replacement do
    routes = Application.fetch_env!(:my_app, :routes)
    table = for {k, _} = pair <- [handler: MyApp.Other], k == :label, into: routes, do: pair
    invoke_module(Map.fetch!(table, :handler))
  end

  def last_match do
    list = [src: MyApp.Other, src: missing()]
    table = for {:src, v} <- list, into: %{}, do: {:handler, v}
    invoke_module(Map.fetch!(table, :handler))
  end

  def no_match do
    routes = Application.fetch_env!(:my_app, :routes)
    table = for {:src, v} <- [other: MyApp.Other], into: routes, do: {:handler, v}
    invoke_module(Map.fetch!(table, :handler))
  end

  def last_setting do
    settings = Application.fetch_env!(:my_app, :reversed)
    table = for {_, v} <- settings, into: %{}, do: {:handler, v}
    invoke_module(Map.fetch!(table, :handler))
  end

  def select_handler do
    settings = Application.fetch_env!(:my_app, :settings)
    table = for {k, v} <- settings, k == :handler, into: %{}, do: {:picked, v}
    invoke_module(Map.fetch!(table, :picked))
  end

  def last_enum do
    list = [handler: MyApp.Other, handler: missing()]
    invoke_module(Map.fetch!(Enum.into(list, %{}), :handler))
  end

  def last_for do
    list = [handler: MyApp.Other, handler: missing()]
    table = for pair <- list, into: %{}, do: pair
    invoke_module(Map.fetch!(table, :handler))
  end

  def last_list do
    list = [handler: MyApp.Other, handler: missing()]
    invoke_module(Map.fetch!(:maps.from_list(list), :handler))
  end

  def first_keyword do
    list = [handler: missing(), handler: MyApp.Other]
    invoke_module(Keyword.fetch!(list, :handler))
  end

  def into_setting do
    table = Enum.into(Application.fetch_env!(:my_app, :settings), %{})
    invoke_module(Map.fetch!(table, :handler))
  end

  def seed do
    routes = Application.fetch_env!(:my_app, :routes)
    table = for pair <- [label: MyApp.Other], into: routes, do: pair
    invoke_module(Map.fetch!(table, :handler))
  end

  def pairs do
    settings = Application.fetch_env!(:my_app, :settings)
    table = for {key, value} <- settings, into: %{label: MyApp.Other}, do: {key, value}
    invoke_module(Map.fetch!(table, :handler))
  end

  def rename do
    settings = Application.fetch_env!(:my_app, :settings)
    table = for {:handler, value} <- settings, into: %{}, do: {:picked, value}
    invoke_module(Map.fetch!(table, :picked))
  end

  defp invoke_module(mod), do: apply(mod, :run, [])

  defp put_pick(key, value) do
    table = Application.fetch_env!(:my_app, :live)
    Map.get(Map.put(table, key, value), :handler)
  end

  defp selected_keyword(key, value) do
    Keyword.fetch!(Keyword.put([handler: MyApp.Other], key, value), :handler)
  end

  defp wrapped_value(key, other) do
    opts = %{first: Application.fetch_env(:my_app, :routes), second: {:ok, other}}
    {:ok, %{handler: mod}} = Map.get(opts, key)
    mod
  end

  defp drop_field(module, key) do
    Map.get(Map.delete(%{handler: module, label: MyApp.Other}, key), :handler, MyApp.Other)
  end

  defp missing do
    opts = Application.fetch_env!(:my_app, :routes)
    opts.handler
  end

  def put_pick, do: invoke_module(put_pick(:handler, missing()))
  def kw_pick, do: invoke_module(selected_keyword(:handler, missing()))
  def drop_pick, do: invoke_module(drop_field(missing(), :label))
  def wrapped, do: invoke_module(wrapped_value(:first, %{handler: MyApp.Other}))

  def kept do
    opts = Application.fetch_env!(:my_app, :routes)
    %{handler: mod} = Map.merge(%{opts | label: MyApp.Other}, %{extra: 2})
    invoke_module(mod)
  end

  defp after_pop(map, key) do
    {_, rest} = Map.pop!(map, key)
    Map.get(rest, :label, MyApp.Other)
  end

  def fetch do
    {:ok, mod} = Map.fetch(Application.fetch_env!(:my_app, :routes), :handler)
    apply(mod, :run, [])
  end

  def root do
    Application.put_env(:my_app, :root, MyApp.Handler)
    apply(Application.fetch_env!(:my_app, :root), :run, [])
  end

  def keyword do
    Application.put_env(:my_app, :options, [handler: MyApp.Handler, label: MyApp.Other])
    opts = Application.fetch_env!(:my_app, :options)
    apply(Keyword.fetch!(opts, :handler), :run, [])
  end

  def numeric do
    old = Application.fetch_env!(:my_app, :live)
    # A numeric key cannot overwrite the atom :handler.
    Application.put_env(:my_app, :live, Map.put(old, 42, MyApp.Handler))
    Application.put_env(:my_app, :live, Map.put(old, 0.5, MyApp.Handler))
    invoke()
  end

  def arbitrary do
    key = String.to_atom(System.get_env("KEY", "handler"))
    old = Application.fetch_env!(:my_app, :live)
    Application.put_env(:my_app, :live, Map.put(old, key, MyApp.Handler))
    invoke()
  end

  def pop do
    {handler, _} = take(Application.fetch_env!(:my_app, :routes), :handler)
    apply(handler, :run, [])
  end
  defp take(map, key), do: Map.pop!(map, key)

  def entries do
    items = Map.to_list(Application.fetch_env!(:my_app, :routes))
    apply(Keyword.fetch!(items, :handler), :run, [])
  end

  def converted do
    routes = Map.new(Application.fetch_env!(:my_app, :settings))
    apply(Map.fetch!(routes, :handler), :run, [])
  end

  def write do
    old = Application.fetch_env!(:my_app, :live)
    :ok = Application.put_env(:my_app, :live, %{old | handler: MyApp.Handler})
    invoke()
  end

  def batch do
    :ok = Application.put_all_env(my_app: [live: %{handler: MyApp.Handler, label: MyApp.Other}])
    invoke()
  end

  def computed do
    key = if System.get_env("K") == "handler", do: :handler, else: :label
    old = Application.fetch_env!(:my_app, :live)
    updated = Map.put(old, key, MyApp.Handler)
    :ok = Application.put_env(:my_app, :live, updated)
    invoke()
  end

  def nested do
    :ok = Application.put_env(:my_app, :opts, %{router: %{handler: MyApp.Handler, label: :ok}})
    container = Application.fetch_env!(:my_app, :opts)
    apply(container.router.handler, :run, [])
  end

  def dynamic do
    old = Application.fetch_env!(:my_app, :live)
    mod = String.to_atom(System.get_env("MODULE", "Elixir.MyApp.Other"))
    :ok = Application.put_env(:my_app, :live, %{old | handler: mod})
    invoke()
  end

  defp invoke do
    routes = Application.fetch_env!(:my_app, :live)
    apply(Map.fetch!(routes, :handler), :run, [])
  end
end
EX
for target in native actor; do
  for entry in pop entries converted write batch computed nested arbitrary fetch root keyword put_pick kw_pick drop_pick wrapped kept into_setting seed pairs rename last_enum last_for last_list first_keyword last_match no_match last_setting select_handler first_entry last_entry skip_replacement identity forward_pair transform inside key_callback captured boot_keyword boot_collect runtime_keyword runtime_collect maybe_keyword maybe_collect maybe_default mixed; do
    field=:handler
    case $entry in
      pop|entries|fetch|put_pick|kw_pick|drop_pick|wrapped|kept|seed|last_enum|last_for|last_list|first_keyword|last_match|no_match|skip_replacement|transform|inside|key_callback|captured) setting=routes ;;
      root) setting=root ;;
      keyword) setting=options ;;
      converted|into_setting|pairs|rename|select_handler|identity|forward_pair) setting=settings ;;
      last_setting) setting=reversed ;;
      first_entry) setting=first ;;
      last_entry) setting=last ;;
      boot_keyword) setting=boot_first ;;
      boot_collect) setting=boot_last ;;
      maybe_keyword) setting=maybe_first ;;
      maybe_collect) setting=maybe_last ;;
      maybe_default) setting=maybe_base ;;
      mixed) setting=mixed ;;
      runtime_keyword) setting=runtime_first ;;
      runtime_collect) setting=runtime_last ;;
      write|batch|computed|arbitrary) setting=live ;;
      nested) setting=opts; field=":router, :handler" ;;
    esac
    if exn check converted "--$target" --entry "MyApp.$entry/0" --diagnostics json >stdout 2>stderr; then
      echo "accepted missing configured handler through $entry ($target)" >&2
      exit 1
    fi
    tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
    path=", key path [$field]"
    if [[ $setting = root ]]; then path=; fi
    sed "s/config :my_app, :handler)/config :my_app, :$setting$path)/" expected-config-error |
      diff -u - actual
  done
  if exn check converted "--$target" --entry MyApp.unknown_choice/0 --diagnostics json >stdout 2>stderr; then
    echo "accepted an unbounded mixed keyword handler ($target)" >&2
    exit 1
  fi
  tail -n1 stderr | jq -e '.code == "EXN-CONFIG-MODULE" and
    (.message | startswith("config/runtime.exs computes a module for\n(config :my_app, :unknown_choice, key path [:handler]) whose possible names are unknown at build time"))'
  if exn check converted "--$target" --entry MyApp.dynamic/0 --diagnostics json >stdout 2>stderr; then
    echo "accepted an unbounded application write ($target)" >&2
    exit 1
  fi
  tail -n1 stderr | jq -e '.code == "EXN-CONFIG-MODULE" and
    (.message | startswith("An application write computes a module for\n(config :my_app, :live, key path [:handler]) whose possible names are unknown at build time"))'
  exn check converted "--$target" --entry MyApp.numeric/0
  exn explain-reachability converted "--$target" --entry MyApp.main/0 |
    jq -e '
      def flags($key):
        [.source_aliases[] | select(.config_path == ["my_app", $key, "handler"])]
        | sort_by(.column) | map(.config_receiver);
      ([.source_aliases[] | select(.config_receiver and
        (.config_path[1] == "runtime_first" or .config_path[1] == "runtime_last")) |
        (.file | endswith("runtime.exs"))] == [true, true]) and
      (flags("equal_keyword") == [true, false]) and
      (flags("equal_map") == [false, true]) and
      (flags("first") == [false, true]) and (flags("last") == [true, false]) and
      ([.source_aliases[] | select(.config_receiver) | .config_path] | sort == [
        ["my_app", "boot_first", "handler"], ["my_app", "boot_last", "handler"],
        ["my_app", "equal_keyword", "handler"], ["my_app", "equal_map", "handler"],
        ["my_app", "first", "handler"], ["my_app", "last", "handler"],
        ["my_app", "live", "handler"],
        ["my_app", "maybe_first", "handler"], ["my_app", "maybe_first", "handler"],
        ["my_app", "maybe_last", "handler"], ["my_app", "maybe_last", "handler"],
        ["my_app", "repeat", "handler"],
        ["my_app", "runtime_first", "handler"], ["my_app", "runtime_last", "handler"],
        ["my_app", "settings", "label"]
      ])'
  dir=converted-$target
  exn emit-rust converted "--$target" --entry MyApp.main/0 --out-dir "$dir"
  build_independent_program "$dir"
  env -i PATH=/unavailable "$dir/target/debug/exnative-application" >actual
  {
    printf '%s\n' ':missing' '%{handler: MyApp.Other}' 'caught KeyError' '%{handler: MyApp.Other}' true
    printf '"other"\n%.0s' {1..40}
    printf '"other"\n"other"\n'
  } | diff -u - actual
  env -i PATH=/unavailable EXN_OVERRIDE=yes "$dir/target/debug/exnative-application" >override
  { head -n 45 actual; printf '"override"\n"override"\n'; } | diff -u - override
done
