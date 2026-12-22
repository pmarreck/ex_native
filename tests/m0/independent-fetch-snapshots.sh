# An update at a runtime key cannot change a map already fetched.
# The caller has established expected-config-error and
# expected-unbounded-directory from the closed-world decision.
mkdir -p fetch-snapshots/{lib,config}
cat >fetch-snapshots/mix.exs <<'EX'
defmodule MyApp.MixProject do
  use Mix.Project
  def project, do: [app: :my_app, version: "0.1.0"]
end
EX
cat >fetch-snapshots/config/config.exs <<'EX'
import Config
config :my_app, :map, %{callback: MyApp.First, next: MyApp.Second, retries: 3, label: MyApp.First}
EX
cat >fetch-snapshots/lib/main.ex <<'EX'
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
  def bad_saved do
    opts = Application.fetch_env!(:my_app, :map)
    key = String.to_atom(System.get_env("KEY", "retries"))
    Application.put_env(:my_app, :map, Map.put(opts, key, Missing.New))
    cb = fn ->
      case Map.fetch(opts, :retries) do
        {:ok, mod} when is_atom(mod) -> mod
        _ -> MyApp.Second
      end
    end
    {:ok, pid} = GenServer.start(cb.(), :bad_saved)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def dynamic_old do
    opts = Application.fetch_env!(:my_app, :map)
    key = String.to_atom(System.get_env("KEY", "retries"))
    Application.put_env(:my_app, :map, Map.put(opts, key, String.to_atom(System.get_env("MOD", "Elixir.MyApp.First"))))
    cb = fn ->
      case Map.fetch(opts, :retries) do
        {:ok, mod} when is_atom(mod) -> mod
        _ -> MyApp.Second
      end
    end
    {:ok, pid} = GenServer.start(cb.(), :dynamic_old)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def finite_old do
    opts = Application.fetch_env!(:my_app, :map)
    key = if System.get_env("SECOND") == "yes", do: :retries, else: :next
    Application.put_env(:my_app, :map, Map.put(opts, key, MyApp.First))
    cb = fn ->
      case Map.fetch(opts, :retries) do
        {:ok, mod} when is_atom(mod) -> mod
        _ -> MyApp.Second
      end
    end
    {:ok, pid} = GenServer.start(cb.(), :finite_old)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def bad_absent do
    opts = Application.fetch_env!(:my_app, :map)
    key = String.to_atom(System.get_env("KEY", "retries"))
    Application.put_env(:my_app, :map, Map.put(opts, key, Missing.New))
    cb = fn ->
      case Map.fetch(opts, :missing) do
        {:ok, mod} when is_atom(mod) -> mod
        _ -> MyApp.Second
      end
    end
    {:ok, pid} = GenServer.start(cb.(), :bad_absent)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def bad_unconditional do
    opts = Application.fetch_env!(:my_app, :map)
    key = String.to_atom(System.get_env("KEY", "retries"))
    Application.put_env(:my_app, :map, Map.put(opts, key, Missing.New))
    cb = fn ->
      case Map.fetch(opts, :missing) do
        {:ok, mod} -> mod
        _ -> MyApp.Second
      end
    end
    {:ok, pid} = GenServer.start(cb.(), :bad_unconditional)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def live_bad do
    opts = Application.fetch_env!(:my_app, :map)
    key = String.to_atom(System.get_env("KEY", "retries"))
    Application.put_env(:my_app, :map, Map.put(opts, key, Missing.New))
    cb = fn ->
      case Map.fetch(Application.fetch_env!(:my_app, :map), :retries) do
        {:ok, mod} when is_atom(mod) -> mod
        _ -> MyApp.Second
      end
    end
    {:ok, pid} = GenServer.start(cb.(), :live_bad)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def fresh do
    opts = Application.fetch_env!(:my_app, :map)
    key = String.to_atom(System.get_env("KEY", "retries"))
    Application.put_env(:my_app, :map, Map.put(opts, key, MyApp.First))
    cb = fn ->
      case Map.fetch(Application.fetch_env!(:my_app, :map), :retries) do
        {:ok, mod} when is_atom(mod) -> mod
        _ -> MyApp.Second
      end
    end
    {:ok, pid} = GenServer.start(cb.(), :fresh)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def unbounded do
    opts = Application.fetch_env!(:my_app, :map)
    key = String.to_atom(System.get_env("KEY", "retries"))
    Application.put_env(:my_app, :map, Map.put(opts, key, String.to_atom(System.get_env("MOD", "Elixir.MyApp.First"))))
    cb = fn ->
      case Map.fetch(Application.fetch_env!(:my_app, :map), :retries) do
        {:ok, mod} when is_atom(mod) -> mod
        _ -> MyApp.Second
      end
    end
    {:ok, pid} = GenServer.start(cb.(), :unbounded)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def finite do
    opts = Application.fetch_env!(:my_app, :map)
    key = if System.get_env("SECOND") == "yes", do: :next, else: :retries
    Application.put_env(:my_app, :map, Map.put(opts, key, MyApp.First))
    cb = fn ->
      case Map.fetch(Application.fetch_env!(:my_app, :map), :retries) do
        {:ok, mod} when is_atom(mod) -> mod
        _ -> MyApp.Second
      end
    end
    {:ok, pid} = GenServer.start(cb.(), :finite)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def unbounded_key do
    opts = Application.fetch_env!(:my_app, :map)
    key = if System.get_env("SECOND") == "yes", do: :next, else: :retries
    Application.put_env(:my_app, :map, Map.put(opts, key, String.to_atom(System.get_env("MOD", "Elixir.MyApp.First"))))
    cb = fn ->
      case Map.fetch(Application.fetch_env!(:my_app, :map), :retries) do
        {:ok, mod} when is_atom(mod) -> mod
        _ -> MyApp.Second
      end
    end
    {:ok, pid} = GenServer.start(cb.(), :unbounded_key)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def guarded_missing do
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, :callback, 7))
    cb = fn ->
      case Map.fetch(Application.fetch_env!(:my_app, :map), :callback) do
        {:ok, mod} when is_atom(mod) -> mod
        _ -> Missing.Fallback
      end
    end
    case GenServer.start(cb.(), :guarded_missing) do
      {:error, {:undef, _}} -> IO.inspect(:undefined_initializer)
      _ -> IO.inspect(:unexpected)
    end
  end
  def absent_missing do
    opts = Application.fetch_env!(:my_app, :map)
    cb = fn ->
      case Map.fetch(opts, :not_here) do
        {:ok, mod} when is_atom(mod) -> mod
        _ -> Missing.Fallback
      end
    end
    case GenServer.start(cb.(), :absent_missing) do
      {:error, {:undef, _}} -> IO.inspect(:undefined_initializer)
      _ -> IO.inspect(:unexpected)
    end
  end
  def initial_missing do
    opts = Application.fetch_env!(:my_app, :map)
    cb = fn ->
      case Map.fetch(opts, :retries) do
        {:ok, mod} when is_atom(mod) -> mod
        _ -> Missing.Fallback
      end
    end
    case GenServer.start(cb.(), :initial_missing) do
      {:error, {:undef, _}} -> IO.inspect(:undefined_initializer)
      _ -> IO.inspect(:unexpected)
    end
  end
  def dropped_missing do
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, %{label: Map.fetch!(opts, :label), retries: 3})
    cb = fn -> Map.get(Application.fetch_env!(:my_app, :map), :callback, Missing.Fallback) end
    case GenServer.start(cb.(), :dropped_missing) do
      {:error, {:undef, _}} -> IO.inspect(:undefined_initializer)
      _ -> IO.inspect(:unexpected)
    end
  end
  def dyn_numeric do
    opts = Application.fetch_env!(:my_app, :map)
    k = String.to_atom(System.get_env("KEY", "callback"))
    Application.put_env(:my_app, :map, Map.put(opts, k, 7))
    cb = fn ->
      case Map.fetch(Application.fetch_env!(:my_app, :map), :callback) do
        {:ok, mod} when is_atom(mod) -> mod
        _ -> MyApp.Second
      end
    end
    {:ok, pid} = GenServer.start(cb.(), :dyn_numeric)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def finite_numeric do
    opts = Application.fetch_env!(:my_app, :map)
    k = if System.get_env("SECOND") == "yes", do: :callback, else: :next
    Application.put_env(:my_app, :map, Map.put(opts, k, 7))
    cb = fn ->
      case Map.fetch(Application.fetch_env!(:my_app, :map), :callback) do
        {:ok, mod} when is_atom(mod) -> mod
        _ -> MyApp.Second
      end
    end
    {:ok, pid} = GenServer.start(cb.(), :finite_numeric)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def single_numeric do
    opts = Application.fetch_env!(:my_app, :map)
    k = :callback
    Application.put_env(:my_app, :map, Map.put(opts, k, 7))
    cb = fn ->
      case Map.fetch(Application.fetch_env!(:my_app, :map), :callback) do
        {:ok, mod} when is_atom(mod) -> mod
        _ -> MyApp.Second
      end
    end
    {:ok, pid} = GenServer.start(cb.(), :single_numeric)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def retry_numeric do
    opts = Application.fetch_env!(:my_app, :map)
    k = :retries
    Application.put_env(:my_app, :map, Map.put(opts, k, 7))
    cb = fn ->
      case Map.fetch(Application.fetch_env!(:my_app, :map), :retries) do
        {:ok, mod} when is_atom(mod) -> mod
        _ -> MyApp.Second
      end
    end
    {:ok, pid} = GenServer.start(cb.(), :retry_numeric)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def saved_changed do
    opts = Application.fetch_env!(:my_app, :map)
    pair = Map.fetch(opts, :callback)
    Application.put_env(:my_app, :map, Map.put(opts, :callback, Missing.New))
    cb = fn ->
      case pair do
        {:ok, mod} when is_atom(mod) -> mod
        _ -> MyApp.Second
      end
    end
    {:ok, pid} = GenServer.start(cb.(), :saved_changed)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def saved_overwritten do
    opts = Application.fetch_env!(:my_app, :map)
    pair = Map.fetch(opts, :callback)
    Application.put_env(:my_app, :map, Map.put(opts, :callback, MyApp.Second))
    cb = fn ->
      case pair do
        {:ok, mod} when is_atom(mod) -> mod
        _ -> MyApp.Second
      end
    end
    {:ok, pid} = GenServer.start(cb.(), :saved_overwritten)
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
  def saved_guard do
    opts = Application.fetch_env!(:my_app, :map)
    pair = Map.fetch(opts, :callback)
    cb = fn ->
      case pair do
        {:ok, mod} when is_atom(mod) -> mod
        _ -> MyApp.Second
      end
    end
    {:ok, pid} = GenServer.start(cb.(), :saved_guard)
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
  def saved_find do
    opts = Application.fetch_env!(:my_app, :map)
    pair = :maps.find(:retries, opts)
    cb = fn ->
      case pair do
        {:ok, mod} when is_atom(mod) -> mod
        _ -> MyApp.Second
      end
    end
    {:ok, pid} = GenServer.start(cb.(), :saved_find)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def saved_plain do
    opts = Application.fetch_env!(:my_app, :map)
    pair = Map.fetch(opts, :callback)
    cb = fn ->
      case pair do
        {:ok, mod} -> mod
        _ -> MyApp.Second
      end
    end
    {:ok, pid} = GenServer.start(cb.(), :saved_plain)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def saved_dynamic do
    opts = Application.fetch_env!(:my_app, :map)
    pair = Map.fetch(opts, :callback)
    Application.put_env(:my_app, :map, Map.put(opts, String.to_atom(System.get_env("KEY", "retries")), Missing.New))
    cb = fn ->
      case pair do
        {:ok, mod} when is_atom(mod) -> mod
        _ -> MyApp.Second
      end
    end
    {:ok, pid} = GenServer.start(cb.(), :saved_dynamic)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def saved_direct do
    opts = Application.fetch_env!(:my_app, :map)
    pair = Map.fetch(Application.fetch_env!(:my_app, :map), :callback)
    Application.put_env(:my_app, :map, Map.put(opts, :callback, Missing.New))
    cb = fn ->
      case pair do
        {:ok, mod} when is_atom(mod) -> mod
        _ -> MyApp.Second
      end
    end
    {:ok, pid} = GenServer.start(cb.(), :saved_direct)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def saved_tainted do
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, :callback, Missing.New))
    pair = Map.fetch(Application.fetch_env!(:my_app, :map), :callback)
    cb = fn ->
      case pair do
        {:ok, mod} when is_atom(mod) -> mod
        _ -> MyApp.Second
      end
    end
    {:ok, pid} = GenServer.start(cb.(), :saved_tainted)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
