# Only the success value of Map.fetch or :maps.find is a callback.
# The fixture repeats MyApp.First as data and mixes in a numeric field.
mkdir -p fetch-callback/{lib,config}
cat >fetch-callback/mix.exs <<'EX'
defmodule MyApp.MixProject do
  use Mix.Project
  def project, do: [app: :my_app, version: "0.1.0"]
end
EX
cat >fetch-callback/config/config.exs <<'EX'
import Config
config :my_app, :map, %{callback: MyApp.First, next: MyApp.Second, retries: 3, label: MyApp.First}
EX
cat >fetch-callback/lib/main.ex <<'EX'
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
  def get_pair do
    opts = Application.fetch_env!(:my_app, :map)
    {:ok, mod} = Map.fetch(opts, :callback)
    cb = fn -> mod end
    {:ok, pid} = GenServer.start(cb.(), :get_pair)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def fetch_keys do
    opts = Application.fetch_env!(:my_app, :map)
    key = if System.get_env("SECOND") == "yes", do: :next, else: :callback
    {:ok, mod} = Map.fetch(opts, key)
    cb = fn -> mod end
    {:ok, pid} = GenServer.start(cb.(), :fetch_keys)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def fetch_body do
    opts = Application.fetch_env!(:my_app, :map)
    key = if System.get_env("SECOND") == "yes", do: :next, else: :callback
    cb = fn ->
      {:ok, mod} = Map.fetch(opts, key)
      mod
    end
    {:ok, pid} = GenServer.start(cb.(), :fetch_body)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def fetch_case do
    opts = Application.fetch_env!(:my_app, :map)
    cb = fn ->
      case Map.fetch(opts, :callback) do
        {:ok, mod} -> mod
        _ -> MyApp.Second
      end
    end
    {:ok, pid} = GenServer.start(cb.(), :fetch_case)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def fetch_elem do
    opts = Application.fetch_env!(:my_app, :map)
    key = if System.get_env("SECOND") == "yes", do: :next, else: :callback
    cb = fn -> elem(Map.fetch(opts, key), 1) end
    {:ok, pid} = GenServer.start(cb.(), :fetch_elem)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def fetch_write do
    opts = Application.fetch_env!(:my_app, :map)
    value = String.to_atom(System.get_env("MOD", "Elixir.MyApp.Second"))
    Application.put_env(:my_app, :map, Map.put(opts, :callback, value))
    saved = Application.fetch_env!(:my_app, :map)
    {:ok, mod} = Map.fetch(saved, :callback)
    cb = fn -> mod end
    {:ok, pid} = GenServer.start(cb.(), :fetch_write)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def find_pair do
    opts = Application.fetch_env!(:my_app, :map)
    result = :maps.find(:callback, opts)
    {:ok, mod} = result
    cb = fn -> mod end
    {:ok, pid} = GenServer.start(cb.(), :find_pair)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def find_body do
    opts = Application.fetch_env!(:my_app, :map)
    key = if System.get_env("SECOND") == "yes", do: :next, else: :callback
    cb = fn ->
      {:ok, mod} = :maps.find(key, opts)
      mod
    end
    {:ok, pid} = GenServer.start(cb.(), :find_body)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def fetch_tag do
    opts = Application.fetch_env!(:my_app, :map)
    {tag, _} = Map.fetch(opts, :callback)
    cb = fn -> tag end
    {:ok, pid} = GenServer.start(cb.(), :fetch_tag)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def fetch_absent do
    opts = Application.fetch_env!(:my_app, :map)
    cb = fn ->
      case Map.fetch(opts, :not_here) do
        {:ok, mod} -> mod
        _ -> MyApp.Second
      end
    end
    {:ok, pid} = GenServer.start(cb.(), :fetch_absent)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def fetch_drop do
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, %{label: Map.fetch!(opts, :label), retries: 3})
    cb = fn ->
      case Map.fetch(Application.fetch_env!(:my_app, :map), :callback) do
        {:ok, mod} -> mod
        _ -> MyApp.First
      end
    end
    {:ok, pid} = GenServer.start(cb.(), :fetch_drop)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def result do
    opts = Application.fetch_env!(:my_app, :map)
    pair = Map.fetch(opts, :callback)
    cb = fn -> elem(pair, 1) end
    {:ok, pid} = GenServer.start(cb.(), :result)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def saved do
    opts = Application.fetch_env!(:my_app, :map)
    pair = :maps.find(:callback, opts)
    cb = fn ->
      {:ok, mod} = pair
      mod
    end
    {:ok, pid} = GenServer.start(cb.(), :saved)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def current do
    opts = Application.fetch_env!(:my_app, :map)
    pair = Map.fetch(opts, :callback)
    mod = elem(pair, 1)
    cb = fn -> mod end
    {:ok, pid} = GenServer.start(cb.(), :current)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def captured do
    opts = Application.fetch_env!(:my_app, :map)
    pair = Map.fetch(opts, :callback)
    Application.put_env(:my_app, :map, Map.put(opts, :callback, MyApp.Second))
    cb = fn -> elem(pair, 1) end
    {:ok, pid} = GenServer.start(cb.(), :captured)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def saved_unknown do
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, :callback, String.to_atom(System.get_env("MOD", "Elixir.MyApp.Second"))))
    pair = Map.fetch(Application.fetch_env!(:my_app, :map), :callback)
    cb = fn -> elem(pair, 1) end
    {:ok, pid} = GenServer.start(cb.(), :saved_unknown)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def data do
    opts = Application.fetch_env!(:my_app, :map)
    pair = :maps.find(:callback, opts)
    cb = fn -> elem(pair, 0) end
    {:ok, pid} = GenServer.start(cb.(), :data)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def atom_guard do
    opts = Application.fetch_env!(:my_app, :map)
    cb = fn ->
      case Map.fetch(opts, :callback) do
        {:ok, mod} when is_atom(mod) -> mod
        _ -> MyApp.Second
      end
    end
    {:ok, pid} = GenServer.start(cb.(), :atom_guard)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def prior_snapshot do
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, %{label: MyApp.First, retries: 1})
    cb = fn ->
      case Map.fetch(opts, :callback) do
        {:ok, mod} -> mod
        _ -> MyApp.Second
      end
    end
    {:ok, pid} = GenServer.start(cb.(), :prior_snapshot)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def erlang_case do
    opts = Application.fetch_env!(:my_app, :map)
    cb = fn ->
      case :maps.find(:callback, opts) do
        {:ok, mod} -> mod
        _ -> MyApp.Second
      end
    end
    {:ok, pid} = GenServer.start(cb.(), :erlang_case)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def int_write do
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, :callback, 7))
    cb = fn ->
      case Map.fetch(Application.fetch_env!(:my_app, :map), :callback) do
        {:ok, mod} when is_atom(mod) -> mod
        _ -> MyApp.Second
      end
    end
    {:ok, pid} = GenServer.start(cb.(), :int_write)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def opaque_write do
    opts = Application.fetch_env!(:my_app, :map)
    value = String.to_atom(System.get_env("MOD", "Elixir.MyApp.Second"))
    Application.put_env(:my_app, :map, Map.put(opts, :callback, value))
    cb = fn ->
      case Map.fetch(Application.fetch_env!(:my_app, :map), :callback) do
        {:ok, mod} when is_atom(mod) -> mod
        _ -> MyApp.Second
      end
    end
    {:ok, pid} = GenServer.start(cb.(), :opaque_write)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def saved_map do
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, :callback, 7))
    cb = fn ->
      case Map.fetch(opts, :callback) do
        {:ok, mod} when is_atom(mod) -> mod
        _ -> MyApp.Second
      end
    end
    {:ok, pid} = GenServer.start(cb.(), :saved_map)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def float_write do
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, :callback, 7.5))
    cb = fn ->
      case Map.fetch(Application.fetch_env!(:my_app, :map), :callback) do
        {:ok, mod} when is_atom(mod) -> mod
        _ -> MyApp.Second
      end
    end
    {:ok, pid} = GenServer.start(cb.(), :float_write)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def other_key do
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, :label, 7))
    cb = fn ->
      case Map.fetch(Application.fetch_env!(:my_app, :map), :callback) do
        {:ok, mod} when is_atom(mod) -> mod
        _ -> MyApp.Second
      end
    end
    {:ok, pid} = GenServer.start(cb.(), :other_key)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def guarded_saved do
    opts = Application.fetch_env!(:my_app, :map)
    cb = fn ->
      case Map.fetch(opts, :callback) do
        {:ok, mod} when is_atom(mod) -> mod
        _ -> MyApp.Second
      end
    end
    Application.put_env(:my_app, :map, Map.put(opts, :callback, 7))
    {:ok, pid} = GenServer.start(cb.(), :guarded_saved)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def fixed_number do
    opts = Application.fetch_env!(:my_app, :map)
    cb = fn ->
      case Map.fetch(opts, :retries) do
        {:ok, mod} when is_atom(mod) -> mod
        _ -> MyApp.Second
      end
    end
    {:ok, pid} = GenServer.start(cb.(), :fixed_number)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def guarded_absent do
    opts = Application.fetch_env!(:my_app, :map)
    cb = fn ->
      case Map.fetch(opts, :missing) do
        {:ok, mod} when is_atom(mod) -> mod
        _ -> MyApp.Second
      end
    end
    {:ok, pid} = GenServer.start(cb.(), :guarded_absent)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def guarded_erl do
    opts = Application.fetch_env!(:my_app, :map)
    cb = fn ->
      case :maps.find(:callback, opts) do
        {:ok, mod} when is_atom(mod) -> mod
        _ -> MyApp.Second
      end
    end
    {:ok, pid} = GenServer.start(cb.(), :guarded_erl)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def numeric_now do
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, :retries, MyApp.First))
    cb = fn ->
      case Map.fetch(Application.fetch_env!(:my_app, :map), :retries) do
        {:ok, mod} when is_atom(mod) -> mod
        _ -> MyApp.Second
      end
    end
    {:ok, pid} = GenServer.start(cb.(), :numeric_now)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def numeric_early do
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, :retries, MyApp.First))
    cb = fn ->
      case Map.fetch(opts, :retries) do
        {:ok, mod} when is_atom(mod) -> mod
        _ -> MyApp.Second
      end
    end
    {:ok, pid} = GenServer.start(cb.(), :numeric_early)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def opaque_number do
    opts = Application.fetch_env!(:my_app, :map)
    value = String.to_atom(System.get_env("MOD", "Elixir.MyApp.First"))
    Application.put_env(:my_app, :map, Map.put(opts, :retries, value))
    cb = fn ->
      case Map.fetch(Application.fetch_env!(:my_app, :map), :retries) do
        {:ok, mod} when is_atom(mod) -> mod
        _ -> MyApp.Second
      end
    end
    {:ok, pid} = GenServer.start(cb.(), :opaque_number)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def other_number do
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, :next, MyApp.First))
    cb = fn ->
      case Map.fetch(Application.fetch_env!(:my_app, :map), :retries) do
        {:ok, mod} when is_atom(mod) -> mod
        _ -> MyApp.Second
      end
    end
    {:ok, pid} = GenServer.start(cb.(), :other_number)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def unguarded do
    opts = Application.fetch_env!(:my_app, :map)
    cb = fn ->
      case Map.fetch(opts, :retries) do
        {:ok, mod} -> mod
        _ -> MyApp.Second
      end
    end
    {:ok, pid} = GenServer.start(cb.(), :unguarded)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
