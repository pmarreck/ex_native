# A callback must use the map saved at the read, even if a numeric
# update at a computed key precedes the invocation.
mkdir -p read-order/{lib,config}
cat >read-order/mix.exs <<'EX'
defmodule MyApp.MixProject do
  use Mix.Project
  def project, do: [app: :my_app, version: "0.1.0"]
end
EX
cat >read-order/config/config.exs <<'EX'
import Config
config :my_app, :map, %{callback: MyApp.First, next: MyApp.Second, retries: 3, label: MyApp.First}
EX
cat >read-order/lib/main.ex <<'EX'
defmodule MyApp.First do
  use GenServer
  @impl true
  def init(label), do: {:ok, {:first, label}}
end
defmodule MyApp.Second do
  use GenServer
  @impl true
  def init(label), do: {:ok, {:second, label}}
end
defmodule MyApp do
  def early do
    opts = Application.fetch_env!(:my_app, :map)
    cb = fn -> Map.fetch!(opts, :callback) end
    {:ok, pid} = GenServer.start(cb.(), :early)
    Application.put_env(:my_app, :map, Map.put(opts, String.to_atom(System.get_env("KEY", "callback")), 7))
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def before do
    opts = Application.fetch_env!(:my_app, :map)
    cb = fn -> Map.fetch!(opts, :callback) end
    Application.put_env(:my_app, :map, Map.put(opts, String.to_atom(System.get_env("KEY", "callback")), 7))
    {:ok, pid} = GenServer.start(cb.(), :before)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def late do
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, String.to_atom(System.get_env("KEY", "callback")), 7))
    opts = Application.fetch_env!(:my_app, :map)
    cb = fn -> Map.fetch!(opts, :callback) end
    {:ok, pid} = GenServer.start(cb.(), :late)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def literal do
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, :callback, 7))
    opts = Application.fetch_env!(:my_app, :map)
    cb = fn -> Map.fetch!(opts, :callback) end
    {:ok, pid} = GenServer.start(cb.(), :literal)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
end
EX
for entry in early before; do
  pkg=read-order-$entry
  exn emit-rust read-order --actor --entry "MyApp.$entry/0" --out-dir "$pkg"
  jq -e '
    [.[] | select(.config_receiver or .receiver_argument) |
      [(.file|split("/")[-1]),.line,.column,.atom]] ==
      [["config.exs",2,35,"Elixir.MyApp.First"]]
  ' "$pkg/source-aliases.json"
  build_independent_program "$pkg"
  printf '{:first, :%s}\n' "$entry" >expected
  for key in callback retries; do
    for workers in 1 2 4; do
      env -i PATH=/unavailable KEY="$key" EXN_WORKER_THREADS="$workers" \
        "$pkg/target/debug/exnative-application" >actual 2>stderr
      test ! -s stderr
      diff -u expected actual
    done
  done
done
for entry in late literal; do
  if exn check read-order --actor --entry "MyApp.$entry/0" --diagnostics json >stdout 2>stderr; then
    echo "accepted a possible numeric module for MyApp.$entry" >&2
    exit 1
  fi
  case "$entry" in
    late) line=33 ;;
    literal) line=42 ;;
  esac
  tail -n1 stderr | jq -e --argjson line "$line" --arg name "MyApp.$entry/0" '
    .code == "EXN-GENSERVER" and .severity == "error" and
    .message == "GenServer needs a literal callback module" and
    .span.line == $line and .span.column == 36 and .path == [$name]'
done

# Copying a map must preserve the callback from the original read.
# An update to either setting can conceal a missing or unrelated name.
mkdir -p copy-valid/{lib,config}
cat >copy-valid/mix.exs <<'EX'
defmodule MyApp.MixProject do
  use Mix.Project
  def project, do: [app: :my_app, version: "0.1.0"]