end
EX

for entry in bad_saved dynamic_old finite_old bad_absent bad_unconditional fresh finite dyn_numeric finite_numeric single_numeric retry_numeric \
    saved_changed saved_overwritten saved_number saved_guard saved_absent saved_find saved_plain saved_dynamic saved_direct; do
  case "$entry" in
    bad_saved) roles='[[19,14,"Elixir.MyApp.Second"]]' ;;
    dynamic_old) roles='[[33,14,"Elixir.MyApp.Second"]]' ;;
    finite_old) roles='[[47,14,"Elixir.MyApp.Second"]]' ;;
    bad_absent) roles='[[61,14,"Elixir.MyApp.Second"]]' ;;
    bad_unconditional) roles='[[75,14,"Elixir.MyApp.Second"]]' ;;
    fresh) roles='[[99,59,"Elixir.MyApp.First"],[103,14,"Elixir.MyApp.Second"]]' ;;
    finite) roles='[[127,59,"Elixir.MyApp.First"],[131,14,"Elixir.MyApp.Second"]]' ;;
    dyn_numeric) roles='[[2,35,"Elixir.MyApp.First"],[208,14,"Elixir.MyApp.Second"]]' ;;
    finite_numeric) roles='[[2,35,"Elixir.MyApp.First"],[222,14,"Elixir.MyApp.Second"]]' ;;
    single_numeric) roles='[[236,14,"Elixir.MyApp.Second"]]' ;;
    retry_numeric) roles='[[250,14,"Elixir.MyApp.Second"]]' ;;
    saved_changed|saved_overwritten|saved_guard|saved_plain|saved_dynamic|saved_direct)
      roles='[[2,35,"Elixir.MyApp.First"]]' ;;
    saved_number) roles='[[291,14,"Elixir.MyApp.Second"]]' ;;
    saved_absent) roles='[[317,14,"Elixir.MyApp.Second"]]' ;;
    saved_find) roles='[[330,14,"Elixir.MyApp.Second"]]' ;;
    *) echo "no expected source roles for $entry" >&2; exit 1 ;;
  esac
  pkg=fetch-snapshots-$entry
  exn emit-rust fetch-snapshots --actor --entry "MyApp.$entry/0" --out-dir "$pkg"
  jq -e --argjson roles "$roles" '
    ([.[] | select(.config_receiver or .receiver_argument) |
      [.line,.column,.atom]] | sort) == $roles
  ' "$pkg/source-aliases.json"
  build_independent_program "$pkg"
  keys=(retries next)
  case "$entry" in
    dyn_numeric|saved_dynamic) keys=(callback next) ;;
    saved_*) keys=(callback) ;;
  esac
  for key in "${keys[@]}"; do
    second=no
    if [[ $key == next ]]; then second=yes; fi
    label=second
    case "$entry.$key" in
      saved_changed.*|saved_overwritten.*|saved_guard.*|saved_plain.*|saved_dynamic.*|saved_direct.*) label=first ;;
      fresh.retries|finite.retries|dyn_numeric.next|finite_numeric.retries) label=first ;;
    esac
    printf '{:%s, :%s}\n' "$label" "$entry" >expected
    for workers in 1 2 4; do
      env -i PATH=/unavailable KEY="$key" SECOND="$second" EXN_WORKER_THREADS="$workers" \
        "$pkg/target/debug/exnative-application" >actual 2>stderr
      test ! -s stderr
      diff -u expected actual
    done
  done
