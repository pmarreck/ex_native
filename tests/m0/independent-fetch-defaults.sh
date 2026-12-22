# Use the same startup map and callbacks as the snapshot tests.
# Load the saved results in a closure before or after replacing :callback.
cp -R fetch-snapshots fetch-defaults
cat >fetch-defaults/lib/pairs.ex <<'EX'
defmodule PairDefaults do
  def drop_pair do
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, %{label: Map.fetch!(opts, :label), retries: 3})
    pair = Map.fetch(Application.fetch_env!(:my_app, :map), :callback)
    cb = fn ->
      case pair do
        {:ok, mod} when is_atom(mod) -> mod
        _ -> MyApp.Second
      end
    end
    {:ok, pid} = GenServer.start(cb.(), :drop_pair)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def num_pair do
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, :callback, 7))
    pair = Map.fetch(Application.fetch_env!(:my_app, :map), :callback)
    cb = fn ->
      case pair do
        {:ok, mod} when is_atom(mod) -> mod
        _ -> MyApp.Second
      end
    end
    {:ok, pid} = GenServer.start(cb.(), :num_pair)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def drop_find do
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, %{label: Map.fetch!(opts, :label), retries: 3})
    pair = :maps.find(:callback, Application.fetch_env!(:my_app, :map))
    cb = fn ->
      case pair do
        {:ok, mod} when is_atom(mod) -> mod
        _ -> MyApp.Second
      end
    end
    {:ok, pid} = GenServer.start(cb.(), :drop_find)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def drop_plain do
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, %{label: Map.fetch!(opts, :label), retries: 3})
    pair = Map.fetch(Application.fetch_env!(:my_app, :map), :callback)
    cb = fn ->
      case pair do
        {:ok, mod} -> mod
        _ -> MyApp.Second
      end
    end
    {:ok, pid} = GenServer.start(cb.(), :drop_plain)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def before_drop do
    opts = Application.fetch_env!(:my_app, :map)
    pair = Map.fetch(opts, :callback)
    Application.put_env(:my_app, :map, %{label: Map.fetch!(opts, :label), retries: 3})
    cb = fn ->
      case pair do
        {:ok, mod} when is_atom(mod) -> mod
        _ -> MyApp.Second
      end
    end
    {:ok, pid} = GenServer.start(cb.(), :before_drop)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def before_num do
    opts = Application.fetch_env!(:my_app, :map)
    pair = Map.fetch(opts, :callback)
    Application.put_env(:my_app, :map, Map.put(opts, :callback, 7))
    cb = fn ->
      case pair do
        {:ok, mod} when is_atom(mod) -> mod
        _ -> MyApp.Second
      end
    end
    {:ok, pid} = GenServer.start(cb.(), :before_num)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def inside_pair do
    opts = Application.fetch_env!(:my_app, :map)
    cb = fn ->
      pair = Map.fetch(opts, :callback)
      case pair do
        {:ok, mod} when is_atom(mod) -> mod
        _ -> MyApp.Second
      end
    end
    {:ok, pid} = GenServer.start(cb.(), :inside_pair)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def inside_number do
    opts = Application.fetch_env!(:my_app, :map)
    cb = fn ->
      pair = Map.fetch(opts, :retries)
      case pair do
        {:ok, mod} when is_atom(mod) -> mod
        _ -> MyApp.Second
      end
    end
    {:ok, pid} = GenServer.start(cb.(), :inside_number)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def inside_absent do
    opts = Application.fetch_env!(:my_app, :map)
    cb = fn ->
      pair = Map.fetch(opts, :absent)
      case pair do
        {:ok, mod} when is_atom(mod) -> mod
        _ -> MyApp.Second
      end
    end
    {:ok, pid} = GenServer.start(cb.(), :inside_absent)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def inside_find do
    opts = Application.fetch_env!(:my_app, :map)
    cb = fn ->
      pair = :maps.find(:callback, opts)
      case pair do
        {:ok, mod} when is_atom(mod) -> mod
        _ -> MyApp.Second
      end
    end
    {:ok, pid} = GenServer.start(cb.(), :inside_find)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
end
EX
for entry in drop_pair num_pair drop_find drop_plain before_drop before_num \
    inside_pair inside_number inside_absent inside_find; do
  label=second
  case "$entry" in
    drop_pair) roles='[[9,14,"Elixir.MyApp.Second"]]' ;;
    num_pair) roles='[[23,14,"Elixir.MyApp.Second"]]' ;;
    drop_find) roles='[[37,14,"Elixir.MyApp.Second"]]' ;;
    drop_plain) roles='[[51,14,"Elixir.MyApp.Second"]]' ;;
    inside_number) roles='[[105,14,"Elixir.MyApp.Second"]]' ;;
    inside_absent) roles='[[118,14,"Elixir.MyApp.Second"]]' ;;
    before_drop|before_num|inside_pair|inside_find)
      label=first
      roles='[[2,35,"Elixir.MyApp.First"]]' ;;
    *) echo "no expected source roles for $entry" >&2; exit 1 ;;
  esac
  pkg=fetch-defaults-$entry
  exn emit-rust fetch-defaults --actor --entry "PairDefaults.$entry/0" --out-dir "$pkg"
  jq -e --argjson roles "$roles" '
    ([.[] | select(.config_receiver or .receiver_argument) |
      [.line,.column,.atom]] | sort) == $roles
  ' "$pkg/source-aliases.json"
  build_independent_program "$pkg"
  printf '{:%s, :%s}\n' "$label" "$entry" >expected
  for workers in 1 2 4; do
    env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" \
      "$pkg/target/debug/exnative-application" >actual 2>stderr
    test ! -s stderr
    diff -u expected actual
  done
done
