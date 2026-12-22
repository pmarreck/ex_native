#!/usr/bin/env bash
set -euo pipefail

# Use the project and defaults from independent-selectors. Branches run
# at startup, including any effects in the subject, exactly once.
run_branches() {
  local name=$1
  exn emit-rust optional --native --out-dir "$name"
  build_independent_program "$name"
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

# A build-selected startup branch exports writes, never its own lexical
# bindings. A receiver and a label can use the same local or alias name.
mkdir -p scoped/{config,lib}
cp optional/mix.exs scoped/
cp optional/lib/main.ex scoped/lib/
cat >scoped/config/config.exs <<'EX'
import Config
alias MyApp.{Other, Handler}
active = Handler
config :my_app, :handler, active
config :my_app, :label, Other
EX
scoped_handler() {
  MIX_ENV=test exn explain-reachability scoped --native |
    jq -e --arg file "$1" --argjson line "$2" '
      .source_aliases | map(select(.config_receiver)) |
      length == 1 and (.[0].file | endswith($file)) and .[0].line == $line and
      .[0].atom == "Elixir.MyApp.Handler" and .[0].config_path == ["my_app","handler"]'
}
scoped_handler /config/config.exs 3
cat >scoped/config/runtime.exs <<'EX'
import Config
handler = MyApp.Handler
if config_env() == :test do
  handler = MyApp.Other
  config :my_app, :label, handler
else
  config :my_app, :label, :ordinary
end
config :my_app, :handler, handler
EX
scoped_handler /config/runtime.exs 2
cat >scoped/config/runtime.exs <<'EX'
import Config
alias MyApp.Handler, as: Active
if config_env() == :test do
  alias MyApp.Other, as: Active
  config :my_app, :label, Active
else
  config :my_app, :label, MyApp.Missing
end
config :my_app, :handler, Active
EX
scoped_handler /config/runtime.exs 9
for target in native actor; do
  name="scoped-$target"
  MIX_ENV=test exn emit-rust scoped "--$target" --out-dir "$name"
  build_independent_program "$name"
  env -i PATH=/unavailable "$name/target/debug/exnative-application" >actual
  printf 'handler\nMyApp.Other\n' | diff -u - actual
done

# Bind a module in a nested build pattern and a startup tuple. Keep
# the source of the outer alias after the clause and in the fallback.
mkdir -p projected-case/{config,lib}
cp configured-handler/mix.exs projected-case/mix.exs
cat >projected-case/lib/main.ex <<'EX'
defmodule MyApp.Other do
  def run, do: "outer"
end
defmodule MyApp.Handler do
  def run, do: "inner"
end
defmodule MyApp do
  def main do
    IO.puts(apply(Application.fetch_env!(:my_app, :build), :run, []))
    IO.puts(apply(Application.fetch_env!(:my_app, :startup), :run, []))
    IO.puts(apply(Application.fetch_env!(:my_app, :after_case), :run, []))
  end
end
EX
cat >projected-case/config/config.exs <<'EX'
import Config
handler = MyApp.Other
case {:ok, %{key: MyApp.Handler}, 42} do
  {:ok, %{key: handler}, _} = _tuple when is_atom(handler) ->
    config :my_app, :build, handler
  _ -> config :my_app, :build, MyApp.Other
end
config :my_app, :after_case, handler
EX
cat >projected-case/config/runtime.exs <<'EX'
import Config
handler = MyApp.Other
case {MyApp.Handler, System.get_env("EXN_SELECT"), :ok} do
  {handler, "run", _} -> config :my_app, :startup, handler
  _ -> config :my_app, :startup, handler
end
EX
for target in native actor; do
  app=projected-case-$target
  exn emit-rust projected-case "--$target" --out-dir "$app"
  exn explain-reachability projected-case "--$target" >"$app.json"
  jq -e '
    [.source_aliases[] | select(.config_receiver) |
      [.config_path[1], .line, .atom]] | sort == [
      ["after_case",2,"Elixir.MyApp.Other"],
      ["build",3,"Elixir.MyApp.Handler"],
      ["startup",2,"Elixir.MyApp.Other"],
      ["startup",3,"Elixir.MyApp.Handler"]]' "$app.json"
  build_independent_program "$app"
  env -i PATH=/unavailable EXN_SELECT=run "$app/target/debug/exnative-application" >"$app.run"
  env -i PATH=/unavailable "$app/target/debug/exnative-application" >"$app.other"
  printf 'inner\ninner\nouter\n' | diff -u - "$app.run"
  printf 'inner\nouter\nouter\n' | diff -u - "$app.other"
done

# The build-time pair and either optional write can win. Keyword
# fetch selects the first duplicate. Map.new selects the last one.
mkdir -p writers/{lib,config}
cat >writers/mix.exs <<'EX'
defmodule MyApp.MixProject do
  use Mix.Project
  def project, do: [app: :my_app, version: "0.1.0"]
end
EX
cat >writers/config/config.exs <<'EX'
import Config
config :my_app, :router, handler: MyApp.Base, handler: MyApp.Last
EX
cat >writers/config/runtime.exs <<'EX'
import Config
if System.get_env("USE_ONE") == "yes" do
  config :my_app, :router, handler: MyApp.One, handler: MyApp.LastOne
else
  :ok
end
if System.get_env("USE_TWO") == "yes" do
  config :my_app, :router, handler: MyApp.Two, handler: MyApp.LastTwo
else
  :ok
end
EX
cat >writers/lib/main.ex <<'EX'
defmodule MyApp.Base do
  def run, do: "Base"
end
defmodule MyApp.Last do
  def run, do: "Last"
end
defmodule MyApp.One do
  def run, do: "One"
end
defmodule MyApp.LastOne do
  def run, do: "LastOne"
end
defmodule MyApp.Two do
  def run, do: "Two"
end
defmodule MyApp.LastTwo do
  def run, do: "LastTwo"
end
defmodule MyApp do
  def main do
    IO.puts(first())
    IO.puts(last())
  end
  def first do
    settings = Application.fetch_env!(:my_app, :router)
    apply(Keyword.fetch!(settings, :handler), :run, [])
  end
  def last do
    settings = Application.fetch_env!(:my_app, :router)
    apply(Map.fetch!(Map.new(settings), :handler), :run, [])
  end
end
EX
for target in native actor; do
  app=writers-$target
  exn emit-rust writers --"$target" --out-dir "$app"
  jq -e '.original == {} and .original_macro_expansions == {} and
    .unmeasured_macro_functions == []' "$app/reachability.json"
  exn explain-reachability writers --"$target" |
    jq -e '([.source_aliases[] | select(.config_receiver)] | length)==6'
  build_independent_program "$app"
  for one in yes no; do
    for two in yes no; do
      env -i PATH=/unavailable USE_ONE=$one USE_TWO=$two "$app/target/debug/exnative-application" >"$app.out"
      case "$one-$two" in
        *-yes) printf 'Two\nLastTwo\n' ;;
        yes-no) printf 'One\nLastOne\n' ;;
        no-no) printf 'Base\nLast\n' ;;
      esac | diff -u - "$app.out"
    done
  done
