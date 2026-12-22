# Startup replaces the entire map, including an unavailable build-time
# callback. Only the selected field supplies a receiver.
mkdir -p runtime-fetch/{lib,config}
cat >runtime-fetch/mix.exs <<'EX'
defmodule MyApp.MixProject do
  use Mix.Project
  def project, do: [app: :my_app, version: "0.1.0"]
end
EX
cat >runtime-fetch/config/config.exs <<'EX'
import Config
config :my_app, :map, %{callback: Missing.Build, next: MyApp.Second, retries: 3, label: Missing.Data}
EX
cat >runtime-fetch/config/runtime.exs <<'EX'
import Config
config :my_app, :map, %{callback: (if System.get_env("SECOND") == "yes", do: MyApp.Second, else: MyApp.First), retries: 5.0, label: Missing.Runtime}
EX
cat >runtime-fetch/lib/main.ex <<'EX'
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
  def live_module do
    opts = Application.fetch_env!(:my_app, :map)
    cb = fn ->
      case Map.fetch(opts, :callback) do
        {:ok, mod} when is_atom(mod) -> mod
        _ -> MyApp.Second
      end
    end
    {:ok, pid} = GenServer.start(cb.(), :live_module)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def live_numeric do
    opts = Application.fetch_env!(:my_app, :map)
    cb = fn ->
      case Map.fetch(opts, :retries) do
        {:ok, mod} when is_atom(mod) -> mod
        _ -> MyApp.Second
      end
    end
    {:ok, pid} = GenServer.start(cb.(), :live_numeric)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def live_absent do
    opts = Application.fetch_env!(:my_app, :map)
    cb = fn ->
      case Map.fetch(opts, :missing) do
        {:ok, mod} when is_atom(mod) -> mod
        _ -> MyApp.Second
      end
    end
    {:ok, pid} = GenServer.start(cb.(), :live_absent)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def live_bad do
    opts = Application.fetch_env!(:my_app, :map)
    cb = fn ->
      case Map.fetch(opts, :label) do
        {:ok, mod} when is_atom(mod) -> mod
        _ -> MyApp.Second
      end
    end
    {:ok, pid} = GenServer.start(cb.(), :live_bad)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def saved_module do
    opts = Application.fetch_env!(:my_app, :map)
    pair = Map.fetch(opts, :callback)
    cb = fn ->
      case pair do
        {:ok, mod} when is_atom(mod) -> mod
        _ -> MyApp.Second
      end
    end
    {:ok, pid} = GenServer.start(cb.(), :saved_module)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def saved_number do
    opts = Application.fetch_env!(:my_app, :map)
    pair = Map.fetch(opts, :retries)
    cb = fn ->
      case pair do
        {:ok, mod} when is_atom(mod) -> mod
        _ -> MyApp.Second
      end
    end
    {:ok, pid} = GenServer.start(cb.(), :saved_number)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def saved_absent do
    opts = Application.fetch_env!(:my_app, :map)
    pair = Map.fetch(opts, :absent)
    cb = fn ->
      case pair do
        {:ok, mod} when is_atom(mod) -> mod
        _ -> MyApp.Second
      end
    end
    {:ok, pid} = GenServer.start(cb.(), :saved_absent)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def lookup do
    opts = Application.fetch_env!(:my_app, :map)
    cb = fn -> Map.get(opts, :callback, MyApp.Second) end
    {:ok, pid} = GenServer.start(cb.(), :lookup)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def required do
    opts = Application.fetch_env!(:my_app, :map)
    cb = fn -> Map.fetch!(opts, :callback) end
    {:ok, pid} = GenServer.start(cb.(), :required)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def missing do
    opts = Application.fetch_env!(:my_app, :map)
    cb = fn -> Map.get(opts, :absent, MyApp.Second) end
    {:ok, pid} = GenServer.start(cb.(), :missing)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def early do
    opts = Application.fetch_env!(:my_app, :map)
    pair = Map.fetch(opts, :callback)
    Application.put_env(:my_app, :map, Map.put(opts, :callback, Missing.New))
    cb = fn ->
      case pair do
        {:ok, mod} when is_atom(mod) -> mod
        _ -> MyApp.Second
      end
    end
    {:ok, pid} = GenServer.start(cb.(), :early)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def live do
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, :callback, Missing.New))
    pair = Map.fetch(Application.fetch_env!(:my_app, :map), :callback)
    cb = fn ->
      case pair do
        {:ok, mod} when is_atom(mod) -> mod
        _ -> MyApp.Second
      end
    end
    {:ok, pid} = GenServer.start(cb.(), :live)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