end
EX
cp -r fetch-callback fetch-missing
sed -i 's/callback: MyApp.First/callback: Missing.Target/' fetch-missing/config/config.exs

for entry in get_pair fetch_keys fetch_body fetch_case fetch_elem find_pair find_body fetch_absent fetch_drop result saved current captured atom_guard prior_snapshot erlang_case int_write saved_map float_write other_key guarded_saved fixed_number guarded_absent guarded_erl numeric_now numeric_early other_number; do
  project=fetch-callback
  labels=(first)
  case "$entry" in
    fetch_keys|fetch_body|fetch_elem|find_body)
      labels+=(second)
      roles='[[2,35,"Elixir.MyApp.First"],[2,54,"Elixir.MyApp.Second"]]' ;;
    # A dead startup module must not prevent lowering the fallback.
    numeric_now) project=fetch-missing; roles='[[332,64,"Elixir.MyApp.First"]]' ;;
    numeric_early) project=fetch-missing; labels=(second); roles='[[349,14,"Elixir.MyApp.Second"]]' ;;
    other_number) project=fetch-missing; labels=(second); roles='[[376,14,"Elixir.MyApp.Second"]]' ;;
    fixed_number) project=fetch-missing; labels=(second); roles='[[299,14,"Elixir.MyApp.Second"]]' ;;
    guarded_absent) project=fetch-missing; labels=(second); roles='[[311,14,"Elixir.MyApp.Second"]]' ;;
    float_write) project=fetch-missing; labels=(second); roles='[[261,14,"Elixir.MyApp.Second"]]' ;;
    int_write) project=fetch-missing; labels=(second); roles='[[221,14,"Elixir.MyApp.Second"]]' ;;
    fetch_absent) labels=(second); roles='[[104,14,"Elixir.MyApp.Second"]]' ;;
    fetch_drop) roles='[[117,14,"Elixir.MyApp.First"]]' ;;
    *) roles='[[2,35,"Elixir.MyApp.First"]]' ;;
  esac
  pkg=fetch-callback-$entry
  exn emit-rust "$project" --actor --entry "MyApp.$entry/0" --out-dir "$pkg"
  jq -e --argjson roles "$roles" '
    ([.[] | select(.config_receiver or .receiver_argument) |
      [.line,.column,.atom]] | sort) == $roles
  ' "$pkg/source-aliases.json"
  build_independent_program "$pkg"
  second=no
  for label in "${labels[@]}"; do
    printf '{:%s, :%s}\n' "$label" "$entry" >expected
    for workers in 1 2 4; do
      env -i PATH=/unavailable SECOND="$second" EXN_WORKER_THREADS="$workers" "$pkg/target/debug/exnative-application" >actual 2>stderr
      test ! -s stderr
      diff -u expected actual
    done
    second=yes
  done