end
EX
cat >copy-valid/config/config.exs <<'EX'
import Config
config :my_app, :map, %{callback: MyApp.First, next: MyApp.Second, retries: 3, label: MyApp.First}
config :my_app, :other, %{callback: MyApp.First, retries: 3}
EX
cat >copy-valid/lib/main.ex <<'EX'
defmodule MyApp.First do
  use GenServer
  @impl true
  def init(label), do: {:ok, {:first, label}}
end
defmodule MyApp.Second do
  use GenServer
  @impl true
  def init(label), do: {:ok, {:second, label}}
end
defmodule MyApp do
  def start(mod, label) do
    {:ok, pid} = GenServer.start(mod, label)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def copied do
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, :callback, MyApp.Second))
    Application.put_env(:my_app, :other, Application.fetch_env!(:my_app, :map))
    pair = Map.fetch(Application.fetch_env!(:my_app, :other), :callback)
    cb = fn ->
      case pair do
        {:ok, mod} when is_atom(mod) -> mod
        _ -> MyApp.Second
      end
    end
    {:ok, pid} = GenServer.start(cb.(), :copied)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
end
EX
for variant in stale old plain sibling live missing; do
  cp -r copy-valid "copy-$variant"
done
sed -i '/:other,/s/callback: MyApp.First/callback: Missing.Overwritten/;
  /:map,/s/callback: MyApp.First/callback: Missing.Source/' copy-stale/config/config.exs
sed -i 's/:other, Application.fetch_env!(:my_app, :map)/:other, opts/;
  s/Map.put(opts, :callback, MyApp.Second)/Map.put(opts, :callback, Missing.Later)/' copy-old/lib/main.ex
sed -i '/Map.put(opts, :callback, MyApp.Second)/d;/opts = Application/d' copy-plain/lib/main.ex
sed -i 's/Map.put(opts, :callback, MyApp.Second)/Map.put(opts, :next, Missing.Sibling)/' copy-sibling/lib/main.ex
sed -i 's/Map.put(opts, :callback, MyApp.Second)/Map.put(opts, :callback, Missing.Live)/' copy-{live,missing}/lib/main.ex
sed -i 's/callback: MyApp.First/callback: Missing.Target/g' copy-missing/config/config.exs

for project in copy-valid copy-stale copy-old copy-plain copy-sibling; do
  pkg="$project-out"
  exn emit-rust "$project" --actor --entry MyApp.copied/0 --out-dir "$pkg"
  case "$project" in
    copy-valid|copy-stale)
      roles='[["main.ex",19,65,"Elixir.MyApp.Second"]]'
      label=second ;;
    *)
      roles='[["config.exs",2,35,"Elixir.MyApp.First"]]'
      label=first ;;
  esac
  jq -e --argjson roles "$roles" '
    [.[] | select(.config_receiver or .receiver_argument) |
      [(.file|split("/")[-1]),.line,.column,.atom]] == $roles
  ' "$pkg/source-aliases.json"
  build_independent_program "$pkg"
  printf '{:%s, :copied}\n' "$label" >expected
  for workers in 1 2 4; do
    env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" \
      "$pkg/target/debug/exnative-application" >actual 2>stderr
    test ! -s stderr
    diff -u expected actual
  done
done
for project in copy-live copy-missing; do
  if exn check "$project" --actor --entry MyApp.copied/0 --diagnostics json >stdout 2>stderr; then
    echo "accepted a missing callback in $project" >&2
    exit 1
  fi
  sed 's/MyApp.Handler/Missing.Live/g;s/:handler)/:map, key path [:callback])/' expected-config-error >expected
  tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
  diff -u expected actual
done