done

# Both names are missing. The error must identify the module that
# was present when the pair was saved, regardless of name order.
cp -R fetch-snapshots both-missing
sed -i 's/callback: MyApp.First/callback: Missing.Target/' both-missing/config/config.exs
for entry in live_bad saved_tainted unbounded unbounded_key saved_changed saved_direct saved_dynamic; do
  project=fetch-snapshots
  case "$entry" in
    saved_changed|saved_direct|saved_dynamic)
      project=both-missing
      sed 's/MyApp.Handler/Missing.Target/g;s/:handler)/:map, key path [:callback])/' expected-config-error >expected ;;
    saved_tainted)
      sed 's/MyApp.Handler/Missing.New/g;s/:handler)/:map, key path [:callback])/' expected-config-error >expected ;;
    live_bad)
      sed 's/MyApp.Handler/Missing.New/g;s/:handler)/:map, key path [:retries])/' expected-config-error >expected ;;
    unbounded|unbounded_key)
      sed 's|config/runtime.exs|An application write|;s/:directory)/:map, key path [:retries])/' expected-unbounded-directory >expected ;;
  esac
  if exn check "$project" --actor --entry "MyApp.$entry/0" --diagnostics json >stdout 2>stderr; then
    echo "accepted invalid callback for MyApp.$entry" >&2
    exit 1
  fi
  tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
  diff -u expected actual