done

# A required runtime write removes the initial pair even if the
# second write is skipped. Keep its two positions distinct.
cp -r writers required
sed -i '2d;4,6d' required/config/runtime.exs
sed -i -e 's/Map.fetch!(Map.new(settings), :handler)/pick(settings)/' \
  -e '/^defmodule MyApp do$/a\  defp pick(opts), do: Map.new(opts)[:handler]\
  def captured do\
    settings = Application.fetch_env!(:my_app, :router)\
    result = Enum.into([{:k, :v}], %{}, fn {k, _} -> {k, apply(pick(settings), :run, [])} end)\
    IO.puts(Map.fetch!(result, :k))\
  end' required/lib/main.ex
for target in native actor; do
  for entry in first last captured; do
    exn explain-reachability required --"$target" --entry "MyApp.$entry/0" |
      jq -e --arg entry "$entry" '
        [.source_aliases[] | select(.config_receiver) | .atom] | sort ==
          (if $entry=="first" then ["Elixir.MyApp.One","Elixir.MyApp.Two"]
           else ["Elixir.MyApp.LastOne","Elixir.MyApp.LastTwo"] end)'
  done
done

# A call can change a different field, replace just part of a
# previous call, or supply the first ever value at runtime.
cp -r required varying
sed -i '2d' varying/config/config.exs
sed -i '4s/$/, label: MyApp.Base/' varying/config/runtime.exs
cp -r required unrelated
sed -i '4s/handler:/label:/g' unrelated/config/runtime.exs
for target in native actor; do
  exn explain-reachability varying --"$target" --entry MyApp.captured/0 |
    jq -e '[.source_aliases[] | select(.config_receiver) | .atom] | sort ==
      ["Elixir.MyApp.LastOne","Elixir.MyApp.LastTwo"]'
  exn explain-reachability unrelated --"$target" --entry MyApp.last/0 |
    jq -e '[.source_aliases[] | select(.config_receiver) | .atom] == ["Elixir.MyApp.LastOne"]'