# A second write can hide a copied field. A conditional replacement
# must retain each callback that can reach dispatch on either branch.
mkdir copy-order
cp -r copy-valid copy-order/seed
cp expected-config-error copy-order/
(
cd copy-order
for variant in twice overwritten alternate optional missing oldlater changed mutated branch branch_missing overridden snapshot snapshot_bad; do
  mkdir "$variant"
  cp -r seed/{lib,config,mix.exs} "$variant/"
  sed -i '/:other,/a config :my_app, :third, %{callback: Missing.Third, retries: 3}' "$variant/config/config.exs"
done
sed -i '/:other, Application.fetch_env!/a\    Application.put_env(:my_app, :third, Application.fetch_env!(:my_app, :other))' twice/lib/main.ex
sed -i '/pair = Map.fetch/s/:other/:third/' twice/lib/main.ex
sed -i '/:other, Application.fetch_env!/a\    Application.put_env(:my_app, :other, %{callback: MyApp.First, retries: 4})' overwritten/lib/main.ex
sed -i 's/Map.put(opts, :callback, MyApp.Second)/Map.put(opts, :callback, Missing.Overwritten)/' overwritten/lib/main.ex
sed -i '/:other, Application.fetch_env!/c\    if System.get_env("KEY") == "new" do\n      Application.put_env(:my_app, :other, Application.fetch_env!(:my_app, :map))\n    else\n      Application.put_env(:my_app, :other, %{callback: MyApp.First, retries: 4})\n    end' alternate/lib/main.ex
sed -i 's/:other, %{callback: MyApp.First/:other, %{callback: Missing.Stale/' alternate/config/config.exs
sed -i '/:other, Application.fetch_env!/c\    if System.get_env("KEY") == "new" do\n      Application.put_env(:my_app, :other, Application.fetch_env!(:my_app, :map))\n    else\n      :ok\n    end' {optional,missing}/lib/main.ex
sed -i 's/:other, %{callback: MyApp.First/:other, %{callback: Missing.Live/' missing/config/config.exs
sed -i '/:other, Application.fetch_env!/a\    Application.put_env(:my_app, :map, Map.put(opts, :callback, Missing.Late))' oldlater/lib/main.ex
sed -i '/:other, Application.fetch_env!/a\    copy = Application.fetch_env!(:my_app, :other)\n    Application.put_env(:my_app, :other, Map.put(copy, :callback, MyApp.First))' changed/lib/main.ex
sed -i 's/Map.put(opts, :callback, MyApp.Second)/Map.put(opts, :callback, Missing.Overwritten)/' changed/lib/main.ex
sed -i '/:other, Application.fetch_env!/a\    copy = Application.fetch_env!(:my_app, :other)\n    Application.put_env(:my_app, :other, Map.put(copy, :retries, 1))' mutated/lib/main.ex
sed -i '/Map.put(opts, :callback, MyApp.Second)/c\    if System.get_env("KEY") == "new" do\n      Application.put_env(:my_app, :map, Map.put(opts, :callback, MyApp.Second))\n    else\n      :ok\n    end' {branch,branch_missing}/lib/main.ex
sed -i 's/:map, %{callback: MyApp.First/:map, %{callback: Missing.Live/' branch_missing/config/config.exs
sed -i 's/Map.put(opts, :callback, MyApp.Second)/Map.put(opts, :callback, Missing.Overwritten)/;/:other, Application.fetch_env!/a\    Application.put_env(:my_app, :other, opts)' overridden/lib/main.ex
sed -i 's/:other, Application.fetch_env!(:my_app, :map)/:other, opts/;/:other, opts/a\    Application.put_env(:my_app, :other, Application.fetch_env!(:my_app, :map))' {snapshot,snapshot_bad}/lib/main.ex
sed -i 's/:map, %{callback: MyApp.First/:map, %{callback: Missing.Stale/' snapshot_bad/config/config.exs
# Replacing the copy does not invalidate another use of its source.
for variant in sent sent_missing; do
  mkdir "$variant"
  cp -r seed/{lib,config,mix.exs} "$variant/"
  cat >"$variant/lib/main.ex" <<'EX'
defmodule MyApp.First do
  use GenServer
  @impl true
  def init(label), do: {:ok, {:first, label}}
end
defmodule MyApp.Second do
  use GenServer
  @impl true
  def init(label), do: {:ok, {:second, label}}
end
defmodule MyApp do
  def start(mod, label) do
    {:ok, pid} = GenServer.start(mod, label)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def copied do
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, :callback, Missing.Later))
    Application.put_env(:my_app, :other, opts)
    Application.put_env(:my_app, :other, %{callback: MyApp.Second, retries: 1})
    other = Application.fetch_env!(:my_app, :other)
    IO.inspect(apply(Map.fetch!(other, :callback), :init, [:new]))
    send(self(), {:saved, opts})
    receive do
      {:saved, value} -> IO.inspect(apply(Map.fetch!(value, :callback), :init, [:saved]))
    end
  end
