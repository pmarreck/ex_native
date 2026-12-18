#!/usr/bin/env bash
set -euo pipefail

# Use the project and defaults from independent-selectors. Branches run
# at startup, including any effects in the subject, exactly once.
run_branches() {
  local name=$1
  exn emit-rust optional --native --out-dir "$name"
  cargo build --manifest-path "$name/Cargo.toml" --offline --frozen
  for mode in run other none; do
    env -i EXN_SELECT="$mode" "$name/target/debug/exnative-application"
  done >actual
  diff -u expected actual
}

# The first case chooses the application. The second uses a missing
# module as data. Only the last two aliases are possible receivers.
cat >optional/config/runtime.exs <<'EX'
import Config
which = System.get_env("EXN_SELECT")
app = case which do
  "other" -> :elixir
  _ -> :my_app
end
handler = case which do
  "other" -> MyApp.Missing
  "run" -> MyApp.Handler
  _ -> MyApp.Other
end
config app, :label, handler
config(:my_app, :handler, case which do
  "run" -> MyApp.Handler
  _ -> MyApp.Other
end)
EX
exn explain-reachability optional --native | jq -e '
  .source_aliases | map(select(.config_receiver)) |
  (map(.atom) | sort) == ["Elixir.MyApp.Handler","Elixir.MyApp.Other"] and
  all(.[]; (.file | endswith("/runtime.exs")) and .line >= 14 and .config_path == ["my_app","handler"])'
cat >expected <<'OUT'
handler
MyApp.Handler
other
MyApp.Missing
other
MyApp.Other
OUT
run_branches branches-value

cat >optional/config/runtime.exs <<'EX'
import Config
handler = MyApp.Handler
case IO.inspect(System.get_env("EXN_SELECT")) do
  "run" ->
    config :my_app, :handler, handler
    config :my_app, label: :found
  "other" ->
    handler = MyApp.Missing
    config :my_app, label: handler
  _ ->
    :ok
end
EX
cat >expected <<'OUT'
"run"
handler
:found
"other"
other
MyApp.Missing
"none"
other
MyApp.Missing
OUT
run_branches branches-statement

sed -i 's/:handler, handler/:handler, MyApp.Missing/' optional/config/runtime.exs
if EXN_SELECT=none exn check optional --native --diagnostics json >stdout 2>stderr; then
  echo 'ignored a missing receiver in one case arm' >&2
  exit 1
fi
tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
sed 's/MyApp.Handler/MyApp.Missing/g' expected-config-error | diff -u - actual

cat >optional/config/runtime.exs <<'EX'
import Config
which = System.get_env("EXN_SELECT")
handler = cond do
  which == "run" -> MyApp.Handler
  true -> MyApp.Other
end
cond do
  which == "other" ->
    config :my_app, label: :other
  true ->
    config :my_app, :handler, handler
end
EX
cat >expected <<'OUT'
handler
MyApp.Missing
other
:other
other
MyApp.Missing
OUT
run_branches branches-conditional

# A pattern binding shadows the outer name, even with a guard.
cat >optional/config/runtime.exs <<'EX'
import Config
handler = MyApp.Handler
value = case String.to_atom(System.get_env("EXN_SELECT", "other")) do
  handler when is_atom(handler) -> handler
  _ -> handler
end
config :my_app, :handler, value
EX
if exn check optional --native --diagnostics json >stdout 2>stderr; then
  echo 'validated a case binding using a shadowed outer module' >&2
  exit 1
fi
tail -n1 stderr | jq -e '.code=="EXN-CONFIG-MODULE" and (.message | contains("whose possible names are unknown at build time"))'

# Reading an outer binding after a case still sees the outer value.
# Only the unshadowed arm selects that occurrence as a receiver.
cat >optional/config/runtime.exs <<'EX'
import Config
handler = MyApp.Other
receiver = case System.get_env("EXN_SELECT") do
  "run" ->
    IO.inspect(:selected)
    handler = MyApp.Handler
    handler
  "other" ->
    handler
  _ ->
    _handler = MyApp.Missing
    config_value = MyApp.Other
    config_value
end
config :my_app, :handler, receiver
config :my_app, :label, handler
EX
exn explain-reachability optional --native | jq -e '
  .source_aliases | map(select(.config_receiver)) |
  (map(.atom) | sort) == ["Elixir.MyApp.Handler","Elixir.MyApp.Other","Elixir.MyApp.Other"] and
  all(.[]; (.file | endswith("/runtime.exs")) and .config_path == ["my_app","handler"])'
cat >expected <<'OUT'
:selected
handler
MyApp.Other
other
MyApp.Other
other
MyApp.Other
OUT
run_branches branches-block
