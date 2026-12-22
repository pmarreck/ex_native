# The same module atom occurs both as the callback and as ordinary data.
mkdir -p subscribers/{lib,config}
cat >subscribers/mix.exs <<'EX'
defmodule Subscribers.MixProject do
  use Mix.Project
  def project, do: [app: :subscribers, version: "0.1.0"]
end
EX
cat >subscribers/config/config.exs <<'EX'
import Config
config :subscribers, handler: Subscribers.Events, data: Subscribers.Events
config :subscribers, options: %{handler: Subscribers.Events, data: Subscribers.Events}
EX
cat >subscribers/lib/subscribers.ex <<'EX'
defmodule Subscribers.Other do
  def record([{pid, value}], label), do: IO.inspect({:other, pid == self(), value, label})
end
defmodule Subscribers.Events do
  def record([{pid, value}], label), do: IO.inspect({:events, pid == self(), value, label})
end
defmodule Subscribers do
  def setup do
    name = :event_callbacks
    {:ok, _} = Registry.start_link(keys: :unique, name: name)
    {:ok, _} = Registry.register(name, :event, 42)
    name
  end
  def choose do
    name = setup()
    handler = if System.get_env("OTHER"), do: Subscribers.Other, else: Subscribers.Events
    Application.put_env(:subscribers, :handler, handler)
    Registry.dispatch(name, :event, {Application.fetch_env!(:subscribers, :handler), :record, [Subscribers.Other]})
  end
  def put_map do
    name = setup()
    handler = if System.get_env("OTHER"), do: Subscribers.Other, else: Subscribers.Events
    opts = Application.fetch_env!(:subscribers, :options)
    Application.put_env(:subscribers, :options, Map.put(opts, :handler, handler))
    Registry.dispatch(name, :event, {Map.get(Application.fetch_env!(:subscribers, :options), :handler), :record, [Subscribers.Other]})
  end
  def missing_map do
    name = setup()
    opts = Application.fetch_env!(:subscribers, :options)
    Application.put_env(:subscribers, :options, Map.put(opts, :handler, Missing.Written))
    Registry.dispatch(name, :event, {Map.get(Application.fetch_env!(:subscribers, :options), :handler), :record, [Subscribers.Other]})
  end
  def unbounded_map do
    name = setup()
    opts = Application.fetch_env!(:subscribers, :options)
    mod = String.to_atom(System.get_env("MOD", "Elixir.Subscribers.Events"))
    Application.put_env(:subscribers, :options, Map.put(opts, :handler, mod))
    Registry.dispatch(name, :event, {Map.get(Application.fetch_env!(:subscribers, :options), :handler), :record, [Subscribers.Other]})
  end
  def missing_root do
    name = setup()
    Application.put_env(:subscribers, :handler, Missing.Written)
    Registry.dispatch(name, :event, {Application.fetch_env!(:subscribers, :handler), :record, [Subscribers.Other]})
  end
  def worker do
    name = setup()
    parent = self()
    spawn(fn ->
      Application.put_env(:subscribers, :handler, Missing.Child)
      send(parent, :written)
    end)
    Application.put_env(:subscribers, :handler, Subscribers.Events)
    receive do
      :written -> :ok
    end
    Registry.dispatch(name, :event, {Application.fetch_env!(:subscribers, :handler), :record, [:child]})
  end
  def conditional do
    name = setup()
    if System.get_env("SET") do
      Application.put_env(:subscribers, :handler, Subscribers.Other)
    else
      :ok
    end
    Registry.dispatch(name, :event, {Application.fetch_env!(:subscribers, :handler), :record, [:conditional]})
  end
  def saved do
    name = setup()
    handler = Application.fetch_env!(:subscribers, :handler)
    Application.put_env(:subscribers, :handler, Subscribers.Other)
    Registry.dispatch(name, :event, {handler, :record, [:saved]})
  end
  def local do
    name = setup()
    module = String.to_atom(System.get_env("MOD", "Elixir.Subscribers.Events"))
    Registry.dispatch(name, :event, {module, :record, [:local]})
  end
  def direct do
    name = setup()
    Registry.dispatch(name, :event, {Application.fetch_env!(:subscribers, :handler), :record, [Subscribers.Events]})
  end
  def bound do
    name = setup()
    target = Application.fetch_env!(:subscribers, :handler)
    Registry.dispatch(name, :event, {target, :record, [Subscribers.Events]}, parallel: false)
  end
  def mapped do
    name = setup()
    map = Application.fetch_env!(:subscribers, :options)
    Registry.dispatch(name, :event, {Map.fetch!(map, :handler), :record, [Map.fetch!(map, :data)]})
  end
  def forward do
    dispatch(setup(), Application.fetch_env!(:subscribers, :handler), Application.fetch_env!(:subscribers, :data))
  end
  defp dispatch(name, target, data) do
    Registry.dispatch(name, :event, {target, :record, [data]})
  end
  def effect do
    name = setup()
    Registry.dispatch(name, :event, {IO.inspect(Application.fetch_env!(:subscribers, :handler)), :record, [IO.inspect(:argument)]})
  end
  def replaced do
    name = setup()
    Application.put_env(:subscribers, :handler, Subscribers.Events)
    Registry.dispatch(name, :event, {Application.fetch_env!(:subscribers, :handler), :record, [:replaced]})
  end
  def unbounded do
    name = setup()
    mod = String.to_atom(System.get_env("MOD","Elixir.Subscribers.Events"))
    Application.put_env(:subscribers, :handler, mod)
    Registry.dispatch(name, :event, {Application.fetch_env!(:subscribers, :handler), :record, [:dynamic]})
  end
  def server do
    name = setup()
    {:ok, pid} = GenServer.start_link(Subscribers.Writer, nil)
    Application.put_env(:subscribers, :handler, Subscribers.Events)
    GenServer.cast(pid, :swap)
    Registry.dispatch(name, :event, {Application.fetch_env!(:subscribers, :handler), :record, [:server]})
  end
  def inspect_function do
    name = setup()
    Registry.dispatch(name, :event, {IO.inspect(Application.fetch_env!(:subscribers, :handler)), IO.inspect(:record), [IO.inspect(:extra)]})
  end
