#!/usr/bin/env bash
set -euo pipefail

# Reuse the two handlers from independent-selectors. The same compiled
# loader must implement all four destinations without reading build env.
cat >optional/config/runtime.exs <<'EX'
import Config
app = if System.get_env("EXN_SELECT") == "one", do: :my_app, else: :elixir
key = if System.get_env("EXN_KEY") == "run", do: :handler, else: :label
config app, key, MyApp.Handler
EX
sed -i '/IO.inspect(Application.get_env(:my_app, :label/a\    IO.inspect(Application.get_env(:elixir, :handler, :absent))\n    IO.inspect(Application.get_env(:elixir, :label, :absent))' optional/lib/main.ex
exn explain-reachability optional --native | jq -e '
  .source_aliases | map(select(.config_receiver)) |
  (map(.atom) | sort) == ["Elixir.MyApp.Handler","Elixir.MyApp.Other"] and
  all(.[]; .config_path == ["my_app","handler"])'
exn emit-rust optional --native --out-dir destinations
cargo build --manifest-path destinations/Cargo.toml --offline --frozen
for app in one two; do
  for key in run label; do
    env -i EXN_SELECT="$app" EXN_KEY="$key" destinations/target/debug/exnative-application
  done
done >actual
printf 'handler\nMyApp.Missing\n:absent\n:absent\nother\nMyApp.Handler\n:absent\n:absent\nother\nMyApp.Missing\nMyApp.Handler\n:absent\nother\nMyApp.Missing\n:absent\nMyApp.Handler\n' | diff -u - actual

# One possible application uses the value as a receiver. Setting the
# build environment to the other application cannot silence this error.
sed -i 's/MyApp.Handler/MyApp.Missing/' optional/config/runtime.exs
if EXN_SELECT=two exn check optional --native --diagnostics json >stdout 2>stderr; then
  echo 'accepted a missing receiver at a possible runtime destination' >&2
  exit 1
fi
tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
sed 's/MyApp.Handler/MyApp.Missing/g' expected-config-error | diff -u - actual

# Two uses of one local can never write (:my_app, :handler). The atom
# naming a missing module remains data. A keyword write stages both
# values once, even with multiple application choices.
cat >optional/config/runtime.exs <<'EX'
import Config
same = if System.get_env("EXN_SELECT") == "one", do: :my_app, else: :handler
config same, same, MyApp.Missing
app = if System.get_env("EXN_SELECT") == "one", do: :my_app, else: :elixir
config app, label: IO.inspect(:once), handler: MyApp.Handler
EX
exn emit-rust optional --native --out-dir keyword-destinations
cargo build --manifest-path keyword-destinations/Cargo.toml --offline --frozen
for app in one two; do
  env -i EXN_SELECT="$app" keyword-destinations/target/debug/exnative-application
done >actual
printf ':once\nhandler\n:once\n:absent\n:absent\n:once\nother\nMyApp.Missing\nMyApp.Handler\n:once\n' | diff -u - actual