done

for entry in get_pair fetch_keys fetch_body fetch_case fetch_elem find_pair find_body fetch_write fetch_tag result saved current captured saved_unknown data atom_guard prior_snapshot erlang_case opaque_write saved_map other_key guarded_saved guarded_erl opaque_number unguarded; do
  project=fetch-missing
  case "$entry" in
    opaque_number)
      project=fetch-callback
      sed 's|config/runtime.exs|An application write|;s/:directory)/:map, key path [:retries])/' expected-unbounded-directory >expected ;;
    fetch_tag|data|unguarded)
      project=fetch-callback
      echo 'error[EXN-GENSERVER]: GenServer needs a literal callback module' >expected ;;
    fetch_write|saved_unknown|opaque_write)
      project=fetch-callback
      sed 's|config/runtime.exs|An application write|;s/:directory)/:map, key path [:callback])/' expected-unbounded-directory >expected ;;
    *)
      sed 's/MyApp.Handler/Missing.Target/g;s/:handler)/:map, key path [:callback])/' expected-config-error >expected ;;
  esac
  if exn check "$project" --actor --entry "MyApp.$entry/0" --diagnostics json >stdout 2>stderr; then
    echo "accepted invalid fetch for $project.$entry" >&2
    exit 1
  fi
  tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
  diff -u expected actual
done