end
defmodule Subscribers.Writer do
  use GenServer
  def init(_), do: {:ok, nil}
  def handle_cast(:swap, state) do
    Application.put_env(:subscribers, :handler, Missing.Server)
    {:noreply, state}
  end
end
EX
cp -r subscribers missing-subscribers
sed -i 's/handler: Subscribers.Events/handler: Missing.Receiver/g' missing-subscribers/config/config.exs

# Make the overwritten startup value invalid. A build must prove that
# no callback can still observe it. Same-named data stays ordinary data.
cp -r subscribers no-export
sed -i 's/handler: Subscribers.Events/handler: Subscribers.Writer/g' no-export/config/config.exs
for scenario in direct bound forward mapped effect inspect_function saved conditional replaced choose put_map \
    no-export.replaced no-export.choose no-export.put_map; do
  entry=${scenario#*.}
  project=subscribers
  roles='[[2,31,"Elixir.Subscribers.Events"]]'
  options=(events)
  case "$entry" in
    mapped) roles='[[3,42,"Elixir.Subscribers.Events"]]' ;;
    conditional)
      roles='[[2,31,"Elixir.Subscribers.Events"],[61,51,"Elixir.Subscribers.Other"]]'
      options+=(other) ;;
    replaced)
      project=missing-subscribers
      roles='[[104,49,"Elixir.Subscribers.Events"]]' ;;
    choose|put_map)
      project=missing-subscribers
      if test "$entry" = choose; then line=16; else line=22; fi
      roles="[[${line},47,\"Elixir.Subscribers.Other\"],[${line},72,\"Elixir.Subscribers.Events\"]]"
      options+=(other) ;;
  esac
  if test "$entry" != "$scenario"; then project=no-export; fi
  pkg=registry-dispatch-$scenario
  exn emit-rust "$project" --actor --entry "Subscribers.$entry/0" --out-dir "$pkg"
  jq -e --argjson roles "$roles" '
    ([.[] | select(.config_receiver or .receiver_argument) |
      [.line,.column,.atom]] | sort) == ($roles + [[115,39,"Elixir.Subscribers.Writer"]])
  ' "$pkg/source-aliases.json"
  build_independent_program "$pkg"
  for option in "${options[@]}"; do
    opts=()
    if test "$option" = other; then opts+=(SET=1 OTHER=1); fi
    case "$entry" in
      choose|put_map) echo "{:$option, true, 42, Subscribers.Other}" ;;
      saved|conditional|replaced) echo "{:$option, true, 42, :$entry}" ;;
      effect) printf 'Subscribers.Events\n:argument\n{:events, true, 42, :argument}\n' ;;
      inspect_function) printf 'Subscribers.Events\n:record\n:extra\n{:events, true, 42, :extra}\n' ;;
      *) echo '{:events, true, 42, Subscribers.Events}' ;;
    esac >expected
    for workers in 1 2 4; do
      env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" "${opts[@]}" \
        "$pkg/target/debug/exnative-application" >actual 2>stderr
      test ! -s stderr
      diff -u expected actual
    done
  done
