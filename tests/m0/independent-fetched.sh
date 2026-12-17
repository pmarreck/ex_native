#!/usr/bin/env bash
# A successful fetch wraps the configured module in {:ok, value}.
# Check the origin in the caller and across a helper boundary.
set -euo pipefail

mkdir -p fetched/{config,lib}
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