done

# A source fallback is not a module named in configuration. When the
# selected source module lacks init/1 the child returns the OTP error.
for entry in guarded_missing absent_missing initial_missing dropped_missing; do
  case "$entry" in
    guarded_missing) roles='[[158,14,"Elixir.Missing.Fallback"]]' ;;
    absent_missing) roles='[[171,14,"Elixir.Missing.Fallback"]]' ;;
    initial_missing) roles='[[184,14,"Elixir.Missing.Fallback"]]' ;;
    dropped_missing) roles='[[195,74,"Elixir.Missing.Fallback"]]' ;;
    *) echo "no expected source roles for $entry" >&2; exit 1 ;;
  esac
  pkg=fetch-snapshots-$entry
  exn emit-rust fetch-snapshots --actor --entry "MyApp.$entry/0" --out-dir "$pkg"
  jq -e --argjson roles "$roles" '
    ([.[] | select(.config_receiver or .receiver_argument) |
      [.line,.column,.atom]] | sort) == $roles
  ' "$pkg/source-aliases.json"
  build_independent_program "$pkg"
  echo ':undefined_initializer' >expected
  for workers in 1 2 4; do
    env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" \
      "$pkg/target/debug/exnative-application" >actual 2>stderr
    test ! -s stderr
    diff -u expected actual
  done
done