done

# Project the containing field before converting its keyword list.
# A list passed as an argument and a nested runtime setting both
# retain the selected duplicate's source position.
for wrapper in map map-sibling keyword keyword-sibling nested; do
  project="writers-$wrapper"
  cp -r required "$project"
  file=$project/lib/main.ex
  case $wrapper in
    map) sed -i 's/Map.new(opts)/Map.new(opts.x)/;s/pick(settings)/pick(%{x: settings})/g' "$file" ;;
    map-sibling)
      # parser corpus: captured branches-sibling
      echo 'config :my_app, :other, handler: Missing.Sibling' >>"$project/config/config.exs"
      capture_parser_source branches-sibling "$project/config/config.exs"
      sed -i 's/Map.new(opts)/Map.new(opts.x)/;s/pick(settings)/pick(%{y: Application.fetch_env!(:my_app, :other), x: settings})/g' "$file"
      ;;
    keyword) sed -i 's/Map.new(opts)/Map.new(opts[:x])/;s/pick(settings)/pick([x: settings])/g' "$file" ;;
    keyword-sibling)
      # parser corpus: captured branches-sibling
      echo 'config :my_app, :other, handler: Missing.Sibling' >>"$project/config/config.exs"
      capture_parser_source branches-sibling "$project/config/config.exs"
      sed -i 's/Map.new(opts)/Map.new(opts[:x])/;s/pick(settings)/pick([y: Application.fetch_env!(:my_app, :other), x: settings])/g' "$file"
      ;;
    nested)
      sed -i 's/Map.new(opts)/Map.new(opts[:x])/' "$file"
      sed -i -E 's/:router, (.*)/:router, x: [\1]/' "$project/config/"{config,runtime}.exs
      ;;
  esac
  for target in native actor; do
    exn explain-reachability "$project" --"$target" --entry MyApp.last/0 |
      jq -e '[.source_aliases[] | select(.config_receiver) | .atom] | sort ==
        ["Elixir.MyApp.LastOne","Elixir.MyApp.LastTwo"]'
  done
done

cp -r writers together
# One condition covers both calls, so the first cannot win.
sed -i '4,7d' together/config/runtime.exs
# Replacing a field need not replace the whole earlier call.
cp -r together partial
sed -i '3s/$/, label: MyApp.One/' partial/config/runtime.exs
for target in native actor; do
  exn explain-reachability partial --"$target" --entry MyApp.last/0 |
    jq -e '[.source_aliases[] | select(.config_receiver) | .atom] | sort ==
      ["Elixir.MyApp.Last","Elixir.MyApp.LastTwo"]'
done
for target in native actor; do
  exn explain-reachability together --"$target" --entry MyApp.first/0 |
    jq -e '[.source_aliases[] | select(.config_receiver) | .atom] == ["Elixir.MyApp.Base","Elixir.MyApp.Two"]'
done

# Equal values do not identify a site. Check both positions directly.
sed -i -E 's/MyApp\.(Base|Last[A-Za-z]*|One|Two)/MyApp.Base/g' writers/config/{config,runtime}.exs
for target in native actor; do
  for entry in first last; do
    exn explain-reachability writers --"$target" --entry "MyApp.$entry/0" |
      jq -e --arg entry "$entry" '
        [.source_aliases[] | select(.config_receiver) | [.line,.column]] ==
          (if $entry=="first" then [[2,35],[3,37],[8,37]] else [[2,56],[3,58],[8,58]] end)'
  done
done