done

# Check competing writers at compile time, independent of scheduling.
for entry in direct bound mapped forward effect inspect_function conditional saved worker server missing_root missing_map unbounded unbounded_map local; do
  path=:handler
  project=missing-subscribers
  missing=Missing.Receiver
  case "$entry" in
    mapped|missing_map|unbounded_map) path=':options, key path [:handler]' ;;
  esac
  case "$entry" in
    worker) project=subscribers; missing=Missing.Child ;;
    server) project=subscribers; missing=Missing.Server ;;
    missing_root|missing_map) project=subscribers; missing=Missing.Written ;;
    unbounded|unbounded_map|local) project=subscribers ;;
  esac
  case "$entry" in
    local)
      echo 'error[EXN-REGISTRY-UNSUPPORTED]: Registry.dispatch needs a known set of callback modules' >expected ;;
    unbounded|unbounded_map)
      sed "s|config/runtime.exs|An application write|;s/:my_app, :directory)/:subscribers, $path)/" \
        expected-unbounded-directory >expected ;;
    *)
      sed "s/MyApp.Handler/$missing/g;s/:my_app, :handler)/:subscribers, $path)/" \
        expected-config-error >expected ;;
  esac
  if exn check "$project" --actor --entry "Subscribers.$entry/0" --diagnostics json >stdout 2>stderr; then
    echo "accepted unexpected registry callback in $entry" >&2
    exit 1
  fi
  tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
  diff -u expected actual
done

# An unconditionally replaced module need not export the callback.
# A saved value or an optional overwrite can still reach the old module.
for entry in direct conditional saved mapped; do
  if exn check no-export --actor --entry "Subscribers.$entry/0" --diagnostics json >stdout 2>stderr; then
    echo "accepted missing record/2 in $entry" >&2
    exit 1
  fi
  tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
  echo 'error[EXN-CALL]: no native definition or adapter for Subscribers.Writer.record/2' >expected
  diff -u expected actual
done

# Neither startup choice can dispatch, but the write installs a
# different missing module. The error must identify the written value.
for project in missing-subscribers no-export; do
  sed 's/MyApp.Handler/Missing.Written/g;s/:my_app, :handler)/:subscribers, :handler)/' \
    expected-config-error >expected
  if exn check "$project" --actor --entry Subscribers.missing_root/0 --diagnostics json >stdout 2>stderr; then
    echo "accepted Missing.Written in $project" >&2
    exit 1
  fi
  tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
  diff -u expected actual
done

# Keep the callback and the same atom used as its label separate.
mkdir -p fields/{config,lib}
cp subscribers/mix.exs fields/
cat >fields/config/config.exs <<'EX'
import Config
config :subscribers, options: %{handler: Subscribers.Events, other: Subscribers.Other, label: Subscribers.Events, data: Missing.Data, retries: 3}
EX
cat >fields/lib/subscribers.ex <<'EX'
defmodule Subscribers.Other do
  def record([{pid, value}], label), do: IO.inspect({:other, pid == self(), value, label})
end
defmodule Subscribers.Events do
  def record([{pid, value}], label), do: IO.inspect({:events, pid == self(), value, label})