end
EX
done
sed -i '/:map,/s/callback: MyApp.First/callback: Missing.Live/' sent_missing/config/config.exs
for project in twice overwritten alternate optional oldlater changed mutated branch overridden snapshot snapshot_bad sent; do
  pkg="$project-out"
  exn emit-rust "$project" --actor --entry MyApp.copied/0 --out-dir "$pkg"
  case "$project" in
    sent) roles='[["config.exs",2,35,"Elixir.MyApp.First"],["main.ex",21,54,"Elixir.MyApp.Second"]]' ;;
    overwritten) roles='[["main.ex",21,54,"Elixir.MyApp.First"]]' ;;
    changed) roles='[["main.ex",22,67,"Elixir.MyApp.First"]]' ;;
    alternate) roles='[["main.ex",19,65,"Elixir.MyApp.Second"],["main.ex",23,56,"Elixir.MyApp.First"]]' ;;
    optional) roles='[["config.exs",3,37,"Elixir.MyApp.First"],["main.ex",19,65,"Elixir.MyApp.Second"]]' ;;
    branch) roles='[["config.exs",2,35,"Elixir.MyApp.First"],["main.ex",20,67,"Elixir.MyApp.Second"]]' ;;
    overridden) roles='[["config.exs",2,35,"Elixir.MyApp.First"]]' ;;
    *) roles='[["main.ex",19,65,"Elixir.MyApp.Second"]]' ;;
  esac
  jq -e --argjson roles "$roles" '
    [.[] | select(.config_receiver or .receiver_argument) |
      [(.file|split("/")[-1]),.line,.column,.atom]] | sort == $roles
  ' "$pkg/source-aliases.json"
  build_independent_program "$pkg"
  keys=(new)
  case "$project" in alternate|optional|branch) keys+=(old) ;; esac
  for key in "${keys[@]}"; do
    case "$project.$key" in
      *.old|overwritten.*|changed.*|overridden.*) label=first ;;
      *) label=second ;;
    esac
    if [[ $project == sent ]]; then
      printf '%s\n' '{:ok, {:second, :new}}' '{:ok, {:first, :saved}}' >expected
    else
      printf '{:%s, :copied}\n' "$label" >expected
    fi
    for workers in 1 2 4; do
      env -i PATH=/unavailable KEY="$key" EXN_WORKER_THREADS="$workers" \
        "$pkg/target/debug/exnative-application" >actual 2>stderr
      test ! -s stderr
      diff -u expected actual
    done
  done
done
for project in missing branch_missing sent_missing; do
  if exn check "$project" --actor --entry MyApp.copied/0 --diagnostics json >stdout 2>stderr; then
    echo "accepted a reachable missing module in $project" >&2
    exit 1
  fi
  setting=map
  if [[ $project == missing ]]; then setting=other; fi
  sed "s/MyApp.Handler/Missing.Live/g;s/:handler)/:$setting, key path [:callback])/" expected-config-error >expected
  tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
  diff -u expected actual
done
)

# Copying back into the original setting can alternate the inferred
# callback names even after both map layouts have stabilized.
for variant in cycle cycle_bad cycle_stale cycle_same cycle_extra cycle_long; do
  mkdir "$variant"
  cp -r copy-valid/{lib,config,mix.exs} "$variant/"
  sed -i '/:other, Application.fetch_env!/a\    Application.put_env(:my_app, :map, Application.fetch_env!(:my_app, :other))
    /pair = Map.fetch/s/:other/:map/' "$variant/lib/main.ex"
