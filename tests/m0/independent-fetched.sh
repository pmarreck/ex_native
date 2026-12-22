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