end
defmodule Subscribers do
  def setup do
    name = :event_callbacks
    {:ok, _} = Registry.start_link(keys: :unique, name: name)
    {:ok, _} = Registry.register(name, :event, 42)
    name
  end
  def selected do
    name = setup()
    field = if System.get_env("OTHER"), do: :other, else: :handler
    opts = Application.fetch_env!(:subscribers, :options)
    Registry.dispatch(name, :event, {Map.fetch!(opts, field), :record, [Map.fetch!(opts, :label)]})
  end
  def written do
    name = setup()
    field = if System.get_env("OTHER"), do: :other, else: :handler
    opts = Application.fetch_env!(:subscribers, :options)
    Application.put_env(:subscribers, :options, Map.put(opts, :handler, Subscribers.Events))
    value = Map.fetch!(Application.fetch_env!(:subscribers, :options), field)
    Registry.dispatch(name, :event, {value, :record, [Map.fetch!(opts, :label)]})
  end
  def inline do
    name = setup()
    field = if System.get_env("OTHER"), do: :other, else: :handler
    opts = Application.fetch_env!(:subscribers, :options)
    Application.put_env(:subscribers, :options, Map.put(opts, :handler, Subscribers.Events))
    Registry.dispatch(name, :event, {Map.fetch!(Application.fetch_env!(:subscribers, :options), field), :record, [:inline]})
  end
  def dynamic do
    name = setup()
    field = String.to_atom(System.get_env("KEY", "handler"))
    opts = Application.fetch_env!(:subscribers, :options)
    Registry.dispatch(name, :event, {Map.fetch!(opts, field), :record, [:any]})
  end
  def dynamic_write do
    name = setup()
    field = if System.get_env("OTHER"), do: :other, else: :handler
    opts = Application.fetch_env!(:subscribers, :options)
    mod = String.to_atom(System.get_env("MOD", "Elixir.Subscribers.Events"))
    Application.put_env(:subscribers, :options, Map.put(opts, :handler, mod))
    Registry.dispatch(name, :event, {Map.fetch!(Application.fetch_env!(:subscribers, :options), field), :record, [:any]})
  end
  def missing_write do
    name = setup()
    field = if System.get_env("OTHER"), do: :other, else: :handler
    opts = Application.fetch_env!(:subscribers, :options)
    Application.put_env(:subscribers, :options, Map.put(opts, :handler, Missing.Written))
    Registry.dispatch(name, :event, {Map.fetch!(Application.fetch_env!(:subscribers, :options), field), :record, [:missing]})
  end
  def old do
    name = setup()
    field = if System.get_env("OTHER"), do: :other, else: :handler
    opts = Application.fetch_env!(:subscribers, :options)
    Application.put_env(:subscribers, :options, Map.put(opts, :handler, Subscribers.Other))
    Registry.dispatch(name, :event, {Map.fetch!(opts, :handler), :record, [Map.fetch!(opts, field)]})
  end
  def same do
    name = setup()
    opts = Application.fetch_env!(:subscribers, :options)
    Application.put_env(:subscribers, :options, Map.put(opts, :handler, Subscribers.Other))
    Registry.dispatch(name, :event, {Map.fetch!(opts, :handler), :record, [Map.fetch!(opts, :label)]})
  end
  def both do
    name = setup()
    field = if System.get_env("OTHER"), do: :other, else: :handler
    opts = Application.fetch_env!(:subscribers, :options)
    Application.put_env(:subscribers, :options, Map.put(opts, :handler, Subscribers.Other))
    Registry.dispatch(name, :event, {Map.fetch!(opts, :handler), :record, [:before]})
    Registry.dispatch(name, :event, {Map.fetch!(Application.fetch_env!(:subscribers, :options), field), :record, [:after]})
  end
  def escaped do
    name = setup()
    opts = Application.fetch_env!(:subscribers, :options)
    Application.put_env(:subscribers, :options, Map.put(opts, :handler, Subscribers.Other))
    dispatch(name, opts)
  end
  defp dispatch(name, opts) do
    Registry.dispatch(name, :event, {Map.fetch!(opts, :handler), :record, [:escaped]})
  end
  def optional do
    name = setup()
    field = if System.get_env("OTHER"), do: :other, else: :handler
    Application.put_env(:subscribers, :options, %{handler: Subscribers.Events})
    Registry.dispatch(name, :event, {Map.get(Application.fetch_env!(:subscribers, :options), field, Subscribers.Fallback), :record, [:optional]})
  end
  def required do
    name = setup()
    field = if System.get_env("OTHER"), do: :other, else: :handler
    Application.put_env(:subscribers, :options, %{handler: Subscribers.Events})
    try do
      Registry.dispatch(name, :event, {Map.fetch!(Application.fetch_env!(:subscribers, :options), field), :record, [:required]})
    rescue
      KeyError -> IO.puts("missing key")
    end
  end
  def map_default do
    name = setup()
    opts = Application.fetch_env!(:subscribers, :options)
    Application.put_env(:subscribers, :options, Map.put(opts, :handler, Subscribers.Other))
    Registry.dispatch(name, :event, {Map.get(opts, :handler, opts), :record, [:saved]})
  end