done
sed -i 's/Map.put(opts, :callback, MyApp.Second)/Map.put(opts, :callback, Missing.Live)/' cycle_bad/lib/main.ex
sed -i '/:other,/s/callback: MyApp.First/callback: Missing.Stale/;
  /:map,/s/callback: MyApp.First/callback: Missing.Source/' cycle_stale/config/config.exs
sed -i 's/, next: MyApp.Second, retries: 3, label: MyApp.First/, retries: 3/' cycle_same/config/config.exs
sed -i 's/:other, %{callback: MyApp.First/:other, %{other: true, callback: MyApp.First/' cycle_extra/config/config.exs
sed -i '/:other,/a config :my_app, :third, %{callback: MyApp.First, flag: true}' cycle_long/config/config.exs
sed -i '/:map, Application.fetch_env!(:my_app, :other)/c\    Application.put_env(:my_app, :third, Application.fetch_env!(:my_app, :other))\n    Application.put_env(:my_app, :map, Application.fetch_env!(:my_app, :third))' cycle_long/lib/main.ex
for project in cycle cycle_stale cycle_same cycle_extra cycle_long; do
  pkg="$project-out"
  exn emit-rust "$project" --actor --entry MyApp.copied/0 --out-dir "$pkg"
  jq -e '
    [.[] | select(.config_receiver or .receiver_argument) |
      [(.file|split("/")[-1]),.line,.column,.atom]] ==
      [["main.ex",19,65,"Elixir.MyApp.Second"]]
  ' "$pkg/source-aliases.json"
  build_independent_program "$pkg"
  echo '{:second, :copied}' >expected
  for workers in 1 2 4; do
    env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" \
      "$pkg/target/debug/exnative-application" >actual 2>stderr
    test ! -s stderr
    diff -u expected actual
  done
done
if exn check cycle_bad --actor --entry MyApp.copied/0 --diagnostics json >stdout 2>stderr; then
  echo 'accepted a missing callback copied back to its source' >&2
  exit 1
fi
sed 's/MyApp.Handler/Missing.Live/g;s/:handler)/:map, key path [:callback])/' expected-config-error >expected
tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
diff -u expected actual