end
EX
cp -r runtime-fetch runtime-branches
cat >runtime-branches/config/runtime.exs <<'EX'
import Config
config :my_app, :map, if(System.get_env("SECOND") == "yes", do: %{callback: MyApp.Second, retries: 3}, else: %{callback: MyApp.First, retries: 2})
EX
check_runtime_fetch() {
  local project=$1 entry=$2 choices=$3 label roles pkg second result workers
  label=second
  case "$entry" in
    live_module|saved_module|lookup|required|early)
      label=first
      roles=$choices ;;
    live) roles='[["main.ex",146,14,"Elixir.MyApp.Second"]]' ;;
    live_numeric) roles='[["main.ex",34,14,"Elixir.MyApp.Second"]]' ;;
    live_absent) roles='[["main.ex",46,14,"Elixir.MyApp.Second"]]' ;;
    saved_number) roles='[["main.ex",84,14,"Elixir.MyApp.Second"]]' ;;
    saved_absent) roles='[["main.ex",97,14,"Elixir.MyApp.Second"]]' ;;
    missing) roles='[["main.ex",120,39,"Elixir.MyApp.Second"]]' ;;
    *) echo "no expected source roles for $entry" >&2; exit 1 ;;
  esac
  pkg=$project-$entry
  exn emit-rust "$project" --actor --entry "MyApp.$entry/0" --out-dir "$pkg"
  jq -e --argjson roles "$roles" '
    ([.[] | select(.config_receiver or .receiver_argument) |
      [(.file|split("/")[-1]),.line,.column,.atom]] | sort) == $roles
  ' "$pkg/source-aliases.json"
  build_independent_program "$pkg"
  local -a variants=(no yes)
  if [[ $project == runtime-three ]]; then variants+=(other); fi
  if [[ $project == runtime-absent_number ]]; then label=second; fi
  for second in "${variants[@]}"; do
    result=$label
    if [[ $second != no && $project != runtime-later ]]; then result=second; fi
    printf '{:%s, :%s}\n' "$result" "$entry" >expected
    local field=callback
    if [[ $second == yes ]]; then field=retries; fi
    for workers in 1 2 4; do
      env -i PATH=/unavailable SECOND="$second" FIELD="$field" EXN_WORKER_THREADS="$workers" \
        "$pkg/target/debug/exnative-application" >actual 2>stderr
      test ! -s stderr
      diff -u expected actual
    done
  done
}
for variant in prior later drop negative binary; do
  cp -r runtime-fetch "runtime-$variant"
done
cat >runtime-prior/config/runtime.exs <<'EX'
import Config
config :my_app, :map, %{:callback => MyApp.First, String.to_atom(System.get_env("FIELD", "callback")) => String.to_atom(System.get_env("MODULE", "Elixir.MyApp.Second")), retries: 4}
EX
cat >runtime-later/config/runtime.exs <<'EX'
import Config
config :my_app, :map, %{String.to_atom(System.get_env("FIELD", "callback")) => String.to_atom(System.get_env("MODULE", "Elixir.MyApp.Second")), callback: MyApp.First, retries: 4}
EX
sed -i 's/Map.put(opts, :callback, Missing.New)/%{other: 1}/g;140s/opts =/_opts =/' runtime-drop/lib/main.ex
sed -i 's/retries: 5.0/retries: -1/' runtime-negative/config/runtime.exs
sed -i 's/retries: 5.0/retries: "x"/' runtime-binary/config/runtime.exs
for variant in mixed absent three absent_number unrestricted unavailable; do
  cp -r runtime-fetch "runtime-$variant"