end
defmodule Subscribers.Fallback do
  def record([{pid, value}], label), do: IO.inspect({:fallback, pid == self(), value, label})
end
EX
cp -r fields missing-fields
sed -i 's/handler: Subscribers.Events/handler: Missing.Receiver/' missing-fields/config/config.exs

for scenario in selected written inline old same both escaped optional required map_default \
    missing.optional missing.required; do
  entry=${scenario#*.}
  project=fields
  if test "$entry" != "$scenario"; then project=missing-fields; fi
  options=(events other)
  case "$entry" in
    selected) roles='[[2,42,"Elixir.Subscribers.Events"],[2,69,"Elixir.Subscribers.Other"]]' ;;
    written|inline)
      project=missing-fields
      if test "$entry" = written; then line=24; else line=32; fi
      roles="[[2,67,\"Elixir.Subscribers.Other\"],[$line,73,\"Elixir.Subscribers.Events\"]]" ;;
    both) roles='[[2,42,"Elixir.Subscribers.Events"],[2,69,"Elixir.Subscribers.Other"],[73,73,"Elixir.Subscribers.Other"]]' ;;
    optional) roles='[[89,60,"Elixir.Subscribers.Events"],[90,101,"Elixir.Subscribers.Fallback"]]' ;;
    required) roles='[[95,60,"Elixir.Subscribers.Events"]]' ;;
    old|same|escaped|map_default)
      roles='[[2,42,"Elixir.Subscribers.Events"]]'
      if test "$entry" != old; then options=(events); fi ;;
  esac
  pkg=registry-fields-$scenario
  exn emit-rust "$project" --actor --entry "Subscribers.$entry/0" --out-dir "$pkg"
  jq -e --argjson roles "$roles" '
    ([.[] | select(.config_receiver or .receiver_argument) |
      [.line,.column,.atom]] | sort) == $roles
  ' "$pkg/source-aliases.json"
  build_independent_program "$pkg"
  for option in "${options[@]}"; do
    opts=()
    if test "$option" = other; then opts+=(OTHER=1); fi
    case "$entry" in
      selected|written) echo "{:$option, true, 42, Subscribers.Events}" ;;
      inline) echo "{:$option, true, 42, :inline}" ;;
      old|same)
        if test "$option" = other; then label=Other; else label=Events; fi
        echo "{:events, true, 42, Subscribers.$label}" ;;
      both) printf '{:events, true, 42, :before}\n{:other, true, 42, :after}\n' ;;
      optional)
        if test "$option" = other; then tag=fallback; else tag=events; fi
        echo "{:$tag, true, 42, :optional}" ;;
      required)
        if test "$option" = other; then echo 'missing key'; else echo '{:events, true, 42, :required}'; fi ;;
      map_default) echo '{:events, true, 42, :saved}' ;;
      escaped) echo '{:events, true, 42, :escaped}' ;;
    esac >expected
    for workers in 1 2 4; do
      env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" "${opts[@]}" \
        "$pkg/target/debug/exnative-application" >actual 2>stderr
      test ! -s stderr
      diff -u expected actual
    done
  done
done

# A saved callback can still observe the original field. A missing or
# unrestricted assignment must identify the selected key in the error.
for entry in selected old same both escaped map_default missing_write dynamic_write; do
  case "$entry" in
    dynamic_write)
      sed 's|config/runtime.exs|An application write|;s/:my_app, :directory)/:subscribers, :options, key path [:handler])/' \
        expected-unbounded-directory >expected ;;
    *)
      if test "$entry" = missing_write; then missing=Missing.Written; else missing=Missing.Receiver; fi
      sed "s/MyApp.Handler/$missing/g;s/:my_app, :handler)/:subscribers, :options, key path [:handler])/" \
        expected-config-error >expected ;;
  esac
  if exn check missing-fields --actor --entry "Subscribers.$entry/0" --diagnostics json >stdout 2>stderr; then
    echo "accepted invalid callback field in $entry" >&2
    exit 1
  fi
  tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
  diff -u expected actual
done

source "$(dirname "${BASH_SOURCE[0]}")/independent-registry-projections.sh"