# Project a map out of one setting, then read its callback through
# another. A name on the outer map or a different branch is not enough.
mkdir nested-copies
cp -r copy-valid nested-copies/seed
cp expected-config-error nested-copies/
(
cd nested-copies
cat >seed/config/config.exs <<'EX'
import Config
config :my_app, :map, %{inner: %{callback: MyApp.Second, retries: 3}}
config :my_app, :other, %{callback: MyApp.First, retries: 3}
EX
sed -i '/:map, Map.put(opts, :callback, MyApp.Second)/d;
  s/:other, Application.fetch_env!(:my_app, :map)/:other, Map.fetch!(opts, :inner)/' seed/lib/main.ex
for variant in simple keyed missing stale plain next deeper mixed guarded forwarded select possible guarded_number \
               sibling outer selected dot erlang absent none; do
  mkdir "$variant"
  cp -r seed/{lib,config,mix.exs} "$variant/"
done
sed -i 's/callback: MyApp.Second/callback: Missing.Inner/' missing/config/config.exs
sed -i 's/callback: MyApp.First/callback: Missing.Stale/' stale/config/config.exs
sed -i '/opts = Application/d;s/Map.fetch!(opts, :inner)/Map.fetch!(Application.fetch_env!(:my_app, :map), :inner)/' plain/lib/main.ex
sed -i '/:other, Map.fetch!/a\    Application.put_env(:my_app, :other, %{callback: MyApp.First, retries: 3})' next/lib/main.ex
sed -i 's/callback: MyApp.Second/callback: Missing.Dead/' next/config/config.exs
sed -i 's/inner: %{/inner: %{sub: %{/;/:map,/s/$/}/' deeper/config/config.exs
sed -i 's/Map.fetch!(opts, :inner)/Map.fetch!(Map.fetch!(opts, :inner), :sub)/' deeper/lib/main.ex
sed -i 's/callback: MyApp.Second/callback: MyApp.Second, second: MyApp.First/' mixed/config/config.exs
sed -i '/pair = Map.fetch/i\    key = if System.get_env("KEY") == "new", do: :callback, else: :second' {mixed,keyed}/lib/main.ex
sed -i '/pair = Map.fetch/s/:callback)/key)/;s/_ -> MyApp.Second/_ -> MyApp.First/' {mixed,keyed}/lib/main.ex
sed -i 's/Map.fetch!(opts, :inner)/Map.get(opts, :inner, %{callback: Missing.Default})/' guarded/lib/main.ex
sed -i '/:other, Map.fetch!/c\    inner = Map.fetch!(opts, :inner)\n    Application.put_env(:my_app, :other, inner)' forwarded/lib/main.ex
sed -i 's/inner: %{/alt: %{callback: MyApp.First, retries: 3}, inner: %{/' {select,possible,guarded_number}/config/config.exs
sed -i '/:other, Map.fetch!/i\    key = if System.get_env("KEY") == "new", do: :inner, else: :alt' {select,possible,guarded_number}/lib/main.ex
sed -i 's/Map.fetch!(opts, :inner)/Map.fetch!(opts, key)/' {select,possible,guarded_number}/lib/main.ex
sed -i 's/alt: %{callback: MyApp.First/alt: %{callback: Missing.Maybe/' possible/config/config.exs
sed -i 's/alt: %{callback: MyApp.First/alt: %{callback: 3/' guarded_number/config/config.exs
sed -i 's/_ -> MyApp.Second/_ -> MyApp.First/' guarded_number/lib/main.ex
sed -i 's/inner: %{/unrelated: %{callback: Missing.Sibling, retries: 3}, inner: %{/' sibling/config/config.exs
sed -i 's/inner: %{/callback: Missing.Outer, inner: %{/' outer/config/config.exs
sed -i 's/inner: %{/inner: %{other: Missing.Label, /' selected/config/config.exs
sed -i 's/Map.fetch!(opts, :inner)/opts.inner/' dot/lib/main.ex
sed -i 's/Map.fetch!(opts, :inner)/:maps.get(:inner, opts)/' erlang/lib/main.ex
sed -i 's/inner: %{/inner: %{other: MyApp.First, /;s/callback: MyApp.Second, //' absent/config/config.exs
sed -i 's/inner: %{/inner: %{other: MyApp.First, /;s/callback: MyApp.Second, //' none/config/config.exs
sed -i 's/_ -> MyApp.Second/_ -> MyApp.First/' none/lib/main.ex

for variant in subset partial_sibling other unguarded invalid; do
  cp -r select "$variant"
done
sed -i 's/alt: %{callback: MyApp.First, retries: 3}/alt: %{other: MyApp.First, retries: 3}/' {subset,partial_sibling}/config/config.exs
sed -i 's/_ -> MyApp.Second/_ -> MyApp.First/' {subset,partial_sibling}/lib/main.ex
sed -i 's/other: MyApp.First/other: Missing.Sibling/' partial_sibling/config/config.exs
sed -i 's/alt: %{callback: MyApp.First, retries: 3}/alt: %{callback: 3, retries: 3}/' {unguarded,invalid}/config/config.exs
sed -i 's/ when is_atom(mod)//' unguarded/lib/main.ex
sed -i '/pair = Map.fetch/,/^    end$/c\    cb = fn -> Map.fetch!(Application.fetch_env!(:my_app, :other), :callback) end' invalid/lib/main.ex
sed -i 's/alt: %{callback: MyApp.First, retries: 3}/alt: %{callback: MyApp.First, retries: 3, extra: Missing.Ignored}/' other/config/config.exs
for project in simple keyed stale plain next deeper mixed guarded forwarded select guarded_number \
               sibling outer selected dot erlang absent none subset partial_sibling other; do
  pkg="$project-out"
  exn emit-rust "$project" --actor --entry MyApp.copied/0 --out-dir "$pkg"
  case "$project" in
    subset) roles='[["config.exs",2,84,"Elixir.MyApp.Second"],["main.ex",25,14,"Elixir.MyApp.First"]]' ;;
    partial_sibling) roles='[["config.exs",2,88,"Elixir.MyApp.Second"],["main.ex",25,14,"Elixir.MyApp.First"]]' ;;
    other) roles='[["config.exs",2,42,"Elixir.MyApp.First"],["config.exs",2,111,"Elixir.MyApp.Second"]]' ;;
    keyed) roles='[["config.exs",2,44,"Elixir.MyApp.Second"],["main.ex",25,14,"Elixir.MyApp.First"]]' ;;
    next) roles='[["main.ex",20,54,"Elixir.MyApp.First"]]' ;;
    deeper) roles='[["config.exs",2,51,"Elixir.MyApp.Second"]]' ;;
    mixed) roles='[["config.exs",2,44,"Elixir.MyApp.Second"],["config.exs",2,66,"Elixir.MyApp.First"]]' ;;
    select) roles='[["config.exs",2,42,"Elixir.MyApp.First"],["config.exs",2,87,"Elixir.MyApp.Second"]]' ;;
    guarded_number) roles='[["config.exs",2,77,"Elixir.MyApp.Second"],["main.ex",25,14,"Elixir.MyApp.First"]]' ;;
    sibling) roles='[["config.exs",2,97,"Elixir.MyApp.Second"]]' ;;
    outer) roles='[["config.exs",2,69,"Elixir.MyApp.Second"]]' ;;
    selected) roles='[["config.exs",2,66,"Elixir.MyApp.Second"]]' ;;
    absent) roles='[["main.ex",24,14,"Elixir.MyApp.Second"]]' ;;
    none) roles='[["main.ex",24,14,"Elixir.MyApp.First"]]' ;;
    *) roles='[["config.exs",2,44,"Elixir.MyApp.Second"]]' ;;
  esac
  jq -e --argjson roles "$roles" '
    [.[] | select(.config_receiver or .receiver_argument) |
      [(.file|split("/")[-1]),.line,.column,.atom]] | sort == $roles
  ' "$pkg/source-aliases.json"
  build_independent_program "$pkg"
  keys=(new)
  case "$project" in mixed|keyed|select|guarded_number|subset|partial_sibling|other) keys+=(old) ;; esac
  for key in "${keys[@]}"; do
    case "$project.$key" in
      *.old|next.*|none.*) label=first ;;
      *) label=second ;;
    esac
    printf '{:%s, :copied}\n' "$label" >expected
    for workers in 1 2 4; do
      env -i PATH=/unavailable KEY="$key" EXN_WORKER_THREADS="$workers" \
        "$pkg/target/debug/exnative-application" >actual 2>stderr
      test ! -s stderr
      diff -u expected actual
    done
  done
done
for project in unguarded invalid; do
  if exn check "$project" --actor --entry MyApp.copied/0 --diagnostics json >stdout 2>stderr; then
    echo "accepted a numeric nested callback without an atom guard in $project" >&2
    exit 1
  fi
  case "$project" in unguarded) line=28 ;; invalid) line=22 ;; esac
  tail -n1 stderr | jq -e --argjson line "$line" '
    .code == "EXN-GENSERVER" and .severity == "error" and
    .message == "GenServer needs a literal callback module" and
    .span.line == $line and .span.column == 36 and .path == ["MyApp.copied/0"]'
done
for project in missing possible; do
  if exn check "$project" --actor --entry MyApp.copied/0 --diagnostics json >stdout 2>stderr; then
    echo "accepted a missing nested callback in $project" >&2
    exit 1
  fi
  case "$project" in
    missing) module=Missing.Inner; field=inner ;;
    possible) module=Missing.Maybe; field=alt ;;
  esac
  sed "s/MyApp.Handler/$module/g;s/:handler)/:map, key path [:$field, :callback])/" expected-config-error >expected
  tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
  diff -u expected actual
done
)