done
cat >runtime-mixed/config/runtime.exs <<'EX'
import Config
config :my_app, :map, if(System.get_env("SECOND") == "yes", do: %{callback: 3}, else: %{callback: MyApp.First, retries: 2})
EX
cat >runtime-absent/config/runtime.exs <<'EX'
import Config
config :my_app, :map, if(System.get_env("SECOND") == "yes", do: %{retries: 3}, else: %{callback: MyApp.First, retries: 2})
EX
cat >runtime-three/config/runtime.exs <<'EX'
import Config
config :my_app, :map, (case System.get_env("SECOND") do
  "no" -> %{callback: MyApp.First}
  "yes" -> %{callback: "x"}
  _ -> %{}
end)
EX
cat >runtime-absent_number/config/runtime.exs <<'EX'
import Config
config :my_app, :map, if(System.get_env("SECOND") == "yes", do: %{}, else: %{callback: 3})
EX
cat >runtime-unrestricted/config/runtime.exs <<'EX'
import Config
config :my_app, :map, if(System.get_env("SECOND") == "yes", do: %{}, else: %{callback: String.to_atom(System.get_env("CALLBACK", "Elixir.MyApp.First"))})
EX
cat >runtime-unavailable/config/runtime.exs <<'EX'
import Config
config :my_app, :map, if(System.get_env("SECOND") == "yes", do: %{}, else: %{callback: Missing.Branch})
EX
for entry in live_module live_numeric live_absent saved_module saved_number saved_absent lookup required missing early; do
  check_runtime_fetch runtime-fetch "$entry" \
    '[["runtime.exs",2,78,"Elixir.MyApp.Second"],["runtime.exs",2,98,"Elixir.MyApp.First"]]'
  check_runtime_fetch runtime-branches "$entry" \
    '[["runtime.exs",2,77,"Elixir.MyApp.Second"],["runtime.exs",2,122,"Elixir.MyApp.First"]]'
done
check_runtime_fetch runtime-later live_module '[["runtime.exs",2,155,"Elixir.MyApp.First"]]'
check_runtime_fetch runtime-drop early \
  '[["runtime.exs",2,78,"Elixir.MyApp.Second"],["runtime.exs",2,98,"Elixir.MyApp.First"]]'
check_runtime_fetch runtime-drop live '[]'
for variant in prior later negative binary; do
  check_runtime_fetch "runtime-$variant" live_numeric '[]'
done
# A field present on only one branch can return a source default.
# An atom guard can also reject a present field on another branch.
for variant in mixed absent; do
  column=99
  if [[ $variant == absent ]]; then column=98; fi
  for entry in live_module saved_module early; do
    case "$entry" in
      live_module) line=22 ;;
      saved_module) line=71 ;;
      early) line=132 ;;
    esac
    roles=$(printf '[["main.ex",%d,14,"Elixir.MyApp.Second"],["runtime.exs",2,%d,"Elixir.MyApp.First"]]' "$line" "$column")
    check_runtime_fetch "runtime-$variant" "$entry" "$roles"
  done
done
check_runtime_fetch runtime-absent lookup \
  '[["main.ex",106,41,"Elixir.MyApp.Second"],["runtime.exs",2,98,"Elixir.MyApp.First"]]'
check_runtime_fetch runtime-three live_module \
  '[["main.ex",22,14,"Elixir.MyApp.Second"],["runtime.exs",3,23,"Elixir.MyApp.First"]]'
check_runtime_fetch runtime-absent_number live_module '[["main.ex",22,14,"Elixir.MyApp.Second"]]'
cp -r runtime-fetch runtime-unbounded
cat >runtime-unbounded/config/runtime.exs <<'EX'
import Config
config :my_app, :map, %{callback: String.to_atom(System.get_env("IMPL", "Elixir.MyApp.First")), retries: 5, label: Missing.Runtime}
EX
for entry in live_bad live live_module saved_module lookup required early overwritten prior unrestricted unavailable; do
  method=$entry
  project=runtime-fetch
  case "$entry" in
    live_bad)
      sed 's/MyApp.Handler/Missing.Runtime/g;s/:handler)/:map, key path [:label])/' expected-config-error >expected ;;
    unavailable)
      project=runtime-unavailable
      method=live_module
      sed 's/MyApp.Handler/Missing.Branch/g;s/:handler)/:map, key path [:callback])/' expected-config-error >expected ;;
    live|overwritten)
      if [[ $entry == overwritten ]]; then project=runtime-unbounded; method=live; fi
      sed 's/MyApp.Handler/Missing.New/g;s/:handler)/:map, key path [:callback])/' expected-config-error >expected ;;
    *)
      project=runtime-unbounded
      if [[ $entry == prior || $entry == unrestricted ]]; then
        project=runtime-$entry
        method=live_module
      fi
      sed 's/:directory)/:map, key path [:callback])/' expected-unbounded-directory >expected ;;
  esac
  if exn check "$project" --actor --entry "MyApp.$method/0" --diagnostics json >stdout 2>stderr; then
    echo "accepted invalid startup callback for MyApp.$entry" >&2
    exit 1
  fi
  tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
  diff -u expected actual
done

# A default expression runs even when its value cannot be the callback.
mkdir -p captured-default/{lib,config}
cat >captured-default/mix.exs <<'EX'
defmodule MyApp.MixProject do
  use Mix.Project
  def project, do: [app: :my_app, version: "0.1.0"]
end
EX
cat >captured-default/config/config.exs <<'EX'
import Config
config :my_app, :map, %{callback: MyApp.First, label: MyApp.Second}
config :my_app, :fallback, MyApp.Second
config :my_app, :unused, Missing.Default
EX
cat >captured-default/lib/main.ex <<'EX'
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
  def configured do
    map = Application.fetch_env!(:my_app, :map)
    fallback = Application.fetch_env!(:my_app, :fallback)
    cb = fn -> Map.get(map, :absent, fallback) end
    {:ok, pid} = GenServer.start(cb.(), :configured)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def bound do
    map = Application.fetch_env!(:my_app, :map)
    fallback = MyApp.Second
    cb = fn -> Map.get(map, :absent, fallback) end
    {:ok, pid} = GenServer.start(cb.(), :bound)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def present do
    map = Application.fetch_env!(:my_app, :map)
    fallback = Application.fetch_env!(:my_app, :unused)
    cb = fn -> Map.get(map, :callback, fallback) end
    {:ok, pid} = GenServer.start(cb.(), :present)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def effect do
    map = Application.fetch_env!(:my_app, :map)
    cb = fn ->
      Map.get(map, :callback, (IO.puts("evaluated"); Application.fetch_env!(:my_app, :unused)))
    end
    {:ok, pid} = GenServer.start(cb.(), :effect)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def immediate do
    map = Application.fetch_env!(:my_app, :map)
    cb = fn -> Map.get(map, :callback, Application.fetch_env!(:my_app, :unused)) end
    {:ok, pid} = GenServer.start(cb.(), :immediate)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def missing do
    map = Application.fetch_env!(:my_app, :map)
    fallback = Application.fetch_env!(:my_app, :unused)
    cb = fn -> Map.get(map, :absent, fallback) end
    {:ok, pid} = GenServer.start(cb.(), :missing)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
end
EX
for entry in configured bound present immediate effect; do
  label=second
  case "$entry" in
    configured) roles='[["config.exs",3,28,"Elixir.MyApp.Second"]]' ;;
    bound) roles='[["main.ex",22,16,"Elixir.MyApp.Second"]]' ;;
    present|immediate|effect)
      roles='[["config.exs",2,35,"Elixir.MyApp.First"]]'
      label=first ;;
    *) echo "no expected roles for $entry" >&2; exit 1 ;;
  esac
  pkg=captured-default-$entry
  exn emit-rust captured-default --actor --entry "MyApp.$entry/0" --out-dir "$pkg"
  jq -e --argjson roles "$roles" '
    ([.[] | select(.config_receiver or .receiver_argument) |
      [(.file|split("/")[-1]),.line,.column,.atom]] | sort) == $roles
  ' "$pkg/source-aliases.json"
  build_independent_program "$pkg"
  {
    if [[ $entry == effect ]]; then echo evaluated; fi
    printf '{:%s, :%s}\n' "$label" "$entry"
  } >expected
  for workers in 1 2 4; do
    env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" \
      "$pkg/target/debug/exnative-application" >actual 2>stderr
    test ! -s stderr
    diff -u expected actual
  done
done
if exn check captured-default --actor --entry MyApp.missing/0 --diagnostics json >stdout 2>stderr; then
  echo "accepted a missing fallback module from configuration" >&2
  exit 1
fi
sed 's/MyApp.Handler/Missing.Default/g;s/:handler)/:unused)/' expected-config-error >expected
tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
diff -u expected actual
